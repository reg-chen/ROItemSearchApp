//! One persisted combat-key contract shared by Core normalization and the
//! desktop transport. Dedicated fields and evidence are not editable through
//! the generic renderer map. This classifies wire shapes, not gameplay rules.
use crate::{core::calculation::movement::MovementState, skill_rules::TargetCondition};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CombatField {
    Scalar,
    Flag,
    Object,
    TargetConditions,
    Movement,
    Dedicated,
}

fn field(key: &str) -> Option<CombatField> {
    use CombatField::*;
    Some(match key {
        "size"
        | "element"
        | "element_lv"
        | "race"
        | "class"
        | "def"
        | "defc"
        | "res"
        | "mdef"
        | "mdefc"
        | "mres"
        | "monster_luk"
        | "enemy_flee"
        | "enemy_required_cri"
        | "enemy_luck"
        | "monster_attack_element"
        | "attack_element"
        | "damage_multiplier_percent"
        | "betelgeuse_def"
        | "betelgeuse_soul"
        | "betelgeuse_reduction_percent" => Scalar,
        "use_logout_hpsp" | "hpsp_input_widget" | "attack_element_auto" => Flag,
        "monster" | "skill_weights" | "special" => Object,
        "target_conditions" => TargetConditions,
        "movement" => Movement,
        // Existing typed draft fields and preserved migration/replay evidence.
        "include_job_bonus"
        | "hp_percent"
        | "sp_percent"
        | "editor_force_search"
        | "rrf_import_evidence"
        | "skill_id"
        | "skill_level"
        | "formula_override" => Dedicated,
        _ => return None,
    })
}

pub fn is_known(key: &str) -> bool {
    field(key).is_some()
}

pub fn is_editor_control(key: &str) -> bool {
    field(key).is_some_and(|field| field != CombatField::Dedicated)
}

pub(crate) fn read_movement(value: &Value) -> Result<MovementState, serde_json::Error> {
    serde_json::from_value(value.clone())
}

pub(crate) fn read_target_conditions(
    value: &Value,
) -> Result<Vec<TargetCondition>, serde_json::Error> {
    serde_json::from_value(value.clone())
}

/// Validate editor wire shape only. Core still interprets ranges and
/// cross-field semantics during calculation; historic unedited values
/// are not rewritten. The four-entry bound is the existing IPC policy.
pub fn valid_editor_shape(key: &str, value: &Value) -> bool {
    match field(key) {
        Some(CombatField::Scalar) => {
            matches!(value, Value::Number(_) | Value::String(_) | Value::Null)
        }
        Some(CombatField::Flag) => value.is_boolean(),
        Some(CombatField::Object) => value.is_object(),
        Some(CombatField::TargetConditions) => {
            read_target_conditions(value).is_ok_and(|conditions| conditions.len() <= 4)
        }
        Some(CombatField::Movement) => read_movement(value).is_ok(),
        Some(CombatField::Dedicated) | None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn editor_shape_and_known_fields_share_one_contract() {
        for key in [
            "include_job_bonus",
            "hp_percent",
            "sp_percent",
            "editor_force_search",
            "rrf_import_evidence",
            "skill_id",
            "skill_level",
            "formula_override",
        ] {
            assert!(is_known(key));
            assert!(!is_editor_control(key));
            assert!(!valid_editor_shape(key, &Value::Null));
        }
        for (key, accepted, rejected) in [
            ("size", json!(0), json!({})),
            ("enemy_luck", json!("123"), json!([])),
            ("use_logout_hpsp", json!(true), json!(1)),
            ("monster", json!({}), json!([])),
            ("movement", json!({}), json!("none")),
            ("target_conditions", json!([]), json!([null])),
        ] {
            assert!(is_known(key) && is_editor_control(key), "{key}");
            assert!(valid_editor_shape(key, &accepted), "{key}");
            assert!(!valid_editor_shape(key, &rejected), "{key}");
        }
        assert!(!is_known("future_field"));
        assert!(!is_editor_control("future_field"));
        assert!(!valid_editor_shape("future_field", &Value::Null));
    }
}
