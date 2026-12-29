use ro_core::damage::AttackKind;
use ro_core::eval::Value;
use ro_core::skill_formula::{Formula, FormulaContext, FormulaMode};
use ro_core::skill_rules::{compile_skill_formula, SkillRuleCatalog};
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
    assert_eq!(catalog.len(), 256);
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
