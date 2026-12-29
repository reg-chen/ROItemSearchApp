//! Third-party ROCalculator export adapter. No combat formulas or UI state.
//! Core callers project their already-calculated totals into these typed fields.

use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value};
use std::collections::BTreeMap;

type Object = Map<String, Value>;

/// Encode a mapped ROC template without involving the project/Core model.
pub fn encode_roc(mapped_template: &Map<String, Value>) -> Result<String, serde_json::Error> {
    serde_json::to_vec(mapped_template).map(|bytes| STANDARD.encode(bytes))
}

macro_rules! numeric_projection {
    ($name:ident { $($field:ident => $key:literal,)* }) => {
        #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
        #[serde(default, deny_unknown_fields)]
        pub struct $name {
            $(pub $field: Option<Number>,)*
        }
        impl $name {
            fn entries(&self) -> Vec<(&'static str, &Number)> {
                [$(($key, self.$field.as_ref()),)*]
                    .into_iter()
                    .filter_map(|(key, value)| value.map(|value| (key, value)))
                    .collect()
            }
        }
    };
}

numeric_projection!(RocEffects {
    equip_str => "STR",
    equip_agi => "AGI",
    equip_vit => "VIT",
    equip_int => "INT",
    equip_dex => "DEX",
    equip_luk => "LUK",
    equip_pow => "POW",
    equip_sta => "STA",
    equip_wis => "WIS",
    equip_spl => "SPL",
    equip_con => "CON",
    equip_crt => "CRT",
    selected_skill_equipment_damage_percent => "SkillDamagePercent",
    hp => "HP",
    hp_percent => "HPPercent",
    sp => "SP",
    sp_percent => "SPPercent",
    hp_regen_percent => "HPRegenPercent",
    sp_regen_percent => "SPRegenPercent",
    smatk => "SMATK",
    armor_matk => "Matk",
    matk_percent => "MatkPercent",
    race_matk_percent => "RaceMatkPercent",
    size_matk_percent => "SizeMatkPercent",
    level_matk_percent => "LevelMatkPercent",
    elemental_matk_percent => "ElementalMatkPercent",
    elemental_magic_percent => "ElementalMagicPercent",
    target_monster_matk_percent => "MonsterMatkPercent",
    patk => "PATK",
    c_rate => "CRIDR",
    armor_atk => "Atk",
    atk_percent => "AtkPercent",
    race_atk_percent => "RaceAtkPercent",
    size_atk_percent => "SizeAtkPercent",
    level_atk_percent => "LevelAtkPercent",
    elemental_atk_percent => "ElementalAtkPercent",
    critical_damage_percent => "CriDamagePercent",
    melee_attack_damage => "MeleeDamagePercent",
    range_attack_damage => "RangedDamagePercent",
    target_monster_atk_percent => "MonsterAtkPercent",
    hit_atk_damage_percent => "HitAtkDamagePercent",
});

numeric_projection!(RocBaseStatus {
    base_level => "Level",
    job_level => "JOBLevel",
    base_str => "STR",
    base_agi => "AGI",
    base_vit => "VIT",
    base_int => "INT",
    base_dex => "DEX",
    base_luk => "LUK",
    base_pow => "POW",
    base_sta => "STA",
    base_wis => "WIS",
    base_spl => "SPL",
    base_con => "CON",
    base_crt => "CRT",
});

/// These values come from the Core weapon/metadata projection, not a formula.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RocMainWeapon {
    pub class: Option<u32>,
    pub size_small_percent: Option<Number>,
    pub size_middle_percent: Option<Number>,
    pub size_large_percent: Option<Number>,
    pub level: Option<Number>,
    pub grade: Option<Number>,
    pub atk: Option<Number>,
    pub matk: Option<Number>,
    pub refine: Option<Number>,
    pub ammo_atk: Option<Number>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RocSubWeapon {
    pub class: Option<u32>,
    pub level: Option<Number>,
    pub grade: Option<Number>,
    pub matk: Option<Number>,
    pub refine: Option<Number>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RocProjection {
    pub effects: RocEffects,
    pub status: RocBaseStatus,
    pub job_id: Option<u32>,
    pub selected_skill_id: Option<u32>,
    pub weapon_mastery_atk: Option<Number>,
    pub main_weapon: RocMainWeapon,
    pub sub_weapon: RocSubWeapon,
}

/// Exact external calculator codes keyed by official IDs, independent of names.
#[derive(Debug, Default)]
pub struct RocCodes {
    jobs: BTreeMap<u32, String>,
    skills: BTreeMap<u32, String>,
}

impl RocCodes {
    pub fn read(job_json: &str, skill_csv: &[u8]) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct JobRow {
            id: u32,
            roc_code: String,
        }
        #[derive(Deserialize)]
        struct SkillRow {
            #[serde(rename = "ID")]
            id: String,
            #[serde(rename = "Code")]
            code: String,
        }
        let mut jobs = BTreeMap::new();
        for row in serde_json::from_str::<Vec<JobRow>>(job_json).map_err(|e| e.to_string())? {
            if jobs.insert(row.id, row.roc_code).is_some() {
                return Err(format!("duplicate ROC job ID {}", row.id));
            }
        }
        let mut skills = BTreeMap::new();
        let mut reader = csv::ReaderBuilder::new()
            .flexible(true)
            .from_reader(skill_csv);
        for row in reader.deserialize::<SkillRow>() {
            let row = row.map_err(|e| e.to_string())?;
            // Original CSV also contains rows without a numeric official ID.
            let Ok(id) = row.id.trim().parse::<u32>() else {
                continue;
            };
            let code = row.code.trim().to_owned();
            if code.is_empty() {
                continue;
            }
            if skills.get(&id).is_some_and(|previous| previous != &code) {
                return Err(format!("conflicting ROC skill codes for ID {id}"));
            }
            skills.insert(id, code);
        }
        Ok(Self { jobs, skills })
    }
}

