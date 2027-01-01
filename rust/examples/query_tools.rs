//! Read-only CLI used by the differential oracle (also validates the public query entry).
use ro_core::core::tools::{Catalog, QueryKind};
fn main() {
    let dir = std::env::args()
        .nth(1)
        .expect("usage: query_tools <data dir>");
    let c = Catalog::load(std::path::Path::new(&dir)).expect("read query catalog");
    let mut views = serde_json::Map::new();
    for (key, kind) in [
        ("enchant", QueryKind::Enchant),
        ("lapine", QueryKind::Lapine),
        ("reform", QueryKind::Reform),
        ("rune", QueryKind::Rune),
    ] {
        let targets = c.targets(kind, "", false);
        let target = targets.first().expect("at least one target");
        let routes = c.routes(kind, &target.id, false);
        let detail = c
            .detail(
                kind,
                &target.id,
                &routes.first().expect("at least one route").id,
            )
            .unwrap();
        views.insert(
            key.into(),
            serde_json::json!({"target_count":targets.len(),"first_detail":detail}),
        );
    }
    println!(
        "{}",
        serde_json::json!({"enchant":c.enchant,"lapine":c.lapine,"reform":c.reform,"rune":c.rune,"views":views,"probabilities":c.probabilities,"option_names":c.option_names,"effect_names":c.effect_names})
    );
}
