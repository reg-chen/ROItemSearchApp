use ro_core::effects::{lower_equipment, MappedCall, Metric, SelectorKind, Unit};
use ro_core::eval::{Context, GradeInput, Scope, Value};
use ro_core::execute::{evaluate_call, execute_equipment, EvaluatedAction, Report, ResolvedTarget};
use ro_core::script::{parse_lines, Call};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU64;

#[derive(Deserialize)]
struct Case {
    name: String,
    script: String,
    expected: Vec<i128>,
    diagnostics: usize,
}

fn context() -> Context {
    Context {
        current_slot: Some(4),
        get_values: HashMap::from([(35, Value::Int(80))]),
        refine: HashMap::from([(3, 7), (4, 12)]),
        grade: GradeInput::Slots(HashMap::from([(3, 1), (4, 4)])),
        slot_grades: HashMap::from([(3, 2)]),
        weapon_levels: HashMap::from([(4, 5)]),
        armor_levels: HashMap::from([(4, 2)]),
        weapon_classes: HashMap::from([(4, 3)]),
        slot_items: HashMap::from([(4, 9_999_999_999)]),
        enabled_skills: HashMap::from([(5227, 2)]),
        pure_jobs: HashSet::from([0, 4307]),
        premium_pc_cafe: 2,
        variables: HashMap::from([("total_DEX".into(), Value::Int(120))]),
        ..Context::default()
    }
}

fn run(source: &str, ctx: &mut Context) -> Report {
    let program = lower_equipment(NonZeroU64::MIN, parse_lines(source, 10));
    execute_equipment(&program, ctx)
}

fn atk(report: &Report) -> Vec<i128> {
    report
        .events
        .iter()
        .filter_map(|event| match &event.action {
            EvaluatedAction::Modify(modifier) if modifier.metric == Metric::Parameter(41) => {
                Some(modifier.raw_value)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn frozen_python_evaluation_cases() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("../fixtures/evaluation.json")).unwrap();
    assert_eq!(cases.len(), 46);
    for case in cases {
        let report = run(&case.script, &mut context());
        assert_eq!(
            atk(&report),
            case.expected,
            "{}: {:?}",
            case.name,
            report.diagnostics
        );
        assert_eq!(
            report.diagnostics.len(),
            case.diagnostics,
            "{}: {:?}",
            case.name,
            report.diagnostics
        );
    }
}

#[test]
fn scope_isolation_and_shared_skill_state() {
    let mut ctx = context();
    let report = run(
        "temp = 12\nSetEquipTempValue(1, temp)\nEnableSkill(5227, 6)\nUseSkill(5227)",
        &mut ctx,
    );
    assert!(report.diagnostics.is_empty());
    let report = run("AddExtParam(1, 41, GetEquipTempValue(1))\nAddExtParam(1, 41, GetSkillLevel(5227) + GUSklv(5227))\nAddExtParam(1, 41, temp)", &mut ctx);
    assert_eq!(atk(&report), [0, 7]);
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].source.line, 12);
    assert_eq!(
        report.diagnostics[0].source.origin,
        ro_core::effects::EffectOrigin::Item(NonZeroU64::MIN)
    );
}

#[test]
fn preserve_units_and_trigger_bindings() {
    let mut ctx = context();
    let mut scope = Scope::new(&ctx);
    scope.placeholders.insert("weapon".into(), Value::Int(12));
    let cases = [
        ("SubExtParam(1, 52, -19)", Unit::TenthsFloor, -19, 2, 1),
        ("AddExtParam(1, 167, 7)", Unit::Percent, 7, -7, 1),
        (
            "AddDamage_SKID(1, 5227, 7 * {weapon})",
            Unit::Percent,
            84,
            84,
            1,
        ),
    ];
    for (source, unit, raw, numerator, divisor) in cases {
        let call = MappedCall::lower(Call::parse(source).unwrap()).unwrap();
        let actions = evaluate_call(&call, &mut ctx, &mut scope);
        let [Ok(EvaluatedAction::Modify(effect))] = actions.as_slice() else {
            panic!("{source}: {actions:?}");
        };
        assert_eq!(
            (
                effect.unit,
                effect.raw_value,
                effect.numerator,
                effect.divisor
            ),
            (unit, raw, numerator, divisor)
        );
        if source.contains("SKID") {
            assert_eq!(
                effect.target,
                ResolvedTarget::Selected(SelectorKind::Skill, 5227)
            );
        }
    }
}
