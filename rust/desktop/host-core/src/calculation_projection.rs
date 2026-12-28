//! Lossless desktop display projection over a single canonical Core calculation.
//! Never calculates effects, damage, or timing independently.
use ro_core::{
    combat::SkillCalculation,
    core::io::adapters::project_calculation::ProjectCalculation,
    damage::{DamageStep, SkillSegmentInput},
    skill_rules::{FormulaSource, SegmentLabel},
};
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DamageSegmentView {
    pub label: SegmentLabel,
    pub source: FormulaSource,
    pub input: SkillSegmentInput,
    pub formula: String,
    pub skill_result: String,
    pub hit_min: String,
    pub hit_max: String,
    pub total_min: String,
    pub total_max: String,
    pub hits: u32,
    pub steps: Vec<DamageStep>,
}
// All integral damage/status values visible in JS remain exact.
#[derive(Debug, Serialize)]
pub struct AttackView {
    pub front_atk: String,
    pub weapon_back_min: f64,
    pub weapon_back_max: f64,
    pub matkf: String,
    pub magic_min: String,
    pub magic_max: String,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DamageView {
    pub level: u16,
    pub total_min: String,
    pub total_max: String,
    pub segments: Vec<DamageSegmentView>,
    pub attack: AttackView,
}
impl From<&SkillCalculation> for DamageView {
    fn from(value: &SkillCalculation) -> Self {
        // Core supplies display indices for split/combo records.
        let segments = value
            .damage
            .display_indices
            .iter()
            .filter_map(|&i| {
                let result = value.damage.raw_segments.get(i)?;
                let segment = value.plan.segments.get(i)?;
                Some(DamageSegmentView {
                    label: segment.label,
                    source: segment.source,
                    input: segment.input,
                    formula: segment.formula_source.clone(),
                    skill_result: result.skill_result.to_string(),
                    hit_min: result.damage_by_hit_min.to_string(),
                    hit_max: result.damage_by_hit.to_string(),
                    total_min: result.total_damage_min.to_string(),
                    total_max: result.total_damage.to_string(),
                    hits: result.times,
                    steps: result.steps.clone(),
                })
            })
            .collect();
        Self {
            level: value.level,
            total_min: value.damage.total_damage_min.to_string(),
            total_max: value.damage.total_damage.to_string(),
            segments,
            attack: AttackView {
                front_atk: value.attack.front_atk.to_string(),
                weapon_back_min: value.attack.weapon_back_min,
                weapon_back_max: value.attack.weapon_back_max,
                matkf: value.attack.matkf.to_string(),
                magic_min: value.attack.magic_min.to_string(),
                magic_max: value.attack.magic_max.to_string(),
            },
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PoolView {
    pub hp_max: String,
    pub hp_current: String,
    pub sp_max: String,
    pub sp_current: String,
}
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalculationView {
    pub damage: Option<DamageView>,
    pub damage_error: Option<String>,
    pub defense: Option<ro_core::defense::DefenseProfile>,
    pub defense_error: Option<String>,
    pub pools: Option<PoolView>,
    pub target_source: Option<String>,
}
impl CalculationView {
    pub fn from_project(result: &ProjectCalculation, damage_error: Option<String>) -> Self {
        let status = result.calculation.character.status;
        Self {
            damage: result.calculation.skills.first().map(DamageView::from),
            damage_error,
            defense: result.defense.ok(),
            defense_error: result.defense.err().map(str::to_owned),
            pools: Some(PoolView {
                hp_max: status.hp.maximum.to_string(),
                hp_current: status.hp.current.to_string(),
                sp_max: status.sp.maximum.to_string(),
                sp_current: status.sp.current.to_string(),
            }),
            target_source: Some(format!("{:?}", result.target_source)),
        }
    }
}
