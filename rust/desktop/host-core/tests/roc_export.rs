use ro_core::core::io::{roc, runtime_catalog::RuntimeCatalog};
use ro_host_core::{
    persistence::{Persistence, PersistenceCatalogs},
    roc_export,
};
use std::{fs, path::Path, sync::Arc};

#[test]
fn export_live_legacy_draft_matches_core_without_mutating_source() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data");
    let runtime = Arc::new(RuntimeCatalog::load_with_embedded_profiles(&data).unwrap());
    let mut host = Persistence::new(Some(
        PersistenceCatalogs::load_embedded_jobs(&data).unwrap(),
    ));
    host.replace_runtime(Some(runtime.clone()));
    let dir = std::env::temp_dir().join(format!("ro-roc-export-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("legacy.json");
    let output = dir.join("export.roc");
    let source = fs::read(root.join("rust/fixtures/real_builds/case-001.json")).unwrap();
    fs::write(&input, &source).unwrap();
    let opened = host.open_project(&input, None).unwrap();
    let rules = &runtime.skill_rules;
    let calculation = host
        .calculate_draft(Some(&opened.id), &opened.draft, None, rules, false)
        .unwrap();
    let projection = runtime.roc_projection(&calculation, 0).unwrap();
    let template = serde_json::from_str(include_str!("../../../../data/default.txt")).unwrap();
    let expected =
        roc::export(&template, &projection, runtime.roc_codes.as_ref().unwrap()).unwrap();
    let prepared = roc_export::prepare(&host, Some(&opened.id), &opened.draft, rules).unwrap();
    prepared.write(&output).unwrap();
    assert_eq!(fs::read_to_string(&output).unwrap(), expected);
    assert!(prepared.write(&input).is_err());
    assert_eq!(fs::read(&input).unwrap(), source);
    let mut missing = opened.draft.clone();
    missing.attack_skill = None;
    assert!(
        roc_export::prepare(&host, Some(&opened.id), &missing, rules)
            .err()
            .unwrap()
            .issues
            .iter()
            .any(|issue| issue.code == "missing_roc_skill")
    );
    missing.attack_skill = Some("custom:1234567890abcdef1234567890abcdef".into());
    assert!(
        roc_export::prepare(&host, Some(&opened.id), &missing, rules)
            .err()
            .unwrap()
            .issues
            .iter()
            .any(|issue| issue.code == "custom_skill_roc_unavailable"
                && issue.location.skill_id.as_deref() == missing.attack_skill.as_deref())
    );
    let mut override_draft = opened.draft.clone();
    override_draft.formula_override = Some("100".into());
    let prepared = roc_export::prepare(&host, Some(&opened.id), &override_draft, rules).unwrap();
    assert!(prepared.has_unexportable_formula);
    assert!(prepared
        .issues
        .iter()
        .any(|issue| issue.code == "roc_custom_formula_unavailable" && !issue.blocks_completion()));
    fs::remove_dir_all(dir).unwrap();
}
