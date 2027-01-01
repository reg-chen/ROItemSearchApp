use ro_core::core::io::{adapters::plan::Scope, runtime_catalog::RuntimeCatalog};
use ro_host_core::persistence::{Draft, Persistence, PersistenceCatalogs};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, OnceLock,
    },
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
// Tests share only the immutable official calculation snapshot. Each test
// still owns persistence sessions, mutable aliases and temporary files.
fn test_runtime() -> Arc<RuntimeCatalog> {
    static RUNTIME: OnceLock<Arc<RuntimeCatalog>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
            Arc::new(RuntimeCatalog::load_with_embedded_profiles(&root.join("data")).unwrap())
        })
        .clone()
}
fn catalog() -> PersistenceCatalogs {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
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
    assert_eq!(opened.draft.target_id.as_deref(), Some("1002"));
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
    let mut changed = opened.draft.clone();
    changed.hp_percent = -1;
    assert!(service
        .save_project(&path, Some(&opened.id), &changed, None)
        .is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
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
        include_bytes!("../../../fixtures/legacy_equipment.json"),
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
    let runtime = test_runtime();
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
    assert!(session.draft.equipment[&2].item_id.is_none());
    assert_eq!(session.draft.equipment[&2].refine, 13);
    assert_eq!(session.draft.equipment[&2].grade, 4);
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
    let review = service.open_project(&path, None).unwrap();
    assert!(review.requires_review);
    assert!(review.preserved_slot_enchants.is_empty());
    assert_eq!(
        review.dormant_attachments[0].item_id.as_deref(),
        Some("313524")
    );
}

#[test]
fn real_legacy_builds_use_normal_numeric_attachment_routes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let runtime = test_runtime();
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(runtime));
    for case in 1..=55 {
        let path = root.join(format!("rust/fixtures/real_builds/case-{case:03}.json"));
        let opened = host.open_project(&path, None).unwrap();
        assert!(
            opened
                .confirmed_legacy_attachments
                .iter()
                .all(|a| a.ledger_id == ro_core::special::COSTUME_VISUAL_LEDGER),
            "numeric legacy tuple used in case {case}"
        );
        if case == 39 {
            let bow = &opened.draft.equipment[&4];
            assert_eq!(bow.cards[0].as_deref(), Some("300240"));
            assert_eq!(bow.cards[1].as_deref(), Some("300240"));
            assert_eq!(bow.enchants[2].as_deref(), Some("312011"));
            assert_eq!(bow.enchants[3].as_deref(), Some("312008"));
            let head = &opened.draft.equipment[&10];
            assert_eq!(head.enchants[1].as_deref(), Some("29085"));
            assert_eq!(head.enchants[2].as_deref(), Some("29689"));
        }
        if case == 41 {
            let cape = &opened.draft.equipment[&5];
            assert_eq!(cape.enchants[1].as_deref(), Some("310925"));
            assert_eq!(cape.enchants[2].as_deref(), Some("4712"));
            assert_eq!(cape.enchants[3].as_deref(), Some("4950"));
        }
        host.release(&opened.id);
    }
}

#[test]
fn same_name_costume_materials_resolve_to_executable_attachment_without_legacy_evidence() {
    let runtime = test_runtime();
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(runtime.clone()));
    let dir = Temp::new();
    let file = dir.path("same-name.json");
    // M099–109: the other exact-name identity is a consumable enchant
    // material, not an executable attachment. No host-specific ledger or
    // item ID suffix may be required to infer the actual embedded stone.
    for (slot, socket, field, display, embedded, material) in [
        (44, 0, "服飾斗篷_card1", "大主教石(披肩)", 29516, 25709),
        (41, 0, "服飾頭上_card1", "大主教石(頭上)", 311356, 1000857),
        (43, 0, "服飾頭下_card1", "大主教石(頭下)", 311358, 1000859),
        (
            44,
            0,
            "服飾斗篷_card1",
            "十字斬首者石II(披肩)",
            310188,
            1000221,
        ),
        (44, 1, "服飾斗篷_card2", "集中攻擊石(雙重)", 311355, 1000856),
        (
            41,
            0,
            "服飾頭上_card1",
            "十字刺客石II(頭上)",
            310191,
            1000222,
        ),
        (
            43,
            2,
            "服飾頭下_card3",
            "十字斬首者石(頭下)",
            311435,
            1000976,
        ),
        (42, 0, "服飾頭中_card1", "咒術士石(頭中)", 310885, 1000614),
        (44, 0, "服飾斗篷_card1", "咒術士石II(披肩)", 310180, 1000213),
        (
            41,
            0,
            "服飾頭上_card1",
            "超魔導師石II(頭上)",
            310181,
            1000214,
        ),
        (43, 0, "服飾頭下_card1", "咒術士石(頭下)", 310886, 1000615),
    ] {
        assert!(runtime.programs.item_metadata(embedded).is_ok());
        assert!(runtime.programs.item_metadata(material).is_err());
        let mut old = json!({"JOB":"禁咒魔導士","BaseLv":"250"});
        old[field] = json!(display);
        put(&file, &old);
        let opened = host.open_project(&file, None).unwrap();
        assert!(
            opened.confirmed_legacy_attachments.is_empty(),
            "{field} {display}"
        );
        assert!(opened.dormant_attachments.is_empty(), "{field} {display}");
        assert_eq!(opened.preserved_slot_enchants.len(), 1, "{field} {display}");
        let stone = &opened.preserved_slot_enchants[0];
        assert_eq!(
            (stone.slot, stone.socket, stone.item_id.as_str()),
            (slot, socket, embedded.to_string().as_str()),
            "{display}"
        );
        host.release(&opened.id);
    }
}

#[test]
fn confirmed_legacy_tuple_and_blank_draft_roundtrip() {
    let runtime = test_runtime();
    let mut service = Persistence::new(Some(catalog()));
    service.replace_runtime(Some(runtime));
    let temp = Temp::new();
    let path = temp.path("confirmed.json");
    let out = temp.path("native.json");
    let confirmed = json!({"JOB":"禁咒魔導士","BaseLv":"250","頭上_equip":"超時空頭冠(咒術士) [1]","頭上":"12","頭上_card2":"魔精Lv.4","skill_name":"連鎖電擊","左手(盾牌)_card1":"守護精靈箭矢"});
    put(&path, &confirmed);
    let restored = service.open_project(&path, None).unwrap();
    assert_eq!(restored.draft.attack_skill.as_deref(), Some("2214"));
    assert!(restored.confirmed_legacy_attachments.is_empty());
    assert_eq!(
        restored.draft.equipment[&10].enchants[1].as_deref(),
        Some("29074")
    );
    assert!(!restored.requires_review);
    assert_eq!(
        restored.dormant_attachments[0].item_id.as_deref(),
        Some("1773")
    );
    assert!(!restored.dormant_attachments[0].requires_review);
    let saved = service
        .save_project(&out, Some(&restored.id), &restored.draft, None)
        .unwrap();
    let reopened = service.open_project(&out, None).unwrap();
    assert_eq!(
        saved.confirmed_legacy_attachments,
        reopened.confirmed_legacy_attachments
    );
    assert_eq!(saved.dormant_attachments, reopened.dormant_attachments);
    // Historical V3 tuple remains readable, even after the source route is
    // available normally. A forged old tuple still fails validation.
    let mut historical = get(&out);
    let piece = historical["equipment"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| p["slot"] == json!(10))
        .unwrap();
    piece["enchants"][1] = Value::Null;
    historical["details"]["confirmed_legacy_attachments"] = json!([{
      "slot":10,"socket":1,"host":19482,"item":29074,"ledger_id":"M027",
      "program_status":"present","source":"user_confirmed_legacy"
    }]);
    put(&out, &historical);
    let old = service.open_project(&out, None).unwrap();
    assert_eq!(old.confirmed_legacy_attachments[0].ledger_id, "M027");
    historical["details"]["confirmed_legacy_attachments"][0]["socket"] = json!(0);
    put(&out, &historical);
    assert!(service.open_project(&out, None).is_err());
    let blank = json!({"JOB":"","BaseLv":"","頭上_equip":"","頭上_card1":"","skill_name":""});
    put(&path, &blank);
    let empty = service.open_project(&path, None).unwrap();
    assert!(!empty.player_configured);
    assert!(!empty.requires_review);
    service
        .save_project(&out, Some(&empty.id), &empty.draft, None)
        .unwrap();
    assert!(get(&out)["stats"].get("base_level").is_none());
}

#[test]
fn requested_enhancements_roundtrip_and_effective_values_follow_selected_item() {
    use ro_core::legality::Player;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut service = Persistence::new(Some(catalog()));
    service.replace_runtime(Some(test_runtime()));
    let temp = Temp::new();
    let out = temp.path("enhancement-preferences.json");
    for (case, grade, refine) in [(11, true, true), (30, false, true), (44, true, false)] {
        let path = root.join(format!("rust/fixtures/real_builds/case-{case:03}.json"));
        let opened = service.open_project(&path, None).unwrap();
        if grade {
            assert_eq!(
                opened.draft.equipment[&6].item_id.as_deref(),
                Some("470129")
            );
            assert_eq!(opened.draft.equipment[&6].grade, 4);
            assert_eq!(
                opened
                    .effective_enhancements
                    .iter()
                    .find(|p| p.slot == 6)
                    .unwrap()
                    .effective_grade,
                0
            );
        }
        if refine {
            assert_eq!(
                opened.draft.equipment[&8].item_id.as_deref(),
                Some("490704")
            );
            assert_eq!(opened.draft.equipment[&8].refine, 12);
            assert_eq!(opened.draft.equipment[&8].grade, 4);
            let effective = opened
                .effective_enhancements
                .iter()
                .find(|p| p.slot == 8)
                .unwrap();
            assert_eq!(
                (effective.effective_refine, effective.effective_grade),
                (0, 0)
            );
        }
        let saved = service
            .save_project(&out, Some(&opened.id), &opened.draft, None)
            .unwrap();
        let reopened = service.open_project(&out, None).unwrap();
        assert_eq!(saved.draft, reopened.draft);
        assert_eq!(
            saved.effective_enhancements,
            reopened.effective_enhancements
        );
        let wire = get(&out);
        for e in &opened.effective_enhancements {
            let raw = wire["equipment"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["slot"] == e.slot)
                .unwrap();
            assert_eq!(raw["refine"], e.effective_refine);
            assert_eq!(raw["grade"], e.effective_grade);
            if (e.requested_refine, e.requested_grade) != (e.effective_refine, e.effective_grade) {
                assert!(wire["details"]["enhancement_preferences"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|p| p["slot"] == e.slot
                        && p["grade"] == e.requested_grade
                        && p["refine"] == e.requested_refine));
            }
        }
        service.release(&opened.id);
        service.release(&saved.id);
        service.release(&reopened.id);
    }
    let player = Player {
        job_id: 4261,
        base_level: 260,
    };
    let lvl2 = service
        .preview_enhancement(6, "470341", 12, 4, player)
        .unwrap();
    let lvl1 = service
        .preview_enhancement(6, "470129", 12, 4, player)
        .unwrap();
    let lvl2_again = service
        .preview_enhancement(6, "470341", 12, 4, player)
        .unwrap();
    assert_eq!(lvl2.requested_refine, 12);
    assert_eq!(lvl2.requested_grade, 4);
    assert_eq!(lvl1.effective_grade, 0);
    assert_eq!(lvl1.requested_grade, 4);
    assert_eq!(lvl2.effective_grade, 4);
    assert_eq!(lvl2, lvl2_again);
    assert!(service
        .preview_enhancement(7, "470129", 12, 4, player)
        .is_err());
    // Standalone preset is the editor's requested state, not a computed build.
    let preset = temp.path("preset.json");
    let old = temp.path("old-preset.json");
    put(
        &old,
        &json!({"equip":"奇蹟屬性石 [1]","refine":"12","grade":"A","cards":[]}),
    );
    let piece = service.open_equipment_for_player(&old, 8, player).unwrap();
    service
        .save_equipment_for_player(&preset, 8, &piece, player)
        .unwrap();
    let reopened = service
        .open_equipment_for_player(&preset, 8, player)
        .unwrap();
    assert_eq!(reopened.refine, 12);
    assert_eq!(reopened.grade, 4);
}

