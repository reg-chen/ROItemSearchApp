#[path = "../../../tests/support/ruleset_fixture.rs"]
mod ruleset_fixture;

use ro_core::{core::io::catalog_search::SearchRequest, core::tools::QueryKind};
use ro_host_core::{
    persistence::Persistence,
    startup::{portable_data_dir, LoadedData},
};
use std::{
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

struct Temp(std::path::PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn packaged_portable_data_drives_real_native_services() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let temp = Temp(std::env::temp_dir().join(format!(
            "ro-portable-startup-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        )));
    fs::create_dir(&temp.0).unwrap();
    let exe = temp.0.join("ROItemSearchApp.exe");
    assert!(portable_data_dir(&exe).unwrap().is_none());
    assert!(portable_data_dir(Path::new("relative.exe")).is_err());
    fs::write(temp.0.join("data"), b"not folder").unwrap();
    assert!(portable_data_dir(&exe).is_err());
    fs::remove_file(temp.0.join("data")).unwrap();
    let data = temp.0.join("data");
    fs::create_dir(&data).unwrap();
    for name in include_str!("../../../data/official-inputs.txt")
        .lines()
        .filter(|s| !s.is_empty())
    {
        fs::copy(root.join("data").join(name), data.join(name)).unwrap();
    }
    assert!(LoadedData::load_portable(&data, temp.0.join("skill-rules.json")).is_err());
    let profiles = data.join("ruleset");
    ruleset_fixture::copy_packaged_ruleset(&root.join("rust/data"), &profiles);
    assert!(!profiles.join("json/compiled").exists());
    let placement = profiles.join("json/placement_profiles.json");
    let original = fs::read(&placement).unwrap();
    fs::write(&placement, b"{}").unwrap();
    assert!(
        LoadedData::load_portable(&data, temp.0.join("skill-rules.json"))
            .err()
            .unwrap()
            .contains("SHA256 mismatch")
    );
    fs::write(&placement, original).unwrap();
    // A selected external template is captured with the same generation,
    // rather than silently using the executable's historic template.
    let roc_template_path = data.join("default.txt");
    let mut template: serde_json::Value =
        serde_json::from_slice(&fs::read(&roc_template_path).unwrap()).unwrap();
    template["AuditPortableTemplate"] = serde_json::json!("selected");
    fs::write(&roc_template_path, serde_json::to_vec(&template).unwrap()).unwrap();
    let loaded = LoadedData::load_portable(
        &portable_data_dir(&exe).unwrap().unwrap(),
        temp.0.join("skill-rules.json"),
    )
    .unwrap();
    assert!(loaded.legacy_error.is_none());
    assert_eq!(
        loaded.runtime.roc_template().unwrap()["AuditPortableTemplate"],
        "selected"
    );
    let mut owner = ro_host_core::catalog_scope::CatalogOwner::default();
    owner.replace(
        data.clone(),
        loaded.runtime.clone(),
        temp.0.join("lapine-overlay.json"),
    );
    owner.open("query-enchant");
    let generation = owner.generation().unwrap();
    let start = std::time::Instant::now();
    let catalog = generation.acquire().unwrap();
    eprintln!("Lazy tool catalog first load: {:?}", start.elapsed());
    assert!(!catalog
        .lock()
        .unwrap()
        .targets(QueryKind::Enchant, "", false)
        .unwrap()
        .is_empty());
    let weak = std::sync::Arc::downgrade(&catalog);
    drop(catalog);
    assert!(weak.upgrade().is_some());
    owner.close("query-enchant");
    assert!(weak.upgrade().is_none());
    owner.open("query-lapine");
    let start = std::time::Instant::now();
    let reopened = generation.acquire().unwrap();
    eprintln!("Lazy tool catalog reopen: {:?}", start.elapsed());
    drop(reopened);
    owner.close("query-lapine");
    // An on-disk replacement is not read until the next catalog load.
    fs::write(&roc_template_path, b"invalid next-generation template").unwrap();
    assert!(generation.acquire().is_err());
    let runtime = loaded.runtime.clone();
    let q:SearchRequest=serde_json::from_value(serde_json::json!({"kind":"equipment","query":"491123","player":{"jobId":4255,"baseLevel":260},"slot":7,"eligibleOnly":true})).unwrap();
    let page = loaded.runtime.search(&q).unwrap();
    assert_eq!(page.rows[0].id, "491123");
    assert_eq!(page.rows[0].eligible, Some(true));
    assert!(!loaded.skills.rows().is_empty());
    let mut persistence = Persistence::new(loaded.persistence_catalogs);
    persistence.replace_runtime(Some(loaded.runtime));
    let src = root.join("rust/fixtures/real_builds/case-040.json");
    let session = persistence.open_project(&src, None).unwrap();
    let output = temp.0.join("project.json");
    let saved = persistence
        .save_project(&output, Some(&session.id), &session.draft, None)
        .unwrap();
    let reopened = persistence.open_project(&output, None).unwrap();
    assert_eq!(saved.draft, reopened.draft);
    assert!(output.is_file());
    let roc_input = root.join("rust/fixtures/real_builds/case-001.json");
    let roc_session = persistence.open_project(&roc_input, None).unwrap();
    let prepared = ro_host_core::roc_export::prepare(
        &persistence,
        Some(&roc_session.id),
        &roc_session.draft,
        &runtime.skill_rules,
    )
    .unwrap();
    let roc_output = temp.0.join("export.roc");
    prepared.write(&roc_output).unwrap();
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(fs::read_to_string(roc_output).unwrap())
        .unwrap();
    let exported: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(exported["AuditPortableTemplate"], "selected");
    assert!(reopened
        .draft
        .equipment
        .values()
        .any(|e| e.item_id.is_some()));
    #[cfg(unix)]
    {
        let link = temp.0.join("elsewhere");
        fs::create_dir(&link).unwrap();
        std::os::unix::fs::symlink(&data, link.join("data")).unwrap();
        assert!(portable_data_dir(&link.join("desktop.exe")).is_err());
    }
}
