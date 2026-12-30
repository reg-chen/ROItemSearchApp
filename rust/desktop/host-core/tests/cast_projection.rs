use ro_core::{
    aggregation::AggregatedEffects,
    stats::{Stat, StatBreakdown, StatVector},
    status::{calculate_status, Hands, PoolInput, StatusInputs},
    timing::calculate_skill_timing,
};
use ro_host_core::{
    persistence::{Draft, Persistence},
    status_projection,
};
use std::path::Path;

#[test]
fn actual_core_timing_and_aspd_projection() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data").canonicalize().unwrap();
    let loaded = ro_host_core::startup::LoadedData::load(
        &data,
        std::env::temp_dir().join(format!("ro-cast-test-overlay-{}.json", std::process::id())),
    )
    .unwrap();
    let runtime = loaded.runtime;
    let mut persistence = Persistence::new(loaded.persistence_catalogs);
    persistence.replace_runtime(Some(runtime.clone()));
    let draft = Draft {
        job_id: 4255,
        base_level: 260,
        job_level: 60,
        attack_skill: Some("2214".into()),
        attack_level: Some(3),
        stats: [
            ("STR", 10),
            ("AGI", 100),
            ("VIT", 50),
            ("INT", 100),
            ("DEX", 130),
            ("LUK", 30),
            ("POW", 0),
            ("STA", 0),
            ("WIS", 0),
            ("SPL", 0),
            ("CON", 0),
            ("CRT", 0),
        ]
        .into_iter()
        .map(|(k, v)| (k.into(), v))
        .collect(),
        ..Default::default()
    };
    // The native editor projection must reach the same evaluated stage, and
    // exact source timing differs by actual skill level.
    let ui =
        status_projection::project_live(&persistence, None, &draft, &runtime.skill_rules).unwrap();
    assert_eq!(ui.stage, "evaluated", "{:?}", ui.warnings);
    let info = ui.cast_info;
    assert_eq!(info.uninterruptible_cast, Some(false));
    assert_eq!(info.movement.as_ref().unwrap().delay_ms, Some(150));
    let dex = ui
        .rows
        .iter()
        .find(|r| r.stat == "DEX")
        .unwrap()
        .total
        .as_ref()
        .unwrap()
        .parse::<i128>()
        .unwrap();
    let int = ui
        .rows
        .iter()
        .find(|r| r.stat == "INT")
        .unwrap()
        .total
        .as_ref()
        .unwrap()
        .parse::<i128>()
        .unwrap();
    assert_eq!(info.no_cast.as_ref().unwrap().total_dex, dex.to_string());
    assert!(info.aspd.as_ref().unwrap().attacks_per_second > 0.0);
    let timing = info
        .timing
        .as_ref()
        .expect("2214 has official timing source");
    assert_eq!((timing.skill_id.as_str(), timing.level), ("2214", 3));
    let mut stats = StatBreakdown::new(
        StatVector::default(),
        StatVector::default(),
        StatVector::default(),
        StatVector::default(),
    )
    .unwrap();
    for r in &ui.rows {
        let k = Stat::ALL
            .iter()
            .copied()
            .find(|s| format!("{s:?}").eq_ignore_ascii_case(r.stat))
            .unwrap() as usize;
        stats.total.0[k] = r.total.as_ref().unwrap().parse().unwrap();
        stats.base.0[k] = r.base.parse().unwrap();
    }
    let effects = AggregatedEffects::default();
    let actual_timing = calculate_skill_timing(
        &effects,
        2214,
        3,
        runtime.skill_timing.as_ref().unwrap().get(2214).unwrap(),
        dex as f64,
        int as f64,
    )
    .unwrap();
    let actual_status = calculate_status(
        &runtime.job_status,
        StatusInputs {
            job_id: 4255,
            base_level: 260,
            hp: PoolInput::default(),
            sp: PoolInput::default(),
            use_logout_values: false,
        },
        Hands::default(),
        &stats,
        &effects,
    )
    .unwrap();
    let direct = info;
    assert_eq!(
        direct.timing.as_ref().unwrap().fixed_ms,
        actual_timing.fixed.final_ms
    );
    assert_eq!(
        direct.timing.as_ref().unwrap().variable_ms,
        actual_timing.variable.final_ms
    );
    assert_eq!(
        direct.timing.as_ref().unwrap().global_post_ms,
        actual_timing.delays.global_post_ms
    );
    let projected = direct.timing.as_ref().unwrap();
    let direct_aspd = actual_status.aspd.unwrap();
    assert_eq!(
        projected.frequency,
        ro_core::rotation::repeated_skill_frequency(&actual_timing, direct_aspd.capped_int)
    );
    let projected_aspd = direct.aspd.as_ref().unwrap();
    assert_eq!(
        projected_aspd.early_rate_percent,
        direct_aspd.cat1_rate * 100.0
    );
    assert_eq!(projected_aspd.early_flat, direct_aspd.cat1_flat);
    assert_eq!(
        projected_aspd.general_rate_percent,
        direct_aspd.cat2_rate * 100.0
    );
    assert_eq!(projected_aspd.general_flat, direct_aspd.cat2_flat);

    assert_eq!(
        projected.fixed_flat_delta_ms,
        actual_timing.fixed.flat_delta_ms
    );
    assert_eq!(
        projected.fixed_percent_delta,
        actual_timing.fixed.percent_delta
    );
    assert_eq!(
        projected.variable_equipment_percent_delta,
        actual_timing.variable.equipment_percent_delta
    );
    assert_eq!(
        projected.global_post_percent_delta,
        actual_timing.delays.global_post_percent_delta
    );
    assert_eq!(
        projected.cooldown_flat_delta_ms,
        actual_timing.delays.cooldown_flat_delta_ms
    );
    assert_eq!(
        direct.timing.as_ref().unwrap().cooldown_ms,
        actual_timing.delays.cooldown_ms
    );
    assert_eq!(
        direct.aspd.as_ref().unwrap().rounded,
        actual_status.aspd.unwrap().rounded
    );
    assert_eq!(
        direct.no_cast.as_ref().unwrap().score,
        actual_status.no_cast.score.to_string()
    );
    let mut movement = draft.clone();
    movement.combat_settings.insert(
        "movement".into(),
        serde_json::json!({"jelly":true,"mount":"standard","consumable_ids":[12016,662]}),
    );
    let saved = persistence.resolve_draft(None, &movement).unwrap();
    let restored =
        ro_core::io::project_json::NativeProject::decode(&saved.encode().unwrap()).unwrap();
    assert_eq!(
        restored.combat["movement"],
        movement.combat_settings["movement"]
    );
    let moving =
        status_projection::project_live(&persistence, None, &movement, &runtime.skill_rules)
            .unwrap();
    assert_eq!(
        serde_json::to_value(&moving.calculation.damage).unwrap(),
        serde_json::to_value(&ui.calculation.damage).unwrap()
    );
    assert_eq!(
        serde_json::to_value(moving.calculation.defense).unwrap(),
        serde_json::to_value(ui.calculation.defense).unwrap()
    );
    let move_info = moving.cast_info.movement.expect("Core movement report");
    assert_eq!(move_info.delay_ms, Some(60));
    assert_eq!(move_info.speed_percent, Some(250.0));
    assert_eq!(move_info.modifier_percent, Some(160.0));
    assert!(move_info
        .sources
        .iter()
        .any(|s| s.id == Some(12016) && s.delay_reduction == Some(60)));
    assert!(move_info
        .sources
        .iter()
        .any(|s| s.id == Some(662) && s.delay_reduction == Some(25)));
    assert_eq!(
        moving
            .buff_order
            .iter()
            .filter(|r| matches!(
                r.movement,
                Some(ro_core::core::calculation::movement::BuffMovement::Consumable { .. })
            ))
            .count(),
        3
    );
    // A persisted contradictory selection must not apply any AGI/ASPD
    // effects under Quagmire, even if it did not originate in the UI.
    let mut agi = draft.clone();
    agi.selected_buffs = runtime
        .buffs
        .displays()
        .filter(|r| r.skill_ids.contains(&29))
        .map(|r| String::from(r.id))
        .collect();
    assert_eq!(agi.selected_buffs.len(), 1);
    let boosted =
        status_projection::project_live(&persistence, None, &agi, &runtime.skill_rules).unwrap();
    assert_eq!(boosted.cast_info.movement.unwrap().delay_ms, Some(112));
    agi.combat_settings
        .insert("movement".into(), serde_json::json!({"debuff":"quagmire"}));
    let cancelled =
        status_projection::project_live(&persistence, None, &agi, &runtime.skill_rules).unwrap();
    agi.selected_buffs.clear();
    let without =
        status_projection::project_live(&persistence, None, &agi, &runtime.skill_rules).unwrap();
    assert_eq!(
        serde_json::to_value(cancelled.rows).unwrap(),
        serde_json::to_value(without.rows).unwrap()
    );
    assert_eq!(
        serde_json::to_value(cancelled.cast_info.aspd).unwrap(),
        serde_json::to_value(without.cast_info.aspd).unwrap()
    );
    assert_eq!(cancelled.cast_info.movement.unwrap().delay_ms, Some(225));
    let mut selected_item = draft.clone();
    selected_item.selected_buffs = runtime
        .buffs
        .displays()
        .filter(|r| {
            matches!(
                r.movement,
                Some(
                    ro_core::core::calculation::movement::BuffMovement::Consumable {
                        item_id: 12016,
                        ..
                    }
                )
            )
        })
        .map(|r| String::from(r.id))
        .collect();
    assert_eq!(selected_item.selected_buffs.len(), 1);
    let result =
        status_projection::project_live(&persistence, None, &selected_item, &runtime.skill_rules)
            .unwrap();
    assert_eq!(result.cast_info.movement.unwrap().delay_ms, Some(60));
    let mut protected = draft.clone();
    protected.selected_buffs = runtime
        .buffs
        .restore_legacy_ids(&[1065])
        .into_iter()
        .map(String::from)
        .collect();
    assert_eq!(protected.selected_buffs.len(), 1);
    let cast =
        status_projection::project_live(&persistence, None, &protected, &runtime.skill_rules)
            .unwrap()
            .cast_info;
    assert_eq!(cast.uninterruptible_cast, Some(true));
    assert_eq!(
        ro_host_core::cast_projection::CastProjection::unavailable().uninterruptible_cast,
        None
    );
    let mut no_skill = draft.clone();
    no_skill.attack_skill = None;
    no_skill.attack_level = None;
    let no = status_projection::project_live(&persistence, None, &no_skill, &runtime.skill_rules)
        .unwrap()
        .cast_info;
    assert!(no.aspd.is_some() && no.timing.is_none());
    assert_eq!(no.timing_error.as_deref(), Some("no_skill_selected"));
}

