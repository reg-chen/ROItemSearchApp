//! The frozen desktop's project-image container: uncompressed PNG iTXt with
//! the ROItemSearchProject keyword and a version-1 JSON envelope.
//! This module does not decode pixels or evaluate project contents.
use serde_json::{json, Value};

const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const KEY: &[u8] = b"ROItemSearchProject";
const SKILL_KEY: &[u8] = b"ROItemSearchSkillAllocation";
const MAX_CHUNK: usize = 64 * 1024 * 1024;
const MAX_PROJECT: usize = 16 * 1024 * 1024;
// Private ancillary chunk, unsafe to copy after changes to the raster.
const COVER_CHUNK: &[u8; 4] = b"roCV";

const fn crc_table() -> [u32; 256] {
    let mut table = [0; 256];
    let mut index = 0;
    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 == 1 {
                (value >> 1) ^ 0xedb88320
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
}
const CRC_TABLE: [u32; 256] = crc_table();

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc = (crc >> 8) ^ CRC_TABLE[((crc ^ u32::from(byte)) & 255) as usize];
    }
    !crc
}

struct Inspection<'a> {
    insert_at: usize,
    project: Option<&'a [u8]>,
    skill_allocation: Option<&'a [u8]>,
    project_chunk: Option<std::ops::Range<usize>>,
    original_cover: Option<&'a [u8]>,
}

fn inspect(bytes: &[u8]) -> Result<Inspection<'_>, String> {
    if !bytes.starts_with(SIGNATURE) {
        return Err("invalid PNG signature".into());
    }
    let mut offset = SIGNATURE.len();
    let mut insert_at = None;
    let mut project = None;
    let mut skill_allocation = None;
    let mut project_chunk = None;
    let mut original_cover = None;
    let mut saw_idat = false;
    loop {
        let header = bytes
            .get(offset..offset.saturating_add(8))
            .ok_or("truncated PNG chunk header")?;
        let length = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
        if length > MAX_CHUNK {
            return Err("PNG chunk exceeds 64 MiB".into());
        }
        let kind = &header[4..];
        if !kind.iter().all(u8::is_ascii_alphabetic) {
            return Err("invalid PNG chunk type".into());
        }
        let data_start = offset + 8;
        let data_end = data_start
            .checked_add(length)
            .ok_or("PNG length overflow")?;
        let end = data_end.checked_add(4).ok_or("PNG length overflow")?;
        let data = bytes
            .get(data_start..data_end)
            .ok_or("truncated PNG chunk")?;
        let stored_crc = bytes.get(data_end..end).ok_or("missing PNG CRC")?;
        if crc32(&bytes[offset + 4..data_end]) != u32::from_be_bytes(stored_crc.try_into().unwrap())
        {
            return Err("PNG CRC mismatch".into());
        }
        if insert_at.is_none() {
            if kind != b"IHDR" || length != 13 {
                return Err("PNG must begin with a 13-byte IHDR".into());
            }
            insert_at = Some(end);
        } else if kind == b"IHDR" {
            return Err("duplicate PNG IHDR".into());
        }
        if kind == b"IDAT" {
            saw_idat = true;
        }
        if kind == COVER_CHUNK {
            if original_cover.is_some() || length > MAX_PROJECT {
                return Err("duplicate or oversized original cover".into());
            }
            original_cover = Some(data);
        }
        if kind == b"iTXt" {
            if let Some((keyword, tail)) = split_zero(data) {
                if keyword == KEY || keyword == SKILL_KEY {
                    let (target, maximum) = if keyword == KEY {
                        (&mut project, MAX_PROJECT)
                    } else {
                        (
                            &mut skill_allocation,
                            super::skill_allocation_json::MAX_BYTES,
                        )
                    };
                    if target.is_some() {
                        return Err("duplicate RO PNG metadata".into());
                    }
                    // Same standard, uncompressed iTXt container for both schemas.
                    let rest = tail
                        .strip_prefix(&[0, 0])
                        .ok_or("unsupported compressed RO PNG metadata")?;
                    let (_, rest) = split_zero(rest).ok_or("invalid iTXt language field")?;
                    let (_, payload) = split_zero(rest).ok_or("invalid iTXt translated keyword")?;
                    if payload.len() > maximum {
                        return Err("RO PNG metadata exceeds size limit".into());
                    }
                    *target = Some(payload);
                    if keyword == KEY {
                        project_chunk = Some(offset..end);
                    }
                }
            }
        }
        if kind == b"IEND" {
            if length != 0 || !saw_idat || end != bytes.len() {
                return Err("invalid PNG IEND or trailing data".into());
            }
            if skill_allocation.is_some() && (project.is_some() || original_cover.is_some()) {
                return Err("mixed RO PNG metadata schemas".into());
            }
            return Ok(Inspection {
                insert_at: insert_at.unwrap(),
                project,
                skill_allocation,
                project_chunk,
                original_cover,
            });
        }
        offset = end;
    }
}

