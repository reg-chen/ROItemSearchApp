//! Read-only character stat projection, using the existing typed Core stages.
//! Never changes a project, bypasses placement, or invents a damage result.
use crate::persistence::Draft;
use ro_core::core::calculation::diagnostics::{Impact, Issue, Severity};
use ro_core::core::io::adapters::project_calculation::ProjectCalculationError;
use ro_core::{
    core::io::runtime_catalog::RuntimeCatalog,
    stats::{Stat, StatBreakdown, StatVector},
};
use serde::Serialize;
use std::collections::BTreeMap;
const LABELS: [&str; 12] = [
    "STR", "AGI", "VIT", "INT", "DEX", "LUK", "POW", "STA", "WIS", "SPL", "CON", "CRT",
];
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatRow {
    pub stat: &'static str,
    pub base: String,
    pub next_cost: Option<String>,
    pub job: Option<String>,
    pub equipment: Option<String>,
    pub other: Option<String>,
    pub total: Option<String>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillProjection {
    pub id: String,
    pub name: Option<String>,
    pub learned: Option<u16>,
    pub maximum: Option<u16>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AllocationPointView {
    pub stat_total: String,
    pub stat_used: String,
    pub stat_remaining: String,
    pub trait_total: String,
    pub trait_used: String,
    pub trait_remaining: String,
}
impl From<ro_core::stat_points::AllocationPoints> for AllocationPointView {
    fn from(p: ro_core::stat_points::AllocationPoints) -> Self {
        Self {
            stat_total: p.stat_total.to_string(),
            stat_used: p.stat_used.to_string(),
            stat_remaining: p.stat_remaining.to_string(),
            trait_total: p.trait_total.to_string(),
            trait_used: p.trait_used.to_string(),
            trait_remaining: p.trait_remaining.to_string(),
        }
    }
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterProjection {
    pub rows: Vec<StatRow>,
    pub allocation_points: Option<AllocationPointView>,
    pub skill_points: Option<crate::skill_allocation_view::SkillPointSummary>,
    pub stage: &'static str,
    pub complete: bool,
    pub warnings: Vec<String>,
    /// Authoritative Core diagnostic codes, impacts, typed locations and facts.
    pub issues: Vec<Issue>,
    pub skills: Vec<SkillProjection>,
    pub damage_skills: Vec<crate::damage_choices::DamageSkillChoice>,
    pub effects: Option<crate::effect_projection::EffectViews>,
    pub buff_order: crate::buff_order::BuffOrder,
    pub scope: &'static str,
    pub cast_info: crate::cast_projection::CastProjection,
    pub calculation: crate::calculation_projection::CalculationView,
}
fn rows(
    base: StatVector,
    job: Option<StatVector>,
    equipment: Option<StatVector>,
    final_stats: Option<StatBreakdown>,
) -> Vec<StatRow> {
    Stat::ALL
        .into_iter()
        .enumerate()
        .map(|(i, s)| StatRow {
            stat: LABELS[i],
            base: base.get(s).to_string(),
            next_cost: if i < 6 {
                i64::try_from(base.get(s))
                    .ok()
                    .filter(|value| *value < 999)
                    .and_then(ro_core::stat_points::next_stat_cost)
                    .map(|cost| cost.to_string())
            } else {
                None
            },
            job: job.map(|j| j.get(s).to_string()),
            equipment: equipment.map(|e| e.get(s).to_string()),
            other: final_stats
                .and_then(|f| equipment.and_then(|e| f.equip.get(s).checked_sub(e.get(s))))
                .map(|n| n.to_string()),
            total: final_stats.map(|f| f.total.get(s).to_string()),
        })
        .collect()
}
fn skill_rows(runtime: &RuntimeCatalog, draft: &Draft) -> Vec<SkillProjection> {
    let mut rows = BTreeMap::new();
    if let Ok(tree) = runtime.trees.for_job(draft.job_id, &runtime.skills) {
        for n in tree.nodes {
            if let Some(id) = n.id {
                rows.insert(
                    id.clone(),
                    SkillProjection {
                        id: id.clone(),
                        name: n.name.or_else(|| {
                            id.parse::<u32>()
                                .ok()
                                .and_then(|i| runtime.skills.name_by_id(i).map(str::to_owned))
                        }),
                        learned: None,
                        maximum: Some(n.maximum),
                    },
                );
            }
        }
    }
    for s in &draft.skills {
        let entry = rows.entry(s.id.clone()).or_insert_with(|| SkillProjection {
            id: s.id.clone(),
            name: s
                .id
                .parse::<u32>()
                .ok()
                .and_then(|id| runtime.skills.name_by_id(id).map(str::to_owned)),
            learned: None,
            maximum: None,
        });
        entry.learned = Some(s.level);
    }
    rows.into_values().collect()
}
fn issue_summary(issue: &Issue) -> String {
    let location = &issue.location;
    let mut text = issue.code.to_owned();
    for (label, value) in [
        ("field", location.field.clone()),
        ("slot", location.slot.map(|v| v.to_string())),
        ("socket", location.socket.map(|v| v.to_string())),
        ("item", location.item_id.clone()),
        ("skill", location.skill_id.clone()),
        ("job", location.job_id.map(|v| v.to_string())),
        ("entry", location.entry_id.map(|v| v.to_string())),
    ] {
        if let Some(value) = value {
            text.push_str(&format!(" [{label}: {value}]"));
        }
    }
    if let Some(message) = &issue.message {
        text.push_str(": ");
        text.push_str(message);
    }
    text
}

/// Canonical production workspace projection, from the same normalized native
/// snapshot as save/ROC/compare/rotation. No fallback to partial equipment
/// arithmetic when the authoritative calculation rejects a build.
pub fn project_live(
    persistence: &crate::persistence::Persistence,
    id: Option<&str>,
    draft: &Draft,
    rules: &ro_core::skill_rules::SkillRuleCatalog,
) -> Result<CharacterProjection, String> {
    let runtime = persistence
        .runtime()
        .ok_or("Select runtime catalog first")?;
    project_resolved(runtime, persistence.resolve_draft(id, draft), draft, rules)
}

/// Calculation on an owned/validated draft after native locks are released.
pub fn project_resolved(
    runtime: &RuntimeCatalog,
    native: Result<ro_core::io::project_json::NativeProject, String>,
    draft: &Draft,
    rules: &ro_core::skill_rules::SkillRuleCatalog,
) -> Result<CharacterProjection, String> {
    draft.validate_calculation_bounds()?;
    let base = StatVector(LABELS.map(|s| i128::from(*draft.stats.get(s).unwrap_or(&0))));
    let allocation_points = u16::try_from(draft.base_level)
        .ok()
        .filter(|level| *level > 0 && draft.job_id != 0)
        .and_then(|level| {
            ro_core::stat_points::allocation_points(
                level,
                draft.job_id,
                LABELS.map(|name| *draft.stats.get(name).unwrap_or(&0)),
            )
            .ok()
            .map(AllocationPointView::from)
        });
    let learned = draft
        .skills
        .iter()
        .filter(|s| s.level > 0)
        .filter_map(|s| s.id.parse::<u32>().ok())
        .collect::<Vec<_>>();
    let skill_points =
        crate::skill_allocation_view::apply(runtime, draft.job_id, draft.skills.clone(), None)
            .ok()
            .map(|allocation| crate::skill_allocation_view::point_summary(&allocation.report));
    let mut initial_issues = Vec::new();
    // A missing/invalid selected skill must not suppress a valid independent
    // character/defense result. Only run the status-only facade on rejection.
    let evaluation =
        native.map(
            |native| match runtime.calculate_project(&native, None, rules, false) {
                Ok(result) => {
                    let error = result.calculation.skills.is_empty().then(|| {
                        // A valid status-only result is not a rejected calculation.
                        initial_issues.push(Issue::new(
                            "no_skill_selected",
                            Severity::Info,
                            Impact::Unavailable,
                            "selected_skills",
                        ));
                        "no_skill_selected".into()
                    });
                    (Ok(result), error)
                }
                Err(
                    e @ ProjectCalculationError::Combat(ro_core::combat::CombatError::Skill {
                        ..
                    }),
                ) => {
                    initial_issues.extend(e.issues());
                    (
                        runtime.calculate_project_with_skills(&native, None, rules, &[], false),
                        Some(e.to_string()),
                    )
                }
                Err(e) => (Err(e), None),
            },
        );
    // Resolve the outcome once. The auxiliary evidence is present only after
    // the Core succeeds (including the status-only fallback); rejected drafts
    // retain the unresolved equipment view.
    let auxiliary = evaluation
        .as_ref()
        .ok()
        .and_then(|(result, _)| result.as_ref().ok())
        .map(|result| &result.calculation.character.effects.auxiliary);
    let mut view = CharacterProjection {
        rows: rows(base, None, None, None),
        allocation_points,
        skill_points,
        stage: "unavailable",
        complete: false,
        warnings: Vec::new(),
        issues: initial_issues,
        skills: skill_rows(runtime, draft),
        damage_skills: crate::damage_choices::choices_with_rules(runtime, draft, rules),
        effects: None,
        buff_order: crate::buff_order::project(
            runtime,
            draft.job_id,
            learned.iter().copied(),
            &draft.dynamic_skills,
            auxiliary,
        ),
        scope: "active_draft",
        cast_info: crate::cast_projection::CastProjection::unavailable(),
        calculation: Default::default(),
    };
    let (result, damage_error) = match evaluation {
        Ok(v) => v,
        Err(e) => {
            view.calculation.damage_error = Some(e.clone());
            view.calculation.defense_error = Some(e.clone());
            view.issues
                .extend(ProjectCalculationError::Invalid(e.clone()).issues());
            view.warnings.push(e);
            return Ok(view);
        }
    };
    let result = match result {
        Ok(result) => result,
        Err(e) => {
            let message = e.to_string();
            view.calculation.defense_error = Some(message.clone());
            view.calculation.damage_error = damage_error.or_else(|| Some(message.clone()));
            view.issues.extend(e.issues());
            view.warnings.push(message);
            return Ok(view);
        }
    };
    for row in view
        .buff_order
        .priority
        .iter_mut()
        .chain(&mut view.buff_order.regular)
    {
        if let Some(policy) = row.level_policy {
            let enabled_skills = &result.calculation.character.enabled_skills;
            row.automatic_level = Some(policy.resolve_level(None, enabled_skills));
            row.resolved_level = Some(policy.resolve_level(
                draft.selected_buff_levels.get(&row.id).copied(),
                enabled_skills,
            ));
        }
    }
    let effects = &result.calculation.character.effects;
    crate::buff_order::annotate_actual(
        runtime,
        &mut view.buff_order,
        effects,
        &draft.selected_buffs,
    );

    let stats = effects.character.final_stats;
    view.rows = rows(
        stats.base,
        Some(stats.job),
        Some(effects.after_equipment.equip),
        Some(stats),
    );
    view.issues.extend(result.issues());
    // Optional target fields are intentionally silent when not supplied.
    // Genuine coverage limits remain visible in the diagnostics log without
    // changing the independent skill damage completeness contract.
    view.issues.extend(
        result
            .calculation
            .capability_issues()
            .into_iter()
            .filter(|i| {
                !matches!(
                    i.code,
                    "missing_enemy_flee" | "missing_enemy_critical_requirement"
                )
            }),
    );
    view.complete = result.complete() && !view.issues.iter().any(Issue::blocks_completion);
    view.stage = "evaluated";
    view.warnings.extend(
        view.issues
            .iter()
            .filter(|issue| issue.code != "no_skill_selected")
            .map(issue_summary),
    );
    match crate::effect_projection::full(runtime, &result.calculation.character) {
        Ok(v) => view.effects = Some(v),
        Err(e) => {
            view.complete = false;
            view.issues.push(
                Issue::new(
                    "effect_presentation_unavailable",
                    Severity::Warning,
                    Impact::Incomplete,
                    "effects",
                )
                .message(e.clone()),
            );
            view.warnings.push(e);
        }
    }
    view.cast_info =
        crate::cast_projection::from_calculation(&result, draft.attack_skill.as_deref(), runtime);
    view.calculation = crate::calculation_projection::CalculationView::from_project(
        &result,
        damage_error,
        runtime,
        rules,
    );
    Ok(view)
}
