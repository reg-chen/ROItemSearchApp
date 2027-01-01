//! Lossless desktop display projection over a single canonical Core calculation.
//! Never calculates effects, damage, or timing independently.
use crate::defense_projection::DefenseView;
use ro_core::{
    combat::SkillCalculation,
    core::io::adapters::project_calculation::ProjectCalculation,
    damage::{AttackKind, DamageStep, SkillSegmentInput},
    skill_rules::{FormulaSource, SegmentLabel},
};
use serde::Serialize;

/// The shared wire form of the Core input, used by live and comparison
/// segments. The raw Core type retains its own (oracle) serialization.
#[derive(Debug, Serialize)]
pub struct SkillSegmentInputView {
    pub skill_id: Option<u32>,
    pub kind: AttackKind,
    pub ranged: bool,
    pub delayed_ranged: bool,
    pub skill_cannon: bool,
    pub critical_hit: f64,
    pub formula_result: f64,
    pub skill_special_atk: String,
    pub attack_element: u32,
    pub skill_hits: i32,
}

impl From<SkillSegmentInput> for SkillSegmentInputView {
    fn from(input: SkillSegmentInput) -> Self {
        let SkillSegmentInput {
            skill_id,
            kind,
            ranged,
            delayed_ranged,
            skill_cannon,
            critical_hit,
            formula_result,
            skill_special_atk,
            attack_element,
            skill_hits,
        } = input;
        Self {
            skill_id,
            kind,
            ranged,
            delayed_ranged,
            skill_cannon,
            critical_hit,
            formula_result,
            skill_special_atk: skill_special_atk.to_string(),
            attack_element,
            skill_hits,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DamageSegmentView {
    pub label: SegmentLabel,
    pub source: FormulaSource,
    pub input: SkillSegmentInputView,
    pub formula: String,
    pub skill_result: String,
    pub hit_min: String,
    pub hit_max: String,
    pub total_min: String,
    pub total_max: String,
    pub hits: u32,
    pub steps: Vec<DamageStep>,
    pub critical_probability:
        Option<ro_core::core::calculation::accuracy::SkillCriticalProbability>,
}
// All integral damage/status values visible in JS remain exact.
#[derive(Debug, Serialize)]
pub struct AttackView {
    pub back_matk: f64,
    pub weapon_matk: String,
    pub weapon_atk: String,
    pub physical_front_base: String,
    pub physical_back_display: f64,
    pub dex_weapon: bool,
    pub atk_percent: f64,
    pub total_crate: f64,
    pub effective_cri: String,
    pub weapon_penalty: f64,
    pub target: ro_core::attack::BattleTarget,
    pub defense: ro_core::attack::DefenseFactors,
    pub ignore_physical_class_def: f64,
    pub ignore_physical_race_def: f64,
    pub ignore_magic_class_def: f64,
    pub ignore_magic_race_def: f64,
    pub front_atk: String,
    pub weapon_back_min: f64,
    pub weapon_back_max: f64,
    pub matkf: String,
    pub magic_min: String,
    pub magic_max: String,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DamageView {
    pub level: u16,
    pub physical_hit: Option<ro_core::core::calculation::accuracy::PhysicalHitRate>,
    pub sp_cost: Option<ro_core::core::calculation::resources::SkillSpCost>,
    pub skill_name: Option<String>,
    pub skill_id: String,
    pub decay_hits: Option<u32>,
    pub average_damage_per_decay: Option<String>,
    pub total_min: String,
    pub total_max: String,
    pub segments: Vec<DamageSegmentView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace_segments: Option<Vec<DamageSegmentView>>,
    pub attack: AttackView,
}
impl DamageView {
    fn from_skill(
        value: &SkillCalculation,
        runtime: &ro_core::core::io::runtime_catalog::RuntimeCatalog,
        rules: &ro_core::skill_rules::SkillRuleCatalog,
        effects: &ro_core::aggregation::AggregatedEffects,
    ) -> Self {
        // Core supplies display indices for split/combo records.
        let project_segment = |i: usize| {
            let result = value.damage.raw_segments.get(i)?;
            let segment = value.plan.segments.get(i)?;
            Some(DamageSegmentView {
                label: segment.label,
                source: segment.source,
                input: segment.input.into(),
                formula: segment.formula_source.clone(),
                skill_result: result.skill_result.to_string(),
                hit_min: result.damage_by_hit_min.to_string(),
                hit_max: result.damage_by_hit.to_string(),
                total_min: result.total_damage_min.to_string(),
                total_max: result.total_damage.to_string(),
                hits: result.times,
                steps: result.steps.clone(),
                critical_probability: value
                    .segment_critical_probability
                    .get(i)
                    .and_then(|r| r.as_ref().ok())
                    .copied(),
            })
        };
        let segments = value
            .damage
            .display_indices
            .iter()
            .filter_map(|&i| project_segment(i))
            .collect();
        // The normal report already contains every trace lane. Only send a
        // second list if Core collapsed repeated split-combo display records.
        let trace_segments = (value.damage.display_indices.len()
            != value.damage.raw_segments.len()
            || !value
                .damage
                .display_indices
                .iter()
                .copied()
                .eq(0..value.damage.raw_segments.len()))
        .then(|| {
            (0..value.damage.raw_segments.len())
                .filter_map(project_segment)
                .collect()
        });
        use ro_core::Id;
        let (skill_id, skill_name) = match &value.id.0 {
            Id::Official(id) => (
                id.to_string(),
                runtime.skills.name_by_id(id.get()).map(str::to_owned),
            ),
            Id::Custom(id) => (ro_core::core::entities::build::format_custom_id(*id), None),
        };
        let a = &value.attack;
        let w = &value.inputs;
        let dex_weapon = runtime.combat_tables.is_dex_weapon(w.right.class);
        // Display each authoritative exact aggregate bucket separately.
        // Core's evaluated DefenseFactors still own total reduction/multipliers.
        use ro_core::{
            aggregation::AggregateUnit,
            effects::{DefenseKind, Direction, Metric, SelectorKind},
            execute::ResolvedTarget,
        };
        let ignore_bucket = |kind, selector, id| {
            effects
                .totals
                .iter()
                .find(|bucket| {
                    bucket.key.metric == Metric::Ignore(kind)
                        && bucket.key.target == ResolvedTarget::Selected(selector, id)
                        && bucket.key.direction == Direction::Outgoing
                        && bucket.key.unit == AggregateUnit::Percent
                })
                .map_or(0.0, |bucket| bucket.exact.as_f64())
        };
        let ignore_class = |kind| ignore_bucket(kind, SelectorKind::Class, w.target.class);
        let ignore_race = |kind| {
            ignore_bucket(kind, SelectorKind::Race, w.target.race)
                + ignore_bucket(kind, SelectorKind::Race, 9999)
        };

        let kamui = value
            .damage
            .raw_segments
            .first()
            .and_then(|s| {
                s.steps
                    .iter()
                    .find(|row| row.stage == ro_core::damage::Stage::KamuiAtk)
            })
            .map(|s| s.max.bonus)
            .unwrap_or(0.0);
        // Legacy presentation totals: report already evaluated attack components,
        // excluding variance as in the original sheet, not another damage pipeline.
        let back_matk = a.matk_armor
            + w.right.matk as f64
            + w.left.matk as f64
            + a.right_refine.attack
            + a.left_refine.attack
            - a.right_refine.variance as f64
            - a.left_refine.variance as f64;
        let physical_back_display = w.right.atk as f64
            + a.atk_armor
            + a.right_refine.attack
            + a.investigate as f64
            + kamui
            + a.left_refine.attack
            + w.left.atk as f64
            - if dex_weapon {
                0.0
            } else {
                a.right_refine.variance as f64
            };
        let decay_hits = rules
            .get(&value.id)
            .map(|rule| rule.spec().decay_hits)
            .filter(|&hits| hits > 1);
        Self {
            level: value.level,
            physical_hit: value.physical_hit.as_ref().ok().copied(),
            sp_cost: value.sp_cost.as_ref().ok().cloned(),
            decay_hits,
            average_damage_per_decay: decay_hits
                .map(|hits| (value.damage.total_damage / i64::from(hits)).to_string()),
            skill_id,
            skill_name,
            total_min: value.damage.total_damage_min.to_string(),
            total_max: value.damage.total_damage.to_string(),
            segments,
            trace_segments,
            attack: AttackView {
                back_matk,
                weapon_matk: w.right.matk.to_string(),
                weapon_atk: w.right.atk.to_string(),
                physical_front_base: if dex_weapon { a.fatk } else { a.natk }.to_string(),
                physical_back_display,
                dex_weapon,
                atk_percent: a.atk_percent,
                total_crate: a.total_crate,
                effective_cri: a.effective_cri.to_string(),
                weapon_penalty: a.weapon_penalty,
                target: w.target,
                defense: a.defense,
                ignore_physical_class_def: ignore_class(DefenseKind::PhysicalDefense),
                ignore_physical_race_def: ignore_race(DefenseKind::PhysicalDefense),
                ignore_magic_class_def: ignore_class(DefenseKind::MagicDefense),
                ignore_magic_race_def: ignore_race(DefenseKind::MagicDefense),
                front_atk: value.attack.front_atk.to_string(),
                weapon_back_min: value.attack.weapon_back_min,
                weapon_back_max: value.attack.weapon_back_max,
                matkf: value.attack.matkf.to_string(),
                magic_min: value.attack.magic_min.to_string(),
                magic_max: value.attack.magic_max.to_string(),
            },
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PoolView {
    pub hp_max: String,
    pub hp_current: String,
    pub sp_max: String,
    pub sp_current: String,
}
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalculationView {
    pub damage: Option<DamageView>,
    pub damage_error: Option<String>,
    pub defense: Option<DefenseView>,
    pub defense_error: Option<String>,
    pub pools: Option<PoolView>,
    pub survival: Option<ro_core::core::calculation::survival::SurvivalProfile>,
    pub energy_coat: Option<ro_core::core::calculation::defense::EnergyCoatProfile>,
    pub target_source: Option<String>,
    pub accuracy: Option<ro_core::core::calculation::accuracy::AccuracyProfile>,
    pub critical_probability: Option<ro_core::core::calculation::accuracy::CriticalProbability>,
    pub normal_hit: Option<ro_core::core::calculation::accuracy::PhysicalHitRate>,
    pub double_hit: Option<ro_core::core::calculation::accuracy::PhysicalHitRate>,
    pub capability_issues: Vec<ro_core::core::calculation::diagnostics::Issue>,
}
impl CalculationView {
    pub fn from_project(
        result: &ProjectCalculation,
        damage_error: Option<String>,
        runtime: &ro_core::core::io::runtime_catalog::RuntimeCatalog,
        rules: &ro_core::skill_rules::SkillRuleCatalog,
    ) -> Self {
        let status = result.calculation.character.status;
        Self {
            damage: result.calculation.skills.first().map(|value| {
                DamageView::from_skill(
                    value,
                    runtime,
                    rules,
                    &result.calculation.character.effects.effects,
                )
            }),
            damage_error,
            defense: result.defense.ok().map(DefenseView::from),
            defense_error: result.defense.err().map(str::to_owned),
            survival: result.calculation.character.survival,
            energy_coat: result.calculation.character.energy_coat_profile(),
            pools: Some(PoolView {
                hp_max: status.hp.maximum.to_string(),
                hp_current: status.hp.current.to_string(),
                sp_max: status.sp.maximum.to_string(),
                sp_current: status.sp.current.to_string(),
            }),
            target_source: Some(format!("{:?}", result.target_source)),
            accuracy: Some(result.calculation.accuracy),
            critical_probability: result
                .calculation
                .critical_probability
                .as_ref()
                .ok()
                .copied(),
            normal_hit: result.calculation.normal_hit.as_ref().ok().copied(),
            double_hit: result.calculation.double_hit.as_ref().ok().copied(),
            capability_issues: result.calculation.capability_issues(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_wire_preserves_exact_integer_and_raw_core_representation() {
        for special in [i64::MIN, 9_007_199_254_740_993, i64::MAX] {
            let input = SkillSegmentInput {
                skill_id: Some(42),
                kind: AttackKind::Physical,
                ranged: true,
                delayed_ranged: false,
                skill_cannon: true,
                critical_hit: 50.5,
                formula_result: 1.25,
                skill_special_atk: special,
                attack_element: 8,
                skill_hits: 3,
            };
            let mut raw = serde_json::to_value(input).unwrap();
            assert_eq!(raw["skill_special_atk"].as_i64(), Some(special));
            raw["skill_special_atk"] = serde_json::json!(special.to_string());
            assert_eq!(
                serde_json::to_value(SkillSegmentInputView::from(input)).unwrap(),
                raw
            );
        }
    }
}