fn split_zero(data: &[u8]) -> Option<(&[u8], &[u8])> {
    let index = data.iter().position(|&byte| byte == 0)?;
    Some((&data[..index], &data[index + 1..]))
}

/// Obtain the unmodified project object. The same JSON dispatcher used for
/// standalone saves must then determine whether it is legacy or native v3.
pub fn read_project_png(bytes: &[u8]) -> Result<Value, String> {
    let info = inspect(bytes)?;
    let payload = info.project.ok_or("PNG contains no RO project")?;
    let envelope: Value = serde_json::from_slice(payload).map_err(|e| e.to_string())?;
    if envelope.get("version").and_then(Value::as_u64) != Some(1) {
        return Err("unsupported project PNG envelope version".into());
    }
    envelope
        .get("project")
        .filter(|value| value.is_object())
        .cloned()
        .ok_or_else(|| "invalid project PNG envelope".into())
}

/// Embed into a fresh cover, retaining its original pixel data and chunks.
pub fn embed_project_png(cover: &[u8], project: &Value) -> Result<Vec<u8>, String> {
    embed_project_png_with_cover(cover, project, false)
}

/// Mark an explicitly selected cover independently of the V3 project schema.
/// Existing version-1 readers still read the unchanged project object.
pub fn embed_project_png_with_cover(
    cover: &[u8],
    project: &Value,
    custom: bool,
) -> Result<Vec<u8>, String> {
    embed_project_png_image(cover, project, custom, None)
}

/// Preserve a separate original image in a private ancillary chunk. Legacy
/// readers still obtain the same version-1 project envelope.
pub fn embed_project_png_combined(
    rendered: &[u8],
    project: &Value,
    original: &[u8],
) -> Result<Vec<u8>, String> {
    if original.len() > MAX_PROJECT {
        return Err("original cover exceeds 16 MiB".into());
    }
    let original_info = inspect(original)?;
    if original_info.project.is_some()
        || original_info.skill_allocation.is_some()
        || original_info.original_cover.is_some()
    {
        return Err("original cover contains project data".into());
    }
    embed_project_png_image(rendered, project, false, Some(original))
}

/// Embed the same independently versioned skill-allocation JSON as the
/// standalone file, never a complete Build or renderer-supplied metadata.
pub fn embed_skill_allocation_png(
    image: &[u8],
    file: &super::skill_allocation_json::SkillAllocationFile,
) -> Result<Vec<u8>, String> {
    let info = inspect(image)?;
    if info.project.is_some() || info.skill_allocation.is_some() || info.original_cover.is_some() {
        return Err("image already contains RO metadata".into());
    }
    let payload = file.encode()?;
    if payload.len() > super::skill_allocation_json::MAX_BYTES {
        return Err("skill allocation exceeds size limit".into());
    }
    let mut metadata = SKILL_KEY.to_vec();
    metadata.extend_from_slice(&[0; 5]);
    metadata.extend_from_slice(&payload);
    let mut output = Vec::with_capacity(image.len() + metadata.len() + 12);
    output.extend_from_slice(&image[..info.insert_at]);
    append_chunk(&mut output, b"iTXt", &metadata)?;
    output.extend_from_slice(&image[info.insert_at..]);
    Ok(output)
}

