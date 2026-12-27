//! Typed observed drop and vanish frames; no inferred drop ownership.
use super::RawPacket;
use serde::Serialize;
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub struct DropFrame {
    pub aid: u32,
    pub item_id: u32,
    pub item_type: u16,
    pub is_identified: u8,
    pub x: i16,
    pub y: i16,
    pub sub_x: u8,
    pub sub_y: u8,
    pub amount: i16,
    pub show_drop_effect: u8,
    pub drop_effect_mode: i16,
}
pub fn drop_frame(p: &RawPacket) -> Option<DropFrame> {
    let d = &p.data;
    if p.header != 0x0add || d.len() < 24 {
        return None;
    }
    let u32_at = |i: usize| u32::from_le_bytes(d[i..i + 4].try_into().unwrap());
    let u16_at = |i: usize| u16::from_le_bytes(d[i..i + 2].try_into().unwrap());
    let i16_at = |i: usize| i16::from_le_bytes(d[i..i + 2].try_into().unwrap());
    Some(DropFrame {
        aid: u32_at(2),
        item_id: u32_at(6),
        item_type: u16_at(10),
        is_identified: d[12],
        x: i16_at(13),
        y: i16_at(15),
        sub_x: d[17],
        sub_y: d[18],
        amount: i16_at(19),
        show_drop_effect: d[21],
        drop_effect_mode: i16_at(22),
    })
}
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub struct VanishFrame {
    pub aid: u32,
    pub mode: u8,
}
pub fn vanish_frame(p: &RawPacket) -> Option<VanishFrame> {
    (p.header == 0x0080 && p.data.len() >= 7).then(|| VanishFrame {
        aid: u32::from_le_bytes(p.data[2..6].try_into().unwrap()),
        mode: p.data[6],
    })
}
