//! Independent TWRO armor-1 oracle. The sample spans +6 → +9, including
//! the protection floor, two ore rates, recovery, vouchers and repurchases.
//! Do not build the reference action list from Core's candidate graph.
use num_rational::Ratio;
use ro_core::core::tools::refinement_budget::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const DATA: &[u8] = include_bytes!("../data/json/refinement_budget.json");

fn request(profile: &str, initial: u8, goal: u8) -> RefineRequest {
    serde_json::from_value(json!({
        "profileId": profile, "initialRefine": initial, "goalRefine": goal,
        "initialGrade": 0, "goalGrade": 0, "blessingFrom": 10,
        "gradeAt": [9,10,11,11], "method": "mathematical", "optimization": {"baseMode":"manual"}
    }))
    .unwrap()
}

fn resolve(code: &str) -> Option<u64> {
    code.strip_prefix("npc-id:")?.parse().ok()
}

fn math(c: &RefinementCatalog, r: &RefineRequest) -> RefinementResult {
    c.calculate(
        r,
        resolve,
        |id| id.to_string(),
        |_| panic!("math drew RNG"),
        || false,
    )
    .unwrap()
}

#[derive(Clone, Copy)]
struct Action {
    id: u64,
    method: &'static str,
    cost: i128,
    rate: i128,
    success: usize,
    failure: usize,
    breaks: bool,
}

fn reference(level: usize, prices: &OptimizationPrices) -> Vec<Action> {
    let price = |id| prices.unit_prices[&id].parse::<i128>().unwrap();
    let mut options = Vec::new();
    let excluded = &prices.excluded_items;
    for (id, target) in [(6234, 7), (6233, 8), (6232, 9)] {
        if target > level && !excluded.contains(&id) {
            options.push(Action {
                id,
                method: "specialRefine",
                cost: price(id),
                rate: 100,
                success: target,
                failure: level,
                breaks: false,
            });
        }
    }
    for (id, low, high) in [(985, 40, 20), (7619, 70, 40), (6241, 0, 40)] {
        let rate = if level == 6 { low } else { high };
        if rate == 0 || excluded.contains(&id) {
            continue;
        }
        let breaks = id != 6241;
        if !prices.forbid_break || (!breaks && level == 8) {
            options.push(Action {
                id,
                method: "refine",
                cost: price(id),
                rate,
                success: level + 1,
                failure: if breaks { 6 } else { level - 1 },
                breaks,
            });
        }
        if level > 6 && !excluded.contains(&6635) {
            options.push(Action {
                id,
                method: "refineBlessed",
                cost: price(id) + (level as i128 - 6) * price(6635),
                rate,
                success: level + 1,
                failure: level,
                breaks: false,
            });
        }
    }
    options
}

fn determinant([a, b, c]: [[i128; 3]; 3]) -> i128 {
    a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
        + a[2] * (b[0] * c[1] - b[1] * c[0])
}

// Cramer's rule for 100(I-P) at +6, +7, +8. Exact integers, no production
// matrix solver or policy improvement. Compare attempts for equal costs.
fn evaluate(policy: [Action; 3], base: i128) -> [Ratio<i128>; 2] {
    let mut matrix = [[0; 3]; 3];
    let mut costs = [0; 3];
    for (i, a) in policy.iter().enumerate() {
        matrix[i][i] = 100;
        if a.success < 9 {
            matrix[i][a.success - 6] -= a.rate;
        }
        matrix[i][a.failure - 6] -= 100 - a.rate;
        costs[i] = 100 * a.cost + if a.breaks { (100 - a.rate) * base } else { 0 };
    }
    let solve = |rhs: [i128; 3]| {
        let mut replaced = matrix;
        for i in 0..3 {
            replaced[i][0] = rhs[i];
        }
        Ratio::new(determinant(replaced), determinant(matrix))
    };
    [solve(costs) + base, solve([100; 3])]
}

