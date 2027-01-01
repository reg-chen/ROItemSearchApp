//! Read-only translation of lowered effect instructions into human-readable
//! descriptions. Uses the existing function-editor metadata and effect labels;
//! never evaluates a character, makes up stat values, or executes Lua.
use crate::function_catalog::{static_catalog, ArgumentKind, FunctionCatalog};
use ro_core::{
    aggregation::{AggregateUnit, EffectKey},
    core::{io::runtime_catalog::RuntimeCatalog, tools::buff_order::BuffRuleLine},
    effects::{Action, EquipmentInstruction, Instruction, SelectorValue, Sign, Target, Unit},
    execute::ResolvedTarget,
    script::{Call, Expr, Op, Statement},
};
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

#[derive(Clone)]
struct Text(String, String);
impl Text {
    fn both(value: impl Into<String>) -> Self {
        let value = value.into();
        Self(value.clone(), value)
    }
    fn join(self, separator: &str, rhs: Self) -> Self {
        Self(
            format!("{}{separator}{}", self.0, rhs.0),
            format!("{}{separator}{}", self.1, rhs.1),
        )
    }
    fn wrap(self, left: &str, right: &str) -> Self {
        Self(
            format!("{left}{}{right}", self.0),
            format!("{left}{}{right}", self.1),
        )
    }
    fn line(self, condition: bool) -> BuffRuleLine {
        BuffRuleLine {
            text: self.0,
            text_en: self.1,
            condition,
        }
    }
}
fn text(z: &str, e: &str) -> Text {
    Text(z.into(), e.into())
}
fn unknown() -> Text {
    text("依角色／條件數值", "Character / condition-dependent value")
}

static METADATA: LazyLock<Option<FunctionCatalog>> = LazyLock::new(|| static_catalog().ok());
static CONDITIONS: LazyLock<Vec<(Expr, String)>> = LazyLock::new(|| {
    METADATA
        .iter()
        .flat_map(|meta| &meta.condition_values)
        .filter_map(|value| {
            Expr::parse(&value.syntax)
                .ok()
                .map(|expr| (expr, value.label.clone()))
        })
        .collect()
});

type Values = HashMap<String, Text>;

fn skill(runtime: &RuntimeCatalog, id: u32) -> Text {
    Text::both(
        runtime
            .skills
            .name_by_id(id)
            .map(|name| format!("{name} ({id})"))
            .unwrap_or_else(|| format!("#{id}")),
    )
}
fn numeric(expr: &Expr) -> Option<u32> {
    match expr {
        Expr::Number(s) => s.parse().ok(),
        Expr::Group(e) => numeric(e),
        _ => None,
    }
}
fn selector(runtime: &RuntimeCatalog, value: &SelectorValue, values: &Values) -> Text {
    match value {
        SelectorValue::Id(id) => skill(runtime, *id),
        SelectorValue::Expression(e) => numeric(e)
            .map(|id| skill(runtime, id))
            .unwrap_or_else(|| expression(runtime, e, values, 0)),
    }
}
fn slot_query(call: &Call) -> Option<Text> {
    let [arg] = call.args.as_slice() else {
        return None;
    };
    let id = numeric(arg)?;
    let meta = METADATA
        .as_ref()?
        .functions
        .iter()
        .find(|f| f.id == "GetRefineLevel");
    let location = meta
        .and_then(|f| f.args.first())
        .and_then(|a| a.choices.iter().find(|v| v.value == id.to_string()))
        .map(|v| v.label.clone())
        .unwrap_or_else(|| format!("部位 #{id}"));
    let label = match call.opcode.as_str() {
        "GetRefineLevel" => text("精煉值", "Refinement"),
        "GetEquipGradeLevel" => text("階級", "Grade"),
        "GetEquipArmorLv" => text("防具等級", "Armor level"),
        "GetEquipWeaponLv" => text("武器等級", "Weapon level"),
        "GetWeaponClass" => text("武器類型", "Weapon type"),
        "GetItemIDLocation" => text("裝備物品", "Equipped item"),
        _ => return None,
    };
    Some(Text::both(location).join(" · ", label))
}

