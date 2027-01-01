//! Renderer transport types, canonical draft projection and shape guards.
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EquipmentDraft {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<u16>,
    pub item_id: Option<String>,
    pub refine: u8,
    pub grade: u8,
    pub cards: Vec<Option<String>>,
    pub enchants: Vec<Option<String>>,
    pub note: String,
}
impl EquipmentDraft {
    pub(super) fn from_stored(
        piece: &StoredEquipment,
        include_slot: bool,
        note: String,
    ) -> Result<Self, String> {
        fn positions(ids: &[Option<StoredId>]) -> Result<Vec<Option<String>>, String> {
            if ids.len() > 4 {
                return Err(
                    "project equipment has more than four positions; desktop cannot represent it"
                        .into(),
                );
            }
            let mut result = ids
                .iter()
                .map(|id| id.as_ref().map(id_string))
                .collect::<Vec<_>>();
            result.resize(4, None);
            Ok(result)
        }
        Ok(Self {
            slot: include_slot.then_some(piece.slot),
            item_id: Some(id_string(&piece.item)),
            refine: piece.refine,
            grade: piece.grade,
            cards: positions(&piece.cards)?,
            enchants: positions(&piece.enchants)?,
            note,
        })
    }
    pub(crate) fn stored(&self, slot: u16) -> Result<Option<StoredEquipment>, String> {
        let (piece, detached) = self.stored_parts(slot)?;
        if !detached.is_empty() {
            return Err(format!("slot {slot}: details without an equipment ID"));
        }
        Ok(piece)
    }

