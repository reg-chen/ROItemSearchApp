use ro_core::{
    aggregation::AggregatedEffects,
    core::calculation::{
        accuracy::{skill_adjustment, AccuracyProfile, EnemyFlee, HitAdjustment, HitUnavailable},
        normal_attack::{
            calculate_normal_attack_expectation, AttackDamageRange, NormalAttackEvent,
        },
        resources::calculate_skill_sp_cost,
    },
    eval::Value,
    io::skill_cost_source::SkillCostCatalog,
    skill_formula::FormulaContext,
    skill_rules::{ComboRuleSpec, FormulaSource, SkillRuleCatalog, TargetCondition},
    skills::SkillIndex,
    Id, SkillId,
};
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU32;

fn id(n: u32) -> SkillId {
    SkillId(Id::Official(NonZeroU32::new(n).unwrap()))
}
const CSV: &[u8] = include_bytes!("../../data/skillneme.csv");

#[test]
fn official_cost_table_and_supplements_use_canonical_ids() {
    let index = SkillIndex::read(CSV).unwrap();
    let source = include_str!("../../data/SkillInfoList.lub");
    let costs = SkillCostCatalog::read(source, &index).unwrap();
    assert_eq!(costs.cost(400, 1), Some(30));
    assert_eq!(costs.cost(400, 5), Some(70));
    assert_eq!(costs.cost(400, 6), None);
    assert_eq!(costs.cost(2445, 10), Some(76));
    assert_eq!(costs.cost(400, 0), None);
    let original = SkillRuleCatalog::read_csv(CSV).unwrap();
    let rules = original.clone().with_reviewed_supplements(&index).unwrap();
    for n in [
        2005, 400, 2204, 5214, 2278, 2450, 2448, 2445, 2518, 2481, 542, 2566, 2554, 421, 2579,
    ] {
        assert!(rules.get(&id(n)).is_some(), "missing {n}");
    }
    for n in [2017, 2310, 2454, 2446, 271, 2476, 2483, 490, 5033] {
        assert!(rules.get(&id(n)).is_none(), "guessed {n}");
        assert!(rules.source_gap(&id(n)).is_some(), "missing gap {n}");
    }
    assert_eq!(rules.get(&id(2278)).unwrap().spec().max_level, 5);
    assert_eq!(rules.get(&id(2445)).unwrap().spec().max_level, 10);
    assert_eq!(
        rules.get(&id(2278)).unwrap().spec().formula,
        original.source_draft(&id(2278)).unwrap().formula
    );
}

#[test]
fn weapon_branches_target_conditions_and_mixed_segment_types() {
    let index = SkillIndex::read(CSV).unwrap();
    let rules = SkillRuleCatalog::read_csv(CSV)
        .unwrap()
        .with_reviewed_supplements(&index)
        .unwrap();
    let learned = HashMap::new();
    let used = HashSet::new();
    let mut ctx = FormulaContext {
        variables: HashMap::from([
            ("Sklv".into(), Value::Int(5)),
            ("BLV".into(), Value::Int(200)),
            ("total_INT".into(), Value::Int(100)),
        ]),
        learned: &learned,
        used: &used,
        weapon_class: 3,
        target_size: 1,
    };
    let rule = rules.get(&id(2005)).unwrap();
    let normal = rule.plan(&id(2005), &ctx, 1, 0, None).unwrap();
    assert_eq!(normal.segments.len(), 2);
    assert_eq!(normal.segments[0].input.formula_result, 2500.);
    ctx.weapon_class = 4;
    let spear = rule.plan(&id(2005), &ctx, 1, 0, None).unwrap();
    assert_eq!(spear.segments.len(), 1);
    assert!(spear.segments[0].input.ranged);
    assert_eq!(spear.segments[0].input.formula_result, 4000.);
    ctx.weapon_class = 1;
    assert_eq!(
        rule.plan(&id(2005), &ctx, 1, 0, None).unwrap().segments[0]
            .input
            .formula_result,
        3000.
    );
    let ice = rules.get(&id(2204)).unwrap();
    let normal = ice.plan(&id(2204), &ctx, 1, 2, None).unwrap();
    let frozen = ice
        .plan_with_target_conditions(&id(2204), &ctx, 1, 2, None, &[TargetCondition::Frost])
        .unwrap();
    assert_eq!(normal.segments[0].input.formula_result, 5000.);
    assert_eq!(frozen.segments[0].input.formula_result, 8400.);
    assert_eq!(frozen.segments[0].source, FormulaSource::Special);
    let mut mixed = rule.spec().clone();
    mixed.combo = Some(ComboRuleSpec {
        kind: Some(ro_core::damage::AttackKind::Magic),
        ranged: Some(false),
        critical_formula: None,
        special_atk_formula: None,
        formula: "300".into(),
        hits: "1".into(),
        element: Some(3),
        special_formula: None,
    });
    let overlay = rules.with_rule(id(2005), mixed).unwrap();
    let plan = overlay
        .get(&id(2005))
        .unwrap()
        .plan(&id(2005), &ctx, 1, 0, None)
        .unwrap();
    assert_eq!(
        plan.segments[0].input.kind,
        ro_core::damage::AttackKind::Physical
    );
    assert_eq!(
        plan.segments[1].input.kind,
        ro_core::damage::AttackKind::Magic
    );
    assert_eq!(plan.segments[1].input.attack_element, 3);
}

