use ro_core::monster::{is_current, presets, Monster, Preset};
use serde::Deserialize;
use serde_json::Value;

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
    let rows = presets(include_bytes!("../../data/monsters.json"));
    assert!(!rows.is_empty());
    assert_eq!(rows, reference.presets);
    assert!(reference.cases.len() >= 126);
    for (input, current, expected) in &reference.cases {
        assert_eq!(is_current(input), *current, "{input}");
        assert_eq!(&Monster::parse(input).unwrap(), expected, "{input}");
    }
    println!(
        "Compared {} presets and {} payloads",
        rows.len(),
        reference.cases.len()
    );
}
