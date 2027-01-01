use ro_core::{buffs::BuffCatalog, trigger_rules::AttackTriggerCatalog};
#[test]
fn real_source_labels_keep_typed_identity() {
    let buffs = BuffCatalog::read(
        include_bytes!("../fixtures/migrated_catalogs/buff_entries.json"),
        include_str!("../../data/skillbuff.lua"),
    )
    .unwrap();
    let rows = buffs.displays().collect::<Vec<_>>();
    assert_eq!(rows.len(), 226);
    assert_eq!(rows[0].label, "掉寶呆(本次)1208-1222");
    assert_eq!(rows[0].category, "npc");
    assert_eq!(
        rows.iter().map(|r| r.id).collect::<Vec<_>>(),
        buffs.selected_ids().collect::<Vec<_>>()
    );
    let attack = AttackTriggerCatalog::read(include_bytes!(
        "../fixtures/migrated_catalogs/attack_triggers.json"
    ))
    .unwrap();
    let ids = attack.rule_ids().collect::<Vec<_>>();
    let row = attack.display(ids[0]).unwrap();
    assert_eq!(row.id, ids[0]);
    assert_eq!(row.label, "太九連 [2]");
    assert_eq!(row.attack_label, "物理攻擊時");
    assert_eq!(row.seconds, Some(10));
    assert!(!row.description.is_empty());
    assert!(ids.iter().all(|id| attack.display(*id).is_some()));
}
