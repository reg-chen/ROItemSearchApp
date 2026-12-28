//! Original anonymous JSON -> formal host migration -> shared Core -> V3
//! save/reopen -> shared Core. Compare the unmodified frozen oracle, never
//! substitute the Python input projection for native request construction.
use ro_core::core::io::{
    adapters::project_calculation::{
        ProjectCalculation, ProjectCalculationError, ProjectDiagnostic,
    },
    project_json::NativeProject,
    roc::{self, RocCodes, RocProjectionError},
    runtime_catalog::RuntimeCatalog,
};
use ro_core::{
    io::adapters::{
        project_calculation::ProjectSkillSelection,
        project_comparison::{ComparisonCandidate, ComparisonError},
    },
    rotation::{RotationCard, RotationError},
};
use ro_host_core::persistence::{Persistence, PersistenceCatalogs};
#[path = "../../../tests/support/rotation_fixture.rs"]
mod rotation_fixture;

use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

const STATS: [&str; 12] = [
    "STR", "AGI", "VIT", "INT", "DEX", "LUK", "POW", "STA", "WIS", "SPL", "CON", "CRT",
];

fn project(
    runtime: &RuntimeCatalog,
    native: &NativeProject,
) -> Result<ProjectCalculation, ProjectCalculationError> {
    runtime.calculate_project(native, None, &runtime.skill_rules, true)
}

fn projection(r: &ProjectCalculation) -> Value {
    let c = &r.calculation.character;
    let s = &c.effects.character.final_stats;
    let stats: BTreeMap<_, _> = STATS
        .iter()
        .enumerate()
        .map(|(i, &key)| {
            (
                key,
                json!({
                    "base":s.base.0[i], "job":s.job.0[i], "equip":s.equip.0[i],
                    "base_equip":s.base_equip.0[i], "total":s.total.0[i],
                }),
            )
        })
        .collect();
    let mut armor_entries=c.armor_refinement.entries.iter().map(|e|json!({"slot":e.slot,"refine":e.refine,"armor_level":e.level,"DEF":e.defense,"RES":e.resistance})).collect::<Vec<_>>();
    armor_entries.sort_by_key(|v| v["slot"].as_u64().unwrap());
    let armor = json!({"DEF":c.armor_refinement.defense,"RES":c.armor_refinement.resistance,"details":armor_entries});
    let hp = c.status.hp;
    let sp = c.status.sp;
    let combos = c
        .effects
        .character
        .loadout
        .effects
        .invocations
        .iter()
        .filter(|i| i.combo)
        .map(|i| i.item)
        .collect::<Vec<_>>();
    let hpsp = json!({"job_base_hp":hp.job_base,"job_base_sp":sp.job_base,"mhp_input":hp.manual_input,
        "msp_input":sp.manual_input,"adjusted_mhp_input":hp.adjusted_manual,"adjusted_msp_input":sp.adjusted_manual,
        "hp_flat":hp.flat,"sp_flat":sp.flat,"hp_percent_bonus":hp.percent_bonus,"sp_percent_bonus":sp.percent_bonus,
        "mhp":hp.maximum,"msp":sp.maximum,"mhp_now":hp.current,"msp_now":sp.current,
        "hp_current_percent":hp.current_percent,"sp_current_percent":sp.current_percent});
    let nc = c.status.no_cast;
    let no_cast = json!({"target":nc.target,"total_dex":nc.total_dex,"total_int":nc.total_int,"int_part":nc.int_part,
        "score":nc.score,"gap":nc.gap,"reached":nc.reached,"needed_dex":nc.needed_dex,"needed_int":nc.needed_int,"excess":nc.excess});
    let aspd = match c.status.aspd {
        Ok(a) => {
            json!({"supported":true,"value":a.rounded,"attacks_per_second":a.attacks_per_second,
            "cat1_rate":a.cat1_rate_input,"cat1_flat":a.cat1_flat,"cat2_rate":a.cat2_rate_input,"cat2_flat":a.cat2_flat})
        }
        Err(_) => json!({"supported":false}),
    };
    // Match the frozen serialized timing view (seconds, six decimals).
    // The full precision stage is independently covered by combat_facade.
    let seconds = |ms: f64| format!("{:.6}", ms / 1000.0).parse::<f64>().unwrap();
    let damage=r.calculation.skills.first().map(|k|{
        let timing=match &k.timing {
            Ok(t)=>json!({"available":true,"fixed_cast_seconds":seconds(t.fixed.final_ms),
                "variable_cast_seconds":seconds(t.variable.final_ms),"cast_total_seconds":seconds(t.cast_total_ms),
                "global_post_delay_seconds":seconds(t.delays.global_post_ms),"cooldown_seconds":seconds(t.delays.cooldown_ms),
                "raw":{"fixed_cast_seconds":seconds(t.fixed.base_ms),"variable_cast_seconds":seconds(t.variable.base_ms),
                    "global_post_delay_seconds":seconds(t.delays.global_post_base_ms),"cooldown_seconds":seconds(t.delays.cooldown_base_ms)}}),
            Err(_)=>json!({"available":false}),
        };
        json!({"inputs":k.inputs,"attack":k.attack,"segment_inputs":k.plan.segments.iter().map(|x|x.input).collect::<Vec<_>>(),
            "segments":k.damage.raw_segments,"total_damage":k.damage.total_damage,"total_damage_min":k.damage.total_damage_min,"timing":timing})
    });
    json!({"stats":stats,"armor":armor,"hpsp":hpsp,"no_cast":no_cast,"aspd":aspd,"active_combos":combos,"damage":damage})
}

