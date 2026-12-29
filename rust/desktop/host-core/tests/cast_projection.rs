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
