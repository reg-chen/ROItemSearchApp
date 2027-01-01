use ro_core::buffs::BuffCatalog;
use ro_core::effects::Unit;
use ro_core::eval::{Context, ContextInputs, Value};
use ro_core::execute::{EvaluatedAction, TraceValue};
use ro_core::loadout::{AuxiliaryInputs, CharacterEvaluation, LoadoutCatalog};
use ro_core::rune_rules::*;
use ro_core::stats::{CharacterStatInputs, JobCatalog, StatVector};
use serde::Deserialize;
use serde_json::{json, Value as Json};
use std::{collections::BTreeMap, num::NonZeroU64, path::Path};

fn id(raw: u64) -> NonZeroU64 {
    NonZeroU64::new(raw).unwrap()
}
fn read(file: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../data")
            .join(file),
    )
    .unwrap()
}
fn programs() -> LoadoutCatalog {
    LoadoutCatalog::read_with_overrides(
        &read("EquipmentProperties.lua"),
        include_bytes!("../fixtures/migrated_catalogs/equipment_overrides.json"),
        include_str!("../fixtures/migrated_catalogs/equipment_overrides.lua"),
    )
    .unwrap()
}
fn buffs() -> BuffCatalog {
    BuffCatalog::read(
        include_bytes!("../fixtures/migrated_catalogs/buff_entries.json"),
        &read("skillbuff.lua"),
    )
    .unwrap()
}
fn selection(item: u64, groups: u8, refine: u8) -> RuneSelection {
    RuneSelection {
        item: id(item),
        groups,
        refine,
    }
}

#[test]
fn incomplete_metadata_keeps_known_independent_rows() {
    let ids = r#"RUNESETIDTBL = { A=1, B=2, C=3, D=4 } RUNEIDTBL = { a=101, b=102 }"#;
    let info = r#"RuneSettbl_info = {
        [1] = {
            [RUNESETIDTBL.A] = { RuneSet_SlotList={RUNEIDTBL.a,0,0,0,RUNEIDTBL.b,0} },
            [RUNESETIDTBL.B] = { RuneSet_SlotList={RUNEIDTBL.missing,0,0,0,0,0} },
            [RUNESETIDTBL.C] = { RuneSet_SlotList={0,0,0,0,0,0} },
            [RUNESETIDTBL.X] = { RuneSet_SlotList={} }
        }
    }"#;
    let catalog = RuneCatalog::read(ids, Some(info)).unwrap();
    assert_eq!(catalog.limits()[&id(1)], RuneLimit::Official(2));
    assert_eq!(catalog.limits()[&id(2)], RuneLimit::LegacyFallback);
    assert_eq!(catalog.limits()[&id(3)], RuneLimit::Official(0));
    assert_eq!(catalog.limits()[&id(4)], RuneLimit::LegacyFallback);
    assert!(catalog.problems().contains_key(&id(2)));
    assert!(catalog.unknown_codes().contains("X"));
    let empty = LoadoutCatalog::read(&Default::default()).unwrap();
    assert!(matches!(
        catalog.validate(&empty, selection(4, 6, 12)),
        Err(RuneError::MissingProgram)
    ));
    assert!(matches!(
        catalog.validate(&empty, selection(5, 6, 12)),
        Err(RuneError::UnknownMonument)
    ));
}

#[test]
fn validated_rune_fallback_runs_original_effects_and_does_not_leak() {
    let ids = read("runesystemid.lua");
    let info = read("runeset_info.lua");
    let full = RuneCatalog::read(&ids, Some(&info)).unwrap();
    assert_eq!(full.limits()[&id(1260000)], RuneLimit::Official(4));
    assert_eq!(full.limits()[&id(1260007)], RuneLimit::Official(6));
    let programs = programs();
    assert!(matches!(
        full.validate(&programs, selection(1260000, 6, 12)),
        Err(RuneError::GroupLimit { maximum: 4, .. })
    ));
    let fallback = RuneCatalog::read(&ids, None).unwrap();
    assert!(matches!(
        fallback.validate(&programs, selection(1260000, 7, 12)),
        Err(RuneError::GroupLimit { maximum: 6, .. })
    ));
    let rune = fallback
        .validate(&programs, selection(1260000, 6, 12))
        .unwrap();
    assert_eq!(rune.limit(), RuneLimit::LegacyFallback);
    let jobs = JobCatalog::read(include_str!("../data/json/jobs.json")).unwrap();
    let buffs = buffs();
    let inputs = ContextInputs::default();
    let req = || CharacterEvaluation {
        gear: &[],
        stats: CharacterStatInputs {
            job_id: 4255,
            base: StatVector::default(),
            include_job_bonus: true,
        },
        jobs: &jobs,
        context_inputs: &inputs,
        learned_skill_order: None,
        selected_buffs: &[],
        traced: true,
    };
    let mut context = Context::default();
    let result = programs
        .evaluate_character_effects_with_rune(
            req(),
            &buffs,
            &AuxiliaryInputs::default(),
            rune,
            &mut context,
        )
        .unwrap();
    assert_eq!(context.get_values[&263], Value::Int(6));
    assert_eq!(context.get_values[&264], Value::Int(12));
    assert_eq!(context.slot_grades[&100], 6);
    assert_eq!(result.character.loadout.effects.invocations.len(), 1);
    assert_eq!(
        result.character.loadout.effects.invocations[0].item,
        1260000
    );
    let plain = programs
        .evaluate_character_effects(req(), &buffs, &AuxiliaryInputs::default(), &mut context)
        .unwrap();
    let mut fresh = Context::default();
    let expected = programs
        .evaluate_character_effects(req(), &buffs, &AuxiliaryInputs::default(), &mut fresh)
        .unwrap();
    assert_eq!(plain.effects.totals.len(), expected.effects.totals.len());
    for (left, right) in plain.effects.totals.iter().zip(&expected.effects.totals) {
        assert_eq!(left.key, right.key);
        assert_eq!(left.exact, right.exact);
        assert_eq!(left.contributions, right.contributions);
    }
    assert_eq!(plain.effects.flags, expected.effects.flags);
    assert_eq!(
        plain.effects.granted_skills,
        expected.effects.granted_skills
    );
    assert_eq!(plain.effects.used_skills, expected.effects.used_skills);
    assert_eq!(plain.effects.other, expected.effects.other);
    assert_eq!(context, fresh);
}