// Compare every projected field/array, with only float representation
// tolerance. Preserve the first mismatch, including exact integer outcomes.
fn difference(a: &Value, b: &Value, path: &str) -> Option<String> {
    match (a, b) {
        (Value::Object(a), Value::Object(b)) => {
            if a.keys().ne(b.keys()) {
                return Some(format!("{path}: fields"));
            }
            for (key, x) in a {
                if let Some(diff) = difference(x, &b[key], &format!("{path}.{key}")) {
                    return Some(diff);
                }
            }
            None
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return Some(format!("{path}: length {} != {}", a.len(), b.len()));
            }
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                if let Some(diff) = difference(x, y, &format!("{path}[{i}]")) {
                    return Some(diff);
                }
            }
            None
        }
        (Value::Number(a), Value::Number(b)) => {
            let (x, y) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            // Frozen integer outcomes must match even if represented as float.
            let exact = matches!(
                path.rsplit('.').next(),
                Some(
                    "after"
                        | "total_damage"
                        | "total_damage_min"
                        | "damage_by_hit"
                        | "damage_by_hit_min"
                        | "skill_result"
                        | "times"
                )
            ) || (a.is_i64() && b.is_i64());
            if (exact && x != y) || (!exact && (x - y).abs() > 1e-10_f64.max(y.abs() * 1e-12)) {
                Some(format!("{path}: {x} != {y}"))
            } else {
                None
            }
        }
        _ if a == b => None,
        _ => Some(format!("{path}: value/type mismatch")),
    }
}
/// Compare segments in execution order: expression result, each rounding
/// lane at its actual stage, then per-hit and total output.
fn segment_difference(actual: &Value, expected: &Value, path: &str) -> Option<String> {
    let (Some(a), Some(b)) = (actual.as_array(), expected.as_array()) else {
        return difference(actual, expected, path);
    };
    if a.len() != b.len() {
        return Some(format!("{path}: length {} != {}", a.len(), b.len()));
    }
    for (i, (a, b)) in a.iter().zip(b).enumerate() {
        let segment = format!("{path}[{i}]");
        if let Some(diff) = difference(
            &a["skill_result"],
            &b["skill_result"],
            &format!("{segment}.skill_result"),
        ) {
            return Some(diff);
        }
        let (Some(steps_a), Some(steps_b)) = (a["steps"].as_array(), b["steps"].as_array()) else {
            if let Some(diff) = difference(a, b, &segment) {
                return Some(diff);
            }
            continue;
        };
        if steps_a.len() != steps_b.len() {
            return Some(format!(
                "{segment}.steps: length {} != {}",
                steps_a.len(),
                steps_b.len()
            ));
        }
        for (j, (a, b)) in steps_a.iter().zip(steps_b).enumerate() {
            let stage = format!(
                "{segment}.steps[{j}:{}]",
                b["stage"].as_str().unwrap_or("?")
            );
            for field in ["stage", "operation"] {
                if let Some(diff) = difference(&a[field], &b[field], &format!("{stage}.{field}")) {
                    return Some(diff);
                }
            }
            for lane in ["max", "min"] {
                if a[lane].is_object() && b[lane].is_object() {
                    for field in ["before", "bonus", "unrounded", "after"] {
                        if let Some(diff) = difference(
                            &a[lane][field],
                            &b[lane][field],
                            &format!("{stage}.{lane}.{field}"),
                        ) {
                            return Some(diff);
                        }
                    }
                }
                if let Some(diff) = difference(&a[lane], &b[lane], &format!("{stage}.{lane}")) {
                    return Some(diff);
                }
            }
            if let Some(diff) = difference(a, b, &stage) {
                return Some(diff);
            }
        }
        if let Some(diff) = difference(a, b, &segment) {
            return Some(diff);
        }
    }
    None
}

fn select(source: &Value, keys: impl Iterator<Item = String>) -> Value {
    Value::Object(
        keys.map(|key| {
            let v = source[&key].clone();
            (key, v)
        })
        .collect(),
    )
}
fn oracle_stages(c: &Value, actual: &Value) -> Value {
    let mut e = json!({"stats":c["stats"]["stats"],"hpsp":select(&c["status"]["hpsp"],actual["hpsp"].as_object().unwrap().keys().cloned()),
        "no_cast":select(&c["status"]["no_cast"],actual["no_cast"].as_object().unwrap().keys().cloned()),
        "aspd":select(&c["status"]["aspd"],if c["status"]["aspd"]["supported"]==true {["supported","value","attacks_per_second","cat1_rate","cat1_flat","cat2_rate","cat2_flat"].as_slice()} else {["supported"].as_slice()}.iter().map(|s|s.to_string())),
        "active_combos":c["active_combos"],"damage":Value::Null});
    let mut entries = c["armor_bonus"]["details"]
        .as_object()
        .unwrap()
        .values()
        .map(|v| {
            select(
                v,
                ["slot", "refine", "armor_level", "DEF", "RES"]
                    .into_iter()
                    .map(str::to_owned),
            )
        })
        .collect::<Vec<_>>();
    entries.sort_by_key(|v| v["slot"].as_u64().unwrap());
    e["armor"] =
        json!({"DEF":c["armor_bonus"]["DEF"],"RES":c["armor_bonus"]["RES"],"details":entries});
    if c["outcome"] == "calculated" {
        let attack = &c["attack_base_projection"];
        let segments = c["damage_segment_projection"].as_array().unwrap();
        let timing = &c["damage"]["skill_timing"];
        let t = if timing["available"] == true {
            select(
                timing,
                [
                    "available",
                    "fixed_cast_seconds",
                    "variable_cast_seconds",
                    "cast_total_seconds",
                    "global_post_delay_seconds",
                    "cooldown_seconds",
                    "raw",
                ]
                .into_iter()
                .map(str::to_owned),
            )
        } else {
            json!({"available":false})
        };
        e["damage"] = json!({"inputs":attack["inputs"],"attack":attack["expected"],
            "segment_inputs":segments.iter().map(|s|&s["skill"]).collect::<Vec<_>>(),
            "segments":segments.iter().map(|s|&s["expected"]).collect::<Vec<_>>(),
            "total_damage":c["damage"]["total_damage"],"total_damage_min":c["damage"]["total_damage_min"],"timing":t});
    }
    e
}

