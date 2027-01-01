use ro_core::{
    rotation::{RotationMode, RotationOptions, RotationResult, RotationSkill},
    Id, SkillId,
};
use serde_json::{json, Value};
use std::num::NonZeroU32;

pub fn id(value: &Value) -> SkillId {
    SkillId(Id::Official(
        NonZeroU32::new(value.as_u64().unwrap() as u32).unwrap(),
    ))
}
pub fn options(v: &Value) -> RotationOptions {
    RotationOptions {
        duration_ms: v["duration_ms"].as_u64().unwrap() as u32,
        mode: match v["mode"].as_str().unwrap() {
            "fixed" => RotationMode::Fixed,
            "priority" => RotationMode::Priority,
            "optimal" => RotationMode::Optimal,
            _ => panic!("mode"),
        },
        max_events: v["max_events"].as_u64().unwrap_or(20_000) as usize,
    }
}
#[allow(dead_code)]
pub fn specs(v: &Value) -> Vec<RotationSkill> {
    v["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            let n = |key: &str| s[key].as_u64().unwrap() as u32;
            RotationSkill {
                entry_id: s["entry_id"].as_u64().unwrap(),
                skill_id: id(&s["skill_id"]),
                level: n("level") as u16,
                cast_ms: n("cast_ms"),
                gcd_ms: n("gcd_ms"),
                cooldown_ms: n("cooldown_ms"),
                damage: s["damage"].as_f64().unwrap(),
                min_damage: s["min_damage"].as_f64().unwrap(),
                enabled: s["enabled"].as_bool().unwrap_or(true),
                uses_aspd: s["uses_aspd"].as_bool().unwrap_or(true),
                auto_cast_target: s["auto_cast_target"].as_u64(),
                auto_only: s["auto_only"].as_bool().unwrap_or(false),
                motion_ms: s["motion_ms"].as_u64().map(|n| n as u32),
            }
        })
        .collect()
}

fn official(id: &SkillId) -> u32 {
    match id.0 {
        Id::Official(i) => i.get(),
        Id::Custom(_) => panic!("frozen ID"),
    }
}
pub fn verify(result: &RotationResult, expected: &Value, name: &str) {
    let actual = json!({
        "duration_ms":result.duration_ms,
        "mode":match result.mode {RotationMode::Fixed=>"fixed",RotationMode::Priority=>"priority",RotationMode::Optimal=>"optimal"},
        "events":result.events.iter().map(|e| json!({
            "skill_id":official(&e.skill_id), "name":official(&e.skill_id).to_string(), "level":e.level,
            "start_ms":e.start_ms,"cast_end_ms":e.cast_end_ms,"gcd_end_ms":e.gcd_end_ms,
            "cooldown_end_ms":e.cooldown_end_ms,"aspd_end_ms":e.aspd_end_ms,
            "damage":e.damage,"min_damage":e.min_damage,"triggered_by":e.triggered_by.as_ref().map(official),
            "motion_ms":e.motion_ms,
        })).collect::<Vec<_>>(),
        "by_skill":result.by_skill.iter().map(|s| json!({
            "skill_id":official(&s.skill_id),"name":official(&s.skill_id).to_string(),"level":s.level,
            "count":s.count,"damage_per_cast":s.damage_per_cast,"min_damage_per_cast":s.min_damage_per_cast,
            "total_damage":s.total_damage,"min_total_damage":s.min_total_damage,"share_percent":s.share_percent,
            "manual_count":s.manual_count,"auto_count":s.auto_count,
        })).collect::<Vec<_>>(),
        "total_damage":result.total_damage,"min_total_damage":result.min_total_damage,
        "dps":result.dps,"optimality_proven":result.optimality_proven,
    });
    fn check(a: &Value, b: &Value, path: &str) {
        if let (Some(a), Some(b)) = (a.as_f64(), b.as_f64()) {
            if [
                "share_percent",
                "dps",
                "damage_per_cast",
                "min_damage_per_cast",
            ]
            .iter()
            .any(|suffix| path.ends_with(suffix))
            {
                assert!(
                    (a - b).abs() <= 1e-10_f64.max(b.abs() * 1e-14),
                    "{path}: {a} != {b}"
                );
            } else {
                assert_eq!(a, b, "{path}");
            }
        } else if let (Some(a), Some(b)) = (a.as_array(), b.as_array()) {
            assert_eq!(a.len(), b.len(), "{path}");
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                check(x, y, &format!("{path}[{i}]"));
            }
        } else if let (Some(a), Some(b)) = (a.as_object(), b.as_object()) {
            assert_eq!(a.len(), b.len(), "{path}");
            for (k, v) in b {
                check(&a[k], v, &format!("{path}.{k}"));
            }
        } else {
            assert_eq!(a, b, "{path}");
        }
    }
    check(&actual, expected, name);
}
