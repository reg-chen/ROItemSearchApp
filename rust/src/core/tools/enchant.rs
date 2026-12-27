//! Official enchant routes, requirements and deterministic random selection.
use regex::Regex;
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::LazyLock;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RecipeMaterial {
    pub code: String,
    pub quantity: u64,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Cost {
    pub zeny: u64,
    pub materials: Vec<RecipeMaterial>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Reset {
    pub enabled: bool,
    pub rate: u64,
    pub cost: Cost,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EnchantKind {
    Random,
    Perfect,
    Upgrade,
    PerfectUpgrade,
    RandomUpgrade,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct EnchantRow {
    pub kind: EnchantKind,
    pub grade: Option<u64>,
    pub from: Option<String>,
    pub output: String,
    pub rate: Option<u64>,
    pub cost: Cost,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Slot {
    pub rows: Vec<EnchantRow>,
    pub require: Cost,
    pub random_require: BTreeMap<String, Cost>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct EnchantTable {
    pub id: u64,
    pub label: String,
    pub targets: Vec<String>,
    pub slot_order: Vec<u8>,
    pub slots: BTreeMap<u8, Slot>,
    pub reset: Option<Reset>,
}
static CREATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Table\[(\d+)\]\s*=\s*CreateEnchantInfo\(\s*\)").unwrap());
static METHOD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*Table\[(\d+)\](?:\.Slot\[(\d+)\])?:(\w+)\((.*)\)\s*$").unwrap()
});
static MAT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\{\s*"([^"]*)"\s*,\s*(\d+)\s*\}"#).unwrap());
static STR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""([^"\\\n]+)"#).unwrap());
static ARG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""([^"]*)"|\d+|true|false"#).unwrap());
fn material(text: &str) -> Result<Vec<RecipeMaterial>, String> {
    MAT.captures_iter(text)
        .map(|c| {
            Ok(RecipeMaterial {
                code: c[1].into(),
                quantity: num(&c[2])?,
            })
        })
        .collect()
}
fn num(s: &str) -> Result<u64, String> {
    s.parse()
        .map_err(|_| format!("invalid enchant integer {s}"))
}
fn args(text: &str) -> Vec<&str> {
    ARG.captures_iter(text.split('{').next().unwrap_or(""))
        .map(|c| c.get(1).unwrap_or_else(|| c.get(0).unwrap()).as_str())
        .collect()
}
fn arg<'a>(a: &[&'a str], i: usize) -> Result<&'a str, String> {
    a.get(i)
        .copied()
        .ok_or_else(|| format!("missing enchant argument {i}"))
}
pub(crate) fn parse_occurrences(source: &str) -> Result<Vec<EnchantTable>, String> {
    let mut tables = Vec::new();
    let mut current = CREATE.captures_iter(source).peekable();
    while let Some(c) = current.next() {
        let id = num(&c[1])?;
        let body = &source[c.get(0).unwrap().end()
            ..current
                .peek()
                .map_or(source.len(), |next| next.get(0).unwrap().start())];
        let mut table = EnchantTable {
            id,
            label: format!("附魔表 {id}"),
            targets: vec![],
            slot_order: vec![],
            slots: BTreeMap::new(),
            reset: None,
        };
        for m in METHOD.captures_iter(body) {
            let method = &m[3];
            let raw = &m[4];
            let a = args(raw);
            if num(&m[1])? != id {
                continue;
            }
            let cost = |i| -> Result<Cost, String> {
                Ok(Cost {
                    zeny: num(arg(&a, i)?)?,
                    materials: material(raw)?,
                })
            };
            if let Some(sid) = m.get(2) {
                let sid: u8 = sid.as_str().parse().map_err(|_| "invalid slot id")?;
                let slot = match method {
                    "SetRequire"
                    | "SetEnchant"
                    | "AddPerfectEnchant"
                    | "AddUpgradeEnchant"
                    | "AddPerfectUpgradeEnchant"
                    | "SetRandomUpgradeRequire"
                    | "AddRandomUpgradeEnchant" => table.slots.entry(sid).or_default(),
                    _ => continue,
                };
                let row = match method {
                    "SetRequire" => {
                        slot.require = cost(0)?;
                        continue;
                    }
                    "SetRandomUpgradeRequire" => {
                        slot.random_require.insert(arg(&a, 0)?.into(), cost(1)?);
                        continue;
                    }
                    "SetEnchant" => EnchantRow {
                        kind: EnchantKind::Random,
                        grade: Some(num(arg(&a, 0)?)?),
                        from: None,
                        output: arg(&a, 1)?.into(),
                        rate: Some(num(arg(&a, 2)?)?),
                        cost: Cost::default(),
                    },
                    "AddPerfectEnchant" => EnchantRow {
                        kind: EnchantKind::Perfect,
                        grade: None,
                        from: None,
                        output: arg(&a, 0)?.into(),
                        rate: None,
                        cost: cost(1)?,
                    },
                    "AddUpgradeEnchant" | "AddPerfectUpgradeEnchant" => EnchantRow {
                        kind: if method == "AddUpgradeEnchant" {
                            EnchantKind::Upgrade
                        } else {
                            EnchantKind::PerfectUpgrade
                        },
                        grade: None,
                        from: Some(arg(&a, 0)?.into()),
                        output: arg(&a, 1)?.into(),
                        rate: None,
                        cost: cost(2)?,
                    },
                    "AddRandomUpgradeEnchant" => EnchantRow {
                        kind: EnchantKind::RandomUpgrade,
                        grade: None,
                        from: Some(arg(&a, 0)?.into()),
                        output: arg(&a, 1)?.into(),
                        rate: Some(num(arg(&a, 2)?)?),
                        cost: Cost::default(),
                    },
                    _ => unreachable!(),
                };
                slot.rows.push(row);
            } else {
                match method {
                    "SetSlotOrder" => {
                        table.slot_order = a
                            .iter()
                            .map(|s| s.parse().map_err(|_| "invalid slot order".to_owned()))
                            .collect::<Result<_, _>>()?
                    }
                    "AddTargetItem" | "AddTargetItem_Duplicate" => {
                        table.targets.push(arg(&a, 0)?.into())
                    }
                    "SetReset" => {
                        table.reset = Some(Reset {
                            enabled: arg(&a, 0)? == "true",
                            rate: num(arg(&a, 1)?)?,
                            cost: cost(2)?,
                        })
                    }
                    "SetCaution" => {
                        if let Some(c) = STR.captures(raw) {
                            table.label = format!("{}（表 {id}）", c[1].trim())
                        }
                    }
                    _ => {}
                }
            }
        }
        tables.push(table);
    }
    if tables.is_empty() {
        return Err("no enchant tables found".into());
    }
    Ok(tables)
}

/// Frozen parser uses the final metadata for duplicate table IDs, while accumulating
/// all slot calls globally. The unmerged occurrences remain available for the
/// migration adapter's positive host/socket evidence.
pub fn parse(source: &str) -> Result<Vec<EnchantTable>, String> {
    let mut tables: Vec<EnchantTable> = Vec::new();
    for mut table in parse_occurrences(source)? {
        if let Some(old) = tables.iter_mut().find(|old| old.id == table.id) {
            let mut slots = std::mem::take(&mut old.slots);
            for (sid, mut slot) in std::mem::take(&mut table.slots) {
                if let Some(prior) = slots.get_mut(&sid) {
                    prior.rows.append(&mut slot.rows);
                    if slot.require != Cost::default() {
                        prior.require = slot.require;
                    }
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
    Ok(tables)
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
