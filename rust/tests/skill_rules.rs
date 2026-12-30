use ro_core::damage::AttackKind;
use ro_core::eval::Value;
use ro_core::skill_formula::{Formula, FormulaContext, FormulaMode};
use ro_core::skill_rules::{compile_skill_formula, FormulaSource, SegmentLabel, SkillRuleCatalog};
use ro_core::{Id, SkillId};
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU32;

fn id(id: u32) -> SkillId {
    SkillId(Id::Official(NonZeroU32::new(id).unwrap()))
}
#[test]
fn formulas_and_catalog_edit_contract() {
    let raw = std::fs::read("../data/skillneme.csv").unwrap();
    let catalog = SkillRuleCatalog::read_csv(&raw).unwrap();
    assert_eq!(catalog.len(), 223);
    let incomplete = catalog.incomplete_source_ids().collect::<Vec<_>>();
    assert_eq!(incomplete.len(), 33);
    assert_eq!(
        incomplete
            .iter()
            .filter(|(_, gap)| gap.missing_max_level && gap.missing_main_formula)
            .count(),
        27
    );
    assert_eq!(
        incomplete
            .iter()
            .filter(|(_, gap)| gap.missing_max_level && !gap.missing_main_formula)
            .count(),
        6
    );
    assert!(incomplete
        .iter()
        .all(|(n, _)| catalog.get(&id(*n)).is_none()));
    let learned = HashMap::from([(5449, 4), (376, 5)]);
    let used = HashSet::from([378, 425]);
    let ctx = FormulaContext {
        variables: HashMap::from([
            ("Sklv".to_owned(), Value::Int(3)),
            ("SLV".to_owned(), Value::Int(3)),
            ("BaseLv".to_owned(), Value::Int(275)),
            ("total_STR".to_owned(), Value::Int(120)),
            ("total_INT".to_owned(), Value::Int(99)),
            ("MHP".to_owned(), Value::Int(180000)),
            ("MHP_NOW".to_owned(), Value::Int(123456)),
            ("total_PATK".to_owned(), Value::Float(52.0)),
            ("total_SRL".to_owned(), Value::Int(15)),
            ("total_DEX".to_owned(), Value::Int(120)),
            ("total_AGI".to_owned(), Value::Int(100)),
            ("total_POW".to_owned(), Value::Int(100)),
        ]),
        learned: &learned,
        used: &used,
        weapon_class: 1,
        target_size: 2,
    };
    let f =
        compile_skill_formula("floor(5/2)*100+size(1,2,3)+WPon(1|2)10:0+GSklv(5449)+GUSklv(378)")
            .unwrap();
    assert_eq!(f.number(&ctx, FormulaMode::Main).unwrap(), 218.0);
    assert_eq!(
        Formula::compile("1/2")
            .unwrap()
            .number(&ctx, FormulaMode::Main)
            .unwrap(),
        0.5
    );
    for bad in [
        "__import__(1)",
        "foo.bar",
        "1<2",
        "total_NOT_A_STAT",
        "GSklv( 12 )",
    ] {
        assert!(compile_skill_formula(bad).is_err(), "{bad}");
    }
    let a = id(379);
    let b = id(14);
    let unrelated = catalog.get(&b).unwrap().plan(&b, &ctx, 7, 3, None).unwrap();
    let mut spec = catalog.get(&a).unwrap().spec().clone();
    spec.formula = "MHP_NOW/3 + total_INT*7 + Sklv".into();
    spec.hits = "1".into();
    spec.special_formula = None;
    spec.special_buffs.clear();
    spec.special_races.clear();
    let modified = catalog.with_rule(a.clone(), spec.clone()).unwrap();
    let planned = modified
        .get(&a)
        .unwrap()
        .plan(&a, &ctx, 7, 3, None)
        .unwrap();
    assert_eq!(
        planned.segments[0].input.formula_result,
        123456.0 / 3.0 + 99.0 * 7.0 + 3.0
    );
    let custom = SkillId(Id::Custom(123456));
    let modified = modified.with_rule(custom.clone(), spec.clone()).unwrap();
    let planned = modified
        .get(&custom)
        .unwrap()
        .plan(&custom, &ctx, 7, 3, None)
        .unwrap();
    assert_eq!(planned.skill, custom);
    assert_eq!(planned.segments[0].input.skill_id, None);
    let modified = modified.without_rule(&a).without_rule(&custom);
    assert!(modified.get(&a).is_none());
    assert!(modified.get(&custom).is_none());
    assert!(catalog.get(&a).is_some());
    let after = modified
        .get(&b)
        .unwrap()
        .plan(&b, &ctx, 7, 3, None)
        .unwrap();
    assert_eq!(after.segments.len(), unrelated.segments.len());
    for (a, b) in after.segments.iter().zip(&unrelated.segments) {
        assert_eq!(a.input.formula_result, b.input.formula_result);
        assert_eq!(a.input.skill_hits, b.input.skill_hits);
        assert_eq!(a.input.kind, AttackKind::Magic);
    }
    spec.formula = "unknown_variable+1".into();
    assert!(modified.with_rule(id(379), spec).is_err());
}

