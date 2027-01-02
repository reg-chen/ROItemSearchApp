use ro_core::core::tools::refinement_budget::{RefineRequest, RefinementCatalog};
use serde_json::{json, Value};
use std::io::{self, BufRead};
fn main() {
    let catalog =
        RefinementCatalog::read(include_bytes!("../data/json/refinement_budget.json")).unwrap();
    if std::env::args().nth(1).as_deref() == Some("--blessing-ranges") {
        println!("{}", json!(catalog.options().blessing_ranges));
        return;
    }
    for line in io::stdin().lock().lines() {
        let request: RefineRequest = serde_json::from_str(&line.unwrap()).unwrap();
        let rules = catalog.minimum_rules(&request);
        let candidates = catalog.minimum_candidates(&request);
        let result: Value = json!({
            "rules": rules.map(|r| json!(r)).unwrap_or_else(|e|json!({"error":e})),
            "candidates": candidates.map(|r| json!(r)).unwrap_or_else(|e|json!({"error":e}))
        });
        println!("{}", result);
    }
}
