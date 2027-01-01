//! PNG Save As / Save Current use a single canonical snapshot for the
//! calculation, presentation and embedded v3. No renderer-supplied project
//! metadata or destination is used when completing the save.
use super::*;
use crate::status_projection::CharacterProjection;
use ro_core::skill_rules::SkillRuleCatalog;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PngReport {
    pub title: String,
    pub job_name: String,
    pub target_name: Option<String>,
    pub draft: Draft,
    pub names: BTreeMap<String, String>,
    pub view: CharacterProjection,
}

/// The destination and canonical project remain in native memory until the
/// locally rendered image is returned. Source identity and bytes are checked
/// again on the one-time commit.
pub struct PreparedPngSave {
    id: Option<String>,
    path: PathBuf,
    expected: Option<Arc<[u8]>>,
    image: ProjectImageInput,
    custom_cover: bool,
}

struct ProjectImageInput {
    project: NativeProject,
    draft: Draft,
    job_name: String,
    target_name: Option<String>,
    names: BTreeMap<String, String>,
}

/// Immutable read-only preview, independent of any destination or write token.
pub struct StagedImagePreview {
    title: String,
    image: ProjectImageInput,
}

impl StagedImagePreview {
    pub fn calculate(
        self,
        runtime: &RuntimeCatalog,
        rules: &SkillRuleCatalog,
    ) -> Result<PngReport, String> {
        self.image.calculate(runtime, rules, self.title)
    }
}

/// Reports require a complete calculation; an explicitly selected independent
/// cover needs only a valid canonical project snapshot.
pub struct StagedPngSave(PreparedPngSave);
impl StagedPngSave {
    pub fn use_custom_cover(self) -> PreparedPngSave {
        let mut prepared = self.0;
        prepared.custom_cover = true;
        prepared
    }
    pub fn calculate(
        self,
        runtime: &RuntimeCatalog,
        rules: &SkillRuleCatalog,
    ) -> Result<(PreparedPngSave, PngReport), String> {
        let prepared = self.0;
        let report = prepared
            .image
            .calculate(runtime, rules, display_name(&prepared.path)?)?;
        Ok((prepared, report))
    }
}

impl ProjectImageInput {
    fn calculate(
        &self,
        runtime: &RuntimeCatalog,
        rules: &SkillRuleCatalog,
        title: String,
    ) -> Result<PngReport, String> {
        let view = crate::status_projection::project_resolved(
            runtime,
            Ok(self.project.clone()),
            &self.draft,
            rules,
        )?;
        if !view.complete || view.calculation.damage.is_none() {
            return Err(format!(
                "Damage calculation incomplete; cannot produce a project image: {}",
                view.calculation
                    .damage_error
                    .as_deref()
                    .unwrap_or_else(|| view
                        .warnings
                        .first()
                        .map(String::as_str)
                        .unwrap_or("No complete damage result"))
            ));
        }
        Ok(PngReport {
            title,
            job_name: self.job_name.clone(),
            target_name: self.target_name.clone(),
            draft: self.draft.clone(),
            names: self.names.clone(),
            view,
        })
    }
}

impl Persistence {
    pub fn current_png_path(&self, id: &str) -> Result<Option<PathBuf>, String> {
        let source = self
            .sessions
            .get(id)
            .ok_or("unknown project session")?
            .source
            .as_ref();
        Ok(source
            .filter(|s| s.writable && is_png(&s.path))
            .map(|s| s.path.clone()))
    }

    pub fn prepare_png_save(
        &self,
        path: &Path,
        id: Option<&str>,
        draft: &Draft,
        current: bool,
        rules: &SkillRuleCatalog,
    ) -> Result<(PreparedPngSave, PngReport), String> {
        let prepared = self.stage_png_save(path, id, draft, current)?;
        let runtime = self.runtime().ok_or("Select runtime catalog first")?;
        prepared.calculate(runtime, rules)
    }

