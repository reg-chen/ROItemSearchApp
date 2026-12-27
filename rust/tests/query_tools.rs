use ro_core::core::tools::{enchant, lapine, Catalog, QueryKind};
use std::path::Path;
use std::sync::LazyLock;
static DATA: LazyLock<Catalog> = LazyLock::new(|| {
    Catalog::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../data")).unwrap()
});

#[test]
fn actual_catalog_queries_and_route_ids() {
    let c = &*DATA;
    assert_eq!(c.enchant.len(), 199);
    assert_eq!(
        c.enchant
            .iter()
            .flat_map(|t| t.slots.values())
            .map(|s| s.rows.len())
            .sum::<usize>(),
        25617
    );
    assert_eq!(c.lapine.len(), 207);
    assert_eq!(c.reform.len(), 1437);
    assert_eq!(c.rune.len(), 43);
    for kind in [
        QueryKind::Enchant,
        QueryKind::Lapine,
        QueryKind::Reform,
        QueryKind::Rune,
    ] {
        let targets = c.targets(kind, "", true);
        assert!(!targets.is_empty());
        for target in &targets {
            for route in c.routes(kind, &target.id, true) {
                assert!(c.detail(kind, &target.id, &route.id).is_ok());
            }
        }
        assert!(c.detail(kind, "unrelated", "unrelated").is_err());
    }
    let all = c.targets(QueryKind::Lapine, "", true);
    let configured = c.targets(QueryKind::Lapine, "", false);
    assert!(all.len() > configured.len());
    let r = c
        .rune
        .iter()
        .flat_map(|s| s.runes.iter().map(move |r| (s, r)))
        .next()
        .unwrap();
    assert!(c
        .targets(QueryKind::Rune, &r.1.rune_id.to_string(), false)
        .iter()
        .any(|t| t.id == r.0.item_id.to_string()));
    let enchant_target = c
        .targets(QueryKind::Enchant, "", true)
        .into_iter()
        .next()
        .unwrap();
    let route = c
        .routes(QueryKind::Enchant, &enchant_target.id, true)
        .into_iter()
        .next()
        .unwrap();
    let detail = c
        .detail(QueryKind::Enchant, &enchant_target.id, &route.id)
        .unwrap();
    let r = detail.rows.iter().find(|r| r.can_apply).unwrap();
    assert_eq!(
        c.enchant_output(&enchant_target.id, &route.id, &r.id)
            .unwrap(),
        (r.item_id.unwrap(), r.slot_id.unwrap())
    );
}
#[test]
fn enchant_random_failure_and_upgrade_priority() {
    let tables = enchant::parse(
        r#"
Table[9] = CreateEnchantInfo()
Table[9]:SetSlotOrder(3)
Table[9]:AddTargetItem("SomeItem")
Table[9].Slot[3]:SetEnchant(0, "A", 20000)
Table[9].Slot[3]:SetEnchant(1, "A", 10000)
Table[9].Slot[3]:SetEnchant(0, "B", 10000)
Table[9].Slot[3]:AddRandomUpgradeEnchant("A", "C", 90000)
"#,
    )
    .unwrap();
    let slot = &tables[0].slots[&3];
    let general = enchant::candidates(slot, None);
    assert_eq!(general[0].rate, 30000);
    assert_eq!(enchant::pick(&general, 29999).unwrap().unwrap().output, "A");
    assert_eq!(enchant::pick(&general, 30000).unwrap().unwrap().output, "B");
    assert!(enchant::pick(&general, 40000).unwrap().is_none());
    let upgrade = enchant::candidates(slot, Some("A"));
    assert_eq!(upgrade[0].output, "C");
    assert!(enchant::pick(&upgrade, 90000).unwrap().is_none());
}
#[test]
fn lapine_group_probability_choices_templates_and_unknown_fields() {
    let source = r#"{"version":2,"extra":"keep","tables":{"BOX":{"groups":[{"name":"1","probability":50},{"name":"2","probability":100}],"rows":[{"group":"1","option_code":"A","probability":25.0,"min_value":1,"max_value":2},{"group":"2","option_code":"B","probability":150,"min_value":0,"max_value":0,"value_choices":[-2,4,-2],"note":"keep"}]}}}"#;
    let store = lapine::ProbabilityStore::read(source).unwrap();
    let profile = &store.tables["BOX"];
    let labels = [("A".into(), "+%d%%".into()), ("B".into(), "選擇%d".into())].into();
    let effects = [
        ("A".into(), "foo(%d)".into()),
        ("B".into(), "bar(%d)".into()),
    ]
    .into();
    // Group 1 skipped; group 2 normalized to 150 weight; select second distinct choice.
    let mut rolls = [0.8, 0.1, 0.9, 0.8].into_iter();
    let results = lapine::roll(profile, &labels, &effects, || rolls.next().unwrap()).unwrap();
    assert_eq!(results[0].selected, None);
    assert_eq!(results[1].option_roll_limit, Some(150.0));
    let selected = results[1].selected.as_ref().unwrap();
    assert_eq!(selected.value, 4);
    assert_eq!(selected.lua_effect, "bar(4)");
    assert_eq!(profile.rows[0].preview(&labels), "+1～2%");
    assert_eq!(profile.rows[1].preview(&labels), "選擇-2、4");
    let encoded: serde_json::Value = serde_json::from_str(&store.encode().unwrap()).unwrap();
    assert_eq!(encoded["extra"], "keep");
    assert_eq!(encoded["tables"]["BOX"]["rows"][1]["note"], "keep");
}
