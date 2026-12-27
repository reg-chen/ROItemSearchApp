//! Bounded, precompiled skill expressions. Equipment expressions retain
//! their existing truncating '/' dialect; skill formulas use Python-style
//! true division. Only numeric AST operations can be executed.
use crate::eval::{binary, Value};
use crate::script::{Expr, Op};
use regex::{Captures, Regex};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

static LEARNED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"GSklv\((\d+)\)").unwrap());
static USED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"GUSklv\((\d+)\)").unwrap());
static SIZE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"size\(([^)]*)\)").unwrap());
static WEAPON: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"WPon\(([\d|]+)\)([^:]+):([^:\)\s\+\-\*/]+)").unwrap());
const LEARNED_PREFIX: &str = "__ro_learned_";
const USED_PREFIX: &str = "__ro_used_";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormulaMode {
    /// Original main/combo formula substitutes numeric variable literals.
    Main,
    /// Original critical/special ATK expression uses variables directly.
    Direct,
}

pub struct FormulaContext<'a> {
    pub variables: HashMap<String, Value>,
    pub learned: &'a HashMap<u32, i128>,
    pub used: &'a HashSet<u32>,
    pub weapon_class: u32,
    pub target_size: u32,
}

fn finite(n: f64) -> Result<Value, String> {
    n.is_finite()
        .then_some(Value::Float(n))
        .ok_or_else(|| "non-finite formula value".into())
}

fn normalize(source: &str) -> String {
    let mut value = source.trim().to_owned();
    for (old, new) in [
        ("手推車重量", "CartWeight"),
        ("推車重量", "CartWeight"),
        ("武器重量", "WeaponWeight"),
        ("盾牌重量", "ShieldWeight"),
        ("武器等級", "WeaponLevel"),
    ] {
        value = value.replace(old, new);
    }
    value
}

fn numeric(text: &str) -> Result<Value, String> {
    let text = text.replace('_', "");
    if text.starts_with("0x") || text.starts_with("0X") {
        return i128::from_str_radix(&text[2..], 16)
            .map(Value::Int)
            .map_err(|_| "invalid hex constant".into());
    }
    if text.starts_with("0b") || text.starts_with("0B") {
        return i128::from_str_radix(&text[2..], 2)
            .map(Value::Int)
            .map_err(|_| "invalid binary constant".into());
    }
    if text.starts_with("0o") || text.starts_with("0O") {
        return i128::from_str_radix(&text[2..], 8)
            .map(Value::Int)
            .map_err(|_| "invalid octal constant".into());
    }
    if text.contains(['.', 'e', 'E']) {
        return finite(text.parse().map_err(|_| "invalid decimal constant")?);
    }
    if text.len() > 1 && text.starts_with('0') && text.bytes().any(|b| b != b'0') {
        return Err("leading zero in decimal integer".into());
    }
    text.parse::<i128>()
        .map(Value::Int)
        .map_err(|_| "invalid/out-of-range integer constant".into())
}

fn macro_id(name: &str, prefix: &str) -> Option<u32> {
    name.strip_prefix(prefix)?.parse().ok()
}

fn validate(expr: &Expr, variables: &mut HashSet<String>) -> Result<usize, String> {
    Ok(match expr {
        Expr::Number(text) => {
            numeric(text)?;
            1
        }
        Expr::Symbol(name) => {
            if matches!(name.as_str(), "True" | "False")
                || macro_id(name, LEARNED_PREFIX).is_some()
                || macro_id(name, USED_PREFIX).is_some()
            {
                1
            } else {
                if name.starts_with("__") || name.contains('.') {
                    return Err(format!("invalid formula identifier {name}"));
                }
                variables.insert(name.clone());
                2
            }
        }
        Expr::Group(inner) => validate(inner, variables)?,
        Expr::Unary(Op::Add | Op::Sub, inner) => 2 + validate(inner, variables)?,
        Expr::Binary(
            Op::Add | Op::Sub | Op::Mul | Op::Div | Op::FloorDiv | Op::Mod | Op::Pow,
            left,
            right,
        ) => 2 + validate(left, variables)? + validate(right, variables)?,
        Expr::Call(call)
            if matches!(call.opcode.as_str(), "floor" | "ceil" | "trunc")
                && call.args.len() == 1 =>
        {
            3 + validate(&call.args[0], variables)?
        }
        _ => return Err("unsupported skill formula syntax".into()),
    })
}

