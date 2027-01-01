use ro_core::{core::io::runtime_catalog::RuntimeCatalog, legality::Player};
use ro_host_core::{
    batch_migration::{BatchMode, BatchService, BatchStatus},
    persistence::{Persistence, PersistenceCatalogs},
};
use serde_json::{json, Value};
use std::{fs, path::Path, sync::Arc};

#[test]
fn batch_preview_cancel_and_execute_preserve_conflicts_and_changed_files() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data");
    let runtime = Arc::new(RuntimeCatalog::load_with_embedded_profiles(&data).unwrap());
    let catalog =
        PersistenceCatalogs::load(&data, &root.join("rust/data/json/legacy_job_names.json"))
            .unwrap();
    let mut host = Persistence::new(Some(catalog));
    host.replace_runtime(Some(runtime));
    let dir = std::env::temp_dir().join(format!("ro-batch-integration-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(dir.clone());
    let mut batch = BatchService::default();
    let player = Player {
        job_id: 4307,
        base_level: 261,
    };
    let projects = dir.join("projects");
    fs::create_dir(&projects).unwrap();
    let a = projects.join("a.json");
    let b = projects.join("b.json");
    let a0 = include_bytes!("../../../fixtures/real_builds/case-040.json");
    let b0 = include_bytes!("../../../fixtures/real_builds/case-054.json");
    fs::write(&a, a0).unwrap();
    fs::write(&b, b0).unwrap();
    let report = batch
        .scan(&mut host, &projects, BatchMode::Projects, player, None)
        .unwrap();
    assert_eq!(report.ready, 2, "{:?}", report.rows);
    assert_eq!(fs::read(&a).unwrap(), a0);
    assert_eq!(fs::read(&b).unwrap(), b0);
    batch.cancel(report.id);
    assert!(batch.execute(&mut host, report.id, None).is_err());
    let report = batch
        .scan(&mut host, &projects, BatchMode::Projects, player, None)
        .unwrap();
    let mut changed = b0.to_vec();
    changed.push(b'\n');
    fs::write(&b, &changed).unwrap();
    let report = batch.execute(&mut host, report.id, None).unwrap();
    assert_eq!(report.rows[0].status, BatchStatus::Converted);
    assert_eq!(report.rows[1].status, BatchStatus::Failed);
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(&a).unwrap()).unwrap()["_roitemsearch_build"]
            ["version"],
        3
    );
    assert_eq!(fs::read(&b).unwrap(), changed);
    let report = batch
        .scan(&mut host, &projects, BatchMode::Projects, player, None)
        .unwrap();
    assert_eq!(report.rows[0].status, BatchStatus::Skipped);
    batch.cancel(report.id);
    let presets = dir.join("presets");
    fs::create_dir(&presets).unwrap();
    let old = presets.join("飾品左_gear.json");
    let conflict = presets.join("飾品左_conflict.json");
    let target = presets.join("conflict.accessory_left.json");
    let equipment =
        serde_json::to_vec(&json!({"equip":"奇蹟屬性石 [1]","refine":"12","grade":"A","cards":[]}))
            .unwrap();
    fs::write(&old, &equipment).unwrap();
    fs::write(&conflict, &equipment).unwrap();
    fs::write(&target, b"existing").unwrap();
    let report = batch
        .scan(
            &mut host,
            &presets,
            BatchMode::Presets,
            Player {
                job_id: 0,
                base_level: 0,
            },
            None,
        )
        .unwrap();
    assert_eq!(report.ready, 1, "{:?}", report.rows);
    assert_eq!(fs::read(&old).unwrap(), equipment);
    let report = batch.execute(&mut host, report.id, None).unwrap();
    assert_eq!(
        report
            .rows
            .iter()
            .filter(|r| r.status == BatchStatus::Converted)
            .count(),
        1
    );
    assert!(!old.exists());
    assert!(presets.join("gear.accessory_left.json").is_file());
    assert_eq!(fs::read(&conflict).unwrap(), equipment);
    assert_eq!(fs::read(&target).unwrap(), b"existing");
}
