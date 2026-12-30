use ro_core::stat_points::{allocation_points, next_stat_cost, stat_used};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    level: u16,
    job_id: u32,
    stats: [i64; 12],
    expected: Value,
}
#[test]
fn frozen_stat_and_trait_point_boundaries() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("../fixtures/stat_points.json")).unwrap();
    for case in cases {
        let out = allocation_points(case.level, case.job_id, case.stats).unwrap();
        assert_eq!(
            serde_json::to_value(out).unwrap(),
            case.expected,
            "level {}, job {}",
            case.level,
            case.job_id
        );
    }
}
#[test]
fn closed_form_ordinary_cost_matches_frozen_iterative_rule() {
    for value in 0..1000i64 {
        let expected = (1..value)
            .map(|i| {
                if i < 100 {
                    (i - 1) / 10 + 2
                } else {
                    4 * ((i - 100) / 5) + 16
                }
            })
            .sum::<i64>();
        assert_eq!(stat_used(value), i128::from(expected));
    }
    assert!(allocation_points(275, 4252, [i64::MAX; 12]).is_err());
}

#[test]
fn marginal_cost_uses_the_same_frozen_allocation_rule() {
    for (value, cost) in [
        (0, 0),
        (1, 2),
        (10, 2),
        (11, 3),
        (80, 9),
        (81, 10),
        (99, 11),
        (100, 16),
        (104, 16),
        (105, 20),
        (120, 32),
    ] {
        assert_eq!(next_stat_cost(value), Some(cost), "base stat {value}");
        assert_eq!(
            next_stat_cost(value),
            Some(stat_used(value + 1) - stat_used(value))
        );
    }
    assert_eq!(next_stat_cost(-1), None);
    assert_eq!(next_stat_cost(i64::MAX), None);
}
