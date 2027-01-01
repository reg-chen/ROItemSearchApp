//! Native v3 wire format from the documented Phase 0 draft. This is a
//! persistence DTO, not another calculation Build or a replacement for Core.
use crate::core::entities::build::{parse_custom_id, parse_official_id};
use crate::legality::{editor_slot, Attachment, PHYSICAL_SOCKETS};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};

const SCHEMA: &str = "ROItemSearchApp.CharacterBuild";
const VERSION: u32 = 3;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum StoredId {
    Official(u64),
    Custom(String),
}

impl StoredId {
    fn validate(&self, max: u64, path: &str) -> Result<(), String> {
        let valid = match self {
            Self::Official(id) => *id > 0 && *id <= max,
            Self::Custom(id) => parse_custom_id(id).is_some(),
        };
        if valid {
            Ok(())
        } else {
            Err(format!("invalid ID at {path}"))
        }
    }
}

/// Renderer text identity to the existing untagged V3 wire shape.
pub fn parse_stored_id(value: &str) -> Result<StoredId, String> {
    if parse_custom_id(value).is_some() {
        return Ok(StoredId::Custom(value.to_owned()));
    }
    parse_official_id(value)
        .map(|id| StoredId::Official(id.get()))
        .ok_or_else(|| "invalid stable item ID".into())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Metadata {
    pub schema: String,
    pub version: u32,
}

impl Default for Metadata {
    fn default() -> Self {
        Self {
            schema: SCHEMA.into(),
            version: VERSION,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredEquipment {
    pub slot: u16,
    pub item: StoredId,
    pub refine: u8,
    pub grade: u8,
    pub cards: Vec<Option<StoredId>>,
    pub enchants: Vec<Option<StoredId>>,
}

impl StoredEquipment {
    /// Shared syntactic checks for project and standalone equipment persistence.
    pub(crate) fn validate(&self, path: &str) -> Result<(), String> {
        if self.slot == 0 {
            return Err(format!("invalid or duplicate slot at {path}"));
        }
        if self.refine > 20 || self.grade > 4 {
            return Err(format!("invalid refine or grade at {path}"));
        }
        self.item.validate(u64::MAX, &format!("{path}.item"))?;
        for (field, ids) in [("cards", &self.cards), ("enchants", &self.enchants)] {
            for (slot, item) in ids.iter().enumerate() {
                if let Some(id) = item {
                    id.validate(u64::MAX, &format!("{path}.{field}[{slot}]"))?;
                }
            }
        }
        Ok(())
    }
}

/// Additional explicit Build inputs, independent of ordinary equipment grade.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BuildDetails {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub slot_enchants: Vec<StoredSlotEnchant>,
    /// Explicit hypothetical attachments at a slot without an equipment body.
    /// Retained on disk independently of the active placement mode.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub detached_attachments: Vec<StoredDetachedAttachment>,
    /// Legacy editor values retained for empty rows; not equipped modifiers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub empty_slot_metadata: Vec<StoredEmptySlot>,
    /// Editor requests distinct from actual values when a selected item cannot support them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub enhancement_preferences: Vec<StoredEnhancementPreference>,
    /// Original occupied costume row represented by one physical anchor.
    /// This is migration provenance, not an additional equipped item.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shared_occupancy: Vec<StoredSharedOccupancy>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dormant_attachments: Vec<StoredDormantAttachment>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unverified_equipment: Vec<StoredUnverifiedEquipment>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub migration_corrections: Vec<MigrationCorrection>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub confirmed_legacy_attachments: Vec<StoredConfirmedAttachment>,
    pub rune: Option<StoredRune>,
    pub pet: Option<StoredPet>,
    pub slot_notes: Vec<crate::loadout::SlotNote>,
    pub selected_buffs: Vec<crate::buffs::BuffId>,
    /// Explicit caster/status levels, independent of learned skill allocation.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub selected_buff_levels: BTreeMap<crate::buffs::BuffId, u16>,
    /// Legacy numeric effect IDs are retained as source evidence, not interpreted as unique BuffIds.
    pub legacy_buff_ids: Vec<u32>,
    pub attack_skill: Option<StoredId>,
    pub attack_level: Option<u16>,
    pub formula_override: Option<String>,
    pub attack_selections: Vec<crate::trigger_rules::AttackSelection>,
    pub dynamic_skills: Vec<u32>,
    /// Exact original skill note when migrated. The learned list is authoritative,
    /// and this source text must not also be executed as a duplicate prepass.
    pub legacy_skill_note: Option<String>,
}
impl BuildDetails {
    fn empty(&self) -> bool {
        self == &Self::default()
    }

    /// Atomically transfer detached occurrences to a newly equipped body.
    /// This is a storage operation; the resulting piece still needs Core
    /// legality validation with the player's placement mode.
    pub fn reattach_to(&mut self, piece: &mut StoredEquipment) -> Result<(), String> {
        let sockets = StoredDetachedAttachment::to_sockets(piece.slot, &self.detached_attachments)?;
        let mut replacement = piece.clone();
        StoredDetachedAttachment::from_sockets(piece.slot, &piece.cards, &piece.enchants)?;
        replacement.cards.resize(PHYSICAL_SOCKETS, None);
        replacement.enchants.resize(PHYSICAL_SOCKETS, None);
        for (i, (card, enchant)) in sockets.cards.into_iter().zip(sockets.enchants).enumerate() {
            if card.is_some() || enchant.is_some() {
                if replacement.cards[i].is_some() || replacement.enchants[i].is_some() {
                    return Err(format!("occupied attachment socket {}:{}", piece.slot, i));
                }
                replacement.cards[i] = card;
                replacement.enchants[i] = enchant;
            }
        }
        replacement.validate("equipment")?;
        *piece = replacement;
        self.detached_attachments.retain(|a| a.slot != piece.slot);
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredConfirmedAttachment {
    pub slot: u16,
    pub socket: u8,
    pub host: StoredId,
    pub item: StoredId,
    pub ledger_id: String,
    pub program_status: String,
    pub source: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredDormantAttachment {
    pub slot: u16,
    pub socket: u8,
    pub item: Option<StoredId>,
    pub candidates: Vec<StoredId>,
    pub source_name: String,
    pub intended_host: Option<StoredId>,
    pub reason: String,
    pub requires_review: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredUnverifiedEquipment {
    pub slot: u16,
    pub item: Option<StoredId>,
    pub candidates: Vec<StoredId>,
    pub source_name: String,
    pub refine: u8,
    pub grade: u8,
    pub note: String,
    pub reason: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MigrationCorrection {
    pub field: String,
    pub from: String,
    pub to: String,
    pub reason: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredSharedOccupancy {
    pub anchor_slot: u16,
    pub occupied_slot: u16,
    pub item: StoredId,
    pub source_name: String,
    pub requested_refine: u8,
    pub requested_grade: u8,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredEnhancementPreference {
    pub slot: u16,
    pub refine: u8,
    pub grade: u8,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredEmptySlot {
    pub slot: u16,
    pub refine: u8,
    pub grade: u8,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredSlotEnchant {
    pub slot: u16,
    pub socket: u8,
    pub item: StoredId,
}
/// Explicit storage for an attachment with no equipment body. Socket is
/// zero-based as in StoredEquipment; kind cannot be inferred from its name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredDetachedAttachment {
    pub slot: u16,
    pub socket: u8,
    pub item: StoredId,
    pub kind: Attachment,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredAttachmentSockets {
    pub cards: Vec<Option<StoredId>>,
    pub enchants: Vec<Option<StoredId>>,
}
impl StoredDetachedAttachment {
    fn validate(&self) -> Result<(), String> {
        if !editor_slot(self.slot) || usize::from(self.socket) >= PHYSICAL_SOCKETS {
            return Err("invalid detached attachment position".into());
        }
        self.item
            .validate(u64::MAX, "details.detached_attachments.item")
    }

    /// Project an editor's two socket arrays to explicit hostless records,
    /// without requiring or fabricating a body ID.
    pub fn from_sockets(
        slot: u16,
        cards: &[Option<StoredId>],
        enchants: &[Option<StoredId>],
    ) -> Result<Vec<Self>, String> {
        if !editor_slot(slot) || cards.len() > PHYSICAL_SOCKETS || enchants.len() > PHYSICAL_SOCKETS
        {
            return Err("invalid detached attachment slot or socket count".into());
        }
        let mut result = Vec::new();
        for i in 0..PHYSICAL_SOCKETS {
            let card = cards.get(i).and_then(Option::as_ref);
            let enchant = enchants.get(i).and_then(Option::as_ref);
            let (item, kind) = match (card, enchant) {
                (Some(_), Some(_)) => {
                    return Err(format!("overlapping attachment socket {slot}:{i}"))
                }
                (Some(item), None) => (item, Attachment::Card),
                (None, Some(item)) => (item, Attachment::Enchant),
                (None, None) => continue,
            };
            let entry = Self {
                slot,
                socket: i as u8,
                item: item.clone(),
                kind,
            };
            entry.validate()?;
            result.push(entry);
        }
        Ok(result)
    }

    /// Reconstruct a fixed-width editor row after loading a native project.
    pub fn to_sockets(slot: u16, entries: &[Self]) -> Result<StoredAttachmentSockets, String> {
        if !editor_slot(slot) {
            return Err("invalid detached attachment slot".into());
        }
        let mut result = StoredAttachmentSockets {
            cards: vec![None; PHYSICAL_SOCKETS],
            enchants: vec![None; PHYSICAL_SOCKETS],
        };
        for entry in entries.iter().filter(|a| a.slot == slot) {
            entry.validate()?;
            let i = usize::from(entry.socket);
            if result.cards[i].is_some() || result.enchants[i].is_some() {
                return Err(format!("overlapping attachment socket {slot}:{i}"));
            }
            match entry.kind {
                Attachment::Card => result.cards[i] = Some(entry.item.clone()),
                Attachment::Enchant => result.enchants[i] = Some(entry.item.clone()),
            }
        }
        Ok(result)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredRune {
    pub item: StoredId,
    pub groups: u8,
    pub refine: u8,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredPet {
    pub item: StoredId,
    pub intimacy: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeProject {
    #[serde(rename = "_roitemsearch_build")]
    pub metadata: Metadata,
    pub region: String,
    pub job_id: u32,
    // The Phase 0 draft does not specify the complete stat/control fields.
    // Preserve numeric values, explicitly label keys, and let Core validate
    // what it can calculate. Do not silently drop an unknown value.
    pub stats: BTreeMap<String, i64>,
    pub equipment: Vec<StoredEquipment>,
    pub skills: Vec<(StoredId, u16)>,
    pub target: Option<StoredId>,
    #[serde(default, skip_serializing_if = "BuildDetails::empty")]
    pub details: BuildDetails,
    #[serde(rename = "_roitemsearch_combat")]
    pub combat: Map<String, Value>,
}

impl NativeProject {
    pub fn validate(&self) -> Result<(), String> {
        if self.metadata.schema != SCHEMA || self.metadata.version != VERSION {
            return Err("unsupported native project schema or version".into());
        }
        if self.region.is_empty()
            || !self
                .region
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err("invalid project region".into());
        }
        for key in self.stats.keys() {
            if key.is_empty()
                || !key
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            {
                return Err(format!("invalid stat field: {key}"));
            }
        }
        let mut slots = HashSet::new();
        for (index, piece) in self.equipment.iter().enumerate() {
            let path = format!("equipment[{index}]");
            if !slots.insert(piece.slot) {
                return Err(format!("invalid or duplicate slot at {path}"));
            }
            piece.validate(&path)?;
        }
        let mut empty_positions = HashSet::new();
        for entry in &self.details.slot_enchants {
            if !matches!(entry.slot, 30..=35 | 41..=44)
                || entry.socket >= 4
                || !empty_positions.insert((entry.slot, entry.socket))
                || self
                    .equipment
                    .iter()
                    .find(|piece| piece.slot == entry.slot)
                    .is_some_and(|piece| {
                        piece
                            .cards
                            .get(entry.socket as usize)
                            .is_some_and(Option::is_some)
                            || piece
                                .enchants
                                .get(entry.socket as usize)
                                .is_some_and(Option::is_some)
                    })
            {
                return Err("invalid or overlapping independent slot enchant".into());
            }
            entry
                .item
                .validate(u64::MAX, "details.slot_enchants.item")?;
        }
        let mut occupied = HashSet::new();
        for row in &self.details.shared_occupancy {
            if !matches!(row.anchor_slot, 41..=43)
                || !matches!(row.occupied_slot, 41..=43)
                || row.anchor_slot == row.occupied_slot
                || row.source_name.trim().is_empty()
                || row.requested_refine > 20
                || row.requested_grade > 4
                || !occupied.insert(row.occupied_slot)
            {
                return Err("invalid shared occupancy provenance".into());
            }
            row.item
                .validate(u64::MAX, "details.shared_occupancy.item")?;
        }
        let mut preference_slots = HashSet::new();
        for p in &self.details.enhancement_preferences {
            if !slots.contains(&p.slot)
                || p.refine > 20
                || p.grade > 4
                || !preference_slots.insert(p.slot)
            {
                return Err("invalid enhancement preference".into());
            }
        }
        let mut dormant_slots = HashSet::new();
        for entry in &self.details.empty_slot_metadata {
            if !matches!(entry.slot, 2..=8 | 10..=12 | 30..=35 | 41..=44 | 110)
                || entry.refine > 20
                || entry.grade > 4
                || slots.contains(&entry.slot)
                || !dormant_slots.insert(entry.slot)
            {
                return Err("invalid or overlapping empty-slot metadata".into());
            }
        }
        let mut dormant_positions = HashSet::new();
        for entry in &self.details.dormant_attachments {
            if entry.slot == 0
                || entry.socket >= 4
                || entry.source_name.trim().is_empty()
                || entry.reason.is_empty()
                || !dormant_positions.insert((entry.slot, entry.socket))
                || entry.candidates.is_empty()
                || (!entry.requires_review
                    && (entry.reason != "preconfigured_without_host"
                        || entry.intended_host.is_some()
                        || entry.item.is_none()
                        || entry.candidates.len() != 1))
            {
                return Err("invalid dormant attachment".into());
            }
            if let Some(id) = &entry.item {
                if !entry.candidates.contains(id) {
                    return Err("dormant item not in source candidates".into());
                }
            }
            for id in entry.candidates.iter().chain(entry.intended_host.iter()) {
                id.validate(u64::MAX, "details.dormant_attachments")?;
            }
        }
        let confirmed_evidence = if self.details.confirmed_legacy_attachments.is_empty() {
            None
        } else {
            Some(super::adapters::legacy_attachment_evidence::LegacyAttachmentEvidence::embedded()?)
        };
        let mut confirmed_positions = HashSet::new();
        for entry in &self.details.confirmed_legacy_attachments {
            if entry.slot == 0
                || entry.socket >= 4
                || entry.ledger_id.is_empty()
                || entry.program_status.is_empty()
                || !confirmed_positions.insert((entry.slot, entry.socket))
                || dormant_positions.contains(&(entry.slot, entry.socket))
            {
                return Err("invalid confirmed legacy attachment".into());
            }
            let (StoredId::Official(host), StoredId::Official(item)) = (&entry.host, &entry.item)
            else {
                return Err("confirmed legacy tuple requires official IDs".into());
            };
            let evidence = confirmed_evidence
                .as_ref()
                .ok_or("missing legacy evidence")?;
            let (ledger_id, present) = match entry.source.as_str() {
                "user_confirmed_legacy" => {
                    evidence.confirmed_record(entry.slot, entry.socket, *host, *item)
                }
                super::adapters::legacy_attachment_evidence::COSTUME_VISUAL_SOURCE => evidence
                    .visual_record(entry.slot, entry.socket, *item)
                    .map(|ledger| (ledger, false)),
                _ => None,
            }
            .ok_or("unverified legacy tuple provenance")?;
            if ledger_id != entry.ledger_id
                || !matches!(entry.program_status.as_str(), "present" | "missing")
                || (!present && entry.program_status == "present")
            {
                return Err("invalid confirmed legacy evidence".into());
            }
            entry
                .host
                .validate(u64::MAX, "details.confirmed_legacy_attachments.host")?;
            entry
                .item
                .validate(u64::MAX, "details.confirmed_legacy_attachments.item")?;
        }
        let mut detached_positions = HashSet::new();
        for entry in &self.details.detached_attachments {
            entry.validate()?;
            let pos = (entry.slot, entry.socket);
            if slots.contains(&entry.slot)
                || occupied.contains(&entry.slot)
                || empty_positions.contains(&pos)
                || dormant_positions.contains(&pos)
                || confirmed_positions.contains(&pos)
                || !detached_positions.insert(pos)
            {
                return Err("overlapping detached attachment or equipment body".into());
            }
        }
        let mut unresolved_slots = HashSet::new();
        for entry in &self.details.unverified_equipment {
            if entry.slot == 0
                || entry.refine > 20
                || entry.grade > 4
                || entry.source_name.trim().is_empty()
                || entry.reason.is_empty()
                || entry.candidates.is_empty()
                || !unresolved_slots.insert(entry.slot)
            {
                return Err("invalid unverified equipment".into());
            }
            if let Some(id) = &entry.item {
                if !entry.candidates.contains(id) {
                    return Err("unverified item not in source candidates".into());
                }
            }
            for id in &entry.candidates {
                id.validate(u64::MAX, "details.unverified_equipment")?;
            }
        }
        let mut skills = HashSet::new();
        for (index, (id, _)) in self.skills.iter().enumerate() {
            id.validate(u32::MAX.into(), &format!("skills[{index}]"))?;
            if !skills.insert(id) {
                return Err(format!("duplicate skill at skills[{index}]"));
            }
        }
        if let Some(id) = &self.target {
            id.validate(u32::MAX.into(), "target")?;
        }
        if let Some(rune) = &self.details.rune {
            rune.item.validate(u64::MAX, "details.rune.item")?;
            if rune.groups > 6 || rune.refine > 20 {
                return Err("invalid rune group/refine".into());
            }
        }
        if let Some(pet) = &self.details.pet {
            pet.item.validate(u64::MAX, "details.pet.item")?;
            if pet.intimacy > 4 {
                return Err("invalid pet intimacy".into());
            }
        }
        if let Some(id) = &self.details.attack_skill {
            id.validate(u32::MAX.into(), "details.attack_skill")?;
        }
        if self.details.attack_level.is_some() && self.details.attack_skill.is_none() {
            return Err("attack level without selected attack skill".into());
        }
        if let Some(formula) = &self.details.formula_override {
            if !formula.trim().is_empty() {
                crate::skill_rules::compile_skill_formula(formula)?;
            }
        }
        let mut note_slots = HashSet::new();
        for note in &self.details.slot_notes {
            if note.slot == 0 || note.refine > 20 || note.grade > 4 || !note_slots.insert(note.slot)
            {
                return Err("invalid or duplicate slot note".into());
            }
        }
        let mut buffs = HashSet::new();
        if self
            .details
            .selected_buffs
            .iter()
            .any(|id| !buffs.insert(id))
        {
            return Err("duplicate selected buff".into());
        }
        if self
            .details
            .selected_buff_levels
            .values()
            .any(|level| *level == 0)
        {
            return Err("zero selected buff level".into());
        }
        if let Some(triggers) = self.combat.get("triggers") {
            if !triggers.is_array() {
                return Err("combat.triggers must be an array".into());
            }
        }
        Ok(())
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let input = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
        let project: Self = serde_json::from_slice(input).map_err(|e| e.to_string())?;
        project.validate()?;
        Ok(project)
    }

    pub fn encode(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        serde_json::to_vec_pretty(self).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> Value {
        json!({
          "_roitemsearch_build":{"schema":SCHEMA,"version":3},
          "region":"TWRO",
          "job_id":4307,
          "stats":{"base_level":200,"str":90},
          "equipment":[{"slot":10,"item":400039,"refine":12,"grade":4,
            "cards":[300066,null,18446744073709551615u64],"enchants":[null,"custom:1234567890abcdef1234567890abcdef"]}],
          "skills":[[45,5]],
          "target":null,
          "_roitemsearch_combat":{"triggers":[]}
        })
    }

    #[test]
    fn stable_identity_stored_text_matches_v3_wire() {
        assert_eq!(
            parse_stored_id("18446744073709551615").unwrap(),
            StoredId::Official(u64::MAX)
        );
        for invalid in [
            "0",
            "+1",
            "01",
            "18446744073709551616",
            "custom:0000000000000000000000000000000A",
        ] {
            assert!(parse_stored_id(invalid).is_err(), "{invalid}");
        }
        let zero = "custom:00000000000000000000000000000000";
        assert_eq!(
            parse_stored_id(zero).unwrap(),
            StoredId::Custom(zero.to_owned())
        );
        let mut input = fixture();
        input["equipment"][0]["enchants"][1] = json!(zero);
        let project = NativeProject::decode(&serde_json::to_vec(&input).unwrap()).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&project.encode().unwrap()).unwrap(),
            input
        );
    }

    #[test]
    fn native_v3_roundtrip_preserves_exact_ids_and_holes() {
        let expected = fixture();
        let project = NativeProject::decode(&serde_json::to_vec(&expected).unwrap()).unwrap();
        let actual: Value = serde_json::from_slice(&project.encode().unwrap()).unwrap();
        assert_eq!(actual, expected);
        assert_eq!(
            NativeProject::decode(&project.encode().unwrap()).unwrap(),
            project
        );
    }

    #[test]
    fn rejects_unknown_version_invalid_id_and_nonrepresentable_top_level_fields() {
        for (path, value) in [
            ("/_roitemsearch_build/version", json!(4)),
            ("/equipment/0/item", json!(0)),
            ("/skills/0/0", json!(4294967296u64)),
            ("/equipment/0/enchants/1", json!("custom:ABC")),
            ("/stats", json!({"STR中文":99})),
            ("/equipment/0/grade", json!(5)),
        ] {
            let mut input = fixture();
            *input.pointer_mut(path).unwrap() = value;
            assert!(NativeProject::decode(&serde_json::to_vec(&input).unwrap()).is_err());
        }
        let mut input = fixture();
        input["unrepresentable"] = json!(true);
        assert!(NativeProject::decode(&serde_json::to_vec(&input).unwrap()).is_err());
    }
}
