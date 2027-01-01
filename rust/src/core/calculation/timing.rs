//! Skill timing calculations. Values are in milliseconds; display formatting
//! is a separate concern.
use crate::aggregation::{sum_python, AggregateUnit, AggregatedEffects, EffectTotal};
use crate::effects::{Direction, Metric, SelectorKind};
use crate::execute::ResolvedTarget;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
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

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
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

/// The global post-delay multiplier and selected skill cooldown belong to
/// distinct stages. Preserve raw inputs and unclamped values for differential
/// comparison rather than using rounded UI labels.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct SkillDelays {
    pub global_post_base_ms: f64,
    pub global_post_percent_delta: f64,
    pub global_post_multiplier: f64,
    pub global_post_before_clamp_ms: f64,
    pub global_post_ms: f64,
    pub cooldown_base_ms: f64,
    pub cooldown_flat_delta_ms: f64,
    pub cooldown_before_clamp_ms: f64,
    pub cooldown_ms: f64,
}

pub fn skill_delays(
    effects: &AggregatedEffects,
    skill_id: u32,
    global_post_base_ms: f64,
    cooldown_base_ms: f64,
) -> Result<SkillDelays, &'static str> {
    if !global_post_base_ms.is_finite()
        || global_post_base_ms < 0.0
        || !cooldown_base_ms.is_finite()
        || cooldown_base_ms < 0.0
    {
        return Err("invalid base skill delay");
    }
    let mut global_post_percent_delta = 0.0;
    let mut cooldown = None;
    for bucket in &effects.totals {
        if bucket.key.direction != Direction::Neutral {
            continue;
        }
        match (&bucket.key.metric, &bucket.key.target) {
            (Metric::AfterSkillDelay, ResolvedTarget::Global) => {
                if bucket.key.unit != AggregateUnit::Percent {
                    return Err("invalid global post-delay unit");
                }
                global_post_percent_delta = sum_python(
                    bucket
                        .contributions
                        .iter()
                        .map(|entry| entry.value.as_f64()),
                );
            }
            (Metric::SkillCooldown, ResolvedTarget::Selected(SelectorKind::Skill, id))
                if *id == skill_id =>
            {
                if bucket.key.unit != AggregateUnit::Milliseconds {
                    return Err("invalid skill cooldown unit");
                }
                cooldown = Some(bucket);
            }
            _ => {}
        }
    }
    // Sum the per-program .2f seconds from the existing aggregation contract,
    // not the unrounded aggregate millisecond value.
    let cooldown_flat_delta_ms = sum_seconds(cooldown)? * 1000.0;
    let global_post_multiplier = (100.0 + global_post_percent_delta) / 100.0;
    let global_post_before_clamp_ms = global_post_base_ms * global_post_multiplier;
    let cooldown_before_clamp_ms = cooldown_base_ms + cooldown_flat_delta_ms;
    if !global_post_before_clamp_ms.is_finite() || !cooldown_before_clamp_ms.is_finite() {
        return Err("nonfinite skill delay result");
    }
    Ok(SkillDelays {
        global_post_base_ms,
        global_post_percent_delta,
        global_post_multiplier,
        global_post_before_clamp_ms,
        global_post_ms: global_post_before_clamp_ms.max(0.0),
        cooldown_base_ms,
        cooldown_flat_delta_ms,
        cooldown_before_clamp_ms,
        cooldown_ms: cooldown_before_clamp_ms.max(0.0),
    })
}

/// Raw level arrays from a skill's data record; empty or missing arrays have
/// the frozen default of zero milliseconds. The last entry applies above the
/// declared levels. Data/ID resolution is the responsibility of the catalog.
#[derive(Clone, Copy, Debug, Default)]
pub struct SkillTimingBase<'a> {
    pub fixed_ms: &'a [u32],
    pub variable_ms: &'a [u32],
    pub global_post_ms: &'a [u32],
    pub cooldown_ms: &'a [u32],
}

/// Unmodified official timing values for one skill level, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct SkillTimingLevel {
    pub level: u16,
    pub fixed_ms: u32,
    pub variable_ms: u32,
    pub global_post_ms: u32,
    pub cooldown_ms: u32,
}

impl SkillTimingBase<'_> {
    /// Use the same level selection for calculated and reference timing.
    pub fn at_level(&self, level: u16) -> SkillTimingLevel {
        let level = level.max(1);
        let pick = |values: &[u32]| {
            values
                .get(usize::from(level - 1))
                .or_else(|| values.last())
                .copied()
                .unwrap_or(0)
        };
        SkillTimingLevel {
            level,
            fixed_ms: pick(self.fixed_ms),
            variable_ms: pick(self.variable_ms),
            global_post_ms: pick(self.global_post_ms),
            cooldown_ms: pick(self.cooldown_ms),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct SkillTiming {
    pub level: u16,
    pub fixed: FixedCast,
    pub variable: VariableCast,
    pub delays: SkillDelays,
    pub cast_total_ms: f64,
}

/// Stage24 selection uses a single 1-based level for all four arrays and
/// shares the already validated fixed/variable cast implementations.
pub fn calculate_skill_timing(
    effects: &AggregatedEffects,
    skill_id: u32,
    level: u16,
    base: SkillTimingBase<'_>,
    total_dex: f64,
    total_int: f64,
) -> Result<SkillTiming, &'static str> {
    let base = base.at_level(level);
    let fixed = fixed_cast(effects, skill_id, f64::from(base.fixed_ms))?;
    let variable = variable_cast(
        effects,
        skill_id,
        f64::from(base.variable_ms),
        total_dex,
        total_int,
    )?;
    let delays = skill_delays(
        effects,
        skill_id,
        f64::from(base.global_post_ms),
        f64::from(base.cooldown_ms),
    )?;
    let cast_total_ms = (fixed.final_ms + variable.final_ms).max(0.0);
    if !cast_total_ms.is_finite() {
        return Err("nonfinite combined cast time");
    }
    Ok(SkillTiming {
        level: base.level,
        fixed,
        variable,
        delays,
        cast_total_ms,
    })
}
