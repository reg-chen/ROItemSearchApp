use ro_core::aggregation::{aggregate, AggregatedEffects};
use ro_core::attack::{AttackBase, AttackInputs};
use ro_core::combat_tables::CombatTables;
use ro_core::damage::{calculate_damage_segment, SkillSegmentInput, SpecialDamage, TargetDamage};
use ro_core::effects::{DamageKind, Direction, Metric, SelectorKind, Sign, Unit};
use ro_core::eval::Value as Numeric;
use ro_core::execute::{EvaluatedAction, Event, Report, ResolvedModifier, ResolvedTarget, Source};
use ro_core::skill_formula::FormulaContext;
use ro_core::skill_rules::{
    compile_skill_formula, FormulaSource, SegmentLabel, SkillDamage, SkillDamageEnvironment,
    SkillRuleCatalog,
};
use ro_core::{Id, SkillId};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU32;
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
    label: String,
    round: u32,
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
                        origin: ro_core::effects::EffectOrigin::Item(NonZeroU64::MIN),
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
    skill_context: SkillContext,
    formula_source: String,
    total_damage: i64,
    total_damage_min: i64,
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

#[derive(Deserialize)]
struct SkillContext {
    skill_id: u32,
    formula_override: String,
    variables: HashMap<String, Value>,
}
fn catalog() -> SkillRuleCatalog {
    SkillRuleCatalog::read_csv(&std::fs::read("../data/skillneme.csv").unwrap()).unwrap()
}
fn plan_check(name: &str, case: &Case, catalog: &SkillRuleCatalog) -> SkillDamage {
    let first = &case.segments[0];
    let variables = case
        .skill_context
        .variables
        .iter()
        .map(|(k, v)| {
            (
                k.clone(),
                if let Some(n) = v.as_i64() {
                    Numeric::Int(n as i128)
                } else if let Some(b) = v.as_bool() {
                    Numeric::Bool(b)
                } else {
                    Numeric::Float(v.as_f64().unwrap())
                },
            )
        })
        .collect();
    let ctx = FormulaContext {
        variables,
        learned: &first.enabled,
        used: &first.used,
        weapon_class: case.inputs.right.class,
        target_size: case.inputs.target.size,
    };
    let id = SkillId(Id::Official(
        NonZeroU32::new(case.skill_context.skill_id).unwrap(),
    ));
    let override_formula = (!case.skill_context.formula_override.is_empty()).then(|| {
        compile_skill_formula(&case.skill_context.formula_override)
            .unwrap_or_else(|e| panic!("{name}: {e}"))
    });
    let rule = catalog
        .get(&id)
        .unwrap_or_else(|| panic!("{name}: missing rule"));
    assert_eq!(
        rule.spec().half_bypass_def,
        case.inputs.bypass.half_def,
        "{name} half DEF"
    );
    assert_eq!(
        rule.spec().half_bypass_res,
        case.inputs.bypass.half_res,
        "{name} half RES"
    );
    let plan = rule
        .plan(
            &id,
            &ctx,
            case.inputs.target.race,
            case.inputs.attack_element,
            override_formula.as_ref(),
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(
        plan.segments.len(),
        case.segments.len(),
        "{name} segment count"
    );
    let source = match case.formula_source.as_str() {
        "csv" => FormulaSource::Catalog,
        "special" => FormulaSource::Special,
        "override" => FormulaSource::Override,
        _ => panic!("unknown source"),
    };
    assert_eq!(
        plan.segments[0].source, source,
        "{name} main formula source"
    );
    // Frozen Python ro_core.py:8007–8018, 8118–8126 gates the combo
    // on a main special formula. Only the two proven combo-only rules have
    // this defect. Verify the corrected plan against the CSV's independent
    // special formula, then compare a test-only ordinary-combo projection
    // against the *unchanged* frozen trace, including every downstream stage.
    let legacy_combo_trigger = match case.skill_context.skill_id {
        5235 => Some(5232),
        5316 => Some(5316),
        _ => None,
    };
    let mut oracle_plan = plan.clone();
    let mut corrected_segments = Vec::new();
    if let Some(trigger) = legacy_combo_trigger
        .filter(|trigger| ctx.used.contains(trigger) && rule.spec().special_formula.is_none())
    {
        assert_eq!(rule.spec().special_buffs, vec![trigger], "{name}");
        let combo = rule.spec().combo.as_ref().expect("source combo");
        let ordinary = compile_skill_formula(&combo.formula)
            .unwrap()
            .number(&ctx, ro_core::skill_formula::FormulaMode::Main)
            .unwrap();
        let corrected = compile_skill_formula(combo.special_formula.as_ref().unwrap())
            .unwrap()
            .number(&ctx, ro_core::skill_formula::FormulaMode::Main)
            .unwrap();
        for (i, (actual, oracle)) in plan
            .segments
            .iter()
            .zip(&mut oracle_plan.segments)
            .enumerate()
        {
            if actual.label == SegmentLabel::Main {
                continue;
            }
            assert_eq!(actual.source, FormulaSource::SpecialCombo, "{name}");
            assert_eq!(actual.input.formula_result, corrected, "{name}");
            // Do not copy any frozen expected value into the computation.
            oracle.input.formula_result = ordinary;
            corrected_segments.push(i);
            println!("{name}.segment-{i}: known frozen combo gate defect (skill {}, trigger {trigger}): {ordinary} -> {corrected}",
                case.skill_context.skill_id);
        }
        assert!(!corrected_segments.is_empty(), "{name}: missing combo");
    }
    for (i, (a, b)) in oracle_plan.segments.iter().zip(&case.segments).enumerate() {
        let path = format!("{name}.segment-{i}");
        assert_eq!(a.round, b.round, "{path} round");
        assert_eq!(
            a.label,
            match b.label.as_str() {
                "main" => SegmentLabel::Main,
                "combo" => SegmentLabel::Combo,
                "combo (均分)" => SegmentLabel::SplitCombo,
                _ => panic!("unknown label"),
            },
            "{path} label"
        );
        let a = a.input;
        let b = b.skill;
        assert_eq!(
            (
                a.skill_id,
                a.kind,
                a.ranged,
                a.delayed_ranged,
                a.skill_cannon,
                a.skill_special_atk,
                a.attack_element,
                a.skill_hits
            ),
            (
                b.skill_id,
                b.kind,
                b.ranged,
                b.delayed_ranged,
                b.skill_cannon,
                b.skill_special_atk,
                b.attack_element,
                b.skill_hits
            ),
            "{path} input"
        );
        for (key, a, b) in [
            ("critical", a.critical_hit, b.critical_hit),
            ("formula", a.formula_result, b.formula_result),
        ] {
            assert!(
                (a - b).abs() <= 1e-10_f64.max(b.abs() * 1e-12),
                "{path}.{key}: {a} != {b}"
            );
        }
    }
    let effects = first.effects();
    let env = SkillDamageEnvironment {
        tables: &TABLES,
        inputs: case.inputs,
        base: &case.base,
        effects: &effects,
        target_damage: first.target_damage,
        special: first.special,
        learned: &first.enabled,
        used: &first.used,
    };
    let result = oracle_plan
        .calculate(&env)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(result.total_damage, case.total_damage, "{name} total max");
    assert_eq!(
        result.total_damage_min, case.total_damage_min,
        "{name} total min"
    );
    for (i, (actual, expected)) in result.raw_segments.iter().zip(&case.segments).enumerate() {
        compare(
            &serde_json::to_value(actual).unwrap(),
            &expected.expected,
            &format!("{name}.computed-{i}"),
            false,
        );
    }
    if corrected_segments.is_empty() {
        return result;
    }
    let corrected = plan
        .calculate(&env)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    for (i, (actual, legacy)) in corrected
        .raw_segments
        .iter()
        .zip(&result.raw_segments)
        .enumerate()
    {
        if !corrected_segments.contains(&i) {
            assert_eq!(actual, legacy, "{name}: unrelated segment {i}");
        }
    }
    println!(
        "{name}: original total [{}, {}], corrected [{}, {}]",
        result.total_damage_min,
        result.total_damage,
        corrected.total_damage_min,
        corrected.total_damage
    );
    corrected
}
#[test]
#[ignore = "requires frozen skill plan and damage stage trace"]
fn frozen_skill_plans_and_edit_isolation() {
    let cases: Vec<Case> =
        serde_json::from_slice(&std::fs::read("target/reference/damage.json").unwrap()).unwrap();
    let catalog = catalog();
    assert_eq!(cases.len(), 94);
    for case in &cases {
        plan_check(&case.name, case, &catalog);
    }
    let unaffected = cases
        .iter()
        .find(|case| case.skill_context.skill_id == 14)
        .unwrap();
    let original = plan_check("unrelated original", unaffected, &catalog);
    let id = SkillId(Id::Official(NonZeroU32::new(379).unwrap()));
    let mut spec = catalog.get(&id).unwrap().spec().clone();
    spec.formula = "1234+MHP_NOW/7".into();
    let replaced = catalog.with_rule(id.clone(), spec.clone()).unwrap();
    assert_eq!(
        plan_check("unrelated replaced", unaffected, &replaced),
        original
    );
    let removed = replaced.without_rule(&id);
    assert_eq!(
        plan_check("unrelated removed", unaffected, &removed),
        original
    );
    let custom = SkillId(Id::Custom(0x123456));
    let added = removed.with_rule(custom, spec).unwrap();
    assert_eq!(plan_check("unrelated added", unaffected, &added), original);
}
#[test]
#[ignore = "requires real projection with original skill selection and trace"]
fn real_skill_plans() {
    let real: Value =
        serde_json::from_slice(&std::fs::read("target/reference/real-builds.json").unwrap())
            .unwrap();
    let catalog = catalog();
    let mut count = 0;
    for row in real["cases"].as_array().unwrap() {
        if row["outcome"] != "calculated" {
            continue;
        }
        let projection = &row["attack_base_projection"];
        let case = Case {
            name: row["case"].as_str().unwrap().to_owned(),
            inputs: serde_json::from_str(&projection["inputs"].to_string()).unwrap(),
            base: serde_json::from_str(&projection["expected"].to_string()).unwrap(),
            segments: serde_json::from_str(&row["damage_segment_projection"].to_string()).unwrap(),
            skill_context: serde_json::from_str(&projection["skill_context"].to_string()).unwrap(),
            formula_source: row["damage"]["skill"]["formula_source"]
                .as_str()
                .unwrap()
                .to_owned(),
            total_damage: row["damage"]["total_damage"].as_i64().unwrap(),
            total_damage_min: row["damage"]["total_damage_min"].as_i64().unwrap(),
        };
        plan_check(&case.name, &case, &catalog);
        count += 1;
    }
    assert_eq!(count, 40);
}

// Official IDs 5235 (AG_CRIMSON_ARROW) and 5236 (AG_CRIMSON_ARROW_ATK)
// have separate equipment bonuses, although their display names overlap.
// The frozen desktop substring lookup erroneously adds both. Preserve the
// numeric ID boundary through calculation, not just in the effect map.
#[test]
fn crimson_arrow_equipment_bonus_isolated_by_skill_id() {
    use ro_core::damage::Stage;
    let corpus: Value =
        serde_json::from_str(include_str!("../fixtures/combat_facade.json")).unwrap();
    let case = &corpus["cases"][0]["expected"];
    let inputs: AttackInputs = serde_json::from_value(case["inputs"].clone()).unwrap();
    let base: AttackBase = serde_json::from_value(case["attack"].clone()).unwrap();
    let mut segment = Segment {
        label: "skill_id_collision".into(),
        round: 0,
        skill: serde_json::from_value(case["segment_inputs"][0].clone()).unwrap(),
        target_damage: TargetDamage {
            mdefc: 0.0,
            damage_multiplier_percent: 100.0,
            betelgeuse_reduction_percent: 0.0,
        },
        special: SpecialDamage::default(),
        terms: vec![Term {
            kind: "skill_equipment".into(),
            selector: Some("skill".into()),
            index: Some(5235),
            percent: true,
            tenths: 1250,
        }],
        enabled: HashMap::new(),
        used: HashSet::new(),
        expected: Value::Null,
    };
    let evaluate = |segment: &Segment| {
        calculate_damage_segment(
            &TABLES,
            inputs,
            &base,
            &segment.effects(),
            segment.skill,
            segment.target_damage,
            segment.special,
            &segment.enabled,
            &segment.used,
        )
        .unwrap()
    };
    segment.skill.skill_id = Some(5235);
    let selected_only = evaluate(&segment);
    segment.terms.push(Term {
        kind: "skill_equipment".into(),
        selector: Some("skill".into()),
        index: Some(5236),
        percent: true,
        tenths: 1250,
    });
    let both = evaluate(&segment);
    assert_eq!(both, selected_only);
    let stage = both
        .steps
        .iter()
        .find(|s| s.stage == Stage::SkillEquipment)
        .unwrap();
    assert_eq!(stage.max.bonus, 125.0);
    assert_eq!(stage.min.unwrap().bonus, 125.0);
    segment.terms[1].tenths = 700;
    assert_eq!(evaluate(&segment), selected_only);
    segment.skill.skill_id = Some(5236);
    let other = evaluate(&segment);
    let stage = other
        .steps
        .iter()
        .find(|s| s.stage == Stage::SkillEquipment)
        .unwrap();
    assert_eq!(stage.max.bonus, 70.0);
    assert_eq!(stage.min.unwrap().bonus, 70.0);
    segment.terms.remove(0);
    assert_eq!(evaluate(&segment), other);
}

#[test]
fn explicit_chain_lightning_damage_target_is_replaceable_and_scoped() {
    use ro_core::damage::Stage;
    let corpus: Value =
        serde_json::from_str(include_str!("../fixtures/combat_facade.json")).unwrap();
    let case = &corpus["cases"][0]["expected"];
    let inputs: AttackInputs = serde_json::from_value(case["inputs"].clone()).unwrap();
    let base: AttackBase = serde_json::from_value(case["attack"].clone()).unwrap();
    let mut skill: SkillSegmentInput =
        serde_json::from_value(case["segment_inputs"][0].clone()).unwrap();
    let target = TargetDamage {
        mdefc: 0.0,
        damage_multiplier_percent: 100.0,
        betelgeuse_reduction_percent: 0.0,
    };
    let term = |kind: &str, id, tenths| Term {
        kind: kind.into(),
        selector: Some("skill".into()),
        index: Some(id),
        percent: true,
        tenths,
    };
    let segment = Segment {
        label: "chain_lightning_damage_target".into(),
        round: 0,
        skill,
        target_damage: target,
        special: SpecialDamage::default(),
        terms: vec![
            term("skill_equipment", 2215, 2270),
            term("skill_equipment", 2214, 100),
            term("skill_passive", 2215, 990),
            term("skill_equipment", 5235, 1250),
        ],
        enabled: HashMap::new(),
        used: HashSet::new(),
        expected: Value::Null,
    };
    let effects = segment.effects();
    let calc = |tables: &CombatTables, skill| {
        calculate_damage_segment(
            tables,
            inputs,
            &base,
            &effects,
            skill,
            target,
            SpecialDamage::default(),
            &segment.enabled,
            &segment.used,
        )
        .unwrap()
    };
    let bonus = |result: &ro_core::damage::DamageSegment, stage| {
        result
            .steps
            .iter()
            .find(|s| s.stage == stage)
            .unwrap()
            .max
            .bonus
    };
    skill.skill_id = Some(2214);
    let linked = calc(&TABLES, skill);
    assert_eq!(bonus(&linked, Stage::SkillEquipment), 237.0);
    // Exact link applies only to equipment damage, not passive, timing,
    // skill allocation, or original effect bucket identities.
    assert_eq!(bonus(&linked, Stage::SkillPassive), 0.0);
    let mut data: Value =
        serde_json::from_str(include_str!("../data/json/combat_tables.json")).unwrap();
    data["equipment_skill_damage_targets"] = serde_json::json!([]);
    let removed = CombatTables::read(&data.to_string()).unwrap();
    assert_eq!(bonus(&calc(&removed, skill), Stage::SkillEquipment), 10.0);
    data["equipment_skill_damage_targets"] =
        serde_json::json!([{"selected_skill_id":2214,"additional_damage_id":5235}]);
    let replaced = CombatTables::read(&data.to_string()).unwrap();
    assert_eq!(bonus(&calc(&replaced, skill), Stage::SkillEquipment), 135.0);
    skill.skill_id = Some(5235);
    assert_eq!(calc(&TABLES, skill), calc(&removed, skill));
    assert_eq!(calc(&TABLES, skill), calc(&replaced, skill));
    // Bad mappings cannot create recursive aliases or duplicate charges.
    for bad in [
        serde_json::json!([{"selected_skill_id":2214,"additional_damage_id":2214}]),
        serde_json::json!([{"selected_skill_id":2214,"additional_damage_id":2215},{"selected_skill_id":2214,"additional_damage_id":5235}]),
        serde_json::json!([{"selected_skill_id":2214,"additional_damage_id":2215},{"selected_skill_id":2215,"additional_damage_id":5235}]),
    ] {
        data["equipment_skill_damage_targets"] = bad;
        assert!(CombatTables::read(&data.to_string()).is_err());
    }
}

/// Re-run the real damage pipeline from anonymous, numerical projections.
/// No private recording, character identity or equipment listing is stored.
/// The observed damage is distinct from the frozen exact Rust result:
/// the two peak observations differ by 26/28 points, not a test tolerance.
#[test]
fn twro_recorded_crimson_and_comet_damage_projection() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../fixtures/twro_skill_damage_projection.json"
    ))
    .unwrap();
    let catalog = catalog();
    for capture in fixture.as_array().unwrap() {
        let skill = capture["skill"].as_u64().unwrap() as u32;
        let id = SkillId(Id::Official(NonZeroU32::new(skill).unwrap()));
        let inputs: AttackInputs = serde_json::from_value(capture["inputs"].clone()).unwrap();
        let base: AttackBase = serde_json::from_value(capture["base"].clone()).unwrap();
        for row in capture["cases"].as_array().unwrap() {
            let climax = row["climax"].as_bool().unwrap_or(false);
            let enchant = row["enchant"].as_bool().unwrap_or(false);
            let poison = row["magic_poison"].as_bool().unwrap_or(false);
            let learned = HashMap::from([(skill, 5), (5232, 5)]);
            let used = if climax {
                HashSet::from([5232])
            } else {
                HashSet::new()
            };
            let context = FormulaContext {
                variables: HashMap::from([
                    ("Sklv".into(), Numeric::Int(5)),
                    ("BaseLv".into(), Numeric::Int(i128::from(inputs.base_level))),
                    (
                        "total_SPL".into(),
                        Numeric::Int(inputs.stats.get(ro_core::stats::Stat::Spl)),
                    ),
                ]),
                learned: &learned,
                used: &used,
                weapon_class: inputs.right.class,
                target_size: inputs.target.size,
            };
            let plan = catalog
                .get(&id)
                .unwrap()
                .plan(
                    &id,
                    &context,
                    inputs.target.race,
                    inputs.attack_element,
                    None,
                )
                .unwrap();
            let mut terms: Vec<Term> = serde_json::from_value(capture["terms"].clone()).unwrap();
            if enchant {
                // The actual +0 item program supplies both independent IDs.
                for id in [5235, 5236] {
                    terms.push(Term {
                        kind: "skill_equipment".into(),
                        selector: Some("skill".into()),
                        index: Some(id),
                        percent: true,
                        tenths: 100,
                    });
                }
            }
            let segment = Segment {
                label: "twro_observation".into(),
                round: 0,
                skill: plan.segments[0].input,
                target_damage: TargetDamage {
                    mdefc: capture["mdefc"].as_f64().unwrap(),
                    damage_multiplier_percent: 100.0,
                    betelgeuse_reduction_percent: 0.0,
                },
                special: SpecialDamage {
                    magic_poison: poison,
                    ..Default::default()
                },
                terms,
                enabled: learned,
                used,
                expected: Value::Null,
            };
            let actual = plan
                .calculate(&SkillDamageEnvironment {
                    tables: &TABLES,
                    inputs,
                    base: &base,
                    effects: &segment.effects(),
                    target_damage: segment.target_damage,
                    special: segment.special,
                    learned: &segment.enabled,
                    used: &segment.used,
                })
                .unwrap();
            let display: Vec<_> = actual
                .display_indices
                .iter()
                .map(|&i| actual.raw_segments[i].total_damage)
                .collect();
            let expected: Vec<i64> =
                serde_json::from_value(row["expected_core_segments"].clone()).unwrap();
            assert_eq!(display, expected, "skill {skill}, case {row}");
            assert_eq!(actual.total_damage, expected.iter().sum::<i64>());
            let recorded: Vec<i64> =
                serde_json::from_value(row["recorded_segments"].clone()).unwrap();
            let exact_delta: Vec<i64> =
                serde_json::from_value(row["core_minus_recorded"].clone()).unwrap();
            assert_eq!(
                expected
                    .iter()
                    .zip(recorded)
                    .map(|(a, b)| a - b)
                    .collect::<Vec<_>>(),
                exact_delta
            );
        }
    }
}
