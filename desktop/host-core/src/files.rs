//! Local input constraints for native chooser results; never an IPC path API.
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

pub(crate) fn read_regular_bounded(path: &Path, max_bytes: u64) -> Result<Vec<u8>, String> {
    let metadata = fs::symlink_metadata(path).map_err(|e| format!("file metadata: {e}"))?;
    if !metadata.file_type().is_file() || metadata.len() > max_bytes {
        return Err("regular bounded file required".into());
    }
    let file = File::open(path).map_err(|e| format!("file open: {e}"))?;
    let metadata = file
        .metadata()
        .map_err(|e| format!("opened metadata: {e}"))?;
    if !metadata.is_file() || metadata.len() > max_bytes {
        return Err("opened file exceeds input bounds".into());
    }
    // A file can grow after metadata inspection. Enforce the limit on actual bytes.
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(max_bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("file read: {e}"))?;
    if bytes.len() as u64 > max_bytes {
        return Err("file exceeds input bounds".into());
    }
    Ok(bytes)
}
#[cfg(test)]
pub(crate) fn test_dir(label: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "ro-host-test-{}-{label}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).unwrap();
    path
}
