//! Bounded evaluator for the frozen Python equipment-expression semantics.
use crate::{
    buffs::BuffId,
    script::{Call, Expr, Op},
};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    Int(i128),
    Float(f64),
    Bool(bool),
}

impl Value {
    pub fn integer(self) -> Result<i128, String> {
        match self {
            Self::Int(n) => Ok(n),
            Self::Bool(b) => Ok(i128::from(u8::from(b))),
            Self::Float(n) => float_integer(n),
        }
    }

    fn whole(self) -> Option<i128> {
        match self {
            Self::Int(n) => Some(n),
            Self::Bool(b) => Some(i128::from(u8::from(b))),
            Self::Float(_) => None,
        }
    }

    pub(crate) fn float(self) -> f64 {
        match self {
            Self::Int(n) => n as f64,
            Self::Float(n) => n,
            Self::Bool(b) => f64::from(u8::from(b)),
        }
    }

    pub fn truth(self) -> bool {
        match self {
            Self::Int(n) => n != 0,
            Self::Float(n) => n != 0.0,
            Self::Bool(b) => b,
        }
    }
}

fn float_integer(n: f64) -> Result<i128, String> {
    // i128::MAX rounds up to 2^127 in f64; the upper limit is exclusive.
    if n.is_finite() && (i128::MIN as f64..-(i128::MIN as f64)).contains(&n) {
        Ok(n.trunc() as i128)
    } else {
        Err("numeric result outside signed 128-bit range".into())
    }
}

fn finite(n: f64) -> Result<Value, String> {
    if n.is_finite() {
        Ok(Value::Float(n))
    } else {
        Err("non-finite numeric result".into())
    }
}

fn checked(n: Option<i128>) -> Result<Value, String> {
    n.map(Value::Int)
        .ok_or_else(|| "integer overflow or invalid arithmetic".into())
}

pub fn floor_div(a: i128, b: i128) -> Result<i128, String> {
    let q = a.checked_div(b).ok_or("invalid integer division")?;
    let r = a.checked_rem(b).ok_or("invalid integer remainder")?;
    if r != 0 && (r < 0) != (b < 0) {
        q.checked_sub(1).ok_or_else(|| "integer overflow".into())
    } else {
        Ok(q)
    }
}

fn py_remainder(a: i128, b: i128) -> Result<i128, String> {
    let r = a.checked_rem(b).ok_or("invalid integer remainder")?;
    if r != 0 && (r < 0) != (b < 0) {
        r.checked_add(b).ok_or_else(|| "integer overflow".into())
    } else {
        Ok(r)
    }
}

// Match Python's float divmod adjustment (e.g. 1.0 // 0.1 == 9.0).
fn float_divmod(a: f64, b: f64) -> Result<(f64, f64), String> {
    if b == 0.0 {
        return Err("division by zero".into());
    }
    let mut rem = a % b;
    let mut div = (a - rem) / b;
    if rem != 0.0 {
        if rem.is_sign_negative() != b.is_sign_negative() {
            rem += b;
            div -= 1.0;
        }
    } else {
        rem = 0.0_f64.copysign(b);
    }
    let floor = if div != 0.0 {
        let floor = div.floor();
        if div - floor > 0.5 {
            floor + 1.0
        } else {
            floor
        }
    } else {
        0.0_f64.copysign(a / b)
    };
    Ok((floor, rem))
}

fn compare_int_float(integer: i128, float: f64) -> Result<Ordering, String> {
    if !float.is_finite() {
        return Err("non-finite comparison".into());
    }
    if float < i128::MIN as f64 {
        return Ok(Ordering::Greater);
    }
    if float >= -(i128::MIN as f64) {
        return Ok(Ordering::Less);
    }
    let truncated = float_integer(float)?;
    Ok(match integer.cmp(&truncated) {
        Ordering::Equal if float.fract() > 0.0 => Ordering::Less,
        Ordering::Equal if float.fract() < 0.0 => Ordering::Greater,
        order => order,
    })
}

fn compare(a: Value, b: Value) -> Result<Ordering, String> {
    match (a.whole(), b.whole()) {
        (Some(a), Some(b)) => Ok(a.cmp(&b)),
        (Some(a), None) => compare_int_float(a, b.float()),
        (None, Some(b)) => Ok(compare_int_float(b, a.float())?.reverse()),
        (None, None) => a
            .float()
            .partial_cmp(&b.float())
            .ok_or_else(|| "invalid comparison".into()),
    }
}

