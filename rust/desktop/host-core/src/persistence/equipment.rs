//! Equipment and category preset IO with shared placement and enhancement validation.
use super::*;

pub(super) fn stored_item(id: &StoredId) -> Result<ItemId, String> {
    match id {
        StoredId::Official(id) => Ok(ItemId(Id::Official(
            NonZeroU64::new(*id).ok_or("zero item ID")?,
        ))),
        StoredId::Custom(_) => Err("custom equipment programs are not registered".into()),
    }
}
pub(crate) fn equipment_core(piece: &StoredEquipment) -> Result<Equipment, String> {
    Equipment::try_from(piece)
}

pub(super) fn player_from_project(project: &NativeProject) -> Result<Player, String> {
    Ok(Player {
        job_id: project.job_id,
        base_level: project
            .stats
            .get("base_level")
            .copied()
            .ok_or("missing base level")?
            .try_into()
            .map_err(|_| "invalid base level")?,
    })
}
/// The native persisted equipment is actual/effective, while a separate
/// preference retains the editor request. Slot notes on an equipped row use
/// effective enhancements for Core consistency; empty-row notes retain their
/// explicit independent editor state.
pub(super) fn normalize_requested(
    runtime: &RuntimeCatalog,
    project: &mut NativeProject,
) -> Result<(), String> {
    if project.equipment.is_empty() {
        return Ok(());
    }
    let player = player_from_project(project)?;
    let requested = project
        .details
        .enhancement_preferences
        .iter()
        .map(|p| (p.slot, (p.refine, p.grade)))
        .collect::<BTreeMap<_, _>>();
    let mut preferences = vec![];
    for piece in &mut project.equipment {
        let (refine, grade) = requested
            .get(&piece.slot)
            .copied()
            .unwrap_or((piece.refine, piece.grade));
        let mut req = equipment_core(piece)?;
        req.refine = refine;
        req.grade = grade;
        let effective = runtime
            .placements
            .catalog
            .effective_piece(player, &req)
            .map_err(|e| e.to_string())?;
        piece.refine = effective.refine;
        piece.grade = effective.grade;
        if (refine, grade) != (effective.refine, effective.grade) {
            preferences.push(
                ro_core::core::io::project_json::StoredEnhancementPreference {
                    slot: piece.slot,
                    refine,
                    grade,
                },
            );
        }
        for note in project
            .details
            .slot_notes
            .iter_mut()
            .filter(|n| n.slot == piece.slot)
        {
            note.refine = piece.refine;
            note.grade = piece.grade;
        }
    }
    project.details.enhancement_preferences = preferences;
    Ok(())
}
pub(super) fn validate_project_gear(
    runtime: &RuntimeCatalog,
    project: &NativeProject,
) -> Result<(), String> {
    // A wholly unsupplied editor may be stored/reopened. No player/effects
    // are manufactured and this does not create a validated loadout.
    if project.job_id == 0
        && !project.stats.contains_key("base_level")
        && project.equipment.is_empty()
        && project.details.slot_enchants.is_empty()
        && project.details.rune.is_none()
        && project.details.pet.is_none()
        && project.skills.is_empty()
        && project.details.slot_notes.is_empty()
        && project.details.selected_buffs.is_empty()
        && project.details.attack_skill.is_none()
    {
        return Ok(());
    }
    let player = player_from_project(project)?;
    let gear = project
        .equipment
        .iter()
        .map(equipment_core)
        .collect::<Result<Vec<_>, String>>()?;
    runtime
        .placements
        .catalog
        .validate_loadout(&runtime.programs, player, &gear)
        .map_err(|e| e.to_string())?;
    for entry in &project.details.slot_enchants {
        runtime
            .placements
            .catalog
            .validate_slot_enchant(
                &runtime.programs,
                player,
                entry.slot,
                entry.socket,
                &stored_item(&entry.item)?,
            )
            .map_err(|e| e.to_string())?;
    }
    if let Some(rune) = &project.details.rune {
        let ItemId(Id::Official(item)) = stored_item(&rune.item)? else {
            return Err("unregistered rune".into());
        };
        runtime
            .runes
            .validate(
                &runtime.programs,
                ro_core::rune_rules::RuneSelection {
                    item,
                    groups: rune.groups,
                    refine: rune.refine,
                },
            )
            .map_err(|e| format!("invalid rune: {e:?}"))?;
    }
    runtime
        .buffs
        .validate_selection(&project.details.selected_buffs)?;
    Ok(())
}

