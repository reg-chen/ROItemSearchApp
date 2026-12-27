use ro_core::aggregation::{aggregate, AggregateUnit};
use ro_core::effects::{lower_equipment, Flag};
use ro_core::eval::Context;
use ro_core::execute::{execute_equipment, EvaluatedAction, Report};
use ro_core::script::parse_lines;
use serde::Deserialize;
use std::collections::HashMap;
use std::num::NonZeroU64;

#[derive(Deserialize)]
struct Expected {
    metric: String,
    target: String,
    direction: String,
    unit: String,
    numerator: i128,
    divisor: u32,
    terms: Vec<f64>,
    programs: Vec<usize>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    scripts: Vec<String>,
    totals: Vec<Expected>,
    grants: HashMap<u32, i128>,
}

fn run(source: &str, context: &mut Context) -> Report {
    // Deliberately reuse an item ID to test distinct execution boundaries.
    let program = lower_equipment(NonZeroU64::MIN, parse_lines(source, 1));
    execute_equipment(&program, context)
}

#[test]
fn frozen_aggregation_cases() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("../fixtures/aggregation.json")).unwrap();
    assert_eq!(cases.len(), 6);
    for case in cases {
        let mut context = Context::default();
        let reports: Vec<_> = case
            .scripts
            .iter()
            .map(|script| run(script, &mut context))
            .collect();
        let effects = aggregate(&reports).unwrap();
        assert_eq!(effects.granted_skills, case.grants, "{}", case.name);
        assert_eq!(effects.totals.len(), case.totals.len(), "{}", case.name);
        for (actual, expected) in effects.totals.iter().zip(case.totals) {
            assert_eq!(format!("{:?}", actual.key.metric), expected.metric);
            assert_eq!(format!("{:?}", actual.key.target), expected.target);
            assert_eq!(format!("{:?}", actual.key.direction), expected.direction);
            assert_eq!(format!("{:?}", actual.key.unit), expected.unit);
            assert_eq!(actual.exact.numerator(), expected.numerator);
            assert_eq!(actual.exact.divisor(), expected.divisor);
            let programs: Vec<_> = actual
                .contributions
                .iter()
                .map(|entry| entry.program)
                .collect();
            assert_eq!(programs, expected.programs);
            let terms = if actual.key.unit == AggregateUnit::Milliseconds {
                actual.timing_seconds().unwrap()
            } else {
                actual
                    .contributions
                    .iter()
                    .map(|entry| entry.value.as_f64())
                    .collect()
            };
            assert_eq!(terms, expected.terms, "{}", case.name);
            for entry in &actual.contributions {
                assert!(reports[entry.program].events.contains(&entry.event));
            }
        }
    }
}

#[test]
fn state_and_nonstacking_events_remain_distinct() {
    let mut context = Context::default();
    let reports = [
        run(
            "Magicimmune(1)\nEnableSkill(5227, 3)\nAddSPdrain(5, 3)\nSetEquipTempValue(1, 5)",
            &mut context,
        ),
        run(
            "Magicimmune(1)\nEnableSkill(5227, 2)\nUseSkill(5227)\nAddSPdrain(5, 3)",
            &mut context,
        ),
    ];
    let effects = aggregate(&reports).unwrap();
    assert!(effects.totals.is_empty());
    assert_eq!(effects.flags.len(), 1);
    assert!(effects.flags.contains(&Flag::MagicImmune));
    assert_eq!(effects.granted_skills[&5227], 3);
    assert!(effects.used_skills.contains(&5227));
    assert_eq!(effects.other.len(), 7);
    assert_eq!(
        effects
            .other
            .iter()
            .filter(|entry| matches!(entry.event.action, EvaluatedAction::Drain { .. }))
            .count(),
        2
    );
}

#[test]
fn incomplete_report_is_not_silently_aggregated() {
    let report = run("AddExtParam(1, 41, undefined)", &mut Context::default());
    assert!(aggregate(&[report]).is_err());
}

#[test]
fn overflow_does_not_wrap() {
    let mut context = Context::default();
    let mut report = run("AddExtParam(1, 41, 1)\nAddExtParam(1, 41, 1)", &mut context);
    let EvaluatedAction::Modify(modifier) = &mut report.events[0].action else {
        panic!("expected modifier");
    };
    modifier.numerator = i128::MAX;
    assert!(aggregate(&[report]).is_err());
}

#[test]
fn investigate_flag_registers_used_skill_without_duplicate_display() {
    let mut context = Context::default();
    let report = run("SetInvestigate()", &mut context);
    assert!(context.used_skills.contains(&266));
    assert_eq!(report.events.len(), 2);
    let effects = aggregate(&[report]).unwrap();
    assert!(effects.flags.contains(&Flag::Investigate));
    assert!(effects.used_skills.contains(&266));
}
