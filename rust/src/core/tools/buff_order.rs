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
    pub category: String,
    pub exclusive_groups: Vec<String>,
    pub sources: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuffOrder {
    pub equipment_resolved: bool,
    pub priority: Vec<OrderedBuff>,
    pub regular: Vec<OrderedBuff>,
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
    for activation in auxiliary
        .into_iter()
        .flat_map(|a| &a.available_skill_triggers)
    {
        let Some((buffs, dynamic)) = runtime.skill_triggers.choices(activation.rule) else {
            continue;
        };
        let source = runtime
            .items
            .get(activation.item)
            .map(|item| item.display_name())
            .unwrap_or_else(|| format!("ID:{}", activation.item));
        let source = format!("{source} ({} s)", activation.seconds);
        for id in buffs
            .into_iter()
            .map(String::from)
            .chain(dynamic.iter().map(u32::to_string))
        {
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
            OrderedBuff {
                id,
                group: group(row.skill_ids, !hints.is_empty(), special),
                dynamic: false,
                stale: false,
                label: row.label.to_owned(),
                category: row.category.to_owned(),
                exclusive_groups: row.exclusive_groups.to_vec(),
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
            id: key,
            group: group(&[id], !hints.is_empty(), false),
            dynamic: true,
            stale: false,
            label: runtime
                .skills
                .name_by_id(id)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("ID:{id}")),
            category: "skill".to_owned(),
            exclusive_groups: vec![],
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
            category: "skill".to_owned(),
            exclusive_groups: vec![],
            sources: vec![],
        });
    }
    // API clients receive two fully ordered blocks; they do not classify rows.
    // Stable sort preserves the source order within each priority.
    rows.sort_by_key(|row| row.group);
    let (priority, regular) = rows.into_iter().partition(|row| row.group < 4);
    BuffOrder {
        equipment_resolved: auxiliary.is_some(),
        priority,
        regular,
    }
}
