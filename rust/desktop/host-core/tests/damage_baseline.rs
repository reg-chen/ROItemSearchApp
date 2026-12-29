use ro_core::core::io::runtime_catalog::RuntimeCatalog;
use ro_host_core::{
    analysis::Source,
    damage_baseline,
    persistence::{Persistence, PersistenceCatalogs},
};
use std::{path::Path, sync::Arc};

#[test]
fn immutable_frozen_and_synchronized_benchmark_use_actual_core() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data");
    let runtime = Arc::new(RuntimeCatalog::load_with_embedded_profiles(&data).unwrap());
    let mut host = Persistence::new(Some(
        PersistenceCatalogs::load_embedded_jobs(&data).unwrap(),
    ));
    host.replace_runtime(Some(runtime.clone()));
    let session = host
        .open_project(&root.join("rust/fixtures/real_builds/case-001.json"), None)
        .unwrap();
    let path = std::env::temp_dir().join(format!(
        "ro-comparison-benchmark-{}.json",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&path);
    let mut baseline_draft = session.draft.clone();
    for id in [
        "custom:a754ffd78b155e0195dd0e08016766c4",
        "custom:15414a5970ce582d87b4b9b47e6b3e4e",
    ] {
        if !baseline_draft.selected_buffs.contains(&id.to_owned()) {
            baseline_draft.selected_buffs.push(id.to_owned());
        }
    }
    let source = |draft| Source {
        native_id: Some(session.id.clone()),
        draft,
    };
    let frozen = damage_baseline::save(
        &host,
        &runtime.skill_rules,
        &path,
        source(baseline_draft.clone()),
    )
    .unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(frozen["calculation"]["damage"]["skillId"], "14");
    assert_eq!(frozen["syncAvailable"], true);
    let mut current = baseline_draft.clone();
    current.attack_skill = Some("19".into());
    current.attack_level = Some(5);
    let fixed = damage_baseline::compare_frozen(
        &host,
        &runtime.skill_rules,
        &path,
        source(current.clone()),
    )
    .unwrap();
    assert_eq!(fixed["baseline"]["damage"]["skillId"], "14");
    assert_eq!(fixed["current"]["damage"]["skillId"], "19");
    let old: i128 = frozen["calculation"]["damage"]["totalMax"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let new: i128 = fixed["current"]["damage"]["totalMax"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(
        fixed["worksheet"]["totalMax"]["delta"]["absolute"],
        (new - old).to_string()
    );
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    let pair = damage_baseline::compare_synced(
        &host,
        &runtime.skill_rules,
        &path,
        source(current.clone()),
    )
    .unwrap();
    assert_eq!(pair["baseline"]["damage"]["skillId"], "19");
    assert_eq!(pair["current"]["damage"]["skillId"], "19");
    assert_eq!(pair["baseline"]["damage"]["level"], 5);
    assert_eq!(pair["current"]["damage"]["level"], 5);
    assert_eq!(pair["worksheet"]["totalMax"]["delta"]["absolute"], "0");
    assert!(pair["typedComparison"]["damage"].is_array());
    assert_eq!(
        pair["baseline"]["damage"]["totalMax"],
        pair["current"]["damage"]["totalMax"]
    );
    // A real changed piece (headgear has +12) must affect only the live build.
    let changed = current
        .equipment
        .values_mut()
        .find(|p| p.refine > 0 && p.item_id.is_some())
        .unwrap();
    changed.refine = 0;
    let changed_pair =
        damage_baseline::compare_synced(&host, &runtime.skill_rules, &path, source(current))
            .unwrap();
    assert_eq!(
        changed_pair["baseline"]["damage"]["totalMax"],
        pair["baseline"]["damage"]["totalMax"]
    );
    assert_ne!(
        changed_pair["current"]["damage"]["totalMax"],
        pair["current"]["damage"]["totalMax"]
    );
    assert_eq!(damage_baseline::restore(&path).unwrap().unwrap(), frozen);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(
        host.calculation_snapshot(&session.id)
            .unwrap()
            .details
            .attack_level,
        session.draft.attack_level
    );
    std::fs::remove_file(path).unwrap();
}
