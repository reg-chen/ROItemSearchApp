use ro_core::enchant_source::{item_db, parse_occurrences};
use ro_core::item_info::ItemInfoCatalog;
use ro_core::legality::{Attachment, Player};
use ro_core::loadout::LoadoutCatalog;
use ro_core::official_placement::{OfficialPlacements, SourceKind, SourceRules, UnresolvedReason};
use ro_core::stats::JobCatalog;
use ro_core::trigger_rules::AttackTriggerCatalog;
use ro_core::{Equipment, Id, ItemId};
use serde::Deserialize;
use std::num::NonZeroU64;
use std::path::Path;
use std::sync::LazyLock;

fn official(id: u64) -> ItemId {
    ItemId(Id::Official(NonZeroU64::new(id).unwrap()))
}
struct Data {
    items: ItemInfoCatalog,
    programs: LoadoutCatalog,
    rules: SourceRules,
    placement: OfficialPlacements,
}
static DATA: LazyLock<Data> = LazyLock::new(|| {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
    let read = |file: &str| std::fs::read_to_string(root.join(file)).unwrap();
    let items =
        ItemInfoCatalog::read(&read("iteminfo_new.lua"), &read("USER_iteminfo_new.lua")).unwrap();
    let attacks =
        AttackTriggerCatalog::read(include_bytes!("../data/json/attack_triggers.json")).unwrap();
    let programs = LoadoutCatalog::read_with_overrides(
        &read("EquipmentProperties.lua"),
        include_bytes!("../data/json/equipment_overrides.json"),
        include_str!("../data/lua/custom/equipment_overrides.lua"),
    )
    .unwrap()
    .with_trigger_attachments(&attacks, |id| items.get(id).is_some());
    let jobs = JobCatalog::read(include_str!("../data/json/jobs.json")).unwrap();
    let rules = SourceRules::read(
        include_bytes!("../data/json/placement_profiles.json"),
        read("equipment_slot_rules.json").as_bytes(),
        include_bytes!("../data/json/legacy_job_names.json"),
        &jobs,
    )
    .unwrap();
    let codes = item_db(&read("ItemDBNameTbl.lua")).unwrap();
    let tables = parse_occurrences(&read("EnchantList.lua")).unwrap();
    let placement =
        OfficialPlacements::register(&items, &programs, &rules, &codes, &tables).unwrap();
    Data {
        items,
        programs,
        rules,
        placement,
    }
});
fn player(job_id: u32, base_level: u16) -> Player {
    Player { job_id, base_level }
}
fn piece(slot: u16, id: u64) -> Equipment {
    Equipment {
        slot,
        item: official(id),
        refine: 0,
        grade: 0,
        cards: vec![None; 4],
        enchants: vec![None; 4],
    }
}

#[test]
fn actual_official_catalog_and_exact_enchant_route() {
    let d = &*DATA;
    let catalog = &d.placement.catalog;
    println!(
        "iteminfo={}, equipment={}, cards={}, exact enchants={}, slot enchants={}",
        d.items.len(),
        catalog.equipment_count(),
        catalog.card_count(),
        catalog.enchant_count(),
        catalog.slot_enchant_count()
    );
    for (reason, ids) in &d.placement.audit.unresolved {
        println!("{reason:?}: {}", ids.len());
    }
    println!(
        "ambiguous/unresolved enchant codes={}, rejected routes={}",
        d.placement.audit.unresolved_enchant_codes.len(),
        d.placement.audit.rejected_route_count
    );
    assert!(catalog.equipment_count() > 6000);
    assert!(catalog.card_count() > 1000);
    assert!(catalog.enchant_count() > 10000);
    assert!(catalog.slot_enchant_count() > 100);
    let p = player(4255, 160);
    let mut shield = piece(3, 460020);
    shield.cards[0] = Some(official(4058));
    shield.enchants[3] = Some(official(310853));
    assert!(catalog.validate_piece(&d.programs, p, &shield).is_ok());
    shield.enchants[3] = Some(official(4950));
    assert!(catalog.validate_piece(&d.programs, p, &shield).is_err());
    shield.enchants[3] = None;
    shield.enchants[2] = Some(official(310853));
    assert!(catalog.validate_piece(&d.programs, p, &shield).is_err());
    assert!(catalog
        .equipment_candidate(player(4255, 159), 3, &official(460020))
        .is_err());
    assert!(catalog
        .equipment_candidate(player(4253, 150), 4, &official(520002))
        .is_ok());
    assert!(catalog
        .equipment_candidate(p, 4, &official(520002))
        .is_err());
    assert!(catalog
        .equipment_candidate(player(4253, 150), 3, &official(520002))
        .is_err());
    assert!(catalog
        .attachment_candidate(
            p,
            3,
            &official(460020),
            0,
            Attachment::Card,
            &official(4001)
        )
        .is_err());
    assert!(catalog
        .attachment_candidate(
            p,
            3,
            &official(460020),
            1,
            Attachment::Card,
            &official(4058)
        )
        .is_err());
    // User-confirmed dual stone is a costume-slot-specific item. This is
    // separate from ordinary host/socket enchants, including when no host
    // is selected in a legacy project.
    assert!(catalog
        .validate_slot_enchant(&d.programs, p, 44, 1, &official(313524))
        .is_ok());
    assert!(catalog
        .validate_slot_enchant(&d.programs, p, 41, 1, &official(313524))
        .is_err());
    assert!(catalog
        .validate_slot_enchant(&d.programs, p, 3, 1, &official(313524))
        .is_err());
    assert!(d
        .placement
        .audit
        .unresolved
        .get(&UnresolvedReason::ProjectileContext)
        .is_some_and(|ids| ids.contains(&13200)));
}