// The frozen Python ro_core.py:8007–8018, 8118–8126 incorrectly
// requires a main special formula to enable combo-only specials. Assert the
// actual source CSV formulas and activation semantics, not the old oracle.
#[test]
fn combo_only_specials_follow_used_skill_without_changing_main() {
    let catalog = SkillRuleCatalog::read_csv(include_bytes!("../../data/skillneme.csv")).unwrap();
    let learned = HashMap::from([(5232, 5), (5235, 5), (5316, 5)]);
    let cases = [
        (
            5235,
            5232,
            3,
            4600.0,
            8500.0,
            17000.0,
            -2,
            SegmentLabel::SplitCombo,
            2,
        ),
        (
            5316,
            5316,
            0,
            11500.0,
            30100.0,
            37100.0,
            1,
            SegmentLabel::Combo,
            1,
        ),
    ];
    for (skill, buff, element, main, combo, special, hits, label, rounds) in cases {
        let skill = id(skill);
        let rule = catalog.get(&skill).unwrap();
        assert!(rule.spec().special_formula.is_none());
        assert_eq!(rule.spec().special_buffs, vec![buff]);
        assert!(rule
            .spec()
            .combo
            .as_ref()
            .unwrap()
            .special_formula
            .is_some());
        // Learning the trigger is not using it; an unrelated used skill also
        // must not activate the special formula.
        for (used, expected, source) in [
            (HashSet::new(), combo, FormulaSource::Combo),
            (HashSet::from([1]), combo, FormulaSource::Combo),
            (HashSet::from([buff]), special, FormulaSource::SpecialCombo),
        ] {
            let ctx = FormulaContext {
                variables: HashMap::from([
                    ("Sklv".into(), Value::Int(5)),
                    ("BaseLv".into(), Value::Int(200)),
                    ("total_SPL".into(), Value::Int(100)),
                    ("total_CON".into(), Value::Int(100)),
                ]),
                learned: &learned,
                used: &used,
                weapon_class: 1,
                target_size: 1,
            };
            let override_formula = compile_skill_formula("123").unwrap();
            for (overridden, main_value, main_source) in [
                (None, main, FormulaSource::Catalog),
                (Some(&override_formula), 123.0, FormulaSource::Override),
            ] {
                let plan = rule.plan(&skill, &ctx, 7, element, overridden).unwrap();
                assert_eq!(plan.segments.len(), rounds + 1);
                assert_eq!(plan.segments[0].label, SegmentLabel::Main);
                assert_eq!(plan.segments[0].source, main_source);
                assert_eq!(plan.segments[0].input.formula_result, main_value);
                for (i, segment) in plan.segments[1..].iter().enumerate() {
                    assert_eq!(segment.source, source);
                    assert_eq!(segment.label, label);
                    assert_eq!(segment.round, i as u32 + 1);
                    assert_eq!(segment.input.formula_result, expected);
                    assert_eq!(segment.input.skill_hits, hits);
                    assert_eq!(segment.input.attack_element, element);
                }
            }
        }
    }
}

