//! Shared, bounded structural PNG inspection. Does not decode pixels, assign
//! meaning to ancillary chunks, or decide which raster formats or dimensions
//! are allowed by a particular caller.

pub const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const MAX_CHUNK: usize = 64 * 1024 * 1024;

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

pub(super) fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc = (crc >> 8) ^ CRC_TABLE[((crc ^ u32::from(byte)) & 255) as usize];
    }
    !crc
}

/// A checked chunk, borrowing the source bytes. The range includes the length,
/// type, payload and CRC, so an IO adapter can preserve or remove it exactly.
pub struct Chunk<'a> {
    pub kind: &'a [u8; 4],
    pub data: &'a [u8],
    pub range: std::ops::Range<usize>,
}

impl Chunk<'_> {
    pub fn dimensions(&self) -> Option<(u32, u32)> {
        if self.kind != b"IHDR" || self.data.len() != 13 {
            return None;
        }
        Some((
            u32::from_be_bytes(self.data[..4].try_into().unwrap()),
            u32::from_be_bytes(self.data[4..8].try_into().unwrap()),
        ))
    }
}

/// Walk each chunk without copying or allocating a list. The visitor may
/// reject a chunk according to the calling adapter's policy. Success verifies
/// framing, CRC, a single leading IHDR, presence of IDAT and a terminating
/// empty IEND with no trailing bytes. It is not a pixel/DEFLATE decoder.
pub fn visit_chunks<'a>(
    bytes: &'a [u8],
    mut visit: impl FnMut(Chunk<'a>) -> Result<(), String>,
) -> Result<(), String> {
    if !bytes.starts_with(SIGNATURE) {
        return Err("invalid PNG signature".into());
    }
    let mut offset = SIGNATURE.len();
    let mut saw_idat = false;
    loop {
        let data_start = offset.checked_add(8).ok_or("PNG length overflow")?;
        let header = bytes
            .get(offset..data_start)
            .ok_or("truncated PNG chunk header")?;
        let length = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
        if length > MAX_CHUNK {
            return Err("PNG chunk exceeds 64 MiB".into());
        }
        let kind: &[u8; 4] = header[4..].try_into().unwrap();
        if !kind.iter().all(u8::is_ascii_alphabetic) {
            return Err("invalid PNG chunk type".into());
        }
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
        if offset == SIGNATURE.len() {
            if kind != b"IHDR" || length != 13 {
                return Err("PNG must begin with a 13-byte IHDR".into());
            }
        } else if kind == b"IHDR" {
            return Err("duplicate PNG IHDR".into());
        }
        if kind == b"IDAT" {
            saw_idat = true;
        }
        let last = kind == b"IEND";
        if last && (length != 0 || !saw_idat || end != bytes.len()) {
            return Err("invalid PNG IEND or trailing data".into());
        }
        visit(Chunk {
            kind,
            data,
            range: offset..end,
        })?;
        if last {
            return Ok(());
        }
        offset = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Structural fixture only: pixel decompression is not this layer's job.
    const HEADER: &[u8] = &[0, 0, 0, 1, 0, 0, 0, 2, 8, 2, 0, 0, 0];

    fn fixture(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut png = SIGNATURE.to_vec();
        for (kind, data) in chunks {
            png.extend_from_slice(&(data.len() as u32).to_be_bytes());
            let start = png.len();
            png.extend_from_slice(*kind);
            png.extend_from_slice(data);
            png.extend_from_slice(&crc32(&png[start..]).to_be_bytes());
        }
        png
    }

    #[test]
    fn borrows_checked_chunk_ranges_and_preserves_adapter_policy() {
        let png = fixture(&[
            (b"IHDR", HEADER),
            (b"tEXt", b"comment\0example"),
            (b"IDAT", b"a"),
            (b"IDAT", b"b"),
            (b"IEND", b""),
        ]);
        let mut end = SIGNATURE.len();
        let mut kinds = Vec::new();
        visit_chunks(&png, |chunk| {
            assert_eq!(chunk.range.start, end);
            assert_eq!(
                &png[chunk.range.start + 4..chunk.range.start + 8],
                chunk.kind
            );
            assert_eq!(&png[chunk.range.start + 8..chunk.range.end - 4], chunk.data);
            if chunk.kind == b"IHDR" {
                assert_eq!(chunk.dimensions(), Some((1, 2)));
            } else {
                assert_eq!(chunk.dimensions(), None);
            }
            end = chunk.range.end;
            kinds.push(*chunk.kind);
            Ok(())
        })
        .unwrap();
        assert_eq!(end, png.len());
        assert_eq!(kinds, [*b"IHDR", *b"tEXt", *b"IDAT", *b"IDAT", *b"IEND"]);
        let result = visit_chunks(&png, |chunk| {
            if chunk.kind == b"tEXt" {
                return Err("adapter policy rejected metadata".into());
            }
            Ok(())
        });
        assert_eq!(result.unwrap_err(), "adapter policy rejected metadata");
    }

    #[test]
    fn rejects_bad_crc_lengths_and_frame_order() {
        let valid = fixture(&[(b"IHDR", HEADER), (b"IDAT", b"x"), (b"IEND", b"")]);
        for end in 0..valid.len() {
            assert!(visit_chunks(&valid[..end], |_| Ok(())).is_err());
        }
        let mut corrupt = valid.clone();
        corrupt[41] ^= 1; // IDAT payload, not the stored CRC
        assert_eq!(
            visit_chunks(&corrupt, |_| Ok(())).unwrap_err(),
            "PNG CRC mismatch"
        );
        let mut oversized = valid.clone();
        oversized[8..12].copy_from_slice(&((MAX_CHUNK + 1) as u32).to_be_bytes());
        assert_eq!(
            visit_chunks(&oversized, |_| Ok(())).unwrap_err(),
            "PNG chunk exceeds 64 MiB"
        );
        let mut trailing = valid;
        trailing.push(0);
        assert!(visit_chunks(&trailing, |_| Ok(())).is_err());

        for malformed in [
            fixture(&[(b"IDAT", b"x"), (b"IEND", b"")]),
            fixture(&[(b"IHDR", b"x"), (b"IDAT", b"x"), (b"IEND", b"")]),
            fixture(&[
                (b"IHDR", HEADER),
                (b"IHDR", HEADER),
                (b"IDAT", b"x"),
                (b"IEND", b""),
            ]),
            fixture(&[(b"IHDR", HEADER), (b"IDAT", b"x"), (b"IEND", b"x")]),
            fixture(&[(b"IHDR", HEADER), (b"IEND", b"")]),
            fixture(&[
                (b"IHDR", HEADER),
                (b"bad1", b"x"),
                (b"IDAT", b"x"),
                (b"IEND", b""),
            ]),
        ] {
            assert!(visit_chunks(&malformed, |_| Ok(())).is_err());
        }
    }
}
