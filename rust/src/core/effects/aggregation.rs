//! Ordered, ID-based effect aggregation. Formula consumers must choose their
//! own operation order; presentation rounding never changes these values.
use crate::effects::{Direction, Flag, Metric, Unit};
use crate::execute::{EvaluatedAction, Event, Report, ResolvedModifier, ResolvedTarget};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AggregateUnit {
    Flat,
    Percent,
    Milliseconds,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize)]
pub struct EffectKey {
    pub metric: Metric,
    pub target: ResolvedTarget,
    pub direction: Direction,
    pub unit: AggregateUnit,
}

/// Values are exact integers or tenths in the canonical unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Exact {
    #[serde(serialize_with = "serialize_numerator")]
    numerator: i128,
    divisor: u32,
}

fn serialize_numerator<S: serde::Serializer>(
    value: &i128,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_str(value)
}
impl Exact {
    fn new(numerator: i128, divisor: u32) -> Self {
        if numerator % i128::from(divisor) == 0 {
            Self {
                numerator: numerator / i128::from(divisor),
                divisor: 1,
            }
        } else {
            Self { numerator, divisor }
        }
    }

    pub fn numerator(self) -> i128 {
        self.numerator
    }

    pub fn divisor(self) -> u32 {
        self.divisor
    }

    pub fn as_f64(self) -> f64 {
        self.numerator as f64 / f64::from(self.divisor)
    }

    fn align(self, other: Self) -> Result<(i128, i128, u32), &'static str> {
        let divisor = self.divisor.max(other.divisor);
        let scale = |value: Self| {
            value
                .numerator
                .checked_mul(i128::from(divisor / value.divisor))
                .ok_or("effect alignment overflow")
        };
        Ok((scale(self)?, scale(other)?, divisor))
    }

    fn add(self, other: Self) -> Result<Self, &'static str> {
        let (left, right, divisor) = self.align(other)?;
        Ok(Self::new(
            left.checked_add(right).ok_or("effect sum overflow")?,
            divisor,
        ))
    }

    /// Exact canonical-unit difference. A representability failure is
    /// explicit; never convert to f64 to perform the subtraction.
    pub fn checked_sub(self, other: Self) -> Result<Self, &'static str> {
        let (left, right, divisor) = self.align(other)?;
        Ok(Self::new(
            left.checked_sub(right)
                .ok_or("effect difference overflow")?,
            divisor,
        ))
    }

    fn minimum(self, other: Self) -> Result<Self, &'static str> {
        let (left, right, _) = self.align(other)?;
        Ok(if left <= right { self } else { other })
    }
}

fn normalize(modifier: &ResolvedModifier) -> Result<(EffectKey, Exact), &'static str> {
    let (unit, divisor) = match (modifier.unit, modifier.divisor) {
        (Unit::Flat | Unit::TenthsFloor, 1) => (AggregateUnit::Flat, 1),
        (Unit::TenthsExact, 10) => (AggregateUnit::Flat, 10),
        (Unit::Percent, 1) => (AggregateUnit::Percent, 1),
        (Unit::Permille, 1) => (AggregateUnit::Percent, 10),
        (Unit::Milliseconds, 1) => (AggregateUnit::Milliseconds, 1),
        _ => return Err("invalid or unreviewed effect unit"),
    };
    Ok((
        EffectKey {
            metric: modifier.metric,
            target: modifier.target.clone(),
            direction: modifier.direction,
            unit,
        },
        Exact::new(modifier.numerator, divisor),
    ))
}

/// The input program index distinguishes separate executions even when the
/// item ID and line number coincide (e.g. duplicate cards).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contribution {
    pub program: usize,
    pub event: Event,
    pub value: Exact,
}

#[derive(Debug)]
pub struct EffectTotal {
    pub key: EffectKey,
    pub exact: Exact,
    pub contributions: Vec<Contribution>,
}

