use ro_core::aggregation::{aggregate, AggregatedEffects};
use ro_core::attack::{calculate_attack_base, weapon_refinement, AttackInputs, BattleTarget};
use ro_core::combat_tables::CombatTables;
use ro_core::effects::{DefenseKind, Direction, Flag, Metric, SelectorKind, Sign, Unit};
use ro_core::eval::{Context, ContextInputs};
use ro_core::execute::{EvaluatedAction, Event, Report, ResolvedModifier, ResolvedTarget, Source};
use ro_core::loadout::LoadoutCatalog;
use ro_core::stats::{CharacterStatInputs, JobCatalog, StatVector};
use ro_core::{Equipment, Id, ItemId};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU64;
use std::sync::LazyLock;
static TABLES: LazyLock<CombatTables> =
    LazyLock::new(|| CombatTables::read(include_str!("../data/json/combat_tables.json")).unwrap());

#[derive(Deserialize)]
struct Term {
    kind: String,
    param: Option<u32>,
    selector: Option<String>,
    index: Option<u32>,
    percent: bool,
    tenths: i128,
}

#[derive(Deserialize)]
struct Case {
    inputs: AttackInputs,
    used: HashSet<u32>,
    terms: Vec<Term>,
    perfect_size: bool,
    expected: Value,
}

impl Case {
    fn effects(&self) -> AggregatedEffects {
        let source = Source {
            origin: ro_core::effects::EffectOrigin::Item(NonZeroU64::MIN),
            line: 1,
            source: "frozen Stage17 projection".into(),
        };
        let mut events = self
            .terms
            .iter()
            .map(|term| {
                let metric = match term.kind.as_str() {
                    "param" => Metric::Parameter(term.param.unwrap()),
                    "ammo" => Metric::AmmoAtk,
                    "cannonball" => Metric::CannonballAtk,
                    "def" => Metric::Ignore(DefenseKind::PhysicalDefense),
                    "mdef" => Metric::Ignore(DefenseKind::MagicDefense),
                    "res" => Metric::Ignore(DefenseKind::PhysicalResistance),
                    "mres" => Metric::Ignore(DefenseKind::MagicResistance),
                    "race_cri" => Metric::RaceCritical,
                    _ => panic!("unknown reference metric"),
                };
                let (target, direction) = match term.selector.as_deref() {
                    Some(kind) => (
                        ResolvedTarget::Selected(
                            match kind {
                                "race" => SelectorKind::Race,
                                "class" => SelectorKind::Class,
                                _ => panic!("unknown selector"),
                            },
                            term.index.unwrap(),
                        ),
                        Direction::Outgoing,
                    ),
                    None => (ResolvedTarget::Global, Direction::Neutral),
                };
                let (unit, numerator, divisor) = if term.percent {
                    assert_eq!(term.tenths % 10, 0);
                    (Unit::Percent, term.tenths / 10, 1)
                } else if term.tenths % 10 == 0 {
                    (Unit::Flat, term.tenths / 10, 1)
                } else {
                    (Unit::TenthsExact, term.tenths, 10)
                };
                Event {
                    source: source.clone(),
                    action: EvaluatedAction::Modify(ResolvedModifier {
                        metric,
                        target,
                        direction,
                        unit,
                        sign: if numerator < 0 {
                            Sign::Subtract
                        } else {
                            Sign::Add
                        },
                        raw_value: numerator.abs(),
                        numerator,
                        divisor,
                    }),
                }
            })
            .collect::<Vec<_>>();
        if self.perfect_size {
            events.push(Event {
                source,
                action: EvaluatedAction::Flag(Flag::PerfectSizeModifier),
            });
        }
        aggregate(&[Report {
            events,
            ..Report::default()
        }])
        .unwrap()
    }

    fn check(
        &self,
        name: &str,
        inputs: AttackInputs,
        effects: &AggregatedEffects,
        used: &HashSet<u32>,
    ) {
        let actual = calculate_attack_base(&TABLES, inputs, effects, used)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_json(&serde_json::to_value(actual).unwrap(), &self.expected, name);
    }
}

