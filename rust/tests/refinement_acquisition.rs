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

#[test]
fn edited_minimum_policy_is_recosted_and_receipt_binds_the_lock() {
    let c = RefinementCatalog::read(DATA).unwrap();
    let mut r = armor(&c, 0, 5);
    let baseline = math(&c, &r);
    assert_eq!(
        cost(&baseline.acquisition.as_ref().unwrap().total_cost),
        z(75)
    );
    let mut chosen = baseline
        .optimization
        .as_ref()
        .unwrap()
        .strategy
        .iter()
        .find(|s| s.phase == RefinementPhase::Refinement && s.from.refine == 7)
        .unwrap()
        .clone();
    assert_eq!(chosen.method, "refine");
    chosen.method = "refineBlessed".into();
    chosen.receipt = None;
    r.optimization.as_mut().unwrap().overrides = vec![chosen.clone()];
    let edited = math(&c, &r);
    assert_eq!(
        cost(&edited.acquisition.as_ref().unwrap().total_cost),
        z(80)
    );
    assert!(edited.optimization.as_ref().unwrap().constrained);
    assert_eq!(
        edited
            .optimization
            .as_ref()
            .unwrap()
            .strategy
            .iter()
            .find(|s| s.phase == chosen.phase && s.from == chosen.from)
            .unwrap()
            .method,
        "refineBlessed"
    );
    sign(&mut r, edited);
    let sim = replay(&c, &r, &[0, 99, 0]);
    assert_eq!(amounts(&sim.acquisition.as_ref().unwrap().rebuilds), z(0));
    r.optimization.as_mut().unwrap().overrides.clear();
    assert!(c
        .calculate(
            &r,
            resolve,
            |id| id.to_string(),
            |_| panic!("RNG before receipt validation"),
            || false
        )
        .is_err());
    r.method = RefineMethod::Mathematical;
    let prices = r.optimization.as_mut().unwrap();
    prices.strategy = None;
    prices.overrides = vec![chosen.clone()];
    prices.excluded_items.insert(6635);
    assert_eq!(
        c.calculate(
            &r,
            resolve,
            |id| id.to_string(),
            |_| panic!("RNG in math"),
            || false
        )
        .unwrap_err(),
        "invalidOptimizationOverride"
    );
}
