//! Desktop presentation DTO over already-evaluated typed Core stage outputs.
use crate::persistence::Draft;
use ro_core::{
    aggregation::AggregatedEffects,
    core::io::runtime_catalog::RuntimeCatalog,
    stats::{Stat, StatBreakdown},
    status::{calculate_status, PoolInput, StatusInputs},
    timing::calculate_skill_timing,
    Equipment,
};
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoCastView {
    pub total_dex: String,
    pub int_part: String,
    pub score: String,
    pub target: String,
    pub reached: bool,
    pub needed_dex: String,
    pub needed_int: String,
    pub excess: String,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AspdView {
    pub rounded: f64,
    pub capped_int: String,
    pub attacks_per_second: f64,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimingView {
    pub skill_id: String,
    pub level: u16,
    pub fixed_base_ms: f64,
    pub fixed_ms: f64,
    pub fixed_flat_delta_ms: f64,
    pub fixed_percent_delta: f64,
    pub variable_base_ms: f64,
    pub variable_ms: f64,
    pub variable_equipment_percent_delta: f64,
    pub global_post_base_ms: f64,
    pub global_post_ms: f64,
    pub global_post_percent_delta: f64,
    pub cooldown_base_ms: f64,
    pub cooldown_ms: f64,
    pub cast_total_ms: f64,
}
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CastProjection {
    pub no_cast: Option<NoCastView>,
    pub aspd: Option<AspdView>,
    pub status_error: Option<String>,
    pub aspd_error: Option<String>,
    pub timing: Option<TimingView>,
    pub timing_error: Option<String>,
}
impl CastProjection {
    pub fn unavailable() -> Self {
        Self {
            status_error: Some("character_effects_unavailable".into()),
            timing_error: Some("character_effects_unavailable".into()),
            ..Default::default()
        }
    }
}
fn aspd_code(error: ro_core::status::AspdUnavailable) -> &'static str {
    use ro_core::status::AspdUnavailable::*;
    match error {
        MissingJob => "aspd_missing_job",
        UnsupportedWeapon => "aspd_unsupported_weapon",
        UnsupportedDualWeapons => "aspd_unsupported_dual_weapons",
        NonPositiveBase => "aspd_nonpositive_base",
        NonPositiveDualBase => "aspd_nonpositive_dual_base",
        InvalidNumericInput => "aspd_invalid_input",
    }
}
pub fn project(
    runtime: &RuntimeCatalog,
    draft: &Draft,
    gear: &[Equipment],
    stats: &StatBreakdown,
    effects: &AggregatedEffects,
) -> CastProjection {
    let mut view = CastProjection::default();
    let pool = |manual: Option<i64>, percent: i64| -> Result<PoolInput, String> {
        if manual.is_some_and(|v| v < 0) || !(0..=100).contains(&percent) {
            return Err("Invalid HP/SP editor input".into());
        }
        Ok(PoolInput {
            manual: i128::from(manual.unwrap_or(0)),
            current_percent: percent as i32,
        })
    };
    let status = (|| {
        let hands = runtime.programs.hands(gear)?;
        let input = StatusInputs {
            job_id: draft.job_id,
            base_level: u16::try_from(draft.base_level).map_err(|_| "Invalid base level")?,
            hp: pool(draft.mhp, draft.hp_percent)?,
            sp: pool(draft.msp, draft.sp_percent)?,
            use_logout_values: draft
                .combat_settings
                .get("use_logout_hpsp")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
        };
        calculate_status(&runtime.job_status, input, hands, stats, effects).map_err(str::to_owned)
    })();
    match status {
        Ok(status) => {
            let no = status.no_cast;
            view.no_cast = Some(NoCastView {
                total_dex: no.total_dex.to_string(),
                int_part: no.int_part.to_string(),
                score: no.score.to_string(),
                target: no.target.to_string(),
                reached: no.reached,
                needed_dex: no.needed_dex.to_string(),
                needed_int: no.needed_int.to_string(),
                excess: no.excess.to_string(),
            });
            match status.aspd {
                Ok(aspd) => {
                    view.aspd = Some(AspdView {
                        rounded: aspd.rounded,
                        capped_int: aspd.capped_int.to_string(),
                        attacks_per_second: aspd.attacks_per_second,
                    });
                }
                Err(e) => view.aspd_error = Some(aspd_code(e).into()),
            }
        }
        Err(e) => view.status_error = Some(e),
    }
    let timing = (|| {
        let Some(skill) = draft.attack_skill.as_deref() else {
            return Err("no_skill_selected".into());
        };
        let skill_id = skill
            .parse::<u32>()
            .ok()
            .filter(|&id| id > 0 && id.to_string() == skill)
            .ok_or_else(|| "custom_skill_timing_unavailable".to_owned())?;
        let level = draft
            .attack_level
            .filter(|&level| level > 0)
            .ok_or_else(|| "skill_level_unavailable".to_owned())?;
        let base = runtime
            .skill_timing
            .as_ref()
            .map_err(|e| format!("skill_timing_source: {e}"))?
            .get(skill_id)
            .ok_or_else(|| "skill_timing_not_found".to_owned())?;
        let t = calculate_skill_timing(
            effects,
            skill_id,
            level,
            base,
            stats.total.get(Stat::Dex) as f64,
            stats.total.get(Stat::Int) as f64,
        )
        .map_err(str::to_owned)?;
        Ok(TimingView {
            skill_id: skill.to_owned(),
            level: t.level,
            fixed_base_ms: t.fixed.base_ms,
            fixed_ms: t.fixed.final_ms,
            fixed_flat_delta_ms: t.fixed.flat_delta_ms,
            fixed_percent_delta: t.fixed.percent_delta,
            variable_base_ms: t.variable.base_ms,
            variable_ms: t.variable.final_ms,
            variable_equipment_percent_delta: t.variable.equipment_percent_delta,
            global_post_base_ms: t.delays.global_post_base_ms,
            global_post_ms: t.delays.global_post_ms,
            global_post_percent_delta: t.delays.global_post_percent_delta,
            cooldown_base_ms: t.delays.cooldown_base_ms,
            cooldown_ms: t.delays.cooldown_ms,
            cast_total_ms: t.cast_total_ms,
        })
    })();
    match timing {
        Ok(t) => view.timing = Some(t),
        Err(e) => view.timing_error = Some(e),
    }
    view
}

/// Map the actual shared facade status and timing without another evaluation.
pub fn from_calculation(
    result: &ro_core::core::io::adapters::project_calculation::ProjectCalculation,
    skill_id: Option<&str>,
) -> CastProjection {
    let status = result.calculation.character.status;
    let no = status.no_cast;
    let mut view = CastProjection {
        no_cast: Some(NoCastView {
            total_dex: no.total_dex.to_string(),
            int_part: no.int_part.to_string(),
            score: no.score.to_string(),
            target: no.target.to_string(),
            reached: no.reached,
            needed_dex: no.needed_dex.to_string(),
            needed_int: no.needed_int.to_string(),
            excess: no.excess.to_string(),
        }),
        ..Default::default()
    };
    match status.aspd {
        Ok(aspd) => {
            view.aspd = Some(AspdView {
                rounded: aspd.rounded,
                capped_int: aspd.capped_int.to_string(),
                attacks_per_second: aspd.attacks_per_second,
            })
        }
        Err(e) => view.aspd_error = Some(aspd_code(e).into()),
    }
    match (result.calculation.skills.first(), skill_id) {
        (Some(skill), Some(id)) => match &skill.timing {
            Ok(t) => {
                view.timing = Some(TimingView {
                    skill_id: id.to_owned(),
                    level: t.level,
                    fixed_base_ms: t.fixed.base_ms,
                    fixed_ms: t.fixed.final_ms,
                    fixed_flat_delta_ms: t.fixed.flat_delta_ms,
                    fixed_percent_delta: t.fixed.percent_delta,
                    variable_base_ms: t.variable.base_ms,
                    variable_ms: t.variable.final_ms,
                    variable_equipment_percent_delta: t.variable.equipment_percent_delta,
                    global_post_base_ms: t.delays.global_post_base_ms,
                    global_post_ms: t.delays.global_post_ms,
                    global_post_percent_delta: t.delays.global_post_percent_delta,
                    cooldown_base_ms: t.delays.cooldown_base_ms,
                    cooldown_ms: t.delays.cooldown_ms,
                    cast_total_ms: t.cast_total_ms,
                })
            }
            Err(e) => view.timing_error = Some(e.issue(&skill.id).code.into()),
        },
        (None, Some(_)) => {
            view.timing_error = Some("selected_skill_calculation_unavailable".into())
        }
        _ => view.timing_error = Some("no_skill_selected".into()),
    }
    view
}
