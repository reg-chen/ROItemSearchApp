//! Source-only Lua declarations are normalized once at the IO boundary.
//! Stable IDs, typed validation and effect execution remain in the domain.
use super::query_tables::{read_literal_assignments, Lua};
use crate::{skills::SkillIndex, Id};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Current package paths. The first three are staged directly from the author's
/// original repository data files; no second maintained source is needed.
pub const CURRENT_FILES: [&str; 4] = [
    "lua/custom/USER_EquipmentProperties.lua",
    "lua/custom/USER_SkillTriggers.lua",
    "lua/custom/USER_AttackTriggers.lua",
    "lua/custom/skill_buffs.lua",
];

fn table(source: &str, expected: &[&str]) -> Result<Lua, String> {
    let value = read_literal_assignments(source)?;
    let rows = value.rows()?;
    if rows.len() != expected.len()
        || rows
            .iter()
            .any(|(key, _)| !key.text().is_ok_and(|name| expected.contains(&name)))
    {
        return Err("unexpected custom Lua declarations".into());
    }
    Ok(value)
}

fn array(value: &Lua) -> Result<Vec<&Lua>, String> {
    let rows = value.rows()?;
    rows.iter()
        .enumerate()
        .map(|(i, (k, v))| {
            if k.int()? != i as i64 + 1 {
                return Err("expected consecutive ordered Lua array".into());
            }
            Ok(v)
        })
        .collect()
}

fn literal(value: &Lua) -> Result<Value, String> {
    Ok(match value {
        Lua::Integer(n) => json!(n),
        Lua::Number(n) => json!(n),
        Lua::Nil => Value::Null,
        Lua::Text(s) => json!(s),
        Lua::Bool(b) => json!(b),
        Lua::Table(rows) => {
            if rows.iter().all(|(key, _)| matches!(key, Lua::Integer(_))) {
                Value::Array(
                    array(value)?
                        .into_iter()
                        .map(literal)
                        .collect::<Result<_, _>>()?,
                )
            } else {
                Value::Object(
                    rows.iter()
                        .map(|(k, v)| Ok((k.text()?.to_owned(), literal(v)?)))
                        .collect::<Result<_, String>>()?,
                )
            }
        }
    })
}

fn fields(value: &Lua, mapping: &[(&str, &str)]) -> Result<Map<String, Value>, String> {
    value
        .rows()?
        .iter()
        .map(|(key, val)| {
            let name = key.text()?;
            let target = mapping
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, target)| *target)
                .ok_or_else(|| format!("unknown custom Lua field {name}"))?;
            Ok((target.to_owned(), literal(val)?))
        })
        .collect()
}

fn normalize_skills(mut row: Map<String, Value>, index: &SkillIndex) -> Result<Value, String> {
    let codes = row
        .get("source_skill_codes")
        .and_then(Value::as_array)
        .ok_or("missing skill codes")?;
    let ids = codes
        .iter()
        .map(|code| {
            let code = code.as_str().ok_or("invalid skill code")?;
            match index.resolve(code)?.0 {
                Id::Official(id) => Ok(id.get()),
                Id::Custom(_) => Err(format!("nonofficial skill code {code}")),
            }
        })
        .collect::<Result<Vec<_>, String>>()?;
    row.insert("skill_ids".into(), json!(ids));
    Ok(Value::Object(row))
}

fn skill_rules(root: &Lua, index: &SkillIndex) -> Result<Vec<Value>, String> {
    array(root.field("Triggers")?)?
        .into_iter()
        .map(|v| {
            normalize_skills(
                fields(
                    v,
                    &[
                        ("Item", "item_id"),
                        ("Skills", "source_skill_codes"),
                        ("Seconds", "seconds"),
                        ("Description", "description"),
                        ("RuleId", "rule_code"),
                        ("Effects", "effect_lines"),
                        ("Grade", "minimum_grade"),
                        ("Refine", "minimum_refine"),
                        ("Sum", "minimum_combined_refine"),
                        ("Partners", "partner_item_ids"),
                        ("Requires", "required_item_ids"),
                        ("Jobs", "job_ids"),
                        ("PureJob", "pure_job_id"),
                        ("WeaponTypes", "weapon_type_ids"),
                        ("Learned", "learned_skill_requirements"),
                        ("Chance", "chance_pct"),
                        ("FollowUp", "follow_up"),
                    ],
                )?,
                index,
            )
        })
        .collect::<Result<Vec<_>, String>>()
}

