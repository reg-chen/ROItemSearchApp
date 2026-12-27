use ro_core::equipment::{members, references, Sets};
use ro_core::{Equipment, Id, ItemId};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU64;

fn official(id: u64) -> ItemId {
    ItemId(Id::Official(NonZeroU64::new(id).unwrap()))
}

fn piece(slot: u16, ids: &[u64]) -> Equipment {
    Equipment {
        slot,
        item: official(ids[0]),
        refine: 12,
        grade: 4,
        cards: ids[1..].iter().map(|id| Some(official(*id))).collect(),
        enchants: Vec::new(),
    }
}

#[test]
fn stable_owner_and_socket_identity() {
    let blocks = HashMap::from([
        (1, "Combiitem = {90, 91, 90,}".to_string()),
        (2, "Combiitem={91,90}".to_string()),
        (90, "Item={1,2,3}".to_string()),
        (91, "Item={1,2}".to_string()),
    ]);
    let sets = Sets::read(&blocks).unwrap();
    let mut gear = [piece(10, &[1, 2]), piece(4, &[2])];
    gear[0].enchants = vec![None, Some(ItemId(Id::Custom(3)))];
    assert_eq!(sets.active(&gear).len(), 1);
    gear[0].enchants[1] = Some(official(3));
    for _ in 0..2 {
        let matched: Vec<_> = sets
            .active(&gear)
            .iter()
            .map(|hit| (hit.combo, hit.source, hit.owner.slot))
            .collect();
        assert_eq!(matched, [(91, 2, 4), (90, 2, 4)]);
        gear.reverse();
    }
    let large = references("Combiitem={9999999999}").unwrap();
    assert_eq!(large, [9_999_999_999]);
    assert!(references("Combiitem={bad}").is_err());
    assert_eq!(members("Item={1,1,?,}"), HashSet::from([1]));
}

type Case = (Vec<(u16, Vec<u64>)>, Vec<(u64, u64, u16)>);

#[derive(Deserialize)]
struct Reference {
    blocks: HashMap<u64, String>,
    links: HashMap<u64, Vec<u64>>,
    required: HashMap<u64, HashSet<u64>>,
    cases: Vec<Case>,
}

#[test]
#[ignore = "requires the frozen equipment export"]
fn compare_frozen_sets() {
    let bytes = std::fs::read("target/reference/equipment.json").unwrap();
    let data: Reference = serde_json::from_slice(&bytes).unwrap();
    let sets = Sets::read(&data.blocks).unwrap();
    assert!(!data.required.is_empty());
    assert_eq!(data.cases.len(), data.required.len() * 2);
    for (id, block) in &data.blocks {
        let links = references(block).unwrap();
        assert_eq!(
            links,
            data.links.get(id).cloned().unwrap_or_default(),
            "{id}"
        );
    }
    for (id, expected) in &data.required {
        assert_eq!(&members(&data.blocks[id]), expected, "{id}");
    }
    for (slots, expected) in &data.cases {
        let gear: Vec<_> = slots.iter().map(|(slot, ids)| piece(*slot, ids)).collect();
        let actual: Vec<_> = sets
            .active(&gear)
            .iter()
            .map(|hit| (hit.combo, hit.source, hit.owner.slot))
            .collect();
        assert_eq!(&actual, expected, "{slots:?}");
    }
    println!(
        "Compared {} linked items, {} sets and {} cases",
        data.links.len(),
        data.required.len(),
        data.cases.len()
    );
}