#[test]
fn real_multislot_costume_has_one_anchor_and_distinct_slot_attachments() {
    use ro_core::{legality::Player, Equipment, Id, ItemId};
    use std::num::NonZeroU64;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let runtime = test_runtime();
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(runtime.clone()));
    let path = root.join("rust/fixtures/real_builds/case-040.json");
    let temp = Temp::new();
    let output = temp.path("multislot.json");
    let opened = host.open_project(&path, None).unwrap();
    assert_eq!(
        opened.draft.equipment[&41].item_id.as_deref(),
        Some("430001")
    );
    assert!(!opened
        .draft
        .equipment
        .get(&42)
        .is_some_and(|p| p.item_id.is_some()));
    assert!(opened
        .occupied_slots
        .iter()
        .any(|p| p.host_slot == 41 && p.slot == 42 && p.host_id == "430001"));
    assert!(opened
        .preserved_slot_enchants
        .iter()
        .any(|p| p.slot == 42 && p.socket == 1));
    assert!(opened
        .confirmed_legacy_attachments
        .iter()
        .any(|p| p.ledger_id == ro_core::special::COSTUME_VISUAL_LEDGER && p.slot == 41));
    assert!(opened
        .confirmed_legacy_attachments
        .iter()
        .any(|p| p.ledger_id == ro_core::special::COSTUME_VISUAL_LEDGER && p.slot == 42));
    let saved = host
        .save_project(&output, Some(&opened.id), &opened.draft, None)
        .unwrap();
    let reopened = host.open_project(&output, None).unwrap();
    assert_eq!(saved.occupied_slots, reopened.occupied_slots);
    assert_eq!(
        saved.preserved_slot_enchants,
        reopened.preserved_slot_enchants
    );
    assert_eq!(
        get(&output)["details"]["shared_occupancy"][0]["occupied_slot"],
        42
    );
    // Formal original legacy -> saved v3 -> Core typed special inputs.
    let native =
        ro_core::io::project_json::NativeProject::decode(&std::fs::read(&output).unwrap()).unwrap();
    let extras = ro_core::special::CharacterExtras::try_from(&native.details).unwrap();
    let gear = native
        .equipment
        .iter()
        .map(Equipment::try_from)
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let special = runtime
        .inspect_special_inputs(
            Player {
                job_id: native.job_id,
                base_level: u16::try_from(native.stats["base_level"]).unwrap(),
            },
            &gear,
            &extras,
        )
        .unwrap();
    assert!(special
        .slot_enchants
        .iter()
        .any(|s| s.slot == 42 && s.socket == 1));
    assert!(special
        .legacy_attachments
        .iter()
        .any(
            |a| a.selection.ledger_id == ro_core::special::COSTUME_VISUAL_LEDGER
                && a.selection.item.get() == 300419
                && a.state == ro_core::special::LegacyAttachmentState::VisualOnly
        ));
    // Existing V3 files carrying exact historical provenance still decode.
    let mut historical = get(&output);
    for entry in historical["details"]["confirmed_legacy_attachments"]
        .as_array_mut()
        .unwrap()
    {
        if entry["item"] == json!(300419) && matches!(entry["slot"].as_u64(), Some(41 | 42)) {
            entry["source"] = json!("user_confirmed_legacy");
            entry["ledger_id"] = if entry["slot"] == 41 {
                json!("M060")
            } else {
                json!("M070")
            };
        }
    }
    let historic_path = temp.path("historic-v3.json");
    put(&historic_path, &historical);
    let historic = host.open_project(&historic_path, None).unwrap();
    assert!(historic
        .confirmed_legacy_attachments
        .iter()
        .any(|p| p.ledger_id == "M070"));

    // A previously unseen costume/effect pair is preserved by the common
    // fourth-slot rule, without adding another host/item ledger tuple.
    let mut changed = get(&path);
    changed["服飾頭上_card4"] = json!("縮小效果");
    changed["服飾頭中_card4"] = json!("縮小效果");
    let changed_path = temp.path("new-visual-pair.json");
    put(&changed_path, &changed);
    let changed = host.open_project(&changed_path, None).unwrap();
    for slot in [41, 42] {
        assert!(changed
            .confirmed_legacy_attachments
            .iter()
            .any(|p| p.slot == slot
                && p.socket == 3
                && p.host_id == "430001"
                && p.item_id == "29144"
                && p.ledger_id == ro_core::special::COSTUME_VISUAL_LEDGER));
    }
    let changed_native = host
        .resolve_draft(Some(&changed.id), &changed.draft)
        .unwrap();
    let changed_gear = changed_native
        .equipment
        .iter()
        .map(Equipment::try_from)
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let changed_extras =
        ro_core::special::CharacterExtras::try_from(&changed_native.details).unwrap();
    let changed_special = runtime
        .inspect_special_inputs(
            Player {
                job_id: changed_native.job_id,
                base_level: u16::try_from(changed_native.stats["base_level"]).unwrap(),
            },
            &changed_gear,
            &changed_extras,
        )
        .unwrap();
    assert_eq!(
        changed_special
            .legacy_attachments
            .iter()
            .filter(|a| a.selection.item.get() == 29144
                && a.state == ro_core::special::LegacyAttachmentState::VisualOnly)
            .count(),
        2
    );
    let mut forged = serde_json::to_value(&changed_native).unwrap();
    let visual = forged["details"]["confirmed_legacy_attachments"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|e| e["item"] == json!(29144))
        .unwrap();
    visual["socket"] = json!(1);
    assert!(ro_core::io::project_json::NativeProject::decode(
        &serde_json::to_vec(&forged).unwrap()
    )
    .is_err());

    assert_eq!(
        gear.iter()
            .filter(|p| p.item == ItemId(Id::Official(NonZeroU64::new(430001).unwrap())))
            .count(),
        1
    );
    let item = ItemId(Id::Official(NonZeroU64::new(430001).unwrap()));
    let piece = |slot| Equipment {
        slot,
        item: item.clone(),
        refine: 0,
        grade: 0,
        cards: vec![],
        enchants: vec![],
    };
    let player = Player {
        job_id: 4307,
        base_level: 261,
    };
    assert_eq!(
        host.preview_enhancement(41, "430001", 0, 0, player)
            .unwrap()
            .occupied_slots,
        vec![42]
    );
    assert!(runtime
        .placements
        .catalog
        .validate_loadout(&runtime.programs, player, &[piece(41), piece(42)])
        .is_err());
}

#[test]
fn selected_monster_target_persists_verified_id_without_invented_stats() {
    let runtime = test_runtime();
    assert!(runtime.monsters.iter().any(|m| m.id.get() == 21064));
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(runtime));
    let temp = Temp::new();
    let out = temp.path("target.json");
    let draft = Draft {
        target_id: Some("21064".into()),
        ..Default::default()
    };
    let saved = host.save_project(&out, None, &draft, None).unwrap();
    assert_eq!(get(&out)["target"], 21064);
    assert_eq!(saved.draft.target_id, draft.target_id);
    assert!(get(&out)["_roitemsearch_combat"]
        .as_object()
        .unwrap()
        .is_empty());
    let opened = host.open_project(&out, None).unwrap();
    assert_eq!(opened.draft.target_id, draft.target_id);
    let mut bad = opened.draft.clone();
    bad.target_id = Some("4294967295".into());
    assert!(host
        .save_project(&out, Some(&opened.id), &bad, None)
        .is_err());
    assert_eq!(get(&out)["target"], 21064);
    host.replace_runtime(None);
    let saved = host
        .save_project(&out, Some(&opened.id), &opened.draft, None)
        .unwrap();
    assert_eq!(saved.draft.target_id, draft.target_id);
    bad.target_id = Some("21065".into());
    assert!(host
        .save_project(&out, Some(&opened.id), &bad, None)
        .is_err());
}

#[test]
fn editable_independent_slot_enchant_survives_host_selection_without_double_effect() {
    use ro_host_core::persistence::{EquipmentDraft, SlotEnchantView};
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(test_runtime()));
    let temp = Temp::new();
    let path = temp.path("slot-only.json");
    let stone = SlotEnchantView {
        slot: 44,
        socket: 1,
        item_id: "313524".into(),
    };
    let requested = Draft {
        job_id: 4255,
        base_level: 160,
        slot_enchants: vec![stone.clone()],
        ..Default::default()
    };
    let saved = host.save_project(&path, None, &requested, None).unwrap();
    assert_eq!(saved.draft.slot_enchants, vec![stone.clone()]);
    assert_eq!(saved.preserved_slot_enchants, vec![stone.clone()]);
    assert!(saved.draft.equipment.is_empty());
    let mut with_host = saved.draft.clone();
    with_host.equipment.insert(
        44,
        EquipmentDraft {
            slot: None,
            item_id: Some("20517".into()),
            refine: 12,
            grade: 4,
            cards: vec![None; 4],
            enchants: vec![None; 4],
            note: String::new(),
        },
    );
    let selected = host
        .save_project(&path, Some(&saved.id), &with_host, None)
        .unwrap();
    assert_eq!(selected.draft.slot_enchants, vec![stone.clone()]);
    assert_eq!(selected.draft.equipment[&44].refine, 12);
    assert_eq!(selected.draft.equipment[&44].grade, 4);
    let persisted = get(&path);
    assert_eq!(persisted["equipment"][0]["enchants"][1], Value::Null);
    assert_eq!(
        persisted["details"]["slot_enchants"],
        json!([{"slot":44,"socket":1,"item":313524}])
    );
    // A valid independent attachment may coexist with a host, never with
    // another active card or enchant at the same physical position.
    let mut overlap = selected.draft.clone();
    overlap.equipment.get_mut(&44).unwrap().enchants[1] = Some("313524".into());
    assert!(host
        .save_project(&path, Some(&selected.id), &overlap, None)
        .is_err());
    let mut wrong = selected.draft.clone();
    wrong.slot_enchants[0].slot = 41;
    assert!(host
        .save_project(&path, Some(&selected.id), &wrong, None)
        .is_err());
    let mut duplicate = selected.draft.clone();
    duplicate.slot_enchants.push(stone);
    assert!(host
        .save_project(&path, Some(&selected.id), &duplicate, None)
        .is_err());
    assert_eq!(get(&path), persisted);
    let mut removed = selected.draft.clone();
    removed.slot_enchants.clear();
    let removed = host
        .save_project(&path, Some(&selected.id), &removed, None)
        .unwrap();
    let reopened = host.open_project(&path, None).unwrap();
    assert_eq!(removed.draft, reopened.draft);
    assert!(reopened.preserved_slot_enchants.is_empty());
    assert_eq!(reopened.draft.equipment[&44].refine, 12);
}

#[test]
fn real_wrong_shadow_glove_rows_reduce_to_one_physical_item() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(test_runtime()));
    let temp = Temp::new();
    let out = temp.path("glove-corrected.json");
    for case in [11, 30, 38] {
        let path = root.join(format!("rust/fixtures/real_builds/case-{case:03}.json"));
        let opened = host.open_project(&path, None).unwrap();
        assert_eq!(
            opened.draft.equipment[&31].item_id.as_deref(),
            Some("24753")
        );
        assert!(opened.draft.equipment[&32].item_id.is_none());
        assert_eq!(opened.draft.equipment[&32].refine, 9);
        assert!(opened.unverified_equipment.iter().all(|e| e.slot != 32));
        assert!(!opened.requires_review);
        assert!(opened
            .migration_corrections
            .iter()
            .any(|c| c.from == "32:24753"
                && c.to == "31:24753"
                && c.reason == "verified_duplicate_equipment_row"));
        let saved = host
            .save_project(&out, Some(&opened.id), &opened.draft, None)
            .unwrap();
        let reopened = host.open_project(&out, None).unwrap();
        assert_eq!(saved.draft, reopened.draft);
        assert_eq!(saved.migration_corrections, reopened.migration_corrections);
        assert_eq!(
            get(&out)["equipment"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|p| p["item"] == 24753)
                .count(),
            1
        );
        host.release(&opened.id);
        host.release(&saved.id);
        host.release(&reopened.id);
    }
}

