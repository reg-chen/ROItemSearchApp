//! Strict character evaluation entry point for desktop, CLI and API.
//! Composes effect and status formulas. Unsupported special-slot inputs
//! are not silently approximated.
use crate::{
    attack::Weapon,
    buffs::BuffId,
    core::calculation::catalog::CalculationCatalog,
    core::calculation::diagnostics::InputFault,
    eval::{Context, ContextInputs, Value},
    legality::{LegalityError, Player},
    loadout::{AuxiliaryInputs, CharacterEffectResult, CharacterEvaluation, SlotNote},
    monster::Monster,
    rune_rules::{RuneError, RuneLimit, RuneSelection},
    skill_allocation::{LearnedSkill, SkillAllocationReport},
    special::{CharacterExtras, LegacyAttachmentState, SpecialEffects, SpecialInputError},
    stats::{CharacterStatInputs, StatVector},
    status::{calculate_status, CharacterStatus, Hands, PoolInput, StatusInputs},
    trigger_rules::AttackSelection,
    Build, Id,
};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
};

/// Frozen desktop effect occurrence order (stable slot protocol IDs).
/// This is neither the UI's visual layout order nor a caller-controlled sort.
const EFFECT_SLOT_ORDER: [u16; 24] = [
    10, 11, 12, 2, 4, 110, 3, 5, 6, 7, 8, 30, 31, 32, 33, 34, 35, 41, 42, 43, 44, 100, 101, 102,
];

/// Runtime input is not the persistence DTO. The adapter must supply actual
/// effective equipment values, resolved target, and numeric notes. Dormant or
/// unresolved legacy fields must be reported by the adapter, not discarded.
pub struct CharacterRequest<'a> {
    pub build: &'a Build,
    pub base_level: u16,
    pub job_level: u16,
    pub base_stats: StatVector,
    pub include_job_bonus: bool,
    pub hp: PoolInput,
    pub sp: PoolInput,
    pub use_logout_values: bool,
    pub selected_buffs: &'a [BuffId],
    pub notes: &'a [SlotNote],
    pub attack_selections: &'a [AttackSelection],
    pub dynamic_skills: &'a [u32],
    pub rune: Option<RuneSelection>,
    /// Resolved by a trusted source adapter, never by a localized name.
    /// When present, its official ID must match Build.target.
    pub target: Option<&'a Monster>,
    pub traced: bool,
}

