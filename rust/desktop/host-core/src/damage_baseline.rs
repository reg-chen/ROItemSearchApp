//! App-owned immutable comparison benchmark. The file never crosses the IPC boundary.
use crate::{
    analysis::Source,
    calculation_projection::CalculationView,
    files::read_regular_bounded,
    persistence::{write_selected, Persistence},
};
use ro_core::{
    core::io::{
        adapters::project_comparison::ComparisonCandidate, project_json::NativeProject,
        runtime_catalog::RuntimeCatalog,
    },
    skill_rules::SkillRuleCatalog,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{fs, path::Path};

const LIMIT: usize = 8 * 1024 * 1024;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Baseline {
    version: u8,
    project: NativeProject,
    report: Value,
    complete: bool,
}
impl Baseline {
    fn view(&self) -> Value {
        json!({"version":1,"calculation":self.report,"complete":self.complete,"syncAvailable":true})
    }
}
fn load(path: &Path) -> Result<Option<Baseline>, String> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
        Ok(_) => {}
    }
    let source = read_regular_bounded(path, LIMIT as u64)?;
    let baseline: Baseline = serde_json::from_slice(&source).map_err(|e| e.to_string())?;
    if baseline.version != 1
        || baseline.report["damage"]["segments"]
            .as_array()
            .is_none_or(Vec::is_empty)
    {
        return Err("invalid damage comparison baseline".into());
    }
    baseline.project.validate()?;
    Ok(Some(baseline))
}
pub fn restore(path: &Path) -> Result<Option<Value>, String> {
    Ok(load(path)?.map(|b| b.view()))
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
    let result = runtime
        .compare_projects(
            &[ComparisonCandidate {
                entry_id: 1,
                project: &project,
                target: None,
            }],
            1,
            rules,
            None,
            false,
        )
        .map_err(|e| e.to_string())?;
    let evaluated = result.columns[0]
        .result
        .as_ref()
        .map_err(|e| e.to_string())?;
    let report = report(evaluated, runtime, rules)?;
    let baseline = Baseline {
        version: 1,
        project,
        report,
        complete: evaluated.complete(),
    };
    let bytes = serde_json::to_vec(&baseline).map_err(|e| e.to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    write_selected(path, &["json"], &bytes, LIMIT)?;
    Ok(baseline.view())
}
fn report(
    result: &ro_core::core::io::adapters::project_calculation::ProjectCalculation,
    runtime: &ro_core::core::io::runtime_catalog::RuntimeCatalog,
    rules: &SkillRuleCatalog,
) -> Result<Value, String> {
    let mut v = serde_json::to_value(CalculationView::from_project(result, None, runtime, rules))
        .map_err(|e| e.to_string())?;
    if v["damage"]["segments"].as_array().is_none_or(Vec::is_empty) {
        return Err("No evaluated damage report".into());
    }
    // The stored worksheet needs the actual presentation stages, not trace history.
    if let Some(d) = v["damage"].as_object_mut() {
        d.remove("traceSegments");
    }
    Ok(json!({"damage":v["damage"],"targetSource":v["targetSource"]}))
}
/// Same current character, learned skills, manually selected buffs and combat
/// controls; old physical gear, independent sockets, old rune/pet, equipment
/// notes and gear-specific trigger selections. The immutable file is untouched.
fn synchronized(saved: &NativeProject, current: &NativeProject) -> Result<NativeProject, String> {
    if saved.job_id != current.job_id || saved.region != current.region {
        return Err("同步比對需使用相同職業及伺服器".into());
    }
    let mut previous = current.clone();
    previous.equipment = saved.equipment.clone();
    let d = &mut previous.details;
    let old = &saved.details;
    d.slot_enchants = old.slot_enchants.clone();
    d.empty_slot_metadata = old.empty_slot_metadata.clone();
    d.enhancement_preferences = old.enhancement_preferences.clone();
    d.shared_occupancy = old.shared_occupancy.clone();
    d.dormant_attachments = old.dormant_attachments.clone();
    d.unverified_equipment = old.unverified_equipment.clone();
    d.migration_corrections = old.migration_corrections.clone();
    d.confirmed_legacy_attachments = old.confirmed_legacy_attachments.clone();
    d.rune = old.rune.clone();
    d.pet = old.pet.clone();
    d.slot_notes = old.slot_notes.clone();
    d.attack_selections = old.attack_selections.clone();
    previous.validate()?;
    Ok(previous)
}
pub fn compare_frozen(
    host: &Persistence,
    rules: &SkillRuleCatalog,
    path: &Path,
    source: Source,
) -> Result<Value, String> {
    let runtime = host.runtime().ok_or("Select runtime catalog first")?;
    let project = host.resolve_draft(source.native_id.as_deref(), &source.draft)?;
    compare_frozen_resolved(runtime, rules, path, project)
}
pub fn compare_frozen_resolved(
    runtime: &RuntimeCatalog,
    rules: &SkillRuleCatalog,
    path: &Path,
    project: NativeProject,
) -> Result<Value, String> {
    let saved = load(path)?.ok_or("請先儲存比對基準")?;
    let result = runtime
        .calculate_project(&project, None, rules, false)
        .map_err(|e| e.to_string())?;
    let current = report(&result, runtime, rules)?;
    let worksheet = crate::damage_worksheet::compare(&saved.report, &current);
    Ok(
        json!({"baseline":saved.report,"current":current,"worksheet":worksheet,"complete":saved.complete&&result.complete()}),
    )
}

pub fn compare_synced(
    host: &Persistence,
    rules: &SkillRuleCatalog,
    path: &Path,
    source: Source,
) -> Result<Value, String> {
    let runtime = host.runtime().ok_or("Select runtime catalog first")?;
    let current = host.resolve_draft(source.native_id.as_deref(), &source.draft)?;
    compare_synced_resolved(runtime, rules, path, current)
}
pub fn compare_synced_resolved(
    runtime: &RuntimeCatalog,
    rules: &SkillRuleCatalog,
    path: &Path,
    current: NativeProject,
) -> Result<Value, String> {
    let saved = load(path)?.ok_or("請先儲存比對基準")?;
    let previous = synchronized(&saved.project, &current)?;
    let result = runtime
        .compare_projects(
            &[
                ComparisonCandidate {
                    entry_id: 1,
                    project: &previous,
                    target: None,
                },
                ComparisonCandidate {
                    entry_id: 2,
                    project: &current,
                    target: None,
                },
            ],
            1,
            rules,
            None,
            false,
        )
        .map_err(|e| e.to_string())?;
    let a = result.columns[0]
        .result
        .as_ref()
        .map_err(|e| e.to_string())?;
    let b = result.columns[1]
        .result
        .as_ref()
        .map_err(|e| e.to_string())?;
    let baseline = report(a, runtime, rules)?;
    let current = report(b, runtime, rules)?;
    let worksheet = crate::damage_worksheet::compare(&baseline, &current);
    Ok(
        json!({"baseline":baseline,"current":current,"worksheet":worksheet,
        "typedComparison":result.columns[1].delta,
        "complete":a.complete()&&b.complete()}),
    )
}
