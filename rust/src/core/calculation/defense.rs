//! Frozen character incoming-damage profile (ro_core.py:8760-8886).
//! These are defense stages and multipliers, not a fabricated monster hit.
use crate::{
    aggregation::{AggregateUnit, AggregatedEffects},
    attack::{defense_multiplier, resistance_multiplier, BattleTarget},
    character::CharacterCalculation,
    effects::{DamageKind, Direction, Flag, Metric, SelectorKind},
    execute::ResolvedTarget,
    stats::{Stat, StatVector},
};
use serde::{Deserialize, Serialize};

/// The attack element is independent of the opponent's own element.
/// Unknown legacy IDs match no specific bucket, but still include all-element resistance.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct DefenseTarget {
    pub size: u32,
    pub element: u32,
    pub race: u32,
    pub class: u32,
    pub attack_element: Option<u32>,
}
impl DefenseTarget {
    pub fn from_battle(target: BattleTarget, attack_element: Option<u32>) -> Self {
        Self {
            size: target.size,
            element: target.element,
            race: target.race,
            class: target.class,
            attack_element,
        }
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct DefenseInput {
    pub base_level: u16,
    pub stats: StatVector,
    pub armor_def: f64,
    pub armor_res: i32,
    pub target: DefenseTarget,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DefenseProfile {
    pub body_size_phys: f64,
    pub body_size_magic: f64,
    pub body_element_phys: f64,
    pub body_element_magic: f64,
    pub body_race_phys: f64,
    pub body_class_phys: f64,
    pub body_class_magic: f64,
    pub body_attr_resist: f64,
    pub body_melee_phys: f64,
    pub body_range_phys: f64,
    pub body_def: f64,
    pub body_mdef: f64,
    pub body_res: f64,
    pub body_mres: f64,
    pub front_def: i64,
    pub after_def: i64,
    pub front_mdef: i64,
    pub stat_res: i64,
    pub stat_mres: i64,
    pub total_res: i64,
    pub total_mres: i64,
    pub back_physical_multiplier: f64,
    pub res_multiplier: f64,
    pub def_multiplier: f64,
    pub mres_multiplier: f64,
    pub mdef_multiplier: f64,
    pub full_melee_multiplier: f64,
    pub full_range_multiplier: f64,
    pub full_magic_multiplier: f64,
}

fn trunc(value: f64) -> Result<i64, &'static str> {
    if !value.is_finite() || value < i64::MIN as f64 || value >= -(i64::MIN as f64) {
        return Err("incoming defense integer overflow");
    }
    Ok(value.trunc() as i64)
}

pub fn calculate_defense_profile(
    input: DefenseInput,
    effects: &AggregatedEffects,
) -> Result<DefenseProfile, &'static str> {
    use DamageKind as D;
    use Metric as M;
    use SelectorKind as K;
    // Frozen _phase45_effect_sum uses sequential additions in each label.
    // Retain the actual typed bucket and exact order rather than a display key.
    let sum = |metric, target, direction, unit| {
        effects
            .totals
            .iter()
            .filter(|b| {
                b.key.metric == metric
                    && b.key.target == target
                    && b.key.direction == direction
                    && b.key.unit == unit
            })
            .flat_map(|b| &b.contributions)
            .fold(0.0, |sum, c| sum + c.value.as_f64())
    };
    let selected = |metric, kind, id, valid| {
        if valid {
            sum(
                metric,
                ResolvedTarget::Selected(kind, id),
                Direction::Incoming,
                AggregateUnit::Percent,
            )
        } else {
            0.0
        }
    };
    let global = |kind| {
        sum(
            M::Damage(kind),
            ResolvedTarget::Global,
            Direction::Incoming,
            AggregateUnit::Percent,
        )
    };
    let parameter = |id| {
        sum(
            M::Parameter(id),
            ResolvedTarget::Global,
            Direction::Neutral,
            AggregateUnit::Flat,
        )
    };
    let target = input.target;
    let size = |kind| selected(M::Damage(kind), K::Size, target.size, target.size <= 2);
    let element = |kind| {
        selected(
            M::Damage(kind),
            K::Element,
            target.element,
            target.element <= 10,
        ) + selected(M::Damage(kind), K::Element, 10, true)
    };
    let class = |kind| selected(M::Damage(kind), K::Class, target.class, target.class <= 1);
    // Frozen race labels are shared by physical and magical mitigation.
    let body_race_phys = selected(
        M::Damage(D::Any),
        K::Race,
        target.race,
        target.race <= 11 || target.race == 9999,
    ) + selected(M::Damage(D::Any), K::Race, 9999, true);
    let body_size_phys = size(D::Physical);
    let body_size_magic = size(D::Magical);
    let body_element_phys = element(D::Physical);
    let body_element_magic = element(D::Magical);
    let body_class_phys = class(D::Physical);
    let body_class_magic = class(D::Magical);
    let body_attr_resist = target
        .attack_element
        .filter(|&id| id <= 10)
        .map_or(0.0, |id| {
            selected(M::ElementResistance, K::Element, id, true)
        })
        + selected(M::ElementResistance, K::Element, 10, true);
    let body_melee_phys = global(D::Melee);
    let body_range_phys = global(D::Ranged);
    let (body_def, body_mdef, body_res, body_mres) =
        (parameter(45), parameter(47), parameter(244), parameter(245));

    let stat = |s| input.stats.get(s) as f64;
    let base = f64::from(input.base_level);
    let front_def = trunc(base / 2.0 + stat(Stat::Agi) / 5.0 + stat(Stat::Vit) / 2.0)?;
    let after_def = trunc(input.armor_def + body_def)?;
    let front_mdef =
        trunc(base / 4.0 + stat(Stat::Vit) / 5.0 + stat(Stat::Dex) / 5.0 + stat(Stat::Int))?;
    let stat_res = trunc(stat(Stat::Sta) + (stat(Stat::Sta) / 3.0).trunc() * 5.0)?;
    let stat_mres = trunc(stat(Stat::Wis) + (stat(Stat::Wis) / 3.0).trunc() * 5.0)?;
    let total_res = trunc(stat_res as f64 + f64::from(input.armor_res) + body_res)?;
    let total_mres = trunc(stat_mres as f64 + f64::from(input.armor_res) + body_mres)?;

    let rate = |percent| 1.0 + percent / 100.0;
    let resist = 1.0 - body_attr_resist / 100.0;
    let back_physical_multiplier =
        (rate(body_size_phys) * rate(body_element_phys) * rate(body_class_phys) * resist).max(0.0);
    let res_multiplier = resistance_multiplier(total_res as f64, 0.0)?;
    let def_multiplier = defense_multiplier(after_def as f64, 0.0, false);
    let mres_multiplier = resistance_multiplier(total_mres as f64, 0.0)?;
    // Preserve the frozen behavior: equipment MDEF, not front MDEF.
    let mdef_multiplier = defense_multiplier(body_mdef, 0.0, true);
    let full_melee_multiplier =
        (rate(body_race_phys) * rate(body_melee_phys)).max(0.0) * res_multiplier * def_multiplier;
    let full_range_multiplier =
        (rate(body_race_phys) * rate(body_range_phys)).max(0.0) * res_multiplier * def_multiplier;
    let full_magic_multiplier = (rate(body_size_magic)
        * rate(body_element_magic)
        * rate(body_class_magic)
        * resist
        * rate(body_race_phys))
    .max(0.0)
        * mres_multiplier
        * mdef_multiplier;
    let profile = DefenseProfile {
        body_size_phys,
        body_size_magic,
        body_element_phys,
        body_element_magic,
        body_race_phys,
        body_class_phys,
        body_class_magic,
        body_attr_resist,
        body_melee_phys,
        body_range_phys,
        body_def,
        body_mdef,
        body_res,
        body_mres,
        front_def,
        after_def,
        front_mdef,
        stat_res,
        stat_mres,
        total_res,
        total_mres,
        back_physical_multiplier,
        res_multiplier,
        def_multiplier,
        mres_multiplier,
        mdef_multiplier,
        full_melee_multiplier,
        full_range_multiplier,
        full_magic_multiplier,
    };
    if ![
        profile.back_physical_multiplier,
        profile.full_melee_multiplier,
        profile.full_range_multiplier,
        profile.full_magic_multiplier,
    ]
    .iter()
    .all(|x| x.is_finite())
    {
        return Err("incoming defense non-finite multiplier");
    }
    Ok(profile)
}
/// TWRO MG_ENERGYCOAT: percentage of maximum SP charged per hit is
/// represented in tenths of one percent, without assuming integer SP rounding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnergyCoatProfile {
    pub reduction_percent: u8,
    pub sp_cost_tenths_percent: u8,
}

