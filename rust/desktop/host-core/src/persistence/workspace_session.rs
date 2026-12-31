//! Application-owned recovery snapshot. Independent of project saving and Core
//! calculation; preserves incomplete editor drafts and original IO provenance.
use super::*;

const VERSION: u32 = 1;
const SESSION_LIMIT: usize = 64 * 1024 * 1024;
const MAX_PROJECTS: usize = 40;
const MAX_HISTORY: usize = 40;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkspaceRequest {
    pub active: usize,
    pub projects: Vec<WorkspaceDraft>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkspaceDraft {
    pub native_id: Option<String>,
    pub name: String,
    pub draft: Draft,
    pub past: Vec<Draft>,
    pub future: Vec<Draft>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<WorkspaceCover>,
}

/// Presentation-only recovery, not part of the Build or source project.
/// Absent means inherit the native PNG cover; Removed forbids resurrection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkspaceCover {
    Removed,
    Image { mime: String, base64: String },
}
impl WorkspaceCover {
    fn validate(&self) -> Result<(), String> {
        match self {
            Self::Removed => Ok(()),
            Self::Image { mime, base64 } => validate_cover_preview(mime, base64),
        }
    }
    fn encoded_len(&self) -> usize {
        match self {
            Self::Removed => 0,
            Self::Image { base64, .. } => base64.len(),
        }
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkspaceFile {
    version: u32,
    active: usize,
    projects: Vec<StoredWorkspaceProject>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredWorkspaceProject {
    name: String,
    original: Option<NativeProject>,
    source: Option<StoredSource>,
    draft: Draft,
    past: Vec<Draft>,
    future: Vec<Draft>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cover: Option<WorkspaceCover>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredSource {
    path: PathBuf,
    #[serde(default)]
    borrowed_for_copy: Option<bool>,
    writable: bool,
    protect_save_as_destination: bool,
    save_block_reason: Option<String>,
    bytes: Option<Vec<u8>>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceRestored {
    pub active: usize,
    pub projects: Vec<RestoredProject>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoredProject {
    pub name: String,
    pub session: ProjectSession,
    pub draft: Draft,
    pub past: Vec<Draft>,
    pub future: Vec<Draft>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<WorkspaceCover>,
}

fn shape(active: usize, count: usize) -> Result<(), String> {
    if count == 0 || count > MAX_PROJECTS || active >= count {
        return Err("invalid workspace project count or active index".into());
    }
    Ok(())
}
fn history(name: &str, draft: &Draft, past: &[Draft], future: &[Draft]) -> Result<(), String> {
    if name.is_empty()
        || name.chars().count() > 512
        || past.len() > MAX_HISTORY
        || future.len() > MAX_HISTORY
    {
        return Err("invalid workspace name or history length".into());
    }
    // Only editor transport validation. Do not require a legal/complete Build:
    // an unfinished draft is precisely what recovery needs to preserve.
    for d in std::iter::once(draft).chain(past).chain(future) {
        validate_basic(d)?;
    }
    Ok(())
}

impl From<&SourceFile> for StoredSource {
    fn from(source: &SourceFile) -> Self {
        Self {
            path: source.path.clone(),
            borrowed_for_copy: Some(source.borrowed_for_copy),
            writable: source.writable,
            protect_save_as_destination: source.protect_save_as_destination,
            save_block_reason: source.save_block_reason.clone(),
            bytes: source.bytes.as_ref().map(|bytes| bytes.to_vec()),
        }
    }
}
impl StoredSource {
    fn restore(self, project_name: &str) -> Result<SourceFile, String> {
        if !self.path.is_absolute() || self.bytes.as_ref().is_some_and(|b| b.len() > PROJECT_LIMIT)
        {
            return Err("invalid workspace source provenance".into());
        }
        // Previous recovery records did not explicitly distinguish copies.
        // Only identify a legacy detached copy when the saved title differs
        // from the retained, non-writable origin with no source snapshot.
        let borrowed_for_copy = self.borrowed_for_copy.unwrap_or_else(|| {
            !self.writable
                && self.bytes.is_none()
                && self.save_block_reason.is_none()
                && display_name(&self.path).is_ok_and(|stem| stem != project_name)
        });
        let mut writable = self.writable;
        let mut protect = self.protect_save_as_destination;
        let mut reason = self.save_block_reason;
        if writable {
            // Only restore in-place save authority when exactly the original
            // native-selected file still exists with identical bytes.
            let verified = self.bytes.as_ref().is_some_and(|expected| {
                read_selected(&self.path, &["json", "png"], PROJECT_LIMIT).is_ok_and(|current| {
                    &current == expected
                        && current.starts_with(b"\x89PNG\r\n\x1a\n")
                            == super::png_report::is_png(&self.path)
                })
            });
            if !verified {
                writable = false;
                protect = true;
                reason = Some("原始專案已變更或不存在，暫存內容仍已還原；請另存新檔。".into());
            }
        }
        Ok(SourceFile {
            path: self.path,
            borrowed_for_copy,
            writable,
            protect_save_as_destination: protect,
            save_block_reason: reason,
            bytes: if writable {
                self.bytes.map(Arc::from)
            } else {
                None
            },
        })
    }
}

impl Persistence {
    pub fn save_workspace(&self, path: &Path, request: WorkspaceRequest) -> Result<(), String> {
        shape(request.active, request.projects.len())?;
        let mut projects = Vec::with_capacity(request.projects.len());
        let mut cover_size = 0usize;
        for item in request.projects {
            if let Some(cover) = &item.cover {
                cover.validate()?;
                cover_size = cover_size.saturating_add(cover.encoded_len());
                if cover_size > SESSION_LIMIT {
                    return Err("workspace images exceed recovery size limit".into());
                }
            }
            history(&item.name, &item.draft, &item.past, &item.future)?;
            let snapshot = item
                .native_id
                .as_deref()
                .map(|id| {
                    self.sessions
                        .get(id)
                        .ok_or("unknown workspace project session")
                })
                .transpose()?;
            projects.push(StoredWorkspaceProject {
                name: item.name,
                original: snapshot.map(|snapshot| snapshot.original.clone()),
                source: snapshot
                    .and_then(|snapshot| snapshot.source.as_ref().map(StoredSource::from)),
                draft: item.draft,
                past: item.past,
                future: item.future,
                cover: item.cover,
            });
        }
        let data = serde_json::to_vec(&WorkspaceFile {
            version: VERSION,
            active: request.active,
            projects,
        })
        .map_err(|e| e.to_string())?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        write_selected(path, &["json"], &data, SESSION_LIMIT)
    }

    pub fn restore_workspace(&mut self, path: &Path) -> Result<Option<WorkspaceRestored>, String> {
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
            Ok(_) => {}
        }
        let bytes = read_selected(path, &["json"], SESSION_LIMIT)?;
        let file: WorkspaceFile = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if file.version != VERSION {
            return Err("unsupported workspace session version".into());
        }
        shape(file.active, file.projects.len())?;
        if self.sessions.len() + self.diagnostics.len() + file.projects.len() > MAX_SESSIONS
            || self
                .next_id
                .checked_add(file.projects.len() as u64)
                .is_none()
        {
            return Err("too many retained project sessions".into());
        }
        // Validate every record before inserting any session. A malformed
        // recovery file must never turn into a partial/blank saved workspace.
        let mut prepared = Vec::with_capacity(file.projects.len());
        for item in file.projects {
            history(&item.name, &item.draft, &item.past, &item.future)?;
            if let Some(cover) = &item.cover {
                cover.validate()?;
            }
            if item.original.is_none() && item.source.is_some() {
                return Err("workspace source without an original project".into());
            }
            let snapshot = item
                .original
                .map(|original| -> Result<Snapshot, String> {
                    original.validate()?;
                    let draft = projection(&original)?;
                    let source = item
                        .source
                        .map(|source| source.restore(&item.name))
                        .transpose()?;
                    Ok(Snapshot {
                        source,
                        name: item.name.clone(),
                        original,
                        draft,
                    })
                })
                .transpose()?;
            prepared.push((
                item.name,
                item.draft,
                item.past,
                item.future,
                item.cover,
                snapshot,
            ));
        }
        let mut projects = Vec::with_capacity(prepared.len());
        for (name, draft, past, future, cover, snapshot) in prepared {
            let session = match snapshot {
                Some(snapshot) => self.insert(snapshot),
                None => self.new_project()?,
            };
            projects.push(RestoredProject {
                name,
                session,
                draft,
                past,
                future,
                cover,
            });
        }
        Ok(Some(WorkspaceRestored {
            active: file.active,
            projects,
        }))
    }
}
