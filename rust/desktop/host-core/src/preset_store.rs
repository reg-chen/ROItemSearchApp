//! Portable, part-scoped preset directory. IPC accepts names, never paths.
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
pub const EXISTS: &str = "preset already exists";
static NEXT: AtomicU64 = AtomicU64::new(0);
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
fn linked(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    false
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
        let m = fs::symlink_metadata(root).map_err(|e| e.to_string())?;
        if linked(&m) || !m.is_dir() {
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
            Ok(m) if !linked(&m) && m.is_file() => Ok(true),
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
        let target = self.path(slot, name)?;
        let name = safe_name(name)?;
        if Self::regular(&target)? && Self::file_identity(&target) != Some((slot, name.to_owned()))
        {
            return Err("preset filename conflicts with an existing legacy file".into());
        }
        if !replace && self.open(slot, name).is_ok() {
            return Err(EXISTS.into());
        }
        // Even when a legacy name is replaced, write only the stable target.
        // Existing legacy files are preserved; canonical files take precedence.
        let stage = self.root.join(format!(
            ".ro-preset-stage-{}-{}.json",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&stage)
            .map_err(|e| e.to_string())?;
        let guard = Remove(stage.clone());
        writer(&stage)?;
        if replace {
            Self::regular(&target)?;
            fs::rename(&stage, &target).map_err(|e| e.to_string())?;
        } else {
            fs::hard_link(&stage, &target).map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    EXISTS.into()
                } else {
                    format!("cannot create a new preset safely on this filesystem: {e}")
                }
            })?;
        }
        drop(guard);
        Ok(())
    }
}
struct Remove(PathBuf);
impl Drop for Remove {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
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
        assert_eq!(
            fs::read_to_string(dir.join("頭上_舊版.json")).unwrap(),
            "old"
        );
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
        assert_eq!(
            s.open(10, "舊版").unwrap().file_name().unwrap(),
            "頭上_舊版.json"
        );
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
}
