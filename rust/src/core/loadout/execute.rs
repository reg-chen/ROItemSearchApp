//! Execute the deduplicated prepass, ordered item/auxiliary effects and sets.
use super::{
    occurrence_owners, plan::PreparedAux, AuxiliaryResult, EquipmentStageEntry, Invocation,
    InvocationPosition, LoadoutCatalog, LoadoutResult, Pass,
};
use crate::eval::{Context, ContextInputs, GradeInput};
use crate::execute::{execute_equipment, execute_equipment_traced, Report};
use crate::Equipment;
use std::collections::{HashMap, HashSet};

impl PreparedAux<'_> {
    pub(super) fn note(&self, slot: u16, context: &mut Context, traced: bool) -> Option<Report> {
        let program = self.notes.get(&slot)?;
        context.current_slot = Some(u32::from(slot));
        context.grade = GradeInput::Scalar(context.slot_grades[&u32::from(slot)]);
        Some(if traced {
            execute_equipment_traced(program, context)
        } else {
            execute_equipment(program, context)
        })
    }

    fn after_slot(
        &self,
        slot: u16,
        context: &mut Context,
        traced: bool,
        result: &mut AuxiliaryResult,
    ) {
        let mut push = |report| {
            result
                .equipment_order
                .push(EquipmentStageEntry::NoteOrAttack(result.slot_reports.len()));
            result.slot_report_slots.push(slot);
            result.slot_reports.push(report);
        };
        if let Some(report) = self.note(slot, context, traced) {
            push(report);
        }
        if let Some(catalog) = self.attack_catalog {
            for &selection in self.attack_selections.iter().filter(|s| s.slot == slot) {
                push(catalog.execute(selection, context, traced));
            }
        }
    }
}

impl LoadoutCatalog {
    fn run(
        &self,
        pass: &mut Pass,
        invocation: Invocation,
        context: &mut Context,
        traced: bool,
    ) -> Result<(), String> {
        self.item_metadata(invocation.item)?;
        let program = self.item_source(invocation.item)?;
        context.current_slot = Some(u32::from(invocation.slot));
        let report = if traced {
            execute_equipment_traced(program, context)
        } else {
            execute_equipment(program, context)
        };
        pass.invocations.push(invocation);
        pass.reports.push(report);
        Ok(())
    }

    /// Preload every slot before any cross-slot query, resolve grants in a
    /// single deduplicated prepass, then execute each equipped occurrence.
    /// Combo execution order/owner is resolved separately by Sets.
    pub fn evaluate(
        &self,
        gear: &[Equipment],
        inputs: &ContextInputs,
        context: &mut Context,
        traced: bool,
    ) -> Result<LoadoutResult, String> {
        context.reset(inputs);
        self.evaluate_passes(gear, context, traced)
    }

    /// Only called within one calculation, after input/stat seeding.
    pub(super) fn evaluate_passes(
        &self,
        gear: &[Equipment],
        context: &mut Context,
        traced: bool,
    ) -> Result<LoadoutResult, String> {
        let plan = self.prepare_plan(gear, context, None)?;
        self.execute_plan(gear, plan, context, traced)
    }

    fn execute_plan(
        &self,
        gear: &[Equipment],
        plan: Vec<Invocation>,
        context: &mut Context,
        traced: bool,
    ) -> Result<LoadoutResult, String> {
        let aux = PreparedAux {
            slots: gear.iter().map(|piece| piece.slot).collect(),
            notes: HashMap::new(),
            attack_catalog: None,
            attack_selections: &[],
        };
        self.execute_plan_with_aux(plan, context, traced, &aux)
            .map(|(result, _)| result)
    }

    pub(super) fn execute_plan_with_aux(
        &self,
        plan: Vec<Invocation>,
        context: &mut Context,
        traced: bool,
        prepared: &PreparedAux<'_>,
    ) -> Result<(LoadoutResult, AuxiliaryResult), String> {
        let owners = occurrence_owners(&plan);
        let mut prepass = Pass::default();
        let mut seen = HashSet::new();
        for &invocation in &plan {
            if seen.insert((invocation.slot, invocation.item)) {
                context.grade =
                    GradeInput::Scalar(context.slot_grades[&u32::from(invocation.slot)]);
                self.run(&mut prepass, invocation, context, traced)?;
            }
        }
        let mut effects = Pass::default();
        let mut auxiliary = AuxiliaryResult::default();
        let mut plan = plan.into_iter().peekable();
        for &slot in &prepared.slots {
            while plan.peek().is_some_and(|p| p.slot == slot) {
                let invocation = plan.next().expect("known slot invocation");
                context.grade =
                    GradeInput::Scalar(context.slot_grades[&u32::from(invocation.slot)]);
                auxiliary
                    .equipment_order
                    .push(EquipmentStageEntry::Item(effects.reports.len()));
                self.run(&mut effects, invocation, context, traced)?;
            }
            prepared.after_slot(slot, context, traced, &mut auxiliary);
        }
        if plan.next().is_some() {
            return Err("unexecuted equipment slot".into());
        }
        context.grade = GradeInput::Slots(context.slot_grades.clone());
        for (combo, _, slot) in self.sets.active_slots(&owners) {
            auxiliary
                .equipment_order
                .push(EquipmentStageEntry::Item(effects.reports.len()));
            self.run(
                &mut effects,
                Invocation {
                    slot,
                    item: combo,
                    combo: true,
                    position: InvocationPosition::Combo,
                },
                context,
                traced,
            )?;
        }
        context.current_slot = None;
        Ok((LoadoutResult { prepass, effects }, auxiliary))
    }
}
