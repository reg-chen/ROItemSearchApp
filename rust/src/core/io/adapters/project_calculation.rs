//! Native v3 calculation adapter. Persisted editor state and historical
//! evidence do not acquire authorization merely because a file decodes.
use crate::{
    attack::BattleTarget,
    character::CharacterRequest,
    combat::{
        CombatCalculation, CombatError, DamageModifiers, ResolvedBattleTarget,
        ResolvedCombatRequest, SkillFailure, SkillUse, SkillWeights,
    },
    damage::SpecialDamage,
    defense::{DefenseProfile, DefenseTarget},
    io::{
        project_json::{NativeProject, StoredId},
        runtime_catalog::{ExternalSkillKind, RuntimeCatalog},
    },
    monster::Monster,
    rotation::{
        aspd_interval_ms, simulate_rotation, RotationCard, RotationError, RotationOptions,
        RotationResult, RotationSkill,
    },
    rune_rules::RuneSelection,
    skill_rules::SkillRuleCatalog,
    special::{CharacterExtras, LegacyAttachmentState},
    stats::StatVector,
    status::PoolInput,
    Build, Equipment, Id, MonsterId, SkillId,
};
use serde_json::{Map, Value};
use std::{
    collections::BTreeMap,
    num::{NonZeroU32, NonZeroU64},
};

