//! Application-owned, optional local assets. The caller supplies the trusted
//! native data root/executable; file contents are read only through bounded IO.
use crate::{files::read_regular_bounded, io_paths};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const SKILL_ICON_MAX_BYTES: u64 = 64 * 1024;
const NOTICES_LIMIT: u64 = 8 * 1024 * 1024;

pub fn skill_icon_directory(data: &Path) -> Option<PathBuf> {
    let path = io_paths::skill_icon_directory(data);
    if !fs::symlink_metadata(&path).ok()?.file_type().is_dir() {
        return None;
    }
    let resolved = fs::canonicalize(&path).ok()?;
    (resolved.parent() == Some(data) && resolved.file_name()?.to_str()? == io_paths::SKILL_ICON_DIR)
        .then_some(resolved)
}

/// Read one canonical numeric asset. The PNG consumer separately validates
/// the encoded format and image dimensions; arbitrary paths are not accepted.
pub fn skill_icon_bytes(directory: &Path, id: u32) -> Option<Vec<u8>> {
    if id == 0 {
        return None;
    }
    let path = io_paths::skill_icon_path(directory, id);
    if !fs::symlink_metadata(&path).ok()?.file_type().is_file() {
        return None;
    }
    let resolved = fs::canonicalize(&path).ok()?;
    if resolved.parent() != Some(directory) || resolved.file_name() != path.file_name() {
        return None;
    }
    read_regular_bounded(&resolved, SKILL_ICON_MAX_BYTES).ok()
}

pub fn third_party_notices(executable: &Path) -> Result<Option<String>, String> {
    let path = io_paths::third_party_notices(executable)?;
    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
        Ok(_) => {}
    }
    let bytes = read_regular_bounded(&path, NOTICES_LIMIT)?;
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skill_icon_bytes_are_bounded_and_canonical() {
        let root = crate::files::test_dir("local-assets")
            .canonicalize()
            .unwrap();
        assert!(skill_icon_directory(&root).is_none());
        let directory = io_paths::skill_icon_directory(&root);
        fs::create_dir(&directory).unwrap();
        assert_eq!(skill_icon_directory(&root), Some(directory.clone()));
        fs::write(io_paths::skill_icon_path(&directory, 1), [1, 2, 3]).unwrap();
        fs::write(
            io_paths::skill_icon_path(&directory, 2),
            vec![0; SKILL_ICON_MAX_BYTES as usize + 1],
        )
        .unwrap();
        assert_eq!(skill_icon_bytes(&directory, 1), Some(vec![1, 2, 3]));
        assert!(skill_icon_bytes(&directory, 0).is_none());
        assert!(skill_icon_bytes(&directory, 2).is_none());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(
                io_paths::skill_icon_path(&directory, 1),
                io_paths::skill_icon_path(&directory, 3),
            )
            .unwrap();
            assert!(skill_icon_bytes(&directory, 3).is_none());
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn packaged_notices_are_optional_bounded_utf8() {
        let root = crate::files::test_dir("notices");
        let exe = root.join("app.exe");
        assert_eq!(third_party_notices(&exe).unwrap(), None);
        let path = io_paths::third_party_notices(&exe).unwrap();
        fs::write(&path, "可讀授權").unwrap();
        assert_eq!(
            third_party_notices(&exe).unwrap().as_deref(),
            Some("可讀授權")
        );
        fs::write(&path, [0xff]).unwrap();
        assert!(third_party_notices(&exe).is_err());
        fs::File::create(&path)
            .unwrap()
            .set_len(NOTICES_LIMIT + 1)
            .unwrap();
        assert!(third_party_notices(&exe).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