    /// Retain only a bounded native snapshot and display names. The shell can
    /// release the catalog/session locks before performing the calculation.
    pub fn stage_png_save(
        &self,
        path: &Path,
        id: Option<&str>,
        draft: &Draft,
        current: bool,
    ) -> Result<StagedPngSave, String> {
        self.reserve_session()?;
        let path = check_selected(path, &["png"], current)?;
        let previous = id
            .map(|id| self.sessions.get(id).ok_or("unknown project session"))
            .transpose()?;
        let source = previous.and_then(|s| s.source.as_ref());
        let expected = if current {
            let source = source
                .filter(|s| s.writable && s.path == path)
                .ok_or("Save As required")?;
            Some(
                source
                    .bytes
                    .clone()
                    .ok_or("missing selected source snapshot")?,
            )
        } else {
            if source.is_some_and(|s| {
                s.protect_save_as_destination
                    && (s.path == path
                        || path
                            .canonicalize()
                            .ok()
                            .is_some_and(|p| s.path.canonicalize().ok() == Some(p)))
            }) {
                return Err(
                    "Save As requires a different destination from the opened source".into(),
                );
            }
            None
        };
        Ok(StagedPngSave(PreparedPngSave {
            id: id.map(str::to_owned),
            path,
            expected,
            image: self.image_input(id, draft)?,
            custom_cover: false,
        }))
    }

    pub fn stage_image_preview(
        &self,
        id: Option<&str>,
        draft: &Draft,
        title: String,
    ) -> Result<StagedImagePreview, String> {
        if title.trim().is_empty() || title.len() > 1024 {
            return Err("invalid project preview title".into());
        }
        Ok(StagedImagePreview {
            title,
            image: self.image_input(id, draft)?,
        })
    }

    fn image_input(&self, id: Option<&str>, draft: &Draft) -> Result<ProjectImageInput, String> {
        let runtime = self.runtime().ok_or("Select runtime catalog first")?;
        let project = self.resolve_draft(id, draft)?;
        let canonical = projection(&project)?;
        let mut names = BTreeMap::new();
        let mut name_item = |id: &str| {
            if let Some(name) = id
                .parse::<u64>()
                .ok()
                .and_then(|i| runtime.items.get(i))
                .map(|i| i.display_name())
            {
                names.insert(id.to_owned(), name);
            }
        };
        for piece in canonical.equipment.values() {
            for id in piece
                .item_id
                .iter()
                .chain(piece.cards.iter().flatten())
                .chain(piece.enchants.iter().flatten())
            {
                name_item(id);
            }
        }
        for enchant in &canonical.slot_enchants {
            name_item(&enchant.item_id);
        }
        if let Some(pet) = &canonical.pet {
            name_item(&pet.item_id);
        }
        if let Some(rune) = &canonical.rune {
            name_item(&rune.item_id);
        }
        let job_name = self
            .catalogs
            .as_ref()
            .and_then(|c| c.jobs.display_name(u64::from(canonical.job_id)))
            .map(str::to_owned)
            .unwrap_or_else(|| format!("#{}", canonical.job_id));
        let target_name = canonical
            .target_id
            .as_deref()
            .and_then(|id| id.parse::<u32>().ok())
            .and_then(|id| {
                self.verified_monsters
                    .get(&id)
                    .map(|m| m.name.clone())
                    .or_else(|| {
                        runtime
                            .monsters
                            .iter()
                            .find(|m| m.id.get() == id)
                            .map(|m| m.name.clone())
                    })
            });
        Ok(ProjectImageInput {
            project,
            draft: canonical,
            job_name,
            target_name,
            names,
        })
    }

    pub fn custom_cover_base64(&self, id: &str) -> Result<Option<String>, String> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let snapshot = self.sessions.get(id).ok_or("unknown project session")?;
        let Some(bytes) = snapshot.source.as_ref().and_then(|s| s.bytes.as_deref()) else {
            return Ok(None);
        };
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Ok(None);
        }
        let Some(image) = ro_core::core::io::png::custom_project_cover(bytes)? else {
            return Ok(None);
        };
        validate_rendered_png(&image, true)?;
        Ok(Some(STANDARD.encode(image)))
    }

    pub fn commit_png_base64(
        &mut self,
        prepared: PreparedPngSave,
        encoded: &str,
    ) -> Result<ProjectSession, String> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        if encoded.len() > 22_369_624 {
            return Err("rendered project PNG exceeds size limit".into());
        }
        let image = STANDARD
            .decode(encoded)
            .map_err(|_| "invalid rendered PNG encoding")?;
        self.commit_png_save(prepared, &image)
    }

    pub fn commit_png_save(
        &mut self,
        prepared: PreparedPngSave,
        image: &[u8],
    ) -> Result<ProjectSession, String> {
        self.reserve_session()?;
        if prepared
            .id
            .as_ref()
            .is_some_and(|id| !self.sessions.contains_key(id))
        {
            return Err("project session closed before PNG save".into());
        }
        validate_rendered_png(image, prepared.custom_cover)?;
        let project: serde_json::Value =
            serde_json::from_slice(&prepared.image.project.encode()?).map_err(|e| e.to_string())?;
        let bytes = ro_core::core::io::png::embed_project_png_with_cover(
            image,
            &project,
            prepared.custom_cover,
        )?;
        let name = display_name(&prepared.path)?;
        write_selected_checked(
            &prepared.path,
            &["png"],
            &bytes,
            PROJECT_LIMIT,
            prepared.expected.as_deref(),
        )?;
        Ok(self.insert(Snapshot {
            source: Some(SourceFile {
                path: prepared.path,
                writable: true,
                protect_save_as_destination: true,
                save_block_reason: None,
                bytes: Some(Arc::from(bytes)),
            }),
            name,
            original: prepared.image.project,
            draft: prepared.image.draft,
        }))
    }
}

