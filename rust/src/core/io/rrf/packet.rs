//! Numeric packet projections for recorded hits. We preserve raw packet bytes
//! in the reader and never infer simulated damage or localization here.
use super::RawPacket;
use serde::Serialize;

pub fn packet_name(header: u16) -> String {
    match header {
        0x0080 => "HEADER_ZC_NOTIFY_VANISH",
        0x00b0 => "HEADER_ZC_PAR_CHANGE",
        0x0117 => "HEADER_ZC_NOTIFY_GROUNDSKILL",
        0x0141 => "HEADER_ZC_COUPLESTATUS",
        0x0196 => "HEADER_ZC_MSG_STATE_CHANGE",
        0x01de => "HEADER_ZC_NOTIFY_SKILL2",
        0x02e1 | 0x08c8 => "HEADER_ZC_NOTIFY_ACT3",
        0x043f => "HEADER_ZC_MSG_STATE_CHANGE2",
        0x0915 | 0x09fd => "HEADER_ZC_NOTIFY_MOVEENTRY11",
        0x0983 => "HEADER_ZC_MSG_STATE_CHANGE3",
        0x09fe => "HEADER_ZC_NOTIFY_NEWENTRY11",
        0x09ff => "HEADER_ZC_NOTIFY_STANDENTRY11",
        0x0add => "HEADER_物品掉落",
        0x0195 => "HEADER_ZC_ACK_REQNAMEALL",
        0x0a30 => "HEADER_ZC_ACK_REQNAMEALL2",
        _ => return format!("HEADER_0x{header:04X}"),
    }
    .into()
}

fn bytes<const N: usize>(data: &[u8], offset: usize) -> [u8; N] {
    data.get(offset..offset + N)
        .map(|s| s.try_into().unwrap())
        .unwrap_or([0; N])
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RecordedHit {
    pub packet_index: usize,
    pub time_ms: i32,
    pub packet_header: u16,
    pub skill_id: u16,
    pub source_aid: u32,
    pub target_did: u32,
    pub start_time: u32,
    pub attack_mt: i32,
    pub attacked_mt: i32,
    pub damage: i32,
    pub damage2: Option<i32>,
    pub level: i16,
    pub hit_count: i16,
    pub action: u8,
    pub is_sp_damage: Option<u8>,
    pub unparsed_tail: Vec<u8>,
}

/// A frame insufficient for its known packet header is not an actual hit.
/// The original presentation decoder supplies zero defaults for these frames;
/// we instead leave them in RawPacket and return None for hit aggregation.
pub fn decode_hit(packet: &RawPacket) -> Option<RecordedHit> {
    let b = &packet.data;
    let u16at = |o| u16::from_le_bytes(bytes(b, o));
    let i16at = |o| i16::from_le_bytes(bytes(b, o));
    let u32at = |o| u32::from_le_bytes(bytes(b, o));
    let i32at = |o| i32::from_le_bytes(bytes(b, o));
    let u8at = |o| b.get(o).copied().unwrap_or(0);
    let (
        skill,
        source,
        target,
        start,
        attack,
        attacked,
        damage,
        damage2,
        level,
        hits,
        action,
        sp,
        consumed,
    ) = match packet.header {
        0x08c8 if b.len() >= 34 => (
            0,
            u32at(2),
            u32at(6),
            u32at(10),
            i32at(14),
            i32at(18),
            i32at(22),
            Some(i32at(30)),
            1,
            i16at(27).max(1),
            u8at(29),
            Some(u8at(26)),
            34,
        ),
        0x02e1 if b.len() >= 33 => (
            0,
            u32at(2),
            u32at(6),
            u32at(10),
            i32at(14),
            i32at(18),
            i32at(22),
            Some(i32at(29)),
            1,
            i16at(26).max(1),
            u8at(28),
            Some(0),
            33,
        ),
        0x01de if b.len() >= 33 => (
            u16at(2),
            u32at(4),
            u32at(8),
            u32at(12),
            i32at(16),
            i32at(20),
            i32at(24),
            None,
            i16at(28),
            i16at(30),
            u8at(32),
            None,
            33,
        ),
        _ => return None,
    };
    Some(RecordedHit {
        packet_index: packet.index,
        time_ms: packet.time_ms,
        packet_header: packet.header,
        skill_id: skill,
        source_aid: source,
        target_did: target,
        start_time: start,
        attack_mt: attack,
        attacked_mt: attacked,
        damage,
        damage2,
        level,
        hit_count: hits,
        action,
        is_sp_damage: sp,
        unparsed_tail: b[consumed..].to_vec(),
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GroundCast {
    pub packet_index: usize,
    pub time_ms: i32,
    pub skill_id: u16,
    pub source_aid: u32,
    pub level: i16,
    pub x: i16,
    pub y: i16,
    pub start_time: u32,
    pub unparsed_tail: Vec<u8>,
}

pub fn decode_ground_cast(packet: &RawPacket) -> Option<GroundCast> {
    let b = &packet.data;
    if packet.header != 0x0117 || b.len() < 18 {
        return None;
    }
    Some(GroundCast {
        packet_index: packet.index,
        time_ms: packet.time_ms,
        skill_id: u16::from_le_bytes(bytes(b, 2)),
        source_aid: u32::from_le_bytes(bytes(b, 4)),
        level: i16::from_le_bytes(bytes(b, 8)),
        x: i16::from_le_bytes(bytes(b, 10)),
        y: i16::from_le_bytes(bytes(b, 12)),
        start_time: u32::from_le_bytes(bytes(b, 14)),
        unparsed_tail: b[18..].to_vec(),
    })
}
