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
        Metadata, MigrationCorrection, NativeProject, StoredDetachedAttachment,
        StoredDormantAttachment, StoredEquipment, StoredId, StoredPet, StoredRune,
        StoredUnverifiedEquipment,
    },
    read_project, ReadProject,
};
use ro_core::{
    core::io::runtime_catalog::RuntimeCatalog,
    legality::{Attachment, PlacementMode, Player, Violation},
    Equipment, Id, ItemId,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use std::{num::NonZeroU64, sync::Arc};
pub(crate) mod png_report;
pub use png_report::{
    validate_cover_preview, PngReport, PreparedPngSave, StagedImagePreview, StagedPngSave,
};
mod workspace_session;
pub use workspace_session::{WorkspaceCover, WorkspaceDraft, WorkspaceRequest, WorkspaceRestored};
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

/// Resolve an explicitly selected save format against the native dialog path.
/// Do not silently overwrite a different, existing path when adding a suffix.
pub fn project_save_path(path: &Path, extension: &str) -> Result<PathBuf, String> {
    if !matches!(extension, "json" | "png") {
        return Err("unsupported project format".into());
    }
    if !path.is_absolute() {
        return Err("file path must originate from an absolute native dialog selection".into());
    }
    if path.extension().is_none() {
        let resolved = path.with_extension(extension);
        if fs::symlink_metadata(&resolved).is_ok() {
            return Err(format!(
                "Choose the existing .{extension} file explicitly to overwrite it"
            ));
        }
        return Ok(resolved);
    }
    if path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case(extension))
    {
        Ok(path.to_owned())
    } else {
        Err(format!(
            "Selected project filename must end in .{extension}"
        ))
    }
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
        let source = ro_core::io::source_snapshot::SourceSnapshot::capture(data)?;
        Self::with_source(&source, jobs, None)
    }

    pub(crate) fn from_runtime(
        source: &ro_core::io::source_snapshot::SourceSnapshot,
        runtime: &RuntimeCatalog,
        jobs: &[u8],
    ) -> Result<Self, String> {
        if source.fingerprint() != runtime.source_fingerprint() {
            return Err("legacy source differs from loaded runtime snapshot".into());
        }
        Self::with_source(source, jobs, Some(runtime))
    }

    fn with_source(
        source: &ro_core::io::source_snapshot::SourceSnapshot,
        jobs: &[u8],
        runtime: Option<&RuntimeCatalog>,
    ) -> Result<Self, String> {
        let mut total = jobs.len();
        for name in [
            "iteminfo_new.lua",
            "USER_iteminfo_new.lua",
            "skillneme.csv",
            "ItemDBNameTbl.lua",
            "EnchantList.lua",
        ] {
            total = total
                .checked_add(source.bytes(name)?.len())
                .ok_or("catalog size overflow")?;
            if total > CATALOG_TOTAL_LIMIT {
                return Err("legacy catalog exceeds total size limit".into());
            }
        }
        let (items, skills, enchant_routes) = if let Some(runtime) = runtime {
            let mut skill_index = NameIndex::default();
            for row in runtime.skills.source_names() {
                if !row.name.trim().is_empty() {
                    skill_index.add_alias(row.id.get().into(), &row.name)?;
                }
            }
            (
                runtime.items.legacy_name_index().clone(),
                skill_index,
                EnchantRoutes::from_parsed_with_names(
                    &runtime.item_codes,
                    &runtime.enchant_occurrences,
                    runtime.items.legacy_name_index(),
                ),
            )
        } else {
            let items = NameIndex::from_iteminfo(
                source.text("iteminfo_new.lua")?,
                source.text("USER_iteminfo_new.lua")?,
            )?;
            let routes = EnchantRoutes::read_with_names(
                source.text("ItemDBNameTbl.lua")?,
                source.text("EnchantList.lua")?,
                &items,
            )?;
            (items, skill_names(source.bytes("skillneme.csv")?)?, routes)
        };
        Ok(Self {
            items,
            jobs: job_names(jobs)?,
            skills,
            enchant_routes,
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

mod catalog_projection;
mod draft;
mod draft_model;
mod enchant_tools;
mod equipment;
mod legacy;
mod project;
mod replay_import;
mod selected_file;

use draft_model::{
    default_region, id_string, known_slot, parse_id, projection, validate_basic, validate_combat,
};
pub use draft_model::{
    CategoryPresetDraft, ConfirmedAttachmentView, DormantAttachmentView, Draft,
    EffectiveEnhancementView, EnchantApplyContext, EnchantPatch, EnchantSelection, EnchantStorage,
    EquipmentDraft, LapineApplyContext, LapinePatch, LapineResult, LearnedSkillDraft,
    OpenedCategoryPreset, PetDraft, ProjectSession, RandomEnchantResult, ReplayImport, RuneDraft,
    SharedOccupancyView, SlotEnchantView, UnverifiedEquipmentView,
};
pub(crate) use equipment::equipment_core;
use equipment::{normalize_requested, player_from_project, stored_item, validate_project_gear};
use legacy::{placement_candidate, prepare_legacy, validate_legacy_source};
pub use legacy::{LegacyDiagnostic, MigrationBlocker};
use replay_import::{rrf_review_pending, rrf_warnings};
pub(crate) use selected_file::read_selected;
pub use selected_file::write_selected;
pub(crate) use selected_file::write_selected_guarded;
use selected_file::{check_selected, display_name, write_selected_checked};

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
    // A duplicate retains origin protection, but no longer owns that filename.
    borrowed_for_copy: bool,
    // Matching-content regular JSON/PNG, validated on read, can be saved in place.
    writable: bool,
    protect_save_as_destination: bool,
    save_block_reason: Option<String>,
    // Exact bounded source bytes protect against overwriting a stale file.
    bytes: Option<Arc<[u8]>>,
}
pub struct Persistence {
    catalogs: Option<PersistenceCatalogs>,
    runtime: Option<Arc<RuntimeCatalog>>,
    sessions: BTreeMap<String, Snapshot>,
    verified_monsters: BTreeMap<u32, ro_core::monster::Monster>,
    monster_name_cache: catalog_projection::MonsterNameCache,
    diagnostics: BTreeMap<String, ro_core::core::io::legacy_json::LegacyInput>,
    next_id: u64,
}