#[test]
fn special_formula_activation_is_independent_of_critical_and_override() {
    let catalog = SkillRuleCatalog::read_csv(include_bytes!("../../data/skillneme.csv")).unwrap();
    let skill = id(5235);
    let mut spec = catalog.get(&skill).unwrap().spec().clone();
    spec.formula = "100".into();
    spec.special_formula = Some("200".into());
    spec.combo.as_mut().unwrap().formula = "300".into();
    spec.combo.as_mut().unwrap().special_formula = Some("400".into());
    spec.special_races = vec![7];
    spec.critical_formula = Some("0.25".into());
    spec.special_critical = Some(0.75);
    let learned = HashMap::new();
    let override_formula = compile_skill_formula("123").unwrap();
    // Check neither trigger, race alone, buff alone, and the global 444
    // critical override. A custom main formula never disables the combo.
    for (race, used, active, critical) in [
        (1, HashSet::new(), false, 0.25),
        (7, HashSet::new(), true, 0.25),
        (1, HashSet::from([5232]), true, 0.75),
        (7, HashSet::from([5232, 444]), true, 0.5),
    ] {
        let ctx = FormulaContext {
            variables: HashMap::from([("Sklv".into(), Value::Int(5))]),
            learned: &learned,
            used: &used,
            weapon_class: 1,
            target_size: 1,
        };
        // Both optional formulas are evaluated independently, including
        // custom rules where either one may be omitted.
        for (main_special, combo_special) in
            [(true, true), (true, false), (false, true), (false, false)]
        {
            let mut variant = spec.clone();
            if !main_special {
                variant.special_formula = None;
            }
            if !combo_special {
                variant.combo.as_mut().unwrap().special_formula = None;
            }
            let rule = ro_core::skill_rules::SkillRule::compile(variant).unwrap();
            for (overridden, main, source) in [
                (
                    None,
                    if active && main_special { 200.0 } else { 100.0 },
                    if active && main_special {
                        FormulaSource::Special
                    } else {
                        FormulaSource::Catalog
                    },
                ),
                (Some(&override_formula), 123.0, FormulaSource::Override),
            ] {
                let plan = rule.plan(&skill, &ctx, race, 3, overridden).unwrap();
                assert_eq!(plan.segments[0].source, source);
                assert_eq!(plan.segments[0].input.formula_result, main);
                for segment in &plan.segments[1..] {
                    assert_eq!(
                        segment.source,
                        if active && combo_special {
                            FormulaSource::SpecialCombo
                        } else {
                            FormulaSource::Combo
                        }
                    );
                    assert_eq!(
                        segment.input.formula_result,
                        if active && combo_special {
                            400.0
                        } else {
                            300.0
                        }
                    );
                }
                assert!(plan
                    .segments
                    .iter()
                    .all(|s| s.input.critical_hit == critical));
            }
        }
    }
}

#[test]
fn special_formula_without_source_trigger_is_not_guessed() {
    let catalog = SkillRuleCatalog::read_csv(include_bytes!("../../data/skillneme.csv")).unwrap();
    let skill = id(2336);
    let rule = catalog.get(&skill).unwrap();
    assert!(rule.spec().special_formula.is_some());
    assert!(rule.spec().special_buffs.is_empty());
    assert!(rule.spec().special_races.is_empty());
    let learned = HashMap::from([(2336, 10)]);
    let used = HashSet::from([2336]);
    let ctx = FormulaContext {
        variables: HashMap::from([
            ("Sklv".into(), Value::Int(10)),
            ("BaseLv".into(), Value::Int(200)),
        ]),
        learned: &learned,
        used: &used,
        weapon_class: 1,
        target_size: 1,
    };
    for race in 0..10 {
        let plan = rule.plan(&skill, &ctx, race, 0, None).unwrap();
        assert_eq!(plan.segments[0].source, FormulaSource::Catalog);
        assert_eq!(plan.segments[0].input.formula_result, 3000.0);
    }
}