#[test]
fn native_blank_editor_and_actual_combat_controls_roundtrip() {
    let temp = Temp::new();
    let path = temp.path("new.json");
    let mut service = Persistence::new(None);
    let session = service.new_project().unwrap();
    assert!(!session.can_save);
    assert_eq!(session.file_name, None);
    assert!(!session.player_configured);
    assert_eq!(session.draft.base_level, 0);
    assert!(session.draft.stats.values().all(|&x| x == 0));
    assert!(service
        .save_current(&session.id, &session.draft, None)
        .is_err());
    let stored = service
        .save_project(&path, Some(&session.id), &session.draft, None)
        .unwrap();
    assert!(stored.can_save);
    assert_eq!(stored.name, "new");
    assert_eq!(stored.file_name.as_deref(), Some("new.json"));
    assert!(get(&path)["stats"].as_object().unwrap().is_empty());
    let mut draft = stored.draft.clone();
    draft.hp_percent = 80;
    draft.sp_percent = 33;
    draft.include_job_bonus = false;
    draft.force = true;
    draft
        .combat_settings
        .insert("use_logout_hpsp".into(), json!(true));
    draft
        .combat_settings
        .insert("damage_multiplier_percent".into(), json!(90));
    // Serialize/deserialize the exact renderer/native DTO rather than shortcutting wire format.
    let wire = serde_json::to_value(&draft).unwrap();
    let edit: Draft = serde_json::from_value(wire).unwrap();
    let updated = service.save_current(&stored.id, &edit, None).unwrap();
    assert_eq!(updated.draft, draft);
    assert_eq!(updated.file_name.as_deref(), Some("new.json"));
    let mut invalid = draft.clone();
    invalid
        .combat_settings
        .insert("skill_weights".into(), json!({"中文身份":5}));
    assert!(service.save_current(&updated.id, &invalid, None).is_err());
    let read = service.open_project(&path, None).unwrap();
    assert_eq!(read.draft, draft);
    assert!(read.can_save);
    assert_eq!(read.file_name.as_deref(), Some("new.json"));
    let duplicate = service.duplicate(&read.id).unwrap();
    assert!(!duplicate.can_save);
    assert_eq!(duplicate.file_name, None);
    let png = temp.path("new.build.PNG");
    let cover = [
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 4,
        0, 0, 0, 181, 28, 12, 2, 0, 0, 0, 11, 73, 68, 65, 84, 120, 218, 99, 100, 248, 15, 0, 1, 5,
        1, 1, 39, 24, 227, 102, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    fs::write(
        &png,
        ro_core::core::io::png::embed_project_png(&cover, &get(&path)).unwrap(),
    )
    .unwrap();
    let from_png = service.open_project(&png, None).unwrap();
    assert_eq!(from_png.name, "new.build");
    assert_eq!(from_png.file_name.as_deref(), Some("new.build.PNG"));
    assert_eq!(from_png.draft, draft);
    let renamed = temp.path("saved-copy.json");
    let copied = service
        .save_project(&renamed, Some(&duplicate.id), &duplicate.draft, None)
        .unwrap();
    assert_eq!(copied.file_name.as_deref(), Some("saved-copy.json"));
    assert_eq!(copied.name, "saved-copy");
    let raw = get(&path);
    assert_eq!(raw["_roitemsearch_combat"]["hp_percent"], 80);
    assert_eq!(raw["_roitemsearch_combat"]["editor_force_search"], true);
}

#[test]
fn real_catalog_auxiliary_editor_fields_and_png_roundtrip() {
    use ro_core::core::io::official_placement::SourceKind;
    use ro_host_core::persistence::{PetDraft, RuneDraft};
    let runtime = test_runtime();
    let pet = runtime
        .placements
        .search_kinds
        .iter()
        .find(|(_, k)| k.contains(&SourceKind::Pet))
        .unwrap()
        .0
        .to_string();
    let buff = String::from(runtime.buffs.selected_ids().next().unwrap());
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(runtime));
    let temp = Temp::new();
    let path = temp.path("actual.json");
    let created = host.new_project().unwrap();
    let mut d = created.draft;
    d.job_id = 4255;
    d.base_level = 160;
    d.job_level = 50;
    d.rune = Some(RuneDraft {
        item_id: "1260024".into(),
        groups: 2,
        refine: 9,
    });
    d.pet = Some(PetDraft {
        item_id: pet.clone(),
        intimacy: 4,
    });
    d.selected_buffs = vec![buff];
    d.skills = vec![ro_host_core::persistence::LearnedSkillDraft {
        id: "382".into(),
        level: 3,
    }];
    d.attack_skill = Some("382".into());
    d.attack_level = Some(3);
    d.formula_override = Some("100+5".into());
    d.dynamic_skills = vec![382];
    d.target_id = Some("21064".into());
    let wire = serde_json::to_string(&d).unwrap();
    let d: Draft = serde_json::from_str(&wire).unwrap();
    let saved = host
        .save_project(&path, Some(&created.id), &d, None)
        .unwrap();
    let loaded = host.open_project(&path, None).unwrap();
    assert_eq!(saved.draft, loaded.draft);
    assert_eq!(loaded.draft, d);
    assert!(host.item_names(&["1260024".into(), pet]).unwrap().len() == 2);
    assert!(!host.buff_choices().unwrap().is_empty());
    assert!(host
        .monster_names(&["21064".into()])
        .unwrap()
        .contains_key("21064"));
    assert!(host
        .rune_choices()
        .unwrap()
        .iter()
        .any(|r| r["itemId"] == "1260024" && r["maxGroups"] == 6));
    assert!(host.available_attack_triggers(&d).unwrap().is_empty());
    let mut bad = d.clone();
    bad.rune.as_mut().unwrap().groups = 7;
    assert!(host.save_current(&loaded.id, &bad, None).is_err());
    assert_eq!(host.open_project(&path, None).unwrap().draft, d);
    // Pixel-only valid PNG cover: independently generated fixture bytes.
    let cover = temp.path("cover.png");
    let export = temp.path("character.png");
    fs::write(
        &cover,
        [
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1,
            8, 4, 0, 0, 0, 181, 28, 12, 2, 0, 0, 0, 11, 73, 68, 65, 84, 120, 218, 99, 100, 248, 15,
            0, 1, 5, 1, 1, 39, 24, 227, 102, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
        ],
    )
    .unwrap();
    let project: serde_json::Value = serde_json::from_slice(
        &host
            .calculation_snapshot(&loaded.id)
            .unwrap()
            .encode()
            .unwrap(),
    )
    .unwrap();
    fs::write(
        &export,
        ro_core::core::io::png::embed_project_png(&fs::read(&cover).unwrap(), &project).unwrap(),
    )
    .unwrap();
    let from_png = host.open_project(&export, None).unwrap();
    assert_eq!(from_png.draft, d);
    assert!(from_png.can_save);
    let png_bytes = fs::read(&export).unwrap();
    assert!(host
        .save_current(&from_png.id, &from_png.draft, None)
        .is_err());
    let png_json = temp.path("png-content.json");
    fs::write(&png_json, &png_bytes).unwrap();
    let mislabeled = host.open_project(&png_json, None).unwrap();
    assert!(!mislabeled.can_save);
    assert!(host
        .save_current(&mislabeled.id, &mislabeled.draft, None)
        .is_err());
    assert!(host
        .save_project(&png_json, Some(&mislabeled.id), &mislabeled.draft, None)
        .is_err());
    let json_output = temp.path("from-png.json");
    host.save_project(&json_output, Some(&from_png.id), &from_png.draft, None)
        .unwrap();
    assert_eq!(get(&json_output)["_roitemsearch_build"]["version"], 3);
    assert_eq!(fs::read(&export).unwrap(), png_bytes);
    assert_eq!(fs::read(&png_json).unwrap(), png_bytes);
}

#[test]
fn original_monster_lookup_id_is_projected_without_guessing_stats() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(test_runtime()));
    let temp = Temp::new();
    for (case, id) in [(28, "3503"), (33, "21981"), (51, "20994")] {
        let original = root.join(format!("rust/fixtures/real_builds/case-{case:03}.json"));
        let read = host.open_project(&original, None).unwrap();
        assert_eq!(read.draft.target_id.as_deref(), Some(id));
        let path = temp.path(&format!("{case}.json"));
        let saved = host
            .save_project(&path, Some(&read.id), &read.draft, None)
            .unwrap();
        assert_eq!(host.open_project(&path, None).unwrap().draft, saved.draft);
        assert_eq!(get(&path)["target"], id.parse::<u32>().unwrap());
    }
}

#[test]
fn filename_suggestion_never_selects_a_path() {
    use ro_host_core::persistence::equipment_filename as f;
    assert_eq!(
        f(4, Some("右手(武器)_黯淡可波")),
        "右手(武器)_黯淡可波.json"
    );
    assert_eq!(f(4, Some("..\\bad")), "equipment-slot-4.json");
    assert_eq!(f(4, Some("CON.json")), "equipment-slot-4.json");
    assert_eq!(f(4, Some("a:b.JSON")), "a_b.json");
}

#[test]
fn existing_actual_attack_trigger_selection_roundtrips_and_rejects_duplicate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(test_runtime()));
    let original = root.join("rust/fixtures/real_builds/case-054.json");
    let opened = host.open_project(&original, None).unwrap();
    let rows = host.available_attack_triggers(&opened.draft).unwrap();
    let row = rows
        .iter()
        .find(|v| v["display"]["itemId"] == 470073)
        .expect("real selected boots trigger");
    let trigger: ro_core::trigger_rules::AttackSelection =
        serde_json::from_value(row["selection"].clone()).unwrap();
    let mut draft = opened.draft.clone();
    draft.attack_selections = vec![trigger];
    let temp = Temp::new();
    let path = temp.path("trigger.json");
    let saved = host
        .save_project(&path, Some(&opened.id), &draft, None)
        .unwrap();
    assert_eq!(
        host.open_project(&path, None)
            .unwrap()
            .draft
            .attack_selections,
        vec![trigger]
    );
    draft.attack_selections.push(trigger);
    assert!(host.save_current(&saved.id, &draft, None).is_err());
}