    pub(super) fn stored_parts(
        &self,
        slot: u16,
    ) -> Result<(Option<StoredEquipment>, Vec<StoredDetachedAttachment>), String> {
        if self.slot.is_some_and(|s| s != slot) {
            return Err("selected equipment slot mismatch".into());
        }
        if self.cards.len() > 4
            || self.enchants.len() > 4
            || self.note.len() > PRESET_LIMIT
            || self.refine > 20
            || self.grade > 4
        {
            return Err("invalid equipment draft size/refine/grade".into());
        }
        let convert = |ids: &[Option<String>]| -> Result<Vec<Option<StoredId>>, String> {
            let mut result = ids
                .iter()
                .map(|s| s.as_deref().map(parse_id).transpose())
                .collect::<Result<Vec<_>, _>>()?;
            result.resize(4, None);
            Ok(result)
        };
        let cards = convert(&self.cards)?;
        let enchants = convert(&self.enchants)?;
        for i in 0..4 {
            if cards[i].is_some() && enchants[i].is_some() {
                return Err(format!(
                    "overlapping attachments at slot {slot}, position {i}"
                ));
            }
        }
        let Some(item) = self.item_id.as_deref().map(parse_id).transpose()? else {
            let detached = if cards.iter().chain(&enchants).any(Option::is_some) {
                StoredDetachedAttachment::from_sockets(slot, &cards, &enchants)?
            } else {
                Vec::new()
            };
            return Ok((None, detached));
        };
        Ok((
            Some(StoredEquipment {
                slot,
                item,
                refine: self.refine,
                grade: self.grade,
                cards,
                enchants,
            }),
            Vec::new(),
        ))
    }
}
pub(super) fn id_string(id: &StoredId) -> String {
    match id {
        StoredId::Official(id) => id.to_string(),
        StoredId::Custom(id) => id.clone(),
    }
}
pub(super) use ro_core::core::io::project_json::parse_stored_id as parse_id;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LearnedSkillDraft {
    pub id: String,
    pub level: u16,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuneDraft {
    pub item_id: String,
    pub groups: u8,
    pub refine: u8,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PetDraft {
    pub item_id: String,
    pub intimacy: u8,
}

/// Renderer projection of the separate native preset codecs: IDs are decimal
/// strings over IPC; the file format stores official numeric IDs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "lowercase")]
pub enum CategoryPresetDraft {
    Rune(Option<RuneDraft>),
    Pet(Option<PetDraft>),
    Skill(Vec<LearnedSkillDraft>),
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OpenedCategoryPreset {
    pub name: String,
    pub preset: CategoryPresetDraft,
}
impl CategoryPresetDraft {
    pub(super) fn stored(
        &self,
    ) -> Result<ro_core::core::io::category_preset::CategoryPreset, String> {
        use ro_core::core::io::category_preset::CategoryPreset;
        Ok(match self {
            Self::Rune(v) => CategoryPreset::Rune(
                v.as_ref()
                    .map(|r| -> Result<StoredRune, String> {
                        Ok(StoredRune {
                            item: parse_id(&r.item_id)?,
                            groups: r.groups,
                            refine: r.refine,
                        })
                    })
                    .transpose()?,
            ),
            Self::Pet(v) => CategoryPreset::Pet(
                v.as_ref()
                    .map(|r| -> Result<StoredPet, String> {
                        Ok(StoredPet {
                            item: parse_id(&r.item_id)?,
                            intimacy: r.intimacy,
                        })
                    })
                    .transpose()?,
            ),
            Self::Skill(v) => CategoryPreset::Skill(
                v.iter()
                    .map(|r| Ok((parse_id(&r.id)?, r.level)))
                    .collect::<Result<Vec<_>, String>>()?,
            ),
        })
    }
    pub(super) fn from_stored(value: ro_core::core::io::category_preset::CategoryPreset) -> Self {
        use ro_core::core::io::category_preset::CategoryPreset;
        match value {
            CategoryPreset::Rune(v) => Self::Rune(v.map(|r| RuneDraft {
                item_id: id_string(&r.item),
                groups: r.groups,
                refine: r.refine,
            })),
            CategoryPreset::Pet(v) => Self::Pet(v.map(|r| PetDraft {
                item_id: id_string(&r.item),
                intimacy: r.intimacy,
            })),
            CategoryPreset::Skill(v) => Self::Skill(
                v.into_iter()
                    .map(|(id, level)| LearnedSkillDraft {
                        id: id_string(&id),
                        level,
                    })
                    .collect(),
            ),
        }
    }
    pub fn suggested_filename(&self, name: Option<&str>) -> String {
        let slot = match self {
            Self::Rune(_) => 100,
            Self::Pet(_) => 101,
            Self::Skill(_) => 102,
        };
        equipment_filename(slot, name)
    }
}
/// Immutable origin captured by the native tool window. The main renderer
/// supplies its latest draft separately, never allowing the child to rewrite it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnchantApplyContext {
    pub session_id: String,
    pub slot: u16,
    pub socket: u8,
    pub host_id: Option<String>,
    pub expected_item_id: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum EnchantSelection {
    Route {
        target_id: String,
        route_id: String,
        row_id: String,
        item_id: String,
    },
    SlotOnly {
        item_id: String,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EnchantStorage {
    EquipmentEnchant,
    SlotEnchant,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnchantPatch {
    pub session_id: String,
    pub slot: u16,
    pub socket: u8,
    pub host_id: Option<String>,
    pub expected_item_id: Option<String>,
    pub item_id: String,
    pub storage: EnchantStorage,
    pub draft: Draft,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RandomEnchantResult {
    pub outcome: crate::catalog::RandomEnchantOutcome,
    pub patch: Option<EnchantPatch>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LapineApplyContext {
    pub session_id: String,
    pub slot: u16,
    pub host_id: String,
    pub expected_note: String,
    #[serde(default)]
    pub previous_lines: Vec<String>,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LapinePatch {
    pub session_id: String,
    pub slot: u16,
    pub host_id: String,
    pub expected_note: String,
    pub generated_lines: Vec<String>,
    pub draft: Draft,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LapineResult {
    pub outcome: crate::catalog::LapineOutcome,
    pub patch: Option<LapinePatch>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Draft {
    pub job_id: u32,
    #[serde(default = "default_region")]
    pub region: String,
    #[serde(default)]
    pub rune: Option<RuneDraft>,
    #[serde(default)]
    pub pet: Option<PetDraft>,
    #[serde(default)]
    pub selected_buffs: Vec<String>,
    #[serde(default)]
    pub selected_buff_levels: BTreeMap<String, u16>,
    #[serde(default)]
    pub attack_selections: Vec<ro_core::trigger_rules::AttackSelection>,
    #[serde(default)]
    pub dynamic_skills: Vec<u32>,
    #[serde(default)]
    pub formula_override: Option<String>,
    #[serde(default)]
    pub combat_settings: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub skills: Vec<LearnedSkillDraft>,
    #[serde(default)]
    pub attack_skill: Option<String>,
    #[serde(default)]
    pub attack_level: Option<u16>,
    #[serde(default)]
    pub target_id: Option<String>,
    #[serde(default)]
    pub slot_enchants: Vec<SlotEnchantView>,
    pub base_level: i64,
    pub job_level: i64,
    pub include_job_bonus: bool,
    pub stats: BTreeMap<String, i64>,
    pub mhp: Option<i64>,
    pub msp: Option<i64>,
    pub hp_percent: i64,
    pub sp_percent: i64,
    pub equipment: BTreeMap<u16, EquipmentDraft>,
    pub force: bool,
}
impl Draft {
    /// Desktop computation limits apply before resolving or projecting drafts;
    /// historical on-disk projects retain their separate persistence bounds.
    pub(crate) fn validate_calculation_bounds(&self) -> Result<(), String> {
        if self.equipment.len() > 24
            || self.skills.len() > 512
            || self.selected_buffs.len() > 256
            || self.selected_buff_levels.len() > 256
            || self.attack_selections.len() > 256
            || self.dynamic_skills.len() > 512
            || self.slot_enchants.len() > 32
            || self.stats.len() > 32
            || self
                .formula_override
                .as_ref()
                .is_some_and(|s| s.len() > PRESET_LIMIT)
        {
            return Err("character calculation input exceeds bounds".into());
        }
        Ok(())
    }
}
pub(super) fn default_region() -> String {
    "TWRO".into()
}
impl Default for Draft {
    fn default() -> Self {
        Self {
            job_id: 0,
            region: default_region(),
            rune: None,
            pet: None,
            selected_buffs: vec![],
            selected_buff_levels: BTreeMap::new(),
            attack_selections: vec![],
            dynamic_skills: vec![],
            formula_override: None,
            combat_settings: BTreeMap::new(),
            skills: vec![],
            attack_skill: None,
            attack_level: None,
            target_id: None,
            slot_enchants: vec![],
            base_level: 275,
            job_level: 60,
            include_job_bonus: true,
            stats: STATS
                .iter()
                .enumerate()
                .map(|(i, s)| (s.to_string(), if i < 6 { 1 } else { 0 }))
                .collect(),
            mhp: None,
            msp: None,
            hp_percent: 100,
            sp_percent: 100,
            equipment: BTreeMap::new(),
            force: false,
        }
    }
}
pub(super) fn known_slot(slot: u16) -> bool {
    matches!(slot,2..=8|10..=12|30..=35|41..=44|100..=102|110)
}
pub(super) fn projection(project: &NativeProject) -> Result<Draft, String> {
    let mut draft = Draft {
        job_id: project.job_id,
        ..Default::default()
    };
    draft.region = project.region.clone();
    if project.job_id == 0 && project.stats.is_empty() {
        draft.base_level = 0;
        draft.job_level = 0;
        draft.stats.values_mut().for_each(|v| *v = 0);
    }
    draft.rune = project.details.rune.as_ref().map(|r| RuneDraft {
        item_id: id_string(&r.item),
        groups: r.groups,
        refine: r.refine,
    });
    draft.pet = project.details.pet.as_ref().map(|r| PetDraft {
        item_id: id_string(&r.item),
        intimacy: r.intimacy,
    });
    draft.selected_buffs = project
        .details
        .selected_buffs
        .iter()
        .copied()
        .map(String::from)
        .collect();
    draft.selected_buff_levels = project
        .details
        .selected_buff_levels
        .iter()
        .map(|(id, &level)| (String::from(*id), level))
        .collect();
    draft.attack_selections = project.details.attack_selections.clone();
    draft.dynamic_skills = project.details.dynamic_skills.clone();
    draft.formula_override = project.details.formula_override.clone();
    draft.include_job_bonus = project
        .combat
        .get("include_job_bonus")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    draft.hp_percent = project
        .combat
        .get("hp_percent")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(100);
    draft.sp_percent = project
        .combat
        .get("sp_percent")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(100);
    draft.force = project
        .combat
        .get("editor_force_search")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    for (key, value) in &project.combat {
        if combat_editable(key) {
            draft.combat_settings.insert(key.clone(), value.clone());
        }
    }
    if let Some(n) = project.stats.get("base_level") {
        draft.base_level = *n
    }
    if let Some(n) = project.stats.get("job_level") {
        draft.job_level = *n
    }
    for (name, value) in &mut draft.stats {
        if let Some(n) = project.stats.get(&name.to_ascii_lowercase()) {
            *value = *n
        }
    }
    draft.mhp = project.stats.get("mhp").copied();
    draft.msp = project.stats.get("msp").copied();
    draft.skills = project
        .skills
        .iter()
        .map(|(id, level)| LearnedSkillDraft {
            id: id_string(id),
            level: *level,
        })
        .collect();
    draft.attack_skill = project.details.attack_skill.as_ref().map(id_string);
    draft.attack_level = project.details.attack_level;
    draft.target_id = project.target.as_ref().map(id_string);
    draft.slot_enchants = project
        .details
        .slot_enchants
        .iter()
        .map(|e| SlotEnchantView {
            slot: e.slot,
            socket: e.socket,
            item_id: id_string(&e.item),
        })
        .collect();
    for piece in &project.equipment {
        // Unrepresented future slot IDs survive in the opaque snapshot.
        if !known_slot(piece.slot) {
            continue;
        }
        draft.equipment.insert(
            piece.slot,
            EquipmentDraft::from_stored(piece, false, String::new())?,
        );
    }
    for pref in &project.details.enhancement_preferences {
        if let Some(row) = draft.equipment.get_mut(&pref.slot) {
            row.refine = pref.refine;
            row.grade = pref.grade;
        }
    }
    for meta in &project.details.empty_slot_metadata {
        if known_slot(meta.slot) {
            draft.equipment.entry(meta.slot).or_insert(EquipmentDraft {
                slot: None,
                item_id: None,
                refine: meta.refine,
                grade: meta.grade,
                cards: vec![None; 4],
                enchants: vec![None; 4],
                note: String::new(),
            });
        }
    }
    for slot in project
        .details
        .detached_attachments
        .iter()
        .map(|entry| entry.slot)
        .collect::<BTreeSet<_>>()
    {
        let sockets =
            StoredDetachedAttachment::to_sockets(slot, &project.details.detached_attachments)?;
        let row = draft.equipment.entry(slot).or_insert(EquipmentDraft {
            slot: None,
            item_id: None,
            refine: 0,
            grade: 0,
            cards: vec![None; 4],
            enchants: vec![None; 4],
            note: String::new(),
        });
        row.cards = sockets
            .cards
            .iter()
            .map(|id| id.as_ref().map(id_string))
            .collect();
        row.enchants = sockets
            .enchants
            .iter()
            .map(|id| id.as_ref().map(id_string))
            .collect();
    }
    for note in &project.details.slot_notes {
        if !known_slot(note.slot) {
            continue;
        }
        let entry = draft.equipment.entry(note.slot).or_insert(EquipmentDraft {
            slot: None,
            item_id: None,
            refine: note.refine,
            grade: note.grade,
            cards: vec![None; 4],
            enchants: vec![None; 4],
            note: String::new(),
        });
        entry.note = note.script.clone();
    }
    validate_basic(&draft)?;
    Ok(draft)
}
/// Known original persisted combat controls. Unknown native fields remain opaque.
fn combat_editable(key: &str) -> bool {
    matches!(
        key,
        "monster"
            | "monster_attack_element"
            | "skill_weights"
            | "attack_element"
            | "attack_element_auto"
            | "use_logout_hpsp"
            | "hpsp_input_widget"
            | "damage_multiplier_percent"
            | "betelgeuse_def"
            | "betelgeuse_soul"
            | "betelgeuse_reduction_percent"
            | "special"
            | "movement"
            | "size"
            | "element"
            | "race"
            | "class"
            | "mdef"
            | "mdefc"
            | "mres"
            | "def"
            | "defc"
            | "res"
            | "element_lv"
            | "monster_luk"
            | "enemy_flee"
            | "enemy_required_cri"
            | "enemy_luck"
            | "target_conditions"
    )
}
pub(super) fn validate_combat(key: &str, value: &serde_json::Value) -> Result<(), String> {
    use serde_json::Value;
    let ok =
        match key {
            "attack_element_auto" | "use_logout_hpsp" | "hpsp_input_widget" => value.is_boolean(),
            "monster" | "skill_weights" | "special" => value.is_object(),
            "target_conditions" => {
                serde_json::from_value::<Vec<ro_core::skill_rules::TargetCondition>>(value.clone())
                    .is_ok_and(|v| v.len() <= 4)
            }
            "movement" => serde_json::from_value::<
                ro_core::core::calculation::movement::MovementState,
            >(value.clone())
            .is_ok(),
            _ => matches!(value, Value::Number(_) | Value::String(_) | Value::Null),
        };
    // Old opaque evidence remains intact on unedited round-trip. New typed
    // controls never introduce localized identity keys or lossy JS integers.
    fn stable(value: &Value, depth: u8) -> bool {
        if depth > 24 {
            return false;
        }
        match value {
            Value::Object(entries) => entries.iter().all(|(key, v)| {
                !key.is_empty()
                    && key
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                    && stable(v, depth + 1)
            }),
            Value::Array(items) => items.iter().all(|v| stable(v, depth + 1)),
            Value::Number(n) => n.as_i64().map_or_else(
                || n.as_u64().is_none_or(|n| n <= JS_SAFE_MAX as u64),
                |n| (-JS_SAFE_MAX..=JS_SAFE_MAX).contains(&n),
            ),
            _ => true,
        }
    }
    if !combat_editable(key)
        || !stable(value, 0)
        || !ok
        || serde_json::to_vec(value).map_err(|e| e.to_string())?.len() > 65536
    {
        return Err(format!("invalid editable combat control: {key}"));
    }
    Ok(())
}
pub(super) fn validate_basic(draft: &Draft) -> Result<(), String> {
    // The JS draft only has safe integer fields. Reject out-of-range values
    // instead of truncating a native u64/i64 domain value during transport.
    if !(0..=999).contains(&draft.base_level)
        || !(0..=999).contains(&draft.job_level)
        || (draft.job_id != 0 && (draft.base_level == 0 || draft.job_level == 0))
    {
        return Err("draft level outside supported display range".into());
    }
    if draft.stats.len() != STATS.len()
        || STATS.iter().any(|s| !draft.stats.contains_key(*s))
        || draft.stats.values().any(|v| !(0..=999).contains(v))
    {
        return Err("invalid draft basic stats".into());
    }
    if [draft.mhp, draft.msp]
        .into_iter()
        .flatten()
        .any(|v| !(0..=JS_SAFE_MAX).contains(&v))
    {
        return Err("MHP/MSP outside safe desktop integer range".into());
    }
    if !(0..=100).contains(&draft.hp_percent) || !(0..=100).contains(&draft.sp_percent) {
        return Err("invalid HP/SP percentage".into());
    }
    if draft.equipment.len() > 24 {
        return Err("too many displayed equipment positions".into());
    }
    let mut independent_positions = BTreeSet::new();
    for entry in &draft.slot_enchants {
        if !matches!(entry.slot,30..=35|41..=44)
            || entry.socket >= 4
            || !independent_positions.insert((entry.slot, entry.socket))
        {
            return Err("invalid or duplicate independent slot enchant position".into());
        }
        parse_id(&entry.item_id)?;
        if draft.equipment.get(&entry.slot).is_some_and(|p| {
            p.cards
                .get(entry.socket as usize)
                .is_some_and(Option::is_some)
                || p.enchants
                    .get(entry.socket as usize)
                    .is_some_and(Option::is_some)
        }) {
            return Err("independent slot enchant overlaps equipment attachment".into());
        }
    }
    for (&slot, piece) in &draft.equipment {
        if !known_slot(slot) {
            return Err(format!("unsupported desktop equipment slot {slot}"));
        }
        piece.stored_parts(slot)?;
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSession {
    pub id: String,
    pub name: String,
    /// Native-selected basename for the tab; independent of the editable title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
    pub can_save: bool,
    /// True only when a PNG write replaced/recreated the active source itself.
    /// Exporting to a different file must not change its active save destination.
    pub replaced_source: bool,
    pub save_block_reason: Option<String>,
    pub draft: Draft,
    /// Read-only data not yet projected into the editable renderer rows.
    pub preserved_slot_enchants: Vec<SlotEnchantView>,
    pub dormant_attachments: Vec<DormantAttachmentView>,
    pub confirmed_legacy_attachments: Vec<ConfirmedAttachmentView>,
    pub unverified_equipment: Vec<UnverifiedEquipmentView>,
    pub migration_corrections: Vec<MigrationCorrection>,
    pub requires_review: bool,
    pub rrf_review_pending: bool,
    pub rrf_warnings: Vec<String>,
    pub player_configured: bool,
    pub effective_enhancements: Vec<EffectiveEnhancementView>,
    pub occupied_slots: Vec<SharedOccupancyView>,
    pub preserved_empty_slot_metadata: Vec<ro_core::core::io::project_json::StoredEmptySlot>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayImport {
    pub session: ProjectSession,
    pub warnings: Vec<String>,
    pub unobserved_traits: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedOccupancyView {
    pub host_slot: u16,
    pub slot: u16,
    pub host_id: String,
    pub source_name: String,
    pub requested_refine: u8,
    pub requested_grade: u8,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectiveEnhancementView {
    pub slot: u16,
    pub item_id: String,
    pub requested_refine: u8,
    pub requested_grade: u8,
    pub effective_refine: u8,
    pub effective_grade: u8,
    pub occupies_offhand: bool,
    pub occupied_slots: Vec<u16>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SlotEnchantView {
    pub slot: u16,
    pub socket: u8,
    pub item_id: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmedAttachmentView {
    pub slot: u16,
    pub socket: u8,
    pub host_id: String,
    pub item_id: String,
    pub ledger_id: String,
    pub program_status: String,
    pub source: String,
    pub requires_review: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DormantAttachmentView {
    pub slot: u16,
    pub socket: u8,
    pub item_id: Option<String>,
    pub candidates: Vec<String>,
    pub source_name: String,
    pub intended_host: Option<String>,
    pub reason: String,
    pub requires_review: bool,
}
impl From<&StoredDormantAttachment> for DormantAttachmentView {
    fn from(x: &StoredDormantAttachment) -> Self {
        Self {
            slot: x.slot,
            socket: x.socket,
            item_id: x.item.as_ref().map(id_string),
            candidates: x.candidates.iter().map(id_string).collect(),
            source_name: x.source_name.clone(),
            intended_host: x.intended_host.as_ref().map(id_string),
            reason: x.reason.clone(),
            requires_review: x.requires_review,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnverifiedEquipmentView {
    pub slot: u16,
    pub item_id: Option<String>,
    pub candidates: Vec<String>,
    pub source_name: String,
    pub refine: u8,
    pub grade: u8,
    pub note: String,
    pub reason: String,
}
impl From<&StoredUnverifiedEquipment> for UnverifiedEquipmentView {
    fn from(x: &StoredUnverifiedEquipment) -> Self {
        Self {
            slot: x.slot,
            item_id: x.item.as_ref().map(id_string),
            candidates: x.candidates.iter().map(id_string).collect(),
            source_name: x.source_name.clone(),
            refine: x.refine,
            grade: x.grade,
            note: x.note.clone(),
            reason: x.reason.clone(),
        }
    }
}