#[test]
fn old_selected_cart_boost_has_a_movement_level_without_granting_the_skill() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let dir = std::env::temp_dir().join(format!("ro-cart-preset-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let loaded =
        ro_host_core::startup::LoadedData::load(&root.join("data"), dir.join("overlay.json"))
            .unwrap();
    let runtime = loaded.runtime;
    let mut persistence = Persistence::new(loaded.persistence_catalogs);
    persistence.replace_runtime(Some(runtime.clone()));
    // A real anonymized Super Novice project has Pushcart Lv.10 but no
    // Genetic Cart Boost grant. Simulate the legacy manual Buff checkbox.
    let mut legacy: serde_json::Value = serde_json::from_slice(
        &std::fs::read(root.join("rust/fixtures/real_builds/case-003.json")).unwrap(),
    )
    .unwrap();
    legacy["buff"] = serde_json::json!("3,118");
    let path = dir.join("legacy.json");
    std::fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();
    let session = persistence.open_project(&path, None).unwrap();
    let ui = status_projection::project_live(
        &persistence,
        Some(&session.id),
        &session.draft,
        &runtime.skill_rules,
    )
    .unwrap();
    let report = ui.cast_info.movement.expect("legacy movement projection");
    let boost = report.sources.iter().find(|s| s.id == Some(2478)).unwrap();
    assert_eq!(boost.level, Some(5));
    assert_eq!(boost.reason, "selected_buff_preset");
    assert_eq!(
        report
            .sources
            .iter()
            .find(|s| s.id == Some(39))
            .unwrap()
            .level,
        Some(10)
    );
    assert_ne!(report.reason, Some("activation_unconfirmed"));
    std::fs::remove_dir_all(dir).unwrap();
}