#[test]
fn scoped_enchant_tool_applies_actual_route_and_persists_or_rejects_stale_origin() {
    use ro_core::core::tools::QueryKind;
    use ro_host_core::{
        catalog::CatalogService,
        persistence::{EnchantApplyContext, EnchantSelection, EnchantStorage, EquipmentDraft},
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data");
    let runtime = test_runtime();
    let catalog_service = CatalogService::load_with_runtime(&data, &runtime).unwrap();
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(runtime));
    let created = host.new_project().unwrap();
    let mut draft = created.draft;
    draft.job_id = 4255;
    draft.base_level = 275;
    draft.job_level = 60;
    draft.equipment.insert(
        2,
        EquipmentDraft {
            slot: None,
            item_id: Some("450177".into()),
            refine: 12,
            grade: 4,
            cards: vec![None; 4],
            enchants: vec![None; 4],
            note: "preserve exact requested value".into(),
        },
    );
    // Actual official Gray Wolf armor fourth hole, direct preview row.
    let route = "1:3";
    let detail = catalog_service
        .detail(QueryKind::Enchant, "450177", route)
        .unwrap();
    let row = detail
        .rows
        .iter()
        .find(|r| r.item_id == Some(310478))
        .unwrap();
    let context = EnchantApplyContext {
        session_id: created.id.clone(),
        slot: 2,
        socket: 3,
        host_id: Some("450177".into()),
        expected_item_id: None,
    };
    let selection = EnchantSelection::Route {
        target_id: "450177".into(),
        route_id: route.into(),
        row_id: row.id.clone(),
        item_id: "310478".into(),
    };
    // The tool's exact host and route still govern the selection, while
    // explicit force permits a hypothetical host placement.
    let mut forced = draft.clone();
    let forced_piece = forced.equipment.remove(&2).unwrap();
    forced.equipment.insert(7, forced_piece);
    let mut forced_context = context.clone();
    forced_context.slot = 7;
    assert!(host
        .apply_enchant(&catalog_service, &forced, &forced_context, &selection)
        .is_err());
    forced.force = true;
    let forced_patch = host
        .apply_enchant(&catalog_service, &forced, &forced_context, &selection)
        .unwrap();
    assert_eq!(
        forced_patch.draft.equipment[&7].enchants[3].as_deref(),
        Some("310478")
    );
    assert!(host
        .resolve_draft(Some(&created.id), &forced_patch.draft)
        .is_ok());

    // Wire JSON format used by IPC.
    let context: EnchantApplyContext =
        serde_json::from_value(serde_json::to_value(context).unwrap()).unwrap();
    let selection: EnchantSelection =
        serde_json::from_value(serde_json::to_value(selection).unwrap()).unwrap();
    let patch = host
        .apply_enchant(&catalog_service, &draft, &context, &selection)
        .unwrap();
    assert_eq!(patch.item_id, "310478");
    assert_eq!(patch.storage, EnchantStorage::EquipmentEnchant);
    assert_eq!(draft.equipment[&2].enchants[3], None);
    assert_eq!(
        patch.draft.equipment[&2].enchants[3].as_deref(),
        Some("310478")
    );
    assert_eq!(patch.draft.equipment[&2].refine, 12);
    assert_eq!(patch.draft.equipment[&2].grade, 4);
    assert_eq!(patch.draft.equipment[&2].note, draft.equipment[&2].note);
    assert!(host
        .apply_enchant(&catalog_service, &patch.draft, &context, &selection)
        .is_err());
    let wrong_row = EnchantSelection::Route {
        target_id: "450177".into(),
        route_id: route.into(),
        row_id: row.id.clone(),
        item_id: "310479".into(),
    };
    assert!(host
        .apply_enchant(&catalog_service, &draft, &context, &wrong_row)
        .is_err());
    let mut stale = draft.clone();
    stale.equipment.get_mut(&2).unwrap().item_id = Some("450178".into());
    assert!(host
        .apply_enchant(&catalog_service, &stale, &context, &selection)
        .is_err());
    let mut wrong = context.clone();
    wrong.socket = 2;
    assert!(host
        .apply_enchant(&catalog_service, &draft, &wrong, &selection)
        .is_err());
    let mut card = draft.clone();
    card.equipment.get_mut(&2).unwrap().cards[3] = Some("4001".into());
    assert!(host
        .apply_enchant(&catalog_service, &card, &context, &selection)
        .is_err());
    let mut closed = context.clone();
    closed.session_id = "999999".into();
    assert!(host
        .apply_enchant(&catalog_service, &draft, &closed, &selection)
        .is_err());
    let temp = Temp::new();
    let path = temp.path("linked-enchant.json");
    let saved = host
        .save_project(&path, Some(&created.id), &patch.draft, None)
        .unwrap();
    assert_eq!(host.open_project(&path, None).unwrap().draft, saved.draft);
    // Hostless, explicitly validated costume stone, independent storage.
    let stone_context = EnchantApplyContext {
        session_id: saved.id.clone(),
        slot: 44,
        socket: 1,
        host_id: None,
        expected_item_id: None,
    };
    let stone = EnchantSelection::SlotOnly {
        item_id: "313524".into(),
    };
    let patch = host
        .apply_enchant(&catalog_service, &saved.draft, &stone_context, &stone)
        .unwrap();
    assert_eq!(patch.storage, EnchantStorage::SlotEnchant);
    assert_eq!(patch.draft.slot_enchants[0].item_id, "313524");
    assert!(!patch.draft.equipment.contains_key(&44));
    let saved = host
        .save_project(&path, Some(&saved.id), &patch.draft, None)
        .unwrap();
    assert_eq!(host.open_project(&path, None).unwrap().draft, saved.draft);
}

#[test]
fn all_npc_enchant_routes_resolve_and_apply_through_native_host() {
    use ro_core::core::tools::QueryKind;
    use ro_host_core::{
        catalog::CatalogService,
        persistence::{EnchantApplyContext, EnchantSelection, EnchantStorage, EquipmentDraft},
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let runtime = test_runtime();
    let service = CatalogService::load_with_runtime(&root.join("data"), &runtime).unwrap();
    let mut persistence = Persistence::new(Some(catalog()));
    persistence.replace_runtime(Some(runtime.clone()));
    let created = persistence.new_project().unwrap();
    let official = |id| {
        ro_core::ItemId(ro_core::Id::Official(
            std::num::NonZeroU64::new(id).unwrap(),
        ))
    };
    let source: Value =
        serde_json::from_str(include_str!("../../../data/json/npc_enchants.json")).unwrap();
    let mut hosts = 0;
    let mut routes = 0;
    let mut applied = 0;
    let mut saw_battle_soul = false;
    for table in source["tables"].as_array().unwrap() {
        let table_id = table["id"].as_u64().unwrap();
        for id in table["hosts"].as_array().unwrap() {
            let id = id.as_u64().unwrap();
            let host_id = id.to_string();
            let (slot, job_id) = [
                10, 11, 12, 2, 3, 4, 5, 6, 7, 8, 30, 31, 32, 33, 34, 35, 41, 42, 43, 44,
            ]
            .into_iter()
            .find_map(|slot| {
                runtime
                    .trees
                    .job_ids()
                    .find(|&job_id| {
                        runtime
                            .placements
                            .catalog
                            .equipment_candidate(
                                ro_core::legality::Player {
                                    job_id,
                                    base_level: 260,
                                },
                                slot,
                                &official(id),
                            )
                            .is_ok()
                    })
                    .map(|job_id| (slot, job_id))
            })
            .unwrap_or_else(|| panic!("missing NPC host {id}"));
            hosts += 1;
            let mut draft = created.draft.clone();
            draft.job_id = job_id;
            draft.base_level = 260;
            draft.job_level = 50;
            draft.equipment.insert(
                slot,
                EquipmentDraft {
                    slot: None,
                    item_id: Some(host_id.clone()),
                    refine: 0,
                    grade: 0,
                    cards: vec![None; 4],
                    enchants: vec![None; 4],
                    note: String::new(),
                },
            );
            for (socket, values) in table["slots"].as_object().unwrap() {
                let socket = socket.parse::<u8>().unwrap();
                let route_id = format!("{table_id}:{socket}");
                let detail = service
                    .detail(QueryKind::Enchant, &host_id, &route_id)
                    .unwrap();
                // Listed routes are deterministic references, not an invented
                // random distribution or a waiver of normal placement rules.
                assert!(!detail.can_random);
                assert!(service
                    .roll_enchant_with(&runtime, &host_id, &route_id, None, |_| panic!(
                        "no random draw for listed NPC table"
                    ))
                    .is_err());
                let expected: std::collections::BTreeSet<_> = values
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_u64().unwrap())
                    .collect();
                let actual: std::collections::BTreeSet<_> =
                    detail.rows.iter().filter_map(|row| row.item_id).collect();
                assert_eq!(actual, expected, "{host_id}/{route_id}");
                let context = EnchantApplyContext {
                    session_id: created.id.clone(),
                    slot,
                    socket,
                    host_id: Some(host_id.clone()),
                    expected_item_id: None,
                };
                let mut route_applied = 0;
                for row in detail.rows {
                    let item = row.item_id.unwrap();
                    assert_eq!(
                        service
                            .resolve_enchant_selection(&runtime, &host_id, &route_id, &row.id)
                            .unwrap(),
                        (item, socket)
                    );
                    if !runtime.programs.has_equip_effect_definition(item) {
                        continue;
                    }
                    let selection = EnchantSelection::Route {
                        target_id: host_id.clone(),
                        route_id: route_id.clone(),
                        row_id: row.id,
                        item_id: item.to_string(),
                    };
                    let patch = persistence
                        .apply_enchant(&service, &draft, &context, &selection)
                        .unwrap_or_else(|err| panic!("{host_id}/{route_id}/{item}: {err}"));
                    assert_eq!(patch.storage, EnchantStorage::EquipmentEnchant);
                    assert_eq!(
                        patch.draft.equipment[&slot].enchants[usize::from(socket)].as_deref(),
                        Some(item.to_string().as_str())
                    );
                    if id == 400039 && item == 300066 {
                        saw_battle_soul = true;
                    }
                    route_applied += 1;
                }
                assert!(
                    route_applied > 0,
                    "no executable outputs for {host_id}/{route_id}"
                );
                applied += route_applied;
                routes += 1;
            }
        }
    }
    assert_eq!(hosts, 55);
    assert!(
        saw_battle_soul,
        "reported Battle Soul tier was not exercised"
    );
    println!("NPC host apply: {hosts} hosts, {routes} routes, {applied} executable selections");
}

#[test]
fn direct_advanced_shadow_enchant_destination_follows_frozen_simulator() {
    use ro_core::core::tools::QueryKind;
    use ro_host_core::{
        catalog::CatalogService,
        persistence::{EnchantApplyContext, EnchantSelection, EquipmentDraft},
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data");
    let runtime = test_runtime();
    let service = CatalogService::load_with_runtime(&data, &runtime).unwrap();
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(runtime));
    let created = host.new_project().unwrap();
    let mut draft = created.draft;
    draft.job_id = 4255;
    draft.base_level = 275;
    draft.job_level = 60;
    draft.equipment.insert(
        35,
        EquipmentDraft {
            slot: None,
            item_id: Some("24885".into()),
            refine: 12,
            grade: 4,
            cards: vec![None; 4],
            enchants: vec![None; 4],
            note: "preserve".into(),
        },
    );
    let rows = service
        .detail(QueryKind::Enchant, "24885", "128:2")
        .unwrap();
    let row = rows
        .rows
        .iter()
        .find(|r| r.item_id == Some(312664) && r.cells.iter().any(|c| c == "40%"))
        .unwrap();
    let context = EnchantApplyContext {
        session_id: created.id.clone(),
        slot: 35,
        socket: 2,
        host_id: Some("24885".into()),
        expected_item_id: None,
    };
    let selection = EnchantSelection::Route {
        target_id: "24885".into(),
        route_id: "128:2".into(),
        row_id: row.id.clone(),
        item_id: "312664".into(),
    };
    // Original direct row selection emits "to"; no prior tier required.
    let patch = host
        .apply_enchant(&service, &draft, &context, &selection)
        .unwrap();
    assert_eq!(
        patch.draft.equipment[&35].enchants[2].as_deref(),
        Some("312664")
    );
    assert_eq!(patch.draft.equipment[&35].refine, 12);
    assert_eq!(patch.draft.equipment[&35].grade, 4);
    assert!(host
        .apply_enchant(&service, &patch.draft, &context, &selection)
        .is_err());
    let temp = Temp::new();
    let path = temp.path("advanced-shadow.json");
    let saved = host
        .save_project(&path, Some(&created.id), &patch.draft, None)
        .unwrap();
    assert_eq!(host.open_project(&path, None).unwrap().draft, saved.draft);
}

