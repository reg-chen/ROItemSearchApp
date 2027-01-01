//! Third-party ROCalculator export adapter. No combat formulas or UI state.
//! The formal Core result is projected without a second character calculation.

mod native;
pub use native::{export_native, NativeRoc};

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

/// ROC cannot represent arbitrary custom skills or an unresolved Build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RocProjectionError {
    IncompleteProject,
    MissingSkill(usize),
    CustomSkill,
    Numeric(&'static str),
}
impl std::fmt::Display for RocProjectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for RocProjectionError {}

impl RocProjectionError {
    pub fn issue(&self) -> crate::core::calculation::diagnostics::Issue {
        use crate::core::calculation::diagnostics::Issue;
        let (code, field) = match self {
            Self::IncompleteProject => ("incomplete_roc_project", "project"),
            Self::MissingSkill(_) => ("missing_roc_skill", "selected_skills"),
            Self::CustomSkill => ("custom_skill_roc_unavailable", "selected_skills"),
            Self::Numeric(field) => ("invalid_roc_numeric", *field),
        };
        let mut issue = Issue::rejected(code, field);
        if let Self::MissingSkill(index) = self {
            issue.location.field = Some(format!("selected_skills[{index}]"));
        }
        issue
    }
}

impl crate::io::runtime_catalog::RuntimeCatalog {
    /// Project the chosen official skill from an already-calculated complete
    /// project. The index is explicit even for a multi-skill calculation.
    /// No labels, UI globals, synthetic damage, or second formula evaluation.
    pub fn roc_projection(
        &self,
        project: &crate::io::adapters::project_calculation::ProjectCalculation,
        skill_index: usize,
    ) -> Result<RocProjection, RocProjectionError> {
        use crate::{
            aggregation::AggregateUnit,
            damage::{roc_skill_equipment_bonus, OutgoingDamageEffects},
            effects::{DamageKind as D, Direction, Metric},
            execute::ResolvedTarget,
            Id,
        };
        use RocProjectionError as E;
        if !project.complete() {
            return Err(E::IncompleteProject);
        }
        let skill = project
            .calculation
            .skills
            .get(skill_index)
            .ok_or(E::MissingSkill(skill_index))?;
        let Id::Official(skill_id) = skill.id.0 else {
            return Err(E::CustomSkill);
        };
        let character = &project.calculation.character;
        let stat = character.effects.character.final_stats;
        let fx = &character.effects.effects;
        let numeric = |value, name| Number::from_f64(value).map(Some).ok_or(E::Numeric(name));
        let integer = |value, name| Number::from_i128(value).map(Some).ok_or(E::Numeric(name));
        let sum =
            |metric, unit| fx.formula_sum(metric, ResolvedTarget::Global, Direction::Neutral, unit);
        let flat = |id| sum(Metric::Parameter(id), AggregateUnit::Flat);
        let percent = |id| sum(Metric::Parameter(id), AggregateUnit::Percent);
        let outgoing = OutgoingDamageEffects::new(fx, skill.inputs.target);
        let [str_, agi, vit, int_, dex, luk, pow, sta, wis, spl, con, crt] = stat.equip.0;
        let effects = RocEffects {
            equip_str: integer(str_, "equip_str")?,
            equip_agi: integer(agi, "equip_agi")?,
            equip_vit: integer(vit, "equip_vit")?,
            equip_int: integer(int_, "equip_int")?,
            equip_dex: integer(dex, "equip_dex")?,
            equip_luk: integer(luk, "equip_luk")?,
            equip_pow: integer(pow, "equip_pow")?,
            equip_sta: integer(sta, "equip_sta")?,
            equip_wis: integer(wis, "equip_wis")?,
            equip_spl: integer(spl, "equip_spl")?,
            equip_con: integer(con, "equip_con")?,
            equip_crt: integer(crt, "equip_crt")?,
            selected_skill_equipment_damage_percent: numeric(
                roc_skill_equipment_bonus(&self.combat_tables, fx, skill_id.get()),
                "selected_skill_equipment_damage_percent",
            )?,
            hp: numeric(flat(109), "hp")?,
            hp_percent: numeric(percent(111), "hp_percent")?,
            sp: numeric(flat(110), "sp")?,
            sp_percent: numeric(percent(112), "sp_percent")?,
            hp_regen_percent: numeric(percent(113), "hp_regen_percent")?,
            sp_regen_percent: numeric(percent(114), "sp_regen_percent")?,
            smatk: numeric(flat(243), "smatk")?,
            armor_matk: numeric(skill.attack.matk_armor, "armor_matk")?,
            matk_percent: numeric(skill.attack.matk_percent, "matk_percent")?,
            race_matk_percent: numeric(outgoing.race(D::Magical), "race_matk_percent")?,
            size_matk_percent: numeric(outgoing.size(D::Magical), "size_matk_percent")?,
            level_matk_percent: numeric(outgoing.enemy_class(D::Magical), "level_matk_percent")?,
            elemental_matk_percent: numeric(
                outgoing.enemy_element(D::Magical),
                "elemental_matk_percent",
            )?,
            elemental_magic_percent: numeric(
                outgoing.magic_attack_element(skill.inputs.attack_element),
                "elemental_magic_percent",
            )?,
            target_monster_matk_percent: numeric(
                outgoing.global(D::SpecificMonsterMagical),
                "target_monster_matk_percent",
            )?,
            patk: numeric(flat(242), "patk")?,
            c_rate: numeric(flat(253), "c_rate")?,
            armor_atk: numeric(skill.attack.atk_armor, "armor_atk")?,
            atk_percent: numeric(skill.attack.atk_percent, "atk_percent")?,
            race_atk_percent: numeric(outgoing.race(D::Physical), "race_atk_percent")?,
            size_atk_percent: numeric(outgoing.size(D::Physical), "size_atk_percent")?,
            level_atk_percent: numeric(outgoing.enemy_class(D::Physical), "level_atk_percent")?,
            elemental_atk_percent: numeric(
                outgoing.enemy_element(D::Physical),
                "elemental_atk_percent",
            )?,
            critical_damage_percent: numeric(
                outgoing.global(D::Critical),
                "critical_damage_percent",
            )?,
            melee_attack_damage: numeric(outgoing.global(D::Melee), "melee_attack_damage")?,
            range_attack_damage: numeric(outgoing.global(D::Ranged), "range_attack_damage")?,
            target_monster_atk_percent: numeric(
                outgoing.global(D::SpecificMonsterPhysical),
                "target_monster_atk_percent",
            )?,
            hit_atk_damage_percent: numeric(outgoing.global(D::Hit), "hit_atk_damage_percent")?,
        };
        let [str_, agi, vit, int_, dex, luk, pow, sta, wis, spl, con, crt] = stat.base.0;
        let status = RocBaseStatus {
            base_level: Some(Number::from(project.base_level)),
            job_level: Some(Number::from(project.job_level)),
            base_str: integer(str_, "base_str")?,
            base_agi: integer(agi, "base_agi")?,
            base_vit: integer(vit, "base_vit")?,
            base_int: integer(int_, "base_int")?,
            base_dex: integer(dex, "base_dex")?,
            base_luk: integer(luk, "base_luk")?,
            base_pow: integer(pow, "base_pow")?,
            base_sta: integer(sta, "base_sta")?,
            base_wis: integer(wis, "base_wis")?,
            base_spl: integer(spl, "base_spl")?,
            base_con: integer(con, "base_con")?,
            base_crt: integer(crt, "base_crt")?,
        };
        let right = character.right_weapon;
        let left = character.left_weapon;
        // ROC exports the weapon's raw per-size table, not the selected
        // target's effective size multiplier after perfect-size effects.
        let size = |target, name| {
            numeric(
                self.combat_tables.size_multiplier(right.class, target) * 100.0,
                name,
            )
        };
        Ok(RocProjection {
            effects,
            status,
            job_id: Some(project.job_id),
            selected_skill_id: Some(skill_id.get()),
            weapon_mastery_atk: numeric(
                sum(Metric::MasteryAtk, AggregateUnit::Flat),
                "weapon_mastery_atk",
            )?,
            main_weapon: RocMainWeapon {
                class: Some(right.class),
                size_small_percent: size(0, "size_small_percent")?,
                size_middle_percent: size(1, "size_middle_percent")?,
                size_large_percent: size(2, "size_large_percent")?,
                level: Some(Number::from(right.level)),
                grade: Some(Number::from(right.grade)),
                atk: Some(Number::from(right.atk)),
                matk: Some(Number::from(right.matk)),
                refine: Some(Number::from(right.refine)),
                ammo_atk: numeric(skill.attack.ammo_atk, "ammo_atk")?,
            },
            sub_weapon: RocSubWeapon {
                class: Some(left.class),
                level: Some(Number::from(left.level)),
                grade: Some(Number::from(left.grade)),
                matk: Some(Number::from(left.matk)),
                refine: Some(Number::from(left.refine)),
            },
        })
    }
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

/// Read the original ROC template from the selected immutable source bundle.
/// Native export requires Status/Enemy objects; the common mapper checks the
/// remaining shape without altering the captured template. Invalid sources
/// are rejected explicitly rather than falling back to an executable copy.
pub(crate) fn read_native_template(bytes: &[u8]) -> Result<Object, String> {
    if bytes.len() > 1024 * 1024 {
        return Err("ROC template exceeds size limit".into());
    }
    let template: Object =
        serde_json::from_slice(bytes).map_err(|e| format!("ROC template: {e}"))?;
    for key in ["Status", "Enemy"] {
        if !template
            .get(key)
            .and_then(Value::as_object)
            .is_some_and(|section| !section.is_empty())
        {
            return Err(format!("ROC template missing {key} object"));
        }
    }
    map_template(&template, &RocProjection::default(), &RocCodes::default())?;
    Ok(template)
}

#[cfg(test)]
#[test]
fn native_template_rejects_missing_or_invalid_required_sections() {
    let original = include_bytes!("../../../../data/default.txt");
    // The actual original is an external source at runtime, only pinned
    // here as a fixture to test the receiver's expected shape.
    let template = read_native_template(original).unwrap();
    for key in ["Equip", "Enemy", "Status"] {
        let mut invalid = template.clone();
        invalid.remove(key);
        assert!(read_native_template(&serde_json::to_vec(&invalid).unwrap()).is_err());
    }
    assert!(read_native_template(b"[]").is_err());
    let mut invalid = template;
    invalid.insert("SkillOption".to_owned(), Value::Bool(false));
    assert!(read_native_template(&serde_json::to_vec(&invalid).unwrap()).is_err());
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
