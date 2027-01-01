use ro_core::core::io::{catalog_search::SearchRequest, runtime_catalog::RuntimeCatalog};
use std::path::Path;
#[test]
fn actual_source_search_and_placement() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let c = RuntimeCatalog::load_with_embedded_profiles(&root.join("../data")).unwrap();
    let search = |value: serde_json::Value| {
        c.search(&serde_json::from_value::<SearchRequest>(value).unwrap())
    };
    let reference = |q: &str| {
        c.item_reference_search(q.into(), 0, None, None, None)
            .unwrap()
    };
    assert!(reference("501").total > 1);
    let exact = reference("\"501\"");
    assert_eq!(exact.total, 1);
    assert_eq!(exact.rows[0].id, "501");
    let jupiter = reference("\"朱比特輕甲-LT [1]\"");
    assert_eq!(jupiter.total, 1);
    assert_eq!(jupiter.rows[0].id, "450294");
    assert!(reference("朱比特%LT").rows.iter().any(|r| r.id == "450294"));
    assert!(reference("朱比特__-LT")
        .rows
        .iter()
        .any(|r| r.id == "450294"));
    assert_eq!(reference("\"朱比特\"").total, 0);
    let req: SearchRequest =
        serde_json::from_value(serde_json::json!({"kind":"equipment","query":"\"450294\""}))
            .unwrap();
    let exact_choices = c.search_choices(&req).unwrap();
    assert_eq!(exact_choices.total, 1);
    assert_eq!(exact_choices.rows[0].id, "450294");
    let equipment=search(serde_json::json!({"kind":"equipment","query":"491123","player":{"jobId":4255,"baseLevel":260},"slot":7})).unwrap();
    assert_eq!(equipment.rows[0].id, "491123");
    assert_eq!(equipment.rows[0].eligible, Some(true));
    assert!(equipment.rows[0].name.contains("墮落熾天使之戒"));
    let wrong=search(serde_json::json!({"kind":"equipment","query":"491123","player":{"jobId":4255,"baseLevel":260},"slot":8})).unwrap();
    assert_eq!(wrong.rows[0].eligible, Some(false));
    let filtered=search(serde_json::json!({"kind":"equipment","query":"491123","player":{"jobId":4255,"baseLevel":260},"slot":8,"eligibleOnly":true})).unwrap();
    assert_eq!(filtered.total, 0);
    let filtered=search(serde_json::json!({"kind":"equipment","player":{"jobId":4255,"baseLevel":260},"slot":7,"eligibleOnly":true,"limit":3})).unwrap();
    assert_eq!(filtered.rows.len(), 3);
    assert!(filtered.rows.iter().all(|r| r.eligible == Some(true)));
    for (kind, id, socket, expected) in [
        ("card", "4058", 0, true),
        ("card", "4058", 1, false),
        ("enchant", "310853", 3, true),
        ("enchant", "310853", 2, false),
    ] {
        let result = search(serde_json::json!({"kind":kind,"query":id,"hostId":"460020","slot":3,"socket":socket,"player":{"jobId":4255,"baseLevel":260}})).unwrap();
        assert_eq!(result.rows[0].id, id);
        assert_eq!(result.rows[0].eligible, Some(expected));
    }
    for (id, socket, expected) in [("4058", 0, "card"), ("310853", 3, "enchant")] {
        let rows=search(serde_json::json!({"kind":"attachment","query":id,"hostId":"460020","slot":3,"socket":socket,"eligibleOnly":true,"player":{"jobId":4255,"baseLevel":260}})).unwrap();
        assert_eq!(rows.rows[0].id, id);
        assert_eq!(
            serde_json::to_value(&rows.rows[0]).unwrap()["kind"],
            expected
        );
        assert_eq!(rows.rows[0].eligible, Some(true));
    }
    // Actual card sockets exclude enchant references, and non-card sockets
    // exclude cards, including the explicit forced-mode picker.
    let browse = |id: &str, socket: u8, enabled: bool, force: bool| {
        search(serde_json::json!({"kind":"attachment","query":id,"hostId":"19482","slot":10,"socket":socket,"eligibleOnly":true,"attachmentPartBrowse":enabled,"placementMode":if force {"forced"} else {"strict"},"player":{"jobId":4255,"baseLevel":260}})).unwrap()
    };
    assert_eq!(browse("313391", 3, false, false).total, 0);
    assert_eq!(
        browse("313391", 3, true, false).rows[0].eligible,
        Some(false)
    );
    assert_eq!(browse("4700", 3, true, false).rows[0].eligible, Some(true));
    assert_eq!(browse("4058", 0, true, false).total, 0);
    assert_eq!(browse("4010", 0, true, false).rows[0].eligible, Some(true));
    for force in [false, true] {
        assert_eq!(browse("313391", 0, true, force).total, 0);
        assert_eq!(browse("4700", 0, true, force).total, 0);
        assert_eq!(browse("4010", 3, true, force).total, 0);
    }
    // Exhaustive list checks for actual 0/1/3/4-hole hosts; no invented
    // socket capacity and no mixed types even when all_items is requested.
    for (host, slot, count) in [
        ("19482", 10, 1),
        ("1601", 4, 3),
        ("1602", 4, 4),
        ("1603", 4, 0),
    ] {
        let id = ro_core::ItemId(ro_core::Id::Official(
            std::num::NonZeroU64::new(host.parse().unwrap()).unwrap(),
        ));
        assert_eq!(
            c.placements.catalog.card_sockets(&id),
            Some(count),
            "{host}"
        );
        for socket in 0..4 {
            let req = serde_json::from_value::<SearchRequest>(serde_json::json!({"kind":"attachment","hostId":host,"slot":slot,"socket":socket,"eligibleOnly":true,"attachmentPartBrowse":true,"player":{"jobId":4255,"baseLevel":260}})).unwrap();
            let choices = c.search_choices(&req).unwrap();
            let expected = if socket < count { "card" } else { "enchant" };
            assert!(!choices.rows.is_empty(), "{host} {socket}");
            assert!(
                choices
                    .rows
                    .iter()
                    .all(|r| serde_json::to_value(r.kind).unwrap() == expected),
                "{host} {socket}"
            );
        }
    }
    let raw_override = search(serde_json::json!({"kind":"attachment","hostId":"19482","slot":10,"socket":0,"allItems":true,"attachmentPartBrowse":true,"eligibleOnly":true,"player":{"jobId":4255,"baseLevel":260}})).unwrap();
    assert!(!raw_override.rows.is_empty());
    assert!(raw_override
        .rows
        .iter()
        .all(|row| serde_json::to_value(row.kind).unwrap() == "card"));
    let missing = search(serde_json::json!({"kind":"attachment","slot":10,"socket":0,"eligibleOnly":true,"attachmentPartBrowse":true,"player":{"jobId":4255,"baseLevel":260}})).unwrap();
    assert_eq!(missing.total, 0);
    let all=search(serde_json::json!({"kind":"equipment","query":"501","allItems":true,"slot":7,"player":{"jobId":4255,"baseLevel":260}})).unwrap();
    assert_eq!(all.rows[0].id, "501");
    assert_eq!(all.rows[0].eligible, Some(false));
    assert_eq!(
        serde_json::to_value(&all.rows[0]).unwrap()["kind"],
        "unknown"
    );
    let all=search(serde_json::json!({"kind":"equipment","query":"4058","allItems":true,"slot":7,"player":{"jobId":4255,"baseLevel":260}})).unwrap();
    assert_eq!(all.rows[0].id, "4058");
    assert_eq!(all.rows[0].eligible, Some(false));
    let sources = c
        .item_sources(&[
            "490976".into(),
            "490508".into(),
            "4058".into(),
            "18446744073709551615".into(),
        ])
        .unwrap();
    assert_eq!(sources.evaluation_status, "source_only");
    let medal = sources.items.iter().find(|r| r.id == "490976").unwrap();
    assert!(medal.name.as_deref().unwrap().contains("凱渥寶樂格勳章"));
    assert!(medal
        .raw_program
        .iter()
        .any(|l| l.contains("GetRefineLevel")));
    let set = sources.sets.iter().find(|s| s.id == "2000004883").unwrap();
    assert!(set.source_complete && set.all_members_present);
    assert_eq!(
        set.members
            .iter()
            .map(|m| m.id.as_str())
            .collect::<Vec<_>>(),
        vec!["490976", "490508"]
    );
    assert!(!set.raw_program.is_empty());
    let stones = c.item_sources(&["311425".into()]).unwrap();
    let set = stones.sets.iter().find(|s| s.id == "2000003066").unwrap();
    assert_eq!(
        set.members
            .iter()
            .map(|member| member.id.as_str())
            .collect::<Vec<_>>(),
        vec!["311426", "311425"]
    );
    assert!(!set.all_members_present);
    assert_eq!(
        sources
            .items
            .iter()
            .find(|r| r.id == "18446744073709551615")
            .unwrap()
            .program_state,
        "missing"
    );
    assert!(c.item_sources(&vec!["1".into(); 65]).is_err());
    assert!(
        !c.item_sources(&["490976".into()])
            .unwrap()
            .sets
            .iter()
            .find(|r| r.id == "2000004883")
            .unwrap()
            .all_members_present
    );
    let skill=search(serde_json::json!({"kind":"skill","query":"WL_CHAINLIGHTNING","player":{"jobId":4255,"baseLevel":260}})).unwrap();
    assert_eq!(skill.rows[0].id, "2214");
    assert_eq!(skill.rows[0].level, Some(5));
    assert!(!skill.rows[0].name.is_empty());
    let monster = search(serde_json::json!({"kind":"monster","query":"21064"})).unwrap();
    assert_eq!(monster.rows[0].id, "21064");
    // A complete local source is selectable. An incomplete source remains
    // visible for discovery but cannot be applied as a real target.
    assert_eq!(monster.rows[0].eligible, Some(true));
    assert_eq!(
        monster.rows[0].reason.as_deref(),
        Some("local source snapshot; not a live API query")
    );
    let snapshot = c.monster_snapshot(21064).unwrap();
    assert_eq!(snapshot.monster_id, 21064);
    assert_eq!(
        (snapshot.size_id, snapshot.def_before, snapshot.def_after),
        (0, 50, 0)
    );
    let incomplete = search(serde_json::json!({"kind":"monster","query":"22669"})).unwrap();
    assert_eq!(incomplete.rows[0].id, "22669");
    assert_eq!(incomplete.rows[0].eligible, Some(false));
    assert!(incomplete.rows[0].reason.is_some());
    assert!(c.monster_snapshot(22669).is_err());
    let rune = search(serde_json::json!({"kind":"rune","query":"冰河武器"})).unwrap();
    assert_eq!(rune.rows[0].id, "1260024");
    let glacier = vec![
        "2組套裝效果。",
        "ATK+35，MATK+35。",
        "",
        "4組套裝效果。",
        "P.ATK+2，S.MATK+2。",
        "強化每+5，",
        "P.ATK再+1，S.MATK再+1。",
        "",
        "6組套裝效果。",
        "近距離物理傷害+4%，",
        "遠距離物理傷害+4%，",
        "全屬性魔法傷害+3%。",
    ];
    assert_eq!(rune.rows[0].description, glacier);
    assert_eq!(rune.rows[0].eligible, None);
    assert_eq!(rune.rows[0].reason, None);
    let request = serde_json::from_value::<SearchRequest>(
        serde_json::json!({"kind":"rune","query":"冰河武器"}),
    )
    .unwrap();
    assert_eq!(
        c.search_choices(&request).unwrap().rows[0].description,
        glacier
    );
    let doubt = search(serde_json::json!({"kind":"rune","query":"1260000"})).unwrap();
    assert_eq!(doubt.rows[0].name, "神秘零件");
    assert_eq!(
        doubt.rows[0].description,
        vec![
            "2組套裝效果。",
            "強化每+3，",
            "ATK+2，MATK+2。",
            "",
            "4組套裝效果。",
            "對全體型魔物的",
            "物理/魔法傷害+1%，",
            "ATK+10，MATK+10。"
        ]
    );
    let page = search(serde_json::json!({"kind":"equipment","limit":1})).unwrap();
    let next = search(serde_json::json!({"kind":"equipment","limit":1,"offset":1})).unwrap();
    assert!(page.truncated && next.truncated && page.total == next.total);
    assert_ne!(page.rows[0].id, next.rows[0].id);
    assert!(search(serde_json::json!({"kind":"equipment","limit":101})).is_err());
    assert!(search(serde_json::json!({"kind":"enchant","hostId":"bad"})).is_err());
    assert!(search(serde_json::json!({"kind":"card","socket":4})).is_err());
}

