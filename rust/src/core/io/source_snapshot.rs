//! Capture the fixed official source inputs once for all runtime readers.
//! Optional/unavailable files remain explicit; the caller decides which
//! catalog is required. No renderer paths, Lua execution or temporary disk copy.
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File, Metadata},
    io::Read,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// Stable local monster snapshot layout shared by import, capture and desktop IO.
pub const MONSTER_SNAPSHOT_DIR: &str = "monster";
pub fn monster_snapshot_directory(root: &Path) -> PathBuf {
    root.join(MONSTER_SNAPSHOT_DIR)
}
pub fn monster_snapshot_path(directory: &Path, id: u32) -> PathBuf {
    directory.join(format!("{id}.json"))
}

pub const OFFICIAL_FILES: &str = include_str!("../../../data/official-inputs.txt");
const FILE_LIMIT: u64 = 64 * 1024 * 1024;
const MONSTER_LIMIT: u64 = 1024 * 1024;
const TOTAL_LIMIT: u64 = 256 * 1024 * 1024;

#[derive(Debug)]
enum Captured {
    Missing,
    Invalid(String),
    Ready(Vec<u8>, Stamp),
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: Option<SystemTime>,
}
impl Stamp {
    fn new(meta: &Metadata) -> Self {
        Self {
            len: meta.len(),
            modified: meta.modified().ok(),
        }
    }
}

/// A bounded, immutable source bundle shared during startup. Bytes are
/// released once parsers have built their in-memory catalogs.
pub struct SourceSnapshot {
    files: BTreeMap<String, Captured>,
    monsters: BTreeMap<u32, Captured>,
    fingerprint: String,
}

