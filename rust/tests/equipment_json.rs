use ro_core::core::io::{
    adapters::{enchant_routes::EnchantRoutes, names::NameIndex, plan::Scope},
    equipment_json::{read_equipment, write_equipment, MARKER, SCHEMA, VERSION},
    project_json::StoredId,
};
use serde_json::{json, Value};
use std::{fs, path::Path, sync::LazyLock};

static CATALOG: LazyLock<NameIndex> = LazyLock::new(|| {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
    NameIndex::from_iteminfo(
        &fs::read_to_string(root.join("iteminfo_new.lua")).unwrap(),
        &fs::read_to_string(root.join("USER_iteminfo_new.lua")).unwrap(),
    )
    .unwrap()
});
static ROUTES: LazyLock<EnchantRoutes> = LazyLock::new(|| {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
    EnchantRoutes::read(
        &fs::read_to_string(root.join("ItemDBNameTbl.lua")).unwrap(),
        &fs::read_to_string(root.join("EnchantList.lua")).unwrap(),
    )
    .unwrap()
});
const LEGACY: &[u8] = include_bytes!("../fixtures/legacy_equipment.json");
const WEAPON: u64 = 550089;
const CARD: u64 = 300455;
const ENCHANTS: [u64; 3] = [311458, 311294, 311224];
// Explicit fixture-scoped placement gate, not an implementation of general
// equipment legality. These IDs and positions are the original provided preset;
// the eventual host supplies its actual complete Core policy.
fn fixture_policy(scope: &Scope, id: u64) -> bool {
    match scope {
        Scope::Equipment { slot: 4 } => id == WEAPON,
        Scope::Attachment {
            slot: 4,
            socket,
            host: Some(WEAPON),
        } => [
            *socket == 0 && id == CARD,
            *socket == 1 && id == ENCHANTS[0],
            *socket == 2 && id == ENCHANTS[1],
            *socket == 3 && id == ENCHANTS[2],
        ]
        .into_iter()
        .any(|x| x),
        _ => false,
    }
}
fn expected() -> Value {
    json!({(MARKER):{"schema":SCHEMA,"version":VERSION},"equipment":{"slot":4,"item":WEAPON,"refine":14,"grade":4,"cards":[CARD,null,null,null],"enchants":[null,ENCHANTS[0],ENCHANTS[1],ENCHANTS[2]]},"note":""})
}
fn bytes(v: &Value) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}
#[test]
fn supplied_legacy_weapon_migrates_exact_ids_positions_and_roundtrips_new_format() {
    assert_eq!(CATALOG.socket_count(WEAPON), Some(1));
    let preset = read_equipment(LEGACY, 4, &CATALOG, Some(&ROUTES), fixture_policy).unwrap();
    assert_eq!(preset.equipment.item, StoredId::Official(WEAPON));
    let encoded = write_equipment(&preset, 4, &CATALOG, fixture_policy).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&encoded).unwrap(),
        expected()
    );
    assert_eq!(
        read_equipment(&encoded, 4, &CATALOG, None, fixture_policy).unwrap(),
        preset
    );
    // The ItemDBNameTbl resource-code mapping disagrees with iteminfo; a
    // unique authoritative localized-name lookup must not substitute 311347.
    assert_eq!(
        preset.equipment.enchants[1],
        Some(StoredId::Official(311458))
    );
}
#[test]
fn notes_and_physical_holes_without_compaction() {
    let mut old: Value = serde_json::from_slice(LEGACY).unwrap();
    old["note"] = json!("保留加成\nfoo(3)\n");
    old["cards"] = json!(["可波卡片", null, "雪花魔力(幻影靈魂魔法)"]);
    let preset = read_equipment(&bytes(&old), 4, &CATALOG, None, fixture_policy).unwrap();
    assert_eq!(preset.note, "保留加成\nfoo(3)\n");
    assert_eq!(
        preset.equipment.enchants,
        [None, None, Some(StoredId::Official(311294)), None]
    );
    let file = write_equipment(&preset, 4, &CATALOG, fixture_policy).unwrap();
    assert_eq!(
        read_equipment(&file, 4, &CATALOG, None, fixture_policy).unwrap(),
        preset
    );
    let mut native = expected();
    native["equipment"]["cards"] = json!([CARD]);
    native["equipment"]["enchants"] = json!([]);
    let pad = read_equipment(&bytes(&native), 4, &CATALOG, None, fixture_policy).unwrap();
    assert_eq!(
        pad.equipment.cards,
        [Some(StoredId::Official(CARD)), None, None, None]
    );
    assert_eq!(pad.equipment.enchants, [None, None, None, None]);
}
#[test]
fn native_format_and_policy_reject_invalid_or_unsupported_values() {
    for (pointer, value) in [
        (
            "/_roitemsearch_equipment/schema",
            json!("ROItemSearchApp.CharacterBuild"),
        ),
        ("/_roitemsearch_equipment/version", json!(2)),
        ("/equipment/slot", json!(3)),
        ("/equipment/item", json!(0)),
        ("/equipment/item", json!(u64::MAX)),
        (
            "/equipment/item",
            json!("custom:1234567890abcdef1234567890abcdef"),
        ),
        ("/equipment/refine", json!(21)),
        ("/equipment/grade", json!(5)),
        ("/equipment/cards", json!([CARD, null, null, null, null])),
        ("/equipment/cards", json!([CARD, ENCHANTS[0], null, null])),
        ("/equipment/cards", json!([null, ENCHANTS[0], null, null])),
        ("/equipment/enchants", json!([CARD, null, null, null])),
        ("/equipment/enchants/2", json!(CARD)),
        ("/equipment/enchants/2", json!(u64::MAX)),
        ("/note", json!(3)),
    ] {
        let mut bad = expected();
        *bad.pointer_mut(pointer).unwrap() = value;
        assert!(
            read_equipment(&bytes(&bad), 4, &CATALOG, None, fixture_policy).is_err(),
            "{pointer}"
        );
    }
    let mut bad = expected();
    bad["region"] = json!("TWRO");
    assert!(read_equipment(&bytes(&bad), 4, &CATALOG, None, fixture_policy).is_err());
    let duplicate = String::from_utf8(bytes(&expected()))
        .unwrap()
        .replace("\"slot\":4", "\"slot\":4,\"slot\":4");
    assert!(read_equipment(duplicate.as_bytes(), 4, &CATALOG, None, fixture_policy).is_err());
    let mut preset = read_equipment(LEGACY, 4, &CATALOG, None, fixture_policy).unwrap();
    preset.equipment.cards[2] = Some(StoredId::Official(CARD));
    assert!(write_equipment(&preset, 4, &CATALOG, fixture_policy).is_err());
    for slot in [0, 3, 100, 101, 102, 999] {
        assert!(read_equipment(LEGACY, slot, &CATALOG, None, fixture_policy).is_err());
    }
}
#[test]
fn legacy_import_never_guesses_missing_ambiguous_or_wrong_location() {
    let mut catalog = NameIndex::from_iteminfo(
        r#"
[1] = {
 identifiedDisplayName = "Duplicate",
 slotCount = 1,
},
[2] = {
 identifiedDisplayName = "Duplicate",
 slotCount = 1,
},
[3] = {
 identifiedDisplayName = "Attachment",
 slotCount = 0,
},
[4] = {
 identifiedDisplayName = "Attachment",
 slotCount = 0,
}
"#,
        "",
    )
    .unwrap();
    // Both hosts match, never choose the first.
    let original =
        json!({"equip":"Duplicate [1]","cards":["Attachment"],"note":"","refine":"2","grade":"N"});
    assert!(
        read_equipment(&bytes(&original), 4, &catalog, None, |_, _| true)
            .unwrap_err()
            .contains("Ambiguous")
    );
    // Scope restricts host but attachment remains ambiguous.
    let gate = |scope: &Scope, id| match scope {
        Scope::Equipment { slot: 4 } => id == 1,
        Scope::Attachment {
            host: Some(1),
            socket: 0,
            slot: 4,
        } => matches!(id, 3 | 4),
        _ => false,
    };
    assert!(read_equipment(&bytes(&original), 4, &catalog, None, gate)
        .unwrap_err()
        .contains("cards[0]"));
    let mut explicit = original.clone();
    explicit["cards"][0] = json!("Attachment (ID:3)");
    let migrated = read_equipment(&bytes(&explicit), 4, &catalog, None, gate).unwrap();
    assert_eq!(migrated.equipment.cards[0], Some(StoredId::Official(3)));
    explicit["cards"][0] = json!("Attachment (ID:1)");
    assert!(read_equipment(&bytes(&explicit), 4, &catalog, None, gate).is_err());
    explicit["cards"][0] = json!("Missing");
    assert!(read_equipment(&bytes(&explicit), 4, &catalog, None, gate).is_err());
    catalog.add_alias(9, "No slot metadata").unwrap();
    assert!(read_equipment(
        &bytes(&json!({"equip":"No slot metadata"})),
        4,
        &catalog,
        None,
        |_, _| true
    )
    .is_err());
    for (field, v) in [
        ("refine", json!(-1)),
        ("refine", json!("abc")),
        ("refine", json!(1.5)),
        ("grade", json!("S")),
        ("cards", json!([null, null, null, null, null])),
    ] {
        let mut legacy: Value = serde_json::from_slice(LEGACY).unwrap();
        legacy[field] = v;
        assert!(read_equipment(&bytes(&legacy), 4, &CATALOG, None, fixture_policy).is_err());
    }
    assert!(read_equipment(LEGACY, 4, &CATALOG, None, |_, _| false).is_err());
}

#[test]
fn equipment_without_attachments_accepts_empty_or_omitted_positions() {
    for cards in [None, Some(json!([])), Some(json!(["", null, " ", null]))] {
        let mut raw = json!({"equip":"黯淡冰晶法杖 [1]","refine":"0","grade":"N"});
        if let Some(cards) = cards {
            raw["cards"] = cards;
        }
        let result =
            read_equipment(&bytes(&raw), 4, &CATALOG, Some(&ROUTES), fixture_policy).unwrap();
        assert!(result.equipment.cards.iter().all(Option::is_none));
        assert!(result.equipment.enchants.iter().all(Option::is_none));
    }
}
