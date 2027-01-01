//! Bounded native dialog paths and atomic selected-file replacement.
use super::*;
use std::{
    fs::OpenOptions,
    io::{self, Write},
    sync::atomic::{AtomicU64, Ordering},
};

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
    check_selected_with_presence(path, extensions, must_exist).map(|(path, _)| path)
}

/// The initial path validation and existence observation are one operation.
/// Save As retains that observation until publication rather than querying the
/// destination a second time and accidentally adopting an intervening file.
pub(super) fn check_selected_with_presence(
    path: &Path,
    extensions: &[&str],
    must_exist: bool,
) -> Result<(PathBuf, bool), String> {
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
        Ok(meta) if !is_regular(&meta) => Err("selected target is not a regular file".into()),
        Ok(_) => Ok((selected, true)),
        Err(e) if !must_exist && e.kind() == std::io::ErrorKind::NotFound => Ok((selected, false)),
        Err(e) => Err(format!("selected file: {e}")),
    }
}
pub(crate) fn read_selected(
    path: &Path,
    extensions: &[&str],
    limit: usize,
) -> Result<Vec<u8>, String> {
    let selected = check_selected(path, extensions, true)?;
    crate::files::read_regular_bounded(&selected, limit as u64)
}
// Both native selected-file writes and preset migrations use this same
// exclusively reserved, same-directory staging and publication primitive.
// Their distinct authority/validation policies stay at the call sites.
pub(crate) fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_type().is_symlink() || meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.file_type().is_symlink()
}

fn is_regular(meta: &fs::Metadata) -> bool {
    // Preserve native chooser policy: regular non-symlink files. Only the
    // preset store / app-owned temporary stages require the stricter Windows
    // reparse-point policy; selected cloud-placeholder files need not fail.
    meta.is_file() && !meta.file_type().is_symlink()
}

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

pub(crate) struct StagedFile(PathBuf);

pub(crate) enum Destination<'a> {
    /// Application-owned or explicitly authorized overwrite.
    Replace,
    /// No permission to overwrite anything that appears after selection.
    Absent,
    /// Preserve an existing selected/saved source if its bytes changed.
    Matching { bytes: &'a [u8], limit: usize },
}

#[derive(Debug)]
pub(crate) enum PublishError {
    Exists,
    Changed,
    Io(String),
}

impl StagedFile {
    pub(crate) fn reserve(target: &Path, extension: &str) -> Result<(Self, fs::File), String> {
        let parent = target.parent().ok_or("selected path has no parent")?;
        for _ in 0..16 {
            let temp = parent.join(format!(
                ".ro-stage-{}-{}.{}",
                std::process::id(),
                NEXT_TEMP.fetch_add(1, Ordering::Relaxed),
                extension,
            ));
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            match options.open(&temp) {
                Ok(file) => return Ok((Self(temp), file)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("create selected-directory temporary file: {e}")),
            }
        }
        Err("could not reserve temporary file in selected directory".into())
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    pub(crate) fn publish(
        self,
        target: &Path,
        destination: Destination<'_>,
    ) -> Result<(), PublishError> {
        // The staged writer may itself have atomically replaced the stage
        // during encoding; verify and sync the finished file before committing.
        if self.0.parent() != target.parent() {
            return Err(PublishError::Io(
                "stage must share the destination directory".into(),
            ));
        }
        if !fs::symlink_metadata(&self.0).is_ok_and(|meta| is_regular(&meta) && !is_link(&meta)) {
            return Err(PublishError::Io("staged file is not regular".into()));
        }
        OpenOptions::new()
            .write(true)
            .open(&self.0)
            .and_then(|file| file.sync_all())
            .map_err(|e| PublishError::Io(format!("sync staged file: {e}")))?;

        if matches!(destination, Destination::Absent) {
            // A metadata check followed by an ordinary rename is NOT a
            // no-clobber operation. The OS must reject an existing target at
            // the publication operation itself.
            publish_new(&self.0, target).map_err(|e| {
                if e.kind() == io::ErrorKind::AlreadyExists {
                    PublishError::Exists
                } else {
                    PublishError::Io(format!("cannot create a new selected file safely: {e}"))
                }
            })?;
        } else {
            match fs::symlink_metadata(target) {
                Ok(meta) if !is_regular(&meta) => {
                    return Err(PublishError::Io(
                        "selected target is not a regular file".into(),
                    ))
                }
                Ok(_) => (),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    if matches!(destination, Destination::Matching { .. }) {
                        return Err(PublishError::Changed);
                    }
                }
                Err(e) => return Err(PublishError::Io(format!("selected file: {e}"))),
            }
            if let Destination::Matching { bytes, limit } = destination {
                if crate::files::read_regular_bounded(target, limit as u64)
                    .map_err(PublishError::Io)?
                    != bytes
                {
                    return Err(PublishError::Changed);
                }
            }
            // An authorized replacement is atomic, but the byte comparison
            // above is a best-effort precommit guard, not an OS compare-and-swap.
            fs::rename(&self.0, target)
                .map_err(|e| PublishError::Io(format!("replace selected file: {e}")))?;
        }

        // The stage guard also removes the old hard-link name after a
        // no-clobber commit. Never cleans up the published destination.
        drop(self);
        #[cfg(unix)]
        if let Some(parent) = target.parent() {
            let _ = fs::File::open(parent).and_then(|dir| dir.sync_all());
        }
        Ok(())
    }
}

