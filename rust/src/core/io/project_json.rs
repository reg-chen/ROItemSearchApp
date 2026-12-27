//! Native v3 wire format from the documented Phase 0 draft. This is a
//! persistence DTO, not another calculation Build or a replacement for Core.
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
            Self::Custom(id) => id.strip_prefix("custom:").is_some_and(|uuid| {
                uuid.len() == 32
                    && uuid
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            }),
        };
        if valid {
            Ok(())
        } else {
            Err(format!("invalid ID at {path}"))
        }
    }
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
    /// Legacy editor values retained for empty rows; not equipped modifiers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub empty_slot_metadata: Vec<StoredEmptySlot>,
    pub rune: Option<StoredRune>,
    pub pet: Option<StoredPet>,
    pub slot_notes: Vec<crate::loadout::SlotNote>,
    pub selected_buffs: Vec<crate::buffs::BuffId>,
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
                || slots.contains(&entry.slot)
                || !empty_positions.insert((entry.slot, entry.socket))
            {
                return Err("invalid or overlapping hostless slot enchant".into());
            }
            entry
                .item
                .validate(u64::MAX, "details.slot_enchants.item")?;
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
