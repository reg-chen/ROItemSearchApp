//! Translate historical/project diagnostics into the common stable issue
//! contract. Source evidence is preserved in the original structured result.
use super::project_calculation::{
    ProjectCalculation, ProjectCalculationError, ProjectDiagnostic, ProjectRotationError,
};
use crate::{
    core::calculation::diagnostics::{Facts, Impact, Issue, Severity},
    io::runtime_catalog::ExternalSkillKind,
    rotation::RotationError,
    status::AspdUnavailable,
};

impl ProjectDiagnostic {
    fn descriptor(&self) -> (&'static str, Severity, Impact, &'static str) {
        use ProjectDiagnostic as D;
        match self {
            D::RrfImportOmissions { reviewed, .. } => (
                "rrf_import_omissions",
                Severity::Warning,
                if *reviewed {
                    Impact::None
                } else {
                    Impact::Incomplete
                },
                "rrf_import_evidence",
            ),
            D::DormantAttachment {
                requires_review: true,
                ..
            } => (
                "unverified_dormant_attachment",
                Severity::Warning,
                Impact::Incomplete,
                "equipment",
            ),
            D::DormantAttachment { .. } => (
                "dormant_attachment",
                Severity::Info,
                Impact::None,
                "equipment",
            ),
            D::VisualOnlyAttachment { .. } => (
                "visual_only_attachment",
                Severity::Info,
                Impact::None,
                "equipment",
            ),
            D::MissingLegacyProgram { .. } => (
                "missing_legacy_program",
                Severity::Warning,
                Impact::Incomplete,
                "equipment",
            ),
            D::DormantConfirmedAttachment { .. } => (
                "dormant_confirmed_attachment",
                Severity::Info,
                Impact::None,
                "equipment",
            ),
            D::MigrationCorrection => (
                "migration_correction",
                Severity::Info,
                Impact::None,
                "project",
            ),
            D::LegacySkillGrant { .. } => (
                "legacy_skill_grant",
                Severity::Info,
                Impact::None,
                "learned_skills",
            ),
            D::ExternalSkillObservation { .. } => (
                "external_skill_observation",
                Severity::Info,
                Impact::None,
                "external_skills",
            ),
            D::LegacyBuffObservation { .. } => (
                "legacy_buff_observation",
                Severity::Info,
                Impact::None,
                "buffs",
            ),
            D::InactiveLegacyBuffObservation { .. } => (
                "inactive_legacy_buff_observation",
                Severity::Info,
                Impact::None,
                "buffs",
            ),
            D::LegacyZeroSkillObservation { .. } => (
                "legacy_zero_skill_observation",
                Severity::Info,
                Impact::None,
                "learned_skills",
            ),
            D::InactiveLegacyProjectile { .. } => (
                "inactive_legacy_projectile",
                Severity::Warning,
                Impact::None,
                "equipment",
            ),
            D::IncomingDamageNotCalculated => (
                "incoming_damage_not_calculated",
                Severity::Warning,
                Impact::Unavailable,
                "defense",
            ),
            D::EffectDiagnostics { .. } => (
                "effect_diagnostics",
                Severity::Warning,
                Impact::Incomplete,
                "effects",
            ),
        }
    }
    pub fn impact(&self) -> Impact {
        self.descriptor().2
    }
    pub fn issue(&self) -> Issue {
        use ProjectDiagnostic as D;
        let (code, severity, impact, field) = self.descriptor();
        let mut issue = Issue::new(code, severity, impact, field);
        match *self {
            D::DormantAttachment { slot, socket, .. }
            | D::DormantConfirmedAttachment { slot, socket } => {
                issue.location.slot = Some(slot);
                issue.location.socket = Some(socket);
            }
            D::VisualOnlyAttachment {
                slot,
                socket,
                item,
                legacy_confirmed,
            } => {
                issue.location.slot = Some(slot);
                issue.location.socket = Some(socket);
                issue.location.item_id = Some(item.to_string());
                issue.facts = Facts::LegacyAttachment {
                    confirmed: legacy_confirmed,
                };
            }
            D::MissingLegacyProgram { slot, socket, item } => {
                issue.location.slot = Some(slot);
                issue.location.socket = Some(socket);
                issue.location.item_id = Some(item.to_string());
            }
            D::LegacySkillGrant {
                id,
                reported,
                granted,
            } => {
                issue.location.skill_id = Some(id.to_string());
                issue.facts = Facts::SkillObservation {
                    reported,
                    granted: Some(granted.to_string()),
                };
            }
            D::ExternalSkillObservation { id, reported, kind } => {
                issue.location.skill_id = Some(id.to_string());
                issue.facts = Facts::ExternalSkillObservation {
                    reported,
                    observation_kind: match kind {
                        ExternalSkillKind::ExternalAction => "external_action",
                        ExternalSkillKind::PartyEffect => "party_effect",
                        ExternalSkillKind::TargetEffect => "target_effect",
                    },
                };
            }
            D::LegacyBuffObservation { id, reported }
            | D::InactiveLegacyBuffObservation { id, reported } => {
                issue.location.skill_id = Some(id.to_string());
                issue.facts = Facts::SkillObservation {
                    reported,
                    granted: None,
                };
            }
            D::LegacyZeroSkillObservation { id } => {
                issue.location.skill_id = Some(id.to_string());
                issue.facts = Facts::SkillObservation {
                    reported: 0,
                    granted: None,
                };
            }
            D::InactiveLegacyProjectile {
                slot,
                item,
                right_weapon,
            } => {
                issue.location.slot = Some(slot);
                issue.location.item_id = Some(item.to_string());
                issue.facts = Facts::Projectile {
                    right_weapon_id: right_weapon.to_string(),
                };
            }
            D::EffectDiagnostics { count } | D::RrfImportOmissions { count, .. } => {
                issue.facts = Facts::Count { count }
            }
            D::MigrationCorrection | D::IncomingDamageNotCalculated => {}
        }
        issue
    }
}

