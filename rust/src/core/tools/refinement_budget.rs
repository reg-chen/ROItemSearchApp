//! Read-only refinement/grade planning from an explicitly selected ruleset.
//! No rates, material recipes or failure semantics are inferred from item names.
use super::budget_cost::{material_lines, BudgetMaterial, MaterialKey};
use super::enchant::Cost;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnhancementState {
    pub grade: u8,
    pub refine: u8,
}
impl EnhancementState {
    fn valid(self) -> bool {
        self.grade <= 4 && self.refine <= 20
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind", deny_unknown_fields)]
pub enum Failure {
    Stay,
    Drop { refine: u8 },
    Replace,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RefinementRule {
    pub from: EnhancementState,
    pub success: EnhancementState,
    pub method: String,
    pub weight: u64,
    pub range: u64,
    pub failure: Failure,
    pub cost: Cost,
}
/// A single selected legal method at each reachable state. The IO layer
/// obtains these rules from versioned official data; the renderer only
/// selects stable method IDs, never submits guessed rates.
pub struct RefinementPolicy {
    pub initial: EnhancementState,
    pub goal: EnhancementState,
    pub priced_base: bool,
    pub rules: Vec<RefinementRule>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepCount {
    pub from: EnhancementState,
    pub method: String,
    pub attempts: String,
    pub successes: String,
    pub failures: String,
    pub failure: Failure,
    pub weight: u64,
    pub range: u64,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefinementResult {
    pub materials: Vec<BudgetMaterial>,
    pub actions: Vec<StepCount>,
    pub attempts: String,
    pub base_equipment_count: String,
}

struct Step<'a> {
    rule: &'a RefinementRule,
    materials: Vec<(MaterialKey, u64)>,
    failure: Option<EnhancementState>,
}
struct Plan<'a> {
    initial: EnhancementState,
    goal: EnhancementState,
    priced_base: bool,
    steps: BTreeMap<EnhancementState, Step<'a>>,
}
fn prepare<'a>(
    policy: &'a RefinementPolicy,
    resolve: &impl Fn(&str) -> Option<u64>,
) -> Result<Plan<'a>, &'static str> {
    if !policy.initial.valid() || !policy.goal.valid() || policy.initial > policy.goal {
        return Err("invalidState");
    }
    let mut rules = BTreeMap::new();
    for rule in &policy.rules {
        if !rule.from.valid()
            || !rule.success.valid()
            || rule.method.is_empty()
            || rule.weight == 0
            || rule.weight > rule.range
            || !((rule.success.grade == rule.from.grade
                && rule.success.refine == rule.from.refine + 1)
                || rule.success.grade == rule.from.grade + 1)
            || matches!(rule.failure,Failure::Drop{refine} if refine>=rule.from.refine)
            || rules.insert(rule.from, rule).is_some()
        {
            return Err("invalidRule");
        }
    }
    let mut queue = VecDeque::from([policy.initial]);
    let mut steps = BTreeMap::new();
    while let Some(state) = queue.pop_front() {
        if state == policy.goal || steps.contains_key(&state) {
            continue;
        }
        let rule = *rules.get(&state).ok_or("missingRule")?;
        let failure = if rule.weight == rule.range {
            None
        } else {
            match rule.failure {
                Failure::Stay => Some(state),
                Failure::Replace if policy.priced_base => Some(policy.initial),
                Failure::Replace => return Err("unsafeRefinement"),
                Failure::Drop { refine } => Some(EnhancementState {
                    grade: state.grade,
                    refine,
                }),
            }
        };
        queue.push_back(rule.success);
        if let Some(failure) = failure {
            queue.push_back(failure);
        }
        steps.insert(
            state,
            Step {
                rule,
                materials: material_lines(&rule.cost, resolve)?,
                failure,
            },
        );
    }
    // All transitions that can occur must have a path to an absorbing state.
    // A closed stochastic loop is not a budget.
    let mut reachable = BTreeSet::from([policy.goal]);
    loop {
        let before = reachable.len();
        for (&state, step) in &steps {
            if reachable.contains(&step.rule.success)
                || step.failure.is_some_and(|s| reachable.contains(&s))
            {
                reachable.insert(state);
            }
        }
        if before == reachable.len() {
            break;
        }
    }
    if !reachable.contains(&policy.initial) || steps.keys().any(|state| !reachable.contains(state))
    {
        return Err("unreachableGoal");
    }
    Ok(Plan {
        initial: policy.initial,
        goal: policy.goal,
        priced_base: policy.priced_base,
        steps,
    })
}

fn line(id: MaterialKey, quantity: String, label: &impl Fn(u64) -> String) -> BudgetMaterial {
    BudgetMaterial {
        item_id: id.map(|v| v.to_string()),
        name: id.map(label).unwrap_or_else(|| "Zeny".into()),
        quantity,
    }
}
// Expected visits solve (I - Pᵀ) v = start for the finite, absorbing state
// graph. Pivoting rejects genuinely singular/non-finite policies.
fn solve(mut matrix: Vec<Vec<f64>>) -> Result<Vec<f64>, &'static str> {
    let n = matrix.len();
    for i in 0..n {
        let pivot = (i..n)
            .max_by(|&a, &b| matrix[a][i].abs().total_cmp(&matrix[b][i].abs()))
            .unwrap();
        matrix.swap(i, pivot);
        let scale = matrix[i][i];
        if scale == 0.0 || !scale.is_finite() {
            return Err("overflow");
        }
        for value in &mut matrix[i][i..=n] {
            *value /= scale;
        }
        let row = matrix[i].clone();
        for (j, other) in matrix.iter_mut().enumerate() {
            if j == i {
                continue;
            }
            let factor = other[i];
            for k in i..=n {
                other[k] -= factor * row[k];
            }
        }
    }
    let visits: Vec<_> = matrix.iter().map(|r| r[n]).collect();
    if visits.iter().any(|v| !v.is_finite() || *v < 0.0) {
        return Err("overflow");
    }
    Ok(visits)
}
pub fn mathematical(
    policy: &RefinementPolicy,
    resolve: impl Fn(&str) -> Option<u64>,
    label: impl Fn(u64) -> String,
) -> Result<RefinementResult, &'static str> {
    let plan = prepare(policy, &resolve)?;
    let positions: BTreeMap<_, _> = plan
        .steps
        .keys()
        .enumerate()
        .map(|(i, &s)| (s, i))
        .collect();
    let n = positions.len();
    let mut matrix = vec![vec![0.0; n + 1]; n];
    for (state, &i) in &positions {
        matrix[i][i] += 1.0;
        if *state == plan.initial {
            matrix[i][n] = 1.0;
        }
        let step = &plan.steps[state];
        let p = step.rule.weight as f64 / step.rule.range as f64;
        if let Some(&j) = positions.get(&step.rule.success) {
            matrix[j][i] -= p;
        }
        if let Some(&j) = step.failure.and_then(|s| positions.get(&s)) {
            matrix[j][i] -= 1.0 - p;
        }
    }
    let visits = solve(matrix)?;
    let mut materials = BTreeMap::<MaterialKey, f64>::new();
    let mut actions = Vec::new();
    let mut attempts = 0.0;
    let mut copies = if plan.priced_base { 1.0 } else { 0.0 };
    for (&state, &i) in &positions {
        let step = &plan.steps[&state];
        let count = visits[i];
        let success = count * step.rule.weight as f64 / step.rule.range as f64;
        let failures = (count - success).max(0.0);
        attempts += count;
        if step.rule.failure == Failure::Replace {
            copies += failures;
        }
        for &(id, qty) in &step.materials {
            *materials.entry(id).or_default() += qty as f64 * count;
        }
        actions.push(StepCount {
            from: state,
            method: step.rule.method.clone(),
            attempts: format!("{count:.2}"),
            successes: format!("{success:.2}"),
            failures: format!("{failures:.2}"),
            failure: step.rule.failure,
            weight: step.rule.weight,
            range: step.rule.range,
        });
    }
    if !attempts.is_finite() || !copies.is_finite() || materials.values().any(|v| !v.is_finite()) {
        return Err("overflow");
    }
    Ok(RefinementResult {
        materials: materials
            .into_iter()
            .filter(|(_, n)| *n > 0.0)
            .map(|(id, n)| line(id, format!("{n:.2}"), &label))
            .collect(),
        actions,
        attempts: format!("{attempts:.2}"),
        base_equipment_count: format!("{copies:.2}"),
    })
}
pub fn trial(
    policy: &RefinementPolicy,
    resolve: impl Fn(&str) -> Option<u64>,
    label: impl Fn(u64) -> String,
    mut draw: impl FnMut(u64) -> Result<u64, String>,
    cancelled: impl Fn() -> bool,
) -> Result<RefinementResult, &'static str> {
    let plan = prepare(policy, &resolve)?;
    let mut state = plan.initial;
    let mut materials = BTreeMap::<MaterialKey, u128>::new();
    let mut counts = BTreeMap::<EnhancementState, (u128, u128)>::new();
    let mut attempts = 0u128;
    let mut copies = if plan.priced_base { 1u128 } else { 0 };
    while state != plan.goal {
        if cancelled() {
            return Err("simulationCancelled");
        }
        let step = &plan.steps[&state];
        attempts = attempts.checked_add(1).ok_or("overflow")?;
        for &(id, qty) in &step.materials {
            let material = materials.entry(id).or_default();
            *material = material.checked_add(u128::from(qty)).ok_or("overflow")?;
        }
        let count = counts.entry(state).or_default();
        count.0 += 1;
        let roll = draw(step.rule.range).map_err(|_| "randomSource")?;
        if roll >= step.rule.range {
            return Err("randomSource");
        }
        if roll < step.rule.weight {
            count.1 += 1;
            state = step.rule.success;
            continue;
        }
        if step.rule.failure == Failure::Replace {
            copies = copies.checked_add(1).ok_or("overflow")?;
        }
        state = step.failure.ok_or("invalidRule")?;
    }
    let actions = counts
        .into_iter()
        .map(|(from, (attempts, successes))| StepCount {
            from,
            method: plan.steps[&from].rule.method.clone(),
            attempts: attempts.to_string(),
            successes: successes.to_string(),
            failures: (attempts - successes).to_string(),
            failure: plan.steps[&from].rule.failure,
            weight: plan.steps[&from].rule.weight,
            range: plan.steps[&from].rule.range,
        })
        .collect();
    Ok(RefinementResult {
        materials: materials
            .into_iter()
            .map(|(id, n)| line(id, n.to_string(), &label))
            .collect(),
        actions,
        attempts: attempts.to_string(),
        base_equipment_count: copies.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(g: u8, r: u8) -> EnhancementState {
        EnhancementState {
            grade: g,
            refine: r,
        }
    }
    fn rule(
        from: EnhancementState,
        success: EnhancementState,
        weight: u64,
        failure: Failure,
    ) -> RefinementRule {
        RefinementRule {
            from,
            success,
            method: "test".into(),
            weight,
            range: 100,
            failure,
            cost: Cost {
                zeny: 10,
                materials: vec![],
            },
        }
    }
    #[test]
    fn downgrade_and_grade_success_use_the_same_exact_state_transitions() {
        let policy = RefinementPolicy {
            initial: s(0, 0),
            goal: s(1, 1),
            priced_base: false,
            rules: vec![
                rule(s(0, 0), s(0, 1), 100, Failure::Stay),
                rule(s(0, 1), s(1, 0), 50, Failure::Stay),
                rule(s(1, 0), s(1, 1), 100, Failure::Stay),
            ],
        };
        let math = mathematical(&policy, |_| None, |_| String::new()).unwrap();
        assert_eq!(math.attempts, "4.00");
        assert_eq!(math.materials[0].quantity, "40.00");
        let mut rolls = [0, 99, 0, 0].into_iter();
        let actual = trial(
            &policy,
            |_| None,
            |_| String::new(),
            |_| Ok(rolls.next().unwrap()),
            || false,
        )
        .unwrap();
        assert_eq!(actual.attempts, "4");
    }
    #[test]
    fn downgrades_are_not_stays() {
        let policy = RefinementPolicy {
            initial: s(0, 0),
            goal: s(0, 2),
            priced_base: false,
            rules: vec![
                rule(s(0, 0), s(0, 1), 50, Failure::Stay),
                rule(s(0, 1), s(0, 2), 50, Failure::Drop { refine: 0 }),
            ],
        };
        let m = mathematical(&policy, |_| None, |_| String::new()).unwrap();
        assert_eq!(m.attempts, "6.00");
        let mut rolls = [0, 99, 99, 0, 0].into_iter();
        let a = trial(
            &policy,
            |_| None,
            |_| String::new(),
            |_| Ok(rolls.next().unwrap()),
            || false,
        )
        .unwrap();
        assert_eq!(a.attempts, "5");
    }
}

// Reviewed TWRO source tables contain only the selected non-destructive
// materials and paths. No other server's refinement mechanics are inferred.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RefineStage {
    from: u8,
    rate: u64,
    item_id: u64,
    drop: Option<u8>,
    blessing: u64,
    require_blessing: bool,
    #[serde(default)]
    alternatives: Vec<RefineOre>,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct RefineOre {
    item_id: u64,
    rate: u64,
    drop: Option<u8>,
}
impl RefineStage {
    fn ores(&self) -> impl Iterator<Item = RefineOre> + '_ {
        std::iter::once(RefineOre {
            item_id: self.item_id,
            rate: self.rate,
            drop: self.drop,
        })
        .chain(self.alternatives.iter().copied())
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RefineProfile {
    pub id: String,
    pub min_initial: u8,
    pub max_refine: u8,
    pub grade: bool,
    pub replacement_from: Option<u8>,
    stages: Vec<RefineStage>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GradeStep {
    pub grade: u8,
    pub refine: u8,
    rate: u64,
    item_id: u64,
    quantity: u64,
    zeny: u64,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefinementCatalog {
    source: String,
    schema_version: u32,
    blessing_item_id: u64,
    profiles: Vec<RefineProfile>,
    grade_steps: Vec<GradeStep>,
}
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RefineMethod {
    Mathematical,
    Simulation,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RefineSelection {
    pub item_id: u64,
    pub blessing: bool,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RefineRequest {
    pub profile_id: String,
    pub initial_refine: u8,
    pub initial_grade: u8,
    pub goal_refine: u8,
    pub goal_grade: u8,
    pub blessing_from: u8,
    #[serde(default)]
    pub selections: BTreeMap<u8, RefineSelection>,
    pub grade_at: [u8; 4],
    pub method: RefineMethod,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefineOptions {
    pub source: String,
    pub profiles: Vec<RefineProfile>,
    pub grade_steps: Vec<GradeStep>,
    pub material_names: BTreeMap<u64, String>,
}

impl RefinementCatalog {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let catalog: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if catalog.schema_version != 1
            || catalog.source.is_empty()
            || catalog.blessing_item_id == 0
            || catalog.profiles.is_empty()
        {
            return Err("invalid refinement catalog".into());
        }
        let mut ids = BTreeSet::new();
        for profile in &catalog.profiles {
            if profile.id.is_empty()
                || !ids.insert(&profile.id)
                || profile.min_initial >= profile.max_refine
                || profile.max_refine > 20
                || profile
                    .stages
                    .iter()
                    .map(|s| s.from)
                    .ne(profile.min_initial..profile.max_refine)
            {
                return Err("invalid refinement stage inventory".into());
            }
            for stage in &profile.stages {
                let mut ores = BTreeSet::new();
                for ore in stage.ores() {
                    if ore.rate == 0
                        || ore.rate > 100
                        || ore.item_id == 0
                        || !ores.insert(ore.item_id)
                        || stage.require_blessing && stage.blessing == 0
                        || ore.rate < 100
                            && ore.drop.is_none()
                            && !stage.require_blessing
                            && !profile.replacement_from.is_some_and(|r| stage.from >= r)
                        || ore.drop.is_some_and(|d| d > stage.from)
                    {
                        return Err("invalid refinement stage rule".into());
                    }
                }
            }
        }
        let mut grade_rows = BTreeSet::new();
        for step in &catalog.grade_steps {
            if step.grade >= 4
                || step.refine > 20
                || step.rate == 0
                || step.rate > 100
                || step.quantity == 0
                || step.item_id == 0
                || !grade_rows.insert((step.grade, step.refine))
            {
                return Err("invalid grade rule".into());
            }
        }
        if (0..4).any(|g| !grade_rows.iter().any(|(grade, _)| *grade == g)) {
            return Err("incomplete grade inventory".into());
        }
        Ok(catalog)
    }
    pub fn options(&self) -> RefineOptions {
        RefineOptions {
            source: self.source.clone(),
            profiles: self.profiles.clone(),
            grade_steps: self.grade_steps.clone(),
            material_names: BTreeMap::new(),
        }
    }
    pub fn material_ids(&self) -> BTreeSet<u64> {
        self.profiles
            .iter()
            .flat_map(|p| p.stages.iter())
            .flat_map(RefineStage::ores)
            .map(|ore| ore.item_id)
            .chain(self.grade_steps.iter().map(|step| step.item_id))
            .chain(std::iter::once(self.blessing_item_id))
            .collect()
    }
    pub fn policy(&self, request: &RefineRequest) -> Result<RefinementPolicy, &'static str> {
        use crate::enchant_source::RecipeMaterial;
        let profile = self
            .profiles
            .iter()
            .find(|p| p.id == request.profile_id)
            .ok_or("unknownProfile")?;
        if request.initial_refine < profile.min_initial
            || request.initial_refine > profile.max_refine
            || request.goal_refine > profile.max_refine
            || request.initial_grade > request.goal_grade
            || request.goal_grade > 4
            || !profile.grade
                && (request.initial_grade != 0
                    || request.goal_grade != 0
                    || request.initial_refine != profile.min_initial)
            || profile.grade && !(7..=10).contains(&request.blessing_from)
        {
            return Err("invalidRefinementRange");
        }
        for (&from, selection) in &request.selections {
            let stage = profile
                .stages
                .iter()
                .find(|s| s.from == from)
                .ok_or("invalidRefinementSelection")?;
            if !stage.ores().any(|ore| ore.item_id == selection.item_id)
                || selection.blessing && stage.blessing == 0
                || stage.require_blessing && !selection.blessing
            {
                return Err("invalidRefinementSelection");
            }
        }
        let base_refine = profile
            .replacement_from
            .filter(|&base| request.goal_refine > base);
        let priced_base = base_refine.is_some();
        if let Some(base) = base_refine {
            if request.initial_refine != base || request.initial_grade != request.goal_grade {
                return Err("refinementRequiresBase");
            }
        }
        let initial = EnhancementState {
            grade: request.initial_grade,
            refine: request.initial_refine,
        };
        let goal = EnhancementState {
            grade: request.goal_grade,
            refine: request.goal_refine,
        };
        if initial > goal {
            return Err("invalidRefinementRange");
        }
        let mut rules = vec![];
        let material = |id: u64, quantity: u64| RecipeMaterial {
            code: format!("npc-id:{id}"),
            quantity,
        };
        for grade in initial.grade..=goal.grade {
            let terminal = if grade < goal.grade {
                request.grade_at[usize::from(grade)]
            } else {
                goal.refine
            };
            if grade == initial.grade && initial.refine > terminal {
                return Err("invalidGradeThreshold");
            }
            if terminal > profile.max_refine {
                return Err("invalidGradeThreshold");
            }
            for stage in profile
                .stages
                .iter()
                .filter(|s| s.from < terminal && base_refine.is_none_or(|base| s.from >= base))
            {
                let selection = request.selections.get(&stage.from);
                let ore = if let Some(selection) = selection {
                    stage
                        .ores()
                        .find(|ore| ore.item_id == selection.item_id)
                        .ok_or("invalidRefinementSelection")?
                } else {
                    stage.ores().next().ok_or("invalidRefinementSelection")?
                };
                let use_blessing = selection.map_or(
                    stage.blessing > 0 && (!profile.grade || stage.from >= request.blessing_from),
                    |selected| selected.blessing,
                );
                if stage.require_blessing && !use_blessing {
                    return Err("unsafeRefinement");
                }
                let failure = if use_blessing || ore.rate == 100 {
                    Failure::Stay
                } else if priced_base && ore.drop.is_none() {
                    Failure::Replace
                } else {
                    let drop = ore.drop.ok_or("unsafeRefinement")?;
                    Failure::Drop {
                        refine: stage
                            .from
                            .checked_sub(drop)
                            .ok_or("invalidRefinementRange")?,
                    }
                };
                let mut materials = vec![material(ore.item_id, 1)];
                if use_blessing {
                    materials.push(material(self.blessing_item_id, stage.blessing));
                }
                rules.push(RefinementRule {
                    from: EnhancementState {
                        grade,
                        refine: stage.from,
                    },
                    success: EnhancementState {
                        grade,
                        refine: stage.from + 1,
                    },
                    method: if use_blessing {
                        "refineBlessed"
                    } else {
                        "refine"
                    }
                    .into(),
                    weight: ore.rate,
                    range: 100,
                    failure,
                    cost: Cost { zeny: 0, materials },
                });
            }
            if grade < goal.grade {
                let step = self
                    .grade_steps
                    .iter()
                    .find(|s| s.grade == grade && s.refine == terminal)
                    .ok_or("invalidGradeThreshold")?;
                rules.push(RefinementRule {
                    from: EnhancementState {
                        grade,
                        refine: terminal,
                    },
                    success: EnhancementState {
                        grade: grade + 1,
                        refine: 0,
                    },
                    method: "grade".into(),
                    weight: step.rate,
                    range: 100,
                    failure: Failure::Stay,
                    cost: Cost {
                        zeny: step.zeny,
                        materials: vec![material(step.item_id, step.quantity)],
                    },
                });
            }
        }
        Ok(RefinementPolicy {
            initial,
            goal,
            priced_base,
            rules,
        })
    }
}

#[cfg(test)]
mod official_tests {
    use super::*;
    fn request(profile: &str, initial: u8, target: u8) -> RefineRequest {
        RefineRequest {
            profile_id: profile.into(),
            initial_refine: initial,
            goal_refine: target,
            initial_grade: 0,
            goal_grade: 0,
            blessing_from: 10,
            selections: BTreeMap::new(),
            grade_at: [9, 10, 11, 11],
            method: RefineMethod::Mathematical,
        }
    }
    fn catalog() -> RefinementCatalog {
        RefinementCatalog::read(include_bytes!("../../../data/json/refinement_budget.json"))
            .unwrap()
    }
    fn resolve(code: &str) -> Option<u64> {
        code.strip_prefix("npc-id:")?.parse().ok()
    }
    fn amount(result: &RefinementResult, id: Option<&str>) -> String {
        result
            .materials
            .iter()
            .find(|m| m.item_id.as_deref() == id)
            .unwrap()
            .quantity
            .clone()
    }
    #[test]
    fn old_weapon_protected_and_advanced_blessing_thresholds_match_tables() {
        let cat = catalog();
        let r = request("weapon4", 7, 8);
        let p = cat.policy(&r).unwrap();
        let m = mathematical(&p, resolve, |id| id.to_string()).unwrap();
        assert_eq!(m.attempts, "2.50");
        assert_eq!(amount(&m, Some("6635")), "2.50");
        assert_eq!(amount(&m, Some("7620")), "2.50");
        let mut r = request("armor2", 7, 8);
        r.blessing_from = 7;
        let p = cat.policy(&r).unwrap();
        let m = mathematical(&p, resolve, |id| id.to_string()).unwrap();
        assert_eq!(m.attempts, "2.50");
        assert_eq!(amount(&m, Some("6635")), "2.50");
        r.blessing_from = 10;
        let p = cat.policy(&r).unwrap();
        let m = mathematical(&p, resolve, |id| id.to_string()).unwrap();
        assert!(m.attempts.parse::<f64>().unwrap() > 2.5);
        assert!(!m
            .materials
            .iter()
            .any(|m| m.item_id.as_deref() == Some("6635")));
    }
    #[test]
    fn per_stage_ores_and_blessing_use_verified_graph() {
        let cat = catalog();
        let mut r = request("weapon5", 7, 9);
        r.selections.insert(
            7,
            RefineSelection {
                item_id: 1000332,
                blessing: true,
            },
        );
        r.selections.insert(
            8,
            RefineSelection {
                item_id: 1000334,
                blessing: false,
            },
        );
        let p = cat.policy(&r).unwrap();
        let from7 = p.rules.iter().find(|x| x.from.refine == 7).unwrap();
        assert_eq!(from7.weight, 20);
        assert_eq!(from7.failure, Failure::Stay);
        assert_eq!(from7.cost.materials[0].code, "npc-id:1000332");
        let from8 = p.rules.iter().find(|x| x.from.refine == 8).unwrap();
        assert_eq!(from8.weight, 40);
        assert_eq!(from8.failure, Failure::Drop { refine: 7 });
        assert_eq!(from8.cost.materials.len(), 1);
        let m = mathematical(&p, resolve, |id| id.to_string()).unwrap();
        assert_eq!(amount(&m, Some("1000332")), "12.50");
        assert_eq!(amount(&m, Some("1000334")), "2.50");
        r.selections.insert(
            7,
            RefineSelection {
                item_id: 9999,
                blessing: true,
            },
        );
        assert!(cat.policy(&r).is_err());
        let mut legacy = request("weapon4", 7, 8);
        legacy.selections.insert(
            7,
            RefineSelection {
                item_id: 984,
                blessing: false,
            },
        );
        assert!(cat.policy(&legacy).is_err());
        legacy.selections.get_mut(&7).unwrap().blessing = true;
        let p = cat.policy(&legacy).unwrap();
        assert_eq!(
            mathematical(&p, resolve, |id| id.to_string())
                .unwrap()
                .attempts,
            "5.00"
        );
    }
    #[test]
    fn grade_reset_charges_only_the_protected_recipe() {
        let cat = catalog();
        let mut r = request("weapon5", 9, 0);
        r.goal_grade = 1;
        let p = cat.policy(&r).unwrap();
        let m = mathematical(&p, resolve, |id| id.to_string()).unwrap();
        assert_eq!(m.attempts, "10.00");
        assert_eq!(amount(&m, Some("1000325")), "50.00");
        assert_eq!(amount(&m, None), "5000000.00");
        r.grade_at[0] = 11;
        let p = cat.policy(&r).unwrap();
        assert!(p.rules.iter().any(|step| step.from.grade == 0
            && step.from.refine == 11
            && step.weight == 70
            && step.success.refine == 0));
    }
    #[test]
    fn high_advanced_failure_restarts_from_priced_14_and_shadow_from_4() {
        let cat = catalog();
        let r = request("weapon5", 14, 15);
        let p = cat.policy(&r).unwrap();
        let m = mathematical(&p, resolve, |id| id.to_string()).unwrap();
        assert_eq!(m.base_equipment_count, "10.00");
        assert_eq!(amount(&m, Some("1000336")), "10.00");
        let mut rolls = [99, 99, 0].into_iter();
        let a = trial(
            &p,
            resolve,
            |id| id.to_string(),
            |_| Ok(rolls.next().unwrap()),
            || false,
        )
        .unwrap();
        assert_eq!(a.base_equipment_count, "3");
        assert_eq!((a.actions[0].weight, a.actions[0].range), (10, 100));
        assert!(a
            .materials
            .iter()
            .all(|m| m.quantity.parse::<u128>().is_ok()));
        assert!(a
            .actions
            .iter()
            .all(|a| [&a.attempts, &a.successes, &a.failures]
                .into_iter()
                .all(|n| n.parse::<u128>().is_ok())));
        assert!(a.attempts.parse::<u128>().is_ok());
        let mut shadow = request("shadowArmor", 4, 5);
        shadow.blessing_from = 7;
        let p = cat.policy(&shadow).unwrap();
        let m = mathematical(&p, resolve, |id| id.to_string()).unwrap();
        assert_eq!(m.base_equipment_count, "1.11");
        assert_eq!(amount(&m, Some("7619")), "1.11");
    }
}
