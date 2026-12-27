use ro_core::core::io::{catalog_search::SearchRequest, runtime_catalog::RuntimeCatalog};
use std::path::Path;
#[test]
fn actual_source_search_and_placement() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let c = RuntimeCatalog::load_with_embedded_profiles(&root.join("../data")).unwrap();
    let search = |value: serde_json::Value| {
        c.search(&serde_json::from_value::<SearchRequest>(value).unwrap())
    };
    let equipment=search(serde_json::json!({"kind":"equipment","query":"491123","player":{"jobId":4255,"baseLevel":260},"slot":7})).unwrap();
    assert_eq!(equipment.rows[0].id, "491123");
    assert_eq!(equipment.rows[0].eligible, Some(true));
    assert!(equipment.rows[0].name.contains("墮落熾天使之戒"));
    let wrong=search(serde_json::json!({"kind":"equipment","query":"491123","player":{"jobId":4255,"baseLevel":260},"slot":8})).unwrap();
    assert_eq!(wrong.rows[0].eligible, Some(false));
    let filtered=search(serde_json::json!({"kind":"equipment","query":"491123","player":{"jobId":4255,"baseLevel":260},"slot":8,"eligibleOnly":true})).unwrap();
    assert_eq!(filtered.total, 0);
    let filtered=search(serde_json::json!({"kind":"equipment","player":{"jobId":4255,"baseLevel":260},"slot":7,"eligibleOnly":true,"limit":3})).unwrap();
    assert_eq!(filtered.rows.len(), 3);
    assert!(filtered.rows.iter().all(|r| r.eligible == Some(true)));
    for (kind, id, socket, expected) in [
        ("card", "4058", 0, true),
        ("card", "4058", 1, false),
        ("enchant", "310853", 3, true),
        ("enchant", "310853", 2, false),
    ] {
        let result = search(serde_json::json!({"kind":kind,"query":id,"hostId":"460020","slot":3,"socket":socket,"player":{"jobId":4255,"baseLevel":260}})).unwrap();
        assert_eq!(result.rows[0].id, id);
        assert_eq!(result.rows[0].eligible, Some(expected));
    }
    let skill=search(serde_json::json!({"kind":"skill","query":"WL_CHAINLIGHTNING","player":{"jobId":4255,"baseLevel":260}})).unwrap();
    assert_eq!(skill.rows[0].id, "2214");
    assert_eq!(skill.rows[0].level, Some(5));
    assert!(!skill.rows[0].name.is_empty());
    let monster = search(serde_json::json!({"kind":"monster","query":"21064"})).unwrap();
    assert_eq!(monster.rows[0].id, "21064");
    assert_eq!(monster.rows[0].eligible, None);
    let rune = search(serde_json::json!({"kind":"rune","query":"冰河武器"})).unwrap();
    assert_eq!(rune.rows[0].id, "1260024");
    let page = search(serde_json::json!({"kind":"equipment","limit":1})).unwrap();
    let next = search(serde_json::json!({"kind":"equipment","limit":1,"offset":1})).unwrap();
    assert!(page.truncated && next.truncated && page.total == next.total);
    assert_ne!(page.rows[0].id, next.rows[0].id);
    assert!(search(serde_json::json!({"kind":"equipment","limit":101})).is_err());
    assert!(search(serde_json::json!({"kind":"enchant","hostId":"bad"})).is_err());
    assert!(search(serde_json::json!({"kind":"card","socket":4})).is_err());
}
