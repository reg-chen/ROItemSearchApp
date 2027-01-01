//! Structured comparison of already-calculated outputs; no formulas,
//! localization or persistence. Integer damage stays integral through
//! subtraction. Only the relative percentage is a floating approximation.
use crate::{
    attack::AttackBase,
    combat::{CombatCalculation, SkillCalculation, TimingUnavailable},
    damage::{AttackKind, DamageSegment, DamageStep, Lane, Operation, SkillSegmentInput, Stage},
    skill_rules::{FormulaSource, PlannedSegment, SegmentLabel},
    stats::{Stat, StatVector},
    timing::SkillTiming,
    SkillId,
};
use serde::{Serialize, Serializer};

/// Numeric source semantics are preserved. Integer values are serialized as
/// decimal strings so JSON/JS consumers cannot lose precision above 2^53.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DeltaAmount {
    Integer(i128),
    Decimal(f64),
    /// Nonfinite difference cannot be represented.
    Unavailable,
}
impl Serialize for DeltaAmount {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match *self {
            Self::Integer(value) => serializer.collect_str(&value),
            Self::Decimal(value) => serializer.serialize_f64(value),
            Self::Unavailable => serializer.serialize_none(),
        }
    }
}
impl DeltaAmount {
    pub fn integer(self) -> Option<i128> {
        match self {
            Self::Integer(value) => Some(value),
            Self::Decimal(_) | Self::Unavailable => None,
        }
    }
}

/// Why a relative percentage is absent is distinct from the absolute delta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RelativeStatus {
    Available,
    ZeroBaseline,
    NotApplicable,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct NumericDelta {
    pub absolute: DeltaAmount,
    pub relative_percent: Option<f64>,
    pub relative_status: RelativeStatus,
}
impl NumericDelta {
    pub fn between_integer(base: i64, current: i64) -> Self {
        // Every possible difference of two i64s fits i128, including opposite
        // signed extremes. Never first convert either operand to f64.
        let absolute = i128::from(current) - i128::from(base);
        Self {
            absolute: DeltaAmount::Integer(absolute),
            relative_percent: if base == 0 {
                None
            } else {
                Some(absolute as f64 / base as f64 * 100.0)
            },
            relative_status: if base == 0 {
                RelativeStatus::ZeroBaseline
            } else {
                RelativeStatus::Available
            },
        }
    }
    pub fn between_decimal(base: f64, current: f64) -> Self {
        let difference = current - base;
        Self {
            absolute: if difference.is_finite() {
                DeltaAmount::Decimal(difference)
            } else {
                DeltaAmount::Unavailable
            },
            relative_percent: None,
            relative_status: RelativeStatus::NotApplicable,
        }
    }
}

