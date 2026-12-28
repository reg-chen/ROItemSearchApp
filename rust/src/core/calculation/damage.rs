//! Stage17 damage multiplication contract. All inputs are numeric/ID based.
//! The skill rule supplies evaluated expressions and metadata, not a second
//! copy of the physical or magical formulas.
use crate::aggregation::{AggregateUnit, AggregatedEffects};
use crate::attack::{AttackBase, AttackInputs};
use crate::combat_tables::CombatTables;
use crate::effects::{DamageKind, Direction, Metric, SelectorKind};
use crate::execute::ResolvedTarget;
use crate::stats::Stat;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AttackKind {
    Magic,
    Physical,
    DB,
    Shield,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SpecialDamage {
    pub wanzih: bool,
    pub poison_weak: bool,
    pub magic_poison: bool,
    pub attribute_seal: bool,
    pub sneak_attack: bool,
    pub dark_crow: bool,
    pub rush_attack: bool,
    pub spore_attack: bool,
    pub oleum_attack: bool,
    pub lex_aeterna: bool,
}

/// Existing Betelgeuse editor input rule. Legacy projects keep their saved
/// reduction percentage until a user explicitly edits the star/soul controls.
pub fn betelgeuse_reduction(stars: u8, souls: u8) -> Result<u8, &'static str> {
    if stars > 5 || souls > 10 {
        return Err("invalid Betelgeuse stars or souls");
    }
    Ok(((u16::from(stars) + u16::from(souls)) * 10).min(99) as u8)
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct TargetDamage {
    pub mdefc: f64,
    pub damage_multiplier_percent: f64,
    pub betelgeuse_reduction_percent: f64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct SkillSegmentInput {
    pub skill_id: Option<u32>,
    pub kind: AttackKind,
    pub ranged: bool,
    pub delayed_ranged: bool,
    pub skill_cannon: bool,
    pub critical_hit: f64,
    /// Result of the selected (catalog, special or request-local custom)
    /// expression, before floor, katar mastery and the +20 skill modifier.
    pub formula_result: f64,
    pub skill_special_atk: i64,
    pub attack_element: u32,
    pub skill_hits: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    MatkPercent,
    Race,
    Size,
    Edp,
    TargetElement,
    Class,
    SpecificMonster,
    AtkPercent,
    ElementTolerance,
    MagicElement,
    Smatk,
    SkillMultiplier,
    ElementMultiplier,
    Mres,
    Mdef,
    MdefFlat,
    SkillEquipment,
    SkillPassive,
    MagicSpecial,
    AttributeSeal,
    LexAeterna,
    FrontAtk,
    KamuiAtk,
    Patk,
    Cannonball,
    MasteryAtk,
    TkPower,
    SgHate,
    HitDamage,
    CriticalDamage,
    NearFar,
    Res,
    Def,
    DefFlat,
    AuraBlade,
    DelayedRanged,
    CriticalRate,
    PhysicalSpecial,
    SkillSpecialAtk,
    TargetMultiplier,
    Betelgeuse,
    SplitHits,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    AddPercent,
    Percent,
    Raw,
    Add,
    Subtract,
    ElementCeil,
    TruncateAdd,
    TruncateRaw,
    Split,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Lane {
    pub before: f64,
    pub bonus: f64,
    pub unrounded: f64,
    pub after: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct DamageStep {
    pub stage: Stage,
    pub operation: Operation,
    pub max: Lane,
    pub min: Option<Lane>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DamageSegment {
    pub skill_result: i64,
    pub steps: Vec<DamageStep>,
    pub damage_by_hit_min: i64,
    pub damage_by_hit: i64,
    pub total_damage_min: i64,
    pub total_damage: i64,
    pub times: u32,
}

#[derive(Clone, Copy)]
struct SpecialFactors {
    element_tolerance: f64,
    db_element_tolerance: f64,
    magic_special_percent: f64,
    physical_special_raw: f64,
    attribute_seal: f64,
    lex_aeterna: f64,
}

impl SpecialDamage {
    fn factors(self, element: u32, class: u32, ranged: bool) -> SpecialFactors {
        let wanzih = if self.wanzih && matches!(element, 2 | 3) {
            1.0
        } else {
            0.0
        };
        let poison = if self.poison_weak && element == 5 {
            0.5
        } else {
            0.0
        };
        let magic_poison = if self.magic_poison { 0.5 } else { 0.0 };
        let sneak = if self.sneak_attack {
            if class == 0 {
                1.3
            } else {
                1.15
            }
        } else {
            0.0
        };
        let dark = if self.dark_crow {
            if class == 0 {
                2.5
            } else {
                1.75
            }
        } else {
            0.0
        };
        let rush = if self.rush_attack { 1.5 } else { 0.0 };
        let spore = if self.spore_attack { 1.05 } else { 0.0 };
        let oleum = if self.oleum_attack { 1.15 } else { 0.0 };
        let physical: f64 = if ranged {
            sneak + spore + rush + oleum
        } else {
            sneak + dark + rush
        };
        SpecialFactors {
            element_tolerance: 1.0 + wanzih + poison + magic_poison,
            db_element_tolerance: 1.0 + magic_poison,
            magic_special_percent: if self.sneak_attack {
                if class == 0 {
                    30.0
                } else {
                    15.0
                }
            } else {
                0.0
            },
            physical_special_raw: physical.max(1.0),
            attribute_seal: if self.attribute_seal && (1..=4).contains(&element) {
                1.5
            } else {
                1.0
            },
            lex_aeterna: if self.lex_aeterna { 100.0 } else { 0.0 },
        }
    }
}

fn integer(value: f64) -> Result<i64, &'static str> {
    if !value.is_finite() || value < i64::MIN as f64 || value >= -(i64::MIN as f64) {
        return Err("damage outside supported integer range");
    }
    Ok(value.trunc() as i64)
}

fn apply(before: f64, bonus: f64, op: Operation) -> Result<Lane, &'static str> {
    use Operation::*;
    let (unrounded, after) = match op {
        AddPercent | Percent | Raw => {
            let multiplier = match op {
                AddPercent => 1.0 + bonus / 100.0,
                Percent => bonus / 100.0,
                Raw => bonus,
                _ => unreachable!(),
            };
            let value = before * multiplier + 1e-9;
            (value, value.floor())
        }
        Add => (before + bonus, before + bonus),
        Subtract => (before - bonus, before - bonus),
        ElementCeil => {
            let value = before * bonus / 100.0;
            (value, value.ceil())
        }
        TruncateAdd => {
            let value = before + bonus;
            (value, value.trunc())
        }
        TruncateRaw => {
            let value = before * bonus;
            (value, value.trunc())
        }
        Split => {
            let value = before / bonus;
            (value, value.trunc())
        }
    };
    if ![before, bonus, unrounded, after]
        .into_iter()
        .all(f64::is_finite)
    {
        return Err("non-finite damage step");
    }
    Ok(Lane {
        before,
        bonus,
        unrounded,
        after,
    })
}

struct Pipeline {
    max: f64,
    min: Option<f64>,
    steps: Vec<DamageStep>,
}

impl Pipeline {
    fn new(max: f64, min: Option<f64>) -> Self {
        Self {
            max,
            min,
            steps: Vec::new(),
        }
    }
    fn step_pair(
        &mut self,
        stage: Stage,
        op: Operation,
        max_bonus: f64,
        min_bonus: f64,
    ) -> Result<(), &'static str> {
        let max = apply(self.max, max_bonus, op)?;
        let min = self
            .min
            .map(|value| apply(value, min_bonus, op))
            .transpose()?;
        self.max = max.after;
        self.min = min.map(|lane| lane.after);
        self.steps.push(DamageStep {
            stage,
            operation: op,
            max,
            min,
        });
        Ok(())
    }
    fn step(&mut self, stage: Stage, op: Operation, bonus: f64) -> Result<(), &'static str> {
        self.step_pair(stage, op, bonus, bonus)
    }
}

fn outgoing(effects: &AggregatedEffects, kind: DamageKind, target: ResolvedTarget) -> f64 {
    effects.formula_sum(
        Metric::Damage(kind),
        target,
        Direction::Outgoing,
        AggregateUnit::Percent,
    )
}

/// Shared target selectors for damage stages and external calculator projection.
pub(crate) struct OutgoingDamageEffects<'a> {
    effects: &'a AggregatedEffects,
    target: crate::attack::BattleTarget,
}
impl<'a> OutgoingDamageEffects<'a> {
    pub(crate) fn new(effects: &'a AggregatedEffects, target: crate::attack::BattleTarget) -> Self {
        Self { effects, target }
    }
    pub(crate) fn global(&self, kind: DamageKind) -> f64 {
        outgoing(self.effects, kind, ResolvedTarget::Global)
    }
    fn selected(&self, kind: DamageKind, selector: SelectorKind, id: u32) -> f64 {
        outgoing(self.effects, kind, ResolvedTarget::Selected(selector, id))
    }
    pub(crate) fn race(&self, kind: DamageKind) -> f64 {
        (if self.target.race <= 11 || self.target.race == 9999 {
            self.selected(kind, SelectorKind::Race, self.target.race)
        } else {
            0.0
        }) + self.selected(kind, SelectorKind::Race, 9999)
    }
    pub(crate) fn size(&self, kind: DamageKind) -> f64 {
        if self.target.size <= 2 {
            self.selected(kind, SelectorKind::Size, self.target.size)
        } else {
            0.0
        }
    }
    pub(crate) fn enemy_element(&self, kind: DamageKind) -> f64 {
        (if self.target.element <= 10 {
            self.selected(kind, SelectorKind::Element, self.target.element)
        } else {
            0.0
        }) + self.selected(kind, SelectorKind::Element, 10)
    }
    pub(crate) fn enemy_class(&self, kind: DamageKind) -> f64 {
        if self.target.class <= 1 {
            self.selected(kind, SelectorKind::Class, self.target.class)
        } else {
            0.0
        }
    }
    pub(crate) fn magic_attack_element(&self, attack_element: u32) -> f64 {
        self.selected(
            DamageKind::MagicAttackElement,
            SelectorKind::Element,
            attack_element,
        ) + self.selected(DamageKind::MagicAttackElement, SelectorKind::Element, 10)
    }
}