impl Drop for StagedFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[cfg(not(windows))]
fn publish_new(stage: &Path, target: &Path) -> io::Result<()> {
    // Same-directory hard link is an atomic no-clobber publication. On a
    // filesystem without hard links, fail closed rather than use rename.
    fs::hard_link(stage, target)
}

#[cfg(windows)]
fn publish_new(stage: &Path, target: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        #[link_name = "MoveFileW"]
        fn move_file_w(existing_file: *const u16, new_file: *const u16) -> i32;
    }
    fn wide(path: &Path) -> io::Result<Vec<u16>> {
        let mut value: Vec<_> = path.as_os_str().encode_wide().collect();
        if value.contains(&0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid file path",
            ));
        }
        value.push(0);
        Ok(value)
    }
    let stage = wide(stage)?;
    let destination = wide(target)?;
    // SAFETY: both arguments are live, NUL-terminated UTF-16 path buffers
    // with no embedded NUL. MoveFileW does not replace an existing file; the
    // source and destination are on the same volume (same directory). Unlike
    // hard_link, this also supports Windows volumes without hard links.
    if unsafe { move_file_w(stage.as_ptr(), destination.as_ptr()) } != 0 {
        Ok(())
    } else {
        let error = io::Error::last_os_error();
        // A filesystem may report an existing directory or read-only target
        // using an access-denied code rather than ERROR_ALREADY_EXISTS.
        if fs::symlink_metadata(target).is_ok() {
            Err(io::Error::new(io::ErrorKind::AlreadyExists, error))
        } else {
            Err(error)
        }
    }
}

pub fn write_selected(
    path: &Path,
    extensions: &[&str],
    bytes: &[u8],
    limit: usize,
) -> Result<(), String> {
    write_selected_guarded(path, extensions, bytes, limit, None, false)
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
    let destination = match (expected_source, expected_absent) {
        (None, true) => Destination::Absent,
        (Some(bytes), false) => Destination::Matching { bytes, limit },
        (None, false) => Destination::Replace,
        (Some(_), true) => return Err("inconsistent destination guard".into()),
    };
    let (stage, mut file) = StagedFile::reserve(&selected, "tmp")?;
    file.write_all(bytes)
        .map_err(|e| format!("write selected-directory temporary file: {e}"))?;
    drop(file);
    stage.publish(&selected, destination).map_err(|e| match e {
        PublishError::Exists => {
            "selected destination appeared after Save As; choose again to confirm overwrite".into()
        }
        PublishError::Changed => {
            "opened source was changed outside the editor; reopen it or use Save As".into()
        }
        PublishError::Io(e) => e,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_destination_is_published_without_clobbering_a_race_winner() {
        let root = crate::files::test_dir("selected-file-no-clobber");
        let target = root.join("destination.json");
        let (target, existed) = check_selected_with_presence(&target, &["json"], false).unwrap();
        assert!(!existed);
        let (stage, mut file) = StagedFile::reserve(&target, "tmp").unwrap();
        file.write_all(b"prepared").unwrap();
        drop(file);
        let temp = stage.path().to_owned();
        // Simulate arrival of another writer after reservation and encoding.
        fs::write(&target, b"race winner").unwrap();
        assert!(matches!(
            stage.publish(&target, Destination::Absent),
            Err(PublishError::Exists)
        ));
        assert_eq!(fs::read(&target).unwrap(), b"race winner");
        assert!(
            check_selected_with_presence(&target, &["json"], false)
                .unwrap()
                .1
        );
        assert!(!temp.exists());
        assert!(write_selected_guarded(&target, &["json"], b"new", 64, None, true).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"race winner");
        fs::remove_file(&target).unwrap();
        write_selected_guarded(&target, &["json"], b"new", 64, None, true).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn byte_guard_rejects_changed_source_and_cleans_temporary_file() {
        let root = crate::files::test_dir("selected-file-changed");
        let target = root.join("existing.json");
        fs::write(&target, b"external edit").unwrap();
        assert!(
            write_selected_guarded(&target, &["json"], b"new", 64, Some(b"original"), false)
                .unwrap_err()
                .contains("changed outside")
        );
        assert_eq!(fs::read(&target).unwrap(), b"external edit");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        write_selected_guarded(
            &target,
            &["json"],
            b"new",
            64,
            Some(b"external edit"),
            false,
        )
        .unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        write_selected(&target, &["json"], b"authorized replacement", 64).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"authorized replacement");
        fs::remove_dir_all(root).unwrap();
    }
}
