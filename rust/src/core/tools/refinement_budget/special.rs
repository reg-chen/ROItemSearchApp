//! Verified deterministic refinement methods from client Lapine/Reform data.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum SpecialOutput {
    Fixed { refine: u8 },
    Increment,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SpecialMaterial {
    pub item_id: u64,
    pub quantity: u64,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SpecialRule {
    pub item_id: u64,
    pub min_refine: u8,
    pub max_refine: u8,
    pub output: SpecialOutput,
    #[serde(default)]
    pub target_ids: BTreeSet<u64>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub profile_ids: BTreeSet<String>,
    pub materials: Vec<SpecialMaterial>,
    pub box_only: bool,
    pub not_socket_enchant: bool,
    pub min_options: u8,
}
impl SpecialRule {
    pub(super) fn outcome(&self, from: u8) -> Option<u8> {
        if !(self.min_refine..=self.max_refine).contains(&from) {
            return None;
        }
        let next = match self.output {
            SpecialOutput::Fixed { refine } => refine,
            SpecialOutput::Increment => from.checked_add(1)?,
        };
        (next > from && next <= 20).then_some(next)
    }
    pub(super) fn applies(&self, profile: &str, equipment: Option<u64>, box_only: bool) -> bool {
        equipment.is_some_and(|id| self.target_ids.contains(&id))
            || !box_only && self.profile_ids.contains(profile)
    }
    pub(super) fn valid(&self) -> bool {
        self.item_id > 0
            && self.min_refine <= self.max_refine
            && self.outcome(self.min_refine).is_some()
            && self.outcome(self.max_refine).is_some()
            && (self.target_ids.is_empty() != self.profile_ids.is_empty())
            && (!self.box_only || self.profile_ids.is_empty())
            && !self.target_ids.contains(&0)
            && !self.not_socket_enchant
            && self.min_options == 0
            && self
                .materials
                .first()
                .is_some_and(|m| m.item_id == self.item_id && m.quantity == 1)
            && self
                .materials
                .iter()
                .all(|m| m.item_id > 0 && m.quantity > 0)
            && self
                .materials
                .iter()
                .map(|m| m.item_id)
                .collect::<BTreeSet<_>>()
                .len()
                == self.materials.len()
    }
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefineEquipment {
    pub id: String,
    pub name: String,
    pub profile_id: String,
    pub gradable: bool,
}
