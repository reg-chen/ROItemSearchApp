use ro_core::core::io::runtime_catalog::RuntimeCatalog;
use ro_host_core::{
    persistence::LearnedSkillDraft,
    skill_allocation_view::{apply, scope_skill_names},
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
