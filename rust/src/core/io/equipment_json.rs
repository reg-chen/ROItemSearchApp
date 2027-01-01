//! Versioned standalone equipment preset IO.
//!
//! This is deliberately not a CharacterBuild. The caller supplies the selected
//! equipment slot and Core's verified placement policy. No file is written or
//! project mutated until full migration/validation succeeds. Notes are retained
//! verbatim and are never interpreted as Lua during import/export.
use super::adapters::{
    enchant_routes::EnchantRoutes,
    names::{NameIndex, NameResult},
    plan::{resolve_scoped_name, Scope, PARTS},
};
use super::project_json::{Metadata, StoredEquipment, StoredId};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MARKER: &str = "_roitemsearch_equipment";
pub const SCHEMA: &str = "ROItemSearchApp.EquipmentPreset";
pub const VERSION: u32 = 1;
const SOCKETS: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EquipmentPreset {
    #[serde(rename = "_roitemsearch_equipment")]
    pub metadata: Metadata,
    pub equipment: StoredEquipment,
    pub note: String,
}
impl EquipmentPreset {
    pub fn new(equipment: StoredEquipment, note: String) -> Self {
        Self {
            metadata: Metadata {
                schema: SCHEMA.into(),
                version: VERSION,
            },
            equipment,
            note,
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyPreset {
    equip: String,
    #[serde(default)]
    cards: Vec<Option<String>>,
    #[serde(default)]
    note: String,
    #[serde(default)]
    refine: Option<Value>,
    #[serde(default)]
    grade: Option<String>,
}
fn require_slot(slot: u16) -> Result<(), String> {
    // Special pseudo-slots (stone/pet/skill) have distinct grade/slot semantics
    // and are not equipment. Never infer one from a legacy filename.
    if !PARTS.iter().any(|(candidate, _)| *candidate == slot) || matches!(slot, 100..=102) {
        return Err(format!("unsupported standalone equipment slot: {slot}"));
    }
    Ok(())
}
fn official(id: &StoredId, items: &NameIndex, path: &str) -> Result<u64, String> {
    let StoredId::Official(id) = id else {
        // Stable custom ID syntax is shared with v3; a custom catalog is not
        // currently available to the numeric NameIndex/Scope policy.
        return Err(format!("{path}: custom item catalog unavailable"));
    };
    if items.display_name(*id).is_none() {
        return Err(format!("{path}: item ID {id} not in selected catalog"));
    }
    Ok(*id)
}
type NativeValidator<'a> = Option<&'a dyn Fn(&StoredEquipment) -> Result<(), String>>;

fn validate_and_pad(
    preset: &mut EquipmentPreset,
    target_slot: u16,
    items: &NameIndex,
    eligible: impl Fn(&Scope, u64) -> bool,
    native_validator: NativeValidator<'_>,
) -> Result<(), String> {
    require_slot(target_slot)?;
    if preset.metadata.schema != SCHEMA || preset.metadata.version != VERSION {
        return Err("unsupported standalone equipment schema or version".into());
    }
    let piece = &mut preset.equipment;
    if piece.slot != target_slot {
        return Err(format!(
            "preset slot {} does not match selected slot {target_slot}",
            piece.slot
        ));
    }
    piece.validate("equipment")?;
    if piece.cards.len() > SOCKETS || piece.enchants.len() > SOCKETS {
        return Err("equipment cards/enchants cannot exceed four physical positions".into());
    }
    piece.cards.resize(SOCKETS, None);
    piece.enchants.resize(SOCKETS, None);
    let host = official(&piece.item, items, "equipment.item")?;
    for socket in 0..SOCKETS {
        if piece.cards[socket].is_some() && piece.enchants[socket].is_some() {
            return Err(format!(
                "equipment: overlapping attachments at physical position {socket}"
            ));
        }
    }
    if let Some(validate) = native_validator {
        // Typed native fields, unlike legacy name arrays, preserve the actual
        // attachment kind independently of the host's original card sockets.
        for (kind, values) in [("cards", &piece.cards), ("enchants", &piece.enchants)] {
            for (socket, id) in values.iter().enumerate() {
                if let Some(id) = id {
                    official(id, items, &format!("equipment.{kind}[{socket}]"))?;
                }
            }
        }
        return validate(piece);
    }
    if !eligible(&Scope::Equipment { slot: target_slot }, host) {
        return Err(format!(
            "equipment.item: {host} not eligible for slot {target_slot}"
        ));
    }
    let sockets = items
        .socket_count(host)
        .ok_or("equipment.item: host socket count unavailable")? as usize;
    if sockets > SOCKETS {
        return Err(format!(
            "equipment.item: unsupported physical socket count {sockets}"
        ));
    }
    for socket in 0..SOCKETS {
        let card = piece.cards[socket].as_ref();
        let enchant = piece.enchants[socket].as_ref();
        // Arrays are indexed by physical slot, not compact lists. Card
        // locations are the first N positions from official slotCount.
        if (card.is_some() && socket >= sockets) || (enchant.is_some() && socket < sockets) {
            return Err(format!(
                "equipment: wrong card/enchant field at physical position {socket}"
            ));
        }
        if let Some(id) = card.or(enchant) {
            let path = format!(
                "equipment.{}[{socket}]",
                if card.is_some() { "cards" } else { "enchants" }
            );
            let id = official(id, items, &path)?;
            if !eligible(
                &Scope::Attachment {
                    slot: target_slot,
                    socket: socket as u8,
                    host: Some(host),
                },
                id,
            ) {
                return Err(format!(
                    "{path}: item {id} not eligible for host {host}, slot {target_slot}"
                ));
            }
        }
    }
    Ok(())
}
fn resolve(
    name: &str,
    path: &str,
    scope: &Scope,
    items: &NameIndex,
    routes: Option<&EnchantRoutes>,
    eligible: impl Fn(&Scope, u64) -> bool,
) -> Result<u64, String> {
    let (original, result) = resolve_scoped_name(items, routes, scope, name, eligible);
    if let NameResult::Unique(id) = result {
        return Ok(id);
    }
    Err(format!(
        "{path}: unresolved item {name:?}: {result:?} (catalog: {original:?})"
    ))
}
fn legacy_refine(value: Option<Value>) -> Result<u8, String> {
    let num = match value {
        None | Some(Value::Null) => Some(0),
        Some(Value::String(s)) if s.trim().is_empty() => Some(0),
        Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
        Some(Value::Number(n)) => n.as_i64(),
        _ => None,
    };
    num.filter(|num| (0..=20).contains(num))
        .map(|n| n as u8)
        .ok_or_else(|| "legacy refine must be an integer in 0..=20".into())
}
fn legacy_grade(value: Option<String>) -> Result<u8, String> {
    match value.as_deref().unwrap_or("N").trim() {
        "" | "N" => Ok(0),
        "D" => Ok(1),
        "C" => Ok(2),
        "B" => Ok(3),
        "A" => Ok(4),
        _ => Err("legacy grade must be N, D, C, B or A".into()),
    }
}
/// Decode a standalone preset. Legacy v0 has no slot marker; target_slot is
/// mandatory. A native file must name the same target slot. The callback must
/// implement actual host/attachment legality, not merely return true. Existing
/// enchant-route evidence can disambiguate but cannot authorize an illegal ID.
pub fn read_equipment(
    bytes: &[u8],
    target_slot: u16,
    items: &NameIndex,
    routes: Option<&EnchantRoutes>,
    eligible: impl Fn(&Scope, u64) -> bool,
) -> Result<EquipmentPreset, String> {
    read_equipment_with_native_validation(bytes, target_slot, items, routes, eligible, None)
}

/// Native typed files may have a separate Core validator; the ambiguous legacy
/// name-array format always retains the strict placement and field inference.
pub fn read_equipment_with_native_validation(
    bytes: &[u8],
    target_slot: u16,
    items: &NameIndex,
    routes: Option<&EnchantRoutes>,
    eligible: impl Fn(&Scope, u64) -> bool,
    native_validator: NativeValidator<'_>,
) -> Result<EquipmentPreset, String> {
    require_slot(target_slot)?;
    let input = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    let payload: Value = serde_json::from_slice(input).map_err(|e| e.to_string())?;
    let native = payload.get(MARKER).is_some();
    let mut preset = if native {
        // Deserialize original bytes, not the dispatch Value: duplicate keys
        // in a typed field must still be rejected by serde.
        serde_json::from_slice(input).map_err(|e| e.to_string())?
    } else {
        let raw: LegacyPreset = serde_json::from_slice(input).map_err(|e| e.to_string())?;
        if raw.cards.len() > SOCKETS {
            return Err("legacy cards cannot exceed four physical positions".into());
        }
        let host = resolve(
            &raw.equip,
            "equip",
            &Scope::Equipment { slot: target_slot },
            items,
            routes,
            &eligible,
        )?;
        let sockets = items
            .socket_count(host)
            .ok_or("legacy equip: host socket count unavailable")? as usize;
        if sockets > SOCKETS {
            return Err("legacy equip: unsupported host socket count".into());
        }
        let mut cards = vec![None; SOCKETS];
        let mut enchants = vec![None; SOCKETS];
        for (socket, name) in raw.cards.iter().enumerate() {
            let Some(name) = name.as_deref().filter(|s| !s.trim().is_empty()) else {
                continue;
            };
            let id = resolve(
                name,
                &format!("cards[{socket}]"),
                &Scope::Attachment {
                    slot: target_slot,
                    socket: socket as u8,
                    host: Some(host),
                },
                items,
                routes,
                &eligible,
            )?;
            if socket < sockets {
                cards[socket] = Some(StoredId::Official(id))
            } else {
                enchants[socket] = Some(StoredId::Official(id))
            }
        }
        EquipmentPreset::new(
            StoredEquipment {
                slot: target_slot,
                item: StoredId::Official(host),
                refine: legacy_refine(raw.refine)?,
                grade: legacy_grade(raw.grade)?,
                cards,
                enchants,
            },
            raw.note,
        )
    };
    validate_and_pad(
        &mut preset,
        target_slot,
        items,
        eligible,
        if native { native_validator } else { None },
    )?;
    Ok(preset)
}
/// Write a standalone equipment JSON only after validating it against the same
/// current catalog and placement policy. No whole-character fields are emitted.
pub fn write_equipment(
    preset: &EquipmentPreset,
    target_slot: u16,
    items: &NameIndex,
    eligible: impl Fn(&Scope, u64) -> bool,
) -> Result<Vec<u8>, String> {
    write_equipment_with_native_validation(preset, target_slot, items, eligible, None)
}

pub fn write_equipment_with_native_validation(
    preset: &EquipmentPreset,
    target_slot: u16,
    items: &NameIndex,
    eligible: impl Fn(&Scope, u64) -> bool,
    native_validator: NativeValidator<'_>,
) -> Result<Vec<u8>, String> {
    let mut canonical = preset.clone();
    validate_and_pad(
        &mut canonical,
        target_slot,
        items,
        eligible,
        native_validator,
    )?;
    serde_json::to_vec_pretty(&canonical).map_err(|e| e.to_string())
}
