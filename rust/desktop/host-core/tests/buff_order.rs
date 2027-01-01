use ro_host_core::{
    persistence::{Draft, LearnedSkillDraft},
    status_projection::project_live,
};
use std::path::Path;
#[test]
fn original_buff_priority_uses_real_profession_chain_and_learned_levels() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data").canonicalize().unwrap();
    let loaded = ro_host_core::startup::LoadedData::load(
        &data,
        std::env::temp_dir().join(format!("ro-buff_order-{}.json", std::process::id())),
    )
    .unwrap();
    let runtime = loaded.runtime;
    let mut persistence = ro_host_core::persistence::Persistence::new(loaded.persistence_catalogs);
    persistence.replace_runtime(Some(runtime.clone()));
    let project = |draft: &Draft| project_live(&persistence, None, draft, &runtime.skill_rules);
    let mut draft = Draft {
        job_id: 4255,
        base_level: 260,
        job_level: 60,
        ..Default::default()
    };
    let baseline = project(&draft).unwrap();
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
    let movement_buff = baseline
        .buff_order
        .iter()
        .find(|row| row.skill_ids.contains(&2478))
        .unwrap();
    assert_eq!(
        movement_buff.id,
        String::from(runtime.buffs.restore_status_ids(&[461])[0])
    );
    assert_eq!(movement_buff.level_policy.unwrap().max_level, 5);
    let smith = baseline
        .buff_order
        .iter()
        .find(|r| r.skill_ids.contains(&387))
        .unwrap();
    assert_eq!(
        smith.id,
        String::from(runtime.buffs.restore_status_ids(&[118])[0])
    );
    assert_ne!(smith.id, movement_buff.id);
    assert!(!movement_buff.dynamic);
    // Literal ordinary foods and NPC buffs use the exact shared effect
    // evaluator/label projection without a selected build activation.
    let strength = baseline
        .buff_order
        .iter()
        .find(|row| row.label == "力量料理")
        .unwrap();
    assert!(strength
        .effect_details
        .iter()
        .any(|effect| effect.display == "+10" && effect.label.contains("STR")));
    let npc = baseline
        .buff_order
        .iter()
        .find(|row| row.label == "露那佛瑪的祝福(攻擊力)")
        .unwrap();
    assert_eq!(npc.group, 4);
    assert_eq!(npc.effect_details.len(), 2);
    assert!(npc
        .effect_details
        .iter()
        .all(|effect| effect.display == "+10%"));
    // Map grouping is a presentation of the real Navi_Mob source and preserves
    // every scoped ID without modifying the underlying combat condition.
    for (prefix, groups) in [
        (
            "原鑽增益",
            vec![("cmd_bhole", 10), ("moc_akhet", 8), ("nif_fild03", 10)],
        ),
        ("金鑽增益", vec![("bl_depth1", 16)]),
        ("黑鑽增益", vec![("for_dun01", 16), ("for_dun02", 16)]),
    ] {
        let buff = baseline
            .buff_order
            .iter()
            .find(|row| row.label.starts_with(prefix))
            .unwrap();
        let actual = buff
            .monster_scope_maps
            .iter()
            .map(|map| (map.map_code.as_str(), map.monster_ids.len()))
            .collect::<Vec<_>>();
        assert_eq!(actual, groups);
        let covered = buff
            .monster_scope_maps
            .iter()
            .flat_map(|map| map.monster_ids.iter().copied())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(covered, buff.monster_scope.iter().copied().collect());
    }
    let mercy = baseline
        .buff_order
        .iter()
        .find(|row| row.label == "慈悲術")
        .unwrap();
    assert!(mercy
        .effect_details
        .iter()
        .any(|effect| effect.label.contains("STR") && effect.display == "+17"));
    // Every modeled catalog rule has either numeric context-free details
    // or a human-readable AST explanation; none relies on raw Lua tooltip.
    let conditional = baseline
        .buff_order
        .iter()
        .filter(|row| !row.source_lines.is_empty() && row.effect_details.is_empty())
        .collect::<Vec<_>>();
    assert!(conditional.len() > 20);
    for row in conditional {
        assert!(!row.rule_description.is_empty(), "{}", row.label);
        assert!(
            row.rule_description
                .iter()
                .all(|line| !line.text.contains("GetSkillLevel(")
                    && !line.text.contains("UseSkill(")
                    && !line.text.contains("AddExtParam(")
                    && !line.text.contains("AddDamage_SKID(")),
            "{}: {:?}",
            row.label,
            row.rule_description
        );
    }
    // The original rule's two target skills and true coefficient are
    // described even when there is no available character level.
    let aura = baseline
        .buff_order
        .iter()
        .find(|row| row.label == "天龍光環")
        .unwrap();
    let rule_text = aura
        .rule_description
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(rule_text.contains("天龍光環 (5210)"), "{rule_text}");
    assert!(rule_text.contains("龍之氣息"), "{rule_text}");
    assert!(rule_text.contains("龍之氣息-水"), "{rule_text}");
    assert!(rule_text.contains("等級 × 10%"), "{rule_text}");
    let aura_id = aura.id.clone();
    // A real Core-evaluated skill level from an explicit equipment note has
    // actual +30% per target. Do not invent this while unchecked.
    let mut dragon = Draft {
        job_id: 4252,
        base_level: 260,
        job_level: 60,
        ..Default::default()
    };
    dragon.selected_buffs.push(aura_id.clone());
    dragon.equipment.insert(
        10,
        ro_host_core::persistence::EquipmentDraft {
            slot: None,
            item_id: None,
            refine: 0,
            grade: 0,
            cards: vec![None; 4],
            enchants: vec![None; 4],
            note: "EnableSkill(5210,3)".into(),
        },
    );
    let active = project(&dragon).unwrap();
    assert_eq!(active.stage, "evaluated", "{:?}", active.warnings);
    let actual = active
        .buff_order
        .iter()
        .find(|row| row.id == aura_id)
        .unwrap();
    assert!(actual.evaluated_effects);
    for skill in ["龍之氣息】", "龍之氣息-水】"] {
        assert!(
            actual
                .effect_details
                .iter()
                .any(|e| e.label.contains(skill) && e.display == "+30%"),
            "{:?}",
            actual.effect_details
        );
    }
    // A genuinely conditional source keeps branching/skill states and
    // the conservative unknown value after a conditional assignment.
    let control = baseline
        .buff_order
        .iter()
        .find(|row| row.label == "精靈控制Lv.1")
        .unwrap();
    let text = control
        .rule_description
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        text.contains("若") && text.contains("魔力拳") && text.contains("依角色／條件數值"),
        "{text}"
    );

    // A newly introduced selectable skill stays at the end even when learned.
    let magnificat = find_id("聖母之頌歌");
    let supplemental = ro_host_core::buff_order::project(&runtime, draft.job_id, [74], &[], None);
    assert_eq!(group(&supplemental, &magnificat), 4);
    let regular = &supplemental.regular;
    let first = regular.iter().position(|row| row.id == npc.id).unwrap();
    let last = regular.iter().position(|row| row.id == magnificat).unwrap();
    assert!(first < last);
    // Actual equipment-granted buffs still qualify for the priority block.
    let enabled = ro_core::loadout::AuxiliaryResult {
        equipment_enabled_skills: vec![74],
        ..Default::default()
    };
    let pinned =
        ro_host_core::buff_order::project(&runtime, draft.job_id, [74], &[], Some(&enabled));
    assert_eq!(group(&pinned, &magnificat), 1);
    // Real source rule for Rescue Angel: the equipment is eligible without
    // check/activation. Its text is source evidence, not inferred from a timer.
    let mut loadout = ro_core::triggers::Loadout::default();
    loadout.items.insert(312405, (0, 0));
    let auxiliary = ro_core::loadout::AuxiliaryResult {
        available_skill_triggers: runtime.skill_triggers.available_rules(&loadout),
        ..Default::default()
    };
    let rescue =
        ro_host_core::buff_order::project(&runtime, draft.job_id, [], &[], Some(&auxiliary));
    let angel = rescue
        .iter()
        .find(|row| row.id == "5076" && row.dynamic)
        .unwrap();
    assert_eq!(angel.skill_ids, vec![5076]);
    let detail = angel
        .source_details
        .iter()
        .find(|source| source.item_id == 312405)
        .unwrap();
    assert_eq!(detail.seconds, Some(300));
    assert_eq!(detail.description, "全屬性魔法傷害 +15%");
    assert_eq!(detail.chance_pct, None);
    assert!(detail.item_name.contains("超級初學者石"));
    assert!(auxiliary.active_skill_triggers.is_empty());

    draft.skills.push(LearnedSkillDraft {
        id: "2206".into(),
        level: 1,
    });
    let p = project(&draft).unwrap();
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

    // The intentionally isolated learned observation exercises the UI ordering,
    // not a complete legal skill tree. Remove it before actual equipment evaluation.
    assert!(!p.complete && p.calculation.damage.is_none());
    draft.skills.clear();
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
    let equipped = project(&draft).unwrap();
    assert_eq!(equipped.stage, "evaluated", "{:?}", equipped.warnings);
    let dynamic = equipped
        .buff_order
        .iter()
        .find(|r| r.id == "276" && r.dynamic)
        .expect("available actual A-grade shield trigger");
    assert_eq!(dynamic.group, 1);
    assert!(dynamic.sources.iter().any(|s| s.contains("上古白金盾-LT")));
    assert!(dynamic
        .source_details
        .iter()
        .any(|detail| detail.item_id == 460133
            && detail.seconds == Some(30)
            && detail.description == "魔法免疫"
            && detail.minimum_grade == 4));
    draft.equipment.get_mut(&3).unwrap().grade = 0;
    let ungraded = project(&draft).unwrap();
    assert_eq!(ungraded.stage, "evaluated");
    assert!(!ungraded
        .buff_order
        .iter()
        .any(|r| r.id == "276" && r.dynamic));
    draft.dynamic_skills.push(276);
    let stale = project(&draft).unwrap();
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
