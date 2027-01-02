//! End-to-end regressions for the signed, two-phase acquisition policy.
use num_rational::BigRational;
use ro_core::core::tools::refinement_budget::*;
use serde_json::json;

const DATA: &[u8] = include_bytes!("../data/json/refinement_budget.json");
fn request(c: &RefinementCatalog, profile: &str, initial: u8, target: u8) -> RefineRequest {
    let mut r: RefineRequest = serde_json::from_value(json!({
        "profileId":profile,"initialRefine":initial,"initialGrade":0,
        "goalRefine":target,"goalGrade":0,"gradeAt":[9,10,11,11],
        "method":"mathematical","blessingFrom":10,"optimization":{"basePrice":"0"}
    }))
    .unwrap();
    r.optimization.as_mut().unwrap().unit_prices = c
        .material_ids()
        .into_iter()
        .map(|id| (id, "1000000".into()))
        .collect();
    r
}
fn resolve(s: &str) -> Option<u64> {
    s.strip_prefix("npc-id:")?.parse().ok()
}
fn math(c: &RefinementCatalog, r: &RefineRequest) -> RefinementResult {
    c.calculate(
        r,
        resolve,
        |id| id.to_string(),
        |_| panic!("RNG during math"),
        || false,
    )
    .unwrap()
}
fn amounts(n: &ExactQuantity) -> BigRational {
    BigRational::new(n.numerator.parse().unwrap(), n.denominator.parse().unwrap())
}
fn cost(n: &ExpectedCost) -> BigRational {
    BigRational::new(n.numerator.parse().unwrap(), n.denominator.parse().unwrap())
}
fn z(n: u64) -> BigRational {
    BigRational::from_integer(n.into())
}
fn units(t: &StageTotals, id: u64) -> BigRational {
    t.materials
        .iter()
        .find(|m| m.item_id == Some(id))
        .map_or_else(|| z(0), |m| amounts(&m.quantity))
}
fn replay(c: &RefinementCatalog, r: &RefineRequest, rolls: &[u64]) -> RefinementResult {
    let mut seq = rolls.iter();
    let t = c
        .calculate(
            r,
            resolve,
            |id| id.to_string(),
            |_| Ok(*seq.next().expect("extra draw")),
            || false,
        )
        .unwrap();
    assert_eq!(seq.len(), 0);
    t
}
fn sign(r: &mut RefineRequest, quote: RefinementResult) {
    let wire = serde_json::to_vec(&quote.optimization.unwrap().strategy).unwrap();
    r.optimization.as_mut().unwrap().strategy = Some(serde_json::from_slice(&wire).unwrap());
    r.method = RefineMethod::Simulation;
}
fn armor(c: &RefinementCatalog, raw: u64, ticket: u64) -> RefineRequest {
    let mut r = request(c, "armor1", 7, 8);
    let p = r.optimization.as_mut().unwrap();
    p.base_price = Some(raw.to_string());
    for (id, v) in [(985, 10), (6635, 5), (6234, ticket)] {
        p.unit_prices.insert(id, v.to_string());
    }
    r
}

#[test]
fn rebuilding_the_same_checkpoint_changes_the_optimum_even_at_zero_raw_price() {
    let c = RefinementCatalog::read(DATA).unwrap();
    // The +7 ticket costs less than the first two guaranteed +1 steps.
    // For the +7 → +8 step the ordinary ore has p=1/5. Destruction needs
    // five assets on average, protection always needs exactly one.
    for raw in [0, 1, 1_000_000] {
        for ticket in [1, 15] {
            let r = armor(&c, raw, ticket);
            let result = math(&c, &r);
            let view = result.acquisition.unwrap();
            let opt = result.optimization.unwrap();
            assert_eq!(opt.base_mode, BaseMode::Automatic);
            assert!(!opt.unpriced_base);
            let asset = raw + ticket;
            let destroy = 5 * (asset + 10);
            let protect = asset + 5 * 15;
            assert_eq!(amounts(&view.first.cost), z(asset));
            assert_eq!(
                cost(opt.expected_cost.as_ref().unwrap()),
                z(destroy.min(protect))
            );
            assert_eq!(
                amounts(&view.rebuilds),
                z(if protect < destroy { 0 } else { 4 })
            );
            assert_eq!(
                result.actions[0].method,
                if protect < destroy {
                    "refineBlessed"
                } else {
                    "refine"
                }
            );
            assert_eq!(units(&view.first, 6234), z(1));
            assert_eq!(units(&view.replacements, 6234), amounts(&view.rebuilds));
        }
    }
    let mut r = armor(&c, 0, 15);
    r.optimization.as_mut().unwrap().base_price = None;
    let quote = math(&c, &r);
    assert!(quote.optimization.unwrap().unpriced_base);
    assert_eq!(quote.actions[0].method, "refineBlessed");
    assert_eq!(amounts(&quote.acquisition.unwrap().first.cost), z(15));
    // A tie on Zeny is broken by the complete number of attempts,
    // including acquisition. Protection saves four ticket uses.
    let mut r = armor(&c, 0, 5);
    r.optimization
        .as_mut()
        .unwrap()
        .unit_prices
        .insert(6635, "4".into());
    assert_eq!(math(&c, &r).actions[0].method, "refineBlessed");
}

