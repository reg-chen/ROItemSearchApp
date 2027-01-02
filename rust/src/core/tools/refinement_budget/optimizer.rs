//! Lexicographic optimization of expected cost and attempts on the shared graph.
//! Pure replacement chains use a forward recurrence. Other actions use
//! exact stochastic shortest path policy iteration.
use super::*;
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum OptimizationObjective {
    #[default]
    Cost,
    Attempts,
}

impl OptimizationObjective {
    // The solver and reports always store [Zeny, operations]. Only the
    // comparison order changes. Never round, weight or combine the units.
    fn compare(self, a: &[Amount; 2], b: &[Amount; 2]) -> Ordering {
        match self {
            Self::Cost => a.cmp(b),
            Self::Attempts => a[1].cmp(&b[1]).then_with(|| a[0].cmp(&b[0])),
        }
    }
}

/// A conditional action at one state, selected from minimum_candidates.
/// A lock does not require visiting that state. It carries no receipt.
#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq, Ord, PartialOrd)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StrategyOverride {
    pub phase: RefinementPhase,
    pub from: EnhancementState,
    pub method: String,
    pub item_id: u64,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OptimizationPrices {
    #[serde(default)]
    pub objective: OptimizationObjective,
    #[serde(default)]
    pub overrides: Vec<StrategyOverride>,
    /// basePrice prices a bare N+0 in automatic mode, or the selected
    /// grade/refine checkpoint itself in manual mode.
    #[serde(default)]
    pub base_mode: BaseMode,
    #[serde(default)]
    pub unit_prices: BTreeMap<u64, String>,
    #[serde(default)]
    pub incomplete_items: BTreeSet<u64>,
    #[serde(default)]
    pub excluded_items: BTreeSet<u64>,
    /// A hard feasibility constraint, irrespective of replacement price.
    #[serde(default)]
    pub forbid_break: bool,
    #[serde(default)]
    pub base_price: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strategy: Option<Vec<OptimizationChoice>>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OptimizationSummary {
    pub objective: OptimizationObjective,
    /// True when state overrides were supplied, even if already optimal.
    pub constrained: bool,
    pub base_mode: BaseMode,
    pub material_ids: BTreeSet<u64>,
    pub unpriced_material_ids: BTreeSet<u64>,
    pub strategy: Vec<OptimizationChoice>,
    pub unpriced_candidates: usize,
    pub unpriced_base: bool,
    /// The user requested no destruction, but explicitly chose a configured
    /// upper segment where destruction is unavoidable for ordinary refinement.
    pub forbid_break_waived: bool,
    /// Mathematical result only. Missing prices contribute zero, as
    /// indicated by the two unpriced fields.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_cost: Option<ExpectedCost>,
    /// All operations in initial acquisition, rebuilds and refinement.
    /// Direct purchases are accounted separately in StageTotals.purchases.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_attempts: Option<ExactQuantity>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExpectedCost {
    pub numerator: String,
    pub denominator: String,
    /// Nearest whole Zeny, rounded once after summing the full expectation.
    pub rounded_zeny: String,
}

impl From<&Amount> for ExpectedCost {
    fn from(value: &Amount) -> Self {
        Self {
            numerator: value.numer().to_string(),
            denominator: value.denom().to_string(),
            rounded_zeny: value.round().to_integer().to_string(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OptimizationChoice {
    pub phase: RefinementPhase,
    pub from: EnhancementState,
    pub method: String,
    pub item_id: Option<u64>,
    /// First row only. Clients must round-trip the entire ordered array.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt: Option<[u8; 32]>,
}
struct Candidate {
    rule: Option<RefinementRule>,
    step: Step,
    material_cost: Amount,
}

impl Candidate {
    fn item_id(&self) -> Option<u64> {
        self.step.materials.iter().find_map(|(id, _)| *id)
    }
}

fn parse_price(value: &str) -> Result<Amount, &'static str> {
    if value.is_empty() || value.len() > 64 || !value.bytes().all(|c| c.is_ascii_digit()) {
        return Err("invalidOptimizationPrice");
    }
    value
        .parse::<num_bigint::BigInt>()
        .map(Amount::from_integer)
        .map_err(|_| "invalidOptimizationPrice")
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum BaseMode {
    #[default]
    Automatic,
    Manual,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, Eq, PartialEq, Ord, PartialOrd)]
#[serde(rename_all = "camelCase")]
pub enum RefinementPhase {
    Acquisition,
    Refinement,
}

use RefinementPhase::{Acquisition, Refinement};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct Node {
    phase: RefinementPhase,
    state: EnhancementState,
}

struct CandidateGraph {
    start: Node,
    initial: EnhancementState,
    goal: EnhancementState,
    rules: MinimumRules,
    all: BTreeMap<Node, Vec<Candidate>>,
}

/// The checkpoint is mandatory exactly once per successful acquisition.
/// A drop below it remains in the refinement phase, where recovery may
/// jump past the checkpoint. Only destruction restarts at the purchase.
fn destination(
    start: Node,
    checkpoint: EnhancementState,
    phase: RefinementPhase,
    outcome: &Outcome,
) -> Node {
    if outcome.destroyed {
        start
    } else {
        Node {
            phase: if outcome.next == checkpoint {
                Refinement
            } else {
                phase
            },
            state: outcome.next,
        }
    }
}

fn build_graph(
    catalog: &RefinementCatalog,
    request: &RefineRequest,
    hammer: Option<&hammer::HammerPlan>,
    overrides: &[StrategyOverride],
) -> Result<CandidateGraph, &'static str> {
    let ruleset = catalog.minimum_rules(request)?;
    let initial = EnhancementState {
        grade: request.initial_grade,
        refine: request.initial_refine,
    };
    let goal = EnhancementState {
        grade: request.goal_grade,
        refine: request.goal_refine,
    };
    if ruleset
        .required_initial
        .is_some_and(|required| initial != required)
    {
        return Err("refinementRequiresBase");
    }
    if initial > goal
        || initial.refine < ruleset.min_initial
        || initial.refine > ruleset.max_initial
    {
        return Err("invalidRefinementRange");
    }
    let purchase = ruleset.purchase;
    let start = Node {
        phase: if purchase == initial {
            Refinement
        } else {
            Acquisition
        },
        state: purchase,
    };
    let mut all = BTreeMap::new();
    for (phase, from, to) in [
        (Refinement, initial, goal),
        (Acquisition, purchase, initial),
    ] {
        if from == to {
            continue;
        }
        let local = phase_actions(catalog, request, &ruleset, phase, from, to, hammer)?;
        all.extend(
            local
                .into_iter()
                .map(|(state, a)| (Node { phase, state }, a)),
        );
    }
    // A lock can only remove alternatives from a viable action set. Every
    // retained action still has positive progress and all its successors
    // remain viable. Recompute reachability because e.g. a voucher can now
    // skip states that were reachable before the lock.
    let mut locked = BTreeSet::new();
    for choice in overrides {
        let node = Node {
            phase: choice.phase,
            state: choice.from,
        };
        if !locked.insert(node) {
            return Err("duplicateOptimizationOverride");
        }
        let choices = all.get_mut(&node).ok_or("invalidOptimizationOverride")?;
        choices.retain(|a| a.step.method == choice.method && a.item_id() == Some(choice.item_id));
        if choices.len() != 1 {
            return Err("invalidOptimizationOverride");
        }
    }
    let mut queue = VecDeque::from([start]);
    let mut reachable = BTreeSet::new();
    let terminal = Node {
        phase: Refinement,
        state: goal,
    };
    while let Some(node) = queue.pop_front() {
        if node == terminal || !reachable.insert(node) {
            continue;
        }
        for action in all.get(&node).ok_or("unreachableGoal")? {
            queue.extend(
                action
                    .step
                    .outcomes
                    .iter()
                    .map(|o| destination(start, initial, node.phase, o)),
            );
        }
    }
    if !locked.is_subset(&reachable) {
        return Err("unreachableOptimizationOverride");
    }
    all.retain(|node, _| reachable.contains(node));
    Ok(CandidateGraph {
        start,
        initial,
        goal,
        rules: ruleset,
        all,
    })
}

// Viability can be checked separately: the only exit of acquisition
// reaches the checkpoint. Both phases have to admit a complete policy.
// Policy evaluation and improvement below operate on their union.
fn phase_actions(
    catalog: &RefinementCatalog,
    request: &RefineRequest,
    ruleset: &MinimumRules,
    phase: RefinementPhase,
    initial: EnhancementState,
    goal: EnhancementState,
    hammer: Option<&hammer::HammerPlan>,
) -> Result<BTreeMap<EnhancementState, Vec<Candidate>>, &'static str> {
    let equipment_id = candidates::equipment_id(request)?;
    let box_only = ruleset.box_only;
    let profile = catalog
        .profiles
        .iter()
        .find(|p| p.id == request.profile_id)
        .ok_or("unknownProfile")?;
    let waiver = phase == Refinement && ruleset.forbid_break_waived;
    let forbid = ruleset.forbid_break;
    let excluded = request.optimization.as_ref().map(|o| &o.excluded_items);
    // Protect the entire graph, including recovery stages. An upper-segment
    // waiver cannot authorize destruction below its configured base.
    let allowed = |from: EnhancementState, step: &Step| {
        let waived = waiver
            && profile
                .minimum_high
                .is_some_and(|h| from.refine >= h.base_refine);
        let unsafe_outcome = step.outcomes.iter().any(|o| {
            o.weight > 0
                && ((o.destroyed && !waived)
                    || ruleset.protection_floor.is_some_and(|floor| {
                        !o.success
                            && !o.destroyed
                            && from.refine >= floor
                            && o.next.grade == from.grade
                            && o.next.refine < floor
                    }))
        });
        (!forbid || !unsafe_outcome)
            && !step.materials.iter().any(|(id, qty)| {
                *qty > 0 && id.is_some_and(|id| excluded.is_some_and(|ids| ids.contains(&id)))
            })
    };
    let no_path = if phase == Acquisition {
        "baseAcquisitionNoPath"
    } else if forbid && !waiver {
        "noBreakPath"
    } else if excluded.is_none_or(BTreeSet::is_empty) {
        "unreachableGoal"
    } else {
        "excludedMaterialsNoPath"
    };
    let make = |rule, step| Candidate {
        rule,
        step,
        material_cost: Amount::zero(),
    };
    let mut all = BTreeMap::<EnhancementState, Vec<Candidate>>::new();
    for grade in initial.grade..=goal.grade {
        let terminal = if grade == goal.grade {
            goal.refine
        } else {
            catalog
                .grade_steps
                .iter()
                .filter(|s| s.grade == grade && s.refine <= profile.max_refine)
                .map(|s| s.refine)
                .max()
                .ok_or("invalidGradeThreshold")?
        };
        for refine in 0..=terminal {
            let state = EnhancementState { grade, refine };
            if state == goal {
                continue;
            }
            if let Some(h) = hammer.filter(|h| grade == 0 && refine < h.threshold) {
                let step = hammer_step(h, goal);
                if allowed(state, &step) {
                    all.insert(state, vec![make(None, step)]);
                }
                continue;
            }
            let mut rules = Vec::new();
            if refine < terminal {
                // A special recipe may allow a lower start. Only that recipe
                // grants entry there, even if recovery ores exist at this level.
                let special_entry = phase == Refinement
                    && state == initial
                    && hammer.is_none()
                    && refine < profile.min_initial;
                if !box_only && !special_entry {
                    if let Some(stage) = profile.all_stages().find(|s| s.from == refine) {
                        for ore in stage.ores() {
                            for blessing in [false, true] {
                                if stage.permits(blessing) {
                                    rules.push(catalog.ordinary_rule(grade, stage, ore, blessing)?);
                                }
                            }
                        }
                    }
                }
                for special in &catalog.special_rules {
                    if !special.applies(&profile.id, equipment_id, box_only) {
                        continue;
                    }
                    if let Some(next) = special.outcome(refine).filter(|&n| n <= terminal) {
                        rules.push(RefinementCatalog::special_rule(
                            grade, refine, special, next,
                        ));
                    }
                }
            }
            if grade < goal.grade {
                if let Some(step) = catalog
                    .grade_steps
                    .iter()
                    .find(|s| s.grade == grade && s.refine == refine)
                {
                    rules.push(RefinementCatalog::grade_rule(step));
                }
            }
            let mut candidates = rules
                .into_iter()
                .map(|rule| {
                    let step = rule_step(&rule, initial, true, &|code| {
                        code.strip_prefix("npc-id:")?.parse().ok()
                    })?;
                    Ok(make(Some(rule), step))
                })
                .collect::<Result<Vec<_>, &str>>()?;
            candidates.retain(|candidate| allowed(state, &candidate.step));
            if !candidates.is_empty() {
                all.insert(state, candidates);
            }
        }
    }
    // Keep only policies whose *every* possible outcome can continue. All
    // surviving actions have a positive probability of progressing in grade
    // or refine, so on the finite graph every policy is absorbing.
    loop {
        let viable: BTreeSet<_> = all.keys().copied().chain(std::iter::once(goal)).collect();
        let before = all.len();
        for candidates in all.values_mut() {
            candidates.retain(|a| a.step.outcomes.iter().all(|o| viable.contains(&o.next)));
        }
        all.retain(|_, actions| !actions.is_empty());
        if all.len() == before {
            break;
        }
    }
    if initial != goal && !all.contains_key(&initial) {
        return Err(no_path);
    }
    Ok(all)
}

pub(super) fn candidates(
    catalog: &RefinementCatalog,
    request: &RefineRequest,
    hammer: Option<&hammer::HammerPlan>,
) -> Result<RefinementCandidates, &'static str> {
    let graph = build_graph(catalog, request, hammer, &[])?;
    let mut actions = Vec::new();
    let mut material_ids = BTreeSet::new();
    let mut acquisition_material_ids = BTreeSet::new();
    let mut refinement_material_ids = BTreeSet::new();
    for (node, choices) in graph.all {
        let Node { phase, state: from } = node;
        for a in choices {
            let item_id = a.item_id().ok_or("unknownMaterial")?;
            let step = a.step;
            let ids = if phase == Acquisition {
                &mut acquisition_material_ids
            } else {
                &mut refinement_material_ids
            };
            ids.extend(step.materials.iter().filter_map(|&(id, _)| id));
            actions.push(RefinementAction {
                phase,
                from,
                method: step.method,
                item_id,
                range: step.range,
                materials: step
                    .materials
                    .into_iter()
                    .map(|(item_id, quantity)| RefinementMaterial { item_id, quantity })
                    .collect(),
                outcomes: step
                    .outcomes
                    .into_iter()
                    .map(|o| {
                        let next = destination(graph.start, graph.initial, phase, &o);
                        RefinementOutcome {
                            next_phase: next.phase,
                            next: next.state,
                            weight: o.weight,
                            success: o.success,
                            destroyed: o.destroyed,
                            hammer_refine: o.hammer_refine,
                        }
                    })
                    .collect(),
            });
        }
    }
    material_ids.extend(&acquisition_material_ids);
    material_ids.extend(&refinement_material_ids);
    Ok(RefinementCandidates {
        rules: graph.rules,
        base: Some(graph.initial),
        acquisition_material_ids,
        refinement_material_ids,
        material_ids,
        actions,
    })
}

pub(super) struct Solution {
    pub acquisition: Plan,
    pub refinement: RefinementPolicy,
    pub summary: OptimizationSummary,
    pub unit_prices: BTreeMap<u64, Amount>,
    pub purchase_price: Amount,
}

pub(super) fn optimize(
    catalog: &RefinementCatalog,
    request: &RefineRequest,
    prices: &OptimizationPrices,
    resolve: &impl Fn(&str) -> Option<u64>,
    hammer: Option<&hammer::HammerPlan>,
) -> Result<Solution, &'static str> {
    let CandidateGraph {
        initial,
        goal,
        rules,
        start,
        mut all,
    } = build_graph(catalog, request, hammer, &prices.overrides)?;
    let forbid_break_waived = rules.forbid_break_waived;
    let unit_prices = prices
        .unit_prices
        .iter()
        .map(|(&id, v)| Ok((id, parse_price(v)?)))
        .collect::<Result<BTreeMap<_, _>, &str>>()?;
    let base_price = prices
        .base_price
        .as_deref()
        .map(parse_price)
        .transpose()?
        .unwrap_or_default();
    // Resolve only materials still reachable after constraints. Never allow
    // a host lookup to substitute an ID used for exclusion or pricing.
    let material_ids: BTreeSet<_> = all
        .values()
        .flatten()
        .flat_map(|a| a.step.materials.iter().filter_map(|&(id, _)| id))
        .collect();
    for &id in &material_ids {
        if resolve(&format!("npc-id:{id}")) != Some(id) {
            return Err("unknownMaterial");
        }
    }
    for candidate in all.values_mut().flatten() {
        candidate.material_cost = candidate
            .step
            .materials
            .iter()
            .map(|&(id, qty)| match id {
                None => integer(qty),
                Some(id) => unit_prices
                    .get(&id)
                    .map_or_else(Amount::zero, |price| price * integer(qty)),
            })
            .sum();
    }
    let missing: BTreeSet<_> = material_ids
        .iter()
        .copied()
        .filter(|id| !unit_prices.contains_key(id) || prices.incomplete_items.contains(id))
        .collect();

    let states: Vec<_> = all.keys().copied().collect();
    let actions: Vec<_> = states.iter().map(|s| all[s].as_slice()).collect();
    let (policy, strategy, totals) = match (request.method, &prices.strategy) {
        (RefineMethod::Simulation, None) => return Err("optimizationRequiresMath"),
        (RefineMethod::Mathematical, Some(_)) => return Err("invalidOptimizationStrategy"),
        (RefineMethod::Simulation, Some(provided)) => {
            if provided.len() != states.len().max(1) {
                return Err("invalidOptimizationStrategy");
            }
            let mut strategy = provided.clone();
            catalog
                .receipts
                .authenticate(request, prices, &mut strategy, true)?;
            let policy = strategy
                .iter()
                .take(states.len())
                .enumerate()
                .map(|(i, c)| {
                    actions[i]
                        .iter()
                        .position(|a| {
                            c.phase == states[i].phase
                                && c.from == states[i].state
                                && c.method == a.step.method
                                && c.item_id == a.item_id()
                        })
                        .ok_or("invalidOptimizationStrategy")
                })
                .collect::<Result<Vec<_>, _>>()?;
            (policy, strategy, None)
        }
        (RefineMethod::Mathematical, None) => {
            let (policy, total) = if states.is_empty() {
                (vec![], [base_price.clone(), Amount::zero()])
            } else if start.phase == Refinement
                && hammer.is_none()
                && replacement_chain(&states, &actions, initial, goal)
            {
                optimize_replacements(&actions, base_price.clone(), prices.objective)
            } else {
                optimize_graph(
                    &states,
                    &actions,
                    start,
                    initial,
                    base_price.clone(),
                    prices.objective,
                )?
            };
            let mut strategy = states
                .iter()
                .enumerate()
                .map(|(i, &from)| {
                    let a = &actions[i][policy[i]];
                    OptimizationChoice {
                        phase: from.phase,
                        from: from.state,
                        method: a.step.method.clone(),
                        item_id: a.item_id(),
                        receipt: None,
                    }
                })
                .collect::<Vec<_>>();
            // A direct purchase at the goal still needs a signed price.
            // It has no stochastic action or simulated RNG draw.
            if strategy.is_empty() {
                strategy.push(OptimizationChoice {
                    phase: Acquisition,
                    from: initial,
                    method: "purchase".into(),
                    item_id: candidates::equipment_id(request)?,
                    receipt: None,
                });
            }
            catalog
                .receipts
                .authenticate(request, prices, &mut strategy, false)?;
            (policy, strategy, Some(total))
        }
    };
    let summary = OptimizationSummary {
        objective: prices.objective,
        constrained: !prices.overrides.is_empty(),
        unpriced_candidates: missing.len(),
        unpriced_base: prices.base_price.is_none(),
        base_mode: prices.base_mode,
        material_ids,
        unpriced_material_ids: missing,
        forbid_break_waived,
        strategy,
        expected_cost: totals.as_ref().map(|[cost, _]| cost.into()),
        expected_attempts: totals.as_ref().map(|[_, attempts]| attempts.into()),
    };
    let select = |phase, initial, goal| RefinementPolicy {
        initial,
        goal,
        priced_base: true,
        rules: actions
            .iter()
            .enumerate()
            .filter(|(i, _)| states[*i].phase == phase)
            .filter_map(|(i, choices)| choices[policy[i]].rule.clone())
            .collect(),
    };
    Ok(Solution {
        acquisition: prepare(&select(Acquisition, start.state, initial), resolve, None)?,
        refinement: select(Refinement, initial, goal),
        summary,
        unit_prices,
        purchase_price: base_price,
    })
}

