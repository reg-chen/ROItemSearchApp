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
