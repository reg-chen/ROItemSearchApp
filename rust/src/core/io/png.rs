//! The frozen desktop's project-image container: uncompressed PNG iTXt with
//! the ROItemSearchProject keyword and a version-1 JSON envelope.
//! This module does not decode pixels or evaluate project contents.
use serde_json::{json, Value};

const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const KEY: &[u8] = b"ROItemSearchProject";
const MAX_CHUNK: usize = 64 * 1024 * 1024;
const MAX_PROJECT: usize = 16 * 1024 * 1024;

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
    project_chunk: Option<std::ops::Range<usize>>,
}

fn inspect(bytes: &[u8]) -> Result<Inspection<'_>, String> {
    if !bytes.starts_with(SIGNATURE) {
        return Err("invalid PNG signature".into());
    }
    let mut offset = SIGNATURE.len();
    let mut insert_at = None;
    let mut project = None;
    let mut project_chunk = None;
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
        if kind == b"iTXt" {
            if let Some((keyword, tail)) = split_zero(data) {
                if keyword == KEY {
                    if project.is_some() {
                        return Err("duplicate project metadata".into());
                    }
                    // PNG iTXt contains two raw compression bytes, then two
                    // NUL-terminated fields (language and translated keyword).
                    let rest = tail
                        .strip_prefix(&[0, 0])
                        .ok_or("unsupported compressed project metadata")?;
                    let (_, rest) = split_zero(rest).ok_or("invalid iTXt language field")?;
                    let (_, payload) = split_zero(rest).ok_or("invalid iTXt translated keyword")?;
                    if payload.len() > MAX_PROJECT {
                        return Err("project metadata exceeds 16 MiB".into());
                    }
                    project = Some(payload);
                    project_chunk = Some(offset..end);
                }
            }
        }
        if kind == b"IEND" {
            if length != 0 || !saw_idat || end != bytes.len() {
                return Err("invalid PNG IEND or trailing data".into());
            }
            return Ok(Inspection {
                insert_at: insert_at.unwrap(),
                project,
                project_chunk,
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
    let info = inspect(cover)?;
    if info.project.is_some() {
        return Err("cover already contains project metadata".into());
    }
    if !project.is_object() {
        return Err("project must be a JSON object".into());
    }
    let mut envelope = json!({"version": 1, "project": project});
    if custom {
        envelope["cover"] = json!("custom");
    }
    let payload = serde_json::to_vec(&envelope).map_err(|e| e.to_string())?;
    if payload.len() > MAX_PROJECT {
        return Err("project metadata exceeds 16 MiB".into());
    }
    let mut metadata = KEY.to_vec();
    metadata.extend_from_slice(&[0; 5]);
    metadata.extend_from_slice(&payload);
    let mut output = Vec::with_capacity(cover.len() + metadata.len() + 12);
    output.extend_from_slice(&cover[..info.insert_at]);
    let length = u32::try_from(metadata.len()).map_err(|_| "invalid metadata length")?;
    output.extend_from_slice(&length.to_be_bytes());
    let checksum_start = output.len();
    output.extend_from_slice(b"iTXt");
    output.extend_from_slice(&metadata);
    let checksum = crc32(&output[checksum_start..]);
    output.extend_from_slice(&checksum.to_be_bytes());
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
    if envelope.get("version").and_then(Value::as_u64) != Some(1)
        || envelope.get("cover").and_then(Value::as_str) != Some("custom")
    {
        return Ok(None);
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
    fn rejects_corruption_even_after_the_project_chunk() {
        let mut output = embed_project_png(&cover(), &json!({"test": 1})).unwrap();
        let last = output.len() - 1;
        output[last] ^= 1;
        assert!(read_project_png(&output).is_err());
        assert!(read_project_png(&output[..last]).is_err());
    }
}
