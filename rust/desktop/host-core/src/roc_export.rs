//! Native ROC output from the same resolved live draft and authoritative Core
//! result. No renderer-supplied paths, values or formulas in the export format.
use crate::persistence::{write_selected, Draft, Persistence};
use ro_core::{core::io::roc, skill_rules::SkillRuleCatalog};
use std::path::Path;

const LIMIT: usize = 1024 * 1024;

pub struct PreparedRoc {
    encoded: String,
    pub has_unexportable_formula: bool,
}

impl PreparedRoc {
    pub fn write(&self, output: &Path) -> Result<(), String> {
        // A .roc destination cannot be the source JSON or PNG; the shared
        // selected-path writer rejects nonregular files and uses atomic writes.
        write_selected(output, &["roc"], self.encoded.as_bytes(), LIMIT)
    }
}

pub fn prepare(
    persistence: &Persistence,
    id: Option<&str>,
    draft: &Draft,
    rules: &SkillRuleCatalog,
) -> Result<PreparedRoc, String> {
    let selected = draft
        .attack_skill
        .as_deref()
        .ok_or("ROC export requires a selected skill")?;
    if selected.starts_with("custom:") {
        return Err("ROC cannot represent a custom skill without an external skill code".into());
    }
    let runtime = persistence
        .runtime()
        .ok_or("Select runtime catalog first")?;
    // The Core resolves the target from the selected project and validates
    // the complete normalized draft (including its preserved session details).
    let project = persistence
        .calculate_draft(id, draft, None, rules, false)
        .map_err(|e| e.to_string())?;
    let projection = runtime.roc_projection(&project, 0).map_err(|e| match e {
        roc::RocProjectionError::IncompleteProject => {
            "ROC cannot export an incomplete calculation".into()
        }
        roc::RocProjectionError::MissingSkill(_) => "ROC export requires a selected skill".into(),
        roc::RocProjectionError::CustomSkill => {
            "ROC cannot represent a custom skill without an external skill code".into()
        }
        other => other.to_string(),
    })?;
    let skill = &project.calculation.skills[0].id;
    let has_unexportable_formula = draft
        .formula_override
        .as_deref()
        .is_some_and(|value| !value.trim().is_empty())
        || match (rules.get(skill), runtime.skill_rules.get(skill)) {
            (Some(effective), Some(official)) => {
                serde_json::to_value(effective.spec()).map_err(|e| e.to_string())?
                    != serde_json::to_value(official.spec()).map_err(|e| e.to_string())?
            }
            _ => false,
        };
    let template = serde_json::from_str(include_str!("../../../../data/default.txt"))
        .map_err(|e| format!("ROC template: {e}"))?;
    let codes = runtime
        .roc_codes
        .as_ref()
        .map_err(|e| format!("ROC code data unavailable: {e}"))?;
    let encoded = roc::export(&template, &projection, codes)?;
    Ok(PreparedRoc {
        encoded,
        has_unexportable_formula,
    })
}
