use ro_core::core::tools::refinement_budget::{RefineMethod, RefineRequest, RefinementCatalog};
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
        let mut request: RefineRequest = serde_json::from_str(&line.unwrap()).unwrap();
        if std::env::args().nth(1).as_deref() == Some("--roundtrip") {
            let resolve = |code: &str| code.strip_prefix("npc-id:")?.parse().ok();
            let math = match catalog.calculate(
                &request,
                resolve,
                |id| id.to_string(),
                |_| panic!("RNG in math"),
                || false,
            ) {
                Ok(math) => math,
                Err(error) => {
                    println!("{}", json!({"error": error}));
                    continue;
                }
            };
            request.method = RefineMethod::Simulation;
            request.optimization.as_mut().unwrap().strategy =
                Some(math.optimization.as_ref().unwrap().strategy.clone());
            let mut draws = 0;
            let simulation = catalog
                .calculate(
                    &request,
                    resolve,
                    |id| id.to_string(),
                    |range| {
                        let n = draws;
                        draws += 1;
                        Ok(if n == 1 { range - 1 } else { 0 })
                    },
                    || false,
                )
                .unwrap();
            println!("{}", json!({"math": math, "simulation": simulation}));
            continue;
        }
        let rules = catalog.minimum_rules(&request);
        let candidates = catalog.minimum_candidates(&request);
        let result: Value = json!({
            "rules": rules.map(|r| json!(r)).unwrap_or_else(|e|json!({"error":e})),
            "candidates": candidates.map(|r| json!(r)).unwrap_or_else(|e|json!({"error":e}))
        });
        println!("{}", result);
    }
}
