//! Native ROC output from the same resolved live draft and authoritative Core
//! result. No renderer-supplied paths, values or formulas in the export format.
use crate::persistence::{write_selected, Draft, Persistence};
use ro_core::{
    core::{
        calculation::diagnostics::{Impact, Issue, Severity},
        io::roc,
    },
    skill_rules::SkillRuleCatalog,
};
use serde::Serialize;
use std::path::Path;

const LIMIT: usize = 1024 * 1024;

/// Native IPC error envelope. Core diagnostics retain their codes and locations.
#[derive(Debug, Serialize)]
pub struct RocFailure {
    pub message: String,
    pub issues: Vec<Issue>,
}
impl RocFailure {
    fn new(message: impl Into<String>, issues: Vec<Issue>) -> Self {
        Self {
            message: message.into(),
            issues,
        }
    }
    pub fn native(message: impl Into<String>) -> Self {
        let message = message.into();
        Self::new(
            message.clone(),
            vec![Issue::rejected("roc_io_failed", "roc").message(message)],
        )
    }
    fn projection(
        error: roc::RocProjectionError,
        selected: Option<&str>,
        mut issues: Vec<Issue>,
    ) -> Self {
        let mut issue = error.issue();
        if let Some(selected) = selected {
            issue.location.skill_id = Some(selected.to_owned());
        }
        let message: String = match error {
            roc::RocProjectionError::IncompleteProject => {
                "ROC cannot export an incomplete calculation".into()
            }
            roc::RocProjectionError::MissingSkill(_) => {
                "ROC export requires a selected skill".into()
            }
            roc::RocProjectionError::CustomSkill => {
                "ROC cannot represent a custom skill without an external skill code".into()
            }
            roc::RocProjectionError::Numeric(field) => {
                format!("ROC cannot represent numeric field {field}")
            }
        };
        issue.message = Some(message.clone());
        issues.push(issue);
        Self::new(message, issues)
    }
}
impl std::fmt::Display for RocFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for RocFailure {}
impl From<String> for RocFailure {
    fn from(message: String) -> Self {
        Self::native(message)
    }
}
impl From<&str> for RocFailure {
    fn from(message: &str) -> Self {
        Self::native(message)
    }
}

pub struct PreparedRoc {
    encoded: String,
    pub has_unexportable_formula: bool,
    pub issues: Vec<Issue>,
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
) -> Result<PreparedRoc, RocFailure> {
    let runtime = persistence
        .runtime()
        .ok_or("Select runtime catalog first")?;
    prepare_resolved(runtime, persistence.resolve_draft(id, draft), draft, rules)
}
pub fn prepare_resolved(
    runtime: &ro_core::core::io::runtime_catalog::RuntimeCatalog,
    native: Result<ro_core::io::project_json::NativeProject, String>,
    draft: &Draft,
    rules: &SkillRuleCatalog,
) -> Result<PreparedRoc, RocFailure> {
    let selected = draft.attack_skill.as_deref().ok_or_else(|| {
        RocFailure::projection(roc::RocProjectionError::MissingSkill(0), None, Vec::new())
    })?;
    if selected.starts_with("custom:") {
        return Err(RocFailure::projection(
            roc::RocProjectionError::CustomSkill,
            Some(selected),
            Vec::new(),
        ));
    }
    use ro_core::core::io::adapters::project_calculation::ProjectCalculationError;
    let native = native
        .map_err(ProjectCalculationError::Invalid)
        .map_err(|e| RocFailure::new(e.to_string(), e.issues()))?;
    let project = runtime
        .calculate_project(&native, None, rules, false)
        .map_err(|e| RocFailure::new(e.to_string(), e.issues()))?;
    let mut issues = project.issues();
    let projection = runtime
        .roc_projection(&project, 0)
        .map_err(|e| RocFailure::projection(e, Some(selected), issues.clone()))?;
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
            (Some(_), None) => true,
            _ => false,
        };
    let template = serde_json::from_str(include_str!("../../../../data/default.txt"))
        .map_err(|e| format!("ROC template: {e}"))?;
    let codes = runtime
        .roc_codes
        .as_ref()
        .map_err(|e| format!("ROC code data unavailable: {e}"))?;
    let exported = roc::export_native(&template, &projection, codes, runtime, &native, &project, 0)
        .map_err(|message| {
            // The external encoder reports data/format failures as strings; never
            // infer a missing external code by searching those human messages.
            RocFailure::new(
                message.clone(),
                vec![Issue::rejected("roc_encoding_failed", "roc").message(message)],
            )
        })?;
    issues.extend(exported.issues);
    let encoded = exported.encoded;
    if has_unexportable_formula {
        let mut issue = Issue::new(
            "roc_custom_formula_unavailable",
            Severity::Warning,
            Impact::Unavailable,
            "selected_skills",
        );
        issue.location.skill_id = Some(selected.to_owned());
        issues.push(
            issue.message(
                "ROC contains no custom formula; external calculator uses its own formula.",
            ),
        );
    }
    Ok(PreparedRoc {
        encoded,
        has_unexportable_formula,
        issues,
    })
}
