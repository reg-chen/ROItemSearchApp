//! Stochastic shortest path on the same legal actions and failure graph as
//! custom refinement. Policy iteration solves the whole expected cost, not
//! the cost of the next attempt; equal-cost policies prefer fewer attempts.
use super::*;

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OptimizationPrices {
    pub unit_prices: BTreeMap<u64, String>,
    #[serde(default)]
    pub incomplete_items: BTreeSet<u64>,
    #[serde(default)]
    pub base_price: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strategy: Option<Vec<OptimizationChoice>>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OptimizationSummary {
    pub strategy: Vec<OptimizationChoice>,
    pub unpriced_candidates: usize,
    pub unpriced_base: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OptimizationChoice {
    pub from: EnhancementState,
    pub method: String,
    pub item_id: Option<u64>,
}
struct Candidate {
    rule: Option<RefinementRule>,
    step: Step,
    cost: f64,
}

fn parse_price(value: &str) -> Result<f64, &'static str> {
    if value.is_empty() || value.len() > 64 || !value.bytes().all(|c| c.is_ascii_digit()) {
        return Err("invalidOptimizationPrice");
    }
    let price = value
        .parse::<f64>()
        .map_err(|_| "invalidOptimizationPrice")?;
    if !price.is_finite() {
        return Err("invalidOptimizationPrice");
    }
    Ok(price)
}

pub(super) fn optimize(
    catalog: &RefinementCatalog,
    request: &RefineRequest,
    prices: &OptimizationPrices,
    resolve: &impl Fn(&str) -> Option<u64>,
    hammer: Option<&hammer::HammerPlan>,
) -> Result<(RefinementPolicy, OptimizationSummary), &'static str> {
    let profile = catalog
        .profiles
        .iter()
        .find(|p| p.id == request.profile_id)
        .ok_or("unknownProfile")?;
    let equipment_id = request
        .equipment_id
        .as_deref()
        .map(str::parse::<u64>)
        .transpose()
        .map_err(|_| "invalidRefinementSelection")?;
    let box_only = equipment_id.is_some_and(|id| {
        catalog
            .special_rules
            .iter()
            .any(|r| r.box_only && r.target_ids.contains(&id))
    });
    let initial = EnhancementState {
        grade: request.initial_grade,
        refine: request.initial_refine,
    };
    let goal = EnhancementState {
        grade: request.goal_grade,
        refine: request.goal_refine,
    };
    if !initial.valid()
        || !goal.valid()
        || initial > goal
        || initial.refine > profile.max_refine
        || goal.refine > profile.max_refine
        || (!profile.grade || box_only) && (initial.grade != 0 || goal.grade != 0)
    {
        return Err("invalidRefinementRange");
    }
    let base_refine = profile.replacement_from.filter(|&base| goal.refine > base);
    let priced_base = hammer.is_some() || base_refine.is_some();
    if hammer.is_none()
        && base_refine.is_some_and(|base| initial.refine != base || initial.grade != goal.grade)
    {
        return Err("refinementRequiresBase");
    }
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
        .unwrap_or(0.0);
    let make = |rule: Option<RefinementRule>, step: Step| -> Candidate {
        let cost = step
            .materials
            .iter()
            .map(|&(id, qty)| {
                id.map_or(1.0, |id| unit_prices.get(&id).copied().unwrap_or(0.0)) * qty as f64
            })
            .sum::<f64>()
            + step
                .outcomes
                .iter()
                .filter(|o| o.destroyed)
                .map(|o| o.weight as f64 / step.range as f64 * base_price)
                .sum::<f64>();
        Candidate { rule, step, cost }
    };
    let mut all = BTreeMap::<EnhancementState, Vec<Candidate>>::new();
    for grade in initial.grade..=goal.grade {
        let terminal = if grade == goal.grade {
            goal.refine
        } else {
            catalog
                .grade_steps
                .iter()
                .filter(|s| s.grade == grade)
                .map(|s| s.refine)
                .max()
                .ok_or("invalidGradeThreshold")?
        };
        for refine in 0..=terminal {
            let state = EnhancementState { grade, refine };
            if state == goal || (hammer.is_none() && base_refine.is_some_and(|base| refine < base))
            {
                continue;
            }
            if let Some(h) = hammer.filter(|h| grade == 0 && refine < h.threshold) {
                all.insert(state, vec![make(None, hammer_step(h, goal))]);
                continue;
            }
            let mut rules = Vec::new();
            if refine < terminal {
                if !box_only {
                    if let Some(stage) = profile
                        .stages
                        .iter()
                        .chain(if hammer.is_some() {
                            profile.early_stages.iter()
                        } else {
                            [].iter()
                        })
                        .find(|s| s.from == refine)
                    {
                        for ore in stage.ores() {
                            for blessing in [false, true] {
                                if let Ok(rule) =
                                    catalog.ordinary_rule(grade, stage, ore, blessing, priced_base)
                                {
                                    rules.push(rule);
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
            let candidates = rules
                .into_iter()
                .map(|rule| {
                    let step = rule_step(&rule, initial, priced_base, resolve)?;
                    Ok(make(Some(rule), step))
                })
                .collect::<Result<Vec<_>, &str>>()?;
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
        return Err("unreachableGoal");
    }
    let mut queue = VecDeque::from([initial]);
    let mut reachable = BTreeSet::new();
    while let Some(state) = queue.pop_front() {
        if state == goal || !reachable.insert(state) {
            continue;
        }
        for action in all.get(&state).ok_or("unreachableGoal")? {
            queue.extend(action.step.outcomes.iter().map(|o| o.next));
        }
    }
    all.retain(|s, _| reachable.contains(s));
    let missing: BTreeSet<_> = all
        .values()
        .flatten()
        .flat_map(|a| a.step.materials.iter().filter_map(|(id, _)| *id))
        .filter(|id| !unit_prices.contains_key(id) || prices.incomplete_items.contains(id))
        .collect();

    let states: Vec<_> = all.keys().copied().collect();
    let positions: BTreeMap<_, _> = states.iter().enumerate().map(|(i, &s)| (s, i)).collect();
    let actions: Vec<_> = states.iter().map(|s| &all[s]).collect();
    let mut policy = vec![0usize; states.len()];
    let provided = prices.strategy.as_ref();
    if request.method == RefineMethod::Simulation && provided.is_none() {
        return Err("optimizationRequiresMath");
    }
    if request.method == RefineMethod::Mathematical && provided.is_some() {
        return Err("invalidOptimizationStrategy");
    }
    let identity = |a: &Candidate| a.step.materials.iter().find_map(|(id, _)| *id);
    if let Some(strategy) = provided {
        let choices: BTreeMap<_, _> = strategy.iter().map(|c| (c.from, c)).collect();
        if choices.len() != states.len() || strategy.len() != states.len() {
            return Err("invalidOptimizationStrategy");
        }
        for (i, state) in states.iter().enumerate() {
            let choice = choices.get(state).ok_or("invalidOptimizationStrategy")?;
            policy[i] = actions[i]
                .iter()
                .position(|a| a.step.method == choice.method && identity(a) == choice.item_id)
                .ok_or("invalidOptimizationStrategy")?;
        }
    }

    let n = states.len();
    let evaluate = |policy: &[usize], cost: bool| -> Result<Vec<f64>, &str> {
        let mut matrix = vec![vec![0.0; n + 1]; n];
        for (i, choices) in actions.iter().enumerate() {
            let a = &choices[policy[i]];
            matrix[i][i] = 1.0;
            matrix[i][n] = if cost { a.cost } else { 1.0 };
            for outcome in &a.step.outcomes {
                if let Some(&j) = positions.get(&outcome.next) {
                    matrix[i][j] -= outcome.weight as f64 / a.step.range as f64;
                }
            }
        }
        solve(matrix)
    };
    let q = |a: &Candidate, values: &[f64], immediate: f64| {
        immediate
            + a.step
                .outcomes
                .iter()
                .filter_map(|o| {
                    positions
                        .get(&o.next)
                        .map(|&j| o.weight as f64 / a.step.range as f64 * values[j])
                })
                .sum::<f64>()
    };
    let less = |a: f64, b: f64| a < b - (a.abs().max(b.abs()).max(1.0) * 64.0 * f64::EPSILON);
    for _ in 0..256 {
        let values = evaluate(&policy, true)?;
        let attempts = evaluate(&policy, false)?;
        let mut changed = false;
        for (i, choices) in actions.iter().enumerate() {
            let mut best = policy[i];
            let mut best_cost = q(&choices[best], &values, choices[best].cost);
            let mut best_attempts = q(&choices[best], &attempts, 1.0);
            for (j, c) in choices.iter().enumerate() {
                let cost = q(c, &values, c.cost);
                let count = q(c, &attempts, 1.0);
                if less(cost, best_cost)
                    || (!less(best_cost, cost)
                        && !less(cost, best_cost)
                        && less(count, best_attempts))
                {
                    best = j;
                    best_cost = cost;
                    best_attempts = count;
                }
            }
            if best != policy[i] {
                policy[i] = best;
                changed = true;
            }
        }
        if !changed {
            let summary = OptimizationSummary {
                unpriced_candidates: missing.len(),
                unpriced_base: priced_base && prices.base_price.is_none(),
                strategy: states
                    .iter()
                    .enumerate()
                    .map(|(i, &from)| {
                        let a = &actions[i][policy[i]];
                        OptimizationChoice {
                            from,
                            method: a.step.method.clone(),
                            item_id: identity(a),
                        }
                    })
                    .collect(),
            };
            let rules = actions
                .iter()
                .enumerate()
                .filter_map(|(i, choices)| choices[policy[i]].rule.clone())
                .collect();
            return Ok((
                RefinementPolicy {
                    initial,
                    goal,
                    priced_base,
                    rules,
                },
                summary,
            ));
        }
        if provided.is_some() {
            return Err("invalidOptimizationStrategy");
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
            unit_prices: entries.iter().map(|&(id, p)| (id, p.to_string())).collect(),
            incomplete_items: BTreeSet::new(),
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
    fn minimum_cost_counts_downstream_downgrades_and_blessing() {
        let mut c = test_catalog();
        c.profiles.push(RefineProfile {
            id: "synthetic".into(),
            min_initial: 0,
            max_refine: 2,
            grade: true,
            replacement_from: None,
            early_stages: vec![],
            stages: vec![
                RefineStage {
                    from: 0,
                    rate: 100,
                    item_id: 101,
                    drop: None,
                    blessing: 0,
                    require_blessing: false,
                    alternatives: vec![],
                },
                RefineStage {
                    from: 1,
                    rate: 10,
                    item_id: 102,
                    drop: Some(1),
                    blessing: 1,
                    require_blessing: false,
                    alternatives: vec![RefineOre {
                        item_id: 103,
                        rate: 50,
                        drop: Some(1),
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
            early_stages: vec![],
            stages: (0..2)
                .map(|from| RefineStage {
                    from,
                    rate: 100,
                    item_id: 101,
                    drop: None,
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
}
