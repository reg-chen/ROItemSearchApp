//! Run the anonymous original projects through native host import without
//! permissive fixture gates. Print case number and category counts, never raw names/notes.
use ro_core::{
    core::io::{project_json::NativeProject, runtime_catalog::RuntimeCatalog},
    legality::Player,
    special::{CharacterExtras, LegacyAttachmentState},
    Equipment,
};
use ro_host_core::persistence::{Persistence, PersistenceCatalogs};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Arc,
};
fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data");
    let runtime = Arc::new(RuntimeCatalog::load_with_embedded_profiles(&data).unwrap());
    let mut host = Persistence::new(Some(
        PersistenceCatalogs::load_embedded_jobs(&data).unwrap(),
    ));
    host.replace_runtime(Some(runtime.clone()));
    let dir = std::env::temp_dir().join(format!("ro-migration-audit-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut pass = 0;
    let mut fail = 0;
    let mut review = 0;
    let mut blank = 0;
    let mut dormant = 0;
    let mut confirmed = 0;
    let mut unverified = 0;
    let mut corrected = 0;
    let mut preferences = 0;
    let mut occupied = 0;
    let mut counts = BTreeMap::<String, usize>::new();
    let mut affected = BTreeMap::<String, usize>::new();
    let cases = root.join("rust/fixtures/real_builds");
    let ledger = std::env::args().any(|arg| arg == "--ledger-json");
    let special_inputs = std::env::args().any(|arg| arg == "--special-inputs");
    let mut special_counts = BTreeMap::<String, usize>::new();
    for n in 1..=55 {
        let path = cases.join(format!("case-{n:03}.json"));
        match host.open_project(&path, None) {
            Ok(session) => {
                let dst = dir.join("converted.json");
                let saved = host
                    .save_project(&dst, Some(&session.id), &session.draft, None)
                    .unwrap();
                let reopened = host.open_project(&dst, None).unwrap();
                assert_eq!(saved.draft, reopened.draft);
                assert_eq!(saved.dormant_attachments, reopened.dormant_attachments);
                assert_eq!(saved.unverified_equipment, reopened.unverified_equipment);
                assert_eq!(saved.migration_corrections, reopened.migration_corrections);
                assert_eq!(saved.requires_review, reopened.requires_review);
                assert_eq!(saved.player_configured, reopened.player_configured);
                assert_eq!(
                    saved.effective_enhancements,
                    reopened.effective_enhancements
                );
                assert_eq!(saved.occupied_slots, reopened.occupied_slots);
                occupied += saved.occupied_slots.len();
                preferences += saved
                    .effective_enhancements
                    .iter()
                    .filter(|e| {
                        (e.requested_refine, e.requested_grade)
                            != (e.effective_refine, e.effective_grade)
                    })
                    .count();
                review += usize::from(saved.requires_review);
                blank += usize::from(!saved.player_configured);
                dormant += saved.dormant_attachments.len();
                confirmed += saved.confirmed_legacy_attachments.len();
                assert_eq!(
                    saved.confirmed_legacy_attachments,
                    reopened.confirmed_legacy_attachments
                );
                unverified += saved.unverified_equipment.len();
                corrected += saved.migration_corrections.len();
                println!("case-{n:03}: migrated review={} player={} dormant={} unverified={} confirmed={} corrections={}",saved.requires_review,saved.player_configured,saved.dormant_attachments.len(),saved.unverified_equipment.len(),saved.confirmed_legacy_attachments.len(),saved.migration_corrections.len());
                if special_inputs && saved.player_configured {
                    let native = NativeProject::decode(&std::fs::read(&dst).unwrap()).unwrap();
                    let extras = CharacterExtras::try_from(&native.details).unwrap();
                    let gear = native
                        .equipment
                        .iter()
                        .map(Equipment::try_from)
                        .collect::<Result<Vec<_>, _>>()
                        .unwrap();
                    let player = Player {
                        job_id: native.job_id,
                        base_level: u16::try_from(native.stats["base_level"]).unwrap(),
                    };
                    match runtime.inspect_special_inputs(player, &gear, &extras) {
                        Ok(report) => {
                            *special_counts.entry("preflight_pass".into()).or_default() += 1;
                            *special_counts.entry("pet".into()).or_default() +=
                                usize::from(report.pet.is_some());
                            *special_counts.entry("slot_enchants".into()).or_default() +=
                                report.slot_enchants.len();
                            for attachment in report.legacy_attachments {
                                let key = match attachment.state {
                                    LegacyAttachmentState::Eligible => "confirmed_eligible",
                                    LegacyAttachmentState::VisualOnly => "confirmed_visual_only",
                                    LegacyAttachmentState::DormantHost => "confirmed_dormant",
                                    LegacyAttachmentState::SourceProgramMissing => {
                                        "confirmed_missing_program"
                                    }
                                    LegacyAttachmentState::Applied => {
                                        panic!("preflight must not claim execution")
                                    }
                                };
                                *special_counts.entry(key.into()).or_default() += 1;
                            }
                        }
                        Err(error) => {
                            use ro_core::special::SpecialInputError as E;
                            let key = match error {
                                E::Pet(_) => "pet_error",
                                E::Placement(_) => "placement_error",
                                E::InvalidSharedSlot(_) => "shared_slot_error",
                                E::UnconfirmedLegacyAttachment(_) => "unconfirmed_attachment",
                                E::SocketConflict { .. } => "socket_conflict",
                                E::EffectPlan(_) => "invalid_effect_plan",
                                E::AttackSelection(_) => "invalid_attack_selection",
                            };
                            *special_counts.entry(key.into()).or_default() += 1;
                            println!("case-{n:03}: special preflight {key}");
                        }
                    }
                }
                if ledger {
                    let persisted: serde_json::Value =
                        serde_json::from_slice(&std::fs::read(&dst).unwrap()).unwrap();
                    let equipment=saved.draft.equipment.iter().map(|(slot,e)|serde_json::json!({"slot":slot,"item":e.item_id,"cards":e.cards,"enchants":e.enchants,"refine":e.refine,"grade":e.grade})).collect::<Vec<_>>();
                    let dormant=saved.dormant_attachments.iter().map(|e|serde_json::json!({"slot":e.slot,"socket":e.socket,"item":e.item_id,"candidates":e.candidates,"requiresReview":e.requires_review,"reason":e.reason})).collect::<Vec<_>>();
                    let unverified=saved.unverified_equipment.iter().map(|e|serde_json::json!({"slot":e.slot,"item":e.item_id,"candidates":e.candidates,"refine":e.refine,"grade":e.grade,"reason":e.reason})).collect::<Vec<_>>();
                    println!(
                        "LEDGER {}",
                        serde_json::json!({"case":n,"player":saved.player_configured,"review":saved.requires_review,"equipment":equipment,"effectiveEnhancements":saved.effective_enhancements,"occupiedSlots":saved.occupied_slots,"dormant":dormant,"unverified":unverified,"confirmed":saved.confirmed_legacy_attachments,"slotEnchants":saved.preserved_slot_enchants,"emptySlots":saved.preserved_empty_slot_metadata,"skill":saved.draft.attack_skill,"rune":persisted["details"]["rune"],"corrections":saved.migration_corrections})
                    );
                }
                host.release(&session.id);
                host.release(&saved.id);
                host.release(&reopened.id);
                pass += 1;
            }
            Err(error) => {
                if ledger {
                    println!(
                        "LEDGER {}",
                        serde_json::json!({"case":n,"blocked":true,"detail":error})
                    );
                }
                fail += 1;
                let diagnostic = host.diagnose_legacy(&path).unwrap();
                let mut category = BTreeSet::new();
                for blocker in diagnostic.blockers {
                    category.insert(blocker.category.clone());
                    *counts.entry(blocker.category).or_default() += 1;
                }
                for name in &category {
                    *affected.entry(name.clone()).or_default() += 1;
                }
                println!("case-{n:03}: {category:?}");
                host.release(&diagnostic.id);
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
    println!("native migration successful={pass}, blocked={fail}");
    println!("review={review}, unsupplied_player={blank}, dormant={dormant}, unverified={unverified}, confirmed={confirmed}, corrections={corrected}, enhancement_preferences={preferences}, occupied_slots={occupied}");
    println!("blocker counts={counts:?}");
    println!("affected cases={affected:?}");
    if special_inputs {
        println!("special input preflight={special_counts:?}");
    }
}
