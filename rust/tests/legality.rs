use ro_core::legality::*;
use ro_core::loadout::LoadoutCatalog;
use ro_core::{Equipment, Id, ItemId};
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU64;

fn item(id: u64) -> ItemId {
    ItemId(Id::Official(NonZeroU64::new(id).unwrap()))
}

fn player(job_id: u32, base_level: u16) -> Player {
    Player { job_id, base_level }
}

fn req(jobs: Jobs, minimum_base_level: u16) -> Requirements {
    Requirements {
        jobs,
        minimum_base_level,
    }
}

fn place(slot: u16, card_target: u16, requirements: Requirements) -> Placement {
    Placement {
        slot,
        requirements,
        card_target,
        exclusive_slots: HashSet::new(),
        required_slots: HashSet::new(),
    }
}

fn host(id: u64, slots: Vec<Placement>, holes: u8, refine: u8, grade: u8) -> EquipmentRule {
    EquipmentRule {
        item: item(id),
        placements: slots,
        card_sockets: holes,
        max_refine: refine,
        max_grade: grade,
    }
}

fn card(id: u64, targets: &[u16]) -> CardRule {
    CardRule {
        item: item(id),
        targets: targets.iter().copied().collect(),
        requirements: req(Jobs::Any, 1),
    }
}

// Explicit evidence for representative frozen items; this is not the full
// official placement catalog. The reference job verifies these facts against
// original iteminfo, job metadata and EnchantList.
fn sample_rules() -> PlacementCatalog {
    PlacementCatalog::new(
        [4253, 4255, 4307].into(),
        vec![
            host(460020, vec![place(3, 3, req(Jobs::Any, 160))], 1, 20, 4),
            host(
                520002,
                vec![place(4, 4, req(Jobs::Only([4253].into()), 150))],
                2,
                20,
                0,
            ),
            host(24121, vec![place(33, 33, req(Jobs::Any, 1))], 0, 20, 0),
            host(24124, vec![place(34, 34, req(Jobs::Any, 1))], 0, 20, 0),
            host(410211, vec![place(11, 11, req(Jobs::Any, 100))], 1, 20, 0),
        ],
        vec![card(4058, &[3]), card(4005, &[4]), card(4001, &[2])],
        vec![EnchantRule {
            host: item(460020),
            socket: 3,
            item: item(310853),
            requirements: req(Jobs::Any, 1),
        }],
    )
    .unwrap()
}

fn programs() -> LoadoutCatalog {
    LoadoutCatalog::read_with_overrides(
        include_str!("../../data/EquipmentProperties.lua"),
        include_bytes!("../fixtures/migrated_catalogs/equipment_overrides.json"),
        include_str!("../fixtures/migrated_catalogs/equipment_overrides.lua"),
    )
    .unwrap()
}

fn gear(slot: u16, id: u64) -> Equipment {
    Equipment {
        slot,
        item: item(id),
        refine: 0,
        grade: 0,
        cards: vec![None; 4],
        enchants: vec![None; 4],
    }
}

#[test]
fn real_ids_correct_host_socket_job_and_level() {
    let rules = sample_rules();
    let catalog = programs();
    let mut shield = gear(3, 460020);
    let wearer = player(4255, 160);
    shield.cards[0] = Some(item(4058));
    shield.enchants[3] = Some(item(310853));
    assert!(rules.validate_piece(&catalog, wearer, &shield).is_ok());
    assert_eq!(
        rules
            .validate_piece(&catalog, player(4255, 159), &shield)
            .unwrap_err()
            .violation,
        Violation::BaseLevel {
            actual: 159,
            minimum: 160
        }
    );
    shield.cards[0] = Some(item(4005));
    assert_eq!(
        rules
            .validate_piece(&catalog, wearer, &shield)
            .unwrap_err()
            .violation,
        Violation::WrongCardTarget(3)
    );
    shield.cards[0] = Some(item(4058));
    shield.enchants[3] = Some(item(4950));
    assert_eq!(
        rules
            .validate_piece(&catalog, wearer, &shield)
            .unwrap_err()
            .violation,
        Violation::UnverifiedEnchant
    );
    shield.enchants[3] = None;
    shield.enchants[2] = Some(item(310853));
    assert_eq!(
        rules
            .validate_piece(&catalog, wearer, &shield)
            .unwrap_err()
            .violation,
        Violation::UnverifiedEnchant
    );
    shield.enchants[2] = None;
    shield.enchants[0] = Some(item(310853));
    assert_eq!(
        rules
            .validate_piece(&catalog, wearer, &shield)
            .unwrap_err()
            .violation,
        Violation::OverlappingSocket(0)
    );
    shield.cards[0] = None;
    assert_eq!(
        rules
            .validate_piece(&catalog, wearer, &shield)
            .unwrap_err()
            .violation,
        Violation::WrongSocket(0)
    );
    shield.enchants[0] = None;
    shield.cards[1] = Some(item(4058));
    assert_eq!(
        rules
            .validate_piece(&catalog, wearer, &shield)
            .unwrap_err()
            .violation,
        Violation::WrongSocket(1)
    );

    let mut weapon = gear(4, 520002);
    weapon.cards[1] = Some(item(4005));
    assert!(rules
        .validate_piece(&catalog, player(4253, 150), &weapon)
        .is_ok());
    assert_eq!(
        rules
            .validate_piece(&catalog, wearer, &weapon)
            .unwrap_err()
            .violation,
        Violation::WrongJob(4255)
    );
    weapon.grade = 1;
    assert_eq!(
        rules
            .validate_piece(&catalog, player(4253, 150), &weapon)
            .unwrap_err()
            .violation,
        Violation::Grade {
            actual: 1,
            maximum: 0
        }
    );
    weapon.grade = 0;
    weapon.refine = 21;
    assert_eq!(
        rules
            .validate_piece(&catalog, player(4253, 150), &weapon)
            .unwrap_err()
            .violation,
        Violation::Refine {
            actual: 21,
            maximum: 20
        }
    );
    weapon.refine = 0;
    weapon.enchants[3] = Some(item(310853));
    assert_eq!(
        rules
            .validate_piece(&catalog, player(4253, 150), &weapon)
            .unwrap_err()
            .violation,
        Violation::UnverifiedEnchant
    );
    weapon.enchants[3] = None;
    // A known program that lacks positive placement rules must not pass.
    let unknown = gear(4, 13200);
    assert_eq!(
        rules
            .validate_piece(&catalog, wearer, &unknown)
            .unwrap_err()
            .violation,
        Violation::UnknownEquipment
    );
    assert!(rules
        .validate_loadout(&catalog, player(999, 275), &[])
        .is_err());
    assert!(rules
        .validate_loadout(&catalog, player(4253, 0), &[])
        .is_err());
    let pieces = [weapon, gear(33, 24121), gear(34, 24124)];
    let verified = rules
        .validate_loadout(&catalog, player(4253, 150), &pieces)
        .unwrap();
    assert_eq!(verified.gear().len(), 3);
    assert_eq!(verified.player(), player(4253, 150));
    assert!(std::ptr::eq(verified.programs(), &catalog));
    assert!(std::ptr::eq(verified.rules(), &rules));
    let duplicate = [gear(33, 24121), gear(33, 24121)];
    assert!(matches!(
        rules.validate_loadout(&catalog, wearer, &duplicate),
        Err(LegalityError {
            violation: Violation::DuplicateSlot,
            ..
        })
    ));
    assert_eq!(
        rules
            .validate_piece(&catalog, wearer, &gear(33, 24124))
            .unwrap_err()
            .violation,
        Violation::WrongSlot(33)
    );
}

