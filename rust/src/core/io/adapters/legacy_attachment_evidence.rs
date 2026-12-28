//! Exact, user-confirmed legacy compatibility evidence. Never an official
//! PlacementCatalog rule, never an arbitrary runtime equip/attachment grant.
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    schema_version: u32,
    source: String,
    purpose: String,
    records: Vec<Record>,
    pending: Vec<Pending>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    ledger_id: String,
    slot: u16,
    socket: u8,
    host_id: u64,
    item_id: u64,
    program_status: ProgramStatus,
}
#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum ProgramStatus {
    Present,
    Missing,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pending {
    ledger_id: String,
    slot: u16,
    socket: u8,
    host_ids: Vec<u64>,
    candidate_item_ids: Vec<u64>,
}
#[derive(Debug)]
pub struct LegacyAttachmentEvidence {
    executable: BTreeMap<(u16, u8, u64, u64), String>,
    inactive: BTreeMap<(u16, u8, u64, u64), String>,
}
impl LegacyAttachmentEvidence {
    pub fn embedded() -> Result<Self, String> {
        Self::read(include_bytes!(
            "../../../../data/json/legacy_confirmed_attachments.json"
        ))
    }
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let profile: Profile = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if profile.schema_version != 1
            || profile.source != "user_confirmed_legacy"
            || profile.purpose.is_empty()
        {
            return Err("unexpected legacy attachment evidence provenance".into());
        }
        let mut seen = BTreeSet::new();
        let mut executable = BTreeMap::new();
        let mut inactive = BTreeMap::new();
        for r in profile.records {
            if r.slot == 0
                || r.socket >= 4
                || r.host_id == 0
                || r.item_id == 0
                || !seen.insert(r.ledger_id.clone())
            {
                return Err("invalid/duplicate legacy attachment evidence".into());
            }
            let tuple = (r.slot, r.socket, r.host_id, r.item_id);
            if executable.contains_key(&tuple) || inactive.contains_key(&tuple) {
                return Err("duplicate exact attachment evidence".into());
            }
            match r.program_status {
                ProgramStatus::Present => executable.insert(tuple, r.ledger_id),
                ProgramStatus::Missing => inactive.insert(tuple, r.ledger_id),
            };
        }
        for r in profile.pending {
            if r.slot == 0
                || r.socket >= 4
                || r.host_ids.contains(&0)
                || r.candidate_item_ids.len() < 2
                || r.candidate_item_ids.contains(&0)
                || !seen.insert(r.ledger_id)
            {
                return Err("invalid pending legacy attachment evidence".into());
            }
            // Pending names/IDs never enter the positive evidence set.
        }
        Ok(Self {
            executable,
            inactive,
        })
    }
    /// A match is only legacy confirmation; callers must independently check
    /// the current executable program and preserve the original scoped
    /// physical attachment. Do not use this for ordinary gameplay editing.
    pub fn confirmed_executable(&self, slot: u16, socket: u8, host: u64, item: u64) -> bool {
        self.executable.contains_key(&(slot, socket, host, item))
    }
    pub fn confirmed_inactive(&self, slot: u16, socket: u8, host: u64, item: u64) -> bool {
        self.inactive.contains_key(&(slot, socket, host, item))
    }
    /// Exact provenance, including inactive source evidence. No pending
    /// ambiguous candidates and no inferred host/socket relationships.
    pub fn confirmed_record(
        &self,
        slot: u16,
        socket: u8,
        host: u64,
        item: u64,
    ) -> Option<(&str, bool)> {
        let key = (slot, socket, host, item);
        self.executable
            .get(&key)
            .map(|ledger| (ledger.as_str(), true))
            .or_else(|| {
                self.inactive
                    .get(&key)
                    .map(|ledger| (ledger.as_str(), false))
            })
    }
    pub fn counts(&self) -> (usize, usize) {
        (self.executable.len(), self.inactive.len())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_scope_only_and_pending_is_not_positive() {
        let e = LegacyAttachmentEvidence::embedded().unwrap();
        assert_eq!(e.counts(), (49, 23));
        assert_eq!(
            e.confirmed_record(10, 1, 19482, 29074),
            Some(("M027", true))
        );
        assert_eq!(
            e.confirmed_record(44, 3, 20517, 314172),
            Some(("M040", false))
        );
        assert_eq!(e.confirmed_record(10, 3, 19482, 4700), Some(("M026", true)));
        assert_eq!(e.confirmed_record(10, 3, 19482, 4768), None);
        assert!(e.confirmed_executable(10, 1, 19482, 29074));
        assert!(!e.confirmed_executable(10, 0, 19482, 29074));
        assert!(!e.confirmed_executable(10, 1, 19484, 29074));
        assert!(e.confirmed_executable(10, 3, 19482, 4700));
        assert!(!e.confirmed_executable(10, 2, 19482, 4700));
        assert!(!e.confirmed_executable(10, 3, 19484, 4700));
        assert!(!e.confirmed_executable(10, 3, 19482, 4768));
        assert!(e.confirmed_inactive(44, 3, 20517, 314172));
        assert!(!e.confirmed_executable(44, 3, 20517, 314172));
    }
}