#[test]
fn replay_rebuilds_the_asset_or_buys_it_and_binds_the_entire_receipt() {
    let c = RefinementCatalog::read(DATA).unwrap();
    for mode in [BaseMode::Automatic, BaseMode::Manual] {
        let mut r = armor(&c, 1, 1);
        r.optimization.as_mut().unwrap().base_mode = mode;
        let quote = math(&c, &r);
        let auto = mode == BaseMode::Automatic;
        sign(&mut r, quote);
        // Ticket, failed ore, ticket again, successful ore. A direct
        // market purchase never consumes a ticket or an RNG draw.
        let trial = replay(&c, &r, if auto { &[0, 99, 0, 0] } else { &[99, 0] });
        assert_eq!(trial.base_equipment_count, "2");
        let view = trial.acquisition.unwrap();
        assert_eq!(amounts(&view.rebuilds), z(1));
        assert_eq!(amounts(&view.first.cost), z(if auto { 2 } else { 1 }));
        assert_eq!(view.first.cost, view.replacements.cost);
        assert_eq!(units(&view.replacements, 6234), z(u64::from(auto)));
        assert_eq!(cost(&view.total_cost), z(if auto { 24 } else { 22 }));
        let reject = |r: &RefineRequest| {
            assert_eq!(
                c.calculate(
                    r,
                    resolve,
                    |id| id.to_string(),
                    |_| panic!("draw before validation"),
                    || false
                )
                .unwrap_err(),
                "invalidOptimizationStrategy"
            );
        };
        let other = if auto {
            BaseMode::Manual
        } else {
            BaseMode::Automatic
        };
        r.optimization.as_mut().unwrap().base_mode = other;
        reject(&r);
        if auto {
            let p = r.optimization.as_mut().unwrap();
            p.base_mode = mode;
            p.unit_prices.insert(6234, "2".into());
            reject(&r);
            let p = r.optimization.as_mut().unwrap();
            p.unit_prices.insert(6234, "1".into());
            let row = &mut p.strategy.as_mut().unwrap()[0];
            assert_eq!(row.phase, RefinementPhase::Acquisition);
            row.phase = RefinementPhase::Refinement;
            reject(&r);
        }
    }
}

#[test]
fn downgrade_crossing_checkpoint_can_skip_back_over_it_without_a_purchase() {
    let c = RefinementCatalog::read(DATA).unwrap();
    let mut r = request(&c, "armor1", 7, 8);
    let p = r.optimization.as_mut().unwrap();
    p.base_price = Some("1000".into());
    for (i, v) in [(6234, 70), (6233, 100), (6241, 1), (6635, 1000)] {
        p.unit_prices.insert(i, v.to_string());
    }
    // Below +7 in acquisition only a +7 ticket fits. During recovery
    // the +8 voucher avoids buying a second +7 ticket.
    let v = c.minimum_candidates(&r).unwrap();
    for phase in [RefinementPhase::Acquisition, RefinementPhase::Refinement] {
        assert_eq!(
            v.actions
                .iter()
                .any(|a| a.phase == phase && a.from.refine == 6 && a.item_id == 6233),
            phase == RefinementPhase::Refinement
        );
    }
    let q = math(&c, &r);
    assert_eq!(
        q.actions
            .iter()
            .find(|a| a.from.refine == 7)
            .unwrap()
            .failure,
        Failure::Drop { refine: 6 }
    );
    // V6 = min(100, 70 + V7). V7 = 1 + 3/5 * V6 = 61.
    assert_eq!(cost(&q.acquisition.as_ref().unwrap().total_cost), z(1131));
    sign(&mut r, q);
    let view = replay(&c, &r, &[0, 99, 0]).acquisition.unwrap();
    assert_eq!(amounts(&view.rebuilds), z(0));
    assert_eq!(units(&view.first, 6234), z(1));
    assert_eq!(units(&view.refinement, 6233), z(1));
    assert_eq!(cost(&view.total_cost), z(1171));
}

