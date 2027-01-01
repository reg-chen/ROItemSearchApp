//! Physical accuracy is a probability, not the physical hit-damage multiplier.
use crate::{
    aggregation::{AggregateUnit, AggregatedEffects},
    effects::{Direction, Metric},
    execute::ResolvedTarget,
    stats::{Stat, StatVector},
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Explicit target data. Do not silently substitute AGI 0 for missing data.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EnemyFlee {
    Explicit { flee: f64 },
    MonsterStats { level: u32, agility: u32 },
}
impl EnemyFlee {
    fn value(self) -> f64 {
        match self {
            Self::Explicit { flee } => flee,
            Self::MonsterStats { level, agility } => 100.0 + f64::from(level) + f64::from(agility),
        }
    }
}

/// All rates use percentage points. The optional rule is request-local.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct HitAdjustment {
    pub flat: f64,
    pub percent: f64,
    pub ignore_flee: bool,
    pub unknown: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct AccuracyProfile {
    pub hit: f64,
    pub guide_percent: f64,
    pub bow_mastery_level: u8,
    pub double_attack_level: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct PhysicalHitRate {
    pub hit: f64,
    pub flee: Option<f64>,
    pub adjustment: HitAdjustment,
    pub base_percent: Option<f64>,
    pub before_guide_percent: f64,
    pub final_percent: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HitUnavailable {
    MissingEnemyFlee,
    MissingEnemyCriticalRequirement,
    UnknownSkillCorrection,
    InvalidNumeric,
    NotPhysical,
    NotCritical,
    UnknownSkillCriticalCorrection,
    UnverifiedCriticalResistanceOrder,
}

impl HitUnavailable {
    pub const fn code(self) -> &'static str {
        match self {
            Self::MissingEnemyFlee => "missing_enemy_flee",
            Self::MissingEnemyCriticalRequirement => "missing_enemy_critical_requirement",
            Self::UnknownSkillCorrection => "unknown_skill_hit_correction",
            Self::InvalidNumeric => "invalid_accuracy_input",
            Self::NotPhysical => "not_physical_attack",
            Self::NotCritical => "not_critical_attack",
            Self::UnknownSkillCriticalCorrection => "unknown_skill_critical_correction",
            Self::UnverifiedCriticalResistanceOrder => "unverified_skill_critical_resistance_order",
        }
    }
}

fn skill_level(levels: &HashMap<u32, i128>, id: u32) -> u8 {
    levels.get(&id).copied().unwrap_or(0).clamp(0, 10) as u8
}
impl AccuracyProfile {
    pub fn from_character(
        base_level: u16,
        stats: StatVector,
        effects: &AggregatedEffects,
        weapon_class: u32,
        enabled: &HashMap<u32, i128>,
    ) -> Self {
        let value = |s| stats.get(s) as f64;
        let global = |metric, unit| {
            effects.formula_sum(metric, ResolvedTarget::Global, Direction::Neutral, unit)
        };
        let base_hit = 175.0
            + f64::from(base_level)
            + value(Stat::Dex)
            + (value(Stat::Luk) / 3.0).floor()
            + 2.0 * value(Stat::Con);
        let flat = global(Metric::Parameter(49), AggregateUnit::Flat);
        // Equipment grants of Double Attack can apply beyond the dagger
        // condition for its learned passive.
        let grant = skill_level(&effects.granted_skills, 48);
        let learned = skill_level(enabled, 48);
        Self {
            hit: base_hit + flat,
            guide_percent: global(Metric::GuideAttack, AggregateUnit::Percent),
            bow_mastery_level: if weapon_class == 11 {
                skill_level(enabled, 44)
            } else {
                0
            },
            double_attack_level: if weapon_class == 1 || grant > 0 {
                learned.max(grant)
            } else {
                0
            },
        }
    }

    pub fn resolve(
        self,
        enemy: Option<EnemyFlee>,
        adjustment: HitAdjustment,
    ) -> Result<PhysicalHitRate, HitUnavailable> {
        if ![
            self.hit,
            self.guide_percent,
            adjustment.flat,
            adjustment.percent,
        ]
        .iter()
        .all(|x| x.is_finite())
            || self.bow_mastery_level > 10
            || self.double_attack_level > 10
            || adjustment.percent < -100.0
        {
            return Err(HitUnavailable::InvalidNumeric);
        }
        if adjustment.unknown {
            return Err(HitUnavailable::UnknownSkillCorrection);
        }
        let flee = enemy.map(EnemyFlee::value);
        if flee.is_some_and(|x| !x.is_finite() || x < 0.0) {
            return Err(HitUnavailable::InvalidNumeric);
        }
        let base = flee.map(|x| (self.hit - x).clamp(5.0, 100.0));
        let before_guide = if adjustment.ignore_flee {
            100.0
        } else {
            let flee = flee.ok_or(HitUnavailable::MissingEnemyFlee)?;
            ((self.hit - flee + adjustment.flat).clamp(5.0, 100.0)
                * (1.0 + f64::from(self.bow_mastery_level) / 100.0)
                * (1.0 + adjustment.percent / 100.0))
                .clamp(0.0, 100.0)
        };
        // Guide attack only converts the residual miss probability.
        let final_percent =
            before_guide + (100.0 - before_guide) * self.guide_percent.clamp(0.0, 100.0) / 100.0;
        Ok(PhysicalHitRate {
            hit: self.hit,
            flee,
            adjustment,
            base_percent: base,
            before_guide_percent: before_guide,
            final_percent,
        })
    }

    pub fn normal(self, enemy: Option<EnemyFlee>) -> Result<PhysicalHitRate, HitUnavailable> {
        self.resolve(enemy, HitAdjustment::default())
    }
    pub fn double(self, enemy: Option<EnemyFlee>) -> Result<PhysicalHitRate, HitUnavailable> {
        self.resolve(
            enemy,
            HitAdjustment {
                percent: f64::from(self.double_attack_level),
                ..Default::default()
            },
        )
    }
}

/// Reviewed built-in corrections, keyed only by official ID. Unknown known
/// source rules are not represented as zero; callers may supply a typed
/// correction for their own rule via AccuracyProfile::resolve.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct HitRuleSpec {
    flat_per_level: f64,
    flat_by_level: Vec<f64>,
    percent: f64,
    percent_per_level: f64,
    ignore_flee: bool,
    unknown: bool,
    requires_learned: Option<u32>,
}

pub struct AccuracyRules {
    hit: HashMap<u32, HitRuleSpec>,
    critical: HashMap<u32, SkillCriticalAdjustment>,
}
impl AccuracyRules {
    pub fn read(hit: &[u8], critical: &[u8]) -> Result<Self, String> {
        let hit: HashMap<u32, HitRuleSpec> =
            serde_json::from_slice(hit).map_err(|e| e.to_string())?;
        let critical: HashMap<u32, SkillCriticalAdjustment> =
            serde_json::from_slice(critical).map_err(|e| e.to_string())?;
        if hit.iter().any(|(&id, rule)| {
            id == 0
                || rule.requires_learned == Some(0)
                || ![rule.flat_per_level, rule.percent, rule.percent_per_level]
                    .iter()
                    .chain(&rule.flat_by_level)
                    .all(|v| v.is_finite())
        }) || critical
            .iter()
            .any(|(&id, rule)| id == 0 || !rule.flat.is_finite())
        {
            return Err("invalid accuracy rule".into());
        }
        Ok(Self { hit, critical })
    }
    pub fn skill_adjustment_with_support(
        &self,
        id: u32,
        level: u16,
        learned: &HashMap<u32, i128>,
    ) -> HitAdjustment {
        let Some(spec) = self.hit.get(&id) else {
            return HitAdjustment::default();
        };
        if level == 0 {
            return HitAdjustment {
                unknown: true,
                ..Default::default()
            };
        }
        if spec
            .requires_learned
            .is_some_and(|id| learned.get(&id).copied().unwrap_or(0) <= 0)
        {
            return HitAdjustment::default();
        }
        let flat = if spec.flat_by_level.is_empty() {
            spec.flat_per_level * f64::from(level)
        } else {
            let Some(&flat) = spec.flat_by_level.get(usize::from(level - 1)) else {
                return HitAdjustment {
                    unknown: true,
                    ..Default::default()
                };
            };
            flat
        };
        HitAdjustment {
            flat,
            percent: spec.percent + spec.percent_per_level * f64::from(level),
            ignore_flee: spec.ignore_flee,
            unknown: spec.unknown,
        }
    }
    pub fn skill_critical_adjustment(&self, id: u32) -> Option<SkillCriticalAdjustment> {
        self.critical.get(&id).copied()
    }
}

fn legacy_rules() -> &'static AccuracyRules {
    static RULES: std::sync::LazyLock<AccuracyRules> = std::sync::LazyLock::new(|| {
        AccuracyRules::read(
            include_bytes!("../../../data/json/physical_hit_rules.json"),
            include_bytes!("../../../data/json/skill_critical_rules.json"),
        )
        .expect("validated legacy accuracy rules")
    });
    &RULES
}

