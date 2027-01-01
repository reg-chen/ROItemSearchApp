//! Source-only Lua declarations are normalized once at the IO boundary.
//! Stable IDs, typed validation and effect execution remain in the domain.
use super::query_tables::{read_literal_assignments, Lua};
use crate::{skills::SkillIndex, Id};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub const FILES: [&str; 4] = [
    "lua/custom/equipment_overrides.lua",
    "lua/custom/skill_triggers.lua",
    "lua/custom/attack_triggers.lua",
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

pub fn skill_triggers(source: &str, index: &SkillIndex) -> Result<Value, String> {
    let root = table(source, &["Bindings", "Triggers"])?;
    let bindings = array(root.field("Bindings")?)?
        .into_iter()
        .map(|v| {
            normalize_skills(
                fields(
                    v,
                    &[
                        ("BuffId", "buff_entry_id"),
                        ("Name", "legacy_label"),
                        ("Skills", "source_skill_codes"),
                    ],
                )?,
                index,
            )
        })
        .collect::<Result<Vec<_>, String>>()?;
    let rules = array(root.field("Triggers")?)?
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
        .collect::<Result<Vec<_>, String>>()?;
    Ok(json!({"schema_version":1,"bindings":bindings,"rules":rules}))
}

pub fn attack_triggers(source: &str) -> Result<Value, String> {
    let root = table(source, &["UserAttackTriggers"])?;
    let items = array(root.field("UserAttackTriggers")?)?
        .into_iter()
        .map(|item| {
            let mut row = fields(
                item,
                &[
                    ("Item", "item_id"),
                    ("Name", "label"),
                    ("Kind", "kind"),
                    ("Rules", "rules"),
                ],
            )?;
            let rules = array(item.field("Rules")?)?
                .into_iter()
                .map(|v| {
                    fields(
                        v,
                        &[
                            ("RuleId", "rule_code"),
                            ("Attack", "attack_label"),
                            ("Transform", "transform_label"),
                            ("ChancePct", "chance_pct"),
                            ("Seconds", "seconds"),
                            ("Source", "description"),
                            ("RequirementSource", "requirement_source"),
                            ("RequiresAnyOf", "requires_any_of"),
                            ("Effects", "effect_lines"),
                        ],
                    )
                    .map(Value::Object)
                })
                .collect::<Result<Vec<_>, String>>()?;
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
    let skills = skill_triggers(src(FILES[1])?, index)?;
    let buffs = buff_entries(static_buffs, src(FILES[3])?)?;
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
        ("attack_triggers.json", attack_triggers(src(FILES[2])?)?),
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
