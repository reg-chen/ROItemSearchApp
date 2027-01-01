//! Canonical V3 translation of replay observations, independent of file dialogs,
//! renderer drafts, native sessions and calculation execution.
use crate::{
    core::io::{
        project_json::{
            BuildDetails, Metadata, NativeProject, StoredDormantAttachment,
            StoredEnhancementPreference, StoredEquipment, StoredId, StoredPet,
            StoredSharedOccupancy, StoredSlotEnchant,
        },
        rrf::{
            import::{observe, ObservedBuild},
            ReplaySnapshot,
        },
        runtime_catalog::RuntimeCatalog,
    },
    legality::{Attachment, Player},
    loadout::SlotNote,
    Equipment, Id, ItemId,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    num::NonZeroU64,
};
pub struct ReplayProject {
    pub project: NativeProject,
    pub warnings: Vec<String>,
}
/// The caller chooses any simulation scenario; the replay supplies none.
pub fn from_snapshot(
    runtime: &RuntimeCatalog,
    snapshot: &ReplaySnapshot,
) -> Result<ReplayProject, String> {
    from_observations(runtime, observe(snapshot))
}
/// Translate supported observations and preserve omissions as source evidence.
pub fn from_observations(
    runtime: &RuntimeCatalog,
    observed: ObservedBuild,
) -> Result<ReplayProject, String> {
    let evidence = serde_json::to_value(&observed).map_err(|e| e.to_string())?;
    let mut warnings = observed.warnings;
    let raw_job = observed.job.ok_or("RRF missing character occupation")?;
    let job = if runtime.jobs.get(raw_job).is_some() && raw_job != 0 {
        raw_job
    } else {
        let matches: Vec<_> = runtime
            .jobs
            .ids()
            .filter(|id| {
                *id != 0
                    && runtime
                        .jobs
                        .get(*id)
                        .is_some_and(|j| j.pure_jobs.contains(&raw_job))
            })
            .collect();
        if let [id] = matches.as_slice() {
            *id
        } else {
            return Err(format!("RRF occupation {raw_job} not uniquely mapped"));
        }
    };
    let level = observed
        .base_level
        .filter(|n| (1..=999).contains(n))
        .ok_or("RRF missing/invalid base level")?;
    let job_level = observed
        .job_level
        .filter(|n| (1..=999).contains(n))
        .ok_or("RRF missing/invalid job level")?;
    let mut original = NativeProject {
        metadata: Metadata::default(),
        region: "TWRO".into(),
        job_id: job,
        stats: BTreeMap::from([
            ("base_level".into(), i64::from(level)),
            ("job_level".into(), i64::from(job_level)),
        ]),
        equipment: vec![],
        skills: vec![],
        target: None,
        details: BuildDetails::default(),
        combat: Default::default(),
    };
    for key in [
        "AGI", "CON", "CRT", "DEX", "INT", "LUK", "POW", "SPL", "STA", "STR", "VIT", "WIS",
    ] {
        let value = if let Some(n) = observed.stats.get(key).filter(|n| **n <= 999) {
            i64::from(*n)
        } else {
            warnings.push(format!("Stat {key} unobserved; editor default retained"));
            if matches!(key, "STR" | "AGI" | "VIT" | "INT" | "DEX" | "LUK") {
                1
            } else {
                0
            }
        };
        original.stats.insert(key.to_ascii_lowercase(), value);
    }
    let mut learned = BTreeMap::<u32, u16>::new();
    for (code, level) in observed.skills {
        if level == 0 {
            continue;
        }
        let prefix = code.chars().take(23).collect::<String>();
        let ids: BTreeSet<_> = runtime
            .skills
            .labels()
            .iter()
            .filter(|s| s.code.chars().take(23).eq(prefix.chars()))
            .map(|s| s.id.get())
            .collect();
        if ids.len() == 1 {
            let id = *ids.first().unwrap();
            if let Some(old) = learned.insert(id, level) {
                if old != level {
                    learned.remove(&id);
                    warnings.push(format!("Conflicting skill observation {id}"));
                }
            }
        } else {
            warnings.push(format!("Unmapped/ambiguous skill {code}"));
        }
    }
    if let Ok(tree) = runtime.skill_allocation(job) {
        learned.retain(|id,level| {
                if tree.contains_skill(*id) {true} else {
                    warnings.push(format!("Skill {id} Lv.{level} observed as availability, not a verified learned skill; raw observation retained"));
                    false
                }
            });
    }
    original.skills = learned
        .into_iter()
        .map(|(id, level)| (StoredId::Official(u64::from(id)), level))
        .collect();
    original.details.selected_buffs = runtime.buffs.restore_status_ids(&observed.efst);
    runtime
        .buffs
        .validate_selection(&original.details.selected_buffs)?;
    for row in runtime
        .buffs
        .displays()
        .filter(|r| original.details.selected_buffs.contains(&r.id))
    {
        if let Some(policy) = row.level_policy {
            if let Some(level) = row
                .buff_ids
                .iter()
                .find_map(|id| observed.efst_levels.get(id))
                .filter(|level| (1..=policy.max_level).contains(level))
            {
                original.details.selected_buff_levels.insert(row.id, *level);
            }
        }
    }
    if observed.efst.contains(&461) && !observed.efst_levels.contains_key(&461) {
        warnings.push("GN_CARTBOOST level unobserved; use a verified grant/learned level or review the preset".into());
    }
    if observed.efst.contains(&31) {
        warnings.push(
            "Energy Coat SP percentage was not observed; review the scenario SP percentage".into(),
        );
    }
    let known_buffs: BTreeSet<_> = runtime
        .buffs
        .displays()
        .flat_map(|b| b.buff_ids.iter().copied())
        .collect();
    let unknown_buffs: Vec<_> = observed
        .efst
        .into_iter()
        .filter(|id| !known_buffs.contains(id))
        .collect();
    if !unknown_buffs.is_empty() {
        warnings.push(format!("Unmapped replay status IDs: {unknown_buffs:?}"));
    }
    if let Some(pet) = observed.pet {
        let species = match pet.renamed {
            Some(0) => pet.name,
            Some(_) => pet
                .class
                .and_then(|id| runtime.monster_snapshot(id).ok().map(|m| m.name.clone())),
            None => None,
        };
        let intimacy = pet.intimacy.filter(|v| *v <= 1000).map(|v| match v {
            0..=100 => 0,
            101..=250 => 1,
            251..=750 => 2,
            751..=900 => 3,
            _ => 4,
        });
        let ids: Vec<_> = species
            .as_ref()
            .map(|species| {
                runtime
                    .items
                    .iter()
                    .filter(|item| {
                        ["寵物蛋", "魔物蛋", "魔物之蛋", "寵物之蛋"]
                            .iter()
                            .any(|suffix| item.base_name == format!("{species}{suffix}"))
                            && runtime
                                .placements
                                .search_kinds
                                .get(&item.id)
                                .is_some_and(|k| {
                                    k.contains(
                                        &crate::core::io::official_placement::SourceKind::Pet,
                                    )
                                })
                    })
                    .map(|i| i.id)
                    .collect()
            })
            .unwrap_or_default();
        if let ([id], Some(intimacy)) = (ids.as_slice(), intimacy) {
            original.details.pet = Some(StoredPet {
                item: StoredId::Official(*id),
                intimacy,
            });
        } else {
            warnings.push(
                "Active pet species/egg or intimacy unresolved; raw observation retained".into(),
            );
        }
    }
    let (base_hp, base_sp) = runtime.job_status.base_pools(job, level as u16);
    if base_hp <= 0 || base_sp <= 0 {
        warnings.push("Job source table lacks base HP/SP; observed final maxima retained, please provide missing base values manually".into());
    }
    let player = Player {
        job_id: job,
        base_level: level as u16,
    };
    let mut shared_slots = Vec::new();
    let mut dormant = Vec::new();
    let mut confirmed = Vec::new();
    let observed_slots: Vec<_> = observed.gear.iter().map(|g| (g.slot, g.item)).collect();
    // The wire format can mirror a single two-handed weapon into both
    // hand rows. Require exact identity and every observed value to agree,
    // plus a positive exclusive right-hand placement. Do not discard
    // conflicts or independently legal dual-wield occurrences.
    let unique_hand = |slot| {
        let mut rows = observed.gear.iter().filter(|g| g.slot == slot);
        let row = rows.next()?;
        rows.next().is_none().then_some(row)
    };
    let mirrored_offhand = unique_hand(3)
        .zip(unique_hand(4))
        .is_some_and(|(off, main)| {
            off.item == main.item
                && off.cards == main.cards
                && off.refine == main.refine
                && off.grade == main.grade
                && off.random_options == main.random_options
                && off.unparsed_options == main.unparsed_options
                && NonZeroU64::new(u64::from(main.item)).is_some_and(|id| {
                    runtime
                        .placements
                        .catalog
                        .occupies_offhand(player, &ItemId(Id::Official(id)))
                })
        });
    for gear in observed.gear {
        if gear.slot == 3 && mirrored_offhand {
            // The complete second row remains in serialized raw evidence.
            continue;
        }
        let item = NonZeroU64::new(u64::from(gear.item)).map(|id| ItemId(Id::Official(id)));
        let rules = &runtime.placements.catalog;
        let shared_anchor = item.as_ref().and_then(|item| {
            original.equipment.iter().find_map(|piece| {
                (piece.item == StoredId::Official(u64::from(gear.item))
                    && rules.shared_head_occupancy(player, piece.slot, gear.slot, item))
                .then_some(piece.slot)
            })
        });
        let mut cards = vec![None; 4];
        let mut enchants = vec![None; 4];
        let mut note = String::new();
        let old_independent = original.details.slot_enchants.len();
        for (i, id) in gear.cards.into_iter().enumerate() {
            if id == 0 {
                continue;
            }
            // A shared physical item can be emitted twice with the same
            // entire socket vector. Do not activate an identical occurrence
            // already applied to the physical anchor.
            if shared_anchor
                .and_then(|anchor| original.equipment.iter().find(|p| p.slot == anchor))
                .is_some_and(|anchor| {
                    anchor.cards.get(i).and_then(Option::as_ref)
                        == Some(&StoredId::Official(u64::from(id)))
                        || anchor.enchants.get(i).and_then(Option::as_ref)
                            == Some(&StoredId::Official(u64::from(id)))
                })
            {
                continue;
            }
            let attach = ItemId(Id::Official(NonZeroU64::new(u64::from(id)).unwrap()));
            let card = item.as_ref().is_some_and(|item| {
                shared_anchor.is_none()
                    && rules
                        .attachment_candidate(
                            player,
                            gear.slot,
                            item,
                            i as u8,
                            Attachment::Card,
                            &attach,
                        )
                        .is_ok()
            });
            let enchant = item.as_ref().is_some_and(|item| {
                shared_anchor.is_none()
                    && rules
                        .attachment_candidate_without_fallback(
                            player,
                            gear.slot,
                            item,
                            i as u8,
                            Attachment::Enchant,
                            &attach,
                        )
                        .is_ok()
            });
            let independent = rules
                .validate_slot_enchant(&runtime.programs, player, gear.slot, i as u8, &attach)
                .is_ok();
            match (card, enchant, independent) {
                (true, false, _) => cards[i] = Some(StoredId::Official(u64::from(id))),
                (false, true, _) => enchants[i] = Some(StoredId::Official(u64::from(id))),
                (false, false, true) => {
                    if let Some(existing) = original
                        .details
                        .slot_enchants
                        .iter()
                        .find(|entry| entry.slot == gear.slot && entry.socket == i as u8)
                    {
                        if existing.item != StoredId::Official(u64::from(id)) {
                            warnings.push(format!(
                                "Slot {} socket {}: conflicting observed attachment {id}",
                                gear.slot,
                                i + 1
                            ));
                        }
                    } else {
                        original.details.slot_enchants.push(StoredSlotEnchant {
                            slot: gear.slot,
                            socket: i as u8,
                            item: StoredId::Official(u64::from(id)),
                        });
                    }
                }
                _ => {
                    let alternate: Vec<_> = observed_slots
                        .iter()
                        .filter_map(|&(slot, other)| {
                            if slot == gear.slot || other != gear.item {
                                return None;
                            }
                            let item = item.as_ref()?;
                            (rules.shared_head_occupancy(player, gear.slot, slot, item)
                                && rules
                                    .validate_slot_enchant(
                                        &runtime.programs,
                                        player,
                                        slot,
                                        i as u8,
                                        &attach,
                                    )
                                    .is_ok())
                            .then_some(slot)
                        })
                        .collect();
                    if let [slot] = alternate.as_slice() {
                        if original.details.slot_enchants.iter().any(|entry| {
                            entry.slot == *slot
                                && entry.socket == i as u8
                                && entry.item == StoredId::Official(u64::from(id))
                        }) {
                            continue;
                        }
                        if !original
                            .details
                            .slot_enchants
                            .iter()
                            .any(|entry| entry.slot == *slot && entry.socket == i as u8)
                        {
                            original.details.slot_enchants.push(StoredSlotEnchant {
                                slot: *slot,
                                socket: i as u8,
                                item: StoredId::Official(u64::from(id)),
                            });
                            continue;
                        }
                    }
                    if let Some(entry) = runtime.confirmed_replay_attachment(
                        gear.slot,
                        i as u8,
                        u64::from(gear.item),
                        u64::from(id),
                    ) {
                        confirmed.push(entry);
                        continue;
                    }
                    let visual =
                        runtime.is_visual_only_attachment(gear.slot, i as u8, u64::from(id));
                    // A generic no-table host route is weaker than explicit
                    // proof of another occupied head slot. Use it only when
                    // no such alternate ownership exists; ambiguity or a
                    // conflicting observed independent socket stays unresolved.
                    // Confirmed replay and visual-only evidence is stronger too.
                    if !visual
                        && alternate.is_empty()
                        && !card
                        && !enchant
                        && !independent
                        && shared_anchor.is_none()
                        && item.as_ref().is_some_and(|item| {
                            rules
                                .attachment_candidate(
                                    player,
                                    gear.slot,
                                    item,
                                    i as u8,
                                    Attachment::Enchant,
                                    &attach,
                                )
                                .is_ok()
                        })
                    {
                        enchants[i] = Some(StoredId::Official(u64::from(id)));
                        continue;
                    }
                    dormant.push(StoredDormantAttachment {
                        slot: gear.slot,
                        socket: i as u8,
                        item: Some(StoredId::Official(u64::from(id))),
                        candidates: vec![StoredId::Official(u64::from(id))],
                        source_name: runtime
                            .items
                            .get(u64::from(id))
                            .map(|x| x.display_name())
                            .unwrap_or_else(|| format!("#{id}")),
                        intended_host: (gear.item != 0)
                            .then_some(StoredId::Official(u64::from(gear.item))),
                        reason: if visual {
                            "source-proven visual effect; no active numerical program".into()
                        } else {
                            "RRF attachment lacks positive placement/program verification".into()
                        },
                        requires_review: true,
                    });
                    if !visual {
                        warnings.push(format!(
                            "Slot {} socket {}: replay attachment {id} unresolved",
                            gear.slot,
                            i + 1
                        ));
                    }
                }
            }
        }
        if !gear.unparsed_options.is_empty() {
            warnings.push(format!(
                "Slot {}: unsupported extended random-option bytes retained",
                gear.slot
            ));
        }
        if !gear.random_options.is_empty() {
            if shared_anchor.is_some() || item.is_none() {
                warnings.push(format!(
                    "Slot {}: random options on shared/empty row require review",
                    gear.slot
                ));
            } else {
                use crate::effects::{lower_program, EffectOrigin, Instruction};
                let mut notes = Vec::new();
                for (id, value) in gear.random_options {
                    let note = runtime
                        .rrf_random_options
                        .as_ref()
                        .ok()
                        .and_then(|m| m.note(id, value));
                    if let Some(note) = note.filter(|note| {
                        let lowered = lower_program(
                            EffectOrigin::SlotNote(gear.slot),
                            crate::script::parse_lines(note, 1),
                        );
                        !lowered.is_empty()
                            && lowered
                                .iter()
                                .all(|i| matches!(i.instruction, Instruction::Mapped(_)))
                    }) {
                        notes.push(note);
                    } else {
                        warnings.push(format!(
                            "Slot {}: unsupported random option {id}; raw observation retained",
                            gear.slot
                        ));
                    }
                }
                note = notes.join("\n");
            }
        }
        // Effective equipment is source-validated and the requested
        // enhancement values are preserved separately.
        let old_notes = original.details.slot_notes.len();
        let old_preferences = original.details.enhancement_preferences.len();
        let result = (|| {
            if shared_anchor.is_none() && item.is_some() {
                let mut piece = StoredEquipment {
                    slot: gear.slot,
                    item: StoredId::Official(u64::from(gear.item)),
                    refine: gear.refine,
                    grade: gear.grade,
                    cards,
                    enchants,
                };
                let effective = runtime
                    .placements
                    .catalog
                    .effective_piece(player, &Equipment::try_from(&piece)?)
                    .map_err(|e| e.to_string())?;
                piece.refine = effective.refine;
                piece.grade = effective.grade;
                if (piece.refine, piece.grade) != (gear.refine, gear.grade) {
                    original
                        .details
                        .enhancement_preferences
                        .push(StoredEnhancementPreference {
                            slot: gear.slot,
                            refine: gear.refine,
                            grade: gear.grade,
                        });
                }
                if !note.is_empty() {
                    original.details.slot_notes.push(SlotNote {
                        slot: gear.slot,
                        refine: piece.refine,
                        grade: piece.grade,
                        script: note,
                    });
                }
                original.equipment.push(piece);
            }
            validate_candidate(runtime, &original, player)
        })();
        if let Err(e) = result {
            original.equipment.retain(|p| p.slot != gear.slot);
            original.details.slot_enchants.truncate(old_independent);
            original.details.slot_notes.truncate(old_notes);
            original
                .details
                .enhancement_preferences
                .truncate(old_preferences);
            warnings.push(format!(
                "Slot {} item {} not activated: {e}",
                gear.slot, gear.item
            ));
        } else if let Some(anchor) = shared_anchor {
            shared_slots.push((anchor, gear.slot, gear.item, gear.refine, gear.grade));
        }
    }
    original.equipment.sort_by_key(|p| p.slot);
    original.details.slot_notes.sort_by_key(|n| n.slot);
    original
        .details
        .enhancement_preferences
        .sort_by_key(|p| p.slot);
    for (anchor_slot, occupied_slot, item, requested_refine, requested_grade) in shared_slots {
        original
            .details
            .shared_occupancy
            .push(StoredSharedOccupancy {
                anchor_slot,
                occupied_slot,
                item: StoredId::Official(u64::from(item)),
                source_name: runtime
                    .items
                    .get(u64::from(item))
                    .map(|i| i.display_name())
                    .unwrap_or_default(),
                requested_refine,
                requested_grade,
            });
    }
    original.details.dormant_attachments.extend(dormant);
    for entry in confirmed {
        if original
            .equipment
            .iter()
            .any(|p| p.slot == entry.slot && p.item == entry.host)
        {
            original.details.confirmed_legacy_attachments.push(entry);
        } else {
            warnings.push(format!(
                "Slot {} socket {}: confirmed attachment host not active; raw observation retained",
                entry.slot,
                entry.socket + 1
            ));
        }
    }
    original.validate()?;
    // Preserve raw numeric observations and review details in opaque V3
    // combat metadata; these are not editable/evaluated combat controls.
    original.details.legacy_buff_ids = evidence
        .get("efst")
        .and_then(serde_json::Value::as_array)
        .map(|v| {
            v.iter()
                .filter_map(|id| id.as_u64().and_then(|id| u32::try_from(id).ok()))
                .collect()
        })
        .unwrap_or_default();
    original.combat.insert(
            "rrf_import_evidence".into(),
            serde_json::json!({"schema_version":1,"observations":evidence,"unobserved_inputs":["rune"],"warnings":warnings,"reviewed":false}),
        );

    Ok(ReplayProject {
        project: original,
        warnings,
    })
}
fn validate_candidate(
    runtime: &RuntimeCatalog,
    project: &NativeProject,
    player: Player,
) -> Result<(), String> {
    project.validate()?;
    let gear = project
        .equipment
        .iter()
        .map(Equipment::try_from)
        .collect::<Result<Vec<_>, _>>()?;
    runtime
        .placements
        .catalog
        .validate_loadout(&runtime.programs, player, &gear)
        .map_err(|e| e.to_string())?;
    for entry in &project.details.slot_enchants {
        let StoredId::Official(id) = entry.item else {
            return Err("non-official replay attachment".into());
        };
        let id = ItemId(Id::Official(
            NonZeroU64::new(id).ok_or("zero replay attachment")?,
        ));
        runtime
            .placements
            .catalog
            .validate_slot_enchant(&runtime.programs, player, entry.slot, entry.socket, &id)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
