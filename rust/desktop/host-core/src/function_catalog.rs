//! Original function editor definitions, with text generation and Core syntax inspection.
//! The embedded metadata is extracted from frozen ro_core.py STAGE21_9_* definitions.
//! This service never executes user-provided scripts.
use ro_core::effects::MappedCall;
use ro_core::script::{parse_lines, Expr, Statement};
use ro_core::skills::SkillIndex;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FunctionCatalog {
    pub functions: Vec<FunctionDefinition>,
    pub condition_values: Vec<ConditionValue>,
    pub condition_operators: Vec<Choice>,
    pub control_flow: Vec<ControlFlow>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FunctionDefinition {
    pub id: String,
    pub label: String,
    pub group: String,
    pub args: Vec<ArgumentDefinition>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ArgumentDefinition {
    pub kind: ArgumentKind,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<Choice>,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub searchable: bool,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArgumentKind {
    Fixed,
    Number,
    Choice,
    Variable,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Choice {
    pub value: String,
    pub label: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConditionValue {
    pub id: String,
    pub label: String,
    pub syntax: String,
    pub keywords: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ControlFlow {
    pub id: String,
    pub label: String,
    pub template: String,
}
#[derive(Clone, Debug, Deserialize)]
pub struct ArgumentInput {
    pub value: String,
    pub variable: Option<String>,
}
#[derive(Debug, Serialize)]
pub struct GeneratedFunction {
    pub source: String,
}
#[derive(Debug, Serialize)]
pub struct Preview {
    pub valid: bool,
    pub lines: Vec<String>,
}

pub(crate) fn static_catalog() -> Result<FunctionCatalog, String> {
    serde_json::from_str(include_str!("../data/function_editor.json"))
        .map_err(|error| format!("function editor catalog: {error}"))
}

pub fn catalog(skills: Option<&SkillIndex>) -> Result<FunctionCatalog, String> {
    let mut result = static_catalog()?;
    let choices = skills.map_or_else(Vec::new, |index| {
        index
            .labels()
            .iter()
            .map(|skill| Choice {
                value: skill.id.to_string(),
                label: if skill.name.is_empty() {
                    format!("{} ({})", skill.code, skill.id)
                } else {
                    format!("{} ({})", skill.name, skill.id)
                },
            })
            .collect()
    });
    for function in &mut result.functions {
        for arg in &mut function.args {
            if arg.searchable {
                arg.choices.clone_from(&choices);
            }
        }
    }
    Ok(result)
}

fn identifier(value: &str) -> bool {
    let mut bytes = value.bytes();
    bytes
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub fn generate(
    skills: Option<&SkillIndex>,
    id: &str,
    args: &[ArgumentInput],
) -> Result<GeneratedFunction, String> {
    let metadata = catalog(skills)?;
    let function = metadata
        .functions
        .iter()
        .find(|f| f.id == id)
        .ok_or_else(|| format!("不明函數：{id}"))?;
    if args.len() != function.args.len() {
        return Err(format!("{} 參數數量不正確", function.label));
    }
    let mut values = Vec::with_capacity(args.len());
    let mut variable = None;
    for (arg, input) in function.args.iter().zip(args) {
        let value = input.value.trim();
        let validated = match arg.kind {
            ArgumentKind::Fixed => {
                if arg.value.as_deref() != Some(value) {
                    return Err(format!("{} 為固定參數", arg.label));
                }
                value.to_owned()
            }
            ArgumentKind::Number => {
                let number = value
                    .parse::<i64>()
                    .map_err(|_| format!("{} 必須為整數", arg.label))?;
                if number < arg.min.unwrap_or(i64::MIN) || number > arg.max.unwrap_or(i64::MAX) {
                    return Err(format!("{} 數值超出範圍", arg.label));
                }
                number.to_string()
            }
            ArgumentKind::Choice | ArgumentKind::Variable => {
                if !arg.choices.iter().any(|choice| choice.value == value) {
                    return Err(format!("{} 選項不存在", arg.label));
                }
                if matches!(arg.kind, ArgumentKind::Variable) {
                    if let Some(name) = input
                        .variable
                        .as_deref()
                        .map(str::trim)
                        .filter(|name| !name.is_empty())
                    {
                        if !identifier(name) {
                            return Err("變數名稱不正確".into());
                        }
                        variable = Some(name);
                    }
                }
                value.to_owned()
            }
        };
        values.push(validated);
    }
    let call = format!("{}({})", function.id, values.join(","));
    let source = variable.map_or(call.clone(), |name| format!("{name} = {call}"));
    let parsed = parse_lines(&source, 1);
    if !matches!(parsed.as_slice(), [line] if matches!(line.statement, Statement::Assign{..}|Statement::Invoke(_)))
    {
        return Err("Core 無法解析生成的指令".into());
    }
    Ok(GeneratedFunction { source })
}

// Inert structural inspection only; Core owns execution and value resolution.
fn expression_syntax(expr: &Expr) -> Result<(), String> {
    match expr {
        Expr::Call(call) => {
            let expected = match call.opcode.as_str() {
                "get" | "GetRefineLevel" | "GetEquipGradeLevel" | "GetEquipArmorLv"
                | "GetEquipWeaponLv" | "GetWeaponClass" | "GetItemIDLocation" | "GetSkillLevel"
                | "GSklv" | "GUSklv" | "GetEquipTempValue" => 1,
                "GetLocation" | "GetPureJob" | "GetPetRelationship" | "IsPremiumPcCafe"
                | "CheckJobGroup2" => 0,
                _ => return Err(format!("Core 未支援查詢：{}", call.opcode)),
            };
            if call.args.len() != expected {
                return Err(format!("{} 參數數量不正確", call.opcode));
            }
            for arg in &call.args {
                expression_syntax(arg)?;
            }
            Ok(())
        }
        Expr::Group(value) | Expr::Unary(_, value) => expression_syntax(value),
        Expr::Binary(_, left, right) => {
            expression_syntax(left)?;
            expression_syntax(right)
        }
        _ => Ok(()),
    }
}

pub fn preview(source: &str) -> Preview {
    let defs = match static_catalog() {
        Ok(defs) => defs,
        Err(error) => {
            return Preview {
                valid: false,
                lines: vec![error],
            }
        }
    };
    let mut stack: Vec<bool> = Vec::new();
    let mut lines = Vec::new();
    let mut valid = true;
    for line in parse_lines(source, 1) {
        let result = match &line.statement {
            Statement::Unsupported(error) => Err(error.clone()),
            Statement::If(cond) => {
                stack.push(false);
                expression_syntax(cond).map(|_| "IF 條件".into())
            }
            Statement::ElseIf(cond) => {
                if stack.last() == Some(&false) {
                    expression_syntax(cond).map(|_| "ELSEIF 條件".into())
                } else {
                    Err("ELSEIF 缺少 IF 或在 ELSE 之後".into())
                }
            }
            Statement::Else => match stack.last_mut() {
                Some(previous) if !*previous => {
                    *previous = true;
                    Ok("ELSE".into())
                }
                _ => Err("ELSE 缺少 IF 或已存在 ELSE".into()),
            },
            Statement::End => stack
                .pop()
                .map(|_| "END".into())
                .ok_or_else(|| "END 缺少 IF".into()),
            Statement::Assign { name, value } => {
                expression_syntax(value).map(|_| format!("設定變數 {name}"))
            }
            Statement::Invoke(call) => MappedCall::lower(call.clone()).and_then(|_| {
                for arg in &call.args {
                    expression_syntax(arg)?;
                }
                Ok(defs
                    .functions
                    .iter()
                    .find(|def| def.id == call.opcode)
                    .map_or_else(|| call.opcode.clone(), |def| def.label.clone()))
            }),
        };
        match result {
            Ok(label) => lines.push(format!("{}：{} — {}", line.line, label, line.source.trim())),
            Err(error) => {
                valid = false;
                lines.push(format!("{}：{} — {}", line.line, error, line.source.trim()));
            }
        }
    }
    if !stack.is_empty() {
        valid = false;
        lines.push("缺少 END".into());
    }
    Preview { valid, lines }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn input(value: &str) -> ArgumentInput {
        ArgumentInput {
            value: value.into(),
            variable: None,
        }
    }
    #[test]
    fn original_metadata_and_generation() {
        let catalog = catalog(None).unwrap();
        assert_eq!(catalog.functions.len(), 88);
        assert_eq!(catalog.condition_values.len(), 21);
        let result = generate(None, "AddExtParam", &[input("1"), input("41"), input("8")]).unwrap();
        assert_eq!(result.source, "AddExtParam(1,41,8)");
        assert!(preview(&result.source).valid);
        assert!(generate(None, "AddExtParam", &[input("2"), input("41"), input("8")]).is_err());
        assert!(generate(
            None,
            "AddExtParam",
            &[input("1"), input("99999"), input("8")]
        )
        .is_err());
    }
    #[test]
    fn validates_dynamic_skill_id_and_variable() {
        let skills = SkillIndex::read(b"ID,Code,Name\n123,TEST,Name\n").unwrap();
        assert_eq!(
            generate(Some(&skills), "EnableSkill", &[input("123"), input("5")])
                .unwrap()
                .source,
            "EnableSkill(123,5)"
        );
        assert!(generate(Some(&skills), "EnableSkill", &[input("124"), input("5")]).is_err());
        let result = generate(
            None,
            "GetRefineLevel",
            &[ArgumentInput {
                value: "10".into(),
                variable: Some("refine".into()),
            }],
        )
        .unwrap();
        assert_eq!(result.source, "refine = GetRefineLevel(10)");
        assert!(preview(&result.source).valid);
    }
    #[test]
    fn rejects_unmapped_syntax_and_incomplete_control_flow() {
        assert!(
            preview("if GetRefineLevel(GetLocation()) >= 7 then\nAddExtParam(1,41,8)\nend").valid
        );
        assert!(!preview("if get(11) >= 100 then\nAddExtParam(1,41,8)").valid);
        assert!(!preview("else\nunknown(1)").valid);
        assert!(!preview("x = dangerous(1)").valid);
        assert!(!preview("if get(11) > 1 then\nelse\nelseif get(12)>1 then\nend").valid);
    }
}
