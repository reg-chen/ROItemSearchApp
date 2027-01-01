//! Reviewed protocol states that are not combat inputs. Keep evidence separate
//! from buff selection; never infer harmlessness from a name or absent icon.
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StatusKind {
    Visual,
    NonCombat,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: u32,
    code: String,
    kind: StatusKind,
    evidence: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema_version: u32,
    entries: Vec<Entry>,
    #[serde(default)]
    passive_skill_observations: Vec<PassiveObservation>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PassiveObservation {
    status_id: u32,
    skill_id: u32,
    evidence: String,
}
pub(crate) struct NoncombatStatuses {
    kinds: BTreeMap<u32, StatusKind>,
    passive_skills: BTreeMap<u32, u32>,
}
impl NoncombatStatuses {
    pub(crate) fn read(bytes: &[u8]) -> Result<Self, String> {
        let doc: Document = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if doc.schema_version != 1 {
            return Err("unsupported replay noncombat status schema".into());
        }
        let mut rows = BTreeMap::new();
        for entry in doc.entries {
            if !entry.code.starts_with("EFST_")
                || entry.evidence.trim().is_empty()
                || rows.insert(entry.id, entry.kind).is_some()
            {
                return Err(format!("invalid or duplicate replay status {}", entry.id));
            }
        }
        let mut passive_skills = BTreeMap::new();
        for row in doc.passive_skill_observations {
            if row.status_id == 0
                || row.skill_id == 0
                || row.evidence.trim().is_empty()
                || rows.contains_key(&row.status_id)
                || passive_skills.insert(row.status_id, row.skill_id).is_some()
            {
                return Err(format!(
                    "invalid or conflicting passive observation {}",
                    row.status_id
                ));
            }
        }
        Ok(Self {
            kinds: rows,
            passive_skills,
        })
    }
    pub(crate) fn kind(&self, id: u32) -> Option<StatusKind> {
        self.kinds.get(&id).copied()
    }
    pub(crate) fn passive_skill(&self, id: u32) -> Option<u32> {
        self.passive_skills.get(&id).copied()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reviewed_status_ids_match_official_client_and_do_not_include_combat_states() {
        let bytes = include_bytes!("../../../../../data/json/replay_noncombat_statuses.json");
        let doc: Document = serde_json::from_slice(bytes).unwrap();
        let official = include_str!("../../../../../../data/EFSTIDs.lua");
        for row in doc.entries {
            assert!(
                official
                    .lines()
                    .any(|line| line.trim() == format!("{} = {},", row.code, row.id)),
                "{} {}",
                row.id,
                row.code
            );
        }
        let catalog = NoncombatStatuses::read(bytes).unwrap();
        for id in [
            674, 718, 719, 728, 779, 822, 823, 825, 826, 857, 863, 864, 868, 895,
        ] {
            assert_eq!(catalog.kind(id), Some(StatusKind::Visual));
        }
        for id in [31, 118, 461, 849, 856, 1408, 1409, 1511, 1512, 1513, 1514] {
            assert_eq!(catalog.kind(id), None);
        }
        assert_eq!(catalog.passive_skill(1408), Some(5449));
        assert_eq!(catalog.passive_skill(1409), Some(5450));
    }
}
