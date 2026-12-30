use ro_host_core::{
    persistence::Persistence, startup::LoadedData, status_projection::project_live,
};
use std::path::Path;

#[test]
fn live_draft_projects_same_core_result_with_native_preservation() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let overlay_path =
        std::env::temp_dir().join(format!("ro-live-calc-{}.json", std::process::id()));
    assert!(!overlay_path.exists());
    let loaded = LoadedData::load(&root.join("data"), overlay_path).unwrap();
    let rules = loaded.skills.rules();
    let mut p = Persistence::new(loaded.persistence_catalogs);
    p.replace_runtime(Some(loaded.runtime));
    let path = root.join("rust/fixtures/real_builds/case-001.json");
    let bytes = std::fs::read(&path).unwrap();
    let session = p.open_project(&path, None).unwrap();
    let core = p
        .calculate_draft(Some(&session.id), &session.draft, None, rules, true)
        .unwrap();
    let view = project_live(&p, Some(&session.id), &session.draft, rules).unwrap();
    let actual = view.calculation.damage.as_ref().unwrap();
    let expected = &core.calculation.skills[0];
    assert_eq!(actual.total_max, expected.damage.total_damage.to_string());
    assert_eq!(
        actual.total_min,
        expected.damage.total_damage_min.to_string()
    );
    assert_eq!(actual.segments.len(), expected.damage.display_indices.len());
    assert_eq!(actual.attack.matkf, expected.attack.matkf.to_string());
    assert_eq!(
        actual.attack.magic_max,
        expected.attack.magic_max.to_string()
    );
    assert_eq!(
        actual.attack.weapon_matk,
        expected.inputs.right.matk.to_string()
    );
    assert_eq!(actual.attack.defense, expected.attack.defense);
    assert!(
        (actual.attack.ignore_magic_class_def + actual.attack.ignore_magic_race_def
            - expected.attack.defense.mdef_reduction)
            .abs()
            < 1e-8
    );
    assert!(
        (actual.attack.ignore_physical_class_def + actual.attack.ignore_physical_race_def
            - expected.attack.defense.def_reduction)
            .abs()
            < 1e-8
    );
    assert_eq!(actual.attack.target.mdef, expected.inputs.target.mdef);
    assert!(actual
        .skill_name
        .as_ref()
        .is_some_and(|name| !name.is_empty()));
    assert_eq!(
        actual.segments[0].steps,
        expected.damage.raw_segments[expected.damage.display_indices[0]].steps
    );
    assert_eq!(
        view.calculation.defense,
        core.defense
            .ok()
            .map(ro_host_core::defense_projection::DefenseView::from)
    );
    assert_eq!(
        view.calculation.pools.unwrap().hp_max,
        core.calculation.character.status.hp.maximum.to_string()
    );
    assert_eq!(view.complete, core.complete());
    assert_eq!(view.issues, core.issues());
    assert!(view.effects.is_some());
    // A valid character status/defense is still shown when skill is unavailable.
    let mut draft = session.draft.clone();
    draft.attack_skill = Some("custom:12345678901234567890123456789012".into());
    draft.attack_level = Some(1);
    draft.formula_override = None;
    let unavailable = project_live(&p, Some(&session.id), &draft, rules).unwrap();
    assert!(unavailable.calculation.damage.is_none());
    assert!(unavailable.calculation.damage_error.is_some());
    assert!(!unavailable.complete);
    assert!(unavailable
        .issues
        .iter()
        .any(|issue| issue.blocks_completion()
            && issue.location.skill_id.as_deref() == draft.attack_skill.as_deref()));
    assert!(
        unavailable.calculation.defense.is_some(),
        "{:?}",
        unavailable.warnings
    );
    // A created custom damage rule is an editor selection, not a learned
    // skill. It is executed by the same immutable compiled rules snapshot.
    let custom_id = ro_core::SkillId(ro_core::Id::Custom(0x12345678901234567890123456789012));
    let mut spec = rules.get(&expected.id).unwrap().spec().clone();
    spec.formula = "100".into();
    spec.hits = "1".into();
    spec.special_formula = None;
    spec.critical_formula = None;
    spec.combo = None;
    let overlay = rules.with_rule(custom_id.clone(), spec).unwrap();
    let custom_view = project_live(&p, Some(&session.id), &draft, &overlay).unwrap();
    assert!(
        custom_view.calculation.damage.is_some(),
        "{:?}",
        custom_view.calculation.damage_error
    );
    // Unrelated skill and original session still evaluate the same.
    let unchanged = project_live(&p, Some(&session.id), &session.draft, &overlay).unwrap();
    assert_eq!(
        unchanged.calculation.damage.unwrap().total_max,
        expected.damage.total_damage.to_string()
    );
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    // The desktop may replace data or mutate skill rules as a calculation is
    // in flight. Captured runtime, resolved native project and compiled rules
    // remain paired and valid, independent of the current persistence state.
    let snapshot = p.runtime_snapshot().unwrap();
    let native = p.resolve_draft(Some(&session.id), &session.draft);
    let mut skill_store = std::sync::Arc::new(loaded.skills.clone());
    let old_skills = skill_store.clone();
    let skill_id = session.draft.attack_skill.as_deref().unwrap();
    std::sync::Arc::make_mut(&mut skill_store)
        .remove(skill_id)
        .unwrap();
    assert_ne!(
        old_skills.rules().get(&expected.id).is_some(),
        skill_store.rules().get(&expected.id).is_some()
    );
    p.replace_runtime(None);
    assert!(p.runtime_snapshot().is_none());
    let captured = ro_host_core::status_projection::project_resolved(
        &snapshot,
        native,
        &session.draft,
        old_skills.rules(),
    )
    .unwrap();
    assert_eq!(
        captured.calculation.damage.unwrap().total_max,
        expected.damage.total_damage.to_string()
    );
    std::fs::remove_file(
        std::env::temp_dir().join(format!("ro-live-calc-{}.json", std::process::id())),
    )
    .unwrap();
}

