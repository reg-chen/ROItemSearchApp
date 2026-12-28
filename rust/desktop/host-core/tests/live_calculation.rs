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
    assert_eq!(view.calculation.defense, core.defense.ok());
    assert_eq!(
        view.calculation.pools.unwrap().hp_max,
        core.calculation.character.status.hp.maximum.to_string()
    );
    assert_eq!(view.complete, core.complete());
    assert!(view.effects.is_some());
    // A valid character status/defense is still shown when skill is unavailable.
    let mut draft = session.draft.clone();
    draft.attack_skill = Some("custom:12345678901234567890123456789012".into());
    draft.attack_level = Some(1);
    draft.formula_override = None;
    let unavailable = project_live(&p, Some(&session.id), &draft, rules).unwrap();
    assert!(unavailable.calculation.damage.is_none());
    assert!(unavailable.calculation.damage_error.is_some());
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
    assert!(
        view.calculation.damage.is_none()
            && view.calculation.defense.is_none()
            && view.effects.is_none()
    );
}
