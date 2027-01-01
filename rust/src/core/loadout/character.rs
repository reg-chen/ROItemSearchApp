//! Coordinate character stat seeding and the ordered buff/trigger/equipment phases.
use super::{
    plan::official, AuxiliaryInputs, CharacterEffectResult, CharacterEvaluation,
    CharacterStatResult, ExtraAttachment, LoadoutCatalog, LoadoutResult,
};
use crate::aggregation::{aggregate, aggregate_reports};
use crate::buffs::{BuffCatalog, BuffResult, SelectedPhase};
use crate::effects::Flag;
use crate::eval::{Context, ContextInputs, GradeInput, Value};
use crate::rune_rules::{RuneSelection, ValidatedRune};
use crate::stats::{CharacterStatInputs, JobCatalog, StatBreakdown, StatVector};
use crate::trigger_rules::SkillTriggerCatalog;
use crate::{Equipment, Id, ItemId};
use std::{collections::HashSet, num::NonZeroU64};

impl LoadoutCatalog {
    /// Initial stat snapshot, using only primary equipped items, before Lua.
    pub fn initial_character_stats(
        &self,
        gear: &[Equipment],
        inputs: CharacterStatInputs,
        jobs: &JobCatalog,
    ) -> Result<StatBreakdown, String> {
        let job = jobs
            .get(inputs.job_id)
            .ok_or_else(|| format!("unknown job {}", inputs.job_id))?;
        let job_bonus = if inputs.include_job_bonus {
            job.bonus
        } else {
            StatVector::default()
        };
        let mut base_equip = StatVector::default();
        let mut slots = HashSet::new();
        for piece in gear {
            if !slots.insert(piece.slot) {
                return Err(format!("duplicate slot {}", piece.slot));
            }
            let item = official(&piece.item)?;
            let stats = self.item_metadata(item)?.static_stats();
            base_equip = base_equip.checked_add(stats.values)?;
        }
        StatBreakdown::new(inputs.base, job_bonus, base_equip, base_equip)
    }

    /// Precompute main-item Stat values, run the existing two-pass Lua evaluator,
    /// then aggregate base Stat and dynamic stat effects in formal occurrence order.
    /// Seed learned/selected skills from the player input, not a previous result.
    /// Raw HP/SP, DEF/MDEF and projectile ATK participate as typed effects. Weapon data stays
    /// metadata; notes, skill buffs and attack triggers are not yet emitted.
    pub fn evaluate_character_stats(
        &self,
        gear: &[Equipment],
        inputs: CharacterStatInputs,
        jobs: &JobCatalog,
        context_inputs: &ContextInputs,
        context: &mut Context,
        traced: bool,
    ) -> Result<CharacterStatResult, String> {
        let initial = self.seed_character(gear, inputs, jobs, context_inputs, context)?;
        let mut loadout = self.evaluate_passes(gear, context, traced)?;
        self.add_static_effects(&mut loadout)?;
        let effects = aggregate(&loadout.effects.reports)?;
        let final_stats = initial.with_effects(&effects)?;
        final_stats.sync(context);
        Ok(CharacterStatResult {
            initial,
            final_stats,
            loadout,
        })
    }

    fn seed_character(
        &self,
        gear: &[Equipment],
        inputs: CharacterStatInputs,
        jobs: &JobCatalog,
        context_inputs: &ContextInputs,
        context: &mut Context,
    ) -> Result<StatBreakdown, String> {
        context.reset(context_inputs);
        let initial = self.initial_character_stats(gear, inputs, jobs)?;
        let job = jobs
            .get(inputs.job_id)
            .ok_or_else(|| format!("unknown job {}", inputs.job_id))?;
        initial.sync(context);
        context
            .get_values
            .insert(19, Value::Int(i128::from(inputs.job_id)));
        context.pure_jobs = job.pure_jobs.iter().copied().collect();
        context.job_group2 = None;

        Ok(initial)
    }

    fn add_static_effects(&self, loadout: &mut LoadoutResult) -> Result<(), String> {
        for (invocation, report) in loadout
            .effects
            .invocations
            .iter()
            .zip(&mut loadout.effects.reports)
        {
            let source = NonZeroU64::new(invocation.item).ok_or("zero item ID")?;
            let metadata = self.item_metadata(invocation.item)?;
            report.events.splice(0..0, metadata.static_effects(source));
        }
        Ok(())
    }

