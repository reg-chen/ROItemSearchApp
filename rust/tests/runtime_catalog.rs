#[path = "support/ruleset_fixture.rs"]
mod ruleset_fixture;

use ro_core::core::io::runtime_catalog::{GapState, RuntimeCatalog};
use std::path::Path;
#[test]
fn actual_shared_catalog_loads_and_selects_skill_tree() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source =
        ro_core::io::source_snapshot::SourceSnapshot::capture(&root.join("../data")).unwrap();
    let catalog = RuntimeCatalog::load_snapshot_with_embedded_profiles(&source).unwrap();
    let query = ro_core::core::tools::Catalog::load_with_snapshot(&source, &catalog).unwrap();
    // Compare compact hints with all query targets and regular catalog items, including negatives.
    let mut ids = std::collections::BTreeSet::new();
    for kind in [
        ro_core::core::tools::QueryKind::Enchant,
        ro_core::core::tools::QueryKind::Lapine,
    ] {
        ids.extend(
            query
                .targets(kind, "", true)
                .iter()
                .filter_map(|t| t.id.parse::<u64>().ok()),
        );
    }
    ids.extend(catalog.items.iter().map(|item| item.id));
    for id in ids {
        let key = id.to_string();
        let expected_slots: std::collections::BTreeSet<_> = query
            .routes(ro_core::core::tools::QueryKind::Enchant, &key, false)
            .iter()
            .filter_map(|row| row.id.rsplit_once(':')?.1.parse::<u8>().ok())
            .filter(|s| *s < 4)
            .collect();
        assert_eq!(
            catalog.enchant_slot_hints(id),
            expected_slots.into_iter().collect::<Vec<_>>(),
            "host {id}"
        );
        let expected_lapine = query
            .routes(ro_core::core::tools::QueryKind::Lapine, &key, true)
            .iter()
            .any(|route| route.id.starts_with("lapine:"));
        assert_eq!(
            catalog.lapine_target_hint(id).unwrap(),
            expected_lapine,
            "host {id}"
        );
    }
    // Different semantics for incomplete legacy source rows are preserved but
    // names/resources/slot counts come from one source parse during startup.
    let legacy = ro_core::io::adapters::names::NameIndex::from_iteminfo(
        source.text("iteminfo_new.lua").unwrap(),
        source.text("USER_iteminfo_new.lua").unwrap(),
    )
    .unwrap();
    assert!(
        catalog.items.legacy_name_index() == &legacy,
        "shared name index diverged from frozen ingress"
    );
    assert_eq!(catalog.source_fingerprint(), source.fingerprint());
    assert_eq!(
        catalog.roc_template().unwrap(),
        &serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(
            source.bytes("default.txt").unwrap()
        )
        .unwrap()
    );
    assert!(legacy.display_name(1000682).is_some());
    assert!(catalog.items.get(1000682).is_none());

    assert_eq!(query.enchant.len(), 204);
    assert_eq!(
        query
            .enchant
            .iter()
            .filter(|t| t.id < 90000000)
            .flat_map(|t| t.slots.values())
            .map(|slot| slot.rows.len())
            .sum::<usize>(),
        25617
    );
    assert!(catalog.placements.catalog.equipment_count() > 6000);
    assert!(catalog.placements.catalog.card_count() > 1000);
    assert!(catalog.placements.catalog.enchant_count() > 10000);
    assert_eq!(catalog.attacks.rule_count(), 346);
    assert_eq!(catalog.skill_triggers.rule_count(), 83);
    let tree = catalog.trees.for_job(4255, &catalog.skills).unwrap();
    assert_eq!(tree.chain.last().unwrap(), "Arch_Mage");
    assert_eq!(tree.points, vec![49, 49, 20, 69, 59]);
    assert!(!tree.nodes.is_empty());
    assert!(tree.nodes.iter().any(|n| n.id.is_some() && n.maximum > 0));
    // Display common novice skills without charging advanced job points or
    // silently granting a skill which the current occupation cannot learn.
    for id in catalog.trees.job_ids().filter(|id| *id != 0) {
        let tree = catalog.trees.for_job(id, &catalog.skills).unwrap();
        for (code, skill_id, max) in [
            ("NV_BASIC", "1", 9),
            ("NV_FIRSTAID", "142", 1),
            ("NV_TRICKDEAD", "143", 1),
        ] {
            let rows = tree
                .nodes
                .iter()
                .chain(&tree.common_nodes)
                .filter(|r| r.code == code)
                .collect::<Vec<_>>();
            assert_eq!(rows.len(), 1, "{id} {code}");
            assert_eq!(rows[0].id.as_deref(), Some(skill_id));
            assert_eq!(rows[0].maximum, max);
            let index = match code {
                "NV_BASIC" => 0,
                "NV_FIRSTAID" => 7,
                "NV_TRICKDEAD" => 14,
                _ => unreachable!(),
            };
            let pos = tree.layout.iter().find(|r| r.code == code).unwrap();
            assert_eq!((pos.group, pos.index), (0, index));
            assert_eq!(
                tree.layout
                    .iter()
                    .filter(|r| r.group == 0 && r.index == index)
                    .count(),
                1
            );

            assert!(catalog
                .skill_descriptions
                .as_ref()
                .unwrap()
                .contains_key(code));
        }
    }
    let taekwon = catalog.trees.for_job(4302, &catalog.skills).unwrap();
    for (code, position) in [
        ("TK_RUN", 1),
        ("TK_HIGHJUMP", 8),
        ("TK_HPTIME", 16),
        ("TK_SEVENWIND", 24),
    ] {
        let slot = taekwon.layout.iter().find(|row| row.code == code).unwrap();
        assert_eq!((slot.group, slot.index), (0, position));
    }
    // Both ingress paths must assemble the same immutable catalog from the
    // same captured sources and declared default ruleset.
    let profile = ruleset_fixture::TempRuleset::staged(&root.join("data"), "runtime-catalog");
    let assets = ro_core::io::rulesets::RulesetAssets::load(&profile.0).unwrap();
    let external = RuntimeCatalog::load_from_snapshot(&source, &assets).unwrap();
    assert_eq!(external.source_fingerprint(), catalog.source_fingerprint());
    assert_eq!(
        external.roc_template().unwrap(),
        catalog.roc_template().unwrap()
    );
    assert_eq!(external.item_codes, catalog.item_codes);
    assert_eq!(external.items.len(), catalog.items.len());
    assert_eq!(external.attacks.rule_count(), catalog.attacks.rule_count());
    assert_eq!(
        external.skill_triggers.rule_count(),
        catalog.skill_triggers.rule_count()
    );
    assert_eq!(external.skill_descriptions, catalog.skill_descriptions);
    assert_eq!(external.buffs.job_movement(), catalog.buffs.job_movement());
    assert_eq!(
        external
            .buffs
            .displays()
            .filter_map(|r| r.movement)
            .collect::<Vec<_>>(),
        catalog
            .buffs
            .displays()
            .filter_map(|r| r.movement)
            .collect::<Vec<_>>()
    );
    for id in catalog.trees.job_ids() {
        let expected = catalog.trees.for_job(id, &catalog.skills);
        let actual = external.trees.for_job(id, &external.skills);
        assert_eq!(
            actual.map(|view| serde_json::to_value(view).unwrap()),
            expected.map(|view| serde_json::to_value(view).unwrap()),
            "job {id}"
        );
        assert_eq!(
            external.skill_allocation(id).err(),
            catalog.skill_allocation(id).err(),
            "job {id}"
        );
    }
    assert!(catalog.trees.for_job(u32::MAX, &catalog.skills).is_err());
    assert!(catalog.gaps.iter().any(|g| g.state == GapState::Incomplete));
    println!("catalog iteminfo {}, equipment {}, cards {}, enchants {}, slot enchants {}, runes {}, job trees {}, gaps {}",catalog.items.len(),catalog.placements.catalog.equipment_count(),catalog.placements.catalog.card_count(),catalog.placements.catalog.enchant_count(),catalog.placements.catalog.slot_enchant_count(),catalog.runes.limits().len(),catalog.trees.job_ids().count(),catalog.gaps.len());
}
#[test]
fn skill_code_ambiguity_and_unknown_are_not_guessed() {
    use ro_core::core::io::runtime_catalog::SkillTreeCatalog;
    use ro_core::skills::SkillIndex;
    let profile = serde_json::json!({
    "schema_version":1,"source_sha256":{"test":"fixture"},
    "display_positions":{"Job":{"A":1,"B":8,"C":24}},
    "sources":{"positions":{"Job":["A","B","C"]},"extras":{},"definitions":{
    "A":{"maximum":10,"quest":false,"defaults":[],"overrides":{}},
    "B":{"maximum":5,"quest":true,"defaults":[{"code":"A","level":1}],"overrides":{}},
    "C":{"maximum":1,"quest":false,"defaults":[],"overrides":{}}
    }},
    "jobs":{"1":{"chain":["Job"],"points":[49],"groups":[["Job"]]}}
    });
    let csv = b"ID,Code\n1,A\n2,A\n3,B\n";
    let trees = SkillTreeCatalog::read(&serde_json::to_vec(&profile).unwrap(), csv).unwrap();
    let index = SkillIndex::read(csv).unwrap();
    let tree = trees.for_job(1, &index).unwrap();
    assert_eq!(
        tree.layout.iter().map(|p| p.index).collect::<Vec<_>>(),
        vec![1, 8, 24]
    );
    assert_eq!(tree.nodes[0].id, None);
    assert_eq!(tree.nodes[1].id.as_deref(), Some("3"));
    assert_eq!(tree.nodes[1].requires[0].id, None);
    assert_eq!(tree.nodes[2].id, None);
    assert!(tree.gaps.iter().any(|g| g.state == GapState::Ambiguous));
    assert!(tree.gaps.iter().any(|g| g.state == GapState::Incomplete));
}
