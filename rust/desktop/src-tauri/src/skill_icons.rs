//! Read-only, optional user-supplied local skill bitmaps. Never fetch or execute.
use ro_host_core::local_assets::{skill_icon_bytes, SKILL_ICON_MAX_BYTES};
use std::path::Path;

pub use ro_host_core::local_assets::skill_icon_directory as directory;

const MAX_DIM: u32 = 256;

pub fn read(directory: &Path, id: u32) -> Option<Vec<u8>> {
    let bytes = skill_icon_bytes(directory, id)?;
    bounded_png(&bytes).then_some(bytes)
}

fn bounded_png(bytes: &[u8]) -> bool {
    if bytes.len() as u64 > SKILL_ICON_MAX_BYTES {
        return false;
    }
    let mut image = false;
    ro_core::core::io::png_chunks::visit_chunks(bytes, |chunk| {
        if let Some((width, height)) = chunk.dimensions() {
            if !(1..=MAX_DIM).contains(&width) || !(1..=MAX_DIM).contains(&height) {
                return Err("skill icon PNG exceeds dimension bounds".into());
            }
        }
        if chunk.kind == b"IDAT" && !chunk.data.is_empty() {
            image = true;
        }
        Ok(())
    })
    .is_ok()
        && image
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    // PNG fixtures generated independently using zlib (no game artwork).
    const PNG: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 4,
        0, 0, 0, 181, 28, 12, 2, 0, 0, 0, 11, 73, 68, 65, 84, 120, 156, 99, 96, 248, 15, 0, 1, 2,
        1, 0, 66, 190, 188, 104, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    const WIDE_PNG: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 1, 1, 0, 0, 0, 1, 8, 4,
        0, 0, 0, 116, 146, 211, 194, 0, 0, 0, 15, 73, 68, 65, 84, 120, 156, 99, 96, 248, 63, 10,
        71, 54, 4, 0, 16, 17, 0, 15, 50, 138, 244, 121, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96,
        130,
    ];
    #[test]
    fn png_bounds_and_no_trailing_data() {
        assert!(bounded_png(PNG));
        assert!(!bounded_png(WIDE_PNG));
        assert!(!bounded_png(&PNG[..50]));
        let mut bad = PNG.to_vec();
        bad.push(0);
        assert!(!bounded_png(&bad));
        let mut bad = PNG.to_vec();
        let end = bad.len() - 1;
        bad[end] ^= 1;
        assert!(!bounded_png(&bad));
        assert!(!bounded_png(&vec![0; SKILL_ICON_MAX_BYTES as usize + 1]));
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