fn projection_difference(actual: &Value, expected: &Value) -> Option<String> {
    [
        "stats",
        "hpsp",
        "no_cast",
        "aspd",
        "active_combos",
        "armor",
        "damage",
    ]
    .into_iter()
    .find_map(|stage| {
        if stage == "damage" && actual[stage].is_object() && expected[stage].is_object() {
            [
                "inputs",
                "attack",
                "segment_inputs",
                "segments",
                "total_damage_min",
                "total_damage",
                "timing",
            ]
            .into_iter()
            .find_map(|field| {
                if field == "segments" {
                    segment_difference(
                        &actual[stage][field],
                        &expected[stage][field],
                        "damage.segments",
                    )
                } else {
                    difference(
                        &actual[stage][field],
                        &expected[stage][field],
                        &format!("damage.{field}"),
                    )
                }
            })
        } else {
            difference(&actual[stage], &expected[stage], stage)
        }
    })
    // Retain exhaustive field/shape checks even if a new field is added
    // outside the explicitly ordered projection.
    .or_else(|| difference(actual, expected, "projection"))
}

/// Frozen ro_core.py:6737-6753 matches a substring of the selected
/// skill name. Preserve its original result; identify only the proven
/// ID 5235/5236 collision using independent exact effect buckets.
fn crimson_arrow_collision(
    c: &Value,
    actual: &Value,
    expected: &Value,
    result: &ProjectCalculation,
    first: &str,
) -> Option<Value> {
    use ro_core::{
        aggregation::AggregateUnit,
        effects::{DamageKind, Direction, Metric, SelectorKind},
        execute::ResolvedTarget,
    };
    if !first.starts_with("damage.segments[0].steps[14:skill_equipment].max.bonus:")
        || expected["damage"]["segment_inputs"][0]["skill_id"] != 5235
    {
        return None;
    }
    // Exact historical labels are used only to read the immutable oracle.
    let oracle_percent = |label: &str| -> Option<f64> {
        let rows = c["numeric_effects"].as_array()?;
        let mut matching = rows.iter().filter(|row| row[0] == label && row[1] == "%");
        let value = matching.next()?[2]
            .as_array()?
            .iter()
            .try_fold(0.0, |sum, v| Some(sum + v.as_f64()?))?;
        matching.next().is_none().then_some(value)
    };
    let core_percent = |id| {
        result
            .calculation
            .character
            .effects
            .effects
            .totals
            .iter()
            .filter(|bucket| {
                bucket.key.metric == Metric::Damage(DamageKind::SkillEquipment)
                    && bucket.key.target == ResolvedTarget::Selected(SelectorKind::Skill, id)
                    && bucket.key.direction == Direction::Outgoing
                    && bucket.key.unit == AggregateUnit::Percent
            })
            .flat_map(|bucket| &bucket.contributions)
            .fold(0.0, |sum, contribution| sum + contribution.value.as_f64())
    };
    let selected = oracle_percent("技能【豔紅魔矢】傷害(裝備段)")?;
    let other = oracle_percent("技能【豔紅魔矢_ATK】傷害(裝備段)")?;
    if other == 0.0 || selected != core_percent(5235) || other != core_percent(5236) {
        return None;
    }
    let a = &actual["damage"]["segments"][0]["steps"][14];
    let b = &expected["damage"]["segments"][0]["steps"][14];
    if a["stage"] != "skill_equipment"
        || b["stage"] != "skill_equipment"
        || a["operation"] != "add_percent"
        || b["operation"] != "add_percent"
    {
        return None;
    }
    for lane in ["max", "min"] {
        let before = a[lane]["before"].as_f64()?;
        if Some(before) != b[lane]["before"].as_f64()
            || a[lane]["bonus"].as_f64()? != selected
            || b[lane]["bonus"].as_f64()? != selected + other
            || a[lane]["after"].as_f64()? != (before * (1.0 + selected / 100.0) + 1e-9).floor()
            || b[lane]["after"].as_f64()?
                != (before * (1.0 + (selected + other) / 100.0) + 1e-9).floor()
        {
            return None;
        }
    }
    Some(json!({
        "selected_id":5235,"other_id":5236,
        "selected_percent":selected,"other_percent":other,"frozen_percent":selected+other
    }))
}

