//! Character status after the applicable equipment/buff stages. The frozen
//! job tables are immutable and shared; no Python or localized lookup keys.
use crate::aggregation::{AggregateUnit, AggregatedEffects};
use crate::effects::{Direction, Metric};
use crate::execute::ResolvedTarget;
use crate::stats::{Stat, StatBreakdown};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Deserialize)]
struct JobStatusRow {
    id: u32,
    hp: Vec<i64>,
    sp: Vec<i64>,
    weapon_aspd: HashMap<u32, i64>,
}

pub struct JobStatusCatalog(HashMap<u32, JobStatusRow>);

impl JobStatusCatalog {
    pub fn read(json: &str) -> Result<Self, String> {
        let rows: Vec<JobStatusRow> =
            serde_json::from_str(json).map_err(|error| error.to_string())?;
        let mut jobs = HashMap::new();
        for row in rows {
            if row.hp.len() > 75 || row.sp.len() > 75 {
                return Err(format!("job {}: invalid HP/SP table length", row.id));
            }
            if jobs.insert(row.id, row).is_some() {
                return Err("duplicate job status ID".into());
            }
        }
        Ok(Self(jobs))
    }

    pub fn load(path: impl AsRef<std::path::Path>) -> Result<Self, String> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        Self::read(&text).map_err(|error| format!("{}: {error}", path.display()))
    }

    /// Highest level with actual HP/SP source rows, for character-independent
    /// preset validation; not an invented player level.
    pub fn max_supported_level(&self, job_id: u32) -> Option<u16> {
        let row = self.0.get(&job_id)?;
        row.hp
            .iter()
            .zip(&row.sp)
            .rposition(|(hp, sp)| *hp > 0 && *sp > 0)
            .and_then(|index| u16::try_from(index).ok()?.checked_add(201))
    }

    pub fn base_pools(&self, job_id: u32, base_level: u16) -> (i64, i64) {
        let Some(row) = self.0.get(&job_id) else {
            return (0, 0);
        };
        let Some(index) = (201..=275)
            .contains(&base_level)
            .then(|| usize::from(base_level - 201))
        else {
            return (0, 0);
        };
        (
            row.hp.get(index).copied().unwrap_or(0),
            row.sp.get(index).copied().unwrap_or(0),
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub enum OffHand {
    #[default]
    Empty,
    Shield,
    Weapon(u32),
}

/// Stable weapon-type IDs resolved from the primary equipment metadata.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Hands {
    pub right: u32,
    pub left: OffHand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct PoolInput {
    pub manual: i128,
    pub current_percent: i32,
}

impl Default for PoolInput {
    fn default() -> Self {
        Self {
            manual: 0,
            current_percent: 100,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct StatusInputs {
    pub job_id: u32,
    pub base_level: u16,
    pub hp: PoolInput,
    pub sp: PoolInput,
    pub use_logout_values: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum PoolSource {
    JobTable,
    ManualBase,
    ManualLogout,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct PoolStatus {
    pub job_base: i64,
    pub base_stat: i128,
    pub total_stat: i128,
    pub manual_input: i128,
    pub adjusted_manual: i128,
    pub logout_stat_multiplier: f64,
    pub flat: f64,
    pub percent_bonus: f64,
    pub flat_scaled: f64,
    pub stat_multiplier: f64,
    pub percent_multiplier: f64,
    pub job_max_before_trunc: f64,
    pub manual_max_before_trunc: f64,
    pub job_max: i128,
    pub manual_max: i128,
    pub maximum: i128,
    pub current_percent: i32,
    pub current: i128,
    pub source: PoolSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct AspdStatus {
    pub base_right: i64,
    pub base_left: Option<i64>,
    pub stat_term: f64,
    pub shield_penalty: f64,
    pub base_aspd: f64,
    pub cat1_rate_input: f64,
    pub cat1_rate: f64,
    pub cat1_flat: f64,
    pub cat2_rate_input: f64,
    pub cat2_rate: f64,
    pub cat2_flat: f64,
    pub after_cat1: f64,
    pub after_cat2: f64,
    pub rounded: f64,
    pub capped_int: i128,
    pub attacks_per_second: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum AspdUnavailable {
    MissingJob,
    UnsupportedWeapon,
    UnsupportedDualWeapons,
    NonPositiveBase,
    NonPositiveDualBase,
    InvalidNumericInput,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct NoCastStatus {
    pub total_dex: i128,
    pub total_int: i128,
    pub int_part: i128,
    pub target: i128,
    pub score: i128,
    pub gap: i128,
    pub reached: bool,
    pub needed_dex: i128,
    pub needed_int: i128,
    pub excess: i128,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct CharacterStatus {
    pub hp: PoolStatus,
    pub sp: PoolStatus,
    pub aspd: Result<AspdStatus, AspdUnavailable>,
    pub no_cast: NoCastStatus,
}

fn trunc_int(value: f64) -> Result<i128, &'static str> {
    // Avoid Rust saturating casts at the finite numeric range boundary.
    if !value.is_finite() || value < i128::MIN as f64 || value >= -(i128::MIN as f64) {
        return Err("status numeric overflow");
    }
    Ok(value.trunc() as i128)
}

// Stage20 accumulates float terms left-to-right (not compensated sum, nor
// converting the exact final aggregate once). Preserve contribution order.
fn parameter(effects: &AggregatedEffects, id: u32, unit: AggregateUnit) -> f64 {
    effects
        .totals
        .iter()
        .filter(|bucket| {
            bucket.key.metric == Metric::Parameter(id)
                && bucket.key.unit == unit
                && bucket.key.target == ResolvedTarget::Global
                && bucket.key.direction == Direction::Neutral
        })
        .flat_map(|bucket| bucket.contributions.iter())
        .fold(0.0, |sum, term| sum + term.value.as_f64())
}

#[derive(Clone, Copy)]
struct PoolTerms {
    flat: f64,
    percent: f64,
}

fn calculate_pool(
    job_base: i64,
    base_stat: i128,
    total_stat: i128,
    input: PoolInput,
    logout: bool,
    terms: PoolTerms,
) -> Result<PoolStatus, &'static str> {
    let mut adjusted_manual = input.manual;
    let logout_multiplier = 1.0 + base_stat as f64 / 100.0;
    if logout && adjusted_manual > 0 && logout_multiplier > 0.0 {
        adjusted_manual = trunc_int((adjusted_manual as f64 / logout_multiplier).ceil())?;
    }
    let flat_scaled = terms.flat * (1.0 + terms.percent / 100.0);
    let stat_multiplier = (100.0 + total_stat as f64) / 100.0;
    let percent_multiplier = 1.0 + terms.percent / 100.0;
    let job_max_before_trunc = job_base as f64 * stat_multiplier * percent_multiplier + flat_scaled;
    let manual_max_before_trunc =
        adjusted_manual as f64 * stat_multiplier * percent_multiplier + flat_scaled;
    let job_max = trunc_int(job_max_before_trunc)?;
    let manual_max = trunc_int(manual_max_before_trunc)?;
    let maximum = if adjusted_manual > 0 {
        manual_max
    } else {
        job_max
    };
    let current_percent = input.current_percent.clamp(0, 100);
    let current = if maximum > 0 {
        // Python multiplies the two ints before converting true division.
        let scaled = maximum
            .checked_mul(i128::from(current_percent))
            .ok_or("current resource overflow")?;
        trunc_int(scaled as f64 / 100.0)?
    } else {
        0
    };
    let source = match (input.manual > 0, logout) {
        (false, _) => PoolSource::JobTable,
        (true, true) => PoolSource::ManualLogout,
        (true, false) => PoolSource::ManualBase,
    };
    Ok(PoolStatus {
        job_base,
        base_stat,
        total_stat,
        manual_input: input.manual,
        adjusted_manual,
        logout_stat_multiplier: logout_multiplier,
        flat: terms.flat,
        percent_bonus: terms.percent,
        flat_scaled,
        stat_multiplier,
        percent_multiplier,
        job_max_before_trunc,
        manual_max_before_trunc,
        job_max,
        manual_max,
        maximum,
        current_percent,
        current,
        source,
    })
}

fn rate_to_decimal(value: f64) -> f64 {
    // Frozen helper accepts 0.15 or 15, and leaves *all* negative values
    // unchanged. Do not silently reinterpret a negative rate as a percent.
    if value > 1.0 {
        value / 100.0
    } else {
        value
    }
}

/// Decimal(str(float)).quantize(0.001, ROUND_HALF_UP), not a binary
/// multiply-and-round or bankers' rounding at the 0.0005 boundary.
fn round_half_up_3(value: f64) -> Option<f64> {
    if !value.is_finite() {
        return None;
    }
    let text = value.abs().to_string();
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let whole = whole.parse::<u128>().ok()?;
    let mut milli = 0u128;
    let mut digits = fraction.bytes();
    for _ in 0..3 {
        milli = milli * 10 + u128::from(digits.next().unwrap_or(b'0') - b'0');
    }
    if digits.next().is_some_and(|digit| digit >= b'5') {
        milli += 1;
    }
    let scaled = whole.checked_mul(1000)?.checked_add(milli)?;
    Some((scaled as f64 / 1000.0).copysign(value))
}

#[derive(Clone, Copy)]
struct AspdTerms {
    cat1_rate: f64,
    cat1_flat: f64,
    cat2_rate: f64,
    cat2_flat: f64,
}

fn calculate_aspd(
    catalog: &JobStatusCatalog,
    job_id: u32,
    hands: Hands,
    agi: i128,
    dex: i128,
    terms: AspdTerms,
) -> Result<AspdStatus, AspdUnavailable> {
    use AspdUnavailable::*;
    let job = catalog
        .0
        .get(&job_id)
        .filter(|job| !job.weapon_aspd.is_empty())
        .ok_or(MissingJob)?;
    let table = &job.weapon_aspd;
    let agi = agi as f64;
    let dex = dex as f64;
    let (base_right, base_left, stat_term, shield_penalty, base_aspd) =
        if let OffHand::Weapon(left) = hands.left {
            let right = *table.get(&hands.right).ok_or(UnsupportedDualWeapons)?;
            let left = *table.get(&left).ok_or(UnsupportedDualWeapons)?;
            if right <= 0 || left <= 0 {
                return Err(NonPositiveDualBase);
            }
            let term = (agi * 10.01 + dex * 11.0 / 60.0).sqrt() * 1.04518;
            let base = right as f64 + (left as f64 - 194.0) / 4.0 + term;
            (right, Some(left), term, 0.0, base)
        } else {
            let right = *table.get(&hands.right).ok_or(UnsupportedWeapon)?;
            if right <= 0 {
                return Err(NonPositiveBase);
            }
            let mut term = (agi * 10.09 + dex * 11.0 / 60.0).sqrt();
            if right >= 145 {
                term *= 1.0 - (right as f64 - 144.0) / 50.0;
            }
            let shield = if hands.left == OffHand::Shield {
                table.get(&50).copied().unwrap_or(0) as f64
            } else {
                0.0
            };
            (right, None, term, shield, right as f64 + term + shield)
        };
    let cat1_rate = rate_to_decimal(terms.cat1_rate);
    let cat2_rate = rate_to_decimal(terms.cat2_rate);
    let after_cat1 = 200.0 - (200.0 - base_aspd) * (1.0 - cat1_rate) + terms.cat1_flat;
    let after_cat2 = 195.0 - (195.0 - after_cat1) * (1.0 - cat2_rate) + terms.cat2_flat;
    let rounded = round_half_up_3(after_cat2).ok_or(InvalidNumericInput)?;
    let capped_int = trunc_int(rounded)
        .map_err(|_| InvalidNumericInput)?
        .min(193);
    let attacks_per_second = 50.0 / (200.0 - capped_int as f64);
    Ok(AspdStatus {
        base_right,
        base_left,
        stat_term,
        shield_penalty,
        base_aspd,
        cat1_rate_input: terms.cat1_rate,
        cat1_rate,
        cat1_flat: terms.cat1_flat,
        cat2_rate_input: terms.cat2_rate,
        cat2_rate,
        cat2_flat: terms.cat2_flat,
        after_cat1,
        after_cat2,
        rounded,
        capped_int,
        attacks_per_second,
    })
}

fn no_cast(stats: &StatBreakdown) -> Result<NoCastStatus, &'static str> {
    let dex = stats.total.get(Stat::Dex);
    let int = stats.total.get(Stat::Int);
    let int_part = trunc_int(int as f64 / 2.0)?;
    let score = dex.checked_add(int_part).ok_or("no-cast score overflow")?;
    let gap = 265i128.checked_sub(score).ok_or("no-cast gap overflow")?;
    let needed_dex = gap.max(0);
    Ok(NoCastStatus {
        total_dex: dex,
        total_int: int,
        int_part,
        target: 265,
        score,
        gap,
        reached: gap <= 0,
        needed_dex,
        needed_int: needed_dex.checked_mul(2).ok_or("no-cast overflow")?,
        excess: if gap < 0 {
            gap.checked_neg().ok_or("no-cast overflow")?
        } else {
            0
        },
    })
}

/// Calculate from the caller's current stat breakdown and aggregate. It does
/// not mutate Context, reload data, or infer skill buffs/notes are finished.
pub fn calculate_status(
    catalog: &JobStatusCatalog,
    inputs: StatusInputs,
    hands: Hands,
    stats: &StatBreakdown,
    effects: &AggregatedEffects,
) -> Result<CharacterStatus, &'static str> {
    use AggregateUnit::{Flat, Percent};
    let param = |id, unit| parameter(effects, id, unit);
    let (hp, sp) = catalog.base_pools(inputs.job_id, inputs.base_level);
    Ok(CharacterStatus {
        hp: calculate_pool(
            hp,
            stats.base.get(Stat::Vit),
            stats.total.get(Stat::Vit),
            inputs.hp,
            inputs.use_logout_values,
            PoolTerms {
                flat: param(109, Flat),
                percent: param(111, Percent),
            },
        )?,
        sp: calculate_pool(
            sp,
            stats.base.get(Stat::Int),
            stats.total.get(Stat::Int),
            inputs.sp,
            inputs.use_logout_values,
            PoolTerms {
                flat: param(110, Flat),
                percent: param(112, Percent),
            },
        )?,
        aspd: calculate_aspd(
            catalog,
            inputs.job_id,
            hands,
            stats.total.get(Stat::Agi),
            stats.total.get(Stat::Dex),
            AspdTerms {
                cat1_rate: -param(301, Percent),
                cat1_flat: param(302, Flat),
                cat2_rate: -param(167, Percent),
                cat2_flat: param(54, Flat),
            },
        ),
        no_cast: no_cast(stats)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_half_up_boundaries() {
        for (value, expected) in [
            (180.1235, 180.124),
            (180.1225, 180.123),
            (-180.1235, -180.124),
            (180.12349999999998, 180.123),
            (0.0005, 0.001),
            (9.9995, 10.0),
        ] {
            assert_eq!(round_half_up_3(value), Some(expected));
        }
        assert_eq!(round_half_up_3(f64::NAN), None);
    }
}