pub fn skill_adjustment(id: u32, level: u16) -> HitAdjustment {
    skill_adjustment_with_support(id, level, &HashMap::new())
}
pub fn skill_adjustment_with_support(
    id: u32,
    level: u16,
    learned: &HashMap<u32, i128>,
) -> HitAdjustment {
    legacy_rules().skill_adjustment_with_support(id, level, learned)
}

/// Target's required raw CRI is in percentage-point units AFTER weapon
/// multiplier (e.g. Katar). An explicit value can come from authoritative
/// monster data; deriving from known raw LUK uses the documented reduction.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EnemyCriticalRequirement {
    Explicit { required_cri: f64 },
    MonsterLuck { luck: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct CriticalProbability {
    pub raw_cri: f64,
    pub weapon_multiplier: f64,
    pub required_cri: f64,
    pub required_before_weapon_multiplier: f64,
    pub target_reduction: f64,
    pub current_percent: f64,
    pub missing_cri: f64,
}
pub fn critical_probability(
    raw_cri: f64,
    weapon_multiplier: f64,
    enemy: EnemyCriticalRequirement,
) -> Result<CriticalProbability, HitUnavailable> {
    let required_cri = match enemy {
        EnemyCriticalRequirement::Explicit { required_cri } => required_cri,
        EnemyCriticalRequirement::MonsterLuck { luck } => 100.0 + luck * 0.2,
    };
    if ![raw_cri, weapon_multiplier, required_cri]
        .iter()
        .all(|v| v.is_finite())
        || weapon_multiplier <= 0.0
        || required_cri < 100.0
    {
        return Err(HitUnavailable::InvalidNumeric);
    }
    let target_reduction = required_cri - 100.0;
    Ok(CriticalProbability {
        raw_cri,
        weapon_multiplier,
        required_cri,
        required_before_weapon_multiplier: required_cri / weapon_multiplier,
        target_reduction,
        current_percent: (raw_cri - target_reduction).clamp(0.0, 100.0),
        missing_cri: (required_cri - raw_cri).max(0.0),
    })
}

/// Skill-specific probability modifiers, independent of the critical DAMAGE
/// coefficient in SkillSegmentInput. The half-rate resistance ordering is
/// not established by the official skill description alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillCriticalScale {
    Full,
    Half,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SkillCriticalAdjustment {
    pub rate: SkillCriticalScale,
    #[serde(default)]
    pub flat: f64,
}

pub fn skill_critical_adjustment(id: u32) -> Option<SkillCriticalAdjustment> {
    legacy_rules().skill_critical_adjustment(id)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct SkillCriticalProbability {
    pub adjustment: SkillCriticalAdjustment,
    pub probability: CriticalProbability,
}

/// An optional probability/threshold for an actual critical-capable segment.
/// Never derive the scale from the damage coefficient. For half-rate skills
/// with nonzero resistance, report the unresolved operation order rather
/// than claim that either plausible threshold is verified.
pub fn skill_critical_probability(
    raw_cri: f64,
    weapon_multiplier: f64,
    enemy: Option<EnemyCriticalRequirement>,
    adjustment: SkillCriticalAdjustment,
) -> Result<SkillCriticalProbability, HitUnavailable> {
    let enemy = enemy.ok_or(HitUnavailable::MissingEnemyCriticalRequirement)?;
    let normal = critical_probability(raw_cri, weapon_multiplier, enemy)?;
    if !adjustment.flat.is_finite() {
        return Err(HitUnavailable::InvalidNumeric);
    }
    let scale = match adjustment.rate {
        SkillCriticalScale::Full => 1.0,
        SkillCriticalScale::Half if normal.target_reduction == 0.0 => 0.5,
        SkillCriticalScale::Half => return Err(HitUnavailable::UnverifiedCriticalResistanceOrder),
    };
    let required_cri = ((normal.required_cri - adjustment.flat) / scale).max(0.0);
    let current_percent =
        (raw_cri * scale + adjustment.flat - normal.target_reduction).clamp(0.0, 100.0);
    if !required_cri.is_finite() || !current_percent.is_finite() {
        return Err(HitUnavailable::InvalidNumeric);
    }
    Ok(SkillCriticalProbability {
        adjustment,
        probability: CriticalProbability {
            raw_cri,
            weapon_multiplier,
            required_cri,
            required_before_weapon_multiplier: required_cri / weapon_multiplier,
            target_reduction: normal.target_reduction,
            current_percent,
            missing_cri: (required_cri - raw_cri).max(0.0),
        },
    })
}