#[test]
fn standalone_category_presets_legacy_to_numeric_roundtrip_and_validation() {
    use ro_core::core::io::{category_preset::PresetKind, official_placement::SourceKind};
    use ro_host_core::persistence::{CategoryPresetDraft, LearnedSkillDraft, PetDraft, RuneDraft};
    let runtime = test_runtime();
    let pet_id = *runtime
        .placements
        .search_kinds
        .iter()
        .find(|(id, k)| k.contains(&SourceKind::Pet) && runtime.items.get(**id).is_some())
        .unwrap()
        .0;
    let pet_name = runtime.items.get(pet_id).unwrap().display_name();
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(runtime));
    let temp = Temp::new();
    let cases = [
        (
            PresetKind::Rune,
            CategoryPresetDraft::Rune(Some(RuneDraft {
                item_id: "1260024".into(),
                groups: 2,
                refine: 9,
            })),
            json!({"equip":"冰河武器","cards":["","","",""],"note":"","refine":"9","grade":"2"}),
        ),
        (
            PresetKind::Pet,
            CategoryPresetDraft::Pet(Some(PetDraft {
                item_id: pet_id.to_string(),
                intimacy: 4,
            })),
            json!({"equip":format!("{pet_name} (ID:{pet_id})"),"cards":["","","",""],"note":"","refine":"0","grade":"非常親密"}),
        ),
        (
            PresetKind::Skill,
            CategoryPresetDraft::Skill(vec![
                LearnedSkillDraft {
                    id: "382".into(),
                    level: 3,
                },
                LearnedSkillDraft {
                    id: "2214".into(),
                    level: 5,
                },
            ]),
            json!({"equip":"","cards":["","","",""],"note":"EnableSkill(382,3)\nEnableSkill(2214,5)","refine":"0","grade":"N"}),
        ),
    ];
    for (index, (kind, expected, legacy)) in cases.into_iter().enumerate() {
        let old = temp.path(&format!("old-{index}.json"));
        put(&old, &legacy);
        let loaded = host.open_category_preset(&old, kind).unwrap();
        assert_eq!(loaded.preset, expected);
        let new = temp.path(&format!("saved-{index}.json"));
        let wire: CategoryPresetDraft =
            serde_json::from_value(serde_json::to_value(&loaded.preset).unwrap()).unwrap();
        host.save_category_preset(&new, &wire).unwrap();
        let saved = host.open_category_preset(&new, kind).unwrap();
        assert_eq!(saved.preset, expected);
        assert_eq!(saved.name, format!("saved-{index}"));
        let value = get(&new);
        assert_eq!(value["_roitemsearch_category_preset"]["version"], 1);
        assert!(value.get("_roitemsearch_build").is_none());
        if kind == PresetKind::Skill {
            assert!(value["value"][0][0].is_u64())
        } else {
            assert!(value["value"]["item"].is_u64())
        }
        let wrong = if kind == PresetKind::Rune {
            PresetKind::Pet
        } else {
            PresetKind::Rune
        };
        assert!(host.open_category_preset(&new, wrong).is_err());
    }
    let bad = temp.path("bad.json");
    let invalid = CategoryPresetDraft::Rune(Some(RuneDraft {
        item_id: "1260024".into(),
        groups: 7,
        refine: 0,
    }));
    assert!(host.save_category_preset(&bad, &invalid).is_err());
    assert!(!bad.exists());
    put(
        &bad,
        &json!({"equip":"","cards":[],"note":"EnableSkill(382,3)\nNotARealCommand(1)","refine":"0","grade":"N"}),
    );
    assert!(host.open_category_preset(&bad, PresetKind::Skill).is_err());
}

#[test]
fn actual_random_enchant_upgrade_and_lapine_probability_store() {
    use ro_host_core::{
        catalog::CatalogService,
        persistence::{EnchantApplyContext, EquipmentDraft, LapineApplyContext},
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data");
    let runtime = test_runtime();
    let mut service = CatalogService::load_with_runtime(&data, &runtime).unwrap();
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(runtime.clone()));
    let created = host.new_project().unwrap();
    let mut draft = created.draft;
    draft.job_id = 4255;
    draft.base_level = 275;
    draft.job_level = 60;
    let equipment = |id: &str| EquipmentDraft {
        slot: None,
        item_id: Some(id.into()),
        refine: 12,
        grade: 4,
        cards: vec![None; 4],
        enchants: vec![None; 4],
        note: "ManualNote".into(),
    };
    draft.equipment.insert(2, equipment("450177"));
    let context = EnchantApplyContext {
        session_id: created.id.clone(),
        slot: 2,
        socket: 3,
        host_id: Some("450177".into()),
        expected_item_id: None,
    };
    let rolled = host
        .random_enchant_with(&service, &draft, &context, "450177", "1:3", |_| Ok(0))
        .unwrap();
    assert_eq!(rolled.outcome.mode, "random");
    assert_eq!(rolled.outcome.item_id.as_deref(), Some("310478"));
    assert_eq!(
        rolled.patch.unwrap().draft.equipment[&2].enchants[3].as_deref(),
        Some("310478")
    );
    assert!(host
        .random_enchant_with(&service, &draft, &context, "450177", "1:3", Ok)
        .is_err());
    draft.equipment.insert(35, equipment("24885"));
    draft.equipment.get_mut(&35).unwrap().enchants[2] = Some("312663".into());
    let context = EnchantApplyContext {
        session_id: created.id.clone(),
        slot: 35,
        socket: 2,
        host_id: Some("24885".into()),
        expected_item_id: Some("312663".into()),
    };
    let rolled = host
        .random_enchant_with(&service, &draft, &context, "24885", "128:2", |upper| {
            assert_eq!(upper, 100000);
            Ok(60000)
        })
        .unwrap();
    assert_eq!(rolled.outcome.mode, "randomUpgrade");
    assert_eq!(rolled.outcome.weight, Some(40000));
    assert_eq!(
        rolled.patch.unwrap().draft.equipment[&35].enchants[2].as_deref(),
        Some("312664")
    );
    // Positive source-backed scoped route for shadow Major Auto Spell armor.
    let shadow = "24728";
    let shadow_route = "lapine:MajorAutoSpell_Up";
    let shadow_key = "MajorAutoSpell_Up";
    draft.equipment.insert(
        30,
        EquipmentDraft {
            refine: 10,
            grade: 0,
            ..equipment(shadow)
        },
    );
    let shadow_scope = LapineApplyContext {
        session_id: created.id.clone(),
        slot: 30,
        host_id: shadow.into(),
        expected_note: "ManualNote".into(),
        previous_lines: vec![],
    };
    let shadow_result = host
        .random_lapine_with(
            &service,
            &draft,
            &shadow_scope,
            shadow_route,
            shadow_key,
            || 0.0,
        )
        .unwrap();
    let shadow_patch = shadow_result.patch.unwrap();
    assert_eq!(shadow_patch.slot, 30);
    assert_eq!(shadow_patch.host_id, shadow);
    assert!(!shadow_patch.generated_lines.is_empty());
    assert!(shadow_patch.draft.equipment[&30]
        .note
        .starts_with("ManualNote\n\n"));
    assert!(shadow_patch.draft.equipment[&30]
        .note
        .ends_with(&shadow_patch.generated_lines.join("\n")));

    let route = "lapine:Magic_of_Cruel_Wounds";
    let key = "Magic_of_Cruel_Wounds";
    let target = "450355";
    let profile = service.lapine_profile(target, route).unwrap();
    assert_eq!(profile.key, key);
    let roll = service
        .roll_lapine_with(target, route, key, || 0.0)
        .unwrap();
    assert!(roll.attempts.iter().any(|r| r
        .selected
        .as_ref()
        .is_some_and(|r| r.option_code == "VAR_MAXHPAMOUNT"
            && r.value == 1000
            && !r.lua_effect.is_empty())));
    draft.equipment.insert(2, equipment(target));
    let context = LapineApplyContext {
        session_id: created.id.clone(),
        slot: 2,
        host_id: target.into(),
        expected_note: "ManualNote".into(),
        previous_lines: vec![],
    };
    let result = host
        .random_lapine_with(&service, &draft, &context, route, key, || 0.0)
        .unwrap();
    let patch = result.patch.unwrap();
    assert!(patch.draft.equipment[&2].note.starts_with("ManualNote\n\n"));
    assert!(patch.draft.equipment[&2]
        .note
        .ends_with(&patch.generated_lines.join("\n")));
    let next = LapineApplyContext {
        expected_note: patch.draft.equipment[&2].note.clone(),
        previous_lines: patch.generated_lines.clone(),
        ..context
    };
    let reroll = host
        .random_lapine_with(&service, &patch.draft, &next, route, key, || 0.0)
        .unwrap()
        .patch
        .unwrap();
    assert_eq!(
        reroll.draft.equipment[&2].note,
        patch.draft.equipment[&2].note
    );
    let temp = Temp::new();
    let overlay = temp.path("lapine-probabilities.json");
    let mut updated = profile.profile;
    updated.rows[0].probability = 7.0;
    let saved = service
        .update_probability_profile(&overlay, target, route, key, updated, true)
        .unwrap();
    assert_eq!(saved.profile.rows[0].probability, 7.0);
    let mut fresh = CatalogService::load_with_runtime(&data, &runtime).unwrap();
    fresh.load_probability_overlay(&overlay).unwrap();
    let loaded = fresh.lapine_profile(target, route).unwrap();
    assert_eq!(loaded.profile.rows[0].probability, 7.0);
    let mut overflow = loaded.profile.clone();
    overflow.rows[0].probability = 100.0;
    assert!(fresh
        .probability_preview(&overflow)
        .unwrap()
        .groups
        .iter()
        .any(|g| g.overflow));
    let before = fs::read(&overlay).unwrap();
    assert!(fresh
        .update_probability_profile(&overlay, target, route, key, overflow.clone(), false)
        .is_err());
    assert_eq!(fs::read(&overlay).unwrap(), before);
    let saved = fresh
        .update_probability_profile(&overlay, target, route, key, overflow, true)
        .unwrap();
    assert_eq!(saved.profile.rows[0].probability, 100.0);
    let mut empty = saved.profile;
    empty.rows.clear();
    assert!(fresh
        .update_probability_profile(&overlay, target, route, key, empty, false)
        .unwrap()
        .profile
        .rows
        .is_empty());
    assert!(get(&overlay)["tables"].get(key).is_none());

    fs::write(&overlay, b"{corrupt").unwrap();
    assert!(fresh.load_probability_overlay(&overlay).is_err());
    assert!(fresh
        .update_probability_profile(&overlay, target, route, key, loaded.profile.clone(), true)
        .is_err());
    assert_eq!(fs::read(&overlay).unwrap(), b"{corrupt");

    assert!(fresh
        .update_probability_profile(&overlay, target, route, "wrong", loaded.profile, true)
        .is_err());
}

