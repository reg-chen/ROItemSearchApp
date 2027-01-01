//! Frozen Python point-allocation rules, separate from equipped/final stats.
//! ro_core.py calculate_stat_points, raising_stats, get_total_tstat_points,
//! calculate_tstat_total_used (699d06c REVIEW R02).
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AllocationPoints {
    pub stat_total: i128,
    pub stat_used: i128,
    pub stat_remaining: i128,
    pub trait_total: i128,
    pub trait_used: i128,
    pub trait_remaining: i128,
}

pub fn stat_total(level: u16, job_id: u32) -> i128 {
    let mut total = if (4302..=4308).contains(&job_id) {
        48
    } else {
        100
    };
    // The original only awards ordinary points for levels below 200.
    for i in 1..level.min(200) {
        let i = i128::from(i);
        total += if i < 100 {
            i / 5 + 3
        } else if i <= 150 {
            i / 10 + 13
        } else if i <= 185 {
            28 + (i - 150) / 7
        } else {
            33 + (i - 185) / 7
        };
    }
    total
}
pub fn stat_used(value: i64) -> i128 {
    let value = i128::from(value);
    let low: i128 = (1..value.min(100)).map(|i| (i - 1) / 10 + 2).sum();
    // Sum the five-value blocks above 99 directly; no unbounded loop on IPC input.
    let n = (value - 100).max(0);
    let q = n / 5;
    let r = n % 5;
    low + 16 * n + 4 * (5 * q * (q - 1) / 2 + q * r)
}
/// Marginal allocation cost for one additional ordinary base stat point.
/// Uses the same frozen cumulative rule as the total allocation.
pub fn next_stat_cost(value: i64) -> Option<i128> {
    if value < 0 {
        return None;
    }
    let next = value.checked_add(1)?;
    stat_used(next).checked_sub(stat_used(value))
}
pub fn trait_total(level: u16) -> i128 {
    if level < 200 {
        return 0;
    }
    let value = i128::from(level.min(285) - 200);
    7 + value / 5 * 19 + value % 5 * 3
}
pub fn allocation_points(
    level: u16,
    job_id: u32,
    base: [i64; 12],
) -> Result<AllocationPoints, String> {
    let stat_total = stat_total(level, job_id);
    let stat_used = base[..6].iter().try_fold(0i128, |sum, value| {
        sum.checked_add(stat_used(*value))
            .ok_or("stat allocation overflow")
    })?;
    let trait_total = trait_total(level);
    let trait_used = base[6..].iter().map(|v| i128::from(*v)).sum::<i128>();
    Ok(AllocationPoints {
        stat_total,
        stat_used,
        stat_remaining: stat_total
            .checked_sub(stat_used)
            .ok_or("stat allocation overflow")?,
        trait_total,
        trait_used,
        trait_remaining: trait_total - trait_used,
    })
}
