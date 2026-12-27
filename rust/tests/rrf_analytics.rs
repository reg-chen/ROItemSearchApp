use ro_core::io::rrf::{
    actor::{decode_actor_entry, decode_group_member},
    container_name, Date, RawPacket, ReplayChunk, ReplayHeader, ReplaySnapshot,
};
use ro_core::replay::{
    source::{Direction, SourceIndex},
    status::{monster_hp_by_hit, target_status_intervals, MarkerKind, StatusKey},
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
fn fixture() -> Value {
    serde_json::from_str(include_str!("../fixtures/rrf_analytics.json")).unwrap()
}
fn bytes(v: &Value) -> Vec<u8> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap() as u8)
        .collect()
}
fn snapshot(f: &Value) -> ReplaySnapshot {
    ReplaySnapshot {
        file_size: 0,
        header: ReplayHeader {
            version: 5,
            signature: vec![],
            date: Date {
                year: 2024,
                month: 2,
                day: 1,
                hour: 0,
                minute: 0,
                second: 0,
            },
            date_unused: 0,
            prefix: vec![],
        },
        containers: vec![],
        packets: f["packets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| RawPacket {
                record_id: 0,
                time_ms: p["time_ms"].as_i64().unwrap() as i32,
                data: bytes(&p["data"]),
                header: p["header"].as_u64().unwrap() as u16,
                index: p["index"].as_u64().unwrap() as usize,
                stream_offset: 0,
            })
            .collect(),
        chunks: f["chunks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                let kind = c["container_type"].as_u64().unwrap() as u16;
                ReplayChunk {
                    container_type: kind,
                    container_name: container_name(kind),
                    chunk_id: c["chunk_id"].as_i64().unwrap() as i16,
                    data: bytes(&c["data"]),
                    index: 0,
                }
            })
            .collect(),
        partial_packet: false,
        partial_chunk: false,
    }
}
#[test]
fn actor_and_party_projection() {
    let f = fixture();
    for entry in f["actors"].as_array().unwrap() {
        let d = bytes(&entry["bytes"]);
        let packet = RawPacket {
            record_id: 0,
            time_ms: 0,
            header: u16::from_le_bytes([d[0], d[1]]),
            data: d,
            index: 0,
            stream_offset: 0,
        };
        let result = decode_actor_entry(&packet).unwrap();
        assert_eq!(result.name, entry["expected"]["name"]);
        for (key, value) in result.fields {
            assert_eq!(json!(value), entry["expected"][key], "{key}");
        }
        assert_eq!(
            json!(result.declared_size),
            entry["expected"]["declared_size"]
        );
    }
    let member = decode_group_member(&bytes(&f["group"]["bytes"])).unwrap();
    assert_eq!(
        serde_json::to_value(member).unwrap(),
        f["group"]["expected"]
    );
}
#[test]
fn frozen_source_attribution() {
    let f = fixture();
    let replay = snapshot(&f);
    let index = SourceIndex::new(&replay);
    for query in f["queries"].as_array().unwrap() {
        let args = &query["args"];
        let dir = match args[5].as_str().unwrap() {
            "before" => Direction::Before,
            "after" => Direction::After,
            _ => Direction::Both,
        };
        let got = index.resolve(
            args[0].as_u64().unwrap() as u32,
            args[1].as_u64().unwrap() as u16,
            args[2].as_i64().unwrap() as i32,
            args[3].as_u64().map(|x| x as usize),
            args[4].as_i64().map(|x| x as i32),
            dir,
        );
        assert_eq!(
            serde_json::to_value(got).unwrap(),
            query["expected"],
            "{args}"
        );
    }
}
fn label(key: StatusKey) -> String {
    match key {
        StatusKey::Body(1) => "石化".into(),
        StatusKey::Health(0) => "中毒".into(),
        StatusKey::Efst(22) => "天使之怒".into(),
        StatusKey::DamageReduction(Some(n)) => format!("減傷 {n}%"),
        other => panic!("synthetic fixture should only include tested statuses: {other:?}"),
    }
}
#[test]
fn frozen_hp_and_status_projection() {
    let f = fixture();
    let replay = snapshot(&f);
    let hp: BTreeMap<_, _> = monster_hp_by_hit(&replay.packets)
        .into_iter()
        .map(|(i, v)| {
            (
                i,
                v.into_iter()
                    .map(|s| json!([s.time_ms, s.hp, s.maximum, s.packet_header]))
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(serde_json::to_value(hp).unwrap(), f["hp"]);
    let status = target_status_intervals(&replay.packets);
    let spans: BTreeMap<_, _> = status
        .spans
        .into_iter()
        .map(|(id, rows)| {
            (
                id,
                rows.into_iter()
                    .map(|(k, v)| {
                        (
                            label(k),
                            v.into_iter()
                                .map(|s| {
                                    json!([
                                        f64::from(s.start_ms) / 1000.,
                                        f64::from(s.end_ms) / 1000.
                                    ])
                                })
                                .collect::<Vec<_>>(),
                        )
                    })
                    .collect::<BTreeMap<_, _>>(),
            )
        })
        .collect();
    let markers: BTreeMap<_, _> = status
        .markers
        .into_iter()
        .map(|(id, rows)| {
            (
                id,
                rows.into_iter()
                    .map(|(k, v)| {
                        (
                            label(k),
                            v.into_iter()
                                .map(|s| {
                                    json!([
                                        f64::from(s.time_ms) / 1000.,
                                        match s.kind {
                                            MarkerKind::End => "end",
                                            MarkerKind::Hit => "hit",
                                        }
                                    ])
                                })
                                .collect::<Vec<_>>(),
                        )
                    })
                    .collect::<BTreeMap<_, _>>(),
            )
        })
        .collect();
    let hits: BTreeMap<_, _> = status
        .hit_states
        .into_iter()
        .map(|(i, v)| {
            let mut labels: Vec<_> = v.into_iter().map(label).collect();
            labels.sort();
            (i, labels)
        })
        .collect();
    assert_eq!(serde_json::to_value(spans).unwrap(), f["spans"]);
    assert_eq!(serde_json::to_value(markers).unwrap(), f["markers"]);
    assert_eq!(serde_json::to_value(hits).unwrap(), f["hit_states"]);
}
