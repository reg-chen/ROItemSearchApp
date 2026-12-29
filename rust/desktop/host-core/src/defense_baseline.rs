//! Independent, immutable incoming-damage comparison snapshot. It contains
//! only the evaluated Core defense profile, not a mutable build or skill.
use crate::{
    analysis::Source,
    files::read_regular_bounded,
    persistence::{write_selected, Persistence},
};
use ro_core::{
    core::{
        calculation::comparison::NumericDelta,
        io::{project_json::NativeProject, runtime_catalog::RuntimeCatalog},
    },
    defense::DefenseProfile,
    skill_rules::SkillRuleCatalog,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{fs, path::Path};

const LIMIT: usize = 64 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Baseline {
    version: u8,
    #[serde(with = "exact_profile")]
    defense: DefenseProfile,
    target_source: String,
    complete: bool,
}

// The immutable file stores floating-point values as round-trip decimal
// strings. Do not run the JSON number parser over a saved floating-point
// result: a parser without float_roundtrip can move an unchanged baseline
// by one ULP. Integer fields remain exact JSON integers in the private file.
mod exact_profile {
    use ro_core::defense::DefenseProfile;
    use serde::{
        de::Error as _, ser::Error as _, Deserialize, Deserializer, Serialize, Serializer,
    };
    use serde_json::Value;

    pub fn serialize<S: Serializer>(profile: &DefenseProfile, s: S) -> Result<S::Ok, S::Error> {
        let mut value = serde_json::to_value(profile).map_err(S::Error::custom)?;
        let fields = value
            .as_object_mut()
            .ok_or_else(|| S::Error::custom("invalid profile"))?;
        for field in fields.values_mut() {
            if field.is_f64() {
                let n = field
                    .as_f64()
                    .ok_or_else(|| S::Error::custom("invalid decimal"))?;
                *field = Value::String(n.to_string());
            } else if !field.is_i64() {
                return Err(S::Error::custom("nonfinite or invalid defense field"));
            }
        }
        value.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<DefenseProfile, D::Error> {
        let mut value = Value::deserialize(d)?;
        let fields = value
            .as_object_mut()
            .ok_or_else(|| D::Error::custom("invalid profile"))?;
        for field in fields.values_mut() {
            if let Value::String(decimal) = field {
                let n = decimal.parse::<f64>().map_err(D::Error::custom)?;
                let number = serde_json::Number::from_f64(n)
                    .ok_or_else(|| D::Error::custom("nonfinite decimal"))?;
                *field = Value::Number(number);
            } else if field.is_f64() {
                return Err(D::Error::custom(
                    "decimal must use exact snapshot representation",
                ));
            }
        }
        serde_json::from_value(value).map_err(D::Error::custom)
    }
}

impl Baseline {
    fn calculation(&self) -> Result<Value, String> {
        // The Core profile's integral fields stay exact at the IPC boundary.
        let mut defense = serde_json::to_value(self.defense).map_err(|e| e.to_string())?;
        for key in [
            "front_def",
            "after_def",
            "front_mdef",
            "stat_res",
            "stat_mres",
            "total_res",
            "total_mres",
        ] {
            let value = defense[key]
                .as_i64()
                .ok_or("invalid integral defense field")?;
            defense[key] = json!(value.to_string());
        }
        Ok(json!({"defense":defense,"targetSource":self.target_source}))
    }
    fn view(&self) -> Result<Value, String> {
        Ok(
            json!({"version":self.version,"calculation":self.calculation()?,"complete":self.complete}),
        )
    }
}

fn load(path: &Path) -> Result<Option<Baseline>, String> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
        Ok(_) => {}
    }
    let bytes = read_regular_bounded(path, LIMIT as u64)?;
    let baseline: Baseline = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if baseline.version != 1 {
        return Err("unsupported defense comparison baseline version".into());
    }
    Ok(Some(baseline))
}

fn evaluate(
    runtime: &RuntimeCatalog,
    rules: &SkillRuleCatalog,
    mut project: NativeProject,
) -> Result<Baseline, String> {
    // Defense depends on status and the incoming target. Never enable
    // outgoing-damage maximization buffs or require a valid attack skill.
    // Restrict only this owned calculation input to the status/defense scope.
    // A stale editor formula is unrelated to incoming damage.
    project.details.attack_skill = None;
    project.details.attack_level = None;
    project.details.formula_override = None;
    let result = runtime
        .calculate_project_with_skills(&project, None, rules, &[], false)
        .map_err(|e| e.to_string())?;
    let defense = result.defense.map_err(str::to_owned)?;
    Ok(Baseline {
        version: 1,
        defense,
        target_source: format!("{:?}", result.target_source),
        complete: result.complete(),
    })
}

pub fn restore(path: &Path) -> Result<Option<Value>, String> {
    load(path)?.map(|b| b.view()).transpose()
}

