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

#[test]
fn raw_blocks_preserve_ids_and_override_precedence() {
    use ro_core::equipment::{equip_script, twro_blocks};
    use ro_core::script::Statement;
    let base = "Item = {\r\n[9999999999] = {Stat = {2}},\r\n[410211] = {},\r\n}";
    let overrides = include_str!("../../data/USER_EquipmentProperties.lua");
    let blocks = twro_blocks(base, overrides).unwrap();
    assert!(blocks.contains_key(&9_999_999_999));
    let script = equip_script(&blocks[&410211]).unwrap();
    assert_eq!(script.len(), 3);
    assert!(matches!(&script[0].statement, Statement::Assign { name, .. } if name == "temp"));
    assert!(
        matches!(&script[1].statement, Statement::Invoke(call) if call.opcode == "AddExtParam")
    );
}

#[test]
#[ignore = "requires the frozen equipment block export"]
fn compare_all_raw_twro_blocks() {
    use ro_core::effects::{lower_equipment, Action, Instruction, Unit};
    use ro_core::equipment::twro_blocks;
    use ro_core::script::Statement;
    let expected: HashMap<u64, String> =
        serde_json::from_slice(&std::fs::read("target/reference/equipment_blocks.json").unwrap())
            .unwrap();
    let actual = twro_blocks(
        include_str!("../../data/EquipmentProperties.lua"),
        include_str!("../../data/USER_EquipmentProperties.lua"),
    )
    .unwrap();
    assert_eq!(actual.len(), expected.len());
    for (id, block) in &expected {
        assert_eq!(actual.get(id), Some(block), "equipment id {id}");
    }
    println!("Compared {} raw TWRO equipment blocks", actual.len());
    let mut ids: Vec<_> = actual.keys().copied().collect();
    ids.sort_unstable();
    let mut diagnostics = Vec::new();
    let mut semantic_diagnostics = Vec::new();
    let mut semantic_counts = std::collections::BTreeMap::<String, (usize, usize)>::new();
    let mut mapped = 0;
    let mut unmapped = 0;
    let mut unknown_parameters = 0;
    let mut scripts = 0;
    let mut statements = 0;
    for id in ids {
        match ro_core::equipment::equip_script(&actual[&id]) {
            Ok(lines) => {
                if !lines.is_empty() {
                    scripts += 1;
                }
                statements += lines.len();
                let program = lower_equipment(NonZeroU64::new(id).unwrap(), lines);
                for line in program {
                    match line.instruction.as_ref() {
                        Instruction::Mapped(call) => {
                            mapped += 1;
                            semantic_counts
                                .entry(call.call.opcode.clone())
                                .or_default()
                                .0 += 1;
                            if call
                                .actions
                                .iter()
                                .any(|a| matches!(a, Action::Modify(m) if m.unit == Unit::Unknown))
                            {
                                unknown_parameters += 1;
                                semantic_diagnostics.push(serde_json::json!({
                                    "item_id": id, "line": line.line, "source": line.source,
                                    "opcode": call.call.opcode, "error": "unreviewed parameter ID",
                                }));
                            }
                        }
                        Instruction::Unmapped { call, error } => {
                            unmapped += 1;
                            semantic_counts.entry(call.opcode.clone()).or_default().1 += 1;
                            semantic_diagnostics.push(serde_json::json!({
                                "item_id": id, "line": line.line, "source": line.source,
                                "opcode": call.opcode, "error": error,
                            }));
                        }
                        Instruction::Control(Statement::Unsupported(error)) => {
                            diagnostics.push(serde_json::json!({
                                "item_id": id, "line": line.line, "source": line.source,
                                "error": error,
                            }));
                        }
                        Instruction::Control(_) => {}
                    }
                }
            }
            Err(error) => diagnostics.push(serde_json::json!({
                "item_id": id, "error": error,
            })),
        }
    }
    assert!(scripts > 0);
    println!(
        "Inventory: {scripts} nonempty scripts, {statements} statements, {} syntax diagnostics",
        diagnostics.len()
    );
    assert!(mapped > 0);
    println!(
        "Semantic inventory: {mapped} mapped calls, {unmapped} unmapped calls, {unknown_parameters} unreviewed parameter calls, {} distinct opcodes",
        semantic_counts.len()
    );
    for (opcode, (mapped, unmapped)) in &semantic_counts {
        if *unmapped > 0 {
            println!("Unmapped opcode {opcode}: mapped {mapped}, unmapped {unmapped}");
        }
    }
    std::fs::write(
        "target/reference/equipment_semantic_diagnostics.json",
        serde_json::to_vec(&semantic_diagnostics).unwrap(),
    )
    .unwrap();
    std::fs::write(
        "target/reference/equipment_semantic_counts.json",
        serde_json::to_vec(&semantic_counts).unwrap(),
    )
    .unwrap();
    std::fs::write(
        "target/reference/equipment_script_diagnostics.json",
        serde_json::to_vec(&diagnostics).unwrap(),
    )
    .unwrap();
    assert!(diagnostics.is_empty(), "frozen syntax diagnostics");
    assert_eq!(mapped + unmapped, 72_048, "frozen call count changed");
    assert_eq!(
        unmapped,
        0,
        "unmapped calls: {:?}",
        semantic_diagnostics.iter().take(10).collect::<Vec<_>>()
    );
    assert_eq!(unknown_parameters, 0, "unreviewed frozen parameter IDs");
}