fn expression(runtime: &RuntimeCatalog, expr: &Expr, values: &Values, depth: usize) -> Text {
    if depth >= 32 {
        return unknown();
    }
    let sub = |e| expression(runtime, e, values, depth + 1);
    match expr {
        Expr::Number(n) => Text::both(n),
        Expr::Symbol(s) => values.get(s).cloned().unwrap_or_else(|| {
            if let Some(stat) = s.strip_prefix("total_") {
                return Text(format!("角色總 {stat}"), format!("Total character {stat}"));
            }
            if let Some(stat) = s.strip_prefix("skill_focus_") {
                return Text(
                    format!("心神凝聚適用 {stat}"),
                    format!("Concentration-eligible {stat}"),
                );
            }
            unknown()
        }),
        Expr::Call(call) => {
            if let Some((_, label)) = CONDITIONS.iter().find(|(query, _)| query == expr) {
                return Text::both(label);
            }
            match (call.opcode.as_str(), call.args.as_slice()) {
                ("GetBuffLevel", []) => text("Buff 等級", "Buff level"),
                ("GetSkillLevel" | "GSklv", [id]) => {
                    let name = numeric(id)
                        .map(|id| skill(runtime, id))
                        .unwrap_or_else(|| sub(id));
                    Text(format!("{} 等級", name.0), format!("{} level", name.1))
                }
                ("GUSklv", [id]) => {
                    let name = numeric(id)
                        .map(|id| skill(runtime, id))
                        .unwrap_or_else(|| sub(id));
                    Text(
                        format!("{} 是否啟用（1／0）", name.0),
                        format!("{} active (1/0)", name.1),
                    )
                }
                ("math.floor" | "math.ceil" | "math.trunc" | "math.fabs", [arg]) => {
                    let title = match call.opcode.as_str() {
                        "math.floor" => text("向下取整", "Floor"),
                        "math.ceil" => text("向上取整", "Ceiling"),
                        "math.trunc" => text("截去小數", "Truncate"),
                        _ => text("絕對值", "Absolute"),
                    };
                    title.join("", sub(arg).wrap("（", "）"))
                }
                _ => slot_query(call).unwrap_or_else(unknown),
            }
        }
        Expr::Group(e) => sub(e).wrap("（", "）"),
        Expr::Unary(op, e) => match op {
            Op::Sub => Text::both("-").join("", sub(e)),
            Op::Add => sub(e),
            Op::Not => text("非", "Not ").join("", sub(e)),
            _ => unknown(),
        },
        Expr::Binary(op, a, b) => {
            let pair = match op {
                Op::Add => (" + ", " + "),
                Op::Sub => (" − ", " − "),
                Op::Mul => (" × ", " × "),
                Op::Div => (" ÷ ", " ÷ "),
                Op::FloorDiv => (" 整除 ", " floor-div "),
                Op::Mod => (" 餘數 ", " rem "),
                Op::Pow => (" ^ ", " ^ "),
                Op::Eq => (" = ", " = "),
                Op::Ne => (" ≠ ", " ≠ "),
                Op::Lt => (" < ", " < "),
                Op::Le => (" ≤ ", " ≤ "),
                Op::Gt => (" > ", " > "),
                Op::Ge => (" ≥ ", " ≥ "),
                Op::And => (" 且 ", " and "),
                Op::Or => (" 或 ", " or "),
                _ => return unknown(),
            };
            let a = sub(a);
            let b = sub(b);
            let combined = Text(
                format!("{}{}{}", a.0, pair.0, b.0),
                format!("{}{}{}", a.1, pair.1, b.1),
            );
            if depth == 0 {
                combined
            } else {
                combined.wrap("（", "）")
            }
        }
        Expr::Placeholder(_) => unknown(),
    }
}

// Core's amount() truncates a numeric expression before assignment or
// modifier application. Mark expressions that can introduce fractional
// operands instead of implying that the symbolic division remains exact.
fn amount_text(runtime: &RuntimeCatalog, expr: &Expr, values: &Values) -> Text {
    fn fractional(expr: &Expr) -> bool {
        match expr {
            Expr::Number(value) => value.contains('.'),
            Expr::Binary(Op::Div | Op::Pow, ..) => true,
            Expr::Binary(_, left, right) => fractional(left) || fractional(right),
            Expr::Unary(_, value) | Expr::Group(value) => fractional(value),
            Expr::Call(call)
                if matches!(
                    call.opcode.as_str(),
                    "math.floor" | "math.ceil" | "math.trunc"
                ) =>
            {
                false
            }
            Expr::Call(call) => call.args.iter().any(fractional),
            _ => false,
        }
    }
    let value = expression(runtime, expr, values, 0);
    if fractional(expr) {
        text("截去小數", "Truncate").join("", value.wrap("（", "）"))
    } else {
        value
    }
}

