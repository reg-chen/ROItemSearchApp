use ro_core::{
    core::io::{category_preset::PresetKind, runtime_catalog::RuntimeCatalog},
    legality::Player,
};
use ro_host_core::{
    persistence::{Persistence, PersistenceCatalogs},
    preset_store::PresetStore,
};
use serde_json::{json, Value};
use std::{fs, path::Path, sync::Arc};

#[test]
fn actual_legacy_batch_presets_preview_then_convert_without_clobber() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data");
    let runtime = Arc::new(RuntimeCatalog::load_with_embedded_profiles(&data).unwrap());
    let catalog =
        PersistenceCatalogs::load(&data, &root.join("rust/data/json/legacy_job_names.json"))
            .unwrap();
    let mut host = Persistence::new(Some(catalog));
    host.replace_runtime(Some(runtime));
    let dir = std::env::temp_dir().join(format!(
        "ro-preset-batch-integration-{}",
        std::process::id()
    ));
    fs::create_dir(&dir).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(dir.clone());
    let store = PresetStore::existing(&dir).unwrap();
    let player = Player {
        job_id: 4307,
        base_level: 261,
    };
    let equipment =
        serde_json::to_vec(&json!({"equip":"奇蹟屬性石 [1]","refine":"12","grade":"A","cards":[]}))
            .unwrap();
    let rune = serde_json::to_vec(
        &json!({"equip":"冰河武器","cards":["","","",""],"note":"","refine":"9","grade":"2"}),
    )
    .unwrap();
    fs::write(dir.join("飾品左_gear.json"), &equipment).unwrap();
    fs::write(dir.join("頭上_wrong-slot.json"), &equipment).unwrap();
    fs::write(dir.join("符文石碑_rune.json"), &rune).unwrap();
    fs::write(dir.join("飾品左_a.v1.json"), &equipment).unwrap();
    fs::write(dir.join("飾品左_conflict.json"), &equipment).unwrap();
    fs::write(dir.join("conflict.accessory_left.json"), b"existing").unwrap();
    assert_eq!(store.batch_candidates().unwrap().len(), 5);
    assert!(store
        .batch_check(&host, 8, "a.v1", player, &equipment)
        .is_err());
    assert!(store
        .batch_check(&host, 8, "conflict", player, &equipment)
        .is_err());
    assert!(store
        .batch_check(&host, 10, "wrong-slot", player, &equipment)
        .is_err());
    store
        .batch_check(&host, 8, "gear", player, &equipment)
        .unwrap();
    store
        .batch_check(&host, 100, "rune", player, &rune)
        .unwrap();
    assert_eq!(fs::read(dir.join("飾品左_gear.json")).unwrap(), equipment);
    assert!(!dir.join("gear.accessory_left.json").exists());
    assert!(store
        .batch_convert(&host, 8, "gear", player, b"stale")
        .is_err());
    assert!(dir.join("飾品左_gear.json").exists());
    store
        .batch_convert(&host, 8, "gear", player, &equipment)
        .unwrap();
    store
        .batch_convert(&host, 100, "rune", player, &rune)
        .unwrap();
    assert!(!dir.join("飾品左_gear.json").exists());
    assert!(!dir.join("符文石碑_rune.json").exists());
    let gear = dir.join("gear.accessory_left.json");
    let typed: Value = serde_json::from_slice(&fs::read(&gear).unwrap()).unwrap();
    assert!(typed["equipment"]["item"].is_u64());
    host.open_equipment_for_player(&gear, 8, player).unwrap();
    host.open_category_preset(&dir.join("rune.rune_tablet.json"), PresetKind::Rune)
        .unwrap();
    assert!(dir.join("頭上_wrong-slot.json").exists());
    assert!(dir.join("飾品左_a.v1.json").exists());
    assert_eq!(
        fs::read(dir.join("conflict.accessory_left.json")).unwrap(),
        b"existing"
    );
    assert!(dir.join("飾品左_conflict.json").exists());
}
