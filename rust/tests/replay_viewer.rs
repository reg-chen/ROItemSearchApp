use ro_core::{
    io::rrf::{read, RawPacket},
    replay::viewer::{Query, ReplayViewer},
};
use serde_json::{json, Value};
fn fixture() -> ro_core::io::rrf::ReplaySnapshot {
    let input: Value =
        serde_json::from_str(include_str!("../fixtures/rrf_synthetic.json")).unwrap();
    let bytes = input["cases"][0]["bytes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_u64().unwrap() as u8)
        .collect::<Vec<_>>();
    read(&bytes).unwrap()
}
fn query(tab: &str) -> Query {
    serde_json::from_value(json!({"file":"test","tab":tab,"chart":"total","source":null,"target":null,"startMs":null,"endMs":null,"cursorMs":null,"page":0,"pageSize":100,"options":{}})).unwrap()
}
#[test]
fn real_reader_to_viewer_observed_hits_and_pagination() {
    let mut snapshot = fixture();
    let mut hit = snapshot.packets[0].clone();
    // Frozen ACT3 fixture: damage=1234, negative offhand ignored.
    hit.time_ms = 100;
    hit.index = 50;
    let mut dual = hit.clone();
    dual.index = 51;
    dual.time_ms = 1500;
    dual.data[22..26].copy_from_slice(&2000i32.to_le_bytes());
    dual.data[29..33].copy_from_slice(&300i32.to_le_bytes());
    let mut zero = hit.clone();
    zero.index = 52;
    zero.time_ms = 2500;
    zero.data[22..26].copy_from_slice(&0i32.to_le_bytes());
    snapshot.packets = vec![hit, dual, zero];
    let viewer = ReplayViewer::from_snapshot("test".into(), "fixture".into(), snapshot).unwrap();
    let mut q = query("history");
    q.page_size = 2;
    let a = viewer.query(&q).unwrap();
    assert_eq!(a.rows.len(), 2);
    assert!(a.has_next);
    assert_eq!(a.rows[0].cells[4], json!("1234"));
    assert_eq!(a.rows[1].cells[4], json!("2000"));
    q.page = 1;
    let b = viewer.query(&q).unwrap();
    assert_eq!(b.rows.len(), 1);
    assert_eq!(b.rows[0].cells[4], json!("300"));
    q.page = 0;
    q.options.zero_damage = true;
    q.page_size = 100;
    let a = viewer.query(&q).unwrap();
    assert_eq!(a.rows.len(), 4);
    assert_eq!(a.rows[3].cells[4], json!("0"));
    q.cursor_ms = Some(100);
    assert_eq!(viewer.query(&q).unwrap().rows.len(), 1);
    q.cursor_ms = None;
    q.target = Some("999".into());
    assert!(viewer.query(&q).unwrap().rows.is_empty());
    q.file = "other".into();
    assert!(viewer.query(&q).is_err());
    let stat = viewer.query(&query("statistics")).unwrap();
    assert_eq!(stat.rows[0].cells[2], json!("3534"));
    assert_eq!(stat.rows[0].cells[3], json!("1234"));
    assert_eq!(stat.rows[1].cells[1], json!("1617"));
    assert!(stat.chart_geometry.is_some());
    let packets = viewer.query(&query("packets")).unwrap();
    assert_eq!(packets.rows.len(), 3);
    assert_eq!(
        packets.rows.iter().map(|r| r.time_ms).collect::<Vec<_>>(),
        vec![Some(100), Some(1500), Some(2500)]
    );
    let detail = viewer.packet_detail(50).unwrap();
    assert!(!detail.unsupported);
    assert!(detail.rows.iter().any(|r| r.id == "damage"));
}
#[test]
fn raw_drop_unknown_source_and_truncated_packet_remains_visible() {
    let mut snapshot = fixture();
    let mut data = vec![0; 24];
    data[..2].copy_from_slice(&0x0addu16.to_le_bytes());
    data[6..10].copy_from_slice(&123u32.to_le_bytes());
    data[13..15].copy_from_slice(&12i16.to_le_bytes());
    data[15..17].copy_from_slice(&34i16.to_le_bytes());
    data[19..21].copy_from_slice(&2i16.to_le_bytes());
    let p = RawPacket {
        record_id: 0,
        time_ms: 100,
        data,
        header: 0x0add,
        index: 0,
        stream_offset: 0,
    };
    let mut truncated = p.clone();
    truncated.index = 1;
    truncated.data.truncate(10);
    snapshot.packets = vec![p, truncated];
    let viewer = ReplayViewer::from_snapshot("test".into(), "fixture".into(), snapshot).unwrap();
    let view = viewer.query(&query("drops")).unwrap();
    assert!(view.unsupported);
    assert_eq!(view.rows.len(), 1);
    assert_eq!(view.rows[0].cells[1], Value::Null);
    assert_eq!(view.rows[0].cells[2], json!("#123"));
    assert_eq!(view.rows[0].cells[3], json!("2"));
    assert_eq!(viewer.query(&query("packets")).unwrap().rows.len(), 2);
    assert!(viewer.packet_detail(1).unwrap().unsupported);
}
