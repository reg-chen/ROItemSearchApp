//! Ordered loadout execution. Stat and skill-tree inputs are supplied by the
//! caller; this pass handles ordinary equipment, attachments and item sets.
use crate::aggregation::{aggregate, aggregate_reports, AggregatedEffects};
use crate::buffs::{BuffCatalog, BuffId, BuffResult};
use crate::effects::{lower_equipment, lower_program, EffectOrigin, EquipmentInstruction, Flag};
use crate::equipment::{equip_script, Sets};
use crate::eval::{Context, ContextInputs, GradeInput, Value};
use crate::execute::{execute_equipment, execute_equipment_traced, Report};
use crate::item_metadata::{ItemField, ItemKind, ItemMetadata, MetadataError};
use crate::script::parse_lines;
use crate::stats::{CharacterStatInputs, JobCatalog, StatBreakdown, StatVector};
use crate::status::{Hands, OffHand};
use crate::trigger_rules::{
    AttackSelection, AttackTriggerCatalog, SkillActivation, SkillTriggerCatalog,
};
use crate::{Equipment, Id, ItemId};
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invocation {
    pub slot: u16,
    pub item: u64,
    pub combo: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Pass {
    pub invocations: Vec<Invocation>,
    pub reports: Vec<Report>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct LoadoutResult {
    pub prepass: Pass,
    pub effects: Pass,
}

/// Equipment-stage character result, before selected/passive buffs or notes.
#[derive(Debug, PartialEq, Eq)]
pub struct CharacterStatResult {
    pub initial: StatBreakdown,
    pub final_stats: StatBreakdown,
    pub loadout: LoadoutResult,
}

/// Typed stage input used by both desktop and server facades.
pub struct CharacterEvaluation<'a> {
    pub gear: &'a [Equipment],
    pub stats: CharacterStatInputs,
    pub jobs: &'a JobCatalog,
    pub context_inputs: &'a ContextInputs,
    /// Optional original skill-tree insertion order; defaults to ascending ID.
    pub learned_skill_order: Option<&'a [u32]>,
    pub selected_buffs: &'a [BuffId],
    pub traced: bool,
}

/// A numeric Lua note is separate from human-readable notes in project IO.
/// For an empty equipment slot, refine/grade describe that slot explicitly.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SlotNote {
    pub slot: u16,
    pub refine: u8,
    pub grade: u8,
    pub script: String,
}

/// All optional effect sources are request-local, catalogs are readonly.
#[derive(Default)]
pub struct AuxiliaryInputs<'a> {
    pub notes: &'a [SlotNote],
    pub attack_catalog: Option<&'a AttackTriggerCatalog>,
    pub attack_selections: &'a [AttackSelection],
    pub skill_catalog: Option<&'a SkillTriggerCatalog>,
    pub dynamic_skills: &'a [u32],
    /// Includes every occupied or note-only slot exactly once. Otherwise the
    /// legacy caller's gear order is retained, followed by note-only slots.
    pub slot_order: Option<&'a [u16]>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum EquipmentStageEntry {
    Item(usize),
    NoteOrAttack(usize),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct AuxiliaryResult {
    pub skill_note_prepass: Option<Report>,
    pub slot_reports: Vec<Report>,
    pub equipment_order: Vec<EquipmentStageEntry>,
    pub active_skill_triggers: Vec<SkillActivation>,
    pub skill_reports: Vec<Report>,
}

impl AuxiliaryResult {
    /// Preserve the occurrence order without copying or re-aggregating effects.
    pub fn equipment_reports<'a>(
        &'a self,
        loadout: &'a LoadoutResult,
    ) -> impl Iterator<Item = &'a Report> {
        self.equipment_order.iter().map(|entry| match *entry {
            EquipmentStageEntry::Item(i) => &loadout.effects.reports[i],
            EquipmentStageEntry::NoteOrAttack(i) => &self.slot_reports[i],
        })
    }
}

