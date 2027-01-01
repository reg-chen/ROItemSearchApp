//! Lapine equipment query, probability profiles and pure deterministic rolls.
use crate::core::io::query_tables::{decode_lua, read_table};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BoxItem {
    pub key: String,
    pub item_id: u64,
    pub min_refine: i64,
    pub max_refine: i64,
    pub option_min: i64,
    pub not_socket_enchant: bool,
    pub source: String,
    pub targets: Vec<TargetItem>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TargetItem {
    pub internal_name: String,
    pub item_id: u64,
}
/// Reviewed control item IDs whose sole result is a change in refinement.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RefineToolProfile {
    schema_version: u64,
    source: String,
    refine_only_item_ids: Vec<u64>,
}

pub(crate) fn refine_only_ids(bytes: &[u8]) -> Result<BTreeSet<u64>, String> {
    let profile: RefineToolProfile = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let mut ids = BTreeSet::new();
    if profile.schema_version != 1
        || profile.source.trim().is_empty()
        || profile
            .refine_only_item_ids
            .into_iter()
            .any(|id| id == 0 || !ids.insert(id))
    {
        return Err("invalid Lapine refinement tool profile".into());
    }
    Ok(ids)
}

static TARGETS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\btargets\s*=\s*\{").unwrap());
pub fn parse(source: &str) -> Result<Vec<BoxItem>, String> {
    let start = TARGETS
        .find(source)
        .ok_or("lapine targets table not found")?
        .end()
        - 1;
    let targets = read_table(&source[start..])?;
    let mut result = Vec::new();
    for (key, entry) in targets.rows()? {
        let id = entry.int_or("ItemID", 0);
        if id <= 0 {
            continue;
        }
        let items = entry
            .field("TargetItems")
            .ok()
            .map_or(Ok(vec![]), |table| {
                table
                    .rows()?
                    .iter()
                    // Only the documented original pair layout identifies an item ID.
                    // BF_Att_Box_TW has an unsupported three-field row; never treat its 1 as an item ID.
                    .filter(|(_, row)| row.rows().is_ok_and(|cells| cells.len() == 2))
                    .map(|(_, row)| {
                        Ok(TargetItem {
                            internal_name: row.index(1)?.text()?.into(),
                            item_id: row
                                .index(2)?
                                .int()?
                                .try_into()
                                .map_err(|_| "negative Lapine target id")?,
                        })
                    })
                    .collect::<Result<Vec<_>, String>>()
            })?;
        result.push(BoxItem {
            key: key.text()?.into(),
            item_id: id as u64,
            min_refine: entry.int_or("NeedRefineMin", 0),
            max_refine: entry.int_or("NeedRefineMax", 20),
            option_min: entry.int_or("NeedOptionNumMin", 0),
            not_socket_enchant: entry.bool_or("NotSocketEnchantItem", false),
            source: entry.text_or("NeedSource_String", ""),
            targets: items,
        });
    }
    result.sort_by(|a, b| a.item_id.cmp(&b.item_id).then(a.key.cmp(&b.key)));
    Ok(result)
}
pub(crate) fn affix_eligible(box_item: &BoxItem, refine_only: &BTreeSet<u64>) -> bool {
    !refine_only.contains(&box_item.item_id)
}

pub(crate) fn affix_target_ids(
    source: &str,
    refine_only: &BTreeSet<u64>,
) -> Result<BTreeSet<u64>, String> {
    Ok(parse(source)?
        .into_iter()
        .filter(|b| affix_eligible(b, refine_only))
        .flat_map(|b| b.targets.into_iter().map(|target| target.item_id))
        .collect())
}
static ENUMVAR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\[\s*EnumVAR\.([A-Za-z0-9_]+)\s*\[\s*1\s*\]\s*\]\s*=\s*"((?:\\.|[^"\\])*)""#)
        .unwrap()
});
pub fn name_table(source: &str) -> BTreeMap<String, String> {
    ENUMVAR
        .captures_iter(source)
        .map(|c| (c[1].into(), decode_lua(&c[2])))
        .collect()
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProbabilityStore {
    pub version: u64,
    pub tables: BTreeMap<String, Profile>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub groups: Value,
    #[serde(default)]
    pub rows: Vec<ProbabilityRow>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProbabilityRow {
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub option_code: String,
    #[serde(default)]
    pub min_value: i64,
    #[serde(default)]
    pub max_value: i64,
    #[serde(default)]
    pub value_choices: Vec<i64>,
    #[serde(default)]
    pub probability: f64,
    #[serde(default)]
    pub raw_effect: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
impl ProbabilityStore {
    pub fn read(text: &str) -> Result<Self, String> {
        let mut store: Self = serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|err| err.to_string())?;
        store.version = store.version.max(2);
        Ok(store)
    }
    pub fn configured(&self, key: &str) -> bool {
        self.tables
            .get(key)
            .is_some_and(|p| p.rows.iter().any(|r| !r.option_code.trim().is_empty()))
    }
    /// Serialize input profiles whilst retaining other unknown user data.
    pub fn encode(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self)
            .map(|s| s + "\n")
            .map_err(|e| e.to_string())
    }
}
impl ProbabilityRow {
    pub fn group(&self) -> &str {
        let name = self.group.trim();
        if name.is_empty() {
            "1"
        } else {
            name
        }
    }
    pub fn preview(&self, templates: &BTreeMap<String, String>) -> String {
        let Some(template) = templates
            .get(self.option_code.trim())
            .filter(|s| !s.is_empty())
        else {
            return if !self.raw_effect.is_empty() {
                self.raw_effect.clone()
            } else {
                self.option_code.clone()
            };
        };
        let choices = self.choices();
        let values = if !choices.is_empty() {
            choices
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("、")
        } else if self.min_value == self.max_value {
            self.min_value.to_string()
        } else {
            format!("{}～{}", self.min_value, self.max_value)
        };
        render(template, &values)
    }
    fn choices(&self) -> Vec<i64> {
        let mut seen = BTreeSet::new();
        self.value_choices
            .iter()
            .copied()
            .filter(|v| seen.insert(*v))
            .collect()
    }
}
fn render(template: &str, value: &str) -> String {
    template
        .replace("%%", "\0PERCENT\0")
        .replace("%d", value)
        .replace("\0PERCENT\0", "%")
        .trim()
        .to_owned()
}
impl Profile {
    pub fn groups(&self) -> Vec<(String, f64)> {
        let mut seen = BTreeSet::new();
        let mut result = Vec::new();
        let mut add = |name: &str, p: f64| {
            let name = name.trim();
            if !name.is_empty() && seen.insert(name.to_owned()) {
                result.push((name.into(), p));
            }
        };
        if let Some(groups) = self.groups.as_array() {
            for g in groups {
                if let Some(name) = g
                    .get("name")
                    .or_else(|| g.get("group"))
                    .and_then(Value::as_str)
                {
                    add(
                        name,
                        g.get("probability")
                            .and_then(Value::as_f64)
                            .unwrap_or(100.0),
                    );
                }
            }
        }
        if let Some(groups) = self.groups.as_object() {
            for (name, p) in groups {
                add(name, p.as_f64().unwrap_or(100.0));
            }
        }
        for row in &self.rows {
            add(row.group(), 100.0)
        }
        if result.is_empty() {
            result.push(("1".into(), 100.0))
        }
        result
    }
    pub fn can_roll(&self, effects: &BTreeMap<String, String>) -> bool {
        self.rows.iter().any(|r| r.probability > 0.0)
            && self
                .rows
                .iter()
                .filter(|r| r.probability > 0.0)
                .all(|r| effects.contains_key(r.option_code.trim()))
    }
}
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct RollResult {
    pub group: String,
    pub group_probability: f64,
    pub group_roll: Option<f64>,
    pub option_roll: Option<f64>,
    pub option_roll_limit: Option<f64>,
    pub option_total: Option<f64>,
    pub selected: Option<RolledOption>,
}
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct RolledOption {
    pub option_code: String,
    pub value: i64,
    pub display_text: String,
    pub lua_effect: String,
}

/// Random values are provided by a caller-owned RNG in [0,1). No formulas are evaluated.
pub fn roll(
    profile: &Profile,
    labels: &BTreeMap<String, String>,
    effects: &BTreeMap<String, String>,
    mut rng: impl FnMut() -> f64,
) -> Result<Vec<RollResult>, String> {
    if !profile.can_roll(effects) {
        return Err("missing positive options or EnchantName format".into());
    }
    let mut next = || {
        let x = rng();
        if (0.0..1.0).contains(&x) {
            Ok(x)
        } else {
            Err("invalid random unit sample".to_owned())
        }
    };
    let mut results = Vec::new();
    for (group, p) in profile.groups() {
        if !p.is_finite() || !(0.0..=100.0 + 1e-9).contains(&p) {
            return Err(format!("invalid group probability: {group}"));
        }
        let rows: Vec<_> = profile
            .rows
            .iter()
            .filter(|r| r.group() == group && r.probability > 0.0)
            .collect();
        let mut attempt = RollResult {
            group,
            group_probability: p,
            group_roll: None,
            option_roll: None,
            option_roll_limit: None,
            option_total: None,
            selected: None,
        };
        if !rows.is_empty() {
            let group_roll = next()? * 100.0;
            attempt.group_roll = Some(group_roll);
            if group_roll < p {
                let total = rows.iter().map(|r| r.probability).sum::<f64>();
                let limit = if total > 100.0 + 1e-9 { total } else { 100.0 };
                let roll = next()? * limit;
                attempt.option_roll = Some(roll);
                attempt.option_total = Some(total);
                attempt.option_roll_limit = Some(limit);
                let mut cumulative = 0.0;
                if let Some(row) = rows.iter().find(|r| {
                    cumulative += r.probability;
                    roll < cumulative
                }) {
                    let choices = row.choices();
                    let value = if choices.is_empty() {
                        let lo = row.min_value.min(row.max_value);
                        let hi = row.min_value.max(row.max_value);
                        let span = (i128::from(hi) - i128::from(lo) + 1) as f64;
                        (i128::from(lo) + (next()? * span).floor() as i128).min(i128::from(hi))
                            as i64
                    } else {
                        choices[(next()? * choices.len() as f64).floor() as usize]
                    };
                    let code = row.option_code.trim();
                    attempt.selected = Some(RolledOption {
                        option_code: code.into(),
                        value,
                        display_text: render(
                            labels.get(code).map_or(code, String::as_str),
                            &value.to_string(),
                        ),
                        lua_effect: render(&effects[code], &value.to_string()),
                    });
                }
            }
        }
        results.push(attempt);
    }
    Ok(results)
}