pub fn read_skill_allocation_png(
    bytes: &[u8],
) -> Result<super::skill_allocation_json::SkillAllocationFile, String> {
    let info = inspect(bytes)?;
    let payload = info
        .skill_allocation
        .ok_or("PNG contains no RO skill allocation")?;
    super::skill_allocation_json::SkillAllocationFile::decode(payload)
}

fn append_chunk(output: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) -> Result<(), String> {
    let length = u32::try_from(data.len()).map_err(|_| "invalid PNG chunk length")?;
    output.extend_from_slice(&length.to_be_bytes());
    let checksum_start = output.len();
    output.extend_from_slice(kind);
    output.extend_from_slice(data);
    let checksum = crc32(&output[checksum_start..]);
    output.extend_from_slice(&checksum.to_be_bytes());
    Ok(())
}

fn embed_project_png_image(
    cover: &[u8],
    project: &Value,
    custom: bool,
    original: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    let info = inspect(cover)?;
    if info.project.is_some() || info.skill_allocation.is_some() || info.original_cover.is_some() {
        return Err("cover already contains project metadata".into());
    }
    if !project.is_object() {
        return Err("project must be a JSON object".into());
    }
    let mut envelope = json!({"version": 1, "project": project});
    if custom {
        envelope["cover"] = json!("custom");
    } else if original.is_some() {
        envelope["cover"] = json!("combined");
    }
    let payload = serde_json::to_vec(&envelope).map_err(|e| e.to_string())?;
    if payload.len() > MAX_PROJECT {
        return Err("project metadata exceeds 16 MiB".into());
    }
    let mut metadata = KEY.to_vec();
    metadata.extend_from_slice(&[0; 5]);
    metadata.extend_from_slice(&payload);
    let mut output = Vec::with_capacity(
        cover.len() + metadata.len() + original.map_or(0, |b| b.len() + 12) + 12,
    );
    output.extend_from_slice(&cover[..info.insert_at]);
    append_chunk(&mut output, b"iTXt", &metadata)?;
    if let Some(original) = original {
        append_chunk(&mut output, COVER_CHUNK, original)?;
    }
    output.extend_from_slice(&cover[info.insert_at..]);
    Ok(output)
}

