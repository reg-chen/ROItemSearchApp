//! Portable, part-scoped preset directory. IPC accepts names, never paths.
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
pub const EXISTS: &str = "preset already exists";
static NEXT: AtomicU64 = AtomicU64::new(0);
fn part(slot: u16) -> Result<&'static str, String> {
    Ok(match slot {
        10 => "頭上",
        11 => "頭中",
        12 => "頭下",
        2 => "鎧甲",
        4 => "右手(武器)",
        110 => "投擲物品",
        3 => "左手(盾牌)",
        5 => "披肩",
        6 => "鞋子",
        7 => "飾品右",
        8 => "飾品左",
        30 => "影子鎧甲",
        31 => "影子手套",
        32 => "影子盾牌",
        33 => "影子鞋子",
        34 => "影子耳環右",
        35 => "影子墬子左",
        41 => "服飾頭上",
        42 => "服飾頭中",
        43 => "服飾頭下",
        44 => "服飾斗篷",
        100 => "符文石碑",
        101 => "寵物蛋",
        102 => "技能",
        _ => return Err("unsupported preset slot".into()),
    })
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
        let part = part(slot)?;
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
    pub fn list(&self, slot: u16) -> Result<Vec<String>, String> {
        let prefix = format!("{}_", part(slot)?);
        let mut names = Vec::new();
        for row in fs::read_dir(&self.root).map_err(|e| e.to_string())? {
            let row = row.map_err(|e| e.to_string())?;
            let filename = row.file_name();
            let Some(name) = filename
                .to_str()
                .and_then(|s| s.strip_prefix(&prefix))
                .and_then(|s| s.strip_suffix(".json"))
            else {
                continue;
            };
            if safe_name(name).is_ok_and(|s| s == name)
                && Self::regular(&row.path()).unwrap_or(false)
            {
                names.push(name.to_owned())
            }
        }
        names.sort();
        Ok(names)
    }
    pub fn open(&self, slot: u16, name: &str) -> Result<PathBuf, String> {
        let p = self.path(slot, name)?;
        if !Self::regular(&p)? {
            return Err("preset not found".into());
        }
        Ok(p)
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
        if Self::regular(&target)? && !replace {
            return Err(EXISTS.into());
        }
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
        assert_eq!(s.list(10).unwrap(), vec!["舊版"]);
        assert!(s.open(2, "舊版").is_err());
        assert!(s.save(10, "../逃逸", false, |_| Ok(())).is_err());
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
        s.save(10, "新檔", false, |p| {
            fs::write(p, "stable").map_err(|e| e.to_string())
        })
        .unwrap();
        assert_eq!(s.list(10).unwrap().len(), 2);
        s.delete(10, "新檔").unwrap();
        assert_eq!(s.list(10).unwrap(), vec!["舊版"]);
        fs::remove_dir_all(dir).unwrap();
    }
}