/// Original Bindings table, with stable Buff IDs preferred. Older label keys
/// are resolved exactly once at IO against the same verified Buff catalog.
/// IDs always win if both forms select the same buff. Unknown IDs never
/// fall back to labels, and ambiguous legacy labels fail closed.
pub fn original_skill_triggers(
    source: &str,
    index: &SkillIndex,
    buffs: &Value,
) -> Result<Value, String> {
    let root = table(source, &["Bindings", "Triggers"])?;
    let entries: BTreeMap<_, _> = ["entries", "custom_entries"]
        .into_iter()
        .flat_map(|key| buffs[key].as_array().into_iter().flatten())
        .filter_map(|row| row["id"].as_str().zip(row["legacy_label"].as_str()))
        .collect();
    let rows = root.field("Bindings")?.rows()?;
    let mut stable = BTreeSet::new();
    for (key, _) in rows {
        let key = key.text()?;
        if key.starts_with("custom:") {
            if crate::core::entities::build::parse_custom_id(key)
                .filter(|id| *id != 0)
                .is_none()
                || !entries.contains_key(key)
            {
                return Err(format!("unknown or invalid stable buff binding {key}"));
            }
            stable.insert(key);
        }
    }
    let mut bindings = Vec::new();
    for (key, value) in rows {
        let key = key.text()?;
        let (id, label) = if key.starts_with("custom:") {
            (key, entries[key])
        } else {
            let mut candidates = entries.iter().filter(|(_, label)| **label == key);
            let (&id, &label) = candidates
                .next()
                .ok_or_else(|| format!("unknown legacy buff binding {key}"))?;
            if candidates.next().is_some() {
                return Err(format!("ambiguous legacy buff binding {key}"));
            }
            if stable.contains(id) {
                continue;
            }
            (id, label)
        };
        let mut row = Map::new();
        row.insert("buff_entry_id".into(), json!(id));
        row.insert("legacy_label".into(), json!(label));
        row.insert("source_skill_codes".into(), literal(value)?);
        bindings.push(normalize_skills(row, index)?);
    }
    let rules = skill_rules(&root, index)?;
    Ok(json!({"schema_version":1,"bindings":bindings,"rules":rules}))
}

/// Original keyed UserAttackTriggers format. Preserve OnTrigger function
/// syntax but lower its *text* to the existing effect parser. No Lua VM,
/// function calls, expression evaluation, or nonliteral table entries here.
/// Like the original source format, each zero-argument OnTrigger opens on its
/// own line and ends immediately before the row's closing brace. Nested
/// controls and comments remain effect text for the existing typed parser.
pub fn original_attack_triggers(source: &str) -> Result<Value, String> {
    use std::sync::LazyLock;
    static PROGRAM: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
        r"(?m)^[ \t]*OnTrigger[ \t]*=[ \t]*function\([ \t]*\)[ \t]*\r?\n(?P<body>[\s\S]*?)^[ \t]*end[ \t]*\}[ \t]*(?P<sep>[,;]?)"
    ).unwrap()
    });
    let source = PROGRAM.replace_all(source, |caps: &regex::Captures<'_>| {
        let lines: Vec<_> = caps["body"]
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        // json strings use the exact escaping accepted by the literal reader.
        format!(
            "OnTrigger = {{{}}}}}{}",
            lines
                .iter()
                .map(|line| json!(line).to_string())
                .collect::<Vec<_>>()
                .join(","),
            &caps["sep"]
        )
    });
    let root = table(&source, &["UserAttackTriggers"])?;
    let items =
        root.field("UserAttackTriggers")?
            .rows()?
            .iter()
            .map(|(id, item)| {
                let id = u64::try_from(id.int()?)
                    .ok()
                    .filter(|id| *id > 0)
                    .ok_or("invalid attack item ID")?;
                let mut row = Map::new();
                row.insert("item_id".into(), json!(id));
                let mut rules = Vec::new();
                for (key, value) in item.rows()? {
                    match key {
                        Lua::Text(name) if name == "Name" => {
                            row.insert("label".into(), literal(value)?);
                        }
                        Lua::Text(name) if name == "Kind" => {
                            row.insert("kind".into(), literal(value)?);
                        }
                        Lua::Integer(number) if *number == rules.len() as i64 + 1 => {
                            let mut rule = fields(
                                value,
                                &[
                                    ("RuleId", "rule_code"),
                                    ("Attack", "attack_label"),
                                    ("Transform", "transform_label"),
                                    ("ChancePct", "chance_pct"),
                                    ("Seconds", "seconds"),
                                    ("Source", "description"),
                                    ("Requires", "requires"),
                                    ("OnTrigger", "effect_lines"),
                                ],
                            )?;
                            let requirements = rule.remove("requires");
                            let groups = match requirements.as_ref() {
                                None => Vec::new(),
                                Some(value) => {
                                    let text = value.as_str().ok_or("invalid attack Requires")?;
                                    if text.is_empty() {
                                        Vec::new()
                                    } else {
                                        text.split('|')
                                            .map(|group| {
                                                group.split('+').map(|part| {
                                    crate::core::entities::build::parse_official_id(part)
                                        .map(|id| id.get()).ok_or("invalid attack requirement ID")
                                }).collect::<Result<Vec<_>, _>>()
                                            })
                                            .collect::<Result<Vec<_>, _>>()?
                                    }
                                }
                            };
                            rule.insert("requires_any_of".into(), json!(groups));
                            rule.insert(
                                "requirement_source".into(),
                                json!(if requirements.is_some() {
                                    "explicit"
                                } else {
                                    "none"
                                }),
                            );
                            rules.push(Value::Object(rule));
                        }
                        _ => return Err("unexpected original attack trigger field".into()),
                    }
                }
                row.insert("rules".into(), json!(rules));
                Ok(Value::Object(row))
            })
            .collect::<Result<Vec<_>, String>>()?;
    Ok(json!({"schema_version":1,"items":items}))
}