    /// Selected/passive buff convenience entry point, with no auxiliary rules.
    pub fn evaluate_character_with_buffs(
        &self,
        request: CharacterEvaluation<'_>,
        catalog: &BuffCatalog,
        context: &mut Context,
    ) -> Result<CharacterEffectResult, String> {
        self.evaluate_character_effects(request, catalog, &AuxiliaryInputs::default(), context)
    }

    /// Full effect pipeline. All grant/used state is request-local; notes and
    /// attack triggers execute after their slot and before item sets; skill
    /// triggers execute after sets and before normal/deferred/passive buffs.
    pub fn evaluate_character_effects(
        &self,
        request: CharacterEvaluation<'_>,
        catalog: &BuffCatalog,
        aux: &AuxiliaryInputs<'_>,
        context: &mut Context,
    ) -> Result<CharacterEffectResult, String> {
        self.evaluate_character_effects_inner(request, catalog, aux, None, &[], context)
    }

    /// A monument has its own selected group count and refine state, not an
    /// ordinary equipment grade. Materialize the legacy slot projection only
    /// inside Core, with the proven ID and a single source of get(263/264).
    pub fn evaluate_character_effects_with_rune(
        &self,
        request: CharacterEvaluation<'_>,
        catalog: &BuffCatalog,
        aux: &AuxiliaryInputs<'_>,
        rune: ValidatedRune<'_>,
        context: &mut Context,
    ) -> Result<CharacterEffectResult, String> {
        self.evaluate_character_effects_with_attachments(
            request,
            catalog,
            aux,
            Some(rune),
            &[],
            context,
        )
    }

    pub(crate) fn evaluate_character_effects_with_attachments(
        &self,
        request: CharacterEvaluation<'_>,
        catalog: &BuffCatalog,
        aux: &AuxiliaryInputs<'_>,
        rune: Option<ValidatedRune<'_>>,
        attachments: &[ExtraAttachment],
        context: &mut Context,
    ) -> Result<CharacterEffectResult, String> {
        let Some(rune) = rune else {
            return self.evaluate_character_effects_inner(
                request,
                catalog,
                aux,
                None,
                attachments,
                context,
            );
        };
        if !std::ptr::eq(self, rune.programs()) {
            return Err("rune validation belongs to another program catalog".into());
        }
        let selection = rune.selection();
        let mut gear = request.gear.to_vec();
        if gear.iter().any(|piece| piece.slot == 100) {
            return Err("duplicate rune monument slot".into());
        }
        let pos = gear
            .iter()
            .position(|piece| matches!(piece.slot, 101 | 102))
            .unwrap_or(gear.len());
        gear.insert(
            pos,
            Equipment {
                slot: 100,
                item: ItemId(Id::Official(selection.item)),
                refine: selection.refine,
                grade: selection.groups,
                cards: Vec::new(),
                enchants: Vec::new(),
            },
        );
        let mut inputs = request.context_inputs.clone();
        for (id, value) in rune.get_values() {
            if inputs
                .get_values
                .get(&id)
                .is_some_and(|previous| previous != &Value::Int(value))
            {
                return Err(format!("conflicting rune state get({id})"));
            }
            inputs.get_values.insert(id, Value::Int(value));
        }
        self.evaluate_character_effects_inner(
            CharacterEvaluation {
                gear: &gear,
                context_inputs: &inputs,
                ..request
            },
            catalog,
            aux,
            Some(selection),
            attachments,
            context,
        )
    }

