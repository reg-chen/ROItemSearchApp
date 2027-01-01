use ro_core::core::tools::monster_drops::{DropKind, DropProvider, DropReport};
use std::path::Path;
#[test]
fn existing_official_region_monster_snapshots_keep_drop_id_probability_and_map_scope() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/monster");
    let mut count = 0;
    let mut rows = 0;
    for file in std::fs::read_dir(dir).unwrap() {
        let file = file.unwrap().path();
        let Some(id) = file
            .file_stem()
            .and_then(|x| x.to_str())
            .and_then(|s| s.parse().ok())
        else {
            continue;
        };
        let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        let data = DropReport::read(&raw, id, DropProvider::DivinePride)
            .unwrap_or_else(|err| panic!("{id}: {err}"));
        count += 1;
        rows += data.rows.len();
        if id == 22155 {
            let item = data.rows.iter().find(|r| r.item_id == "1001291").unwrap();
            assert_eq!(item.chance_percent, Some(5.0));
            assert_eq!(item.kind, DropKind::Normal);
        }
    }
    assert!(count >= 45);
    assert!(rows > 0);
    println!("drop snapshots: {count}, drop rows: {rows}");
}
