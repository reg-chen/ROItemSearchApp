#[path = "support/rotation_fixture.rs"]
mod fixture;
use ro_core::rotation::{aspd_interval_ms, simulate_rotation, RotationError};
use serde_json::Value;

#[test]
fn frozen_rotation_events_and_summary() {
    let data: Value = serde_json::from_str(include_str!("../fixtures/rotation.json")).unwrap();
    assert_eq!(data["baseline"], "699d06cb35eac5f1b1651f56493b8877d01a3273");
    let rows = data["synthetic"].as_array().unwrap();
    assert_eq!(rows.len(), 18);
    for row in rows {
        let name = row["name"].as_str().unwrap();
        let skills = fixture::specs(row);
        let result = simulate_rotation(
            &skills,
            fixture::options(row),
            row["aspd_ms"].as_u64().unwrap() as u32,
        );
        if row.get("error").is_some() {
            let expected = match name {
                "zero-interval" => RotationError::ZeroInterval(1),
                "event-limit" => RotationError::EventLimit(4),
                "duplicate-card" => RotationError::DuplicateCard(1),
                "only-auto" => RotationError::NoManualCards,
                "no-active" => RotationError::NoActiveCards,
                _ => panic!("unrecognized error case"),
            };
            assert_eq!(result.unwrap_err(), expected, "{name}");
        } else {
            let actual = result.unwrap_or_else(|e| panic!("{name}: {e}"));
            fixture::verify(&actual, &row["expected"], name);
            for e in actual.events {
                let card = skills.iter().find(|s| s.entry_id == e.entry_id).unwrap();
                assert_eq!(e.skill_id, card.skill_id);
                assert_eq!(e.level, card.level);
                if let Some(id) = e.triggered_by_entry {
                    let primary = skills.iter().find(|s| s.entry_id == id).unwrap();
                    assert_eq!(primary.auto_cast_target, Some(e.entry_id));
                    assert_eq!(e.triggered_by.as_ref(), Some(&primary.skill_id));
                }
            }
        }
    }
    assert_eq!(aspd_interval_ms(194), 140);
    assert_eq!(aspd_interval_ms(-1), 4000);
}

#[test]
fn repeated_skill_frequency_matches_the_frozen_scheduler() {
    use ro_core::{
        aggregation::AggregatedEffects,
        rotation::{repeated_skill_frequency, timing_ms, RotationOptions, RotationSkill},
        timing::{calculate_skill_timing, SkillTimingBase},
    };
    for (cast, gcd, cooldown, aspd, expected) in [
        (0, 85, 300, 193, 300),
        (0, 85, 0, 193, 140),
        (100, 500, 200, 193, 600),
        (200, 100, 700, 190, 900),
    ] {
        let timing = calculate_skill_timing(
            &AggregatedEffects::default(),
            2214,
            1,
            SkillTimingBase {
                fixed_ms: &[cast],
                variable_ms: &[0],
                global_post_ms: &[gcd],
                cooldown_ms: &[cooldown],
            },
            0.0,
            0.0,
        )
        .unwrap();
        let rate = repeated_skill_frequency(&timing, aspd).unwrap();
        assert_eq!(rate.interval_ms, expected);
        assert!((rate.casts_per_second - 1000.0 / expected as f64).abs() < 1e-12);
        let skill = RotationSkill {
            entry_id: 1,
            skill_id: fixture::id(&serde_json::json!(2214)),
            level: 1,
            cast_ms: timing_ms(timing.cast_total_ms).unwrap(),
            gcd_ms: timing_ms(timing.delays.global_post_ms).unwrap(),
            cooldown_ms: timing_ms(timing.delays.cooldown_ms).unwrap(),
            damage: 1.0,
            min_damage: 1.0,
            enabled: true,
            uses_aspd: true,
            auto_cast_target: None,
            auto_only: false,
            motion_ms: None,
        };
        let result =
            simulate_rotation(&[skill], RotationOptions::default(), aspd_interval_ms(aspd))
                .unwrap();
        assert!(result.events.len() >= 2);
        assert_eq!(
            result.events[1].start_ms - result.events[0].start_ms,
            expected
        );
    }
    assert_eq!(timing_ms(85.9), Some(85));
    assert_eq!(timing_ms(f64::NAN), None);
}