#[test]
fn exact_minimum_and_selected_policy_match_exhaustive_real_armor() {
    let c = RefinementCatalog::read(DATA).unwrap();
    let mut tested = 0;
    for (base, blessing, ticket, guard, excluded) in [
        (0, 500, 5000, false, &[][..]),
        (1, 20, 5000, false, &[]),
        (1_000_000, 3, 5000, false, &[]),
        (99, 0, 0, false, &[]),
        (400, 5, 900, false, &[7619, 6232]),
        (10, 1, 900, false, &[6635]),
        (100, 30, 500, true, &[]),
        (1, 30, 500, true, &[6635]),
    ] {
        let mut r = request("armor1", 6, 9);
        let p = r.optimization.as_mut().unwrap();
        p.base_price = Some(base.to_string());
        p.forbid_break = guard;
        p.excluded_items.extend(excluded);
        p.unit_prices = [
            (985, 1),
            (7619, 4),
            (6241, 7),
            (6635, blessing),
            (6234, ticket),
            (6233, ticket * 2),
            (6232, ticket * 3),
        ]
        .map(|(id, v)| (id, v.to_string()))
        .into();
        let rows = [6, 7, 8].map(|level| reference(level, p));
        let view = c.minimum_candidates(&r).unwrap();
        assert_eq!(view.base.unwrap().refine, 6);
        assert_eq!(
            view.actions
                .iter()
                .any(|a| a.outcomes.iter().any(|o| o.destroyed)),
            !guard
        );
        let result = math(&c, &r).optimization.unwrap();
        assert_eq!(result.unpriced_candidates, 0);
        assert_eq!(result.strategy.len(), 3);
        let issued = std::array::from_fn(|i| {
            let level = 6 + i as u8;
            let keys = rows[i]
                .iter()
                .map(|a| (a.id, a.method))
                .collect::<BTreeSet<_>>();
            let actual = view
                .actions
                .iter()
                .filter(|a| a.from.refine == level)
                .map(|a| (a.item_id, a.method.as_str()))
                .collect::<BTreeSet<_>>();
            assert_eq!(actual, keys, "+{level} guard={guard}");
            let s = &result.strategy[i];
            assert_eq!(s.from.refine, level);
            *rows[i]
                .iter()
                .find(|a| s.item_id == Some(a.id) && s.method == a.method)
                .unwrap()
        });
        let mut best = None;
        let paid = base;
        for &a in &rows[0] {
            for &b in &rows[1] {
                for &d in &rows[2] {
                    let score = evaluate([a, b, d], paid);
                    best = Some(best.map_or(score, |old: [_; 2]| old.min(score)));
                    tested += 1;
                }
            }
        }
        let optimum = best.unwrap();
        assert_eq!(evaluate(issued, paid), optimum);
        let exact = result.expected_cost.unwrap();
        assert_eq!(exact.numerator, optimum[0].numer().to_string());
        assert_eq!(exact.denominator, optimum[0].denom().to_string());
    }
    assert_eq!(tested, 1367);
}

#[test]
fn changing_json_moves_thresholds_and_alternatives_without_category_checks() {
    let mut data: Value = serde_json::from_slice(DATA).unwrap();
    let profile = data["profiles"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| p["id"] == "armor2")
        .unwrap();
    profile["stages"][5]["blessing"] = json!(2);
    profile["stages"][8]["require_blessing"] = json!(true);
    profile["minimum_high"] = json!({"minimum_goal":16,"base_refine":15,"break_unavoidable":true});
    profile["replacement_from"] = json!(15);
    let mut last = profile["stages"][19].clone();
    last["from"] = json!(20);
    profile["stages"].as_array_mut().unwrap().push(last);
    profile["max_refine"] = json!(21);
    let c = RefinementCatalog::read(&serde_json::to_vec(&data).unwrap()).unwrap();
    let mut r = request("armor2", 5, 9);
    let range = c.options().blessing_ranges["armor2"];
    assert_eq!((range.min, range.max, range.default_from), (5, 8, 8));
    let graph = c.minimum_candidates(&r).unwrap();
    assert!(graph
        .actions
        .iter()
        .any(|a| a.from.refine == 5 && a.method == "refineBlessed"));
    assert!(graph
        .actions
        .iter()
        .filter(|a| a.from.refine == 8)
        .all(|a| a.method == "refineBlessed"));
    r.optimization = None;
    for threshold in 4..=9 {
        r.blessing_from = threshold;
        assert_eq!(c.policy(&r).is_ok(), (5..=8).contains(&threshold));
    }
    let mut r = request("armor2", 14, 21);
    r.optimization.as_mut().unwrap().forbid_break = true;
    let rules = c.minimum_rules(&r).unwrap();
    assert_eq!(rules.required_initial.unwrap().refine, 15);
    assert!(rules.forbid_break_waived);
    assert_eq!(
        c.minimum_candidates(&r).unwrap_err(),
        "refinementRequiresBase"
    );
    r.initial_refine = 15;
    assert!(math(&c, &r).optimization.unwrap().forbid_break_waived);
    data["profiles"][0]["stages"][0]
        .as_object_mut()
        .unwrap()
        .remove("drop");
    assert!(RefinementCatalog::read(&serde_json::to_vec(&data).unwrap()).is_err());
}