fn strip_groups(mut expr: &Expr) -> &Expr {
    while let Expr::Group(inner) = expr {
        expr = inner;
    }
    expr
}

fn symbol(name: &str, ctx: &FormulaContext<'_>) -> Result<Value, String> {
    if let Some(id) = macro_id(name, LEARNED_PREFIX) {
        return Ok(Value::Int(ctx.learned.get(&id).copied().unwrap_or(0)));
    }
    if let Some(id) = macro_id(name, USED_PREFIX) {
        return Ok(Value::Int(i128::from(ctx.used.contains(&id))));
    }
    match name {
        "True" => Ok(Value::Bool(true)),
        "False" => Ok(Value::Bool(false)),
        _ => ctx
            .variables
            .get(name)
            .copied()
            .ok_or_else(|| format!("unknown formula variable {name}")),
    }
}
fn negate(value: Value) -> Result<Value, String> {
    match value {
        Value::Int(n) => n
            .checked_neg()
            .map(Value::Int)
            .ok_or_else(|| "formula integer overflow".into()),
        Value::Bool(b) => Ok(Value::Int(-i128::from(b))),
        Value::Float(n) => finite(-n),
    }
}
fn absolute(value: Value) -> Result<Value, String> {
    if value.float() < 0.0 {
        negate(value)
    } else {
        Ok(value)
    }
}
fn is_substituted(name: &str, mode: FormulaMode) -> bool {
    matches!(mode, FormulaMode::Main)
        || macro_id(name, LEARNED_PREFIX).is_some()
        || macro_id(name, USED_PREFIX).is_some()
}

/// Exponent syntax is limited independently of its evaluated numeric value,
/// as in the frozen AST validator. Main formulas substitute variable
/// literals first; a negative, unparenthesized substituted base of '**'
/// therefore retains Python's unary-minus precedence.
fn exponent_allowed(
    expr: &Expr,
    ctx: &FormulaContext<'_>,
    mode: FormulaMode,
) -> Result<bool, String> {
    Ok(match strip_groups(expr) {
        Expr::Number(_) | Expr::Symbol(_) => true,
        Expr::Unary(Op::Add | Op::Sub, inner) => match strip_groups(inner) {
            Expr::Number(_) => true,
            Expr::Symbol(name) if is_substituted(name, mode) => symbol(name, ctx)?.float() >= 0.0,
            _ => false,
        },
        _ => false,
    })
}

fn evaluate(expr: &Expr, ctx: &FormulaContext<'_>, mode: FormulaMode) -> Result<Value, String> {
    match expr {
        Expr::Number(text) => numeric(text),
        Expr::Symbol(name) => symbol(name, ctx),
        Expr::Group(inner) => evaluate(inner, ctx, mode),
        Expr::Unary(op, inner) => {
            let value = evaluate(inner, ctx, mode)?;
            match op {
                Op::Add => {
                    if let Value::Bool(b) = value {
                        Ok(Value::Int(i128::from(b)))
                    } else {
                        Ok(value)
                    }
                }
                Op::Sub => negate(value),
                _ => Err("unsupported formula unary".into()),
            }
        }
        Expr::Binary(op, left, right) => {
            if *op == Op::Pow && !exponent_allowed(right, ctx, mode)? {
                return Err("unsupported power exponent syntax".into());
            }
            let a = evaluate(left, ctx, mode)?;
            let b = evaluate(right, ctx, mode)?;
            if *op == Op::Div {
                if b.float() == 0.0 {
                    return Err("division by zero".into());
                }
                return finite(a.float() / b.float());
            }
            if *op == Op::Pow {
                if let Expr::Symbol(name) = left.as_ref() {
                    if is_substituted(name, mode) && a.float() < 0.0 {
                        return negate(binary(*op, absolute(a)?, b)?);
                    }
                }
            }
            binary(*op, a, b)
        }
        Expr::Call(call) => {
            let value = evaluate(&call.args[0], ctx, mode)?;
            if let Value::Float(n) = value {
                let rounded = match call.opcode.as_str() {
                    "floor" => n.floor(),
                    "ceil" => n.ceil(),
                    "trunc" => n.trunc(),
                    _ => unreachable!(),
                };
                Ok(Value::Int(Value::Float(rounded).integer()?))
            } else {
                Ok(Value::Int(value.integer()?))
            }
        }
        _ => Err("unsupported skill formula syntax".into()),
    }
}