fn assert_json(actual: &Value, expected: &Value, path: &str) {
    match (actual, expected) {
        (Value::Object(a), Value::Object(b)) => {
            assert_eq!(
                a.keys().collect::<Vec<_>>(),
                b.keys().collect::<Vec<_>>(),
                "{path}: fields"
            );
            for (key, expected) in b {
                assert_json(&a[key], expected, &format!("{path}.{key}"));
            }
        }
        (Value::Number(a), Value::Number(b)) => {
            // Integer stages are exact; float stages permit only representation
            // error. No tolerance applies to a rounded integer result.
            if let Some(a) = a.as_i64() {
                assert_eq!(
                    Some(a),
                    b.as_i64()
                        .or_else(|| b.as_f64().filter(|n| n.fract() == 0.0).map(|n| n as i64)),
                    "{path}"
                );
            } else {
                let a = a.as_f64().unwrap();
                let b = b.as_f64().unwrap();
                assert!(
                    (a - b).abs() <= 1e-10_f64.max(b.abs() * 1e-12),
                    "{path}: {a} != {b}"
                );
            }
        }
        _ => assert_eq!(actual, expected, "{path}"),
    }
}

#[derive(Deserialize)]
struct NamedCase {
    name: String,
    case: Case,
}

#[derive(Deserialize)]
struct Gear {
    slot: u16,
    item: u64,
    cards: Vec<u64>,
    refine: u8,
    grade: u8,
}

#[derive(Deserialize)]
struct Integrated {
    name: String,
    base: StatVector,
    gear: Vec<Gear>,
    case: Case,
}

#[derive(Deserialize)]
struct Reference {
    refines: Vec<(u32, i32, u32, f64, i64, i64, i64)>,
    elements: Vec<(u32, u32, u32, u16)>,
    sizes: Vec<(u32, u32, f64)>,
    cases: Vec<NamedCase>,
    blocks: HashMap<u64, String>,
    integrated: Vec<Integrated>,
}

fn item(value: u64) -> ItemId {
    ItemId(Id::Official(NonZeroU64::new(value).unwrap()))
}

#[test]
#[ignore = "requires frozen Python Stage17 base attack export"]
fn frozen_base_attack() {
    let reference: Reference =
        serde_json::from_slice(&std::fs::read("target/reference/attack.json").unwrap()).unwrap();
    assert_eq!(reference.refines.len(), 7 * 22 * 6);
    assert_eq!(reference.elements.len(), 400);
    assert_eq!(reference.sizes.len(), 100);
    for (level, refine, grade, attack, trait_attack, variance, variance_min) in reference.refines {
        let actual = weapon_refinement(&TABLES, level, refine, grade);
        assert!(
            (actual.attack - attack).abs() <= 1e-12,
            "refine {level}/{refine}/{grade} attack: {} != {attack}",
            actual.attack
        );
        assert_eq!(
            (actual.trait_attack, actual.variance, actual.variance_min),
            (trait_attack, variance, variance_min),
            "refine {level}/{refine}/{grade}"
        );
    }
    for (attacker, defender, level, percent) in reference.elements {
        assert_eq!(
            TABLES.element_percent(attacker, defender, level).unwrap(),
            percent
        );
    }
    for (weapon, size, penalty) in reference.sizes {
        assert_eq!(TABLES.size_multiplier(weapon, size), penalty);
    }
    assert_eq!(reference.cases.len(), 327);
    for NamedCase { name, case } in reference.cases {
        case.check(&name, case.inputs, &case.effects(), &case.used);
    }
    assert_eq!(reference.integrated.len(), 6);
    let catalog = LoadoutCatalog::read(&reference.blocks).unwrap();
    let jobs = JobCatalog::read(include_str!("../data/json/jobs.json")).unwrap();
    let mut context = Context::default();
    for fixture in reference.integrated {
        let gear = fixture
            .gear
            .iter()
            .map(|g| Equipment {
                slot: g.slot,
                item: item(g.item),
                cards: g.cards.iter().map(|&id| Some(item(id))).collect(),
                enchants: vec![],
                refine: g.refine,
                grade: g.grade,
            })
            .collect::<Vec<_>>();
        let result = catalog
            .evaluate_character_stats(
                &gear,
                CharacterStatInputs {
                    job_id: 4254,
                    base: fixture.base,
                    include_job_bonus: true,
                },
                &jobs,
                &ContextInputs::default(),
                &mut context,
                false,
            )
            .unwrap();
        let case = fixture.case;
        let inputs = AttackInputs::from_context(
            case.inputs.base_level,
            result.final_stats.total,
            &context,
            case.inputs.target,
            case.inputs.attack_element,
            case.inputs.bypass,
        )
        .unwrap();
        assert_eq!(
            inputs.right, case.inputs.right,
            "{} right metadata",
            fixture.name
        );
        assert_eq!(
            inputs.left, case.inputs.left,
            "{} left metadata",
            fixture.name
        );
        assert_eq!(
            inputs.stats, case.inputs.stats,
            "{} stats ingress",
            fixture.name
        );
        let effects = aggregate(&result.loadout.effects.reports).unwrap();
        case.check(&fixture.name, inputs, &effects, &context.used_skills);
    }
}

