use ro_core::aggregation::{aggregate, AggregatedEffects};
use ro_core::effects::{lower_equipment, Direction, Metric, SelectorKind, Sign, Unit};
use ro_core::eval::Context;
use ro_core::execute::{
    execute_equipment, EvaluatedAction, Event, Report, ResolvedModifier, ResolvedTarget, Source,
};
use ro_core::script::parse_lines;
use ro_core::timing::{fixed_cast, variable_cast};
use serde::Deserialize;
use std::num::NonZeroU64;

#[derive(Deserialize)]
enum TimingUnit {
    Milliseconds,
    Permille,
    Percent,
}

#[derive(Deserialize)]
struct Term {
    skill: Option<u32>,
    unit: TimingUnit,
    signed: i128,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    skill: u32,
    base_ms: f64,
    terms: Vec<Term>,
    flat_delta_ms: f64,
    percent_delta: f64,
    final_ms: f64,
}

fn aggregate_terms(metric: Metric, terms: Vec<Term>) -> AggregatedEffects {
    let events = terms
        .into_iter()
        .enumerate()
        .map(|(line, term)| Event {
            source: Source {
                origin: ro_core::effects::EffectOrigin::Item(NonZeroU64::MIN),
                line: line + 1,
                source: "timing fixture".into(),
            },
            action: EvaluatedAction::Modify(ResolvedModifier {
                metric,
                direction: Direction::Neutral,
                target: term.skill.map_or(ResolvedTarget::Global, |skill| {
                    ResolvedTarget::Selected(SelectorKind::Skill, skill)
                }),
                unit: match term.unit {
                    TimingUnit::Milliseconds => Unit::Milliseconds,
                    TimingUnit::Permille => Unit::Permille,
                    TimingUnit::Percent => Unit::Percent,
                },
                sign: if term.signed < 0 {
                    Sign::Subtract
                } else {
                    Sign::Add
                },
                raw_value: term.signed.abs(),
                numerator: term.signed,
                divisor: 1,
            }),
        })
        .collect();
    aggregate(&[Report {
        events,
        ..Report::default()
    }])
    .unwrap()
}

#[test]
fn frozen_fixed_cast_cases() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("../fixtures/fixed_cast.json")).unwrap();
    assert_eq!(cases.len(), 8);
    for case in cases {
        let effects = aggregate_terms(Metric::FixedCast, case.terms);
        let actual = fixed_cast(&effects, case.skill, case.base_ms).unwrap();
        assert!(
            (actual.flat_delta_ms - case.flat_delta_ms).abs() < 1e-9,
            "{}: {actual:?}",
            case.name
        );
        assert_eq!(actual.percent_delta, case.percent_delta, "{}", case.name);
        assert!(
            (actual.final_ms - case.final_ms).abs() < 1e-9,
            "{}: {actual:?}",
            case.name
        );
    }
}

#[test]
fn actual_lua_flat_then_strongest_percent() {
    let source = "SubSFCTEquipAmount(0, 1000, 0)\nSubSFCTEquipAmount(0, 100, 0)\nSubSFCTEquipAmount(0, 500, 0)\nSubSFCTEquipPermill(300, 0)\nSubSFCTEquipPermill(500, 0)";
    let program = lower_equipment(NonZeroU64::MIN, parse_lines(source, 1));
    let report = execute_equipment(&program, &mut Context::default());
    let effects = aggregate(&[report]).unwrap();
    let result = fixed_cast(&effects, 5227, 3000.0).unwrap();
    assert_eq!(result.percent_delta, -50.0);
    assert!((result.after_flat_ms - 1400.0).abs() < 1e-9);
    assert!((result.final_ms - 700.0).abs() < 1e-9);
}

#[derive(Deserialize)]
struct VariableCase {
    name: String,
    skill: u32,
    base_ms: f64,
    total_dex: f64,
    total_int: f64,
    terms: Vec<Term>,
    base_stat: f64,
    stat_reduction_percent_rounded: f64,
    equipment_percent_delta: f64,
    skill_flat_delta_ms: f64,
    final_ms: f64,
}

#[test]
fn frozen_variable_cast_cases() {
    let cases: Vec<VariableCase> =
        serde_json::from_str(include_str!("../fixtures/variable_cast.json")).unwrap();
    assert_eq!(cases.len(), 11);
    for case in cases {
        let effects = aggregate_terms(Metric::VariableCast, case.terms);
        let actual = variable_cast(
            &effects,
            case.skill,
            case.base_ms,
            case.total_dex,
            case.total_int,
        )
        .unwrap();
        for (value, expected, tolerance) in [
            (actual.base_stat, case.base_stat, 1e-9),
            (
                actual.stat_reduction_percent,
                case.stat_reduction_percent_rounded,
                0.000_000_501,
            ),
            (
                actual.equipment_percent_delta,
                case.equipment_percent_delta,
                1e-9,
            ),
            (actual.skill_flat_delta_ms, case.skill_flat_delta_ms, 1e-9),
            (actual.final_ms, case.final_ms, 1e-9),
        ] {
            assert!(
                (value - expected).abs() < tolerance,
                "{}: {actual:?}, expected {expected}",
                case.name
            );
        }
    }
}

