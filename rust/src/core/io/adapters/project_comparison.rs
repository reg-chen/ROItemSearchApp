//! Read-only batch comparison over the formal NativeProject adapter.
//! Each column has its own Build, target, effective equipment and Context.
//! No formula or localized effect key is duplicated for comparison.
use crate::{
    aggregation::{EffectKey, Exact},
    io::{
        adapters::project_calculation::{
            ProjectCalculation, ProjectCalculationError, ProjectSkillSelection,
        },
        project_json::NativeProject,
        runtime_catalog::RuntimeCatalog,
    },
    monster::Monster,
    skill_rules::SkillRuleCatalog,
    stats::{Stat, StatVector},
    Equipment, SkillId,
};
use std::collections::{BTreeSet, HashMap, HashSet};

pub struct ComparisonCandidate<'a> {
    pub entry_id: u64,
    pub project: &'a NativeProject,
    pub target: Option<&'a Monster>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComparisonError {
    InvalidEntry,
    DuplicateEntry(u64),
    MissingBaseline(u64),
}

impl std::fmt::Display for ComparisonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for ComparisonError {}

/// The original comparison uses direct differences for percentage-point
/// effects, and relative percent for damage if the baseline is nonzero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumericDelta {
    pub absolute: f64,
    pub relative_percent: Option<f64>,
}
impl NumericDelta {
    fn between(base: f64, current: f64, relative: bool) -> Self {
        let absolute = current - base;
        Self {
            absolute,
            relative_percent: if relative && base != 0.0 {
                Some(absolute / base * 100.0)
            } else {
                None
            },
        }
    }
}

#[derive(Debug)]
pub struct DamageDelta {
    pub baseline_skill: SkillId,
    pub baseline_level: u16,
    pub current_skill: SkillId,
    pub current_level: u16,
    pub minimum: NumericDelta,
    pub maximum: NumericDelta,
}

#[derive(Debug)]
pub struct ColumnDelta {
    pub stats: [Option<i128>; 12],
    pub hp: Option<i128>,
    pub sp: Option<i128>,
    pub aspd: Option<NumericDelta>,
    /// Damage rows follow explicit skill selection order (or each project's
    /// own single selected skill). Skill IDs remain attached to both sides.
    pub damage: Vec<DamageDelta>,
}
impl ColumnDelta {
    fn between(base: &ProjectCalculation, current: &ProjectCalculation) -> Self {
        let a = &base.calculation.character;
        let b = &current.calculation.character;
        let a_stats: StatVector = a.effects.character.final_stats.total;
        let b_stats: StatVector = b.effects.character.final_stats.total;
        Self {
            stats: Stat::ALL.map(|s| b_stats.get(s).checked_sub(a_stats.get(s))),
            hp: b.status.hp.maximum.checked_sub(a.status.hp.maximum),
            sp: b.status.sp.maximum.checked_sub(a.status.sp.maximum),
            aspd: a
                .status
                .aspd
                .as_ref()
                .ok()
                .zip(b.status.aspd.as_ref().ok())
                .map(|(a, b)| NumericDelta::between(a.rounded, b.rounded, false)),
            damage: base
                .calculation
                .skills
                .iter()
                .zip(&current.calculation.skills)
                .map(|(a, b)| DamageDelta {
                    baseline_skill: a.id.clone(),
                    baseline_level: a.level,
                    current_skill: b.id.clone(),
                    current_level: b.level,
                    minimum: NumericDelta::between(
                        a.damage.total_damage_min as f64,
                        b.damage.total_damage_min as f64,
                        true,
                    ),
                    maximum: NumericDelta::between(
                        a.damage.total_damage as f64,
                        b.damage.total_damage as f64,
                        true,
                    ),
                })
                .collect(),
        }
    }
}

#[derive(Debug)]
pub struct ComparisonColumn {
    pub entry_id: u64,
    /// Rejection and incomplete diagnostics are not converted to zero.
    pub result: Result<ProjectCalculation, ProjectCalculationError>,
    pub delta: Option<ColumnDelta>,
}

#[derive(Debug)]
pub struct EffectComparison {
    pub key: EffectKey,
    /// None means absent or unavailable. The column result distinguishes
    /// absence in complete builds from an incomplete/rejected calculation.
    pub values: Vec<Option<Exact>>,
    pub deltas: Vec<Option<NumericDelta>>,
}

#[derive(Debug)]
pub struct EquipmentComparison {
    pub slot: u16,
    pub values: Vec<Option<Equipment>>,
    /// None for rejected/incomplete columns or baseline. A known empty
    /// slot differs from an equipped slot, but an unknown slot does not.
    pub differs: Vec<Option<bool>>,
}