#[test]
#[ignore = "real legacy input uses frozen reference's stage projection; not Rust adapter"]
fn frozen_real_attack_projection() {
    let real: Value =
        serde_json::from_slice(&std::fs::read("target/reference/real-builds.json").unwrap())
            .unwrap();
    let mut count = 0;
    for row in real["cases"].as_array().unwrap() {
        if row["outcome"] != "calculated" {
            assert!(row.get("attack_base_projection").is_none());
            continue;
        }
        let case: Case = serde_json::from_str(&row["attack_base_projection"].to_string()).unwrap();
        case.check(
            row["case"].as_str().unwrap(),
            case.inputs,
            &case.effects(),
            &case.used,
        );
        count += 1;
    }
    assert_eq!(count, 40);
}

#[test]
fn combat_table_rejects_non_elements() {
    for (attacker, defender, level) in [(10, 0, 1), (0, 999, 1), (0, 0, 0), (0, 0, 5)] {
        assert!(TABLES.element_percent(attacker, defender, level).is_err());
    }
    assert_eq!(TABLES.size_multiplier(99, 99), 1.0);
}

#[test]
fn monster_catalog_projection_preserves_raw_luck_and_defense_stages() {
    let monster: ro_core::monster::Monster = serde_json::from_value(serde_json::json!({
        "monster_id": 1, "name": "fixture", "level": 275, "element_id": 3, "element_lv": 4,
        "size_id": 2, "race_id": 7, "class_id": 1, "def_before": 123, "mdef_before": 45,
        "def_after": 456, "mdef_after": 789, "res": 529, "mres": 378,
        "monster_f_atk": 0, "monster_c_atk": 0, "monster_f_matk": 0, "monster_c_matk": 0,
        "monster_LUK": 530,
    }))
    .unwrap();
    let target = BattleTarget::try_from(&monster).unwrap();
    assert_eq!(
        (
            target.race,
            target.class,
            target.size,
            target.element,
            target.element_level
        ),
        (7, 1, 2, 3, 4)
    );
    assert_eq!(
        (
            target.defc,
            target.def,
            target.mdef,
            target.res,
            target.mres,
            target.luk
        ),
        (123.0, 456.0, 789.0, 529.0, 378.0, 53.0)
    );
}

#[test]
fn external_combat_data_replace_and_validation() {
    let source = include_str!("../data/json/combat_tables.json");
    let original = CombatTables::read(source).unwrap();
    let mut data: Value = serde_json::from_str(source).unwrap();
    let row = data["size"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|r| r["weapon_class"] == 1)
        .unwrap();
    row["percent"][2] = serde_json::json!(90);
    data["refinement"]["grades"][1]["attack_per_refine"] = serde_json::json!(9.5);
    let replaced = CombatTables::read(&data.to_string()).unwrap();
    assert_eq!(original.size_multiplier(1, 2), 0.5);
    assert_eq!(replaced.size_multiplier(1, 2), 0.9);
    assert_eq!(weapon_refinement(&replaced, 5, 10, 1).attack, 95.0);
    // Other weapons and grades, all element rows and the old instance remain
    // unchanged. No formula code change or mutable shared state is needed.
    assert_eq!(
        original.size_multiplier(2, 2),
        replaced.size_multiplier(2, 2)
    );
    assert_eq!(
        weapon_refinement(&original, 5, 10, 2),
        weapon_refinement(&replaced, 5, 10, 2)
    );
    for level in 1..=4 {
        for a in 0..10 {
            for d in 0..10 {
                assert_eq!(
                    original.element_percent(a, d, level),
                    replaced.element_percent(a, d, level)
                );
            }
        }
    }
    data["size"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"weapon_class":1,"percent":[1,2,3]}));
    assert!(CombatTables::read(&data.to_string()).is_err());
    let mut data: Value = serde_json::from_str(source).unwrap();
    data["schema_version"] = serde_json::json!(99);
    assert!(CombatTables::read(&data.to_string()).is_err());
    let mut data: Value = serde_json::from_str(source).unwrap();
    data["element"].as_array_mut().unwrap().pop();
    assert!(CombatTables::read(&data.to_string()).is_err());
}
