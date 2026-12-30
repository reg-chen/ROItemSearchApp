#[path = "support/ruleset_fixture.rs"]
mod ruleset_fixture;

use ro_core::core::{
    io::{catalog_search::ReferenceCategory, runtime_catalog::RuntimeCatalog},
    tools::related::RelatedRole,
};
use std::path::Path;
#[test]
fn current_pet_sources_and_reverse_relations_remain_display_only() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let profile = ruleset_fixture::TempRuleset::staged(&root.join("data"), "pet-catalog");
    let c = RuntimeCatalog::load(&root.join("../data"), &profile.0).unwrap();
    let view = serde_json::to_value(c.pet_catalog()).unwrap();
    assert!(
        view["relationWarning"].is_null(),
        "{:?}",
        view["relationWarning"]
    );
    let rows = view["pets"].as_array().unwrap();
    let relation_count = rows.iter().filter(|r| !r["category"].is_null()).count();
    println!(
        "pet catalog: {} official item IDs, {} linked relations",
        rows.len(),
        relation_count
    );
    assert_eq!(relation_count, 129);
    let references: Vec<_> = rows
        .iter()
        .flat_map(|r| {
            ["tame", "food", "accessory", "evolveFrom"]
                .into_iter()
                .map(|k| &r[k])
                .filter(|v| !v.is_null())
                .chain(r["exchangeMaterials"].as_array().into_iter().flatten())
                .chain(r["evolutionMaterials"].as_array().into_iter().flatten())
        })
        .collect();
    assert_eq!(references.len(), 448);
    assert_eq!(
        references
            .iter()
            .filter(|r| r["id"].as_str().is_some())
            .count(),
        445
    );
    for reference in references.iter().filter_map(|r| r["id"].as_str()) {
        assert!(c.items.get(reference.parse::<u64>().unwrap()).is_some());
    }

    let knight = rows.iter().find(|r| r["id"] == "9134").unwrap();
    assert_eq!(knight["evolveFrom"]["id"], "9133");
    assert_eq!(knight["evolutionMaterials"][0]["id"], "1000263");
    assert_eq!(knight["evolutionMaterials"][0]["quantity"], 200);
    assert!(c
        .pet_related_items(1000263)
        .iter()
        .any(|r| r.target_id == "9134" && r.roles.contains(&RelatedRole::PetEvolutionMaterial)));
    assert!(c
        .pet_related_items(9133)
        .iter()
        .any(|r| r.target_id == "9134" && r.roles.contains(&RelatedRole::PetEvolutionInput)));
    for id in [6116, 6117, 6118, 6758, 6759, 6760, 6761] {
        assert!(c.items.get(id).is_some());
        assert!(!c.is_reference_pet(id));
        let key = id.to_string();
        assert!(!rows.iter().any(|r| r["id"].as_str() == Some(key.as_str())));
    }
    for id in [9101, 9113] {
        assert!(c.is_reference_pet(id));
        assert!(c
            .item_reference_search(id.to_string(), 0, Some(ReferenceCategory::Pet), None, None)
            .unwrap()
            .rows
            .iter()
            .any(|r| r.id == id.to_string()));
    }
}
