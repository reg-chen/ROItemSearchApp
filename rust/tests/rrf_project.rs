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
    assert!(!imported
        .warnings
        .iter()
        .any(|w| w.contains("POW unobserved")));
    assert!(imported.unobserved_traits.contains(&"POW".into()));
    assert_eq!(imported.unobserved_traits.len(), 6);
    assert_eq!(
        project.combat["rrf_import_evidence"]["unobserved_traits"][0],
        "CON"
    );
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

#[test]
fn equipment_granted_replay_skills_and_cart_are_verified_without_learning() {
    let runtime = RuntimeCatalog::load_with_embedded_profiles(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"),
    )
    .unwrap();
    let gear = |slot, item, cards, refine, grade| ObservedGear {
        slot,
        item,
        cards,
        refine,
        grade,
        random_options: vec![],
        unparsed_options: vec![],
    };
    let observed = |with_equipment: bool, overreported: bool| ObservedBuild {
        job: Some(4307),
        base_level: Some(275),
        job_level: Some(60),
        stats: [
            ("STR", 1),
            ("AGI", 1),
            ("VIT", 1),
            ("INT", 1),
            ("DEX", 1),
            ("LUK", 1),
            ("POW", 0),
            ("STA", 0),
            ("WIS", 0),
            ("SPL", 0),
            ("CON", 0),
            ("CRT", 0),
        ]
        .into_iter()
        .collect(),
        skills: vec![
            ("BS_GREED".into(), 1),
            ("CD_MEDIALE_VOTUM".into(), if overreported { 6 } else { 5 }),
            ("CD_ARGUTUS_VITA".into(), 5),
            ("CD_ARGUTUS_TELUM".into(), 5),
        ],
        gear: if with_equipment {
            // Real official equipment rule sources, not a real player build.
            vec![
                gear(43, 421075, [0; 4], 0, 0),
                gear(8, 490818, [0; 4], 12, 4),
                gear(11, 410256, [4372, 0, 0, 0], 0, 0),
            ]
        } else {
            vec![]
        },
        efst: vec![
            673, 252, 618, 674, 718, 719, 728, 779, 822, 823, 824, 825, 826, 857, 863, 864, 868,
            895, 993, 994, 31, 999999,
        ],
        active_efst: vec![
            673, 252, 618, 674, 718, 719, 728, 779, 822, 823, 824, 825, 826, 857, 863, 864, 868,
            895, 993, 994, 31, 999999,
        ],
        raw_efst: vec![
            673, 252, 618, 674, 718, 719, 728, 779, 822, 823, 824, 825, 826, 857, 863, 864, 868,
            895, 993, 994, 31, 999999,
        ],
        ..Default::default()
    };
    let result = from_observations(&runtime, observed(true, false)).unwrap();
    let p = result.project;
    assert_eq!(p.combat["movement"]["cart"], true);
    assert!(p.skills.is_empty());
    assert_eq!(
        p.combat["rrf_import_evidence"]["verified_skill_availability"],
        serde_json::json!([[1013, 1], [5269, 5], [5271, 5], [5272, 5]])
    );
    assert_eq!(
        p.combat["rrf_import_evidence"]["observations"]["skills"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert!(result
        .warnings
        .iter()
        .all(|w| !w.contains("observed as availability") && !w.contains("673")));
    assert_eq!(
        p.combat["rrf_import_evidence"]["noncombat_statuses"],
        serde_json::json!([
            252, 618, 674, 718, 719, 728, 779, 822, 823, 824, 825, 826, 857, 863, 864, 868, 895,
            993, 994
        ])
    );
    assert!(result
        .warnings
        .iter()
        .any(|w| w.contains("Energy Coat SP percentage")));
    assert!(result
        .warnings
        .iter()
        .any(|w| w == "Unmapped replay status IDs: [999999]"));
    assert_eq!(
        p.combat["rrf_import_evidence"]["visual_statuses"],
        serde_json::json!([674, 718, 719, 728, 779, 822, 823, 825, 826, 857, 863, 864, 868, 895])
    );
    let mut pool = observed(true, false);
    pool.sampled_hp = Some(ro_core::io::rrf::import::ObservedPool {
        current: 900,
        maximum: 1000,
    });
    pool.sampled_sp = Some(ro_core::io::rrf::import::ObservedPool {
        current: 2426,
        maximum: 12285,
    });
    let pool = from_observations(&runtime, pool).unwrap();
    assert_eq!(pool.project.combat["hp_percent"], 90);
    assert_eq!(pool.project.combat["sp_percent"], 20);
    assert!(!pool.project.combat.contains_key("hpsp_input_widget"));
    assert!(!pool
        .warnings
        .iter()
        .any(|w| w.contains("Energy Coat SP percentage")));
    let mut passive = observed(false, false);
    passive.skills = vec![
        ("HN_SELFSTUDY_TATICS".into(), 5),
        ("HN_SELFSTUDY_SOCERY".into(), 8),
    ];
    passive.efst.extend([1408, 1409]);
    passive.efst_parameters = [(1408, 5), (1409, 8)].into();
    let imported = from_observations(&runtime, passive).unwrap();
    assert_eq!(
        imported.project.combat["rrf_import_evidence"]["verified_statuses"],
        serde_json::json!([1408, 1409])
    );
    assert!(!imported
        .warnings
        .iter()
        .any(|w| w.contains("1408") || w.contains("1409")));
    let mut conflict_passive = observed(false, false);
    conflict_passive.skills = vec![
        ("HN_SELFSTUDY_TATICS".into(), 5),
        ("HN_SELFSTUDY_SOCERY".into(), 8),
    ];
    conflict_passive.efst.extend([1408, 1409]);
    conflict_passive.efst_parameters = [(1408, 5), (1409, 10)].into();
    let imported = from_observations(&runtime, conflict_passive).unwrap();
    assert_eq!(
        imported.project.combat["rrf_import_evidence"]["verified_statuses"],
        serde_json::json!([1408])
    );
    assert!(imported.warnings.iter().any(|w| w.contains("1409")));
    let mut pet_observation = observed(false, false);
    pet_observation.pet = Some(ro_core::io::rrf::import::ObservedPet {
        active_id: 1,
        class: Some(1096),
        renamed: Some(0),
        name: Some("天使波利 ".into()),
        intimacy: Some(1000),
    });
    let imported = from_observations(&runtime, pet_observation).unwrap();
    let pet = imported.project.details.pet.unwrap();
    assert_eq!(pet.item, StoredId::Official(9088));
    assert_eq!(pet.intimacy, 4);
    assert_eq!(
        imported.project.combat["rrf_import_evidence"]["observations"]["pet"]["name"],
        "天使波利 "
    );
    assert!(!imported
        .warnings
        .iter()
        .any(|w| w.contains("Active pet species")));
    let mut conflict = observed(false, false);
    conflict.skills.extend([
        ("MC_INCCARRY".into(), 1),
        ("MC_INCCARRY".into(), 2),
        ("MC_INCCARRY".into(), 1),
    ]);
    let conflict = from_observations(&runtime, conflict).unwrap();
    assert!(conflict.project.skills.is_empty());
    assert_eq!(
        conflict
            .warnings
            .iter()
            .filter(|w| w.as_str() == "Conflicting skill observation 36")
            .count(),
        1
    );
    let absent = from_observations(&runtime, observed(false, false)).unwrap();
    assert_eq!(
        absent
            .warnings
            .iter()
            .filter(|w| w.contains("observed as availability"))
            .count(),
        4
    );
    assert!(absent.project.skills.is_empty());
    let overreported = from_observations(&runtime, observed(true, true)).unwrap();
    assert!(overreported
        .warnings
        .iter()
        .any(|w| w.contains("5269 Lv.6")));
    assert!(!overreported
        .warnings
        .iter()
        .any(|w| w.contains("5271") || w.contains("5272") || w.contains("1013")));
}

#[test]
fn trait_omissions_follow_shared_allocation_budget() {
    let runtime = RuntimeCatalog::load_with_embedded_profiles(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"),
    )
    .unwrap();
    for (level, expected_points) in [(199, 0), (200, 7), (201, 10), (275, 292)] {
        assert_eq!(ro_core::stat_points::trait_total(level), expected_points);
        let make = || ObservedBuild {
            job: Some(4255),
            base_level: Some(u32::from(level)),
            job_level: Some(60),
            stats: [
                ("STR", 1),
                ("AGI", 1),
                ("VIT", 1),
                ("INT", 1),
                ("DEX", 1),
                ("LUK", 1),
                ("CON", 0),
                ("CRT", 0),
                ("POW", 0),
                ("SPL", 0),
                ("STA", 0),
            ]
            .into_iter()
            .collect(),
            ..Default::default()
        };
        let result = from_observations(&runtime, make()).unwrap();
        assert!(
            !result.warnings.iter().any(|w| w.starts_with("Stat ")),
            "{:?}",
            result.warnings
        );
        if expected_points == 0 {
            assert!(result.unobserved_traits.is_empty());
        } else {
            assert_eq!(result.unobserved_traits, ["WIS"]);
        }
        assert_eq!(result.project.stats["wis"], 0);
        assert_eq!(result.project.stats["pow"], 0);
        if level == 200 {
            let mut observed = make();
            observed.stats.insert("WIS", 1000);
            let invalid = from_observations(&runtime, observed).unwrap();
            assert!(invalid.unobserved_traits.is_empty());
            assert!(invalid.warnings.iter().any(|w| w.contains("WIS invalid")));
        }
    }
}
