//! Strict conversion of fields represented by the current native v3 draft.
//! A real legacy file may contain combat controls, rules or custom notes not
//! yet defined by that draft. Those are blockers, not values to discard.
use super::names::NameResult;
use super::plan::{inspect_names_with_choices, Catalogs, Scope, PARTS};
use crate::io::legacy_json::LegacyInput;
use crate::io::project_json::{Metadata, NativeProject, StoredEquipment, StoredId};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const STATS: &[(&str, &str)] = &[
    ("BaseLv", "base_level"),
    ("JobLv", "job_level"),
    ("STR", "str"),
    ("AGI", "agi"),
    ("VIT", "vit"),
    ("INT", "int"),
    ("DEX", "dex"),
    ("LUK", "luk"),
    ("POW", "pow"),
    ("STA", "sta"),
    ("WIS", "wis"),
    ("SPL", "spl"),
    ("CON", "con"),
    ("CRT", "crt"),
    ("MHP", "mhp"),
    ("MSP", "msp"),
];

fn number(value: Option<&Value>, field: &str) -> Result<Option<i64>, String> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Value::String(s)) => s
            .trim()
            .parse()
            .map(Some)
            .map_err(|_| format!("invalid integer at {field}")),
        Some(Value::Number(n)) => n
            .as_i64()
            .map(Some)
            .ok_or_else(|| format!("invalid integer at {field}")),
        _ => Err(format!("invalid integer at {field}")),
    }
}
fn empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => false,
    }
}

