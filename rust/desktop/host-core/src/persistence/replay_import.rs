//! Replay-derived observations and explicit review acknowledgement.
use super::*;

pub(super) fn rrf_warnings(project: &NativeProject) -> Vec<String> {
    project
        .combat
        .get("rrf_import_evidence")
        .and_then(|e| e.get("warnings"))
        .and_then(serde_json::Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}
pub(super) fn rrf_review_pending(project: &NativeProject) -> bool {
    project.combat.get("rrf_import_evidence").is_some_and(|e| {
        e.get("reviewed").and_then(serde_json::Value::as_bool) != Some(true)
            && !e
                .get("warnings")
                .and_then(serde_json::Value::as_array)
                .is_some_and(Vec::is_empty)
    })
}

impl Persistence {
    /// Explicit acknowledgement of omissions after reviewing/editing the
    /// draft. This is not a declaration that omitted observations were known.
    pub fn acknowledge_rrf_review(&mut self, id: &str, draft: &Draft) -> Result<(), String> {
        self.resolve_draft(Some(id), draft)?;
        let session = self.sessions.get_mut(id).ok_or("Unknown project session")?;
        let evidence = session
            .original
            .combat
            .get_mut("rrf_import_evidence")
            .and_then(serde_json::Value::as_object_mut)
            .ok_or("Not an RRF import")?;
        if evidence
            .get("schema_version")
            .and_then(serde_json::Value::as_u64)
            != Some(1)
        {
            return Err("Unsupported RRF import evidence".into());
        }
        evidence.insert("reviewed".into(), serde_json::Value::Bool(true));
        Ok(())
    }

    /// Import an explicitly chosen replay into a separate unsaved session.
    pub fn import_replay(&mut self, path: &Path) -> Result<ReplayImport, String> {
        self.reserve_session()?;
        let bytes = crate::files::read_regular_bounded(path, crate::replay::MAX_REPLAY_BYTES)?;
        let replay = ro_core::core::io::rrf::read(&bytes).map_err(|e| e.to_string())?;
        let observed = ro_core::core::io::rrf::import::observe(&replay);
        let runtime = self.runtime().ok_or("Select runtime catalog first")?;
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
        let mut draft = Draft {
            job_id: job,
            base_level: i64::from(level),
            job_level: i64::from(job_level),
            // Stage19 imports started with data/default.json (size 0).
            // RRF contains no chosen simulation target; preserve that editor
            // default explicitly instead of inheriting Core's absent-field
            // fallback of medium. This is a scenario, not replay evidence.
            combat_settings: BTreeMap::from([("size".into(), serde_json::json!(0))]),
            ..Default::default()
        };
        for (key, value) in &mut draft.stats {
            if let Some(n) = observed.stats.get(key.as_str()).filter(|n| **n <= 999) {
                *value = i64::from(*n);
            } else {
                warnings.push(format!("Stat {key} unobserved; editor default retained"));
            }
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
        draft.skills = learned
            .into_iter()
            .map(|(id, level)| LearnedSkillDraft {
                id: id.to_string(),
                level,
            })
            .collect();
        draft.selected_buffs = runtime
            .buffs
            .restore_legacy_ids(&observed.efst)
            .into_iter()
            .map(String::from)
            .collect();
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
            let ids: Vec<_> =
                species
                    .as_ref()
                    .map(|species| {
                        runtime
                            .items
                            .iter()
                            .filter(|item| {
                                ["寵物蛋", "魔物蛋", "魔物之蛋", "寵物之蛋"]
                                    .iter()
                                    .any(|suffix| item.base_name == format!("{species}{suffix}"))
                                    && runtime.placements.search_kinds.get(&item.id).is_some_and(
                                        |k| {
                                            k.contains(
                                            &ro_core::core::io::official_placement::SourceKind::Pet,
                                        )
                                        },
                                    )
                            })
                            .map(|i| i.id)
                            .collect()
                    })
                    .unwrap_or_default();
            if let ([id], Some(intimacy)) = (ids.as_slice(), intimacy) {
                draft.pet = Some(PetDraft {
                    item_id: id.to_string(),
                    intimacy,
                });
            } else {
                warnings.push(
                    "Active pet species/egg or intimacy unresolved; raw observation retained"
                        .into(),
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
        for gear in observed.gear {
            let item = NonZeroU64::new(u64::from(gear.item)).map(|id| ItemId(Id::Official(id)));
            let rules = &runtime.placements.catalog;
            let shared_anchor = item.as_ref().and_then(|item| {
                draft.equipment.iter().find_map(|(&slot, piece)| {
                    (piece.item_id.as_deref() == Some(gear.item.to_string().as_str())
                        && rules.shared_head_occupancy(player, slot, gear.slot, item))
                    .then_some(slot)
                })
            });
            let mut piece = EquipmentDraft {
                slot: None,
                item_id: item.as_ref().map(|_| gear.item.to_string()),
                refine: gear.refine,
                grade: gear.grade,
                cards: vec![None; 4],
                enchants: vec![None; 4],
                note: String::new(),
            };
            let old_independent = draft.slot_enchants.len();
            for (i, id) in gear.cards.into_iter().enumerate() {
                if id == 0 {
                    continue;
                }
                // A shared physical item can be emitted twice with the same
                // entire socket vector. Do not activate an identical occurrence
                // already applied to the physical anchor.
                if shared_anchor
                    .and_then(|anchor| draft.equipment.get(&anchor))
                    .is_some_and(|anchor| {
                        anchor.cards.get(i).and_then(|v| v.as_deref())
                            == Some(id.to_string().as_str())
                            || anchor.enchants.get(i).and_then(|v| v.as_deref())
                                == Some(id.to_string().as_str())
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
                            .attachment_candidate(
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
                    (true, false, _) => piece.cards[i] = Some(id.to_string()),
                    (false, true, _) => piece.enchants[i] = Some(id.to_string()),
                    (false, false, true) => {
                        if let Some(existing) = draft
                            .slot_enchants
                            .iter()
                            .find(|entry| entry.slot == gear.slot && entry.socket == i as u8)
                        {
                            if existing.item_id != id.to_string() {
                                warnings.push(format!(
                                    "Slot {} socket {}: conflicting observed attachment {id}",
                                    gear.slot,
                                    i + 1
                                ));
                            }
                        } else {
                            draft.slot_enchants.push(SlotEnchantView {
                                slot: gear.slot,
                                socket: i as u8,
                                item_id: id.to_string(),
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
                            if draft.slot_enchants.iter().any(|entry| {
                                entry.slot == *slot
                                    && entry.socket == i as u8
                                    && entry.item_id == id.to_string()
                            }) {
                                continue;
                            }
                            if !draft
                                .slot_enchants
                                .iter()
                                .any(|entry| entry.slot == *slot && entry.socket == i as u8)
                            {
                                draft.slot_enchants.push(SlotEnchantView {
                                    slot: *slot,
                                    socket: i as u8,
                                    item_id: id.to_string(),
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
                                "RRF attachment lacks positive placement/program verification"
                                    .into()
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
                    use ro_core::effects::{lower_program, EffectOrigin, Instruction};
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
                                ro_core::script::parse_lines(note, 1),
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
                    piece.note = notes.join("\n");
                }
            }
            if shared_anchor.is_none() && item.is_some() {
                draft.equipment.insert(gear.slot, piece);
            }
            if let Err(e) = self.resolve_draft(None, &draft) {
                draft.equipment.remove(&gear.slot);
                draft.slot_enchants.truncate(old_independent);
                warnings.push(format!(
                    "Slot {} item {} not activated: {e}",
                    gear.slot, gear.item
                ));
            } else if let Some(anchor) = shared_anchor {
                shared_slots.push((anchor, gear.slot, gear.item, gear.refine, gear.grade));
            }
        }
        // The replay does not specify a simulator skill. Match the original
        // ordered profession selector rather than inventing a cast observation.
        if let Some(choice) = crate::damage_choices::choices(runtime, &draft)
            .into_iter()
            .find(|choice| choice.maximum > 0 && choice.formula_available)
        {
            draft.attack_skill = Some(choice.id);
            draft.attack_level = Some(choice.maximum);
        }
        let mut original = self.resolve_draft(None, &draft)?;
        for (anchor_slot, occupied_slot, item, requested_refine, requested_grade) in shared_slots {
            original.details.shared_occupancy.push(
                ro_core::core::io::project_json::StoredSharedOccupancy {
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
                },
            );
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
                warnings.push(format!("Slot {} socket {}: confirmed attachment host not active; raw observation retained",entry.slot,entry.socket+1));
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
            serde_json::json!({"schema_version":1,"observations":evidence,"warnings":warnings,"reviewed":false}),
        );
        let name = display_name(path)?;
        let draft = projection(&original)?;
        let session = self.insert(Snapshot {
            source: None,
            name,
            original,
            draft,
        });
        Ok(ReplayImport { session, warnings })
    }
}
