//! Desktop presentation of the reusable Core buff-order query.
pub use ro_core::core::tools::buff_order::*;
use ro_core::{
    aggregation::aggregate_reports,
    buffs::BuffId,
    core::io::runtime_catalog::RuntimeCatalog,
    effects::{Action, EffectOrigin, EquipmentInstruction, Instruction},
    eval::Context,
    execute::{execute_equipment, Report},
    loadout::{AuxiliaryResult, CharacterEffectResult},
    script::{Expr, Statement},
};
use std::collections::{BTreeMap, HashSet};

fn details<'a>(
    runtime: &RuntimeCatalog,
    reports: impl IntoIterator<Item = &'a Report>,
) -> Option<Vec<BuffEffectDetail>> {
    let effects = aggregate_reports(reports).ok()?;
    let (rows, truncated) = crate::effect_projection::rows(runtime, &effects);
    (!truncated).then(|| {
        rows.into_iter()
            .map(|effect| BuffEffectDetail {
                label: effect.label,
                label_en: effect.label_en,
                display: effect.display,
                display_en: effect.display_en,
            })
            .collect()
    })
}

/// Original official descriptions are matched through a unique ID/code, not
/// through similar names. The tooltip uses concise source prose and avoids
/// duplicating the full skill tree's attack-level damage tables.
fn official_description(runtime: &RuntimeCatalog, ids: &[u32]) -> Vec<String> {
    let Ok(descriptions) = runtime.skill_descriptions.as_ref() else {
        return vec![];
    };
    let mut result = Vec::new();
    for id in ids {
        let Some(code) = runtime
            .skills
            .identity_by_id(*id)
            .and_then(|identity| identity.code)
        else {
            continue;
        };
        let Some(lines) = descriptions.get(code) else {
            continue;
        };
        // Keep official descriptive content. Metadata before the "內容"
        // section belongs in the skill tree, not the compact buff tooltip.
        let Some(start) = lines.iter().position(|line| line.contains("內容")) else {
            continue;
        };
        result.extend(
            lines[start..]
                .iter()
                .take(5)
                .take_while(|line| {
                    !line.trim_start().starts_with("[Lv")
                        && !line.trim_start().starts_with("^ffffff_")
                })
                .map(|line| line.chars().take(512).collect::<String>()),
        );
        if result.len() >= 10 {
            break;
        }
    }
    result.truncate(10);
    result
}

/// Constant arithmetic and already assigned local variables can safely use
/// the real evaluator. Never admit reads of character stats, equipment or
/// skill levels; those programs receive the symbolic explanation instead.
fn context_free(program: &[EquipmentInstruction]) -> bool {
    fn constant(expr: &Expr, locals: &HashSet<String>) -> bool {
        match expr {
            Expr::Number(_) => true,
            Expr::Symbol(name) => locals.contains(name),
            Expr::Group(value) | Expr::Unary(_, value) => constant(value, locals),
            Expr::Binary(_, left, right) => constant(left, locals) && constant(right, locals),
            Expr::Call(call) => {
                matches!(
                    call.opcode.as_str(),
                    "math.floor" | "math.ceil" | "math.trunc" | "math.fabs"
                ) && call.args.iter().all(|arg| constant(arg, locals))
            }
            Expr::Placeholder(_) => false,
        }
    }
    let mut locals = HashSet::new();
    !program.is_empty()
        && program.iter().all(|line| match line.instruction.as_ref() {
            Instruction::Control(Statement::Assign { name, value }) if constant(value, &locals) => {
                locals.insert(name.clone());
                true
            }
            Instruction::Mapped(call) => {
                !call
                    .actions
                    .iter()
                    .any(|action| matches!(action, Action::GrantSkill { .. }))
                    && call.call.args.iter().all(|arg| constant(arg, &locals))
            }
            _ => false,
        })
}

pub fn project(
    runtime: &RuntimeCatalog,
    job_id: u32,
    learned_skills: impl IntoIterator<Item = u32>,
    selected_dynamic_skills: &[u32],
    auxiliary: Option<&AuxiliaryResult>,
) -> BuffOrder {
    let mut order = ro_core::core::tools::buff_order::project(
        runtime,
        job_id,
        learned_skills,
        selected_dynamic_skills,
        auxiliary,
    );
    for row in order.priority.iter_mut().chain(&mut order.regular) {
        let program = BuffId::parse(&row.id)
            .ok()
            .and_then(|id| runtime.buffs.display_program(id));
        if let Some(program) = program {
            // Numerically summarize only provably context-free programs.
            if context_free(program) {
                let report = execute_equipment(program, &mut Context::default());
                row.effect_details = details(runtime, [&report]).unwrap_or_default();
            }
            // All conditional/nonliteral programs have a symbolic explanation
            // rather than evaluating unknown character state or showing code.
            // Literal zero-effect UseSkill rules also need readable text.
            if !program.is_empty() && row.effect_details.is_empty() {
                row.rule_description = crate::effect_description::describe(runtime, program);
                row.official_description = official_description(runtime, &row.skill_ids);
            }
        }
    }
    order
}

/// Checked rows receive the actual evaluated selected/deferred report, not
/// the state-only prepass. Passive effects are presented as separate currently
/// active skill effects: they are not attributed to toggling this checkbox.
pub(crate) fn annotate_actual(
    runtime: &RuntimeCatalog,
    order: &mut BuffOrder,
    result: &CharacterEffectResult,
    selected_ids: &[String],
) {
    let mut selected: BTreeMap<String, Vec<&Report>> = BTreeMap::new();
    let mut passive: BTreeMap<u32, Vec<&Report>> = BTreeMap::new();
    for report in result.buffs.selected.iter().chain(&result.buffs.deferred) {
        // Each selected report originates from exactly one compiled program.
        if let Some(EffectOrigin::Buff(id)) = report.events.first().map(|e| e.source.origin) {
            if report
                .events
                .iter()
                .all(|e| e.source.origin == EffectOrigin::Buff(id))
            {
                selected
                    .entry(ro_core::core::entities::build::format_custom_id(id))
                    .or_default()
                    .push(report);
            }
        }
    }
    for report in &result.buffs.passive {
        if let Some(EffectOrigin::PassiveSkill(id)) = report.events.first().map(|e| e.source.origin)
        {
            if report
                .events
                .iter()
                .all(|e| e.source.origin == EffectOrigin::PassiveSkill(id))
            {
                passive.entry(id).or_default().push(report);
            }
        }
    }
    for row in order.priority.iter_mut().chain(&mut order.regular) {
        if row.dynamic || !selected_ids.contains(&row.id) {
            continue;
        }
        let reports = selected.get(&row.id).into_iter().flatten().copied();
        if let Some(current) = details(runtime, reports) {
            row.evaluated_effects = true;
            // An empty actual effect set (unmet target/conditional program)
            // is not the same as an unchecked static model preview.
            if current.is_empty() && row.rule_description.is_empty() {
                if let Ok(id) = BuffId::parse(&row.id) {
                    if let Some(program) = runtime.buffs.display_program(id) {
                        row.rule_description =
                            crate::effect_description::describe(runtime, program);
                    }
                }
            }
            row.effect_details = current;
        }
        row.passive_effect_details = details(
            runtime,
            row.skill_ids
                .iter()
                .filter_map(|id| passive.get(id))
                .flatten()
                .copied(),
        )
        .unwrap_or_default();
        if row.effect_details.is_empty() && row.official_description.is_empty() {
            row.official_description = official_description(runtime, &row.skill_ids);
        }
    }
}
