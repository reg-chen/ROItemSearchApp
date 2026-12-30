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
