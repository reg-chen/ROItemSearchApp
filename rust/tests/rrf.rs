use ro_core::io::rrf::{
    packet::{decode_ground_cast, decode_hit},
    read, DeltaMode, IncrementalReader, ReplayError,
};
use serde_json::Value;

fn fixture() -> Value {
    serde_json::from_str(include_str!("../fixtures/rrf_synthetic.json")).unwrap()
}
fn blob(value: &Value) -> Vec<u8> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_u64().unwrap() as u8)
        .collect()
}
#[test]
fn frozen_python_synthetic_snapshot_differential() {
    for case in fixture()["cases"].as_array().unwrap() {
        let decoded = read(&blob(&case["bytes"])).unwrap();
        assert_eq!(
            serde_json::to_value(decoded).unwrap(),
            case["snapshot"],
            "{}",
            case["name"]
        );
    }
}
#[test]
fn observed_hit_packet_differential() {
    let f = fixture();
    let replay = read(&blob(&f["cases"][0]["bytes"])).unwrap();
    for (i, packet) in replay.packets.iter().take(3).enumerate() {
        let hit = decode_hit(packet).unwrap();
        let current = serde_json::to_value(hit).unwrap();
        let old = &f["decoded"][i];
        for key in [
            "skill_id",
            "source_aid",
            "target_did",
            "start_time",
            "attack_mt",
            "attacked_mt",
            "damage",
            "level",
            "hit_count",
            "action",
        ] {
            assert_eq!(current[key], old[key], "{i} {key}");
        }
        if i < 2 {
            assert_eq!(current["damage2"], old["damage2"]);
            assert_eq!(current["is_sp_damage"], old["is_sp_damage"]);
        }
    }
    let cast = serde_json::to_value(decode_ground_cast(&replay.packets[3]).unwrap()).unwrap();
    for key in ["skill_id", "source_aid", "level", "x", "y", "start_time"] {
        assert_eq!(
            cast[key],
            f["decoded"][3][if key == "source_aid" { "sid" } else { key }]
        );
    }
    assert!(decode_hit(&replay.packets[4]).is_none());
    let mut truncated = replay.packets[0].clone();
    truncated.data.pop();
    assert!(decode_hit(&truncated).is_none());
}
#[test]
fn incremental_rewrite_and_partial_header() {
    let f = fixture();
    let data = blob(&f["cases"][1]["bytes"]);
    let mut reader = IncrementalReader::default();
    assert_eq!(reader.poll(&data).unwrap().mode, DeltaMode::Full);
    assert_eq!(reader.poll(&data).unwrap().mode, DeltaMode::None);
    let mut appended = data.clone();
    appended.extend_from_slice(&[0; 10]);
    assert_eq!(reader.poll(&appended).unwrap().packets.len(), 1);
    assert!(reader.poll(&appended[..10]).is_err());
    assert_eq!(reader.poll(&appended).unwrap().mode, DeltaMode::None);
    appended[352] ^= 1; // first record ID changes, final anchor remains stable
    assert_eq!(reader.poll(&appended).unwrap().mode, DeltaMode::Full);
    let mut invalid = data.clone();
    invalid[107] = 30; // February 30
    assert_eq!(read(&invalid), Err(ReplayError::InvalidDate));
    invalid[107] = 29;
    invalid[100] = 4;
    assert_eq!(read(&invalid), Err(ReplayError::UnsupportedVersion(4)));
    assert_eq!(read(&data[..120]), Err(ReplayError::TableIncomplete));
}
