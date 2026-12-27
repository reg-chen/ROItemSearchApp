use ro_core::aggregation::{aggregate, AggregatedEffects};
use ro_core::attack::{AttackBase, AttackInputs};
use ro_core::combat_tables::CombatTables;
use ro_core::damage::{calculate_damage_segment, SkillSegmentInput, SpecialDamage, TargetDamage};
use ro_core::effects::{DamageKind, Direction, Metric, SelectorKind, Sign, Unit};
use ro_core::execute::{EvaluatedAction, Event, Report, ResolvedModifier, ResolvedTarget, Source};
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
    selector: Option<String>,
    index: Option<u32>,
    percent: bool,
    tenths: i128,
}

#[derive(Deserialize)]
struct Segment {
    skill: SkillSegmentInput,
    target_damage: TargetDamage,
    special: SpecialDamage,
    terms: Vec<Term>,
    enabled: HashMap<u32, i128>,
    used: HashSet<u32>,
    expected: Value,
}

impl Segment {
    fn effects(&self) -> AggregatedEffects {
        let events = self
            .terms
            .iter()
            .enumerate()
            .map(|(line, term)| {
                use DamageKind as D;
                let metric = Metric::Damage(match term.kind.as_str() {
                    "physical" => D::Physical,
                    "magical" => D::Magical,
                    "magic_attack_element" => D::MagicAttackElement,
                    "melee" => D::Melee,
                    "ranged" => D::Ranged,
                    "hit" => D::Hit,
                    "critical" => D::Critical,
                    "bow" => D::Bow,
                    "specific_monster_physical" => D::SpecificMonsterPhysical,
                    "specific_monster_magical" => D::SpecificMonsterMagical,
                    "skill_equipment" => D::SkillEquipment,
                    "skill_passive" => D::SkillPassive,
                    "mastery_atk" | "kamui_atk" => D::Any,
                    _ => panic!("unknown reference effect {}", term.kind),
                });
                let metric = match term.kind.as_str() {
                    "mastery_atk" => Metric::MasteryAtk,
                    "kamui_atk" => Metric::KamuiAtk,
                    _ => metric,
                };
                let target = match term.selector.as_deref() {
                    Some(kind) => ResolvedTarget::Selected(
                        match kind {
                            "size" => SelectorKind::Size,
                            "race" => SelectorKind::Race,
                            "class" => SelectorKind::Class,
                            "element" => SelectorKind::Element,
                            "skill" => SelectorKind::Skill,
                            _ => panic!("unknown reference selector"),
                        },
                        term.index.unwrap(),
                    ),
                    None => ResolvedTarget::Global,
                };
                let (unit, numerator, divisor) = if term.percent {
                    if term.tenths % 10 == 0 {
                        (Unit::Percent, term.tenths / 10, 1)
                    } else {
                        (Unit::Permille, term.tenths, 1)
                    }
                } else if term.tenths % 10 == 0 {
                    (Unit::Flat, term.tenths / 10, 1)
                } else {
                    (Unit::TenthsExact, term.tenths, 10)
                };
                Event {
                    source: Source {
                        item: NonZeroU64::MIN,
                        line: line + 1,
                        source: "frozen segment projection".into(),
                    },
                    action: EvaluatedAction::Modify(ResolvedModifier {
                        metric,
                        target,
                        direction: if term.percent {
                            Direction::Outgoing
                        } else {
                            Direction::Neutral
                        },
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
            .collect();
        aggregate(&[Report {
            events,
            ..Report::default()
        }])
        .unwrap()
    }

    fn check(&self, name: &str, inputs: AttackInputs, base: &AttackBase) -> usize {
        let actual = calculate_damage_segment(
            &TABLES,
            inputs,
            base,
            &self.effects(),
            self.skill,
            self.target_damage,
            self.special,
            &self.enabled,
            &self.used,
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"));
        let actual = serde_json::to_value(actual).unwrap();
        // Stage-by-stage traversal uses original order, stops at first mismatch,
        // and demands exact rounded results (tolerance only on unrounded floats).
        for key in [
            "skill_result",
            "steps",
            "damage_by_hit_min",
            "damage_by_hit",
            "total_damage_min",
            "total_damage",
            "times",
        ] {
            compare(
                &actual[key],
                &self.expected[key],
                &format!("{name}.{key}"),
                false,
            );
        }
        self.expected["steps"].as_array().unwrap().len()
    }
}
fn compare(a: &Value, b: &Value, path: &str, rounded: bool) {
    match (a, b) {
        (Value::Object(a), Value::Object(b)) => {
            assert_eq!(
                a.keys().collect::<Vec<_>>(),
                b.keys().collect::<Vec<_>>(),
                "{path}: fields"
            );
            let op = a.get("operation").and_then(Value::as_str);
            let rounded = op.map_or(rounded, |op| !matches!(op, "add" | "subtract"));
            for key in a.keys() {
                compare(
                    &a[key],
                    &b[key],
                    &format!("{path}.{key}"),
                    matches!(key.as_str(), "after" | "max" | "min") && rounded,
                );
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{path}: length");
            for (i, (a, b)) in a.iter().zip(b).enumerate() {
                compare(a, b, &format!("{path}[{i}]"), rounded);
            }
        }
        (Value::Number(a), Value::Number(b)) => {
            if rounded {
                assert_eq!(a.as_f64(), b.as_f64(), "{path}");
            } else if let Some(a) = a.as_i64() {
                assert_eq!(Some(a), b.as_i64(), "{path}");
            } else {
                let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
                assert!(
                    (a - b).abs() <= 1e-10_f64.max(b.abs() * 1e-12),
                    "{path}: {a} != {b}"
                );
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}
#[derive(Deserialize)]
struct Case {
    name: String,
    inputs: AttackInputs,
    base: AttackBase,
    segments: Vec<Segment>,
}

#[test]
#[ignore = "requires frozen damage stage trace"]
fn frozen_damage_segments() {
    let cases: Vec<Case> =
        serde_json::from_slice(&std::fs::read("target/reference/damage.json").unwrap()).unwrap();
    assert_eq!(cases.len(), 94);
    let mut segments = 0;
    let mut steps = 0;
    for case in cases {
        for (i, segment) in case.segments.iter().enumerate() {
            steps += segment.check(
                &format!("{}:segment-{i}", case.name),
                case.inputs,
                &case.base,
            );
            segments += 1;
        }
    }
    println!("Compared {segments} frozen damage segments, {steps} ordered steps");
}

#[test]
#[ignore = "requires existing anonymous real build reference with damage trace"]
fn real_damage_segments() {
    let real: Value =
        serde_json::from_slice(&std::fs::read("target/reference/real-builds.json").unwrap())
            .unwrap();
    let mut cases = 0;
    let mut segments = 0;
    let mut steps = 0;
    for row in real["cases"].as_array().unwrap() {
        if row["outcome"] != "calculated" {
            continue;
        }
        let projection = &row["attack_base_projection"];
        let inputs: AttackInputs = serde_json::from_str(&projection["inputs"].to_string()).unwrap();
        let base: AttackBase = serde_json::from_str(&projection["expected"].to_string()).unwrap();
        let projected: Vec<Segment> =
            serde_json::from_str(&row["damage_segment_projection"].to_string()).unwrap();
        assert_eq!(
            projected.len(),
            row["damage"]["raw_segments"].as_array().unwrap().len()
        );
        for (i, segment) in projected.iter().enumerate() {
            steps += segment.check(
                &format!("{}:segment-{i}", row["case"].as_str().unwrap()),
                inputs,
                &base,
            );
            segments += 1;
        }
        cases += 1;
    }
    assert_eq!(cases, 40);
    println!("Compared {cases} real stage projections: {segments} segments, {steps} ordered steps");
}
