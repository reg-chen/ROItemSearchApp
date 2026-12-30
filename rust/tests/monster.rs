use ro_core::monster::{is_current, presets, Monster, Preset};
use serde::Deserialize;
use serde_json::{json, Value};

const PRESET_DATA: &[u8] = include_bytes!("../../data/monsters.json");

// Explicit, reviewed additions to the frozen preset catalog. No legacy rows
// may be removed, changed or reordered merely to satisfy the comparison.
const ADDED_PRESETS: &[(usize, &str, u32)] = &[(15, "被侵蝕的坦", 22371)];

#[test]
fn preserve_order_and_skip_invalid_presets() {
    let input = br#"[null,{"name":" X ","id":"2"},{"id":0},{"name":"X","id":3}]"#;
    let rows = presets(input);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].source_index, 1);
    assert_eq!(rows[1].source_index, 3);
    assert_eq!(rows[0].name, "X");
    assert_ne!(rows[0].id, rows[1].id);
    assert!(presets(b"{").is_empty());
    assert!(Monster::parse(&Value::Null).is_err());
}

#[test]
fn added_presets_are_name_only_until_verified() {
    let rows: Vec<Value> = serde_json::from_slice(PRESET_DATA).unwrap();
    for &(index, name, id) in ADDED_PRESETS {
        assert_eq!(rows[index], json!({"name": name, "id": id}));
        assert!(!is_current(&rows[index]));
        assert!(Monster::parse_complete_snapshot(&rows[index], id).is_err());
    }
}

#[test]
fn raw_probability_observations_require_valid_numeric_evidence() {
    let current = Monster::parse(&json!({"luk": 0, "agi": 120, "flee": 300})).unwrap();
    assert_eq!(
        (current.raw_luck, current.agility, current.flee),
        (Some(0), Some(120), Some(300))
    );
    let legacy = Monster::parse(&json!({"stats": {"luk": 15, "agi": 20, "flee": 0}})).unwrap();
    assert_eq!(
        (legacy.raw_luck, legacy.agility, legacy.flee),
        (Some(15), Some(20), Some(0))
    );
    for invalid in [
        json!(null),
        json!("20"),
        json!(-1),
        json!(1_000_001),
        json!(2.5),
    ] {
        let parsed =
            Monster::parse(&json!({"luk": invalid, "agi": invalid, "flee": invalid})).unwrap();
        assert_eq!(
            (parsed.raw_luck, parsed.agility, parsed.flee),
            (None, None, None)
        );
    }
}

#[derive(Deserialize)]
struct Reference {
    presets: Vec<Preset>,
    cases: Vec<(Value, bool, Monster)>,
}

#[test]
#[ignore = "requires Python reference export"]
fn compare_monsters() {
    let data = std::fs::read("target/reference/monsters.json").unwrap();
    let reference: Reference = serde_json::from_slice(&data).unwrap();
    let rows = presets(PRESET_DATA);
    assert!(!reference.presets.is_empty());
    assert_eq!(rows.len(), reference.presets.len() + ADDED_PRESETS.len());
    let (legacy, added) = rows.split_at(reference.presets.len());
    assert_eq!(legacy, reference.presets);
    for (actual, &(index, name, id)) in added.iter().zip(ADDED_PRESETS) {
        assert_eq!(
            (actual.source_index, actual.name.as_str(), actual.id.get()),
            (index, name, id)
        );
    }
    assert!(reference.cases.len() >= 126);
    for (input, current, expected) in &reference.cases {
        assert_eq!(is_current(input), *current, "{input}");
        // Python did not expose the three new optional probability inputs.
        // Verify them directly from the unchanged input, then compare every
        // legacy field against the frozen oracle (including scaled LUK).
        let mut actual = Monster::parse(input).unwrap();
        let stats = input["stats"]
            .as_object()
            .map_or(input, |_| &input["stats"]);
        let observation = |key: &str| {
            stats[key]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|&n| n <= 1_000_000)
        };
        assert_eq!(actual.raw_luck.take(), observation("luk"), "{input}");
        assert_eq!(actual.agility.take(), observation("agi"), "{input}");
        assert_eq!(actual.flee.take(), observation("flee"), "{input}");
        assert_eq!(&actual, expected, "{input}");
    }
    println!(
        "Compared {} frozen presets, {} reviewed additions and {} payloads",
        legacy.len(),
        added.len(),
        reference.cases.len()
    );
}