#[test]
fn legacy_json_save_current_migrates_only_at_explicit_save_and_save_as_is_independent() {
    let temp = Temp::new();
    let source = temp.path("legacy.json");
    let as_path = temp.path("copy.json");
    let original = include_bytes!("../../../fixtures/real_builds/case-040.json");
    fs::write(&source, original).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(test_runtime()));
    let opened = host.open_project(&source, None).unwrap();
    assert!(opened.can_save);
    assert_eq!(fs::read(&source).unwrap(), original);
    host.release(&opened.id);
    assert_eq!(fs::read(&source).unwrap(), original); // Open/close is read-only.
    let opened = host.open_project(&source, None).unwrap();
    assert!(!host.duplicate(&opened.id).unwrap().can_save);
    assert!(host
        .save_project(&source, Some(&opened.id), &opened.draft, None)
        .is_err());
    assert_eq!(fs::read(&source).unwrap(), original);
    let saved_as = host
        .save_project(&as_path, Some(&opened.id), &opened.draft, None)
        .unwrap();
    assert_eq!(fs::read(&source).unwrap(), original);
    assert_eq!(get(&as_path)["_roitemsearch_build"]["version"], 3);
    let reopen_as = host.open_project(&as_path, None).unwrap();
    assert_eq!(reopen_as.draft, opened.draft);
    assert_eq!(reopen_as.dormant_attachments, opened.dormant_attachments);
    assert_eq!(
        reopen_as.confirmed_legacy_attachments,
        opened.confirmed_legacy_attachments
    );
    assert_eq!(
        reopen_as.migration_corrections,
        opened.migration_corrections
    );
    assert_eq!(saved_as.draft, opened.draft);
    // Rejected edits and external modification must leave original bytes intact.
    let mut invalid = opened.draft.clone();
    invalid.hp_percent = 101;
    assert!(host.save_current(&opened.id, &invalid, None).is_err());
    assert_eq!(fs::read(&source).unwrap(), original);
    let mut changed_externally = original.to_vec();
    changed_externally.push(b'\n');
    fs::write(&source, &changed_externally).unwrap();
    let error = host
        .save_current(&opened.id, &opened.draft, None)
        .unwrap_err();
    assert!(error.contains("changed outside"), "{error}");
    assert_eq!(fs::read(&source).unwrap(), changed_externally);
    fs::write(&source, original).unwrap();
    let mut edit = opened.draft.clone();
    edit.hp_percent = 75;
    let converted = host.save_current(&opened.id, &edit, None).unwrap();
    assert!(converted.can_save);
    let raw = get(&source);
    assert_eq!(raw["_roitemsearch_build"]["version"], 3);
    assert!(raw.get("右手(武器)_equip").is_none());
    assert_eq!(raw["_roitemsearch_combat"]["hp_percent"], 75);
    let reopened = host.open_project(&source, None).unwrap();
    assert_eq!(reopened.draft, converted.draft);
    assert_eq!(reopened.dormant_attachments, opened.dormant_attachments);
    assert_eq!(
        reopened.confirmed_legacy_attachments,
        opened.confirmed_legacy_attachments
    );
    assert_eq!(reopened.migration_corrections, opened.migration_corrections);
    edit.hp_percent = 76;
    let again = host.save_current(&converted.id, &edit, None).unwrap();
    assert!(again.can_save);
    assert_eq!(get(&source)["_roitemsearch_combat"]["hp_percent"], 76);
    // A stale previous session can no longer overwrite the newer native file.
    assert!(host
        .save_current(&converted.id, &converted.draft, None)
        .is_err());
    // The same fixed prior audit corpus must remain readable and eligible for
    // the new explicit save-in-place workflow, including preserved review data.
    for case in 1..=55 {
        let path = root.join(format!("rust/fixtures/real_builds/case-{case:03}.json"));
        let before = fs::read(&path).unwrap();
        let opened = host
            .open_project(&path, None)
            .unwrap_or_else(|e| panic!("case {case:03}: {e}"));
        assert!(
            opened.can_save,
            "case {case:03}: {:?}",
            opened.save_block_reason
        );
        host.release(&opened.id);
        assert_eq!(fs::read(&path).unwrap(), before);
    }
    temp.no_temp_files();
}

#[test]
fn legacy_project_lossy_fields_never_allow_source_replacement() {
    let temp = Temp::new();
    let mut service = Persistence::new(Some(catalog()));
    let source = temp.path("legacy.json");
    for (index, value) in [
        json!({"JOB":"終極初學者","BaseLv":"200","頭上_note":{"unknown":"keep"}}),
        json!({"JOB":"終極初學者","BaseLv":"200","buff":[123]}),
        json!({"JOB":"終極初學者","BaseLv":"200","unexpected":42}),
        json!({"JOB":"終極初學者","BaseLv":"200","寵物蛋_階級":"非常親密"}),
    ]
    .into_iter()
    .enumerate()
    {
        put(&source, &value);
        let before = fs::read(&source).unwrap();
        // Known unsupported fields in previously-readable files prevent Save
        // Current, while already-rejected unknown data remains rejected.
        let result = service.open_project(&source, None);
        if index == 2 {
            assert!(result.is_err());
        } else {
            let opened = result.unwrap();
            assert!(!opened.can_save);
            assert!(opened.save_block_reason.is_some());
            assert!(service
                .save_current(&opened.id, &opened.draft, None)
                .is_err());
        }
        assert_eq!(fs::read(&source).unwrap(), before);
    }
    temp.no_temp_files();
}

#[test]
fn batch_legacy_project_preview_is_read_only_and_convert_checks_exact_source() {
    let temp = Temp::new();
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(test_runtime()));
    let a = temp.path("a.json");
    let b = temp.path("b.json");
    let a0 = include_bytes!("../../../fixtures/real_builds/case-040.json").as_slice();
    let b0 = include_bytes!("../../../fixtures/real_builds/case-054.json").as_slice();
    fs::write(&a, a0).unwrap();
    fs::write(&b, b0).unwrap();
    host.batch_check_legacy_project(&a, a0, None).unwrap();
    host.batch_check_legacy_project(&b, b0, None).unwrap();
    assert_eq!(fs::read(&a).unwrap(), a0);
    assert_eq!(fs::read(&b).unwrap(), b0);
    // Preview/cancel leaves both files and temporary editor sessions untouched.
    assert!(!host.batch_source_is_open(&a).unwrap());
    assert!(!host.batch_source_is_open(&b).unwrap());
    let opened = host.open_project(&a, None).unwrap();
    assert!(host.batch_source_is_open(&a).unwrap());
    assert!(host.batch_check_legacy_project(&a, a0, None).is_err());
    assert!(host.batch_convert_legacy_project(&a, a0, None).is_err());
    assert_eq!(fs::read(&a).unwrap(), a0);
    host.release(&opened.id);
    let mut changed = b0.to_vec();
    changed.push(b'\n');
    fs::write(&b, &changed).unwrap();
    assert!(host.batch_convert_legacy_project(&b, b0, None).is_err());
    assert_eq!(fs::read(&b).unwrap(), changed);
    assert!(!host.batch_source_is_open(&b).unwrap());
    host.batch_convert_legacy_project(&a, a0, None).unwrap();
    assert_eq!(get(&a)["_roitemsearch_build"]["version"], 3);
    assert_eq!(fs::read(&b).unwrap(), changed);
    host.batch_check_legacy_project(&b, &changed, None).unwrap();
    host.batch_convert_legacy_project(&b, &changed, None)
        .unwrap();
    assert_eq!(get(&b)["_roitemsearch_build"]["version"], 3);
    let native = fs::read(&a).unwrap();
    assert!(host.batch_check_legacy_project(&a, &native, None).is_err());
    assert!(host
        .batch_convert_legacy_project(&a, &native, None)
        .is_err());
    assert_eq!(fs::read(&a).unwrap(), native);
    // PNG magic is rejected even under a misleading JSON filename.
    let png = temp.path("image.json");
    let image = b"\x89PNG\r\n\x1a\n";
    fs::write(&png, image).unwrap();
    assert!(host
        .batch_convert_legacy_project(&png, image, None)
        .is_err());
    assert_eq!(fs::read(&png).unwrap(), image);
    let unsupported = temp.path("loss.json");
    put(
        &unsupported,
        &json!({"JOB":"終極初學者","BaseLv":"200","頭上_note":{"unknown":"retain"}}),
    );
    let old = fs::read(&unsupported).unwrap();
    assert!(host
        .batch_check_legacy_project(&unsupported, &old, None)
        .is_err());
    assert!(host
        .batch_convert_legacy_project(&unsupported, &old, None)
        .is_err());
    assert_eq!(fs::read(&unsupported).unwrap(), old);
    assert!(!host.batch_source_is_open(&unsupported).unwrap());
    assert!(!host.batch_source_is_open(&a).unwrap());
    assert!(!host.batch_source_is_open(&b).unwrap());
    temp.no_temp_files();
}

#[test]
fn verified_api_monster_survives_v3_and_core_target_resolution() {
    use ro_core::core::io::adapters::project_calculation::ProjectTargetSource;
    let runtime = test_runtime();
    assert!(
        runtime.monsters.len() > 100,
        "Navi_Mob names must be available"
    );
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(runtime.clone()));
    // Synthetic API transport fixture: real complete raw stats, deliberately
    // new ID to exercise identity registration rather than the bundled index.
    let mut monster = runtime.monster_snapshot(21981).unwrap().clone();
    let external = 1_234_567u32;
    monster.monster_id = i64::from(external);
    // A provider may report scalar base attacks rather than maxima.
    monster.monster_base_atk = Some(20_380);
    monster.monster_base_matk = Some(7_313);
    monster.monster_c_atk = None;
    monster.monster_c_matk = None;
    let mut draft = Draft {
        job_id: 4255,
        target_id: Some(external.to_string()),
        ..Default::default()
    };
    draft
        .combat_settings
        .insert("monster".into(), serde_json::to_value(&monster).unwrap());
    for (key, value) in [
        ("size", monster.size_id),
        ("element", monster.element_id),
        ("element_lv", monster.element_lv),
        ("race", monster.race_id),
        ("class", monster.class_id),
        ("def", monster.def_after),
        ("defc", monster.def_before),
        ("mdef", monster.mdef_after),
        ("mdefc", monster.mdef_before),
        ("res", monster.res),
        ("mres", monster.mres),
    ] {
        draft.combat_settings.insert(key.into(), json!(value));
    }
    draft
        .combat_settings
        .insert("monster_luk".into(), json!(monster.luck as f64 / 10.0));
    assert!(host.resolve_draft(None, &draft).is_err());
    host.register_verified_monster(monster.clone()).unwrap();
    let temp = Temp::new();
    let output = temp.path("api-target.json");
    // Save the exact typed snapshot and explicit controls. Reopen with a fresh
    // host (no in-memory registry) to prove the V3 project itself is portable.
    host.save_project(&output, None, &draft, None).unwrap();
    let mut reopened = Persistence::new(Some(catalog()));
    reopened.replace_runtime(Some(runtime.clone()));
    let session = reopened.open_project(&output, None).unwrap();
    let project = reopened
        .resolve_draft(Some(&session.id), &session.draft)
        .unwrap();
    assert_eq!(project.combat.get("def"), Some(&json!(monster.def_after)));
    assert_eq!(project.combat["monster"]["monster_base_atk"], json!(20_380));
    assert_eq!(project.combat["monster"]["monster_c_atk"], json!(null));
    assert_eq!(project.combat["monster"]["monster_c_matk"], json!(null));
    let result = runtime
        .calculate_project(&project, None, &runtime.skill_rules, false)
        .unwrap();
    assert!(matches!(result.target_source,ProjectTargetSource::SavedOfficial(id) if id==external));
}

#[test]
fn project_save_name_uses_title_without_path_components() {
    use ro_host_core::persistence::project_save_filename;
    assert_eq!(
        project_save_filename(Some("吉吉超粗德 終極初學者_now.json")),
        "吉吉超粗德 終極初學者_now.json"
    );
    assert_eq!(
        project_save_filename(Some("裝備.json複製")),
        "裝備.json複製.json"
    );
    assert_eq!(project_save_filename(Some("CON")), "_CON.json");
    assert_eq!(project_save_filename(Some("../A\\B")), "_A_B.json");
    assert_eq!(project_save_filename(None), "character.json");
}

