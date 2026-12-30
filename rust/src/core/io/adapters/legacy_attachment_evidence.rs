//! Exact, user-confirmed legacy compatibility evidence. Never an official
//! PlacementCatalog rule, never an arbitrary runtime equip/attachment grant.
use crate::special::{costume_effect_socket, COSTUME_VISUAL_LEDGER};
use serde::Deserialize;

pub(crate) const COSTUME_VISUAL_SOURCE: &str = "costume_visual_only";
use std::collections::{BTreeMap, BTreeSet};
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    schema_version: u32,
    source: String,
    purpose: String,
    records: Vec<Record>,
    pending: Vec<Pending>,
    #[serde(default)]
    visual_only_item_ids: Vec<u64>,
    /// Official ItemInfo description identifies a visual effect only;
    /// Core independently confirms absence of numerical effect/trigger sources.
    #[serde(default)]
    source_visual_only_item_ids: Vec<u64>,
    #[serde(default)]
    inactive_projectile_presets: Vec<InactiveProjectilePreset>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct InactiveProjectilePreset {
    job_id: u32,
    right_weapon_id: u64,
    projectile_id: u64,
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
    visual_only: BTreeSet<u64>,
    inactive_projectiles: BTreeSet<(u32, u64, u64)>,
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
        let count = profile.visual_only_item_ids.len() + profile.source_visual_only_item_ids.len();
        let visual_only: BTreeSet<_> = profile
            .visual_only_item_ids
            .into_iter()
            .chain(profile.source_visual_only_item_ids)
            .collect();
        if visual_only.len() != count
            || visual_only.contains(&0)
            || executable
                .keys()
                .any(|(_, _, _, item)| visual_only.contains(item))
        {
            return Err("invalid or conflicting visual-only item evidence".into());
        }
        let count = profile.inactive_projectile_presets.len();
        let inactive_projectiles: BTreeSet<_> = profile
            .inactive_projectile_presets
            .into_iter()
            .map(|r| (r.job_id, r.right_weapon_id, r.projectile_id))
            .collect();
        if inactive_projectiles.len() != count
            || inactive_projectiles
                .iter()
                .any(|(job, weapon, ammo)| *job == 0 || *weapon == 0 || *ammo == 0)
        {
            return Err("invalid inactive projectile preset evidence".into());
        }
        Ok(Self {
            executable,
            inactive,
            visual_only,
            inactive_projectiles,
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
    /// A fourth-slot appearance observation depends on the visual item identity,
    /// not the particular costume in a historical test case. The importer
    /// separately resolves the physical host and Core checks the current
    /// absence of numerical sources. No ordinary attachment grant is made.
    pub(crate) fn visual_record(&self, slot: u16, socket: u8, item: u64) -> Option<&'static str> {
        (costume_effect_socket(slot, socket) && self.visual_only(item))
            .then_some(COSTUME_VISUAL_LEDGER)
    }

    /// Visual identity only, never a positive placement or effect grant.
    pub(crate) fn visual_only(&self, item: u64) -> bool {
        self.visual_only.contains(&item)
    }
    pub(crate) fn inactive_projectile_preset(&self, job: u32, weapon: u64, ammo: u64) -> bool {
        self.inactive_projectiles.contains(&(job, weapon, ammo))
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
        assert_eq!(e.counts(), (53, 23));
        for (socket, item, ledger) in [
            (1, 300066, "RRF001"),
            (2, 4751, "RRF002"),
            (3, 4710, "RRF003"),
        ] {
            assert_eq!(
                e.confirmed_record(10, socket, 400039, item),
                Some((ledger, true))
            );
            assert!(!e.confirmed_executable(10, 0, 400039, item));
            assert!(!e.confirmed_executable(10, socket, 400040, item));
            assert!(!e.confirmed_executable(11, socket, 400039, item));
        }
        assert!(e.visual_only(29144));
        assert!(e.visual_only(314172));
        assert!(e.visual_only(300385));
        assert!(!e.visual_only(4700));
        for slot in 41..=44 {
            assert_eq!(e.visual_record(slot, 3, 29144), Some(COSTUME_VISUAL_LEDGER));
            assert_eq!(e.visual_record(slot, 0, 29144), None);
            assert_eq!(e.visual_record(slot, 3, 4700), None);
        }
        assert_eq!(e.visual_record(10, 3, 29144), None);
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
        assert!(e.confirmed_executable(10, 3, 19484, 4750));
        assert!(!e.confirmed_executable(10, 2, 19484, 4750));
        assert!(!e.confirmed_executable(10, 3, 19482, 4750));
        assert!(!e.confirmed_executable(10, 3, 19484, 4783));
        assert!(e.confirmed_inactive(43, 3, 20034, 29144));
        assert!(!e.confirmed_executable(43, 3, 20034, 29144));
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