fn main_weapon_code(class: u32) -> &'static str {
    match class {
        0 => "Empty",
        1 => "Daggers",
        2 => "OneHandedSwords",
        3 => "TwoHandedSword",
        4 => "Spears",
        5 => "Spears",
        6 => "Axes",
        7 => "Axes",
        8 => "Maces",
        10 => "Rods",
        11 => "Bows",
        12 => "Knuckles",
        13 => "Instruments",
        14 => "Whips",
        15 => "Books",
        16 => "Katars",
        17 => "Pistol",
        18 => "Rifle",
        19 => "Gatling",
        20 => "Shotgun",
        21 => "Grenade",
        22 => "Shuriken",
        23 => "Rods",
        _ => "?", // Original desktop fallback.
    }
}

fn optional_nonempty_object<'a>(
    root: &'a mut Object,
    key: &str,
) -> Result<Option<&'a mut Object>, String> {
    match root.get_mut(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(map)) if map.is_empty() => Ok(None),
        Some(Value::Object(map)) => Ok(Some(map)),
        _ => Err(format!("ROC template {key} must be an object")),
    }
}

fn set_path(root: &mut Object, path: &[&str], value: Value, create: bool) {
    let (last, parents) = path.split_last().expect("nonempty path");
    let mut current = root;
    for key in parents {
        if create {
            let child = current
                .entry((*key).to_owned())
                .or_insert_with(|| Value::Object(Object::new()));
            if !child.is_object() {
                *child = Value::Object(Object::new());
            }
            current = child.as_object_mut().expect("object initialized");
        } else {
            let Some(child) = current.get_mut(*key).and_then(Value::as_object_mut) else {
                return;
            };
            current = child;
        }
    }
    current.insert((*last).into(), value);
}

fn set_num(root: &mut Object, path: &[&str], value: &Option<Number>, create: bool) {
    if let Some(value) = value {
        set_path(root, path, Value::Number(value.clone()), create);
    }
}