#[test]
fn grade_a_twenty_rebuilds_all_grades_and_matches_all_64_upper_policies() {
    let c = RefinementCatalog::read(DATA).unwrap();
    for (profile, basic, rich, high, low, later) in [
        ("weapon5", 1000332, 1000334, 1000336, 1000368, 1000369),
        ("armor2", 1000331, 1000333, 1000335, 1000370, 1000371),
    ] {
        let mut r = request(&c, profile, 14, 20);
        r.initial_grade = 4;
        r.goal_grade = 4;
        let p = r.optimization.as_mut().unwrap();
        p.forbid_break = true;
        p.base_price = Some("13".into());
        // Same N → A fixtures as grade_paths_choose_blessing_independently.
        for (id, v) in [
            (basic, 200000),
            (rich, 1000),
            (high, 200000),
            (low, 1000),
            (later, 300000),
            (6635, 3500),
            (1000325, 100000),
            (1000326, 100000),
            (1000327, 100000),
            (1000328, 100000),
        ] {
            p.unit_prices.insert(id, v.to_string());
        }
        let graph = c.minimum_candidates(&r).unwrap();
        assert!(graph.rules.forbid_break_waived);
        assert_eq!(
            graph.rules.purchase,
            EnhancementState {
                grade: 0,
                refine: 0
            }
        );
        assert!(graph.acquisition_material_ids.contains(&1000325));
        assert!(graph.refinement_material_ids.contains(&later));
        assert!(graph
            .actions
            .iter()
            .filter(|a| a.phase == RefinementPhase::Acquisition)
            .all(|a| a.outcomes.iter().all(|o| !o.destroyed)));
        assert!(graph
            .actions
            .iter()
            .filter(|a| a.phase == RefinementPhase::Refinement)
            .all(|a| a.outcomes.iter().any(|o| o.destroyed
                && o.next_phase == RefinementPhase::Acquisition
                && o.next == graph.rules.purchase)));
        let q = math(&c, &r);
        let a = q.acquisition.as_ref().unwrap();
        let asset = z(13) + z(440028125) / z(21);
        assert_eq!(amounts(&a.first.cost), asset);
        // Each upper failure destroys the item. A fixed policy must repeat
        // every prior successful step. Enumerate both ores at each level.
        let (optimum, copies) = (0..64)
            .map(|mask| {
                let mut expectation = asset.clone();
                let mut copies = z(1);
                for i in 0..6 {
                    let cheap = mask & (1 << i) != 0;
                    let rate = match (cheap, i < 4) {
                        (true, true) => 7,
                        (true, false) => 5,
                        (false, true) => 10,
                        (false, false) => 7,
                    };
                    let price = if cheap {
                        1000
                    } else if i == 0 {
                        200000
                    } else {
                        300000
                    };
                    expectation = (expectation + z(price)) * z(100) / z(rate);
                    copies = copies * z(100) / z(rate);
                }
                (expectation, copies)
            })
            .min()
            .unwrap();
        assert_eq!(cost(&a.total_cost), optimum);
        assert_eq!(amounts(&a.rebuilds), &copies - z(1));
        assert_eq!(amounts(&a.replacements.cost), asset * (&copies - z(1)));
        let mut excluded = request(&c, profile, 14, 20);
        excluded.initial_grade = 4;
        excluded.goal_grade = 4;
        excluded
            .optimization
            .as_mut()
            .unwrap()
            .excluded_items
            .insert(6635);
        // Excluding blessing is legal when the user permits destruction.
        let unprotected = c.minimum_candidates(&excluded).unwrap();
        assert!(unprotected
            .actions
            .iter()
            .any(|a| a.phase == RefinementPhase::Acquisition
                && a.from.refine == 10
                && a.method == "refine"
                && a.outcomes.iter().any(|o| o.destroyed)));
        excluded.optimization.as_mut().unwrap().forbid_break = true;
        assert_eq!(
            c.minimum_candidates(&excluded).unwrap_err(),
            "baseAcquisitionNoPath"
        );
        assert_eq!(
            c.calculate(
                &excluded,
                resolve,
                |id| id.to_string(),
                |_| panic!(),
                || false
            )
            .unwrap_err(),
            "baseAcquisitionNoPath"
        );
        sign(&mut r, q);
        // Four +11 upgrades with grade reset, then +14. Force one break
        // on A+14 and demand the entire 62-step acquisition a second time.
        let mut rolls = vec![0; 62 + 1 + 62 + 6];
        rolls[62] = 99;
        let t = replay(&c, &r, &rolls);
        let a = t.acquisition.unwrap();
        assert_eq!(amounts(&a.rebuilds), z(1));
        assert_eq!(amounts(&a.first.attempts), z(62));
        assert_eq!(amounts(&a.replacements.attempts), z(62));
        assert_eq!(amounts(&a.refinement.attempts), z(7));
        assert!(units(&a.first, 1000325) > z(0));
        assert_eq!(units(&a.first, 1000325), units(&a.replacements, 1000325));
        assert_eq!(amounts(&a.first.cost), amounts(&a.replacements.cost));
        assert_eq!(
            cost(&a.total_cost),
            z(2) * amounts(&a.first.cost) + amounts(&a.refinement.cost)
        );
    }
}

#[test]
fn no_break_and_exclusions_apply_before_the_checkpoint_for_all_legacy_profiles() {
    let c = RefinementCatalog::read(DATA).unwrap();
    for (profile, ticket) in [
        ("weapon1", 6230),
        ("weapon2", 6230),
        ("weapon3", 6230),
        ("weapon4", 6230),
        ("armor1", 6234),
    ] {
        let mut r = request(&c, profile, 7, 8);
        let p = r.optimization.as_mut().unwrap();
        p.forbid_break = true;
        p.unit_prices.insert(ticket, "1".into());
        let graph = c.minimum_candidates(&r).unwrap();
        assert!(graph.acquisition_material_ids.contains(&ticket));
        assert!(!graph.refinement_material_ids.contains(&ticket));
        assert!(graph.material_ids.contains(&ticket));
        let quote = math(&c, &r);
        assert_eq!(units(&quote.acquisition.unwrap().first, ticket), z(1));
        let p = r.optimization.as_mut().unwrap();
        p.excluded_items.insert(ticket);
        if profile != "weapon1" {
            assert_eq!(
                c.minimum_candidates(&r).unwrap_err(),
                "baseAcquisitionNoPath"
            );
        }
        r.optimization.as_mut().unwrap().base_mode = BaseMode::Manual;
        let graph = c.minimum_candidates(&r).unwrap();
        assert!(graph.acquisition_material_ids.is_empty());
        assert_eq!(graph.rules.purchase.refine, 7);
    }
}