// Only use the linear recurrence when every failure buys the same base
// and every success advances exactly one level. A voucher or a drop must
// keep its own transition, even above a profile's replacement threshold.
fn replacement_chain(
    states: &[Node],
    actions: &[&[Candidate]],
    initial: EnhancementState,
    goal: EnhancementState,
) -> bool {
    initial.grade == goal.grade
        && states.len() == usize::from(goal.refine - initial.refine)
        && states.iter().zip(actions).all(|(state, choices)| {
            choices
                .iter()
                .all(|a| a.step.advances_or_replaces(state.state, initial))
        })
}

/// C[r] includes the initial base. Each attempt at r consumes an item at
/// r and an ore. A failure starts the whole prefix over, so divide their
/// combined cost (and, independently, attempt count) by the success rate.
/// For each fixed action this update preserves either lexicographic
/// ordering (add a constant pair, then scale both by the same positive 1/p).
fn optimize_replacements(
    actions: &[&[Candidate]],
    base: Amount,
    objective: OptimizationObjective,
) -> (Vec<usize>, [Amount; 2]) {
    let mut prefix = [base, Amount::zero()];
    let mut policy = Vec::with_capacity(actions.len());
    for choices in actions {
        let (best, next) = choices
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let p = probability(a.step.weight, a.step.range);
                let cost = (&prefix[0] + &a.material_cost) / &p;
                let attempts = (&prefix[1] + Amount::one()) / p;
                (i, [cost, attempts])
            })
            .min_by(|a, b| objective.compare(&a.1, &b.1))
            .expect("viability pruning leaves nonempty action sets");
        policy.push(best);
        prefix = next;
    }
    (policy, prefix)
}