const STAT_KEYS: [&str; 12] = [
    "str", "agi", "vit", "int", "dex", "luk", "pow", "sta", "wis", "spl", "con", "crt",
];
const TARGET_KEYS: [&str; 12] = [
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
    "editor_force_search",
    "rrf_import_evidence",
    // The legacy blank project may retain a null attack selection.
    "skill_id",
    "skill_level",
    "formula_override",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectTargetSource {
    /// Manual scenario without an invented monster identity.
    Manual,
    /// Explicit saved controls, associated with the original official ID;
    /// not represented as a fresh fetch of the official monster.
    SavedOfficial(u32),
    ResolvedOfficial(u32),
    Custom(u128),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectDiagnostic {
    /// RRF observations omitted from the current editable Build. The user may
    /// explicitly accept the omissions, but evidence is never an effect input.
    RrfImportOmissions {
        count: usize,
        reviewed: bool,
    },
    DormantAttachment {
        slot: u16,
        socket: u8,
        requires_review: bool,
    },
    /// A known non-numerical appearance. A dormant attachment retains its
    /// unverified placement and must not become an eligible active item.
    VisualOnlyAttachment {
        slot: u16,
        socket: u8,
        item: u64,
        legacy_confirmed: bool,
    },
    MissingLegacyProgram {
        slot: u16,
        socket: u8,
        item: u64,
    },
    DormantConfirmedAttachment {
        slot: u16,
        socket: u8,
    },
    MigrationCorrection,
    /// A cross-occupation legacy availability record is supported by the
    /// independently evaluated current effects, never by learned points.
    LegacySkillGrant {
        id: u32,
        reported: u16,
        granted: i128,
    },
    /// A preserved external party/target skill observation, not learned
    /// or enabled. Independently selected Buff effects execute as usual.
    ExternalSkillObservation {
        id: u32,
        reported: u16,
        kind: ExternalSkillKind,
    },
    /// An unchanged historical skill note associated with a separately
    /// selected legacy buff checkbox. It grants neither skills nor points.
    LegacyBuffObservation {
        id: u32,
        reported: u16,
    },
    /// A known manually selectable buff retained in a historical availability
    /// note after its grant/checkbox disappeared. It has no active effect.
    InactiveLegacyBuffObservation {
        id: u32,
        reported: u16,
    },
    /// An exact source row at level zero is not a learned skill.
    LegacyZeroSkillObservation {
        id: u32,
    },
    /// Exact owner-confirmed old projectile preset retained outside active gear.
    InactiveLegacyProjectile {
        slot: u16,
        item: u64,
        right_weapon: u64,
    },
    /// A persisted source field is for incoming damage, not outgoing damage.
    IncomingDamageNotCalculated,
    /// Executed effect program reported a diagnostic (full report retained).
    EffectDiagnostics {
        count: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnverifiedLegacySkill {
    pub id: u32,
    pub reported: u16,
    pub granted: i128,
}

#[derive(Debug)]
pub enum ProjectCalculationError {
    Invalid(String),
    InvalidField(String),
    InvalidScenario(crate::core::calculation::diagnostics::InputFault),
    UnverifiedEquipment { slots: Vec<u16> },
    UnverifiedLegacySkills(Vec<UnverifiedLegacySkill>),
    Combat(CombatError),
}
impl std::fmt::Display for ProjectCalculationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(reason) => f.write_str(reason),
            Self::InvalidField(field) => write!(f, "invalid or unsupported project field: {field}"),
            Self::InvalidScenario(reason) => write!(
                f,
                "invalid or unsupported project field: {}",
                reason.message
            ),
            Self::UnverifiedEquipment { slots } => {
                write!(f, "unverified equipment in slots {slots:?}")
            }
            Self::UnverifiedLegacySkills(skills) => {
                write!(
                    f,
                    "legacy skill availability lacks current grant evidence: {skills:?}"
                )
            }
            Self::Combat(error) => error.fmt(f),
        }
    }
}
impl std::error::Error for ProjectCalculationError {}

#[derive(Debug)]
pub struct ProjectCalculation {
    pub calculation: CombatCalculation,
    pub job_id: u32,
    pub base_level: u16,
    pub job_level: u16,
    /// Ordinary validated gear actually supplied to the calculation. Special
    /// slots/attachments have their own typed result on CharacterCalculation.
    pub effective_equipment: Vec<Equipment>,
    pub target_source: ProjectTargetSource,
    pub defense: std::result::Result<DefenseProfile, &'static str>,
    pub diagnostics: Vec<ProjectDiagnostic>,
}
/// Session-only selected skill; the main editor's saved formula/element is
/// applied only to the same skill ID, unless this selection overrides element.
#[derive(Clone, Debug)]
pub struct ProjectSkillSelection {
    pub id: SkillId,
    pub level: u16,
    pub element_override: Option<u32>,
}

#[derive(Debug)]
pub struct ProjectRotation {
    pub project: ProjectCalculation,
    pub aspd_ms: u32,
    pub timeline: RotationResult,
}

#[derive(Debug)]
pub enum ProjectRotationError {
    Calculation(ProjectCalculationError),
    Rotation(RotationError),
}
impl std::fmt::Display for ProjectRotationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Calculation(e) => e.fmt(f),
            Self::Rotation(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for ProjectRotationError {}

impl ProjectDiagnostic {
    pub fn blocks_completion(&self) -> bool {
        self.impact().blocks_completion()
    }
}

impl ProjectCalculation {
    /// Completeness refers to the outgoing/status calculation, not incoming
    /// damage or whether a historical migration required review.
    pub fn complete(&self) -> bool {
        self.calculation.complete()
            && !self
                .diagnostics
                .iter()
                .any(ProjectDiagnostic::blocks_completion)
    }
}

type Result<T> = std::result::Result<T, ProjectCalculationError>;
fn invalid(field: &str) -> ProjectCalculationError {
    ProjectCalculationError::InvalidField(field.to_owned())
}
fn invalid_scenario(
    code: &'static str,
    field: &'static str,
    message: &'static str,
) -> ProjectCalculationError {
    ProjectCalculationError::InvalidScenario(
        crate::core::calculation::diagnostics::InputFault::new(code, field, message),
    )
}
fn stable_id(id: &StoredId, field: &str) -> Result<Id> {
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

fn number(value: Option<&Value>, default: f64, field: &str) -> Result<f64> {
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
fn integer(value: Option<&Value>, default: i64, field: &str) -> Result<i64> {
    // Frozen numeric controls use int(float(value)); retain truncation for
    // persisted numeric strings, while rejecting non-numeric source data.
    Ok(number(value, default as f64, field)?.trunc() as i64)
}
fn flag(value: Option<&Value>, default: bool, field: &str) -> Result<bool> {
    match value {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_bool().ok_or_else(|| invalid(field)),
    }
}
fn map(value: Option<&Value>, field: &str) -> Result<Map<String, Value>> {
    match value {
        None | Some(Value::Null) => Ok(Map::new()),
        Some(v) => v.as_object().cloned().ok_or_else(|| invalid(field)),
    }
}
fn fields(object: &Map<String, Value>, allowed: &[&str], path: &str) -> Result<()> {
    if let Some(key) = object.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid(&format!("{path}.{key}")));
    }
    Ok(())
}

fn target(
    project: &NativeProject,
    build: &Build,
    resolved: Option<&Monster>,
) -> Result<(BattleTarget, f64, ProjectTargetSource)> {
    let controls = &project.combat;
    let snapshot = map(controls.get("monster"), "monster")?;
    fields(
        &snapshot,
        &[
            "monster_id",
            "name",
            "level",
            "element_id",
            "element_lv",
            "race_id",
            "class_id",
            "size_id",
            "def_before",
            "def_after",
            "mdef_before",
            "mdef_after",
            "res",
            "mres",
            "monster_f_atk",
            "monster_c_atk",
            "monster_f_matk",
            "monster_c_matk",
            "monster_LUK",
        ],
        "monster",
    )?;
    let snapshot_id = integer(snapshot.get("monster_id"), 0, "monster.monster_id")?;
    let manual = TARGET_KEYS.iter().any(|key| controls.contains_key(*key));
    let source = match build.target.as_ref().map(|id| &id.0) {
        None if resolved.is_none() && snapshot_id == 0 => ProjectTargetSource::Manual,
        Some(Id::Custom(id)) if resolved.is_none() && snapshot_id == 0 && manual => {
            ProjectTargetSource::Custom(*id)
        }
        Some(Id::Official(id)) => {
            if snapshot_id != 0 && snapshot_id != i64::from(id.get()) {
                return Err(invalid_scenario(
                    "saved_target_identity_mismatch",
                    "target",
                    "target/saved monster ID mismatch",
                ));
            }
            if resolved.is_some_and(|m| m.id() != build.target) {
                return Err(invalid_scenario(
                    "resolved_target_identity_mismatch",
                    "target",
                    "target/resolved monster ID mismatch",
                ));
            }
            if manual && (snapshot_id == i64::from(id.get()) || resolved.is_some()) {
                ProjectTargetSource::SavedOfficial(id.get())
            } else if !manual {
                let m = resolved.ok_or_else(|| {
                    invalid_scenario(
                        "target_source_unavailable",
                        "target",
                        "target requires resolved monster data",
                    )
                })?;
                return Ok((
                    BattleTarget::try_from(m)
                        .map_err(|message| invalid_scenario("invalid_target", "target", message))?,
                    m.mdef_before as f64,
                    ProjectTargetSource::ResolvedOfficial(id.get()),
                ));
            } else {
                return Err(invalid_scenario(
                    "target_source_identity_required",
                    "target",
                    "target requires matching source identity",
                ));
            }
        }
        _ => {
            return Err(invalid_scenario(
                "invalid_target_identity",
                "target",
                "target identity",
            ))
        }
    };
    // Frozen CharacterBuild uses the explicit scenario fields, not the
    // historical monster snapshot (including its scaled LUK).
    let int = |key: &str, default| integer(controls.get(key), default, key);
    let category = |key, default| -> Result<u32> {
        u32::try_from(int(key, default)?).map_err(|_| invalid(key))
    };
    let field = |key, default| -> Result<f64> { Ok(int(key, default)? as f64) };
    Ok((
        BattleTarget {
            size: category("size", 1)?,
            element: category("element", 0)?,
            element_level: int("element_lv", 1)?.clamp(1, 4) as u32,
            race: category("race", 0)?,
            class: category("class", 0)?,
            def: field("def", 0)?,
            defc: field("defc", 0)?,
            res: field("res", 0)?,
            mdef: field("mdef", 0)?,
            mres: field("mres", 0)?,
            luk: number(controls.get("monster_luk"), 0.0, "monster_luk")?.max(0.0),
        },
        field("mdefc", 0)?,
        source,
    ))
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

impl RuntimeCatalog {
    /// Sole v3 -> calculation entry point. Register no skills from the legacy
    /// note; only verify independently generated cross-occupation grants.
    /// Callers use the formal legacy importer first, or pass a native project
    /// directly. The optional
    /// resolved target comes from a trusted official-data adapter, not a name.
    /// A custom skill editor supplies an immutable compiled rule overlay.
    pub fn calculate_project(
        &self,
        project: &NativeProject,
        resolved: Option<&Monster>,
        rules: &SkillRuleCatalog,
        traced: bool,
    ) -> Result<ProjectCalculation> {
        self.calculate_project_selected(project, resolved, rules, None, traced)
    }

    /// Evaluate one immutable project and a caller-selected ordered set of
    /// damage skills. No changes to learned skills, equipment or saved editor.
    /// An empty selection computes status/effects/defense only.
    pub fn calculate_project_with_skills(
        &self,
        project: &NativeProject,
        resolved: Option<&Monster>,
        rules: &SkillRuleCatalog,
        selections: &[ProjectSkillSelection],
        traced: bool,
    ) -> Result<ProjectCalculation> {
        self.calculate_project_selected(project, resolved, rules, Some(selections), traced)
    }

    fn calculate_project_selected(
        &self,
        project: &NativeProject,
        resolved: Option<&Monster>,
        rules: &SkillRuleCatalog,
        selections: Option<&[ProjectSkillSelection]>,
        traced: bool,
    ) -> Result<ProjectCalculation> {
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
                                if self.legacy_attachments.inactive_projectile_preset(
                                    project.job_id,
                                    weapon,
                                    *ammo,
                                ) =>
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
        let extras = CharacterExtras::try_from(d).map_err(ProjectCalculationError::Invalid)?;
        let rune = d
            .rune
            .as_ref()
            .map(|r| -> Result<_> {
                let item = match r.item {
                    StoredId::Official(id) => {
                        NonZeroU64::new(id).ok_or_else(|| invalid("rune.item"))?
                    }
                    _ => return Err(invalid("rune.item")),
                };
                Ok(RuneSelection {
                    item,
                    groups: r.groups,
                    refine: r.refine,
                })
            })
            .transpose()?;
        let stat = |key: &str| project.stats.get(key).copied().unwrap_or(0);
        let level = |key: &str| u16::try_from(stat(key)).map_err(|_| invalid(key));
        let c = &project.combat;
        let int = |key, default| integer(c.get(key), default, key);
        let flag = |key, default| flag(c.get(key), default, key);
        let pool = |key, percent| -> Result<PoolInput> {
            Ok(PoolInput {
                manual: i128::from(stat(key)),
                current_percent: i32::try_from(int(percent, 100)?).map_err(|_| invalid(percent))?,
            })
        };
        let (battle, mdefc, target_source) = target(project, &build, resolved)?;
        let weights = map(c.get("skill_weights"), "skill_weights")?;
        fields(&weights, &["weapon", "cart", "shield"], "skill_weights")?;
        let weight = |key| -> Result<i128> { Ok(i128::from(integer(weights.get(key), 0, key)?)) };
        let mut special = map(c.get("special"), "special")?;
        // Frozen formula derives total_SRL from actual left gear, not this
        // older editor snapshot (ro_core.py:7429).
        integer(special.remove("total_srl").as_ref(), 0, "special.total_srl")?;
        fields(
            &special,
            &[
                "wanzih",
                "poison_weak",
                "magic_poison",
                "attribute_seal",
                "sneak_attack",
                "spore_attack",
                "dark_crow",
                "rush_attack",
                "oleum_attack",
                "lex_aeterna",
            ],
            "special",
        )?;
        let special: SpecialDamage =
            serde_json::from_value(Value::Object(special)).map_err(|_| invalid("special"))?;
        for key in ["skill_id", "skill_level", "formula_override"] {
            if c.get(key).is_some_and(|v| {
                !v.is_null()
                    && v.as_i64() != Some(0)
                    && v.as_str().is_none_or(|s| !s.trim().is_empty())
            }) {
                return Err(invalid(key));
            }
        }
        let current_id = d
            .attack_skill
            .as_ref()
            .map(|id| stable_id(id, "attack_skill").map(SkillId))
            .transpose()?;
        let uses_current = current_id
            .as_ref()
            .is_some_and(|id| selections.is_none_or(|rows| rows.iter().any(|row| &row.id == id)));
        let current_element = if !uses_current
            || flag("attack_element_auto", false)?
            || c.get("attack_element").is_none_or(Value::is_null)
        {
            None
        } else {
            Some(u32::try_from(int("attack_element", 0)?).map_err(|_| invalid("attack_element"))?)
        };
        let current_formula = d
            .formula_override
            .as_deref()
            .filter(|s| !s.trim().is_empty());
        if current_id.is_none() && (d.attack_level.is_some() || current_formula.is_some()) {
            return Err(invalid_scenario(
                "invalid_attack_selection",
                "selected_skills",
                "attack selection",
            ));
        }
        let skill_weights = if selections.map_or(current_id.is_some(), |rows| !rows.is_empty()) {
            SkillWeights {
                weapon: weight("weapon")?,
                cart: weight("cart")?,
                shield: weight("shield")?,
            }
        } else {
            SkillWeights::default()
        };
        let skill_use = |id: SkillId, level, override_element: Option<u32>| {
            let current = current_id.as_ref() == Some(&id);
            SkillUse {
                id,
                level,
                element_override: override_element.or(if current { current_element } else { None }),
                formula_override: if current { current_formula } else { None },
                weights: skill_weights,
            }
        };
        let mut skills = Vec::new();
        if let Some(selections) = selections {
            for selected in selections {
                skills.push(skill_use(
                    selected.id.clone(),
                    selected.level,
                    selected.element_override,
                ));
            }
        } else if let Some(id) = current_id.clone() {
            let rule = rules.get(&id).ok_or_else(|| {
                ProjectCalculationError::Combat(CombatError::Skill {
                    id: id.clone(),
                    kind: SkillFailure::UnknownRule,
                    reason: "unknown damage rule".into(),
                })
            })?;
            skills.push(skill_use(
                id,
                d.attack_level.unwrap_or(rule.spec().max_level),
                None,
            ));
        }
        let modifiers = DamageModifiers {
            multiplier_percent: number(
                c.get("damage_multiplier_percent"),
                100.0,
                "damage_multiplier_percent",
            )?,
            betelgeuse_reduction_percent: int("betelgeuse_reduction_percent", 0)? as f64,
            special,
        };
        // These are presentation/provenance controls, not extra formula
        // operands. Verify their shape, never execute or double-apply.
        flag("hpsp_input_widget", false)?;
        flag("editor_force_search", false)?;
        int("betelgeuse_def", 0)?;
        int("betelgeuse_soul", 0)?;
        let incoming_element = u32::try_from(int("monster_attack_element", 0)?).ok();
        let calculation = self
            .calculation_catalog()
            .calculate_resolved_combat(
                ResolvedCombatRequest {
                    character: CharacterRequest {
                        build: &build,
                        base_level: level("base_level")?,
                        job_level: level("job_level")?,
                        base_stats: StatVector(STAT_KEYS.map(|key| i128::from(stat(key)))),
                        include_job_bonus: flag("include_job_bonus", true)?,
                        hp: pool("mhp", "hp_percent")?,
                        sp: pool("msp", "sp_percent")?,
                        use_logout_values: flag("use_logout_hpsp", false)?,
                        selected_buffs: &d.selected_buffs,
                        notes: &d.slot_notes,
                        attack_selections: &d.attack_selections,
                        dynamic_skills: &d.dynamic_skills,
                        rune,
                        target: None,
                        traced,
                    },
                    target: ResolvedBattleTarget {
                        id: build.target.clone(),
                        battle,
                        mdefc,
                    },
                    skills: &skills,
                    modifiers,
                },
                &extras,
                rules,
            )
            .map_err(ProjectCalculationError::Combat)?;
        // The remaining learned input has passed normal skill validation.
        // Effects were evaluated once with NONE of the external observations
        // in the input context. A reported grant cannot prove itself or grant
        // unearned passive/occupation skill levels.
        let mut observed_diagnostics = Vec::new();
        let mut unresolved = Vec::new();
        for (id, reported) in observed {
            let granted = calculation
                .character
                .enabled_skills
                .get(&id)
                .copied()
                .unwrap_or(0);
            if granted >= i128::from(reported) {
                observed_diagnostics.push(ProjectDiagnostic::LegacySkillGrant {
                    id,
                    reported,
                    granted,
                });
            } else if let Some(kind) = self.trees.external_observation_kind(id, reported) {
                observed_diagnostics.push(ProjectDiagnostic::ExternalSkillObservation {
                    id,
                    reported,
                    kind,
                });
            } else if self.buffs.displays().any(|buff| {
                buff.skill_ids.contains(&id)
                    && (d.selected_buffs.contains(&buff.id)
                        || buff
                            .buff_ids
                            .iter()
                            .any(|id| d.legacy_buff_ids.contains(id)))
            }) {
                // The old editor stored equipment-provided availability with
                // learned notes. A matching checkbox is independent evidence
                // of a manually selected effect, not of learning/granting
                // this skill. Its catalog effect already ran exactly once.
                observed_diagnostics
                    .push(ProjectDiagnostic::LegacyBuffObservation { id, reported });
            } else if self
                .buffs
                .displays()
                .any(|buff| buff.skill_ids.contains(&id))
                && self
                    .trees
                    .valid_historical_skill_level(&self.skills, id, reported)
            {
                // A historical out-of-job buff availability note may remain
                // after changing gear. Preserve it as evidence only; the
                // explicit checkbox and current grant alone control effects.
                observed_diagnostics
                    .push(ProjectDiagnostic::InactiveLegacyBuffObservation { id, reported });
            } else {
                unresolved.push(UnverifiedLegacySkill {
                    id,
                    reported,
                    granted,
                });
            }
        }
        if !unresolved.is_empty() {
            return Err(ProjectCalculationError::UnverifiedLegacySkills(unresolved));
        }
        let mut diagnostics = d
            .dormant_attachments
            .iter()
            .map(|a| match &a.item {
                Some(StoredId::Official(item))
                    if a.candidates.as_slice() == [StoredId::Official(*item)]
                        && self.is_visual_only_attachment(a.slot, a.socket, *item) =>
                {
                    ProjectDiagnostic::VisualOnlyAttachment {
                        slot: a.slot,
                        socket: a.socket,
                        item: *item,
                        legacy_confirmed: false,
                    }
                }
                _ => ProjectDiagnostic::DormantAttachment {
                    slot: a.slot,
                    socket: a.socket,
                    requires_review: a.requires_review,
                },
            })
            .collect::<Vec<_>>();
        diagnostics.extend(
            rrf_omissions.filter(
                |d| matches!(d,ProjectDiagnostic::RrfImportOmissions{count,..} if *count>0),
            ),
        );
        diagnostics.extend(observed_diagnostics);
        diagnostics.extend(inactive_equipment);
        diagnostics.extend(zero_observations);
        diagnostics.extend(
            d.migration_corrections
                .iter()
                .map(|_| ProjectDiagnostic::MigrationCorrection),
        );
        for a in &calculation.character.special_effects.legacy_attachments {
            match a.state {
                LegacyAttachmentState::VisualOnly => {
                    diagnostics.push(ProjectDiagnostic::VisualOnlyAttachment {
                        slot: a.selection.slot,
                        socket: a.selection.socket,
                        item: a.selection.item.get(),
                        legacy_confirmed: true,
                    })
                }
                LegacyAttachmentState::SourceProgramMissing => {
                    diagnostics.push(ProjectDiagnostic::MissingLegacyProgram {
                        slot: a.selection.slot,
                        socket: a.selection.socket,
                        item: a.selection.item.get(),
                    })
                }
                LegacyAttachmentState::DormantHost => {
                    diagnostics.push(ProjectDiagnostic::DormantConfirmedAttachment {
                        slot: a.selection.slot,
                        socket: a.selection.socket,
                    })
                }
                _ => {}
            }
        }
        let defense = calculation.character.defense_profile(
            level("base_level")?,
            DefenseTarget::from_battle(battle, incoming_element),
        );
        if defense.is_err() {
            diagnostics.push(ProjectDiagnostic::IncomingDamageNotCalculated);
        }
        let count = calculation.character.effect_diagnostic_count();
        if count != 0 {
            diagnostics.push(ProjectDiagnostic::EffectDiagnostics { count });
        }
        Ok(ProjectCalculation {
            calculation,
            job_id: build.job_id,
            base_level: level("base_level")?,
            job_level: level("job_level")?,
            effective_equipment: build.equipment,
            target_source,
            defense,
            diagnostics,
        })
    }

    /// One formal project computation for all active cards; timing and
    /// damage are never accepted from the UI. A missing timing or incomplete
    /// effect model is an explicit error, not a zero-time/zero-damage card.
    pub fn calculate_project_rotation(
        &self,
        project: &NativeProject,
        resolved: Option<&Monster>,
        rules: &SkillRuleCatalog,
        cards: &[RotationCard],
        options: RotationOptions,
        traced: bool,
    ) -> std::result::Result<ProjectRotation, ProjectRotationError> {
        use ProjectRotationError as E;
        let active: Vec<_> = cards.iter().filter(|c| c.enabled).collect();
        if active.is_empty() {
            return Err(E::Rotation(RotationError::NoActiveCards));
        }
        let selections: Vec<_> = active
            .iter()
            .map(|c| ProjectSkillSelection {
                id: c.skill_id.clone(),
                level: c.level,
                element_override: c.element_override,
            })
            .collect();
        let project = self
            .calculate_project_with_skills(project, resolved, rules, &selections, traced)
            .map_err(E::Calculation)?;
        if !project.complete() {
            return Err(E::Rotation(RotationError::IncompleteProject));
        }
        let aspd = project
            .calculation
            .character
            .status
            .aspd
            .as_ref()
            .map_err(|_| E::Rotation(RotationError::MissingAspd))?;
        let aspd_ms = aspd_interval_ms(aspd.capped_int);
        // Frozen rotation truncates the actual floating-point desktop runtime
        // milliseconds to integers, not the displayed/rounded label.
        let ms = |v: f64| {
            (v.is_finite() && v >= 0.0 && v < f64::from(u32::MAX) + 1.0).then_some(v as u32)
        };
        let mut skills = Vec::with_capacity(active.len());
        for (card, result) in active.iter().zip(&project.calculation.skills) {
            let unavailable = || E::Rotation(RotationError::MissingTiming(card.entry_id));
            let t = result.timing.as_ref().map_err(|_| unavailable())?;
            skills.push(RotationSkill {
                entry_id: card.entry_id,
                skill_id: result.id.clone(),
                level: result.level,
                cast_ms: ms(t.cast_total_ms).ok_or_else(unavailable)?,
                gcd_ms: ms(t.delays.global_post_ms).ok_or_else(unavailable)?,
                cooldown_ms: ms(t.delays.cooldown_ms).ok_or_else(unavailable)?,
                damage: result.damage.total_damage as f64,
                min_damage: result.damage.total_damage_min as f64,
                enabled: true,
                uses_aspd: card.uses_aspd,
                auto_cast_target: card.auto_cast_target,
                auto_only: card.auto_only,
                motion_ms: card.motion_ms,
            });
        }
        let timeline = simulate_rotation(&skills, options, aspd_ms).map_err(E::Rotation)?;
        Ok(ProjectRotation {
            project,
            aspd_ms,
            timeline,
        })
    }
}