#[test]
fn shadow_early_ores_and_hammer_starts_are_mutually_exclusive() {
    let c = RefinementCatalog::read(DATA).unwrap();
    for (profile, ore) in [("shadowArmor", 985), ("shadowWeapon", 984)] {
        let mut r = request(&c, profile, 4, 5);
        let p = r.optimization.as_mut().unwrap();
        p.base_price = Some("3".into());
        p.unit_prices.insert(ore, "1".into());
        let q = math(&c, &r);
        let a = q.acquisition.as_ref().unwrap();
        assert_eq!(amounts(&a.first.cost), z(7));
        assert_eq!(units(&a.first, ore), z(4));
        assert_eq!(cost(&a.total_cost), z(40) / z(3));
        sign(&mut r, q);
        let t = replay(&c, &r, &[0, 0, 0, 0, 99, 0, 0, 0, 0, 0]);
        let a = t.acquisition.unwrap();
        assert_eq!(units(&a.replacements, ore), z(4));
        assert_eq!(cost(&a.total_cost), z(16));
        let mut r = request(&c, profile, 0, 8);
        r.hammer = Some(HammerRequest {
            item_id: 23436,
            target_refine: 7,
        });
        let g = c.minimum_candidates(&r).unwrap();
        assert!(g.acquisition_material_ids.is_empty());
        assert!(g.material_ids.contains(&23436));
        let q = math(&c, &r);
        assert_eq!(
            amounts(&q.acquisition.as_ref().unwrap().first.attempts),
            z(0)
        );
        sign(&mut r, q);
        assert!(replay(&c, &r, &[99999]).hammer.is_some());
    }
}

#[test]
fn exclusive_materials_in_acquisition_are_priced_filtered_and_signed() {
    let c = RefinementCatalog::read(DATA).unwrap();
    let mut r = request(&c, "weapon5", 12, 14);
    r.equipment_id = Some("550152".into());
    let p = r.optimization.as_mut().unwrap();
    for id in [103308, 1001556, 6635] {
        p.unit_prices.insert(id, "1".into());
    }
    let view = c.minimum_candidates(&r).unwrap();
    assert!(view.acquisition_material_ids.contains(&1001556));
    assert!(!view.refinement_material_ids.contains(&1001556));
    let q = math(&c, &r);
    let a = q.acquisition.as_ref().unwrap();
    assert_eq!(units(&a.first, 103308), z(3));
    assert_eq!(units(&a.first, 1001556), z(6));
    r.optimization
        .as_mut()
        .unwrap()
        .excluded_items
        .insert(1001556);
    let view = c.minimum_candidates(&r).unwrap();
    assert!(!view.material_ids.contains(&103308));
    sign(&mut r, q);
    assert_eq!(
        c.calculate(&r, resolve, |id| id.to_string(), |_| panic!(), || false)
            .unwrap_err(),
        "invalidOptimizationStrategy"
    );
}

#[test]
fn internal_acquisition_breaks_do_not_increment_the_checkpoint_rebuild_count() {
    let c = RefinementCatalog::read(DATA).unwrap();
    let mut r = request(&c, "armor1", 5, 6);
    let p = r.optimization.as_mut().unwrap();
    p.base_price = Some("1".into());
    p.unit_prices.insert(985, "1".into());
    let q = math(&c, &r);
    let a = q.acquisition.as_ref().unwrap();
    assert_eq!(a.strategy_indices.len(), 5);
    assert_eq!(amounts(&a.first.purchases), z(5) / z(3));
    assert_eq!(amounts(&a.rebuilds), z(3) / z(2));
    assert_eq!(amounts(&a.replacements.purchases), z(5) / z(2));
    sign(&mut r, q);
    let mut rolls = [0; 17];
    rolls[4] = 99; // first acquisition fails at +4
    rolls[10] = 99; // break at +5, then rebuild +5 from scratch
    let trial = replay(&c, &r, &rolls);
    assert_eq!(trial.base_equipment_count, "3");
    let a = trial.acquisition.unwrap();
    assert_eq!(amounts(&a.rebuilds), z(1));
    assert_eq!(amounts(&a.first.cost), z(12));
    assert_eq!(amounts(&a.replacements.cost), z(6));
    assert_eq!(amounts(&a.refinement.cost), z(2));
    assert_eq!(cost(&a.total_cost), z(20));
    // The input prices and signed policy are identical. A different
    // acquisition history has a different actual cost, not an average.
    assert_eq!(
        cost(&replay(&c, &r, &[0; 6]).acquisition.unwrap().total_cost),
        z(7)
    );
    assert_eq!(
        c.calculate(
            &r,
            resolve,
            |id| id.to_string(),
            |_| panic!("cancelled"),
            || true
        )
        .unwrap_err(),
        "simulationCancelled"
    );
}

