use ro_core::aggregation::aggregate;
use ro_core::effects::{lower_equipment, Direction, Metric, SelectorKind, Sign, Unit};
use ro_core::eval::Context;
use ro_core::execute::{
    execute_equipment, EvaluatedAction, Event, Report, ResolvedModifier, ResolvedTarget, Source,
};
use ro_core::script::parse_lines;
use ro_core::timing::fixed_cast;
use serde::Deserialize;
use std::num::NonZeroU64;

#[derive(Deserialize)]
enum TimingUnit {
    Milliseconds,
    Permille,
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

#[test]
fn frozen_fixed_cast_cases() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("../fixtures/fixed_cast.json")).unwrap();
    assert_eq!(cases.len(), 8);
    for case in cases {
        let events = case
            .terms
            .into_iter()
            .enumerate()
            .map(|(line, term)| Event {
                source: Source {
                    item: NonZeroU64::MIN,
                    line: line + 1,
                    source: "fixed cast fixture".into(),
                },
                action: EvaluatedAction::Modify(ResolvedModifier {
                    metric: Metric::FixedCast,
                    direction: Direction::Neutral,
                    target: term.skill.map_or(ResolvedTarget::Global, |skill| {
                        ResolvedTarget::Selected(SelectorKind::Skill, skill)
                    }),
                    unit: match term.unit {
                        TimingUnit::Milliseconds => Unit::Milliseconds,
                        TimingUnit::Permille => Unit::Permille,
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
        let effects = aggregate(&[Report {
            events,
            ..Report::default()
        }])
        .unwrap();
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