impl ProjectCalculationError {
    pub fn issues(&self) -> Vec<Issue> {
        match self {
            Self::Invalid(reason) => {
                vec![Issue::rejected("invalid_project", "project").message(reason)]
            }
            Self::InvalidField(field) => vec![Issue::rejected("invalid_project_field", field)],
            Self::InvalidScenario(reason) => vec![reason.issue()],
            Self::UnverifiedEquipment { slots } => slots
                .iter()
                .map(|&slot| {
                    let mut issue = Issue::rejected("unverified_equipment", "equipment");
                    issue.location.slot = Some(slot);
                    issue
                })
                .collect(),
            Self::UnverifiedLegacySkills(skills) => skills
                .iter()
                .map(|skill| {
                    let mut issue = Issue::rejected("unverified_legacy_skill", "learned_skills");
                    issue.location.skill_id = Some(skill.id.to_string());
                    issue.facts = Facts::SkillObservation {
                        reported: skill.reported,
                        granted: Some(skill.granted.to_string()),
                    };
                    issue
                })
                .collect(),
            Self::Combat(error) => vec![error.issue()],
        }
    }
}
impl ProjectCalculation {
    /// Warnings/facts are additive; a missing timing or optional incoming
    /// defense projection is not an invented zero or a rejected character.
    pub fn issues(&self) -> Vec<Issue> {
        let mut issues: Vec<_> = self
            .diagnostics
            .iter()
            .map(ProjectDiagnostic::issue)
            .collect();
        issues.extend(
            self.calculation
                .character
                .special_effects
                .forced_placement_violations
                .iter()
                .map(crate::legality::LegalityError::forced_issue),
        );
        issues.extend(
            self.calculation
                .skills
                .iter()
                .filter_map(|skill| skill.timing.as_ref().err().map(|err| err.issue(&skill.id))),
        );
        if let Err(reason) = &self.calculation.character.status.aspd {
            let code = match reason {
                AspdUnavailable::MissingJob => "aspd_missing_job",
                AspdUnavailable::UnsupportedWeapon => "aspd_unsupported_weapon",
                AspdUnavailable::UnsupportedDualWeapons => "aspd_unsupported_dual_weapons",
                AspdUnavailable::NonPositiveBase => "aspd_nonpositive_base",
                AspdUnavailable::NonPositiveDualBase => "aspd_nonpositive_dual_base",
                AspdUnavailable::InvalidNumericInput => "aspd_invalid_input",
            };
            let mut issue = Issue::new(code, Severity::Warning, Impact::Unavailable, "aspd");
            issue.location.job_id = Some(self.job_id);
            issues.push(issue);
        }
        if let Err(reason) = self.defense {
            issues.push(
                Issue::new(
                    "defense_unavailable",
                    Severity::Warning,
                    Impact::Unavailable,
                    "defense",
                )
                .message(reason),
            );
        }
        issues
    }
}
impl ProjectRotationError {
    pub fn issues(&self) -> Vec<Issue> {
        match self {
            Self::Calculation(e) => e.issues(),
            Self::Rotation(e) => {
                use RotationError as R;
                let (code, entry) = match *e {
                    R::InvalidOptions => ("invalid_rotation_options", None),
                    R::NoActiveCards => ("no_active_rotation_cards", None),
                    R::NoManualCards => ("no_manual_rotation_cards", None),
                    R::InvalidCard(id) => ("invalid_rotation_card", Some(id)),
                    R::DuplicateCard(id) => ("duplicate_rotation_card", Some(id)),
                    R::ZeroInterval(id) => ("zero_rotation_interval", Some(id)),
                    R::EventLimit(_) => ("rotation_event_limit", None),
                    R::IncompleteProject => ("incomplete_rotation_project", None),
                    R::MissingAspd => ("rotation_aspd_unavailable", None),
                    R::MissingTiming(id) => ("rotation_timing_unavailable", Some(id)),
                };
                let mut issue = Issue::rejected(code, "rotation");
                issue.location.entry_id = entry;
                if let R::EventLimit(limit) = *e {
                    issue.facts = Facts::Count { count: limit };
                }
                vec![issue]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_issues_preserve_completion_and_identity() {
        let cases = [
            ProjectDiagnostic::DormantAttachment {
                slot: 41,
                socket: 3,
                requires_review: true,
            },
            ProjectDiagnostic::DormantAttachment {
                slot: 41,
                socket: 3,
                requires_review: false,
            },
            ProjectDiagnostic::VisualOnlyAttachment {
                slot: 44,
                socket: 3,
                item: 314172,
                legacy_confirmed: true,
            },
            ProjectDiagnostic::MissingLegacyProgram {
                slot: 4,
                socket: 2,
                item: 4700,
            },
            ProjectDiagnostic::EffectDiagnostics { count: 2 },
            ProjectDiagnostic::IncomingDamageNotCalculated,
            ProjectDiagnostic::ExternalSkillObservation {
                id: 5269,
                reported: 5,
                kind: ExternalSkillKind::PartyEffect,
            },
        ];
        for diagnostic in cases {
            assert_eq!(
                diagnostic.blocks_completion(),
                diagnostic.issue().blocks_completion()
            );
        }
        let issue = cases[2].issue();
        let json = serde_json::to_value(issue).unwrap();
        assert_eq!(json["code"], "visual_only_attachment");
        assert_eq!(json["location"]["item_id"], "314172");
        assert_eq!(json["impact"], "none");
        let issue = ProjectCalculationError::InvalidField("combat.unknown".into())
            .issues()
            .remove(0);
        assert_eq!(issue.code, "invalid_project_field");
        assert_eq!(issue.location.field.as_deref(), Some("combat.unknown"));
        assert!(issue.blocks_completion());
    }
}