pub(crate) fn binary(op: Op, a: Value, b: Value) -> Result<Value, String> {
    if matches!(op, Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge) {
        let ord = compare(a, b)?;
        return Ok(Value::Bool(match op {
            Op::Eq => ord == Ordering::Equal,
            Op::Ne => ord != Ordering::Equal,
            Op::Lt => ord == Ordering::Less,
            Op::Le => ord != Ordering::Greater,
            Op::Gt => ord == Ordering::Greater,
            Op::Ge => ord != Ordering::Less,
            _ => unreachable!(),
        }));
    }
    if op == Op::Div {
        // The frozen IntDivTransformer rewrites every / to int(a / b).
        if b.float() == 0.0 {
            return Err("division by zero".into());
        }
        return Ok(Value::Int(float_integer(a.float() / b.float())?));
    }
    if op == Op::Pow {
        let exponent = b.float();
        if !exponent.is_finite() || exponent.abs() > 64.0 {
            return Err("exponent outside frozen range".into());
        }
        if let (Some(base), Some(exp)) = (a.whole(), b.whole()) {
            if exp >= 0 {
                return checked(base.checked_pow(exp as u32));
            }
        }
        return finite(a.float().powf(exponent));
    }
    if let (Some(a), Some(b)) = (a.whole(), b.whole()) {
        return match op {
            Op::Add => checked(a.checked_add(b)),
            Op::Sub => checked(a.checked_sub(b)),
            Op::Mul => checked(a.checked_mul(b)),
            Op::FloorDiv => Ok(Value::Int(floor_div(a, b)?)),
            Op::Mod => Ok(Value::Int(py_remainder(a, b)?)),
            _ => Err("unsupported binary operator".into()),
        };
    }
    let (a, b) = (a.float(), b.float());
    match op {
        Op::Add => finite(a + b),
        Op::Sub => finite(a - b),
        Op::Mul => finite(a * b),
        Op::FloorDiv => finite(float_divmod(a, b)?.0),
        Op::Mod => finite(float_divmod(a, b)?.1),
        _ => Err("unsupported binary operator".into()),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GradeInput {
    Scalar(i128),
    Slots(HashMap<u32, i128>),
}

impl Default for GradeInput {
    fn default() -> Self {
        Self::Slots(HashMap::new())
    }
}

/// Immutable player/request inputs. Never constructed from an already-executed
/// Context: learned/selected skills must not include previous equipment grants.
/// For body-only differential probes, seed_variables and pure_jobs allow the
/// explicitly supplied Lua inputs; the character path recomputes stat/job keys.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContextInputs {
    pub target_monster_id: Option<u32>,
    pub get_values: HashMap<u32, Value>,
    pub learned_skills: HashMap<u32, i128>,
    pub selected_buff_levels: BTreeMap<BuffId, u16>,
    pub used_skills: HashSet<u32>,
    pub pure_jobs: HashSet<u32>,
    pub job_group2: Option<i128>,
    pub premium_pc_cafe: i128,
    pub seed_variables: HashMap<String, Value>,
}

/// Mutable state of a single calculation, shared within its stages.
/// A new Scope is allocated for each effect script.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Context {
    pub target_monster_id: Option<u32>,
    pub current_slot: Option<u32>,
    pub get_values: HashMap<u32, Value>,
    pub refine: HashMap<u32, i128>,
    pub grade: GradeInput,
    pub slot_grades: HashMap<u32, i128>,
    pub weapon_levels: HashMap<u32, i128>,
    pub armor_levels: HashMap<u32, i128>,
    pub weapon_classes: HashMap<u32, i128>,
    pub weapon_atk: HashMap<u32, i128>,
    pub weapon_matk: HashMap<u32, i128>,
    pub slot_items: HashMap<u32, u64>,
    pub enabled_skills: HashMap<u32, i128>,
    /// Insertion order of enabled skills for passive-buff evaluation.
    pub enabled_skill_order: Vec<u32>,
    /// Scoped to a single selected Buff program; never a learned skill grant.
    pub selected_buff_level: Option<u16>,
    pub selected_buff_levels: BTreeMap<BuffId, u16>,
    pub used_skills: HashSet<u32>,
    pub pure_jobs: HashSet<u32>,
    pub job_group2: Option<i128>,
    pub premium_pc_cafe: i128,
    pub variables: HashMap<String, Value>,
}

impl Context {
    /// Update the per-calculation grant state without losing insertion order.
    pub fn grant_skill(&mut self, skill: u32, level: i128) {
        if !self.enabled_skills.contains_key(&skill) {
            self.enabled_skill_order.push(skill);
        }
        self.enabled_skills.insert(skill, level);
    }

