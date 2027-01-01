//! Read-only buff ordering matching the frozen SkillBuffCatalog.
//! Use the existing Core equipment pass and rule availability; never recalculate effects.
use crate::{core::io::runtime_catalog::RuntimeCatalog, loadout::AuxiliaryResult};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderedBuff {
    pub id: String,
    pub group: u8,
    pub dynamic: bool,
    pub stale: bool,
    pub label: String,
    pub label_en: Option<String>,
    pub movement: Option<crate::core::calculation::movement::BuffMovement>,
    pub category: String,
    /// Stable skill identities for selection UIs; never infer from display labels.
    pub skill_ids: Vec<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level_policy: Option<crate::buffs::BuffLevelPolicy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved_level: Option<u16>,
    /// Level that would be resolved without an explicit override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub automatic_level: Option<u16>,
    pub exclusive_groups: Vec<String>,
    pub sources: Vec<String>,
    pub source_details: Vec<BuffSourceDetail>,
    pub source_lines: Vec<String>,
    pub monster_scope: Vec<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub monster_scope_maps: Vec<crate::core::io::monster_navigation::MonsterScopeMap>,
    /// Host annotates model effects from context-free or actual reports.
    pub effect_details: Vec<BuffEffectDetail>,
    /// Display-only symbolic rules use the existing parsed instruction AST.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rule_description: Vec<BuffRuleLine>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub official_description: Vec<String>,
    /// Actual checked character projection (never the state-only prepass).
    #[serde(skip_serializing_if = "is_false")]
    pub evaluated_effects: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub passive_effect_details: Vec<BuffEffectDetail>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuffRuleLine {
    pub text: String,
    pub text_en: String,
    pub condition: bool,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuffSourceDetail {
    pub item_id: u64,
    pub item_name: String,
    pub seconds: Option<u32>,
    pub description: String,
    pub follow_up: Option<String>,
    pub chance_pct: Option<u8>,
    pub minimum_refine: u8,
    pub minimum_grade: u8,
    pub minimum_combined_refine: Option<u16>,
    pub partners: Vec<String>,
    pub requires: Vec<String>,
    pub learned: Vec<(String, u16)>,
    pub jobs: Vec<u32>,
    pub pure_job: Option<u32>,
    pub weapon_types: Vec<u32>,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuffEffectDetail {
    pub label: String,
    pub label_en: String,
    pub display: String,
    pub display_en: String,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuffOrder {
    pub equipment_resolved: bool,
    pub movement_selection:
        &'static crate::core::calculation::movement::selection::MovementSelectionPolicy,
    pub target_conditions: [crate::skill_rules::TargetCondition; 3],
    pub priority: Vec<OrderedBuff>,
    pub regular: Vec<OrderedBuff>,
    pub presets: Vec<crate::buffs::BuffSelectionPreset>,
}
impl BuffOrder {
    pub fn iter(&self) -> impl Iterator<Item = &OrderedBuff> {
        self.priority.iter().chain(&self.regular)
    }
}

pub fn project(
    runtime: &RuntimeCatalog,
    job_id: u32,
    learned_skills: impl IntoIterator<Item = u32>,
    selected_dynamic_skills: &[u32],
    auxiliary: Option<&AuxiliaryResult>,
) -> BuffOrder {
    let learned: HashSet<u32> = learned_skills.into_iter().collect();
    let profession: HashSet<u32> = runtime
        .trees
        .for_job(job_id, &runtime.skills)
        .ok()
        .into_iter()
        .flat_map(|tree| tree.nodes)
        .filter_map(|n| n.id?.parse().ok())
        .collect();
    let enabled: HashSet<u32> = auxiliary
        .into_iter()
        .flat_map(|a| a.equipment_enabled_skills.iter().copied())
        .collect();
    let mut sources: HashMap<String, Vec<String>> = HashMap::new();
    let mut source_details: HashMap<String, Vec<BuffSourceDetail>> = HashMap::new();
    let item_name = |id| {
        runtime
            .items
            .get(id)
            .map(|item| item.display_name())
            .unwrap_or_else(|| format!("ID:{id}"))
    };
    for activation in auxiliary
        .into_iter()
        .flat_map(|a| &a.available_skill_triggers)
    {
        let Some((buffs, dynamic)) = runtime.skill_triggers.choices(activation.rule) else {
            continue;
        };
        let name = item_name(activation.item);
        let source = format!("{name} ({} s)", activation.seconds);
        let detail = runtime
            .skill_triggers
            .display_rule(activation.rule)
            .map(|rule| BuffSourceDetail {
                item_id: activation.item,
                item_name: name,
                seconds: (activation.seconds > 0).then_some(activation.seconds),
                description: rule.description.clone(),
                follow_up: rule.follow_up.clone(),
                chance_pct: rule.chance.filter(|&chance| chance > 0),
                minimum_refine: rule.refine,
                minimum_grade: rule.grade,
                minimum_combined_refine: rule.sum,
                partners: rule.partners.iter().copied().map(item_name).collect(),
                requires: rule.requires.iter().copied().map(item_name).collect(),
                learned: rule
                    .learned
                    .iter()
                    .map(|&(id, level)| {
                        (
                            runtime
                                .skills
                                .name_by_id(id)
                                .map(str::to_owned)
                                .unwrap_or_else(|| format!("ID:{id}")),
                            level,
                        )
                    })
                    .collect(),
                jobs: rule.jobs.clone(),
                pure_job: rule.pure_job,
                weapon_types: rule.weapon_types.clone(),
            });
        for id in buffs
            .into_iter()
            .map(String::from)
            .chain(dynamic.iter().map(u32::to_string))
        {
            if let Some(detail) = &detail {
                source_details
                    .entry(id.clone())
                    .or_default()
                    .push(detail.clone());
            }
            let list = sources.entry(id).or_default();
            if !list.contains(&source) {
                list.push(source.clone());
            }
        }
    }
    let group = |ids: &[u32], has_source: bool, special: bool| {
        if ids.iter().any(|id| learned.contains(id)) {
            0
        } else if has_source || ids.iter().any(|id| enabled.contains(id)) {
            1
        } else if ids.iter().any(|id| profession.contains(id)) {
            2
        } else if special {
            3
        } else {
            4
        }
    };
    let mut rows: Vec<_> = runtime
        .buffs
        .displays()
        .map(|row| {
            let id = String::from(row.id);
            let hints = sources.remove(&id).unwrap_or_default();
            let special = row.category == "skill"
                && row.skill_ids.is_empty()
                && row.job_ids.contains(&job_id);
            let monster_scope = runtime.buffs.display_monster_scope(row.id);
            let monster_scope_maps = runtime
                .monster_navigation
                .as_ref()
                .map(|nav| nav.scope_maps(&monster_scope))
                .unwrap_or_default();
            OrderedBuff {
                id: id.clone(),
                group: if row.supplemental {
                    // New entries follow the original list unless actually
                    // enabled by equipment. Learning alone does not pin them.
                    if !hints.is_empty() || row.skill_ids.iter().any(|id| enabled.contains(id)) {
                        1
                    } else {
                        4
                    }
                } else {
                    group(row.skill_ids, !hints.is_empty(), special)
                },
                dynamic: false,
                stale: false,
                label: row.label.to_owned(),
                label_en: row.label_en.map(str::to_owned),
                movement: row.movement.cloned(),
                category: row.category.to_owned(),
                skill_ids: row.skill_ids.to_vec(),
                level_policy: row.level_policy,
                resolved_level: None,
                automatic_level: None,
                exclusive_groups: row.exclusive_groups.to_vec(),
                source_details: source_details.remove(&id).unwrap_or_default(),
                source_lines: runtime
                    .buffs
                    .display_program(row.id)
                    .unwrap_or_default()
                    .iter()
                    .map(|line| line.source.clone())
                    .collect(),
                monster_scope,
                monster_scope_maps,
                effect_details: vec![],
                rule_description: vec![],
                official_description: vec![],
                evaluated_effects: false,
                passive_effect_details: vec![],
                sources: hints,
            }
        })
        .collect();
    for id in runtime.skill_triggers.dynamic_display_order() {
        let key = id.to_string();
        let Some(hints) = sources.remove(&key) else {
            continue;
        };
        rows.push(OrderedBuff {
            id: key.clone(),
            group: group(&[id], !hints.is_empty(), false),
            dynamic: true,
            stale: false,
            label: runtime
                .skills
                .name_by_id(id)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("ID:{id}")),
            label_en: None,
            movement: None,
            category: "skill".to_owned(),
            skill_ids: vec![id],
            level_policy: None,
            resolved_level: None,
            automatic_level: None,
            exclusive_groups: vec![],
            source_details: source_details.remove(&key).unwrap_or_default(),
            source_lines: vec![],
            monster_scope: vec![],
            monster_scope_maps: vec![],
            effect_details: vec![],
            rule_description: vec![],
            official_description: vec![],
            evaluated_effects: false,
            passive_effect_details: vec![],
            sources: hints,
        });
    }
    // Preserve a selected but no longer proven dynamic skill as an explicitly
    // stale ordinary row, so clients can remove it without losing old state.
    for id in selected_dynamic_skills.iter().copied() {
        let key = id.to_string();
        if rows.iter().any(|row| row.dynamic && row.id == key) {
            continue;
        }
        rows.push(OrderedBuff {
            id: key,
            group: 4,
            dynamic: true,
            stale: true,
            label: runtime
                .skills
                .name_by_id(id)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("ID:{id}")),
            label_en: None,
            movement: None,
            category: "skill".to_owned(),
            skill_ids: vec![id],
            level_policy: None,
            resolved_level: None,
            automatic_level: None,
            exclusive_groups: vec![],
            source_details: vec![],
            source_lines: vec![],
            monster_scope: vec![],
            monster_scope_maps: vec![],
            effect_details: vec![],
            rule_description: vec![],
            official_description: vec![],
            evaluated_effects: false,
            passive_effect_details: vec![],
            sources: vec![],
        });
    }
    // API clients receive two fully ordered blocks; they do not classify rows.
    // Stable sort preserves the source order within each priority.
    rows.sort_by_key(|row| row.group);
    let (priority, regular) = rows.into_iter().partition(|row| row.group < 4);
    BuffOrder {
        equipment_resolved: auxiliary.is_some(),
        movement_selection: crate::core::calculation::movement::selection::policy(),
        target_conditions: crate::skill_rules::TargetCondition::EDITOR_OPTIONS,
        priority,
        regular,
        presets: runtime.buffs.selection_presets().to_vec(),
    }
}