#[test]
fn complete_original_context_selector_keeps_every_matching_equipment() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let catalog = RuntimeCatalog::load_with_embedded_profiles(&root.join("../data")).unwrap();
    let request=serde_json::from_value::<SearchRequest>(serde_json::json!({"kind":"equipment","query":"","player":{"jobId":4255,"baseLevel":275},"slot":3,"eligibleOnly":true,"limit":80})).unwrap();
    let paged = catalog.search(&request).unwrap();
    let complete = catalog.search_choices(&request).unwrap();
    assert!(complete.total > 80);
    assert_eq!(complete.total, paged.total);
    assert_eq!(complete.rows.len(), complete.total);
    assert!(!complete.truncated);
    assert!(complete
        .rows
        .iter()
        .all(|row| row.eligible == Some(true) && row.description.is_empty()));
    assert!(complete.rows.iter().any(|row| row.id == "460020"));
}

#[test]
fn item_reference_categories_filter_before_paging_and_preserve_exact_ids() {
    use ro_core::core::io::catalog_search::ReferenceCategory as C;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let catalog = RuntimeCatalog::load_with_embedded_profiles(&root.join("../data")).unwrap();
    let all = catalog
        .item_reference_search(String::new(), 0, None, None, None)
        .unwrap();
    let mut primary_total = 0;
    for kind in [
        C::Equipment,
        C::Weapon,
        C::Armor,
        C::Costume,
        C::Shadow,
        C::Card,
        C::Enchant,
        C::Pet,
        C::Consumable,
        C::Unknown,
    ] {
        let first = catalog
            .item_reference_search(String::new(), 0, Some(kind), None, None)
            .unwrap();
        assert!(first.total > 0, "{kind:?}");
        assert!(first.total < all.total);
        if !matches!(kind, C::Weapon | C::Armor) {
            primary_total += first.total;
        }
        if first.truncated {
            let second = catalog
                .item_reference_search(String::new(), 100, Some(kind), None, None)
                .unwrap();
            assert_eq!(first.total, second.total);
            assert_eq!(second.offset, 100);
            assert!(!second
                .rows
                .iter()
                .any(|row| first.rows.iter().any(|item| item.id == row.id)));
        }
    }
    assert_eq!(
        primary_total, all.total,
        "primary facets partition the catalog"
    );
    let find = |id: &str, cat: C, slot: Option<u16>, weapon: Option<u32>| {
        catalog
            .item_reference_search(id.into(), 0, Some(cat), slot, weapon)
            .unwrap()
            .rows
            .iter()
            .any(|r| r.id == id)
    };
    assert!(find("501", C::Consumable, None, None));
    // Real shadow MATK and classic stat enchantments, whether or not a
    // currently supported executable host/socket route exists.
    for id in [
        "310988", "310989", "4700", "4701", "4710", "4720", "4730", "4740", "4750",
    ] {
        assert!(find(id, C::Enchant, None, None), "missing enchant {id}");
    }
    // Real accessory names match the legacy costume attachment keyword
    // 貪婪, but their iteminfo series is equipment. Do not reclassify them
    // when the user chooses the enchantment facet.
    for id in ["2829", "2983"] {
        assert!(find(id, C::Armor, None, None), "{id}");
        assert!(!find(id, C::Enchant, None, None), "{id}");
    }
    for id in ["16341", "14726"] {
        assert!(!find(id, C::Enchant, None, None), "non-enchant box {id}");
    }
    assert!(find("29046", C::Enchant, None, None)); // Actual Greed costume effect
    assert!(find("25062", C::Enchant, None, None)); // Greed stone (source description)
    assert!(!find("25062", C::Armor, None, None));

    assert!(find("4058", C::Card, None, None));
    assert!(find("4058", C::Card, Some(3), None));
    assert!(!find("4058", C::Card, Some(2), None));
    assert!(find("480096", C::Costume, Some(44), None));
    assert!(!find("480096", C::Equipment, None, None));
    assert!(find("24296", C::Shadow, Some(31), None));
    assert!(!find("24296", C::Armor, None, None));
    assert!(!find("4058", C::Pet, None, None));
    assert!(find("400958", C::Armor, Some(10), None));
    assert!(!find("400958", C::Armor, Some(2), None));
    assert!(find("420523", C::Armor, Some(12), None));
    use ro_core::core::io::catalog_search::{ReferencePart as P, ReferencePartGroup as G};
    let by_part = |id: &str, cat: C, part: P| {
        catalog
            .item_reference_search_part(id.into(), 0, Some(cat), Some(part), None)
            .unwrap()
            .rows
            .iter()
            .any(|row| row.id == id)
    };
    // Real TW iteminfo examples: all four possible combined headgear patterns,
    // their costume counterparts, three accessory types, and generic cards.
    for (cat, id, group, other) in [
        (C::Armor, "5502", G::UpperMiddle, 10),
        (C::Armor, "5314", G::MiddleLower, 11),
        (C::Armor, "5483", G::UpperLower, 12),
        (C::Armor, "19217", G::UpperMiddleLower, 10),
        (C::Costume, "430001", G::UpperMiddle, 41),
        (C::Costume, "31505", G::MiddleLower, 42),
        (C::Costume, "20217", G::UpperLower, 43),
        (C::Costume, "20468", G::UpperMiddleLower, 41),
    ] {
        assert!(by_part(id, cat, P::Group(group)), "{id}: {group:?}");
        assert!(!by_part(id, cat, P::Slot(other)), "{id}: single slot");
        for alternate in [
            G::UpperMiddle,
            G::MiddleLower,
            G::UpperLower,
            G::UpperMiddleLower,
        ] {
            assert_eq!(
                by_part(id, cat, P::Group(alternate)),
                group == alternate,
                "{id}: {alternate:?}"
            );
        }
    }
    for (cat, common, left, right) in [
        (C::Armor, "16627", "28495", "32248"),
        (C::Card, "4415", "27183", "300020"),
    ] {
        assert!(by_part(common, cat, P::Group(G::AccessoryAll)));
        assert!(!by_part(common, cat, P::Slot(7)));
        assert!(!by_part(common, cat, P::Slot(8)));
        assert!(by_part(left, cat, P::Slot(8)));
        assert!(by_part(right, cat, P::Slot(7)));
        assert!(!by_part(left, cat, P::Group(G::AccessoryAll)));
        assert!(!by_part(right, cat, P::Group(G::AccessoryAll)));
    }
    assert!(by_part("27124", C::Card, P::Group(G::UpperMiddleLower)));
    assert!(!by_part("27124", C::Card, P::Slot(10)));
    assert!(catalog
        .item_reference_search_part(
            String::new(),
            0,
            Some(C::Weapon),
            Some(P::Group(G::UpperMiddle)),
            None
        )
        .is_err());
    assert!(catalog
        .item_reference_search_part(
            String::new(),
            0,
            Some(C::Armor),
            Some(P::Group(G::AccessoryAll)),
            Some(1)
        )
        .is_err());
    // Do not confuse typed reference groups with synthetic character slot IDs.
    assert_eq!(
        serde_json::from_str::<P>(r#""upper_middle""#).unwrap(),
        P::Group(G::UpperMiddle)
    );
    assert_eq!(serde_json::from_str::<P>("10").unwrap(), P::Slot(10));

    assert!(catalog
        .item_reference_search(String::new(), 0, Some(C::Pet), Some(10), None)
        .is_err());
    assert!(catalog
        .item_reference_search(String::new(), 0, Some(C::Armor), None, Some(1))
        .is_err());
    let weapons = catalog
        .item_reference_search(String::new(), 0, Some(C::Weapon), None, Some(1))
        .unwrap();
    assert!(weapons.total > 0);
    for r in weapons.rows {
        use ro_core::core::entities::item_metadata::ItemField;
        assert_eq!(
            catalog
                .programs
                .item_metadata(r.id.parse().unwrap())
                .unwrap()
                .value(ItemField::WeaponClass),
            Some(1)
        );
    }
}

#[test]
fn reference_enchantments_cover_the_entire_official_tool_output_catalog() {
    use ro_core::core::io::{
        catalog_search::ReferenceCategory as C,
        enchant_source::{item_db, reference_enchantment_ids, resolve_item_code},
        item_info::ItemInfoCatalog,
        source_snapshot::SourceSnapshot,
    };
    use ro_core::core::tools::Catalog;
    use std::collections::BTreeSet;

    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
    let snapshot = SourceSnapshot::capture(&path).unwrap();
    let runtime = RuntimeCatalog::load_snapshot_with_embedded_profiles(&snapshot).unwrap();
    let tools = Catalog::load_with_snapshot(&snapshot, &runtime).unwrap();
    let items = ItemInfoCatalog::read(
        snapshot.text("iteminfo_new.lua").unwrap(),
        snapshot.text("USER_iteminfo_new.lua").unwrap(),
    )
    .unwrap();
    let db = item_db(snapshot.text("ItemDBNameTbl.lua").unwrap()).unwrap();
    let expected = reference_enchantment_ids(&tools.enchant, &db, items.legacy_name_index());
    let mut actual = BTreeSet::new();
    let mut offset = 0;
    loop {
        let page = runtime
            .item_reference_search(String::new(), offset, Some(C::Enchant), None, None)
            .unwrap();
        let count = page.rows.len();
        actual.extend(
            page.rows
                .into_iter()
                .map(|row| row.id.parse::<u64>().unwrap()),
        );
        if !page.truncated {
            break;
        }
        assert!(count > 0);
        offset += count as u32;
    }
    let missing_info = expected
        .iter()
        .filter(|&&id| items.get(id).is_none())
        .count();
    let missing: Vec<_> = expected
        .iter()
        .filter(|&&id| items.get(id).is_some() && !actual.contains(&id))
        .collect();
    println!(
        "Enchant tool: {} exact output/upgrade IDs, {} missing iteminfo, {} reference results",
        expected.len(),
        missing_info,
        actual.len()
    );
    assert!(expected.len() > 2000);
    assert!(
        missing.is_empty(),
        "tool outputs absent from reference facet: {missing:?}"
    );

    // Every executable enchant from the official tool must be registered as
    // a candidate, even if the source host uses an alternate occupation name.
    // Reference-only/non-executable results remain visible but not selectable.
    let missing_selectable: Vec<_> = expected
        .iter()
        .filter(|&&id| {
            runtime.programs.has_equip_effect_definition(id)
                && !runtime.placements.search_kinds.get(&id).is_some_and(|k| {
                    k.contains(&ro_core::core::io::official_placement::SourceKind::Enchant)
                })
        })
        .collect();
    assert!(
        missing_selectable.is_empty(),
        "executable tool outputs missing from selector: {missing_selectable:?}"
    );

    for (job, socket, expected) in [(4306, 2, true), (4306, 3, false), (4255, 2, false)] {
        let request: SearchRequest = serde_json::from_value(serde_json::json!({
            "kind": "attachment", "hostId": "470238", "slot": 6, "socket": socket,
            "eligibleOnly": true, "player": {"jobId": job, "baseLevel": 260}
        }))
        .unwrap();
        let rows = runtime.search_choices(&request).unwrap().rows;
        for id in ["312805", "312806"] {
            assert_eq!(
                rows.iter().any(|row| row.id == id),
                expected,
                "Night Watch source route {job} {socket} {id}"
            );
        }
    }

    // Same data snapshot as the item and enchant tools, and the actual
    // compact main-screen candidate endpoint, not a separate UI allowlist.
    let choices_at = |host: u64, job: u32, slot: u16, socket: u8| {
        let request: SearchRequest = serde_json::from_value(serde_json::json!({
            "kind": "attachment", "hostId": host.to_string(), "slot": slot,
            "socket": socket, "eligibleOnly": true, "placementMode": "strict",
            "player": {"jobId": job, "baseLevel": 260}
        }))
        .unwrap();
        runtime
            .search_choices(&request)
            .unwrap()
            .rows
            .into_iter()
            .map(|row| row.id.parse::<u64>().unwrap())
            .collect::<BTreeSet<_>>()
    };
    let choices = |host, job, socket| choices_at(host, job, 10, socket);
    let resolve = |code: &str| resolve_item_code(&db, items.legacy_name_index(), code);
    // Verify every member of each reviewed NPC family, not selected hats.
    // Independently read the numeric source: equality rules out false positives
    // (new-star crown enchants, wrong slots, etc.) as well as false negatives.
    let npc: serde_json::Value =
        serde_json::from_str(include_str!("../data/json/npc_enchants.json")).unwrap();
    let official = |id| {
        ro_core::ItemId(ro_core::Id::Official(
            std::num::NonZeroU64::new(id).unwrap(),
        ))
    };
    let mut host_count = 0;
    for table in npc["tables"].as_array().unwrap() {
        for host in table["hosts"].as_array().unwrap() {
            let host = host.as_u64().unwrap();
            let (slot, job) = [
                10, 11, 12, 2, 3, 4, 5, 6, 7, 8, 30, 31, 32, 33, 34, 35, 41, 42, 43, 44,
            ]
            .into_iter()
            .find_map(|slot| {
                runtime
                    .trees
                    .job_ids()
                    .find(|&job_id| {
                        runtime
                            .placements
                            .catalog
                            .equipment_candidate(
                                ro_core::legality::Player {
                                    job_id,
                                    base_level: 260,
                                },
                                slot,
                                &official(host),
                            )
                            .is_ok()
                    })
                    .map(|job| (slot, job))
            })
            .unwrap_or_else(|| panic!("unregistered NPC host {host}"));
            host_count += 1;
            let routes = tools.routes(
                ro_core::core::tools::QueryKind::Enchant,
                &host.to_string(),
                true,
            );
            assert_eq!(
                routes.len(),
                table["slots"].as_object().unwrap().len(),
                "{host}"
            );
            for socket in 1..4 {
                let expected: BTreeSet<_> = table["slots"][socket.to_string()]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|id| id.as_u64().unwrap())
                    .filter(|&id| runtime.programs.has_equip_effect_definition(id))
                    .collect();
                let rows = choices_at(host, job, slot, socket);
                assert_eq!(rows, expected, "NPC {host} socket {socket}");
                if expected.is_empty() {
                    continue;
                }
                let route = routes
                    .iter()
                    .find(|r| r.id.ends_with(&format!(":{socket}")))
                    .unwrap();
                let detail = tools
                    .detail(
                        ro_core::core::tools::QueryKind::Enchant,
                        &host.to_string(),
                        &route.id,
                    )
                    .unwrap();
                assert!(!detail.can_random);
                let tool_ids: BTreeSet<_> = detail
                    .rows
                    .iter()
                    .filter_map(|r| r.item_id)
                    .filter(|&id| runtime.programs.has_equip_effect_definition(id))
                    .collect();
                assert_eq!(rows, tool_ids, "tool {host} socket {socket}");
            }
        }
    }
    assert_eq!(host_count, 55);
    for (host, job) in [(19482, 4255), (19484, 4257), (400039, 4307)] {
        let known = match host {
            19482 => [29074, 4712, 4700],
            19484 => [29085, 29689, 4750],
            _ => [300066, 4751, 4710],
        };
        for (index, item) in known.into_iter().enumerate() {
            assert!(choices(host, job, index as u8 + 1).contains(&item));
        }
    }
    // Complete table examples: compare each socket directly against the
    // source occurrence rows used by the enchant tool. No fallback leakage.
    for (host, job) in [(400529, 4252), (400535, 4255), (400545, 4307)] {
        let tables: Vec<_> = tools
            .enchant
            .iter()
            .filter(|table| table.targets.iter().any(|code| resolve(code) == Some(host)))
            .collect();
        assert!(!tables.is_empty());
        for socket in 1..4 {
            let source: BTreeSet<_> = tables
                .iter()
                .filter_map(|table| table.slots.get(&socket))
                .flat_map(|slot| &slot.rows)
                .flat_map(|row| std::iter::once(row.output.as_str()).chain(row.from.as_deref()))
                .filter_map(resolve)
                .filter(|id| runtime.programs.has_equip_effect_definition(*id))
                .collect();
            let rows = choices(host, job, socket);
            println!("authoritative head {host}, socket {socket}: {}", rows.len());
            assert!(!rows.is_empty());
            assert_eq!(rows, source);
        }
    }
}

