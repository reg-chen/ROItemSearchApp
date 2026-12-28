use ro_core::core::io::runtime_catalog::RuntimeCatalog;
use ro_host_core::{
    persistence::{Draft, LearnedSkillDraft},
    status_projection::project,
};
use std::path::Path;
#[test]
fn original_buff_priority_uses_real_profession_chain_and_learned_levels() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let runtime = RuntimeCatalog::load_with_embedded_profiles(&root.join("data")).unwrap();
    let mut draft = Draft {
        job_id: 4255,
        base_level: 260,
        job_level: 60,
        ..Default::default()
    };
    let baseline = project(&runtime, &draft).unwrap();
    assert_eq!(baseline.stage, "evaluated");
    let find_id = |label: &str| {
        String::from(
            runtime
                .buffs
                .displays()
                .find(|r| r.label == label)
                .unwrap()
                .id,
        )
    };
    let magic = find_id("魔力增幅");
    let learned = find_id("魔法省悟");
    let other = find_id("波利蛋糕");
    let group = |order: &ro_host_core::buff_order::BuffOrder, id: &str| {
        order.iter().find(|r| r.id == id).unwrap().group
    };
    assert_eq!(group(&baseline.buff_order, &magic), 2); // predecessor High Wizard
    assert_eq!(group(&baseline.buff_order, &learned), 2); // predecessor Warlock
    assert_eq!(group(&baseline.buff_order, &other), 4);
    draft.skills.push(LearnedSkillDraft {
        id: "2206".into(),
        level: 1,
    });
    let p = project(&runtime, &draft).unwrap();
    assert_eq!(p.stage, "evaluated");
    assert_eq!(group(&p.buff_order, &learned), 0);
    assert_eq!(group(&p.buff_order, &magic), 2);
    assert_eq!(group(&p.buff_order, &other), 4);
    assert!(p.buff_order.priority.iter().all(|r| r.group < 4));
    assert!(p.buff_order.regular.iter().all(|r| r.group == 4));
    assert!(p
        .buff_order
        .priority
        .windows(2)
        .all(|w| w[0].group <= w[1].group));
    let wire = serde_json::to_value(&p.buff_order).unwrap();
    assert!(wire["priority"].is_array() && wire["regular"].is_array());
    assert!(wire.get("rows").is_none());
    assert!(p
        .buff_order
        .iter()
        .all(|r| !r.label.is_empty() && !r.category.is_empty()));
    for i in 0..5 {
        let ordered = p
            .buff_order
            .iter()
            .filter(|r| r.group == i && !r.dynamic)
            .map(|r| r.id.clone())
            .collect::<Vec<_>>();
        let original = runtime
            .buffs
            .displays()
            .map(|r| String::from(r.id))
            .filter(|id| ordered.contains(id))
            .collect::<Vec<_>>();
        assert_eq!(ordered, original);
    }

    // Actual shield rule: A-grade 460133 supplies a dynamic skill 276.
    draft.equipment.insert(
        3,
        ro_host_core::persistence::EquipmentDraft {
            slot: None,
            item_id: Some("460133".into()),
            refine: 0,
            grade: 4,
            cards: vec![None; 4],
            enchants: vec![None; 4],
            note: String::new(),
        },
    );
    let equipped = project(&runtime, &draft).unwrap();
    assert_eq!(equipped.stage, "evaluated", "{:?}", equipped.warnings);
    let dynamic = equipped
        .buff_order
        .iter()
        .find(|r| r.id == "276" && r.dynamic)
        .expect("available actual A-grade shield trigger");
    assert_eq!(dynamic.group, 1);
    assert!(dynamic.sources.iter().any(|s| s.contains("上古白金盾-LT")));
    draft.equipment.get_mut(&3).unwrap().grade = 0;
    let ungraded = project(&runtime, &draft).unwrap();
    assert_eq!(ungraded.stage, "evaluated");
    assert!(!ungraded
        .buff_order
        .iter()
        .any(|r| r.id == "276" && r.dynamic));
    draft.dynamic_skills.push(276);
    let stale = project(&runtime, &draft).unwrap();
    assert!(stale
        .buff_order
        .regular
        .iter()
        .any(|r| r.id == "276" && r.dynamic && r.stale));
    assert!(!stale
        .buff_order
        .priority
        .iter()
        .any(|r| r.id == "276" && r.dynamic));
}
