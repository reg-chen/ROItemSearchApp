//! Stage 18 monster inputs. Legacy stats can be imported but never reused as current cache.
use crate::{Id, MonsterId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::LazyLock;

type Aliases = HashMap<String, HashMap<String, i64>>;

/// Shared transport normalization data, not an oracle fixture or calculation key.
pub(crate) const ALIAS_SOURCE: &str = include_str!("../../../data/json/monster_aliases.json");
static ALIASES: LazyLock<Aliases> = LazyLock::new(|| serde_json::from_str(ALIAS_SOURCE).unwrap());

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Preset {
    pub source_index: usize,
    pub name: String,
    pub id: NonZeroU32,
}

pub fn presets(bytes: &[u8]) -> Vec<Preset> {
    let data = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    let Ok(rows) = serde_json::from_slice::<Vec<Value>>(data) else {
        return Vec::new();
    };
    rows.iter()
        .enumerate()
        .filter_map(|(source_index, row)| {
            let name = row["name"].as_str()?.trim();
            let id = NonZeroU32::new(u32::try_from(integer(&row["id"])).ok()?)?;
            if name.is_empty() {
                return None;
            }
            Some(Preset {
                source_index,
                name: name.to_owned(),
                id,
            })
        })
        .collect()
}

/// Navi_Mob source rows are data-only, never Lua-executed. The packed low
/// 16 bits (not the navigation row ID) are the monster class identity.
pub fn navigation_presets(source: &str) -> Result<Vec<Preset>, String> {
    if source.len() > 4 * 1024 * 1024 || !source.contains("Navi_Mob") {
        return Err("invalid Navi_Mob source".into());
    }
    let row = regex::Regex::new(r#"^\s*\{\s*"((?:\\.|[^"\\])*)"\s*,\s*-?\d+\s*,\s*-?\d+\s*,\s*(-?\d+)\s*,\s*"((?:\\.|[^"\\])*)"\s*,\s*"((?:\\.|[^"\\])*)"\s*,\s*-?\d+\s*,\s*-?\d+\s*\}\s*,?\s*$"#).map_err(|e|e.to_string())?;
    let mut result = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for line in source.lines() {
        let Some(c) = row.captures(line) else {
            continue;
        };
        if c[1].trim().is_empty() || c[1].trim() == "NULL" {
            continue;
        }
        let Ok(packed) = c[2].parse::<i64>() else {
            continue;
        };
        let Some(id) = NonZeroU32::new((packed & 0xffff) as u32) else {
            continue;
        };
        if !seen.insert(id) {
            continue;
        }
        let name = c[3].trim();
        let name = if name.is_empty() { c[4].trim() } else { name };
        let name = if name.is_empty() {
            id.to_string()
        } else {
            name.to_owned()
        };
        result.push(Preset {
            source_index: result.len(),
            name,
            id,
        });
    }
    if result.is_empty() {
        return Err("Navi_Mob contains no usable IDs".into());
    }
    Ok(result)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Monster {
    pub monster_id: i64,
    pub name: String,
    pub level: i64,
    pub element_id: i64,
    pub element_lv: i64,
    pub size_id: i64,
    pub race_id: i64,
    pub class_id: i64,
    pub def_before: i64,
    pub mdef_before: i64,
    pub def_after: i64,
    pub mdef_after: i64,
    pub res: i64,
    pub mres: i64,
    pub monster_f_atk: i64,
    pub monster_c_atk: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monster_base_atk: Option<i64>,
    pub monster_f_matk: i64,
    pub monster_c_matk: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monster_base_matk: Option<i64>,
    #[serde(rename = "monster_LUK")]
    pub luck: i64,
    /// Optional raw observations; legacy scaled LUK is not probability evidence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_luck: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agility: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flee: Option<u32>,
}

fn number(text: &str) -> i64 {
    let text = text.trim();
    let digits = text.trim_start_matches(['+', '-']);
    let mut groups = digits.split(['.', ',']);
    let first = groups.next().unwrap_or_default();
    if (1..=3).contains(&first.len())
        && first.bytes().all(|b| b.is_ascii_digit())
        && groups.all(|g| g.len() == 3 && g.bytes().all(|b| b.is_ascii_digit()))
    {
        return text.replace(['.', ','], "").parse().unwrap_or(0);
    }
    text.parse().unwrap_or(0)
}

fn integer(value: &Value) -> i64 {
    match value {
        Value::String(text) => number(text),
        Value::Bool(flag) => i64::from(*flag),
        _ => value.as_f64().unwrap_or_default() as i64,
    }
}

fn maximum(value: &Value) -> i64 {
    match value {
        Value::Object(_) => integer(&value["maximum"]),
        Value::String(s) => number(s.rsplit(['-', '~', '～', '—']).next().unwrap_or_default()),
        _ => integer(value),
    }
}

fn mapped(group: &str, value: &Value) -> i64 {
    if let Some(text) = value.as_str() {
        let key = text.trim().to_lowercase();
        return ALIASES[group].get(&key).copied().unwrap_or_default();
    }
    integer(value)
}

fn element(stats: &Value, legacy: bool) -> (i64, i64) {
    if legacy {
        let code = integer(&stats["element"]);
        let level = code.div_euclid(20);
        if (1..=4).contains(&level) {
            return (code.rem_euclid(20), level);
        }
        return (0, level.max(1));
    }
    let text = stats["element"].as_str().unwrap_or_default().trim();
    let mut level = integer(&stats["elementLevel"]);
    let mut name = text;
    if let Some((prefix, suffix)) = text.rsplit_once(char::is_whitespace) {
        if let Ok(parsed) = suffix.parse::<u32>() {
            name = prefix.trim();
            if stats["elementLevel"].is_null() || stats["elementLevel"] == 0 {
                level = i64::from(parsed);
            }
        }
    }
    (mapped("element", &Value::from(name)), level.max(1))
}

pub fn is_current(data: &Value) -> bool {
    !data["stats"].is_object()
        && ["id", "monsterId", "monster_id"]
            .iter()
            .any(|key| data.get(key).is_some())
        && ["level", "element", "size", "race"]
            .iter()
            .all(|key| data.get(key).is_some())
}

impl Monster {
    /// Exact known source category, including aliases. Partial provider
    /// displays need to distinguish an unrecognized value from category zero.
    pub fn known_category(group: &str, value: &str) -> Option<i64> {
        ALIASES
            .get(group)?
            .get(&value.trim().to_lowercase())
            .copied()
    }

    /// Strict snapshot loader for interactive selection. Legacy imported project
    /// snapshots use the existing compatibility adapter instead; missing fields
    /// in raw data must never silently become zero via the permissive parser.
    pub fn parse_complete_snapshot(data: &Value, id: u32) -> Result<Self, &'static str> {
        Self::parse_snapshot(data, id, false)
    }

    /// Providers may report a base attack but omit damage bounds. Those
    /// values are informational only and are not inputs to BattleTarget.
    /// Do not weaken validation of any calculation-relevant fields.
    pub fn parse_snapshot_with_optional_attack_ranges(
        data: &Value,
        id: u32,
    ) -> Result<Self, &'static str> {
        Self::parse_snapshot(data, id, true)
    }

    fn parse_snapshot(data: &Value, id: u32, optional_attacks: bool) -> Result<Self, &'static str> {
        if data["id"].as_u64() != Some(u64::from(id))
            || data["region"].as_str() != Some("twRO")
            || data["name"]
                .as_str()
                .is_none_or(|name| name.trim().is_empty())
        {
            return Err("monster snapshot identity or region mismatch");
        }
        for key in [
            "level",
            "vit",
            "int",
            "str",
            "def",
            "mDef",
            "res",
            "mRes",
            "elementLevel",
        ] {
            if data[key]
                .as_i64()
                .is_none_or(|n| !(0..=1_000_000).contains(&n))
            {
                return Err("monster snapshot has missing or invalid numeric fields");
            }
        }
        for (key, group) in [("race", "race"), ("size", "size"), ("type", "class")] {
            if data[key]
                .as_str()
                .is_none_or(|v| !ALIASES[group].contains_key(&v.trim().to_lowercase()))
            {
                return Err("monster snapshot has unknown category");
            }
        }
        let text = data["element"]
            .as_str()
            .ok_or("monster snapshot missing element")?;
        let level = data["elementLevel"].as_i64().unwrap();
        let name = match text.trim().rsplit_once(char::is_whitespace) {
            Some((name, suffix)) if suffix.parse::<i64>().is_ok() => {
                if suffix.parse::<i64>().ok() != Some(level) {
                    return Err("monster snapshot inconsistent element level");
                }
                name
            }
            _ => text,
        };
        if !(1..=4).contains(&level)
            || !ALIASES["element"].contains_key(&name.trim().to_lowercase())
        {
            return Err("monster snapshot unknown element");
        }
        for key in ["attackRange", "magicAttackRange"] {
            if optional_attacks && data[key].is_null() {
                continue;
            }
            let text = data[key]
                .as_str()
                .ok_or("monster snapshot missing attack range")?;
            let valid_number = |part: &str| {
                let part = part.trim();
                let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
                if digits(part) {
                    return part.parse::<u32>().is_ok();
                }
                let mut groups = part.split(['.', ',']);
                let first = groups.next().unwrap_or_default();
                (1..=3).contains(&first.len())
                    && digits(first)
                    && groups.all(|g| g.len() == 3 && digits(g))
                    && part.len() <= 13
            };
            if text.split('-').count() != 2 || text.split('-').any(|part| !valid_number(part)) {
                return Err("monster snapshot invalid attack range");
            }
        }
        let mut monster = Self::parse(data)?;
        if optional_attacks {
            let base = |key: &str| -> Result<Option<i64>, &'static str> {
                let value = &data[key];
                if value.is_null() {
                    return Ok(None);
                }
                value
                    .as_i64()
                    .filter(|n| (0..=i64::from(u32::MAX)).contains(n))
                    .map(Some)
                    .ok_or("monster snapshot invalid base attack")
            };
            monster.monster_base_atk = base("baseAttack")?;
            monster.monster_base_matk = base("baseMagicAttack")?;
            if data["attackRange"].is_null() {
                monster.monster_c_atk = None;
            }
            if data["magicAttackRange"].is_null() {
                monster.monster_c_matk = None;
            }
        }
        Ok(monster)
    }

    pub fn id(&self) -> Option<MonsterId> {
        let id = NonZeroU32::new(u32::try_from(self.monster_id).ok()?)?;
        Some(MonsterId(Id::Official(id)))
    }

    pub fn parse(data: &Value) -> Result<Self, &'static str> {
        if !data.is_object() {
            return Err("expected monster object");
        }
        let legacy = data["stats"].is_object();
        let stats = if legacy { &data["stats"] } else { data };
        let field = |old: &str, new: &str| &stats[if legacy { old } else { new }];
        let category = |group: &str, old: &str, new: &str| {
            if legacy {
                integer(&stats[old])
            } else {
                mapped(group, &stats[new])
            }
        };
        let monster_id = ["id", "monsterId", "monster_id"]
            .iter()
            .map(|key| integer(&data[key]))
            .find(|id| *id != 0)
            .unwrap_or_default();
        let name = data["name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| data["dbname"].as_str())
            .unwrap_or_default();
        let (element_id, element_lv) = element(stats, legacy);
        let level = integer(&stats["level"]);
        let vit = integer(&stats["vit"]);
        let int = integer(&stats["int"]);
        Ok(Self {
            monster_id,
            name: name.to_owned(),
            level,
            element_id,
            element_lv,
            size_id: category("size", "scale", "size"),
            race_id: category("race", "race", "race"),
            class_id: category("class", "class", "type"),
            def_before: (level + vit) / 2,
            mdef_before: level / 4 + vit / 10 + int / 5,
            def_after: integer(field("defense", "def")),
            mdef_after: integer(field("magicDefense", "mDef")),
            res: integer(&stats["res"]),
            mres: integer(field("mres", "mRes")),
            monster_f_atk: level + integer(&stats["str"]),
            monster_c_atk: Some(maximum(field("attack", "attackRange"))),
            monster_base_atk: None,
            monster_f_matk: level + int,
            monster_c_matk: Some(maximum(field("magicAttack", "magicAttackRange"))),
            monster_base_matk: None,
            luck: integer(&stats["luk"]) * 10,
            raw_luck: stats["luk"]
                .as_u64()
                .filter(|n| *n <= 1_000_000)
                .map(|n| n as u32),
            agility: stats["agi"]
                .as_u64()
                .filter(|n| *n <= 1_000_000)
                .map(|n| n as u32),
            flee: stats["flee"]
                .as_u64()
                .filter(|n| *n <= 1_000_000)
                .map(|n| n as u32),
        })
    }
}