#[test]
fn rrf_import_creates_separate_unsaved_native_project() {
    use ro_core::core::io::rrf::{crypt_rrf, Date};
    let mut service = Persistence::new(Some(catalog()));
    service.replace_runtime(Some(test_runtime()));
    let temp = Temp::new();
    let input = temp.path("capture.rrf");
    let date = Date {
        year: 2026,
        month: 12,
        day: 27,
        hour: 1,
        minute: 2,
        second: 3,
    };
    let mut bytes = vec![0; 352];
    bytes[100] = 5;
    bytes[104..106].copy_from_slice(&date.year.to_le_bytes());
    bytes[106] = date.month;
    bytes[107] = date.day;
    bytes[109] = date.hour;
    bytes[110] = date.minute;
    bytes[111] = date.second;
    fn tlv(tag: u16, value: &[u8], bytes: &mut Vec<u8>) {
        bytes.extend(tag.to_le_bytes());
        bytes.extend((value.len() as u32).to_le_bytes());
        bytes.extend(value);
    }
    fn container(index: usize, kind: u16, data: &[u8], bytes: &mut Vec<u8>, date: Date) {
        let start = 112 + index * 10;
        let offset = bytes.len() as u32;
        bytes[start..start + 2].copy_from_slice(&kind.to_le_bytes());
        bytes[start + 2..start + 6].copy_from_slice(&(data.len() as u32).to_le_bytes());
        bytes[start + 6..start + 10].copy_from_slice(&offset.to_le_bytes());
        bytes.extend(crypt_rrf(date, data));
    }
    let mut session = vec![];
    for (tag, value) in [
        (1014, 4255u32),
        (1016, 260),
        (1019, 60),
        (1024, 70),
        (1025, 71),
        (1026, 72),
        (1027, 73),
        (1028, 74),
        (1029, 75),
    ] {
        tlv(tag, &value.to_le_bytes(), &mut session);
    }
    container(0, 3, &session, &mut bytes, date);
    let mut equipment = vec![];
    for i in 0..10 {
        tlv(0x119, &[], &mut equipment);
        tlv(
            0x123,
            &(if i == 8 { 400958u32 } else { 0 }).to_le_bytes(),
            &mut equipment,
        );
        tlv(0x122, &[0; 16], &mut equipment);
        tlv(0x127, &[if i == 8 { 13 } else { 0 }], &mut equipment);
        tlv(0x12b, &[if i == 8 { 4 } else { 0 }], &mut equipment);
        let mut options = [0; 20];
        if i == 8 {
            options[0] = 3;
            options[2] = 7;
        }
        tlv(0x12d, &options, &mut equipment);
        tlv(0x11a, &[], &mut equipment);
    }
    let mut chunks = vec![];
    tlv(4601, &equipment, &mut chunks);
    container(1, 8, &chunks, &mut bytes, date);
    // Synthetic shared-head record: two observed rows are one physical item
    // with identical attachment vector, as allowed by the official slot policy.
    let mut shadow = vec![];
    for i in 0..10 {
        tlv(0x119, &[], &mut shadow);
        let shared = i == 8 || i == 9;
        tlv(
            0x123,
            &(if shared { 430001u32 } else { 0 }).to_le_bytes(),
            &mut shadow,
        );
        let mut sockets = [0; 16];
        if shared {
            sockets[..4].copy_from_slice(&29517u32.to_le_bytes());
            sockets[4..8].copy_from_slice(&310665u32.to_le_bytes());
        }
        tlv(0x122, &sockets, &mut shadow);
        tlv(0x127, &[0], &mut shadow);
        tlv(0x12b, &[0], &mut shadow);
        tlv(0x12d, &[0; 20], &mut shadow);
        tlv(0x11a, &[], &mut shadow);
    }
    let mut shadow_chunks = vec![];
    tlv(4603, &shadow, &mut shadow_chunks);
    container(2, 8, &shadow_chunks, &mut bytes, date);
    fs::write(&input, &bytes).unwrap();
    let previous = service.new_project().unwrap();
    let imported = service.import_replay(&input).unwrap();
    assert_ne!(imported.session.id, previous.id);
    assert_eq!(previous.draft.combat_settings["size"], 0);
    assert_eq!(imported.session.draft.combat_settings["size"], 0);
    let choices =
        ro_host_core::damage_choices::choices(service.runtime().unwrap(), &imported.session.draft);
    let first = choices
        .iter()
        .find(|c| c.formula_available && c.maximum > 0)
        .unwrap();
    assert_eq!(
        imported.session.draft.attack_skill.as_deref(),
        Some(first.id.as_str())
    );
    assert_eq!(imported.session.draft.attack_level, Some(first.maximum));
    assert!(!imported.session.can_save);
    assert!(imported.session.requires_review);
    assert_eq!(imported.session.draft.job_id, 4255);
    assert_eq!(imported.session.draft.base_level, 260);
    assert_eq!(imported.session.draft.stats["STR"], 70);
    let hat = &imported.session.draft.equipment[&10];
    assert_eq!(
        (hat.item_id.as_deref(), hat.refine, hat.grade),
        (Some("400958"), 13, 4)
    );
    assert_eq!(hat.note, "AddExtParam(1, 103, 7)");
    assert_eq!(imported.session.occupied_slots.len(), 1);
    assert_eq!(
        imported
            .session
            .draft
            .equipment
            .values()
            .filter(|p| p.item_id.as_deref() == Some("430001"))
            .count(),
        1
    );
    let all_active = imported
        .session
        .draft
        .equipment
        .values()
        .flat_map(|p| p.cards.iter().chain(&p.enchants))
        .filter_map(|p| p.as_deref())
        .chain(
            imported
                .session
                .draft
                .slot_enchants
                .iter()
                .map(|e| e.item_id.as_str()),
        )
        .collect::<Vec<_>>();
    assert_eq!(all_active.iter().filter(|id| **id == "29517").count(), 1);
    assert_eq!(all_active.iter().filter(|id| **id == "310665").count(), 1);
    assert!(imported
        .warnings
        .iter()
        .any(|w| w.contains("Missing skill list")));
    let saved = service
        .save_project(
            &temp.path("import.json"),
            Some(&imported.session.id),
            &imported.session.draft,
            None,
        )
        .unwrap();
    assert_eq!(saved.draft.equipment[&10], *hat);
    assert!(saved.requires_review);
    let stored = get(&temp.path("import.json"));
    assert_eq!(
        stored["_roitemsearch_combat"]["rrf_import_evidence"]["observations"]["gear"][0]["item"],
        400958
    );
    let reopened = service
        .open_project(&temp.path("import.json"), None)
        .unwrap();
    assert!(reopened.requires_review);
    assert_eq!(reopened.draft.combat_settings["size"], 0);
    let runtime = service.runtime().unwrap();
    let partial = service
        .calculate_draft(
            Some(&reopened.id),
            &reopened.draft,
            None,
            &runtime.skill_rules,
            false,
        )
        .unwrap();
    assert!(!partial.complete());
    assert!(partial.diagnostics.iter().any(|d| matches!(
        d,
        ro_core::core::io::adapters::project_calculation::ProjectDiagnostic::RrfImportOmissions {
            reviewed: false,
            ..
        }
    )));
    let mut reviewed = reopened.draft.clone();
    reviewed.stats.insert("POW".into(), 7);
    service
        .acknowledge_rrf_review(&reopened.id, &reviewed)
        .unwrap();
    let runtime = service.runtime().unwrap();
    let result = service.calculate_draft(
        Some(&reopened.id),
        &reviewed,
        None,
        &runtime.skill_rules,
        false,
    );
    if let Err(error) = result {
        assert!(!error
            .to_string()
            .contains("RRF import has unresolved observations"));
    }
    let reviewed_file = temp.path("reviewed.json");
    let saved = service
        .save_project(&reviewed_file, Some(&reopened.id), &reviewed, None)
        .unwrap();
    assert!(!saved.rrf_review_pending);
    let data = get(&reviewed_file);
    assert_eq!(
        data["_roitemsearch_combat"]["rrf_import_evidence"]["reviewed"],
        true
    );
    assert_eq!(
        data["_roitemsearch_combat"]["rrf_import_evidence"]["observations"]["gear"][0]["item"],
        400958
    );
    assert_eq!(data["stats"]["pow"], 7);
    assert_eq!(fs::read(input).unwrap(), bytes);
    assert!(service.duplicate(&previous.id).is_ok());
}

#[test]
fn native_monster_name_search_and_presets_share_high_id_verified_cache() {
    use ro_host_core::monster_api::{local_monster_names, Provider};
    let temp = Temp::new();
    let mut host = Persistence::new(None);
    host.replace_runtime(Some(test_runtime()));
    assert!(host.runtime().unwrap().monsters.len() >= 1665);
    let mut raw: Value =
        serde_json::from_slice(include_bytes!("../../../../data/monster/21064.json")).unwrap();
    raw["id"] = 22371.into();
    raw["name"] = "verified high ID".into();
    let provider = Provider::DivinePride;
    provider
        .validate_and_cache(
            &temp.0,
            22371,
            &serde_json::to_vec(&raw).unwrap(),
            "test-key",
            None,
        )
        .unwrap();
    // A cache-only identity is unavailable before its bounded exact-file read.
    raw["id"] = 999999.into();
    raw["name"] = "cache only".into();
    provider
        .validate_and_cache(
            &temp.0,
            999999,
            &serde_json::to_vec(&raw).unwrap(),
            "test-key",
            None,
        )
        .unwrap();
    assert!(!host
        .monster_names(&["999999".into()])
        .unwrap()
        .contains_key("999999"));
    let exact = provider
        .offline_lookup(Some(&temp.0), None, 999999)
        .unwrap();
    host.remember_offline_monster_name(provider, exact);
    assert_eq!(
        host.monster_names(&["999999".into()]).unwrap()["999999"],
        "cache only"
    );
    host.refresh_monster_names(
        local_monster_names(&temp.0),
        provider,
        provider.cached_monster_names(&temp.0),
    );
    assert_eq!(
        host.monster_names(&["22371".into()]).unwrap()["22371"],
        "verified high ID"
    );
    let rows = host.monster_presets().unwrap();
    assert_eq!(rows.len(), 512);
    assert!(rows
        .iter()
        .any(|r| r.id == "22371" && r.name == "verified high ID"));
    let rows = host.monster_search("22371").unwrap();
    assert_eq!(rows[0].name, "verified high ID");
    assert_eq!(host.monster_search("GHOUL").unwrap()[0].id, "1036");
    // The official Chinese preset is still searchable when the verified
    // snapshot for the same ID has an English name.
    let primary = host.monster_names(&["21981".into()]).unwrap();
    for query in ["拉斯甘德", "終極拉斯甘德", "Lasgand", "21981"] {
        let hits = host.monster_search(query).unwrap();
        let matching = hits
            .iter()
            .filter(|h| h.id == "21981" && h.kind == "monster")
            .collect::<Vec<_>>();
        assert_eq!(matching.len(), 1, "{query}");
        assert_eq!(matching[0].name, primary["21981"]);
    }

    for locale in ["zh-TW", "en-US"] {
        let names = host
            .monster_names_localized(&["21981".into()], Some(locale))
            .unwrap();
        assert_eq!(
            names["21981"],
            if locale == "zh-TW" {
                "終極拉斯甘德"
            } else {
                "Lasgand"
            }
        );
        for query in ["拉斯甘德", "Lasgand", "21981"] {
            let hits = host.monster_search_localized(query, Some(locale)).unwrap();
            let found = hits.iter().find(|h| h.id == "21981").unwrap();
            assert_eq!(found.name, names["21981"]);
        }
    }
    host.refresh_provider_monster_names(Provider::RagnaPlace, Default::default());
    assert_ne!(
        host.monster_names(&["22371".into()])
            .unwrap()
            .get("22371")
            .map(String::as_str),
        Some("verified high ID")
    );
}