#[test]
fn rejected_draft_never_presents_partial_calculation_as_complete() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let loaded = LoadedData::load(
        &root.join("data"),
        std::env::temp_dir().join(format!("ro-live-rejection-{}.json", std::process::id())),
    )
    .unwrap();
    let mut p = Persistence::new(loaded.persistence_catalogs);
    p.replace_runtime(Some(loaded.runtime));
    let view = project_live(&p, None, &Default::default(), loaded.skills.rules()).unwrap();
    assert!(!view.complete);
    assert!(view.issues.iter().any(|issue| issue.blocks_completion()));
    assert!(
        view.calculation.damage.is_none()
            && view.calculation.defense.is_none()
            && view.effects.is_none()
    );
}

#[test]
fn legacy_trigger_codes_and_unnumbered_buffs_roundtrip_as_ids() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let dir = std::env::temp_dir().join(format!("ro-legacy-trigger-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let loaded = LoadedData::load(&root.join("data"), dir.join("overlay.json")).unwrap();
    let runtime = loaded.runtime.clone();
    let mut p = Persistence::new(loaded.persistence_catalogs);
    p.replace_runtime(Some(loaded.runtime));
    let mut source: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("rust/fixtures/real_builds/case-001.json")).unwrap(),
    )
    .unwrap();
    source["_roitemsearch_combat"]["skill_trigger_codes"] = serde_json::json!(["NV_HELPANGEL"]);
    source["_roitemsearch_combat"]["unnumbered_buffs"] = serde_json::json!(["追跡狀態"]);
    let original = dir.join("legacy.json");
    let bytes = serde_json::to_vec(&source).unwrap();
    std::fs::write(&original, &bytes).unwrap();
    let session = p.open_project(&original, None).unwrap();
    let native = p.calculation_snapshot(&session.id).unwrap().clone();
    let buff = runtime
        .buffs
        .displays()
        .find(|b| b.label == "追跡狀態")
        .unwrap()
        .id;
    assert_eq!(native.details.dynamic_skills, vec![5076]);
    assert!(native.details.selected_buffs.contains(&buff));
    assert!(!native.combat.contains_key("skill_trigger_codes"));
    assert!(!native.combat.contains_key("unnumbered_buffs"));
    // Mapping is not the same as authorization: an unavailable dynamic trigger
    // is still checked by the existing Core equipment rule at calculation.
    let saved = dir.join("v3.json");
    p.save_project(&saved, Some(&session.id), &session.draft, None)
        .unwrap();
    let reopened = p.open_project(&saved, None).unwrap();
    assert_eq!(session.draft.dynamic_skills, reopened.draft.dynamic_skills);
    assert_eq!(session.draft.selected_buffs, reopened.draft.selected_buffs);
    assert_eq!(std::fs::read(&original).unwrap(), bytes);
    let mut invalid = native;
    invalid.combat.insert(
        "skill_trigger_codes".into(),
        serde_json::json!(["NOT_A_SKILL"]),
    );
    let before = invalid.clone();
    assert!(runtime
        .restore_legacy_selections(&mut invalid, false)
        .is_err());
    assert_eq!(invalid, before);
    std::fs::remove_dir_all(dir).unwrap();
}