fn classify(e: &ProjectCalculationError) -> String {
    use ro_core::{character::CharacterError as C, combat::CombatError as B};
    match e {
        ProjectCalculationError::UnverifiedEquipment { slots } => {
            format!("unverified_equipment:{slots:?}")
        }
        ProjectCalculationError::Invalid(s) => format!("input:{s}"),
        e @ (ProjectCalculationError::InvalidField(_)
        | ProjectCalculationError::InvalidScenario(_)) => format!("input:{e}"),
        ProjectCalculationError::UnverifiedLegacySkills(skills) => {
            format!("unverified_legacy_skills:{skills:?}")
        }
        ProjectCalculationError::Combat(B::Character(C::Skills(r))) => {
            format!("skill_allocation:{:?}", r.violations)
        }
        ProjectCalculationError::Combat(B::Character(C::Effects(s))) => format!("effects:{s}"),
        ProjectCalculationError::Combat(e) => format!("combat:{e}"),
    }
}
fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data");
    let oracle_path = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("rust/target/reference/real-builds.json"));
    let oracle: Value = serde_json::from_slice(&std::fs::read(oracle_path).unwrap()).unwrap();
    assert_eq!(
        oracle["baseline"],
        "699d06cb35eac5f1b1651f56493b8877d01a3273"
    );
    let cases = oracle["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 55);
    let defense_oracle: Value =
        serde_json::from_str(include_str!("../../../fixtures/real_build_defense.json")).unwrap();
    assert_eq!(defense_oracle["baseline"], oracle["baseline"]);
    let defenses: BTreeMap<_, _> = defense_oracle["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| (row["case"].as_str().unwrap(), &row["expected"]))
        .collect();
    assert_eq!(defenses.len(), 40);

    let roc_oracle: Value =
        serde_json::from_str(include_str!("../../../fixtures/real_build_roc.json")).unwrap();
    assert_eq!(roc_oracle["baseline"], oracle["baseline"]);
    let roc_expected: BTreeMap<_, _> = roc_oracle["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| (row["case"].as_str().unwrap(), &row["expected"]))
        .collect();
    assert_eq!(roc_expected.len(), 40);
    let roc_template = serde_json::from_str(include_str!("../../../../data/default.txt")).unwrap();
    let roc_codes = RocCodes::read(
        include_str!("../../../data/json/roc_job_codes.json"),
        include_bytes!("../../../../data/skillneme.csv"),
    )
    .unwrap();
    let mut roc_count = 0;
    let mut roc_difference_count = 0;

    let rotation_oracle: Value =
        serde_json::from_str(include_str!("../../../fixtures/rotation.json")).unwrap();
    assert_eq!(rotation_oracle["baseline"], oracle["baseline"]);
    let rotations: BTreeMap<_, _> = rotation_oracle["real"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| (row["case"].as_str().unwrap(), row))
        .collect();
    assert_eq!(rotations.len(), 6);

    let runtime = Arc::new(RuntimeCatalog::load_with_embedded_profiles(&data).unwrap());
    let mut host = Persistence::new(Some(
        PersistenceCatalogs::load_embedded_jobs(&data).unwrap(),
    ));
    host.replace_runtime(Some(runtime.clone()));
    if std::env::args_os().nth(2).as_deref() == Some(std::ffi::OsStr::new("--probe")) {
        let indices: Vec<usize> = std::env::args()
            .skip(3)
            .map(|n| n.parse().expect("case number"))
            .collect();
        assert!(!indices.is_empty(), "expected case number(s)");
        for n in indices {
            let c = &cases[n.checked_sub(1).expect("case numbers start at 1")];
            let name = format!("case-{n:03}.json");
            assert_eq!(c["case"], name);
            let session = host
                .open_project(&root.join("rust/fixtures/real_builds").join(&name), None)
                .unwrap();
            let native = host.calculation_snapshot(&session.id).unwrap();
            match project(&runtime, native) {
                Ok(result) if c["outcome"] == "calculated" => {
                    let actual = projection(&result);
                    let expected = oracle_stages(c, &actual);
                    let defense_actual = result
                        .defense
                        .as_ref()
                        .map_or_else(|error| json!({"error":error}), |v| json!(v));
                    println!(
                        "{name}: {:?}; defense: {:?}; diagnostics: {:?}",
                        projection_difference(&actual, &expected),
                        difference(&defense_actual, defenses[name.as_str()], "defense"),
                        result.diagnostics
                    );
                }
                Ok(_) => println!("{name}: Rust calculated, frozen {}", c["outcome"]),
                Err(e) => println!("{name}: {}", classify(&e)),
            }
            host.release(&session.id);
        }
        return;
    }
    let dir = std::env::temp_dir().join(format!("ro-calculation-audit-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut counts = BTreeMap::<&str, usize>::new();
    let mut results = Vec::new();
    let mut comparison_projects = Vec::new();
    let mut rotation_count = 0;

    for (index, c) in cases.iter().enumerate() {
        let n = index + 1;
        let name = format!("case-{n:03}.json");
        assert_eq!(c["case"], name);
        let session = host
            .open_project(&root.join("rust/fixtures/real_builds").join(&name), None)
            .unwrap();
        let first = if session.player_configured {
            Some(project(
                &runtime,
                host.calculation_snapshot(&session.id).unwrap(),
            ))
        } else {
            None
        };
        if let Some(expected) = rotations.get(name.as_str()) {
            let native = host.calculation_snapshot(&session.id).unwrap();
            let before = native.encode().unwrap();
            let spec = &expected["skills"][0];
            let mut cards = vec![RotationCard {
                entry_id: 1,
                skill_id: rotation_fixture::id(&spec["skill_id"]),
                level: spec["level"].as_u64().unwrap() as u16,
                element_override: None,
                enabled: true,
                uses_aspd: true,
                auto_cast_target: None,
                auto_only: false,
                motion_ms: None,
            }];
            let rotation = runtime
                .calculate_project_rotation(
                    native,
                    None,
                    &runtime.skill_rules,
                    &cards,
                    rotation_fixture::options(expected),
                    true,
                )
                .unwrap_or_else(|e| panic!("{name}: rotation {e}"));
            assert_eq!(
                rotation.aspd_ms,
                expected["aspd_ms"].as_u64().unwrap() as u32,
                "{name}"
            );
            rotation_fixture::verify(&rotation.timeline, &expected["expected"], &name);
            assert_eq!(
                projection(&rotation.project),
                projection(first.as_ref().unwrap().as_ref().unwrap()),
                "{name} rotation project"
            );
            if n == 1 {
                // The original main-screen formula belongs to its selected
                // skill, not every rotation card. The actual level and own
                // element must match an independent single-skill project.
                let other_id = rotation_fixture::id(&json!(19));
                cards[0].auto_cast_target = Some(2);
                cards.push(RotationCard {
                    entry_id: 2,
                    skill_id: other_id.clone(),
                    level: 1,
                    element_override: Some(7),
                    enabled: true,
                    uses_aspd: true,
                    auto_cast_target: None,
                    auto_only: true,
                    motion_ms: Some(50),
                });
                let multi = runtime
                    .calculate_project_rotation(
                        native,
                        None,
                        &runtime.skill_rules,
                        &cards,
                        rotation_fixture::options(expected),
                        true,
                    )
                    .unwrap();
                let main = &multi.project.calculation.skills[0];
                assert_eq!(main.damage, rotation.project.calculation.skills[0].damage);
                let mut separate = native.clone();
                separate.details.attack_skill =
                    Some(ro_core::io::project_json::StoredId::Official(19));
                separate.details.attack_level = Some(1);
                separate.details.formula_override = None;
                separate
                    .combat
                    .insert("attack_element_auto".into(), json!(false));
                separate.combat.insert("attack_element".into(), json!(7));
                let standalone = runtime
                    .calculate_project(&separate, None, &runtime.skill_rules, true)
                    .unwrap();
                let auto = &multi.project.calculation.skills[1];
                assert_eq!(auto.damage, standalone.calculation.skills[0].damage);
                assert_eq!(
                    auto.timing.as_ref().unwrap(),
                    standalone.calculation.skills[0].timing.as_ref().unwrap()
                );
                assert_eq!(auto.inputs.attack_element, 7);
                assert_eq!(
                    multi.project.calculation.character.effects.character,
                    rotation.project.calculation.character.effects.character
                );
                assert!(multi
                    .timeline
                    .events
                    .iter()
                    .any(|event| event.entry_id == 2 && event.triggered_by_entry == Some(1)));
                // Status-only is a valid selection; no fake skill row.
                let status = runtime
                    .calculate_project_with_skills(native, None, &runtime.skill_rules, &[], true)
                    .unwrap();
                assert!(status.calculation.skills.is_empty());
                assert_eq!(
                    runtime.roc_projection(&status, 0),
                    Err(RocProjectionError::MissingSkill(0))
                );
                assert_eq!(
                    runtime.roc_projection(&multi.project, 2),
                    Err(RocProjectionError::MissingSkill(2))
                );
                assert_eq!(
                    status.calculation.character.status,
                    multi.project.calculation.character.status
                );
                let explicit = runtime
                    .calculate_project_with_skills(
                        native,
                        None,
                        &runtime.skill_rules,
                        &[ProjectSkillSelection {
                            id: other_id,
                            level: 1,
                            element_override: Some(7),
                        }],
                        true,
                    )
                    .unwrap();
                assert_eq!(explicit.calculation.skills[0].damage, auto.damage);
                assert_eq!(
                    runtime.roc_projection(&multi.project, 1),
                    runtime.roc_projection(&explicit, 0)
                );
                cards[0].enabled = false;
                cards[1].enabled = false;
                assert!(matches!(
                    runtime.calculate_project_rotation(
                        native,
                        None,
                        &runtime.skill_rules,
                        &cards,
                        rotation_fixture::options(expected),
                        false
                    ),
                    Err(
                        ro_core::io::adapters::project_calculation::ProjectRotationError::Rotation(
                            RotationError::NoActiveCards
                        )
                    )
                ));
            }
            assert_eq!(
                before,
                native.encode().unwrap(),
                "{name} rotation mutated project"
            );
            rotation_count += 1;
        }
        if matches!(n, 1 | 3) {
            comparison_projects.push((n, host.calculation_snapshot(&session.id).unwrap().clone()));
        }
        if let Some(original) = &first {
            let live = host.calculate_draft(
                Some(&session.id),
                &session.draft,
                None,
                &runtime.skill_rules,
                true,
            );
            match (original, live) {
                (Ok(a), Ok(b)) => {
                    assert_eq!(projection(a), projection(&b), "case-{n:03} live draft");
                    assert_eq!(a.diagnostics, b.diagnostics);
                    assert_eq!(a.defense, b.defense, "case-{n:03} live draft defense");
                }
                (Err(a), Err(b)) => {
                    assert_eq!(classify(a), classify(&b), "case-{n:03} live rejection")
                }
                _ => panic!("case-{n:03}: live draft changed calculability"),
            }
        }
        if n == 22 {
            // A successful real fixture: change only a damage control in
            // memory, then compare with the identical explicitly saved draft.
            let original = host
                .calculation_snapshot(&session.id)
                .unwrap()
                .encode()
                .unwrap();
            let mut edited = session.draft.clone();
            let key = "damage_multiplier_percent";
            let percent = if edited.combat_settings.get(key) == Some(&json!(50)) {
                100
            } else {
                50
            };
            edited.combat_settings.insert(key.into(), json!(percent));
            let live = host
                .calculate_draft(Some(&session.id), &edited, None, &runtime.skill_rules, true)
                .unwrap();
            assert_ne!(
                projection(&live),
                projection(first.as_ref().unwrap().as_ref().unwrap())
            );
            assert_eq!(
                original,
                host.calculation_snapshot(&session.id)
                    .unwrap()
                    .encode()
                    .unwrap()
            );
            let saved_edit = host
                .save_project(&dir.join("edited.json"), Some(&session.id), &edited, None)
                .unwrap();
            let saved_result =
                project(&runtime, host.calculation_snapshot(&saved_edit.id).unwrap()).unwrap();
            assert_eq!(projection(&live), projection(&saved_result));
            host.release(&saved_edit.id);
        }
        let dst = dir.join("converted.json");
        let saved = host
            .save_project(&dst, Some(&session.id), &session.draft, None)
            .unwrap();
        let reopened = host.open_project(&dst, None).unwrap();
        assert_eq!(session.player_configured, reopened.player_configured);
        let mut verified_grants = Vec::new();
        let mut report = match first {
            None => {
                assert_eq!(c["outcome"], "no_damage");
                json!({"state":"blank"})
            }
            Some(first) => {
                let second = project(&runtime, host.calculation_snapshot(&reopened.id).unwrap());
                match (first, second) {
                    (Ok(a), Ok(b)) => {
                        let actual = projection(&a);
                        assert_eq!(actual, projection(&b), "case-{n:03} roundtrip calculation");
                        assert_eq!(
                            a.diagnostics, b.diagnostics,
                            "case-{n:03} roundtrip diagnostics"
                        );
                        assert_eq!(a.target_source, b.target_source);
                        assert_eq!(a.issues(), b.issues());
                        assert_eq!(
                            a.complete(),
                            !a.issues().iter().any(|issue| issue.blocks_completion())
                        );
                        assert_eq!(a.defense, b.defense, "case-{n:03} roundtrip defense");

                        verified_grants.extend(a.diagnostics.iter().filter_map(|diagnostic| {
                            match diagnostic {
                                ProjectDiagnostic::LegacySkillGrant {
                                    id,
                                    reported,
                                    granted,
                                } => Some(json!({
                                    "id": id, "reported": reported, "granted": granted
                                })),
                                _ => None,
                            }
                        }));
                        let ac = &a.calculation.character;
                        let bc = &b.calculation.character;
                        assert_eq!(
                            ac.effects.character, bc.effects.character,
                            "case-{n:03} equipment/prepass"
                        );
                        assert_eq!(ac.effects.buffs, bc.effects.buffs, "case-{n:03} buffs");
                        assert_eq!(
                            ac.effects.auxiliary, bc.effects.auxiliary,
                            "case-{n:03} auxiliary"
                        );
                        assert_eq!(
                            ac.enabled_skills, bc.enabled_skills,
                            "case-{n:03} enabled skills"
                        );
                        assert_eq!(ac.used_skills, bc.used_skills, "case-{n:03} used skills");
                        let mut report = if c["outcome"] == "slot_rejected" {
                            json!({"state":"frozen_slot_rejected","complete":a.complete()})
                        } else {
                            let expected = oracle_stages(c, &actual);
                            let diff = projection_difference(&actual, &expected);
                            if let Some(diff) = diff {
                                let mut report = json!({"state":"difference","first":diff,"complete":a.complete()});
                                if let Some(evidence) =
                                    crimson_arrow_collision(c, &actual, &expected, &a, &diff)
                                {
                                    report["legacy_name_collision"] = evidence;
                                }
                                report
                            } else if a.complete() {
                                json!({"state":"match"})
                            } else {
                                json!({"state":"partial_match"})
                            }
                        };
                        if let Some(expected_defense) = defenses.get(name.as_str()) {
                            let actual_defense = a
                                .defense
                                .as_ref()
                                .map_or_else(|err| json!({"error":err}), |v| json!(v));
                            if let Some(diff) =
                                difference(&actual_defense, expected_defense, "defense")
                            {
                                if report["state"] == "match" || report["state"] == "partial_match"
                                {
                                    report["state"] = json!("difference");
                                    report["first"] = json!(diff);
                                    report["complete"] = json!(a.complete());
                                }
                                report["defense_first"] = json!(diff);
                            }
                        }
                        if !a.complete() {
                            assert_eq!(
                                runtime.roc_projection(&a, 0),
                                Err(RocProjectionError::IncompleteProject)
                            );
                        }
                        if let Some(expected_roc) = roc_expected.get(name.as_str()) {
                            let input = runtime
                                .roc_projection(&a, 0)
                                .unwrap_or_else(|e| panic!("{name} ROC projection: {e}"));
                            assert_eq!(
                                input,
                                runtime.roc_projection(&b, 0).unwrap(),
                                "{name} ROC roundtrip"
                            );
                            let mapped =
                                roc::map_template(&roc_template, &input, &roc_codes).unwrap();
                            assert_eq!(
                                roc::export(&roc_template, &input, &roc_codes).unwrap(),
                                roc::encode_roc(&mapped).unwrap()
                            );
                            let diff = difference(&Value::Object(mapped), expected_roc, "roc");
                            if let Some(diff) = diff {
                                report["roc_first"] = json!(diff);
                                roc_difference_count += 1;
                            }
                            roc_count += 1;
                        }
                        // Preserve exactly why otherwise-equal projections are
                        // incomplete. Item names are intentionally not used.
                        let native = host.calculation_snapshot(&session.id).unwrap();
                        let incomplete: Vec<_> = a.diagnostics.iter().filter_map(|d| match d {
                            ProjectDiagnostic::MissingLegacyProgram { slot, socket, item } => {
                                Some(json!({"kind":"missing_legacy_program","slot":slot,"socket":socket,"item_id":item}))
                            }
                            ProjectDiagnostic::DormantAttachment { slot, socket, requires_review: true } => {
                                let source = native.details.dormant_attachments.iter().find(|x| x.slot == *slot && x.socket == *socket).expect("dormant source");
                                Some(json!({"kind":"unverified_attachment","slot":slot,"socket":socket,"item":source.item,"candidates":source.candidates,"host":source.intended_host,"reason":source.reason}))
                            }
                            ProjectDiagnostic::EffectDiagnostics { count } => {
                                Some(json!({"kind":"effect_diagnostics","count":count}))
                            }
                            _ => None,
                        }).collect();
                        assert_eq!(
                            a.complete(),
                            incomplete.is_empty(),
                            "case-{n:03} completeness diagnostic"
                        );
                        if !incomplete.is_empty() {
                            report["incomplete_reasons"] = json!(incomplete);
                        }
                        let visual: Vec<_> = a.diagnostics.iter().filter_map(|d| match d {
                            ProjectDiagnostic::VisualOnlyAttachment { slot, socket, item, legacy_confirmed } =>
                                Some(json!({"slot":slot,"socket":socket,"item_id":item,"legacy_confirmed":legacy_confirmed})),
                            _ => None,
                        }).collect();
                        if !visual.is_empty() {
                            report["visual_only_attachments"] = json!(visual);
                        }
                        let external: Vec<_> = a
                            .diagnostics
                            .iter()
                            .filter_map(|d| match d {
                                ProjectDiagnostic::ExternalSkillObservation {
                                    id,
                                    reported,
                                    kind,
                                } => Some(json!({"id":id,"reported":reported,"kind":kind})),
                                _ => None,
                            })
                            .collect();
                        if !external.is_empty() {
                            report["external_skill_observations"] = json!(external);
                        }
                        let zero: Vec<_> = a
                            .diagnostics
                            .iter()
                            .filter_map(|d| match d {
                                ProjectDiagnostic::LegacyZeroSkillObservation { id } => Some(*id),
                                _ => None,
                            })
                            .collect();
                        if !zero.is_empty() {
                            report["legacy_zero_skill_observations"] = json!(zero);
                        }
                        let inactive: Vec<_> = a.diagnostics.iter().filter_map(|d| match d {
                            ProjectDiagnostic::InactiveLegacyProjectile { slot, item, right_weapon } =>
                                Some(json!({"slot":slot,"item_id":item,"right_weapon_id":right_weapon})),
                            _ => None,
                        }).collect();
                        if !inactive.is_empty() {
                            report["inactive_legacy_projectiles"] = json!(inactive);
                            // Prove that preserving the old projectile row does
                            // not inject a single numerical effect or weapon input.
                            let mut removed = native.clone();
                            removed
                                .details
                                .unverified_equipment
                                .retain(|e| e.slot != 110);
                            let without = project(&runtime, &removed).unwrap();
                            assert_eq!(actual, projection(&without));
                            assert_eq!(
                                ac.effects.character,
                                without.calculation.character.effects.character
                            );
                            // Changing the exact recorded tuple cannot inherit
                            // the owner-reviewed exception.
                            let mut changed = native.clone();
                            let ammo = changed
                                .details
                                .unverified_equipment
                                .iter_mut()
                                .find(|e| e.slot == 110)
                                .unwrap();
                            ammo.note = "AddExtParam(0, 41, 100)".into();
                            assert!(matches!(
                                project(&runtime, &changed),
                                Err(ProjectCalculationError::UnverifiedEquipment { .. })
                            ));
                        }
                        report
                    }
                    (Err(a), Err(b)) => {
                        let reason = classify(&a);
                        assert_eq!(reason, classify(&b), "case-{n:03} roundtrip rejection");
                        json!({"state":"blocked","reason":reason})
                    }
                    _ => panic!("case-{n:03}: roundtrip changed calculability"),
                }
            }
        };
        if !verified_grants.is_empty() {
            report["verified_legacy_grants"] = json!(verified_grants);
        }
        let state = report["state"].as_str().unwrap();
        *counts
            .entry(match state {
                "blank" => "blank",
                "match" => "match",
                "partial_match" => "partial_match",
                "difference" => "difference",
                "blocked" => "blocked",
                "frozen_slot_rejected" => "frozen_slot_rejected",
                _ => unreachable!(),
            })
            .or_default() += 1;
        println!("case-{n:03}: {report}");
        results.push(json!({"case":name,"frozen":c["outcome"],"report":report}));
        host.release(&session.id);
        host.release(&saved.id);
        host.release(&reopened.id);
    }
    assert_eq!(rotation_count, rotations.len());
    // Compare independent real snapshots with the baseline on the right;
    // the rejected column may not poison the valid columns or become zero.
    assert_eq!(comparison_projects.len(), 2);
    let mut rejected = comparison_projects[0].1.clone();
    rejected.region = "unsupported".into();
    let candidates = [
        ComparisonCandidate {
            entry_id: 1,
            project: &comparison_projects[0].1,
            target: None,
        },
        ComparisonCandidate {
            entry_id: 3,
            project: &comparison_projects[1].1,
            target: None,
        },
        ComparisonCandidate {
            entry_id: 99,
            project: &rejected,
            target: None,
        },
    ];
    let comparison = runtime
        .compare_projects(&candidates, 3, &runtime.skill_rules, None, true)
        .unwrap();
    assert_eq!(comparison.baseline_entry, 3);
    assert!(comparison.columns[1].delta.is_none());
    assert!(comparison.columns[2].result.is_err() && comparison.columns[2].delta.is_none());
    let delta = comparison.columns[0].delta.as_ref().unwrap();
    let a = cases[0]["damage"]["total_damage"].as_i64().unwrap();
    let b = cases[2]["damage"]["total_damage"].as_i64().unwrap();
    assert_eq!(
        delta.damage[0].maximum.absolute.integer(),
        Some(i128::from(a) - i128::from(b))
    );
    assert_eq!(
        delta.damage[0].maximum.relative_percent,
        Some((i128::from(a) - i128::from(b)) as f64 / b as f64 * 100.0)
    );
    let left = &comparison.columns[1]
        .result
        .as_ref()
        .unwrap()
        .calculation
        .skills[0];
    let right = &comparison.columns[0]
        .result
        .as_ref()
        .unwrap()
        .calculation
        .skills[0];
    let damage = &delta.damage[0];
    assert_eq!(damage.baseline_skill, left.id);
    assert_eq!(damage.current_skill, right.id);
    assert_eq!(
        damage.minimum.absolute.integer(),
        Some(i128::from(right.damage.total_damage_min) - i128::from(left.damage.total_damage_min))
    );
    assert_eq!(damage.totals.baseline.minimum, left.damage.total_damage_min);
    assert_eq!(damage.totals.current.maximum, right.damage.total_damage);
    for row in &damage.segments {
        match (row.baseline, row.current, row.per_hit) {
            (Some(a), Some(b), Some(d)) => assert_eq!(
                d.maximum.absolute.integer(),
                Some(i128::from(b.per_hit.maximum) - i128::from(a.per_hit.maximum))
            ),
            (None, Some(_), None) | (Some(_), None, None) => {}
            _ => panic!("invalid segment alignment"),
        }
        for step in &row.stages {
            assert_eq!(
                step.maximum.is_some(),
                step.baseline.is_some() && step.current.is_some()
            );
        }
    }
    for (column, index) in comparison.columns.iter().zip([0, 2]) {
        let actual = projection(column.result.as_ref().unwrap());
        assert_eq!(
            projection_difference(&actual, &oracle_stages(&cases[index], &actual)),
            None
        );
    }
    assert!(comparison
        .equipment
        .iter()
        .any(|r| r.differs[0] == Some(true)));
    for row in &comparison.equipment {
        assert_eq!(row.differs[0], Some(row.values[0] != row.values[1]));
        assert!(row.differs[1].is_none() && row.differs[2].is_none() && row.values[2].is_none());
    }
    assert!(comparison.effects.iter().any(|r| r.deltas[0].is_some()));
    for row in &comparison.effects {
        assert!(row.deltas[1].is_none() && row.deltas[2].is_none() && row.values[2].is_none());
        if let Some(delta) = row.deltas[0] {
            assert_eq!(
                delta.absolute,
                ro_core::core::calculation::comparison::DeltaAmount::Decimal(
                    row.exact_deltas[0].unwrap().as_f64()
                )
            );
            assert_eq!(delta.relative_percent, None);
            assert_eq!(
                row.exact_deltas[0],
                row.values[0]
                    .unwrap()
                    .checked_sub(row.values[1].unwrap())
                    .ok()
            );
        }
    }
    assert_eq!(
        runtime
            .compare_projects(&candidates, 999, &runtime.skill_rules, None, false)
            .unwrap_err(),
        ComparisonError::MissingBaseline(999)
    );
    let sync = [ProjectSkillSelection {
        id: rotation_fixture::id(&json!(19)),
        level: 1,
        element_override: Some(7),
    }];
    let synchronized = runtime
        .compare_projects(
            &candidates[..2],
            3,
            &runtime.skill_rules,
            Some(&sync),
            false,
        )
        .unwrap();
    let one = synchronized.columns[0].result.as_ref().unwrap();
    let two = synchronized.columns[1].result.as_ref().unwrap();
    assert_ne!(
        one.job_id, two.job_id,
        "cross-occupation comparison fixture"
    );
    let sync_delta = &synchronized.columns[0].delta.as_ref().unwrap().damage[0];
    assert_eq!(sync_delta.current_skill, sync[0].id);
    assert_eq!(sync_delta.baseline_skill, sync[0].id);
    assert_eq!(
        sync_delta.maximum.absolute.integer(),
        Some(
            i128::from(one.calculation.skills[0].damage.total_damage)
                - i128::from(two.calculation.skills[0].damage.total_damage)
        )
    );
    let dto = serde_json::to_value(&synchronized.columns[0].delta.as_ref().unwrap()).unwrap();
    assert_eq!(dto["damage"][0]["baseline_skill"], "19");
    assert!(dto["damage"][0]["maximum"]["absolute"].is_string());
    assert_eq!(roc_count, roc_expected.len());
    println!("ROC: {roc_count} real exports checked; {roc_difference_count} first differences");
    println!("rotation real fixtures={rotation_count}; comparison fixtures=2 + rejected column");
    std::fs::remove_dir_all(dir).unwrap();
    println!("summary={counts:?}");
    let mut args = std::env::args_os().skip(2);
    if let Some(mode) = args.next() {
        let path = args.next().expect("audit report path");
        assert!(args.next().is_none(), "extra audit arguments");
        if mode == "--record" {
            std::fs::write(path, serde_json::to_vec_pretty(&results).unwrap()).unwrap();
        } else if mode == "--check" {
            // This ledger describes outstanding gaps, NOT Python expected
            // values. Every case above was recomputed against the oracle.
            let previous: Vec<Value> =
                serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            assert_eq!(previous.len(), results.len());
            for (actual, recorded) in results.iter().zip(&previous) {
                assert_eq!(actual, recorded, "calculation coverage changed; investigate and update gap ledger only after review");
            }
        } else {
            panic!("expected --record or --check");
        }
    }
}