#[test]
fn forced_typed_working_project_and_preset_keep_actual_attachment_kinds() {
    use ro_core::legality::{PlacementMode, Player};
    use ro_host_core::persistence::EquipmentDraft;
    let runtime = test_runtime();
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(runtime));
    let temp = Temp::new();
    let session = host.new_project().unwrap();
    let mut draft = session.draft.clone();
    draft.job_id = 4255;
    draft.base_level = 260;
    draft.job_level = 60;
    let piece: EquipmentDraft = serde_json::from_value(json!({
        "slot": 2, "itemId": "460020", "refine": 0, "grade": 0,
        "cards": [null, "4005", null, null],
        "enchants": ["310853", null, null, null],
        "note": ""
    }))
    .unwrap();
    draft.equipment.insert(2, piece.clone());
    assert!(host.resolve_draft(Some(&session.id), &draft).is_err());
    let player = Player {
        job_id: draft.job_id,
        base_level: 260,
    };
    assert!(host.preview_enhancement(2, "460020", 0, 0, player).is_err());
    assert!(host
        .preview_enhancement_with_mode(2, "460020", 0, 0, player, PlacementMode::Forced)
        .is_ok());
    draft.force = true;
    let native = host.resolve_draft(Some(&session.id), &draft).unwrap();
    assert_eq!(native.combat["editor_force_search"], true);
    let path = temp.path("forced.json");
    let saved = host
        .save_project(&path, Some(&session.id), &draft, None)
        .unwrap();
    let opened = host.open_project(&path, None).unwrap();
    assert_eq!(opened.draft.equipment[&2].cards, piece.cards);
    assert_eq!(opened.draft.equipment[&2].enchants, piece.enchants);
    assert!(opened.draft.force);
    assert_eq!(saved.effective_enhancements.len(), 1);
    let mut strict = opened.draft.clone();
    strict.force = false;
    assert!(host.resolve_draft(Some(&opened.id), &strict).is_err());
    let mut unknown = opened.draft.clone();
    unknown.equipment.get_mut(&2).unwrap().enchants[0] = Some("999999999".into());
    assert!(host.resolve_draft(Some(&opened.id), &unknown).is_err());
    let preset = temp.path("forced-preset.json");
    assert!(host
        .save_equipment_for_player(&preset, 2, &piece, player)
        .is_err());
    assert!(!preset.exists());
    host.save_equipment_for_player_with_mode(&preset, 2, &piece, player, PlacementMode::Forced)
        .unwrap();
    assert!(host.open_equipment_for_player(&preset, 2, player).is_err());
    assert_eq!(
        host.open_equipment_for_player_with_mode(&preset, 2, player, PlacementMode::Forced)
            .unwrap(),
        piece
    );
    // A legacy name-only preset is never promoted to forced placement.
    let legacy = temp.path("legacy.json");
    let shield = host
        .runtime()
        .unwrap()
        .items
        .get(460020)
        .unwrap()
        .display_name();
    put(&legacy, &json!({"equip": shield, "cards": []}));
    assert!(host
        .open_equipment_for_player_with_mode(&legacy, 2, player, PlacementMode::Forced)
        .is_err());
    // Offhand metadata uses actual right-hand source qualification.
    let view = host.preview_enhancement(4, "640034", 0, 0, player).unwrap();
    assert!(view.occupies_offhand);
    assert_eq!(serde_json::to_value(view).unwrap()["occupiesOffhand"], true);
}

#[test]
fn forced_removed_body_keeps_typed_attachments_through_host_roundtrip() {
    use base64::Engine;
    use ro_host_core::persistence::EquipmentDraft;
    let runtime = test_runtime();
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(runtime.clone()));
    let session = host.new_project().unwrap();
    let mut draft = session.draft.clone();
    draft.job_id = 4255;
    draft.base_level = 260;
    draft.job_level = 60;
    draft.force = true;
    let row: EquipmentDraft = serde_json::from_value(json!({
        "itemId": "640034", "refine": 12, "grade": 0,
        "cards": ["4005", null, null, null],
        "enchants": [null, null, null, "310853"], "note": ""
    }))
    .unwrap();
    draft.equipment.insert(4, row.clone());
    let temp = Temp::new();
    let equipped = host
        .save_project(&temp.path("equipped.json"), Some(&session.id), &draft, None)
        .unwrap();
    draft.equipment.get_mut(&4).unwrap().item_id = None;
    let native = host.resolve_draft(Some(&equipped.id), &draft).unwrap();
    assert!(native.equipment.is_empty());
    assert_eq!(native.details.detached_attachments.len(), 2);
    assert!(native.details.slot_enchants.is_empty());
    let result = host
        .calculate_draft(Some(&equipped.id), &draft, None, &runtime.skill_rules, true)
        .unwrap();
    assert_eq!(
        result
            .calculation
            .character
            .special_effects
            .detached_attachments
            .len(),
        2
    );
    let path = temp.path("detached.json");
    host.save_project(&path, Some(&equipped.id), &draft, None)
        .unwrap();
    let reopened = host.open_project(&path, None).unwrap();
    assert_eq!(reopened.draft.equipment[&4].cards, row.cards);
    assert_eq!(reopened.draft.equipment[&4].enchants, row.enchants);
    assert!(reopened.draft.equipment[&4].item_id.is_none());
    let cover = base64::engine::general_purpose::STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=").unwrap();
    let png = temp.path("detached.png");
    fs::write(
        &png,
        ro_core::core::io::png::embed_project_png(&cover, &serde_json::to_value(&native).unwrap())
            .unwrap(),
    )
    .unwrap();
    let png_opened = host.open_project(&png, None).unwrap();
    assert_eq!(png_opened.draft, reopened.draft);
    let mut restored = reopened.draft.clone();
    restored.equipment.get_mut(&4).unwrap().item_id = row.item_id;
    let native = host.resolve_draft(Some(&reopened.id), &restored).unwrap();
    assert!(native.details.detached_attachments.is_empty());
    assert_eq!(native.equipment.len(), 1);
    assert_eq!(native.equipment[0].cards.iter().flatten().count(), 1);
    assert_eq!(native.equipment[0].enchants.iter().flatten().count(), 1);
    let mut trigger_draft = reopened.draft.clone();
    trigger_draft.equipment.get_mut(&4).unwrap().cards[0] = Some("4411".into());
    let choices = host.available_attack_triggers(&trigger_draft).unwrap();
    let selected = choices
        .iter()
        .find(|entry| entry["display"]["itemId"] == 4411)
        .unwrap();
    trigger_draft.attack_selections =
        vec![serde_json::from_value(selected["selection"].clone()).unwrap()];
    assert!(host
        .calculate_draft(
            Some(&reopened.id),
            &trigger_draft,
            None,
            &runtime.skill_rules,
            true
        )
        .is_ok());
    let mut strict = reopened.draft.clone();
    strict.force = false;
    assert!(host
        .calculate_draft(
            Some(&reopened.id),
            &strict,
            None,
            &runtime.skill_rules,
            true
        )
        .is_err());
    let mut invalid = reopened.draft.clone();
    invalid.equipment.get_mut(&4).unwrap().cards[0] = Some("999999999".into());
    assert!(host.resolve_draft(Some(&reopened.id), &invalid).is_err());
}

#[test]
fn removed_real_weapon_card_calculates_in_live_projection() {
    use ro_host_core::status_projection::project_live;
    let runtime = test_runtime();
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(runtime.clone()));
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let opened = host
        .open_project(&root.join("rust/fixtures/real_builds/case-040.json"), None)
        .unwrap();
    let mut draft = opened.draft.clone();
    assert_eq!(draft.equipment[&4].cards[0].as_deref(), Some("300455"));
    assert!(!draft.force);
    draft.equipment.get_mut(&4).unwrap().item_id = None;
    let live =
        |draft: &Draft| project_live(&host, Some(&opened.id), draft, &runtime.skill_rules).unwrap();
    let strict = live(&draft);
    assert_eq!(
        strict.calculation.damage_error.as_deref(),
        Some("slot 4 item Some(ItemId(Official(300455))) socket Some(0): AttachmentWithoutHost")
    );
    assert!(strict.calculation.damage.is_none());

    // The UI body-clear edit now submits both the empty body and force=true.
    // Compare actual displayed damage against the same loadout without the
    // card, with the target explicitly set to Small. No weapon effects remain.
    draft.force = true;
    draft.combat_settings.insert("size".into(), json!(0));
    let view = live(&draft);
    assert!(view.calculation.damage_error.is_none());
    let effects = view.effects.as_ref().unwrap();
    assert!(!effects
        .items
        .iter()
        .any(|i| i.slot == 4 && i.position == "equipment"));
    let card = effects
        .items
        .iter()
        .find(|i| i.slot == 4 && i.item_id == "300455" && i.socket == Some(0))
        .unwrap();
    assert_eq!(card.position, "card");
    assert_eq!(card.rows.len(), 2);
    for id in [
        "damage:physical/size:0/outgoing/percent",
        "damage:magical/size:0/outgoing/percent",
    ] {
        assert!(card
            .rows
            .iter()
            .any(|row| row.id == id && row.display == "+15%"));
    }
    assert!(view
        .issues
        .iter()
        .any(|i| i.code == "attachment_without_host" && !i.blocks_completion()));
    assert_eq!(view.calculation.damage.unwrap().total_max, "288805776");
    draft.equipment.get_mut(&4).unwrap().cards[0] = None;
    assert_eq!(
        live(&draft).calculation.damage.unwrap().total_max,
        "261402246"
    );
}

#[test]
fn selected_buff_levels_roundtrip_and_project_actual_energy_coat() {
    let runtime = test_runtime();
    let gene = String::from(runtime.buffs.restore_status_ids(&[461])[0]);
    let coat = String::from(runtime.buffs.restore_status_ids(&[31])[0]);
    let mut host = Persistence::new(Some(catalog()));
    host.replace_runtime(Some(runtime.clone()));
    let temp = Temp::new();
    let path = temp.path("buff-levels.json");
    let created = host.new_project().unwrap();
    let mut draft = created.draft;
    draft.job_id = 4307;
    draft.base_level = 275;
    draft.job_level = 60;
    draft.selected_buffs = vec![gene.clone(), coat.clone()];
    draft.selected_buff_levels.insert(gene.clone(), 3);
    draft.sp_percent = 60;
    let saved = host
        .save_project(&path, Some(&created.id), &draft, None)
        .unwrap();
    let loaded = host.open_project(&path, None).unwrap();
    assert_eq!(
        saved.draft.selected_buff_levels,
        loaded.draft.selected_buff_levels
    );
    assert_eq!(loaded.draft.selected_buff_levels.get(&gene), Some(&3));
    let projected = ro_host_core::status_projection::project_live(
        &host,
        Some(&loaded.id),
        &loaded.draft,
        &runtime.skill_rules,
    )
    .unwrap();
    let row = projected.buff_order.iter().find(|r| r.id == gene).unwrap();
    assert_eq!(row.level_policy.unwrap().max_level, 5);
    assert_eq!(row.resolved_level, Some(3));
    let policy = row.level_policy.unwrap();
    assert_eq!(row.automatic_level, Some(policy.preset_level));
    // Removing the explicit level must resolve to the advertised automatic
    // value, without changing the underlying skill-level policy.
    let mut automatic = loaded.draft.clone();
    automatic.selected_buff_levels.remove(&gene);
    let automatic_view = ro_host_core::status_projection::project_live(
        &host,
        Some(&loaded.id),
        &automatic,
        &runtime.skill_rules,
    )
    .unwrap();
    let auto_row = automatic_view
        .buff_order
        .iter()
        .find(|r| r.id == gene)
        .unwrap();
    assert_eq!(auto_row.automatic_level, row.automatic_level);
    assert_eq!(auto_row.resolved_level, row.automatic_level);
    let coat = projected.calculation.energy_coat.unwrap();
    assert_eq!(coat.reduction_percent, 18);
    assert_eq!(coat.sp_cost_tenths_percent, 20);
    let mut bad = loaded.draft.clone();
    bad.selected_buff_levels.insert(gene, 6);
    assert!(host.resolve_draft(Some(&loaded.id), &bad).is_err());
}