#[test]
fn explicit_hand_and_conflict_rules_and_missing_programs() {
    let req = req(Jobs::Any, 1);
    let mut two_handed = place(4, 4, req.clone());
    two_handed.exclusive_slots.insert(3);
    let mut dual_left = place(3, 4, req.clone());
    dual_left.required_slots.insert(4);
    let rules = PlacementCatalog::new(
        [1].into(),
        vec![
            host(1, vec![two_handed], 1, 20, 0),
            host(2, vec![dual_left], 1, 20, 0),
            host(3, vec![place(3, 3, req)], 1, 20, 0),
        ],
        vec![card(4, &[4]), card(5, &[3])],
        vec![],
    )
    .unwrap();
    let catalog =
        LoadoutCatalog::read(&HashMap::from_iter((1..=5).map(|id| (id, "{}".into())))).unwrap();
    let p = player(1, 1);
    let mut left = gear(3, 2);
    left.cards[0] = Some(item(4));
    assert!(rules.validate_piece(&catalog, p, &left).is_ok());
    assert!(matches!(
        rules.validate_loadout(&catalog, p, std::slice::from_ref(&left)),
        Err(LegalityError {
            violation: Violation::RequiredSlot(4),
            ..
        })
    ));
    assert!(matches!(
        rules.validate_loadout(&catalog, p, &[gear(4, 1), left]),
        Err(LegalityError {
            violation: Violation::ExclusiveSlot(3),
            ..
        })
    ));
    let mut shield = gear(3, 3);
    shield.cards[0] = Some(item(4));
    assert!(rules.validate_piece(&catalog, p, &shield).is_err());
    shield.cards[0] = Some(item(5));
    assert!(rules.validate_piece(&catalog, p, &shield).is_ok());
    let empty = LoadoutCatalog::read(&HashMap::new()).unwrap();
    assert!(matches!(
        rules.validate_piece(&empty, p, &shield),
        Err(LegalityError {
            violation: Violation::MissingProgram(_),
            ..
        })
    ));
    shield.cards.push(None);
    assert_eq!(
        rules
            .validate_piece(&catalog, p, &shield)
            .unwrap_err()
            .violation,
        Violation::TooManySockets
    );
}

#[derive(serde::Deserialize)]
struct Candidate {
    id: u64,
    slot: u16,
    job: u32,
    level: u16,
    allowed: bool,
}
#[derive(serde::Deserialize)]
struct CardCandidate {
    host: u64,
    slot: u16,
    socket: u8,
    card: u64,
    allowed: bool,
}
#[derive(serde::Deserialize)]
struct Reference {
    equipment: Vec<Candidate>,
    cards: Vec<CardCandidate>,
}

#[test]
#[ignore = "requires the frozen iteminfo reference job"]
fn compare_frozen_placement_candidates() {
    let reference: Reference =
        serde_json::from_slice(&std::fs::read("target/reference/legality.json").unwrap()).unwrap();
    let rules = sample_rules();
    assert_eq!(reference.equipment.len(), 936);
    assert_eq!(reference.cards.len(), 60);
    for row in reference.equipment {
        assert_eq!(
            rules
                .equipment_candidate(player(row.job, row.level), row.slot, &item(row.id))
                .is_ok(),
            row.allowed,
            "item {} slot {} job {} level {}",
            row.id,
            row.slot,
            row.job,
            row.level
        );
    }
    for row in reference.cards {
        assert_eq!(
            rules
                .attachment_candidate(
                    player(4253, 275),
                    row.slot,
                    &item(row.host),
                    row.socket,
                    Attachment::Card,
                    &item(row.card)
                )
                .is_ok(),
            row.allowed,
            "host {} slot {} socket {} card {}",
            row.host,
            row.slot,
            row.socket,
            row.card
        );
    }
}