impl EffectTotal {
    /// Legacy timing inputs are in seconds, not milliseconds. The frozen
    /// parser combines cooldowns within each script, then formats to .2f
    /// before the values enter timing calculations. Keep that boundary.
    /// Ordinary fixed cast amounts enter as .3f seconds individually.
    pub fn timing_seconds(&self) -> Result<Vec<f64>, &'static str> {
        if self.key.unit != AggregateUnit::Milliseconds {
            return Err("effect is not a time amount");
        }
        if self.key.metric != Metric::SkillCooldown {
            return Ok(self
                .contributions
                .iter()
                .map(|entry| entry.value.as_f64() / 1000.0)
                .collect());
        }
        let mut groups: Vec<(usize, Exact)> = Vec::new();
        for entry in &self.contributions {
            match groups.last_mut() {
                Some((program, total)) if *program == entry.program => {
                    *total = total.add(entry.value)?;
                }
                _ => groups.push((entry.program, entry.value)),
            }
        }
        groups
            .into_iter()
            .map(|(_, value)| {
                format!("{:.2}", value.as_f64() / 1000.0)
                    .parse::<f64>()
                    .map_err(|_| "invalid cooldown conversion")
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtherEffect {
    pub program: usize,
    pub event: Event,
}

#[derive(Debug, Default)]
pub struct AggregatedEffects {
    /// First-seen key order, plus source order within every bucket.
    pub totals: Vec<EffectTotal>,
    pub flags: HashSet<Flag>,
    pub granted_skills: HashMap<u32, i128>,
    pub used_skills: HashSet<u32>,
    /// Preserve flags, skill operations, drains and statuses as events.
    /// No probability or duration combination rule is assumed.
    pub other: Vec<OtherEffect>,
}

/// One report per script execution, in caller-defined equipment/trigger order.
/// Reject incomplete evaluation rather than silently aggregating a subset.
pub fn aggregate(reports: &[Report]) -> Result<AggregatedEffects, String> {
    aggregate_reports(reports.iter())
}

/// Preserve phase/occurrence order without copying reports.
pub fn aggregate_reports<'a>(
    reports: impl IntoIterator<Item = &'a Report>,
) -> Result<AggregatedEffects, String> {
    let mut result = AggregatedEffects::default();
    let mut indices: HashMap<EffectKey, usize> = HashMap::new();
    for (program, report) in reports.into_iter().enumerate() {
        if let Some(diagnostic) = report.diagnostics.first() {
            return Err(format!(
                "program {program}, origin {:?}, line {}: {}",
                diagnostic.source.origin, diagnostic.source.line, diagnostic.error
            ));
        }
        for event in &report.events {
            if let EvaluatedAction::Modify(modifier) = &event.action {
                let (key, value) = normalize(modifier)?;
                let contribution = Contribution {
                    program,
                    event: event.clone(),
                    value,
                };
                if let Some(&index) = indices.get(&key) {
                    let bucket = &mut result.totals[index];
                    bucket.exact =
                        if key.metric == Metric::FixedCast && key.unit == AggregateUnit::Percent {
                            bucket.exact.minimum(value)?
                        } else {
                            bucket.exact.add(value)?
                        };
                    bucket.contributions.push(contribution);
                } else {
                    indices.insert(key.clone(), result.totals.len());
                    result.totals.push(EffectTotal {
                        key,
                        exact: value,
                        contributions: vec![contribution],
                    });
                }
                continue;
            }
            match &event.action {
                EvaluatedAction::Flag(flag) => {
                    result.flags.insert(*flag);
                    if let Some(skill) = flag.used_skill() {
                        result.used_skills.insert(skill);
                    }
                }
                EvaluatedAction::GrantSkill { skill, level } => {
                    let slot = result.granted_skills.entry(*skill).or_insert(*level);
                    *slot = (*slot).max(*level);
                }
                EvaluatedAction::UseSkill(skill) => {
                    result.used_skills.insert(*skill);
                }
                EvaluatedAction::SetTemporary { .. } => continue,
                EvaluatedAction::Drain { .. } | EvaluatedAction::Status { .. } => {}
                EvaluatedAction::Modify(_) => unreachable!(),
            }
            result.other.push(OtherEffect {
                program,
                event: event.clone(),
            });
        }
    }
    Ok(result)
}

/// Ordered compensated sum used by the frozen Python 3.12 formula stages.
pub(crate) fn sum_python(values: impl IntoIterator<Item = f64>) -> f64 {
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

impl AggregatedEffects {
    /// Numeric contribution sum, matching frozen formula bucket ingress.
    /// Unlike exact aggregation this preserves the original f64 conversion
    /// and summation order within each bucket.
    pub(crate) fn formula_sum(
        &self,
        metric: Metric,
        target: ResolvedTarget,
        direction: Direction,
        unit: AggregateUnit,
    ) -> f64 {
        self.totals
            .iter()
            .find(|bucket| {
                bucket.key.metric == metric
                    && bucket.key.target == target
                    && bucket.key.direction == direction
                    && bucket.key.unit == unit
            })
            .map_or(0.0, |bucket| {
                sum_python(
                    bucket
                        .contributions
                        .iter()
                        .map(|entry| entry.value.as_f64()),
                )
            })
    }
}
