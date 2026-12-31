//! Stable machine-readable calculation issues. Display text is explanatory
//! only; clients branch on code, impact and typed locations, never Debug text.
use crate::{
    character::{CharacterCalculation, CharacterError},
    combat::{CombatError, TimingUnavailable},
    core::entities::build::format_id,
    legality::{LegalityError, Violation},
    rune_rules::RuneError,
    skill_allocation::SkillAllocationReport,
    special::{LegacyAttachmentState, SpecialInputError},
    ItemId, SkillId,
};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Info,
    Warning,
    Error,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Impact {
    None,
    /// Result is available, but a dependent feature may be unavailable.
    Unavailable,
    /// Calculation returned output, but effect coverage is incomplete.
    Incomplete,
    /// Request is rejected, no complete calculation result.
    Rejected,
}

impl Impact {
    pub const fn blocks_completion(self) -> bool {
        matches!(self, Self::Incomplete | Self::Rejected)
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Location {
    pub field: Option<String>,
    pub slot: Option<u16>,
    pub socket: Option<u8>,
    /// Canonical decimal official ID or custom:<32 hex>, never a name.
    pub item_id: Option<String>,
    pub skill_id: Option<String>,
    pub job_id: Option<u32>,
    pub entry_id: Option<u64>,
}
pub fn skill_id(id: &SkillId) -> String {
    format_id(&id.0)
}
pub fn item_id(id: &ItemId) -> String {
    format_id(&id.0)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Facts {
    None,
    Limit {
        actual: u64,
        limit: u64,
    },
    RelatedSlot {
        slot: u16,
    },
    RelatedSocket {
        socket: u8,
    },
    SkillAllocation {
        report: SkillAllocationReport,
    },
    SkillObservation {
        reported: u16,
        granted: Option<String>,
    },
    ExternalSkillObservation {
        reported: u16,
        observation_kind: &'static str,
    },
    Count {
        count: usize,
    },
    LegacyAttachment {
        confirmed: bool,
    },
    Projectile {
        right_weapon_id: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Issue {
    pub code: &'static str,
    pub severity: Severity,
    pub impact: Impact,
    pub location: Location,
    pub facts: Facts,
    /// Human-readable only, optional and not a machine discriminator.
    pub message: Option<String>,
}
impl Issue {
    pub fn new(code: &'static str, severity: Severity, impact: Impact, field: &str) -> Self {
        Self {
            code,
            severity,
            impact,
            location: Location {
                field: Some(field.to_owned()),
                ..Default::default()
            },
            facts: Facts::None,
            message: None,
        }
    }
    pub fn rejected(code: &'static str, field: &str) -> Self {
        Self::new(code, Severity::Error, Impact::Rejected, field)
    }
    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }
    pub fn blocks_completion(&self) -> bool {
        self.impact.blocks_completion()
    }
}

/// Typed at the validation site, preserving existing human error messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputFault {
    pub code: &'static str,
    pub field: &'static str,
    pub message: &'static str,
}
impl InputFault {
    pub const fn new(code: &'static str, field: &'static str, message: &'static str) -> Self {
        Self {
            code,
            field,
            message,
        }
    }
    pub fn issue(self) -> Issue {
        Issue::rejected(self.code, self.field).message(self.message)
    }
}
impl std::fmt::Display for InputFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message)
    }
}

impl Violation {
    pub fn issue(&self) -> Issue {
        use Violation as V;
        let code = match self {
            V::UnknownJob(_) => "unknown_job",
            V::InvalidBaseLevel => "invalid_base_level",
            V::UnknownEquipment => "unknown_equipment",
            V::UnknownCard => "unknown_card",
            V::AttachmentWithoutHost => "attachment_without_host",
            V::UnverifiedEnchant => "unverified_enchant",
            V::MissingProgram(_) => "missing_item_program",
            V::WrongSlot(_) => "wrong_equipment_slot",
            V::WrongJob(_) => "wrong_equipment_job",
            V::BaseLevel { .. } => "insufficient_base_level",
            V::Refine { .. } => "invalid_refine",
            V::Grade { .. } => "invalid_grade",
            V::TooManySockets => "too_many_sockets",
            V::WrongSocket(_) => "wrong_socket",
            V::WrongCardTarget(_) => "wrong_card_target",
            V::OverlappingSocket(_) => "overlapping_socket",
            V::DuplicateSlot => "duplicate_equipment_slot",
            V::ExclusiveSlot(_) => "exclusive_equipment_slot",
            V::RequiredSlot(_) => "required_equipment_slot",
        };
        let mut issue = Issue::rejected(code, "equipment");
        issue.facts = match self {
            V::BaseLevel { actual, minimum } => Facts::Limit {
                actual: u64::from(*actual),
                limit: u64::from(*minimum),
            },
            V::Refine { actual, maximum } | V::Grade { actual, maximum } => Facts::Limit {
                actual: u64::from(*actual),
                limit: u64::from(*maximum),
            },
            V::WrongSlot(slot)
            | V::WrongCardTarget(slot)
            | V::ExclusiveSlot(slot)
            | V::RequiredSlot(slot) => Facts::RelatedSlot { slot: *slot },
            V::WrongSocket(socket) | V::OverlappingSocket(socket) => {
                Facts::RelatedSocket { socket: *socket }
            }
            _ => Facts::None,
        };
        match self {
            V::UnknownJob(id) | V::WrongJob(id) => issue.location.job_id = Some(*id),
            V::MissingProgram(message) => issue.message = Some(message.clone()),
            _ => {}
        }
        issue
    }
}
impl LegalityError {
    /// The same original violation, explicitly allowed by request policy.
    pub fn forced_issue(&self) -> Issue {
        let mut issue = self.issue();
        issue.severity = Severity::Warning;
        issue.impact = Impact::None;
        issue
    }

