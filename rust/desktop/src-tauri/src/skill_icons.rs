//! Read-only, optional user-supplied local skill bitmaps. Never fetch or execute.
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const MAX_BYTES: u64 = 64 * 1024;
const MAX_DIM: u32 = 256;

pub fn directory(data: &Path) -> Option<PathBuf> {
    let path = data.join("skill-icons");
    if !fs::symlink_metadata(&path).ok()?.file_type().is_dir() {
        return None;
    }
    let resolved = fs::canonicalize(&path).ok()?;
    (resolved.parent() == Some(data) && resolved.file_name()?.to_str()? == "skill-icons")
        .then_some(resolved)
}

pub fn read(directory: &Path, id: u32) -> Option<Vec<u8>> {
    if id == 0 {
        return None;
    }
    let name = format!("{id}.png");
    let path = directory.join(&name);
    let metadata = fs::symlink_metadata(&path).ok()?;
    if !metadata.file_type().is_file() || metadata.len() > MAX_BYTES {
        return None;
    }
    let resolved = fs::canonicalize(&path).ok()?;
    if resolved.parent() != Some(directory) || resolved.file_name()?.to_str()? != name {
        return None;
    }
    let file = fs::File::open(resolved).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > MAX_BYTES {
        return None;
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= MAX_BYTES && bounded_png(&bytes)).then_some(bytes)
}

fn bounded_png(bytes: &[u8]) -> bool {
    if bytes.len() < 45 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return false;
    }
    let mut pos = 8usize;
    let mut image = false;
    let mut first = true;
    while let Some(header) = bytes.get(pos..pos + 8) {
        let len = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
        let kind = &header[4..8];
        let Some(end) = pos.checked_add(12).and_then(|i| i.checked_add(len)) else {
            return false;
        };
        if end > bytes.len() {
            return false;
        }
        if first {
            if kind != b"IHDR" || len != 13 {
                return false;
            }
            let width = u32::from_be_bytes(bytes[pos + 8..pos + 12].try_into().unwrap());
            let height = u32::from_be_bytes(bytes[pos + 12..pos + 16].try_into().unwrap());
            if !(1..=MAX_DIM).contains(&width) || !(1..=MAX_DIM).contains(&height) {
                return false;
            }
            first = false;
        } else if kind == b"IHDR" {
            return false;
        }
        if kind == b"IDAT" && len > 0 {
            image = true;
        }
        if kind == b"IEND" {
            return len == 0 && image && end == bytes.len();
        }
        pos = end;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    // A tiny valid PNG created for tests, no game artwork.
    const PNG: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 4,
        0, 0, 0, 181, 28, 12, 2, 0, 0, 0, 11, 73, 68, 65, 84, 120, 218, 99, 252, 255, 31, 0, 3, 3,
        2, 0, 238, 254, 95, 67, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    #[test]
    fn png_bounds_and_no_trailing_data() {
        assert!(bounded_png(PNG));
        let mut bad = PNG.to_vec();
        bad[16..20].copy_from_slice(&257u32.to_be_bytes());
        assert!(!bounded_png(&bad));
        assert!(!bounded_png(&PNG[..50]));
        let mut bad = PNG.to_vec();
        bad.push(0);
        assert!(!bounded_png(&bad));
    }
    #[test]
    fn only_numeric_file_in_canonical_local_directory() {
        let base = std::env::temp_dir().join(format!("ro-skill-icon-test-{}", std::process::id()));
        fs::create_dir_all(base.join("skill-icons")).unwrap();
        let base = fs::canonicalize(base).unwrap();
        let dir = directory(&base).unwrap();
        fs::write(dir.join("123.png"), PNG).unwrap();
        fs::write(dir.join("124.png"), b"not PNG").unwrap();
        assert_eq!(read(&dir, 123).as_deref(), Some(PNG));
        assert!(read(&dir, 124).is_none());
        assert!(read(&dir, 125).is_none());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("123.png"), dir.join("126.png")).unwrap();
            assert!(read(&dir, 126).is_none());
        }
        fs::remove_dir_all(base).unwrap();
    }
}
