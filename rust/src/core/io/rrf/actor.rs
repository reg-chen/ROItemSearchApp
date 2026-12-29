//! Actor entries (2018+ layouts) and group members, independent of UI labels.
use super::RawPacket;
use serde::Serialize;
use std::collections::BTreeMap;

const CP950: &[u8; 65536] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/data/binary/rrf_cp950.bin"
));
const BIG5: &[u8; 65536] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/data/binary/rrf_big5.bin"
));

fn legacy_decode(raw: &[u8], table: &[u8], replace: bool) -> Option<String> {
    let mut out = String::new();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] < 128 {
            out.push(char::from(raw[i]));
            i += 1;
            continue;
        }
        let value = raw
            .get(i + 1)
            .map(|&tail| {
                let code = usize::from(u16::from_be_bytes([raw[i], tail])) - 0x8000;
                u16::from_le_bytes([table[2 * code], table[2 * code + 1]])
            })
            .unwrap_or(0);
        if value == 0 {
            if !replace {
                return None;
            }
            out.push('\u{fffd}');
            i += 1;
        } else {
            out.push(char::from_u32(value.into())?);
            i += 2;
        }
    }
    Some(out)
}

pub(super) fn strict_cp950_name(raw: &[u8]) -> Option<String> {
    let raw = raw.split(|b| *b == 0).next()?;
    legacy_decode(raw, CP950, false).filter(|s| !s.is_empty())
}
fn actor_name(raw: &[u8]) -> String {
    let raw = raw.split(|&b| b == 0).next().unwrap_or_default();
    legacy_decode(raw, CP950, false)
        .or_else(|| legacy_decode(raw, BIG5, false))
        .or_else(|| std::str::from_utf8(raw).ok().map(str::to_owned))
        .or_else(|| legacy_decode(raw, CP950, true))
        .unwrap_or_default()
        .trim()
        .to_owned()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActorEntry {
    pub packet_header: u16,
    pub declared_size: u16,
    /// Numeric fields retain the frozen decoder's wire field names.
    pub fields: BTreeMap<&'static str, i64>,
    pub name: String,
    pub name_raw: Vec<u8>,
}

pub fn decode_actor_entry(p: &RawPacket) -> Option<ActorEntry> {
    let (name_start, kind) = match p.header {
        0x09fd | 0x0915 => (90, 0),
        0x09fe => (83, 1),
        0x09ff => (84, 2),
        _ => return None,
    };
    let data = &p.data;
    if data.len() < name_start {
        return None;
    }
    let declared_size = u16::from_le_bytes(data[2..4].try_into().unwrap());
    if usize::from(declared_size) < name_start || usize::from(declared_size) > data.len() {
        return None;
    }
    let mut fields = BTreeMap::new();
    macro_rules! field {
        ($t:ty, $key:ident, $offset:expr) => {
            fields.insert(
                stringify!($key),
                <$t>::from_le_bytes(
                    data[$offset..$offset + std::mem::size_of::<$t>()]
                        .try_into()
                        .unwrap(),
                ) as i64,
            );
        };
    }
    field!(u8, object_type, 4);
    field!(u32, aid, 5);
    field!(u32, gid, 9);
    field!(i16, speed, 13);
    field!(i16, body_state, 15);
    field!(i16, health_state, 17);
    field!(i32, effect_state, 19);
    field!(i16, job, 23);
    field!(u16, head, 25);
    field!(u32, weapon, 27);
    field!(u32, shield, 31);
    field!(u16, accessory, 35);
    if kind == 0 {
        field!(u32, move_start_time, 37);
        field!(u16, accessory2, 41);
        field!(u16, accessory3, 43);
        field!(i16, head_palette, 45);
        field!(i16, body_palette, 47);
        field!(i16, head_dir, 49);
        field!(u16, robe, 51);
        field!(u32, guild_id, 53);
        field!(i16, guild_emblem_ver, 57);
        field!(i16, honor, 59);
        field!(i32, virtue, 61);
        field!(u8, is_pk_mode, 65);
        field!(u8, sex, 66);
        let b = data[67..73]
            .iter()
            .map(|&v| i64::from(v))
            .collect::<Vec<_>>();
        fields.insert("from_x", (b[0] << 2) | (b[1] >> 6));
        fields.insert("from_y", ((b[1] & 63) << 4) | (b[2] >> 4));
        fields.insert("to_x", ((b[2] & 15) << 6) | (b[3] >> 2));
        fields.insert("to_y", ((b[3] & 3) << 8) | b[4]);
        fields.insert("move_sub_x", b[5] >> 4);
        fields.insert("move_sub_y", b[5] & 15);
        field!(u8, x_size, 73);
        field!(u8, y_size, 74);
        field!(i16, level, 75);
        field!(i16, font, 77);
        field!(i32, max_hp, 79);
        field!(i32, hp, 83);
        field!(u8, is_boss, 87);
        field!(u16, body, 88);
    } else {
        field!(u16, accessory2, 37);
        field!(u16, accessory3, 39);
        field!(i16, head_palette, 41);
        field!(i16, body_palette, 43);
        field!(i16, head_dir, 45);
        field!(u16, robe, 47);
        field!(u32, guild_id, 49);
        field!(i16, guild_emblem_ver, 53);
        field!(i16, honor, 55);
        field!(i32, virtue, 57);
        field!(u8, is_pk_mode, 61);
        field!(u8, sex, 62);
        let b = [
            i64::from(data[63]),
            i64::from(data[64]),
            i64::from(data[65]),
        ];
        fields.insert("x", (b[0] << 2) | (b[1] >> 6));
        fields.insert("y", ((b[1] & 63) << 4) | (b[2] >> 4));
        fields.insert("dir", b[2] & 15);
        field!(u8, x_size, 66);
        field!(u8, y_size, 67);
        if kind == 2 {
            field!(u8, state, 68);
        }
        let o = usize::from(kind == 2);
        field!(i16, level, 68 + o);
        field!(i16, font, 70 + o);
        field!(i32, max_hp, 72 + o);
        field!(i32, hp, 76 + o);
        field!(u8, is_boss, 80 + o);
        field!(u16, body, 81 + o);
    }
    fields.insert("did", fields["aid"]);
    let name_raw = data[name_start..usize::from(declared_size)].to_vec();
    let name = actor_name(&name_raw);
    Some(ActorEntry {
        packet_header: p.header,
        declared_size,
        fields,
        name,
        name_raw,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GroupMember {
    pub sid: u32,
    pub name: String,
}
pub fn split_group_members(bytes: &[u8]) -> Vec<&[u8]> {
    let mut segments = Vec::new();
    let mut start = 0;
    for i in 0..bytes.len() {
        if bytes.get(i..i + 2) == Some(&[0xfb, 0]) && i > start {
            segments.push(&bytes[start..i]);
            start = i;
        }
    }
    if start < bytes.len() {
        segments.push(&bytes[start..]);
    }
    segments
}
pub fn decode_group_member(bytes: &[u8]) -> Option<GroupMember> {
    if bytes.len() <= 72 || bytes[..2] != [0xfb, 0] {
        return None;
    }
    let sid = u32::from_le_bytes(bytes[22..26].try_into().unwrap());
    let raw = &bytes[72..];
    let raw = &raw[..raw.iter().position(|&b| b < 0x20).unwrap_or(raw.len())];
    let name = legacy_decode(raw, BIG5, false)
        .or_else(|| legacy_decode(raw, CP950, false))
        .or_else(|| std::str::from_utf8(raw).ok().map(str::to_owned))
        .or_else(|| legacy_decode(raw, BIG5, true))
        .unwrap_or_default();
    Some(GroupMember { sid, name })
}
