//! Resolve and validate a live draft into an independent canonical project.
use super::*;

impl Persistence {
    /// Resolve the live draft with the exact same normalization and preservation
    /// as Save. No file, session, or source snapshot is mutated by calculation.
    pub fn calculate_draft(
        &self,
        id: Option<&str>,
        draft: &Draft,
        resolved_target: Option<&ro_core::monster::Monster>,
        rules: &ro_core::skill_rules::SkillRuleCatalog,
        traced: bool,
    ) -> Result<
        ro_core::core::io::adapters::project_calculation::ProjectCalculation,
        ro_core::core::io::adapters::project_calculation::ProjectCalculationError,
    > {
        use ro_core::core::io::adapters::project_calculation::ProjectCalculationError;
        let project = self
            .resolve_draft(id, draft)
            .map_err(ProjectCalculationError::Invalid)?;
        let runtime = self
            .runtime()
            .ok_or_else(|| ProjectCalculationError::Invalid(PENDING.into()))?;
        runtime.calculate_project(&project, resolved_target, rules, traced)
    }

    /// Resolve an editable draft without writing files or changing its native session.
    pub fn resolve_draft(&self, id: Option<&str>, draft: &Draft) -> Result<NativeProject, String> {
        draft.validate_calculation_bounds()?;
        validate_basic(draft)?;
        let previous = id
            .map(|id| self.sessions.get(id).ok_or("unknown project session"))
            .transpose()?;
        self.project_from_draft(previous, draft, None)
    }

