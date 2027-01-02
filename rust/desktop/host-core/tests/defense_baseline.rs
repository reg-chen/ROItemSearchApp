use ro_core::core::io::runtime_catalog::RuntimeCatalog;
use ro_host_core::{
    analysis::Source,
    damage_baseline, defense_baseline,
    persistence::{Persistence, PersistenceCatalogs},
};
use std::{path::Path, sync::Arc};

#[test]
fn defense_benchmark_is_independent_and_frozen_without_an_attack_skill() {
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
    let damage_path = std::env::temp_dir().join(format!(
        "ro-defense-test-damage-{}.json",
        std::process::id()
    ));
    let defense_path = std::env::temp_dir().join(format!(
        "ro-defense-test-defense-{}.json",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&damage_path);
    let _ = std::fs::remove_file(&defense_path);
    assert!(defense_baseline::restore(&defense_path).unwrap().is_none());
    let source = |draft| Source {
        native_id: Some(session.id.clone()),
        draft,
    };
    let damage = damage_baseline::save(
        &host,
        &runtime.skill_rules,
        &damage_path,
        source(session.draft.clone()),
    )
    .unwrap();
    let damage_bytes = std::fs::read(&damage_path).unwrap();
    let mut draft = session.draft.clone();
    draft.attack_skill = None;
    draft.attack_level = None;
    let saved = defense_baseline::save(
        &host,
        &runtime.skill_rules,
        &defense_path,
        source(draft.clone()),
    )
    .unwrap();
    let defense_bytes = std::fs::read(&defense_path).unwrap();
    assert!(saved["calculation"].get("damage").is_none());
    assert!(saved["calculation"]["defense"]["full_magic_multiplier"].is_number());
    assert_eq!(
        defense_baseline::restore(&defense_path).unwrap().unwrap(),
        saved
    );
    let unchanged = defense_baseline::compare(
        &host,
        &runtime.skill_rules,
        &defense_path,
        source(draft.clone()),
    )
    .unwrap();
    assert_eq!(
        unchanged["worksheet"]["front_def"]["delta"]["absolute"],
        "0"
    );
    assert_eq!(
        unchanged["worksheet"]["full_magic_multiplier"]["delta"]["absolute"],
        0.0
    );
    *draft.stats.get_mut("VIT").unwrap() -= 10;
    let mut project = host.resolve_draft(Some(&session.id), &draft).unwrap();
    project.details.formula_override = None;
    let core = runtime
        .calculate_project_with_skills(&project, None, &runtime.skill_rules, &[], false)
        .unwrap()
        .defense
        .unwrap();
    let compared =
        defense_baseline::compare(&host, &runtime.skill_rules, &defense_path, source(draft))
            .unwrap();
    assert_eq!(compared["baseline"], saved["calculation"]);
    assert_eq!(
        compared["current"]["defense"]["front_def"],
        core.front_def.to_string()
    );
    let before: i64 = saved["calculation"]["defense"]["front_def"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert_ne!(core.front_def, before);
    assert_eq!(
        compared["worksheet"]["front_def"]["delta"]["absolute"],
        (i128::from(core.front_def) - i128::from(before)).to_string()
    );
    assert_eq!(std::fs::read(&defense_path).unwrap(), defense_bytes);
    assert_eq!(std::fs::read(&damage_path).unwrap(), damage_bytes);
    assert_eq!(
        damage_baseline::restore(&damage_path).unwrap().unwrap(),
        damage
    );
    // The benchmark does not mutate saved skills, current project or buffs.
    assert_eq!(
        host.calculation_snapshot(&session.id)
            .unwrap()
            .details
            .attack_level,
        session.draft.attack_level
    );
    // Energy Coat belongs to the same evaluated profile in live and saved
    // comparisons; lowering SP changes only the actual Core tier.
    let mut coat_draft = session.draft.clone();
    coat_draft.selected_buffs = vec![String::from(runtime.buffs.restore_status_ids(&[31])[0])];
    coat_draft.sp_percent = 80;
    let coat_saved = defense_baseline::save(
        &host,
        &runtime.skill_rules,
        &defense_path,
        source(coat_draft.clone()),
    )
    .unwrap();
    assert_eq!(coat_saved["version"], 2);
    assert_eq!(
        coat_saved["calculation"]["energyCoat"]["reduction_percent"],
        24
    );
    assert_eq!(
        defense_baseline::restore(&defense_path).unwrap().unwrap(),
        coat_saved
    );
    coat_draft.sp_percent = 60;
    let coat_live = ro_host_core::status_projection::project_live(
        &host,
        Some(&session.id),
        &coat_draft,
        &runtime.skill_rules,
    )
    .unwrap();
    let coat_pair = defense_baseline::compare(
        &host,
        &runtime.skill_rules,
        &defense_path,
        source(coat_draft.clone()),
    )
    .unwrap();
    assert_eq!(
        coat_pair["current"]["energyCoat"],
        serde_json::to_value(coat_live.calculation.energy_coat).unwrap()
    );
    assert_eq!(coat_pair["current"]["energyCoat"]["reduction_percent"], 18);
    assert_eq!(
        coat_pair["worksheet"]["energy_coat_reduction_percent"]["delta"]["absolute"],
        -6.0
    );
    coat_draft.sp_percent = 0;
    let zero = defense_baseline::compare(
        &host,
        &runtime.skill_rules,
        &defense_path,
        source(coat_draft),
    )
    .unwrap();
    assert!(zero["current"]["energyCoat"].is_null());
    assert_eq!(
        zero["worksheet"]["energy_coat_reduction_percent"]["delta"]["absolute"],
        -24.0
    );
    std::fs::remove_file(defense_path).unwrap();
    std::fs::remove_file(damage_path).unwrap();
}
