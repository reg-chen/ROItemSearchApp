//! Independent RRF v5 replay reader. No calculation-Core dependency.
pub mod actor;
pub mod import;
pub mod observation;
pub mod packet;
pub mod random_options;

use serde::Serialize;
use std::fmt;

const HEADER_SIZE: usize = 112;
const CONTAINER_COUNT: usize = 24;
const DESCRIPTOR_SIZE: usize = 10;
const TABLE_END: usize = HEADER_SIZE + CONTAINER_COUNT * DESCRIPTOR_SIZE;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplayError {
    HeaderIncomplete,
    InvalidDate,
    UnsupportedVersion(u8),
    TableIncomplete,
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ReplayError {}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub struct Date {
    pub year: i16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl Date {
    fn valid(self) -> bool {
        let days = match self.month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if self.year % 4 == 0 && (self.year % 100 != 0 || self.year % 400 == 0) => 29,
            2 => 28,
            _ => 0,
        };
        (1..=9999).contains(&self.year)
            && (1..=days).contains(&self.day)
            && self.hour < 24
            && self.minute < 60
            && self.second < 60
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ReplayHeader {
    pub version: u8,
    pub signature: Vec<u8>,
    pub date: Date,
    pub date_unused: u8,
    pub prefix: Vec<u8>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ContainerDescriptor {
    pub index: usize,
    pub container_type: u16,
    pub length: i32,
    pub offset: i32,
    pub real_length: usize,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ReplayChunk {
    pub container_type: u16,
    pub container_name: String,
    pub chunk_id: i16,
    pub data: Vec<u8>,
    pub index: usize,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct RawPacket {
    pub record_id: i32,
    pub time_ms: i32,
    pub data: Vec<u8>,
    pub header: u16,
    pub index: usize,
    pub stream_offset: usize,
}

impl RawPacket {
    pub fn packet_name(&self) -> String {
        packet::packet_name(self.header)
    }

    pub fn timestamp(&self) -> String {
        let ms = self.time_ms.max(0);
        format!(
            "+{:02}:{:02}:{:02}:{:03}",
            ms / 3_600_000,
            ms / 60_000 % 60,
            ms / 1000 % 60,
            ms % 1000
        )
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ReplaySnapshot {
    pub file_size: usize,
    pub header: ReplayHeader,
    pub containers: Vec<ContainerDescriptor>,
    pub packets: Vec<RawPacket>,
    pub chunks: Vec<ReplayChunk>,
    pub partial_packet: bool,
    pub partial_chunk: bool,
}
impl ReplaySnapshot {
    pub fn chunks_for(&self, kind: u16) -> impl Iterator<Item = &ReplayChunk> {
        self.chunks.iter().filter(move |c| c.container_type == kind)
    }
}

pub fn container_name(kind: u16) -> String {
    match kind {
        0 => "None",
        1 => "PacketStream",
        2 => "ReplayData",
        3 => "Session",
        4 => "Status",
        6 => "Quests",
        7 => "GroupAndFriends",
        8 => "Items",
        9 => "UnknownContainingPet",
        14 => "InitialPackets",
        17 => "Efst",
        _ => return format!("Unknown_{kind}"),
    }
    .into()
}

/// RRF transforms complete little-endian words only; arithmetic wraps at 32 bits.
pub fn crypt_rrf(date: Date, bytes: &[u8]) -> Vec<u8> {
    let year = date.year.to_le_bytes();
    let a = i32::from_le_bytes([year[0], year[1], date.month, date.day]) >> 5;
    let b = i32::from_le_bytes([0, date.hour, date.minute, date.second]) >> 3;
    let mut output = bytes.to_vec();
    for (index, word) in output.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let mask = a.wrapping_add(index as i32).wrapping_add(1).wrapping_mul(b);
        let old = i32::from_le_bytes(*word);
        word.copy_from_slice(&(old ^ mask).to_le_bytes());
    }
    output
}

pub fn read(bytes: &[u8]) -> Result<ReplaySnapshot, ReplayError> {
    if bytes.len() < HEADER_SIZE {
        return Err(ReplayError::HeaderIncomplete);
    }
    let date = Date {
        year: i16::from_le_bytes([bytes[104], bytes[105]]),
        month: bytes[106],
        day: bytes[107],
        hour: bytes[109],
        minute: bytes[110],
        second: bytes[111],
    };
    if !date.valid() {
        return Err(ReplayError::InvalidDate);
    }
    if bytes[100] != 5 {
        return Err(ReplayError::UnsupportedVersion(bytes[100]));
    }
    if bytes.len() < TABLE_END {
        return Err(ReplayError::TableIncomplete);
    }
    let header = ReplayHeader {
        version: bytes[100],
        signature: bytes[101..104].to_vec(),
        date,
        date_unused: bytes[108],
        prefix: bytes[..100].to_vec(),
    };
    let mut result = ReplaySnapshot {
        file_size: bytes.len(),
        header,
        containers: Vec::with_capacity(CONTAINER_COUNT),
        packets: Vec::new(),
        chunks: Vec::new(),
        partial_packet: false,
        partial_chunk: false,
    };
    for (index, descriptor) in bytes[HEADER_SIZE..TABLE_END]
        .as_chunks::<DESCRIPTOR_SIZE>()
        .0
        .iter()
        .enumerate()
    {
        let kind = u16::from_le_bytes(descriptor[..2].try_into().unwrap());
        let length = i32::from_le_bytes(descriptor[2..6].try_into().unwrap());
        let offset = i32::from_le_bytes(descriptor[6..10].try_into().unwrap());
        let real_length = match length {
            n if n < 0 => 0,
            0 if offset > 0 => bytes.len().saturating_sub(offset as usize),
            n => n as usize,
        };
        result.containers.push(ContainerDescriptor {
            index,
            container_type: kind,
            length,
            offset,
            real_length,
        });
        if offset <= 0 || offset as usize >= bytes.len() || real_length == 0 {
            continue;
        }
        let offset = offset as usize;
        let available = real_length.min(bytes.len() - offset);
        let content = &bytes[offset..offset + available];
        if kind == 1 {
            result.partial_packet |=
                read_packets(content, date, &mut result.packets) || available < real_length;
        } else if length > 0 {
            let decoded = crypt_rrf(date, content);
            result.partial_chunk |=
                read_chunks(&decoded, kind, &mut result.chunks) || available < real_length;
        }
    }
    Ok(result)
}

fn read_packets(bytes: &[u8], date: Date, packets: &mut Vec<RawPacket>) -> bool {
    let mut pos = 0;
    while pos < bytes.len() {
        let Some(header) = bytes.get(pos..pos.saturating_add(10)) else {
            return true;
        };
        let record_id = i32::from_le_bytes(header[..4].try_into().unwrap());
        let time_ms = i32::from_le_bytes(header[4..8].try_into().unwrap());
        let length = u16::from_le_bytes(header[8..10].try_into().unwrap()) as usize;
        let data_pos = pos + 10;
        let Some(data) = bytes.get(data_pos..data_pos.saturating_add(length)) else {
            return true;
        };
        let data = crypt_rrf(date, data);
        let header = data
            .get(..2)
            .map(|p| u16::from_le_bytes(p.try_into().unwrap()))
            .unwrap_or(0);
        packets.push(RawPacket {
            record_id,
            time_ms,
            data,
            header,
            index: packets.len(),
            stream_offset: pos,
        });
        pos = data_pos + length;
    }
    false
}

fn read_chunks(bytes: &[u8], kind: u16, chunks: &mut Vec<ReplayChunk>) -> bool {
    let mut pos: usize = 0;
    let mut index = 0;
    while pos < bytes.len() {
        let Some(header) = bytes.get(pos..pos.saturating_add(6)) else {
            return true;
        };
        let chunk_id = i16::from_le_bytes(header[..2].try_into().unwrap());
        let length = i32::from_le_bytes(header[2..6].try_into().unwrap());
        if length < 0 {
            return true;
        }
        let data_pos = pos + 6;
        let Some(data) = bytes.get(data_pos..data_pos.saturating_add(length as usize)) else {
            return true;
        };
        chunks.push(ReplayChunk {
            container_type: kind,
            container_name: container_name(kind),
            chunk_id,
            data: data.to_vec(),
            index,
        });
        pos = data_pos + length as usize;
        index += 1;
    }
    false
}

/// Snapshot comparison deliberately checks the complete stable packet prefix,
/// unlike the legacy last-anchor shortcut, so earlier rewrites are not missed.
#[derive(Default)]
pub struct IncrementalReader {
    previous: Option<ReplaySnapshot>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeltaMode {
    Full,
    Delta,
    None,
}
pub struct ReplayDelta<'a> {
    pub mode: DeltaMode,
    pub packets: &'a [RawPacket],
    pub snapshot: &'a ReplaySnapshot,
}
impl IncrementalReader {
    /// Feed an immutable byte snapshot from the caller's file service.
    /// Invalid/incomplete headers leave the prior state untouched.
    pub fn poll(&mut self, bytes: &[u8]) -> Result<ReplayDelta<'_>, ReplayError> {
        let current = read(bytes)?;
        let (mode, start) = match &self.previous {
            Some(old) if old == &current => (DeltaMode::None, current.packets.len()),
            Some(old)
                if old.header.signature == current.header.signature
                    && old.header.date == current.header.date
                    && old.header.version == current.header.version
                    && current.packets.starts_with(&old.packets) =>
            {
                (DeltaMode::Delta, old.packets.len())
            }
            _ => (DeltaMode::Full, 0),
        };
        self.previous = Some(current);
        let snapshot = self.previous.as_ref().unwrap();
        Ok(ReplayDelta {
            mode,
            packets: &snapshot.packets[start..],
            snapshot,
        })
    }

    pub fn reset(&mut self) {
        self.previous = None;
    }
}

pub mod viewer_packets;
