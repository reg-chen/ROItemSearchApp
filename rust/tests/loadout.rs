use ro_core::aggregation::aggregate;
use ro_core::effects::Metric;
use ro_core::eval::{Context, ContextInputs, Value};
use ro_core::loadout::{InvocationPosition, LoadoutCatalog};
use ro_core::{Equipment, Id, ItemId};
use std::collections::HashMap;
use std::num::NonZeroU64;

fn item(id: u64) -> ItemId {
    ItemId(Id::Official(NonZeroU64::new(id).unwrap()))
}

#[test]
fn ordered_prepass_cards_and_set_execution() {
    let blocks = HashMap::from([
        (1, "Type = \"armor\"\nCombiitem = {4}\nOnStartEquip = function()\nAddExtParam(1, 41, GetSkillLevel(5227))\nend".into()),
        (2, "OnStartEquip = function()\nEnableSkill(5227, 5)\nend".into()),
        (3, "OnStartEquip = function()\nAddExtParam(1, 41, GetRefineLevel(GetLocation()))\nend".into()),
        (4, "Item = {1, 2}\nOnStartEquip = function()\nAddExtParam(1, 41, GetEquipGradeLevel(GetLocation()))\nend".into()),
    ]);
    let catalog = LoadoutCatalog::read(&blocks).unwrap();
    let gear = [
        Equipment {
            slot: 10,
            item: item(1),
            refine: 12,
            grade: 3,
            cards: vec![Some(item(3)), None, Some(item(3))],
            enchants: vec![],
        },
        Equipment {
            slot: 4,
            item: item(2),
            refine: 10,
            grade: 2,
            cards: vec![],
            enchants: vec![],
        },
    ];
    let result = catalog
        .evaluate(
            &gear,
            &ContextInputs::default(),
            &mut Context::default(),
            true,
        )
        .unwrap();
    assert_eq!(result.prepass.invocations.len(), 3);
    assert_eq!(result.effects.invocations.len(), 5);
    assert_eq!(
        result.effects.invocations[0].position,
        InvocationPosition::Equipment
    );
    assert_eq!(
        result.effects.invocations[1].position,
        InvocationPosition::Card(0)
    );
    assert_eq!(
        result.effects.invocations[2].position,
        InvocationPosition::Card(2)
    );
    assert_eq!(
        result.effects.invocations[4].position,
        InvocationPosition::Combo
    );
    assert!(result.effects.invocations[4].combo);
    assert_eq!(result.effects.invocations[4].slot, 10);
    let total = aggregate(&result.effects.reports).unwrap();
    let atk = &total.totals[0];
    assert_eq!(atk.key.metric, Metric::Parameter(41));
    assert_eq!(atk.exact.numerator(), 32);
    assert_eq!(atk.contributions.len(), 4);
}

#[test]
fn reused_context_never_inherits_previous_equipment_or_player() {
    let blocks = HashMap::from([
        (1, "Combiitem = {3}\nOnStartEquip = function()\nEnableSkill(5227, 5)\nSetInvestigate()\nend".into()),
        (2, "OnStartEquip = function()\nAddExtParam(1, 41, GetSkillLevel(5227))\nif GUSklv(266) == 1 then\nAddExtParam(1, 41, 11)\nend\nend".into()),
        (3, "Item = {1, 2}\nOnStartEquip = function()\nAddExtParam(1, 41, GetSkillLevel(5227))\nend".into()),
    ]);
    let catalog = LoadoutCatalog::read(&blocks).unwrap();
    let gear = [
        Equipment {
            slot: 10,
            item: item(1),
            refine: 12,
            grade: 3,
            cards: vec![],
            enchants: vec![],
        },
        Equipment {
            slot: 4,
            item: item(2),
            refine: 7,
            grade: 0,
            cards: vec![],
            enchants: vec![],
        },
    ];
    let input = ContextInputs {
        get_values: HashMap::from([(19, Value::Int(4255))]),
        learned_skills: HashMap::from([(28, 3)]),
        used_skills: [46].into(),
        pure_jobs: [2, 4255].into(),
        seed_variables: HashMap::from([("target_element".into(), Value::Int(4))]),
        ..ContextInputs::default()
    };
    let mut reused = Context::default();
    let worn = catalog.evaluate(&gear, &input, &mut reused, true).unwrap();
    assert_eq!(worn.effects.invocations.len(), 3);
    let total = aggregate(&worn.effects.reports).unwrap();
    let atk = total
        .totals
        .iter()
        .find(|b| b.key.metric == Metric::Parameter(41))
        .unwrap();
    assert_eq!(atk.exact.numerator(), 21);
    assert_eq!(reused.enabled_skills[&5227], 5);
    assert!(reused.used_skills.contains(&266));
    assert!(reused.used_skills.contains(&46));
    assert_eq!(reused.enabled_skills[&28], 3);
    for (equipment, inputs) in [
        (&gear[1..], &input),
        (&gear[..0], &input),
        (&gear[..], &input),
    ] {
        let actual = catalog
            .evaluate(equipment, inputs, &mut reused, true)
            .unwrap();
        let mut fresh = Context::default();
        let expected = catalog
            .evaluate(equipment, inputs, &mut fresh, true)
            .unwrap();
        assert_eq!(actual, expected);
        assert!(aggregate(&actual.effects.reports).is_ok());
        assert_eq!(reused, fresh);
        if equipment.len() < 2 {
            assert!(!reused.enabled_skills.contains_key(&5227));
            assert!(!reused.used_skills.contains(&266));
        }
    }
    let switched = ContextInputs {
        get_values: HashMap::from([(19, Value::Int(4252))]),
        pure_jobs: [1, 4252].into(),
        learned_skills: HashMap::from([(46, 7)]),
        ..ContextInputs::default()
    };
    let mut fresh = Context::default();
    assert_eq!(
        catalog
            .evaluate(&gear[1..], &switched, &mut reused, true)
            .unwrap(),
        catalog
            .evaluate(&gear[1..], &switched, &mut fresh, true)
            .unwrap()
    );
    assert_eq!(reused, fresh);
    assert_eq!(reused.enabled_skills, switched.learned_skills);
    assert!(reused.used_skills.is_empty());
    assert!(!reused.slot_items.contains_key(&10));
    assert!(!reused.variables.contains_key("target_element"));
}