#[test]
fn purchase_only_requires_a_signed_price_and_does_not_draw() {
    let c = RefinementCatalog::read(DATA).unwrap();
    let mut r = armor(&c, 13, 5);
    r.goal_refine = 7;
    let auto = math(&c, &r);
    assert_eq!(cost(&auto.acquisition.unwrap().total_cost), z(18));
    r.optimization.as_mut().unwrap().base_mode = BaseMode::Manual;
    let q = math(&c, &r);
    assert_eq!(cost(&q.acquisition.as_ref().unwrap().total_cost), z(13));
    sign(&mut r, q);
    let t = replay(&c, &r, &[]);
    assert_eq!(t.attempts, "0");
    assert_eq!(t.base_equipment_count, "1");
    r.optimization.as_mut().unwrap().base_price = Some("10".into());
    assert_eq!(
        c.calculate(&r, resolve, |id| id.to_string(), |_| panic!(), || false)
            .unwrap_err(),
        "invalidOptimizationStrategy"
    );
}

fn lock(phase: RefinementPhase, refine: u8, method: &str, item_id: u64) -> StrategyOverride {
    StrategyOverride {
        phase,
        from: EnhancementState { grade: 0, refine },
        method: method.into(),
        item_id,
    }
}

fn reject(c: &RefinementCatalog, r: &RefineRequest, code: &str) {
    assert_eq!(
        c.calculate(
            r,
            resolve,
            |id| id.to_string(),
            |_| panic!("unexpected draw"),
            || false
        )
        .unwrap_err(),
        code
    );
}

fn totals(q: &RefinementResult) -> (BigRational, BigRational) {
    let s = q.optimization.as_ref().unwrap();
    (
        cost(s.expected_cost.as_ref().unwrap()),
        amounts(s.expected_attempts.as_ref().unwrap()),
    )
}

#[test]
fn objective_and_override_wire_contract_is_opt_in() {
    let c = RefinementCatalog::read(DATA).unwrap();
    let options = serde_json::to_value(c.options()).unwrap();
    assert_eq!(
        options["optimizationObjectives"],
        json!(["cost", "attempts"])
    );
    assert_eq!(options["strategyOverrides"], true);
    let legacy = armor(&c, 0, 1);
    let opt = math(&c, &legacy).optimization.unwrap();
    assert_eq!(opt.objective, OptimizationObjective::Cost);
    assert!(!opt.constrained);
    let mut wire = json!({"objective":"attempts","overrides":[{
        "phase":"refinement","from":{"grade":0,"refine":7},"method":"refine","itemId":985
    }]});
    let p: OptimizationPrices = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(p.objective, OptimizationObjective::Attempts);
    assert_eq!(
        p.overrides,
        [lock(RefinementPhase::Refinement, 7, "refine", 985)]
    );
    wire["overrides"][0]["receipt"] = json!(vec![0; 32]);
    assert!(serde_json::from_value::<OptimizationPrices>(wire).is_err());
    assert!(serde_json::from_value::<OptimizationPrices>(json!({"objective":"fast"})).is_err());
}

#[test]
fn two_state_bellman_oracle_includes_every_ticket_and_rebuild() {
    use OptimizationObjective::{Attempts, Cost};
    let c = RefinementCatalog::read(DATA).unwrap();
    // Only a +7 ticket and 20% ore (with/without blessing) survive.
    // Let U = ticket + V, where V is the value starting at +7.
    // Break: V = ore + 4/5 * (base + U). Stay: V = ore + blessing + 4/5 * V.
    for (raw, ticket, blessing) in [(0, 1, 5), (1, 1, 5), (1_000_000, 1, 5), (0, 5, 4)] {
        let mut r = armor(&c, raw, ticket);
        let p = r.optimization.as_mut().unwrap();
        p.unit_prices.insert(6635, blessing.to_string());
        p.excluded_items = c
            .material_ids()
            .into_iter()
            .filter(|i| ![6234, 985, 6635].contains(i))
            .collect();
        p.overrides = vec![lock(RefinementPhase::Acquisition, 0, "specialRefine", 6234)];
        let loss = (z(5 * (raw + ticket + 10)), z(10));
        let stay = (z(raw + ticket + 5 * (10 + blessing)), z(6));
        for objective in [Cost, Attempts] {
            r.optimization.as_mut().unwrap().objective = objective;
            let q = math(&c, &r);
            let protect = objective == Attempts || stay <= loss;
            assert_eq!(
                q.actions[0].method,
                if protect { "refineBlessed" } else { "refine" }
            );
            assert_eq!(&totals(&q), if protect { &stay } else { &loss });
            assert_eq!(
                amounts(&q.acquisition.unwrap().replacements.attempts),
                z(if protect { 0 } else { 4 })
            );
            assert_eq!(q.optimization.unwrap().strategy.len(), 2);
        }
        // Direct market purchase has no ticket operation. At equal five
        // attempts, the cheaper method wins even under the shortest objective.
        let p = r.optimization.as_mut().unwrap();
        p.base_mode = BaseMode::Manual;
        p.overrides.clear();
        let q = math(&c, &r);
        assert_eq!(
            totals(&q),
            (z((5 * (raw + 10)).min(raw + 5 * (10 + blessing))), z(5))
        );
    }
}