fn serialize_integer<T: std::fmt::Display, S: Serializer>(
    value: &T,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_str(value)
}
fn serialize_optional_integer<S: Serializer>(
    value: &Option<i128>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    value
        .as_ref()
        .map(ToString::to_string)
        .serialize(serializer)
}
fn serialize_stat_deltas<S: Serializer>(
    values: &[Option<i128>; 12],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    values
        .map(|value| value.map(|v| v.to_string()))
        .serialize(serializer)
}
fn serialize_skill_id<S: Serializer>(id: &SkillId, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(&crate::core::calculation::diagnostics::skill_id(id))
}
fn serialize_skill_pair<S: Serializer>(
    value: &Option<(SkillId, u16)>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    value
        .as_ref()
        .map(|(id, level)| (crate::core::calculation::diagnostics::skill_id(id), *level))
        .serialize(serializer)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct DamageRange {
    #[serde(serialize_with = "serialize_integer")]
    pub minimum: i64,
    #[serde(serialize_with = "serialize_integer")]
    pub maximum: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Compared<T> {
    pub baseline: T,
    pub current: T,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct SegmentKey {
    pub label: SegmentLabel,
    pub round: u32,
    /// Zero-based occurrence among equal label/round pairs.
    pub occurrence: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct StageKey {
    pub attack_kind: AttackKind,
    pub stage: Stage,
    pub operation: Operation,
    /// Zero-based occurrence among equal stage/operation pairs in a segment.
    pub occurrence: usize,
}
#[derive(Clone, Copy, Debug, Serialize)]
pub struct SegmentSide {
    pub input: SkillSegmentInput,
    pub source: FormulaSource,
    #[serde(serialize_with = "serialize_integer")]
    pub skill_result: i64,
    pub per_hit: DamageRange,
    pub total: DamageRange,
    pub hits: u32,
}
impl SegmentSide {
    fn new(plan: &PlannedSegment, evaluated: &DamageSegment) -> Self {
        Self {
            input: plan.input,
            source: plan.source,
            skill_result: evaluated.skill_result,
            per_hit: DamageRange {
                minimum: evaluated.damage_by_hit_min,
                maximum: evaluated.damage_by_hit,
            },
            total: DamageRange {
                minimum: evaluated.total_damage_min,
                maximum: evaluated.total_damage,
            },
            hits: evaluated.times,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct LaneDelta {
    pub before: NumericDelta,
    pub bonus: NumericDelta,
    pub unrounded: NumericDelta,
    pub after: NumericDelta,
}
impl LaneDelta {
    fn between(a: Lane, b: Lane) -> Self {
        Self {
            before: NumericDelta::between_decimal(a.before, b.before),
            bonus: NumericDelta::between_decimal(a.bonus, b.bonus),
            unrounded: NumericDelta::between_decimal(a.unrounded, b.unrounded),
            after: NumericDelta::between_decimal(a.after, b.after),
        }
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct StageComparison {
    pub key: StageKey,
    pub baseline: Option<DamageStep>,
    pub current: Option<DamageStep>,
    pub maximum: Option<LaneDelta>,
    pub minimum: Option<LaneDelta>,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct RangeDelta {
    pub minimum: NumericDelta,
    pub maximum: NumericDelta,
}
impl RangeDelta {
    fn between(a: DamageRange, b: DamageRange) -> Self {
        Self {
            minimum: NumericDelta::between_integer(a.minimum, b.minimum),
            maximum: NumericDelta::between_integer(a.maximum, b.maximum),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct SegmentComparison {
    pub key: SegmentKey,
    pub baseline: Option<SegmentSide>,
    pub current: Option<SegmentSide>,
    pub per_hit: Option<RangeDelta>,
    pub total: Option<RangeDelta>,
    pub skill_result: Option<NumericDelta>,
    pub hits: Option<NumericDelta>,
    pub stages: Vec<StageComparison>,
}

/// Pair stable structural keys, preserving first-seen order. Occurrence
/// counts are explicit; repeated stages or split-combo rows never collapse.
fn union<K: Copy + Eq, A: Copy>(
    baseline: Vec<(K, A)>,
    current: Vec<(K, A)>,
) -> Vec<(K, Option<A>, Option<A>)> {
    let mut rows: Vec<_> = baseline
        .into_iter()
        .map(|(key, a)| (key, Some(a), None))
        .collect();
    for (key, b) in current {
        if let Some(row) = rows.iter_mut().find(|row| row.0 == key) {
            row.2 = Some(b);
        } else {
            rows.push((key, None, Some(b)));
        }
    }
    rows
}
fn stage_keys(steps: &[DamageStep], attack_kind: AttackKind) -> Vec<(StageKey, DamageStep)> {
    let mut rows: Vec<(StageKey, DamageStep)> = Vec::new();
    for &step in steps {
        let occurrence = rows
            .iter()
            .filter(|(key, _)| key.stage == step.stage && key.operation == step.operation)
            .count();
        rows.push((
            StageKey {
                attack_kind,
                stage: step.stage,
                operation: step.operation,
                occurrence,
            },
            step,
        ));
    }
    rows
}
fn stages(
    a: Option<(&[DamageStep], AttackKind)>,
    b: Option<(&[DamageStep], AttackKind)>,
) -> Vec<StageComparison> {
    let keys = |side: Option<(&[DamageStep], AttackKind)>| {
        side.map_or_else(Vec::new, |(steps, kind)| stage_keys(steps, kind))
    };
    union(keys(a), keys(b))
        .into_iter()
        .map(|(key, baseline, current)| {
            let pair = baseline.zip(current);
            StageComparison {
                key,
                baseline,
                current,
                maximum: pair.map(|(a, b)| LaneDelta::between(a.max, b.max)),
                minimum: pair
                    .and_then(|(a, b)| a.min.zip(b.min))
                    .map(|(a, b)| LaneDelta::between(a, b)),
            }
        })
        .collect()
}

fn segment_keys(skill: &SkillCalculation) -> Vec<(SegmentKey, (&PlannedSegment, &DamageSegment))> {
    let mut rows: Vec<(SegmentKey, (&PlannedSegment, &DamageSegment))> = Vec::new();
    // SkillPlan::calculate constructs one raw segment per plan segment.
    // No display_indices here: split-combo repetitions remain visible.
    for (plan, result) in skill.plan.segments.iter().zip(&skill.damage.raw_segments) {
        let occurrence = rows
            .iter()
            .filter(|(key, _)| key.label == plan.label && key.round == plan.round)
            .count();
        rows.push((
            SegmentKey {
                label: plan.label,
                round: plan.round,
                occurrence,
            },
            (plan, result),
        ));
    }
    rows
}

#[derive(Debug, Serialize)]
pub struct DamageDelta {
    pub selection_index: usize,
    #[serde(serialize_with = "serialize_skill_id")]
    pub baseline_skill: SkillId,
    pub baseline_level: u16,
    #[serde(serialize_with = "serialize_skill_id")]
    pub current_skill: SkillId,
    pub current_level: u16,
    pub totals: Compared<DamageRange>,
    pub minimum: NumericDelta,
    pub maximum: NumericDelta,
    pub attack: Compared<AttackBase>,
    pub timing: Compared<Result<SkillTiming, TimingUnavailable>>,
    pub segments: Vec<SegmentComparison>,
}
impl DamageDelta {
    pub fn between(selection_index: usize, a: &SkillCalculation, b: &SkillCalculation) -> Self {
        let baseline = DamageRange {
            minimum: a.damage.total_damage_min,
            maximum: a.damage.total_damage,
        };
        let current = DamageRange {
            minimum: b.damage.total_damage_min,
            maximum: b.damage.total_damage,
        };
        let segments = union(segment_keys(a), segment_keys(b))
            .into_iter()
            .map(|(key, left, right)| {
                let baseline = left.map(|(p, d)| SegmentSide::new(p, d));
                let current = right.map(|(p, d)| SegmentSide::new(p, d));
                let pair = baseline.zip(current);
                SegmentComparison {
                    key,
                    baseline,
                    current,
                    per_hit: pair.map(|(a, b)| RangeDelta::between(a.per_hit, b.per_hit)),
                    total: pair.map(|(a, b)| RangeDelta::between(a.total, b.total)),
                    skill_result: pair.map(|(a, b)| {
                        NumericDelta::between_integer(a.skill_result, b.skill_result)
                    }),
                    hits: pair.map(|(a, b)| {
                        NumericDelta::between_integer(i64::from(a.hits), i64::from(b.hits))
                    }),
                    stages: stages(
                        left.map(|(p, d)| (d.steps.as_slice(), p.input.kind)),
                        right.map(|(p, d)| (d.steps.as_slice(), p.input.kind)),
                    ),
                }
            })
            .collect();
        Self {
            selection_index,
            baseline_skill: a.id.clone(),
            baseline_level: a.level,
            current_skill: b.id.clone(),
            current_level: b.level,
            totals: Compared { baseline, current },
            minimum: NumericDelta::between_integer(baseline.minimum, current.minimum),
            maximum: NumericDelta::between_integer(baseline.maximum, current.maximum),
            attack: Compared {
                baseline: a.attack,
                current: b.attack,
            },
            timing: Compared {
                baseline: a.timing.clone(),
                current: b.timing.clone(),
            },
            segments,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct UnpairedSkill {
    pub selection_index: usize,
    #[serde(serialize_with = "serialize_skill_pair")]
    pub baseline: Option<(SkillId, u16)>,
    #[serde(serialize_with = "serialize_skill_pair")]
    pub current: Option<(SkillId, u16)>,
}

#[derive(Debug, Serialize)]
pub struct CombatComparison {
    #[serde(serialize_with = "serialize_stat_deltas")]
    pub stats: [Option<i128>; 12],
    #[serde(serialize_with = "serialize_optional_integer")]
    pub hp: Option<i128>,
    #[serde(serialize_with = "serialize_optional_integer")]
    pub sp: Option<i128>,
    pub aspd: Option<NumericDelta>,
    /// Damage rows follow explicit skill selection order (or each project's
    /// own single selected skill). Skill IDs remain attached to both sides.
    pub damage: Vec<DamageDelta>,
    /// When saved selections differ in count, preserve their identities
    /// explicitly instead of dropping unpaired rows or fabricating zero.
    pub unpaired_damage: Vec<UnpairedSkill>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct IncompleteComparison {
    pub baseline_incomplete: bool,
    pub current_incomplete: bool,
}
impl CombatComparison {
    pub fn between(
        base: &CombatCalculation,
        current: &CombatCalculation,
    ) -> Result<Self, IncompleteComparison> {
        let baseline_incomplete = !base.complete();
        let current_incomplete = !current.complete();
        if baseline_incomplete || current_incomplete {
            return Err(IncompleteComparison {
                baseline_incomplete,
                current_incomplete,
            });
        }
        let a = &base.character;
        let b = &current.character;
        let a_stats: StatVector = a.effects.character.final_stats.total;
        let b_stats: StatVector = b.effects.character.final_stats.total;
        Ok(Self {
            stats: Stat::ALL.map(|s| b_stats.get(s).checked_sub(a_stats.get(s))),
            hp: b.status.hp.maximum.checked_sub(a.status.hp.maximum),
            sp: b.status.sp.maximum.checked_sub(a.status.sp.maximum),
            aspd: a
                .status
                .aspd
                .as_ref()
                .ok()
                .zip(b.status.aspd.as_ref().ok())
                .map(|(a, b)| NumericDelta::between_decimal(a.rounded, b.rounded)),
            damage: base
                .skills
                .iter()
                .zip(&current.skills)
                .enumerate()
                .map(|(index, (a, b))| DamageDelta::between(index, a, b))
                .collect(),
            unpaired_damage: {
                let a = &base.skills;
                let b = &current.skills;
                (a.len().min(b.len())..a.len().max(b.len()))
                    .map(|selection_index| UnpairedSkill {
                        selection_index,
                        baseline: a.get(selection_index).map(|s| (s.id.clone(), s.level)),
                        current: b.get(selection_index).map(|s| (s.id.clone(), s.level)),
                    })
                    .collect()
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn integer_deltas_do_not_round_or_overflow() {
        let above_safe = (1_i64 << 53) + 1;
        let diff = NumericDelta::between_integer(above_safe, above_safe + 1);
        assert_eq!(diff.absolute, DeltaAmount::Integer(1));
        assert!(diff.relative_percent.unwrap() > 0.0);
        let extreme = NumericDelta::between_integer(i64::MIN, i64::MAX);
        assert_eq!(extreme.absolute, DeltaAmount::Integer(i128::from(u64::MAX)));
        assert_eq!(
            serde_json::to_value(extreme).unwrap()["absolute"],
            u64::MAX.to_string()
        );
        let zero = NumericDelta::between_integer(0, 0);
        assert_eq!(zero.absolute, DeltaAmount::Integer(0));
        assert_eq!(zero.relative_status, RelativeStatus::ZeroBaseline);
        assert_eq!(zero.relative_percent, None);
        assert_eq!(
            NumericDelta::between_integer(3, 0).relative_percent,
            Some(-100.0)
        );
    }
    #[test]
    fn stages_match_operation_and_occurrence_not_position() {
        let step = |stage, operation, after| DamageStep {
            stage,
            operation,
            max: Lane {
                before: 0.0,
                bonus: 0.0,
                unrounded: after,
                after,
            },
            min: None,
        };
        let a = [
            step(Stage::Race, Operation::AddPercent, 1.0),
            step(Stage::Race, Operation::AddPercent, 2.0),
            step(Stage::Size, Operation::Raw, 1.0),
        ];
        let b = [
            step(Stage::Size, Operation::Percent, 3.0),
            step(Stage::Race, Operation::AddPercent, 4.0),
            step(Stage::Race, Operation::AddPercent, 6.0),
        ];
        let rows = stages(
            Some((&a, AttackKind::Physical)),
            Some((&b, AttackKind::Physical)),
        );
        assert_eq!(
            stages(
                Some((&a, AttackKind::Physical)),
                Some((&b, AttackKind::Magic))
            )
            .len(),
            6
        );
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[1].key.occurrence, 1);
        assert_eq!(
            rows[1].maximum.unwrap().after.absolute,
            DeltaAmount::Decimal(4.0)
        );
        assert!(rows[2].current.is_none() && rows[2].maximum.is_none());
        assert!(rows[3].baseline.is_none() && rows[3].minimum.is_none());
    }
}