/// Compiled once per skill/rule change. The few weapon/size macro branches
/// are expanded at load time, deduplicated by their resulting source text.
#[derive(Clone, Debug)]
pub struct Formula {
    source: String,
    codes: Vec<Expr>,
    branches: HashMap<(Option<u32>, u32), usize>,
    weapon_ids: HashSet<u32>,
    size_count: u32,
    variables: HashSet<String>,
}
impl Formula {
    pub fn compile(source: &str) -> Result<Self, String> {
        let raw = normalize(source);
        if raw.is_empty()
            || raw.len() > 4096
            || raw.contains(LEARNED_PREFIX)
            || raw.contains(USED_PREFIX)
        {
            return Err("empty/oversized/reserved formula".into());
        }
        let text = LEARNED.replace_all(&raw, |c: &Captures| format!("{LEARNED_PREFIX}{}", &c[1]));
        let text = USED
            .replace_all(&text, |c: &Captures| format!("{USED_PREFIX}{}", &c[1]))
            .into_owned();
        let mut weapon_ids = HashSet::new();
        for c in WEAPON.captures_iter(&text) {
            for id in c[1].split('|') {
                weapon_ids.insert(id.parse::<u32>().map_err(|_| "invalid WPon weapon ID")?);
            }
        }
        let size_count = SIZE
            .captures_iter(&text)
            .map(|c| c[1].split(',').count() as u32)
            .min()
            .unwrap_or(0);
        if size_count > 64 || weapon_ids.len() > 128 {
            return Err("formula branch limit exceeded".into());
        }
        let mut codes = Vec::new();
        let mut branches = HashMap::new();
        let mut by_source = HashMap::new();
        let mut variables = HashSet::new();
        for size in 0..size_count.max(1) {
            let expanded = SIZE.replace_all(&text, |c: &Captures| {
                c[1].split(',')
                    .nth(size as usize)
                    .unwrap()
                    .trim()
                    .to_owned()
            });
            for weapon in std::iter::once(None).chain(weapon_ids.iter().copied().map(Some)) {
                let branch = WEAPON
                    .replace_all(&expanded, |c: &Captures| {
                        let matched = weapon.is_some_and(|id| {
                            c[1].split('|').any(|s| s.parse::<u32>().ok() == Some(id))
                        });
                        if matched {
                            c[2].to_owned()
                        } else {
                            c[3].to_owned()
                        }
                    })
                    .into_owned();
                let code = if let Some(index) = by_source.get(&branch) {
                    *index
                } else {
                    let expr = Expr::parse_formula(branch.trim())?;
                    if 1 + validate(&expr, &mut variables)? > 256 {
                        return Err("formula AST too complex".into());
                    }
                    let index = codes.len();
                    codes.push(expr);
                    by_source.insert(branch, index);
                    index
                };
                branches.insert((weapon, size), code);
            }
        }
        Ok(Self {
            source: raw,
            codes,
            branches,
            weapon_ids,
            size_count,
            variables,
        })
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn variables(&self) -> &HashSet<String> {
        &self.variables
    }
    pub fn evaluate(&self, ctx: &FormulaContext<'_>, mode: FormulaMode) -> Result<Value, String> {
        let weapon = self
            .weapon_ids
            .contains(&ctx.weapon_class)
            .then_some(ctx.weapon_class);
        let size = if self.size_count == 0 {
            0
        } else {
            ctx.target_size
        };
        let index = self
            .branches
            .get(&(weapon, size))
            .ok_or("target size outside formula branch")?;
        evaluate(&self.codes[*index], ctx, mode)
    }
    pub fn number(&self, ctx: &FormulaContext<'_>, mode: FormulaMode) -> Result<f64, String> {
        let n = self.evaluate(ctx, mode)?.float();
        if !n.is_finite() {
            return Err("non-finite skill formula".into());
        }
        Ok(n)
    }
}