struct PreparedAux<'a> {
    slots: Vec<u16>,
    notes: HashMap<u16, Vec<EquipmentInstruction>>,
    attack_catalog: Option<&'a AttackTriggerCatalog>,
    attack_selections: &'a [AttackSelection],
}

impl<'a> PreparedAux<'a> {
    fn prepare(
        gear: &[Equipment],
        aux: &'a AuxiliaryInputs<'a>,
        context: &mut Context,
    ) -> Result<Self, String> {
        let mut slots: Vec<_> = gear.iter().map(|p| p.slot).collect();
        let mut notes = HashMap::new();
        for note in aux.notes {
            if note.refine > 20 || note.grade > 4 || note.script.trim().is_empty() {
                return Err(format!("invalid numeric note at slot {}", note.slot));
            }
            if notes
                .insert(
                    note.slot,
                    lower_program(
                        EffectOrigin::SlotNote(note.slot),
                        parse_lines(&note.script, 1),
                    ),
                )
                .is_some()
            {
                return Err(format!("duplicate note at slot {}", note.slot));
            }
            let slot = u32::from(note.slot);
            if slots.contains(&note.slot) {
                if context.refine[&slot] != i128::from(note.refine)
                    || context.slot_grades[&slot] != i128::from(note.grade)
                {
                    return Err(format!("note grade/refine mismatch at slot {}", note.slot));
                }
            } else {
                slots.push(note.slot);
                context.refine.insert(slot, i128::from(note.refine));
                context.slot_grades.insert(slot, i128::from(note.grade));
                context.slot_items.insert(slot, 0);
            }
        }
        if let Some(order) = aux.slot_order {
            let set: HashSet<_> = order.iter().copied().collect();
            if set.len() != order.len() || set != slots.iter().copied().collect() {
                return Err("invalid effect slot order".into());
            }
            slots = order.to_vec();
        }
        if let Some(catalog) = aux.attack_catalog {
            catalog.validate(gear, aux.attack_selections)?;
        } else if !aux.attack_selections.is_empty() {
            return Err("attack trigger catalog required".into());
        }
        if aux.skill_catalog.is_none() && !aux.dynamic_skills.is_empty() {
            return Err("skill trigger catalog required".into());
        }
        Ok(Self {
            slots,
            notes,
            attack_catalog: aux.attack_catalog,
            attack_selections: aux.attack_selections,
        })
    }

