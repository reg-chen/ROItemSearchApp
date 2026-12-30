//! Frozen Stage17 base attack and target defenses, before damage multipliers
//! and skill-specific damage formulas. No localized effect or formula keys.
use crate::aggregation::{AggregateUnit, AggregatedEffects};
use crate::combat_tables::CombatTables;
use crate::effects::{DefenseKind, Direction, Flag, Metric, SelectorKind};
use crate::eval::Context;
use crate::execute::ResolvedTarget;
use crate::monster::Monster;
use crate::stats::{Stat, StatVector};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Refinement {
    pub attack: f64,
    pub trait_attack: i64,
    pub variance: i64,
    pub variance_min: i64,
}

/// Physical and magical refinement have identical outputs at each supported
/// level (the frozen five-star safe thresholds differ, but are never read).
pub fn weapon_refinement(tables: &CombatTables, level: u32, refine: i32, grade: u32) -> Refinement {
    if level == 0 || refine <= 0 {
        return Refinement::default();
    }
    let refine = i64::from(refine);
    if level < tables.graded_min_level {
        let Some(rule) = tables.ungraded_refine(level) else {
            return Refinement::default();
        };
        let base = if refine >= i64::from(tables.over_refine_start) {
            rule.over_refine_base
        } else {
            rule.base_per_refine
        };
        let variance =
            (refine - i64::from(rule.safe_threshold)).max(0) * i64::from(rule.extra_after_safe);
        Refinement {
            attack: (refine * i64::from(base) + variance) as f64,
            trait_attack: 0,
            variance,
            variance_min: i64::from(tables.variance_min),
        }
    } else {
        Refinement {
            attack: refine as f64 * tables.grade_attack(grade),
            trait_attack: refine * i64::from(tables.trait_per_refine),
            variance: 0,
            variance_min: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Weapon {
    pub class: u32,
    pub level: u32,
    pub refine: i32,
    pub grade: u32,
    pub atk: i64,
    pub matk: i64,
}

impl Weapon {
    /// Same initial item metadata used by equipment query evaluation.
    pub fn from_context(context: &Context, slot: u32) -> Result<Self, &'static str> {
        let lookup =
            |map: &std::collections::HashMap<u32, i128>| map.get(&slot).copied().unwrap_or(0);
        Ok(Self {
            class: lookup(&context.weapon_classes)
                .try_into()
                .map_err(|_| "invalid weapon class")?,
            level: lookup(&context.weapon_levels)
                .try_into()
                .map_err(|_| "invalid weapon level")?,
            refine: lookup(&context.refine)
                .try_into()
                .map_err(|_| "invalid weapon refine")?,
            grade: lookup(&context.slot_grades)
                .try_into()
                .map_err(|_| "invalid weapon grade")?,
            atk: lookup(&context.weapon_atk)
                .try_into()
                .map_err(|_| "invalid weapon ATK")?,
            matk: lookup(&context.weapon_matk)
                .try_into()
                .map_err(|_| "invalid weapon MATK")?,
        })
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct BattleTarget {
    pub race: u32,
    pub class: u32,
    pub size: u32,
    pub element: u32,
    pub element_level: u32,
    pub def: f64,
    pub defc: f64,
    pub mdef: f64,
    pub res: f64,
    pub mres: f64,
    /// Raw monster LUK, not the scaled Stage18 UI value.
    pub luk: f64,
}

impl TryFrom<&Monster> for BattleTarget {
    type Error = &'static str;

    fn try_from(monster: &Monster) -> Result<Self, Self::Error> {
        Ok(Self {
            race: monster
                .race_id
                .try_into()
                .map_err(|_| "invalid target race")?,
            class: monster
                .class_id
                .try_into()
                .map_err(|_| "invalid target class")?,
            size: monster
                .size_id
                .try_into()
                .map_err(|_| "invalid target size")?,
            element: monster
                .element_id
                .try_into()
                .map_err(|_| "invalid target element")?,
            element_level: monster
                .element_lv
                .try_into()
                .map_err(|_| "invalid target element level")?,
            def: monster.def_after as f64,
            defc: monster.def_before as f64,
            mdef: monster.mdef_after as f64,
            res: monster.res as f64,
            mres: monster.mres as f64,
            luk: monster.luck as f64 / 10.0,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Bypass {
    pub half_def: bool,
    pub half_res: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DefenseFactors {
    pub def_reduction: f64,
    pub mdef_reduction: f64,
    pub res_reduction: f64,
    pub mres_reduction: f64,
    pub def_multiplier: f64,
    pub mdef_multiplier: f64,
    pub res_multiplier: f64,
    pub mres_multiplier: f64,
    pub target_defc: f64,
}

fn selected(
    effects: &AggregatedEffects,
    metric: Metric,
    kind: SelectorKind,
    id: u32,
    unit: AggregateUnit,
) -> f64 {
    effects.formula_sum(
        metric,
        ResolvedTarget::Selected(kind, id),
        Direction::Outgoing,
        unit,
    )
}

fn global(effects: &AggregatedEffects, metric: Metric, unit: AggregateUnit) -> f64 {
    effects.formula_sum(metric, ResolvedTarget::Global, Direction::Neutral, unit)
}

pub(crate) fn defense_multiplier(defense: f64, reduction_percent: f64, magic: bool) -> f64 {
    let reduction = reduction_percent / 100.0;
    if reduction > 0.99 || defense == 0.0 {
        return 1.0;
    }
    let (constant, lower) = if magic {
        (1000.0, -99.0)
    } else {
        (4000.0, -399.0)
    };
    let adjusted = (defense - defense * reduction - reduction).max(lower);
    ((constant + adjusted) / (constant + adjusted * 10.0)).max(-0.99)
}

pub(crate) fn resistance_multiplier(
    resistance: f64,
    reduction_percent: f64,
) -> Result<f64, &'static str> {
    let reduction = reduction_percent / 100.0;
    if reduction > 0.99 {
        return Ok(1.0);
    }
    let adjusted = resistance - resistance * reduction - reduction;
    let denominator = 2000.0 + adjusted * 5.0;
    if denominator == 0.0 {
        return Err("undefined resistance multiplier");
    }
    Ok(((2000.0 + adjusted) / denominator).min(1.0))
}

pub fn defense_factors(
    effects: &AggregatedEffects,
    target: BattleTarget,
    bypass: Bypass,
) -> Result<DefenseFactors, &'static str> {
    if ![
        target.def,
        target.defc,
        target.mdef,
        target.res,
        target.mres,
        target.luk,
    ]
    .iter()
    .all(|v| v.is_finite())
    {
        return Err("non-finite target");
    }
    use DefenseKind::*;
    use SelectorKind::{Class, Race};
    let ignore = |kind, selector, id| {
        selected(
            effects,
            Metric::Ignore(kind),
            selector,
            id,
            AggregateUnit::Percent,
        )
    };
    // The original treats only known race/class IDs as valid selectors.
    let race = |kind| {
        if target.race <= 11 || target.race == 9999 {
            ignore(kind, Race, target.race)
        } else {
            0.0
        }
    };
    let race_plus_all = |kind| race(kind) + ignore(kind, Race, 9999);
    let class = |kind| {
        if target.class <= 2 {
            ignore(kind, Class, target.class)
        } else {
            0.0
        }
    };
    let def_reduction = race_plus_all(PhysicalDefense) + class(PhysicalDefense);
    let mdef_reduction = race_plus_all(MagicDefense) + class(MagicDefense);
    let res_reduction = if bypass.half_res {
        50.0
    } else {
        race_plus_all(PhysicalResistance).min(50.0)
    };
    let mres_reduction = race_plus_all(MagicResistance).min(50.0);
    Ok(DefenseFactors {
        def_reduction,
        mdef_reduction,
        res_reduction,
        mres_reduction,
        def_multiplier: if bypass.half_def {
            1.0
        } else {
            defense_multiplier(target.def, def_reduction, false)
        },
        mdef_multiplier: defense_multiplier(target.mdef, mdef_reduction, true),
        res_multiplier: resistance_multiplier(target.res, res_reduction)?,
        mres_multiplier: resistance_multiplier(target.mres, mres_reduction)?,
        target_defc: if bypass.half_def {
            target.def + target.defc
        } else {
            target.defc
        },
    })
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct AttackInputs {
    pub base_level: u16,
    pub stats: StatVector,
    pub right: Weapon,
    pub left: Weapon,
    pub target: BattleTarget,
    /// Resolved attack element, after skill/projectile precedence.
    pub attack_element: u32,
    pub bypass: Bypass,
}

impl AttackInputs {
    pub fn from_context(
        base_level: u16,
        stats: StatVector,
        context: &Context,
        target: BattleTarget,
        attack_element: u32,
        bypass: Bypass,
    ) -> Result<Self, &'static str> {
        Ok(Self {
            base_level,
            stats,
            right: Weapon::from_context(context, 4)?,
            left: Weapon::from_context(context, 3)?,
            target,
            attack_element,
            bypass,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttackBase {
    pub right_refine: Refinement,
    pub left_refine: Refinement,
    pub total_patk: f64,
    pub total_smatk: f64,
    pub atk_armor: f64,
    pub matk_armor: f64,
    pub atk_percent: f64,
    pub matk_percent: f64,
    pub ammo_atk: f64,
    pub cannonball_atk: f64,
    pub weapon_base_min: f64,
    pub weapon_base_max: f64,
    pub refine_weapon_min: i64,
    pub refine_weapon_max: i64,
    pub weapon_penalty: f64,
    pub refine_ammo_min: f64,
    pub refine_ammo_max: f64,
    pub edp: f64,
    pub magnum: f64,
    pub special_atk_min: i64,
    pub special_atk_max: i64,
    pub defense: DefenseFactors,
    pub investigate: i64,
    pub target_defc: f64,
    pub weapon_back_min: f64,
    pub weapon_back_max: f64,
    pub natk: i64,
    pub fatk: i64,
    pub front_element: u32,
    pub front_atk: i64,
    pub stat_cri: f64,
    pub equip_cri: f64,
    pub race_cri: f64,
    pub effective_cri: i64,
    pub total_crate: f64,
    pub matkf: i64,
    pub magic_min_raw: f64,
    pub magic_max_raw: f64,
    pub magic_power_lv: u8,
    pub magic_min: i64,
    pub magic_max: i64,
}

fn trunc(value: f64) -> Result<i64, &'static str> {
    if !value.is_finite() || value < i64::MIN as f64 || value >= -(i64::MIN as f64) {
        return Err("attack operand outside supported integer range");
    }
    Ok(value.trunc() as i64)
}

/// Raw CRI ingredients shared by the skill damage trace and normal-attack
/// probability. Keep the legacy rounded trace separate from probability.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CriticalFactors {
    pub stat: f64,
    pub equip: f64,
    pub race: f64,
    pub weapon_multiplier: f64,
}
impl CriticalFactors {
    pub fn raw(self) -> f64 {
        (self.stat + (self.equip + self.race)) * self.weapon_multiplier
    }
}
pub(crate) fn critical_factors(
    base_level: u16,
    stats: StatVector,
    weapon_class: u32,
    target: BattleTarget,
    effects: &AggregatedEffects,
) -> CriticalFactors {
    let stat = 1.0 + f64::from(base_level) / 100.0 + stats.get(Stat::Luk) as f64 * 0.3;
    let equip = global(effects, Metric::Parameter(52), AggregateUnit::Flat);
    let race_crit = |id| {
        selected(
            effects,
            Metric::RaceCritical,
            SelectorKind::Race,
            id,
            AggregateUnit::Flat,
        )
    };
    let mut race = if target.race <= 11 || target.race == 9999 {
        race_crit(target.race)
    } else {
        0.0
    };
    if target.race != 9999 {
        race += race_crit(9999);
    }
    CriticalFactors {
        stat,
        equip,
        race,
        weapon_multiplier: if weapon_class == 16 { 2.0 } else { 1.0 },
    }
}

pub fn calculate_attack_base(
    tables: &CombatTables,
    inputs: AttackInputs,
    effects: &AggregatedEffects,
    used_skills: &HashSet<u32>,
) -> Result<AttackBase, &'static str> {
    let AttackInputs {
        base_level,
        stats,
        right,
        left,
        target,
        attack_element,
        bypass,
    } = inputs;
    let base_lv = f64::from(base_level);
    let stat = |s| stats.get(s) as f64;
    let (str_, dex, luk, pow, int_, spl, con, crt) = (
        stat(Stat::Str),
        stat(Stat::Dex),
        stat(Stat::Luk),
        stat(Stat::Pow),
        stat(Stat::Int),
        stat(Stat::Spl),
        stat(Stat::Con),
        stat(Stat::Crt),
    );
    let r = weapon_refinement(tables, right.level, right.refine, right.grade);
    let l = weapon_refinement(tables, left.level, left.refine, left.grade);
    let flat = |metric| global(effects, metric, AggregateUnit::Flat);
    let param = |id| flat(Metric::Parameter(id));
    let percent = |id| global(effects, Metric::Parameter(id), AggregateUnit::Percent);
    let used = |id| used_skills.contains(&id) || effects.used_skills.contains(&id);
    let total_patk = param(242)
        + (pow / 3.0).trunc()
        + (con / 5.0).trunc()
        + r.trait_attack as f64
        + l.trait_attack as f64;
    let total_smatk = param(243)
        + (spl / 3.0).trunc()
        + (con / 5.0).trunc()
        + r.trait_attack as f64
        + l.trait_attack as f64;
    let (atk_armor, matk_armor) = (param(41), param(200));
    let ammo_atk = flat(Metric::AmmoAtk);
    let cannonball_atk = flat(Metric::CannonballAtk);
    let dex_weapon = tables.is_dex_weapon(right.class);
    let primary = if dex_weapon { dex } else { str_ };
    let min_sign = if used(114) { 1.0 } else { -1.0 };
    let weapon_level = f64::from(right.level);
    let weapon_base_min =
        right.atk as f64 * (1.0 + primary / 200.0 + min_sign * weapon_level * 0.05);
    let weapon_base_max = right.atk as f64 * (1.0 + primary / 200.0 + weapon_level * 0.05);
    let (mut refine_weapon_min, mut refine_weapon_max) = if dex_weapon {
        (
            trunc(weapon_base_min + r.attack - r.variance as f64)?,
            trunc(weapon_base_max + r.attack - r.variance as f64)?,
        )
    } else {
        (
            trunc(weapon_base_min + r.attack + r.variance_min as f64 - r.variance as f64)?,
            trunc(weapon_base_max + r.attack)?,
        )
    };
    if used(3018) {
        refine_weapon_min = refine_weapon_min
            .checked_mul(2)
            .ok_or("refinement overflow")?;
        refine_weapon_max = refine_weapon_max
            .checked_mul(2)
            .ok_or("refinement overflow")?;
    }
    let weapon_penalty = if effects.flags.contains(&Flag::PerfectSizeModifier) {
        1.0
    } else {
        tables.size_multiplier(right.class, target.size)
    };
    let refine_ammo_min = (refine_weapon_min as f64 * weapon_penalty).trunc() + ammo_atk;
    let refine_ammo_max = (refine_weapon_max as f64 * weapon_penalty).trunc() + ammo_atk;
    let element_lv = target.element_level.clamp(1, 4);
    let element = |attacker| {
        tables
            .element_percent(attacker, target.element, element_lv)
            .map(f64::from)
    };
    let edp = if used(378) {
        1.0 + 0.25 * (element(5)? / 100.0)
    } else {
        1.0
    };
    let magnum = if used(7) {
        1.0 + 0.2 * (element(3)? / 100.0)
    } else {
        1.0
    };
    let special = if used(378) { edp } else { magnum };
    let special_atk_min = trunc(refine_ammo_min * special)?;
    let special_atk_max = trunc(refine_ammo_max * special)?;
    let defense = defense_factors(effects, target, bypass)?;
    let investigate = if used(266) {
        let temp = (100.0 - defense.def_reduction).trunc();
        trunc(target.def / 2.0 + (target.def / 2.0) * (temp / 100.0))?.max(0)
    } else {
        0
    };
    let target_defc = if used(266) { 0.0 } else { defense.target_defc };
    let weapon_back_min = special_atk_min as f64 + atk_armor + investigate as f64;
    let weapon_back_max = special_atk_max as f64 + atk_armor + investigate as f64;
    let natk = trunc(base_lv / 4.0 + str_ + dex / 5.0 + luk / 3.0 + pow * 5.0)?;
    let fatk = trunc(base_lv / 4.0 + str_ / 5.0 + dex + luk / 3.0 + pow * 5.0)?;
    let front_element = if used(425) { attack_element } else { 0 };
    let front_base = if dex_weapon { fatk } else { natk };
    let front_atk = trunc(front_base as f64 * 2.0 * element(front_element)? / 100.0)?;
    let critical = critical_factors(base_level, stats, right.class, target, effects);
    let stat_cri = critical.stat;
    let equip_cri = critical.equip;
    let race_cri = critical.race;
    let effective_cri = trunc((critical.raw() - target.luk * 0.2).round_ties_even())?;
    let matkf = trunc(
        (base_lv / 4.0).trunc()
            + (int_ * 1.5).trunc()
            + (dex / 5.0).trunc()
            + (luk / 3.0).trunc()
            + (spl * 5.0).trunc(),
    )?;
    let magic_weapon = r.attack + l.attack + right.matk as f64 + left.matk as f64;
    let magic_max_raw = matkf as f64 + magic_weapon * (1.0 + weapon_level * 0.1);
    let sign = if used(2206) { 1.0 } else { -1.0 };
    let magic_min_raw = matkf as f64
        + (magic_weapon + r.variance_min as f64 + l.variance_min as f64
            - r.variance as f64
            - l.variance as f64)
            * (1.0 + sign * weapon_level * 0.1);
    let magic_power_lv = if used(366) { 10 } else { 0 };
    let magic_min = trunc(magic_min_raw * (1.0 + f64::from(magic_power_lv) * 0.05) + matk_armor)?;
    let magic_max = trunc(magic_max_raw * (1.0 + f64::from(magic_power_lv) * 0.05) + matk_armor)?;
    Ok(AttackBase {
        right_refine: r,
        left_refine: l,
        total_patk,
        total_smatk,
        atk_armor,
        matk_armor,
        atk_percent: percent(207),
        matk_percent: percent(140),
        ammo_atk,
        cannonball_atk,
        weapon_base_min,
        weapon_base_max,
        refine_weapon_min,
        refine_weapon_max,
        weapon_penalty,
        refine_ammo_min,
        refine_ammo_max,
        edp,
        magnum,
        special_atk_min,
        special_atk_max,
        defense,
        investigate,
        target_defc,
        weapon_back_min,
        weapon_back_max,
        natk,
        fatk,
        front_element,
        front_atk,
        stat_cri,
        equip_cri,
        race_cri,
        effective_cri,
        total_crate: param(253) + (crt / 3.0).trunc(),
        matkf,
        magic_min_raw,
        magic_max_raw,
        magic_power_lv,
        magic_min,
        magic_max,
    })
}
