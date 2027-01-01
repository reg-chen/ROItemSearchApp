//! Editable, ID-indexed skill rules. The catalog contains compiled data,
//! not one Rust formula per skill. Create a new snapshot for each edit;
//! in-flight calculations may continue using the previous immutable catalog.
use crate::attack::{AttackBase, Bypass};
use crate::damage::{AttackKind, SkillSegmentInput};
use crate::eval::Value;
use crate::skill_formula::{Formula, FormulaContext, FormulaMode};
use crate::stats::{Stat, StatBreakdown};
use crate::{Id, SkillId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::num::NonZeroU32;
use std::sync::Arc;

pub const SKILL_RULE_SCHEMA_VERSION: u32 = 1;
const MAX_SEGMENTS: u32 = 1024;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum RoundBonus {
    #[default]
    None,
    Add {
        initial: f64,
        step: f64,
    },
    Multiply {
        initial: f64,
        step: f64,
    },
}
impl RoundBonus {
    fn apply(&self, value: f64, index: u32) -> Result<f64, String> {
        let n = match self {
            Self::None => value,
            Self::Add { initial, step } => value + (initial + step * f64::from(index)),
            Self::Multiply { initial, step } => value * (initial + step * f64::from(index)),
        };
        n.is_finite()
            .then_some(n)
            .ok_or_else(|| "non-finite round bonus".into())
    }
    fn validate(&self) -> Result<(), String> {
        match self {
            Self::None => Ok(()),
            Self::Add { initial, step } | Self::Multiply { initial, step }
                if initial.is_finite() && step.is_finite() =>
            {
                Ok(())
            }
            _ => Err("invalid round bonus".into()),
        }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ComboRuleSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<AttackKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ranged: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub critical_formula: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub special_atk_formula: Option<String>,
    pub formula: String,
    pub hits: String,
    pub element: Option<u32>,
    pub special_formula: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SkillRuleSpec {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub special_target_conditions: Vec<TargetCondition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_weapon_classes: Vec<u32>,
    pub schema_version: u32,
    pub kind: AttackKind,
    pub max_level: u16,
    pub element: u32,
    pub ranged: bool,
    pub special_ranged_weapons: Vec<u32>,
    pub delayed_ranged: bool,
    pub skill_cannon: bool,
    pub decay_hits: u32,
    pub ignore_projectile_element: bool,
    pub magic_projectile_element: bool,
    pub half_bypass_def: bool,
    pub half_bypass_res: bool,
    pub formula: String,
    pub hits: String,
    pub critical_formula: Option<String>,
    pub special_formula: Option<String>,
    pub special_races: Vec<u32>,
    pub special_buffs: Vec<u32>,
    pub special_critical: Option<f64>,
    pub special_atk_formula: Option<String>,
    pub combo: Option<ComboRuleSpec>,
    pub round_bonus: RoundBonus,
}

/// Target states are scenario facts, not learned/cast skill IDs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetCondition {
    Frost,
    CloudPoison,
    CrimsonMarker,
    BelowHalfHp,
}

impl TargetCondition {
    /// Available interactive conditions; the legacy BelowHalfHp fact remains
    /// accepted by calculation/import but is not an editor checkbox.
    pub const EDITOR_OPTIONS: [Self; 3] = [Self::Frost, Self::CloudPoison, Self::CrimsonMarker];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Projectile {
    Ammo(u32),
    Cannonball(u32),
}
impl SkillRuleSpec {
    pub fn bypass(&self) -> Bypass {
        Bypass {
            half_def: self.half_bypass_def,
            half_res: self.half_bypass_res,
        }
    }
    /// Explicit override is request-local. Otherwise preserve projectile
    /// precedence (including neutral element 0 vs absent metadata).
    pub fn resolve_attack_element(
        &self,
        weapon: Option<u32>,
        projectile: Option<Projectile>,
        explicit: Option<u32>,
    ) -> u32 {
        if let Some(value) = explicit {
            return value;
        }
        let projectile = match projectile {
            Some(Projectile::Ammo(element)) => Some(element),
            Some(Projectile::Cannonball(element)) if self.skill_cannon => Some(element),
            _ => None,
        };
        if self.kind == AttackKind::Magic {
            return if self.magic_projectile_element {
                projectile.unwrap_or(self.element)
            } else {
                self.element
            };
        }
        if self.kind != AttackKind::Physical || self.element != 0 {
            return self.element;
        }
        if !self.ignore_projectile_element {
            if let Some(element) = projectile {
                return element;
            }
        }
        weapon.unwrap_or(self.element)
    }
}

fn known_variable(name: &str) -> bool {
    if matches!(
        name,
        "Sklv"
            | "SLV"
            | "BaseLv"
            | "BLV"
            | "JobLv"
            | "JLV"
            | "MHP"
            | "MSP"
            | "MHP_NOW"
            | "MSP_NOW"
            | "WeaponWeight"
            | "CartWeight"
            | "ShieldWeight"
            | "WeaponLevel"
            | "total_SRL"
            | "total_PATK"
            | "total_SMATK"
            | "skill_focus_AGI"
            | "skill_focus_DEX"
    ) {
        return true;
    }
    for prefix in ["base_", "job_", "equip_", "total_", "base_equip_"] {
        if let Some(stat) = name.strip_prefix(prefix) {
            if matches!(
                stat,
                "STR"
                    | "AGI"
                    | "VIT"
                    | "INT"
                    | "DEX"
                    | "LUK"
                    | "POW"
                    | "STA"
                    | "WIS"
                    | "SPL"
                    | "CON"
                    | "CRT"
            ) {
                return true;
            }
        }
    }
    false
}

pub fn compile_skill_formula(source: &str) -> Result<Formula, String> {
    let formula = Formula::compile(source)?;
    if let Some(name) = formula
        .variables()
        .iter()
        .find(|name| !known_variable(name))
    {
        return Err(format!("unknown skill formula variable {name}"));
    }
    Ok(formula)
}
fn optional(source: &Option<String>) -> Result<Option<Formula>, String> {
    source
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(compile_skill_formula)
        .transpose()
}
fn compile_hits(source: &str) -> Result<Formula, String> {
    let source = if source.trim().is_empty() {
        "1"
    } else {
        source
    };
    // Frozen hit-count expression replaces '/' with '//', independently of
    // main skill formula true-division semantics.
    let formula = Formula::compile(&source.replace('/', "//"))?;
    if formula.variables().iter().any(|name| name != "Sklv") {
        return Err("unknown hit-count variable".into());
    }
    Ok(formula)
}

#[derive(Clone, Debug)]
struct ComboRule {
    critical: Option<Formula>,
    special_atk: Option<Formula>,
    formula: Formula,
    hits: Formula,
    special: Option<Formula>,
}

#[derive(Clone, Debug)]
pub struct SkillRule {
    spec: SkillRuleSpec,
    main: Formula,
    hits: Formula,
    critical: Option<Formula>,
    special: Option<Formula>,
    special_atk: Option<Formula>,
    combo: Option<ComboRule>,
}
impl SkillRule {
    pub fn compile(spec: SkillRuleSpec) -> Result<Self, String> {
        if spec.schema_version != SKILL_RULE_SCHEMA_VERSION
            || spec.max_level == 0
            || spec.element >= 10
        {
            return Err("invalid skill rule schema, level or element".into());
        }
        if spec.special_critical.is_some_and(|v| !v.is_finite())
            || spec
                .combo
                .as_ref()
                .and_then(|c| c.element)
                .is_some_and(|v| v >= 10)
        {
            return Err("invalid special critical/element".into());
        }
        spec.round_bonus.validate()?;
        if spec.formula.trim().is_empty() {
            return Err("missing main skill formula".into());
        }
        let main = compile_skill_formula(&spec.formula)?;
        let hits = compile_hits(&spec.hits)?;
        let critical = optional(&spec.critical_formula)?;
        let special = optional(&spec.special_formula)?;
        let special_atk = optional(&spec.special_atk_formula)?;
        let combo = spec
            .combo
            .as_ref()
            .map(|c| -> Result<ComboRule, String> {
                Ok(ComboRule {
                    critical: optional(&c.critical_formula)?,
                    special_atk: optional(&c.special_atk_formula)?,
                    formula: compile_skill_formula(&c.formula)?,
                    hits: compile_hits(&c.hits)?,
                    special: optional(&c.special_formula)?,
                })
            })
            .transpose()?;
        Ok(Self {
            spec,
            main,
            hits,
            critical,
            special,
            special_atk,
            combo,
        })
    }
    pub fn spec(&self) -> &SkillRuleSpec {
        &self.spec
    }
    pub fn main_formula(&self) -> &Formula {
        &self.main
    }

    pub fn plan(
        &self,
        id: &SkillId,
        ctx: &FormulaContext<'_>,
        target_race: u32,
        attack_element: u32,
        override_formula: Option<&Formula>,
    ) -> Result<SkillPlan, String> {
        self.plan_with_target_conditions(
            id,
            ctx,
            target_race,
            attack_element,
            override_formula,
            &[],
        )
    }

    pub fn plan_with_target_conditions(
        &self,
        id: &SkillId,
        ctx: &FormulaContext<'_>,
        target_race: u32,
        attack_element: u32,
        override_formula: Option<&Formula>,
        conditions: &[TargetCondition],
    ) -> Result<SkillPlan, String> {
        if !self.spec.required_weapon_classes.is_empty()
            && !self
                .spec
                .required_weapon_classes
                .contains(&ctx.weapon_class)
        {
            return Err("weapon class does not satisfy skill rule".into());
        }
        if attack_element >= 10 {
            return Err("invalid attack element".into());
        }
        let buff = self
            .spec
            .special_buffs
            .iter()
            .any(|id| ctx.used.contains(id));
        // Trigger matching is independent of the presence of either formula.
        // A combo-only special (e.g. 5235/5316) must not require a main special.
        let trigger_special = buff
            || self.spec.special_races.contains(&target_race)
            || self
                .spec
                .special_target_conditions
                .iter()
                .any(|condition| conditions.contains(condition));
        let (main, source) = match (override_formula, trigger_special, self.special.as_ref()) {
            (Some(formula), _, _) => (formula, FormulaSource::Override),
            (None, true, Some(formula)) => (formula, FormulaSource::Special),
            _ => (&self.main, FormulaSource::Catalog),
        };
        let mut critical = if let Some(formula) = &self.critical {
            formula.number(ctx, FormulaMode::Direct)?
        } else {
            0.0
        };
        if buff {
            if let Some(value) = self.spec.special_critical {
                critical = value;
            }
        }
        if ctx.used.contains(&444) {
            critical = 0.5;
        }
        let special_atk = if let Some(formula) = &self.special_atk {
            i64::try_from(formula.evaluate(ctx, FormulaMode::Direct)?.integer()?)
                .map_err(|_| "special ATK outside range")?
        } else {
            0
        };
        let ranged = self.spec.ranged
            || (ctx.weapon_class != 0
                && self.spec.special_ranged_weapons.contains(&ctx.weapon_class));
        let mut segments = Vec::new();
        let official_id = match id.0 {
            Id::Official(id) => Some(id.get()),
            Id::Custom(_) => None,
        };
        let mut emit = |formula: &Formula,
                        source,
                        label,
                        kind: AttackKind,
                        segment_ranged: bool,
                        segment_critical: f64,
                        segment_special_atk: i64,
                        hits: i32,
                        element: u32,
                        repeats: u32,
                        bonus: &RoundBonus|
         -> Result<(), String> {
            if repeats > MAX_SEGMENTS || segments.len() + repeats as usize > MAX_SEGMENTS as usize {
                return Err("skill segment limit exceeded".into());
            }
            let value = formula.number(ctx, FormulaMode::Main)?;
            for index in 0..repeats {
                let raw = bonus.apply(value, index)?;
                segments.push(PlannedSegment {
                    source,
                    label,
                    round: index + 1,
                    formula_source: formula.source().to_owned(),
                    input: SkillSegmentInput {
                        skill_id: official_id,
                        kind,
                        ranged: segment_ranged,
                        delayed_ranged: self.spec.delayed_ranged,
                        skill_cannon: self.spec.skill_cannon,
                        critical_hit: segment_critical,
                        formula_result: raw,
                        skill_special_atk: segment_special_atk,
                        attack_element: element,
                        skill_hits: hits,
                    },
                });
            }
            Ok(())
        };
        let hit = |formula: &Formula| -> Result<i32, String> {
            let n = formula.evaluate(ctx, FormulaMode::Main)?.integer()?;
            let n = i32::try_from(n).map_err(|_| "hit count outside range")?;
            if n.unsigned_abs() > MAX_SEGMENTS {
                return Err("hit count limit exceeded".into());
            }
            Ok(n)
        };
        let hits = hit(&self.hits)?;
        let hits = if hits == 0 { 1 } else { hits };
        emit(
            main,
            source,
            SegmentLabel::Main,
            self.spec.kind,
            ranged,
            critical,
            special_atk,
            hits,
            attack_element,
            if hits < 0 { 1 } else { hits as u32 },
            &self.spec.round_bonus,
        )?;
        if let (Some(combo), Some(spec)) = (&self.combo, &self.spec.combo) {
            let (formula, source) = match (trigger_special, combo.special.as_ref()) {
                (true, Some(formula)) => (formula, FormulaSource::SpecialCombo),
                _ => (&combo.formula, FormulaSource::Combo),
            };
            let hits = hit(&combo.hits)?;
            let segment_kind = spec.kind.unwrap_or(self.spec.kind);
            let segment_critical = match &combo.critical {
                Some(formula) => formula.number(ctx, FormulaMode::Direct)?,
                None if segment_kind != self.spec.kind => 0.0,
                None => critical,
            };
            let segment_special_atk = match &combo.special_atk {
                Some(formula) => {
                    i64::try_from(formula.evaluate(ctx, FormulaMode::Direct)?.integer()?)
                        .map_err(|_| "combo special ATK outside range")?
                }
                None if segment_kind != self.spec.kind => 0,
                None => special_atk,
            };
            emit(
                formula,
                source,
                if hits < 0 && spec.kind.is_none() {
                    SegmentLabel::SplitCombo
                } else {
                    SegmentLabel::Combo
                },
                segment_kind,
                spec.ranged.unwrap_or(ranged),
                segment_critical,
                segment_special_atk,
                hits,
                spec.element.unwrap_or(attack_element),
                if hits < 0 && spec.kind.is_some() {
                    1
                } else {
                    hits.unsigned_abs().max(1)
                },
                &RoundBonus::None,
            )?;
        }
        Ok(SkillPlan {
            skill: id.clone(),
            segments,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FormulaSource {
    Catalog,
    Special,
    Override,
    Combo,
    SpecialCombo,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SegmentLabel {
    Main,
    Combo,
    SplitCombo,
}
#[derive(Clone, Debug)]
pub struct PlannedSegment {
    pub source: FormulaSource,
    pub label: SegmentLabel,
    pub round: u32,
    pub formula_source: String,
    pub input: SkillSegmentInput,
}
#[derive(Clone, Debug)]
pub struct SkillPlan {
    pub skill: SkillId,
    pub segments: Vec<PlannedSegment>,
}

/// Immutable typed inputs for the formula variable contract.
pub struct FormulaValues {
    pub stats: StatBreakdown,
    pub base_level: u16,
    pub job_level: u16,
    pub skill_level: u16,
    pub max_hp: i128,
    pub max_sp: i128,
    pub current_hp: i128,
    pub current_sp: i128,
    pub weapon_weight: i128,
    pub cart_weight: i128,
    pub shield_weight: i128,
    pub weapon_level: u32,
    pub left_refine: i32,
}
impl FormulaValues {
    pub fn context<'a>(
        &self,
        base: &AttackBase,
        learned: &'a HashMap<u32, i128>,
        used: &'a HashSet<u32>,
        weapon_class: u32,
        target_size: u32,
    ) -> FormulaContext<'a> {
        let mut variables = HashMap::new();
        for stat in Stat::ALL {
            for (prefix, vector) in [
                ("base", self.stats.base),
                ("job", self.stats.job),
                ("equip", self.stats.equip),
                ("total", self.stats.total),
                ("base_equip", self.stats.base_equip),
            ] {
                variables.insert(
                    format!("{prefix}_{}", stat.lua_symbol()),
                    Value::Int(vector.get(stat)),
                );
            }
        }
        for (name, value) in [
            ("BaseLv", i128::from(self.base_level)),
            ("BLV", i128::from(self.base_level)),
            ("JobLv", i128::from(self.job_level)),
            ("JLV", i128::from(self.job_level)),
            ("Sklv", i128::from(self.skill_level)),
            ("SLV", i128::from(self.skill_level)),
            ("MHP", self.max_hp),
            ("MSP", self.max_sp),
            ("MHP_NOW", self.current_hp),
            ("MSP_NOW", self.current_sp),
            ("WeaponWeight", self.weapon_weight.max(0)),
            ("CartWeight", self.cart_weight.max(0)),
            ("ShieldWeight", self.shield_weight.max(0)),
            ("WeaponLevel", i128::from(self.weapon_level)),
            ("total_SRL", i128::from(self.left_refine)),
            ("skill_focus_AGI", self.stats.focus.get(Stat::Agi)),
            ("skill_focus_DEX", self.stats.focus.get(Stat::Dex)),
        ] {
            variables.insert(name.to_owned(), Value::Int(value));
        }
        variables.insert("total_PATK".into(), Value::Float(base.total_patk));
        variables.insert("total_SMATK".into(), Value::Float(base.total_smatk));
        FormulaContext {
            variables,
            learned,
            used,
            weapon_class,
            target_size,
        }
    }
}

/// Original CSV is only ingress. After startup no localized names or CSV
/// parsing participate in calculation. Custom data uses the same rule spec.
#[derive(Default, Deserialize)]
#[serde(default)]
struct CsvRule {
    #[serde(rename = "ID")]
    id: String,
    attack_type: String,
    #[serde(rename = "Slv")]
    level: String,
    #[serde(rename = "Calculation")]
    formula: String,
    element: String,
    #[serde(rename = "Rangedamage")]
    ranged: String,
    special_wprange: String,
    #[serde(rename = "Delayed_Rangedamage")]
    delayed: String,
    skill_cannon: String,
    decay_hits: String,
    ignore_projectile_element: String,
    projectile_element: String,
    magic_projectile_element: String,
    half_bypass_def: String,
    half_bypass_res: String,
    hits: String,
    #[serde(rename = "Critical_hit")]
    critical: String,
    #[serde(rename = "Special_Calculation")]
    special: String,
    monster_race: String,
    skill_buff: String,
    #[serde(rename = "Special_Critical_hit")]
    special_critical: String,
    #[serde(rename = "skill_SpecialATK")]
    special_atk: String,
    combo: String,
    combo_hits: String,
    combo_element: String,
    #[serde(rename = "combo_Special_Calculation")]
    combo_special: String,
    bonus_add: String,
    bonus_step: String,
}
fn opt(s: String) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_owned())
}
fn field<T: std::str::FromStr>(s: &str, default: T) -> Result<T, String> {
    if s.trim().is_empty() {
        Ok(default)
    } else {
        s.trim()
            .parse()
            .map_err(|_| format!("invalid skill rule numeric field {s}"))
    }
}
fn ids(s: &str) -> Result<Vec<u32>, String> {
    s.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| field(s, 0))
        .collect()
}
impl CsvRule {
    fn spec(self) -> Result<SkillRuleSpec, String> {
        let flag = |s: &str| -> Result<bool, String> { Ok(field::<i32>(s, 0)? == 1) };
        let kind = match self.attack_type.trim() {
            "" | "physical" => AttackKind::Physical,
            "magic" => AttackKind::Magic,
            "d_b" => AttackKind::DB,
            "shield" => AttackKind::Shield,
            _ => return Err("invalid attack type".into()),
        };
        let combo = if !self.combo.trim().is_empty() && !self.combo_hits.trim().is_empty() {
            Some(ComboRuleSpec {
                kind: None,
                ranged: None,
                critical_formula: None,
                special_atk_formula: None,
                formula: self.combo,
                hits: self.combo_hits,
                element: if self.combo_element.trim().is_empty() {
                    None
                } else {
                    Some(field(&self.combo_element, 0)?)
                },
                special_formula: opt(self.combo_special),
            })
        } else {
            None
        };
        let step = field(&self.bonus_step, 0.0)?;
        let round_bonus = if let Some(initial) = self.bonus_add.trim().strip_prefix('*') {
            RoundBonus::Multiply {
                initial: field(initial, 1.0)?,
                step,
            }
        } else if self.bonus_add.trim().is_empty() && step == 0.0 {
            RoundBonus::None
        } else {
            RoundBonus::Add {
                initial: field(&self.bonus_add, 0.0)?,
                step,
            }
        };
        Ok(SkillRuleSpec {
            special_target_conditions: Vec::new(),
            required_weapon_classes: Vec::new(),
            schema_version: SKILL_RULE_SCHEMA_VERSION,
            kind,
            max_level: field(&self.level, 0)?,
            element: field(&self.element, 0)?,
            ranged: flag(&self.ranged)?,
            special_ranged_weapons: ids(&self.special_wprange)?
                .into_iter()
                .filter(|&id| id != 0)
                .collect(),
            delayed_ranged: flag(&self.delayed)?,
            skill_cannon: flag(&self.skill_cannon)?,
            decay_hits: field(&self.decay_hits, 0)?,
            ignore_projectile_element: if !self.ignore_projectile_element.trim().is_empty() {
                flag(&self.ignore_projectile_element)?
            } else if !self.projectile_element.trim().is_empty() {
                !flag(&self.projectile_element)?
            } else {
                false
            },
            magic_projectile_element: flag(&self.magic_projectile_element)?,
            half_bypass_def: flag(&self.half_bypass_def)?,
            half_bypass_res: flag(&self.half_bypass_res)?,
            formula: self.formula,
            hits: self.hits,
            critical_formula: opt(self.critical),
            special_formula: opt(self.special),
            special_races: ids(&self.monster_race)?,
            // Frozen row 1 contains a nonnumeric UI label, not a trigger.
            // Keep the exact reviewed legacy ingress exception local.
            special_buffs: if self.id.trim() == "1" && self.skill_buff.trim() == "觸發特殊" {
                Vec::new()
            } else {
                ids(&self.skill_buff)?
            },
            special_critical: if self.special_critical.trim().is_empty() {
                None
            } else {
                Some(field(&self.special_critical, 0.0)?)
            },
            special_atk_formula: opt(self.special_atk),
            combo,
            round_bonus,
        })
    }
}

/// Source evidence, not an executable rule. An explicit complete overlay can
/// override this identity without changing its official source provenance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct SkillSourceGap {
    pub missing_max_level: bool,
    pub missing_main_formula: bool,
}
impl SkillSourceGap {
    fn from_spec(spec: &SkillRuleSpec) -> Self {
        Self {
            missing_max_level: spec.max_level == 0,
            missing_main_formula: spec.formula.trim().is_empty(),
        }
    }
    pub fn description(self) -> &'static str {
        match (self.missing_max_level, self.missing_main_formula) {
            (true, true) => "official damage rule missing Slv and Calculation",
            (true, false) => "official damage rule missing Slv",
            (false, true) => "official damage rule missing Calculation",
            (false, false) => "official damage rule source unavailable",
        }
    }
}
/// Reviewed reference evidence is not a claim of an in-game differential.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewedSkillStatus {
    ReferenceSupported,
    PartialRule,
    SourceConflict,
    FormulaUnconfirmed,
    ConfirmedCorrection,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewedSkillCoverage {
    pub status: ReviewedSkillStatus,
    pub detail: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewedSupplement {
    code: String,
    coverage: ReviewedSkillCoverage,
    max_level: u16,
    formula: Option<String>,
    kind: Option<AttackKind>,
    element: Option<u32>,
    hits: Option<String>,
    ranged: Option<bool>,
    #[serde(default)]
    special_ranged_weapons: Vec<u32>,
    special_formula: Option<String>,
    #[serde(default)]
    special_target_conditions: Vec<TargetCondition>,
    special_atk_formula: Option<String>,
    #[serde(default)]
    required_weapon_classes: Vec<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewedCorrection {
    code: String,
    expected_formula: String,
    expected_hits: String,
    expected_element: u32,
    hits: String,
    element: u32,
    coverage: ReviewedSkillCoverage,
}

#[derive(Clone, Default)]
pub struct SkillRuleCatalog {
    rules: HashMap<SkillId, Arc<SkillRule>>,
    // Only candidate damage rows with incomplete source evidence. A zero
    // max_level is an editor sentinel; these specs never enter the executable map.
    incomplete: BTreeMap<u32, Arc<SkillRuleSpec>>,
    reviewed: BTreeMap<u32, ReviewedSkillCoverage>,
}
impl SkillRuleCatalog {
    pub fn read_csv(data: &[u8]) -> Result<Self, String> {
        let mut reader = csv::ReaderBuilder::new().flexible(true).from_reader(data);
        let mut catalog = Self::default();
        let mut seen = HashSet::new();
        for row in reader.deserialize::<CsvRule>() {
            let row = row.map_err(|e| e.to_string())?;
            if row.attack_type.trim().is_empty()
                && row.formula.trim().is_empty()
                && row.level.trim().is_empty()
            {
                continue;
            }
            let id = row
                .id
                .trim()
                .parse::<NonZeroU32>()
                .map_err(|_| "invalid skill ID")?;
            if !seen.insert(id) {
                return Err(format!("duplicate skill rule {id}"));
            }
            // Explicit zero or malformed level remains a data error, unlike
            // absent Slv. Do not silently turn malformed source into a gap.
            if !row.level.trim().is_empty() && field::<u16>(&row.level, 0)? == 0 {
                return Err(format!("skill {id}: invalid skill level"));
            }
            let spec = row.spec().map_err(|e| format!("skill {id}: {e}"))?;
            let gap = SkillSourceGap::from_spec(&spec);
            if gap.missing_max_level || gap.missing_main_formula {
                catalog.incomplete.insert(id.get(), Arc::new(spec));
                continue;
            }
            let rule = SkillRule::compile(spec).map_err(|e| format!("skill {id}: {e}"))?;
            catalog
                .rules
                .insert(SkillId(Id::Official(id)), Arc::new(rule));
        }
        Ok(catalog)
    }
    /// Reviewed supplemental rules only repair incomplete source records.
    /// Existing complete upstream rules always win; this is not a custom overlay.
    pub fn with_reviewed_supplements(
        self,
        skills: &crate::skills::SkillIndex,
    ) -> Result<Self, String> {
        self.with_reviewed_supplements_from(
            skills,
            include_bytes!("../../../data/json/skill_rule_supplements.json"),
        )
    }
    pub fn with_reviewed_supplements_from(
        mut self,
        skills: &crate::skills::SkillIndex,
        data: &[u8],
    ) -> Result<Self, String> {
        let rows: BTreeMap<u32, ReviewedSupplement> =
            serde_json::from_slice(data).map_err(|e| e.to_string())?;
        for (id, row) in rows {
            let key = SkillId(Id::Official(
                NonZeroU32::new(id).ok_or("invalid supplemental skill ID")?,
            ));
            if self.rules.contains_key(&key) {
                continue;
            }
            if !skills
                .labels()
                .iter()
                .any(|label| label.id.get() == id && label.code == row.code)
            {
                continue;
            }
            let mut spec = match self.incomplete.get(&id) {
                Some(original) => (**original).clone(),
                None => CsvRule::default().spec()?,
            };
            if spec.max_level == 0 {
                spec.max_level = row.max_level;
            }
            if spec.formula.trim().is_empty() {
                if let Some(formula) = row.formula {
                    spec.formula = formula;
                    spec.kind = row.kind.ok_or("supplemental formula missing kind")?;
                    spec.element = row.element.ok_or("supplemental formula missing element")?;
                    spec.hits = row.hits.ok_or("supplemental formula missing hit count")?;
                    spec.ranged = row.ranged.unwrap_or(false);
                    spec.special_ranged_weapons = row.special_ranged_weapons;
                    spec.special_formula = row.special_formula;
                    spec.special_target_conditions = row.special_target_conditions;
                    spec.special_atk_formula = row.special_atk_formula;
                }
            }
            if let Some(ranged) = row.ranged {
                spec.ranged = ranged;
            }
            spec.required_weapon_classes = row.required_weapon_classes;
            self.reviewed.insert(id, row.coverage);
            let gap = SkillSourceGap::from_spec(&spec);
            if gap.missing_max_level || gap.missing_main_formula {
                self.incomplete.insert(id, Arc::new(spec));
            } else {
                let rule = SkillRule::compile(spec)
                    .map_err(|e| format!("supplemental skill {id}: {e}"))?;
                self.rules.insert(key, Arc::new(rule));
                self.incomplete.remove(&id);
            }
        }
        Ok(self)
    }
    /// Explicit, source-guarded corrections of proved source defects.
    /// Raw CSV remains unchanged for a faithful frozen oracle. If an upstream
    /// rule changes independently, never overwrite the new rule implicitly.
    pub fn with_reviewed_corrections(
        self,
        skills: &crate::skills::SkillIndex,
    ) -> Result<Self, String> {
        self.with_reviewed_corrections_from(
            skills,
            include_bytes!("../../../data/json/skill_rule_corrections.json"),
        )
    }
    pub fn with_reviewed_corrections_from(
        mut self,
        skills: &crate::skills::SkillIndex,
        data: &[u8],
    ) -> Result<Self, String> {
        let rows: BTreeMap<u32, ReviewedCorrection> =
            serde_json::from_slice(data).map_err(|e| e.to_string())?;
        for (id, correction) in rows {
            if !skills
                .labels()
                .iter()
                .any(|label| label.id.get() == id && label.code == correction.code)
            {
                continue;
            }
            let key = SkillId(Id::Official(
                NonZeroU32::new(id).ok_or("invalid correction skill ID")?,
            ));
            let Some(rule) = self.get(&key) else {
                continue;
            };
            let mut spec = rule.spec().clone();
            if spec.formula != correction.expected_formula
                || spec.hits != correction.expected_hits
                || spec.element != correction.expected_element
            {
                continue;
            }
            spec.hits = correction.hits;
            spec.element = correction.element;
            let rule =
                SkillRule::compile(spec).map_err(|e| format!("corrected skill {id}: {e}"))?;
            self.rules.insert(key, Arc::new(rule));
            self.reviewed.insert(id, correction.coverage);
        }
        Ok(self)
    }

    pub fn reviewed_coverage(&self, id: &SkillId) -> Option<&ReviewedSkillCoverage> {
        match id.0 {
            Id::Official(id) => self.reviewed.get(&id.get()),
            Id::Custom(_) => None,
        }
    }
    pub fn get(&self, id: &SkillId) -> Option<&SkillRule> {
        self.rules.get(id).map(Arc::as_ref)
    }
    /// Includes known incomplete official source IDs, excluding ordinary
    /// non-damage skill labels and absent identities.
    pub fn contains_source_rule(&self, id: &SkillId) -> bool {
        self.get(id).is_some() || self.source_draft(id).is_some()
    }
    /// Partial original fields for explicit user override editing ONLY.
    /// Never treat this as a compiled rule or assume a missing field's value.
    pub fn source_draft(&self, id: &SkillId) -> Option<&SkillRuleSpec> {
        match id.0 {
            Id::Official(id) => self.incomplete.get(&id.get()).map(Arc::as_ref),
            Id::Custom(_) => None,
        }
    }
    pub fn source_gap(&self, id: &SkillId) -> Option<SkillSourceGap> {
        self.source_draft(id).map(SkillSourceGap::from_spec)
    }
    /// Deterministic official-source evidence, unaffected by user overlays.
    pub fn incomplete_source_ids(&self) -> impl Iterator<Item = (u32, SkillSourceGap)> + '_ {
        self.incomplete
            .iter()
            .map(|(&id, spec)| (id, SkillSourceGap::from_spec(spec)))
    }
    pub fn len(&self) -> usize {
        self.rules.len()
    }
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }
    pub fn with_rule(&self, id: SkillId, spec: SkillRuleSpec) -> Result<Self, String> {
        let rule = Arc::new(SkillRule::compile(spec)?);
        let mut next = self.clone();
        if let Id::Official(n) = id.0 {
            next.reviewed.remove(&n.get());
        }
        next.rules.insert(id, rule);
        Ok(next)
    }
    pub fn without_rule(&self, id: &SkillId) -> Self {
        let mut next = self.clone();
        next.rules.remove(id);
        next
    }
}

pub struct SkillDamageEnvironment<'a> {
    pub tables: &'a crate::combat_tables::CombatTables,
    pub inputs: crate::attack::AttackInputs,
    pub base: &'a AttackBase,
    pub effects: &'a crate::aggregation::AggregatedEffects,
    pub target_damage: crate::damage::TargetDamage,
    pub special: crate::damage::SpecialDamage,
    pub learned: &'a HashMap<u32, i128>,
    pub used: &'a HashSet<u32>,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SkillDamage {
    pub raw_segments: Vec<crate::damage::DamageSegment>,
    /// The original display may collapse repeated split-combo records.
    pub display_indices: Vec<usize>,
    pub total_damage_min: i64,
    pub total_damage: i64,
}
impl SkillPlan {
    pub fn calculate(&self, env: &SkillDamageEnvironment<'_>) -> Result<SkillDamage, String> {
        if self.segments.is_empty() {
            return Err("empty skill plan".into());
        }
        let raw_segments = self
            .segments
            .iter()
            .map(|segment| {
                // An explicitly different attack kind can also carry a different
                // element. Recompute its attack base with the segment element;
                // legacy same-kind combos retain their frozen pipeline.
                let mut inputs = env.inputs;
                let alternate;
                let base = if segment.input.kind != self.segments[0].input.kind {
                    inputs.attack_element = segment.input.attack_element;
                    alternate = crate::attack::calculate_attack_base(
                        env.tables,
                        inputs,
                        env.effects,
                        env.used,
                    )
                    .map_err(str::to_owned)?;
                    &alternate
                } else {
                    env.base
                };
                crate::damage::calculate_damage_segment(
                    env.tables,
                    inputs,
                    base,
                    env.effects,
                    segment.input,
                    env.target_damage,
                    env.special,
                    env.learned,
                    env.used,
                )
                .map_err(str::to_owned)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let split = raw_segments
            .iter()
            .enumerate()
            .skip(1)
            .find(|(index, segment)| {
                self.segments[*index].label == SegmentLabel::SplitCombo
                    && segment.times > 1
                    && segment.damage_by_hit.checked_mul(i64::from(segment.times))
                        == Some(segment.total_damage)
            });
        let display_indices = if let Some((index, _)) = split {
            vec![0, index]
        } else {
            (0..raw_segments.len()).collect()
        };
        let mut total_damage = 0i64;
        let mut total_damage_min = 0i64;
        for &index in &display_indices {
            total_damage = total_damage
                .checked_add(raw_segments[index].total_damage)
                .ok_or("total damage overflow")?;
            total_damage_min = total_damage_min
                .checked_add(raw_segments[index].total_damage_min)
                .ok_or("total damage overflow")?;
        }
        Ok(SkillDamage {
            raw_segments,
            display_indices,
            total_damage_min,
            total_damage,
        })
    }
}