#[derive(Deserialize)]
struct Fact {
    id: u64,
    kind: String,
    slots: Vec<u16>,
    sockets: u32,
    jobs: Option<Vec<u32>>,
    minimum: Option<u16>,
}

#[test]
#[ignore = "requires frozen Python source census"]
fn compare_frozen_source_facts() {
    let d = &*DATA;
    let rows: Vec<Fact> =
        serde_json::from_slice(&std::fs::read("target/reference/placement-source.json").unwrap())
            .unwrap();
    assert!(rows.len() > 12000);
    let all_jobs: Vec<_> = JobCatalog::read(include_str!("../data/json/jobs.json"))
        .unwrap()
        .ids()
        .filter(|job| !matches!(job, 0 | 4355))
        .collect();
    let mut registered_checks = 0;
    for row in &rows {
        let info = d
            .items
            .get(row.id)
            .unwrap_or_else(|| panic!("missing iteminfo {}", row.id));
        let facts = d.rules.facts(info);
        let kind = match facts.kind {
            SourceKind::Equipment => "equipment",
            SourceKind::Card => "card",
            SourceKind::Enchant => "enchant",
            // The frozen placement oracle has no browse-only pet category.
            SourceKind::Pet | SourceKind::Unknown => "unknown",
        };
        assert_eq!(kind, row.kind, "kind item {}", row.id);
        let mut slots: Vec<_> = facts.slots.into_iter().collect();
        slots.sort_unstable();
        assert_eq!(slots, row.slots, "slots item {}", row.id);
        assert_eq!(info.sockets, row.sockets, "sockets item {}", row.id);
        assert_eq!(facts.minimum_level, row.minimum, "level item {}", row.id);
        if let Some(expected) = &row.jobs {
            let mut jobs: Vec<_> = facts.jobs.unwrap_or_default().into_iter().collect();
            jobs.sort_unstable();
            assert_eq!(&jobs, expected, "occupation item {}", row.id);
            // Positive registrations and negative occupations against every
            // frozen ordinary source slot. Special projectiles and pets are
            // reported separately rather than compared as normal equipment.
            if !facts.pet
                && !row.slots.contains(&110)
                && row.sockets <= 4
                && d.programs.item_metadata(row.id).is_ok()
            {
                if let Some(minimum) = row.minimum {
                    for &slot in &row.slots {
                        for &job in &all_jobs {
                            let allowed = expected.contains(&job);
                            assert_eq!(
                                d.placement
                                    .catalog
                                    .equipment_candidate(
                                        player(job, minimum),
                                        slot,
                                        &official(row.id)
                                    )
                                    .is_ok(),
                                allowed,
                                "registration item {} job {} slot {} level {}",
                                row.id,
                                job,
                                slot,
                                minimum
                            );
                            registered_checks += 1;
                            if allowed && minimum > 1 {
                                assert!(
                                    d.placement
                                        .catalog
                                        .equipment_candidate(
                                            player(job, minimum - 1),
                                            slot,
                                            &official(row.id)
                                        )
                                        .is_err(),
                                    "minimum level item {} job {} slot {}",
                                    row.id,
                                    job,
                                    slot
                                );
                                registered_checks += 1;
                            }
                        }
                    }
                } else {
                    for &slot in &row.slots {
                        for &job in expected {
                            assert!(
                                d.placement
                                    .catalog
                                    .equipment_candidate(player(job, 275), slot, &official(row.id))
                                    .is_err(),
                                "unknown level item {} job {} slot {}",
                                row.id,
                                job,
                                slot
                            );
                            registered_checks += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(registered_checks > 100000);
    println!(
        "Matched {} frozen iteminfo classifications and {registered_checks} native candidate checks",
        rows.len()
    );
}

#[test]
fn incomplete_iteminfo_and_duplicate_override() {
    let base = r#"tbl = {
        [1] = {identifiedDisplayName="old", identifiedResourceName="x", identifiedDescriptionName={"系列 : 鎧甲"}, slotCount=1},
        [2] = {identifiedDisplayName="bad", slotCount=1},
        [1] = {identifiedDisplayName="last", identifiedResourceName="x", identifiedDescriptionName={"系列 : 鞋子"}, slotCount=2},
    }"#;
    let overrides = r#"tbl = {[1] = {identifiedDisplayName="user", identifiedResourceName="x", identifiedDescriptionName={"系列 : 盾牌"}, slotCount=3}}"#;
    let source = ItemInfoCatalog::read(base, overrides).unwrap();
    assert_eq!(source.len(), 1);
    assert_eq!(source.incomplete_ids(), &[2]);
    assert_eq!(source.get(1).unwrap().display_name(), "user [3]");
    assert_eq!(source.get(1).unwrap().description, ["系列 : 盾牌"]);
}
