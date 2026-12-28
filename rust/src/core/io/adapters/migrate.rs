//! Strict conversion of fields represented by the current native v3 draft.
//! A real legacy file may contain combat controls, rules or custom notes not
//! yet defined by that draft. Those are blockers, not values to discard.
use super::names::NameResult;
use super::plan::{inspect_names_with_choices, Catalogs, Scope, PARTS};
use crate::io::legacy_json::LegacyInput;
use crate::io::project_json::{
    BuildDetails, Metadata, NativeProject, StoredEmptySlot, StoredEquipment, StoredId, StoredPet,
    StoredRune, StoredSlotEnchant,
};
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
    let skill_names = catalogs.skills;
    let mut choices = choices.clone();
    // A persisted explicit attack ID is evidence, not a guessed candidate.
    if input
        .fields
        .get("skill_name")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty())
    {
        if let Some(id) = input
            .combat
            .get("skill_id")
            .and_then(Value::as_u64)
            .filter(|id| *id > 0)
        {
            if choices
                .get("skill_name")
                .is_some_and(|existing| *existing != id)
            {
                return Err(vec!["conflicting attack skill selection".into()]);
            }
            choices.insert("skill_name".into(), id);
        }
    }
    let decisions = inspect_names_with_choices(input, catalogs, eligible, &choices)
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
    let mut slot_only = BTreeSet::new();
    for decision in decisions {
        match decision.result {
            NameResult::Unique(id) => {
                if matches!(decision.scope, Scope::SlotAttachment { .. }) {
                    slot_only.insert(decision.path.clone());
                }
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
    let mut details = BuildDetails::default();
    let mut learned = BTreeMap::<u32, u16>::new();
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
        let note = input
            .fields
            .get(&note_key)
            .and_then(Value::as_str)
            .unwrap_or("");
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
        if matches!(slot, 100..=102) {
            if attachment_keys.iter().any(|key| ids.contains_key(key)) {
                errors.push(format!("{equip_key}: unsupported special attachments"));
                continue;
            }
            match slot {
                100 => {
                    consumed.extend(["石碑開啟格數".into(), "石碑精煉".into()]);
                    if let Some(id) = ids.get(&equip_key).copied() {
                        let a = number(input.fields.get("石碑開啟格數"), "rune groups");
                        let b = number(input.fields.get(&grade_key), "rune grade groups");
                        let r = number(input.fields.get("石碑精煉"), "rune refine");
                        match (a, b, r) {
                            (Ok(a), Ok(b), Ok(r))
                                if !(a.is_some() && b.is_some() && a != b)
                                    && (0..=6).contains(&a.or(b).unwrap_or(0))
                                    && (0..=20).contains(&r.unwrap_or(refine)) =>
                            {
                                details.rune = Some(StoredRune {
                                    item: StoredId::Official(id),
                                    groups: a.or(b).unwrap_or(0) as u8,
                                    refine: r.unwrap_or(refine) as u8,
                                });
                            }
                            _ => errors.push(format!(
                                "{equip_key}: inconsistent or invalid rune groups/refine"
                            )),
                        }
                    }
                }
                101 => {
                    if let Some(id) = ids.get(&equip_key).copied() {
                        let intimacy = match input
                            .fields
                            .get(&grade_key)
                            .and_then(Value::as_str)
                            .unwrap_or("非常陌生")
                        {
                            "非常陌生" => Some(0),
                            "有點陌生" | "稍微陌生" => Some(1),
                            "普通" => Some(2),
                            "有點親密" | "稍微親密" => Some(3),
                            "非常親密" => Some(4),
                            _ => None,
                        };
                        if let Some(intimacy) = intimacy {
                            details.pet = Some(StoredPet {
                                item: StoredId::Official(id),
                                intimacy,
                            })
                        } else {
                            errors.push(format!("{grade_key}: unsupported intimacy"))
                        }
                    }
                }
                102 => {
                    if ids.contains_key(&equip_key) {
                        errors.push(format!("{equip_key}: skill pseudo-slot item not supported"))
                    }
                    if !note.is_empty() {
                        details.legacy_skill_note = Some(note.into());
                        for line in note.lines() {
                            let line = line.trim();
                            if line.is_empty() {
                                continue;
                            }
                            let parsed =
                                crate::core::io::category_preset::parse_learned_skill_line(line);
                            if let Some((id, level)) = parsed {
                                if id == 0 || learned.insert(id, level).is_some() {
                                    errors.push(format!(
                                        "{note_key}: duplicate or invalid learned skill {id}"
                                    ))
                                }
                            } else {
                                errors.push(format!(
                                    "{note_key}: mixed skill note requires explicit migration"
                                ))
                            }
                        }
                    }
                }
                _ => unreachable!(),
            }
            if slot != 102 && !note.is_empty() {
                errors.push(format!(
                    "{note_key}: special-slot script requires explicit migration"
                ))
            }
            continue;
        }
        if !note.is_empty() {
            if let (Some(grade), true) = (grade, (0..=20).contains(&refine)) {
                details.slot_notes.push(crate::loadout::SlotNote {
                    slot,
                    refine: refine as u8,
                    grade,
                    script: note.into(),
                });
            } else {
                errors.push(format!("{note_key}: invalid note slot refine/grade"))
            }
        }
        let Some(id) = ids.get(&equip_key).copied() else {
            for (socket, key) in attachment_keys.iter().enumerate() {
                if slot_only.contains(key) {
                    details.slot_enchants.push(StoredSlotEnchant {
                        slot,
                        socket: socket as u8,
                        item: StoredId::Official(ids[key]),
                    });
                }
            }
            if attachment_keys
                .iter()
                .any(|k| ids.contains_key(k) && !slot_only.contains(k))
            {
                errors.push(format!("{equip_key}: attachment without resolved host"));
            }
            if note.is_empty() && (refine != 0 || grade.is_some_and(|g| g != 0)) {
                // Preserve editor metadata only for genuinely empty host fields.
                // A nonempty rejected host still cannot become a valid empty row.
                if input
                    .fields
                    .get(&equip_key)
                    .and_then(Value::as_str)
                    .is_none_or(|s| s.trim().is_empty())
                {
                    if let (Some(grade), true) = (grade, (0..=20).contains(&refine)) {
                        details.empty_slot_metadata.push(StoredEmptySlot {
                            slot,
                            refine: refine as u8,
                            grade,
                        });
                    } else {
                        errors.push(format!("{equip_key}: invalid empty-slot refine/grade"));
                    }
                }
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
    consumed.insert("skill_name".into());
    let selected = input
        .combat
        .get("skill_id")
        .and_then(Value::as_u64)
        .filter(|id| *id > 0)
        .or_else(|| ids.get("skill_name").copied());
    if let Some(id) = selected {
        if skill_names.display_name(id).is_none() {
            errors.push(format!("unverified attack skill ID {id}"));
        }
        if let Some(named) = ids.get("skill_name") {
            if *named != id {
                errors.push("attack skill ID/name disagree".into())
            }
        }
        details.attack_skill = Some(StoredId::Official(id));
        details.attack_level = input
            .combat
            .get("skill_level")
            .and_then(Value::as_u64)
            .and_then(|v| u16::try_from(v).ok());
        details.formula_override = input
            .combat
            .get("formula_override")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned);
    }
    consumed.insert("buff".into());
    if let Some(text) = input.fields.get("buff").and_then(Value::as_str) {
        for word in text.split(',').map(str::trim).filter(|x| !x.is_empty()) {
            match word.parse::<u32>() {
                Ok(id) if id > 0 => details.legacy_buff_ids.push(id),
                _ => errors.push(format!("invalid legacy buff ID {word}")),
            }
        }
    }
    // Known stable enemy/attack fields remain in combat without guessing a formula.
    let mut combat = input.combat.clone();
    if details.attack_skill.is_some() {
        combat.remove("skill_id");
        if details.attack_level.is_some() {
            combat.remove("skill_level");
        } else if input.combat.get("skill_level").is_some_and(|v| !empty(v)) {
            errors.push("invalid attack skill level".into())
        }
        if details.formula_override.is_some()
            || input.combat.get("formula_override").is_some_and(empty)
        {
            combat.remove("formula_override");
        } else if input.combat.get("formula_override").is_some() {
            errors.push("invalid attack formula override".into())
        }
    }
    for key in [
        "size",
        "element",
        "race",
        "class",
        "mdef",
        "mdefc",
        "mres",
        "def",
        "defc",
        "res",
        "element_lv",
        "monster_luk",
    ] {
        consumed.insert(key.into());
        if let Some(value) = input.fields.get(key) {
            if !empty(value) {
                if let Some(old) = combat.insert(key.into(), value.clone()) {
                    if old != *value {
                        errors.push(format!("conflicting enemy field {key}"))
                    }
                }
            }
        }
    }
    for (key, value) in &input.fields {
        if !consumed.contains(key) && !empty(value) {
            errors.push(format!("{key}: native v3 mapping not defined"))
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
        skills: learned
            .into_iter()
            .map(|(id, level)| (StoredId::Official(u64::from(id)), level))
            .collect(),
        target: None,
        details,
        combat,
    };
    project.validate().map_err(|error| vec![error])?;
    Ok(project)
}

/// Convert legacy checkbox persistence to stable IDs at the IO boundary.
impl crate::io::runtime_catalog::RuntimeCatalog {
    pub fn restore_legacy_selections(
        &self,
        project: &mut NativeProject,
        restore_numbered: bool,
    ) -> Result<(), String> {
        fn strings(value: Option<&Value>, field: &str) -> Result<Vec<String>, String> {
            let Some(value) = value else {
                return Ok(Vec::new());
            };
            if value.is_null() {
                return Ok(Vec::new());
            }
            value
                .as_array()
                .ok_or_else(|| format!("invalid legacy {field}: expected array"))?
                .iter()
                .map(|v| {
                    v.as_str()
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .ok_or_else(|| format!("invalid legacy {field}: expected nonempty string"))
                })
                .collect()
        }
        let codes = strings(
            project.combat.get("skill_trigger_codes"),
            "skill_trigger_codes",
        )?;
        let labels = strings(project.combat.get("unnumbered_buffs"), "unnumbered_buffs")?;
        let mut dynamic = project.details.dynamic_skills.clone();
        let allowed: BTreeSet<_> = self
            .skill_triggers
            .dynamic_display_order()
            .into_iter()
            .collect();
        for code in codes {
            let id = match self.skills.resolve(&code)? {
                crate::SkillId(crate::Id::Official(id)) if allowed.contains(&id.get()) => id.get(),
                _ => {
                    return Err(format!(
                        "legacy skill trigger {code}: not a dynamic trigger choice"
                    ))
                }
            };
            if !dynamic.contains(&id) {
                dynamic.push(id);
            }
        }
        let mut selected = if restore_numbered {
            self.buffs
                .restore_legacy_ids(&project.details.legacy_buff_ids)
        } else {
            project.details.selected_buffs.clone()
        };
        for label in labels {
            let mut matches = self
                .buffs
                .displays()
                .filter(|row| row.buff_ids.is_empty() && row.label == label);
            let row = matches
                .next()
                .ok_or_else(|| format!("unknown legacy unnumbered buff: {label}"))?;
            if matches.next().is_some() {
                return Err(format!("ambiguous legacy unnumbered buff: {label}"));
            }
            if !selected.contains(&row.id) {
                selected.push(row.id);
            }
        }
        self.buffs.validate_selection(&selected)?;
        // Only remove the source fields after ALL selections were validated.
        project.details.selected_buffs = selected;
        project.details.dynamic_skills = dynamic;
        project.combat.remove("skill_trigger_codes");
        project.combat.remove("unnumbered_buffs");
        Ok(())
    }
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
        assert_eq!(*reloaded, converted);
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

        assert!(errors.iter().any(|e| e.contains("skill_name")));
    }
}