struct Action {
    immediate: Amount,
    transitions: Vec<(usize, Amount)>,
}

impl Action {
    fn score(&self, values: &[[Amount; 2]]) -> [Amount; 2] {
        let mut score = [self.immediate.clone(), Amount::one()];
        for &(j, ref p) in &self.transitions {
            for (x, future) in score.iter_mut().zip(&values[j]) {
                *x += p * future;
            }
        }
        score
    }
}

/// Exact lexicographic policy iteration. Every surviving action has a
/// positive chance of forward progress on the finite graph. Strictly
/// improving the ordered pair cannot revisit a policy.
fn optimize_graph(
    states: &[Node],
    actions: &[&[Candidate]],
    start: Node,
    initial: EnhancementState,
    base: Amount,
    objective: OptimizationObjective,
) -> Result<(Vec<usize>, [Amount; 2]), &'static str> {
    let n = states.len();
    let positions: BTreeMap<_, _> = states.iter().enumerate().map(|(i, &s)| (s, i)).collect();
    let graph: Vec<Vec<Action>> = actions
        .iter()
        .enumerate()
        .map(|(i, choices)| {
            choices
                .iter()
                .map(|a| {
                    let mut immediate = a.material_cost.clone();
                    let mut transitions = Vec::new();
                    for outcome in &a.step.outcomes {
                        let p = probability(outcome.weight, a.step.range);
                        if outcome.destroyed {
                            immediate += &p * &base;
                        }
                        if let Some(&j) =
                            positions.get(&destination(start, initial, states[i].phase, outcome))
                        {
                            transitions.push((j, p));
                        }
                    }
                    Action {
                        immediate,
                        transitions,
                    }
                })
                .collect()
        })
        .collect();
    let mut policy = vec![0usize; n];
    for _ in 0..256 {
        let mut matrix = vec![vec![Amount::zero(); n]; n];
        let mut rhs = Vec::with_capacity(n);
        for (i, choices) in graph.iter().enumerate() {
            let a = &choices[policy[i]];
            matrix[i][i] = Amount::one();
            for &(j, ref p) in &a.transitions {
                matrix[i][j] -= p;
            }
            rhs.push([a.immediate.clone(), Amount::one()]);
        }
        let values = solve(matrix, rhs)?;
        let mut changed = false;
        for (i, choices) in graph.iter().enumerate() {
            let current = policy[i];
            let mut best = values[i].clone();
            for (j, action) in choices.iter().enumerate() {
                if j == current {
                    continue;
                }
                let score = action.score(&values);
                if objective.compare(&score, &best).is_lt() {
                    best = score;
                    policy[i] = j;
                    changed = true;
                }
            }
        }
        if !changed {
            let mut total = values[positions[&start]].clone();
            total[0] += base;
            return Ok((policy, total));
        }
    }
    Err("optimizationDidNotConverge")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(profile: &str, initial: u8, target: u8) -> RefineRequest {
        RefineRequest {
            profile_id: profile.into(),
            equipment_id: None,
            initial_refine: initial,
            initial_grade: 0,
            goal_refine: target,
            goal_grade: 0,
            blessing_from: 10,
            selections: BTreeMap::new(),
            grade_at: [9, 10, 11, 11],
            method: RefineMethod::Mathematical,
            hammer: None,
            optimization: None,
        }
    }
    fn prices(entries: &[(u64, u64)]) -> OptimizationPrices {
        OptimizationPrices {
            objective: OptimizationObjective::Cost,
            overrides: vec![],
            base_mode: BaseMode::Manual,
            unit_prices: entries.iter().map(|&(id, p)| (id, p.to_string())).collect(),
            incomplete_items: BTreeSet::new(),
            excluded_items: BTreeSet::new(),
            forbid_break: false,
            base_price: None,
            strategy: None,
        }
    }
    fn resolve(code: &str) -> Option<u64> {
        code.strip_prefix("npc-id:")?.parse().ok()
    }
    fn test_catalog() -> RefinementCatalog {
        RefinementCatalog::read(include_bytes!(
            "../../../../data/json/refinement_budget.json"
        ))
        .unwrap()
    }

    #[test]
    fn legacy_protection_exclusion_and_selected_base_use_real_failure_transitions() {
        let mut c = test_catalog();
        c.profiles.push(RefineProfile {
            id: "legacySynthetic".into(),
            min_initial: 0,
            max_refine: 9,
            grade: false,
            replacement_from: None,
            legacy_protection_floor: Some(7),
            minimum_high: None,
            early_stages: vec![],
            stages: (0..9)
                .map(|from| RefineStage {
                    from,
                    rate: if from < 6 { 100 } else { 50 },
                    item_id: 101,
                    drop: if from < 6 { Some(0) } else { None },
                    failure_split: None,
                    blessing: if from == 7 {
                        1
                    } else if from == 8 {
                        10
                    } else {
                        0
                    },
                    require_blessing: false,
                    alternatives: if from >= 7 {
                        vec![RefineOre {
                            item_id: 102,
                            rate: 50,
                            drop: Some(1),
                            failure_split: None,
                        }]
                    } else {
                        vec![]
                    },
                })
                .collect(),
        });
        let entries = [(101, 1), (102, 1), (c.blessing_item_id, 100)];
        let mut r = request("legacySynthetic", 6, 7);
        let mut p = prices(&entries);
        p.base_price = Some("100".into());
        r.optimization = Some(p);
        let result = math(&c, &r);
        assert_eq!(result.base_equipment_count, "2.00");
        assert_eq!(
            result
                .optimization
                .unwrap()
                .expected_cost
                .unwrap()
                .rounded_zeny,
            "202"
        );

        // A +8 start may legitimately downgrade to +7. The protected graph
        // chooses blessing at +7 but the lower-cost downgrade at +8.
        r.initial_refine = 8;
        r.goal_refine = 9;
        r.optimization.as_mut().unwrap().forbid_break = true;
        let result = math(&c, &r);
        assert_eq!(result.base_equipment_count, "1.00");
        let accounting = result.acquisition.as_ref().unwrap();
        assert_eq!(accounting.rebuilds.numerator, "0");
        assert_eq!(
            result
                .actions
                .iter()
                .find(|a| a.from.refine == 7)
                .unwrap()
                .method,
            "refineBlessed"
        );
        assert_eq!(
            accounting.refinement.cost,
            ExactQuantity::from(&integer(204))
        );
        let action = result.actions.iter().find(|a| a.from.refine == 8).unwrap();
        assert_eq!(action.failure, Failure::Drop { refine: 7 });
        assert_eq!(action.selected_item_id.as_deref(), Some("102"));
        assert_eq!(
            result
                .optimization
                .as_ref()
                .unwrap()
                .expected_cost
                .as_ref()
                .unwrap()
                .rounded_zeny,
            "304"
        );

        // With protection off a raw destruction can win even with blessing available.
        r.optimization.as_mut().unwrap().forbid_break = false;
        r.initial_refine = 7;
        r.goal_refine = 8;
        r.optimization
            .as_mut()
            .unwrap()
            .unit_prices
            .insert(102, "10000".into());
        let result = math(&c, &r);
        assert_eq!(result.actions[0].failure, Failure::Replace);
        assert_eq!(result.base_equipment_count, "2.00");
        let summary = result.optimization.unwrap();
        assert_eq!(summary.expected_cost.unwrap().rounded_zeny, "202");
        r.method = RefineMethod::Simulation;
        r.optimization.as_mut().unwrap().strategy = Some(summary.strategy);
        let mut rolls = [99, 0].into_iter();
        let result = c
            .calculate(
                &r,
                resolve,
                |id| id.to_string(),
                |_| Ok(rolls.next().unwrap()),
                || false,
            )
            .unwrap();
        assert_eq!(result.base_equipment_count, "2");
        assert_eq!(result.actions[0].attempts, "2");
        assert_eq!(result.actions[0].from.refine, 7);
        assert_eq!(result.actions[0].failure, Failure::Replace);

        // Custom explicit no-blessing permits the same real transition.
        r.blessing_from = 7;
        r.method = RefineMethod::Mathematical;
        r.optimization = None;
        r.selections.insert(
            7,
            RefineSelection {
                item_id: 101,
                blessing: false,
            },
        );
        let result = math(&c, &r);
        assert_eq!(result.actions[0].failure, Failure::Replace);
        assert_eq!(result.base_equipment_count, "2.00");
        // Manual blessing is local to its stage.
        r.goal_refine = 9;
        r.selections.insert(
            7,
            RefineSelection {
                item_id: 101,
                blessing: true,
            },
        );
        r.selections.insert(
            8,
            RefineSelection {
                item_id: 101,
                blessing: false,
            },
        );
        let manual = c.policy(&r).unwrap();
        assert_eq!(
            manual
                .rules
                .iter()
                .find(|rule| rule.from.refine == 8)
                .unwrap()
                .failure,
            Failure::Replace
        );
        r.selections.insert(
            8,
            RefineSelection {
                item_id: 102,
                blessing: false,
            },
        );
        assert!(c.policy(&r).is_ok());
    }

    #[test]
    fn no_break_is_hard_constraint_even_when_replacement_price_is_missing() {
        let c = test_catalog();
        let mut r = request("weapon4", 4, 5);
        let entries: Vec<_> = c
            .material_ids()
            .into_iter()
            .map(|id| (id, if id == 7620 { 1 } else { 10_000 }))
            .collect();
        r.optimization = Some(prices(&entries));
        let raw = math(&c, &r);
        assert_eq!(raw.actions[0].failure, Failure::Replace);
        assert!(raw.optimization.as_ref().unwrap().unpriced_base);

        r.optimization.as_mut().unwrap().forbid_break = true;
        let protected = math(&c, &r);
        assert_eq!(protected.actions.len(), 1);
        assert_eq!(protected.actions[0].method, "specialRefine");
        assert_eq!(
            protected.actions[0].selected_item_id.as_deref(),
            Some("6456")
        );
        assert_eq!(protected.actions[0].failure, Failure::Stay);
        assert_eq!(protected.base_equipment_count, "1.00");
        assert_eq!(
            protected.acquisition.as_ref().unwrap().rebuilds.numerator,
            "0"
        );
        let receipt = protected.optimization.unwrap().strategy;

        // Even changing only the checkbox must invalidate a signed receipt.
        r.method = RefineMethod::Simulation;
        let inputs = r.optimization.as_mut().unwrap();
        inputs.strategy = Some(receipt);
        inputs.forbid_break = false;
        assert!(matches!(
            c.calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false),
            Err("invalidOptimizationStrategy")
        ));
        r.optimization.as_mut().unwrap().forbid_break = true;
        let trial = c
            .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
            .unwrap();
        assert_eq!(trial.actions[0].break_failures, "0");

        r.method = RefineMethod::Mathematical;
        let inputs = r.optimization.as_mut().unwrap();
        inputs.strategy = None;
        inputs.excluded_items.insert(6456);
        // Both ordinary ores may destroy the equipment, so excluding the
        // only +5 voucher makes the hard constraint infeasible.
        assert!(matches!(
            c.calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false),
            Err("noBreakPath")
        ));
    }

    #[test]
    fn no_break_filters_mixed_failures_and_advanced_destructive_routes() {
        let c = test_catalog();
        for (profile_id, normal_ore, safe_ore) in [
            ("weapon1", 6224, "6226"),
            ("weapon2", 6224, "6226"),
            ("weapon3", 6224, "6226"),
            ("weapon4", 6224, "6226"),
            ("armor1", 6223, "6225"),
        ] {
            let mut r = request(profile_id, 14, 15);
            let entries: Vec<_> = c
                .material_ids()
                .into_iter()
                .map(|id| (id, if id == normal_ore { 1 } else { 100 }))
                .collect();
            let mut p = prices(&entries);
            p.forbid_break = true;
            p.excluded_items.extend([6872, 6878]);
            r.optimization = Some(p);
            let protected = math(&c, &r);
            let from14 = protected
                .actions
                .iter()
                .find(|action| action.from.refine == 14)
                .unwrap();
            assert_eq!(
                from14.selected_item_id.as_deref(),
                Some(safe_ore),
                "{profile_id}"
            );
            assert_eq!(from14.failure, Failure::Drop { refine: 13 });
            assert!(!protected.optimization.as_ref().unwrap().forbid_break_waived);
            assert!(protected
                .actions
                .iter()
                .all(|action| !matches!(action.failure, Failure::Replace | Failure::Mixed { .. })));
        }

        for profile_id in ["weapon5", "armor2"] {
            let mut advanced = request(profile_id, 14, 15);
            advanced.initial_grade = 4;
            advanced.goal_grade = 4;
            let mut p = prices(&[]);
            p.forbid_break = true;
            advanced.optimization = Some(p);
            // This configured upper segment cannot protect ordinary attempts.
            let result = math(&c, &advanced);
            assert!(
                result.optimization.as_ref().unwrap().forbid_break_waived,
                "{profile_id}"
            );
            assert!(result.optimization.as_ref().unwrap().unpriced_base);
            assert_eq!(result.actions[0].from.refine, 14);
            assert_eq!(result.actions[0].failure, Failure::Replace);
        }
        for profile_id in ["shadowArmor", "shadowWeapon"] {
            let mut shadow = request(profile_id, 4, 7);
            let mut p = prices(&[]);
            p.forbid_break = true;
            shadow.optimization = Some(p);
            assert!(
                matches!(
                    c.calculate(&shadow, resolve, |id| id.to_string(), |_| Ok(0), || false),
                    Err("noBreakPath")
                ),
                "{profile_id} cannot safely refine from +4 without a hammer"
            );
            shadow.initial_refine = 0;
            shadow.hammer = Some(HammerRequest {
                item_id: 23436,
                target_refine: 7,
            });
            let protected = math(&c, &shadow);
            assert!(!protected.optimization.as_ref().unwrap().forbid_break_waived);
            assert!(protected
                .actions
                .iter()
                .all(|action| !matches!(action.failure, Failure::Replace | Failure::Mixed { .. })));
        }

        // Below the boundary, selecting the same checkbox never waives it.
        let mut lower = request("weapon5", 0, 14);
        let mut p = prices(&[]);
        p.forbid_break = true;
        lower.optimization = Some(p);
        let result = math(&c, &lower);
        assert!(!result.optimization.as_ref().unwrap().forbid_break_waived);
        assert!(result
            .actions
            .iter()
            .all(|a| { !matches!(a.failure, Failure::Replace | Failure::Mixed { .. }) }));
    }

    #[test]
    fn shadow_hammer_no_break_protects_the_base_even_when_replacement_is_cheap() {
        let c = test_catalog();
        for (profile_id, normal_ore, safe_ore) in
            [("shadowArmor", 985, 6241), ("shadowWeapon", 984, 6240)]
        {
            let mut r = request(profile_id, 0, 10);
            r.hammer = Some(HammerRequest {
                item_id: 23436,
                target_refine: 7,
            });
            let entries: Vec<_> = c
                .material_ids()
                .into_iter()
                .map(|id| {
                    (
                        id,
                        if id == normal_ore || id == 23436 {
                            1
                        } else {
                            100_000
                        },
                    )
                })
                .collect();
            let mut p = prices(&entries);
            p.base_price = Some("1".into());
            r.optimization = Some(p);
            let cheap = math(&c, &r);
            let normal_id = normal_ore.to_string();
            assert!(
                cheap.actions.iter().any(|action| {
                    action.selected_item_id.as_deref() == Some(normal_id.as_str())
                        && action.failure == Failure::Replace
                }),
                "{profile_id}"
            );

            let p = r.optimization.as_mut().unwrap();
            p.forbid_break = true;
            let protected = math(&c, &r);
            assert!(!protected.optimization.as_ref().unwrap().forbid_break_waived);
            assert!(protected.actions.iter().all(|action| {
                !matches!(action.failure, Failure::Replace | Failure::Mixed { .. })
            }));
            let safe_id = safe_ore.to_string();
            assert!(protected.actions.iter().any(|action| {
                action.selected_item_id.as_deref() == Some(safe_id.as_str())
                    && matches!(action.failure, Failure::Drop { refine: 6 })
            }));
            r.optimization
                .as_mut()
                .unwrap()
                .excluded_items
                .insert(safe_ore);
            assert!(matches!(
                c.calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false),
                Err("noBreakPath")
            ));
        }
    }

    #[test]
    fn legacy_no_break_requires_voucher_to_cross_unsafe_low_refine() {
        let c = test_catalog();
        for (profile_id, safe_start, voucher) in [
            ("weapon2", 6, 6230),
            ("weapon3", 5, 6230),
            ("weapon4", 4, 6230),
            ("armor1", 4, 6234),
        ] {
            for start in [0, safe_start, 6] {
                let mut request = request(profile_id, start, 7);
                let entries: Vec<_> = c
                    .material_ids()
                    .into_iter()
                    .map(|id| (id, if id == voucher { 1 } else { 100 }))
                    .collect();
                let mut p = prices(&entries);
                p.forbid_break = true;
                request.optimization = Some(p);
                let result = math(&c, &request);
                assert!(result
                    .actions
                    .iter()
                    .any(|a| a.selected_item_id.as_deref() == Some(voucher.to_string().as_str())));
                assert!(result
                    .actions
                    .iter()
                    .all(|a| !matches!(a.failure, Failure::Replace | Failure::Mixed { .. })));
                // The cheaper +5/+6 vouchers can never bridge the final
                // destructive +6 -> +7 stage; forbidding +7 must fail closed.
                request
                    .optimization
                    .as_mut()
                    .unwrap()
                    .excluded_items
                    .insert(voucher);
                assert!(
                    matches!(
                        c.calculate(&request, resolve, |id| id.to_string(), |_| Ok(0), || false),
                        Err("noBreakPath")
                    ),
                    "{profile_id} +{start}"
                );
                request.optimization.as_mut().unwrap().forbid_break = false;
                assert!(math(&c, &request)
                    .actions
                    .iter()
                    .any(|a| matches!(a.failure, Failure::Replace | Failure::Mixed { .. })));
            }
        }
    }

    #[test]
    fn official_legacy_normal_high_ore_uses_mixed_failure_and_blessing_overrides() {
        let c = test_catalog();
        for profile in ["weapon1", "weapon2", "weapon3", "weapon4", "armor1"] {
            let raw_ore = if profile == "armor1" { 6223 } else { 6224 };
            let mut r = request(profile, 14, 15);
            r.selections.insert(
                14,
                RefineSelection {
                    item_id: raw_ore,
                    blessing: false,
                },
            );
            let p = c.policy(&r).unwrap();
            assert_eq!(
                p.rules
                    .iter()
                    .find(|rule| rule.from.refine == 14)
                    .unwrap()
                    .failure,
                Failure::Mixed {
                    refine: 11,
                    break_weight: 1,
                    range: 2
                }
            );
            let mut r = request(profile, 10, 11);
            r.selections.insert(
                10,
                RefineSelection {
                    item_id: raw_ore,
                    blessing: true,
                },
            );
            let p = c.policy(&r).unwrap();
            assert_eq!(
                p.rules
                    .iter()
                    .find(|rule| rule.from.refine == 10)
                    .unwrap()
                    .failure,
                Failure::Stay
            );
        }
    }

    #[test]
    fn mixed_failure_uses_exact_conditional_weights_and_tracks_each_outcome() {
        let mut c = test_catalog();
        c.profiles.push(RefineProfile {
            id: "mixedLegacy".into(),
            min_initial: 0,
            max_refine: 11,
            grade: false,
            replacement_from: None,
            legacy_protection_floor: Some(7),
            minimum_high: None,
            early_stages: vec![],
            stages: (0..11)
                .map(|from| RefineStage {
                    from,
                    rate: if from == 10 { 50 } else { 100 },
                    item_id: 101,
                    drop: None,
                    failure_split: (from == 10).then_some(FailureSplit {
                        drop: 3,
                        break_weight: 1,
                        range: 2,
                    }),
                    blessing: if from == 10 { 1 } else { 0 },
                    require_blessing: false,
                    alternatives: vec![],
                })
                .collect(),
        });
        let mut r = request("mixedLegacy", 10, 11);
        let mut p = prices(&[(101, 10), (c.blessing_item_id, 100)]);
        p.base_price = Some("100".into());
        p.forbid_break = true;
        r.optimization = Some(p);
        let protected = math(&c, &r);
        assert_eq!(protected.actions[0].method, "refineBlessed");
        assert_eq!(protected.actions[0].failure, Failure::Stay);
        r.optimization.as_mut().unwrap().forbid_break = false;
        let result = math(&c, &r);
        let a = result.actions.iter().find(|a| a.from.refine == 10).unwrap();
        assert_eq!((a.weight, a.range), (100, 200));
        assert_eq!(a.attempts, "2.00");
        assert_eq!(a.successes, "1.00");
        assert_eq!(a.failures, "1.00");
        assert_eq!(a.drop_failures, "0.50");
        assert_eq!(a.break_failures, "0.50");
        assert_eq!(a.stay_failures, "0.00");
        assert_eq!(result.base_equipment_count, "1.50");
        let summary = result.optimization.unwrap();
        // Base 1.5*100 + 2 attempts*10 + 0.5 downgrades*3 recovery steps*10.
        assert_eq!(summary.expected_cost.unwrap().rounded_zeny, "185");
        r.method = RefineMethod::Simulation;
        r.optimization.as_mut().unwrap().strategy = Some(summary.strategy);
        // At +10 rolls [100,149] destroy and [150,199] downgrade.
        let mut draws = [100, 150, 0, 0, 0, 0].into_iter();
        let result = c
            .calculate(
                &r,
                resolve,
                |id| id.to_string(),
                |_| Ok(draws.next().unwrap()),
                || false,
            )
            .unwrap();
        let a = result.actions.iter().find(|a| a.from.refine == 10).unwrap();
        assert_eq!(
            (
                a.attempts.as_str(),
                a.successes.as_str(),
                a.failures.as_str()
            ),
            ("3", "1", "2")
        );
        assert_eq!(
            (
                a.drop_failures.as_str(),
                a.break_failures.as_str(),
                a.stay_failures.as_str()
            ),
            ("1", "1", "0")
        );
        assert_eq!(result.attempts, "6");
        assert_eq!(result.base_equipment_count, "2");
    }

    #[test]
    fn minimum_cost_counts_downstream_downgrades_and_blessing() {
        let mut c = test_catalog();
        c.profiles.push(RefineProfile {
            id: "synthetic".into(),
            min_initial: 0,
            max_refine: 2,
            grade: true,
            replacement_from: None,
            legacy_protection_floor: None,
            minimum_high: None,
            early_stages: vec![],
            stages: vec![
                RefineStage {
                    from: 0,
                    rate: 100,
                    item_id: 101,
                    drop: None,
                    failure_split: None,
                    blessing: 0,
                    require_blessing: false,
                    alternatives: vec![],
                },
                RefineStage {
                    from: 1,
                    rate: 10,
                    item_id: 102,
                    drop: Some(1),
                    failure_split: None,
                    blessing: 1,
                    require_blessing: false,
                    alternatives: vec![RefineOre {
                        item_id: 103,
                        rate: 50,
                        drop: Some(1),
                        failure_split: None,
                    }],
                },
            ],
        });
        let mut r = request("synthetic", 0, 2);
        r.optimization = Some(prices(&[
            (101, 100),
            (102, 1),
            (103, 5),
            (c.blessing_item_id, 3),
        ]));
        let result = c
            .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
            .unwrap();
        let selected = result.actions.iter().find(|a| a.from.refine == 1).unwrap();
        assert_eq!(selected.method, "refineBlessed");
        assert_eq!(selected.selected_item_id.as_deref(), Some("103"));
        assert_eq!(selected.attempts, "2.00");
        let amount = |id: &str| {
            result
                .materials
                .iter()
                .find(|m| m.item_id.as_deref() == Some(id))
                .unwrap()
                .quantity
                .as_str()
        };
        assert_eq!(amount("101"), "1.00");
        assert_eq!(amount("103"), "2.00");
        assert_eq!(amount("6635"), "2.00");
        assert_eq!(result.optimization.as_ref().unwrap().unpriced_candidates, 0);
        let strategy = result.optimization.unwrap().strategy;
        r.method = RefineMethod::Simulation;
        assert!(matches!(
            c.calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false),
            Err("optimizationRequiresMath")
        ));
        r.optimization.as_mut().unwrap().strategy = Some(strategy.clone());
        let result = c
            .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
            .unwrap();
        assert_eq!(
            result
                .actions
                .iter()
                .find(|a| a.from.refine == 1)
                .unwrap()
                .selected_item_id
                .as_deref(),
            Some("103")
        );
        // A previously valid receipt must not replay an excluded material.
        r.optimization
            .as_mut()
            .unwrap()
            .excluded_items
            .insert(999_999);
        assert!(matches!(
            c.calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false),
            Err("invalidOptimizationStrategy")
        ));
        r.optimization.as_mut().unwrap().excluded_items.clear();
        r.optimization.as_mut().unwrap().excluded_items.insert(103);
        assert!(matches!(
            c.calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false),
            Err("invalidOptimizationStrategy")
        ));
        r.method = RefineMethod::Mathematical;
        r.optimization.as_mut().unwrap().strategy = None;
        let result = c
            .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
            .unwrap();
        assert_eq!(
            result
                .actions
                .iter()
                .find(|a| a.from.refine == 1)
                .unwrap()
                .selected_item_id
                .as_deref(),
            Some("102")
        );
        r.optimization
            .as_mut()
            .unwrap()
            .excluded_items
            .insert(c.blessing_item_id);
        let result = c
            .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
            .unwrap();
        assert_eq!(
            result
                .actions
                .iter()
                .find(|a| a.from.refine == 1)
                .unwrap()
                .method,
            "refine"
        );
        assert!(result
            .materials
            .iter()
            .all(|m| m.item_id.as_deref() != Some("6635")));
        r.optimization.as_mut().unwrap().excluded_items.insert(102);
        assert!(matches!(
            c.calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false),
            Err("excludedMaterialsNoPath")
        ));
        r.method = RefineMethod::Simulation;
        r.optimization.as_mut().unwrap().excluded_items.clear();
        r.optimization.as_mut().unwrap().strategy = Some(strategy.clone());
        // A caller cannot relabel a more expensive policy as the optimum.
        let choice = r
            .optimization
            .as_mut()
            .unwrap()
            .strategy
            .as_mut()
            .unwrap()
            .iter_mut()
            .find(|s| s.from.refine == 1)
            .unwrap();
        choice.item_id = Some(102);
        assert!(matches!(
            c.calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false),
            Err("invalidOptimizationStrategy")
        ));
    }
    #[test]
    fn optimum_can_choose_later_grade_threshold_and_unpriced_flags_are_explicit() {
        let mut c = test_catalog();
        c.profiles.push(RefineProfile {
            id: "syntheticGrade".into(),
            min_initial: 0,
            max_refine: 2,
            grade: true,
            replacement_from: None,
            legacy_protection_floor: None,
            minimum_high: None,
            early_stages: vec![],
            stages: (0..2)
                .map(|from| RefineStage {
                    from,
                    rate: 100,
                    item_id: 101,
                    drop: None,
                    failure_split: None,
                    blessing: 0,
                    require_blessing: false,
                    alternatives: vec![],
                })
                .collect(),
        });
        c.grade_steps = vec![
            GradeStep {
                grade: 0,
                refine: 1,
                rate: 10,
                item_id: 201,
                quantity: 1,
                zeny: 0,
            },
            GradeStep {
                grade: 0,
                refine: 2,
                rate: 100,
                item_id: 201,
                quantity: 1,
                zeny: 0,
            },
        ];
        let mut r = request("syntheticGrade", 0, 0);
        r.goal_grade = 1;
        r.optimization = Some(prices(&[(101, 2), (201, 10)]));
        let result = c
            .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
            .unwrap();
        assert_eq!(
            result
                .actions
                .iter()
                .find(|a| a.method == "grade")
                .unwrap()
                .from
                .refine,
            2
        );
        r.optimization = Some(prices(&[(101, 2)]));
        let result = c
            .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
            .unwrap();
        assert_eq!(result.optimization.unwrap().unpriced_candidates, 1);
        r.optimization.as_mut().unwrap().excluded_items.insert(201);
        assert!(matches!(
            c.calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false),
            Err("excludedMaterialsNoPath")
        ));
    }
    #[test]
    fn real_legacy_voucher_can_win_against_ordinary_paths_and_receipt_roundtrips() {
        let c = test_catalog();
        let mut r = request("weapon4", 7, 9);
        let entries: Vec<_> = c
            .material_ids()
            .into_iter()
            .map(|id| (id, if id == 6228 { 100 } else { 10000 }))
            .collect();
        r.optimization = Some(prices(&entries));
        let result = c
            .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
            .unwrap();
        assert_eq!(result.materials.len(), 1);
        assert_eq!(result.materials[0].item_id.as_deref(), Some("6228"));
        assert_eq!(result.materials[0].quantity, "1.00");
        r.method = RefineMethod::Simulation;
        r.optimization.as_mut().unwrap().strategy = Some(result.optimization.unwrap().strategy);
        let result = c
            .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
            .unwrap();
        assert_eq!(result.materials[0].quantity, "1");
        r.method = RefineMethod::Mathematical;
        r.optimization.as_mut().unwrap().strategy = None;
        r.optimization.as_mut().unwrap().excluded_items.insert(6228);
        let result = c
            .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
            .unwrap();
        assert!(result
            .materials
            .iter()
            .all(|m| m.item_id.as_deref() != Some("6228")));
    }
    #[test]
    fn excluded_required_hammer_has_no_route() {
        let c = test_catalog();
        let mut r = request("shadowArmor", 0, 10);
        r.hammer = Some(HammerRequest {
            item_id: 23436,
            target_refine: 7,
        });
        r.optimization = Some(prices(&[]));
        r.optimization
            .as_mut()
            .unwrap()
            .excluded_items
            .insert(23436);
        assert!(matches!(
            c.calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false),
            Err("excludedMaterialsNoPath")
        ));
    }
    #[test]
    fn advanced_real_catalog_global_route_beats_custom_and_can_be_replayed() {
        let c = test_catalog();
        let mut r = request("weapon5", 0, 14);
        r.goal_grade = 4;
        r.equipment_id = Some("550152".into());
        let mut entries: Vec<_> = c.material_ids().into_iter().map(|id| (id, 10000)).collect();
        for (id, price) in &mut entries {
            if *id == 103308 {
                *price = 20;
            } else if *id == 6635 {
                *price = 100;
            } else if *id == 1001556 {
                *price = 1000;
            }
        }
        let cost = |v: &RefinementResult| {
            v.materials
                .iter()
                .map(|m| {
                    let price = m.item_id.as_ref().map_or(1, |id| {
                        entries
                            .iter()
                            .find(|(k, _)| k.to_string() == *id)
                            .unwrap()
                            .1
                    });
                    m.quantity.parse::<f64>().unwrap() * price as f64
                })
                .sum::<f64>()
        };
        let manual = c
            .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
            .unwrap();
        r.optimization = Some(prices(&entries));
        let start = std::time::Instant::now();
        let optimal = c
            .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
            .unwrap();
        eprintln!(
            "real weapon5 N+0 → A+14: {:?}, expected material cost {:.0} versus custom {:.0}",
            start.elapsed(),
            cost(&optimal),
            cost(&manual)
        );
        assert!(cost(&optimal) <= cost(&manual) + 100.0);
        assert!(optimal
            .actions
            .iter()
            .any(|a| a.special_item_id.as_deref() == Some("103308")));
        assert_eq!(
            optimal
                .actions
                .iter()
                .filter(|a| a.method == "grade")
                .count(),
            4
        );
        let strategy = optimal.optimization.unwrap().strategy;
        r.method = RefineMethod::Simulation;
        r.optimization.as_mut().unwrap().strategy = Some(strategy.clone());
        let actual = c
            .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
            .unwrap();
        assert_eq!(
            actual
                .actions
                .iter()
                .filter(|a| a.method == "grade")
                .count(),
            4
        );
        for a in &actual.actions {
            assert!(strategy.iter().any(|s| s.from == a.from
                && s.method == a.method
                && s.item_id.map(|id| id.to_string()) == a.selected_item_id));
        }
    }
    #[test]
    fn dedicated_hammer_recipe_cannot_consume_excluded_secondary_material() {
        let c = test_catalog();
        let mut r = request("weapon5", 9, 10);
        r.equipment_id = Some("550152".into());
        let entries: Vec<_> = c
            .material_ids()
            .into_iter()
            .map(|id| {
                (
                    id,
                    if matches!(id, 103308 | 6635 | 1001556) {
                        1
                    } else {
                        10000
                    },
                )
            })
            .collect();
        r.optimization = Some(prices(&entries));
        let result = math(&c, &r);
        assert_eq!(
            result
                .optimization
                .unwrap()
                .strategy
                .iter()
                .find(|s| s.from.refine == 9)
                .unwrap()
                .item_id,
            Some(103308)
        );
        r.optimization
            .as_mut()
            .unwrap()
            .excluded_items
            .insert(1001556);
        let result = math(&c, &r);
        assert!(result
            .optimization
            .unwrap()
            .strategy
            .iter()
            .all(|s| s.item_id != Some(103308)));
        assert!(result
            .materials
            .iter()
            .all(|m| m.item_id.as_deref() != Some("1001556")));
    }
    #[test]
    fn real_level_five_weapon_uses_low_rate_ore_and_mixes_blessing_by_state() {
        let c = test_catalog();
        let mut r = request("weapon5", 0, 11);
        r.optimization = Some(prices(&[
            (1000332, 50),
            (1000334, 5000),
            (6635, 5000),
            (1000336, 500),
            (1000368, 40),
        ]));
        let result = c
            .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
            .unwrap();
        let action = |level| {
            result
                .actions
                .iter()
                .find(|a| a.from.refine == level)
                .unwrap()
        };
        assert_eq!(action(7).selected_item_id.as_deref(), Some("1000332"));
        assert_eq!(action(7).weight, 20);
        assert_eq!(action(7).method, "refine");
        assert_eq!(action(8).method, "refine");
        assert_eq!(action(9).method, "refineBlessed");
        assert_eq!(action(10).method, "refineBlessed");
        assert_eq!(result.optimization.unwrap().unpriced_candidates, 0);
    }
    fn math(c: &RefinementCatalog, r: &RefineRequest) -> RefinementResult {
        c.calculate(
            r,
            resolve,
            |id| id.to_string(),
            |_| panic!("unexpected random draw"),
            || false,
        )
        .unwrap()
    }

    #[test]
    fn exact_repurchase_chain_keeps_cheaper_first_ore_across_six_levels() {
        let c = test_catalog();
        for (profile, first, cheap, later) in [
            ("weapon5", 1000336, 1000368, 1000369),
            ("armor2", 1000335, 1000370, 1000371),
        ] {
            let mut r = request(profile, 14, 20);
            r.initial_grade = 4;
            r.goal_grade = 4;
            let mut p = prices(&[
                (first, 18_571_429),
                (cheap, 10_000_000),
                (later, 10_000_000),
            ]);
            p.base_price = Some("10000000".into());
            r.optimization = Some(p);
            let result = math(&c, &r);
            let summary = result.optimization.unwrap();
            // Independent exhaustive minimum over all 64 strategies. The
            // previously selected 10% ore costs another 300000000 / 343.
            assert_eq!(summary.strategy[0].item_id, Some(cheap));
            assert!(summary.strategy[1..]
                .iter()
                .all(|s| s.item_id == Some(later)));
            assert_eq!(
                summary.expected_cost.unwrap(),
                ExpectedCost {
                    numerator: "20777749000000000".into(),
                    denominator: "343".into(),
                    rounded_zeny: "60576527696793".into()
                }
            );
            assert_eq!(result.attempts, "3142200.87");
            // Increasing base price by one makes the two routes exactly
            // equal in cost. Only then should the faster method win.
            r.optimization.as_mut().unwrap().base_price = Some("10000001".into());
            assert_eq!(
                math(&c, &r).optimization.unwrap().strategy[0].item_id,
                Some(first)
            );
            r.method = RefineMethod::Simulation;
            r.optimization.as_mut().unwrap().strategy = Some(summary.strategy);
            assert!(matches!(
                c.calculate(&r, resolve, |id| id.to_string(), |_| panic!(), || false),
                Err("invalidOptimizationStrategy")
            ));
            r.optimization.as_mut().unwrap().base_price = Some("10000000".into());
            let mut draws = [0, 99].into_iter();
            let trial = c
                .calculate(
                    &r,
                    resolve,
                    |id| id.to_string(),
                    |_| Ok(draws.next().unwrap_or(0)),
                    || false,
                )
                .unwrap();
            assert_eq!(trial.base_equipment_count, "2");
            assert_eq!(trial.actions[0].attempts, "2");
            assert_eq!(trial.actions[0].from.grade, 4);
            assert_eq!(trial.actions[0].from.refine, 14);

            // Exclusions apply equally to the dedicated replacement recurrence.
            r.method = RefineMethod::Mathematical;
            let prices = r.optimization.as_mut().unwrap();
            prices.strategy = None;
            prices.excluded_items.insert(cheap);
            let constrained = math(&c, &r).optimization.unwrap();
            assert_eq!(constrained.strategy[0].item_id, Some(first));
            r.method = RefineMethod::Simulation;
            r.optimization.as_mut().unwrap().strategy = Some(constrained.strategy);
            let trial = c
                .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
                .unwrap();
            assert_eq!(trial.actions[0].selected_item_id, Some(first.to_string()));
            r.method = RefineMethod::Mathematical;
            let prices = r.optimization.as_mut().unwrap();
            prices.strategy = None;
            prices.excluded_items.insert(first);
            assert!(matches!(
                c.calculate(&r, resolve, |id| id.to_string(), |_| panic!(), || false),
                Err("excludedMaterialsNoPath")
            ));
        }
    }

    #[test]
    fn legacy_voucher_can_recover_a_downgrade_without_buying_a_new_base() {
        let c = test_catalog();
        for name in ["weapon1", "weapon2", "weapon3", "weapon4", "armor1"] {
            let armor = name == "armor1";
            let (ticket, ore) = if armor { (6877, 6225) } else { (6871, 6226) };
            let rate = if matches!(name, "weapon4" | "armor1") {
                7
            } else {
                17
            };
            let entries: Vec<_> = c
                .material_ids()
                .into_iter()
                .map(|i| {
                    (
                        i,
                        if i == ticket || i == ore {
                            10
                        } else {
                            1_000_000
                        },
                    )
                })
                .collect();
            let mut r = request(name, 14, 15);
            let mut p = prices(&entries);
            p.base_price = Some("123".into());
            r.optimization = Some(p);
            let result = math(&c, &r);
            // The initial selected base is priced, but the chosen route buys no replacement.
            assert_eq!(result.base_equipment_count, "1.00");
            let summary = result.optimization.unwrap();
            assert_eq!(
                summary.expected_cost.unwrap(),
                ExpectedCost::from(&(probability(2000, rate) + integer(113)))
            );
            r.method = RefineMethod::Simulation;
            r.optimization.as_mut().unwrap().strategy = Some(summary.strategy);
            let mut draws = [99, 0, 0].into_iter();
            let trial = c
                .calculate(
                    &r,
                    resolve,
                    |id| id.to_string(),
                    |_| Ok(draws.next().unwrap()),
                    || false,
                )
                .unwrap();
            assert_eq!(trial.base_equipment_count, "1");
            assert_eq!(trial.attempts, "3");
            assert_eq!(trial.actions[0].from.refine, 13);
            assert_eq!(trial.actions[0].special_item_id, Some(ticket.to_string()));
            assert_eq!(trial.actions[1].failure, Failure::Drop { refine: 13 });
        }
    }

    #[test]
    fn bind_receipt_to_snapshot_inputs_and_exact_strategy_before_drawing() {
        let c = test_catalog();
        let mut r = request("weapon4", 7, 8);
        let mut p = prices(
            &c.material_ids()
                .into_iter()
                .map(|id| (id, 50000))
                .collect::<Vec<_>>(),
        );
        for id in [7620, 6240, 6635] {
            p.unit_prices.insert(id, "10".into());
        }
        // Both tied, blessed recipes are legal at the signed state.
        p.forbid_break = true;
        r.optimization = Some(p);
        let issued = math(&c, &r).optimization.unwrap().strategy;
        assert_eq!(issued[0].from.refine, 7);
        assert_eq!(issued[0].item_id, Some(7620));
        r.method = RefineMethod::Simulation;
        let wire = serde_json::to_vec(&issued).unwrap();
        r.optimization.as_mut().unwrap().strategy = Some(serde_json::from_slice(&wire).unwrap());
        let reject = |cat: &RefinementCatalog, r: &RefineRequest| {
            assert!(matches!(
                cat.calculate(r, resolve, |id| id.to_string(), |_| panic!(), || false),
                Err("invalidOptimizationStrategy")
            ));
        };
        reject(&test_catalog(), &r);
        r.optimization
            .as_mut()
            .unwrap()
            .unit_prices
            .insert(6635, "90".into());
        reject(&c, &r);
        r.optimization
            .as_mut()
            .unwrap()
            .unit_prices
            .insert(6635, "10".into());
        r.optimization.as_mut().unwrap().strategy.as_mut().unwrap()[0].item_id = Some(6240);
        reject(&c, &r);
        r.optimization.as_mut().unwrap().strategy.as_mut().unwrap()[0].item_id = Some(7620);
        let ok = c
            .calculate(&r, resolve, |id| id.to_string(), |_| Ok(0), || false)
            .unwrap();
        assert_eq!(ok.attempts, "1");
        r.optimization.as_mut().unwrap().strategy.as_mut().unwrap()[0].receipt = None;
        reject(&c, &r);
    }

    #[test]
    fn grade_paths_choose_blessing_independently_and_charge_no_replacement_base() {
        let c = test_catalog();
        for (profile, basic, rich, high, low) in [
            ("weapon5", 1000332, 1000334, 1000336, 1000368),
            ("armor2", 1000331, 1000333, 1000335, 1000370),
        ] {
            let mut r = request(profile, 0, 14);
            r.goal_grade = 4;
            let mut p = prices(&[
                (basic, 200000),
                (rich, 1000),
                (high, 200000),
                (low, 1000),
                (6635, 3500),
                (1000325, 100000),
                (1000326, 100000),
                (1000327, 100000),
                (1000328, 100000),
            ]);
            p.base_price = Some("9999999999".into());
            r.optimization = Some(p);
            let result = math(&c, &r);
            assert_eq!(result.base_equipment_count, "1.00");
            let accounting = result.acquisition.as_ref().unwrap();
            assert_eq!(accounting.rebuilds.numerator, "0");
            let refining = probability(440028125, 21);
            assert_eq!(accounting.refinement.cost, ExactQuantity::from(&refining));
            let summary = result.optimization.unwrap();
            assert_eq!(
                summary.expected_cost.unwrap(),
                ExpectedCost::from(&(integer(9_999_999_999) + refining))
            );
            let methods: Vec<_> = summary
                .strategy
                .iter()
                .filter(|s| s.from.grade == 4 && s.from.refine >= 7)
                .map(|s| s.method.as_str())
                .collect();
            assert_eq!(
                methods,
                [
                    "refineBlessed",
                    "refine",
                    "refineBlessed",
                    "refineBlessed",
                    "refineBlessed",
                    "refineBlessed",
                    "refineBlessed"
                ]
            );
            assert_eq!(
                result
                    .actions
                    .iter()
                    .filter(|a| a.method == "grade")
                    .map(|a| a.from.refine)
                    .collect::<Vec<_>>(),
                [11; 4]
            );
        }
    }

    #[test]
    fn round_cost_once_after_summing_unrounded_materials() {
        let c = test_catalog();
        let mut r = request("weapon5", 10, 11);
        r.optimization = Some(prices(&[(1000336, 18349), (1000368, 9600), (6635, 100)]));
        r.optimization.as_mut().unwrap().forbid_break = true;
        let result = math(&c, &r);
        assert_eq!(result.attempts, "6.67");
        assert_eq!(
            result.optimization.unwrap().expected_cost.unwrap(),
            ExpectedCost {
                numerator: "374980".into(),
                denominator: "3".into(),
                rounded_zeny: "124993".into()
            }
        );
    }

    #[test]
    fn exact_policy_comparison_avoids_a_three_ore_cycle_and_respects_zero_drop() {
        let mut c = test_catalog();
        let stages = &mut c
            .profiles
            .iter_mut()
            .find(|p| p.id == "weapon5")
            .unwrap()
            .stages;
        stages[0] = RefineStage {
            from: 0,
            item_id: 1,
            rate: 100,
            drop: Some(0),
            failure_split: None,
            blessing: 0,
            require_blessing: false,
            alternatives: vec![
                RefineOre {
                    item_id: 2,
                    rate: 90,
                    drop: Some(0),
                    failure_split: None,
                },
                RefineOre {
                    item_id: 3,
                    rate: 80,
                    drop: Some(0),
                    failure_split: None,
                },
            ],
        };
        let mut r = request("weapon5", 0, 1);
        r.optimization = Some(prices(&[
            (1, 1_000_000_000_000_020),
            (2, 900_000_000_000_009),
            (3, 800_000_000_000_000),
        ]));
        let result = math(&c, &r);
        assert_eq!(result.actions[0].failure, Failure::Stay);
        assert_eq!(result.optimization.unwrap().strategy[0].item_id, Some(3));
    }

    #[test]
    fn rare_restarts_preserve_all_digits_of_base_cost_and_material_counts() {
        let mut c = test_catalog();
        let profile = c.profiles.iter_mut().find(|p| p.id == "weapon5").unwrap();
        profile.replacement_from = Some(0);
        for s in &mut profile.stages[..8] {
            s.rate = 1;
            s.drop = None;
            s.item_id = 1;
            s.alternatives.clear();
            s.blessing = 0;
            s.require_blessing = false;
        }
        let mut r = request("weapon5", 0, 8);
        let mut p = prices(&[(1, 1)]);
        p.base_price = Some("1".into());
        r.optimization = Some(p);
        let result = math(&c, &r);
        assert_eq!(result.attempts, "10101010101010100.00");
        assert_eq!(result.base_equipment_count, "10000000000000000.00");
        assert_eq!(
            result
                .optimization
                .unwrap()
                .expected_cost
                .unwrap()
                .rounded_zeny,
            "20101010101010100"
        );
    }
}
