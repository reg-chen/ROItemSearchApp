//! Native v3 calculation adapter. Persisted editor state and historical
//! evidence do not acquire authorization merely because a file decodes.
mod input;
mod projection;
mod request;

use crate::{
    combat::{CombatCalculation, CombatError},
    defense::DefenseProfile,
    io::{
        project_json::NativeProject,
        runtime_catalog::{ExternalSkillKind, RuntimeCatalog},
    },
    monster::Monster,
    rotation::{
        aspd_interval_ms, simulate_rotation, timing_ms, RotationCard, RotationError,
        RotationOptions, RotationResult, RotationSkill,
    },
    skill_rules::SkillRuleCatalog,
    Equipment, SkillId,
};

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
    /// Independent movement report; incomplete movement evidence never invalidates damage.
    pub movement: crate::core::calculation::movement::MovementReport,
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
        let prepared = self.prepare_project(project, resolved, rules, selections)?;
        let calculation = self
            .calculation_catalog()
            .calculate_resolved_combat_with_scenario(
                prepared.request(traced),
                &prepared.extras,
                rules,
                &prepared.scenario,
            )
            .map_err(ProjectCalculationError::Combat)?;
        self.project_result(&project.details, prepared, calculation)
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
        let mut skills = Vec::with_capacity(active.len());
        for (card, result) in active.iter().zip(&project.calculation.skills) {
            let unavailable = || E::Rotation(RotationError::MissingTiming(card.entry_id));
            let t = result.timing.as_ref().map_err(|_| unavailable())?;
            skills.push(RotationSkill {
                entry_id: card.entry_id,
                skill_id: result.id.clone(),
                level: result.level,
                cast_ms: timing_ms(t.cast_total_ms).ok_or_else(unavailable)?,
                gcd_ms: timing_ms(t.delays.global_post_ms).ok_or_else(unavailable)?,
                cooldown_ms: timing_ms(t.delays.cooldown_ms).ok_or_else(unavailable)?,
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