#[test]
fn hit_probability_and_expectation_are_not_damage_multipliers() {
    let profile = AccuracyProfile {
        hit: 250.,
        guide_percent: 20.,
        bow_mastery_level: 10,
        double_attack_level: 5,
    };
    let enemy = Some(EnemyFlee::MonsterStats {
        level: 100,
        agility: 25,
    });
    let normal = profile.normal(enemy).unwrap();
    assert_eq!(normal.base_percent, Some(25.));
    assert!((normal.final_percent - 42.).abs() < 1e-9);
    assert_eq!(profile.normal(None), Err(HitUnavailable::MissingEnemyFlee));
    assert_eq!(
        profile
            .resolve(None, skill_adjustment(271, 5))
            .unwrap()
            .final_percent,
        100.
    );
    assert_eq!(
        profile.resolve(enemy, skill_adjustment(2002, 5)),
        Err(HitUnavailable::UnknownSkillCorrection)
    );
    assert_eq!(
        profile
            .resolve(
                enemy,
                HitAdjustment {
                    flat: -100.,
                    ..Default::default()
                }
            )
            .unwrap()
            .base_percent,
        Some(25.)
    );
    let ordinary = AttackDamageRange { min: 80, max: 120 };
    let critical = AttackDamageRange { min: 180, max: 220 };
    let expectation = calculate_normal_attack_expectation(
        &[
            NormalAttackEvent {
                probability_percent: 65.,
                hits: 1,
                ordinary,
                critical,
                hit_percent: 50.,
                critical_percent: 20.,
            },
            NormalAttackEvent {
                probability_percent: 35.,
                hits: 2,
                ordinary,
                critical,
                hit_percent: 75.,
                critical_percent: 20.,
            },
        ],
        5.,
    )
    .unwrap();
    assert!((expectation.expected_dps - 610.).abs() < 1e-9);
    let event = expectation.events[1];
    assert_eq!(event.hits, 2);
    assert!((event.ordinary_percent - 21.).abs() < 1e-9);
    assert!((event.critical_percent - 7.).abs() < 1e-9);
    assert!((event.miss_percent - 7.).abs() < 1e-9);
    assert!(
        (expectation
            .events
            .iter()
            .map(|e| e.ordinary_percent + e.critical_percent + e.miss_percent)
            .sum::<f64>()
            - 100.)
            .abs()
            < 1e-9
    );

    assert_eq!(
        calculate_skill_sp_cost(&AggregatedEffects::default(), 400, 70)
            .unwrap()
            .final_cost,
        70
    );
}

