//! Native presentation adapter for the immutable Core allocation graph.
use crate::persistence::LearnedSkillDraft;
use ro_core::{
    core::io::runtime_catalog::RuntimeCatalog,
    skill_allocation::{LearnedSkill, SkillAllocationReport, SkillEditStatus},
    skills::SkillIndex,
};
use serde::Serialize;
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
