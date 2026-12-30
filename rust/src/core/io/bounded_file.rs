//! Shared native regular-file read bound; source-specific authority stays with callers.
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

pub fn read_regular_bounded(path: &Path, max_bytes: u64) -> Result<Vec<u8>, String> {
    let metadata = fs::symlink_metadata(path).map_err(|e| format!("file metadata: {e}"))?;
    if !metadata.file_type().is_file() {
        return Err("regular file required".into());
    }
    if metadata.len() > max_bytes {
        return Err("file exceeds size limit".into());
    }
    let file = File::open(path).map_err(|e| format!("file open: {e}"))?;
    let metadata = file
        .metadata()
        .map_err(|e| format!("opened metadata: {e}"))?;
    if !metadata.is_file() {
        return Err("opened file is not regular".into());
    }
    if metadata.len() > max_bytes {
        return Err("file exceeds size limit".into());
    }
    read_open_bounded(file, max_bytes, metadata.len())
}

/// Read a previously validated open regular file. Callers of this lower-level
/// helper retain responsibility for path containment, identity and metadata.
pub(super) fn read_open_bounded(
    file: File,
    max_bytes: u64,
    initial_len: u64,
) -> Result<Vec<u8>, String> {
    // A file can grow after metadata inspection. Enforce the limit on actual bytes.
    let mut bytes = Vec::with_capacity(initial_len.min(max_bytes) as usize);
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| format!("file read: {e}"))?;
    if bytes.len() as u64 > max_bytes {
        return Err("file exceeds size limit".into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_and_regular_file_policy() {
        let dir = std::env::temp_dir().join(format!("ro-bounded-io-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("data");
        std::fs::write(&file, b"1234").unwrap();
        assert_eq!(read_regular_bounded(&file, 4).unwrap(), b"1234");
        assert!(read_regular_bounded(&file, 3).unwrap_err().contains("size"));
        assert!(read_regular_bounded(&dir, 4096).is_err());
        assert!(read_open_bounded(File::open(&file).unwrap(), 3, 0)
            .unwrap_err()
            .contains("size"));
        #[cfg(unix)]
        {
            let link = dir.join("link");
            std::os::unix::fs::symlink(&file, &link).unwrap();
            assert!(read_regular_bounded(&link, 4).is_err());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