#[test]
fn accuracy_and_sp_effects_are_scoped_and_critical_threshold_is_explicit() {
    use ro_core::core::calculation::accuracy::{
        critical_probability, skill_adjustment_with_support, EnemyCriticalRequirement,
    };
    use ro_core::{
        aggregation::aggregate, effects::lower_equipment, eval::Context,
        execute::execute_equipment, script::parse_lines,
    };
    use std::num::NonZeroU64;
    let source =
        "SubSPconsumption(20)\naddspconsumption(10,400)\nSubSkillSP(400,5)\nAddSkillSP(542,99)";
    let mut context = Context::default();
    let report = execute_equipment(
        &lower_equipment(NonZeroU64::MIN, parse_lines(source, 1)),
        &mut context,
    );
    let effects = aggregate(&[report]).unwrap();
    let cost = calculate_skill_sp_cost(&effects, 400, 70).unwrap();
    assert_eq!(
        (
            cost.global_percent,
            cost.skill_percent,
            cost.skill_flat,
            cost.final_cost
        ),
        (-20., 10., -5., 58)
    );
    assert_eq!(
        calculate_skill_sp_cost(&effects, 542, 20)
            .unwrap()
            .final_cost,
        115
    );
    assert_eq!(skill_adjustment(5, 10).percent, 50.);
    assert_eq!(skill_adjustment(136, 10).percent, 0.);
    assert_eq!(
        skill_adjustment_with_support(136, 10, &HashMap::from([(1003, 1)])).percent,
        90.
    );
    let cri = critical_probability(
        92.,
        2.,
        EnemyCriticalRequirement::Explicit { required_cri: 120. },
    )
    .unwrap();
    assert_eq!(
        (
            cri.current_percent,
            cri.missing_cri,
            cri.required_before_weapon_multiplier
        ),
        (72., 28., 60.)
    );
    let enemy = EnemyCriticalRequirement::MonsterLuck { luck: 100. };
    assert_eq!(
        critical_probability(120., 1., enemy)
            .unwrap()
            .current_percent,
        100.
    );
    assert_eq!(
        critical_probability(40., 1., enemy)
            .unwrap()
            .current_percent,
        20.
    );
}

#[test]
fn hurricane_preserves_author_single_hit_formula() {
    let index = SkillIndex::read(CSV).unwrap();
    let raw = SkillRuleCatalog::read_csv(CSV).unwrap();
    let before = raw.get(&id(5215)).unwrap();
    assert_eq!(
        (before.spec().hits.as_str(), before.spec().element),
        ("1", 4)
    );
    let corrected = raw.clone().with_reviewed_corrections(&index).unwrap();
    let rule = corrected.get(&id(5215)).unwrap();
    assert_eq!((rule.spec().hits.as_str(), rule.spec().element), ("1", 3));
    assert_eq!(rule.spec().formula, before.spec().formula);
    let learned = HashMap::new();
    let used = HashSet::new();
    let ctx = FormulaContext {
        variables: HashMap::from([
            ("Sklv".into(), Value::Int(3)),
            ("BaseLv".into(), Value::Int(200)),
            ("total_SPL".into(), Value::Int(100)),
        ]),
        learned: &learned,
        used: &used,
        weapon_class: 10,
        target_size: 1,
    };
    let plan = rule
        .plan(
            &id(5215),
            &ctx,
            1,
            rule.spec().resolve_attack_element(None, None, None),
            None,
        )
        .unwrap();
    assert_eq!(plan.segments.len(), 1);
    assert!(plan
        .segments
        .iter()
        .all(|s| s.input.formula_result == 19300. && s.input.attack_element == 3));
    assert_eq!(plan.segments[0].input.skill_hits, 1);
}

#[test]
fn skill_critical_probability_is_not_critical_damage_coefficient() {
    use ro_core::core::calculation::accuracy::{
        skill_critical_adjustment, skill_critical_probability, EnemyCriticalRequirement,
    };
    let full = skill_critical_adjustment(2002).unwrap();
    let sharp = skill_critical_adjustment(382).unwrap();
    let half = skill_critical_adjustment(5287).unwrap();
    let enemy = Some(EnemyCriticalRequirement::Explicit { required_cri: 130. });
    let a = skill_critical_probability(90., 1., enemy, full)
        .unwrap()
        .probability;
    assert_eq!(
        (a.current_percent, a.required_cri, a.missing_cri),
        (60., 130., 40.)
    );
    let b = skill_critical_probability(90., 1., enemy, sharp)
        .unwrap()
        .probability;
    assert_eq!(
        (b.current_percent, b.required_cri, b.missing_cri),
        (100., 80., 0.)
    );
    let c = skill_critical_probability(
        150.,
        2.,
        Some(EnemyCriticalRequirement::Explicit { required_cri: 100. }),
        half,
    )
    .unwrap()
    .probability;
    assert_eq!(
        (
            c.current_percent,
            c.required_cri,
            c.missing_cri,
            c.required_before_weapon_multiplier
        ),
        (75., 200., 50., 100.)
    );
    assert_eq!(
        skill_critical_probability(150., 2., enemy, half),
        Err(HitUnavailable::UnverifiedCriticalResistanceOrder)
    );
    assert_eq!(
        skill_critical_probability(150., 2., None, full),
        Err(HitUnavailable::MissingEnemyCriticalRequirement)
    );
    assert!(skill_critical_adjustment(2316).is_none()); // no verified probability rule
}
