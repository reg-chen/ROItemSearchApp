//! Semantic lowering for the frozen equipment parser. No evaluation or aggregation.
use crate::script::{Call, Expr, ScriptLine, Statement};
use std::collections::HashMap;
use std::num::NonZeroU64;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Add,
    Subtract,
}

impl Sign {
    fn inverted(self) -> Self {
        match self {
            Self::Add => Self::Subtract,
            Self::Subtract => Self::Add,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Flat,
    Percent,
    Milliseconds,
    Permille,
    // Python's val // 10 before applying the opcode sign.
    TenthsFloor,
    // Python's val / 10, retaining fractional CRI.
    TenthsExact,
    // No interpretation until the parameter is explicitly reviewed.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Neutral,
    Outgoing,
    Incoming,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectorKind {
    Skill,
    Race,
    Element,
    Size,
    Class,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectorValue {
    Id(u32),
    Expression(Expr),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Global,
    Selected(SelectorKind, SelectorValue),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DamageKind {
    Physical,
    Magical,
    Any,
    // Attack element is distinct from the opponent's element.
    MagicAttackElement,
    Melee,
    Ranged,
    Hit,
    Critical,
    Bow,
    SkillEquipment,
    SkillPassive,
    SkillReceived,
    SpecificMonsterPhysical,
    SpecificMonsterMagical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DefenseKind {
    PhysicalDefense,
    MagicDefense,
    PhysicalResistance,
    MagicResistance,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Metric {
    Parameter(u32),
    Damage(DamageKind),
    Ignore(DefenseKind),
    AfterSkillDelay,
    VariableCast,
    FixedCast,
    SkillCooldown,
    Experience,
    DropRate,
    AmmoAtk,
    CannonballAtk,
    MasteryAtk,
    KamuiAtk,
    GuideAttack,
    HealingGiven,
    HealingReceived,
    SpConsumption,
    ElementResistance,
    RaceCritical,
    MeleeReflect,
    MagicReflect,
    ReflectResistance,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Flag {
    UninterruptibleCast,
    MagicImmune,
    NoGemstone,
    NoMadogearFuel,
    NoKnockback,
    Clairvoyance,
    Reincarnation,
    SplashAttack,
    PerfectSizeModifier,
    Investigate,
    EnergyCoat,
}

impl Flag {
    /// Frozen SetInvestigate additionally marks skill 266 as used.
    pub fn used_skill(self) -> Option<u32> {
        match self {
            Self::Investigate => Some(266),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pool {
    Hp,
    Sp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Modifier {
    pub metric: Metric,
    pub target: Target,
    pub direction: Direction,
    pub unit: Unit,
    pub sign: Sign,
    pub amount: Expr,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Modify(Modifier),
    Flag(Flag),
    GrantSkill {
        skill: SelectorValue,
        level: Expr,
    },
    UseSkill(SelectorValue),
    SetTemporary {
        index: Expr,
        value: Expr,
    },
    Drain {
        pool: Pool,
        sign: Sign,
        chance: Expr,
        damage_percent: Option<Expr>,
    },
    Status {
        id: Expr,
        duration: Option<Expr>,
        chance: Option<Expr>,
    },
}

/// Raw opcode and arguments remain available for parity traces and diagnostics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MappedCall {
    pub call: Call,
    pub actions: Vec<Action>,
}

fn literal(expr: &Expr) -> Option<u32> {
    match expr {
        Expr::Number(n) => n.parse().ok(),
        _ => None,
    }
}

fn selector(expr: &Expr) -> SelectorValue {
    literal(expr).map_or_else(
        || SelectorValue::Expression(expr.clone()),
        SelectorValue::Id,
    )
}

fn selected(kind: SelectorKind, expr: &Expr) -> Target {
    Target::Selected(kind, selector(expr))
}

fn number(value: u32) -> Expr {
    Expr::Number(value.to_string())
}

fn param_semantics(id: u32, sign: Sign) -> (Unit, Sign) {
    match id {
        51 | 52 => (Unit::TenthsFloor, sign),
        167 | 301 => (Unit::Percent, sign.inverted()),
        111 | 112 | 113 | 114 | 140 | 207 => (Unit::Percent, sign),
        41 | 45 | 47 | 49 | 50 | 54 | 103..=110 | 200 | 234..=239 | 242..=245 | 253 | 254 | 302 => {
            (Unit::Flat, sign)
        }
        _ => (Unit::Unknown, sign),
    }
}

struct Lower<'a> {
    call: &'a Call,
}

impl Lower<'_> {
    fn fail(&self, reason: &str) -> String {
        format!("{}: {reason}", self.call.opcode)
    }

    fn arity(&self, allowed: &[usize]) -> Result<(), String> {
        if allowed.contains(&self.call.args.len()) {
            Ok(())
        } else {
            Err(self.fail("unsupported argument count"))
        }
    }

    fn id(&self, index: usize) -> Result<u32, String> {
        self.call
            .args
            .get(index)
            .and_then(literal)
            .ok_or_else(|| self.fail("expected literal selector"))
    }

    fn direction(&self, index: usize) -> Result<Direction, String> {
        match self.id(index)? {
            0 => Ok(Direction::Incoming),
            1 => Ok(Direction::Outgoing),
            _ => Err(self.fail("unsupported damage direction")),
        }
    }

    fn modifier(
        &self,
        metric: Metric,
        target: Target,
        direction: Direction,
        unit: Unit,
        sign: Sign,
        index: usize,
    ) -> Action {
        Action::Modify(Modifier {
            metric,
            target,
            direction,
            unit,
            sign,
            amount: self.call.args[index].clone(),
        })
    }

    fn direct(&self, metric: Metric, unit: Unit, sign: Sign) -> Result<Action, String> {
        self.arity(&[1])?;
        let direction = if matches!(metric, Metric::Damage(_)) {
            Direction::Outgoing
        } else {
            Direction::Neutral
        };
        Ok(self.modifier(metric, Target::Global, direction, unit, sign, 0))
    }

    fn target(
        &self,
        metric: Metric,
        kind: SelectorKind,
        direction: Direction,
        unit: Unit,
        sign: Sign,
    ) -> Result<Action, String> {
        // Four frozen lowercase attribute-resistance calls carry a third argument.
        // The Python branch reads only selectors[0] and amount[1]; MappedCall
        // retains the unused argument for source/parity traces.
        if matches!(
            self.call.opcode.as_str(),
            "addattrtolerace" | "subattrtolerace"
        ) {
            self.arity(&[2, 3])?;
        } else {
            self.arity(&[2])?;
        }
        // Only the original split_lua_args/map_int_arg branches evaluate selectors.
        let dynamic = matches!(
            self.call.opcode.as_str(),
            "AddSkillSP"
                | "SubSkillSP"
                | "AddAttrTolerace"
                | "SubAttrTolerace"
                | "addattrtolerace"
                | "subattrtolerace"
                | "AddRaceTolerace"
                | "SubRaceTolerace"
                | "RaceAddDamageSelf"
                | "RaceSubDamageSelf"
                | "AddCRIPercent_Race"
                | "SubCRIPercent_Race"
        );
        if !dynamic {
            self.id(0)?;
        }
        Ok(self.modifier(
            metric,
            selected(kind, &self.call.args[0]),
            direction,
            unit,
            sign,
            1,
        ))
    }

    fn directed(
        &self,
        kind: DamageKind,
        target_kind: Option<SelectorKind>,
        direction_index: usize,
        outgoing_only: bool,
        sign: Sign,
    ) -> Result<Action, String> {
        self.arity(&[if target_kind.is_some() { 3 } else { 2 }])?;
        let direction = self.direction(direction_index)?;
        if outgoing_only && direction != Direction::Outgoing {
            return Err(self.fail("only outgoing damage supported by frozen parser"));
        }
        let target = if let Some(kind) = target_kind {
            Target::Selected(kind, SelectorValue::Id(self.id(1 - direction_index)?))
        } else {
            Target::Global
        };
        let metric = if kind == DamageKind::SkillEquipment && direction == Direction::Incoming {
            Metric::Damage(DamageKind::SkillReceived)
        } else {
            Metric::Damage(kind)
        };
        Ok(self.modifier(
            metric,
            target,
            direction,
            Unit::Percent,
            sign,
            self.call.args.len() - 1,
        ))
    }

    fn fixed_ignore(&self, kind: SelectorKind) -> Result<Action, String> {
        self.arity(&[1])?;
        Ok(Action::Modify(Modifier {
            metric: Metric::Ignore(DefenseKind::PhysicalDefense),
            target: Target::Selected(kind, SelectorValue::Id(self.id(0)?)),
            direction: Direction::Outgoing,
            unit: Unit::Percent,
            sign: Sign::Add,
            amount: number(100),
        }))
    }

    fn paired(&self, name: &str, sign: Sign) -> Result<Action, String> {
        use DamageKind as D;
        use DefenseKind as F;
        use Direction::{Incoming, Neutral, Outgoing};
        use Metric as M;
        use SelectorKind as S;
        use Unit::{Flat, Milliseconds, Percent, Permille, TenthsExact};
        match name {
            "ExtParam" => {
                self.arity(&[3])?;
                let id = self.id(1)?;
                self.id(0)?;
                let (unit, sign) = param_semantics(id, sign);
                Ok(self.modifier(M::Parameter(id), Target::Global, Neutral, unit, sign, 2))
            }
            "SpellDelay" => self.direct(M::AfterSkillDelay, Percent, sign),
            "SpellCastTime" => self.direct(M::VariableCast, Percent, sign),
            "SFCTEquipAmount" | "SFCTEquipPermill" => {
                self.arity(&[2, 3])?;
                let amount = self.call.args.len() - 2;
                self.id(amount + 1)?;
                if amount == 1 {
                    self.id(0)?;
                }
                let unit = if name == "SFCTEquipAmount" {
                    Milliseconds
                } else {
                    Permille
                };
                Ok(self.modifier(M::FixedCast, Target::Global, Neutral, unit, sign, amount))
            }
            "Damage_SKID" => self.directed(D::SkillEquipment, Some(S::Skill), 0, false, sign),
            "Damage_passive_SKID" => self.directed(D::SkillPassive, Some(S::Skill), 0, true, sign),
            "SkillDelay" => self.target(M::SkillCooldown, S::Skill, Neutral, Milliseconds, sign),
            "SpecificSpellCastTime" => {
                self.target(M::VariableCast, S::Skill, Neutral, Percent, sign)
            }
            "EXPPercent_KillRace" => self.target(M::Experience, S::Race, Neutral, Percent, sign),
            "ReceiveItem_Equip" => self.direct(M::DropRate, Percent, sign),
            "SkillMDamage" => self.target(
                M::Damage(D::MagicAttackElement),
                S::Element,
                Outgoing,
                Percent,
                sign,
            ),
            "MDamage_Size" => self.directed(D::Magical, Some(S::Size), 0, false, sign),
            "Mdamage_Race" => self.target(M::Damage(D::Magical), S::Race, Outgoing, Percent, sign),
            "MDamage_Property" => self.directed(D::Magical, Some(S::Element), 0, false, sign),
            "Mdamage_Class" => {
                self.target(M::Damage(D::Magical), S::Class, Outgoing, Percent, sign)
            }
            "Ignore_MRES_RacePercent" => self.target(
                M::Ignore(F::MagicResistance),
                S::Race,
                Outgoing,
                Percent,
                sign,
            ),
            "Ignore_RES_RacePercent" => self.target(
                M::Ignore(F::PhysicalResistance),
                S::Race,
                Outgoing,
                Percent,
                sign,
            ),
            "MonsterMAtkPercent" if sign == Sign::Subtract => {
                self.direct(M::Damage(D::SpecificMonsterMagical), Percent, sign)
            }
            "MonsterAtkPercent" if sign == Sign::Subtract => {
                self.direct(M::Damage(D::SpecificMonsterPhysical), Percent, sign)
            }
            "GuideAttack" if sign == Sign::Add => self.direct(M::GuideAttack, Percent, sign),
            "Damage_HIT" => self.directed(D::Hit, None, 0, true, sign),
            "MeleeAttackDamage" => self.directed(D::Melee, None, 0, false, sign),
            "RangeAttackDamage" => self.directed(D::Ranged, None, 0, false, sign),
            "BowAttackDamage" if sign == Sign::Add => self.directed(D::Bow, None, 0, true, sign),
            "Damage_CRI" => self.directed(D::Critical, None, 0, true, sign),
            "Damage_Size" => self.directed(D::Physical, Some(S::Size), 0, false, sign),
            "Damage_Property" => self.directed(D::Physical, Some(S::Element), 0, false, sign),
            "HealValue" => self.direct(M::HealingGiven, Percent, sign),
            "HealModifyPercent" => self.direct(M::HealingReceived, Percent, sign),
            "HPdrain" | "SPdrain" => {
                self.arity(&[1, 2])?;
                Ok(Action::Drain {
                    pool: if name == "HPdrain" {
                        Pool::Hp
                    } else {
                        Pool::Sp
                    },
                    sign,
                    chance: self.call.args[0].clone(),
                    damage_percent: self.call.args.get(1).cloned(),
                })
            }
            "SPconsumption" => self.direct(M::SpConsumption, Percent, sign),
            "SkillSP" => self.target(M::SpConsumption, S::Skill, Neutral, Flat, sign),
            "AttrTolerace" => {
                self.target(M::ElementResistance, S::Element, Incoming, Percent, sign)
            }
            "RaceTolerace" => self.target(
                M::Damage(D::Any),
                S::Race,
                Incoming,
                Percent,
                sign.inverted(),
            ),
            "CRIPercent_Race" => self.target(M::RaceCritical, S::Race, Outgoing, TenthsExact, sign),
            "MeleeAttackReflect" => self.direct(M::MeleeReflect, Percent, sign),
            "ReflectMagic" => self.direct(M::MagicReflect, Percent, sign),
            "ReflectTolerace" => self.direct(M::ReflectResistance, Percent, sign),
            _ => Err(self.fail("unmapped opcode")),
        }
    }

    fn lower(&self) -> Result<Vec<Action>, String> {
        use DamageKind as D;
        use DefenseKind as F;
        use Direction::{Incoming, Neutral, Outgoing};
        use Metric as M;
        use SelectorKind as S;
        use Sign::{Add, Subtract};
        use Unit::{Flat, Percent};
        let op = self.call.opcode.as_str();
        let action = if let Some(name) = op.strip_prefix("Add") {
            if name == "Neverknockback" {
                Action::Flag(Flag::NoKnockback)
            } else {
                self.paired(name, Add)?
            }
        } else if let Some(name) = op.strip_prefix("Sub") {
            self.paired(name, Subtract)?
        } else {
            match op {
                "RaceAddDamage" | "RaceSubDamage" => self.target(
                    M::Damage(D::Physical),
                    S::Race,
                    Outgoing,
                    Percent,
                    if op == "RaceAddDamage" { Add } else { Subtract },
                )?,
                "RaceAddDamageSelf" | "RaceSubDamageSelf" => self.target(
                    M::Damage(D::Any),
                    S::Race,
                    Incoming,
                    Percent,
                    if op == "RaceAddDamageSelf" {
                        Add
                    } else {
                        Subtract
                    },
                )?,
                "ClassAddDamage" | "ClassSubDamage" => self.directed(
                    D::Physical,
                    Some(S::Class),
                    1,
                    false,
                    if op == "ClassAddDamage" {
                        Add
                    } else {
                        Subtract
                    },
                )?,
                "SetIgnoreDEFClass" => self.fixed_ignore(S::Class)?,
                "SetIgnoreDEFRace" => self.fixed_ignore(S::Race)?,
                "SetIgnoreDefClass_Percent" => self.target(
                    M::Ignore(F::PhysicalDefense),
                    S::Class,
                    Outgoing,
                    Percent,
                    Add,
                )?,
                "SetIgnoreDefRace_Percent" => self.target(
                    M::Ignore(F::PhysicalDefense),
                    S::Race,
                    Outgoing,
                    Percent,
                    Add,
                )?,
                "SetIgnoreMdefClass" => {
                    self.target(M::Ignore(F::MagicDefense), S::Class, Outgoing, Percent, Add)?
                }
                "SetIgnoreMdefRace" => {
                    self.target(M::Ignore(F::MagicDefense), S::Race, Outgoing, Percent, Add)?
                }
                "MonsterMAtkPercent" => {
                    self.direct(M::Damage(D::SpecificMonsterMagical), Percent, Add)?
                }
                "MonsterAtkPercent" => {
                    self.direct(M::Damage(D::SpecificMonsterPhysical), Percent, Add)?
                }
                "WeaponMasteryATK" => self.direct(M::MasteryAtk, Flat, Add)?,
                "Kamui_SpecialATK" => self.direct(M::KamuiAtk, Flat, Add)?,
                "addspconsumption" | "subspconsumption" => {
                    self.arity(&[2])?;
                    self.modifier(
                        M::SpConsumption,
                        selected(S::Skill, &self.call.args[1]),
                        Neutral,
                        Percent,
                        if op == "addspconsumption" {
                            Add
                        } else {
                            Subtract
                        },
                        0,
                    )
                }
                "addattrtolerace" | "subattrtolerace" => self.target(
                    M::ElementResistance,
                    S::Element,
                    Incoming,
                    Percent,
                    if op == "addattrtolerace" {
                        Add
                    } else {
                        Subtract
                    },
                )?,
                "EnableSkill" => {
                    self.arity(&[2])?;
                    Action::GrantSkill {
                        skill: selector(&self.call.args[0]),
                        level: self.call.args[1].clone(),
                    }
                }
                "UseSkill" => {
                    self.arity(&[1])?;
                    Action::UseSkill(SelectorValue::Id(self.id(0)?))
                }
                "SetEquipTempValue" => {
                    self.arity(&[2])?;
                    Action::SetTemporary {
                        index: self.call.args[0].clone(),
                        value: self.call.args[1].clone(),
                    }
                }
                "Condition" => {
                    self.arity(&[1, 2, 3])?;
                    Action::Status {
                        id: self.call.args[0].clone(),
                        duration: self.call.args.get(1).cloned(),
                        chance: self.call.args.get(2).cloned(),
                    }
                }
                "PerfectDamage" => {
                    self.arity(&[1])?;
                    if self.id(0)? != 1 {
                        return Err(self.fail("unsupported PerfectDamage argument"));
                    }
                    Action::Flag(Flag::PerfectSizeModifier)
                }
                "SetInvestigate" => {
                    self.arity(&[0])?;
                    return Ok(vec![
                        Action::Flag(Flag::Investigate),
                        Action::Modify(Modifier {
                            metric: M::Ignore(F::PhysicalDefense),
                            target: Target::Selected(S::Race, SelectorValue::Id(9999)),
                            direction: Outgoing,
                            unit: Percent,
                            sign: Add,
                            amount: number(100),
                        }),
                    ]);
                }
                "EnergyCoat" => {
                    self.arity(&[0])?;
                    Action::Flag(Flag::EnergyCoat)
                }
                "NoDispell" => Action::Flag(Flag::UninterruptibleCast),
                "Magicimmune" => Action::Flag(Flag::MagicImmune),
                "NoJamstone" => Action::Flag(Flag::NoGemstone),
                "NoMadogearfuel" => Action::Flag(Flag::NoMadogearFuel),
                "Clairvoyance" => Action::Flag(Flag::Clairvoyance),
                "Reincarnation" => Action::Flag(Flag::Reincarnation),
                "SplashAttack" => Action::Flag(Flag::SplashAttack),
                _ => return Err(self.fail("unmapped opcode")),
            }
        };
        Ok(vec![action])
    }
}

impl MappedCall {
    pub fn lower(call: Call) -> Result<Self, String> {
        let actions = Lower { call: &call }.lower()?;
        Ok(Self { call, actions })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Instruction {
    Mapped(MappedCall),
    Unmapped { call: Call, error: String },
    Control(Statement),
}

/// Identity of an effect program, independent of its display label.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EffectOrigin {
    Item(NonZeroU64),
    Buff(u128),
    PassiveSkill(u32),
    SlotNote(u16),
    SkillTrigger(u128),
    AttackTrigger(u128),
}

#[derive(Debug, PartialEq, Eq)]
pub struct EquipmentInstruction {
    pub origin: EffectOrigin,
    pub line: usize,
    pub source: String,
    pub instruction: Arc<Instruction>,
}

/// Catalog-local immutable AST/action pool. The key is merely a lookup
/// accelerator: structural equality decides sharing, including unknown syntax.
#[derive(Default)]
pub(crate) struct InstructionPool(HashMap<String, Vec<Arc<Instruction>>>);

impl InstructionPool {
    pub(crate) fn share(&mut self, program: &mut [EquipmentInstruction]) {
        for line in program {
            let key = line.source.split("--").next().unwrap_or("").trim();
            if let Some(entries) = self.0.get_mut(key) {
                if let Some(existing) = entries.iter().find(|entry| **entry == line.instruction) {
                    line.instruction = existing.clone();
                } else {
                    entries.push(line.instruction.clone());
                }
            } else {
                self.0
                    .insert(key.to_owned(), vec![line.instruction.clone()]);
            }
        }
    }
}

/// Keep the program's control flow rather than flattening inactive branches.
pub fn lower_equipment(item: NonZeroU64, lines: Vec<ScriptLine>) -> Vec<EquipmentInstruction> {
    lower_program(EffectOrigin::Item(item), lines)
}

/// The same AST and semantics serve non-equipment effect programs as well.
pub fn lower_program(origin: EffectOrigin, lines: Vec<ScriptLine>) -> Vec<EquipmentInstruction> {
    lines
        .into_iter()
        .map(|line| {
            let instruction = match line.statement {
                Statement::Invoke(call) => match MappedCall::lower(call.clone()) {
                    Ok(mapped) => Instruction::Mapped(mapped),
                    Err(error) => Instruction::Unmapped { call, error },
                },
                statement => Instruction::Control(statement),
            };
            EquipmentInstruction {
                origin,
                line: line.line,
                source: line.source,
                instruction: Arc::new(instruction),
            }
        })
        .collect()
}

#[cfg(test)]
mod sharing_tests {
    use super::*;
    use crate::script::parse_lines;

    #[test]
    fn shared_semantics_keep_per_occurrence_origin_and_source() {
        let mut pool = InstructionPool::default();
        let a = NonZeroU64::new(1).unwrap();
        let b = NonZeroU64::new(2).unwrap();
        let mut first = lower_equipment(a, parse_lines("AddDamage_SKID(1, 5227, 7) -- first", 1));
        let mut second =
            lower_equipment(b, parse_lines(" AddDamage_SKID(1, 5227, 7) -- second", 20));
        let mut different = lower_equipment(b, parse_lines("AddDamage_SKID(1, 5227, 8)", 20));
        assert!(matches!(
            first[0].instruction.as_ref(),
            Instruction::Mapped(_)
        ));
        pool.share(&mut first);
        pool.share(&mut second);
        pool.share(&mut different);
        assert!(Arc::ptr_eq(&first[0].instruction, &second[0].instruction));
        assert!(!Arc::ptr_eq(
            &first[0].instruction,
            &different[0].instruction
        ));
        assert_eq!(first[0].origin, EffectOrigin::Item(a));
        assert_eq!(second[0].origin, EffectOrigin::Item(b));
        assert_eq!(second[0].line, 20);
        assert_eq!(second[0].source, " AddDamage_SKID(1, 5227, 7) -- second");
    }

    #[test]
    fn identical_lookup_key_does_not_alias_different_instructions() {
        let mut pool = InstructionPool::default();
        let item = NonZeroU64::new(1).unwrap();
        let mut first = lower_equipment(item, parse_lines("if 1 then", 1));
        let mut second = lower_equipment(item, parse_lines("if 2 then", 2));
        second[0].source = first[0].source.clone();
        pool.share(&mut first);
        pool.share(&mut second);
        assert_ne!(first[0].instruction, second[0].instruction);
    }
}
