//! Desktop presentation DTO over already-evaluated typed Core stage outputs.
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
    pub early_rate_percent: f64,
    pub early_flat: f64,
    pub general_rate_percent: f64,
    pub general_flat: f64,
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
    pub cooldown_flat_delta_ms: f64,
    pub cooldown_ms: f64,
    pub cast_total_ms: f64,
    pub frequency: Option<ro_core::rotation::SkillFrequency>,
}
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CastProjection {
    pub no_cast: Option<NoCastView>,
    pub uninterruptible_cast: Option<bool>,
    pub aspd: Option<AspdView>,
    pub movement: Option<ro_core::core::calculation::movement::MovementReport>,
    pub movement_item_names: std::collections::BTreeMap<u64, String>,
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
pub fn from_calculation(
    result: &ro_core::core::io::adapters::project_calculation::ProjectCalculation,
    skill_id: Option<&str>,
    runtime: &ro_core::io::runtime_catalog::RuntimeCatalog,
) -> CastProjection {
    let status = result.calculation.character.status;
    let no = status.no_cast;
    let mut view = CastProjection {
        movement: Some(result.movement.clone()),
        movement_item_names: result
            .movement
            .sources
            .iter()
            .filter(|row| {
                matches!(
                    row.kind,
                    ro_core::core::calculation::movement::SourceKind::Equipment
                        | ro_core::core::calculation::movement::SourceKind::ItemBuff
                )
            })
            .filter_map(|row| {
                let id = row.id?;
                Some((id, runtime.items.get(id)?.display_name()))
            })
            .collect(),
        uninterruptible_cast: Some(
            result
                .calculation
                .character
                .effects
                .effects
                .flags
                .contains(&ro_core::effects::Flag::UninterruptibleCast),
        ),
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
                early_rate_percent: aspd.cat1_rate * 100.0,
                early_flat: aspd.cat1_flat,
                general_rate_percent: aspd.cat2_rate * 100.0,
                general_flat: aspd.cat2_flat,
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
                    cooldown_flat_delta_ms: t.delays.cooldown_flat_delta_ms,
                    cooldown_ms: t.delays.cooldown_ms,
                    cast_total_ms: t.cast_total_ms,
                    frequency: status.aspd.ok().and_then(|aspd| {
                        ro_core::rotation::repeated_skill_frequency(t, aspd.capped_int)
                    }),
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
