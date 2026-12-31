//! PNG Save As / Save Current use a single canonical snapshot for the
//! calculation, presentation and embedded v3. No renderer-supplied project
//! metadata or destination is used when completing the save.
use super::*;
use crate::status_projection::CharacterProjection;
use ro_core::{
    core::io::png_chunks::{visit_chunks, SIGNATURE},
    skill_rules::SkillRuleCatalog,
};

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
    expected_absent: bool,
    same_source: bool,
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

/// PNG persistence requires only a valid canonical project snapshot.
/// An incomplete calculation is rendered as a configuration summary.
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
        let (prepared, report) = self.try_calculate(runtime, rules);
        Ok((prepared, report?))
    }

    /// Custom-only saving remains possible if a valid snapshot cannot be
    /// projected. Report modes must still surface the actual error.
    pub fn try_calculate(
        self,
        runtime: &RuntimeCatalog,
        rules: &SkillRuleCatalog,
    ) -> (PreparedPngSave, Result<PngReport, String>) {
        let prepared = self.0;
        let report = display_name(&prepared.path)
            .and_then(|title| prepared.image.calculate(runtime, rules, title));
        (prepared, report)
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
        // The native Save As dialog explicitly confirms replacing an existing
        // destination. If that destination is our own writable PNG, use the
        // same source-byte guard as Save Current instead of rejecting it.
        // Duplicate/read-only sessions must still never replace their source.
        let same_source = source.is_some_and(|s| {
            s.path == path
                || match (s.path.canonicalize(), path.canonicalize()) {
                    (Ok(a), Ok(b)) => a == b,
                    _ => false,
                }
        });
        // Recovery may remember a PNG path even after the actual file was
        // deleted. An explicit Save As to that empty location is a new file,
        // not an overwrite. Refuse if a file appears before the commit.
        let expected_absent = !current
            && matches!(fs::symlink_metadata(&path), Err(e) if e.kind() == std::io::ErrorKind::NotFound);
        let expected = if (current || same_source) && !expected_absent {
            let source = source
                .filter(|s| s.writable && same_source && is_png(&s.path))
                .ok_or_else(|| {
                    if current {
                        "Save As required".to_owned()
                    } else {
                        "Save As requires a different destination from the opened source".to_owned()
                    }
                })?;
            Some(
                source
                    .bytes
                    .clone()
                    .ok_or("missing selected source snapshot")?,
            )
        } else {
            None
        };
        Ok(StagedPngSave(PreparedPngSave {
            id: id.map(str::to_owned),
            path,
            expected,
            expected_absent,
            same_source,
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
            if let Some(name) = rune
                .item_id
                .parse::<std::num::NonZeroU64>()
                .ok()
                .and_then(|id| runtime.runes.display_names().get(&id))
            {
                names.insert(rune.item_id.clone(), name.clone());
            }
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
        if !bytes.starts_with(SIGNATURE) {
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
        self.commit_png_base64_mode(prepared, encoded, None, None)
    }

    pub fn commit_png_base64_mode(
        &mut self,
        mut prepared: PreparedPngSave,
        encoded: &str,
        custom_only: Option<bool>,
        original_cover: Option<&str>,
    ) -> Result<ProjectSession, String> {
        if let Some(custom) = custom_only {
            prepared.custom_cover = custom;
        }
        if prepared.custom_cover && original_cover.is_some() {
            return Err("conflicting project image modes".into());
        }
        let image = decode_rendered_png(encoded)?;
        let original = original_cover.map(decode_rendered_png).transpose()?;
        self.commit_png_image(prepared, &image, original.as_deref())
    }

    pub fn commit_png_save(
        &mut self,
        prepared: PreparedPngSave,
        image: &[u8],
    ) -> Result<ProjectSession, String> {
        self.commit_png_image(prepared, image, None)
    }

    fn commit_png_image(
        &mut self,
        prepared: PreparedPngSave,
        image: &[u8],
        original: Option<&[u8]>,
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
        let bytes = if let Some(original) = original {
            validate_rendered_png(original, true)?;
            ro_core::core::io::png::embed_project_png_combined(image, &project, original)?
        } else {
            ro_core::core::io::png::embed_project_png_with_cover(
                image,
                &project,
                prepared.custom_cover,
            )?
        };
        let name = display_name(&prepared.path)?;
        write_selected_guarded(
            &prepared.path,
            &["png"],
            &bytes,
            PROJECT_LIMIT,
            prepared.expected.as_deref(),
            prepared.expected_absent,
        )?;
        let mut session = self.insert(Snapshot {
            source: Some(SourceFile {
                path: prepared.path,
                borrowed_for_copy: false,
                writable: true,
                protect_save_as_destination: true,
                save_block_reason: None,
                bytes: Some(Arc::from(bytes)),
            }),
            name,
            original: prepared.image.project,
            draft: prepared.image.draft,
        });
        session.replaced_source = prepared.same_source;
        Ok(session)
    }
}

pub(super) fn is_png(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("png"))
}

/// Accept only the bounded, opaque raster format produced by the report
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
        "image/png" => image.starts_with(SIGNATURE),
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

pub(crate) fn decode_rendered_png(encoded: &str) -> Result<Vec<u8>, String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    if encoded.len() > 22_369_624 {
        return Err("rendered project PNG exceeds size limit".into());
    }
    STANDARD
        .decode(encoded)
        .map_err(|_| "invalid rendered PNG encoding".into())
}

fn validate_rendered_png(image: &[u8], custom: bool) -> Result<(), String> {
    validate_png_raster(image, |w, h| {
        if custom {
            (1..=4096).contains(&w) && (1..=4096).contains(&h)
        } else {
            // Layout widths are presentation choices, not a security identity.
            // Keep the original bounded envelope independently of the painter.
            (1320..=3200).contains(&w) && (200..=12000).contains(&h)
        }
    })
}

pub(crate) fn validate_skill_raster(image: &[u8]) -> Result<(), String> {
    validate_png_raster(image, |w, h| w == 2240 && (200..=12000).contains(&h))
}

/// Canvas output uses the shared chunk parser, then a stricter raster policy:
/// only known color/density chunks before IDAT, and no renderer metadata.
fn validate_png_raster(image: &[u8], valid_size: impl Fn(u32, u32) -> bool) -> Result<(), String> {
    if image.len() > 16 * 1024 * 1024 || !image.starts_with(SIGNATURE) {
        return Err("invalid or oversized rendered project PNG".into());
    }
    let mut data = false;
    visit_chunks(image, |chunk| {
        let size = chunk.data.len();
        match chunk.kind {
            b"IHDR" => {
                let (w, h) = chunk.dimensions().ok_or("invalid rendered PNG header")?;
                if !valid_size(w, h)
                    || chunk.data[8] != 8
                    || !matches!(chunk.data[9], 2 | 6)
                    || chunk.data[10..13] != [0, 0, 0]
                {
                    return Err("unsupported rendered project PNG dimensions or format".into());
                }
            }
            b"IDAT" => data = true,
            b"IEND" => {}
            // Canvas may include color/density metadata, never arbitrary text.
            b"sRGB" if !data && size == 1 => {}
            b"pHYs" if !data && size == 9 => {}
            b"gAMA" if !data && size == 4 => {}
            b"cHRM" if !data && size == 32 => {}
            _ => return Err("unsupported rendered PNG chunk".into()),
        }
        Ok(())
    })
}

#[cfg(test)]
mod rendered_dimensions_tests {
    use super::{validate_rendered_png, validate_skill_raster};

    // Minimal chunks exercise framing and the format/size policy; no large
    // decoded raster allocation is required. CRC is produced independently
    // of the shared parser using the bit-by-bit reference algorithm.
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let crc_start = out.len();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let mut crc = u32::MAX;
        for byte in &out[crc_start..] {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ if crc & 1 != 0 { 0xedb88320 } else { 0 };
            }
        }
        out.extend_from_slice(&(!crc).to_be_bytes());
    }

    fn header_fixture(w: u32, h: u32) -> Vec<u8> {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&w.to_be_bytes());
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        chunk(&mut png, b"IHDR", &ihdr);
        chunk(&mut png, b"IDAT", &[0]);
        chunk(&mut png, b"IEND", &[]);
        png
    }

    #[test]
    fn accepts_bounded_report_dimensions_independent_of_layout() {
        assert!(validate_rendered_png(&header_fixture(1320, 200), false).is_ok());
        assert!(validate_rendered_png(&header_fixture(1960, 2000), false).is_ok());
        assert!(validate_rendered_png(&header_fixture(2160, 12000), false).is_ok());
        assert!(validate_rendered_png(&header_fixture(2560, 1600), false).is_ok());
        assert!(validate_rendered_png(&header_fixture(3200, 1600), false).is_ok());
        assert!(validate_rendered_png(&header_fixture(3201, 1600), false).is_err());
        assert!(validate_rendered_png(&header_fixture(1320, 199), false).is_err());
        assert!(validate_rendered_png(&header_fixture(1319, 200), false).is_err());
        assert!(validate_rendered_png(&header_fixture(2161, 200), false).is_ok());
        assert!(validate_rendered_png(&header_fixture(2160, 12001), false).is_err());
        assert!(validate_rendered_png(&header_fixture(2160, 7194), true).is_err());
    }

    #[test]
    fn canvas_policy_and_shared_framing_remain_independent() {
        let valid = header_fixture(2240, 200);
        assert!(validate_skill_raster(&valid).is_ok());
        assert!(validate_skill_raster(&header_fixture(2239, 200)).is_err());
        assert!(validate_rendered_png(&header_fixture(1, 1), true).is_ok());
        assert!(validate_rendered_png(&header_fixture(1, 1), false).is_err());

        let mut ancillary = valid[..33].to_vec();
        chunk(&mut ancillary, b"pHYs", &[0; 9]);
        ancillary.extend_from_slice(&valid[33..]);
        assert!(validate_rendered_png(&ancillary, false).is_ok());

        let mut text = valid[..33].to_vec();
        chunk(&mut text, b"tEXt", b"comment\0example");
        text.extend_from_slice(&valid[33..]);
        assert!(ro_core::core::io::png_chunks::visit_chunks(&text, |_| Ok(())).is_ok());
        assert!(validate_rendered_png(&text, false).is_err());

        let mut after_idat = valid[..valid.len() - 12].to_vec();
        chunk(&mut after_idat, b"pHYs", &[0; 9]);
        after_idat.extend_from_slice(&valid[valid.len() - 12..]);
        assert!(validate_skill_raster(&after_idat).is_err());

        let mut corrupt = valid;
        let end = corrupt.len() - 1;
        corrupt[end] ^= 1;
        assert!(validate_rendered_png(&corrupt, false).is_err());
        assert!(validate_skill_raster(&corrupt).is_err());
    }
}