#[test]
fn equipment_selector_shares_forced_policy_and_keeps_raw_reference_separate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let c = RuntimeCatalog::load_with_embedded_profiles(&root.join("../data")).unwrap();
    let player = serde_json::json!({"jobId":4255,"baseLevel":260});
    let req = |kind, query, slot, socket, host: Option<&str>| {
        serde_json::json!({"kind":kind,"query":query,"slot":slot,"socket":socket,
            "hostId":host,"player":player,"eligibleOnly":true})
    };
    for (kind, id, slot, socket, host, code) in [
        ("equipment", "491123", 8, None, None, "wrong_equipment_slot"),
        (
            "card",
            "4005",
            3,
            Some(1),
            Some("460020"),
            "wrong_card_target",
        ),
        (
            "enchant",
            "310853",
            3,
            Some(2),
            Some("460020"),
            "unverified_enchant",
        ),
    ] {
        let mut value = req(kind, id, slot, socket, host);
        let request = |value| serde_json::from_value::<SearchRequest>(value).unwrap();
        let strict = c.search_choices(&request(value.clone())).unwrap();
        assert!(!strict.rows.iter().any(|r| r.id == id));
        value["placementMode"] = serde_json::json!("forced");
        let forced = c.search_choices(&request(value)).unwrap();
        let row = forced.rows.iter().find(|r| r.id == id).unwrap();
        assert_eq!(row.eligible, Some(true));
        assert!(row.forced);
        assert!(row.placement_issues.iter().any(|i| i.code == code));
    }
    for (kind, id) in [
        ("card", "4005"),
        ("enchant", "310853"),
        ("attachment", "4005"),
        ("attachment", "310853"),
    ] {
        let mut value = req(kind, id, 4, Some(3), None);
        value["attachmentPartBrowse"] = serde_json::json!(true);
        let request = |value| serde_json::from_value::<SearchRequest>(value).unwrap();
        assert!(!c
            .search_choices(&request(value.clone()))
            .unwrap()
            .rows
            .iter()
            .any(|r| r.id == id));
        value["placementMode"] = serde_json::json!("forced");
        let page = c.search_choices(&request(value)).unwrap();
        assert!(page.rows.iter().any(|r| r.id == id
            && r.forced
            && r.eligible == Some(true)
            && r.placement_issues
                .iter()
                .any(|i| i.code == "attachment_without_host")));
    }
    let request: SearchRequest = serde_json::from_value(serde_json::json!({
        "kind":"equipment","query":"501","allItems":true,"player":player,"slot":7
    }))
    .unwrap();
    assert!(!c
        .search_choices(&request)
        .unwrap()
        .rows
        .iter()
        .any(|r| r.id == "501"));
    assert!(c
        .item_reference_search("501".into(), 0, None, None, None)
        .unwrap()
        .rows
        .iter()
        .any(|r| r.id == "501"));
    let id = ro_core::ItemId(ro_core::Id::Official(
        std::num::NonZeroU64::new(640034).unwrap(),
    ));
    assert!(c.equipment_occupies_offhand(
        ro_core::legality::Player {
            job_id: 4255,
            base_level: 260
        },
        &id
    ));
    let request: SearchRequest =
        serde_json::from_value(req("equipment", "640034", 4, None, None)).unwrap();
    let choices = c.search_choices(&request).unwrap();
    let row = choices.rows.iter().find(|r| r.id == "640034").unwrap();
    assert_eq!(row.occupies_offhand, Some(true));
    assert_eq!(serde_json::to_value(row).unwrap()["occupiesOffhand"], true);
}