#[derive(Deserialize)]
struct Reference {
    limits: BTreeMap<u64, u8>,
    cases: Vec<Case>,
}
#[derive(Deserialize)]
struct Case {
    item: u64,
    groups: u8,
    refine: u8,
    fallback: bool,
    steps: Vec<Step>,
}
#[derive(Deserialize)]
struct Step {
    line: usize,
    kind: String,
    value: Json,
    #[serde(default)]
    scalars: Vec<(String, i128)>,
}

#[test]
#[ignore = "requires frozen rune reference"]
fn compare_frozen_limits_and_formula_state() {
    let reference: Reference =
        serde_json::from_slice(&std::fs::read("target/reference/runes.json").unwrap()).unwrap();
    let ids = read("runesystemid.lua");
    let info = read("runeset_info.lua");
    let full = RuneCatalog::read(&ids, Some(&info)).unwrap();
    let fallback = RuneCatalog::read(&ids, None).unwrap();
    assert_eq!(reference.limits.len(), 43);
    for (item, maximum) in reference.limits {
        assert_eq!(
            full.limits()[&id(item)],
            RuneLimit::Official(maximum),
            "rune {item}"
        );
    }
    let programs = programs();
    let jobs = JobCatalog::read(include_str!("../data/json/jobs.json")).unwrap();
    let buffs = buffs();
    assert_eq!(reference.cases.len(), 37);
    for case in reference.cases {
        let rune = if case.fallback { &fallback } else { &full }
            .validate(&programs, selection(case.item, case.groups, case.refine))
            .unwrap();
        let inputs = ContextInputs {
            get_values: [(11, Value::Int(275)), (12, Value::Int(60))].into(),
            ..Default::default()
        };
        let mut context = Context::default();
        let result = programs
            .evaluate_character_effects_with_rune(
                CharacterEvaluation {
                    gear: &[],
                    stats: CharacterStatInputs {
                        job_id: 4255,
                        base: StatVector::default(),
                        include_job_bonus: true,
                    },
                    jobs: &jobs,
                    context_inputs: &inputs,
                    learned_skill_order: None,
                    selected_buffs: &[],
                    traced: true,
                },
                &buffs,
                &AuxiliaryInputs::default(),
                rune,
                &mut context,
            )
            .unwrap();
        let report = &result.character.loadout.effects.reports[0];
        assert!(report.diagnostics.is_empty(), "item {}", case.item);
        assert_eq!(
            report.trace.len(),
            case.steps.len(),
            "item {} group {}",
            case.item,
            case.groups
        );
        for (actual, expected) in report.trace.iter().zip(&case.steps) {
            let (kind, value) = match &actual.value {
                TraceValue::Condition(v) => ("condition", json!(v)),
                TraceValue::Assignment(v) => ("assignment", json!(v)),
                TraceValue::Call(v) => ("call", json!(v)),
            };
            assert_eq!(
                (actual.line, kind, value),
                (
                    expected.line,
                    expected.kind.as_str(),
                    expected.value.clone()
                ),
                "rune {} groups {} refine {}",
                case.item,
                case.groups,
                case.refine
            );
            let scalars: Vec<_> = report
                .events
                .iter()
                .filter(|e| e.source.line == actual.line)
                .filter_map(|event| match &event.action {
                    EvaluatedAction::Modify(m) => {
                        let (unit, scale) = match m.unit {
                            Unit::Milliseconds => ("秒", 1),
                            Unit::Permille => ("%", 100),
                            Unit::Percent => ("%", 1000),
                            _ => ("", 1000),
                        };
                        Some((unit.to_owned(), m.numerator * scale / i128::from(m.divisor)))
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(
                scalars, expected.scalars,
                "rune {} group {} refine {} line {}",
                case.item, case.groups, case.refine, actual.line
            );
        }
    }
}