    pub(super) fn project_from_draft(
        &self,
        previous: Option<&Snapshot>,
        draft: &Draft,
        eligibility: Eligibility<'_>,
    ) -> Result<NativeProject, String> {
        let mut project = previous
            .map(|s| s.original.clone())
            .unwrap_or_else(|| NativeProject {
                metadata: Metadata::default(),
                region: "TWRO".into(),
                job_id: 0,
                stats: BTreeMap::new(),
                equipment: vec![],
                skills: vec![],
                target: None,
                details: Default::default(),
                combat: Default::default(),
            });
        let baseline = previous.map(|s| &s.draft);
        let defaults = projection(&project)?;
        let old = baseline.unwrap_or(&defaults);
        if draft.region != old.region {
            return Err("changing region requires a compatible runtime catalog".into());
        }
        macro_rules! control {
            ($field:ident,$key:literal) => {
                if draft.$field != old.$field {
                    project
                        .combat
                        .insert($key.into(), serde_json::json!(draft.$field));
                }
            };
        }
        control!(include_job_bonus, "include_job_bonus");
        control!(hp_percent, "hp_percent");
        control!(sp_percent, "sp_percent");
        // Explicit placement mode; Core retains qualification and structural validation.
        control!(force, "editor_force_search");
        let mode = equipment::placement_mode(draft.force);
        if draft.combat_settings != old.combat_settings {
            for key in old.combat_settings.keys() {
                if !draft.combat_settings.contains_key(key) {
                    project.combat.remove(key);
                }
            }
            for (key, value) in &draft.combat_settings {
                if old.combat_settings.get(key) != Some(value) {
                    validate_combat(key, value)?;
                    project.combat.insert(key.clone(), value.clone());
                }
            }
        }
        if draft.rune != old.rune {
            project.details.rune = draft
                .rune
                .as_ref()
                .map(|r| -> Result<StoredRune, String> {
                    let item = parse_id(&r.item_id)?;
                    let ItemId(Id::Official(id)) = stored_item(&item)? else {
                        return Err("unregistered rune".into());
                    };
                    let runtime = self
                        .runtime()
                        .ok_or("rune selection requires runtime catalog")?;
                    runtime
                        .runes
                        .validate(
                            &runtime.programs,
                            ro_core::rune_rules::RuneSelection {
                                item: id,
                                groups: r.groups,
                                refine: r.refine,
                            },
                        )
                        .map_err(|e| format!("invalid rune: {e:?}"))?;
                    Ok(StoredRune {
                        item,
                        groups: r.groups,
                        refine: r.refine,
                    })
                })
                .transpose()?;
        }
        if draft.pet != old.pet {
            project.details.pet = draft
                .pet
                .as_ref()
                .map(|r| -> Result<StoredPet, String> {
                    let item = parse_id(&r.item_id)?;
                    let StoredId::Official(id) = item else {
                        return Err("unregistered pet".into());
                    };
                    let runtime = self
                        .runtime()
                        .ok_or("pet selection requires runtime catalog")?;
                    if !runtime.placements.search_kinds.get(&id).is_some_and(|k| {
                        k.contains(&ro_core::core::io::official_placement::SourceKind::Pet)
                    }) || r.intimacy > 4
                    {
                        return Err("invalid pet identity/intimacy".into());
                    }
                    Ok(StoredPet {
                        item: StoredId::Official(id),
                        intimacy: r.intimacy,
                    })
                })
                .transpose()?;
        }
        if draft.selected_buffs != old.selected_buffs {
            let selected = draft
                .selected_buffs
                .iter()
                .map(|id| ro_core::buffs::BuffId::parse(id))
                .collect::<Result<Vec<_>, _>>()?;
            self.runtime()
                .ok_or("buff selection requires runtime catalog")?
                .buffs
                .validate_selection(&selected)?;
            project.details.selected_buffs = selected;
        }
        if draft.selected_buff_levels != old.selected_buff_levels {
            let levels = draft
                .selected_buff_levels
                .iter()
                .map(|(id, &level)| Ok((ro_core::buffs::BuffId::parse(id)?, level)))
                .collect::<Result<BTreeMap<_, _>, String>>()?;
            self.runtime()
                .ok_or("buff levels require runtime catalog")?
                .buffs
                .validate_levels(&levels)?;
            project.details.selected_buff_levels = levels;
        }
        if draft.dynamic_skills != old.dynamic_skills {
            let catalog = self
                .catalogs
                .as_ref()
                .ok_or("dynamic skill selection requires catalog")?;
            let mut seen = BTreeSet::new();
            if draft
                .dynamic_skills
                .iter()
                .any(|&id| !seen.insert(id) || catalog.skills.display_name(u64::from(id)).is_none())
            {
                return Err("invalid dynamic skill selection".into());
            }
            project.details.dynamic_skills = draft.dynamic_skills.clone();
        }
        if draft.formula_override != old.formula_override {
            project.details.formula_override = draft.formula_override.clone();
        }
        if draft.attack_selections != old.attack_selections {
            project.details.attack_selections = draft.attack_selections.clone();
        }
        if draft.job_id != old.job_id || previous.is_none() {
            if draft.job_id != 0
                && !self
                    .catalogs
                    .as_ref()
                    .is_some_and(|c| c.jobs.display_name(draft.job_id.into()).is_some())
            {
                return Err("selected job ID not verified in loaded catalog".into());
            }
            project.job_id = draft.job_id;
        }
        if draft.skills != old.skills {
            let catalog = self
                .catalogs
                .as_ref()
                .ok_or("skill profile verification requires catalog")?;
            let mut selected = Vec::new();
            for skill in &draft.skills {
                let id = parse_id(&skill.id)?;
                if !matches!(&id,StoredId::Official(n) if *n<=u32::MAX.into()&&catalog.skills.display_name(*n).is_some())
                {
                    return Err("unverified learned skill identity".into());
                }
                selected.push((id, skill.level))
            }
            project.skills = selected;
            // Retain the exact original historical observation note. Core
            // verifies unchanged individual observations against current skills;
            // new or edited outside skills cannot inherit legacy evidence.
        }
        if draft.attack_skill != old.attack_skill || draft.attack_level != old.attack_level {
            let catalog = self
                .catalogs
                .as_ref()
                .ok_or("attack skill verification requires catalog")?;
            let id = draft.attack_skill.as_deref().map(parse_id).transpose()?;
            if id.as_ref().is_some_and(|id| match id {
                StoredId::Official(n) => {
                    *n > u32::MAX.into() || catalog.skills.display_name(*n).is_none()
                }
                // A custom ID is a persisted editor selection, not permission to
                // execute. The effective immutable SkillRuleCatalog validates it
                // during calculation; removed custom rules remain explicit errors.
                StoredId::Custom(s) => s == "custom:00000000000000000000000000000000",
            }) {
                return Err("unverified attack skill identity".into());
            }
            project.details.attack_skill = id;
            project.details.attack_level = draft.attack_level;
        }
        if draft.target_id != old.target_id {
            let selected = draft.target_id.as_deref().map(parse_id).transpose()?;
            if let Some(ref id) = selected {
                let StoredId::Official(id) = id else {
                    return Err("custom monster target is not verified".into());
                };
                let runtime = self
                    .runtime
                    .as_deref()
                    .ok_or("monster target selection requires the runtime catalog")?;
                if !runtime
                    .monsters
                    .iter()
                    .any(|m| u64::from(m.id.get()) == *id)
                {
                    let verified = u32::try_from(*id)
                        .ok()
                        .and_then(|id| self.verified_monsters.get(&id));
                    // The registered API response proves the target identity.
                    // Scenario controls remain user-editable (including aliases
                    // in legacy snapshot fields), not frozen combat inputs.
                    let snapshot_id = draft
                        .combat_settings
                        .get("monster")
                        .and_then(|m| m.get("monster_id"))
                        .and_then(serde_json::Value::as_i64);
                    if verified.is_none() || snapshot_id != i64::try_from(*id).ok() {
                        return Err("selected monster ID not verified in source catalog or native API snapshot".into());
                    }
                }
            }
            project.target = selected;
        }
        let write_stat =
            |project: &mut NativeProject, key: &str, value: Option<i64>, old: Option<i64>| {
                if (previous.is_none() && draft.job_id != 0)
                    || value != old
                    || (baseline.is_some_and(|prior| prior.job_id == 0) && draft.job_id != 0)
                {
                    if let Some(v) = value {
                        project.stats.insert(key.into(), v);
                    } else {
                        project.stats.remove(key);
                    }
                }
            };
        write_stat(
            &mut project,
            "base_level",
            Some(draft.base_level),
            Some(old.base_level),
        );
        write_stat(
            &mut project,
            "job_level",
            Some(draft.job_level),
            Some(old.job_level),
        );
        for (key, value) in &draft.stats {
            write_stat(
                &mut project,
                &key.to_ascii_lowercase(),
                Some(*value),
                old.stats.get(key).copied(),
            );
        }
        write_stat(&mut project, "mhp", draft.mhp, old.mhp);
        write_stat(&mut project, "msp", draft.msp, old.msp);

        // Compare projected rows. Identical rows preserve exact original vector
        // lengths, IDs and order. Unknown/unrepresented slots remain untouched.
        let mut slots = old
            .equipment
            .keys()
            .chain(draft.equipment.keys())
            .copied()
            .collect::<Vec<_>>();
        slots.sort_unstable();
        slots.dedup();
        let slot_enchants_changed = draft.slot_enchants != old.slot_enchants;
        if slot_enchants_changed {
            if project.region != "TWRO" {
                return Err(
                    "independent slot enchant policy for this region is unsupported".into(),
                );
            }
            let runtime = self.runtime.as_deref().ok_or(PENDING)?;
            let player = Player {
                job_id: draft.job_id,
                base_level: draft
                    .base_level
                    .try_into()
                    .map_err(|_| "invalid base level")?,
            };
            let mut selected = vec![];
            for e in &draft.slot_enchants {
                let item = parse_id(&e.item_id)?;
                runtime
                    .placements
                    .catalog
                    .validate_slot_enchant_with_mode(
                        &runtime.programs,
                        player,
                        e.slot,
                        e.socket,
                        &stored_item(&item)?,
                        mode,
                    )
                    .map_err(|e| e.to_string())?;
                selected.push(ro_core::core::io::project_json::StoredSlotEnchant {
                    slot: e.slot,
                    socket: e.socket,
                    item,
                });
            }
            // Replace or clear metadata only at a deliberately edited, validated
            // independent socket. Preserve unrelated historical evidence.
            let replaced_positions = draft
                .slot_enchants
                .iter()
                .filter(|entry| !old.slot_enchants.contains(entry))
                .chain(
                    old.slot_enchants
                        .iter()
                        .filter(|entry| !draft.slot_enchants.contains(entry)),
                )
                .map(|entry| (entry.slot, entry.socket))
                .collect::<BTreeSet<_>>();
            project
                .details
                .confirmed_legacy_attachments
                .retain(|entry| !replaced_positions.contains(&(entry.slot, entry.socket)));
            project
                .details
                .dormant_attachments
                .retain(|entry| !replaced_positions.contains(&(entry.slot, entry.socket)));
            project.details.slot_enchants = selected;
        }
        let mut gear_changed = slot_enchants_changed;
        for slot in slots {
            let before = old.equipment.get(&slot);
            let after = draft.equipment.get(&slot);
            if before == after {
                continue;
            }
            if matches!(slot, 100..=102) {
                return Err(
                    "special stone/pet/skill draft changes have no verified native mapping".into(),
                );
            }
            let (mut changed, detached) = after
                .map(|p| p.stored_parts(slot))
                .transpose()?
                .unwrap_or_default();
            let (old_piece, old_detached) = before
                .map(|p| p.stored_parts(slot))
                .transpose()?
                .unwrap_or_default();
            if old_detached != detached {
                gear_changed = true;
                project
                    .details
                    .detached_attachments
                    .retain(|a| a.slot != slot);
                project.details.detached_attachments.extend(detached);
            }
            // The live draft owns its socket contents, including explicit changes
            // since the saved snapshot. Transfer through the Core's atomic codec.
            if !old_detached.is_empty() {
                if let Some(piece) = &mut changed {
                    project.details.detached_attachments.extend(
                        StoredDetachedAttachment::from_sockets(
                            slot,
                            &piece.cards,
                            &piece.enchants,
                        )?,
                    );
                    piece.cards.fill(None);
                    piece.enchants.fill(None);
                    project.details.reattach_to(piece)?;
                }
            }
            project.details.slot_notes.retain(|note| note.slot != slot);
            if let Some(p) = after.filter(|p| !p.note.is_empty()) {
                project.details.slot_notes.push(ro_core::loadout::SlotNote {
                    slot,
                    refine: p.refine,
                    grade: p.grade,
                    script: p.note.clone(),
                });
            }
            // Empty rows may retain range-valid editor preferences, without an
            // equipment ID or active effect. A note owns its explicit controls.
            project
                .details
                .empty_slot_metadata
                .retain(|e| e.slot != slot);
            if changed.is_none() {
                if let Some(p) =
                    after.filter(|p| p.note.is_empty() && (p.refine != 0 || p.grade != 0))
                {
                    project.details.empty_slot_metadata.push(
                        ro_core::core::io::project_json::StoredEmptySlot {
                            slot,
                            refine: p.refine,
                            grade: p.grade,
                        },
                    );
                }
            }
            if old_piece == changed {
                continue;
            }
            gear_changed = true;
            project
                .details
                .enhancement_preferences
                .retain(|p| p.slot != slot);
            if let Some(piece) = changed {
                project
                    .details
                    .empty_slot_metadata
                    .retain(|e| e.slot != slot);
                if project.equipment.contains(&piece) {
                    continue;
                }
                if project.region != "TWRO" {
                    return Err("equipment placement policy for this region is unsupported".into());
                }
                let catalog = self
                    .catalogs
                    .as_ref()
                    .ok_or("equipment verification requires the selected source catalog")?;
                let player = Player {
                    job_id: draft.job_id,
                    base_level: draft
                        .base_level
                        .try_into()
                        .map_err(|_| "invalid base level")?,
                };
                let runtime_gate = |scope: &Scope, id| {
                    self.runtime
                        .as_deref()
                        .is_some_and(|runtime| placement_candidate(runtime, player, scope, id))
                };
                let gate = if self.runtime.is_some() {
                    &runtime_gate as &dyn Fn(&Scope, u64) -> bool
                } else {
                    eligibility.ok_or(PENDING)?
                };
                // Native drafts carry typed card/enchant fields. Do not
                // reinterpret them using the legacy positional name-array contract.
                // The complete loadout below is validated by Core.
                if self.runtime.is_none() {
                    write_equipment(
                        &EquipmentPreset::new(piece.clone(), String::new()),
                        slot,
                        &catalog.items,
                        gate,
                    )?;
                } else {
                    ro_core::core::io::equipment_json::write_equipment_with_native_validation(
                        &EquipmentPreset::new(piece.clone(), String::new()),
                        slot,
                        &catalog.items,
                        gate,
                        Some(&|stored| {
                            equipment::validate_requested_piece(
                                self.runtime.as_deref().ok_or(PENDING)?,
                                player,
                                stored,
                                mode,
                            )
                        }),
                    )?;
                }
                if let Some(existing) = project.equipment.iter_mut().find(|e| e.slot == slot) {
                    *existing = piece;
                } else {
                    project.equipment.push(piece);
                }
            } else {
                project.equipment.retain(|piece| piece.slot != slot);
            }
        }
        if gear_changed {
            // A historical shared-slot row cannot remain an active alias after
            // replacing its physical owner. The migration correction and
            // independent socket selections remain in the project.
            project.details.shared_occupancy.retain(|row| {
                project
                    .equipment
                    .iter()
                    .any(|piece| piece.slot == row.anchor_slot && piece.item == row.item)
            });
        }
        if gear_changed
            || draft.job_id != old.job_id
            || draft.base_level != old.base_level
            || draft.force != old.force
        {
            let has_gear = !project.equipment.is_empty()
                || !project.details.slot_enchants.is_empty()
                || !project.details.detached_attachments.is_empty();
            if has_gear && self.runtime.is_some() {
                normalize_requested(self.runtime.as_deref().unwrap(), &mut project, mode)?;
                validate_project_gear(self.runtime.as_deref().unwrap(), &project, mode)?;
            } else if has_gear && eligibility.is_none() {
                return Err(PENDING.into());
            }
        }
        if !gear_changed {
            for note in &mut project.details.slot_notes {
                if let Some(piece) = project.equipment.iter().find(|p| p.slot == note.slot) {
                    note.refine = piece.refine;
                    note.grade = piece.grade;
                }
            }
        }
        if draft.attack_selections != old.attack_selections
            || (gear_changed && !project.details.attack_selections.is_empty())
        {
            let runtime = self
                .runtime()
                .ok_or("attack trigger selection requires runtime catalog")?;
            let gear = project
                .equipment
                .iter()
                .map(equipment_core)
                .collect::<Result<Vec<_>, _>>()?;
            let mut extras = ro_core::special::CharacterExtras::try_from(&project.details)?;
            extras.placement_mode = mode;
            runtime
                .calculation_catalog()
                .inspect_attack_triggers(
                    equipment::player_from_project(&project)?,
                    &gear,
                    &extras,
                    &project.details.attack_selections,
                )
                .map_err(|e| format!("{e:?}"))?;
        }
        Ok(project)
    }
}