/// A caller must supply Core's real context legality predicate, not just name
/// equality. A successful result is a persistence DTO only; calculation and
/// migration of the remaining fields require the final Core Build contract.
pub fn migrate_representable(
    input: &LegacyInput,
    catalogs: Catalogs<'_>,
    eligible: impl Fn(&Scope, u64) -> bool,
    choices: &BTreeMap<String, u64>,
) -> Result<NativeProject, Vec<String>> {
    let items = catalogs.items;
    let decisions = inspect_names_with_choices(input, catalogs, eligible, choices)
        .map_err(|error| vec![error])?;
    let mut errors = Vec::new();
    for key in input.metadata.keys() {
        if key != "schema" && key != "version" {
            errors.push(format!(
                "_roitemsearch_build.{key}: native v3 mapping not defined"
            ));
        }
    }
    let mut ids = BTreeMap::new();
    for decision in decisions {
        match decision.result {
            NameResult::Unique(id) => {
                ids.insert(decision.path, id);
            }
            result => errors.push(format!(
                "{}: {:?} ({:?})",
                decision.path, result, decision.original_candidates
            )),
        }
    }
    let mut consumed = BTreeSet::new();
    let mut stats = BTreeMap::new();
    for &(legacy, stable) in STATS {
        consumed.insert(legacy.to_owned());
        match number(input.fields.get(legacy), legacy) {
            Ok(Some(value)) => {
                stats.insert(stable.into(), value);
            }
            Ok(None) => {}
            Err(error) => errors.push(error),
        }
    }
    consumed.insert("JOB".to_owned());
    let job_id = match ids.get("JOB").copied().map(u32::try_from) {
        Some(Ok(id)) => id,
        Some(Err(_)) => {
            errors.push("JOB id exceeds u32".into());
            0
        }
        None => 0,
    };
    let mut equipment = Vec::new();
    for &(slot, name) in PARTS {
        let equip_key = format!("{name}_equip");
        let grade_key = format!("{name}_階級");
        let note_key = format!("{name}_note");
        consumed.extend([
            name.to_owned(),
            equip_key.clone(),
            grade_key.clone(),
            note_key.clone(),
        ]);
        let attachment_keys: Vec<_> = (1..=4)
            .map(|socket| format!("{name}_card{socket}"))
            .collect();
        consumed.extend(attachment_keys.iter().cloned());
        if input
            .fields
            .get(&note_key)
            .is_some_and(|value| !empty(value))
        {
            errors.push(format!(
                "{note_key}: native v3 note/skill-command persistence not yet defined"
            ));
        }
        let refine = match number(input.fields.get(name), name) {
            Ok(value) => value.unwrap_or(0),
            Err(error) => {
                errors.push(error);
                0
            }
        };
        let grade = match input.fields.get(&grade_key) {
            None | Some(Value::Null) => Some(0),
            Some(Value::String(s)) => match s.trim() {
                "" | "N" => Some(0),
                "D" => Some(1),
                "C" => Some(2),
                "B" => Some(3),
                "A" => Some(4),
                _ => None,
            },
            _ => None,
        };
        let Some(id) = ids.get(&equip_key).copied() else {
            if attachment_keys.iter().any(|k| ids.contains_key(k)) {
                errors.push(format!("{equip_key}: attachment without resolved host"));
            }
            if refine != 0 || grade.is_some_and(|g| g != 0) {
                errors.push(format!(
                    "{equip_key}: refinement/grade without resolved host"
                ));
            }
            // The old format has default pet intimacy even with no pet.
            // It defaults to the original "very unfamiliar" and has no effect.
            if grade.is_none()
                && !(slot == 101
                    && input.fields.get(&grade_key).and_then(Value::as_str) == Some("非常陌生"))
            {
                errors.push(format!("{grade_key}: unsupported empty-slot grade"));
            }
            continue;
        };
        if matches!(slot, 100..=102) {
            errors.push(format!(
                "{equip_key}: special rune/pet/skill slot is not fully defined by native v3 draft"
            ));
            continue;
        }
        let Some(grade) = grade else {
            errors.push(format!("{grade_key}: unsupported grade"));
            continue;
        };
        if !(0..=20).contains(&refine) {
            errors.push(format!("{name}: invalid refine"));
            continue;
        }
        let mut cards = vec![None; 4];
        let mut enchants = vec![None; 4];
        for (socket, key) in attachment_keys.iter().enumerate() {
            if let Some(id) = ids.get(key) {
                match items.socket_count(ids[&equip_key]) {
                    Some(count) if socket < count as usize => {
                        cards[socket] = Some(StoredId::Official(*id))
                    }
                    Some(_) => enchants[socket] = Some(StoredId::Official(*id)),
                    None => errors.push(format!("{key}: host socket count unavailable")),
                }
            }
        }
        equipment.push(StoredEquipment {
            slot,
            item: StoredId::Official(id),
            refine: refine as u8,
            grade,
            cards,
            enchants,
        });
    }
    // The documented draft does not establish the meaning of the selected
    // damage skill, custom monster inputs, inherited buffs or saved notes.
    // A legacy combat object may be preserved unchanged only if it is empty
    // or contains the already documented triggers field.
    for (key, value) in &input.fields {
        if !consumed.contains(key) && !empty(value) {
            errors.push(format!("{key}: native v3 mapping not defined"));
        }
    }
    for (key, value) in &input.combat {
        if key != "triggers" && !empty(value) {
            errors.push(format!(
                "_roitemsearch_combat.{key}: native v3 mapping not defined"
            ));
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let project = NativeProject {
        metadata: Metadata::default(),
        region: "TWRO".into(),
        job_id,
        stats,
        equipment,
        skills: vec![],
        target: None,
        combat: input.combat.clone(),
    };
    project.validate().map_err(|error| vec![error])?;
    Ok(project)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::adapters::names::NameIndex;
    use crate::io::{legacy_json::import_json, read_project, ReadProject};
    use serde_json::json;

    #[test]
    fn raw_legacy_to_native_json_roundtrip_and_card_positions() {
        let items = NameIndex::from_iteminfo(
            r#"tbl = {
            [400039] = {identifiedDisplayName = "頭具", slotCount = 1},
            [300066] = {identifiedDisplayName = "卡片", slotCount = 0},
            [310853] = {identifiedDisplayName = "附魔", slotCount = 0}
        }"#,
            "",
        )
        .unwrap();
        let mut jobs = NameIndex::default();
        jobs.add_alias(4307, "終極初學者").unwrap();
        let skills = NameIndex::default();
        let input = import_json(br#"{"JOB":"\u7d42\u6975\u521d\u5b78\u8005","BaseLv":"200","STR":"90","\u982d\u4e0a_equip":"\u982d\u5177 [1]","\u982d\u4e0a":"12","\u982d\u4e0a_\u968e\u7d1a":"A","\u982d\u4e0a_card1":"\u5361\u7247","\u982d\u4e0a_card4":"\u9644\u9b54"}"#).unwrap();
        let converted = migrate_representable(
            &input,
            Catalogs {
                items: &items,
                jobs: &jobs,
                skills: &skills,
                enchant_routes: None,
            },
            |_, _| true,
            &BTreeMap::new(),
        )
        .unwrap();
        let ReadProject::Native(reloaded) = read_project(&converted.encode().unwrap()).unwrap()
        else {
            panic!("expected native v3")
        };
        assert_eq!(reloaded, converted);
        assert_eq!(
            reloaded.equipment[0].cards,
            vec![Some(StoredId::Official(300066)), None, None, None]
        );
        assert_eq!(
            reloaded.equipment[0].enchants,
            vec![None, None, None, Some(StoredId::Official(310853))]
        );
        assert_eq!(reloaded.equipment[0].slot, 10);
    }

    #[test]
    fn unresolved_or_unrepresentable_input_cannot_be_written_as_v3() {
        let items = NameIndex::default();
        let jobs = NameIndex::default();
        let skills = NameIndex::default();
        let input=import_json(&serde_json::to_vec(&json!({"頭上_equip":"不存在","頭上_note":"AddExtParam(1,45,30)","skill_name":"技能"})).unwrap()).unwrap();
        let errors = migrate_representable(
            &input,
            Catalogs {
                items: &items,
                jobs: &jobs,
                skills: &skills,
                enchant_routes: None,
            },
            |_, _| true,
            &BTreeMap::new(),
        )
        .unwrap_err();
        assert!(errors.iter().any(|e| e.contains("頭上_equip")));
        assert!(errors.iter().any(|e| e.contains("頭上_note")));
        assert!(errors.iter().any(|e| e.contains("skill_name")));
    }
}