/// Clone and fill the original calculator template. Preserve all unrelated
/// fields and existing effect entries. Missing optional numeric fields are
/// not emitted. The original only emits nonzero equipment effects.
pub fn map_template(
    template: &Object,
    input: &RocProjection,
    codes: &RocCodes,
) -> Result<Object, String> {
    let mut output = template.clone();
    let equip = output
        .get_mut("Equip")
        .and_then(Value::as_array_mut)
        .and_then(|list| list.first_mut())
        .and_then(Value::as_object_mut)
        .ok_or("ROC template missing Equip[0] object")?;
    let effects: Vec<_> = input
        .effects
        .entries()
        .into_iter()
        .filter(|(_, value)| value.as_f64() != Some(0.0))
        .map(|(id, value)| {
            serde_json::json!({
                "EffectNumber": value, "EffectType": {"id": id}, "Enable": true
            })
        })
        .collect();
    match equip.get_mut("effectlist") {
        Some(Value::Array(list)) => list.extend(effects),
        None if effects.is_empty() => {}
        _ => return Err("ROC template Equip[0].effectlist must be an array".into()),
    }

    if let Some(status) = optional_nonempty_object(&mut output, "Status")? {
        for (key, value) in input.status.entries() {
            status.insert(key.into(), Value::Number(value.clone()));
        }
        if let Some(job) = input.job_id {
            let code = codes
                .jobs
                .get(&job)
                .ok_or_else(|| format!("unknown ROC job ID {job}"))?;
            status.insert("classid".into(), Value::String(code.clone()));
        }
    }

    let options = output
        .entry("SkillOption".to_owned())
        .or_insert(Value::Null);
    if options.is_null() {
        *options = Value::Object(Object::new());
    }
    let options = options
        .as_object_mut()
        .ok_or("ROC template SkillOption must be an object")?;
    set_num(
        options,
        &["WeaponMasteryATKInput"],
        &input.weapon_mastery_atk,
        false,
    );

    if let (Some(skill), Some(section)) = (
        input.selected_skill_id,
        output.get_mut("Skill").and_then(Value::as_object_mut),
    ) {
        let code = codes
            .skills
            .get(&skill)
            .ok_or_else(|| format!("unknown ROC skill ID {skill}"))?;
        section.insert("id".into(), Value::String(code.clone()));
    }

    if let Some(weapon) = optional_nonempty_object(&mut output, "Weapon")? {
        let main = &input.main_weapon;
        if let Some(class) = main.class {
            set_path(
                weapon,
                &["type", "id"],
                Value::String(main_weapon_code(class).into()),
                true,
            );
        }
        for (path, value) in [
            (&["type", "sizefix", "small"][..], &main.size_small_percent),
            (
                &["type", "sizefix", "middle"][..],
                &main.size_middle_percent,
            ),
            (&["type", "sizefix", "large"][..], &main.size_large_percent),
            (&["level", "id"][..], &main.level),
            (&["grade", "id"][..], &main.grade),
            (&["ATK"][..], &main.atk),
            (&["MATK"][..], &main.matk),
            (&["refinelevel"][..], &main.refine),
            (&["ArrowATK"][..], &main.ammo_atk),
        ] {
            set_num(weapon, path, value, true);
        }
    }

    if let Some(weapon) = optional_nonempty_object(&mut output, "SubWeapon")? {
        let sub = &input.sub_weapon;
        if let Some(class) = sub.class {
            set_path(
                weapon,
                &["type", "id"],
                Value::from(if class == 0 { 0 } else { 2 }),
                false,
            );
        }
        // Asymmetric by design: the original creates nested main-hand
        // sections but skips missing/non-object off-hand sections.
        for (path, value) in [
            (&["level", "id"][..], &sub.level),
            (&["grade", "id"][..], &sub.grade),
            (&["MATK"][..], &sub.matk),
            (&["refinelevel"][..], &sub.refine),
        ] {
            set_num(weapon, path, value, false);
        }
    }

    Ok(output)
}

/// Encode mapped JSON as standard padded base64 over UTF-8, without a newline.
pub fn export(
    template: &Object,
    input: &RocProjection,
    codes: &RocCodes,
) -> Result<String, String> {
    encode_roc(&map_template(template, input, codes)?).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};

    fn codes() -> RocCodes {
        RocCodes::read(
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/data/json/roc_job_codes.json"
            )),
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../data/skillneme.csv"
            )),
        )
        .unwrap()
    }

    #[test]
    fn frozen_desktop_export_projection_and_base64() {
        let fixtures: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/fixtures/roc_reference.json"
        )))
        .unwrap();
        let codes = codes();
        for case in fixtures.as_array().unwrap() {
            let template = case["template"].as_object().unwrap();
            let input: RocProjection = serde_json::from_value(case["projection"].clone()).unwrap();
            let output = export(template, &input, &codes).unwrap();
            let bytes = STANDARD.decode(output).unwrap();
            let decoded: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(decoded, case["expected"], "{}", case["name"]);
        }
    }

    #[test]
    fn rejects_unknown_codes_and_malformed_required_sections() {
        let codes = codes();
        let input = RocProjection {
            job_id: Some(u32::MAX),
            ..Default::default()
        };
        let template = serde_json::json!({"Equip": [{"effectlist": []}], "Status": {"Level": 1}});
        assert!(map_template(template.as_object().unwrap(), &input, &codes).is_err());
        let input = RocProjection {
            selected_skill_id: Some(u32::MAX),
            ..Default::default()
        };
        let template = serde_json::json!({"Equip": [{"effectlist": []}], "Skill": {"id": "x"}});
        assert!(map_template(template.as_object().unwrap(), &input, &codes).is_err());
        let input: RocProjection =
            serde_json::from_value(serde_json::json!({"effects": {"hp": 5}})).unwrap();
        for template in [
            serde_json::json!({}),
            serde_json::json!({"Equip": []}),
            serde_json::json!({"Equip": [{}]}),
        ] {
            assert!(map_template(template.as_object().unwrap(), &input, &codes).is_err());
        }
    }
    #[test]
    fn roc_preserves_template_data_and_unicode() {
        let data = serde_json::json!({"Equip":[{"name":"測試"}],"Status":{"STR":99},"extra":null});
        let output = encode_roc(data.as_object().unwrap()).unwrap();
        let bytes = STANDARD.decode(output).unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), data);
    }
}
