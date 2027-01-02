//! Read-only refinement/grade planning from an explicitly selected ruleset.
//! No rates, material recipes or failure semantics are inferred from item names.
use super::budget_cost::{material_lines, BudgetMaterial, MaterialKey};
use super::enchant::Cost;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
mod accounting;
pub use accounting::{AcquisitionReport, ExactQuantity, StageMaterial, StageTotals};
mod candidates;
pub use candidates::{
    BlessingRange, MinimumRules, RefinementAction, RefinementCandidates, RefinementMaterial,
    RefinementOutcome,
};
mod exact;
mod hammer;
mod optimizer;
mod receipt;
mod special;
use exact::{integer, probability, quantity, solve, Amount};
pub use hammer::{HammerRequest, HammerRule, HammerSummary};
use num_traits::{One, Zero};
pub use optimizer::{
    BaseMode, ExpectedCost, OptimizationChoice, OptimizationObjective, OptimizationPrices,
    OptimizationSummary, RefinementPhase, StrategyOverride,
};
pub use special::{RefineEquipment, SpecialRule};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnhancementState {
    pub grade: u8,
    pub refine: u8,
}
// The V3 request has one grade threshold per transition N → D → C → B → A.
const GRADE_TRANSITIONS: usize = 4;
impl EnhancementState {
    fn valid(self) -> bool {
        usize::from(self.grade) <= GRADE_TRANSITIONS
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind", deny_unknown_fields)]
pub enum Failure {
    Stay,
    Drop {
        refine: u8,
    },
    Replace,
    Mixed {
        refine: u8,
        #[serde(rename = "breakWeight")]
        break_weight: u64,
        range: u64,
    },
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub special_item_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_item_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub success_refine: Option<u8>,
    pub from: EnhancementState,
    pub method: String,
    pub attempts: String,
    pub successes: String,
    pub failures: String,
    pub stay_failures: String,
    pub drop_failures: String,
    pub break_failures: String,
    pub other_failures: String,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hammer: Option<HammerSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub optimization: Option<OptimizationSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acquisition: Option<AcquisitionReport>,
}

#[derive(Clone, Copy)]
struct Outcome {
    next: EnhancementState,
    weight: u64,
    success: bool,
    destroyed: bool,
    hammer_refine: Option<u8>,
}
struct Step {
    method: String,
    materials: Vec<(MaterialKey, u64)>,
    weight: u64,
    range: u64,
    failure: Failure,
    outcomes: Vec<Outcome>,
}
impl Step {
    fn roll(
        &self,
        draw: &mut impl FnMut(u64) -> Result<u64, String>,
    ) -> Result<&Outcome, &'static str> {
        Ok(if self.method == "hammer" && self.outcomes.len() == 1 {
            &self.outcomes[0]
        } else {
            let mut roll = draw(self.range).map_err(|_| "randomSource")?;
            if roll >= self.range {
                return Err("randomSource");
            }
            self.outcomes
                .iter()
                .find(|o| {
                    if roll < o.weight {
                        true
                    } else {
                        roll -= o.weight;
                        false
                    }
                })
                .ok_or("randomSource")?
        })
    }

    // A replacement chain has no intervening jumps, drops or grade changes.
    // Both the optimizer and the accounting pass must use the same test.
    fn advances_or_replaces(&self, from: EnhancementState, base: EnhancementState) -> bool {
        self.outcomes.iter().all(|o| {
            if o.success {
                o.next.grade == from.grade && Some(o.next.refine) == from.refine.checked_add(1)
            } else {
                o.destroyed && o.next == base
            }
        })
    }
}

struct Plan {
    initial: EnhancementState,
    goal: EnhancementState,
    priced_base: bool,
    steps: BTreeMap<EnhancementState, Step>,
}
fn hammer_step(h: &hammer::HammerPlan, goal: EnhancementState) -> Step {
    Step {
        method: "hammer".into(),
        materials: vec![(Some(h.item_id), 1)],
        weight: h.weight,
        range: hammer::HAMMER_RANGE,
        failure: Failure::Stay,
        outcomes: h
            .weights
            .iter()
            .enumerate()
            .filter(|(_, w)| **w > 0)
            .map(|(refine, &weight)| Outcome {
                next: EnhancementState {
                    grade: 0,
                    refine: (refine as u8).min(goal.refine),
                },
                weight,
                success: refine as u8 >= h.threshold,
                destroyed: false,
                hammer_refine: Some(refine as u8),
            })
            .collect(),
    }
}
fn rule_step(
    rule: &RefinementRule,
    initial: EnhancementState,
    priced_base: bool,
    resolve: &impl Fn(&str) -> Option<u64>,
) -> Result<Step, &'static str> {
    let split = match rule.failure {
        Failure::Mixed {
            range,
            break_weight,
            refine,
        } => {
            if range <= 1
                || break_weight == 0
                || break_weight >= range
                || refine >= rule.from.refine
            {
                return Err("invalidRule");
            }
            Some((range, break_weight, refine))
        }
        _ => None,
    };
    let scale = split.map_or(1, |(range, _, _)| range);
    let range = rule.range.checked_mul(scale).ok_or("overflow")?;
    let weight = rule.weight.checked_mul(scale).ok_or("overflow")?;
    let mut outcomes = vec![Outcome {
        next: rule.success,
        weight,
        success: true,
        destroyed: false,
        hammer_refine: None,
    }];
    if rule.weight < rule.range {
        let failures = rule.range - rule.weight;
        let mut add_failure = |next, weight, destroyed| {
            outcomes.push(Outcome {
                next,
                weight,
                success: false,
                destroyed,
                hammer_refine: None,
            })
        };
        let drop_to = |refine| EnhancementState {
            grade: rule.from.grade,
            refine,
        };
        match rule.failure {
            Failure::Stay => add_failure(rule.from, failures, false),
            Failure::Replace if priced_base => add_failure(initial, failures, true),
            Failure::Replace => return Err("unsafeRefinement"),
            Failure::Drop { refine } => add_failure(drop_to(refine), failures, false),
            Failure::Mixed {
                refine,
                break_weight,
                range,
            } if priced_base => {
                // The split is conditional on failure, not on all attempts.
                add_failure(
                    initial,
                    failures.checked_mul(break_weight).ok_or("overflow")?,
                    true,
                );
                add_failure(
                    drop_to(refine),
                    failures
                        .checked_mul(range - break_weight)
                        .ok_or("overflow")?,
                    false,
                );
            }
            Failure::Mixed { .. } => return Err("unsafeRefinement"),
        }
    }
    Ok(Step {
        method: rule.method.clone(),
        materials: material_lines(&rule.cost, resolve)?,
        weight,
        range,
        failure: rule.failure,
        outcomes,
    })
}
fn prepare(
    policy: &RefinementPolicy,
    resolve: &impl Fn(&str) -> Option<u64>,
    hammer: Option<&hammer::HammerPlan>,
) -> Result<Plan, &'static str> {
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
                && (Some(rule.success.refine) == rule.from.refine.checked_add(1)
                    || (rule.method == "specialRefine"
                        && rule.weight == rule.range
                        && rule.success.refine > rule.from.refine)))
                || rule.success.grade == rule.from.grade + 1)
            || matches!(rule.failure,Failure::Drop{refine} | Failure::Mixed{refine,..} if refine>=rule.from.refine)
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
        let step =
            if let Some(h) = hammer.filter(|h| state.grade == 0 && state.refine < h.threshold) {
                hammer_step(h, policy.goal)
            } else {
                rule_step(
                    *rules.get(&state).ok_or("missingRule")?,
                    policy.initial,
                    policy.priced_base,
                    resolve,
                )?
            };
        queue.extend(step.outcomes.iter().map(|o| o.next));
        steps.insert(state, step);
    }
    let mut reachable = BTreeSet::from([policy.goal]);
    loop {
        let before = reachable.len();
        for (&state, step) in &steps {
            if step.outcomes.iter().any(|o| reachable.contains(&o.next)) {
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
pub fn mathematical(
    policy: &RefinementPolicy,
    resolve: impl Fn(&str) -> Option<u64>,
    label: impl Fn(u64) -> String,
) -> Result<RefinementResult, &'static str> {
    mathematical_with_hammer(policy, resolve, label, None, None)
}
fn expected_visits(plan: &Plan) -> Result<Vec<Amount>, &'static str> {
    if plan.priced_base
        && plan.initial.grade == plan.goal.grade
        && plan
            .steps
            .iter()
            .all(|(&state, step)| step.advances_or_replaces(state, plan.initial))
    {
        // Each attempt on the next level requires one success on this one.
        // Start with the single terminal success and work backwards.
        let mut needed = Amount::one();
        let mut visits = Vec::with_capacity(plan.steps.len());
        for step in plan.steps.values().rev() {
            needed /= probability(step.weight, step.range);
            visits.push(needed.clone());
        }
        visits.reverse();
        return Ok(visits);
    }
    let positions: BTreeMap<_, _> = plan
        .steps
        .keys()
        .enumerate()
        .map(|(i, &s)| (s, i))
        .collect();
    let n = positions.len();
    // Expected visits solve (I - Pᵀ) v = start. The same exact transition
    // probabilities are used for strategy selection and final projections.
    let mut matrix = vec![vec![Amount::zero(); n]; n];
    let mut starts = vec![[Amount::zero()]; n];
    for (state, &i) in &positions {
        matrix[i][i] = Amount::one();
        if *state == plan.initial {
            starts[i][0] = Amount::one();
        }
        let step = &plan.steps[state];
        for outcome in &step.outcomes {
            if let Some(&j) = positions.get(&outcome.next) {
                matrix[j][i] -= probability(outcome.weight, step.range);
            }
        }
    }
    Ok(solve(matrix, starts)?.into_iter().map(|[v]| v).collect())
}

fn mathematical_with_hammer(
    policy: &RefinementPolicy,
    resolve: impl Fn(&str) -> Option<u64>,
    label: impl Fn(u64) -> String,
    hammer: Option<&hammer::HammerPlan>,
    acquisition: Option<(&Plan, &mut accounting::Accounting)>,
) -> Result<RefinementResult, &'static str> {
    let plan = prepare(policy, &resolve, hammer)?;
    let visits = expected_visits(&plan)?;
    let mut materials = BTreeMap::<MaterialKey, Amount>::new();
    let mut actions = Vec::new();
    let mut attempts = Amount::zero();
    let mut copies = integer(u64::from(plan.priced_base));
    let mut hammer_counts = vec![Amount::zero(); hammer.map_or(0, |h| h.weights.len())];
    let (mut hammer_attempts, mut hammer_success, mut hammer_down, mut hammer_other) = (
        Amount::zero(),
        Amount::zero(),
        Amount::zero(),
        Amount::zero(),
    );
    for ((&state, step), count) in plan.steps.iter().zip(&visits) {
        let success = count * probability(step.weight, step.range);
        let failures = count - &success;
        attempts += count;
        for &(id, qty) in &step.materials {
            *materials.entry(id).or_default() += integer(qty) * count;
        }
        let (mut stay, mut drop, mut broken) = (Amount::zero(), Amount::zero(), Amount::zero());
        for outcome in &step.outcomes {
            let value = count * probability(outcome.weight, step.range);
            if !outcome.success && outcome.hammer_refine.is_none() {
                if outcome.destroyed {
                    broken += &value;
                } else if outcome.next.refine < state.refine {
                    drop += &value;
                } else {
                    stay += &value;
                }
            }
            if outcome.destroyed {
                copies += &value;
            }
            if let Some(rolled) = outcome.hammer_refine {
                hammer_counts[rolled as usize] += &value;
                if !outcome.success {
                    if rolled < state.refine {
                        hammer_down += value;
                    } else {
                        hammer_other += value;
                    }
                }
            }
        }
        if step.method == "hammer" {
            hammer_attempts += count;
            hammer_success += success;
            continue;
        }
        actions.push(StepCount {
            from: state,
            method: step.method.clone(),
            selected_item_id: step
                .materials
                .iter()
                .find_map(|(id, _)| id.map(|v| v.to_string())),
            special_item_id: (step.method == "specialRefine")
                .then(|| step.materials[0].0.unwrap().to_string()),
            success_refine: (step.method == "specialRefine").then(|| step.outcomes[0].next.refine),
            attempts: quantity(count),
            successes: quantity(&success),
            failures: quantity(&failures),
            stay_failures: quantity(&stay),
            drop_failures: quantity(&drop),
            break_failures: quantity(&broken),
            other_failures: quantity(&Amount::zero()),
            failure: step.failure,
            weight: step.weight,
            range: step.range,
        });
    }
    let hammer = hammer.map(|h| {
        actions.insert(
            0,
            StepCount {
                from: plan.initial,
                method: "hammer".into(),
                special_item_id: None,
                selected_item_id: Some(h.item_id.to_string()),
                success_refine: None,
                attempts: quantity(&hammer_attempts),
                successes: quantity(&hammer_success),
                failures: quantity(&(&hammer_attempts - &hammer_success)),
                stay_failures: quantity(&Amount::zero()),
                drop_failures: quantity(&hammer_down),
                break_failures: quantity(&Amount::zero()),
                other_failures: quantity(&hammer_other),
                failure: Failure::Stay,
                weight: h.weight,
                range: hammer::HAMMER_RANGE,
            },
        );
        HammerSummary {
            target_refine: h.threshold,
            outcomes: hammer_counts.iter().map(quantity).collect(),
            downgrades: quantity(&hammer_down),
            other_failures: quantity(&hammer_other),
            final_refine: None,
        }
    });
    if let Some((plan, report)) = acquisition {
        report.mathematical(plan, &copies, &attempts, &materials)?;
    }
    Ok(RefinementResult {
        materials: materials
            .into_iter()
            .filter(|(_, n)| !n.is_zero())
            .map(|(id, n)| line(id, quantity(&n), &label))
            .collect(),
        actions,
        attempts: quantity(&attempts),
        base_equipment_count: quantity(&copies),
        hammer,
        optimization: None,
        acquisition: None,
    })
}
pub fn trial(
    policy: &RefinementPolicy,
    resolve: impl Fn(&str) -> Option<u64>,
    label: impl Fn(u64) -> String,
    draw: impl FnMut(u64) -> Result<u64, String>,
    cancelled: impl Fn() -> bool,
) -> Result<RefinementResult, &'static str> {
    trial_with_hammer(policy, resolve, label, draw, cancelled, None, None)
}
fn trial_with_hammer(
    policy: &RefinementPolicy,
    resolve: impl Fn(&str) -> Option<u64>,
    label: impl Fn(u64) -> String,
    mut draw: impl FnMut(u64) -> Result<u64, String>,
    cancelled: impl Fn() -> bool,
    hammer: Option<&hammer::HammerPlan>,
    acquisition: Option<(&Plan, &mut accounting::Accounting)>,
) -> Result<RefinementResult, &'static str> {
    let plan = prepare(policy, &resolve, hammer)?;
    let mut trial = acquisition.map(|(plan, account)| (accounting::Trial::new(plan), account));
    if let Some((run, _)) = &mut trial {
        run.acquire(&mut draw, &cancelled)?;
    }
    let mut state = plan.initial;
    let mut materials = BTreeMap::<MaterialKey, u128>::new();
    let mut counts = BTreeMap::<EnhancementState, [u128; 5]>::new();
    let mut attempts = 0u128;
    let mut copies = if plan.priced_base { 1u128 } else { 0 };
    let mut hammer_counts = vec![0u128; hammer.map_or(0, |h| h.weights.len())];
    let (mut hammer_attempts, mut hammer_success, mut hammer_down, mut hammer_other) =
        (0u128, 0u128, 0u128, 0u128);
    let mut final_refine = plan.goal.refine;
    while state != plan.goal {
        if cancelled() {
            return Err("simulationCancelled");
        }
        let step = &plan.steps[&state];
        attempts = attempts.checked_add(1).ok_or("overflow")?;
        for &(id, qty) in &step.materials {
            let n = materials.entry(id).or_default();
            *n = n.checked_add(u128::from(qty)).ok_or("overflow")?;
        }
        let outcome = step.roll(&mut draw)?;
        if let Some(rolled) = outcome.hammer_refine {
            hammer_attempts += 1;
            hammer_counts[rolled as usize] += 1;
            if outcome.success {
                hammer_success += 1;
            } else if rolled < state.refine {
                hammer_down += 1;
            } else {
                hammer_other += 1;
            }
            if outcome.next == plan.goal {
                final_refine = rolled;
            }
        } else {
            let count = counts.entry(state).or_default();
            count[0] += 1;
            let bucket = if outcome.success {
                1
            } else if outcome.destroyed {
                4
            } else if outcome.next.refine < state.refine {
                3
            } else {
                2
            };
            count[bucket] += 1;
        }
        if outcome.destroyed {
            copies = copies.checked_add(1).ok_or("overflow")?;
            if let Some((run, _)) = &mut trial {
                run.acquire(&mut draw, &cancelled)?;
            }
        }
        state = outcome.next;
    }
    if let Some((run, account)) = trial {
        *account = run.finish(copies, attempts, materials.clone());
    }
    let mut actions: Vec<_> = counts
        .into_iter()
        .map(|(from, [attempts, successes, stay, drop, broken])| {
            let step = &plan.steps[&from];
            StepCount {
                from,
                method: step.method.clone(),
                selected_item_id: step
                    .materials
                    .iter()
                    .find_map(|(id, _)| id.map(|v| v.to_string())),
                special_item_id: (step.method == "specialRefine")
                    .then(|| step.materials[0].0.unwrap().to_string()),
                success_refine: (step.method == "specialRefine")
                    .then(|| step.outcomes[0].next.refine),
                attempts: attempts.to_string(),
                successes: successes.to_string(),
                failures: (attempts - successes).to_string(),
                stay_failures: stay.to_string(),
                drop_failures: drop.to_string(),
                break_failures: broken.to_string(),
                other_failures: "0".into(),
                failure: step.failure,
                weight: step.weight,
                range: step.range,
            }
        })
        .collect();
    let hammer = hammer.map(|h| {
        actions.insert(
            0,
            StepCount {
                from: plan.initial,
                method: "hammer".into(),
                special_item_id: None,
                selected_item_id: Some(h.item_id.to_string()),
                success_refine: None,
                attempts: hammer_attempts.to_string(),
                successes: hammer_success.to_string(),
                failures: (hammer_attempts - hammer_success).to_string(),
                stay_failures: "0".into(),
                drop_failures: hammer_down.to_string(),
                break_failures: "0".into(),
                other_failures: hammer_other.to_string(),
                failure: Failure::Stay,
                weight: h.weight,
                range: hammer::HAMMER_RANGE,
            },
        );
        HammerSummary {
            target_refine: h.threshold,
            outcomes: hammer_counts.iter().map(ToString::to_string).collect(),
            downgrades: hammer_down.to_string(),
            other_failures: hammer_other.to_string(),
            final_refine: Some(final_refine),
        }
    });
    Ok(RefinementResult {
        materials: materials
            .into_iter()
            .map(|(id, n)| line(id, n.to_string(), &label))
            .collect(),
        actions,
        attempts: attempts.to_string(),
        base_equipment_count: copies.to_string(),
        hammer,
        optimization: None,
        acquisition: None,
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

// User-supplied TWRO tables define the supported outcomes and success rates.
// Conditional weights for ambiguous mixed failures are explicitly user-authorized
// assumptions stored in the external catalog, not official distributions.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RefineStage {
    from: u8,
    rate: u64,
    item_id: u64,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    drop: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    failure_split: Option<FailureSplit>,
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
    #[serde(deserialize_with = "Deserialize::deserialize")]
    drop: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    failure_split: Option<FailureSplit>,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct FailureSplit {
    drop: u8,
    break_weight: u64,
    range: u64,
}
impl RefineStage {
    fn permits(&self, blessing: bool) -> bool {
        if blessing {
            self.blessing > 0
        } else {
            !self.require_blessing
        }
    }

    fn ores(&self) -> impl Iterator<Item = RefineOre> + '_ {
        std::iter::once(RefineOre {
            item_id: self.item_id,
            rate: self.rate,
            drop: self.drop,
            failure_split: self.failure_split,
        })
        .chain(self.alternatives.iter().copied())
    }
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MinimumHighRule {
    minimum_goal: u8,
    base_refine: u8,
    break_unavoidable: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RefineProfile {
    pub id: String,
    pub min_initial: u8,
    pub max_refine: u8,
    pub grade: bool,
    pub replacement_from: Option<u8>,
    /// Legacy optional-blessing regime: protected routes cannot destroy or drop below this floor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy_protection_floor: Option<u8>,
    /// Separate acquisition basis for the upper minimum-cost segment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimum_high: Option<MinimumHighRule>,
    stages: Vec<RefineStage>,
    #[serde(default)]
    pub early_stages: Vec<RefineStage>,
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
    #[serde(skip)]
    receipts: receipt::Signer,
    source: String,
    schema_version: u32,
    blessing_item_id: u64,
    profiles: Vec<RefineProfile>,
    grade_steps: Vec<GradeStep>,
    #[serde(default)]
    shadow_hammers: Vec<HammerRule>,
    #[serde(default)]
    special_source: String,
    #[serde(default)]
    special_rules: Vec<SpecialRule>,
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
    #[serde(default)]
    pub equipment_id: Option<String>,
    pub initial_refine: u8,
    pub initial_grade: u8,
    pub goal_refine: u8,
    pub goal_grade: u8,
    pub blessing_from: u8,
    #[serde(default)]
    pub selections: BTreeMap<u8, RefineSelection>,
    pub grade_at: [u8; GRADE_TRANSITIONS],
    pub method: RefineMethod,
    #[serde(default)]
    pub hammer: Option<HammerRequest>,
    #[serde(default)]
    pub optimization: Option<OptimizationPrices>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShadowRefineEquipment {
    pub id: String,
    pub name: String,
    pub weapon: bool,
    pub armor: bool,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefineOptions {
    pub optimization_objectives: [OptimizationObjective; 2],
    pub strategy_overrides: bool,
    pub blessing_ranges: BTreeMap<String, BlessingRange>,
    pub source: String,
    pub profiles: Vec<RefineProfile>,
    pub grade_steps: Vec<GradeStep>,
    pub material_names: BTreeMap<u64, String>,
    pub shadow_hammers: Vec<HammerRule>,
    pub exchange_costs: BTreeMap<u64, super::exchange::ExchangeUnitCost>,
    pub shadow_equipment: Vec<ShadowRefineEquipment>,
    pub equipment: Vec<RefineEquipment>,
    pub special_rules: Vec<SpecialRule>,
    pub blessing_item_id: u64,
}

impl crate::core::io::runtime_catalog::RuntimeCatalog {
    fn refinement_equipment(&self, id: u64) -> Option<RefineEquipment> {
        use crate::core::entities::item_metadata::{ItemField, ItemKind};
        use crate::{Id, ItemId};
        let item_id = ItemId(Id::Official(std::num::NonZeroU64::new(id)?));
        if self.placements.reference_kinds.get(&id)
            != Some(&crate::official_placement::SourceKind::Equipment)
        {
            return None;
        }
        let slots = self.placements.reference_slots.get(&id)?;
        let item = self.items.get(id)?;
        let limits = self.placements.catalog.refinement_limits(&item_id);
        let special = self
            .refinement
            .special_rules
            .iter()
            .any(|r| r.target_ids.contains(&id));
        if limits.is_some_and(|(max, _)| max == 0) && !special {
            return None;
        }
        let profile = if slots.contains(&31) {
            "shadowWeapon".into()
        } else if [30, 32, 33, 34, 35].iter().any(|slot| slots.contains(slot)) {
            "shadowArmor".into()
        } else {
            let metadata = self.programs.item_metadata(id).ok()?;
            let (kind, level) = match metadata.kind {
                ItemKind::MeleeWeapon | ItemKind::RangedWeapon => {
                    ("weapon", metadata.value_or_zero(ItemField::WeaponLevel))
                }
                ItemKind::Armor => ("armor", metadata.value_or_zero(ItemField::ArmorLevel)),
                _ => return None,
            };
            if limits.is_none() && !special {
                return None;
            }
            format!("{kind}{level}")
        };
        let p = self.refinement.profiles.iter().find(|p| p.id == profile)?;
        Some(RefineEquipment {
            id: id.to_string(),
            name: item.display_name(),
            profile_id: profile,
            gradable: p.grade && limits.is_some_and(|(_, max_grade)| max_grade > 0),
        })
    }
    pub fn refinement_equipment_profile(&self, id: u64) -> Option<String> {
        self.refinement_equipment(id).map(|e| e.profile_id)
    }
    pub fn validate_refinement_equipment(
        &self,
        request: &RefineRequest,
    ) -> Result<(), &'static str> {
        if let Some(id) = request.equipment_id.as_deref() {
            let equipment = self
                .refinement_equipment(id.parse().map_err(|_| "invalidRefinementSelection")?)
                .ok_or("invalidRefinementSelection")?;
            if equipment.profile_id != request.profile_id
                || !equipment.gradable && request.goal_grade > 0
            {
                return Err("invalidRefinementSelection");
            }
        }
        Ok(())
    }
    pub fn refinement_options(&self) -> RefineOptions {
        let mut options = self.refinement.options();
        options.exchange_costs = self.exchange.unit_costs().clone();
        let mut material_ids = self.refinement.material_ids();
        material_ids.extend(self.exchange.material_ids());
        options.material_names = material_ids
            .into_iter()
            .map(|id| {
                let name = self
                    .items
                    .get(id)
                    .map(|item| item.display_name())
                    .unwrap_or_else(|| format!("#{id}"));
                (id, name)
            })
            .collect();
        options.equipment = self
            .placements
            .reference_slots
            .keys()
            .filter_map(|&id| self.refinement_equipment(id))
            .collect();
        options.shadow_equipment = self
            .placements
            .reference_slots
            .iter()
            .filter(|(id, _)| {
                self.placements.reference_kinds.get(id)
                    == Some(&crate::official_placement::SourceKind::Equipment)
            })
            .filter_map(|(&id, slots)| {
                let weapon = slots.contains(&31);
                let armor = [30, 32, 33, 34, 35].iter().any(|slot| slots.contains(slot));
                if !(weapon || armor) {
                    return None;
                }
                let name = self.items.get(id)?.display_name();
                Some(ShadowRefineEquipment {
                    id: id.to_string(),
                    name,
                    weapon,
                    armor,
                })
            })
            .collect();
        options
    }
}

fn reachable_replacement(
    rules: &[RefinementRule],
    initial: EnhancementState,
    goal: EnhancementState,
) -> bool {
    let by_state: BTreeMap<_, _> = rules.iter().map(|rule| (rule.from, rule)).collect();
    let mut queue = VecDeque::from([initial]);
    let mut seen = BTreeSet::new();
    while let Some(state) = queue.pop_front() {
        if state == goal || !seen.insert(state) {
            continue;
        }
        let Some(rule) = by_state.get(&state) else {
            continue;
        };
        queue.push_back(rule.success);
        if rule.weight < rule.range {
            match rule.failure {
                Failure::Replace | Failure::Mixed { .. } => return true,
                Failure::Drop { refine } => queue.push_back(EnhancementState {
                    grade: state.grade,
                    refine,
                }),
                Failure::Stay => {}
            }
        }
    }
    false
}

fn refine_material(id: u64, quantity: u64) -> crate::enchant_source::RecipeMaterial {
    crate::enchant_source::RecipeMaterial {
        code: format!("npc-id:{id}"),
        quantity,
    }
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
                || profile
                    .replacement_from
                    .is_some_and(|base| base < profile.min_initial || base >= profile.max_refine)
                || profile
                    .stages
                    .iter()
                    .map(|s| s.from)
                    .ne(profile.min_initial..profile.max_refine)
            {
                return Err("invalid refinement stage inventory".into());
            }
            if profile
                .legacy_protection_floor
                .is_some_and(|floor| floor < profile.min_initial || floor >= profile.max_refine)
            {
                return Err("invalid legacy protection floor".into());
            }
            if profile.minimum_high.is_some_and(|high| {
                high.minimum_goal <= profile.min_initial
                    || high.minimum_goal > profile.max_refine
                    || high.base_refine < profile.min_initial
                    || high.base_refine > high.minimum_goal
                    || (high.break_unavoidable && high.base_refine == high.minimum_goal)
            }) {
                return Err("invalid minimum high basis".into());
            }
            if !profile.early_stages.is_empty()
                && profile
                    .early_stages
                    .iter()
                    .map(|s| s.from)
                    .ne(0..profile.min_initial)
            {
                return Err("invalid early refinement stage".into());
            }
            for stage in profile.all_stages() {
                let mut ores = BTreeSet::new();
                for ore in stage.ores() {
                    if ore.rate == 0
                        || ore.rate > 100
                        || ore.item_id == 0
                        || !ores.insert(ore.item_id)
                        || stage.require_blessing && stage.blessing == 0
                        || ore.drop.is_some_and(|d| d > stage.from)
                        || ore.failure_split.is_some_and(|split| {
                            ore.drop.is_some()
                                || split.drop == 0
                                || split.drop > stage.from
                                || split.break_weight == 0
                                || split.break_weight >= split.range
                                || split.range > u64::MAX / 100
                        })
                    {
                        return Err("invalid refinement stage rule".into());
                    }
                }
            }
        }
        let mut grade_rows = BTreeSet::new();
        for step in &catalog.grade_steps {
            if usize::from(step.grade) >= GRADE_TRANSITIONS
                || step.rate == 0
                || step.rate > 100
                || step.quantity == 0
                || step.item_id == 0
                || !grade_rows.insert((step.grade, step.refine))
            {
                return Err("invalid grade rule".into());
            }
        }
        if (0..GRADE_TRANSITIONS as u8).any(|g| !grade_rows.iter().any(|(grade, _)| *grade == g)) {
            return Err("incomplete grade inventory".into());
        }
        let mut hammer_ids = BTreeSet::new();
        for rule in &catalog.shadow_hammers {
            if rule.item_id == 0
                || !hammer_ids.insert(rule.item_id)
                || rule.source.is_empty()
                || rule.profiles.is_empty()
                || !hammer::valid_weights(&rule.weights)
                || rule.default_target.is_some_and(|target| {
                    target == 0
                        || rule
                            .weights
                            .get(usize::from(target)..)
                            .is_none_or(|w| w.iter().all(|&n| n == 0))
                })
                || rule.profiles.iter().any(|id| {
                    !catalog.profiles.iter().any(|profile| {
                        &profile.id == id
                            && !profile.grade
                            && usize::from(profile.max_refine) + 1 == rule.weights.len()
                    })
                })
            {
                return Err("invalid shadow hammer rule".into());
            }
        }
        let mut special_ids = BTreeSet::new();
        if !catalog.special_rules.is_empty() && catalog.special_source.is_empty()
            || catalog.special_rules.iter().any(|r| {
                !r.valid()
                    || !special_ids.insert(r.item_id)
                    || r.profile_ids
                        .iter()
                        .any(|id| !catalog.profiles.iter().any(|p| &p.id == id))
            })
        {
            return Err("invalid special refinement rule".into());
        }
        Ok(catalog)
    }
    pub fn options(&self) -> RefineOptions {
        RefineOptions {
            optimization_objectives: [OptimizationObjective::Cost, OptimizationObjective::Attempts],
            strategy_overrides: true,
            blessing_ranges: self
                .profiles
                .iter()
                .filter_map(|p| Some((p.id.clone(), p.blessing_range()?)))
                .collect(),
            source: self.source.clone(),
            profiles: self.profiles.clone(),
            grade_steps: self.grade_steps.clone(),
            material_names: BTreeMap::new(),
            shadow_hammers: self.shadow_hammers.clone(),
            exchange_costs: BTreeMap::new(),
            shadow_equipment: Vec::new(),
            equipment: Vec::new(),
            special_rules: self.special_rules.clone(),
            blessing_item_id: self.blessing_item_id,
        }
    }
    pub fn material_ids(&self) -> BTreeSet<u64> {
        self.profiles
            .iter()
            .flat_map(RefineProfile::all_stages)
            .flat_map(RefineStage::ores)
            .map(|ore| ore.item_id)
            .chain(self.grade_steps.iter().map(|step| step.item_id))
            .chain(std::iter::once(self.blessing_item_id))
            .chain(self.shadow_hammers.iter().map(|rule| rule.item_id))
            .chain(
                self.special_rules
                    .iter()
                    .flat_map(|r| r.materials.iter().map(|m| m.item_id)),
            )
            .collect()
    }
    /// One entry point for both independent simulation methods; Host does
    /// not make decisions about probability distributions or allowed items.
    pub fn calculate(
        &self,
        request: &RefineRequest,
        resolve: impl Fn(&str) -> Option<u64>,
        label: impl Fn(u64) -> String,
        draw: impl FnMut(u64) -> Result<u64, String>,
        cancelled: impl Fn() -> bool,
    ) -> Result<RefinementResult, &'static str> {
        let hammer = self.hammer_plan(request)?;
        if let Some(h) = &hammer {
            if resolve(&format!("npc-id:{}", h.item_id)) != Some(h.item_id) {
                return Err("unknownMaterial");
            }
        }
        let optimized = request
            .optimization
            .as_ref()
            .map(|prices| optimizer::optimize(self, request, prices, &resolve, hammer.as_ref()))
            .transpose()?;
        let manual;
        let mut accounting = accounting::Accounting::default();
        let (policy, report) = if let Some(solution) = &optimized {
            (
                &solution.refinement,
                Some((&solution.acquisition, &mut accounting)),
            )
        } else {
            manual = self.policy(request)?;
            (&manual, None)
        };
        let result = match request.method {
            RefineMethod::Mathematical => {
                mathematical_with_hammer(policy, &resolve, &label, hammer.as_ref(), report)
            }
            RefineMethod::Simulation => trial_with_hammer(
                policy,
                &resolve,
                &label,
                draw,
                cancelled,
                hammer.as_ref(),
                report,
            ),
        }?;
        match optimized {
            Some(solution) => accounting.finish(result, solution, label),
            None => Ok(result),
        }
    }
    fn hammer_plan(
        &self,
        request: &RefineRequest,
    ) -> Result<Option<hammer::HammerPlan>, &'static str> {
        if let Some(selection) = request.hammer.as_ref() {
            if request.initial_refine != 0 || request.initial_grade != 0 {
                return Err("invalidHammer");
            }
            self.selected_hammer(request, selection).map(Some)
        } else {
            Ok(None)
        }
    }
    fn selected_hammer(
        &self,
        request: &RefineRequest,
        selection: &HammerRequest,
    ) -> Result<hammer::HammerPlan, &'static str> {
        if request.goal_grade != 0 || self.box_only(candidates::equipment_id(request)?) {
            return Err("invalidHammer");
        }
        let rule = self
            .shadow_hammers
            .iter()
            .find(|r| r.item_id == selection.item_id && r.profiles.contains(&request.profile_id))
            .ok_or("invalidHammer")?;
        hammer::HammerPlan::new(rule, selection, request.goal_refine)
    }
    fn ordinary_rule(
        &self,
        grade: u8,
        stage: &RefineStage,
        ore: RefineOre,
        use_blessing: bool,
    ) -> Result<RefinementRule, &'static str> {
        if !stage.permits(use_blessing) {
            return Err("unsafeRefinement");
        }
        let failure = if use_blessing || ore.rate == 100 || ore.drop == Some(0) {
            Failure::Stay
        } else if let Some(split) = ore.failure_split {
            Failure::Mixed {
                refine: stage
                    .from
                    .checked_sub(split.drop)
                    .ok_or("invalidRefinementRange")?,
                break_weight: split.break_weight,
                range: split.range,
            }
        } else if ore.drop.is_none() {
            Failure::Replace
        } else {
            Failure::Drop {
                refine: stage
                    .from
                    .checked_sub(ore.drop.ok_or("unsafeRefinement")?)
                    .ok_or("invalidRefinementRange")?,
            }
        };
        let mut materials = vec![refine_material(ore.item_id, 1)];
        if use_blessing {
            materials.push(refine_material(self.blessing_item_id, stage.blessing));
        }
        Ok(RefinementRule {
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
        })
    }
    fn special_rule(grade: u8, from: u8, rule: &SpecialRule, next: u8) -> RefinementRule {
        RefinementRule {
            from: EnhancementState {
                grade,
                refine: from,
            },
            success: EnhancementState {
                grade,
                refine: next,
            },
            method: "specialRefine".into(),
            weight: 100,
            range: 100,
            failure: Failure::Stay,
            cost: Cost {
                zeny: 0,
                materials: rule
                    .materials
                    .iter()
                    .map(|m| refine_material(m.item_id, m.quantity))
                    .collect(),
            },
        }
    }
    fn grade_rule(step: &GradeStep) -> RefinementRule {
        RefinementRule {
            from: EnhancementState {
                grade: step.grade,
                refine: step.refine,
            },
            success: EnhancementState {
                grade: step.grade + 1,
                refine: 0,
            },
            method: "grade".into(),
            weight: step.rate,
            range: 100,
            failure: Failure::Stay,
            cost: Cost {
                zeny: step.zeny,
                materials: vec![refine_material(step.item_id, step.quantity)],
            },
        }
    }
    pub fn policy(&self, request: &RefineRequest) -> Result<RefinementPolicy, &'static str> {
        let profile = self
            .profiles
            .iter()
            .find(|p| p.id == request.profile_id)
            .ok_or("unknownProfile")?;
        let using_hammer = request.hammer.is_some();
        let equipment_id = candidates::equipment_id(request)?;
        let box_only = self.box_only(equipment_id);
        let special = |id: u64, from: u8| {
            self.special_rules.iter().find(|r| {
                r.item_id == id
                    && r.applies(&profile.id, equipment_id, box_only)
                    && r.outcome(from).is_some()
            })
        };
        let special_start = request
            .selections
            .get(&request.initial_refine)
            .is_some_and(|s| {
                special(s.item_id, request.initial_refine)
                    .and_then(|rule| rule.outcome(request.initial_refine))
                    .is_some_and(|next| {
                        next <= request.goal_refine || request.initial_grade < request.goal_grade
                    })
            });
        if box_only && request.goal_grade != 0 {
            return Err("invalidRefinementRange");
        }

        if !using_hammer && !special_start && request.initial_refine < profile.min_initial
            || request.initial_refine > profile.max_refine
            || request.goal_refine > profile.max_refine
            || request.initial_grade > request.goal_grade
            || usize::from(request.goal_grade) > GRADE_TRANSITIONS
            || !profile.grade && (request.initial_grade != 0 || request.goal_grade != 0)
            || profile
                .blessing_range()
                .is_some_and(|r| !(r.min..=r.max).contains(&request.blessing_from))
        {
            return Err("invalidRefinementRange");
        }
        for (&from, selection) in &request.selections {
            if special(selection.item_id, from).is_some() {
                if selection.blessing {
                    return Err("invalidRefinementSelection");
                }
                continue;
            }
            let stage = profile
                .all_stages()
                .find(|s| s.from == from)
                .ok_or("invalidRefinementSelection")?;
            if !stage.ores().any(|ore| ore.item_id == selection.item_id)
                || !stage.permits(selection.blessing)
            {
                return Err("invalidRefinementSelection");
            }
        }
        let base_refine = profile
            .replacement_from
            .filter(|&base| !box_only && request.goal_refine > base);
        let fixed_priced_base = using_hammer || base_refine.is_some();
        if let Some(base) = base_refine {
            if !using_hammer
                && (request.initial_refine != base || request.initial_grade != request.goal_grade)
            {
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
            let mut handled = BTreeSet::new();
            for (&from, selection) in &request.selections {
                if from >= terminal {
                    continue;
                }
                let Some(rule) = special(selection.item_id, from) else {
                    continue;
                };
                let next = rule.outcome(from).unwrap();
                if next > terminal {
                    continue;
                }
                handled.insert(from);
                rules.push(Self::special_rule(grade, from, rule, next));
            }
            for stage in profile
                .all_stages()
                .filter(|s| !box_only && !handled.contains(&s.from) && s.from < terminal)
            {
                let selection = request
                    .selections
                    .get(&stage.from)
                    .filter(|s| special(s.item_id, stage.from).is_none());
                let ore = if let Some(selection) = selection {
                    stage
                        .ores()
                        .find(|ore| ore.item_id == selection.item_id)
                        .ok_or("invalidRefinementSelection")?
                } else {
                    stage.ores().next().ok_or("invalidRefinementSelection")?
                };
                let use_blessing = selection.map_or(
                    stage.require_blessing
                        || stage.blessing > 0 && stage.from >= request.blessing_from,
                    |selected| selected.blessing,
                );
                rules.push(self.ordinary_rule(grade, stage, ore, use_blessing)?);
            }
            if grade < goal.grade {
                let step = self
                    .grade_steps
                    .iter()
                    .find(|s| s.grade == grade && s.refine == terminal)
                    .ok_or("invalidGradeThreshold")?;
                rules.push(Self::grade_rule(step));
            }
        }
        // A legacy base is priced only when the selected reachable route can
        // actually consume a replacement. Its destruction resumes at the selected +N base.
        let priced_base = fixed_priced_base || reachable_replacement(&rules, initial, goal);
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
            equipment_id: None,
            initial_refine: initial,
            goal_refine: target,
            initial_grade: 0,
            goal_grade: 0,
            blessing_from: 10,
            selections: BTreeMap::new(),
            grade_at: [9, 10, 11, 11],
            method: RefineMethod::Mathematical,
            hammer: None,
            optimization: None,
        }
    }
    #[test]
    fn legacy_plus_seven_voucher_is_a_real_minimum_cost_start_action() {
        let catalog = catalog();
        let gift_ids = [
            22909, 22910, 22911, 22912, 22913, 22915, 22916, 22917, 22918, 22919, 22920, 22921,
            22922, 22923, 22924, 22925, 22926, 22927, 22928, 22930, 22931, 22932, 22933, 22934,
            22935, 22936, 22937, 22938, 22943, 22944,
        ];
        let material_ids = catalog.material_ids();
        assert!(gift_ids.iter().all(|id| !material_ids.contains(id)));
        for profile in ["weapon1", "weapon2", "weapon3", "weapon4", "armor1"] {
            let voucher = if profile == "armor1" { 6234 } else { 6230 };
            let prices = || OptimizationPrices {
                objective: OptimizationObjective::Cost,
                overrides: vec![],
                base_mode: BaseMode::Manual,
                unit_prices: material_ids
                    .iter()
                    .map(|&id| (id, if id == voucher { "1" } else { "10000" }.into()))
                    .collect(),
                incomplete_items: BTreeSet::new(),
                excluded_items: BTreeSet::new(),
                forbid_break: false,
                base_price: None,
                strategy: None,
            };
            let mut r = request(profile, 0, 7);
            r.optimization = Some(prices());
            let quote = catalog
                .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
                .unwrap();
            assert_eq!(quote.materials.len(), 1);
            assert_eq!(quote.materials[0].item_id, Some(voucher.to_string()));
            assert_eq!(quote.materials[0].quantity, "1.00");
            let strategy = quote.optimization.unwrap().strategy;
            assert!(strategy.iter().any(|choice| {
                choice.from.refine == 0
                    && choice.method == "specialRefine"
                    && choice.item_id == Some(voucher)
            }));
            r.method = RefineMethod::Simulation;
            r.optimization.as_mut().unwrap().strategy = Some(strategy);
            let simulated = catalog
                .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
                .unwrap();
            assert_eq!(simulated.materials[0].quantity, "1");

            // An already-owned +7 base must never charge a +7 voucher.
            let mut owned = request(profile, 7, 8);
            owned.optimization = Some(prices());
            let quote = catalog
                .calculate(&owned, resolve, |id| id.to_string(), |_| Ok(0), || false)
                .unwrap();
            assert!(quote
                .materials
                .iter()
                .all(|m| m.item_id != Some(voucher.to_string())));
        }
    }

    #[test]
    fn legacy_vouchers_are_profile_scoped_single_material_jumps() {
        let catalog = catalog();
        for profile in ["weapon1", "weapon2", "weapon3", "weapon4", "armor1"] {
            let weapon = profile.starts_with("weapon");
            for (target, item_id) in if weapon {
                [(7, 6230), (9, 6228)]
            } else {
                [(7, 6234), (9, 6232)]
            } {
                let mut r = request(profile, 0, target);
                r.selections.insert(
                    0,
                    RefineSelection {
                        item_id,
                        blessing: false,
                    },
                );
                let m = catalog
                    .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
                    .unwrap();
                assert_eq!(m.materials.len(), 1);
                assert_eq!(
                    m.materials[0].item_id.as_deref(),
                    Some(item_id.to_string().as_str())
                );
                assert_eq!(m.materials[0].quantity, "1.00");
                r.method = RefineMethod::Simulation;
                let m = catalog
                    .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
                    .unwrap();
                assert_eq!(m.materials[0].quantity, "1");
            }
            // Gift envelopes contain one voucher; they cannot be applied
            // directly and are intentionally not a separate priced material.
            let mut envelope = request(profile, 0, 9);
            envelope.selections.insert(
                0,
                RefineSelection {
                    item_id: if weapon { 22913 } else { 22928 },
                    blessing: false,
                },
            );
            assert!(catalog.policy(&envelope).is_err());
        }
        for profile in ["armor1", "weapon5", "armor2", "shadowArmor", "shadowWeapon"] {
            let mut r = request(profile, 0, 9);
            r.selections.insert(
                0,
                RefineSelection {
                    item_id: 6228,
                    blessing: false,
                },
            );
            assert!(catalog.policy(&r).is_err());
        }
        let mut r = request("armor1", 0, 12);
        r.equipment_id = Some("18971".into());
        for item_id in [100270, 6585] {
            r.selections.insert(
                0,
                RefineSelection {
                    item_id,
                    blessing: false,
                },
            );
            assert!(catalog.policy(&r).is_ok());
        }
        // A voucher must not be exposed for explicitly box-only equipment.
        let item = catalog
            .special_rules
            .iter()
            .find(|r| r.box_only)
            .unwrap()
            .target_ids
            .iter()
            .next()
            .unwrap();
        r.equipment_id = Some(item.to_string());
        r.selections.insert(
            0,
            RefineSelection {
                item_id: 6585,
                blessing: false,
            },
        );
        assert!(catalog.policy(&r).is_err());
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
        let mut r = request("weapon4", 7, 8);
        r.blessing_from = 7;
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
        let p = cat.policy(&legacy).unwrap();
        assert_eq!(
            p.rules.iter().find(|r| r.from.refine == 7).unwrap().failure,
            Failure::Replace
        );
        assert!(p.priced_base);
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
    fn shadow_hammer_switches_at_threshold_and_reenters_after_drop_or_break() {
        let cat = catalog();
        let mut r = request("shadowArmor", 0, 10);
        r.hammer = Some(HammerRequest {
            item_id: 23436,
            target_refine: 8,
        });
        r.method = RefineMethod::Simulation;
        let mut rolls = [97000, 99, 99000, 99, 0, 0].into_iter();
        let result = cat
            .calculate(
                &r,
                resolve,
                |id| id.to_string(),
                |_| Ok(rolls.next().unwrap()),
                || false,
            )
            .unwrap();
        assert_eq!(result.attempts, "6");
        assert_eq!(amount(&result, Some("23436")), "2");
        assert_eq!(result.base_equipment_count, "1");
        let summary = result.hammer.unwrap();
        assert_eq!(summary.outcomes[8], "1");
        assert_eq!(summary.outcomes[9], "1");
        assert_eq!(summary.final_refine, Some(10));
        // Independent geometric check: the +9 threshold exits with +10,
        // or with +9 followed by a 20% ordinary success. The failed
        // ordinary attempt falls below the threshold and re-enters hammer.
        r.hammer.as_mut().unwrap().target_refine = 9;
        r.method = RefineMethod::Mathematical;
        let hybrid = cat
            .calculate(
                &r,
                resolve,
                |id| id.to_string(),
                |_| panic!("math cannot draw"),
                || false,
            )
            .unwrap();
        assert_eq!(amount(&hybrid, Some("23436")), "130.79");
        assert_eq!(amount(&hybrid, Some("6241")), "1.43");
        assert_eq!(hybrid.base_equipment_count, "1.00");
        r.method = RefineMethod::Simulation;
        // A destructive ordinary ore replaces the base at +0, so the
        // next operation must be a fresh hammer, not a +4 refine.
        r.hammer.as_mut().unwrap().target_refine = 9;
        r.selections.insert(
            9,
            RefineSelection {
                item_id: 985,
                blessing: false,
            },
        );
        let mut rolls = [99000, 99, 99999].into_iter();
        let result = cat
            .calculate(
                &r,
                resolve,
                |id| id.to_string(),
                |_| Ok(rolls.next().unwrap()),
                || false,
            )
            .unwrap();
        assert_eq!(result.base_equipment_count, "2");
        assert_eq!(amount(&result, Some("23436")), "2");
        assert_eq!(result.attempts, "3");
        // Pure hammer is the same graph with no reachable ordinary stages.
        r.goal_refine = 9;
        r.selections.clear();
        r.method = RefineMethod::Mathematical;
        let math = cat
            .calculate(
                &r,
                resolve,
                |id| id.to_string(),
                |_| panic!("math cannot draw"),
                || false,
            )
            .unwrap();
        assert_eq!(math.attempts, "61.01");
        assert_eq!(math.actions[0].weight, 1639);
        r.method = RefineMethod::Simulation;
        let mut rolls = [40000, 5000, 99999].into_iter();
        let result = cat
            .calculate(
                &r,
                resolve,
                |id| id.to_string(),
                |_| Ok(rolls.next().unwrap()),
                || false,
            )
            .unwrap();
        assert_eq!(result.attempts, "3");
        let summary = result.hammer.unwrap();
        assert_eq!(summary.final_refine, Some(10));
        assert_eq!(summary.downgrades, "1");
        assert_eq!(summary.other_failures, "1");
        r.goal_refine = 4;
        r.hammer.as_mut().unwrap().target_refine = 2;
        let mut rolls = [5000, 0, 0].into_iter();
        let early = cat
            .calculate(
                &r,
                resolve,
                |id| id.to_string(),
                |_| Ok(rolls.next().unwrap()),
                || false,
            )
            .unwrap();
        assert_eq!(early.attempts, "3");
        assert_eq!(amount(&early, Some("985")), "2");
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
