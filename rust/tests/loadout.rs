use ro_core::aggregation::aggregate;
use ro_core::effects::Metric;
use ro_core::eval::Context;
use ro_core::loadout::LoadoutCatalog;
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
            cards: vec![Some(item(3)), Some(item(3))],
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
        .evaluate(&gear, &mut Context::default(), true)
        .unwrap();
    assert_eq!(result.prepass.invocations.len(), 3);
    assert_eq!(result.effects.invocations.len(), 5);
    assert!(result.effects.invocations[4].combo);
    assert_eq!(result.effects.invocations[4].slot, 10);
    let total = aggregate(&result.effects.reports).unwrap();
    let atk = &total.totals[0];
    assert_eq!(atk.key.metric, Metric::Parameter(41));
    assert_eq!(atk.exact.numerator(), 32);
    assert_eq!(atk.contributions.len(), 4);
}