    fn note(&self, slot: u16, context: &mut Context, traced: bool) -> Option<Report> {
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

/// The original equipment result is retained unchanged for existing callers.
pub struct CharacterEffectResult {
    pub character: CharacterStatResult,
    pub buffs: BuffResult,
    pub auxiliary: AuxiliaryResult,
    pub effects: AggregatedEffects,
    pub after_equipment: StatBreakdown,
    pub before_deferred: StatBreakdown,
}

struct ItemProgram {
    instructions: Vec<EquipmentInstruction>,
    metadata: Result<ItemMetadata, MetadataError>,
}

pub struct LoadoutCatalog {
    sets: Sets,
    programs: HashMap<u64, ItemProgram>,
}

fn official(id: &ItemId) -> Result<u64, String> {
    match &id.0 {
        Id::Official(id) => Ok(id.get()),
        Id::Custom(_) => Err("custom item requires a registered program".into()),
    }
}

impl LoadoutCatalog {
    pub fn read(blocks: &HashMap<u64, String>) -> Result<Self, String> {
        let mut programs = HashMap::new();
        for (&id, block) in blocks {
            let item = NonZeroU64::new(id).ok_or("zero item ID")?;
            programs.insert(
                id,
                ItemProgram {
                    instructions: lower_equipment(item, equip_script(block)?),
                    metadata: ItemMetadata::parse(block),
                },
            );
        }
        Ok(Self {
            sets: Sets::read(blocks)?,
            programs,
        })
    }

    /// Frozen runtime registers trigger-only card/enchant metadata for
    /// iteminfo-confirmed IDs. No ordinary effects or implicit legality are
    /// invented; absent/unknown IDs still fail the normal catalog lookup.
    pub fn read_with_trigger_attachments(
        blocks: &HashMap<u64, String>,
        attacks: &AttackTriggerCatalog,
        is_known_item: impl Fn(u64) -> bool,
    ) -> Result<Self, String> {
        let mut catalog = Self::read(blocks)?;
        for id in attacks.attachment_ids().filter(|id| is_known_item(*id)) {
            catalog.programs.entry(id).or_insert_with(|| ItemProgram {
                instructions: Vec::new(),
                metadata: ItemMetadata::parse(r#"Type = "card", Combiitem = {}"#),
            });
        }
        Ok(catalog)
    }

    fn program(&self, id: u64) -> Result<&ItemProgram, String> {
        self.programs
            .get(&id)
            .ok_or_else(|| format!("missing item {id}"))
    }

    /// Readonly metadata for all calculation stages; malformed item data is
    /// reported when the item is referenced, never silently replaced by zero.
    pub fn item_metadata(&self, id: u64) -> Result<&ItemMetadata, String> {
        self.program(id)?
            .metadata
            .as_ref()
            .map_err(|err| format!("item {id}: {err}"))
    }

    fn run(
        &self,
        pass: &mut Pass,
        invocation: Invocation,
        context: &mut Context,
        traced: bool,
    ) -> Result<(), String> {
        self.item_metadata(invocation.item)?;
        let program = &self.program(invocation.item)?.instructions;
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

    /// Resolve the two primary hand slots from the same readonly item catalog.
    /// No attachment or prior request may replace the equipped weapon kind.
    pub fn hands(&self, gear: &[Equipment]) -> Result<Hands, String> {
        let mut hands = Hands::default();
        let mut seen = HashSet::new();
        for piece in gear.iter().filter(|piece| matches!(piece.slot, 3 | 4)) {
            if !seen.insert(piece.slot) {
                return Err(format!("duplicate hand slot {}", piece.slot));
            }
            let metadata = self.item_metadata(official(&piece.item)?)?;
            if metadata.stats.is_none() {
                continue;
            }
            let weapon_type = || {
                u32::try_from(metadata.value_or_zero(ItemField::WeaponClass))
                    .map_err(|_| "invalid weapon type".to_owned())
            };
            match (piece.slot, &metadata.kind) {
                (4, ItemKind::MeleeWeapon | ItemKind::RangedWeapon) => hands.right = weapon_type()?,
                (3, ItemKind::MeleeWeapon | ItemKind::RangedWeapon) => {
                    hands.left = OffHand::Weapon(weapon_type()?)
                }
                (3, ItemKind::Armor) => hands.left = OffHand::Shield,
                _ => {}
            }
        }
        Ok(hands)
    }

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
        catalog.validate_selection(request.selected_buffs)?;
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
        let mut plan = self.prepare_plan(request.gear, context)?;
        let prepared = PreparedAux::prepare(request.gear, aux, context)?;
        if aux.slot_order.is_some() {
            let indices: HashMap<_, _> = prepared
                .slots
                .iter()
                .enumerate()
                .map(|(i, &s)| (s, i))
                .collect();
            plan.sort_by_key(|invocation| indices[&invocation.slot]);
        }
        // The skill-tree note is interpreted once before selected skills,
        // then again in its formal slot; only the latter contributes bonuses.
        let skill_note_prepass = prepared.note(102, context, request.traced);
        aggregate_reports(skill_note_prepass.iter())?;
        let learned = aux
            .skill_catalog
            .map(|skills| {
                skills.validate_bindings(catalog.selected_ids())?;
                SkillTriggerCatalog::loadout(
                    request.gear,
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
            self.execute_plan_with_aux(request.gear, plan, context, request.traced, &prepared)?;
        auxiliary.skill_note_prepass = skill_note_prepass;
        self.add_static_effects(&mut loadout)?;
        let equipment = aggregate_reports(auxiliary.equipment_reports(&loadout))?;
        if let (Some(skills), Some(state)) = (aux.skill_catalog, learned.as_ref()) {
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
        buffs.selected =
            catalog.run_selected(request.selected_buffs, Some(false), context, request.traced);
        // Frozen passive stage uses the last scalar grade from an equipment
        // invocation, not the grade map used for sets.
        let legacy_grade = prepared
            .slots
            .last()
            .map_or(0, |slot| context.slot_grades[&u32::from(*slot)]);
        context.grade = GradeInput::Scalar(legacy_grade);
        buffs.passive = catalog.run_passive(context, request.traced);
        let before_deferred = initial.with_effects(&aggregate_reports(
            auxiliary
                .equipment_reports(&loadout)
                .chain(&auxiliary.skill_reports)
                .chain(&buffs.selected)
                .chain(&buffs.passive),
        )?)?;
        before_deferred.sync(context);
        buffs.deferred =
            catalog.run_selected(request.selected_buffs, Some(true), context, request.traced);
        let effects = aggregate_reports(
            auxiliary
                .equipment_reports(&loadout)
                .chain(&auxiliary.skill_reports)
                .chain(&buffs.selected)
                .chain(&buffs.passive)
                .chain(&buffs.deferred),
        )?;
        let final_stats = initial.with_effects(&effects)?;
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
    fn evaluate_passes(
        &self,
        gear: &[Equipment],
        context: &mut Context,
        traced: bool,
    ) -> Result<LoadoutResult, String> {
        let plan = self.prepare_plan(gear, context)?;
        self.execute_plan(gear, plan, context, traced)
    }

    fn prepare_plan(
        &self,
        gear: &[Equipment],
        context: &mut Context,
    ) -> Result<Vec<Invocation>, String> {
        let mut slots = HashSet::new();
        let mut plan = Vec::new();
        for piece in gear {
            if !slots.insert(piece.slot) {
                return Err(format!("duplicate slot {}", piece.slot));
            }
            if piece.refine > 20 || piece.grade > 4 {
                return Err(format!("invalid refine/grade at slot {}", piece.slot));
            }
            let id = official(&piece.item)?;
            let meta = self.item_metadata(id)?;
            let slot = u32::from(piece.slot);
            context.refine.insert(slot, i128::from(piece.refine));
            context.slot_grades.insert(slot, i128::from(piece.grade));
            context.slot_items.insert(slot, id);
            context
                .weapon_levels
                .insert(slot, meta.value_or_zero(ItemField::WeaponLevel));
            context
                .armor_levels
                .insert(slot, meta.value_or_zero(ItemField::ArmorLevel));
            context
                .weapon_classes
                .insert(slot, meta.value_or_zero(ItemField::WeaponClass));
            context
                .weapon_atk
                .insert(slot, meta.value_or_zero(ItemField::WeaponAtk));
            context
                .weapon_matk
                .insert(slot, meta.value_or_zero(ItemField::WeaponMatk));
            for item in std::iter::once(&piece.item)
                .chain(piece.cards.iter().chain(&piece.enchants).flatten())
            {
                let item = official(item)?;
                self.item_metadata(item)?;
                plan.push(Invocation {
                    slot: piece.slot,
                    item,
                    combo: false,
                });
            }
        }
        Ok(plan)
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
        self.execute_plan_with_aux(gear, plan, context, traced, &aux)
            .map(|(result, _)| result)
    }

    fn execute_plan_with_aux(
        &self,
        gear: &[Equipment],
        plan: Vec<Invocation>,
        context: &mut Context,
        traced: bool,
        prepared: &PreparedAux<'_>,
    ) -> Result<(LoadoutResult, AuxiliaryResult), String> {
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
        for activation in self.sets.active(gear) {
            auxiliary
                .equipment_order
                .push(EquipmentStageEntry::Item(effects.reports.len()));
            self.run(
                &mut effects,
                Invocation {
                    slot: activation.owner.slot,
                    item: activation.combo,
                    combo: true,
                },
                context,
                traced,
            )?;
        }
        context.current_slot = None;
        Ok((LoadoutResult { prepass, effects }, auxiliary))
    }
}
