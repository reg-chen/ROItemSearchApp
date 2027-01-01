//! Portable, part-scoped preset directory. IPC accepts names, never paths.
use crate::persistence::{
    selected_file::{is_link, Destination, PublishError, StagedFile},
    CategoryPresetDraft, EquipmentDraft, OpenedCategoryPreset, Persistence,
};
use ro_core::{
    core::io::category_preset::PresetKind,
    legality::{PlacementMode, Player},
};
use serde::Serialize;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
pub const EXISTS: &str = "preset already exists";
// Stable project filename codes, derived from official English item labels;
// numeric slot IDs remain the only Core identities. The third field is the
// frozen Python filename prefix, used solely to recognize old files.
const SLOTS: [(u16, &str, &str); 24] = [
    (10, "headgear_upper", "頭上"),
    (11, "headgear_middle", "頭中"),
    (12, "headgear_lower", "頭下"),
    (2, "armor", "鎧甲"),
    (4, "right_hand", "右手(武器)"),
    (110, "ammo", "投擲物品"),
    (3, "left_hand", "左手(盾牌)"),
    (5, "garment", "披肩"),
    (6, "shoes", "鞋子"),
    (7, "accessory_right", "飾品右"),
    (8, "accessory_left", "飾品左"),
    (30, "shadow_armor", "影子鎧甲"),
    (31, "shadow_weapon", "影子手套"),
    (32, "shadow_shield", "影子盾牌"),
    (33, "shadow_shoes", "影子鞋子"),
    (34, "shadow_earring", "影子耳環右"),
    (35, "shadow_pendant", "影子墬子左"),
    (41, "costume_upper", "服飾頭上"),
    (42, "costume_middle", "服飾頭中"),
    (43, "costume_lower", "服飾頭下"),
    (44, "costume_garment", "服飾斗篷"),
    (100, "rune_tablet", "符文石碑"),
    (101, "pet_egg", "寵物蛋"),
    (102, "skill", "技能"),
];
fn slot_names(slot: u16) -> Result<(&'static str, &'static str), String> {
    SLOTS
        .iter()
        .find(|(id, _, _)| *id == slot)
        .map(|(_, code, legacy)| (*code, *legacy))
        .ok_or_else(|| "unsupported preset slot".to_owned())
}
fn safe_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty()
        || name.chars().count() > 120
        || name.ends_with(['.', ' '])
        || name == "."
        || name == ".."
        || name.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*')
        })
    {
        return Err("invalid preset name".into());
    }
    Ok(name)
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedEquipmentPreset {
    #[serde(flatten)]
    pub piece: EquipmentDraft,
    pub legacy_name: Option<String>,
    pub occupies_offhand: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedCategoryPreset {
    #[serde(flatten)]
    pub opened: OpenedCategoryPreset,
    pub legacy_name: Option<String>,
}
pub struct PresetStore {
    root: PathBuf,
}
impl PresetStore {
    /// Original directory, adjacent to the portable executable (not browser/CWD).
    pub fn beside_executable(exe: &Path) -> Result<Self, String> {
        let parent = exe.parent().ok_or("executable parent unavailable")?;
        Self::new(&parent.join("equip_presets"))
    }
    pub fn new(root: &Path) -> Result<Self, String> {
        if !root.is_absolute() {
            return Err("preset directory must be absolute".into());
        }
        match fs::create_dir(root) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e.to_string()),
        }
        Self::existing(root)
    }
    /// Read-only directory selection: never creates a folder.
    pub fn existing(root: &Path) -> Result<Self, String> {
        if !root.is_absolute() {
            return Err("preset directory must be absolute".into());
        }
        let m = fs::symlink_metadata(root).map_err(|e| e.to_string())?;
        if is_link(&m) || !m.is_dir() {
            return Err("preset directory must be a regular directory".into());
        }
        Ok(Self {
            root: root.canonicalize().map_err(|e| e.to_string())?,
        })
    }
    fn path(&self, slot: u16, name: &str) -> Result<PathBuf, String> {
        let (code, _) = slot_names(slot)?;
        let name = safe_name(name)?;
        if name.contains('.') {
            return Err("preset name must not contain '.'".into());
        }
        Ok(self.root.join(format!("{name}.{code}.json")))
    }
    fn legacy_path(&self, slot: u16, name: &str) -> Result<PathBuf, String> {
        let (_, part) = slot_names(slot)?;
        let name = safe_name(name)?;
        Ok(self.root.join(format!("{part}_{name}.json")))
    }
    fn regular(path: &Path) -> Result<bool, String> {
        match fs::symlink_metadata(path) {
            Ok(m) if !is_link(&m) && m.is_file() => Ok(true),
            Ok(_) => Err("preset is not a regular file".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.to_string()),
        }
    }
    // A name ending in .slot_code is canonical. In the rare case that an old
    // part-prefixed name also ends in .slot_code, only actual v1 payload metadata
    // may identify it as a canonical file; never place an unrelated old
    // file into another slot's list merely because its name contains a dot.
    fn file_identity(path: &Path) -> Option<(u16, String)> {
        let stem = path.file_name()?.to_str()?.strip_suffix(".json")?;
        let legacy = SLOTS.into_iter().find_map(|(slot, _, old)| {
            let prefix = format!("{old}_");
            let name = stem.strip_prefix(&prefix)?;
            Some((slot, name))
        });
        let canonical = stem.rsplit_once('.').and_then(|(name, code)| {
            if name.contains('.') {
                return None;
            }
            let (slot, _, _) = SLOTS.iter().find(|(_, key, _)| *key == code)?;
            Some((*slot, name))
        });
        let identity = match (canonical, legacy) {
            (Some(new), Some(old)) => {
                let typed_slot = crate::files::read_regular_bounded(path, 256 * 1024)
                    .ok()
                    .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
                    .and_then(|json| {
                        let schema = json["_roitemsearch_category_preset"]["schema"].as_str();
                        match schema {
                            Some("ROItemSearchApp.RunePreset") => Some(100),
                            Some("ROItemSearchApp.PetPreset") => Some(101),
                            Some("ROItemSearchApp.SkillPreset") => Some(102),
                            _ if json["_roitemsearch_equipment"]["schema"].as_str()
                                == Some("ROItemSearchApp.EquipmentPreset") =>
                            {
                                json["equipment"]["slot"]
                                    .as_u64()
                                    .and_then(|n| u16::try_from(n).ok())
                            }
                            _ => None,
                        }
                    });
                if typed_slot == Some(new.0) {
                    new
                } else {
                    old
                }
            }
            (Some(new), None) => new,
            (None, Some(old)) => old,
            (None, None) => return None,
        };
        safe_name(identity.1)
            .ok()
            .filter(|name| *name == identity.1)?;
        Some((identity.0, identity.1.to_owned()))
    }
    pub fn list(&self, slot: u16) -> Result<Vec<String>, String> {
        slot_names(slot)?;
        let mut names = BTreeSet::new();
        for row in fs::read_dir(&self.root).map_err(|e| e.to_string())? {
            let row = row.map_err(|e| e.to_string())?;
            if Self::regular(&row.path()).unwrap_or(false) {
                if let Some((candidate, name)) = Self::file_identity(&row.path()) {
                    if candidate == slot {
                        names.insert(name);
                    }
                }
            }
        }
        Ok(names.into_iter().collect())
    }
    pub fn open(&self, slot: u16, name: &str) -> Result<PathBuf, String> {
        let name = safe_name(name)?;
        if !name.contains('.') {
            let p = self.path(slot, name)?;
            if Self::regular(&p)? && Self::file_identity(&p) == Some((slot, name.to_owned())) {
                return Ok(p);
            }
        }
        let legacy = self.legacy_path(slot, name)?;
        if Self::regular(&legacy)? && Self::file_identity(&legacy) == Some((slot, name.to_owned()))
        {
            return Ok(legacy);
        }
        Err("preset not found".into())
    }
    fn opened_source(&self, slot: u16, name: &str) -> Result<(PathBuf, Option<String>), String> {
        let path = self.open(slot, name)?;
        let legacy_name = (path == self.legacy_path(slot, name)?).then(|| name.to_owned());
        Ok((path, legacy_name))
    }
    pub fn open_equipment(
        &self,
        persistence: &Persistence,
        slot: u16,
        name: &str,
        player: Player,
    ) -> Result<NamedEquipmentPreset, String> {
        self.open_equipment_with_mode(persistence, slot, name, player, PlacementMode::Strict)
    }
    pub fn open_equipment_with_mode(
        &self,
        persistence: &Persistence,
        slot: u16,
        name: &str,
        player: Player,
        mode: PlacementMode,
    ) -> Result<NamedEquipmentPreset, String> {
        let (path, legacy_name) = self.opened_source(slot, name)?;
        let piece = persistence.open_equipment_for_player_with_mode(&path, slot, player, mode)?;
        let actual =
            crate::persistence::equipment_core(&piece.stored(slot)?.ok_or("empty preset")?)?;
        let occupies_offhand = slot == 4
            && persistence
                .runtime()
                .ok_or("missing runtime catalog")?
                .equipment_occupies_offhand(player, &actual.item);
        Ok(NamedEquipmentPreset {
            piece,
            legacy_name,
            occupies_offhand,
        })
    }
    pub fn open_category(
        &self,
        persistence: &Persistence,
        slot: u16,
        name: &str,
        kind: PresetKind,
    ) -> Result<NamedCategoryPreset, String> {
        let (path, legacy_name) = self.opened_source(slot, name)?;
        let mut opened = persistence.open_category_preset(&path, kind)?;
        opened.name = name.to_owned();
        Ok(NamedCategoryPreset {
            opened,
            legacy_name,
        })
    }
    /// Discover only exact original part-prefixed names. Include malformed
    /// names as candidates so the batch preview can report them as blocked.
    pub fn batch_candidates(&self) -> Result<Vec<(u16, String, PathBuf)>, String> {
        let mut out = Vec::new();
        for row in fs::read_dir(&self.root).map_err(|e| e.to_string())? {
            let path = row.map_err(|e| e.to_string())?.path();
            let Some(stem) = path
                .file_name()
                .and_then(|s| s.to_str())
                .and_then(|s| s.strip_suffix(".json"))
            else {
                continue;
            };
            let Some((slot, name)) = SLOTS.iter().find_map(|(slot, _, prefix)| {
                stem.strip_prefix(&format!("{prefix}_"))
                    .map(|name| (*slot, name.to_owned()))
            }) else {
                continue;
            };
            // A canonical name can begin with a legacy prefix. Only exclude
            // it when payload-aware identity says it is the canonical path.
            if Self::regular(&path).unwrap_or(false) {
                if let Some((id, candidate)) = Self::file_identity(&path) {
                    if self.path(id, &candidate).ok().as_ref() == Some(&path) {
                        continue;
                    }
                }
            }
            if out.len() == 512 {
                return Err(
                    "more than 512 legacy preset candidates; select a smaller directory".into(),
                );
            }
            out.push((slot, name, path));
        }
        out.sort();
        Ok(out)
    }
    fn batch_source(&self, slot: u16, name: &str) -> Result<PathBuf, String> {
        let normalized = safe_name(name)?;
        if normalized != name {
            return Err("invalid legacy preset name: surrounding whitespace".into());
        }
        let target = self.path(slot, name)?;
        if Self::regular(&target)? {
            return Err(EXISTS.into());
        }
        let source = self.legacy_path(slot, name)?;
        if !Self::regular(&source)? || Self::file_identity(&source) != Some((slot, name.to_owned()))
        {
            return Err("legacy source not found or slot changed".into());
        }
        Ok(source)
    }
    fn batch_decode(
        persistence: &Persistence,
        slot: u16,
        source: &Path,
        _player: Player,
    ) -> Result<BatchDraft, String> {
        let kind = match slot {
            100 => Some(PresetKind::Rune),
            101 => Some(PresetKind::Pet),
            102 => Some(PresetKind::Skill),
            _ => None,
        };
        if let Some(kind) = kind {
            Ok(BatchDraft::Category(
                persistence.open_category_preset(source, kind)?.preset,
            ))
        } else {
            let (piece, witness) = persistence.open_equipment_for_preset_migration(source, slot)?;
            Ok(BatchDraft::Equipment(piece, witness))
        }
    }
    fn batch_snapshot(path: &Path, expected: &[u8]) -> Result<(), String> {
        if crate::files::read_regular_bounded(path, 256 * 1024)? != expected {
            return Err("legacy source changed since batch preview".into());
        }
        Ok(())
    }
    /// Dry-run through typed codecs and source-supported joint placement evidence.
    pub fn batch_check(
        &self,
        persistence: &Persistence,
        slot: u16,
        name: &str,
        player: Player,
        expected: &[u8],
    ) -> Result<(), String> {
        let source = self.batch_source(slot, name)?;
        Self::batch_snapshot(&source, expected)?;
        Self::batch_decode(persistence, slot, &source, player)?;
        Self::batch_snapshot(&source, expected)
    }
    /// Explicit migration. A batch can never overwrite an existing canonical
    /// target, including a target created after the preview or during encoding.
    pub fn batch_convert(
        &self,
        persistence: &Persistence,
        slot: u16,
        name: &str,
        player: Player,
        expected: &[u8],
    ) -> Result<(), String> {
        let source = self.batch_source(slot, name)?;
        Self::batch_snapshot(&source, expected)?;
        self.save_migrating_inner(slot, name, true, None, true, |stage| {
            Self::batch_snapshot(&source, expected)?;
            match Self::batch_decode(persistence, slot, &source, player)? {
                BatchDraft::Category(preset) => persistence.save_category_preset(stage, &preset)?,
                BatchDraft::Equipment(piece, witness) => {
                    persistence.save_equipment_for_player(stage, slot, &piece, witness)?
                }
            }
            Self::batch_snapshot(&source, expected)
        })
    }
    pub fn delete(&self, slot: u16, name: &str) -> Result<(), String> {
        fs::remove_file(self.open(slot, name)?).map_err(|e| e.to_string())
    }
    pub fn save(
        &self,
        slot: u16,
        name: &str,
        replace: bool,
        writer: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<(), String> {
        self.save_migrating(slot, name, replace, None, writer)
    }
    /// Same-name migration happens only on successful explicit save. When
    /// renaming, the renderer supplies the exact previously loaded legacy
    /// name after the user confirms retiring that original file.
    pub fn save_migrating(
        &self,
        slot: u16,
        name: &str,
        replace: bool,
        legacy_name: Option<&str>,
        writer: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<(), String> {
        self.save_migrating_inner(slot, name, replace, legacy_name, false, writer)
    }
    fn save_migrating_inner(
        &self,
        slot: u16,
        name: &str,
        replace: bool,
        legacy_name: Option<&str>,
        batch: bool,
        writer: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<(), String> {
        let target = self.path(slot, name)?;
        let name = safe_name(name)?;
        let target_exists = Self::regular(&target)?;
        if batch && target_exists {
            return Err(EXISTS.into());
        }
        if target_exists && Self::file_identity(&target) != Some((slot, name.to_owned())) {
            return Err("preset filename conflicts with an existing legacy file".into());
        }
        let same_legacy = self.legacy_path(slot, name)?;
        let matching_legacy = Self::regular(&same_legacy)?
            && Self::file_identity(&same_legacy) == Some((slot, name.to_owned()));
        // A rename may remove only its explicitly selected dotted source.
        // Never also remove another legacy preset at the destination name.
        let (old, old_name) = if let Some(source) = legacy_name {
            let source = safe_name(source)?;
            if source == name {
                return Err("explicit migration requires a different legacy name".into());
            }
            let old = self.legacy_path(slot, source)?;
            if old == target || matching_legacy {
                return Err(
                    "choose a new preset name that does not conflict with another legacy file"
                        .into(),
                );
            }
            if !Self::regular(&old)? || Self::file_identity(&old) != Some((slot, source.to_owned()))
            {
                return Err("legacy rename source not found or slot changed".into());
            }
            (Some(old), source.to_owned())
        } else if matching_legacy {
            (Some(same_legacy), name.to_owned())
        } else {
            (None, name.to_owned())
        };
        if batch && !matching_legacy {
            return Err("legacy source not found or slot changed".into());
        }
        if !replace && (target_exists || matching_legacy) {
            return Err(EXISTS.into());
        }
        // Preserve the exact old file on cancellation, writer validation
        // error, or failed commit. Capture bytes so a concurrent edit cannot
        // be silently deleted after a lengthy validation/write.
        let old_bytes = old
            .as_ref()
            .map(|path| crate::files::read_regular_bounded(path, 256 * 1024))
            .transpose()?;
        let target_bytes = if target_exists {
            Some(crate::files::read_regular_bounded(&target, 256 * 1024)?)
        } else {
            None
        };
        let (stage, reserved) = StagedFile::reserve(&target, "json")?;
        drop(reserved);
        writer(stage.path())?;
        // Keep the feature-specific identity policy and delegate guarded
        // atomic publication to the same primitive as native Save As.
        let destination = if let Some(bytes) = &target_bytes {
            if !Self::regular(&target)?
                || Self::file_identity(&target) != Some((slot, name.to_owned()))
            {
                return Err("preset destination changed during save".into());
            }
            Destination::Matching {
                bytes,
                limit: 256 * 1024,
            }
        } else {
            Destination::Absent
        };
        stage
            .publish(&target, destination)
            .map_err(|error| match error {
                PublishError::Exists => EXISTS.into(),
                PublishError::Changed => "preset destination changed during save".into(),
                PublishError::Io(message) => message,
            })?;
        // Only after the new version is committed and synced at its final
        // name, retire the exact matching legacy source. Cleanup failures explicitly
        // report the already-committed new preset instead of claiming rollback.
        if let (Some(old), Some(bytes)) = (old, old_bytes) {
            let cleanup = || -> Result<(), String> {
                // The existing writer syncs contents of its temporary output;
                // sync the newly committed file itself before deleting source.
                fs::OpenOptions::new()
                    .write(true)
                    .open(&target)
                    .and_then(|file| file.sync_all())
                    .map_err(|e| e.to_string())?;
                #[cfg(unix)]
                fs::File::open(&self.root)
                    .and_then(|dir| dir.sync_all())
                    .map_err(|e| e.to_string())?;
                if !Self::regular(&old)? {
                    return Ok(());
                }
                if Self::file_identity(&old) != Some((slot, old_name))
                    || crate::files::read_regular_bounded(&old, 256 * 1024)? != bytes
                {
                    return Err("legacy source changed during save".into());
                }
                fs::remove_file(&old).map_err(|e| e.to_string())
            };
            cleanup()
                .map_err(|error| format!("new preset saved; legacy file retained: {error}"))?;
        }
        Ok(())
    }
}
enum BatchDraft {
    Equipment(EquipmentDraft, Player),
    Category(CategoryPresetDraft),
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scopes_legacy_names_and_preserves_duplicate() {
        let dir = crate::files::test_dir("preset-store");
        let s = PresetStore::new(&dir).unwrap();
        fs::write(dir.join("頭上_舊版.json"), "old").unwrap();
        fs::write(dir.join("鎧甲_別的.json"), "other").unwrap();
        fs::write(dir.join("其他.armor.json"), "other").unwrap();
        assert_eq!(s.list(10).unwrap(), vec!["舊版"]);
        assert!(s.open(2, "舊版").is_err());
        assert!(s.save(10, "../逃逸", false, |_| Ok(())).is_err());
        assert!(s.save(10, "name.with.dot", false, |_| Ok(())).is_err());
        fs::write(
            dir.join("鎧甲_old.headgear_upper.json"),
            r#"{"equip":"legacy"}"#,
        )
        .unwrap();
        assert!(!s.list(10).unwrap().contains(&"鎧甲_old".to_owned()));
        assert!(s
            .list(2)
            .unwrap()
            .contains(&"old.headgear_upper".to_owned()));
        assert!(s.open(10, "鎧甲_old").is_err());
        assert!(s.save(10, "鎧甲_old", true, |_| Ok(())).is_err());
        assert!(s.open(2, "old.headgear_upper").is_ok());
        assert_eq!(
            s.save(10, "舊版", false, |p| fs::write(p, "new")
                .map_err(|e| e.to_string()))
                .unwrap_err(),
            EXISTS
        );
        assert_eq!(
            fs::read_to_string(s.open(10, "舊版").unwrap()).unwrap(),
            "old"
        );
        s.save(10, "舊版", true, |p| {
            fs::write(p, "new").map_err(|e| e.to_string())
        })
        .unwrap();
        assert_eq!(
            s.open(10, "舊版").unwrap().file_name().unwrap(),
            "舊版.headgear_upper.json"
        );
        assert!(!dir.join("頭上_舊版.json").exists());
        assert_eq!(
            fs::read_to_string(dir.join("舊版.headgear_upper.json")).unwrap(),
            "new"
        );
        s.save(10, "123", false, |p| {
            fs::write(p, "stable").map_err(|e| e.to_string())
        })
        .unwrap();
        assert!(dir.join("123.headgear_upper.json").is_file());
        assert!(!dir.join("頭上_123.json").exists());
        s.delete(10, "123").unwrap();
        s.save(10, "新檔", false, |p| {
            fs::write(p, "stable").map_err(|e| e.to_string())
        })
        .unwrap();
        assert_eq!(s.list(10).unwrap().len(), 2);
        s.delete(10, "新檔").unwrap();
        assert_eq!(s.list(10).unwrap(), vec!["舊版"]);
        s.delete(10, "舊版").unwrap();
        assert!(!dir.join("舊版.headgear_upper.json").exists());
        assert!(s.open(10, "舊版").is_err());
        for (slot, code, _) in SLOTS {
            s.save(slot, "test", false, |p| {
                fs::write(p, "stable").map_err(|e| e.to_string())
            })
            .unwrap();
            assert!(dir.join(format!("test.{code}.json")).is_file());
            assert!(s.list(slot).unwrap().contains(&"test".to_owned()));
        }
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn save_migrates_only_exact_slot_and_preserves_source_on_failure() {
        let dir = crate::files::test_dir("preset-migrate");
        let s = PresetStore::new(&dir).unwrap();
        let old = dir.join("頭上_預設.json");
        let other = dir.join("鎧甲_預設.json");
        fs::write(&old, "old").unwrap();
        fs::write(&other, "other").unwrap();
        // The store returns an absolute canonical path. Windows TEMP can
        // use an 8.3 alias and omit the extended-length prefix.
        assert_eq!(s.open(10, "預設").unwrap(), old.canonicalize().unwrap());
        assert_eq!(s.list(10).unwrap(), vec!["預設"]);
        assert_eq!(fs::read_to_string(&old).unwrap(), "old");
        assert_eq!(
            s.save(10, "預設", false, |_| panic!("must not write"))
                .unwrap_err(),
            EXISTS
        );
        assert!(s
            .save(10, "預設", true, |_| Err("validation failed".into()))
            .is_err());
        assert_eq!(fs::read_to_string(&old).unwrap(), "old");
        assert!(!dir.join("預設.headgear_upper.json").exists());
        s.save(10, "預設", true, |p| {
            fs::write(p, "new").map_err(|e| e.to_string())
        })
        .unwrap();
        assert!(!old.exists());
        assert_eq!(fs::read_to_string(&other).unwrap(), "other");
        assert_eq!(
            fs::read_to_string(s.open(10, "預設").unwrap()).unwrap(),
            "new"
        );
        // A reintroduced legacy duplicate is removed only after canonical overwrite.
        fs::write(&old, "old again").unwrap();
        s.save(10, "預設", true, |p| {
            fs::write(p, "newer").map_err(|e| e.to_string())
        })
        .unwrap();
        assert!(!old.exists());
        let renamed = dir.join("頭上_renameable.json");
        fs::write(&renamed, "old name").unwrap();
        s.save_migrating(10, "renamed", false, Some("renameable"), |p| {
            fs::write(p, "renamed file").map_err(|e| e.to_string())
        })
        .unwrap();
        assert!(!renamed.exists() && dir.join("renamed.headgear_upper.json").exists());
        let dot = dir.join("頭上_a.v1.json");
        fs::write(&dot, "dotted").unwrap();
        assert!(s
            .save(10, "a.v1", true, |_| panic!("invalid name"))
            .is_err());
        assert!(dot.exists());
        assert!(s
            .save_migrating(10, "other", false, Some("a.v1"), |_| Err("bad".into()))
            .is_err());
        assert!(dot.exists());
        s.save_migrating(10, "av1", false, Some("a.v1"), |p| {
            fs::write(p, "new dot").map_err(|e| e.to_string())
        })
        .unwrap();
        assert!(!dot.exists() && dir.join("av1.headgear_upper.json").exists());
        // Concurrent source changes after validation must not be silently removed.
        fs::write(&old, "old").unwrap();
        let err = s
            .save(10, "預設", true, |p| {
                fs::write(&old, "changed externally").map_err(|e| e.to_string())?;
                fs::write(p, "committed").map_err(|e| e.to_string())
            })
            .unwrap_err();
        assert!(err.contains("new preset saved; legacy file retained"));
        assert_eq!(fs::read_to_string(&old).unwrap(), "changed externally");
        assert_eq!(
            fs::read_to_string(s.open(10, "預設").unwrap()).unwrap(),
            "committed"
        );
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn canonical_overwrite_rejects_external_target_edit() {
        let dir = crate::files::test_dir("preset-target-edited");
        let store = PresetStore::new(&dir).unwrap();
        let target = dir.join("existing.headgear_upper.json");
        let legacy = dir.join("頭上_existing.json");
        fs::write(&target, "original").unwrap();
        fs::write(&legacy, "legacy").unwrap();
        let err = store
            .save(10, "existing", true, |stage| {
                fs::write(&target, "external edit").unwrap();
                fs::write(stage, "new").unwrap();
                Ok(())
            })
            .unwrap_err();
        assert!(err.contains("destination changed"));
        assert_eq!(fs::read_to_string(&target).unwrap(), "external edit");
        assert_eq!(fs::read_to_string(&legacy).unwrap(), "legacy");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn batch_discovery_is_read_only_and_commit_cannot_clobber() {
        let dir = crate::files::test_dir("preset-batch");
        let old = dir.join("頭上_legacy.json");
        let dotted = dir.join("鎧甲_a.v1.json");
        let canonical = dir.join("existing.armor.json");
        let target = dir.join("legacy.headgear_upper.json");
        fs::write(&old, "source").unwrap();
        fs::write(&dotted, "dotted").unwrap();
        fs::write(&canonical, "canonical").unwrap();
        let store = PresetStore::existing(&dir).unwrap();
        assert_eq!(
            store.batch_candidates().unwrap(),
            vec![
                (2, "a.v1".into(), dotted.canonicalize().unwrap()),
                (10, "legacy".into(), old.canonicalize().unwrap()),
            ]
        );
        assert_eq!(fs::read_to_string(&old).unwrap(), "source");
        assert!(store.batch_source(2, "a.v1").is_err());
        assert!(store.batch_source(10, "legacy").is_ok());
        assert!(PresetStore::existing(&dir.join("missing")).is_err());
        assert!(!dir.join("missing").exists());
        assert!(PresetStore::batch_snapshot(&old, b"changed").is_err());
        assert!(store
            .save_migrating_inner(10, "legacy", true, None, true, |stage| {
                fs::write(&target, "race winner").unwrap();
                fs::write(stage, "new").unwrap();
                Ok(())
            })
            .is_err());
        assert_eq!(fs::read_to_string(&target).unwrap(), "race winner");
        assert_eq!(fs::read_to_string(&old).unwrap(), "source");
        assert_eq!(store.batch_source(10, "legacy").unwrap_err(), EXISTS);
        assert_eq!(
            store
                .save_migrating_inner(10, "legacy", true, None, true, |_| panic!(
                    "collision must not encode"
                ))
                .unwrap_err(),
            EXISTS
        );
        fs::remove_file(&target).unwrap();
        store
            .save_migrating_inner(10, "legacy", true, None, true, |stage| {
                fs::write(stage, "new").unwrap();
                Ok(())
            })
            .unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "new");
        assert!(!old.exists());
        assert_eq!(fs::read_to_string(&dotted).unwrap(), "dotted");
        assert_eq!(fs::read_to_string(&canonical).unwrap(), "canonical");
        fs::remove_dir_all(dir).unwrap();
    }
}
