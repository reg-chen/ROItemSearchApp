//! Data-only enchant occurrence parser shared with Dot's Tools.
//! Preserve occurrence boundaries even if table IDs repeat.
use crate::core::io::adapters::names::NameIndex;
use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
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
/// Resolve official item codes exactly as the query tools do. An ambiguous
/// DB mapping cannot be overridden by a resource-name fallback.
pub fn resolve_item_code(
    db: &BTreeMap<String, BTreeSet<u64>>,
    names: &NameIndex,
    code: &str,
) -> Option<u64> {
    if let Some(ids) = db.get(code) {
        return if ids.len() == 1 {
            ids.first().copied()
        } else {
            None
        };
    }
    let mut ids = names.resource_ids(code);
    let first = ids.next()?;
    ids.next().is_none().then_some(first)
}

/// All concrete enchant outputs and upgrade inputs in the source tables.
/// Tool materials/targets are deliberately excluded. This reference index does
/// not attest that a host can equip the result or that its formula is known.
pub fn reference_enchantment_ids(
    tables: &[EnchantTable],
    db: &BTreeMap<String, BTreeSet<u64>>,
    names: &NameIndex,
) -> BTreeSet<u64> {
    tables
        .iter()
        .flat_map(|table| table.slots.values())
        .flat_map(|slot| &slot.rows)
        .flat_map(|row| std::iter::once(row.output.as_str()).chain(row.from.as_deref()))
        .filter_map(|code| resolve_item_code(db, names, code))
        .collect()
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
pub fn parse_occurrences(source: &str) -> Result<Vec<EnchantTable>, String> {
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

static DB: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?:\["([^"]+)"\]|([A-Za-z0-9_]+))\s*=\s*(\d+)"#).unwrap());
pub fn item_db(source: &str) -> Result<BTreeMap<String, BTreeSet<u64>>, String> {
    let mut db: BTreeMap<String, BTreeSet<u64>> = BTreeMap::new();
    for c in DB.captures_iter(source) {
        let key = c.get(1).or_else(|| c.get(2)).unwrap().as_str();
        let id = c[3].parse::<u64>().map_err(|e| e.to_string())?;
        if id > 0 {
            db.entry(key.into()).or_default().insert(id);
        }
    }
    Ok(db)
}