// The unit transformation is presentation of the known lowered modifier,
// not an evaluation: floor/tenths/permille are explicitly shown as such.
fn modifier_amount(value: Text, unit: Unit, sign: Sign) -> (AggregateUnit, Text) {
    let (unit, value) = match unit {
        Unit::Flat => (AggregateUnit::Flat, value),
        Unit::Percent => (AggregateUnit::Percent, value.wrap("", "%")),
        Unit::Milliseconds => (
            AggregateUnit::Milliseconds,
            value.wrap("（", "） ÷ 1000").join(" ", text("秒", "s")),
        ),
        Unit::TenthsFloor => (
            AggregateUnit::Flat,
            text("向下取整", "Floor").join("", value.wrap("（", " ÷ 10）")),
        ),
        Unit::TenthsExact => (AggregateUnit::Flat, value.wrap("（", "） ÷ 10")),
        Unit::Permille => (AggregateUnit::Percent, value.wrap("（", " ÷ 10）%")),
        Unit::Unknown => (
            AggregateUnit::Flat,
            text("數值單位未確認", "Unverified value unit"),
        ),
    };
    (
        unit,
        text(
            if sign == Sign::Add { "+" } else { "−" },
            if sign == Sign::Add { "+" } else { "−" },
        )
        .join(" ", value),
    )
}

fn metadata_call(runtime: &RuntimeCatalog, call: &Call, values: &Values) -> Text {
    let Some(def) = METADATA
        .as_ref()
        .and_then(|m| m.functions.iter().find(|f| f.id == call.opcode))
    else {
        return text("此來源效果尚未翻譯", "Source effect is not yet described");
    };
    let args = def
        .args
        .iter()
        .zip(&call.args)
        .filter(|(arg, _)| !arg.hidden && !matches!(arg.kind, ArgumentKind::Fixed))
        .map(|(arg, expr)| {
            let value = if arg.searchable {
                numeric(expr).map(|id| skill(runtime, id))
            } else {
                numeric(expr).and_then(|n| {
                    arg.choices
                        .iter()
                        .find(|v| v.value == n.to_string())
                        .map(|v| Text::both(&v.label))
                })
            }
            .unwrap_or_else(|| expression(runtime, expr, values, 0));
            Text::both(&arg.label).join("：", value)
        })
        .reduce(|a, b| a.join(" · ", b));
    let label = Text::both(&def.label);
    args.map_or(label.clone(), |arg| label.join(" · ", arg))
}

struct Branch {
    base: Values,
    changed: HashSet<String>,
}

