use ro_core::skill_tree::{Node, Requirement, Sources};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;

#[derive(Deserialize)]
struct Fixture {
    sources: Sources,
    chains: HashMap<String, Vec<String>>,
    expected: HashMap<String, Vec<Row>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Row {
    name: String,
    max_level: u16,
    quest_skill: bool,
    requires: Vec<Need>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Need {
    name: String,
    level: u16,
}

#[test]
#[ignore = "requires the frozen Python export generated in the reference job"]
fn compare_all_jobs() {
    let data = std::fs::read("target/reference/skills.json").unwrap();
    let fixture: Fixture = serde_json::from_slice(&data).unwrap();
    assert!(!fixture.expected.is_empty());
    assert_eq!(fixture.chains.len(), fixture.expected.len());
    let mut count = 0;
    for (job, expected) in fixture.expected {
        let actual = fixture.sources.tree(&fixture.chains[&job]).unwrap();
        let rows: Vec<_> = expected
            .into_iter()
            .map(|row| Node {
                code: row.name,
                maximum: row.max_level,
                quest: row.quest_skill,
                requires: row
                    .requires
                    .into_iter()
                    .map(|need| Requirement {
                        code: need.name,
                        level: need.level,
                    })
                    .collect(),
            })
            .collect();
        assert_eq!(actual.len(), rows.len(), "{job}");
        for (left, right) in actual.iter().zip(rows) {
            assert_eq!(left, &right, "{job}");
            count += 1;
        }
    }
    assert!(count > 0);
    println!("Compared {} jobs and {count} rows", fixture.chains.len());
}

#[test]
fn empty_override_clears_defaults_and_replacement_preserves_order() {
    let sources: Sources = serde_json::from_value(json!({
        "positions": {"First":["A","B"], "Second":["A"]},
        "extras": {"Second":["C"]},
        "definitions": {
            "A": {"maximum":5, "quest":false, "defaults":[{"code":"X","level":1}],
                  "overrides":{"JT_FIRST":[{"code":"Y","level":2}],"JT_SECOND":[]}},
            "B": {"maximum":1, "quest":false, "defaults":[{"code":"A","level":3}],
                  "overrides":{"JT_SECOND":[]}},
            "C": {"maximum":1, "quest":false, "defaults":[], "overrides":{}}
        }
    }))
    .unwrap();
    let chain = [String::from("First"), String::from("Second")];
    let first = sources.tree(&chain[..1]).unwrap();
    assert_eq!(first[0].requires[0].code, "Y");
    let rows = sources.tree(&chain).unwrap();
    assert_eq!(rows[0].code, "A");
    assert!(rows[0].requires.is_empty());
    assert_eq!(rows[1].requires[0].level, 3);
    assert!(rows[2].quest);
}