/// Skill effects use the frozen sequential float addition boundary rather than
/// Python sum(). Matching is by ID, not a substring of the display name.
fn skill_bonus_terms(
    effects: &AggregatedEffects,
    kind: DamageKind,
    id: u32,
    additional_id: Option<u32>,
) -> impl Iterator<Item = f64> + '_ {
    effects
        .totals
        .iter()
        .filter(move |bucket| {
            bucket.key.metric == Metric::Damage(kind)
                && bucket.key.direction == Direction::Outgoing
                && (bucket.key.target == ResolvedTarget::Selected(SelectorKind::Skill, id)
                    || additional_id.is_some_and(|other| {
                        bucket.key.target == ResolvedTarget::Selected(SelectorKind::Skill, other)
                    }))
                && bucket.key.unit == AggregateUnit::Percent
        })
        .flat_map(|bucket| &bucket.contributions)
        .map(|contribution| contribution.value.as_f64())
}

fn skill_bonus(
    effects: &AggregatedEffects,
    kind: DamageKind,
    id: u32,
    additional_id: Option<u32>,
) -> f64 {
    skill_bonus_terms(effects, kind, id, additional_id).fold(0.0, |sum, value| sum + value)
}

/// The desktop ROC global used Python sum(), rather than the sequential
/// skill damage stage. Use the same exact ID selection with that boundary.
pub(crate) fn roc_skill_equipment_bonus(
    tables: &CombatTables,
    effects: &AggregatedEffects,
    id: u32,
) -> f64 {
    crate::aggregation::sum_python(skill_bonus_terms(
        effects,
        DamageKind::SkillEquipment,
        id,
        tables.equipment_skill_damage_target(id),
    ))
}