    fn evaluate_character_effects_inner(
        &self,
        request: CharacterEvaluation<'_>,
        catalog: &BuffCatalog,
        aux: &AuxiliaryInputs<'_>,
        rune: Option<RuneSelection>,
        attachments: &[ExtraAttachment],
        context: &mut Context,
    ) -> Result<CharacterEffectResult, String> {
        catalog.validate_selection(request.selected_buffs)?;
        catalog.validate_levels(&request.context_inputs.selected_buff_levels)?;
        let initial = self.seed_character(
            request.gear,
            request.stats,
            request.jobs,
            request.context_inputs,
            context,
        )?;
        if let Some(order) = request.learned_skill_order {
            context.set_skill_order(order)?;
        }
        let (plan, prepared) =
            self.prepare_character_plan(request.gear, aux, context, rune, attachments)?;
        // The skill-tree note is interpreted once before selected skills,
        // then again in its formal slot; only the latter contributes bonuses.
        let skill_note_prepass = prepared.note(102, context, request.traced);
        aggregate_reports(skill_note_prepass.iter())?;
        let learned = aux
            .skill_catalog
            .map(|skills| {
                skills.validate_bindings(catalog.selected_ids())?;
                SkillTriggerCatalog::loadout_occurrences(
                    &plan,
                    &context.enabled_skills,
                    context,
                    request.stats.job_id,
                )
            })
            .transpose()?;
        let mut buffs = BuffResult {
            prepass: catalog.run_selected(request.selected_buffs, None, context, request.traced),
            ..BuffResult::default()
        };
        // Prepass is state-only, but evaluation failures must not disappear.
        aggregate(&buffs.prepass)?;
        let (mut loadout, mut auxiliary) =
            self.execute_plan_with_aux(plan, context, request.traced, &prepared)?;
        auxiliary.skill_note_prepass = skill_note_prepass;
        self.add_static_effects(&mut loadout)?;
        let equipment = aggregate_reports(auxiliary.equipment_reports(&loadout))?;
        auxiliary.equipment_enabled_skills = context
            .enabled_skills
            .iter()
            .filter_map(|(&id, &level)| (level > 0).then_some(id))
            .collect();
        auxiliary.equipment_enabled_skills.sort_unstable();
        if let (Some(skills), Some(state)) = (aux.skill_catalog, learned.as_ref()) {
            auxiliary.available_skill_triggers = skills.available_rules(state);
            auxiliary.active_skill_triggers =
                skills.active(state, request.selected_buffs, aux.dynamic_skills)?;
            auxiliary.skill_reports = skills.execute(
                &auxiliary.active_skill_triggers,
                context,
                request.traced,
                equipment.flags.contains(&Flag::MagicImmune),
            );
        }
        let equipment = aggregate_reports(
            auxiliary
                .equipment_reports(&loadout)
                .chain(&auxiliary.skill_reports),
        )?;
        let after_equipment = initial.with_effects(&equipment)?;
        after_equipment.sync(context);
        let mut selected = catalog.run_selected_indexed(
            request.selected_buffs,
            Some(SelectedPhase::Ordinary),
            context,
            request.traced,
        );
        // Frozen passive stage uses the last scalar grade from an equipment
        // invocation, not the grade map used for sets.
        let legacy_grade = prepared
            .slots
            .last()
            .map_or(0, |slot| context.slot_grades[&u32::from(*slot)]);
        context.grade = GradeInput::Scalar(legacy_grade);
        buffs.passive = catalog.run_passive(context, request.traced);
        // Focus is a distinct eligible-stat snapshot, not the entire equipment
        // aggregate. The reviewed permanent sources affect it; unrelated
        // equipment scripts/cards and ordinary Buffs do not.
        let focus_snapshot = after_equipment.with_focus_sources(
            selected
                .iter()
                .map(|(_, report)| report)
                .chain(&buffs.passive),
        )?;
        focus_snapshot.sync(context);
        selected.extend(catalog.run_selected_indexed(
            request.selected_buffs,
            Some(SelectedPhase::Focus),
            context,
            request.traced,
        ));
        // Preserve original catalog aggregation order even though focus has a
        // dependency on passive results.
        selected.sort_by_key(|(index, _)| *index);
        buffs.selected = selected.into_iter().map(|(_, report)| report).collect();
        let before_deferred = focus_snapshot.with_effects(&aggregate_reports(
            auxiliary
                .equipment_reports(&loadout)
                .chain(&auxiliary.skill_reports)
                .chain(&buffs.selected)
                .chain(&buffs.passive),
        )?)?;
        before_deferred.sync(context);
        buffs.deferred = catalog.run_selected(
            request.selected_buffs,
            Some(SelectedPhase::Deferred),
            context,
            request.traced,
        );
        let effects = aggregate_reports(
            auxiliary
                .equipment_reports(&loadout)
                .chain(&auxiliary.skill_reports)
                .chain(&buffs.selected)
                .chain(&buffs.passive)
                .chain(&buffs.deferred),
        )?;
        let final_stats = focus_snapshot.with_effects(&effects)?;
        final_stats.sync(context);
        Ok(CharacterEffectResult {
            character: CharacterStatResult {
                initial,
                final_stats,
                loadout,
            },
            buffs,
            auxiliary,
            effects,
            after_equipment,
            before_deferred,
        })
    }
}