pub fn save(
    host: &Persistence,
    rules: &SkillRuleCatalog,
    path: &Path,
    source: Source,
) -> Result<Value, String> {
    let project = host.resolve_draft(source.native_id.as_deref(), &source.draft)?;
    let runtime = host.runtime().ok_or("Select runtime catalog first")?;
    save_resolved(runtime, rules, path, project)
}

pub fn save_resolved(
    runtime: &RuntimeCatalog,
    rules: &SkillRuleCatalog,
    path: &Path,
    project: NativeProject,
) -> Result<Value, String> {
    let baseline = evaluate(runtime, rules, project)?;
    let bytes = serde_json::to_vec(&baseline).map_err(|e| e.to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    // Same bounded, atomic application-owned storage as damage baseline.
    write_selected(path, &["json"], &bytes, LIMIT)?;
    baseline.view()
}

fn worksheet(a: DefenseProfile, b: DefenseProfile) -> Value {
    let mut rows = serde_json::Map::new();
    macro_rules! integers {
        ($($field:ident),* $(,)?) => {
            $(rows.insert(stringify!($field).into(), json!({
                "baseline":a.$field.to_string(),
                "current":b.$field.to_string(),
                "delta":NumericDelta::between_integer(a.$field,b.$field)
            }));)*
        };
    }
    macro_rules! decimals {
        ($($field:ident),* $(,)?) => {
            $(rows.insert(stringify!($field).into(), json!({
                "baseline":a.$field,
                "current":b.$field,
                "delta":NumericDelta::between_decimal(a.$field,b.$field)
            }));)*
        };
    }
    integers!(front_def, after_def, front_mdef, stat_res, stat_mres, total_res, total_mres);
    decimals!(
        body_size_phys,
        body_size_magic,
        body_element_phys,
        body_element_magic,
        body_race_phys,
        body_class_phys,
        body_class_magic,
        body_attr_resist,
        body_melee_phys,
        body_range_phys,
        body_def,
        body_mdef,
        body_res,
        body_mres,
        back_physical_multiplier,
        res_multiplier,
        def_multiplier,
        mres_multiplier,
        mdef_multiplier,
        full_melee_multiplier,
        full_range_multiplier,
        full_magic_multiplier
    );
    Value::Object(rows)
}

pub fn compare(
    host: &Persistence,
    rules: &SkillRuleCatalog,
    path: &Path,
    source: Source,
) -> Result<Value, String> {
    let project = host.resolve_draft(source.native_id.as_deref(), &source.draft)?;
    let runtime = host.runtime().ok_or("Select runtime catalog first")?;
    compare_resolved(runtime, rules, path, project)
}

pub fn compare_resolved(
    runtime: &RuntimeCatalog,
    rules: &SkillRuleCatalog,
    path: &Path,
    project: NativeProject,
) -> Result<Value, String> {
    let baseline = load(path)?.ok_or("Save defense comparison baseline first")?;
    let current = evaluate(runtime, rules, project)?;
    Ok(json!({
        "baseline":baseline.calculation()?,
        "current":current.calculation()?,
        "worksheet":worksheet(baseline.defense,current.defense),
        "complete":baseline.complete&&current.complete,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_worksheet_preserves_large_integer_and_decimal_deltas() {
        // Use a real typed profile rather than interpreting formatted values.
        let mut base: DefenseProfile = serde_json::from_value(json!({
            "body_size_phys":0.0,"body_size_magic":0.0,
            "body_element_phys":0.0,"body_element_magic":0.0,
            "body_race_phys":0.0,"body_class_phys":0.0,"body_class_magic":0.0,
            "body_attr_resist":0.0,"body_melee_phys":0.0,"body_range_phys":0.0,
            "body_def":0.0,"body_mdef":0.0,"body_res":0.0,"body_mres":0.0,
            "front_def":9007199254740993_i64,"after_def":0,"front_mdef":0,
            "stat_res":0,"stat_mres":0,"total_res":0,"total_mres":0,
            "back_physical_multiplier":1.0,"res_multiplier":1.0,"def_multiplier":1.0,
            "mres_multiplier":1.0,"mdef_multiplier":1.0,"full_melee_multiplier":1.0,
            "full_range_multiplier":1.0,"full_magic_multiplier":1.0
        }))
        .unwrap();
        let mut current = base;
        current.front_def += 1;
        current.full_magic_multiplier = 0.75;
        let rows = worksheet(base, current);
        assert_eq!(rows["front_def"]["baseline"], "9007199254740993");
        assert_eq!(rows["front_def"]["current"], "9007199254740994");
        assert_eq!(rows["front_def"]["delta"]["absolute"], "1");
        assert_eq!(rows["full_magic_multiplier"]["delta"]["absolute"], -0.25);
        base.front_def = 0;
        assert_eq!(
            worksheet(base, current)["front_def"]["delta"]["relative_status"],
            "zero_baseline"
        );
    }
}