    /// Optionally provide the ordered learned-skill IDs from a native build.
    /// Must describe exactly the current input keys, with no duplicates.
    pub fn set_skill_order(&mut self, order: &[u32]) -> Result<(), String> {
        let unique: HashSet<_> = order.iter().copied().collect();
        if unique.len() != order.len()
            || unique.len() != self.enabled_skills.len()
            || !unique.iter().all(|id| self.enabled_skills.contains_key(id))
        {
            return Err("invalid learned skill order".into());
        }
        self.enabled_skill_order = order.to_vec();
        Ok(())
    }

    /// Start a new calculation from the immutable input snapshot. Nothing
    /// derived from the previous request (including skill state) survives.
    pub fn reset(&mut self, inputs: &ContextInputs) {
        let mut enabled_skill_order: Vec<_> = inputs.learned_skills.keys().copied().collect();
        enabled_skill_order.sort_unstable();
        *self = Self {
            target_monster_id: inputs.target_monster_id,
            get_values: inputs.get_values.clone(),
            enabled_skills: inputs.learned_skills.clone(),
            selected_buff_levels: inputs.selected_buff_levels.clone(),
            enabled_skill_order,
            used_skills: inputs.used_skills.clone(),
            pure_jobs: inputs.pure_jobs.clone(),
            job_group2: inputs.job_group2,
            premium_pc_cafe: inputs.premium_pc_cafe,
            variables: inputs.seed_variables.clone(),
            ..Self::default()
        };
    }
}

#[derive(Clone, Debug)]
pub struct Scope {
    pub variables: HashMap<String, Value>,
    pub temporary: HashMap<i128, i128>,
    pub placeholders: HashMap<String, Value>,
}

impl Scope {
    pub fn new(context: &Context) -> Self {
        let mut variables = HashMap::new();
        let mut seed = |key: String| {
            let value = context
                .variables
                .get(&key)
                .copied()
                .unwrap_or(Value::Int(0));
            variables.insert(key, value);
        };
        for key in ["target_element", "skill_focus_AGI", "skill_focus_DEX"] {
            seed(key.to_owned());
        }
        for stat in [
            "STR", "AGI", "VIT", "INT", "DEX", "LUK", "POW", "STA", "WIS", "SPL", "CON", "CRT",
        ] {
            for prefix in ["base", "job", "equip", "base_equip", "total"] {
                seed(format!("{prefix}_{stat}"));
            }
        }
        Self {
            variables,
            temporary: HashMap::new(),
            placeholders: HashMap::new(),
        }
    }
}

fn literal_id(expr: &Expr) -> Option<u32> {
    match expr {
        Expr::Number(s) => s.parse().ok(),
        _ => None,
    }
}

fn zero_call(expr: &Expr, name: &str) -> bool {
    matches!(expr, Expr::Call(call) if call.opcode == name && call.args.is_empty())
}

fn job_group_predicate(expr: &Expr, groups: &mut HashSet<u32>) -> bool {
    match expr {
        Expr::Binary(Op::Or, a, b) => {
            job_group_predicate(a, groups) && job_group_predicate(b, groups)
        }
        Expr::Binary(Op::Eq, a, b) if zero_call(a, "CheckJobGroup2") => {
            if let Some(id) = literal_id(b) {
                groups.insert(id);
                true
            } else {
                false
            }
        }
        _ => false,
    }
}

#[derive(Clone, Copy)]
enum Math {
    Floor,
    Ceil,
    Trunc,
    Fabs,
}

enum Node {
    Value(Value),
    Unary(Op, Box<Node>),
    Binary(Op, Box<Node>, Box<Node>),
    Math(Math, Box<Node>),
}

