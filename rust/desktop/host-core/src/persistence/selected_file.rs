//! Bounded native dialog paths and atomic selected-file replacement.
use super::*;

pub(super) fn display_name(path: &Path) -> Result<String, String> {
    path.file_stem()
        .and_then(|s| s.to_str())
        .map(str::to_owned)
        .ok_or("invalid selected file name".into())
}
pub(super) fn check_selected(
    path: &Path,
    extensions: &[&str],
    must_exist: bool,
) -> Result<PathBuf, String> {
    if !path.is_absolute() {
        return Err("file path must originate from an absolute native dialog selection".into());
    }
    if !path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| {
            extensions
                .iter()
                .any(|allowed| ext.eq_ignore_ascii_case(allowed))
        })
    {
        return Err("unsupported selected file extension".into());
    }
    let parent = path
        .parent()
        .ok_or("selected path has no parent")?
        .canonicalize()
        .map_err(|e| format!("selected parent: {e}"))?;
    if !parent.is_dir() {
        return Err("selected parent is not a directory".into());
    }
    let selected = parent.join(path.file_name().ok_or("selected path has no file name")?);
    match fs::symlink_metadata(&selected) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() => {
            Err("selected target is not a regular file".into())
        }
        Ok(_) => Ok(selected),
        Err(e) if !must_exist && e.kind() == std::io::ErrorKind::NotFound => Ok(selected),
        Err(e) => Err(format!("selected file: {e}")),
    }
}
pub(crate) fn read_selected(
    path: &Path,
    extensions: &[&str],
    limit: usize,
) -> Result<Vec<u8>, String> {
    let selected = check_selected(path, extensions, true)?;
    let file = File::open(&selected).map_err(|e| format!("open selected file: {e}"))?;
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() > limit as u64 {
        return Err("selected file exceeds size/type limits".into());
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("read selected file: {e}"))?;
    if bytes.len() > limit {
        return Err("selected file exceeds size limit".into());
    }
    Ok(bytes)
}
static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
struct RemoveTemp(PathBuf);
impl Drop for RemoveTemp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
pub(crate) fn write_selected(
    path: &Path,
    extensions: &[&str],
    bytes: &[u8],
    limit: usize,
) -> Result<(), String> {
    write_selected_checked(path, extensions, bytes, limit, None)
}
pub(super) fn write_selected_checked(
    path: &Path,
    extensions: &[&str],
    bytes: &[u8],
    limit: usize,
    expected_source: Option<&[u8]>,
) -> Result<(), String> {
    write_selected_guarded(path, extensions, bytes, limit, expected_source, false)
}

pub(crate) fn write_selected_guarded(
    path: &Path,
    extensions: &[&str],
    bytes: &[u8],
    limit: usize,
    expected_source: Option<&[u8]>,
    expected_absent: bool,
) -> Result<(), String> {
    if bytes.len() > limit {
        return Err("output exceeds file size limit".into());
    }
    let selected = check_selected(path, extensions, false)?;
    let parent = selected.parent().ok_or("selected path has no parent")?;
    // Same-directory, exclusively created temporary file avoids partially
    // overwriting the selected destination. On any error the guard removes it.
    for _ in 0..16 {
        let temp = parent.join(format!(
            ".ro-preset-{}-{}.tmp",
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = match options.open(&temp) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("create selected-directory temporary file: {e}")),
        };
        let guard = RemoveTemp(temp.clone());
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|e| format!("write selected-directory temporary file: {e}"))?;
        drop(file);
        check_selected(&selected, extensions, expected_source.is_some())?;
        if let Some(expected) = expected_source {
            if read_selected(&selected, extensions, limit)? != expected {
                return Err(
                    "opened source was changed outside the editor; reopen it or use Save As".into(),
                );
            }
        }
        if expected_absent {
            match fs::symlink_metadata(&selected) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                _ => return Err("selected destination appeared after Save As; choose again to confirm overwrite".into()),
            }
        }
        fs::rename(&temp, &selected).map_err(|e| format!("replace selected file: {e}"))?;
        drop(guard);
        #[cfg(unix)]
        {
            let _ = File::open(parent).and_then(|d| d.sync_all());
        }
        return Ok(());
    }
    Err("could not reserve temporary file in selected directory".into())
}
