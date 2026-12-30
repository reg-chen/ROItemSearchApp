//! Native presentation adapter for the immutable Core allocation graph.
use crate::persistence::LearnedSkillDraft;
use ro_core::core::io::skill_allocation_json::{SkillAllocationFile, MAX_BYTES};
use ro_core::{
    core::io::runtime_catalog::RuntimeCatalog,
    skill_allocation::{LearnedSkill, SkillAllocationReport, SkillEditStatus},
    skills::SkillIndex,
};
use serde::Serialize;
const PNG_LIMIT: usize = 16 * 1024 * 1024 + MAX_BYTES + 128;
use std::collections::BTreeMap;

#[derive(Serialize)]
pub struct AllocationView {
    pub levels: Vec<LearnedSkillDraft>,
    pub report: SkillAllocationReport,
    pub status: Option<SkillEditStatus>,
    /// External/unknown imported entries cannot be allocated in this tree.
    /// Preserve them exactly and distinguish them from allocated points.
    pub outside: Vec<LearnedSkillDraft>,
}
/// Resolve names for every actual learned ID in the window scope, including
/// inherited hidden and independently learned skills, not just outside data.
/// Unknown and ambiguous names remain unresolved; never invent a label or
/// authorize an icon outside the originating scope.
pub fn scope_skill_names(
    index: &SkillIndex,
    levels: &[LearnedSkillDraft],
) -> BTreeMap<String, String> {
    levels
        .iter()
        .filter_map(|row| {
            let id = row.id.parse::<u32>().ok()?;
            if id == 0 || id.to_string() != row.id {
                return None;
            }
            let name = index.name_by_id(id)?;
            Some((row.id.clone(), name.to_owned()))
        })
        .collect()
}
pub fn apply(
    runtime: &RuntimeCatalog,
    job_id: u32,
    input: Vec<LearnedSkillDraft>,
    edit: Option<(u32, u16)>,
) -> Result<AllocationView, String> {
    apply_policy(runtime, job_id, input, edit, false)
}
pub fn apply_draft(
    runtime: &RuntimeCatalog,
    job_id: u32,
    input: Vec<LearnedSkillDraft>,
    edit: Option<(u32, u16)>,
) -> Result<AllocationView, String> {
    apply_policy(runtime, job_id, input, edit, true)
}
fn apply_policy(
    runtime: &RuntimeCatalog,
    job_id: u32,
    input: Vec<LearnedSkillDraft>,
    edit: Option<(u32, u16)>,
    planning: bool,
) -> Result<AllocationView, String> {
    if input.len() > 512 {
        return Err("too many learned skill entries".into());
    }
    let tree = runtime.skill_allocation(job_id)?;
    let mut known = Vec::new();
    let mut outside = Vec::new();
    for row in input {
        match row.id.parse::<u32>() {
            Ok(id) if id.to_string() == row.id && tree.contains_skill(id) => {
                known.push(LearnedSkill {
                    id,
                    level: row.level,
                })
            }
            _ => outside.push(row),
        }
    }
    let (levels, report, status) = if let Some((id, desired)) = edit {
        let result = if planning {
            tree.edit_draft(&known, id, desired)
        } else {
            tree.edit(&known, id, desired)
        }
        .map_err(|e| format!("{e:?}"))?;
        (result.levels, result.report, Some(result.status))
    } else {
        let report = tree.inspect(&known);
        (known, report, None)
    };
    let mut levels = levels
        .into_iter()
        .map(|s| LearnedSkillDraft {
            id: s.id.to_string(),
            level: s.level,
        })
        .collect::<Vec<_>>();
    levels.extend(outside.clone());
    Ok(AllocationView {
        levels,
        report,
        status,
        outside,
    })
}

/// Summary of the actual Core occupation budgets, respecting transferred
/// points and excluding quest/outside-tree observations just like the editor.
#[derive(Debug, Serialize)]
pub struct SkillPointSummary {
    pub total: u32,
    pub remaining: i64,
}
pub fn point_summary(report: &SkillAllocationReport) -> SkillPointSummary {
    let total = report.points.iter().map(|p| p.maximum).sum::<u32>();
    let used = report.points.iter().map(|p| i64::from(p.used)).sum::<i64>();
    SkillPointSummary {
        total,
        remaining: i64::from(total) - used,
    }
}

/// Keep imported historical observations separate: the standalone file
/// represents the actual allocation graph, not equipment or external grants.
pub fn prepare_allocation(
    runtime: &RuntimeCatalog,
    job_id: u32,
    levels: Vec<LearnedSkillDraft>,
) -> Result<(SkillAllocationFile, usize), String> {
    let tree = runtime.skill_allocation(job_id)?;
    let current = apply(runtime, job_id, levels, None)?;
    let outside = current.outside.len();
    let skills = current
        .levels
        .iter()
        .filter_map(|row| {
            let id = row.id.parse::<u32>().ok()?;
            (id.to_string() == row.id && tree.contains_skill(id)).then_some(LearnedSkill {
                id,
                level: row.level,
            })
        })
        .collect();
    let file = SkillAllocationFile::new(job_id, skills);
    file.inspect(tree)?;
    Ok((file, outside))
}

pub fn export_allocation(
    runtime: &RuntimeCatalog,
    job_id: u32,
    levels: Vec<LearnedSkillDraft>,
    path: &std::path::Path,
) -> Result<usize, String> {
    let (file, outside) = prepare_allocation(runtime, job_id, levels)?;
    crate::persistence::write_selected(path, &["json"], &file.encode()?, MAX_BYTES)?;
    Ok(outside)
}

pub fn export_allocation_png(
    file: &SkillAllocationFile,
    path: &std::path::Path,
    encoded_image: &str,
    expected_absent: bool,
) -> Result<(), String> {
    let image = crate::persistence::png_report::decode_rendered_png(encoded_image)?;
    crate::persistence::png_report::validate_skill_raster(&image)?;
    let output = ro_core::core::io::png::embed_skill_allocation_png(&image, file)?;
    crate::persistence::write_selected_guarded(
        path,
        &["png"],
        &output,
        PNG_LIMIT,
        None,
        expected_absent,
    )
}

#[derive(Serialize)]
pub struct AllocationImport {
    pub result: AllocationView,
    pub can_apply: bool,
}

pub fn import_allocation(
    runtime: &RuntimeCatalog,
    job_id: u32,
    current: Vec<LearnedSkillDraft>,
    path: &std::path::Path,
) -> Result<AllocationImport, String> {
    let png = path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("png"));
    let file = if png {
        let bytes = crate::persistence::read_selected(path, &["png"], PNG_LIMIT)?;
        ro_core::core::io::png::read_skill_allocation_png(&bytes)?
    } else {
        let bytes = crate::persistence::read_selected(path, &["json"], MAX_BYTES)?;
        SkillAllocationFile::decode(&bytes)?
    };
    let tree = runtime.skill_allocation(job_id)?;
    let report = file.inspect(tree)?;
    let can_apply = SkillAllocationFile::can_apply(&report);
    let outside = apply(runtime, job_id, current, None)?.outside;
    let mut levels = file
        .skills
        .into_iter()
        .map(|row| LearnedSkillDraft {
            id: row.id.to_string(),
            level: row.level,
        })
        .collect::<Vec<_>>();
    levels.extend(outside.clone());
    Ok(AllocationImport {
        result: AllocationView {
            levels,
            report,
            status: None,
            outside,
        },
        can_apply,
    })
}