impl SourceSnapshot {
    pub fn capture(directory: &Path) -> Result<Self, String> {
        if !fs::symlink_metadata(directory)
            .map_err(|e| e.to_string())?
            .file_type()
            .is_dir()
        {
            return Err("selected regular data directory required".into());
        }
        let root = directory.canonicalize().map_err(|e| e.to_string())?;
        let mut total = 0u64;
        let mut files = BTreeMap::<String, Captured>::new();
        for name in OFFICIAL_FILES
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if !safe_name(name) || files.contains_key(name) {
                return Err("invalid official source manifest".into());
            }
            files.insert(
                name.into(),
                capture_file(&root, name, FILE_LIMIT, &mut total)?,
            );
        }
        let mut monsters = BTreeMap::new();
        let monster_dir = monster_snapshot_directory(&root);
        match fs::symlink_metadata(&monster_dir) {
            Ok(meta)
                if meta.file_type().is_dir()
                    && monster_dir.canonicalize().ok().as_deref()
                        == Some(monster_dir.as_path()) =>
            {
                for (index, entry) in fs::read_dir(&monster_dir)
                    .map_err(|e| e.to_string())?
                    .enumerate()
                {
                    if index >= 1024 {
                        return Err("monster snapshot directory exceeds bounds".into());
                    }
                    let entry = entry.map_err(|e| e.to_string())?;
                    let file = entry.file_name();
                    let Some(name) = file.to_str() else {
                        continue;
                    };
                    let Some(stem) = name.strip_suffix(".json") else {
                        continue;
                    };
                    let Ok(id) = stem.parse::<u32>() else {
                        continue;
                    };
                    if id == 0 || id.to_string() != stem {
                        continue;
                    }
                    monsters.insert(
                        id,
                        capture_file(&monster_dir, name, MONSTER_LIMIT, &mut total)?,
                    );
                }
            }
            Ok(_) => return Err("monster snapshot directory must be regular and local".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
        // Reject changes observed after capturing the first file, instead of
        // silently constructing mixed generations. The future updater can
        // additionally swap complete verified directories atomically.
        for (name, captured) in &files {
            verify_unchanged(root.join(name), captured)?;
        }
        for (&id, captured) in &monsters {
            verify_unchanged(monster_snapshot_path(&monster_dir, id), captured)?;
        }
        let mut digest = Sha256::new();
        for (name, captured) in &files {
            hash_file(&mut digest, name, captured);
        }
        for (id, captured) in &monsters {
            hash_file(
                &mut digest,
                &format!("{MONSTER_SNAPSHOT_DIR}/{id}.json"),
                captured,
            );
        }
        let fingerprint = digest
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        Ok(Self {
            files,
            monsters,
            fingerprint,
        })
    }

    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    pub fn bytes(&self, name: &str) -> Result<&[u8], String> {
        self.optional_bytes(name)?
            .ok_or_else(|| format!("{name}: source missing"))
    }

    pub fn optional_bytes(&self, name: &str) -> Result<Option<&[u8]>, String> {
        match self.files.get(name) {
            Some(Captured::Ready(bytes, _)) => Ok(Some(bytes)),
            Some(Captured::Missing) => Ok(None),
            Some(Captured::Invalid(reason)) => Err(reason.clone()),
            None => Err(format!("{name}: not in official source manifest")),
        }
    }

    pub fn text(&self, name: &str) -> Result<&str, String> {
        std::str::from_utf8(self.bytes(name)?).map_err(|e| format!("{name}: {e}"))
    }

    pub fn optional_text(&self, name: &str) -> Result<Option<&str>, String> {
        self.optional_bytes(name)?
            .map(|bytes| std::str::from_utf8(bytes).map_err(|e| format!("{name}: {e}")))
            .transpose()
    }

    pub(crate) fn monster_files(&self) -> impl Iterator<Item = (u32, Result<&[u8], String>)> {
        self.monsters.iter().map(|(&id, captured)| {
            let value = match captured {
                Captured::Ready(bytes, _) => Ok(bytes.as_slice()),
                Captured::Invalid(reason) => Err(reason.clone()),
                Captured::Missing => Err("monster snapshot file disappeared".into()),
            };
            (id, value)
        })
    }
}

fn safe_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':'])
}
fn capture_file(root: &Path, name: &str, limit: u64, total: &mut u64) -> Result<Captured, String> {
    let path = root.join(name);
    let meta = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Captured::Missing),
        Err(e) => return Ok(Captured::Invalid(format!("{name}: {e}"))),
    };
    if !meta.file_type().is_file()
        || meta.len() > limit
        || path.canonicalize().ok().as_deref() != Some(path.as_path())
    {
        return Ok(Captured::Invalid(format!(
            "{name}: regular bounded source file required"
        )));
    }
    if meta.len() > TOTAL_LIMIT.saturating_sub(*total) {
        return Err("official source snapshot exceeds total bound".into());
    }
    let file = File::open(&path).map_err(|e| format!("{name}: {e}"))?;
    let stamp = Stamp::new(&meta);
    let opened = file.metadata().map_err(|e| e.to_string())?;
    if !opened.is_file() || Stamp::new(&opened) != stamp {
        return Err(format!("{name}: source changed during capture"));
    }
    let bound = limit.min(TOTAL_LIMIT - *total);
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(bound + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{name}: {e}"))?;
    if bytes.len() as u64 != stamp.len || bytes.len() as u64 > bound {
        return Err(format!("{name}: source changed or exceeded bound"));
    }
    *total += bytes.len() as u64;
    Ok(Captured::Ready(bytes, stamp))
}
fn verify_unchanged(path: PathBuf, captured: &Captured) -> Result<(), String> {
    match captured {
        Captured::Ready(_, stamp) => {
            let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
            if !meta.file_type().is_file() || &Stamp::new(&meta) != stamp {
                return Err(format!(
                    "{}: source changed during snapshot",
                    path.display()
                ));
            }
        }
        Captured::Missing => {
            if !matches!(fs::symlink_metadata(&path), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
            {
                return Err(format!(
                    "{}: source appeared during snapshot",
                    path.display()
                ));
            }
        }
        Captured::Invalid(_) => {}
    }
    Ok(())
}
fn hash_file(digest: &mut Sha256, name: &str, captured: &Captured) {
    digest.update((name.len() as u64).to_le_bytes());
    digest.update(name.as_bytes());
    match captured {
        Captured::Ready(bytes, _) => {
            digest.update([1]);
            digest.update((bytes.len() as u64).to_le_bytes());
            digest.update(bytes);
        }
        Captured::Missing => digest.update([0]),
        Captured::Invalid(_) => digest.update([2]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn immutable_bytes_fingerprint_missing_and_reparse_boundary() {
        let dir = std::env::temp_dir().join(format!(
            "ro-source-snapshot-{}-{:?}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("iteminfo_new.lua");
        std::fs::write(&path, b"before").unwrap();
        let first = SourceSnapshot::capture(&dir).unwrap();
        assert_eq!(first.text("iteminfo_new.lua").unwrap(), "before");
        assert!(first.optional_bytes("skillneme.csv").unwrap().is_none());
        assert!(first.bytes("../outside").is_err());
        std::fs::write(&path, b"after").unwrap();
        let second = SourceSnapshot::capture(&dir).unwrap();
        assert_eq!(first.text("iteminfo_new.lua").unwrap(), "before");
        assert_eq!(second.text("iteminfo_new.lua").unwrap(), "after");
        assert_ne!(first.fingerprint(), second.fingerprint());
        #[cfg(unix)]
        {
            std::fs::remove_file(&path).unwrap();
            std::os::unix::fs::symlink("/dev/null", &path).unwrap();
            assert!(SourceSnapshot::capture(&dir)
                .unwrap()
                .bytes("iteminfo_new.lua")
                .is_err());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
