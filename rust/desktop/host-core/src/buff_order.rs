//! Desktop presentation of the reusable Core buff-order query.
pub use ro_core::core::tools::buff_order::*;
use ro_core::{
    aggregation::aggregate_reports, buffs::BuffId, core::io::runtime_catalog::RuntimeCatalog,
    effects::Instruction, eval::Context, execute::execute_equipment, loadout::AuxiliaryResult,
    script::Expr,
};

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
    // Only a completely literal, unconditional program can be summarized
    // without any character context. Never run a conditional/variable program
    // with fake stats; retain its actual rule source instead.
    for row in order.priority.iter_mut().chain(&mut order.regular) {
        let Some(program) = BuffId::parse(&row.id)
            .ok()
            .and_then(|id| runtime.buffs.display_program(id))
        else {
            continue;
        };
        if program.is_empty() || !program.iter().all(|line| matches!(&line.instruction, Instruction::Mapped(call) if call.call.args.iter().all(|arg| matches!(arg, Expr::Number(_))))) {
            continue;
        }
        let report = execute_equipment(program, &mut Context::default());
        if !report.diagnostics.is_empty() {
            continue;
        }
        if let Ok(effects) = aggregate_reports([&report]) {
            let (details, truncated) = crate::effect_projection::rows(runtime, &effects);
            if !truncated {
                row.effect_details = details
                    .into_iter()
                    .map(|effect| BuffEffectDetail {
                        label: effect.label,
                        label_en: effect.label_en,
                        display: effect.display,
                        display_en: effect.display_en,
                    })
                    .collect();
            }
        }
    }
    order
}