#[derive(Debug)]
pub struct ProjectComparison {
    pub baseline_entry: u64,
    pub columns: Vec<ComparisonColumn>,
    pub equipment: Vec<EquipmentComparison>,
    /// Union in first-seen source order. Numeric effects remain typed by
    /// metric, selector, direction and unit, not the localized UI label.
    pub effects: Vec<EffectComparison>,
}

impl RuntimeCatalog {
    /// Shared explicit skill choices may be supplied across all candidates,
    /// or None compares each saved selection. Each column runs once. Errors
    /// are isolated per column; a rejected baseline cannot yield deltas.
    pub fn compare_projects(
        &self,
        candidates: &[ComparisonCandidate<'_>],
        baseline_entry: u64,
        rules: &SkillRuleCatalog,
        selections: Option<&[ProjectSkillSelection]>,
        traced: bool,
    ) -> Result<ProjectComparison, ComparisonError> {
        let mut ids = HashSet::new();
        for c in candidates {
            if c.entry_id == 0 {
                return Err(ComparisonError::InvalidEntry);
            }
            if !ids.insert(c.entry_id) {
                return Err(ComparisonError::DuplicateEntry(c.entry_id));
            }
        }
        let base_index = candidates
            .iter()
            .position(|c| c.entry_id == baseline_entry)
            .ok_or(ComparisonError::MissingBaseline(baseline_entry))?;
        let mut columns: Vec<_> = candidates
            .iter()
            .map(|c| ComparisonColumn {
                entry_id: c.entry_id,
                result: if let Some(selections) = selections {
                    self.calculate_project_with_skills(
                        c.project, c.target, rules, selections, traced,
                    )
                } else {
                    self.calculate_project(c.project, c.target, rules, traced)
                },
                delta: None,
            })
            .collect();
        let complete = |i: usize| columns[i].result.as_ref().ok().filter(|p| p.complete());
        let deltas: Vec<_> = (0..columns.len())
            .map(|i| {
                if i == base_index {
                    return None;
                }
                complete(base_index)
                    .zip(complete(i))
                    .map(|(a, b)| ColumnDelta::between(a, b))
            })
            .collect();
        let slots: BTreeSet<_> = columns
            .iter()
            .filter_map(|c| c.result.as_ref().ok())
            .flat_map(|p| p.effective_equipment.iter().map(|gear| gear.slot))
            .collect();
        let equipment = slots
            .into_iter()
            .map(|slot| {
                let values: Vec<_> = columns
                    .iter()
                    .map(|c| {
                        c.result
                            .as_ref()
                            .ok()
                            .and_then(|p| {
                                p.effective_equipment.iter().find(|gear| gear.slot == slot)
                            })
                            .cloned()
                    })
                    .collect();
                let differs = (0..columns.len())
                    .map(|i| {
                        (i != base_index && complete(base_index).is_some() && complete(i).is_some())
                            .then_some(values[i] != values[base_index])
                    })
                    .collect();
                EquipmentComparison {
                    slot,
                    values,
                    differs,
                }
            })
            .collect();
        let mut effects: Vec<EffectComparison> = Vec::new();
        let mut index = HashMap::new();
        for (i, column) in columns.iter().enumerate() {
            let Ok(project) = &column.result else {
                continue;
            };
            for value in &project.calculation.character.effects.effects.totals {
                let row = match index.get(&value.key) {
                    Some(&row) => row,
                    None => {
                        let row = effects.len();
                        index.insert(value.key.clone(), row);
                        effects.push(EffectComparison {
                            key: value.key.clone(),
                            values: vec![None; columns.len()],
                            deltas: vec![None; columns.len()],
                        });
                        row
                    }
                };
                effects[row].values[i] = Some(value.exact);
            }
        }
        for row in &mut effects {
            for i in 0..columns.len() {
                if i == base_index || complete(base_index).is_none() || complete(i).is_none() {
                    continue;
                }
                row.deltas[i] = row.values[base_index].zip(row.values[i]).map(|(a, b)| {
                    // Explicit percent effects are percentage points; even
                    // damage-bonus effects are not relative DPS changes.
                    NumericDelta::between(a.as_f64(), b.as_f64(), false)
                });
            }
        }
        for (column, delta) in columns.iter_mut().zip(deltas) {
            column.delta = delta;
        }
        Ok(ProjectComparison {
            baseline_entry,
            columns,
            equipment,
            effects,
        })
    }
}
