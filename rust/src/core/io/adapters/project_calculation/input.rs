//! Validate saved V3 state and separate historical observations from active inputs.
use super::{ProjectCalculationError, ProjectDiagnostic, Result};
use crate::{
    io::{
        project_json::{NativeProject, StoredId},
        runtime_catalog::RuntimeCatalog,
    },
    Build, Equipment, Id, MonsterId, SkillId,
};
use serde_json::{Map, Value};
use std::{collections::BTreeMap, num::NonZeroU32};

pub(super) const STAT_KEYS: [&str; 12] = [
    "str", "agi", "vit", "int", "dex", "luk", "pow", "sta", "wis", "spl", "con", "crt",
];
const COMBAT_KEYS: &[&str] = &[
    "size",
    "element",
    "element_lv",
    "race",
    "class",
    "def",
    "defc",
    "res",
    "mdef",
    "mdefc",
    "mres",
    "monster_luk",
    "enemy_flee",
    "enemy_required_cri",
    "enemy_luck",
    "target_conditions",
    "monster",
    "monster_attack_element",
    "include_job_bonus",
    "hp_percent",
    "sp_percent",
    "use_logout_hpsp",
    "hpsp_input_widget",
    "skill_weights",
    "attack_element",
    "attack_element_auto",
    "damage_multiplier_percent",
    "betelgeuse_def",
    "betelgeuse_soul",
    "betelgeuse_reduction_percent",
    "special",
    "movement",
    "editor_force_search",
    "rrf_import_evidence",
    // The legacy blank project may retain a null attack selection.
    "skill_id",
    "skill_level",
    "formula_override",
];

pub(super) fn invalid(field: &str) -> ProjectCalculationError {
    ProjectCalculationError::InvalidField(field.to_owned())
}
pub(super) fn invalid_scenario(
    code: &'static str,
    field: &'static str,
    message: &'static str,
) -> ProjectCalculationError {
    ProjectCalculationError::InvalidScenario(
        crate::core::calculation::diagnostics::InputFault::new(code, field, message),
    )
}
pub(super) fn stable_id(id: &StoredId, field: &str) -> Result<Id> {
    match id {
        StoredId::Official(n) => u32::try_from(*n)
            .ok()
            .and_then(NonZeroU32::new)
            .map(Id::Official)
            .ok_or_else(|| invalid(field)),
        StoredId::Custom(s) => s
            .strip_prefix("custom:")
            .and_then(|v| u128::from_str_radix(v, 16).ok())
            .map(Id::Custom)
            .ok_or_else(|| invalid(field)),
    }
}

pub(super) fn number(value: Option<&Value>, default: f64, field: &str) -> Result<f64> {
    match value {
        None | Some(Value::Null) => Ok(default),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(default),
        Some(v) => v
            .as_f64()
            .or_else(|| v.as_str()?.trim().parse().ok())
            .filter(|n: &f64| n.is_finite() && n.abs() <= 9_007_199_254_740_991.0)
            .ok_or_else(|| invalid(field)),
    }
}
pub(super) fn integer(value: Option<&Value>, default: i64, field: &str) -> Result<i64> {
    // Frozen numeric controls use int(float(value)); retain truncation for
    // persisted numeric strings, while rejecting non-numeric source data.
    Ok(number(value, default as f64, field)?.trunc() as i64)
}
pub(super) fn flag(value: Option<&Value>, default: bool, field: &str) -> Result<bool> {
    match value {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_bool().ok_or_else(|| invalid(field)),
    }
}
pub(super) fn map(value: Option<&Value>, field: &str) -> Result<Map<String, Value>> {
    match value {
        None | Some(Value::Null) => Ok(Map::new()),
        Some(v) => v.as_object().cloned().ok_or_else(|| invalid(field)),
    }
}
pub(super) fn fields(object: &Map<String, Value>, allowed: &[&str], path: &str) -> Result<()> {
    if let Some(key) = object.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid(&format!("{path}.{key}")));
    }
    Ok(())
}