impl EnergyCoatProfile {
    /// SP percentage is the native character pool input (0..=100).
    pub fn at_sp_percent(percent: i32) -> Option<Self> {
        let (reduction_percent, sp_cost_tenths_percent) = match percent {
            1..=20 => (6, 10),
            21..=40 => (12, 15),
            41..=60 => (18, 20),
            61..=80 => (24, 25),
            81..=100 => (30, 30),
            _ => return None,
        };
        Some(Self {
            reduction_percent,
            sp_cost_tenths_percent,
        })
    }

    pub fn multiplier(self) -> f64 {
        1.0 - f64::from(self.reduction_percent) / 100.0
    }
}

impl CharacterCalculation {
    pub fn energy_coat_profile(&self) -> Option<EnergyCoatProfile> {
        (self.effects.effects.flags.contains(&Flag::EnergyCoat) && self.status.sp.current > 0)
            .then(|| EnergyCoatProfile::at_sp_percent(self.status.sp.current_percent))
            .flatten()
    }

    pub fn defense_profile(
        &self,
        base_level: u16,
        target: DefenseTarget,
    ) -> Result<DefenseProfile, &'static str> {
        let mut profile = calculate_defense_profile(
            DefenseInput {
                base_level,
                stats: self.effects.character.final_stats.total,
                armor_def: self.armor_refinement.defense,
                armor_res: self.armor_refinement.resistance,
                target,
            },
            &self.effects.effects,
        )?;
        // Applies once to the full incoming physical/magical damage,
        // not again to the physical back-ATK-only multiplier.
        if let Some(coat) = self.energy_coat_profile() {
            let rate = coat.multiplier();
            profile.full_melee_multiplier *= rate;
            profile.full_range_multiplier *= rate;
            profile.full_magic_multiplier *= rate;
        }
        Ok(profile)
    }
}
