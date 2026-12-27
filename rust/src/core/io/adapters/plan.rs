//! Inspect real v0-v2 inputs without rewriting the source. The result is a
//! migration plan, not a v3 save: unresolved IDs and unsupported fields must
//! be addressed by the caller before constructing the native Core Build.
use super::enchant_routes::EnchantRoutes;
use super::names::{NameIndex, NameResult};
use crate::io::legacy_json::LegacyInput;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const PARTS: &[(u16, &str)] = &[
    (10, "頭上"),
    (11, "頭中"),
    (12, "頭下"),
    (2, "鎧甲"),
    (4, "右手(武器)"),
    (110, "投擲物品"),
    (3, "左手(盾牌)"),
    (5, "披肩"),
    (6, "鞋子"),
    (7, "飾品右"),
    (8, "飾品左"),
    (30, "影子鎧甲"),
    (31, "影子手套"),
    (32, "影子盾牌"),
    (33, "影子鞋子"),
    (34, "影子耳環右"),
    (35, "影子墬子左"),
    (41, "服飾頭上"),
    (42, "服飾頭中"),
    (43, "服飾頭下"),
    (44, "服飾斗篷"),
    (100, "符文石碑"),
    (101, "寵物蛋"),
    (102, "技能"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    Job,
    AttackSkill,
    Equipment {
        slot: u16,
    },
    SlotAttachment {
        slot: u16,
        socket: u8,
    },
    Attachment {
        slot: u16,
        socket: u8,
        host: Option<u64>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub path: String,
    pub original: String,
    pub scope: Scope,
    /// Unfiltered catalog lookup retained as evidence even if the supplied
    /// context rejects all candidates.
    pub original_candidates: NameResult,
    pub result: NameResult,
}

pub struct Catalogs<'a> {
    pub items: &'a NameIndex,
    pub jobs: &'a NameIndex,
    pub skills: &'a NameIndex,
    pub enchant_routes: Option<&'a EnchantRoutes>,
}

/// Shared name resolution for project and equipment preset migration, including
/// positive enchant-route evidence only when the scoped lookup is ambiguous.
pub(crate) fn resolve_scoped_name(
    index: &NameIndex,
    enchant_routes: Option<&EnchantRoutes>,
    scope: &Scope,
    name: &str,
    eligible: impl Fn(&Scope, u64) -> bool,
) -> (NameResult, NameResult) {
    let original = index.resolve(name, |_| true);
    let mut result = index.resolve(name, |id| eligible(scope, id));
    if let (
        Some(routes),
        Scope::Attachment {
            socket,
            host: Some(host),
            ..
        },
    ) = (enchant_routes, scope)
    {
        result = routes.narrow(index, *host, *socket, result);
    }
    (original, result)
}

/// The predicate is supplied by Core's verified catalog/slot/host rules.
/// Passing a permissive predicate produces an audit only; never treat it
/// as validated equipment legality.
pub fn inspect_names(
    input: &LegacyInput,
    catalogs: Catalogs<'_>,
    eligible: impl Fn(&Scope, u64) -> bool,
) -> Result<Vec<Decision>, String> {
    inspect_names_with_choices(input, catalogs, eligible, &BTreeMap::new())
}

/// A selection is scoped to the exact legacy field. Apply it before deriving
/// the host of its attachment requests; otherwise a choice of host would not
/// propagate to the sockets. A stale or out-of-context choice is an error.
pub fn inspect_names_with_choices(
    input: &LegacyInput,
    catalogs: Catalogs<'_>,
    eligible: impl Fn(&Scope, u64) -> bool,
    choices: &BTreeMap<String, u64>,
) -> Result<Vec<Decision>, String> {
    let mut decisions = Vec::new();
    let mut used = BTreeSet::new();
    let read = |key: &str| -> Result<Option<String>, String> {
        match input.fields.get(key) {
            None | Some(serde_json::Value::Null) => Ok(None),
            Some(serde_json::Value::String(value)) if value.trim().is_empty() => Ok(None),
            Some(serde_json::Value::String(value)) => Ok(Some(value.clone())),
            // Never turn an unexpected numeric/bool/object legacy value into
            // a guessed name or ID.
            Some(_) => Err(format!("legacy name at {key} must be a string")),
        }
    };
    let mut decide = |path: String, original: String, scope: Scope, index: &NameIndex| {
        let (original_candidates, mut result) =
            resolve_scoped_name(index, catalogs.enchant_routes, &scope, &original, &eligible);
        if let Some(&choice) = choices.get(&path) {
            let permitted = match &result {
                NameResult::Unique(id) => *id == choice,
                NameResult::Ambiguous(ids) => ids.contains(&choice),
                _ => false,
            };
            if !permitted {
                return Err(format!("invalid or stale ID selection at {path}: {choice}"));
            }
            used.insert(path.clone());
            result = NameResult::Unique(choice);
        }
        Ok(Decision {
            path,
            original,
            scope,
            original_candidates,
            result,
        })
    };
    for (key, scope, index) in [
        ("JOB", Scope::Job, catalogs.jobs),
        ("skill_name", Scope::AttackSkill, catalogs.skills),
    ] {
        if let Some(name) = read(key)? {
            decisions.push(decide(key.into(), name, scope, index)?);
        }
    }
    for &(slot, name) in PARTS {
        let key = format!("{name}_equip");
        let host_name = read(&key)?;
        let intentionally_empty = host_name.is_none();
        let host = if let Some(value) = host_name {
            let decision = decide(key, value, Scope::Equipment { slot }, catalogs.items)?;
            let host = match decision.result {
                NameResult::Unique(id) => Some(id),
                _ => None,
            };
            decisions.push(decision);
            host
        } else {
            None
        };
        for socket in 0..4 {
            let key = format!("{name}_card{}", socket + 1);
            if let Some(value) = read(&key)? {
                decisions.push(decide(
                    key,
                    value,
                    if intentionally_empty && matches!(slot, 30..=35 | 41..=44) {
                        Scope::SlotAttachment { slot, socket }
                    } else {
                        Scope::Attachment { slot, socket, host }
                    },
                    catalogs.items,
                )?);
            }
        }
    }
    if used.len() != choices.len() {
        return Err("ID selections contain a field absent from the source project".into());
    }
    Ok(decisions)
}

/// Skill name rows may repeat names with different official IDs. Keep all
/// candidates; do not copy the legacy last-name-wins map.
pub fn skill_names(csv: &[u8]) -> Result<NameIndex, String> {
    #[derive(serde::Deserialize)]
    struct Row {
        #[serde(rename = "ID")]
        id: String,
        #[serde(rename = "Name")]
        name: String,
    }
    let mut result = NameIndex::default();
    let mut reader = csv::ReaderBuilder::new().flexible(true).from_reader(csv);
    for row in reader.deserialize::<Row>() {
        let row = row.map_err(|e| e.to_string())?;
        if let Ok(id) = row.id.trim().parse::<u32>() {
            if id != 0 && !row.name.trim().is_empty() {
                result.add_alias(id.into(), &row.name)?;
            }
        }
    }
    Ok(result)
}

/// Frozen job name aliases (identity comes from the official numeric ID).
pub fn job_names(json: &[u8]) -> Result<NameIndex, String> {
    let names: Vec<(u32, String)> = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    let mut index = NameIndex::default();
    for (id, name) in names {
        index.add_alias(id.into(), &name)?;
    }
    Ok(index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::legacy_json::import_json;
    use std::{fs, path::Path};

    #[test]
    fn real_legacy_files_are_scanned_directly_and_conflicts_remain_visible() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let data = root.join("data");
        let items = NameIndex::from_iteminfo(
            &fs::read_to_string(data.join("iteminfo_new.lua")).unwrap(),
            &fs::read_to_string(data.join("USER_iteminfo_new.lua")).unwrap(),
        )
        .unwrap();
        let jobs = job_names(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/data/json/legacy_job_names.json"
        )))
        .unwrap();
        let skills = skill_names(&fs::read(data.join("skillneme.csv")).unwrap()).unwrap();
        let routes = EnchantRoutes::read(
            &fs::read_to_string(data.join("ItemDBNameTbl.lua")).unwrap(),
            &fs::read_to_string(data.join("EnchantList.lua")).unwrap(),
        )
        .unwrap();
        let directory = root.join("rust/fixtures/real_builds");
        let mut count = 0;
        let mut decisions = 0;
        let mut ambiguous = 0;
        let mut missing = 0;
        for entry in fs::read_dir(directory).unwrap() {
            let file = entry.unwrap().path();
            if !file
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("case-")
            {
                continue;
            }
            let input = import_json(&fs::read(file).unwrap()).unwrap();
            let resolved = inspect_names(
                &input,
                Catalogs {
                    items: &items,
                    jobs: &jobs,
                    skills: &skills,
                    enchant_routes: Some(&routes),
                },
                |_, _| true,
            )
            .unwrap();
            let expected = input
                .fields
                .iter()
                .filter(|(key, value)| {
                    (key.as_str() == "JOB"
                        || key.as_str() == "skill_name"
                        || key.ends_with("_equip")
                        || (1..=4).any(|i| key.ends_with(&format!("_card{i}"))))
                        && value.as_str().is_some_and(|s| !s.trim().is_empty())
                })
                .count();
            assert_eq!(
                resolved.len(),
                expected,
                "must not silently omit any named field"
            );
            for decision in resolved {
                decisions += 1;
                match decision.result {
                    NameResult::Ambiguous(_) => ambiguous += 1,
                    NameResult::Missing | NameResult::ExplicitIdMismatch(_) => missing += 1,
                    NameResult::Unique(_) => {}
                }
            }
            count += 1;
        }
        assert_eq!(count, 55);
        assert!(decisions > 1000);
        assert!(ambiguous > 0);
        println!("legacy files={count}, named fields={decisions}, ambiguous={ambiguous}, missing/mismatch={missing}");
        assert_eq!(
            items.resolve("技能後延遲Lv.3", |_| true),
            NameResult::Ambiguous(vec![4950, 310853])
        );
        assert_eq!(
            items.resolve("技能後延遲Lv.3 (ID:310853)", |_| true),
            NameResult::Unique(310853)
        );
    }

    #[test]
    fn resolved_host_and_socket_are_passed_to_context_policy() {
        let mut items = NameIndex::default();
        items.add_alias(460020, "瘋狂兔寶寶-LT [1]").unwrap();
        items.add_alias(4950, "技能後延遲Lv.3").unwrap();
        items.add_alias(310853, "技能後延遲Lv.3").unwrap();
        let jobs = NameIndex::default();
        let skills = NameIndex::default();
        let raw = serde_json::json!({"左手(盾牌)_equip":"瘋狂兔寶寶-LT [1]","左手(盾牌)_card4":"技能後延遲Lv.3"});
        let input = import_json(&serde_json::to_vec(&raw).unwrap()).unwrap();
        let decisions = inspect_names(
            &input,
            Catalogs {
                items: &items,
                jobs: &jobs,
                skills: &skills,
                enchant_routes: None,
            },
            |scope, id| match scope {
                Scope::Attachment {
                    slot: 3,
                    socket: 3,
                    host: Some(460020),
                } => id == 310853,
                _ => true,
            },
        )
        .unwrap();
        assert_eq!(
            decisions[1].original_candidates,
            NameResult::Ambiguous(vec![4950, 310853])
        );
        assert_eq!(decisions[1].result, NameResult::Unique(310853));
    }
    #[test]
    fn user_choice_is_scoped_and_propagates_to_host_of_attachment() {
        let mut items = NameIndex::default();
        items.add_alias(10, "主件").unwrap();
        items.add_alias(20, "主件").unwrap();
        items.add_alias(30, "附魔").unwrap();
        items.add_alias(40, "附魔").unwrap();
        let jobs = NameIndex::default();
        let skills = NameIndex::default();
        let raw = serde_json::json!({"頭上_equip":"主件","頭上_card4":"附魔"});
        let input = import_json(&serde_json::to_vec(&raw).unwrap()).unwrap();
        let catalogs = || Catalogs {
            items: &items,
            jobs: &jobs,
            skills: &skills,
            enchant_routes: None,
        };
        let eligible = |scope: &Scope, id| match scope {
            Scope::Attachment { host: Some(20), .. } => id == 40,
            _ => true,
        };
        let choices = BTreeMap::from([("頭上_equip".into(), 20)]);
        let decisions = inspect_names_with_choices(&input, catalogs(), eligible, &choices).unwrap();
        assert_eq!(decisions[0].result, NameResult::Unique(20));
        assert_eq!(decisions[1].result, NameResult::Unique(40));
        let stale = BTreeMap::from([("頭上_equip".into(), 99)]);
        assert!(inspect_names_with_choices(&input, catalogs(), eligible, &stale).is_err());
        let wrong = BTreeMap::from([("頭上_equip".into(), 20), ("頭上_card4".into(), 30)]);
        assert!(inspect_names_with_choices(&input, catalogs(), eligible, &wrong).is_err());
    }
}