impl Persistence {
    /// Native dialog-selected standalone preset import.
    pub fn open_category_preset(
        &self,
        path: &Path,
        kind: ro_core::core::io::category_preset::PresetKind,
    ) -> Result<OpenedCategoryPreset, String> {
        let runtime = self
            .runtime()
            .ok_or("category preset requires runtime catalog")?;
        let catalog = self
            .catalogs
            .as_ref()
            .ok_or("category preset requires identity catalog")?;
        let bytes = read_selected(path, &["json"], PRESET_LIMIT)?;
        let preset = ro_core::core::io::category_preset::CategoryPreset::decode(
            &bytes,
            kind,
            &catalog.items,
            runtime,
        )?;
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("invalid preset filename")?
            .to_owned();
        Ok(OpenedCategoryPreset {
            name,
            preset: CategoryPresetDraft::from_stored(preset),
        })
    }
    pub fn save_category_preset(
        &self,
        path: &Path,
        preset: &CategoryPresetDraft,
    ) -> Result<(), String> {
        let runtime = self
            .runtime()
            .ok_or("category preset requires runtime catalog")?;
        let bytes = preset.stored()?.encode(runtime)?;
        write_selected(path, &["json"], &bytes, PRESET_LIMIT)
    }
    /// Lightweight read-only enhancement preview, no file or profile mutation.
    /// The UI retains requested values and displays actual capability for the selected item.
    pub fn preview_enhancement(
        &self,
        slot: u16,
        item_id: &str,
        requested_refine: u8,
        requested_grade: u8,
        player: Player,
    ) -> Result<EffectiveEnhancementView, String> {
        let runtime = self.runtime.as_deref().ok_or(PENDING)?;
        let item = parse_id(item_id)?;
        let requested = Equipment {
            slot,
            item: stored_item(&item)?,
            refine: requested_refine,
            grade: requested_grade,
            cards: vec![],
            enchants: vec![],
        };
        let actual = runtime
            .placements
            .catalog
            .effective_piece(player, &requested)
            .map_err(|e| e.to_string())?;
        runtime
            .placements
            .catalog
            .validate_piece(&runtime.programs, player, &actual)
            .map_err(|e| e.to_string())?;
        Ok(EffectiveEnhancementView {
            slot,
            item_id: item_id.to_owned(),
            requested_refine,
            requested_grade,
            effective_refine: actual.refine,
            effective_grade: actual.grade,
            occupied_slots: (10..=12)
                .chain(41..=43)
                .filter(|other| {
                    runtime.placements.catalog.shared_head_occupancy(
                        player,
                        slot,
                        *other,
                        &actual.item,
                    )
                })
                .collect(),
        })
    }
    /// A standalone preset has no owning character. Resolve names against
    /// all source-supported placements, then prove that the whole piece
    /// (including its attachments) is legal for at least one actual job.
    /// Any ambiguity across jobs is rejected rather than selecting one by
    /// the active desktop profile. Actual use still validates that player.
    pub(crate) fn open_equipment_for_preset_migration(
        &self,
        path: &Path,
        slot: u16,
    ) -> Result<(EquipmentDraft, Player), String> {
        let runtime = self.runtime.as_deref().ok_or(PENDING)?;
        let mut candidates = runtime
            .jobs
            .ids()
            .filter_map(|job_id| {
                runtime
                    .job_status
                    .max_supported_level(job_id)
                    .map(|base_level| Player { job_id, base_level })
            })
            .collect::<Vec<_>>();
        candidates.sort_by_key(|p| p.job_id);
        let gate = |scope: &Scope, id| {
            candidates
                .iter()
                .any(|&player| placement_candidate(runtime, player, scope, id))
        };
        let draft = self.open_equipment(path, slot, Some(&gate))?;
        let equipment = equipment_core(&draft.stored(slot)?.ok_or("empty preset")?)?;
        let catalog = &runtime.placements.catalog;
        let witness = candidates
            .into_iter()
            .find(|&player| {
                catalog
                    .effective_piece(player, &equipment)
                    .is_ok_and(|effective| {
                        catalog
                            .validate_piece(&runtime.programs, player, &effective)
                            .is_ok()
                    })
            })
            .ok_or("no source-supported job can equip this entire preset")?;
        Ok((draft, witness))
    }
    pub fn open_equipment_for_player(
        &self,
        path: &Path,
        slot: u16,
        player: Player,
    ) -> Result<EquipmentDraft, String> {
        let runtime = self.runtime.as_deref().ok_or(PENDING)?;
        let gate = |scope: &Scope, id| placement_candidate(runtime, player, scope, id);
        let draft = self.open_equipment(path, slot, Some(&gate))?;
        let equipment = draft.stored(slot)?.ok_or("empty preset")?;
        runtime
            .placements
            .catalog
            .validate_piece(
                &runtime.programs,
                player,
                &runtime
                    .placements
                    .catalog
                    .effective_piece(player, &equipment_core(&equipment)?)
                    .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        Ok(draft)
    }
    pub fn save_equipment_for_player(
        &self,
        path: &Path,
        slot: u16,
        piece: &EquipmentDraft,
        player: Player,
    ) -> Result<(), String> {
        let runtime = self.runtime.as_deref().ok_or(PENDING)?;
        let gate = |scope: &Scope, id| placement_candidate(runtime, player, scope, id);
        let equipment = piece.stored(slot)?.ok_or("empty preset")?;
        runtime
            .placements
            .catalog
            .validate_piece(
                &runtime.programs,
                player,
                &runtime
                    .placements
                    .catalog
                    .effective_piece(player, &equipment_core(&equipment)?)
                    .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        self.save_equipment(path, slot, piece, Some(&gate))
    }
    pub fn open_equipment(
        &self,
        path: &Path,
        slot: u16,
        eligibility: Eligibility<'_>,
    ) -> Result<EquipmentDraft, String> {
        let text = read_selected(path, &["json"], PRESET_LIMIT)?;
        self.decode_equipment_bytes(&text, slot, eligibility)
    }
    fn decode_equipment_bytes(
        &self,
        bytes: &[u8],
        slot: u16,
        eligibility: Eligibility<'_>,
    ) -> Result<EquipmentDraft, String> {
        if bytes.len() > PRESET_LIMIT {
            return Err("equipment preset exceeds file size limit".into());
        }
        let gate = eligibility.ok_or(PENDING)?;
        let catalog = self
            .catalogs
            .as_ref()
            .ok_or("equipment verification requires the selected source catalog")?;
        let preset = read_equipment(
            bytes,
            slot,
            &catalog.items,
            Some(&catalog.enchant_routes),
            gate,
        )?;
        EquipmentDraft::from_stored(&preset.equipment, true, preset.note)
    }
    pub fn decode_equipment(
        &self,
        text: &str,
        slot: u16,
        eligibility: Eligibility<'_>,
    ) -> Result<EquipmentDraft, String> {
        self.decode_equipment_bytes(text.as_bytes(), slot, eligibility)
    }
    fn encode_equipment_bytes(
        &self,
        slot: u16,
        piece: &EquipmentDraft,
        eligibility: Eligibility<'_>,
    ) -> Result<Vec<u8>, String> {
        let gate = eligibility.ok_or(PENDING)?;
        let catalog = self
            .catalogs
            .as_ref()
            .ok_or("equipment verification requires the selected source catalog")?;
        let equipment = piece.stored(slot)?.ok_or("no equipment selected")?;
        write_equipment(
            &EquipmentPreset::new(equipment, piece.note.clone()),
            slot,
            &catalog.items,
            gate,
        )
    }
    pub fn encode_equipment(
        &self,
        slot: u16,
        piece: &EquipmentDraft,
        eligibility: Eligibility<'_>,
    ) -> Result<String, String> {
        let bytes = self.encode_equipment_bytes(slot, piece, eligibility)?;
        if bytes.len() > PRESET_LIMIT {
            return Err("equipment preset exceeds file size limit".into());
        }
        String::from_utf8(bytes).map_err(|e| e.to_string())
    }
    pub fn save_equipment(
        &self,
        path: &Path,
        slot: u16,
        piece: &EquipmentDraft,
        eligibility: Eligibility<'_>,
    ) -> Result<(), String> {
        let bytes = self.encode_equipment_bytes(slot, piece, eligibility)?;
        write_selected(path, &["json"], &bytes, PRESET_LIMIT)
    }
}
