//! Initial character observations from the frozen Stage19 replay import protocol.
//! These are observations, not a calculation or proof of current placement.
use super::ReplaySnapshot;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, serde::Serialize)]
pub struct ObservedBuild {
    pub job: Option<u32>,
    pub base_level: Option<u32>,
    pub job_level: Option<u32>,
    pub stats: BTreeMap<&'static str, u32>,
    pub skills: Vec<(String, u16)>,
    pub gear: Vec<ObservedGear>,
    pub efst: Vec<u32>,
    pub raw_efst: Vec<u32>,
    pub warnings: Vec<String>,
    pub max_hp: Option<u32>,
    pub max_sp: Option<u32>,
    pub pet: Option<ObservedPet>,
}
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct ObservedGear {
    pub slot: u16,
    pub item: u32,
    pub cards: [u32; 4],
    pub refine: u8,
    pub grade: u8,
    pub random_options: Vec<(u8, u8)>,
    pub unparsed_options: Vec<u8>,
}
#[derive(Debug, serde::Serialize)]
pub struct ObservedPet {
    pub active_id: u32,
    pub class: Option<u32>,
    pub renamed: Option<u32>,
    pub name: Option<String>,
    pub intimacy: Option<u32>,
}
fn le(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() || bytes.len() > 4 {
        return None;
    }
    let mut out = [0; 4];
    out[..bytes.len()].copy_from_slice(bytes);
    Some(u32::from_le_bytes(out))
}
fn exact_u32(bytes: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}
fn groups(mut bytes: &[u8]) -> Result<Vec<BTreeMap<u16, &[u8]>>, &'static str> {
    let mut group = None;
    let mut out = vec![];
    while !bytes.is_empty() {
        if bytes.len() < 6 {
            return Err("truncated TLV header");
        }
        let tag = u16::from_le_bytes(bytes[..2].try_into().unwrap());
        let size = u32::from_le_bytes(bytes[2..6].try_into().unwrap()) as usize;
        bytes = &bytes[6..];
        let value = bytes.get(..size).ok_or("truncated TLV value")?;
        bytes = &bytes[size..];
        if tag == 0x119 {
            if group.is_some() {
                return Err("nested record");
            }
            group = Some(BTreeMap::new());
        } else if tag == 0x11a {
            out.push(group.take().ok_or("record end without start")?);
        } else {
            let fields = group.as_mut().ok_or("field outside record")?;
            if fields.insert(tag, value).is_some() {
                return Err("duplicate record field");
            }
        }
    }
    if group.is_some() {
        return Err("unterminated record");
    }
    Ok(out)
}
fn gear(bytes: &[u8], shadow: bool) -> Result<Vec<ObservedGear>, &'static str> {
    const NORMAL: [u16; 10] = [12, 4, 5, 7, 2, 3, 6, 8, 10, 11];
    const SHADOW: [u16; 10] = [43, 31, 44, 34, 30, 32, 33, 35, 41, 42];
    let rows = groups(bytes)?;
    // Ordinal-only mapping is safe solely when every original group is present.
    if rows.len() != 10 {
        return Err("expected ten complete equipment records");
    }
    let mut out = vec![];
    for (slot, fields) in (if shadow { SHADOW } else { NORMAL }).into_iter().zip(rows) {
        let item = fields
            .get(&0x123)
            .and_then(|b| exact_u32(b))
            .ok_or("missing/invalid item ID")?;
        let cards_raw = fields
            .get(&0x122)
            .filter(|b| b.len() == 16)
            .ok_or("missing/invalid attachment record")?;
        let mut cards = [0; 4];
        for (i, id) in cards.iter_mut().enumerate() {
            *id = exact_u32(&cards_raw[i * 4..i * 4 + 4]).unwrap();
        }
        let refine = fields
            .get(&0x127)
            .and_then(|b| le(b))
            .and_then(|v| u8::try_from(v).ok())
            .ok_or("missing/invalid refinement")?;
        let grade = fields
            .get(&0x12b)
            .and_then(|b| le(b))
            .and_then(|v| u8::try_from(v).ok())
            .ok_or("missing/invalid grade")?;
        if refine > 20 || grade > 4 {
            return Err("invalid refinement/grade");
        }
        let options = fields.get(&0x12d).ok_or("missing random option record")?;
        let mut random_options = vec![];
        let mut unparsed_options = vec![];
        if !matches!(options.len(), 20 | 25) {
            unparsed_options.extend_from_slice(options);
        } else {
            for (i, row) in options.as_chunks::<5>().0.iter().enumerate() {
                if i >= 4 || row[1] != 0 || row[3] != 0 || row[4] != 0 {
                    if row.iter().any(|b| *b != 0) {
                        unparsed_options.extend_from_slice(row);
                    }
                } else if row[0] != 0 || row[2] != 0 {
                    random_options.push((row[0], row[2]));
                }
            }
        }
        if item != 0 || cards.iter().any(|c| *c != 0) {
            out.push(ObservedGear {
                slot,
                item,
                cards,
                refine,
                grade,
                random_options,
                unparsed_options,
            });
        }
    }
    Ok(out)
}
pub fn observe(snapshot: &ReplaySnapshot) -> ObservedBuild {
    let mut out = ObservedBuild::default();
    let first = |kind, field| {
        snapshot
            .chunks_for(kind)
            .find(|c| c.chunk_id == field)
            .map(|c| c.data.as_slice())
    };
    let session = |field| first(3, field).and_then(exact_u32);
    out.job = session(1014);
    out.base_level = session(1016);
    out.job_level = session(1019);
    for (field, name) in [
        (1024, "STR"),
        (1025, "AGI"),
        (1026, "VIT"),
        (1027, "INT"),
        (1028, "DEX"),
        (1029, "LUK"),
    ] {
        if let Some(v) = session(field) {
            out.stats.insert(name, v);
        } else {
            out.warnings.push(format!("Missing session stat {name}"));
        }
    }
    let traits = ["POW", "STA", "WIS", "SPL", "CON", "CRT"];
    let mut buffs = BTreeSet::new();
    for c in snapshot.chunks_for(17) {
        if let Some(v) = c.data.get(..2).and_then(le) {
            buffs.insert(v);
        }
    }
    let aid = session(1010);
    out.max_hp = first(4, 2030).and_then(exact_u32);
    out.max_sp = first(4, 2032).and_then(exact_u32);
    for p in &snapshot.packets {
        let d = &p.data;
        if p.header == 0x00b0 && d.len() == 8 {
            match le(&d[2..4]) {
                Some(6) if out.max_hp.is_none() => out.max_hp = exact_u32(&d[4..8]),
                Some(8) if out.max_sp.is_none() => out.max_sp = exact_u32(&d[4..8]),
                _ => {}
            }
        } else if p.header == 0x0141 && d.len() >= 8 {
            if let Some(i) = d[2].checked_sub(0xdb).filter(|i| *i < 6) {
                out.stats.insert(traits[i as usize], le(&d[6..8]).unwrap());
            }
        } else if p.header == 0x0983 && d.len() >= 8 && aid.is_some() && exact_u32(&d[4..8]) == aid
        {
            buffs.insert(le(&d[2..4]).unwrap());
        }
    }
    // Frozen parser scans only the first skill list. Retain the raw exact code
    // and the preceding two-byte level; resolution is a separate catalog step.
    if let Some(p) = snapshot.packets.iter().find(|p| p.header == 0x010f) {
        let d = &p.data;
        let mut i = 6;
        while i + 20 < d.len() {
            if d[i] == 0 || d[i + 1] == 0 {
                i += 1;
                continue;
            }
            let Some(end) = d[i..].iter().position(|b| *b == 0).map(|n| i + n) else {
                break;
            };
            let name = &d[i..end];
            if name.len() >= 3
                && name.contains(&b'_')
                && name
                    .iter()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || *b == b'_')
            {
                out.skills.push((
                    String::from_utf8(name.to_vec()).unwrap(),
                    le(&d[i - 6..i - 4]).unwrap() as u16,
                ));
                i = end + 1;
            } else {
                i += 1;
            }
        }
    } else {
        out.warnings.push("Missing skill list".into());
    }
    for (field, shadow) in [(4601, false), (4603, true)] {
        if let Some(bytes) = first(8, field) {
            match gear(bytes, shadow) {
                Ok(rows) => out.gear.extend(rows),
                Err(e) => out.warnings.push(format!("Equipment chunk {field}: {e}")),
            }
        } else {
            out.warnings
                .push(format!("Missing equipment chunk {field}"));
        }
    }
    if let Some(index) = session(1050).filter(|x| *x > 0 && *x <= i32::MAX as u32) {
        let matches = first(8, 4510)
            .and_then(|b| groups(b).ok())
            .map(|rows| {
                rows.into_iter()
                    .filter(|r| r.get(&0x11d).and_then(|b| le(b)) == Some(index))
                    .filter_map(|r| r.get(&0x123).and_then(|b| le(b)))
                    .filter(|x| *x != 0)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if let [item] = matches.as_slice() {
            out.gear.push(ObservedGear {
                slot: 110,
                item: *item,
                cards: [0; 4],
                refine: 0,
                grade: 0,
                random_options: vec![],
                unparsed_options: vec![],
            });
        } else {
            out.warnings
                .push("Cannot uniquely resolve selected ammunition".into());
        }
    }
    if let Some(active_id) = first(9, 5301)
        .and_then(exact_u32)
        .filter(|x| *x > 0 && *x <= i32::MAX as u32)
    {
        out.pet = Some(ObservedPet {
            active_id,
            class: first(9, 5305).and_then(le),
            renamed: first(9, 5304).and_then(le),
            name: first(9, 5303).and_then(super::actor::strict_cp950_name),
            intimacy: first(9, 5308).and_then(exact_u32),
        });
    }
    if snapshot.partial_packet || snapshot.partial_chunk {
        out.warnings
            .push("Replay has partial packet/chunk data".into());
    }
    out.raw_efst = buffs.iter().copied().collect();
    // Frozen Stage19 combo normalization; sources are matched against the
    // original set, not progressively transformed.
    let mut matched = BTreeSet::new();
    let mut added = BTreeSet::new();
    for (sources, targets, blockers) in [
        (
            &[241, 242, 243, 244, 245, 246][..],
            &[1641][..],
            &[1034, 685][..],
        ),
        (&[150, 151, 247, 248], &[796], &[]),
        (&[150, 241], &[150, 271], &[]),
        (&[247, 242], &[247, 272], &[]),
        (&[151, 245], &[151, 275], &[]),
        (&[248, 244], &[248, 274], &[]),
        (&[249, 246], &[249, 276], &[]),
    ] {
        if sources.iter().all(|id| buffs.contains(id))
            && blockers.iter().all(|id| !buffs.contains(id))
        {
            matched.extend(sources.iter().copied());
            added.extend(targets.iter().filter(|id| !buffs.contains(id)).copied());
        }
    }
    out.efst = buffs
        .difference(&matched)
        .copied()
        .chain(added)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tlv(tag: u16, value: &[u8], out: &mut Vec<u8>) {
        out.extend(tag.to_le_bytes());
        out.extend((value.len() as u32).to_le_bytes());
        out.extend(value);
    }
    #[test]
    fn equipment_records_use_lengths_not_inner_marker_bytes() {
        let mut bytes = vec![];
        for i in 0..10 {
            tlv(0x119, &[], &mut bytes);
            tlv(
                0x123,
                if i == 0 { &[0x19, 1, 2, 0] } else { &[0; 4] },
                &mut bytes,
            );
            tlv(0x122, &[0; 16], &mut bytes);
            tlv(0x127, &[12], &mut bytes);
            tlv(0x12b, &[4], &mut bytes);
            tlv(0x12d, &[0; 20], &mut bytes);
            tlv(0x11a, &[], &mut bytes);
        }
        let result = gear(&bytes, false).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(
            (
                result[0].slot,
                result[0].item,
                result[0].refine,
                result[0].grade
            ),
            (12, 0x020119, 12, 4)
        );
        assert!(gear(&bytes[..bytes.len() - 1], false).is_err());
    }
}
