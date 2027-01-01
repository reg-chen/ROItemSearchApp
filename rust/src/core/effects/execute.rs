//! Execute lowered equipment instructions without aggregating damage or stats.
use crate::effects::{
    Action, Direction, EffectOrigin, EquipmentInstruction, Flag, Instruction, MappedCall, Metric,
    Pool, SelectorKind, SelectorValue, Sign, Target, Unit,
};
use crate::eval::{amount, evaluate, floor_div, Context, Scope, Value};
use crate::script::{Expr, Statement};

#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum ResolvedTarget {
    Global,
    Selected(SelectorKind, u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedModifier {
    pub metric: Metric,
    pub target: ResolvedTarget,
    pub direction: Direction,
    pub unit: Unit,
    pub sign: Sign,
    pub raw_value: i128,
    /// Exact signed numerator in the source unit; don't merge differing units.
    pub numerator: i128,
    pub divisor: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EvaluatedAction {
    Modify(ResolvedModifier),
    Flag(Flag),
    GrantSkill {
        skill: u32,
        level: i128,
    },
    UseSkill(u32),
    SetTemporary {
        index: i128,
        value: i128,
    },
    Drain {
        pool: Pool,
        sign: Sign,
        chance: i128,
        damage_percent: Option<i128>,
    },
    Status {
        id: u32,
        duration: Option<i128>,
        chance: Option<i128>,
    },
}

fn selector(value: &SelectorValue, context: &Context, scope: &Scope) -> Result<u32, String> {
    match value {
        SelectorValue::Id(id) => Ok(*id),
        SelectorValue::Expression(expr) => id(expr, context, scope),
    }
}

fn id(expr: &Expr, context: &Context, scope: &Scope) -> Result<u32, String> {
    u32::try_from(amount(expr, context, scope)?).map_err(|_| "selector outside u32 range".into())
}

fn signed(value: i128, sign: Sign) -> Result<i128, String> {
    match sign {
        Sign::Add => Ok(value),
        Sign::Subtract => value
            .checked_neg()
            .ok_or_else(|| "signed modifier overflow".into()),
    }
}

/// Shared by scripts and trigger callers. Each action is evaluated independently;
/// an invalid action is reported rather than silently replaced by zero.
pub fn evaluate_action(
    action: &Action,
    context: &mut Context,
    scope: &mut Scope,
) -> Result<EvaluatedAction, String> {
    let result = match action {
        Action::Modify(modifier) => {
            let target = match &modifier.target {
                Target::Global => ResolvedTarget::Global,
                Target::Selected(kind, value) => {
                    ResolvedTarget::Selected(*kind, selector(value, context, scope)?)
                }
            };
            let raw_value = amount(&modifier.amount, context, scope)?;
            let (numerator, divisor) = match modifier.unit {
                Unit::TenthsFloor => (floor_div(raw_value, 10)?, 1),
                Unit::TenthsExact => (raw_value, 10),
                Unit::Unknown => return Err("unreviewed modifier unit".into()),
                _ => (raw_value, 1),
            };
            EvaluatedAction::Modify(ResolvedModifier {
                metric: modifier.metric,
                target,
                direction: modifier.direction,
                unit: modifier.unit,
                sign: modifier.sign,
                raw_value,
                numerator: signed(numerator, modifier.sign)?,
                divisor,
            })
        }
        Action::Flag(flag) => {
            if let Some(skill) = flag.used_skill() {
                context.used_skills.insert(skill);
            }
            EvaluatedAction::Flag(*flag)
        }
        Action::GrantSkill { skill, level } => {
            let skill = selector(skill, context, scope)?;
            let level = amount(level, context, scope)?
                .max(context.enabled_skills.get(&skill).copied().unwrap_or(0));
            context.grant_skill(skill, level);
            EvaluatedAction::GrantSkill { skill, level }
        }
        Action::UseSkill(skill) => {
            let skill = selector(skill, context, scope)?;
            context.used_skills.insert(skill);
            EvaluatedAction::UseSkill(skill)
        }
        Action::SetTemporary { index, value } => {
            let index = amount(index, context, scope)?;
            let value = amount(value, context, scope)?;
            scope.temporary.insert(index, value);
            EvaluatedAction::SetTemporary { index, value }
        }
        Action::Drain {
            pool,
            sign,
            chance,
            damage_percent,
        } => EvaluatedAction::Drain {
            pool: *pool,
            sign: *sign,
            chance: amount(chance, context, scope)?,
            damage_percent: damage_percent
                .as_ref()
                .map(|expr| amount(expr, context, scope))
                .transpose()?,
        },
        Action::Status {
            id: status,
            duration,
            chance,
        } => EvaluatedAction::Status {
            id: id(status, context, scope)?,
            duration: duration
                .as_ref()
                .map(|expr| amount(expr, context, scope))
                .transpose()?,
            chance: chance
                .as_ref()
                .map(|expr| amount(expr, context, scope))
                .transpose()?,
        },
    };
    Ok(result)
}

pub fn evaluate_call(
    mapped: &MappedCall,
    context: &mut Context,
    scope: &mut Scope,
) -> Vec<Result<EvaluatedAction, String>> {
    mapped
        .actions
        .iter()
        .map(|action| evaluate_action(action, context, scope))
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub origin: EffectOrigin,
    pub line: usize,
    pub source: String,
}

impl From<&EquipmentInstruction> for Source {
    fn from(line: &EquipmentInstruction) -> Self {
        Self {
            origin: line.origin,
            line: line.line,
            source: line.source.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub source: Source,
    pub action: EvaluatedAction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub source: Source,
    pub error: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub events: Vec<Event>,
    pub diagnostics: Vec<Diagnostic>,
    pub trace: Vec<TraceStep>,
}

/// Optional differential trace; ordinary execution does not probe unused operands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TraceValue {
    Condition(Option<bool>),
    Assignment(Option<i128>),
    Call(Vec<Option<i128>>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceStep {
    pub line: usize,
    pub value: TraceValue,
}

impl Report {
    fn error(&mut self, line: &EquipmentInstruction, error: impl Into<String>) {
        self.diagnostics.push(Diagnostic {
            source: line.into(),
            error: error.into(),
        });
    }

    fn condition(
        &mut self,
        line: &EquipmentInstruction,
        expr: &Expr,
        context: &Context,
        scope: &Scope,
        tracing: bool,
    ) -> bool {
        let value = match evaluate(expr, context, scope) {
            Ok(value) => Some(value.truth()),
            Err(error) => {
                self.error(line, error);
                None
            }
        };
        if tracing {
            self.trace.push(TraceStep {
                line: line.line,
                value: TraceValue::Condition(value),
            });
        }
        value.unwrap_or(false)
    }
}

struct Branch<'a> {
    source: &'a EquipmentInstruction,
    active: bool,
    taken: bool,
    seen_else: bool,
}

/// One OnStartEquip (or equivalent) program. Locals/temporary values reset at
/// entry; shared enabled/used skill state is intentionally not reset.
pub fn execute_equipment(program: &[EquipmentInstruction], context: &mut Context) -> Report {
    execute(program, context, false)
}

pub fn execute_equipment_traced(program: &[EquipmentInstruction], context: &mut Context) -> Report {
    execute(program, context, true)
}

fn execute(program: &[EquipmentInstruction], context: &mut Context, tracing: bool) -> Report {
    execute_with_scope(program, context, Scope::new(context), tracing)
}

/// Internal typed rule parameters; scope is per invocation, never global.
pub(crate) fn execute_with_scope(
    program: &[EquipmentInstruction],
    context: &mut Context,
    mut scope: Scope,
    tracing: bool,
) -> Report {
    let mut report = Report::default();
    let mut branches: Vec<Branch<'_>> = Vec::new();
    for line in program {
        let active = branches.iter().all(|branch| branch.active);
        match line.instruction.as_ref() {
            Instruction::Control(Statement::If(expr)) => {
                let condition = active && report.condition(line, expr, context, &scope, tracing);
                branches.push(Branch {
                    source: line,
                    active: condition,
                    taken: condition,
                    seen_else: false,
                });
            }
            Instruction::Control(Statement::ElseIf(expr)) => {
                let Some(mut branch) = branches.pop() else {
                    report.error(line, "elseif without if");
                    continue;
                };
                if branch.seen_else {
                    report.error(line, "elseif after else");
                    branch.active = false;
                } else {
                    branch.active = !branch.taken
                        && branches.iter().all(|parent| parent.active)
                        && report.condition(line, expr, context, &scope, tracing);
                    branch.taken |= branch.active;
                }
                branches.push(branch);
            }
            Instruction::Control(Statement::Else) => {
                let Some(mut branch) = branches.pop() else {
                    report.error(line, "else without if");
                    continue;
                };
                if branch.seen_else {
                    report.error(line, "duplicate else");
                }
                branch.active = !branch.seen_else
                    && !branch.taken
                    && branches.iter().all(|parent| parent.active);
                branch.taken = true;
                branch.seen_else = true;
                branches.push(branch);
            }
            Instruction::Control(Statement::End) => {
                if branches.pop().is_none() {
                    report.error(line, "end without if");
                }
            }
            _ if !active => {}
            Instruction::Control(Statement::Assign { name, value }) => {
                let result = amount(value, context, &scope);
                if tracing {
                    report.trace.push(TraceStep {
                        line: line.line,
                        value: TraceValue::Assignment(result.as_ref().ok().copied()),
                    });
                }
                match result {
                    Ok(value) => {
                        scope.variables.insert(name.clone(), Value::Int(value));
                    }
                    Err(error) => report.error(line, error),
                }
            }
            Instruction::Mapped(mapped) => {
                if tracing {
                    let args = mapped
                        .call
                        .args
                        .iter()
                        .map(|expr| amount(expr, context, &scope).ok())
                        .collect();
                    report.trace.push(TraceStep {
                        line: line.line,
                        value: TraceValue::Call(args),
                    });
                }
                for action in evaluate_call(mapped, context, &mut scope) {
                    match action {
                        Ok(action) => report.events.push(Event {
                            source: line.into(),
                            action,
                        }),
                        Err(error) => report.error(line, error),
                    }
                }
            }
            Instruction::Unmapped { error, .. } => report.error(line, error.clone()),
            Instruction::Control(Statement::Unsupported(error)) => {
                report.error(line, error.clone())
            }
            Instruction::Control(Statement::Invoke(_)) => {
                report.error(line, "unlowered invocation")
            }
        }
    }
    for branch in branches {
        report.error(branch.source, "if without matching end");
    }
    report
}