#[test]
fn actual_lua_variable_cast_independent_multipliers() {
    let source = "SubSpellCastTime(30)\nSubSpellCastTime(10)\nSubSpecificSpellCastTime(5227, 10)\nSubSpecificSpellCastTime(999, 100)";
    let program = lower_equipment(NonZeroU64::MIN, parse_lines(source, 1));
    let report = execute_equipment(&program, &mut Context::default());
    let effects = aggregate(&[report]).unwrap();
    let actual = variable_cast(&effects, 5227, 4000.0, 50.0, 32.5).unwrap();
    assert_eq!(actual.stat_multiplier, 0.5);
    assert_eq!(actual.equipment_percent_delta, -50.0);
    assert_eq!(actual.final_ms, 1000.0);
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct BaseArrays {
    fixed_ms: Vec<u32>,
    variable_ms: Vec<u32>,
    global_post_ms: Vec<u32>,
    cooldown_ms: Vec<u32>,
}

#[derive(Deserialize)]
struct SkillTimingCase {
    name: String,
    skill: u32,
    level: u16,
    base: BaseArrays,
    scripts: Vec<String>,
    dex: f64,
    int: f64,
    expected: std::collections::HashMap<String, f64>,
}

#[test]
fn frozen_skill_timing_stage24() {
    use ro_core::timing::{calculate_skill_timing, SkillTimingBase};
    let cases: Vec<SkillTimingCase> =
        serde_json::from_str(include_str!("../fixtures/skill_timing.json")).unwrap();
    assert_eq!(cases.len(), 10);
    for case in cases {
        let mut context = Context::default();
        let reports: Vec<_> = case
            .scripts
            .iter()
            .map(|script| {
                let program = lower_equipment(NonZeroU64::MIN, parse_lines(script, 1));
                execute_equipment(&program, &mut context)
            })
            .collect();
        let effects = aggregate(&reports).unwrap();
        let timing = calculate_skill_timing(
            &effects,
            case.skill,
            case.level,
            SkillTimingBase {
                fixed_ms: &case.base.fixed_ms,
                variable_ms: &case.base.variable_ms,
                global_post_ms: &case.base.global_post_ms,
                cooldown_ms: &case.base.cooldown_ms,
            },
            case.dex,
            case.int,
        )
        .unwrap();
        let fixed = timing.fixed;
        let variable = timing.variable;
        let delay = timing.delays;
        let actual = [
            ("level", f64::from(timing.level)),
            ("fixed_base_ms", fixed.base_ms),
            ("fixed_flat_delta_ms", fixed.flat_delta_ms),
            ("fixed_percent_delta", fixed.percent_delta),
            ("fixed_after_flat_ms", fixed.after_flat_ms),
            ("fixed_ms", fixed.final_ms),
            ("variable_base_ms", variable.base_ms),
            ("base_stat", variable.base_stat),
            (
                "stat_reduction_percent_rounded",
                variable.stat_reduction_percent,
            ),
            ("variable_percent_delta", variable.equipment_percent_delta),
            ("variable_flat_ms", variable.skill_flat_delta_ms),
            ("variable_ms", variable.final_ms),
            ("global_post_base_ms", delay.global_post_base_ms),
            ("global_post_percent_delta", delay.global_post_percent_delta),
            ("global_post_multiplier", delay.global_post_multiplier),
            (
                "global_post_before_clamp_ms",
                delay.global_post_before_clamp_ms,
            ),
            ("global_post_ms", delay.global_post_ms),
            ("cooldown_base_ms", delay.cooldown_base_ms),
            ("cooldown_flat_delta_ms", delay.cooldown_flat_delta_ms),
            ("cooldown_before_clamp_ms", delay.cooldown_before_clamp_ms),
            ("cooldown_ms", delay.cooldown_ms),
            ("cast_total_ms", timing.cast_total_ms),
        ];
        assert_eq!(actual.len(), case.expected.len(), "{}", case.name);
        for (name, value) in actual {
            let expected = case.expected[name];
            let tolerance = if name == "stat_reduction_percent_rounded" {
                0.000_000_501
            } else {
                1e-9
            };
            assert!(
                (value - expected).abs() <= tolerance,
                "{}: {name}: {value} != {expected}",
                case.name
            );
        }
    }
}

#[test]
fn invalid_skill_delay_base_is_not_silently_clamped() {
    use ro_core::timing::skill_delays;
    let effects = AggregatedEffects::default();
    assert!(skill_delays(&effects, 1, f64::NAN, 0.0).is_err());
    assert!(skill_delays(&effects, 1, 0.0, -1.0).is_err());
}

#[test]
fn official_timing_level_projection_reuses_calculation_selection() {
    use ro_core::timing::SkillTimingBase;
    let base = SkillTimingBase {
        fixed_ms: &[1200, 800, 400, 0],
        variable_ms: &[4800, 3200, 1600, 0],
        global_post_ms: &[0, 1000, 2000, 3000],
        cooldown_ms: &[],
    };
    let first = base.at_level(0);
    assert_eq!(
        (first.level, first.fixed_ms, first.variable_ms),
        (1, 1200, 4800)
    );
    let last = base.at_level(5);
    assert_eq!(
        (
            last.level,
            last.fixed_ms,
            last.variable_ms,
            last.global_post_ms,
            last.cooldown_ms
        ),
        (5, 0, 0, 3000, 0)
    );
}
