use ro_core::core::io::runtime_catalog::RuntimeCatalog;
use ro_host_core::{
    persistence::LearnedSkillDraft,
    skill_allocation_view::{
        apply, export_allocation, export_allocation_png, import_allocation, prepare_allocation,
        scope_skill_names, scope_skill_timings,
    },
};
use std::path::Path;

#[test]
fn real_snapshot_and_allocation() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let runtime = RuntimeCatalog::load_with_embedded_profiles(&root.join("data")).unwrap();
    let dummy = runtime.monster_snapshot(21064).unwrap();
    assert_eq!(dummy.monster_id, 21064);
    assert_eq!(
        (dummy.size_id, dummy.def_before, dummy.def_after),
        (0, 50, 0)
    );
    assert!(runtime.monster_snapshot(22669).is_err());
    let boss = runtime.monster_snapshot(21981).unwrap();
    assert_eq!(boss.monster_c_atk, Some(30_407));
    let tree = runtime.trees.for_job(4256, &runtime.skills).unwrap();
    let observed = [
        LearnedSkillDraft {
            id: "148".into(),
            level: 1,
        },
        LearnedSkillDraft {
            id: "4294967295".into(),
            level: 1,
        },
    ];
    let timings = scope_skill_timings(&runtime, &tree, &observed);
    let resurrection = &timings["54"];
    assert_eq!(resurrection.len(), 4);
    assert_eq!(
        resurrection
            .iter()
            .map(|row| row.fixed_ms)
            .collect::<Vec<_>>(),
        vec![1200, 800, 400, 0]
    );
    assert_eq!(resurrection[3].global_post_ms, 3000);
    assert_eq!(timings["148"][0].fixed_ms, 800);
    assert!(!timings.contains_key("4294967295"));
    let source = runtime.skill_allocation(4255).unwrap();
    let node = source
        .nodes()
        .find(|n| n.region == 0 && !n.quest && n.requires.is_empty())
        .unwrap();
    let external = LearnedSkillDraft {
        id: "4294967295".into(),
        level: 1,
    };
    let result = apply(&runtime, 4255, vec![external.clone()], Some((node.id, 1))).unwrap();
    assert!(result
        .levels
        .iter()
        .any(|s| s.id == node.id.to_string() && s.level == 1));
    assert_eq!(result.outside, vec![external.clone()]);
    assert!(result.levels.contains(&external));
    let points = ro_host_core::skill_allocation_view::point_summary(&result.report);
    assert_eq!(
        points.total,
        result.report.points.iter().map(|p| p.maximum).sum::<u32>()
    );
    assert_eq!(points.remaining, i64::from(points.total) - 1);

    // Both formats must round-trip the exact allocation, not observations
    // from other jobs or the rendered image itself.
    let dir = std::env::temp_dir().join(format!("ro-skill-files-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let json_path = dir.join("skills.json");
    let png_path = dir.join("skills.png");
    let (file, outside) = prepare_allocation(&runtime, 4255, result.levels.clone()).unwrap();
    assert_eq!(outside, 1);
    // Independent, valid 2240x200 RGB PNG produced by zlib.
    let raster = "iVBORw0KGgoAAAANSUhEUgAACMAAAADICAIAAACLLph4AAAFLUlEQVR42u3BgQAAAADDoPlTH+AKVQEAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAMAbg/QAATKUTxYAAAAASUVORK5CYII=";
    assert_eq!(
        export_allocation(&runtime, 4255, result.levels.clone(), &json_path).unwrap(),
        1
    );
    export_allocation_png(&file, &png_path, raster, true).unwrap();
    let a = import_allocation(&runtime, 4255, vec![external.clone()], &json_path).unwrap();
    let b = import_allocation(&runtime, 4255, vec![external.clone()], &png_path).unwrap();
    assert_eq!(a.result.levels, b.result.levels);
    assert_eq!(a.can_apply, b.can_apply);
    assert_eq!(b.result.outside, vec![external]);
    assert!(import_allocation(&runtime, 4256, vec![], &png_path).is_err());
    let raw = std::fs::read(&png_path).unwrap();
    assert!(ro_core::core::io::png::read_project_png(&raw).is_err());
    assert!(export_allocation_png(&file, &dir.join("bad.png"), "not_png", true).is_err());
    assert!(!dir.join("bad.png").exists());
    let appeared = dir.join("appeared.png");
    std::fs::write(&appeared, b"external").unwrap();
    assert!(export_allocation_png(&file, &appeared, raster, true).is_err());
    assert_eq!(std::fs::read(appeared).unwrap(), b"external");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn skill_window_resolves_inherited_and_independent_names_by_scoped_id() {
    let skills =
        ro_core::skills::SkillIndex::read(include_bytes!("../../../../data/skillneme.csv"))
            .unwrap();
    let levels: Vec<_> = ["1", "142", "681", "4294967295", "001"]
        .into_iter()
        .map(|id| LearnedSkillDraft {
            id: id.into(),
            level: 1,
        })
        .collect();
    let names = scope_skill_names(&skills, &levels);
    assert_eq!(names.get("1").map(String::as_str), Some("基本技能"));
    assert_eq!(names.get("142").map(String::as_str), Some("緊急治療"));
    assert_eq!(names.get("681").map(String::as_str), Some("負重量上升R"));
    assert_eq!(names.len(), 3);
    assert!(!names.contains_key("5460"));
}