/// Restore the selected cover without passing project metadata to the
/// renderer or embedding it a second time. Legacy/default reports are not
/// treated as user-selected character images.
pub fn custom_project_cover(bytes: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let info = inspect(bytes)?;
    let Some(payload) = info.project else {
        return Ok(None);
    };
    let envelope: Value = serde_json::from_slice(payload).map_err(|e| e.to_string())?;
    if envelope.get("version").and_then(Value::as_u64) != Some(1) {
        return Ok(None);
    }
    match envelope.get("cover").and_then(Value::as_str) {
        Some("combined") => {
            let original = info.original_cover.ok_or("missing original cover")?;
            let nested = inspect(original)?;
            if nested.project.is_some()
                || nested.skill_allocation.is_some()
                || nested.original_cover.is_some()
            {
                return Err("original cover contains project data".into());
            }
            return Ok(Some(original.to_vec()));
        }
        Some("custom") if info.original_cover.is_none() => {}
        Some("custom") => return Err("unexpected original cover chunk".into()),
        _ => return Ok(None),
    }
    let range = info
        .project_chunk
        .ok_or("missing project image metadata range")?;
    let mut image = Vec::with_capacity(bytes.len() - range.len());
    image.extend_from_slice(&bytes[..range.start]);
    image.extend_from_slice(&bytes[range.end..]);
    Ok(Some(image))
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};

    fn cover() -> Vec<u8> {
        // One-pixel PNG fixture; generated independently of the Rust writer.
        STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")
            .unwrap()
    }

    #[test]
    fn crc_reference_and_roundtrip() {
        assert_eq!(crc32(b"123456789"), 0xcbf43926);
        let image = cover();
        let payload = json!({"_roitemsearch_build":{"version":3},"equipment":[],"name":"測試"});
        let output = embed_project_png(&image, &payload).unwrap();
        assert_eq!(read_project_png(&output).unwrap(), payload);
        // Excluding the inserted metadata chunk, bytes are identical.
        let at = inspect(&image).unwrap().insert_at;
        let additional = output.len() - image.len();
        assert_eq!(&output[..at], &image[..at]);
        assert_eq!(&output[at + additional..], &image[at..]);
        assert!(read_project_png(&image).is_err());
        assert!(embed_project_png(&output, &payload).is_err());
    }

    #[test]
    fn custom_cover_marker_is_outside_v3_and_recovers_exact_pixels() {
        let image = cover();
        let project = json!({"_roitemsearch_build":{"version":3},"equipment":[]});
        let default = embed_project_png(&image, &project).unwrap();
        assert_eq!(custom_project_cover(&default).unwrap(), None);
        let custom = embed_project_png_with_cover(&image, &project, true).unwrap();
        assert_eq!(read_project_png(&custom).unwrap(), project);
        assert_eq!(custom_project_cover(&custom).unwrap(), Some(image));
    }

    #[test]
    fn combined_report_restores_only_original_cover() {
        let report = cover();
        let original = cover();
        let project = json!({"build": 1});
        let combined = embed_project_png_combined(&report, &project, &original).unwrap();
        assert_eq!(read_project_png(&combined).unwrap(), project);
        assert_eq!(
            custom_project_cover(&combined).unwrap(),
            Some(original.clone())
        );
        assert!(embed_project_png_combined(&report, &project, &combined).is_err());
        let reopened = custom_project_cover(&combined).unwrap().unwrap();
        let resaved = embed_project_png_combined(&report, &project, &reopened).unwrap();
        assert_eq!(resaved, combined);
        let plain = embed_project_png(&report, &project).unwrap();
        assert_eq!(custom_project_cover(&plain).unwrap(), None);
    }

    #[test]
    fn skill_allocation_png_is_separate_and_preserves_raster() {
        use super::super::skill_allocation_json::SkillAllocationFile;
        use crate::skill_allocation::LearnedSkill;
        let image = cover();
        let levels = vec![LearnedSkill { id: 5460, level: 3 }];
        let file = SkillAllocationFile::new(42, levels.clone());
        let encoded = embed_skill_allocation_png(&image, &file).unwrap();
        assert_eq!(read_skill_allocation_png(&encoded).unwrap().skills, levels);
        let at = inspect(&image).unwrap().insert_at;
        let extra = encoded.len() - image.len();
        assert_eq!(&encoded[at + extra..], &image[at..]);
        assert!(read_project_png(&encoded).is_err());
        assert!(embed_project_png(&encoded, &json!({"x":1})).is_err());
        assert!(
            read_skill_allocation_png(&embed_project_png(&image, &json!({"x":1})).unwrap())
                .is_err()
        );
        assert!(embed_skill_allocation_png(&encoded, &file).is_err());
        let mut corrupt = encoded;
        let end = corrupt.len() - 1;
        corrupt[end] ^= 1;
        assert!(read_skill_allocation_png(&corrupt).is_err());
    }

    #[test]
    fn rejects_corruption_even_after_the_project_chunk() {
        let mut output = embed_project_png(&cover(), &json!({"test": 1})).unwrap();
        let last = output.len() - 1;
        output[last] ^= 1;
        assert!(read_project_png(&output).is_err());
        assert!(read_project_png(&output[..last]).is_err());
    }
}
