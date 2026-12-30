//! Local input constraints for native chooser results; never an IPC path API.
pub(crate) use ro_core::core::io::bounded_file::read_regular_bounded;
use std::path::Path;
#[cfg(test)]
pub(crate) fn test_dir(label: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "ro-host-test-{}-{label}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir(&path).unwrap();
    path
}

/// Read an optional application-owned JSON file. Only absence is optional;
/// malformed data, invalid file types and limit failures remain errors.
pub(crate) fn read_optional_json<T: serde::de::DeserializeOwned>(
    path: &Path,
    limit: usize,
) -> Result<Option<T>, String> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
        Ok(_) => {}
    }
    serde_json::from_slice(&read_regular_bounded(path, limit as u64)?)
        .map(Some)
        .map_err(|e| e.to_string())
}

/// Atomically replace application-owned JSON using its caller's own limit.
/// Snapshot schema, version validation and locking stay with the feature.
pub(crate) fn write_application_json<T: serde::Serialize>(
    path: &Path,
    value: &T,
    limit: usize,
) -> Result<(), String> {
    let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    crate::persistence::write_selected(path, &["json"], &bytes, limit)
}

#[cfg(test)]
mod json_tests {
    use super::*;

    #[test]
    fn application_json_distinguishes_absence_corruption_and_limits() {
        let root = test_dir("application-json");
        let path = root.join("state/baseline.json");
        assert_eq!(read_optional_json::<u64>(&path, 64).unwrap(), None);
        write_application_json(&path, &u64::MAX, 64).unwrap();
        assert_eq!(
            read_optional_json::<u64>(&path, 64).unwrap(),
            Some(u64::MAX)
        );
        assert!(read_optional_json::<u64>(&path, 1).is_err());
        assert!(write_application_json(&path, &1234u64, 1).is_err());
        assert_eq!(
            read_optional_json::<u64>(&path, 64).unwrap(),
            Some(u64::MAX)
        );
        std::fs::write(&path, b"invalid").unwrap();
        assert!(read_optional_json::<u64>(&path, 64).is_err());
        assert!(read_optional_json::<u64>(&root.join("state"), 64).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
