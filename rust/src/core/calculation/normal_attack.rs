//! Independent normal-attack expectation. A normal attack is not a fake
//! skill, and per-event damage does not assume the old skill pipeline.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttackDamageRange {
    pub min: i64,
    pub max: i64,
}
impl AttackDamageRange {
    fn mean(self) -> Option<f64> {
        (self.min >= 0 && self.max >= self.min).then_some((self.min as f64 + self.max as f64) / 2.0)
    }
}

/// Mutually exclusive attack outcomes, e.g. single, double, triple.
/// Damage ranges are per landed hit; use separate events where hits differ.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct NormalAttackEvent {
    pub probability_percent: f64,
    pub hits: u16,
    pub ordinary: AttackDamageRange,
    pub critical: AttackDamageRange,
    pub hit_percent: f64,
    pub critical_percent: f64,
}

/// Joint probabilities for an actual event, not probabilities conditional
/// on having already landed the attack. All values are percentage points.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct NormalAttackEventExpectation {
    pub hits: u16,
    pub event_percent: f64,
    pub ordinary_percent: f64,
    pub critical_percent: f64,
    pub miss_percent: f64,
    pub ordinary_damage: AttackDamageRange,
    pub critical_damage: AttackDamageRange,
    pub weighted_expected_damage: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NormalAttackExpectation {
    pub attacks_per_second: f64,
    pub event_expected_damage: Vec<f64>,
    pub events: Vec<NormalAttackEventExpectation>,
    pub expected_damage_per_attack: f64,
    pub expected_dps: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NormalAttackUnavailable {
    InvalidEvent,
    InvalidProbabilitySum,
    InvalidAttackSpeed,
    MissingDamageRange,
    MissingAccuracy,
}

/// Critical hits bypass flee; hit probability applies only to the ordinary
/// branch. No intermediate display rounding of expected values.
pub fn calculate_normal_attack_expectation(
    events: &[NormalAttackEvent],
    attacks_per_second: f64,
) -> Result<NormalAttackExpectation, NormalAttackUnavailable> {
    use NormalAttackUnavailable as E;
    if !attacks_per_second.is_finite() || attacks_per_second <= 0.0 {
        return Err(E::InvalidAttackSpeed);
    }
    let mut sum = 0.0;
    let mut event_expected_damage = Vec::with_capacity(events.len());
    let mut breakdown = Vec::with_capacity(events.len());
    for event in events {
        if event.hits == 0
            || ![
                event.probability_percent,
                event.hit_percent,
                event.critical_percent,
            ]
            .iter()
            .all(|v| (0.0..=100.0).contains(v))
        {
            return Err(E::InvalidEvent);
        }
        let ordinary = event.ordinary.mean().ok_or(E::InvalidEvent)?;
        let critical = event.critical.mean().ok_or(E::InvalidEvent)?;
        let crit = event.critical_percent / 100.0;
        let hit = event.hit_percent / 100.0;
        sum += event.probability_percent;
        let ordinary_percent = event.probability_percent * hit * (1.0 - crit);
        let critical_percent = event.probability_percent * crit;
        let miss_percent = event.probability_percent * (1.0 - hit) * (1.0 - crit);
        let weighted_expected_damage = f64::from(event.hits)
            * (ordinary * ordinary_percent + critical * critical_percent)
            / 100.0;
        event_expected_damage.push(weighted_expected_damage);
        breakdown.push(NormalAttackEventExpectation {
            hits: event.hits,
            event_percent: event.probability_percent,
            ordinary_percent,
            critical_percent,
            miss_percent,
            ordinary_damage: event.ordinary,
            critical_damage: event.critical,
            weighted_expected_damage,
        });
    }
    if (sum - 100.0).abs() > 1e-8 {
        return Err(E::InvalidProbabilitySum);
    }
    let expected_damage_per_attack = event_expected_damage.iter().sum::<f64>();
    let expected_dps = expected_damage_per_attack * attacks_per_second;
    if !expected_dps.is_finite() {
        return Err(E::InvalidEvent);
    }
    Ok(NormalAttackExpectation {
        attacks_per_second,
        event_expected_damage,
        events: breakdown,
        expected_damage_per_attack,
        expected_dps,
    })
}

/// Independently verified per-hit normal damage range. No selected damage
/// skill is substituted for this source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalDamagePair {
    pub ordinary: AttackDamageRange,
    pub critical: AttackDamageRange,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalAttackDamageRanges {
    pub single: NormalDamagePair,
    pub double: Option<NormalDamagePair>,
}

impl crate::combat::CombatCalculation {
    /// Evaluate the standard single/double-attack outcome model using this
    /// request's accuracy, target-adjusted CRI and actual ASPD. More complex
    /// multi-hit distributions can call calculate_normal_attack_expectation
    /// with their verified event ranges. No UI calculation is required.
    pub fn normal_attack_expectation(
        &self,
        ranges: Option<NormalAttackDamageRanges>,
    ) -> Result<NormalAttackExpectation, NormalAttackUnavailable> {
        use NormalAttackUnavailable as E;
        let ranges = ranges.ok_or(E::MissingDamageRange)?;
        let critical_percent = self
            .critical_probability
            .as_ref()
            .map_err(|_| E::MissingAccuracy)?
            .current_percent;
        let hit = self
            .normal_hit
            .as_ref()
            .map_err(|_| E::MissingAccuracy)?
            .final_percent;
        let aspd = self
            .character
            .status
            .aspd
            .as_ref()
            .map_err(|_| E::InvalidAttackSpeed)?;
        // ROCalculator's current Double Attack rule: 7% per learned/granted level.
        let double_probability = f64::from(self.accuracy.double_attack_level) * 7.0;
        let mut events = vec![NormalAttackEvent {
            probability_percent: 100.0 - double_probability,
            hits: 1,
            ordinary: ranges.single.ordinary,
            critical: ranges.single.critical,
            hit_percent: hit,
            critical_percent,
        }];
        if double_probability > 0.0 {
            let double = ranges.double.ok_or(E::MissingDamageRange)?;
            events.push(NormalAttackEvent {
                probability_percent: double_probability,
                hits: 2,
                ordinary: double.ordinary,
                critical: double.critical,
                hit_percent: self
                    .double_hit
                    .as_ref()
                    .map_err(|_| E::MissingAccuracy)?
                    .final_percent,
                critical_percent,
            });
        }
        calculate_normal_attack_expectation(&events, aspd.attacks_per_second)
    }
}
