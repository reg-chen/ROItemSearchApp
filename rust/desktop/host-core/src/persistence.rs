//! Bounded project/equipment file persistence for a trusted native shell.
//!
//! Paths come exclusively from the shell's platform file dialogs, never from
//! frontend command arguments. This module owns opaque immutable snapshots so
//! project fields not represented in the desktop draft are not discarded.
use ro_core::core::io::{
    adapters::{
        compatibility::{prepare_with_confirmations, PreparedLegacy},
        enchant_routes::EnchantRoutes,
        legacy_attachment_evidence::LegacyAttachmentEvidence,
        migrate::migrate_representable,
        names::{NameIndex, NameResult},
        plan::{inspect_names_with_choices, job_names, skill_names, Catalogs, Scope},
    },
    equipment_json::{read_equipment, write_equipment, EquipmentPreset},
    project_json::{
        Metadata, MigrationCorrection, NativeProject, StoredDormantAttachment, StoredEquipment,
        StoredId, StoredPet, StoredRune, StoredUnverifiedEquipment,
    },
    read_project, ReadProject,
};
use ro_core::{
    core::io::runtime_catalog::RuntimeCatalog,
    legality::{Attachment, Player, Violation},
    Equipment, Id, ItemId,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use std::{num::NonZeroU64, sync::Arc};
mod workspace_session;
pub use workspace_session::{WorkspaceDraft, WorkspaceRequest, WorkspaceRestored};
const CATALOG_FILE_LIMIT: u64 = 64 * 1024 * 1024;
const CATALOG_TOTAL_LIMIT: usize = 128 * 1024 * 1024;
/// A user-visible project title is only a filename suggestion, not a path.
pub fn project_save_filename(name: Option<&str>) -> String {
    let Some(name) = name.map(str::trim).filter(|name| !name.is_empty()) else {
        return "character.json".into();
    };
    let mut safe: String = name
        .chars()
        .take(180)
        .map(|ch| {
            if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
            {
                '_'
            } else {
                ch
            }
        })
        .collect();
    safe = safe.trim().trim_matches('.').trim().to_owned();
    if safe.is_empty() {
        return "character.json".into();
    }
    let stem = safe.split('.').next().unwrap_or("").to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    ) {
        safe.insert(0, '_');
    }
    if !safe.to_ascii_lowercase().ends_with(".json") {
        safe.push_str(".json");
    }
    safe
}

const PROJECT_LIMIT: usize = 32 * 1024 * 1024;
const PRESET_LIMIT: usize = 256 * 1024;
const MAX_SESSIONS: usize = 128;
const JS_SAFE_MAX: i64 = 9_007_199_254_740_991;
const STATS: [&str; 12] = [
    "STR", "AGI", "VIT", "INT", "DEX", "LUK", "POW", "STA", "WIS", "SPL", "CON", "CRT",
];
const PENDING: &str =
    "Core equipment placement policy is not available; this operation remains unsupported";
pub type Eligibility<'a> = Option<&'a dyn Fn(&Scope, u64) -> bool>;