/// Read-only symbolic descriptions of all mapped instructions; raw opcodes
/// remain available only via the source diagnostics fields. Assignments
/// substitute prior expressions, and a branch merge never assumes a value.
pub(crate) fn describe(
    runtime: &RuntimeCatalog,
    program: &[EquipmentInstruction],
) -> Vec<BuffRuleLine> {
    let mut values = Values::new();
    let mut branches: Vec<Branch> = Vec::new();
    let mut output = Vec::new();
    for line in program {
        if output.len() >= 64 {
            break;
        }
        match line.instruction.as_ref() {
            Instruction::Control(Statement::Assign { name, value }) => {
                let translated = amount_text(runtime, value, &values);
                // Bound recursive textual substitution on arbitrary user data.
                let translated = if translated.0.len() > 512 || translated.1.len() > 512 {
                    unknown()
                } else {
                    translated
                };
                for branch in &mut branches {
                    branch.changed.insert(name.clone());
                }
                // Preserve grouping when a previously assigned expression
                // is substituted into a larger multiplication/division.
                let substitution = if matches!(value, Expr::Binary(..) | Expr::Unary(..)) {
                    translated.clone().wrap("（", "）")
                } else {
                    translated.clone()
                };
                values.insert(name.clone(), substitution);
                if !branches.is_empty() {
                    output.push(
                        text("依此條件取值", "Value under this condition")
                            .join("：", translated)
                            .line(false),
                    );
                }
            }
            Instruction::Control(Statement::If(cond)) => {
                output.push(
                    text("若", "If")
                        .join(" ", expression(runtime, cond, &values, 0))
                        .line(true),
                );
                branches.push(Branch {
                    base: values.clone(),
                    changed: HashSet::new(),
                });
            }
            Instruction::Control(Statement::ElseIf(cond)) => {
                if let Some(branch) = branches.last() {
                    values = branch.base.clone();
                }
                output.push(
                    text("否則若", "Else if")
                        .join(" ", expression(runtime, cond, &values, 0))
                        .line(true),
                );
            }
            Instruction::Control(Statement::Else) => {
                if let Some(branch) = branches.last() {
                    values = branch.base.clone();
                }
                output.push(text("否則", "Otherwise").line(true));
            }
            Instruction::Control(Statement::End) => {
                if let Some(branch) = branches.pop() {
                    values = branch.base;
                    for name in branch.changed {
                        values.insert(name, unknown());
                    }
                }
                output.push(text("條件結束", "End condition").line(true));
            }
            Instruction::Mapped(call) => {
                for action in &call.actions {
                    let description = match action {
                        Action::Modify(modifier) => {
                            let target = match &modifier.target {
                                Target::Global => Some(ResolvedTarget::Global),
                                Target::Selected(kind, SelectorValue::Id(id)) => {
                                    Some(ResolvedTarget::Selected(*kind, *id))
                                }
                                Target::Selected(kind, SelectorValue::Expression(e)) => {
                                    numeric(e).map(|id| ResolvedTarget::Selected(*kind, id))
                                }
                            };
                            if let Some(target) = target {
                                let (unit, amount) = modifier_amount(
                                    amount_text(runtime, &modifier.amount, &values),
                                    modifier.unit,
                                    modifier.sign,
                                );
                                let (_, label, label_en) = crate::effect_projection::labels(
                                    runtime,
                                    &EffectKey {
                                        metric: modifier.metric,
                                        target,
                                        direction: modifier.direction,
                                        unit,
                                    },
                                );
                                Text(label, label_en).join(" · ", amount)
                            } else {
                                metadata_call(runtime, &call.call, &values)
                            }
                        }
                        Action::Flag(flag) => {
                            let (_, z, e) = crate::effect_projection::flag(*flag);
                            text(z, e)
                        }
                        Action::UseSkill(id) => text("啟用技能", "Enable skill")
                            .join("：", selector(runtime, id, &values)),
                        Action::GrantSkill { skill: id, level } => {
                            text("可使用技能", "Granted skill")
                                .join("：", selector(runtime, id, &values))
                                .join(" Lv.", amount_text(runtime, level, &values))
                        }
                        _ => metadata_call(runtime, &call.call, &values),
                    };
                    output.push(description.line(false));
                }
            }
            _ => output
                .push(text("此來源效果尚未翻譯", "Source effect is not yet described").line(false)),
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conditional_translation_never_exposes_raw_code_or_guesses_merged_value() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let runtime = RuntimeCatalog::load_with_embedded_profiles(&root).unwrap();
        let program=ro_core::effects::lower_program(
            ro_core::effects::EffectOrigin::Buff(1),
            ro_core::script::parse_lines(
              "temp = 2 + GetSkillLevel(5210)\nif get(11) >= 200 then\nAddDamage_SKID(1,2008,temp*10)\ntemp = 99\nelse\ntemp = 7\nend\nAddDamage_SKID(1,5004,temp*10)\nUnknownOpcode(1)",1
            ),
        );
        let rows = describe(&runtime, &program);
        let display = rows
            .iter()
            .map(|row| row.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(display.contains("若 BaseLv ≥ 200"), "{display}");
        assert!(
            display.contains("龍之氣息】")
                && display.contains("（2 + 天龍光環 (5210) 等級） × 10%"),
            "{display}"
        );
        assert!(
            display.contains("否則") && display.contains("條件結束"),
            "{display}"
        );
        assert!(
            display.contains("龍之氣息-水】") && display.contains("依角色／條件數值 × 10%"),
            "{display}"
        );
        assert!(
            display.contains("尚未翻譯")
                && !display.contains("UnknownOpcode")
                && !display.contains("GetSkillLevel(")
                && !display.contains("temp"),
            "{display}"
        );
    }
}
