//! Data-only enchant occurrence parser shared with Dot's Tools.
//! Preserve occurrence boundaries even if table IDs repeat.
use crate::core::io::adapters::names::NameIndex;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeMaterial {
    pub code: String,
    pub quantity: u64,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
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
    /// Verified attainable result; the NPC outcome weights are not modelled.
    Listed,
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
    #[serde(skip_serializing)]
    pub require_observed: bool,
    #[serde(skip_serializing)]
    pub success_rate: Option<u64>,
    #[serde(skip_serializing)]
    pub grade_bonus: BTreeMap<u64, u64>,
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
    if let Some(id) = code
        .strip_prefix("npc-id:")
        .and_then(|id| id.parse::<u64>().ok())
    {
        return names.display_name(id).map(|_| id);
    }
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

/// Maintainer-reviewed NPC placements missing from the client EnchantList.
/// Only stable IDs are stored. They project into the same table occurrences
/// used by the tool, the picker, migration and final placement checks.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NpcEnchantCatalog {
    schema_version: u32,
    tables: Vec<NpcEnchantTable>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NpcEnchantTable {
    id: u64,
    label: String,
    hosts: Vec<u64>,
    slots: BTreeMap<u8, Vec<u64>>,
    sources: Vec<String>,
    evidence: String,
}

pub(crate) fn append_npc_tables(
    tables: &mut Vec<EnchantTable>,
    source: &[u8],
    db: &BTreeMap<String, BTreeSet<u64>>,
    names: &NameIndex,
) -> Result<(), String> {
    let catalog: NpcEnchantCatalog = serde_json::from_slice(source).map_err(|e| e.to_string())?;
    if catalog.schema_version != 1 {
        return Err("unsupported NPC enchant catalog".into());
    }
    let mut occupied: BTreeSet<u64> = tables
        .iter()
        .flat_map(|t| &t.targets)
        .flat_map(|code| {
            db.get(code)
                .map(|ids| ids.iter().copied().collect::<Vec<_>>())
                .unwrap_or_else(|| names.resource_ids(code).collect())
        })
        .collect();
    let mut ids: BTreeSet<_> = tables.iter().map(|t| t.id).collect();
    let mut reviewed = BTreeSet::new();
    let code = |id| format!("npc-id:{id}");
    for entry in catalog.tables {
        if entry.id == 0
            || !ids.insert(entry.id)
            || entry.label.trim().is_empty()
            || entry.sources.is_empty()
            || entry.sources.iter().any(|s| !s.starts_with("https://"))
            || entry.evidence.trim().is_empty()
            || entry.hosts.is_empty()
            || entry.slots.is_empty()
            || entry.slots.iter().any(|(&s, v)| {
                s >= 4
                    || v.is_empty()
                    || v.contains(&0)
                    || v.iter().collect::<BTreeSet<_>>().len() != v.len()
            })
        {
            return Err(format!("invalid NPC enchant table {}", entry.id));
        }
        let mut targets = Vec::new();
        for host in entry.hosts {
            if host == 0 || !reviewed.insert(host) {
                return Err("duplicate or invalid NPC enchant host".into());
            }
            // Client table wins when a new version adds an authoritative table.
            if names.display_name(host).is_some() && occupied.insert(host) {
                targets.push(code(host));
            }
        }
        if targets.is_empty() {
            continue;
        }
        let slots: BTreeMap<_, _> = entry
            .slots
            .into_iter()
            .map(|(socket, items)| {
                let rows = items
                    .into_iter()
                    .filter(|id| names.display_name(*id).is_some())
                    .map(|id| EnchantRow {
                        kind: EnchantKind::Listed,
                        grade: None,
                        from: None,
                        output: code(id),
                        rate: None,
                        cost: Cost::default(),
                    })
                    .collect();
                (
                    socket,
                    Slot {
                        rows,
                        ..Default::default()
                    },
                )
            })
            .collect();
        tables.push(EnchantTable {
            id: entry.id,
            label: entry.label,
            targets,
            slot_order: slots.keys().rev().copied().collect(),
            slots,
            reset: None,
        });
    }
    Ok(())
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
                    | "SetSuccessRate"
                    | "SetGradeBonus"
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
                        slot.require_observed = true;
                        continue;
                    }
                    "SetSuccessRate" => {
                        slot.success_rate = Some(num(arg(&a, 0)?)?);
                        continue;
                    }
                    "SetGradeBonus" => {
                        slot.grade_bonus
                            .insert(num(arg(&a, 0)?)?, num(arg(&a, 1)?)?);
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

#[cfg(test)]
mod npc_tests {
    use super::*;

    #[test]
    fn npc_catalog_only_fills_missing_hosts_and_preserves_ambiguous_client_targets() {
        let names = NameIndex::from_lookup_records(
            [1, 2, 3, 4, 11, 12]
                .into_iter()
                .map(|id| (id, (format!("item {id}"), 0, format!("r{id}"))))
                .collect(),
        )
        .unwrap();
        let db = BTreeMap::from([
            ("existing".into(), BTreeSet::from([1])),
            ("ambiguous".into(), BTreeSet::from([2, 3])),
        ]);
        let original = EnchantTable {
            id: 10,
            label: "existing".into(),
            targets: vec!["existing".into(), "ambiguous".into()],
            slot_order: vec![3],
            slots: BTreeMap::from([(
                3,
                Slot {
                    rows: vec![EnchantRow {
                        kind: EnchantKind::Random,
                        grade: Some(0),
                        from: None,
                        output: "r11".into(),
                        rate: Some(100000),
                        cost: Cost::default(),
                    }],
                    ..Default::default()
                },
            )]),
            reset: None,
        };
        let mut tables = vec![original.clone()];
        append_npc_tables(
            &mut tables,
            br#"{
          "schema_version":1,
          "tables":[{"id":90000001,"label":"npc","hosts":[1,2,3,4],
            "slots":{"2":[12]},"sources":["https://example.com"],"evidence":"test"}]
        }"#,
            &db,
            &names,
        )
        .unwrap();
        assert_eq!(tables.len(), 2);
        assert_eq!(tables[0], original);
        assert_eq!(tables[1].targets, ["npc-id:4"]);
        assert_eq!(tables[1].slots[&2].rows[0].kind, EnchantKind::Listed);
        assert_eq!(tables[1].slots[&2].rows[0].rate, None);
    }
}
