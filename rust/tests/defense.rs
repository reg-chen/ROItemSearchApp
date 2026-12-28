use ro_core::{
    aggregation::{aggregate, AggregatedEffects},
    defense::{calculate_defense_profile, DefenseInput, DefenseTarget},
    effects::lower_equipment,
    eval::Context,
    execute::execute_equipment,
    script::parse_lines,
    stats::StatVector,
};
use std::num::NonZeroU64;

fn effects(script: &str) -> AggregatedEffects {
    let program = lower_equipment(NonZeroU64::MIN, parse_lines(script, 1));
    aggregate(&[execute_equipment(&program, &mut Context::default())]).unwrap()
}

#[test]
fn frozen_incoming_stages_and_element_boundaries() {
    // Frozen ro_core.calculate_character_defense_profile, independently supplied
    // numeric labels/effects at 699d06c. Opponent fire, attack wind.
    let fx = effects(
        "AddExtParam(1,45,120)
AddExtParam(1,47,80)
AddExtParam(1,244,17)
AddExtParam(1,245,21)
SubDamage_Size(0,1,20)
SubMDamage_Size(0,1,30)
SubDamage_Property(0,3,15)
SubDamage_Property(0,10,5)
SubMDamage_Property(0,3,10)
SubMDamage_Property(0,10,5)
ClassSubDamage(1,0,17)
SubMeleeAttackDamage(0,25)
SubRangeAttackDamage(0,10)
RaceSubDamageSelf(6,15)
RaceSubDamageSelf(9999,5)
AddAttrTolerace(4,40)
AddAttrTolerace(10,10)",
    );
    let mut input = DefenseInput {
        base_level: 249,
        stats: StatVector([0, 101, 93, 123, 87, 0, 0, 32, 29, 0, 0, 0]),
        armor_def: 123.75,
        armor_res: 37,
        target: DefenseTarget {
            size: 1,
            element: 3,
            race: 6,
            class: 1,
            attack_element: Some(4),
        },
    };
    let p = calculate_defense_profile(input, &fx).unwrap();
    assert_eq!(
        [
            p.body_size_phys,
            p.body_size_magic,
            p.body_element_phys,
            p.body_element_magic,
            p.body_race_phys,
            p.body_class_phys,
            p.body_class_magic,
            p.body_attr_resist,
            p.body_melee_phys,
            p.body_range_phys,
            p.body_def,
            p.body_mdef,
            p.body_res,
            p.body_mres
        ],
        [-20., -30., -20., -15., -20., -17., 0., 50., -25., -10., 120., 80., 17., 21.]
    );
    assert_eq!(
        [
            p.front_def,
            p.after_def,
            p.front_mdef,
            p.stat_res,
            p.stat_mres,
            p.total_res,
            p.total_mres
        ],
        [191, 243, 221, 82, 74, 136, 132]
    );
    let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-12, "{a} != {b}");
    for (a, b) in [
        (p.back_physical_multiplier, 0.26560000000000006),
        (p.res_multiplier, 0.7970149253731343),
        (p.def_multiplier, 0.6598755832037325),
        (p.mres_multiplier, 0.8015037593984963),
        (p.mdef_multiplier, 0.6),
        (p.full_melee_multiplier, 0.3155584132216059),
        (p.full_range_multiplier, 0.3786700958659271),
        (p.full_magic_multiplier, 0.11445473684210525),
    ] {
        close(a, b);
    }
    input.target.attack_element = None;
    let unknown = calculate_defense_profile(input, &fx).unwrap();
    assert_eq!(unknown.body_attr_resist, 10.);
    close(unknown.back_physical_multiplier, 0.4780800000000001);
    close(unknown.full_magic_multiplier, 0.20601852631578949);
    let capped = calculate_defense_profile(input, &effects("AddAttrTolerace(10,125)")).unwrap();
    assert_eq!(capped.back_physical_multiplier, 0.);
    assert_eq!(capped.full_magic_multiplier, 0.);
    let invalid = DefenseInput {
        armor_res: -400,
        stats: StatVector::default(),
        ..input
    };
    assert_eq!(
        calculate_defense_profile(invalid, &effects("")).unwrap_err(),
        "undefined resistance multiplier"
    );
}
