//! Read-only character stat projection, using the existing typed Core stages.
//! Never changes a project, bypasses placement, or invents a damage result.
use crate::persistence::{equipment_core, Draft};
use ro_core::core::calculation::diagnostics::{Impact, Issue, Severity};
use ro_core::core::io::adapters::project_calculation::ProjectCalculationError;
use ro_core::{
    buffs::BuffId,
    core::io::runtime_catalog::RuntimeCatalog,
    eval::{Context, ContextInputs, Value},
    legality::{Attachment, Player},
    loadout::{AuxiliaryInputs, CharacterEvaluation, SlotNote},
    rune_rules::RuneSelection,
    stats::{CharacterStatInputs, Stat, StatBreakdown, StatVector},
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap},
    num::NonZeroU64,
};
const LABELS: [&str; 12] = [
    "STR", "AGI", "VIT", "INT", "DEX", "LUK", "POW", "STA", "WIS", "SPL", "CON", "CRT",
];
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatRow {
    pub stat: &'static str,
    pub base: String,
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
            job: job.map(|j| j.get(s).to_string()),
            equipment: equipment.map(|e| e.get(s).to_string()),
            other: final_stats
                .and_then(|f| equipment.and_then(|e| f.equip.get(s).checked_sub(e.get(s))))
                .map(|n| n.to_string()),
            total: final_stats.map(|f| f.total.get(s).to_string()),
        })
        .collect()
}
fn partial_rows(
    base: StatVector,
    job: Option<StatVector>,
    equipment: Option<StatVector>,
    final_stats: Option<StatBreakdown>,
) -> Vec<StatRow> {
    let mut result = rows(base, job, equipment, final_stats);
    for row in &mut result {
        row.other = None;
    }
    result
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
pub fn project(runtime: &RuntimeCatalog, draft: &Draft) -> Result<CharacterProjection, String> {
    if draft.equipment.len() > 32
        || draft.skills.len() > 512
        || draft.selected_buffs.len() > 256
        || draft.attack_selections.len() > 256
        || draft.dynamic_skills.len() > 512
        || draft.slot_enchants.len() > 32
        || draft.stats.len() > 32
    {
        return Err("character projection input exceeds bounds".into());
    }
    let base = StatVector(LABELS.map(|s| i128::from(*draft.stats.get(s).unwrap_or(&0))));
    // Raw allocated stats only: never job, equipment or effect totals.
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
    let skills = skill_rows(runtime, draft);
    let damage_skills = crate::damage_choices::choices(runtime, draft);
    let learned_buff_skills = draft
        .skills
        .iter()
        .filter(|s| s.level > 0)
        .filter_map(|s| s.id.parse::<u32>().ok())
        .collect::<Vec<_>>();
    let buff_order = crate::buff_order::project(
        runtime,
        draft.job_id,
        learned_buff_skills.iter().copied(),
        &draft.dynamic_skills,
        None,
    );
    let mut warnings = Vec::new();
    let mut complete = true;
    let mut warn = |message: String| {
        complete = false;
        if warnings.len() < 64 {
            warnings.push(message.chars().take(256).collect());
        }
    };
    if LABELS.iter().any(|s| !draft.stats.contains_key(*s)) {
        warn("Some base stats were absent; frozen input default 0 used.".into());
    }
    let initial_input = CharacterStatInputs {
        job_id: draft.job_id,
        base,
        include_job_bonus: draft.include_job_bonus,
    };
    let baseline = runtime
        .programs
        .initial_character_stats(&[], initial_input, &runtime.jobs)
        .ok();
    let player = match u16::try_from(draft.base_level).ok().filter(|n| *n > 0) {
        Some(base_level) => Player {
            job_id: draft.job_id,
            base_level,
        },
        None => Player {
            job_id: draft.job_id,
            base_level: 0,
        },
    };
    if draft.region != "TWRO"
        || baseline.is_none()
        || player.base_level == 0
        || !(0..=u16::MAX as i64).contains(&draft.job_level)
    {
        warn("Current region/job/level is unsupported or incomplete; equipment evaluation unavailable.".into());
        return Ok(CharacterProjection {
            allocation_points,
            rows: rows(
                base,
                baseline.filter(|_| draft.region == "TWRO").map(|b| b.job),
                None,
                None,
            ),
            stage: "base_job_only",
            complete: false,
            warnings,
            issues: Vec::new(),
            skills,
            damage_skills,
            buff_order,
            effects: None,
            scope: "editor_preview",
            calculation: Default::default(),
            cast_info: crate::cast_projection::CastProjection::unavailable(),
        });
    }
    if draft.pet.is_some() {
        warn("Pet effects not included: separate pet evaluation boundary pending.".into());
    }
    if !draft.slot_enchants.is_empty() {
        warn(
            "Independent slot-only enchants not included by current character effect boundary."
                .into(),
        );
    }
    let rules = &runtime.placements.catalog;
    let mut gear = Vec::new();
    let mut notes = Vec::new();
    for (&slot, piece) in &draft.equipment {
        if matches!(slot, 100..=102) {
            warn(format!(
                "Special slot {slot} excluded from ordinary equipment."
            ));
            continue;
        }
        let mut requested = match piece
            .stored(slot)
            .and_then(|s| s.as_ref().map(equipment_core).transpose())
        {
            Ok(v) => v,
            Err(e) => {
                warn(format!("Slot {slot}: {e}"));
                continue;
            }
        };
        let note_state = if let Some(item) = requested.as_mut() {
            let cards = std::mem::take(&mut item.cards);
            let enchants = std::mem::take(&mut item.enchants);
            let mut effective = match rules.effective_piece(player, item) {
                Ok(v) => v,
                Err(e) => {
                    warn(e.to_string());
                    continue;
                }
            };
            for (kind, source) in [(Attachment::Card, cards), (Attachment::Enchant, enchants)] {
                let dst = if kind == Attachment::Card {
                    &mut effective.cards
                } else {
                    &mut effective.enchants
                };
                *dst = vec![None; 4];
                for (i, id) in source.into_iter().enumerate() {
                    if let Some(id) = id {
                        let eligible = rules
                            .attachment_candidate(player, slot, &effective.item, i as u8, kind, &id)
                            .is_ok()
                            && matches!(id.0,ro_core::Id::Official(n) if runtime.programs.item_metadata(n.get()).is_ok());
                        if eligible {
                            dst[i] = Some(id);
                        } else {
                            warn(format!("Slot {slot} attachment {} excluded: no positive current placement/program evidence.",i+1));
                        }
                    }
                }
            }
            if let Err(e) = rules.validate_piece(&runtime.programs, player, &effective) {
                warn(e.to_string());
                continue;
            }
            let state = (effective.refine, effective.grade);
            gear.push(effective);
            state
        } else {
            (piece.refine, piece.grade)
        };
        if !piece.note.trim().is_empty() {
            if piece.note.len() <= 4096 {
                notes.push(SlotNote {
                    slot,
                    refine: note_state.0,
                    grade: note_state.1,
                    script: piece.note.clone(),
                });
            } else {
                warn(format!("Slot {slot} note exceeds evaluation bound."));
            }
        }
    }
    if let Err(e) = rules.validate_loadout(&runtime.programs, player, &gear) {
        warn(e.to_string());
        return Ok(CharacterProjection {
            allocation_points,
            rows: rows(base, baseline.map(|b| b.job), None, None),
            stage: "base_job_only",
            complete: false,
            warnings,
            issues: Vec::new(),
            skills,
            damage_skills,
            buff_order,
            effects: None,
            scope: "editor_preview",
            calculation: Default::default(),
            cast_info: crate::cast_projection::CastProjection::unavailable(),
        });
    }
    let mut inputs = ContextInputs {
        get_values: HashMap::from([
            (11, Value::Int(i128::from(draft.base_level))),
            (12, Value::Int(i128::from(draft.job_level))),
            (200, Value::Int(i128::from(draft.mhp.unwrap_or(0)))),
            (202, Value::Int(i128::from(draft.msp.unwrap_or(0)))),
        ]),
        ..Default::default()
    };
    let mut learned_order = Vec::new();
    for skill in &draft.skills {
        match skill
            .id
            .parse::<u32>()
            .ok()
            .filter(|id| *id > 0 && runtime.skills.labels().iter().any(|s| s.id.get() == *id))
        {
            Some(id) => {
                if inputs
                    .learned_skills
                    .insert(id, i128::from(skill.level))
                    .is_some()
                {
                    warn(format!("Duplicate learned skill {id}."));
                } else {
                    learned_order.push(id);
                }
            }
            None => {
                warn("Unknown/custom learned skill excluded from native effect projection.".into())
            }
        }
    }
    let mut selected = Vec::new();
    for id in &draft.selected_buffs {
        match BuffId::parse(id) {
            Ok(id) => selected.push(id),
            Err(e) => warn(e),
        }
    }
    if let Err(e) = runtime.buffs.validate_selection(&selected) {
        warn(format!("Buff selection excluded: {e}"));
        selected.clear();
    }
    let mut attacks = Vec::new();
    for &selection in &draft.attack_selections {
        if runtime.attacks.validate(&gear, &[selection]).is_ok() {
            attacks.push(selection)
        } else {
            warn("An attack trigger was excluded because its source is not applicable.".into())
        }
    }
    let auxiliary = AuxiliaryInputs {
        notes: &notes,
        attack_catalog: Some(&runtime.attacks),
        attack_selections: &attacks,
        skill_catalog: Some(&runtime.skill_triggers),
        dynamic_skills: &draft.dynamic_skills,
        ..Default::default()
    };
    let rune = match &draft.rune {
        Some(r) => match r.item_id.parse::<NonZeroU64>() {
            Ok(item) => match runtime.runes.validate(
                &runtime.programs,
                RuneSelection {
                    item,
                    groups: r.groups,
                    refine: r.refine,
                },
            ) {
                Ok(v) => Some(v),
                Err(e) => {
                    warn(format!(
                        "Rune excluded: {}",
                        ro_core::character::CharacterError::Rune(e).issue().code
                    ));
                    None
                }
            },
            Err(_) => {
                warn("Rune ID invalid.".into());
                None
            }
        },
        None => None,
    };
    if rune.is_none() {
        inputs.get_values.insert(263, Value::Int(0));
        inputs.get_values.insert(264, Value::Int(0));
    }
    let request = CharacterEvaluation {
        gear: &gear,
        stats: initial_input,
        jobs: &runtime.jobs,
        context_inputs: &inputs,
        learned_skill_order: Some(&learned_order),
        selected_buffs: &selected,
        traced: false,
    };
    let mut context = Context::default();
    let evaluated = match rune {
        Some(r) => runtime.programs.evaluate_character_effects_with_rune(
            request,
            &runtime.buffs,
            &auxiliary,
            r,
            &mut context,
        ),
        None => runtime.programs.evaluate_character_effects(
            request,
            &runtime.buffs,
            &auxiliary,
            &mut context,
        ),
    };
    match evaluated {
        Ok(result) => {
            let f = result.character.final_stats;
            let effects = match crate::effect_projection::full(runtime, &result) {
                Ok(v) => Some(v),
                Err(e) => {
                    warn(format!("Effect presentation unavailable: {e}"));
                    None
                }
            };
            Ok(CharacterProjection {
                allocation_points,
                rows: rows(
                    base,
                    Some(f.job),
                    Some(result.after_equipment.equip),
                    Some(f),
                ),
                stage: "evaluated",
                buff_order: crate::buff_order::project(
                    runtime,
                    draft.job_id,
                    learned_buff_skills.iter().copied(),
                    &draft.dynamic_skills,
                    Some(&result.auxiliary),
                ),
                complete,
                warnings,
                issues: Vec::new(),
                skills,
                damage_skills,
                effects,
                scope: "editor_preview",
                calculation: Default::default(),
                cast_info: crate::cast_projection::project(
                    runtime,
                    draft,
                    &gear,
                    &f,
                    &result.effects,
                ),
            })
        }
        Err(e) => {
            warn(format!("Full effect projection unavailable: {e}"));
            match runtime.programs.evaluate_character_stats(
                &gear,
                initial_input,
                &runtime.jobs,
                &inputs,
                &mut Context::default(),
                false,
            ) {
                Ok(result) => {
                    let f = result.final_stats;
                    let effects =
                        crate::effect_projection::equipment(runtime, &result.loadout).ok();
                    Ok(CharacterProjection {
                        allocation_points,
                        rows: partial_rows(base, Some(f.job), Some(f.equip), Some(f)),
                        stage: "equipment_only",
                        buff_order,
                        complete: false,
                        warnings,
                        issues: Vec::new(),
                        skills,
                        damage_skills,
                        effects,
                        scope: "editor_preview",
                        calculation: Default::default(),
                        cast_info: ro_core::aggregation::aggregate(&result.loadout.effects.reports)
                            .map(|effects| {
                                crate::cast_projection::project(runtime, draft, &gear, &f, &effects)
                            })
                            .unwrap_or_else(|_| {
                                crate::cast_projection::CastProjection::unavailable()
                            }),
                    })
                }
                Err(e) => {
                    warn(format!("Dynamic equipment effects unavailable: {e}"));
                    let initial = runtime
                        .programs
                        .initial_character_stats(&gear, initial_input, &runtime.jobs)
                        .ok();
                    Ok(CharacterProjection {
                        allocation_points,
                        rows: partial_rows(
                            base,
                            baseline.map(|b| b.job),
                            initial.map(|b| b.base_equip),
                            initial,
                        ),
                        stage: "static_only",
                        complete: false,
                        warnings,
                        issues: Vec::new(),
                        skills,
                        damage_skills,
                        buff_order,
                        effects: None,
                        scope: "editor_preview",
                        calculation: Default::default(),
                        cast_info: crate::cast_projection::CastProjection::unavailable(),
                    })
                }
            }
        }
    }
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
    let mut view = CharacterProjection {
        rows: rows(base, None, None, None),
        allocation_points,
        stage: "unavailable",
        complete: false,
        warnings: Vec::new(),
        issues: Vec::new(),
        skills: skill_rows(runtime, draft),
        damage_skills: crate::damage_choices::choices(runtime, draft),
        effects: None,
        buff_order: crate::buff_order::project(
            runtime,
            draft.job_id,
            learned.iter().copied(),
            &draft.dynamic_skills,
            None,
        ),
        scope: "active_draft",
        cast_info: crate::cast_projection::CastProjection::unavailable(),
        calculation: Default::default(),
    };
    let native = match persistence.resolve_draft(id, draft) {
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
    // A missing/invalid selected skill must not suppress a valid independent
    // character/defense result. Only run the status-only facade on rejection.
    let (result, damage_error) = match runtime.calculate_project(&native, None, rules, false) {
        Ok(result) => {
            let error = result.calculation.skills.is_empty().then(|| {
                // A valid status-only result is not a rejected calculation.
                view.issues.push(Issue::new(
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
            e @ ro_core::core::io::adapters::project_calculation::ProjectCalculationError::Combat(
                ro_core::combat::CombatError::Skill { .. },
            ),
        ) => {
            view.issues.extend(e.issues());
            (
                runtime.calculate_project_with_skills(&native, None, rules, &[], false),
                Some(e.to_string()),
            )
        }
        Err(e) => (Err(e), None),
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
    let effects = &result.calculation.character.effects;
    let stats = effects.character.final_stats;
    view.rows = rows(
        stats.base,
        Some(stats.job),
        Some(effects.after_equipment.equip),
        Some(stats),
    );
    view.issues.extend(result.issues());
    view.complete = result.complete() && !view.issues.iter().any(Issue::blocks_completion);
    view.stage = "evaluated";
    view.warnings.extend(
        view.issues
            .iter()
            .filter(|issue| issue.code != "no_skill_selected")
            .map(issue_summary),
    );
    view.buff_order = crate::buff_order::project(
        runtime,
        draft.job_id,
        learned.iter().copied(),
        &draft.dynamic_skills,
        Some(&effects.auxiliary),
    );
    match crate::effect_projection::full(runtime, effects) {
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
        crate::cast_projection::from_calculation(&result, draft.attack_skill.as_deref());
    view.calculation = crate::calculation_projection::CalculationView::from_project(
        &result,
        damage_error,
        runtime,
        rules,
    );
    Ok(view)
}