#[derive(serde::Deserialize)]
struct FormulaCase {
    name: String,
    formula: String,
    mode: String,
    profile: usize,
    weapon: u32,
    size: u32,
    learned: HashMap<u32, i128>,
    used: HashSet<u32>,
    expected: serde_json::Value,
}
#[derive(serde::Deserialize)]
struct FormulaReference {
    profiles: Vec<HashMap<String, serde_json::Value>>,
    cases: Vec<FormulaCase>,
}
fn number_value(n: &serde_json::Value) -> Value {
    if let Some(i) = n.as_i64() {
        Value::Int(i as i128)
    } else if let Some(b) = n.as_bool() {
        Value::Bool(b)
    } else {
        Value::Float(n.as_f64().expect("numeric reference variable"))
    }
}
#[test]
#[ignore = "requires frozen skill formula census"]
fn frozen_formula_census() {
    let reference: FormulaReference =
        serde_json::from_slice(&std::fs::read("target/reference/skill-formulas.json").unwrap())
            .unwrap();
    assert_eq!(reference.cases.len(), 6987);
    let profiles = reference
        .profiles
        .iter()
        .map(|p| {
            p.iter()
                .map(|(k, v)| (k.clone(), number_value(v)))
                .collect::<HashMap<_, _>>()
        })
        .collect::<Vec<_>>();
    let mut cache = HashMap::new();
    let mut rejected = 0;
    for case in reference.cases {
        let source = if case.mode == "hits" {
            case.formula.replace('/', "//")
        } else {
            case.formula
        };
        let formula = cache
            .entry(source.clone())
            .or_insert_with(|| Formula::compile(&source));
        let ctx = FormulaContext {
            variables: profiles[case.profile].clone(),
            learned: &case.learned,
            used: &case.used,
            weapon_class: case.weapon,
            target_size: case.size,
        };
        let result = formula.as_ref().map_err(Clone::clone).and_then(|formula| {
            formula.evaluate(
                &ctx,
                if case.mode == "direct" {
                    FormulaMode::Direct
                } else {
                    FormulaMode::Main
                },
            )
        });
        if case.expected.is_null() {
            assert!(result.is_err(), "{} should reject", case.name);
            rejected += 1;
            continue;
        }
        let actual = result.unwrap_or_else(|e| panic!("{}: {e}", case.name));
        if case.mode == "hits" {
            assert_eq!(
                actual.integer().unwrap(),
                i128::from(case.expected.as_i64().unwrap()),
                "{}",
                case.name
            );
        } else {
            match (actual, number_value(&case.expected)) {
                (Value::Int(a), Value::Int(b)) => assert_eq!(a, b, "{}", case.name),
                (Value::Float(a), Value::Float(b)) => assert!(
                    (a - b).abs() <= 1e-11_f64.max(b.abs() * 1e-12),
                    "{}: {a} != {b}",
                    case.name
                ),
                (Value::Bool(a), Value::Bool(b)) => assert_eq!(a, b, "{}", case.name),
                (a, b) => panic!("{}: numeric kind/value {a:?} != {b:?}", case.name),
            }
        }
    }
    assert_eq!(rejected, 23);
}

#[test]
fn incomplete_source_rows_cannot_be_compiled_or_executed_until_explicit_override() {
    let csv = b"ID,attack_type,Slv,Calculation\n10,magic,,100\n11,physical,5,\n12,physical,,\n13,magic,1,0\n14,,,\n";
    let rules = SkillRuleCatalog::read_csv(csv).unwrap();
    assert_eq!(rules.len(), 1);
    assert!(rules.get(&id(13)).is_some());
    assert_eq!(rules.incomplete_source_ids().count(), 3);
    for n in [10, 11, 12] {
        let key = id(n);
        let missing = rules.source_gap(&key).unwrap();
        assert_eq!(missing.missing_max_level, n != 11);
        assert_eq!(missing.missing_main_formula, n != 10);
        assert!(rules.contains_source_rule(&key));
        assert!(rules.get(&key).is_none());
        let mut spec = rules.source_draft(&key).unwrap().clone();
        assert!(rules.with_rule(key.clone(), spec.clone()).is_err());
        spec.max_level = 7;
        spec.formula = "100*Sklv".into();
        let override_rules = rules.with_rule(key.clone(), spec).unwrap();
        assert_eq!(override_rules.get(&key).unwrap().spec().max_level, 7);
        assert_eq!(override_rules.source_gap(&key), Some(missing));
        assert!(override_rules.without_rule(&key).get(&key).is_none());
        assert!(rules.get(&key).is_none());
    }
    assert!(!rules.contains_source_rule(&id(14)));
    assert!(
        SkillRuleCatalog::read_csv(b"ID,attack_type,Slv,Calculation\n10,magic,0,100\n").is_err()
    );
    assert!(SkillRuleCatalog::read_csv(
        b"ID,attack_type,Slv,Calculation\n10,magic,,100\n10,magic,1,100\n"
    )
    .is_err());
}

