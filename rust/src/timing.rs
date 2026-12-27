//! Skill timing calculations. Values are in milliseconds; display formatting
//! is a separate concern.
use crate::aggregation::{AggregateUnit, AggregatedEffects, EffectTotal};
use crate::effects::{Direction, Metric, SelectorKind};
use crate::execute::ResolvedTarget;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FixedCast {
    pub base_ms: f64,
    /// Signed delta: a negative amount reduces cast time.
    pub flat_delta_ms: f64,
    /// Signed delta: -50 is a 50% reduction, not an additive multiplier.
    pub percent_delta: f64,
    pub after_flat_ms: f64,
    pub final_ms: f64,
}

// The frozen Python 3.12 sum(float(...)) uses compensated addition. Retain
// source order and the separate global/skill sums in seconds before * 1000.
fn sum_seconds(bucket: Option<&EffectTotal>) -> Result<f64, &'static str> {
    let Some(bucket) = bucket else {
        return Ok(0.0);
    };
    Ok(sum_python(bucket.timing_seconds()?))
}

fn sum_python(values: impl IntoIterator<Item = f64>) -> f64 {
    let mut hi: f64 = 0.0;
    let mut lo: f64 = 0.0;
    for value in values {
        let next = hi + value;
        if hi.abs() >= value.abs() {
            lo += (hi - next) + value;
        } else {
            lo += (value - next) + hi;
        }
        hi = next;
    }
    hi + lo
}

/// Flat amounts stack, then the strongest applicable percentage reduction
/// applies to the remainder. Match frozen stage24's signed minimum (including
/// positive-only modifiers) and final nonnegative clamp. Never add percentages.
pub fn fixed_cast(
    effects: &AggregatedEffects,
    skill_id: u32,
    base_ms: f64,
) -> Result<FixedCast, &'static str> {
    if !base_ms.is_finite() || base_ms < 0.0 {
        return Err("invalid base fixed cast time");
    }
    let mut global_flat = None;
    let mut skill_flat = None;
    let mut percent: Option<f64> = None;
    for bucket in &effects.totals {
        if bucket.key.metric != Metric::FixedCast || bucket.key.direction != Direction::Neutral {
            continue;
        }
        let selected = match bucket.key.target {
            ResolvedTarget::Global => false,
            ResolvedTarget::Selected(SelectorKind::Skill, id) if id == skill_id => true,
            _ => continue,
        };
        match bucket.key.unit {
            AggregateUnit::Milliseconds if selected => skill_flat = Some(bucket),
            AggregateUnit::Milliseconds => global_flat = Some(bucket),
            AggregateUnit::Percent => {
                let value = bucket.exact.as_f64();
                percent = Some(percent.map_or(value, |previous| previous.min(value)));
            }
            AggregateUnit::Flat => return Err("invalid fixed cast unit"),
        }
    }
    let flat_delta_ms = (sum_seconds(global_flat)? + sum_seconds(skill_flat)?) * 1000.0;
    let percent_delta = percent.unwrap_or(0.0);
    let after_flat_ms = base_ms + flat_delta_ms;
    let final_ms = (after_flat_ms * ((100.0 + percent_delta) / 100.0)).max(0.0);
    if !flat_delta_ms.is_finite() || !after_flat_ms.is_finite() || !final_ms.is_finite() {
        return Err("nonfinite fixed cast result");
    }
    Ok(FixedCast {
        base_ms,
        flat_delta_ms,
        percent_delta,
        after_flat_ms,
        final_ms,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VariableCast {
    pub base_ms: f64,
    pub base_stat: f64,
    pub stat_reduction_percent: f64,
    pub stat_multiplier: f64,
    pub equipment_percent_delta: f64,
    pub skill_flat_delta_ms: f64,
    pub final_ms: f64,
}

/// Match frozen stage24: DEX + INT / 2, square-root stat reduction,
/// independent equipment multiplier, and optional selected-skill flat time.
/// Do not round display values back into the calculation.
pub fn variable_cast(
    effects: &AggregatedEffects,
    skill_id: u32,
    base_ms: f64,
    total_dex: f64,
    total_int: f64,
) -> Result<VariableCast, &'static str> {
    if !base_ms.is_finite() || base_ms < 0.0 || !total_dex.is_finite() || !total_int.is_finite() {
        return Err("invalid variable cast input");
    }
    let mut global_percent = 0.0;
    let mut skill_percent = 0.0;
    let mut skill_flat = None;
    for bucket in &effects.totals {
        if bucket.key.metric != Metric::VariableCast || bucket.key.direction != Direction::Neutral {
            continue;
        }
        let selected = match bucket.key.target {
            ResolvedTarget::Global => false,
            ResolvedTarget::Selected(SelectorKind::Skill, id) if id == skill_id => true,
            _ => continue,
        };
        match bucket.key.unit {
            AggregateUnit::Percent => {
                let value = sum_python(
                    bucket
                        .contributions
                        .iter()
                        .map(|entry| entry.value.as_f64()),
                );
                if selected {
                    skill_percent = value;
                } else {
                    global_percent = value;
                }
            }
            AggregateUnit::Milliseconds if selected => skill_flat = Some(bucket),
            // The frozen timing consumer only recognizes skill-specific flat
            // variable-cast amounts. Reject other units instead of guessing.
            _ => return Err("invalid variable cast unit"),
        }
    }
    let base_stat = (total_dex + total_int / 2.0).max(0.0);
    let stat_reduction_percent = (base_stat / 265.0).sqrt() * 100.0;
    let stat_multiplier = ((100.0 - stat_reduction_percent) / 100.0).max(0.0);
    let equipment_percent_delta = global_percent + skill_percent;
    let skill_flat_delta_ms = sum_seconds(skill_flat)? * 1000.0;
    let final_ms = ((base_ms + skill_flat_delta_ms)
        * stat_multiplier
        * ((100.0 + equipment_percent_delta) / 100.0))
        .max(0.0);
    if !base_stat.is_finite()
        || !equipment_percent_delta.is_finite()
        || !skill_flat_delta_ms.is_finite()
        || !final_ms.is_finite()
    {
        return Err("nonfinite variable cast result");
    }
    Ok(VariableCast {
        base_ms,
        base_stat,
        stat_reduction_percent,
        stat_multiplier,
        equipment_percent_delta,
        skill_flat_delta_ms,
        final_ms,
    })
}