impl Node {
    fn evaluate(&self) -> Result<Value, String> {
        match self {
            Self::Value(v) => Ok(*v),
            Self::Unary(op, inner) => {
                let value = inner.evaluate()?;
                match op {
                    Op::Not => Ok(Value::Bool(!value.truth())),
                    Op::Add => match value.whole() {
                        Some(n) => Ok(Value::Int(n)),
                        None => finite(value.float()),
                    },
                    Op::Sub => match value.whole() {
                        Some(n) => checked(n.checked_neg()),
                        None => finite(-value.float()),
                    },
                    _ => Err("unsupported unary operator".into()),
                }
            }
            Self::Binary(op, left, right) => {
                let left = left.evaluate()?;
                // Python and/or return the selected operand, not a coerced boolean.
                if *op == Op::And {
                    return if left.truth() {
                        right.evaluate()
                    } else {
                        Ok(left)
                    };
                }
                if *op == Op::Or {
                    return if left.truth() {
                        Ok(left)
                    } else {
                        right.evaluate()
                    };
                }
                binary(*op, left, right.evaluate()?)
            }
            Self::Math(math, inner) => {
                let value = inner.evaluate()?;
                if matches!(math, Math::Fabs) {
                    return finite(value.float().abs());
                }
                if let Some(n) = value.whole() {
                    return Ok(Value::Int(n));
                }
                let n = value.float();
                let result = match math {
                    Math::Floor => n.floor(),
                    Math::Ceil => n.ceil(),
                    Math::Trunc => n.trunc(),
                    Math::Fabs => unreachable!(),
                };
                Ok(Value::Int(float_integer(result)?))
            }
        }
    }
}

struct Normalize<'a> {
    context: &'a Context,
    scope: &'a Scope,
}