#[test]
fn pure_replacement_objectives_compare_exact_fractions() {
    let c = RefinementCatalog::read(DATA).unwrap();
    let mut r = request(&c, "weapon5", 14, 15);
    let p = r.optimization.as_mut().unwrap();
    p.base_mode = BaseMode::Manual;
    p.unit_prices.insert(1000368, "1".into()); // 7%
    p.unit_prices.insert(1000336, "1000".into()); // 10%
    let cheap = math(&c, &r);
    assert_eq!(totals(&cheap), (z(100) / z(7), z(100) / z(7)));
    r.optimization.as_mut().unwrap().objective = OptimizationObjective::Attempts;
    let fast = math(&c, &r);
    assert_eq!(totals(&fast), (z(10000), z(10)));
    r.optimization.as_mut().unwrap().overrides =
        vec![lock(RefinementPhase::Refinement, 14, "refine", 1000368)];
    assert_eq!(totals(&math(&c, &r)), totals(&cheap));
    // Same one-state strategy, same legal action, different constraints.
    r.optimization.as_mut().unwrap().overrides.clear();
    sign(&mut r, fast);
    r.optimization.as_mut().unwrap().overrides.push(lock(
        RefinementPhase::Refinement,
        14,
        "refine",
        1000336,
    ));
    reject(&c, &r, "invalidOptimizationStrategy");
}

#[test]
fn locks_reoptimize_other_states_and_keep_the_full_editor_inventory() {
    use RefinementPhase::{Acquisition, Refinement};
    let c = RefinementCatalog::read(DATA).unwrap();
    let mut r = armor(&c, 0, 1);
    let p = r.optimization.as_mut().unwrap();
    p.unit_prices.insert(6241, "1".into());
    p.unit_prices.insert(6233, "100".into());
    p.unit_prices.insert(6635, "1000".into());
    let all = serde_json::to_value(c.minimum_candidates(&r).unwrap()).unwrap();
    // Cheap +7 ticket. On drop, go back to +7 and retry the 40% ore.
    // V7 = 1 + 3/5 * (1 + V7) = 4, plus one initial ticket.
    let q = math(&c, &r);
    assert_eq!(totals(&q), (z(5), z(5)));
    let recovery = |q: &RefinementResult| {
        q.optimization
            .as_ref()
            .unwrap()
            .strategy
            .iter()
            .find(|s| s.phase == Refinement && s.from.refine == 6)
            .unwrap()
            .item_id
    };
    assert_eq!(recovery(&q), Some(6234));
    // Lock only the recovery action at +6. A drop from +7 now costs
    // 1 + 3/5 * 100 = 61 after acquisition. The unlocked +7 must switch
    // from 6241 to 985 (54 after acquisition), avoiding that drop entirely.
    r.optimization.as_mut().unwrap().overrides = vec![lock(Refinement, 6, "specialRefine", 6233)];
    let locked = math(&c, &r);
    assert_eq!(recovery(&locked), Some(6233));
    assert_eq!(totals(&locked), (z(55), z(10)));
    assert_eq!(locked.actions[0].selected_item_id.as_deref(), Some("985"));
    assert!(locked.optimization.unwrap().constrained);
    assert_eq!(
        serde_json::to_value(c.minimum_candidates(&r).unwrap()).unwrap(),
        all
    );
    let p = r.optimization.as_mut().unwrap();
    // Now require the drop ore as well. The same +6 has independent
    // actions in initial acquisition and subsequent recovery.
    p.overrides.push(lock(Refinement, 7, "refine", 6241));
    p.overrides
        .push(lock(Acquisition, 6, "specialRefine", 6234));
    let q = math(&c, &r);
    assert_eq!(totals(&q), (z(62), z(13) / z(5)));
    assert_eq!(recovery(&q), Some(6233));
    sign(&mut r, q);
    let trial = replay(&c, &r, &[0, 99, 0]);
    assert_eq!(trial.attempts, "3");
    assert_eq!(trial.base_equipment_count, "1");
}

#[test]
fn invalid_conflicting_and_unreachable_locks_cannot_bypass_constraints() {
    use RefinementPhase::{Acquisition, Refinement};
    let c = RefinementCatalog::read(DATA).unwrap();
    let mut r = armor(&c, 0, 1);
    let bad = "invalidOptimizationOverride";
    for choice in [
        lock(Refinement, 7, "refine", 0),
        lock(Refinement, 7, "unknown", 985),
        lock(Acquisition, 7, "refine", 985),
        lock(Refinement, 8, "refine", 985),
    ] {
        r.optimization.as_mut().unwrap().overrides = vec![choice];
        reject(&c, &r, bad);
    }
    r.optimization.as_mut().unwrap().overrides = vec![
        lock(Refinement, 7, "refine", 985),
        lock(Refinement, 7, "refineBlessed", 985),
    ];
    reject(&c, &r, "duplicateOptimizationOverride");
    r.optimization.as_mut().unwrap().overrides = vec![
        lock(Acquisition, 0, "specialRefine", 6234),
        lock(Acquisition, 6, "refine", 985),
    ];
    reject(&c, &r, "unreachableOptimizationOverride");
    let p = r.optimization.as_mut().unwrap();
    p.overrides = vec![lock(Refinement, 7, "refine", 985)];
    p.forbid_break = true;
    reject(&c, &r, bad);
    let p = r.optimization.as_mut().unwrap();
    p.forbid_break = false;
    p.excluded_items.insert(985);
    reject(&c, &r, bad);
    let mut special = request(&c, "weapon5", 12, 14);
    special.equipment_id = Some("550152".into());
    let p = special.optimization.as_mut().unwrap();
    p.overrides = vec![lock(Acquisition, 10, "specialRefine", 103308)];
    p.excluded_items.insert(1001556);
    reject(&c, &special, bad);
}

