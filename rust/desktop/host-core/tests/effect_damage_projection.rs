use ro_host_core::{
    persistence::{Draft, EquipmentDraft, LearnedSkillDraft},
    status_projection::project_live,
};
use std::path::Path;
fn equipped(id: &str, refine: u8, grade: u8) -> EquipmentDraft {
    EquipmentDraft {
        slot: None,
        item_id: Some(id.into()),
        refine,
        grade,
        cards: vec![None; 4],
        enchants: vec![None; 4],
        note: String::new(),
    }
}
#[test]
fn real_hat_effects_and_damage_menu_source_parity() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data").canonicalize().unwrap();
    let loaded = ro_host_core::startup::LoadedData::load(
        &data,
        std::env::temp_dir().join(format!(
            "ro-effect_damage_projection-{}.json",
            std::process::id()
        )),
    )
    .unwrap();
    let r = loaded.runtime;
    let mut persistence = ro_host_core::persistence::Persistence::new(loaded.persistence_catalogs);
    persistence.replace_runtime(Some(r.clone()));
    let project = |draft: &Draft| project_live(&persistence, None, draft, &r.skill_rules);
    let mut d = Draft {
        job_id: 4255,
        base_level: 260,
        job_level: 60,
        ..Default::default()
    };
    d.equipment.insert(10, equipped("400958", 13, 4));
    d.equipment.get_mut(&10).unwrap().note = "SubDamage_Property(0, 2, 1)".into();
    for id in [
        1, 142, 681, 2005, 2038, 2053, 2478, 107, 93, 108, 5075, 5076, 2214,
    ] {
        d.skills.push(LearnedSkillDraft {
            id: id.to_string(),
            level: if id == 2214 { 3 } else { 1 },
        });
    }
    // The deliberately mixed source skills are a selector test, not a legal character.
    // Evaluate the actual equipment/notes with a legal profile; verify selector
    // visibility separately against the original mixed observations.
    let selector = d.clone();
    d.skills.clear();
    let mut p = project(&d).unwrap();
    let mixed = project(&selector).unwrap();
    p.damage_skills = mixed.damage_skills;
    p.skills = mixed.skills;
    assert_eq!(p.stage, "evaluated", "{:?}", p.warnings);
    let overlay = std::env::temp_dir().join(format!(
        "ro-effect-skill-overlay-{}.json",
        std::process::id()
    ));
    assert!(!overlay.exists());
    let mut store =
        ro_host_core::skill_store::SkillStore::load(&root.join("data"), overlay.clone()).unwrap();
    store.annotate_damage_choices(&mut p.damage_skills);
    assert!(
        p.damage_skills
            .iter()
            .find(|s| s.id == "2214")
            .unwrap()
            .formula_available
    );
    let effects = p.effects.unwrap();
    let note = effects.notes.iter().find(|note| note.slot == 10).unwrap();
    assert!(
        note.rows
            .iter()
            .any(|row| row.label.contains("地") && row.display.contains("1%")),
        "{note:?}"
    );
    assert!(note
        .rows
        .iter()
        .all(|row| row.sources.iter().all(|source| source.id == "note:10")));

    let hat = &effects
        .items
        .iter()
        .find(|s| {
            s.slot == 10 && s.item_id == "400958" && s.position == "equipment" && s.socket.is_none()
        })
        .unwrap()
        .rows;
    for (id, value) in [
        ("parameter:45/global/neutral/flat", "30"),
        ("parameter:47/global/neutral/flat", "10"),
        ("parameter:200/global/neutral/flat", "220"),
        ("parameter:140/global/neutral/percent", "15"),
        ("parameter:237/global/neutral/flat", "10"),
        ("parameter:238/global/neutral/flat", "5"),
        ("parameter:243/global/neutral/flat", "20"),
        (
            "damage:magic_attack_element/element:10/outgoing/percent",
            "16",
        ),
        ("damage:magical/size:0/outgoing/percent", "12"),
        ("damage:magical/size:1/outgoing/percent", "12"),
        ("damage:magical/size:2/outgoing/percent", "12"),
        ("damage:magical/race:9999/outgoing/percent", "12"),
        ("damage:magical/element:10/outgoing/percent", "10"),
        ("fixed_cast/global/neutral/milliseconds", "-500"),
    ] {
        let row = hat
            .iter()
            .find(|r| r.id == id)
            .unwrap_or_else(|| panic!("missing effect {id}: {hat:?}"));
        assert_eq!(row.numerator.as_deref(), Some(value), "{id}");
    }
    assert_eq!(
        hat.iter()
            .find(|r| r.id == "fixed_cast/global/neutral/milliseconds")
            .unwrap()
            .display,
        "-0.500 秒"
    );
    let matk = hat
        .iter()
        .find(|r| r.id == "parameter:200/global/neutral/flat")
        .unwrap();
    assert_eq!(matk.category, "magical");
    assert_eq!(matk.sources.len(), 3);
    assert!(matk.sources.iter().all(|s| s.label.contains("占卜術師帽")));
    assert_eq!(
        hat.iter()
            .find(|r| r.id == "parameter:45/global/neutral/flat")
            .unwrap()
            .category,
        "neutral"
    );
    assert!(effects.sets.is_empty());
    let damage = p.damage_skills.iter().find(|s| s.id == "2214").unwrap();
    assert_eq!(
        (damage.maximum, damage.learned, damage.formula_available),
        (5, Some(3), true)
    );
    for id in [
        1, 142, 681, 2005, 2038, 2053, 2478, 107, 93, 108, 5075, 5076,
    ] {
        assert!(!p.damage_skills.iter().any(|v| v.id == id.to_string()));
        assert!(
            p.skills
                .iter()
                .find(|x| x.id == id.to_string())
                .unwrap()
                .name
                .is_some(),
            "label {id}"
        );
    }
    // The reviewed Core supplement adds exactly these two MG/WL/AG rules;
    // unrelated learned/non-attacking entries remain excluded above.
    for id in ["2204", "5214"] {
        assert!(p
            .damage_skills
            .iter()
            .any(|s| s.id == id && s.formula_available));
    }
    assert_eq!(p.damage_skills.len(), 27);
    store.remove("2214").unwrap();
    let mut disabled = ro_host_core::damage_choices::choices(&r, &d);
    store.annotate_damage_choices(&mut disabled);
    assert!(
        !disabled
            .iter()
            .find(|s| s.id == "2214")
            .unwrap()
            .formula_available
    );
    std::fs::remove_file(overlay).unwrap();
    d.skills.clear();
    d.equipment.insert(6, equipped("470291", 0, 0));
    let set = project(&d).unwrap();
    assert_eq!(set.stage, "evaluated", "{:?}", set.warnings);
    let effects = set.effects.unwrap();
    let combo = effects.sets.iter().find(|s| s.id == "2000004420").unwrap();
    assert!(combo.name.as_deref().unwrap().contains("占卜術師帽"));
    assert_eq!(
        combo
            .members
            .iter()
            .map(|m| m.id.as_str())
            .collect::<Vec<_>>(),
        ["400958", "470291"]
    );
    assert!(combo.members.iter().all(|m| m.present && m.name.is_some()));
    assert_eq!(
        combo
            .rows
            .iter()
            .find(|r| r.id == "damage:magical/class:1/outgoing/percent")
            .unwrap()
            .numerator
            .as_deref(),
        Some("15")
    );
    assert_eq!(
        effects
            .set_total
            .iter()
            .find(|r| r.id == "damage:magical/class:1/outgoing/percent")
            .unwrap()
            .numerator
            .as_deref(),
        Some("15")
    );
    assert!(!effects
        .slots
        .iter()
        .find(|s| s.slot == 10)
        .unwrap()
        .rows
        .iter()
        .any(|r| r.id == "damage:magical/class:1/outgoing/percent"));
}

#[test]
fn real_snow_aura_dark_glacier_combo_source_uses_exact_member_names() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data").canonicalize().unwrap();
    let loaded = ro_host_core::startup::LoadedData::load(
        &data,
        std::env::temp_dir().join(format!(
            "ro-effect_damage_projection-{}.json",
            std::process::id()
        )),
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
    draft.equipment.insert(12, equipped("420523", 0, 0));
    draft.equipment.insert(6, equipped("470198", 11, 4));
    let view = project(&draft).unwrap();
    assert_eq!(view.stage, "evaluated", "{:?}", view.warnings);
    let effects = view.effects.unwrap();
    for rows in [&effects.set_total, &effects.total] {
        let labels = rows
            .iter()
            .flat_map(|r| &r.sources)
            .filter(|s| s.id == "item:2000004270")
            .collect::<Vec<_>>();
        assert!(!labels.is_empty());
        for source in labels {
            assert!(source.label.contains("雪花氣息-LT"), "{source:?}");
            assert!(source.label.contains("黯淡冰晶長靴 [1]"), "{source:?}");
            assert!(!source.label.contains("物品#2000004270"));
        }
    }
}