#[test]
fn receipts_distinguish_rebuy_from_stay_and_reject_changed_inputs_before_rng() {
    let c = RefinementCatalog::read(DATA).unwrap();
    for guard in [false, true] {
        let mut r = request("armor1", 7, 8);
        let p = r.optimization.as_mut().unwrap();
        p.forbid_break = guard;
        p.base_price = Some("1".into());
        p.unit_prices = c
            .material_ids()
            .into_iter()
            .map(|id| (id, "10000".into()))
            .collect();
        p.unit_prices.insert(985, "1".into());
        p.unit_prices.insert(6635, "80".into());
        let result = math(&c, &r);
        let summary = result.optimization.unwrap();
        assert_eq!(
            summary.expected_cost.unwrap().rounded_zeny,
            if guard { "406" } else { "10" }
        );
        let wire = serde_json::to_vec(&summary.strategy).unwrap();
        r.method = RefineMethod::Simulation;
        r.optimization.as_mut().unwrap().strategy = Some(serde_json::from_slice(&wire).unwrap());
        let mut rolls = [99, 0].into_iter();
        let trial = c
            .calculate(
                &r,
                resolve,
                |id| id.to_string(),
                |_| Ok(rolls.next().unwrap()),
                || false,
            )
            .unwrap();
        assert_eq!(trial.attempts, "2");
        assert_eq!(trial.base_equipment_count, if guard { "1" } else { "2" });
        assert_eq!(
            trial.actions[0].break_failures,
            if guard { "0" } else { "1" }
        );
        assert_eq!(
            trial.actions[0].stay_failures,
            if guard { "1" } else { "0" }
        );
        let reject = |r: &RefineRequest| {
            assert_eq!(
                c.calculate(
                    r,
                    resolve,
                    |id| id.to_string(),
                    |_| panic!("unauthorized draw"),
                    || false
                )
                .unwrap_err(),
                "invalidOptimizationStrategy"
            );
        };
        r.optimization.as_mut().unwrap().base_price = Some("2".into());
        reject(&r);
        r.optimization.as_mut().unwrap().base_price = Some("1".into());
        r.goal_refine = 9;
        reject(&r);
        r.goal_refine = 8;
        r.optimization.as_mut().unwrap().forbid_break = !guard;
        reject(&r);
    }
}

#[test]
fn excluding_blessing_never_disables_the_floor_or_permits_a_dead_recovery() {
    let c = RefinementCatalog::read(DATA).unwrap();
    let mut r = request("armor1", 7, 8);
    let p = r.optimization.as_mut().unwrap();
    p.forbid_break = true;
    p.excluded_items.extend([6635, 6233]);
    assert_eq!(c.minimum_candidates(&r).unwrap_err(), "noBreakPath");
    r.optimization.as_mut().unwrap().forbid_break = false;
    let graph = c.minimum_candidates(&r).unwrap();
    assert!(graph
        .actions
        .iter()
        .any(|a| a.from.refine == 6 && a.item_id == 6234));
    assert!(graph
        .actions
        .iter()
        .any(|a| a.from.refine == 7 && a.item_id == 6241));
    assert!(graph
        .actions
        .iter()
        .any(|a| a.outcomes.iter().any(|o| o.destroyed)));
    r.optimization
        .as_mut()
        .unwrap()
        .excluded_items
        .extend([985, 7619, 6234]);
    assert_eq!(
        c.minimum_candidates(&r).unwrap_err(),
        "excludedMaterialsNoPath"
    );
}