#[test]
fn signed_replay_binds_objective_and_even_redundant_locks() {
    use RefinementPhase::{Acquisition, Refinement};
    let c = RefinementCatalog::read(DATA).unwrap();
    let mut r = armor(&c, 0, 1);
    let p = r.optimization.as_mut().unwrap();
    p.objective = OptimizationObjective::Attempts;
    p.overrides = vec![
        lock(Acquisition, 0, "specialRefine", 6234),
        lock(Refinement, 7, "refine", 985),
    ];
    let quote = math(&c, &r);
    assert_eq!(totals(&quote), (z(55), z(10)));
    sign(&mut r, quote);
    r.optimization.as_mut().unwrap().overrides.reverse();
    let trial = replay(&c, &r, &[0, 99, 0, 0]);
    let opt = trial.optimization.unwrap();
    assert!(opt.constrained && opt.expected_attempts.is_none());
    assert_eq!(opt.objective, OptimizationObjective::Attempts);
    assert_eq!(trial.attempts, "4");
    let invalid = "invalidOptimizationStrategy";
    r.optimization.as_mut().unwrap().objective = OptimizationObjective::Cost;
    reject(&c, &r, invalid);
    let p = r.optimization.as_mut().unwrap();
    p.objective = OptimizationObjective::Attempts;
    p.overrides.remove(0); // signed choice still legal, but no longer locked
    reject(&c, &r, invalid);
    let p = r.optimization.as_mut().unwrap();
    p.overrides.push(lock(Refinement, 7, "refine", 985));
    p.strategy.as_mut().unwrap()[0].receipt.as_mut().unwrap()[0] ^= 1;
    reject(&c, &r, invalid);
    r.method = RefineMethod::Mathematical;
    reject(&c, &r, invalid);
}

#[test]
fn shortest_counts_one_action_per_voucher_including_the_initial_checkpoint() {
    let c = RefinementCatalog::read(DATA).unwrap();
    let mut r = armor(&c, 0, 1);
    let cheap = math(&c, &r);
    assert_eq!(totals(&cheap), (z(55), z(10)));
    r.optimization.as_mut().unwrap().objective = OptimizationObjective::Attempts;
    let fast = math(&c, &r);
    // The initial +7 checkpoint cannot be skipped with a direct +8 ticket.
    assert_eq!(totals(&fast), (z(1_000_001), z(2)));
    assert_eq!(fast.actions[0].special_item_id.as_deref(), Some("6233"));
    sign(&mut r, fast);
    assert_eq!(replay(&c, &r, &[0, 0]).attempts, "2");
}

#[test]
fn shortest_replays_grade_retries_and_reacquires_a14_after_destruction() {
    let c = RefinementCatalog::read(DATA).unwrap();
    let mut r = request(&c, "weapon5", 14, 15);
    r.initial_grade = 4;
    r.goal_grade = 4;
    let p = r.optimization.as_mut().unwrap();
    p.objective = OptimizationObjective::Attempts;
    p.forbid_break = true;
    p.overrides = vec![
        lock(RefinementPhase::Acquisition, 9, "grade", 1000325),
        StrategyOverride {
            from: EnhancementState {
                grade: 1,
                refine: 10,
            },
            ..lock(RefinementPhase::Acquisition, 10, "grade", 1000326)
        },
    ];
    let q = math(&c, &r);
    let a = q.acquisition.as_ref().unwrap();
    // A+14 has a 10% best chance. Its nine expected rebuilds must
    // include all four grade transitions and the new +0 starts.
    assert_eq!(amounts(&a.rebuilds), z(9));
    assert_eq!(
        amounts(&a.replacements.attempts),
        z(9) * amounts(&a.first.attempts)
    );
    assert_eq!(totals(&q).1, z(10) * (amounts(&a.first.attempts) + z(1)));
    sign(&mut r, q);
    // 9+10+11+11 refinements, four grades, then +14 = 59 actions per
    // acquisition. Fail N+9 grade once in the first run, then break A+14.
    let mut rolls = vec![0; 60 + 1 + 59 + 1];
    rolls[9] = 99;
    rolls[60] = 99;
    let t = replay(&c, &r, &rolls);
    assert_eq!(t.attempts, "121");
    let a = t.acquisition.unwrap();
    assert_eq!(amounts(&a.first.attempts), z(60));
    assert_eq!(amounts(&a.replacements.attempts), z(59));
    assert_eq!(amounts(&a.refinement.attempts), z(2));
    assert_eq!(
        units(&a.first, 1000325),
        z(2) * units(&a.replacements, 1000325)
    );
}