    pub fn issue(&self) -> Issue {
        let mut issue = self.violation.issue();
        issue.location.slot = Some(self.slot);
        issue.location.socket = self.socket;
        issue.location.item_id = self.item.as_ref().map(item_id);
        issue
    }
}
impl SpecialInputError {
    pub fn issue(&self) -> Issue {
        match self {
            Self::Pet(reason) => {
                let mut issue = reason.issue();
                issue.location.field = Some("pet".into());
                issue.location.slot = Some(101);
                issue
            }
            Self::Placement(reason) => reason.issue(),
            Self::InvalidSharedSlot(slot) => {
                let mut issue =
                    Issue::rejected("invalid_shared_costume_slot", "shared_costume_slots");
                issue.location.slot = Some(*slot);
                issue
            }
            Self::UnconfirmedLegacyAttachment(a) => {
                let mut issue = Issue::rejected(
                    "unconfirmed_legacy_attachment",
                    "confirmed_legacy_attachments",
                );
                issue.location.slot = Some(a.slot);
                issue.location.socket = Some(a.socket);
                issue.location.item_id = Some(a.item.to_string());
                issue
            }
            Self::EffectPlan(reason) => {
                Issue::rejected("invalid_effect_plan", "equipment").message(reason)
            }
            Self::AttackSelection(reason) => {
                Issue::rejected("invalid_attack_selection", "attack_selections").message(reason)
            }
            Self::SocketConflict { slot, socket } => {
                let mut issue = Issue::rejected("socket_conflict", "equipment");
                issue.location.slot = Some(*slot);
                issue.location.socket = Some(*socket);
                issue
            }
        }
    }
}
impl CharacterError {
    pub fn issue(&self) -> Issue {
        match self {
            Self::InvalidInput(reason) => reason.issue(),
            Self::Placement(reason) => reason.issue(),
            Self::SkillSource(reason) => {
                Issue::rejected("skill_allocation_source_unavailable", "learned_skills")
                    .message(reason)
            }
            Self::Skills(report) => {
                let mut issue = Issue::rejected("invalid_skill_allocation", "learned_skills");
                issue.facts = Facts::SkillAllocation {
                    report: report.clone(),
                };
                issue
            }
            Self::Rune(reason) => {
                let code = match reason {
                    RuneError::UnknownMonument => "unknown_rune_monument",
                    RuneError::MissingProgram => "missing_rune_program",
                    RuneError::GroupLimit { .. } => "rune_group_limit",
                    RuneError::RefineLimit(_) => "rune_refine_limit",
                };
                let mut issue = Issue::rejected(code, "rune");
                issue.location.slot = Some(100);
                if let RuneError::GroupLimit { actual, maximum } = reason {
                    issue.facts = Facts::Limit {
                        actual: u64::from(*actual),
                        limit: u64::from(*maximum),
                    };
                }
                issue
            }
            Self::Special(reason) => reason.issue(),
            Self::Effects(reason) => {
                Issue::rejected("effect_evaluation_failed", "effects").message(reason)
            }
            Self::Status(reason) => {
                Issue::rejected("character_status_failed", "status").message(*reason)
            }
        }
    }
}
impl CombatError {
    pub fn issue(&self) -> Issue {
        match self {
            Self::Character(reason) => reason.issue(),
            Self::Input(reason) => reason.issue(),
            Self::Skill { id, kind, reason } => {
                let mut issue = Issue::rejected(kind.code(), "selected_skills").message(reason);
                issue.location.skill_id = Some(skill_id(id));
                issue
            }
        }
    }
}
impl CharacterCalculation {
    pub fn issues(&self) -> Vec<Issue> {
        let mut issues: Vec<_> = self
            .special_effects
            .forced_placement_violations
            .iter()
            .map(LegalityError::forced_issue)
            .collect();
        let count = self.effect_diagnostic_count();
        if count > 0 {
            let mut issue = Issue::new(
                "effect_diagnostics",
                Severity::Warning,
                Impact::Incomplete,
                "effects",
            );
            issue.facts = Facts::Count { count };
            issues.push(issue);
        }
        for a in &self.special_effects.legacy_attachments {
            let (code, severity, impact) = match a.state {
                LegacyAttachmentState::SourceProgramMissing => (
                    "missing_legacy_program",
                    Severity::Warning,
                    Impact::Incomplete,
                ),
                LegacyAttachmentState::VisualOnly => {
                    ("visual_only_attachment", Severity::Info, Impact::None)
                }
                LegacyAttachmentState::DormantHost => {
                    ("dormant_confirmed_attachment", Severity::Info, Impact::None)
                }
                _ => continue,
            };
            let mut issue = Issue::new(code, severity, impact, "equipment");
            issue.location.slot = Some(a.selection.slot);
            issue.location.socket = Some(a.selection.socket);
            issue.location.item_id = Some(a.selection.item.to_string());
            issues.push(issue);
        }
        issues
    }
}
impl TimingUnavailable {
    pub fn issue(&self, id: &SkillId) -> Issue {
        let code = match self {
            Self::CustomSkill => "custom_skill_timing_unavailable",
            Self::MissingSkill => "missing_skill_timing",
            Self::Source(_) => "skill_timing_source_unavailable",
            Self::Calculation(_) => "skill_timing_calculation_failed",
        };
        let mut issue = Issue::new(code, Severity::Warning, Impact::Unavailable, "skill_timing");
        issue.location.skill_id = Some(skill_id(id));
        issue.message = match self {
            Self::Source(s) => Some(s.clone()),
            Self::Calculation(s) => Some((*s).into()),
            _ => None,
        };
        issue
    }
}
