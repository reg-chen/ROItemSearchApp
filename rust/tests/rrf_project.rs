//! Core IO importer is usable independently of desktop file/session state.
use ro_core::core::io::{
    adapters::rrf_project::from_observations,
    project_json::StoredId,
    rrf::import::{ObservedBuild, ObservedGear},
    runtime_catalog::RuntimeCatalog,
};
use std::path::Path;
#[test]
fn observed_build_maps_to_v3_without_inventing_simulator_scenario() {
    let runtime = RuntimeCatalog::load_with_embedded_profiles(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"),
    )
    .unwrap();
    let observed = ObservedBuild {
        job: Some(4255),
        base_level: Some(260),
        job_level: Some(60),
        stats: [
            ("STR", 70),
            ("AGI", 71),
            ("VIT", 72),
            ("INT", 73),
            ("DEX", 74),
            ("LUK", 75),
        ]
        .into_iter()
        .collect(),
        gear: vec![ObservedGear {
            slot: 10,
            item: 400958,
            cards: [0; 4],
            refine: 13,
            grade: 4,
            random_options: vec![(3, 7)],
            unparsed_options: vec![],
        }],
        ..Default::default()
    };
    let imported = from_observations(&runtime, observed).unwrap();
    let project = imported.project;
    assert_eq!(project.job_id, 4255);
    assert_eq!(project.stats["base_level"], 260);
    assert_eq!(project.stats["str"], 70);
    assert_eq!(project.stats["pow"], 0);
    assert_eq!(project.equipment.len(), 1);
    assert_eq!(
        (
            project.equipment[0].item.clone(),
            project.equipment[0].refine,
            project.equipment[0].grade
        ),
        (StoredId::Official(400958), 13, 4)
    );
    assert_eq!(
        project.details.slot_notes[0].script,
        "AddExtParam(1, 103, 7)"
    );
    assert!(project.details.attack_skill.is_none());
    assert!(project.details.attack_level.is_none());
    assert!(project.target.is_none());
    assert!(!project.combat.contains_key("size"));
    assert!(imported
        .warnings
        .iter()
        .any(|w| w.contains("POW unobserved")));
    assert_eq!(project.combat["rrf_import_evidence"]["reviewed"], false);
    assert_eq!(
        project.combat["rrf_import_evidence"]["observations"]["gear"][0]["item"],
        400958
    );
    project.validate().unwrap();
}

#[test]
fn identical_two_handed_replay_rows_are_one_physical_weapon() {
    let runtime = RuntimeCatalog::load_with_embedded_profiles(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"),
    )
    .unwrap();
    let gear = |slot, refine| ObservedGear {
        slot,
        item: 640034,
        cards: [0; 4],
        refine,
        grade: 0,
        random_options: vec![],
        unparsed_options: vec![],
    };
    let make = |off_refine| ObservedBuild {
        job: Some(4255),
        base_level: Some(262),
        job_level: Some(60),
        gear: vec![gear(3, off_refine), gear(4, 0)],
        ..Default::default()
    };
    let imported = from_observations(&runtime, make(0)).unwrap();
    assert_eq!(imported.project.equipment.len(), 1);
    assert_eq!(imported.project.equipment[0].slot, 4);
    assert!(!imported.warnings.iter().any(|w| w.contains("Slot 3 item")));
    let raw = &imported.project.combat["rrf_import_evidence"]["observations"]["gear"];
    assert_eq!(raw.as_array().unwrap().len(), 2);
    let conflicting = from_observations(&runtime, make(1)).unwrap();
    assert_eq!(conflicting.project.equipment.len(), 1);
    assert_eq!(conflicting.project.equipment[0].slot, 4);
    assert!(conflicting
        .warnings
        .iter()
        .any(|w| w.contains("Slot 3 item")));
}

#[test]
fn shared_head_observation_preserves_explicit_middle_stone_before_generic_route() {
    use ro_core::{
        legality::{Attachment, Player},
        Id, ItemId,
    };
    use std::num::NonZeroU64;
    let runtime = RuntimeCatalog::load_with_embedded_profiles(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"),
    )
    .unwrap();
    let item = |id| ItemId(Id::Official(NonZeroU64::new(id).unwrap()));
    let player = Player {
        job_id: 4255,
        base_level: 260,
    };
    let rules = &runtime.placements.catalog;
    // Source: actual shared upper/middle costume and explicit middle stone.
    // Generic no-table host fallback is independently legal for the editor.
    assert!(rules.shared_head_occupancy(player, 41, 42, &item(430001)));
    assert!(rules
        .attachment_candidate(
            player,
            41,
            &item(430001),
            1,
            Attachment::Enchant,
            &item(310665)
        )
        .is_ok());
    assert!(rules
        .validate_slot_enchant(&runtime.programs, player, 41, 1, &item(310665))
        .is_err());
    assert!(rules
        .validate_slot_enchant(&runtime.programs, player, 42, 1, &item(310665))
        .is_ok());
    let gear = |slot| ObservedGear {
        slot,
        item: 430001,
        cards: [29517, 310665, 0, 0],
        refine: 0,
        grade: 0,
        random_options: vec![],
        unparsed_options: vec![],
    };
    let observed = |gear| ObservedBuild {
        job: Some(4255),
        base_level: Some(260),
        job_level: Some(60),
        gear,
        ..Default::default()
    };
    let project = from_observations(&runtime, observed(vec![gear(41), gear(42)]))
        .unwrap()
        .project;
    assert_eq!(project.equipment.len(), 1);
    assert_eq!(project.equipment[0].slot, 41);
    assert_eq!(
        project.equipment[0].enchants[0],
        Some(StoredId::Official(29517))
    );
    assert_eq!(project.equipment[0].enchants[1], None);
    assert_eq!(project.details.slot_enchants.len(), 1);
    assert_eq!(project.details.slot_enchants[0].slot, 42);
    assert_eq!(project.details.slot_enchants[0].socket, 1);
    assert_eq!(
        project.details.slot_enchants[0].item,
        StoredId::Official(310665)
    );
    assert_eq!(project.details.shared_occupancy.len(), 1);
    assert_eq!(project.details.shared_occupancy[0].occupied_slot, 42);
    project.validate().unwrap();

    // Without a second observed row, no explicit alternate ownership is
    // invented: normal generic fallback still applies to the observed host.
    let single = from_observations(&runtime, observed(vec![gear(41)]))
        .unwrap()
        .project;
    assert_eq!(
        single.equipment[0].enchants[1],
        Some(StoredId::Official(310665))
    );
    assert!(single.details.slot_enchants.is_empty());
}