impl Normalize<'_> {
    fn slot(&self, expr: &Expr, location_allowed: bool) -> Result<Option<u32>, String> {
        if location_allowed && zero_call(expr, "GetLocation") {
            Ok(self.context.current_slot)
        } else {
            literal_id(expr)
                .map(Some)
                .ok_or_else(|| "expected literal slot/ID".into())
        }
    }

    fn grade(&self, slot: Option<u32>, explicit: bool) -> i128 {
        if explicit {
            if let Some(value) = slot.and_then(|s| self.context.slot_grades.get(&s)) {
                return *value;
            }
        }
        match &self.context.grade {
            GradeInput::Slots(slots) => slot.and_then(|s| slots.get(&s)).copied().unwrap_or(0),
            GradeInput::Scalar(n) => {
                if !explicit || slot == self.context.current_slot {
                    *n
                } else {
                    0
                }
            }
        }
    }

    fn query(&self, call: &Call) -> Result<Value, String> {
        let context = self.context;
        let one_id = || {
            let [expr] = call.args.as_slice() else {
                return Err(format!("{}: expected one argument", call.opcode));
            };
            literal_id(expr).ok_or_else(|| format!("{}: expected literal ID", call.opcode))
        };
        let one_slot = |location_allowed| {
            let [expr] = call.args.as_slice() else {
                return Err(format!("{}: expected one argument", call.opcode));
            };
            self.slot(expr, location_allowed)
        };
        let slot_value = |map: &HashMap<u32, i128>| {
            Ok(Value::Int(
                one_slot(true)?
                    .and_then(|s| map.get(&s))
                    .copied()
                    .unwrap_or(0),
            ))
        };
        let zero_args = || {
            if call.args.is_empty() {
                Ok(())
            } else {
                Err(format!("{}: expected no arguments", call.opcode))
            }
        };
        match call.opcode.as_str() {
            "get" => Ok(context
                .get_values
                .get(&one_id()?)
                .copied()
                .unwrap_or(Value::Int(0))),
            "GetRefineLevel" => slot_value(&context.refine),
            "GetEquipGradeLevel" => {
                let slot = one_slot(true)?;
                Ok(Value::Int(
                    self.grade(slot, !zero_call(&call.args[0], "GetLocation")),
                ))
            }
            "GetEquipArmorLv" => slot_value(&context.armor_levels),
            "GetEquipWeaponLv" => slot_value(&context.weapon_levels),
            "GetWeaponClass" => slot_value(&context.weapon_classes),
            "GetItemIDLocation" => Ok(Value::Int(i128::from(
                context.slot_items.get(&one_id()?).copied().unwrap_or(0),
            ))),
            "GetBuffLevel" => {
                zero_args()?;
                context
                    .selected_buff_level
                    .map(|n| Value::Int(i128::from(n)))
                    .ok_or_else(|| "GetBuffLevel: no selected buff level".to_owned())
            }
            "GetSkillLevel" | "GSklv" => Ok(Value::Int(
                context.enabled_skills.get(&one_id()?).copied().unwrap_or(0),
            )),
            "GUSklv" => Ok(Value::Int(i128::from(u8::from(
                context.used_skills.contains(&one_id()?),
            )))),
            "GetEquipTempValue" => Ok(Value::Int(
                self.scope
                    .temporary
                    .get(&i128::from(one_id()?))
                    .copied()
                    .unwrap_or(0),
            )),
            "GetPetRelationship" => {
                zero_args()?;
                Ok(Value::Int(self.grade(context.current_slot, false)))
            }
            "IsPremiumPcCafe" => {
                zero_args()?;
                Ok(Value::Int(context.premium_pc_cafe))
            }
            "CheckJobGroup2" => {
                zero_args()?;
                context
                    .job_group2
                    .map(Value::Int)
                    .ok_or_else(|| "missing job_group2".into())
            }
            _ => Err(format!(
                "unsupported frozen expression query: {}",
                call.opcode
            )),
        }
    }

    fn node(&self, expr: &Expr) -> Result<Node, String> {
        match expr {
            Expr::Number(s) => {
                if s.contains('.') {
                    Ok(Node::Value(finite(
                        s.parse::<f64>().map_err(|_| "invalid float")?,
                    )?))
                } else {
                    Ok(Node::Value(Value::Int(
                        s.parse::<i128>()
                            .map_err(|_| "invalid or oversized integer")?,
                    )))
                }
            }
            Expr::Symbol(s) => {
                let v = if s.eq_ignore_ascii_case("true") {
                    Value::Bool(true)
                } else if s.eq_ignore_ascii_case("false") {
                    Value::Bool(false)
                } else if s.eq_ignore_ascii_case("nil") {
                    Value::Int(0)
                } else {
                    self.scope
                        .variables
                        .get(s)
                        .copied()
                        .ok_or_else(|| format!("unknown variable: {s}"))?
                };
                Ok(Node::Value(v))
            }
            Expr::Placeholder(s) => self
                .scope
                .placeholders
                .get(s)
                .copied()
                .map(Node::Value)
                .ok_or_else(|| format!("unbound trigger placeholder: {s}")),
            Expr::Group(inner) => self.node(inner),
            Expr::Unary(op, inner) => Ok(Node::Unary(*op, Box::new(self.node(inner)?))),
            Expr::Binary(op, left, right) => {
                if matches!(op, Op::Eq | Op::Ne) && zero_call(left, "GetPureJob") {
                    let id = literal_id(right).ok_or("GetPureJob requires literal job ID")?;
                    let member = self.context.pure_jobs.contains(&id);
                    return Ok(Node::Value(Value::Bool(if *op == Op::Eq {
                        member
                    } else {
                        !member
                    })));
                }
                let left = self.node(left)?;
                let right = self.node(right)?;
                if *op == Op::Pow {
                    let exponent = match &right {
                        Node::Value(n) => Some(n.float()),
                        Node::Unary(Op::Add | Op::Sub, operand) => {
                            if let Node::Value(n) = operand.as_ref() {
                                Some(n.float())
                            } else {
                                None
                            }
                        }
                        _ => None,
                    };
                    if !exponent.is_some_and(|n| n.is_finite() && n.abs() <= 64.0) {
                        return Err("unsupported frozen exponent".into());
                    }
                }
                Ok(Node::Binary(*op, Box::new(left), Box::new(right)))
            }
            Expr::Call(call) => {
                let math = match call.opcode.as_str() {
                    "math.floor" => Some(Math::Floor),
                    "math.ceil" => Some(Math::Ceil),
                    "math.trunc" => Some(Math::Trunc),
                    "math.fabs" => Some(Math::Fabs),
                    _ => None,
                };
                if let Some(math) = math {
                    let [inner] = call.args.as_slice() else {
                        return Err("math function requires one argument".into());
                    };
                    Ok(Node::Math(math, Box::new(self.node(inner)?)))
                } else {
                    Ok(Node::Value(self.query(call)?))
                }
            }
        }
    }
}

/// Resolve only frozen query forms, validate both operands before short-circuiting,
/// then evaluate the numeric AST without executing arbitrary source code.
pub fn evaluate(expr: &Expr, context: &Context, scope: &Scope) -> Result<Value, String> {
    if context.job_group2.is_none() {
        let mut groups = HashSet::new();
        if job_group_predicate(expr, &mut groups) && groups == HashSet::from([0, 9, 10, 19, 29]) {
            let expanded = [0, 23, 24, 25, 4046]
                .iter()
                .any(|id| context.pure_jobs.contains(id))
                && !context.pure_jobs.contains(&4218);
            return Ok(Value::Bool(expanded));
        }
    }
    Normalize { context, scope }.node(expr)?.evaluate()
}

pub fn amount(expr: &Expr, context: &Context, scope: &Scope) -> Result<i128, String> {
    evaluate(expr, context, scope)?.integer()
}