pub fn buff_entries(static_json: &[u8], source: &str) -> Result<Value, String> {
    let root = table(source, &["SkillBuffs", "CustomSkillBuffs"])?;
    let mut doc: Value = serde_json::from_slice(static_json).map_err(|e| e.to_string())?;
    for (key, name) in [
        ("entries", "SkillBuffs"),
        ("custom_entries", "CustomSkillBuffs"),
    ] {
        let rows = doc
            .get_mut(key)
            .and_then(Value::as_array_mut)
            .ok_or("missing static buff array")?;
        if rows.iter().any(|row| row["category"] == "skill") {
            return Err("skill buffs belong only to the custom Lua catalog".into());
        }
        for v in array(root.field(name)?)? {
            let row = Value::Object(fields(
                v,
                &[
                    ("BuffId", "id"),
                    ("Name", "legacy_label"),
                    ("NameEn", "label_en"),
                    ("Category", "category"),
                    ("StatusIds", "buff_ids"),
                    ("LegacyStatusIds", "legacy_status_ids"),
                    ("LevelPolicy", "level_policy"),
                    ("SkillIds", "skill_ids"),
                    ("Jobs", "job_ids"),
                    ("ExclusiveGroups", "exclusive_groups"),
                    ("Effects", "effect_lines"),
                    ("TargetMonsterIds", "target_monster_ids"),
                    ("Movement", "movement"),
                ],
            )?);
            if row["category"] != "skill" {
                return Err("non-skill buff belongs in JSON".into());
            }
            rows.push(row);
        }
    }
    Ok(doc)
}

/// Compile each custom data set only once per runtime, never per request.
pub fn compile(
    sources: &BTreeMap<String, String>,
    static_buffs: &[u8],
    index: &SkillIndex,
) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let src = |name: &str| {
        sources
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| format!("missing custom Lua {name}"))
    };
    if sources.len() != CURRENT_FILES.len()
        || CURRENT_FILES
            .iter()
            .any(|name| !sources.contains_key(*name))
    {
        return Err("mixed or unsupported custom catalog inventory".into());
    }
    let buffs = buff_entries(static_buffs, src(CURRENT_FILES[3])?)?;
    let skills = original_skill_triggers(src(CURRENT_FILES[1])?, index, &buffs)?;
    let attacks = original_attack_triggers(src(CURRENT_FILES[2])?)?;
    // A Skill Code binding and the selected Buff must agree on stable
    // numeric IDs. Do not silently change either side on import.
    let entries: BTreeMap<_, _> = ["entries", "custom_entries"]
        .into_iter()
        .flat_map(|key| buffs[key].as_array().into_iter().flatten())
        .filter_map(|row| row["id"].as_str().map(|id| (id, &row["skill_ids"])))
        .collect();
    for binding in skills["bindings"]
        .as_array()
        .ok_or("missing skill bindings")?
    {
        let id = binding["buff_entry_id"]
            .as_str()
            .ok_or("invalid buff binding ID")?;
        if entries.get(id).copied() != Some(&binding["skill_ids"]) {
            return Err(format!("skill binding and buff ID disagree: {id}"));
        }
    }
    [
        ("skill_triggers.json", skills),
        ("attack_triggers.json", attacks),
        ("buff_entries.json", buffs),
    ]
    .into_iter()
    .map(|(name, val)| {
        Ok((
            name.into(),
            serde_json::to_vec(&val).map_err(|e| e.to_string())?,
        ))
    })
    .collect()
}
