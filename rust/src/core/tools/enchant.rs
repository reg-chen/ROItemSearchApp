//! Official enchant display and random selection over the shared occurrence parser.
use crate::core::io::adapters::names::NameIndex;
pub use crate::enchant_source::{
    parse_occurrences, Cost, EnchantKind, EnchantRow, EnchantTable, RecipeMaterial, Reset, Slot,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// Compact projection of the merged table's positive socket evidence.
/// Duplicate tables use the final metadata and accumulated nonempty slots,
/// exactly as merge_occurrences does, without retaining another full catalog.
pub(crate) fn slot_hints(
    occurrences: &[EnchantTable],
    db: &BTreeMap<String, BTreeSet<u64>>,
    names: &NameIndex,
) -> BTreeMap<u64, Vec<u8>> {
    let mut grouped = BTreeMap::new();
    for table in occurrences {
        let entry = grouped.entry(table.id).or_insert((table, BTreeSet::new()));
        entry.0 = table;
        entry.1.extend(
            table
                .slots
                .iter()
                .filter(|(_, slot)| !slot.rows.is_empty())
                .map(|(&id, _)| id),
        );
    }
    let mut result: BTreeMap<u64, BTreeSet<u8>> = BTreeMap::new();
    for (table, slots) in grouped.into_values() {
        for code in &table.targets {
            if let Some(id) = crate::enchant_source::resolve_item_code(db, names, code) {
                result.entry(id).or_default().extend(
                    table
                        .slot_order
                        .iter()
                        .filter(|s| slots.contains(s))
                        .copied()
                        .filter(|s| *s < 4),
                );
            }
        }
    }
    result
        .into_iter()
        .map(|(id, slots)| (id, slots.into_iter().collect()))
        .collect()
}

/// Frozen parser uses the final metadata for duplicate table IDs, while accumulating
/// all slot calls globally. The unmerged occurrences remain available for the
/// migration adapter's positive host/socket evidence.
pub fn parse(source: &str) -> Result<Vec<EnchantTable>, String> {
    Ok(merge_occurrences(parse_occurrences(source)?))
}
pub fn merge_occurrences(occurrences: Vec<EnchantTable>) -> Vec<EnchantTable> {
    let mut tables: Vec<EnchantTable> = Vec::new();
    for mut table in occurrences {
        if let Some(old) = tables.iter_mut().find(|old| old.id == table.id) {
            let mut slots = std::mem::take(&mut old.slots);
            for (sid, mut slot) in std::mem::take(&mut table.slots) {
                if let Some(prior) = slots.get_mut(&sid) {
                    prior.rows.append(&mut slot.rows);
                    if slot.require != Cost::default() {
                        prior.require = slot.require;
                    }
                    if slot.success_rate.is_some() {
                        prior.success_rate = slot.success_rate;
                    }
                    prior.grade_bonus.extend(slot.grade_bonus);
                    prior.random_require.extend(slot.random_require);
                } else {
                    slots.insert(sid, slot);
                }
            }
            table.slots = slots;
            *old = table;
        } else {
            tables.push(table);
        }
    }
    for table in &mut tables {
        for slot in table.slots.values_mut() {
            for row in &mut slot.rows {
                match row.kind {
                    EnchantKind::Random => row.cost = slot.require.clone(),
                    EnchantKind::RandomUpgrade => {
                        row.cost = slot
                            .random_require
                            .get(row.from.as_deref().unwrap_or(""))
                            .cloned()
                            .unwrap_or_default()
                    }
                    _ => {}
                }
            }
            // Frozen UI groups by kind, preserving original order within a kind.
            slot.rows.sort_by_key(|r| r.kind as u8);
        }
    }
    tables
}

/// UI rows preserve distinct rates; duplicates by output/rate are collapsed across grades.
pub fn display_rows(slot: &Slot) -> Vec<&EnchantRow> {
    let mut rows: Vec<&EnchantRow> = Vec::new();
    for row in &slot.rows {
        if rows.iter().any(|old| {
            if row.kind == EnchantKind::Random {
                old.kind == row.kind && old.output == row.output && old.rate == row.rate
            } else {
                *old == row
            }
        }) {
            continue;
        }
        rows.push(row);
    }
    rows
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Candidate {
    pub output: String,
    pub rate: u64,
}
/// Random upgrades take priority for an exact current enchant; otherwise merge grade duplicates.
pub fn candidates(slot: &Slot, current_code: Option<&str>) -> Vec<Candidate> {
    let upgrades: Vec<_> = slot
        .rows
        .iter()
        .filter(|r| {
            r.kind == EnchantKind::RandomUpgrade
                && r.from.as_deref() == current_code
                && r.rate.unwrap_or(0) > 0
        })
        .map(|r| Candidate {
            output: r.output.clone(),
            rate: r.rate.unwrap_or(0),
        })
        .collect();
    if !upgrades.is_empty() {
        return upgrades;
    }
    let mut merged: Vec<Candidate> = Vec::new();
    for r in slot
        .rows
        .iter()
        .filter(|r| r.kind == EnchantKind::Random && r.rate.unwrap_or(0) > 0)
    {
        if let Some(c) = merged.iter_mut().find(|c| c.output == r.output) {
            c.rate += r.rate.unwrap_or(0)
        } else {
            merged.push(Candidate {
                output: r.output.clone(),
                rate: r.rate.unwrap_or(0),
            })
        }
    }
    merged
}
pub fn roll_range(candidates: &[Candidate]) -> u64 {
    candidates.iter().map(|c| c.rate).sum::<u64>().max(100000)
}
/// Uniform integer roll must be supplied by caller; untouched weight interval is failure.
pub fn pick(candidates: &[Candidate], roll: u64) -> Result<Option<&Candidate>, String> {
    if roll >= roll_range(candidates) {
        return Err("roll outside weight range".into());
    }
    let mut cumulative = 0;
    for c in candidates {
        cumulative += c.rate;
        if roll < cumulative {
            return Ok(Some(c));
        }
    }
    Ok(None)
}