#[test]
fn prices_only_cover_viable_materials_including_secondary_costs() {
    let c = RefinementCatalog::read(DATA).unwrap();
    let mut r = request("weapon5", 9, 12);
    r.equipment_id = Some("550152".into());
    let graph = c.minimum_candidates(&r).unwrap();
    let recipe = graph.actions.iter().find(|a| a.item_id == 103308).unwrap();
    assert_eq!(
        recipe
            .materials
            .iter()
            .map(|m| (m.item_id.unwrap(), m.quantity))
            .collect::<BTreeMap<_, _>>(),
        [(103308, 1), (6635, 12), (1001556, 2)].into()
    );
    assert_eq!(
        math(&c, &r).optimization.unwrap().unpriced_candidates,
        graph.material_ids.len()
    );
    r.optimization
        .as_mut()
        .unwrap()
        .excluded_items
        .insert(1001556);
    let filtered = c.minimum_candidates(&r).unwrap();
    assert!(!filtered.material_ids.contains(&103308));
    assert!(!filtered.material_ids.contains(&1001556));
    assert!(filtered.material_ids.contains(&6635));
    assert_eq!(
        math(&c, &r).optimization.unwrap().unpriced_candidates,
        filtered.material_ids.len()
    );
}

#[test]
fn a_purchase_floor_is_not_a_recovery_floor_and_hammer_bounds_follow_the_table() {
    let mut data: Value = serde_json::from_slice(DATA).unwrap();
    for p in data["profiles"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .filter(|p| p["id"] == "shadowWeapon" || p["id"] == "shadowArmor")
    {
        let mut extra = p["stages"][5].clone();
        extra["from"] = json!(10);
        p["stages"].as_array_mut().unwrap().push(extra);
        p["max_refine"] = json!(11);
        p["stages"][0]["drop"] = json!(1);
        p["early_stages"][3]["rate"] = json!(80);
    }
    data["special_rules"].as_array_mut().unwrap().push(json!({
        "item_id": 990001, "min_refine": 0, "max_refine": 3,
        "output": {"kind":"fixed", "refine":4}, "target_ids":[990002],
        "materials":[{"item_id":990001, "quantity":1}],
        "box_only":false, "not_socket_enchant":false, "min_options":0
    }));
    let hammer = &mut data["shadow_hammers"][0];
    hammer["weights"][10] = json!(0);
    hammer["weights"].as_array_mut().unwrap().push(json!(546));
    hammer["default_target"] = json!(11);
    let c = RefinementCatalog::read(&serde_json::to_vec(&data).unwrap()).unwrap();
    let mut r = request("shadowArmor", 4, 5);
    r.optimization.as_mut().unwrap().forbid_break = true;
    let view = c.minimum_candidates(&r).unwrap();
    assert_eq!(view.rules.required_initial.unwrap().refine, 4);
    assert!(view
        .actions
        .iter()
        .any(|a| a.from.refine == 3 && a.outcomes[0].weight == 80));
    assert!(view
        .actions
        .iter()
        .all(|a| a.outcomes.iter().all(|o| !o.destroyed)));
    r.initial_refine = 3;
    assert_eq!(
        c.minimum_candidates(&r).unwrap_err(),
        "refinementRequiresBase"
    );
    let mut special = request("shadowArmor", 0, 4);
    special.equipment_id = Some("990002".into());
    let graph = c.minimum_candidates(&special).unwrap();
    assert_eq!(graph.actions.len(), 1);
    assert_eq!(graph.actions[0].item_id, 990001);
    special
        .optimization
        .as_mut()
        .unwrap()
        .excluded_items
        .insert(990001);
    assert_eq!(
        c.minimum_candidates(&special).unwrap_err(),
        "excludedMaterialsNoPath"
    );

    let mut r = request("shadowArmor", 0, 11);
    let rule = &c.options().shadow_hammers[0];
    r.hammer = Some(HammerRequest {
        item_id: rule.item_id,
        target_refine: rule.default_target.unwrap(),
    });
    let quote = math(&c, &r);
    assert_eq!(quote.hammer.unwrap().outcomes.len(), 12);
    let mut rolls = [99_999].into_iter();
    let issued = quote.optimization.unwrap().strategy;
    r.optimization.as_mut().unwrap().strategy = Some(issued);
    r.method = RefineMethod::Simulation;
    let trial = c
        .calculate(
            &r,
            resolve,
            |id| id.to_string(),
            |_| Ok(rolls.next().unwrap()),
            || false,
        )
        .unwrap();
    assert_eq!(trial.hammer.unwrap().final_refine, Some(11));
}
