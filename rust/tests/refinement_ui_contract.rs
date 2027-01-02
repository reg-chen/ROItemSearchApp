//! A cheap recovery ore must be visible before exclusions are applied;
//! the selected strategy and exact result must use the same candidates.
use ro_core::core::tools::refinement_budget::*;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn unprotected_price_inventory_includes_recovery_before_exclusions() {
    let catalog =
        RefinementCatalog::read(include_bytes!("../data/json/refinement_budget.json")).unwrap();
    let mut request: RefineRequest = serde_json::from_value(json!({
        "profileId":"weapon1","initialRefine":7,"initialGrade":0,
        "goalRefine":8,"goalGrade":0,"blessingFrom":7,
        "method":"mathematical","gradeAt":[9,10,11,11],"optimization":{}
    }))
    .unwrap();
    let full = catalog.minimum_candidates(&request).unwrap();
    assert!(full.material_ids.contains(&1010));
    assert!(full
        .actions
        .iter()
        .any(|a| a.from.refine == 6 && a.item_id == 1010));
    let opt = request.optimization.as_mut().unwrap();
    let allowed = BTreeSet::from([1010, 6240, 6635]);
    opt.excluded_items = full.material_ids.difference(&allowed).copied().collect();
    opt.unit_prices = BTreeMap::from([
        (1010, "1".into()),
        (6240, "9".into()),
        (6635, "1000".into()),
    ]);
    opt.base_price = Some("0".into());
    let calculate = |request: &RefineRequest| {
        catalog
            .calculate(
                request,
                |code| code.strip_prefix("npc-id:")?.parse().ok(),
                |id| id.to_string(),
                |_| panic!("mathematical mode must not draw RNG"),
                || false,
            )
            .unwrap()
    };
    let unprotected = calculate(&request).optimization.unwrap();
    let cost = unprotected.expected_cost.unwrap();
    assert_eq!(
        (cost.numerator.as_str(), cost.denominator.as_str()),
        ("91", "9")
    );
    assert!(unprotected
        .strategy
        .iter()
        .any(|a| a.from.refine == 6 && a.item_id == Some(1010)));
    request.optimization.as_mut().unwrap().forbid_break = true;
    let protected = calculate(&request).optimization.unwrap();
    let cost = protected.expected_cost.unwrap();
    assert_eq!(
        (cost.numerator.as_str(), cost.denominator.as_str()),
        ("10090", "9")
    );
    assert!(!protected.strategy.iter().any(|a| a.from.refine == 6));
}