#[test]
fn without_blessings_tickets_or_hammers_shortest_prefers_recovery_to_rebuilding() {
    let c = RefinementCatalog::read(DATA).unwrap();
    // Shadow armor requires +4 as its checkpoint. Automatic acquisition
    // still starts from +0, so the two full graphs have the same optimum.
    for (profile, checkpoint) in [("armor1", 7), ("shadowArmor", 4)] {
        let mut r = request(&c, profile, checkpoint, 8);
        let item_at = |q: &RefinementResult, level| {
            q.actions
                .iter()
                .find(|s| s.from.refine == level)
                .unwrap()
                .selected_item_id
                .clone()
        };
        let p = r.optimization.as_mut().unwrap();
        p.excluded_items = [6635, 6233, 6234, 6235, 6457, 23436].into_iter().collect();
        p.unit_prices.insert(985, "1".into());
        p.unit_prices.insert(7619, "1000".into());
        p.unit_prices.insert(6241, "10000".into());
        let candidates = c.minimum_candidates(&r).unwrap();
        assert_eq!(
            candidates.material_ids,
            [985, 7619, 6241].into_iter().collect()
        );
        // With a free bare item the cost optimum always uses regular ore.
        // The first four attempts succeed. Each following miss starts at +0.
        let regular = [60, 40, 40, 20]
            .into_iter()
            .fold(z(4), |v, p| (v + z(1)) * z(100) / z(p));
        let cheap = math(&c, &r);
        assert_eq!(totals(&cheap), (regular.clone(), regular));
        assert_eq!(item_at(&cheap, 7).as_deref(), Some("985"));

        // Fastest: enriched to +7. Both enriched and high-density have
        // p=40% at +7, but only the latter drops to +6 on failure.
        // Recovering +6 costs one try plus a 30% chance of rebuilding +7.
        let to_seven = [90, 70, 70]
            .into_iter()
            .fold(z(4), |v, p| (v + z(1)) * z(100) / z(p));
        let recovery = z(1) + z(3) * &to_seven / z(10);
        let fast_steps = &to_seven + (z(1) + z(3) * recovery / z(5)) * z(5) / z(2);
        r.optimization.as_mut().unwrap().objective = OptimizationObjective::Attempts;
        let fast = math(&c, &r);
        assert_eq!(totals(&fast).1, fast_steps);
        assert_eq!(item_at(&fast, 7).as_deref(), Some("6241"));
        assert_eq!(item_at(&fast, 6).as_deref(), Some("7619"));

        // Excluding the drop ore leaves the equally accurate break ore.
        r.optimization.as_mut().unwrap().excluded_items.insert(6241);
        let forced_break = math(&c, &r);
        assert_eq!(totals(&forced_break).1, (to_seven + z(1)) * z(5) / z(2));
        assert_eq!(item_at(&forced_break, 7).as_deref(), Some("7619"));
    }
}

#[test]
fn advanced_high_stage_blessings_follow_only_the_no_break_constraint() {
    let c = RefinementCatalog::read(DATA).unwrap();
    for (profile, ore, low) in [("armor2", 1000335, 1000370), ("weapon5", 1000336, 1000368)] {
        for level in 10..14 {
            let mut r = request(&c, profile, level, level + 1);
            let p = r.optimization.as_mut().unwrap();
            p.base_mode = BaseMode::Manual;
            p.unit_prices.insert(ore, "10".into());
            p.unit_prices.insert(low, "20".into());
            p.unit_prices.insert(6635, "1000000".into());
            let candidates = c.minimum_candidates(&r).unwrap();
            let choices: Vec<_> = candidates
                .actions
                .iter()
                .filter(|a| a.phase == RefinementPhase::Refinement && a.from.refine == level)
                .collect();
            for item in [ore, low] {
                assert!(choices.iter().any(|a| a.item_id == item
                    && a.method == "refine"
                    && a.outcomes.iter().any(|o| o.destroyed)));
                assert!(choices.iter().any(|a| a.item_id == item
                    && a.method == "refineBlessed"
                    && a.outcomes.iter().all(|o| !o.destroyed)));
            }
            r.optimization.as_mut().unwrap().overrides =
                vec![lock(RefinementPhase::Refinement, level, "refine", ore)];
            let q = math(&c, &r);
            assert_eq!(q.actions[0].failure, Failure::Replace);
            // Explicitly signed unprotected action: one failure destroys
            // the base; then the newly purchased base succeeds.
            sign(&mut r, q);
            let trial = replay(&c, &r, &[99, 0]);
            assert_eq!(amounts(&trial.acquisition.unwrap().rebuilds), z(1));
            r.method = RefineMethod::Mathematical;
            let p = r.optimization.as_mut().unwrap();
            p.strategy = None;
            p.forbid_break = true;
            reject(&c, &r, "invalidOptimizationOverride");
            r.optimization.as_mut().unwrap().overrides.clear();
            let protected = c.minimum_candidates(&r).unwrap();
            assert!(protected
                .actions
                .iter()
                .all(|a| a.outcomes.iter().all(|o| !o.destroyed)));
            assert!(protected.actions.iter().all(|a| a.method != "refine"));
            r.optimization.as_mut().unwrap().excluded_items.insert(6635);
            assert_eq!(c.minimum_candidates(&r).unwrap_err(), "noBreakPath");
            r.optimization.as_mut().unwrap().forbid_break = false;
            assert_eq!(math(&c, &r).actions[0].method, "refine");
        }
    }
}
