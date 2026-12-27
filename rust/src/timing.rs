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
    let mut hi: f64 = 0.0;
    let mut lo: f64 = 0.0;
    for value in bucket.timing_seconds()? {
        let next = hi + value;
        if hi.abs() >= value.abs() {
            lo += (hi - next) + value;
        } else {
            lo += (value - next) + hi;
        }
        hi = next;
    }
    Ok(hi + lo)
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
