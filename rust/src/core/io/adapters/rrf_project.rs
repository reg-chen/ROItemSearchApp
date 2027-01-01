//! Canonical V3 translation of replay observations, independent of file dialogs,
//! renderer drafts and native sessions. Verify observed skill availability using
//! the existing calculation facade, never by inserting it into learned skills.
mod movement;
pub(crate) mod noncombat;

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
    /// Incomplete trait observations for characters with allocatable trait points are informational only.
    pub unobserved_traits: Vec<String>,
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
    let mut unobserved_traits = Vec::new();
    for key in [
        "AGI", "CON", "CRT", "DEX", "INT", "LUK", "POW", "SPL", "STA", "STR", "VIT", "WIS",
    ] {
        let value = if let Some(n) = observed.stats.get(key).filter(|n| **n <= 999) {
            i64::from(*n)
        } else {
            if matches!(key, "STR" | "AGI" | "VIT" | "INT" | "DEX" | "LUK") {
                warnings.push(format!("Stat {key} unobserved; editor default retained"));
                1
            } else {
                if observed.stats.contains_key(key) {
                    warnings.push(format!("Stat {key} invalid; editor default retained"));
                } else if crate::stat_points::trait_total(level as u16) > 0 {
                    unobserved_traits.push(key.to_owned());
                }
                0
            }
        };
        original.stats.insert(key.to_ascii_lowercase(), value);
    }
    let mut learned = BTreeMap::<u32, u16>::new();
    let mut conflicting_skills = BTreeSet::new();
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
            if conflicting_skills.contains(&id) {
                continue;
            }
            if let Some(old) = learned.insert(id, level) {
                if old != level {
                    learned.remove(&id);
                    conflicting_skills.insert(id);
                    warnings.push(format!("Conflicting skill observation {id}"));
                }
            }
        } else {
            warnings.push(format!("Unmapped/ambiguous skill {code}"));
        }
    }
    let mut external_availability = Vec::new();
    if let Ok(tree) = runtime.skill_allocation(job) {
        learned.retain(|id, level| {
            if tree.contains_skill(*id) {
                true
            } else {
                external_availability.push((*id, *level));
                false
            }
        });
    }
    original.skills = learned
        .into_iter()
        .map(|(id, level)| (StoredId::Official(u64::from(id)), level))
        .collect();
    // Restore protocol identities, not historical checkbox aliases. A
    // contradictory movement observation is never resolved by arbitrarily
    // enabling one of the conflicting numerical buffs.
    use crate::core::calculation::movement::{CartBoost, Posture};
    let (movement, movement_ids, movement_warnings) = movement::restore(&observed.efst);
    if movement != Default::default() {
        original.combat.insert(
            "movement".into(),
            serde_json::to_value(&movement).map_err(|e| e.to_string())?,
        );
    }
    warnings.extend(movement_warnings);
    let buff_status_ids: Vec<_> = observed
        .efst
        .iter()
        .copied()
        .filter(|id| match *id {
            movement::WHITESMITH_CART_BOOST => movement.cart_boost == CartBoost::Whitesmith,
            movement::GENETIC_CART_BOOST => movement.cart_boost == CartBoost::Genetic,
            333 => movement.posture == Posture::CloakingExceed,
            _ => true,
        })
        .collect();
    original.details.selected_buffs = runtime.buffs.restore_status_ids(&buff_status_ids);
    runtime
        .buffs
        .validate_selection(&original.details.selected_buffs)?;
    let mut unresolved_levels = Vec::new();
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
            } else if row.buff_ids.contains(&movement::GENETIC_CART_BOOST) {
                unresolved_levels.push((row.id, policy.skill_id, policy.max_level));
            }
        }
    }
    runtime
        .buffs
        .validate_levels(&original.details.selected_buff_levels)?;
    // Restore coherent live percentages from the same sample as EFST;
    // never use observed maximum pools as a replacement for Core calculation.
    let mut sp_observed = false;
    for (key, sample) in [
        ("hp_percent", observed.sampled_hp),
        ("sp_percent", observed.sampled_sp),
    ] {
        if let Some(sample) = sample {
            if let Some(percent) = sample.percent() {
                original
                    .combat
                    .insert(key.into(), serde_json::json!(percent));
                sp_observed |= key == "sp_percent";
            } else {
                warnings.push(format!(
                    "Replay {key} pool observations conflict; review the scenario"
                ));
            }
        }
    }
    if observed.efst.contains(&31) && !sp_observed {
        warnings.push(
            "Energy Coat SP percentage was not observed; review the scenario SP percentage".into(),
        );
    }
    let restored_buffs: BTreeSet<_> = runtime
        .buffs
        .displays()
        .filter(|b| original.details.selected_buffs.contains(&b.id))
        .flat_map(|b| b.buff_ids.iter().copied())
        .collect();
    // Explicitly reviewed visual and non-combat states come from the
    // regional ruleset. A real catalog buff always takes precedence, even
    // when not restored due to an exclusive group conflict.
    let catalog_statuses: BTreeSet<_> = runtime
        .buffs
        .displays()
        .flat_map(|row| row.buff_ids.iter().copied())
        .collect();
    let noncombat_statuses: BTreeSet<_> = observed
        .efst
        .iter()
        .copied()
        .filter(|id| {
            !catalog_statuses.contains(id) && runtime.rrf_noncombat_statuses.kind(*id).is_some()
        })
        .collect();
    let visual_statuses: Vec<_> = noncombat_statuses
        .iter()
        .copied()
        .filter(|id| {
            runtime.rrf_noncombat_statuses.kind(*id) == Some(noncombat::StatusKind::Visual)
        })
        .collect();
    // Passive state packets are evidence of a learned skill, not a new
    // buff. Suppress an omission warning only when its raw parameter agrees
    // with the actual learned level. A missing/conflicting level stays visible.
    let verified_passive_statuses: BTreeSet<_> = observed
        .efst
        .iter()
        .copied()
        .filter(|id| {
            !catalog_statuses.contains(id)
                && runtime
                    .rrf_noncombat_statuses
                    .passive_skill(*id)
                    .is_some_and(|skill| {
                        original.skills.iter().any(|(stored, level)| {
                            *stored == StoredId::Official(u64::from(skill))
                                && observed.efst_parameters.get(id) == Some(&i32::from(*level))
                                && *level > 0
                        })
                    })
        })
        .collect();
    let mut unknown_buffs: Vec<_> = observed
        .efst
        .into_iter()
        .filter(|id| {
            !restored_buffs.contains(id)
                && !movement_ids.contains(id)
                && !noncombat_statuses.contains(id)
                && !verified_passive_statuses.contains(id)
        })
        .collect();
    if movement.wind_walk && !restored_buffs.contains(&116) {
        warnings.push("Replay Wind Walk movement restored; FLEE effect is not verified".into());
    }
    if movement.debuff != crate::core::calculation::movement::Debuff::None {
        warnings.push(
            "Replay movement debuff restored; other numerical effects are not verified".into(),
        );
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
        // Fixed-length pet names in RRF may have space padding (e.g.
        // official Angeling name). Preserve raw evidence and normalize only
        // the lookup key, not interior characters.
        let ids: Vec<_> = species
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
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
                                .all(|i| matches!(i.instruction.as_ref(), Instruction::Mapped(_)))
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
    // The replay skill list includes skills granted by equipment, cards and
    // sets. Verify only after resolving the complete loadout; do not let an
    // observed level participate in its own proof. The normal status-only
    // facade already runs all grants, including conditional and set effects.
    // If this evaluation fails, preserve the original review warnings.
    let mut verified_availability = Vec::new();
    let mut verified_statuses: Vec<_> = verified_passive_statuses.into_iter().collect();
    if !external_availability.is_empty()
        || !unresolved_levels.is_empty()
        || unknown_buffs.contains(&42)
    {
        let calculation = runtime
            .calculate_project_with_skills(&original, None, &runtime.skill_rules, &[], false)
            .ok();
        for (id, level) in external_availability {
            if calculation
                .as_ref()
                .and_then(|result| {
                    result
                        .calculation
                        .character
                        .effects
                        .effects
                        .granted_skills
                        .get(&id)
                })
                .is_some_and(|&value| value >= i128::from(level))
            {
                verified_availability.push((id, level));
            } else {
                warnings.push(format!("Skill {id} Lv.{level} observed as availability, not a verified learned skill; raw observation retained"));
            }
        }
        // EFST_MOVHASTE_INFINITY is already accounted for when an independently
        // evaluated permanent-acceleration source is active. Never inject a
        // second movement bonus from the raw replay flag.
        if unknown_buffs.contains(&42)
            && calculation.as_ref().is_some_and(|result| {
                result.movement.sources.iter().any(|source| {
                    source.state == crate::core::calculation::movement::SourceState::Active
                        && source.reason == "permanent_agi"
                })
            })
        {
            unknown_buffs.retain(|id| *id != 42);
            verified_statuses.push(42);
        }
        for (_, skill, max) in unresolved_levels {
            let available = calculation
                .as_ref()
                .and_then(|result| result.calculation.character.enabled_skills.get(&skill))
                .copied();
            if !available.is_some_and(|level| (1..=i128::from(max)).contains(&level)) {
                warnings.push(format!(
                    "Replay skill {skill} buff level unobserved; review caster level"
                ));
            }
        }
    }
    if !unknown_buffs.is_empty() {
        warnings.push(format!("Unmapped replay status IDs: {unknown_buffs:?}"));
    }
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
            serde_json::json!({"schema_version":1,"observations":evidence,"verified_skill_availability":verified_availability,"noncombat_statuses":noncombat_statuses,"visual_statuses":visual_statuses,"verified_statuses":verified_statuses,"unobserved_inputs":["rune"],"unobserved_traits":unobserved_traits,"warnings":warnings,"reviewed":false}),
        );

    Ok(ReplayProject {
        project: original,
        warnings,
        unobserved_traits,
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
