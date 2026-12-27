use ro_core::core::io::adapters::plan::Scope;
use ro_host_core::persistence::{Draft, Persistence, PersistenceCatalogs};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static ID: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "ro-host-test-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    fn no_temp_files(&self) {
        assert!(fs::read_dir(&self.0).unwrap().all(|e| !e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".ro-preset-")));
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn catalog() -> PersistenceCatalogs {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    PersistenceCatalogs::load(
        &root.join("data"),
        &root.join("rust/data/json/legacy_job_names.json"),
    )
    .unwrap()
}
fn project() -> Value {
    json!({
        "_roitemsearch_build":{"schema":"ROItemSearchApp.CharacterBuild","version":3},
        "region":"KRO","job_id":4307,
        "stats":{"base_level":200,"str":42,"unknown_number":281474976710655_i64},
        "equipment":[
            {"slot":4,"item":18446744073709551615u64,"refine":7,"grade":2,"cards":[300455],"enchants":[null,"custom:1234567890abcdef1234567890abcdef"]},
            {"slot":999,"item":17,"refine":0,"grade":0,"cards":[],"enchants":[]}
        ],
        "skills":[[45,5]],"target":1002,
        "_roitemsearch_combat":{"triggers":[],"future_control":{"mode":"hidden"}}
    })
}
fn put(path: &Path, value: &Value) {
    fs::write(path, serde_json::to_vec_pretty(value).unwrap()).unwrap()
}
fn get(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn native_v3_unedited_roundtrip_and_safe_id_projection_preserve_hidden_fields() {
    let temp = Temp::new();
    let input = temp.path("input.json");
    let output = temp.path("copy.json");
    let mut service = Persistence::new(None);
    put(&input, &project());
    let opened = service.open_project(&input, None).unwrap();
    assert_eq!(
        opened.draft.equipment[&4].item_id.as_deref(),
        Some("18446744073709551615")
    );
    assert_eq!(
        opened.draft.equipment[&4].enchants[1].as_deref(),
        Some("custom:1234567890abcdef1234567890abcdef")
    );
    assert!(!opened.draft.equipment.contains_key(&999));
    assert_eq!(opened.draft.job_level, 60);
    let duplicate = service.duplicate(&opened.id).unwrap();
    assert_ne!(duplicate.id, opened.id);
    let saved = service
        .save_project(&output, Some(&duplicate.id), &duplicate.draft, None)
        .unwrap();
    assert_eq!(get(&output), project());
    let mut edited = saved.draft.clone();
    edited.stats.insert("STR".into(), 77);
    service
        .save_project(&output, Some(&saved.id), &edited, None)
        .unwrap();
    let mut expected = project();
    expected["stats"]["str"] = json!(77);
    assert_eq!(get(&output), expected);
    assert_eq!(get(&input), project());
    // The immutable duplicate snapshot still retains the original stat and hidden fields.
    service
        .save_project(&output, Some(&duplicate.id), &duplicate.draft, None)
        .unwrap();
    assert_eq!(get(&output), project());
    service.release(&duplicate.id);
    assert!(service.duplicate(&duplicate.id).is_err());
    temp.no_temp_files();
}

#[test]
fn invalid_edits_and_pending_policy_never_replace_original() {
    let temp = Temp::new();
    let path = temp.path("input.json");
    put(&path, &project());
    let before = fs::read(&path).unwrap();
    let mut service = Persistence::new(None);
    let opened = service.open_project(&path, None).unwrap();
    let mut changed = vec![opened.draft.clone(); 4];
    changed[0].force = true;
    changed[1].include_job_bonus = false;
    changed[2].hp_percent = 80;
    changed[3].sp_percent = 60;
    for edit in changed {
        assert!(service
            .save_project(&path, Some(&opened.id), &edit, None)
            .is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
    }
    let mut edit = opened.draft.clone();
    edit.equipment.get_mut(&4).unwrap().note = "不可遺失".into();
    let note_path = temp.path("note.json");
    service
        .save_project(&note_path, Some(&opened.id), &edit, None)
        .unwrap();
    assert_eq!(
        get(&note_path)["details"]["slot_notes"][0]["script"],
        "不可遺失"
    );
    edit = opened.draft.clone();
    edit.equipment.get_mut(&4).unwrap().item_id = Some("550089".into());
    assert!(service
        .save_project(&path, Some(&opened.id), &edit, None)
        .is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(service
        .save_project(&path, Some("nonexistent"), &opened.draft, None)
        .is_err());
    temp.no_temp_files();
}

#[test]
fn real_legacy_sample_and_equip_save_using_scoped_fixture_gate() {
    let temp = Temp::new();
    let mut service = Persistence::new(Some(catalog()));
    let legacy = temp.path("legacy.json");
    fs::write(
        &legacy,
        include_bytes!("../../../rust/fixtures/legacy_equipment.json"),
    )
    .unwrap();
    let gate = |scope: &Scope, id| match scope {
        Scope::Equipment { slot: 4 } => id == 550089,
        Scope::Attachment {
            slot: 4,
            host: Some(550089),
            socket,
        } => [300455, 311458, 311294, 311224].get(*socket as usize) == Some(&id),
        _ => false,
    };
    assert!(service
        .open_equipment(&legacy, 4, None)
        .unwrap_err()
        .contains("placement policy"));
    let mut piece = service.open_equipment(&legacy, 4, Some(&gate)).unwrap();
    assert_eq!(piece.item_id.as_deref(), Some("550089"));
    assert_eq!(piece.enchants[1].as_deref(), Some("311458"));
    piece.note = "原始筆記\n".into();
    let out = temp.path("new.json");
    service
        .save_equipment(&out, 4, &piece, Some(&gate))
        .unwrap();
    assert_eq!(service.open_equipment(&out, 4, Some(&gate)).unwrap(), piece);
    assert!(service.open_equipment(&out, 3, Some(&gate)).is_err());
    let native = service.encode_equipment(4, &piece, Some(&gate)).unwrap();
    assert_eq!(
        service.decode_equipment(&native, 4, Some(&gate)).unwrap(),
        piece
    );
    let mut draft = Draft {
        job_id: 4307,
        ..Default::default()
    };
    piece.note.clear();
    piece.slot = None;
    draft.equipment.insert(4, piece);
    let project_path = temp.path("project.json");
    assert!(service
        .save_project(&project_path, None, &draft, None)
        .unwrap_err()
        .contains("placement policy"));
    assert!(!project_path.exists());
    let saved = service
        .save_project(&project_path, None, &draft, Some(&gate))
        .unwrap();
    assert_eq!(saved.draft, draft);
    let actual = get(&project_path);
    assert_eq!(actual["region"], "TWRO");
    assert_eq!(actual["equipment"][0]["enchants"][1], 311458);

    // Legacy project conversion delegates to the established adapter and gate.
    let legacy_project = temp.path("old-project.json");
    put(
        &legacy_project,
        &json!({"JOB":"終極初學者","BaseLv":"200","STR":"90","右手(武器)_equip":"黯淡冰晶法杖 [1]","右手(武器)":"14","右手(武器)_階級":"A","右手(武器)_card1":"可波卡片","右手(武器)_card2":"雪花魔力(魔法等級) 5Lv","右手(武器)_card3":"雪花魔力(幻影靈魂魔法)","右手(武器)_card4":"雪花魔力(毀滅彗星)"}),
    );
    assert!(service.open_project(&legacy_project, None).is_err());
    let migrated = service.open_project(&legacy_project, Some(&gate)).unwrap();
    assert_eq!(
        migrated.draft.equipment[&4].item_id.as_deref(),
        Some("550089")
    );
    assert_eq!(migrated.draft.base_level, 200);
    let mut unsupported = get(&legacy_project);
    unsupported["右手(武器)_note"] = json!("不丟資料");
    put(&legacy_project, &unsupported);
    let note = service.open_project(&legacy_project, Some(&gate)).unwrap();
    assert_eq!(note.draft.equipment[&4].note, "不丟資料");
    temp.no_temp_files();
}

#[test]
fn native_selected_path_guards_and_size_bounds() {
    let temp = Temp::new();
    let mut service = Persistence::new(None);
    assert!(service
        .save_project(Path::new("relative.json"), None, &Draft::default(), None)
        .is_err());
    assert!(service
        .save_project(&temp.path("wrong.exe"), None, &Draft::default(), None)
        .is_err());
    assert!(service
        .save_project(
            &temp.path("missing/child.json"),
            None,
            &Draft::default(),
            None
        )
        .is_err());
    fs::create_dir(temp.path("dir.json")).unwrap();
    assert!(service
        .save_project(&temp.path("dir.json"), None, &Draft::default(), None)
        .is_err());
    assert!(service.open_project(&temp.path("dir.json"), None).is_err());
    let huge = temp.path("huge.json");
    let file = fs::File::create(&huge).unwrap();
    file.set_len(33 * 1024 * 1024).unwrap();
    drop(file);
    assert!(service
        .open_project(&huge, None)
        .unwrap_err()
        .contains("size"));
    let preset = temp.path("huge-preset.json");
    fs::write(&preset, vec![b' '; 256 * 1024 + 1]).unwrap();
    assert!(service
        .open_equipment(&preset, 4, None)
        .unwrap_err()
        .contains("size"));
    let actual = temp.path("save.json");
    let saved = service
        .save_project(&actual, None, &Draft::default(), None)
        .unwrap();
    assert_eq!(get(&actual)["_roitemsearch_build"]["version"], 3);
    let mut edited = saved.draft;
    edited.base_level = 200;
    service
        .save_project(&actual, Some(&saved.id), &edited, None)
        .unwrap();
    assert_eq!(get(&actual)["stats"]["base_level"], 200);
    #[cfg(unix)]
    {
        let link = temp.path("link.json");
        std::os::unix::fs::symlink(&actual, &link).unwrap();
        assert!(service.open_project(&link, None).is_err());
        assert!(service
            .save_project(&link, None, &Draft::default(), None)
            .is_err());
        assert_eq!(get(&actual)["stats"]["base_level"], 200);
    }
    temp.no_temp_files();
}

#[test]
fn legacy_empty_rows_and_slot_only_stones_preserve_without_fake_host() {
    use ro_core::core::io::runtime_catalog::RuntimeCatalog;
    use std::sync::Arc;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let runtime =
        Arc::new(RuntimeCatalog::load_with_embedded_profiles(&root.join("data")).unwrap());
    let mut service = Persistence::new(Some(catalog()));
    service.replace_runtime(Some(runtime));
    let temp = Temp::new();
    let path = temp.path("hostless.json");
    let out = temp.path("native.json");
    let original = json!({"JOB":"禁咒魔導士","BaseLv":"160","服飾斗篷_equip":"","服飾斗篷_card1":null,"服飾斗篷_card2":"22週年紀念(雙重) (ID:313524)","鎧甲_equip":null,"鎧甲_card1":"","鎧甲":"13","鎧甲_階級":"A","頭上_equip":" ","頭上_card4":null});
    put(&path, &original);
    let session = service.open_project(&path, None).unwrap();
    assert_eq!(session.preserved_slot_enchants.len(), 1);
    assert_eq!(session.preserved_empty_slot_metadata.len(), 1);
    assert!(session.draft.equipment.is_empty());
    service
        .save_project(&out, Some(&session.id), &session.draft, None)
        .unwrap();
    assert_eq!(
        get(&out)["details"]["slot_enchants"],
        json!([{"slot":44,"socket":1,"item":313524}])
    );
    assert_eq!(
        get(&out)["details"]["empty_slot_metadata"],
        json!([{"slot":2,"refine":13,"grade":4}])
    );
    let reopened = service.open_project(&out, None).unwrap();
    assert_eq!(
        session.preserved_slot_enchants,
        reopened.preserved_slot_enchants
    );
    assert_eq!(get(&path), original);
    let mut invalid = original.clone();
    invalid["服飾斗篷_equip"] = json!("不存在的裝備");
    put(&path, &invalid);
    assert!(service.open_project(&path, None).is_err());
    let diag = service.diagnose_legacy(&path).unwrap();
    assert!(diag
        .blockers
        .iter()
        .any(|b| b.field == "服飾斗篷_card2" && b.category == "dependent_host_unresolved"));
    invalid = original.clone();
    invalid["服飾斗篷_card2"] = json!("");
    invalid["服飾頭上_card2"] = json!("22週年紀念(雙重) (ID:313524)");
    put(&path, &invalid);
    assert!(service.open_project(&path, None).is_err());
}