/// Actual observations are independent of the frozen Python oracle. Compare
/// normalized damage ratios only: the recording does not encode every
/// calculation input. The exact source formulas and trigger behavior retain
/// their existing strict contract; tiny observed rounding is not an oracle
/// tolerance and is never used to modify a formula.
#[test]
fn crimson_arrow_real_recording_ratios_and_formula() {
    let observed: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/crimson_arrow_rrf.json")).unwrap();
    let cases = observed["cases"].as_array().unwrap();
    let catalog = SkillRuleCatalog::read_csv(include_bytes!("../../data/skillneme.csv")).unwrap();
    let skill = id(observed["skill_id"].as_u64().unwrap() as u32);
    let trigger = observed["trigger_id"].as_u64().unwrap() as u32;
    let rule = catalog.get(&skill).unwrap();
    let base_initial = cases[0]["initial"].as_i64().unwrap() as i128;
    let base_explosion = cases[0]["explosion_total"].as_i64().unwrap() as i128;
    for row in cases {
        let climax = row["climax_level"].as_u64().unwrap();
        let learned = HashMap::from([(5235, 5), (trigger, 5)]);
        let used = if climax != 0 {
            HashSet::from([trigger])
        } else {
            HashSet::new()
        };
        let ctx = FormulaContext {
            variables: HashMap::from([
                (
                    "Sklv".into(),
                    Value::Int(observed["skill_level"].as_i64().unwrap() as i128),
                ),
                (
                    "BaseLv".into(),
                    Value::Int(observed["base_level"].as_i64().unwrap() as i128),
                ),
                (
                    "total_SPL".into(),
                    Value::Int(observed["total_spl"].as_i64().unwrap() as i128),
                ),
            ]),
            learned: &learned,
            used: &used,
            weapon_class: 23,
            target_size: 1,
        };
        let plan = rule.plan(&skill, &ctx, 7, 3, None).unwrap();
        assert_eq!(plan.segments.len(), 3);
        assert_eq!(plan.segments[0].input.skill_hits, 1);
        assert_eq!(plan.segments[0].input.formula_result.floor(), 6835.0);
        let expected = if climax > 0 { 24968.0 } else { 12484.0 };
        for segment in &plan.segments[1..] {
            assert_eq!(segment.label, SegmentLabel::SplitCombo);
            assert_eq!(segment.input.skill_hits, -2);
            assert_eq!(segment.input.formula_result.floor(), expected);
            assert_eq!(
                segment.source,
                if climax > 0 {
                    FormulaSource::SpecialCombo
                } else {
                    FormulaSource::Combo
                }
            );
        }
        let factor = 100 + row["enchant_percent"].as_i64().unwrap() as i128;
        let initial = row["initial"].as_i64().unwrap() as i128;
        let explosion = row["explosion_total"].as_i64().unwrap() as i128;
        // Exact measured integer ratios; observed rounding differs by only
        // a few points. Bounds here are specific to this measured fixture,
        // not a threshold for existing deterministic calculations.
        assert!((initial * 100 - base_initial * factor).abs() <= 100);
        let double = if climax > 0 { 2 } else { 1 };
        assert!((explosion * 100 - base_explosion * factor * double).abs() <= 400);
        assert!((base_initial * 12484 - base_explosion * 6835).abs() < base_explosion);
    }
}