#[derive(Debug)]
pub enum CharacterError {
    InvalidInput(InputFault),
    Placement(LegalityError),
    SkillSource(String),
    Skills(SkillAllocationReport),
    Rune(RuneError),
    Special(SpecialInputError),
    Effects(String),
    Status(&'static str),
}

impl std::fmt::Display for CharacterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidInput(e) => e.fmt(f),
            Self::Status(e) => f.write_str(e),
            Self::Placement(e) => e.fmt(f),
            Self::SkillSource(e) | Self::Effects(e) => f.write_str(e),
            Self::Skills(report) => write!(f, "invalid learned skills: {:?}", report.violations),
            Self::Rune(e) => write!(f, "invalid rune: {e:?}"),
            Self::Special(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for CharacterError {}

/// Stage snapshots are retained, rather than flattening the outcome to a
/// localized text report. Enabled/used skills are derived for this request
/// only and never written back to Build.skills.
#[derive(Debug)]
pub struct CharacterCalculation {
    pub effects: CharacterEffectResult,
    pub status: CharacterStatus,
    pub survival: Option<crate::core::calculation::survival::SurvivalProfile>,
    pub hands: Hands,
    pub right_weapon: Weapon,
    pub left_weapon: Weapon,
    pub armor_refinement: crate::core::calculation::refinement::ArmorRefinement,
    pub rune_limit: Option<RuneLimit>,
    pub special_effects: SpecialEffects,
    pub enabled_skills: HashMap<u32, i128>,
    pub used_skills: HashSet<u32>,
}

impl CharacterCalculation {
    /// Count actual numerical-effect diagnostics once; project and pure API
    /// callers use the same completeness contract. Prepass is excluded just
    /// as in the original project calculation (only the final reports count).
    pub fn effect_diagnostic_count(&self) -> usize {
        let e = &self.effects;
        e.character
            .loadout
            .effects
            .reports
            .iter()
            .chain(&e.auxiliary.slot_reports)
            .chain(&e.auxiliary.skill_reports)
            .chain(&e.buffs.selected)
            .chain(&e.buffs.passive)
            .chain(&e.buffs.deferred)
            .map(|r| r.diagnostics.len())
            .sum()
    }
    pub fn complete(&self) -> bool {
        self.effect_diagnostic_count() == 0
            && !self
                .special_effects
                .legacy_attachments
                .iter()
                .any(|a| a.state == LegacyAttachmentState::SourceProgramMissing)
    }
}

impl CalculationCatalog<'_> {
    pub fn calculate_character(
        &self,
        request: CharacterRequest<'_>,
    ) -> Result<CharacterCalculation, CharacterError> {
        self.calculate_character_with_extras(request, &CharacterExtras::default())
    }

    pub fn calculate_character_with_extras(
        &self,
        request: CharacterRequest<'_>,
        extras: &CharacterExtras,
    ) -> Result<CharacterCalculation, CharacterError> {
        let target_element = match (&request.build.target, request.target) {
            (None, None) => 0,
            (Some(id), Some(target))
                if target.id().as_ref() == Some(id) && (0..10).contains(&target.element_id) =>
            {
                target.element_id
            }
            _ => {
                return Err(CharacterError::InvalidInput(InputFault::new(
                    "target_identity_mismatch",
                    "target",
                    "unresolved or mismatched target ID",
                )))
            }
        };

        self.calculate_character_for_target(request, target_element, extras)
    }

    /// Only a resolved, validated combat target may supply this seed.
    pub(super) fn calculate_character_for_target(
        &self,
        request: CharacterRequest<'_>,
        target_element: i64,
        extras: &CharacterExtras,
    ) -> Result<CharacterCalculation, CharacterError> {
        use CharacterError as E;
        let build = request.build;
        let player = Player {
            job_id: build.job_id,
            base_level: request.base_level,
        };
        // Ordinary gear may not be used to bypass the typed special-slot
        // boundaries. Project/legacy adapters must report unsupported states.
        if build
            .equipment
            .iter()
            .any(|piece| matches!(piece.slot, 100..=102))
            || request
                .notes
                .iter()
                .any(|note| note.slot == 102 || (note.slot == 101 && extras.pet.is_none()))
        {
            return Err(E::InvalidInput(InputFault::new(
                "special_slot_requires_typed_input",
                "equipment",
                "special slot requires a typed input",
            )));
        }
        if request.base_level == 0
            || request.base_stats.0.iter().any(|v| *v < 0)
            || request.hp.manual < 0
            || request.sp.manual < 0
            || !(0..=100).contains(&request.hp.current_percent)
            || !(0..=100).contains(&request.sp.current_percent)
        {
            return Err(E::InvalidInput(InputFault::new(
                "invalid_character_values",
                "character",
                "invalid character level, stats or pool input",
            )));
        }
        let validated = self
            .placements
            .validate_loadout_with_mode(
                self.programs,
                player,
                &build.equipment,
                extras.placement_mode,
            )
            .map_err(E::Placement)?;
        let special = self
            .prepare_special(player, &build.equipment, extras)
            .map_err(E::Special)?;
        let mut canonical_gear = build.equipment.clone();
        if let Some(pet) = special.pet {
            canonical_gear.push(pet);
        }
        let slots: HashSet<_> = canonical_gear
            .iter()
            .map(|piece| piece.slot)
            .chain(request.notes.iter().map(|note| note.slot))
            .chain(request.rune.iter().map(|_| 100))
            .chain(special.attachments.iter().map(|attachment| attachment.slot))
            .collect();
        if slots.iter().any(|slot| !EFFECT_SLOT_ORDER.contains(slot)) {
            return Err(E::InvalidInput(InputFault::new(
                "unknown_effect_slot",
                "equipment",
                "unknown effect slot ID",
            )));
        }
        let order: Vec<_> = EFFECT_SLOT_ORDER
            .iter()
            .copied()
            .filter(|slot| slots.contains(slot))
            .collect();
        canonical_gear.sort_by_key(|piece| {
            EFFECT_SLOT_ORDER
                .iter()
                .position(|slot| *slot == piece.slot)
        });
        let tree = self
            .source
            .skill_allocation(build.job_id)
            .map_err(|e| E::SkillSource(e.to_owned()))?;
        let learned = build
            .skills
            .iter()
            .map(|(skill, level)| match skill.0 {
                Id::Official(id) => Ok(LearnedSkill {
                    id: id.get(),
                    level: *level,
                }),
                Id::Custom(_) => Err(E::InvalidInput(InputFault::new(
                    "custom_learned_skill",
                    "learned_skills",
                    "custom damage rule cannot be a learned occupation skill",
                ))),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let learned = tree.validate(&learned).map_err(E::Skills)?;
        let (learned_skills, learned_order) = learned.context_levels();
        let rune = request
            .rune
            .map(|r| self.runes.validate(self.programs, r))
            .transpose()
            .map_err(E::Rune)?;
        let mut inputs = ContextInputs {
            target_monster_id: build.target.as_ref().and_then(|id| match &id.0 {
                Id::Official(id) => Some(id.get()),
                Id::Custom(_) => None,
            }),
            get_values: HashMap::from([
                (11, Value::Int(i128::from(request.base_level))),
                (12, Value::Int(i128::from(request.job_level))),
                (200, Value::Int(request.hp.manual)),
                (202, Value::Int(request.sp.manual)),
            ]),
            learned_skills,
            selected_buff_levels: extras.selected_buff_levels.clone(),
            // The frozen effect stage sees the manual HP/SP, while the
            // computed pools are returned by the subsequent status stage.
            seed_variables: HashMap::from([(
                "target_element".to_owned(),
                Value::Int(i128::from(target_element)),
            )]),
            ..Default::default()
        };
        if rune.is_none() {
            inputs.get_values.insert(263, Value::Int(0));
            inputs.get_values.insert(264, Value::Int(0));
        }
        // Detached occurrences have no physical host enhancement. An editor
        // may retain the old refinement/grade on a numerical note while the
        // equipment is absent; keep its script, but execute it at effective
        // zero refinement/grade. Invalid note ranges remain errors.
        let detached_slots: HashSet<_> =
            extras.detached_attachments.iter().map(|a| a.slot).collect();
        let notes = if request
            .notes
            .iter()
            .any(|n| detached_slots.contains(&n.slot))
        {
            Cow::Owned(
                request
                    .notes
                    .iter()
                    .cloned()
                    .map(|mut n| {
                        if detached_slots.contains(&n.slot) && n.refine <= 20 && n.grade <= 4 {
                            n.refine = 0;
                            n.grade = 0;
                        }
                        n
                    })
                    .collect::<Vec<_>>(),
            )
        } else {
            Cow::Borrowed(request.notes)
        };
        let aux = AuxiliaryInputs {
            notes: &notes,
            attack_catalog: Some(self.attacks),
            attack_selections: request.attack_selections,
            skill_catalog: Some(self.skill_triggers),
            dynamic_skills: request.dynamic_skills,
            slot_order: Some(&order),
        };
        let evaluation = CharacterEvaluation {
            gear: &canonical_gear,
            stats: CharacterStatInputs {
                job_id: build.job_id,
                base: request.base_stats,
                include_job_bonus: request.include_job_bonus,
            },
            jobs: self.jobs,
            context_inputs: &inputs,
            learned_skill_order: Some(&learned_order),
            selected_buffs: request.selected_buffs,
            traced: request.traced,
        };
        let mut context = Context::default();
        let effects = self
            .programs
            .evaluate_character_effects_with_attachments(
                evaluation,
                self.buffs,
                &aux,
                rune,
                &special.attachments,
                &mut context,
            )
            .map_err(E::Effects)?;
        let hands = self.programs.hands(&canonical_gear).map_err(E::Effects)?;
        let status = calculate_status(
            self.job_status,
            StatusInputs {
                job_id: build.job_id,
                base_level: request.base_level,
                hp: request.hp,
                sp: request.sp,
                use_logout_values: request.use_logout_values,
            },
            hands,
            &effects.character.final_stats,
            &effects.effects,
        )
        .map_err(E::Status)?;
        let survival = crate::core::calculation::survival::calculate(
            request.base_level,
            effects.character.final_stats.total,
            status,
            &effects.effects,
            &context.enabled_skills,
            &context.used_skills,
        );
        let mut special_effects = special.report;
        special_effects
            .forced_placement_violations
            .extend(validated.forced_violations);
        for outcome in &mut special_effects.legacy_attachments {
            if outcome.state == LegacyAttachmentState::Eligible {
                outcome.state = LegacyAttachmentState::Applied;
            }
        }
        Ok(CharacterCalculation {
            effects,
            status,
            survival,
            hands,
            right_weapon: Weapon::from_context(&context, 4).map_err(E::Status)?,
            left_weapon: Weapon::from_context(&context, 3).map_err(E::Status)?,
            armor_refinement: crate::core::calculation::refinement::ArmorRefinement::from_context(
                &context,
                &EFFECT_SLOT_ORDER,
            )
            .map_err(E::Status)?,
            rune_limit: rune.map(|r| r.limit()),
            special_effects,
            enabled_skills: context.enabled_skills,
            used_skills: context.used_skills,
        })
    }
}
