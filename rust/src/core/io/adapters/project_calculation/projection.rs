//! Verify historical evidence against actual evaluated effects and project calculation results.
use super::{
    request::PreparedProject, ProjectCalculation, ProjectCalculationError, ProjectDiagnostic,
    Result, UnverifiedLegacySkill,
};
use crate::{
    combat::CombatCalculation,
    defense::DefenseTarget,
    io::{
        project_json::{BuildDetails, StoredId},
        runtime_catalog::RuntimeCatalog,
    },
    special::LegacyAttachmentState,
};

impl RuntimeCatalog {
    pub(super) fn project_result(
        &self,
        d: &BuildDetails,
        prepared: PreparedProject<'_>,
        calculation: CombatCalculation,
    ) -> Result<ProjectCalculation> {
        let super::input::ProjectEvidence {
            rrf_omissions,
            inactive_equipment,
            observed,
            zero_observations,
        } = prepared.evidence;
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
            prepared.base_level,
            DefenseTarget::from_battle(prepared.target.battle, prepared.incoming_element),
        );
        if defense.is_err() {
            diagnostics.push(ProjectDiagnostic::IncomingDamageNotCalculated);
        }
        let count = calculation.character.effect_diagnostic_count();
        if count != 0 {
            diagnostics.push(ProjectDiagnostic::EffectDiagnostics { count });
        }
        let buff_skills = self
            .buffs
            .displays()
            .filter(|buff| prepared.selected_buffs.contains(&buff.id))
            .flat_map(|buff| buff.skill_ids.iter().copied())
            .chain(prepared.dynamic_skills.iter().copied())
            .collect();
        let active_trigger_items = d
            .attack_selections
            .iter()
            .filter_map(|trigger| {
                // Exact known active transformations, not other rules on the same item.
                let item = self.movement_rules.trigger_item(trigger.rule)?;
                self.attacks
                    .display(trigger.rule)
                    .filter(|rule| rule.item_id == item)
                    .map(|rule| rule.item_id)
            })
            .collect();
        let movement = self.movement_rules.calculate_with_buff_levels(
            crate::core::calculation::movement::MovementRequest {
                region: prepared.region,
                state: prepared.movement,
                effective_equipment: &prepared.build.equipment,
                special: &calculation.character.special_effects,
                buff_skills: &buff_skills,
                selected_buffs: &prepared.selected_buffs,
                buff_catalog: &self.buffs,
                job_id: prepared.build.job_id,
                active_trigger_items: &active_trigger_items,
                available_skills: &calculation.character.enabled_skills,
                complete: calculation.character.complete(),
            },
            &prepared.extras.selected_buff_levels,
        );
        Ok(ProjectCalculation {
            calculation,
            movement,
            job_id: prepared.build.job_id,
            base_level: prepared.base_level,
            job_level: prepared.job_level,
            effective_equipment: prepared.build.equipment,
            target_source: prepared.target_source,
            defense,
            diagnostics,
        })
    }
}