/// The original replay importer wrote the complete available skill list
/// (including equipped skill grants) to the same EnableSkill note used by the
/// editor. Historical notes are therefore observations, not proof of learning.
/// Only the exact parsed, preserved note may supply candidates; fresh native
/// selections continue to use ordinary occupation validation.
fn legacy_skill_observations(project: &NativeProject) -> Option<BTreeMap<u32, u16>> {
    let mut note = BTreeMap::new();
    for line in project
        .details
        .legacy_skill_note
        .as_deref()?
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        let (id, level) = crate::io::category_preset::parse_learned_skill_line(line)?;
        if id == 0 || note.insert(id, level).is_some() {
            return None;
        }
    }
    // The original note is immutable evidence of historical observations.
    // Editing the current profession's learned tree must not invalidate an
    // unchanged external observation. Conversely, edited/new outside skills
    // must not inherit provenance from an unrelated historical entry.
    let mut stored = BTreeMap::new();
    for (id, level) in &project.skills {
        let StoredId::Official(id) = id else {
            return None;
        };
        let id = u32::try_from(*id).ok()?;
        if stored.insert(id, *level).is_some() {
            return None;
        }
    }
    note.retain(|id, level| stored.get(id) == Some(level));
    Some(note)
}

pub(super) struct ProjectEvidence {
    pub(super) rrf_omissions: Option<ProjectDiagnostic>,
    pub(super) inactive_equipment: Vec<ProjectDiagnostic>,
    pub(super) observed: Vec<(u32, u16)>,
    pub(super) zero_observations: Vec<ProjectDiagnostic>,
}

pub(super) struct NormalizedProject {
    pub(super) build: Build,
    pub(super) evidence: ProjectEvidence,
}

impl RuntimeCatalog {
    /// A positively typed projectile which the current profession cannot use
    /// is an inactive historical preset, not an unknown or executable effect.
    /// Keep the original observation; never silently exempt unknown data or
    /// otherwise eligible projectiles from normal Core validation.
    fn inactive_legacy_projectile(&self, project: &NativeProject, weapon: u64, ammo: u64) -> bool {
        use crate::{
            item_metadata::ItemKind,
            legality::{Player, Violation},
            ItemId,
        };
        use std::num::NonZeroU64;
        let (Some(base_level), Some(weapon_id), Some(ammo_id)) = (
            project
                .stats
                .get("base_level")
                .and_then(|n| u16::try_from(*n).ok()),
            NonZeroU64::new(weapon),
            NonZeroU64::new(ammo),
        ) else {
            return false;
        };
        let player = Player {
            job_id: project.job_id,
            base_level,
        };
        matches!(
            self.programs.item_metadata(ammo).map(|m| &m.kind),
            Ok(ItemKind::Cannonball | ItemKind::Ammo)
        ) && self
            .placements
            .catalog
            .equipment_candidate(player, 4, &ItemId(Id::Official(weapon_id)))
            .is_ok()
            && matches!(
                self.placements.catalog.equipment_candidate(
                    player,
                    110,
                    &ItemId(Id::Official(ammo_id))
                ),
                Err(Violation::WrongJob(_))
            )
    }

