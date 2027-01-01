//! Read-only survival summary derived from the evaluated character.
//! TWRO reference model: Landgris/ROCalculator at
//! https://github.com/Landgris/ROCalculator/blob/358c75f518c72950acf72f14dc09a6e8651de4e8/index.html#L11994-L12048
//! Recovery skill level scaling follows the official SkillDescript.lub:
//! SM_RECOVERY and MG_SRECOVERY grant 0.2% per level, every ten seconds.
//! TWRO player recovery references also apply AM_LEARNINGPOTION to SP,
//! with INT contributing 2% per point, like VIT for HP. The skill text
//! mentions only HP; the SP behavior is inferred from player evidence,
//! not a verified current TWRO server trace.
//! https://www.ptt.cc/bbs/RO/M.1475860423.A.CB9.html
//! https://kokotewa.com/db/skl_info?id=AM_LEARNINGPOTION
//! The summary is a standing, unencumbered model; it does not simulate
//! weight, movement, recovery-blocking statuses or specific potion items.
use crate::{
    aggregation::{AggregateUnit, AggregatedEffects},
    effects::{Direction, Metric},
    execute::ResolvedTarget,
    stats::{Stat, StatVector},
    status::CharacterStatus,
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SurvivalProfile {
    pub hp_flat: f64,
    pub hp_percent: f64,
    pub sp_flat: f64,
    pub sp_percent: f64,
    pub flee: f64,
    pub perfect_dodge: f64,
    pub hp_recovery_percent: f64,
    pub sp_recovery_percent: f64,
    pub sp_consumption_percent: f64,
    pub hp_tick: Option<f64>,
    pub sp_tick: Option<f64>,
    pub hp_per_second: Option<f64>,
    pub sp_per_second: Option<f64>,
    pub hp_potion_percent: f64,
    pub sp_potion_percent: f64,
}

/// Natural recovery is separate from damage and defense: no changed combat
/// multiplier or error can prevent the established combat result.
pub fn calculate(
    base_level: u16,
    stats: StatVector,
    status: CharacterStatus,
    effects: &AggregatedEffects,
    enabled: &HashMap<u32, i128>,
    used: &HashSet<u32>,
) -> Option<SurvivalProfile> {
    use AggregateUnit::{Flat, Percent};
    let sum = |metric, unit| {
        effects.formula_sum(metric, ResolvedTarget::Global, Direction::Neutral, unit)
    };
    let param = |id, unit| sum(Metric::Parameter(id), unit);
    let level = |id| enabled.get(&id).copied().unwrap_or(0).clamp(0, 10) as f64;
    let (vit, int, luk, agi) = (
        stats.get(Stat::Vit) as f64,
        stats.get(Stat::Int) as f64,
        stats.get(Stat::Luk) as f64,
        stats.get(Stat::Agi) as f64,
    );
    let hp_bonus = param(113, Percent);
    let sp_bonus = param(114, Percent);
    let hp_max = status.hp.maximum as f64;
    let sp_max = status.sp.maximum as f64;
    let hp_tick = (hp_max > 0.0).then(|| {
        natural_tick(
            (hp_max / 200.0).floor().max(1.0) + (vit / 5.0).floor(),
            hp_bonus,
        )
    });
    let sp_tick = (sp_max > 0.0).then(|| {
        natural_tick(
            1.0 + (int / 6.0).floor() + (sp_max / 100.0).floor(),
            sp_bonus,
        ) * if used.contains(&74) { 2.0 } else { 1.0 }
    });
    let hp_skill = level(4);
    let sp_skill = level(9);
    let potion_skill = level(227);
    let hp_per_second = hp_tick.map(|tick| tick / 6.0 + passive_tick(hp_max, hp_skill, 5.0) / 10.0);
    let sp_per_second = sp_tick.map(|tick| tick / 8.0 + passive_tick(sp_max, sp_skill, 3.0) / 10.0);
    let p = SurvivalProfile {
        hp_flat: status.hp.flat,
        hp_percent: status.hp.percent_bonus,
        sp_flat: status.sp.flat,
        sp_percent: status.sp.percent_bonus,
        flee: 100.0 + f64::from(base_level) + agi + (luk / 5.0).floor() + param(50, Flat),
        perfect_dodge: 1.0 + (luk / 10.0).floor() + param(51, Flat),
        hp_recovery_percent: hp_bonus,
        sp_recovery_percent: sp_bonus,
        sp_consumption_percent: sum(Metric::SpConsumption, Percent),
        hp_tick,
        sp_tick,
        hp_per_second,
        sp_per_second,
        hp_potion_percent: potion_recovery_percent(vit, hp_skill, potion_skill),
        sp_potion_percent: potion_recovery_percent(int, sp_skill, potion_skill),
    };
    [
        p.hp_flat,
        p.hp_percent,
        p.sp_flat,
        p.sp_percent,
        p.flee,
        p.perfect_dodge,
        p.hp_recovery_percent,
        p.sp_recovery_percent,
        p.sp_consumption_percent,
        p.hp_potion_percent,
        p.sp_potion_percent,
    ]
    .into_iter()
    .chain(
        [hp_tick, sp_tick, hp_per_second, sp_per_second]
            .into_iter()
            .flatten(),
    )
    .all(f64::is_finite)
    .then_some(p)
}

fn potion_recovery_percent(stat: f64, recovery_level: f64, potion_level: f64) -> f64 {
    (1.0 + stat * 0.02 + recovery_level * 0.1) * (1.0 + potion_level * 0.05) * 100.0
}

fn natural_tick(base: f64, bonus: f64) -> f64 {
    (base * (1.0 + bonus / 100.0)).floor().max(0.0)
}
fn passive_tick(maximum: f64, level: f64, per_level: f64) -> f64 {
    level * per_level + (maximum * level / 500.0).floor()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_potion_rates_use_two_percent_per_stat_and_learning_potion() {
        let check = |actual: f64, expected: f64| {
            assert!((actual - expected).abs() < 1e-9, "{actual} != {expected}");
        };
        check(potion_recovery_percent(0.0, 0.0, 0.0), 100.0);
        check(potion_recovery_percent(100.0, 0.0, 0.0), 300.0);
        check(potion_recovery_percent(100.0, 0.0, 10.0), 450.0);
        check(potion_recovery_percent(100.0, 10.0, 10.0), 600.0);
        check(potion_recovery_percent(50.0, 3.0, 5.0), 287.5);
    }

    #[test]
    fn recovery_levels_and_percent_are_not_max_level_constants() {
        assert_eq!(natural_tick(100.0, 20.0), 120.0);
        assert_eq!(passive_tick(10000.0, 0.0, 5.0), 0.0);
        assert_eq!(passive_tick(10000.0, 1.0, 5.0), 25.0);
        assert_eq!(passive_tick(10000.0, 5.0, 5.0), 125.0);
        assert_eq!(passive_tick(10000.0, 10.0, 5.0), 250.0);
        assert_eq!(passive_tick(1000.0, 5.0, 3.0), 25.0);
    }
}
