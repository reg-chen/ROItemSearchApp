//! Skill SP consumption: independent from SP recovery and skill damage.
use crate::{
    aggregation::{AggregateUnit, AggregatedEffects},
    effects::{Direction, Metric, SelectorKind},
    execute::ResolvedTarget,
};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SkillSpCost {
    pub base: u32,
    pub global_percent: f64,
    pub skill_percent: f64,
    pub skill_flat: f64,
    pub final_cost: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "code", content = "detail", rename_all = "snake_case")]
pub enum SpCostUnavailable {
    CustomSkill,
    MissingLevel,
    Source(String),
    DynamicConsumption,
    InvalidNumeric,
}

pub fn calculate_skill_sp_cost(
    effects: &AggregatedEffects,
    id: u32,
    base: u32,
) -> Result<SkillSpCost, SpCostUnavailable> {
    // Asura expends remaining SP; the activation table alone is not its cost.
    if id == 271 {
        return Err(SpCostUnavailable::DynamicConsumption);
    }
    let sum =
        |target, unit| effects.formula_sum(Metric::SpConsumption, target, Direction::Neutral, unit);
    let global_percent = sum(ResolvedTarget::Global, AggregateUnit::Percent);
    let selected = ResolvedTarget::Selected(SelectorKind::Skill, id);
    let skill_percent = sum(selected.clone(), AggregateUnit::Percent);
    let skill_flat = sum(selected, AggregateUnit::Flat);
    // Combine signed percentage effects once, floor the percentage subtotal,
    // then apply flat modifiers. Keep the rate and amount visible separately.
    let result = ((f64::from(base) * (1.0 + (global_percent + skill_percent) / 100.0)).floor()
        + skill_flat)
        .floor()
        .max(0.0);
    if ![global_percent, skill_percent, skill_flat, result]
        .iter()
        .all(|x| x.is_finite())
        || result > f64::from(u32::MAX)
    {
        return Err(SpCostUnavailable::InvalidNumeric);
    }
    Ok(SkillSpCost {
        base,
        global_percent,
        skill_percent,
        skill_flat,
        final_cost: result as u32,
    })
}