    pub(super) fn normalize_project(&self, project: &NativeProject) -> Result<NormalizedProject> {
        project
            .validate()
            .map_err(ProjectCalculationError::Invalid)?;
        if project.region != "TWRO" {
            return Err(invalid("region"));
        }
        for key in project.stats.keys() {
            if !STAT_KEYS.contains(&key.as_str())
                && !matches!(key.as_str(), "base_level" | "job_level" | "mhp" | "msp")
            {
                return Err(invalid(&format!("stats.{key}")));
            }
        }
        // Replay evidence is never an evaluated input. Return supported
        // partial effects before review, but do not mark the result complete
        // or allow downstream export/rotation to treat omissions as verified.
        let rrf_omissions = project
            .combat
            .get("rrf_import_evidence")
            .map(|evidence| {
                if evidence.get("schema_version").and_then(Value::as_u64) != Some(1) {
                    return Err(invalid("rrf_import_evidence.schema_version"));
                }
                let warnings = evidence
                    .get("warnings")
                    .and_then(Value::as_array)
                    .ok_or_else(|| invalid("rrf_import_evidence.warnings"))?;
                if warnings.iter().any(|w| !w.is_string()) {
                    return Err(invalid("rrf_import_evidence.warnings"));
                }
                Ok(ProjectDiagnostic::RrfImportOmissions {
                    count: warnings.len(),
                    reviewed: evidence.get("reviewed").and_then(Value::as_bool) == Some(true),
                })
            })
            .transpose()?;
        fields(&project.combat, COMBAT_KEYS, "combat")?;
        let d = &project.details;
        let mut inactive_equipment = Vec::new();
        let mut unresolved_slots = Vec::new();
        for entry in &d.unverified_equipment {
            let source = match &entry.item {
                Some(StoredId::Official(ammo))
                    if entry.slot == 110
                        && entry.candidates.as_slice() == [StoredId::Official(*ammo)]
                        && entry.refine == 0
                        && entry.grade == 0
                        && entry.note.trim().is_empty()
                        && entry.reason == "known_identity_not_eligible"
                        && !project.equipment.iter().any(|e| e.slot == 110)
                        && !d.dormant_attachments.iter().any(|a| a.slot == 110) =>
                {
                    project
                        .equipment
                        .iter()
                        .find(|e| e.slot == 4)
                        .and_then(|e| match e.item {
                            StoredId::Official(weapon)
                                if self.inactive_legacy_projectile(project, weapon, *ammo) =>
                            {
                                Some((*ammo, weapon))
                            }
                            _ => None,
                        })
                }
                _ => None,
            };
            if let Some((item, right_weapon)) = source {
                inactive_equipment.push(ProjectDiagnostic::InactiveLegacyProjectile {
                    slot: entry.slot,
                    item,
                    right_weapon,
                });
            } else {
                unresolved_slots.push(entry.slot);
            }
        }
        if !unresolved_slots.is_empty() {
            return Err(ProjectCalculationError::UnverifiedEquipment {
                slots: unresolved_slots,
            });
        }
        let mut build = Build {
            job_id: project.job_id,
            equipment: project
                .equipment
                .iter()
                .map(Equipment::try_from)
                .collect::<std::result::Result<_, _>>()
                .map_err(ProjectCalculationError::Invalid)?,
            skills: project
                .skills
                .iter()
                .map(|(id, lv)| Ok((SkillId(stable_id(id, "skills.id")?), *lv)))
                .collect::<Result<_>>()?,
            target: project
                .target
                .as_ref()
                .map(|id| stable_id(id, "target").map(MonsterId))
                .transpose()?,
        };
        let mut observed = Vec::new();
        let mut zero_observations = Vec::new();
        if let (Some(note), Ok(tree)) = (
            legacy_skill_observations(project),
            self.skill_allocation(build.job_id),
        ) {
            build.skills.retain(|(skill, level)| {
                let Id::Official(id) = skill.0 else {
                    return true;
                };
                let id = id.get();
                if !tree.contains_skill(id)
                    && note.get(&id) == Some(level)
                    && self
                        .skills
                        .labels()
                        .iter()
                        .any(|label| label.id.get() == id)
                {
                    if *level == 0 {
                        zero_observations
                            .push(ProjectDiagnostic::LegacyZeroSkillObservation { id });
                    } else {
                        observed.push((id, *level));
                    }
                    false
                } else {
                    true
                }
            });
        }
        Ok(NormalizedProject {
            build,
            evidence: ProjectEvidence {
                rrf_omissions,
                inactive_equipment,
                observed,
                zero_observations,
            },
        })
    }
}