/// Filename suggestion only. Native dialog remains solely responsible for path.
pub fn equipment_filename(slot: u16, suggestion: Option<&str>) -> String {
    let fallback = || format!("equipment-slot-{slot}.json");
    let Some(name) = suggestion else {
        return fallback();
    };
    if name.chars().count() > 120 || name.contains(['/', '\\']) {
        return fallback();
    }
    let name = name.trim().trim_end_matches(['.', ' ']);
    let stem = if name.to_ascii_lowercase().ends_with(".json") {
        &name[..name.len() - 5]
    } else {
        name
    };
    let stem: String = stem
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let stem = stem.trim().trim_matches('.');
    let first = stem.split('.').next().unwrap_or("").to_ascii_uppercase();
    if stem.is_empty()
        || matches!(
            first.as_str(),
            "CON"
                | "PRN"
                | "AUX"
                | "NUL"
                | "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        )
    {
        return fallback();
    }
    format!("{stem}.json")
}

pub struct PersistenceCatalogs {
    pub items: NameIndex,
    pub jobs: NameIndex,
    pub skills: NameIndex,
    pub enchant_routes: EnchantRoutes,
}
impl PersistenceCatalogs {
    pub fn load(data: &Path, legacy_job_names: &Path) -> Result<Self, String> {
        let jobs = crate::files::read_regular_bounded(legacy_job_names, CATALOG_FILE_LIMIT)?;
        Self::with_jobs(data, &jobs)
    }
    pub fn load_embedded_jobs(data: &Path) -> Result<Self, String> {
        Self::with_jobs(
            data,
            include_bytes!("../../../data/json/legacy_job_names.json"),
        )
    }
    pub(crate) fn with_jobs(data: &Path, jobs: &[u8]) -> Result<Self, String> {
        if !data.is_absolute()
            || !fs::symlink_metadata(data)
                .map_err(|e| e.to_string())?
                .is_dir()
        {
            return Err("select a regular absolute catalog directory".into());
        }
        let root = fs::canonicalize(data).map_err(|e| e.to_string())?;
        let mut total = jobs.len();
        let mut read = |name: &str| -> Result<Vec<u8>, String> {
            let bytes = crate::files::read_regular_bounded(&root.join(name), CATALOG_FILE_LIMIT)?;
            total = total
                .checked_add(bytes.len())
                .ok_or("catalog size overflow")?;
            if total > CATALOG_TOTAL_LIMIT {
                return Err("legacy catalog exceeds total size limit".into());
            }
            Ok(bytes)
        };
        let item = read("iteminfo_new.lua")?;
        let user = read("USER_iteminfo_new.lua")?;
        let skills = read("skillneme.csv")?;
        let db = read("ItemDBNameTbl.lua")?;
        let enchant = read("EnchantList.lua")?;
        fn utf8(bytes: &[u8]) -> Result<&str, String> {
            std::str::from_utf8(bytes).map_err(|e| e.to_string())
        }
        Ok(Self {
            items: NameIndex::from_iteminfo(utf8(&item)?, utf8(&user)?)?,
            jobs: job_names(jobs)?,
            skills: skill_names(&skills)?,
            enchant_routes: EnchantRoutes::read(utf8(&db)?, utf8(&enchant)?)?,
        })
    }

    fn refs(&self) -> Catalogs<'_> {
        Catalogs {
            items: &self.items,
            jobs: &self.jobs,
            skills: &self.skills,
            enchant_routes: Some(&self.enchant_routes),
        }
    }
}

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
    fn from_stored(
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
            if cards.iter().chain(&enchants).any(Option::is_some) {
                return Err(format!("slot {slot}: details without an equipment ID"));
            }
            return Ok(None);
        };
        Ok(Some(StoredEquipment {
            slot,
            item,
            refine: self.refine,
            grade: self.grade,
            cards,
            enchants,
        }))
    }
}
fn id_string(id: &StoredId) -> String {
    match id {
        StoredId::Official(id) => id.to_string(),
        StoredId::Custom(id) => id.clone(),
    }
}
fn parse_id(s: &str) -> Result<StoredId, String> {
    if let Some(uuid) = s.strip_prefix("custom:") {
        if uuid.len() == 32
            && uuid
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Ok(StoredId::Custom(s.to_owned()));
        }
    } else if let Ok(id) = s.parse::<u64>() {
        if id > 0 && id.to_string() == s {
            return Ok(StoredId::Official(id));
        }
    }
    Err("invalid stable item ID".into())
}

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
    fn stored(&self) -> Result<ro_core::core::io::category_preset::CategoryPreset, String> {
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
    fn from_stored(value: ro_core::core::io::category_preset::CategoryPreset) -> Self {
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
fn default_region() -> String {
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
fn known_slot(slot: u16) -> bool {
    matches!(slot,2..=8|10..=12|30..=35|41..=44|100..=102|110)
}
fn projection(project: &NativeProject) -> Result<Draft, String> {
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
    )
}
fn validate_combat(key: &str, value: &serde_json::Value) -> Result<(), String> {
    use serde_json::Value;
    let ok = match key {
        "attack_element_auto" | "use_logout_hpsp" | "hpsp_input_widget" => value.is_boolean(),
        "monster" | "skill_weights" | "special" => value.is_object(),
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
fn rrf_warnings(project: &NativeProject) -> Vec<String> {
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
fn rrf_review_pending(project: &NativeProject) -> bool {
    project.combat.get("rrf_import_evidence").is_some_and(|e| {
        e.get("reviewed").and_then(serde_json::Value::as_bool) != Some(true)
            && !e
                .get("warnings")
                .and_then(serde_json::Value::as_array)
                .is_some_and(Vec::is_empty)
    })
}
fn validate_basic(draft: &Draft) -> Result<(), String> {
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
        piece.stored(slot)?;
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSession {
    pub id: String,
    pub name: String,
    pub can_save: bool,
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
#[derive(Clone)]
struct Snapshot {
    source: Option<SourceFile>,
    name: String,
    original: NativeProject,
    draft: Draft,
}
#[derive(Clone)]
struct SourceFile {
    // Canonical native-selected source, never supplied by renderer.
    path: PathBuf,
    // Only regular JSON, validated on read, can be replaced in place.
    writable: bool,
    protect_save_as_destination: bool,
    save_block_reason: Option<String>,
    // Exact bounded source bytes protect against overwriting a stale file.
    // PNG is never writable, so it needs only the source path.
    bytes: Option<Arc<[u8]>>,
}
/// Protect source values which the legacy adapter otherwise treats as defaults.
/// The frozen writer uses strings for names, notes, buffs and grades, while
/// rune aliases can also be numeric. Unsupported non-default special-slot
/// controls must not disappear during an in-place format conversion.
fn validate_legacy_source(
    input: &ro_core::core::io::legacy_json::LegacyInput,
) -> Result<(), String> {
    use serde_json::Value;
    let fields = &input.fields;
    for (key, value) in fields {
        let text_field = key == "buff"
            || key.ends_with("_note")
            || (key.ends_with("_階級") && key != "符文石碑_階級");
        if text_field && !value.is_null() && !value.is_string() {
            return Err(format!(
                "legacy field {key}: expected text; migration would discard source data"
            ));
        }
    }
    let number = |key: &str| -> Result<i64, String> {
        match fields.get(key) {
            None | Some(Value::Null) => Ok(0),
            Some(Value::String(s)) if s.trim().is_empty() => Ok(0),
            Some(Value::String(s)) => s
                .trim()
                .parse()
                .map_err(|_| format!("invalid legacy field {key}")),
            Some(value) => value
                .as_i64()
                .ok_or_else(|| format!("invalid legacy field {key}")),
        }
    };
    let has_item = |key: &str| {
        fields
            .get(key)
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty())
    };
    let no_grade = |key: &str, defaults: &[&str]| {
        fields
            .get(key)
            .is_none_or(|v| v.is_null() || v.as_str().is_some_and(|s| defaults.contains(&s.trim())))
    };
    if number("寵物蛋")? != 0
        || number("技能")? != 0
        || !no_grade("技能_階級", &["", "N"])
        || (!has_item("寵物蛋_equip") && !no_grade("寵物蛋_階級", &["", "非常陌生"]))
    {
        return Err(
            "legacy special-slot controls cannot be represented without losing source data".into(),
        );
    }
    let old_refine = number("符文石碑")?;
    let explicit_refine = number("石碑精煉")?;
    let groups = number("符文石碑_階級")?;
    let explicit_groups = number("石碑開啟格數")?;
    if (!has_item("符文石碑_equip")
        && [old_refine, explicit_refine, groups, explicit_groups]
            .into_iter()
            .any(|v| v != 0))
        || (old_refine != 0
            && fields
                .get("石碑精煉")
                .is_some_and(|v| !v.is_null() && v.as_str().is_none_or(|s| !s.trim().is_empty()))
            && old_refine != explicit_refine)
    {
        return Err("legacy rune controls cannot be represented without losing source data".into());
    }
    Ok(())
}

fn stored_item(id: &StoredId) -> Result<ItemId, String> {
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

fn placement_candidate(runtime: &RuntimeCatalog, player: Player, scope: &Scope, id: u64) -> bool {
    let Some(id) = NonZeroU64::new(id) else {
        return false;
    };
    let item = ItemId(Id::Official(id));
    let p = &runtime.placements.catalog;
    match scope {
        Scope::Equipment { slot: 101 } => {
            runtime
                .placements
                .audit
                .unresolved
                .get(&ro_core::official_placement::UnresolvedReason::SpecialPet)
                .is_some_and(|ids| ids.contains(&id.get()))
                && runtime.programs.item_metadata(id.get()).is_ok()
        }
        Scope::Equipment { slot: 100 } => {
            runtime.runes.limits().contains_key(&id)
                && runtime.programs.item_metadata(id.get()).is_ok()
        }
        Scope::Equipment { slot } => p.equipment_candidate(player, *slot, &item).is_ok(),
        Scope::SlotAttachment { slot, socket } => p
            .validate_slot_enchant(&runtime.programs, player, *slot, *socket, &item)
            .is_ok(),
        Scope::Attachment {
            slot,
            socket,
            host: Some(host),
        } => {
            let Some(host) = NonZeroU64::new(*host).map(|h| ItemId(Id::Official(h))) else {
                return false;
            };
            let Some(count) = p.card_sockets(&host) else {
                return false;
            };
            p.attachment_candidate(
                player,
                *slot,
                &host,
                *socket,
                if *socket < count {
                    Attachment::Card
                } else {
                    Attachment::Enchant
                },
                &item,
            )
            .is_ok()
        }
        _ => false,
    }
}
fn prepare_legacy(
    input: &ro_core::core::io::legacy_json::LegacyInput,
    catalog: &PersistenceCatalogs,
    runtime: &RuntimeCatalog,
    player: Player,
) -> Result<PreparedLegacy, String> {
    let job_skills: BTreeSet<u64> = runtime
        .trees
        .for_job(player.job_id, &runtime.skills)
        .map(|tree| {
            tree.nodes
                .into_iter()
                .filter_map(|n| n.id?.parse().ok())
                .collect()
        })
        .unwrap_or_default();
    let actual = |scope: &Scope, id| match scope {
        Scope::Job => catalog.jobs.display_name(id).is_some(),
        Scope::AttackSkill => catalog.skills.display_name(id).is_some(),
        _ => placement_candidate(runtime, player, scope, id),
    };
    let profile = LegacyAttachmentEvidence::embedded()?;
    let mut prepared = prepare_with_confirmations(
        input,
        catalog.refs(),
        actual,
        &job_skills,
        Some(&profile),
        |first, second, id| {
            NonZeroU64::new(id).is_some_and(|id| {
                runtime.placements.catalog.shared_costume_occupancy(
                    player,
                    first,
                    second,
                    &ItemId(Id::Official(id)),
                )
            })
        },
    )?;
    for entry in &mut prepared.confirmed {
        let StoredId::Official(id) = entry.item else {
            continue;
        };
        if runtime.programs.item_metadata(id).is_err() {
            entry.program_status = "missing".into();
        }
    }
    Ok(prepared)
}
fn player_from_project(project: &NativeProject) -> Result<Player, String> {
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
fn normalize_requested(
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
fn validate_project_gear(runtime: &RuntimeCatalog, project: &NativeProject) -> Result<(), String> {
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
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationBlocker {
    pub field: String,
    pub category: String,
    pub candidates: Vec<String>,
    pub detail: String,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyDiagnostic {
    pub id: String,
    pub source_version: u8,
    pub read_only: bool,
    pub resolved_fields: usize,
    pub blockers: Vec<MigrationBlocker>,
    pub migration_corrections: Vec<MigrationCorrection>,
}
fn blocker(
    field: impl Into<String>,
    category: &str,
    candidates: Vec<String>,
    detail: impl Into<String>,
) -> MigrationBlocker {
    MigrationBlocker {
        field: field.into(),
        category: category.into(),
        candidates,
        detail: detail.into(),
    }
}
fn classify_violation(v: &Violation) -> &'static str {
    match v {
        Violation::UnknownJob(_)
        | Violation::UnknownEquipment
        | Violation::UnknownCard
        | Violation::UnverifiedEnchant
        | Violation::MissingProgram(_) => "source_gap",
        _ => "known_restriction",
    }
}
fn candidate_violation(
    runtime: &RuntimeCatalog,
    player: Player,
    scope: &Scope,
    id: u64,
) -> Option<Violation> {
    let item = ItemId(Id::Official(NonZeroU64::new(id)?));
    let p = &runtime.placements.catalog;
    match scope {
        Scope::Equipment { slot: 100 | 101 } => None,
        Scope::Equipment { slot } => p.equipment_candidate(player, *slot, &item).err(),
        Scope::SlotAttachment { slot, socket } => p
            .validate_slot_enchant(&runtime.programs, player, *slot, *socket, &item)
            .err()
            .map(|e| e.violation),
        Scope::Attachment {
            slot,
            socket,
            host: Some(host),
        } => {
            let host = ItemId(Id::Official(NonZeroU64::new(*host)?));
            let count = p.card_sockets(&host)?;
            p.attachment_candidate(
                player,
                *slot,
                &host,
                *socket,
                if *socket < count {
                    Attachment::Card
                } else {
                    Attachment::Enchant
                },
                &item,
            )
            .err()
        }
        _ => None,
    }
}
pub struct Persistence {
    catalogs: Option<PersistenceCatalogs>,
    runtime: Option<Arc<RuntimeCatalog>>,
    sessions: BTreeMap<String, Snapshot>,
    verified_monsters: BTreeMap<u32, ro_core::monster::Monster>,
    diagnostics: BTreeMap<String, ro_core::core::io::legacy_json::LegacyInput>,
    next_id: u64,
}
impl Persistence {
    pub fn new(catalogs: Option<PersistenceCatalogs>) -> Self {
        Self {
            catalogs,
            runtime: None,
            sessions: BTreeMap::new(),
            verified_monsters: BTreeMap::new(),
            diagnostics: BTreeMap::new(),
            next_id: 1,
        }
    }
    pub fn replace_runtime(&mut self, runtime: Option<Arc<RuntimeCatalog>>) {
        if let (Some(catalog), Some(runtime)) = (self.catalogs.as_mut(), runtime.as_ref()) {
            for (id, name) in runtime.runes.display_names() {
                // The runtime source parser already guarantees positive ID and nonempty name.
                if !name.trim().is_empty() {
                    let _ = catalog.items.add_alias(id.get(), name);
                }
            }
        }
        self.runtime = runtime;
    }
    /// Only native source readers can call this; never expose an IPC command that
    /// inserts renderer-supplied monster records.
    pub fn register_verified_monster(
        &mut self,
        monster: ro_core::monster::Monster,
    ) -> Result<(), String> {
        let id = u32::try_from(monster.monster_id)
            .ok()
            .filter(|v| *v > 0)
            .ok_or("Invalid native monster identity")?;
        if self.verified_monsters.len() >= 1024 && !self.verified_monsters.contains_key(&id) {
            return Err("Native monster registry exhausted".into());
        }
        self.verified_monsters.insert(id, monster);
        Ok(())
    }
    pub fn runtime(&self) -> Option<&RuntimeCatalog> {
        self.runtime.as_deref()
    }
    /// Immutable, already imported native project for trusted host-side
    /// calculation. This is not an IPC command or a renderer-editable DTO.
    pub fn calculation_snapshot(&self, id: &str) -> Result<&NativeProject, String> {
        self.sessions
            .get(id)
            .map(|s| &s.original)
            .ok_or_else(|| "unknown project session".into())
    }
    fn reserve_session(&self) -> Result<(), String> {
        if self.sessions.len() + self.diagnostics.len() >= MAX_SESSIONS || self.next_id == u64::MAX
        {
            Err("too many retained project sessions; close unused projects first".into())
        } else {
            Ok(())
        }
    }
    fn insert(&mut self, snapshot: Snapshot) -> ProjectSession {
        let id = self.next_id.to_string();
        self.next_id += 1;
        let response = ProjectSession {
            id: id.clone(),
            name: snapshot.name.clone(),
            can_save: snapshot
                .source
                .as_ref()
                .is_some_and(|source| source.writable),
            save_block_reason: snapshot
                .source
                .as_ref()
                .and_then(|source| source.save_block_reason.clone()),
            draft: snapshot.draft.clone(),
            preserved_slot_enchants: snapshot
                .original
                .details
                .slot_enchants
                .iter()
                .map(|e| SlotEnchantView {
                    slot: e.slot,
                    socket: e.socket,
                    item_id: id_string(&e.item),
                })
                .collect(),
            confirmed_legacy_attachments: snapshot
                .original
                .details
                .confirmed_legacy_attachments
                .iter()
                .map(|e| ConfirmedAttachmentView {
                    slot: e.slot,
                    socket: e.socket,
                    host_id: id_string(&e.host),
                    item_id: id_string(&e.item),
                    ledger_id: e.ledger_id.clone(),
                    program_status: e.program_status.clone(),
                    source: e.source.clone(),
                    requires_review: true,
                })
                .collect(),
            dormant_attachments: snapshot
                .original
                .details
                .dormant_attachments
                .iter()
                .map(Into::into)
                .collect(),
            unverified_equipment: snapshot
                .original
                .details
                .unverified_equipment
                .iter()
                .map(Into::into)
                .collect(),
            migration_corrections: snapshot.original.details.migration_corrections.clone(),
            occupied_slots: self
                .runtime
                .as_deref()
                .zip(player_from_project(&snapshot.original).ok())
                .map(|(runtime, player)| {
                    let mut occupied = vec![];
                    for piece in &snapshot.original.equipment {
                        let Ok(actual) = equipment_core(piece) else {
                            continue;
                        };
                        for slot in (10..=12).chain(41..=43) {
                            if !runtime.placements.catalog.shared_head_occupancy(
                                player,
                                piece.slot,
                                slot,
                                &actual.item,
                            ) {
                                continue;
                            }
                            let source =
                                snapshot.original.details.shared_occupancy.iter().find(|e| {
                                    e.anchor_slot == piece.slot
                                        && e.occupied_slot == slot
                                        && e.item == piece.item
                                });
                            let name = source
                                .map(|e| e.source_name.clone())
                                .or_else(|| match piece.item {
                                    StoredId::Official(id) => {
                                        runtime.items.get(id).map(|i| i.display_name())
                                    }
                                    _ => None,
                                })
                                .unwrap_or_default();
                            let pref = snapshot
                                .original
                                .details
                                .enhancement_preferences
                                .iter()
                                .find(|e| e.slot == piece.slot);
                            occupied.push(SharedOccupancyView {
                                host_slot: piece.slot,
                                slot,
                                host_id: id_string(&piece.item),
                                source_name: name,
                                requested_refine: pref.map_or(piece.refine, |p| p.refine),
                                requested_grade: pref.map_or(piece.grade, |p| p.grade),
                            });
                        }
                    }
                    occupied
                })
                .unwrap_or_default(),
            effective_enhancements: self
                .runtime
                .as_deref()
                .zip(player_from_project(&snapshot.original).ok())
                .map(|(runtime, player)| {
                    snapshot
                        .original
                        .equipment
                        .iter()
                        .filter_map(|piece| {
                            let actual = equipment_core(piece).ok()?;
                            runtime
                                .placements
                                .catalog
                                .validate_piece(&runtime.programs, player, &actual)
                                .ok()?;
                            let (requested_refine, requested_grade) = snapshot
                                .original
                                .details
                                .enhancement_preferences
                                .iter()
                                .find(|p| p.slot == piece.slot)
                                .map(|p| (p.refine, p.grade))
                                .unwrap_or((piece.refine, piece.grade));
                            Some(EffectiveEnhancementView {
                                slot: piece.slot,
                                item_id: id_string(&piece.item),
                                requested_refine,
                                requested_grade,
                                effective_refine: piece.refine,
                                effective_grade: piece.grade,
                                occupied_slots: (10..=12)
                                    .chain(41..=43)
                                    .filter(|slot| {
                                        runtime.placements.catalog.shared_head_occupancy(
                                            player,
                                            piece.slot,
                                            *slot,
                                            &actual.item,
                                        )
                                    })
                                    .collect(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default(),
            player_configured: player_from_project(&snapshot.original).is_ok()
                && snapshot.original.job_id != 0,
            rrf_review_pending: rrf_review_pending(&snapshot.original),
            rrf_warnings: rrf_warnings(&snapshot.original),
            requires_review: rrf_review_pending(&snapshot.original)
                || !snapshot
                    .original
                    .details
                    .confirmed_legacy_attachments
                    .is_empty()
                || !snapshot.original.details.unverified_equipment.is_empty()
                || snapshot
                    .original
                    .details
                    .dormant_attachments
                    .iter()
                    .any(|e| e.requires_review),
            preserved_empty_slot_metadata: snapshot.original.details.empty_slot_metadata.clone(),
        };
        self.sessions.insert(id, snapshot);
        response
    }
    pub fn has_catalogs(&self) -> bool {
        self.catalogs.is_some()
    }
    pub fn replace_catalogs(&mut self, catalogs: Option<PersistenceCatalogs>) {
        self.catalogs = catalogs;
    }
    pub fn release(&mut self, id: &str) {
        self.sessions.remove(id);
        self.diagnostics.remove(id);
    }
    pub fn duplicate(&mut self, id: &str) -> Result<ProjectSession, String> {
        self.reserve_session()?;
        let mut copy = self
            .sessions
            .get(id)
            .cloned()
            .ok_or("unknown project session")?;
        if let Some(source) = &mut copy.source {
            source.writable = false;
            source.bytes = None;
            source.save_block_reason = None;
        }
        Ok(self.insert(copy))
    }
    /// Read-only diagnostic for a blocked legacy file. Retains the original
    /// parsed legacy fields in a separate opaque session; never creates an
    /// editable/valid project or overwrites the source. Release closes it.
    pub fn diagnose_legacy(&mut self, path: &Path) -> Result<LegacyDiagnostic, String> {
        self.reserve_session()?;
        let bytes = read_selected(path, &["json", "png"], PROJECT_LIMIT)?;
        let ReadProject::Legacy(input) = read_project(&bytes)? else {
            return Err("not a legacy project".into());
        };
        let mut blockers = Vec::new();
        let mut corrections = Vec::new();
        let mut resolved_fields = 0;
        if let (Some(catalog), Some(runtime)) = (self.catalogs.as_ref(), self.runtime.as_deref()) {
            let player = input
                .fields
                .get("JOB")
                .and_then(serde_json::Value::as_str)
                .and_then(|name| {
                    if let NameResult::Unique(id) = catalog.jobs.resolve(name, |_| true) {
                        let level = input.fields.get("BaseLv")?;
                        Some(Player {
                            job_id: id.try_into().ok()?,
                            base_level: level
                                .as_u64()
                                .or_else(|| level.as_str()?.parse().ok())?
                                .try_into()
                                .ok()?,
                        })
                    } else {
                        None
                    }
                });
            let eligible = |scope: &Scope, id| match scope {
                Scope::Job => catalog.jobs.display_name(id).is_some(),
                Scope::AttackSkill => catalog.skills.display_name(id).is_some(),
                _ => player.is_some_and(|p| placement_candidate(runtime, p, scope, id)),
            };
            let prepared = player.and_then(|p| prepare_legacy(&input, catalog, runtime, p).ok());
            let analyzed = prepared.as_ref().map_or(&input, |p| &p.input);
            let mut choices = prepared
                .as_ref()
                .map_or_else(BTreeMap::new, |p| p.choices.clone());
            if let Some(p) = &prepared {
                corrections = p.corrections.clone();
            }
            if analyzed
                .fields
                .get("skill_name")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|s| !s.trim().is_empty())
            {
                if let Some(id) = input
                    .combat
                    .get("skill_id")
                    .and_then(serde_json::Value::as_u64)
                    .filter(|id| *id > 0)
                {
                    choices.insert("skill_name".into(), id);
                }
            }
            match inspect_names_with_choices(analyzed, catalog.refs(), eligible, &choices) {
                Ok(decisions) => {
                    for d in decisions {
                        if matches!(d.result, NameResult::Unique(_)) {
                            resolved_fields += 1;
                            continue;
                        }
                        let ids = match &d.original_candidates {
                            NameResult::Unique(id) => vec![*id],
                            NameResult::Ambiguous(ids) => ids.clone(),
                            _ => vec![],
                        };
                        let candidates = ids.iter().map(ToString::to_string).collect::<Vec<_>>();
                        let category = if matches!(d.result, NameResult::Ambiguous(_)) {
                            "ambiguous_identity"
                        } else if matches!(d.original_candidates, NameResult::Missing) {
                            "missing_identity"
                        } else if matches!(d.original_candidates, NameResult::ExplicitIdMismatch(_))
                        {
                            "explicit_id_mismatch"
                        } else if matches!(d.scope, Scope::Attachment { host: None, .. }) {
                            "dependent_host_unresolved"
                        } else {
                            "source_gap"
                        };
                        if let Some(player) = player {
                            let violations = ids
                                .iter()
                                .filter_map(|id| {
                                    candidate_violation(runtime, player, &d.scope, *id)
                                })
                                .collect::<Vec<_>>();
                            if !violations.is_empty() {
                                for v in violations {
                                    blockers.push(blocker(
                                        d.path.clone(),
                                        classify_violation(&v),
                                        candidates.clone(),
                                        format!("{v:?}"),
                                    ));
                                }
                                continue;
                            }
                        }
                        blockers.push(blocker(
                            d.path,
                            category,
                            candidates,
                            format!("{:?}", d.result),
                        ));
                    }
                }
                Err(_) => blockers.push(blocker(
                    "identity_resolution",
                    "mapping_blocker",
                    vec![],
                    "explicit selection or source field is not representable",
                )),
            }
            match migrate_representable(analyzed, catalog.refs(), eligible, &choices) {
                Err(errors) => {
                    for error in errors {
                        let field = error.split(':').next().unwrap_or("mapping");
                        if blockers.iter().any(|b| b.field == field) {
                            continue;
                        }
                        let detail = if error.contains("without resolved host") {
                            "dependent_host_unresolved"
                        } else if error.contains("not defined")
                            || error.contains("requires explicit migration")
                        {
                            "unsupported_mapping"
                        } else {
                            "mapping_blocker"
                        };
                        blockers.push(blocker(
                            field,
                            detail,
                            vec![],
                            "legacy field requires review",
                        ));
                    }
                }
                Ok(mut project) => {
                    if let Err(error) = runtime.restore_legacy_selections(&mut project, true) {
                        blockers.push(blocker("combat", "unsupported_mapping", vec![], error));
                    }
                    if let Err(error) = normalize_requested(runtime, &mut project) {
                        blockers.push(blocker(
                            "enhancement_projection",
                            "source_gap",
                            vec![],
                            error,
                        ));
                    }
                    if let Ok(player) = player_from_project(&project) {
                        if let Ok(gear) = project
                            .equipment
                            .iter()
                            .map(equipment_core)
                            .collect::<Result<Vec<_>, _>>()
                        {
                            let mut violations = gear
                                .iter()
                                .filter_map(|piece| {
                                    runtime
                                        .placements
                                        .catalog
                                        .validate_piece(&runtime.programs, player, piece)
                                        .err()
                                })
                                .collect::<Vec<_>>();
                            if violations.is_empty() {
                                if let Err(e) = runtime.placements.catalog.validate_loadout(
                                    &runtime.programs,
                                    player,
                                    &gear,
                                ) {
                                    violations.push(e);
                                }
                            }
                            for e in violations {
                                let candidates = e
                                    .item
                                    .map(|item| match item.0 {
                                        Id::Official(id) => id.to_string(),
                                        Id::Custom(id) => format!("custom:{id:032x}"),
                                    })
                                    .into_iter()
                                    .collect();
                                blockers.push(blocker(
                                    match e.socket {
                                        Some(socket) => format!("slot:{}:socket:{socket}", e.slot),
                                        None => format!("slot:{}", e.slot),
                                    },
                                    classify_violation(&e.violation),
                                    candidates,
                                    format!("{:?}", e.violation),
                                ));
                            }
                        }
                    }
                    if blockers.is_empty() && validate_project_gear(runtime, &project).is_err() {
                        blockers.push(blocker(
                            "build_validation",
                            "source_gap",
                            vec![],
                            "special domain input could not be validated",
                        ));
                    }
                }
            }
        } else {
            blockers.push(blocker(
                "catalog",
                "source_gap",
                vec![],
                "runtime/source catalog unavailable",
            ))
        }
        let id = self.next_id.to_string();
        self.next_id += 1;
        let source_version = input.source_version;
        self.diagnostics.insert(id.clone(), input);
        Ok(LegacyDiagnostic {
            id,
            source_version,
            read_only: true,
            resolved_fields,
            blockers,
            migration_corrections: corrections,
        })
    }
    pub fn open_project(
        &mut self,
        path: &Path,
        eligibility: Eligibility<'_>,
    ) -> Result<ProjectSession, String> {
        self.reserve_session()?;
        let selected = check_selected(path, &["json", "png"], true)?;
        let bytes = read_selected(&selected, &["json", "png"], PROJECT_LIMIT)?;
        let read = read_project(&bytes)?;
        let mut save_block_reason = None;
        let writable = !bytes.starts_with(b"\x89PNG\r\n\x1a\n")
            && selected
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("json"));
        let protect_save_as_destination = !matches!(&read, ReadProject::Native(_)) || !writable;
        let original = match read {
            ReadProject::Native(project) => {
                let mut project = *project;
                if let Some(runtime) = self.runtime.as_deref().filter(|_| project.region == "TWRO")
                {
                    // Older V3 may have raw requested controls without the new preference field.
                    // Preserve unknown out-of-catalog snapshots unchanged instead of guessing.
                    // Earlier V3 writers retained legacy checkbox fields in combat.
                    if project.combat.contains_key("skill_trigger_codes")
                        || project.combat.contains_key("unnumbered_buffs")
                    {
                        runtime.restore_legacy_selections(&mut project, false)?;
                    }
                    let mut candidate = project.clone();
                    if normalize_requested(runtime, &mut candidate).is_ok() {
                        project = candidate;
                    }
                }
                project
            }
            ReadProject::Legacy(input) => {
                save_block_reason = validate_legacy_source(&input).err().map(|error| format!("Cannot replace the legacy source: {error}. Use Save As to retain the original."));
                let catalog = self
                    .catalogs
                    .as_ref()
                    .ok_or("legacy project migration requires the source catalog")?;
                let player = input
                    .fields
                    .get("JOB")
                    .and_then(serde_json::Value::as_str)
                    .and_then(|name| {
                        if let ro_core::core::io::adapters::names::NameResult::Unique(id) =
                            catalog.jobs.resolve(name, |_| true)
                        {
                            let level = input.fields.get("BaseLv")?;
                            let base_level = level
                                .as_u64()
                                .or_else(|| level.as_str()?.parse().ok())?
                                .try_into()
                                .ok()?;
                            Some(Player {
                                job_id: id.try_into().ok()?,
                                base_level,
                            })
                        } else {
                            None
                        }
                    });
                let actual = |scope: &Scope, id| match scope {
                    Scope::Job => catalog.jobs.display_name(id).is_some(),
                    Scope::AttackSkill => catalog.skills.display_name(id).is_some(),
                    _ => self.runtime.as_deref().zip(player).map_or_else(
                        || eligibility.is_some_and(|gate| gate(scope, id)),
                        |(runtime, player)| placement_candidate(runtime, player, scope, id),
                    ),
                };
                let prepared = self
                    .runtime
                    .as_deref()
                    .zip(player)
                    .map(|(runtime, p)| prepare_legacy(&input, catalog, runtime, p))
                    .transpose()?;
                let normalized = prepared.as_ref().map_or(&input, |p| &p.input);
                let no_choices = BTreeMap::new();
                let choices = prepared.as_ref().map_or(&no_choices, |p| &p.choices);
                let mut migrated =
                    migrate_representable(normalized, catalog.refs(), actual, choices).map_err(
                        |errors| {
                            format!(
                                "legacy project migration blocked{}: {}",
                                if eligibility.is_none() && self.runtime.is_none() {
                                    format!(" ({PENDING})")
                                } else {
                                    String::new()
                                },
                                errors.join("; ")
                            )
                        },
                    )?;
                // Exact original monster lookup numeric identity, not a guessed name.
                // Keep the original monster snapshot in combat for historical raw values.
                if let Some(id) = migrated
                    .combat
                    .get("monster")
                    .and_then(|m| m.get("monster_id"))
                    .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse::<u64>().ok()))
                    .filter(|&id| id > 0 && id <= u32::MAX as u64)
                {
                    migrated.target = Some(StoredId::Official(id));
                }
                if let Some(prepared) = prepared {
                    migrated.details.dormant_attachments = prepared.dormant;
                    migrated.details.confirmed_legacy_attachments = prepared.confirmed;
                    migrated.details.shared_occupancy = prepared.shared_occupancy;
                    migrated.details.unverified_equipment = prepared.unverified;
                    migrated.details.migration_corrections = prepared.corrections;
                    migrated.validate()?;
                }
                if let Some(runtime) = self.runtime.as_deref() {
                    runtime.restore_legacy_selections(&mut migrated, true)?;
                    normalize_requested(runtime, &mut migrated)?;
                    validate_project_gear(runtime, &migrated)?;
                }
                migrated
            }
        };
        let draft = projection(&original)?;
        let writable = writable && save_block_reason.is_none();
        Ok(self.insert(Snapshot {
            source: Some(SourceFile {
                path: selected,
                writable,
                protect_save_as_destination,
                save_block_reason,
                bytes: writable.then(|| Arc::from(bytes)),
            }),
            name: display_name(path)?,
            original,
            draft,
        }))
    }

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
        if observed.max_hp.is_some() || observed.max_sp.is_some() {
            warnings.push(
                "Observed final HP/SP maxima retained; no inferred base HP/SP written".into(),
            );
        }
        let player = Player {
            job_id: job,
            base_level: level as u16,
        };
        for gear in observed.gear {
            if gear.item == 0 {
                warnings.push(format!(
                    "Slot {}: hostless recorded attachments {:?}; review manually",
                    gear.slot, gear.cards
                ));
                continue;
            }
            let item = ItemId(Id::Official(NonZeroU64::new(u64::from(gear.item)).unwrap()));
            let rules = &runtime.placements.catalog;
            let mut piece = EquipmentDraft {
                slot: None,
                item_id: Some(gear.item.to_string()),
                refine: gear.refine,
                grade: gear.grade,
                cards: vec![None; 4],
                enchants: vec![None; 4],
                note: String::new(),
            };
            for (i, id) in gear.cards.into_iter().enumerate() {
                if id == 0 {
                    continue;
                }
                let attach = ItemId(Id::Official(NonZeroU64::new(u64::from(id)).unwrap()));
                let card = rules
                    .attachment_candidate(
                        player,
                        gear.slot,
                        &item,
                        i as u8,
                        Attachment::Card,
                        &attach,
                    )
                    .is_ok();
                let enchant = rules
                    .attachment_candidate(
                        player,
                        gear.slot,
                        &item,
                        i as u8,
                        Attachment::Enchant,
                        &attach,
                    )
                    .is_ok();
                match (card, enchant) {
                    (true, false) => piece.cards[i] = Some(id.to_string()),
                    (false, true) => piece.enchants[i] = Some(id.to_string()),
                    _ => warnings.push(format!(
                        "Slot {} socket {}: replay attachment {id} unresolved",
                        gear.slot,
                        i + 1
                    )),
                }
            }
            if !gear.random_options.is_empty() {
                warnings.push(format!(
                    "Slot {}: raw random options {:?}; manual review required",
                    gear.slot, gear.random_options
                ));
            }
            draft.equipment.insert(gear.slot, piece);
            // Use normal Core validation, not replay privileges. Retain all
            // separately valid pieces even when one observed placement fails.
            if let Err(e) = self.resolve_draft(None, &draft) {
                draft.equipment.remove(&gear.slot);
                warnings.push(format!(
                    "Slot {} item {} not activated: {e}",
                    gear.slot, gear.item
                ));
            }
        }
        let mut original = self.resolve_draft(None, &draft)?;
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

    pub fn new_project(&mut self) -> Result<ProjectSession, String> {
        self.reserve_session()?;
        let original = NativeProject {
            metadata: Metadata::default(),
            region: default_region(),
            job_id: 0,
            stats: BTreeMap::new(),
            equipment: vec![],
            skills: vec![],
            target: None,
            details: Default::default(),
            combat: Default::default(),
        };
        let draft = projection(&original)?;
        Ok(self.insert(Snapshot {
            source: None,
            name: "未命名".into(),
            original,
            draft,
        }))
    }
    pub fn save_current(
        &mut self,
        id: &str,
        draft: &Draft,
        eligibility: Eligibility<'_>,
    ) -> Result<ProjectSession, String> {
        let source = self
            .sessions
            .get(id)
            .and_then(|s| s.source.as_ref())
            .ok_or("Save As required")?;
        if !source.writable {
            return Err(source
                .save_block_reason
                .clone()
                .unwrap_or_else(|| "Save As required".into()));
        }
        let path = source.path.clone();
        let expected = source
            .bytes
            .clone()
            .ok_or("missing selected source snapshot")?;
        self.save_project_inner(&path, Some(id), draft, eligibility, Some(expected.as_ref()))
    }
    /// A batch operation must not modify a source currently associated with
    /// an editor session (including a duplicate of an opened source).
    pub fn batch_source_is_open(&self, path: &Path) -> Result<bool, String> {
        let path = check_selected(path, &["json"], true)?;
        let canonical = path.canonicalize().map_err(|e| e.to_string())?;
        Ok(self.sessions.values().any(|snapshot| {
            snapshot.source.as_ref().is_some_and(|source| {
                source.path == path || source.path.canonicalize().is_ok_and(|p| p == canonical)
            })
        }))
    }

    /// Read-only validation of exactly the source bytes held by a native
    /// batch preview plan. A temporary editor snapshot never escapes.
    pub fn batch_check_legacy_project(
        &mut self,
        path: &Path,
        expected: &[u8],
        eligibility: Eligibility<'_>,
    ) -> Result<(), String> {
        self.batch_legacy_project(path, expected, eligibility, false)
    }

    /// Replace a verified legacy JSON project with native V3, using the exact
    /// source guard again at the existing atomic Save Current boundary.
    pub fn batch_convert_legacy_project(
        &mut self,
        path: &Path,
        expected: &[u8],
        eligibility: Eligibility<'_>,
    ) -> Result<(), String> {
        self.batch_legacy_project(path, expected, eligibility, true)
    }

    fn batch_legacy_project(
        &mut self,
        path: &Path,
        expected: &[u8],
        eligibility: Eligibility<'_>,
        convert: bool,
    ) -> Result<(), String> {
        if self.batch_source_is_open(path)? {
            return Err("source is open in an editor; close it before batch conversion".into());
        }
        if expected.len() > PROJECT_LIMIT {
            return Err("batch project exceeds file size limit".into());
        }
        // The project dispatcher accepts embedded PNG regardless of extension;
        // batch JSON conversion must never overwrite the image container.
        if expected.starts_with(b"\x89PNG\r\n\x1a\n")
            || !matches!(read_project(expected)?, ReadProject::Legacy(_))
        {
            return Err(
                "batch project conversion requires legacy JSON, not native V3 or PNG".into(),
            );
        }
        if read_selected(path, &["json"], PROJECT_LIMIT)? != expected {
            return Err("batch source changed after preview".into());
        }
        let opened = self.open_project(path, eligibility)?;
        let result = (|| {
            if !opened.can_save {
                return Err(opened
                    .save_block_reason
                    .clone()
                    .unwrap_or_else(|| "legacy source cannot be safely replaced".into()));
            }
            let source = self
                .sessions
                .get(&opened.id)
                .and_then(|snapshot| snapshot.source.as_ref())
                .ok_or("missing batch source snapshot")?;
            if source.bytes.as_deref() != Some(expected) {
                return Err("batch source changed during validation".into());
            }
            if convert {
                let saved = self.save_current(&opened.id, &opened.draft, eligibility)?;
                self.release(&saved.id);
            }
            Ok(())
        })();
        self.release(&opened.id);
        result
    }

    /// Export the exact canonical snapshot after the user saves edits. Cover is
    /// selected by the host dialog; an existing project PNG cannot silently be replaced.
    pub fn export_png(&self, id: &str, cover: &Path, output: &Path) -> Result<(), String> {
        let snapshot = self.sessions.get(id).ok_or("unknown project session")?;
        let cover = read_selected(cover, &["png"], PROJECT_LIMIT)?;
        let project: serde_json::Value =
            serde_json::from_slice(&snapshot.original.encode()?).map_err(|e| e.to_string())?;
        let data = ro_core::core::io::png::embed_project_png(&cover, &project)?;
        write_selected(output, &["png"], &data, PROJECT_LIMIT)
    }
    pub fn item_names(&self, ids: &[String]) -> Result<BTreeMap<String, String>, String> {
        if ids.len() > 512 {
            return Err("too many display lookup IDs".into());
        }
        let runtime = self
            .runtime()
            .ok_or("display names require runtime catalog")?;
        let mut found = BTreeMap::new();
        for id in ids {
            if let StoredId::Official(n) = parse_id(id)? {
                if let Some(name) = runtime
                    .runes
                    .display_names()
                    .get(&NonZeroU64::new(n).unwrap())
                    .cloned()
                    .or_else(|| runtime.items.get(n).map(|x| x.display_name()))
                {
                    found.insert(id.clone(), name);
                }
            }
        }
        Ok(found)
    }
    pub fn monster_names(&self, ids: &[String]) -> Result<BTreeMap<String, String>, String> {
        if ids.len() > 512 {
            return Err("too many monster lookup IDs".into());
        }
        let runtime = self
            .runtime()
            .ok_or("monster display names require runtime catalog")?;
        let mut result = BTreeMap::new();
        for id in ids {
            let StoredId::Official(n) = parse_id(id)? else {
                continue;
            };
            if let Some(monster) = u32::try_from(n)
                .ok()
                .and_then(|n| self.verified_monsters.get(&n))
            {
                result.insert(id.clone(), monster.name.clone());
            } else if let Some(monster) =
                runtime.monsters.iter().find(|m| u64::from(m.id.get()) == n)
            {
                result.insert(id.clone(), monster.name.clone());
            }
        }
        Ok(result)
    }
    pub fn rune_choices(&self) -> Result<Vec<serde_json::Value>, String> {
        let runtime = self
            .runtime()
            .ok_or("rune choices require runtime catalog")?;
        Ok(runtime.runes.limits().iter().filter_map(|(id,limit)|{
            let name=runtime.runes.display_names().get(id)?;
            runtime.programs.item_metadata(id.get()).ok()?;
            Some(serde_json::json!({"itemId":id.to_string(),"name":name,"maxGroups":limit.maximum(),"source":match limit{ro_core::rune_rules::RuneLimit::Official(_)=>"official",ro_core::rune_rules::RuneLimit::LegacyFallback=>"legacyFallback"}}))
        }).collect())
    }
    pub fn buff_choices(&self) -> Result<Vec<serde_json::Value>, String> {
        let runtime = self
            .runtime()
            .ok_or("buff choices require runtime catalog")?;
        runtime
            .buffs
            .displays()
            .map(|row| serde_json::to_value(row).map_err(|e| e.to_string()))
            .collect()
    }
    pub fn available_attack_triggers(
        &self,
        draft: &Draft,
    ) -> Result<Vec<serde_json::Value>, String> {
        validate_basic(draft)?;
        let runtime = self
            .runtime()
            .ok_or("attack triggers require runtime catalog")?;
        let gear = draft
            .equipment
            .iter()
            .map(|(&slot, row)| row.stored(slot))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .map(|piece| equipment_core(&piece))
            .collect::<Result<Vec<_>, _>>()?;
        runtime
            .attacks
            .available(&gear)
            .into_iter()
            .map(|selection| {
                let display = runtime
                    .attacks
                    .display(selection.rule)
                    .ok_or("missing trigger display metadata")?;
                Ok(serde_json::json!({"selection":selection,"display":display}))
            })
            .collect()
    }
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
    fn validate_enchant_origin<'a>(
        &self,
        draft: &'a Draft,
        context: &EnchantApplyContext,
    ) -> Result<(Option<&'a String>, Option<&'a SlotEnchantView>), String> {
        if !self.sessions.contains_key(&context.session_id) {
            return Err("enchant origin project session is closed or unknown".into());
        }
        validate_basic(draft)?;
        if context.socket >= 4 || !known_slot(context.slot) {
            return Err("invalid enchant origin slot/socket".into());
        }
        let slot = context.slot;
        let socket = context.socket;
        let index = usize::from(socket);
        let old = draft.equipment.get(&slot);
        if old.and_then(|r| r.item_id.as_ref()) != context.host_id.as_ref() {
            return Err("enchant origin equipment has changed".into());
        }
        if old
            .and_then(|r| r.cards.get(index))
            .and_then(Option::as_ref)
            .is_some()
        {
            return Err("enchant selection cannot overwrite a card".into());
        }
        let existing_enchant = old
            .and_then(|r| r.enchants.get(index))
            .and_then(Option::as_ref);
        let independent = draft
            .slot_enchants
            .iter()
            .find(|r| r.slot == slot && r.socket == socket);
        let existing = existing_enchant.or_else(|| independent.map(|r| &r.item_id));
        if existing != context.expected_item_id.as_ref() {
            return Err("enchant origin attachment has changed".into());
        }
        // Legacy review data occupies a separate representational boundary and
        // cannot be silently replaced by a new regular enchant.
        let snapshot = &self.sessions[&context.session_id].original;
        if snapshot
            .details
            .dormant_attachments
            .iter()
            .any(|r| r.slot == slot && r.socket == socket)
            || snapshot
                .details
                .confirmed_legacy_attachments
                .iter()
                .any(|r| r.slot == slot && r.socket == socket)
            || snapshot
                .details
                .unverified_equipment
                .iter()
                .any(|r| r.slot == slot)
        {
            return Err("enchant origin contains unresolved legacy data; review required".into());
        }
        Ok((existing_enchant, independent))
    }
    pub fn random_enchant_with(
        &self,
        catalog: &crate::catalog::CatalogService,
        draft: &Draft,
        context: &EnchantApplyContext,
        target_id: &str,
        route_id: &str,
        draw: impl FnOnce(u64) -> Result<u64, String>,
    ) -> Result<RandomEnchantResult, String> {
        let (_, independent) = self.validate_enchant_origin(draft, context)?;
        if context.host_id.as_deref() != Some(target_id)
            || independent.is_some()
            || route_id
                .split_once(':')
                .and_then(|(_, s)| s.parse::<u8>().ok())
                != Some(context.socket)
        {
            return Err("random enchant route differs from originating slot".into());
        }
        let runtime = self
            .runtime()
            .ok_or("random enchant requires runtime catalog")?;
        let outcome = catalog.roll_enchant_with(
            runtime,
            target_id,
            route_id,
            context.expected_item_id.as_deref(),
            draw,
        )?;
        let patch = match (&outcome.item_id, &outcome.row_id) {
            (Some(item_id), Some(row_id)) => Some(self.apply_enchant(
                catalog,
                draft,
                context,
                &EnchantSelection::Route {
                    target_id: target_id.into(),
                    route_id: route_id.into(),
                    row_id: row_id.clone(),
                    item_id: item_id.clone(),
                },
            )?),
            (None, None) => None,
            _ => return Err("inconsistent random enchant result".into()),
        };
        Ok(RandomEnchantResult { outcome, patch })
    }
    pub fn random_enchant(
        &self,
        catalog: &crate::catalog::CatalogService,
        draft: &Draft,
        context: &EnchantApplyContext,
        target_id: &str,
        route_id: &str,
    ) -> Result<RandomEnchantResult, String> {
        self.random_enchant_with(
            catalog,
            draft,
            context,
            target_id,
            route_id,
            crate::catalog::os_bounded,
        )
    }
    /// Apply only actual generated option commands to the scoped existing note.
    /// Frozen UI replaces its last generated tail only if still an exact match.
    fn apply_lapine_result(
        &self,
        draft: &Draft,
        context: &LapineApplyContext,
        target_id: &str,
        outcome: crate::catalog::LapineOutcome,
    ) -> Result<LapineResult, String> {
        if !self.sessions.contains_key(&context.session_id) {
            return Err("Lapine origin session closed".into());
        }
        validate_basic(draft)?;
        if target_id != context.host_id {
            return Err("Lapine target changed".into());
        }
        let row = draft
            .equipment
            .get(&context.slot)
            .ok_or("Lapine origin equipment missing")?;
        if row.item_id.as_deref() != Some(target_id) || row.note != context.expected_note {
            return Err("Lapine origin equipment or note changed".into());
        }
        if self.sessions[&context.session_id]
            .original
            .details
            .unverified_equipment
            .iter()
            .any(|r| r.slot == context.slot)
        {
            return Err("Lapine origin requires legacy review".into());
        }
        let runtime = self
            .runtime()
            .ok_or("Lapine application requires runtime catalog")?;
        let player = Player {
            job_id: draft.job_id,
            base_level: draft
                .base_level
                .try_into()
                .map_err(|_| "invalid player level")?,
        };
        let effective = runtime
            .placements
            .catalog
            .effective_piece(
                player,
                &equipment_core(
                    &row.stored(context.slot)?
                        .ok_or("Lapine origin equipment missing")?,
                )?,
            )
            .map_err(|e| e.to_string())?;
        runtime
            .placements
            .catalog
            .validate_piece(&runtime.programs, player, &effective)
            .map_err(|e| e.to_string())?;
        let lines: Vec<String> = outcome
            .attempts
            .iter()
            .filter_map(|r| r.selected.as_ref())
            .flat_map(|r| {
                r.lua_effect
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            })
            .collect();
        if lines.is_empty() {
            return Ok(LapineResult {
                outcome,
                patch: None,
            });
        }
        let mut note: Vec<String> = row.note.lines().map(str::to_owned).collect();
        while note.last().is_some_and(|s| s.trim().is_empty()) {
            note.pop();
        }
        let previous: Vec<&str> = context
            .previous_lines
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        if !previous.is_empty()
            && note.len() >= previous.len()
            && note[note.len() - previous.len()..]
                .iter()
                .map(|s| s.trim())
                .eq(previous.iter().copied())
        {
            note.truncate(note.len() - previous.len());
            while note.last().is_some_and(|s| s.trim().is_empty()) {
                note.pop();
            }
        }
        if !note.is_empty() {
            note.push(String::new())
        }
        note.extend(lines.iter().cloned());
        let mut patch = draft.clone();
        patch
            .equipment
            .get_mut(&context.slot)
            .ok_or("Lapine origin missing")?
            .note = note.join("\n");
        validate_basic(&patch)?;
        Ok(LapineResult {
            outcome,
            patch: Some(LapinePatch {
                session_id: context.session_id.clone(),
                slot: context.slot,
                host_id: context.host_id.clone(),
                expected_note: context.expected_note.clone(),
                generated_lines: lines,
                draft: patch,
            }),
        })
    }
    pub fn random_lapine_with(
        &self,
        catalog: &crate::catalog::CatalogService,
        draft: &Draft,
        context: &LapineApplyContext,
        route_id: &str,
        key: &str,
        rng: impl FnMut() -> f64,
    ) -> Result<LapineResult, String> {
        let target_id = context.host_id.as_str();
        let outcome = catalog.roll_lapine_with(target_id, route_id, key, rng)?;
        self.apply_lapine_result(draft, context, target_id, outcome)
    }
    pub fn random_lapine(
        &self,
        catalog: &crate::catalog::CatalogService,
        draft: &Draft,
        context: &LapineApplyContext,
        target_id: &str,
        route_id: &str,
        key: &str,
    ) -> Result<LapineResult, String> {
        if context.host_id != target_id {
            return Err("Lapine target changed".into());
        }
        let outcome = catalog.roll_lapine(target_id, route_id, key)?;
        self.apply_lapine_result(draft, context, target_id, outcome)
    }
    /// Validate an exact scoped tool selection against the latest editor draft.
    /// No file or retained snapshot is mutated; main commits only matching revision.
    pub fn apply_enchant(
        &self,
        catalog: &crate::catalog::CatalogService,
        draft: &Draft,
        context: &EnchantApplyContext,
        selection: &EnchantSelection,
    ) -> Result<EnchantPatch, String> {
        let (existing_enchant, independent) = self.validate_enchant_origin(draft, context)?;
        let runtime = self
            .runtime()
            .ok_or("enchant application requires runtime catalog")?;
        let player = Player {
            job_id: draft.job_id,
            base_level: draft
                .base_level
                .try_into()
                .map_err(|_| "invalid player level")?,
        };
        let slot = context.slot;
        let socket = context.socket;
        let index = usize::from(socket);
        let mut patch = draft.clone();
        let (item_id, storage) = match selection {
            EnchantSelection::Route {
                target_id,
                route_id,
                row_id,
                item_id,
            } => {
                if context.host_id.as_deref() != Some(target_id.as_str()) || independent.is_some() {
                    return Err(
                        "route does not belong to the originating equipment/socket kind".into(),
                    );
                }
                let (id, actual_socket) =
                    catalog.resolve_enchant_selection(runtime, target_id, route_id, row_id)?;
                if actual_socket != socket {
                    return Err("enchant route belongs to another socket".into());
                }
                if id.to_string() != *item_id {
                    return Err("displayed enchant row changed; reopen selection".into());
                }
                let row = patch
                    .equipment
                    .get_mut(&slot)
                    .ok_or("enchant route requires equipment")?;
                let host = stored_item(&parse_id(target_id)?)?;
                let item = stored_item(&StoredId::Official(id))?;
                let placement = &runtime.placements.catalog;
                placement
                    .attachment_candidate(player, slot, &host, socket, Attachment::Enchant, &item)
                    .map_err(|v| format!("ineligible enchant: {v:?}"))?;
                // Preserve requested enhancements; validate only effective caps.
                row.enchants.resize(4, None);
                row.enchants[index] = Some(id.to_string());
                let requested = equipment_core(&row.stored(slot)?.ok_or("missing enchant host")?)?;
                let effective = placement
                    .effective_piece(player, &requested)
                    .map_err(|e| e.to_string())?;
                placement
                    .validate_piece(&runtime.programs, player, &effective)
                    .map_err(|e| e.to_string())?;
                (id.to_string(), EnchantStorage::EquipmentEnchant)
            }
            EnchantSelection::SlotOnly { item_id } => {
                if existing_enchant.is_some() {
                    return Err(
                        "independent slot enchant cannot overwrite equipment attachment".into(),
                    );
                }
                let item = stored_item(&parse_id(item_id)?)?;
                runtime
                    .placements
                    .catalog
                    .validate_slot_enchant(&runtime.programs, player, slot, socket, &item)
                    .map_err(|e| e.to_string())?;
                patch
                    .slot_enchants
                    .retain(|r| r.slot != slot || r.socket != socket);
                patch.slot_enchants.push(SlotEnchantView {
                    slot,
                    socket,
                    item_id: item_id.clone(),
                });
                (item_id.clone(), EnchantStorage::SlotEnchant)
            }
        };
        validate_basic(&patch)?;
        Ok(EnchantPatch {
            session_id: context.session_id.clone(),
            slot,
            socket,
            host_id: context.host_id.clone(),
            expected_item_id: context.expected_item_id.clone(),
            item_id,
            storage,
            draft: patch,
        })
    }
    pub fn save_project(
        &mut self,
        path: &Path,
        id: Option<&str>,
        draft: &Draft,
        eligibility: Eligibility<'_>,
    ) -> Result<ProjectSession, String> {
        self.save_project_inner(path, id, draft, eligibility, None)
    }
    fn save_project_inner(
        &mut self,
        path: &Path,
        id: Option<&str>,
        draft: &Draft,
        eligibility: Eligibility<'_>,
        expected_source: Option<&[u8]>,
    ) -> Result<ProjectSession, String> {
        self.reserve_session()?;
        validate_basic(draft)?;
        let selected = check_selected(path, &["json"], false)?;
        let previous = id
            .map(|id| {
                self.sessions
                    .get(id)
                    .ok_or("unknown project session; reopen the source before saving")
            })
            .transpose()?;
        if expected_source.is_none() {
            if let Some(source) = previous
                .and_then(|snapshot| snapshot.source.as_ref())
                .filter(|source| source.protect_save_as_destination)
            {
                // Save As cannot replace a legacy or PNG source, even from a duplicate.
                // Existing native JSON Save As retains explicit dialog overwrite semantics.
                let same_path = selected == source.path
                    || match (selected.canonicalize(), source.path.canonicalize()) {
                        (Ok(a), Ok(b)) => a == b,
                        _ => false,
                    };
                if same_path {
                    return Err(
                        "Save As requires a different destination from the opened source".into(),
                    );
                }
            }
        }
        let project = self.project_from_draft(previous, draft, eligibility)?;
        let bytes = project.encode()?;
        let canonical = projection(&project)?;
        let name = display_name(path)?;
        write_selected_checked(&selected, &["json"], &bytes, PROJECT_LIMIT, expected_source)?;
        Ok(self.insert(Snapshot {
            source: Some(SourceFile {
                path: selected,
                writable: true,
                protect_save_as_destination: false,
                save_block_reason: None,
                bytes: Some(Arc::from(bytes)),
            }),
            name,
            original: project,
            draft: canonical,
        }))
    }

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
        validate_basic(draft)?;
        let previous = id
            .map(|id| self.sessions.get(id).ok_or("unknown project session"))
            .transpose()?;
        self.project_from_draft(previous, draft, None)
    }

    fn project_from_draft(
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
        // Search preference persists only as editor metadata; never disables placement policy.
        control!(force, "editor_force_search");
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
                    .validate_slot_enchant(
                        &runtime.programs,
                        player,
                        e.slot,
                        e.socket,
                        &stored_item(&item)?,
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
            let changed = after.map(|p| p.stored(slot)).transpose()?.flatten();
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
            let old_piece = before.map(|p| p.stored(slot)).transpose()?.flatten();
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
                // Reuse standalone preset validation (identity/position/eligibility);
                // discard its envelope only after successful verification.
                write_equipment(
                    &EquipmentPreset::new(piece.clone(), String::new()),
                    slot,
                    &catalog.items,
                    gate,
                )?;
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
        if gear_changed || draft.job_id != old.job_id || draft.base_level != old.base_level {
            let has_gear =
                !project.equipment.is_empty() || !project.details.slot_enchants.is_empty();
            if has_gear && self.runtime.is_some() {
                normalize_requested(self.runtime.as_deref().unwrap(), &mut project)?;
                validate_project_gear(self.runtime.as_deref().unwrap(), &project)?;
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
            runtime
                .attacks
                .validate(&gear, &project.details.attack_selections)?;
        }
        Ok(project)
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

fn display_name(path: &Path) -> Result<String, String> {
    path.file_stem()
        .and_then(|s| s.to_str())
        .map(str::to_owned)
        .ok_or("invalid selected file name".into())
}
fn check_selected(path: &Path, extensions: &[&str], must_exist: bool) -> Result<PathBuf, String> {
    if !path.is_absolute() {
        return Err("file path must originate from an absolute native dialog selection".into());
    }
    if !path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| {
            extensions
                .iter()
                .any(|allowed| ext.eq_ignore_ascii_case(allowed))
        })
    {
        return Err("unsupported selected file extension".into());
    }
    let parent = path
        .parent()
        .ok_or("selected path has no parent")?
        .canonicalize()
        .map_err(|e| format!("selected parent: {e}"))?;
    if !parent.is_dir() {
        return Err("selected parent is not a directory".into());
    }
    let selected = parent.join(path.file_name().ok_or("selected path has no file name")?);
    match fs::symlink_metadata(&selected) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() => {
            Err("selected target is not a regular file".into())
        }
        Ok(_) => Ok(selected),
        Err(e) if !must_exist && e.kind() == std::io::ErrorKind::NotFound => Ok(selected),
        Err(e) => Err(format!("selected file: {e}")),
    }
}
fn read_selected(path: &Path, extensions: &[&str], limit: usize) -> Result<Vec<u8>, String> {
    let selected = check_selected(path, extensions, true)?;
    let file = File::open(&selected).map_err(|e| format!("open selected file: {e}"))?;
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() > limit as u64 {
        return Err("selected file exceeds size/type limits".into());
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("read selected file: {e}"))?;
    if bytes.len() > limit {
        return Err("selected file exceeds size limit".into());
    }
    Ok(bytes)
}
static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
struct RemoveTemp(PathBuf);
impl Drop for RemoveTemp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
pub(crate) fn write_selected(
    path: &Path,
    extensions: &[&str],
    bytes: &[u8],
    limit: usize,
) -> Result<(), String> {
    write_selected_checked(path, extensions, bytes, limit, None)
}
fn write_selected_checked(
    path: &Path,
    extensions: &[&str],
    bytes: &[u8],
    limit: usize,
    expected_source: Option<&[u8]>,
) -> Result<(), String> {
    if bytes.len() > limit {
        return Err("output exceeds file size limit".into());
    }
    let selected = check_selected(path, extensions, false)?;
    let parent = selected.parent().ok_or("selected path has no parent")?;
    // Same-directory, exclusively created temporary file avoids partially
    // overwriting the selected destination. On any error the guard removes it.
    for _ in 0..16 {
        let temp = parent.join(format!(
            ".ro-preset-{}-{}.tmp",
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = match options.open(&temp) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("create selected-directory temporary file: {e}")),
        };
        let guard = RemoveTemp(temp.clone());
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|e| format!("write selected-directory temporary file: {e}"))?;
        drop(file);
        check_selected(&selected, extensions, expected_source.is_some())?;
        if let Some(expected) = expected_source {
            if read_selected(&selected, extensions, limit)? != expected {
                return Err(
                    "opened source was changed outside the editor; reopen it or use Save As".into(),
                );
            }
        }
        fs::rename(&temp, &selected).map_err(|e| format!("replace selected file: {e}"))?;
        drop(guard);
        #[cfg(unix)]
        {
            let _ = File::open(parent).and_then(|d| d.sync_all());
        }
        return Ok(());
    }
    Err("could not reserve temporary file in selected directory".into())
}