#[allow(clippy::too_many_arguments)]
pub fn calculate_damage_segment(
    tables: &CombatTables,
    inputs: AttackInputs,
    base: &AttackBase,
    effects: &AggregatedEffects,
    skill: SkillSegmentInput,
    target_damage: TargetDamage,
    special: SpecialDamage,
    enabled: &HashMap<u32, i128>,
    used: &HashSet<u32>,
) -> Result<DamageSegment, &'static str> {
    use DamageKind as D;
    use Operation as O;
    use Stage as S;
    let target = inputs.target;
    let class = inputs.right.class;
    let dex_weapon = tables.is_dex_weapon(class);
    let enabled = |id| enabled.get(&id).copied().unwrap_or(0) as f64;
    let used = |id| used.contains(&id) || effects.used_skills.contains(&id);
    let katar = if class == 16 {
        enabled(376) * 2.0 + 10.0
    } else {
        0.0
    };
    let skill_result = integer(skill.formula_result.floor() * (1.0 + katar / 100.0))?
        .checked_add(if used(380) { 20 } else { 0 })
        .ok_or("skill multiplier overflow")?;
    let modifiers = OutgoingDamageEffects::new(effects, target);
    let global = |kind| modifiers.global(kind);
    let race = |kind| modifiers.race(kind);
    let size = |kind| modifiers.size(kind);
    let enemy_element = |kind| modifiers.enemy_element(kind);
    let enemy_class = |kind| modifiers.enemy_class(kind);
    let skill_equip = skill.skill_id.map_or(0.0, |id| {
        skill_bonus(
            effects,
            D::SkillEquipment,
            id,
            tables.equipment_skill_damage_target(id),
        )
    });
    let skill_passive = skill
        .skill_id
        .map_or(0.0, |id| skill_bonus(effects, D::SkillPassive, id, None));
    let flat = |metric| {
        effects.formula_sum(
            metric,
            ResolvedTarget::Global,
            Direction::Neutral,
            AggregateUnit::Flat,
        )
    };
    let factors = special.factors(skill.attack_element, target.class, skill.ranged);
    let element = f64::from(tables.element_percent(
        skill.attack_element,
        target.element,
        target.element_level.clamp(1, 4),
    )?);
    let mut near_far = global(if skill.ranged { D::Ranged } else { D::Melee });
    let mut delayed = if skill.ranged && skill.delayed_ranged {
        global(D::Ranged)
    } else {
        0.0
    };
    if skill.ranged && class == 11 {
        near_far += global(D::Bow);
        if delayed != 0.0 {
            delayed += global(D::Bow);
        }
    }
    let mut p;
    match skill.kind {
        AttackKind::Magic => {
            p = Pipeline::new(base.magic_max as f64, Some(base.magic_min as f64));
            for (stage, op, bonus) in [
                (S::MatkPercent, O::AddPercent, base.matk_percent),
                (S::Size, O::AddPercent, size(D::Magical)),
                (S::TargetElement, O::AddPercent, enemy_element(D::Magical)),
                (S::ElementTolerance, O::Raw, factors.element_tolerance),
                (
                    S::MagicElement,
                    O::AddPercent,
                    modifiers.magic_attack_element(skill.attack_element),
                ),
                (S::Race, O::AddPercent, race(D::Magical)),
                (S::Class, O::AddPercent, enemy_class(D::Magical)),
                (
                    S::SpecificMonster,
                    O::AddPercent,
                    global(D::SpecificMonsterMagical),
                ),
                (S::Smatk, O::AddPercent, base.total_smatk),
                (S::SkillMultiplier, O::Percent, skill_result as f64),
                (S::ElementMultiplier, O::Percent, element),
                (S::Mres, O::Raw, base.defense.mres_multiplier),
                (S::Mdef, O::Raw, base.defense.mdef_multiplier),
                (S::MdefFlat, O::Subtract, target_damage.mdefc),
                (S::SkillEquipment, O::AddPercent, skill_equip),
                (S::SkillPassive, O::AddPercent, skill_passive),
                (
                    S::MagicSpecial,
                    O::AddPercent,
                    factors.magic_special_percent,
                ),
                (S::AttributeSeal, O::Raw, factors.attribute_seal),
                (S::LexAeterna, O::AddPercent, factors.lex_aeterna),
            ] {
                p.step(stage, op, bonus)?;
            }
        }
        AttackKind::Physical => {
            if skill.ranged && skill.delayed_ranged {
                near_far = 0.0;
            }
            let (hit, crit, crate_) = if skill.critical_hit < 0.0 {
                (0.0, 0.0, 0.0)
            } else if skill.critical_hit == 0.0 {
                (global(D::Hit), 0.0, 0.0)
            } else {
                (
                    0.0,
                    global(D::Critical) * skill.critical_hit,
                    base.total_crate + 40.0,
                )
            };
            p = Pipeline::new(base.weapon_back_max, Some(base.weapon_back_min));
            for (stage, bonus) in [
                (S::Race, race(D::Physical)),
                (S::Size, size(D::Physical)),
                (S::Edp, if used(378) { 300.0 } else { 0.0 }),
                (S::TargetElement, enemy_element(D::Physical)),
                (S::Class, enemy_class(D::Physical)),
                (S::SpecificMonster, global(D::SpecificMonsterPhysical)),
            ] {
                p.step(stage, O::AddPercent, bonus)?;
            }
            p.step_pair(
                S::AtkPercent,
                O::Add,
                integer(base.weapon_back_max * (base.atk_percent / 100.0))? as f64,
                integer(base.weapon_back_min * (base.atk_percent / 100.0))? as f64,
            )?;
            p.step(S::ElementTolerance, O::Raw, factors.element_tolerance)?;
            p.step(S::ElementMultiplier, O::ElementCeil, element)?;
            let mastery = if dex_weapon {
                0.0
            } else {
                flat(Metric::MasteryAtk)
            };
            let aura = if used(355) {
                f64::from(inputs.base_level) * (3.0 + enabled(355))
            } else {
                0.0
            };
            let sg_hate = if used(434) {
                let sum = inputs
                    .stats
                    .get(Stat::Dex)
                    .checked_add(inputs.stats.get(Stat::Luk))
                    .and_then(|sum| sum.checked_add(i128::from(inputs.base_level)))
                    .and_then(|sum| {
                        sum.checked_add(if target.size == 2 {
                            inputs.stats.get(Stat::Str)
                        } else {
                            0
                        })
                    })
                    .ok_or("skill stat sum overflow")?;
                ((sum as f64 / 3.0).trunc()).min(75.0)
            } else {
                0.0
            };
            for (stage, op, bonus) in [
                (S::FrontAtk, O::Add, base.front_atk as f64),
                (S::KamuiAtk, O::Add, flat(Metric::KamuiAtk)),
                (S::Patk, O::AddPercent, base.total_patk),
                (
                    S::Cannonball,
                    O::Add,
                    if skill.skill_cannon {
                        base.cannonball_atk
                    } else {
                        0.0
                    },
                ),
                (S::MasteryAtk, O::Add, mastery),
                (S::TkPower, O::AddPercent, enabled(424) * 20.0),
                (S::SgHate, O::AddPercent, sg_hate),
                (S::HitDamage, O::AddPercent, hit),
                (S::CriticalDamage, O::AddPercent, crit),
                (S::NearFar, O::AddPercent, near_far),
                (S::SkillMultiplier, O::Percent, skill_result as f64),
                (S::Res, O::Raw, base.defense.res_multiplier),
                (S::Def, O::Raw, base.defense.def_multiplier),
                (S::DefFlat, O::Subtract, base.target_defc),
                (S::AuraBlade, O::Add, aura),
                (S::DelayedRanged, O::AddPercent, delayed),
                (S::SkillEquipment, O::AddPercent, skill_equip),
                (S::SkillPassive, O::AddPercent, skill_passive),
                (S::CriticalRate, O::AddPercent, crate_),
                (S::PhysicalSpecial, O::Raw, factors.physical_special_raw),
                (S::AttributeSeal, O::Raw, factors.attribute_seal),
                (S::LexAeterna, O::AddPercent, factors.lex_aeterna),
            ] {
                p.step(stage, op, bonus)?;
            }
        }
        AttackKind::DB => {
            p = Pipeline::new(1.0, None);
            for (stage, op, bonus) in [
                (S::SkillMultiplier, O::Raw, skill_result as f64),
                (S::ElementTolerance, O::Raw, factors.db_element_tolerance),
                (S::Res, O::Raw, base.defense.res_multiplier),
                (S::Def, O::Raw, base.defense.def_multiplier),
                (S::DefFlat, O::Subtract, base.target_defc),
                (S::SkillEquipment, O::AddPercent, skill_equip),
                (S::SkillPassive, O::AddPercent, skill_passive),
                (S::NearFar, O::AddPercent, near_far),
                (S::ElementMultiplier, O::Percent, element),
            ] {
                p.step(stage, op, bonus)?;
            }
            p.min = Some(0.0);
        }
        AttackKind::Shield => {
            p = Pipeline::new(0.0, Some(0.0));
        }
    }
    p.step(
        S::SkillSpecialAtk,
        O::TruncateAdd,
        skill.skill_special_atk as f64,
    )?;
    p.step(
        S::TargetMultiplier,
        O::TruncateRaw,
        target_damage.damage_multiplier_percent / 100.0,
    )?;
    p.step(
        S::Betelgeuse,
        O::TruncateRaw,
        1.0 - target_damage.betelgeuse_reduction_percent / 100.0,
    )?;
    let times = skill.skill_hits.unsigned_abs().max(1);
    if skill.skill_hits < 0 {
        p.step(S::SplitHits, O::Split, f64::from(times))?;
    }
    let min = integer(p.min.ok_or("missing minimum damage")?)?;
    let max = integer(p.max)?;
    let count = if skill.skill_hits < 0 {
        i64::from(times)
    } else {
        1
    };
    Ok(DamageSegment {
        skill_result,
        steps: p.steps,
        times,
        damage_by_hit_min: min,
        damage_by_hit: max,
        total_damage_min: min.checked_mul(count).ok_or("damage total overflow")?,
        total_damage: max.checked_mul(count).ok_or("damage total overflow")?,
    })
}

#[cfg(test)]
mod editor_input_tests {
    #[test]
    fn betelgeuse_editor_reduction_is_bounded() {
        assert_eq!(super::betelgeuse_reduction(0, 0), Ok(0));
        assert_eq!(super::betelgeuse_reduction(3, 2), Ok(50));
        assert_eq!(super::betelgeuse_reduction(5, 10), Ok(99));
        assert!(super::betelgeuse_reduction(6, 0).is_err());
        assert!(super::betelgeuse_reduction(0, 11).is_err());
    }
}