pub(super) fn is_png(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("png"))
}

/// Accept only the bounded, opaque raster format produced by the report
/// canvas. Core embed verifies every chunk CRC, structure, and trailing data.
/// Reject metadata/unknown chunks before embedding the native project. The
/// renderer cannot add paths, project metadata or opaque ancillary payloads.
/// Read-only modeless preview accepts original raster bytes, including GIF.
/// The eventual PNG save has its own stricter normalized-raster validator.
pub fn validate_cover_preview(mime: &str, encoded: &str) -> Result<(), String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    if encoded.len() > 22_369_624 {
        return Err("custom cover exceeds size limit".into());
    }
    let image = STANDARD
        .decode(encoded)
        .map_err(|_| "invalid custom cover encoding")?;
    if image.len() > 16 * 1024 * 1024 {
        return Err("custom cover exceeds size limit".into());
    }
    let matches = match mime {
        "image/png" => image.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" => image.starts_with(&[0xff, 0xd8, 0xff]),
        "image/gif" => image.starts_with(b"GIF87a") || image.starts_with(b"GIF89a"),
        "image/bmp" | "image/x-ms-bmp" => image.starts_with(b"BM"),
        "image/webp" => image.starts_with(b"RIFF") && image.get(8..12) == Some(b"WEBP"),
        _ => false,
    };
    if !matches {
        return Err("unsupported custom cover image".into());
    }
    Ok(())
}

fn validate_rendered_png(image: &[u8], custom: bool) -> Result<(), String> {
    if image.len() > 16 * 1024 * 1024 || !image.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("invalid or oversized rendered project PNG".into());
    }
    let mut chunks = image.get(8..).unwrap();
    let mut first = true;
    let mut data = false;
    while !chunks.is_empty() {
        let header = chunks.get(..8).ok_or("truncated rendered PNG")?;
        let size = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
        let end = size.checked_add(12).ok_or("rendered PNG overflow")?;
        let chunk = chunks.get(..end).ok_or("truncated rendered PNG chunk")?;
        if first && (&header[4..] != b"IHDR" || size != 13) {
            return Err("invalid rendered PNG header".into());
        }
        match &header[4..] {
            b"IHDR" if first => {
                let w = u32::from_be_bytes(chunk[8..12].try_into().unwrap());
                let h = u32::from_be_bytes(chunk[12..16].try_into().unwrap());
                let valid_size = if custom {
                    (1..=4096).contains(&w) && (1..=4096).contains(&h)
                } else {
                    w == 1320 && (200..=12000).contains(&h)
                };
                if !valid_size
                    || chunk[16] != 8
                    || !matches!(chunk[17], 2 | 6)
                    || chunk[18..21] != [0, 0, 0]
                {
                    return Err("unsupported rendered project PNG dimensions or format".into());
                }
            }
            b"IDAT" => data = true,
            b"IEND" if size == 0 && data && end == chunks.len() => return Ok(()),
            // Canvas may include color/density metadata, never arbitrary text.
            b"sRGB" if !data && size == 1 => {}
            b"pHYs" if !data && size == 9 => {}
            b"gAMA" if !data && size == 4 => {}
            b"cHRM" if !data && size == 32 => {}
            _ => return Err("unsupported rendered PNG chunk".into()),
        }
        first = false;
        chunks = &chunks[end..];
    }
    Err("incomplete rendered PNG".into())
}
