//! Typed projections of observed replay frames. Packet layout and bounds are
//! handled here, not by the replay source/HP/status analytics.
use super::{packet::decode_hit, RawPacket};

fn u16_at(d: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(d[offset..offset + 2].try_into().unwrap())
}
fn u32_at(d: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(d[offset..offset + 4].try_into().unwrap())
}
fn i32_at(d: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes(d[offset..offset + 4].try_into().unwrap())
}
pub fn session_actor(data: &[u8]) -> Option<u32> {
    (data.len() >= 4).then(|| u32_at(data, 0))
}
pub fn actor_id(data: &[u8]) -> Option<u32> {
    (data.len() >= 13 && matches!(u16_at(data, 0), 0x09fd..=0x09ff)).then(|| u32_at(data, 5))
}
pub fn unit_owner(data: &[u8]) -> Option<(u32, u32)> {
    if data.len() < 2 {
        return None;
    }
    let (size, offset) = match u16_at(data, 0) {
        0x011f => (16, 2),
        0x01c9 => (97, 2),
        0x08c7 => (20, 4),
        0x099f | 0x09ca => (23, 4),
        0x0bc8 => (27, 4),
        _ => return None,
    };
    if data.len() != size || (offset == 4 && usize::from(u16_at(data, 2)) != size) {
        return None;
    }
    let unit = u32_at(data, offset);
    let owner = u32_at(data, offset + 4);
    (unit != 0 && owner != 0 && unit != owner).then_some((unit, owner))
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFrame {
    Retire { unit: u32 },
    Reset,
    Cast { skill: u16, source: u32 },
}
pub fn source_frame(packet: &RawPacket) -> Option<SourceFrame> {
    let d = &packet.data;
    match packet.header {
        0x0120 if d.len() == 6 => Some(SourceFrame::Retire { unit: u32_at(d, 2) }),
        0x0091 | 0x0092 | 0x0ac7 => Some(SourceFrame::Reset),
        0x0117 if d.len() >= 18 => Some(SourceFrame::Cast {
            skill: u16_at(d, 2),
            source: u32_at(d, 4),
        }),
        _ => None,
    }
}

fn damaging_target(packet: &RawPacket) -> Option<u32> {
    let hit = decode_hit(packet)?;
    (hit.is_sp_damage.unwrap_or(0) == 0
        && (hit.damage > 0 || hit.damage2.unwrap_or(0) > 0)
        && hit.target_did != 0)
        .then_some(hit.target_did)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HpFrame {
    Reset,
    Vanish {
        aid: u32,
    },
    Monster {
        aid: u32,
        job: u16,
        hp: u32,
        maximum: u32,
    },
    Hp {
        aid: u32,
        hp: u32,
        maximum: u32,
        requires_monster: bool,
    },
    Sense {
        aid: u32,
    },
    SenseResult {
        job: u16,
        hp: u32,
    },
    Hit {
        aid: u32,
    },
}
pub fn hp_frame(packet: &RawPacket) -> Option<HpFrame> {
    let d = &packet.data;
    let op = packet.header;
    let actor_offset = match op {
        0x09fd => Some(79),
        0x09fe => Some(72),
        0x09ff => Some(73),
        _ => None,
    };
    if matches!(op, 0x0091 | 0x0092 | 0x0ac7) {
        Some(HpFrame::Reset)
    } else if op == 0x0080 && d.len() >= 6 {
        Some(HpFrame::Vanish { aid: u32_at(d, 2) })
    } else if let Some(offset) = actor_offset.filter(|offset| d.len() >= offset + 8 && d[4] == 5) {
        Some(HpFrame::Monster {
            aid: u32_at(d, 5),
            job: u16_at(d, 23),
            hp: u32_at(d, offset + 4),
            maximum: u32_at(d, offset),
        })
    } else if op == 0x0a36 && d.len() == 7 {
        (d[6] <= 20).then(|| HpFrame::Hp {
            aid: u32_at(d, 2),
            hp: d[6].into(),
            maximum: 20,
            requires_monster: false,
        })
    } else if matches!(op, 0x0977 | 0x080e) && d.len() == 14 {
        Some(HpFrame::Hp {
            aid: u32_at(d, 2),
            hp: u32_at(d, 6),
            maximum: u32_at(d, 10),
            requires_monster: op == 0x080e,
        })
    } else if op == 0x07fb && d.len() >= 16 && u16_at(d, 14) == 93 {
        Some(HpFrame::Sense { aid: u32_at(d, 6) })
    } else if op == 0x018c && d.len() == 29 {
        Some(HpFrame::SenseResult {
            job: u16_at(d, 2),
            hp: u32_at(d, 8),
        })
    } else {
        damaging_target(packet).map(|aid| HpFrame::Hit { aid })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusFrame {
    Hit {
        target: Option<u32>,
        damaging: Option<u32>,
    },
    Reset,
    Vanish {
        aid: u32,
    },
    Options {
        aid: u32,
        body: u16,
        health: u16,
    },
    Efst {
        aid: u32,
        id: u16,
        state: u8,
        total: u32,
        left: u32,
        parameter: Option<i32>,
        simple: bool,
    },
}
pub fn status_frame(packet: &RawPacket) -> Option<StatusFrame> {
    let d = &packet.data;
    let op = packet.header;
    if matches!(op, 0x01de | 0x02e1 | 0x08c8) {
        return Some(StatusFrame::Hit {
            target: (d.len() >= 12).then(|| u32_at(d, if op == 0x01de { 8 } else { 6 })),
            damaging: damaging_target(packet),
        });
    }
    if matches!(op, 0x0091 | 0x0092 | 0x0ac7) {
        return Some(StatusFrame::Reset);
    }
    if op == 0x0080 && d.len() >= 7 {
        return Some(StatusFrame::Vanish { aid: u32_at(d, 2) });
    }
    if op == 0x0229 && d.len() >= 15 {
        return Some(StatusFrame::Options {
            aid: u32_at(d, 2),
            body: u16_at(d, 6),
            health: u16_at(d, 8),
        });
    }
    if matches!(op, 0x09fd..=0x09ff) && d.len() >= 19 && d[4] == 5 {
        return Some(StatusFrame::Options {
            aid: u32_at(d, 5),
            body: u16_at(d, 15),
            health: u16_at(d, 17),
        });
    }
    let (aid, id, state, total, left, parameter) = match op {
        0x0984 if d.len() >= 28 => (
            u32_at(d, 2),
            u16_at(d, 6),
            1,
            u32_at(d, 8),
            u32_at(d, 12),
            Some(i32_at(d, 16)),
        ),
        0x0196 if d.len() >= 9 => (u32_at(d, 4), u16_at(d, 2), d[8], 0, 0, None),
        0x043f if d.len() >= 25 => (
            u32_at(d, 4),
            u16_at(d, 2),
            d[8],
            u32_at(d, 9),
            u32_at(d, 9),
            Some(i32_at(d, 13)),
        ),
        0x0983 if d.len() >= 29 => (
            u32_at(d, 4),
            u16_at(d, 2),
            d[8],
            u32_at(d, 9),
            u32_at(d, 13),
            Some(i32_at(d, 17)),
        ),
        _ => return None,
    };
    Some(StatusFrame::Efst {
        aid,
        id,
        state,
        total,
        left,
        parameter,
        simple: op == 0x0196,
    })
}
