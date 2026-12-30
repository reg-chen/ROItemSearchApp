use ro_core::core::io::runtime_catalog::RuntimeCatalog;
use ro_host_core::{
    analysis,
    calculation_projection::CalculationView,
    persistence::{Persistence, PersistenceCatalogs},
};
use serde_json::{json, Value};
use std::{path::Path, sync::Arc};

#[test]
fn native_comparison_rotation_use_preserved_sources_and_core() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data");
    let runtime = Arc::new(RuntimeCatalog::load_with_embedded_profiles(&data).unwrap());
    let mut host = Persistence::new(Some(
        PersistenceCatalogs::load_embedded_jobs(&data).unwrap(),
    ));
    host.replace_runtime(Some(runtime.clone()));
    let fixtures = root.join("rust/fixtures/real_builds");
    let a = host
        .open_project(&fixtures.join("case-001.json"), None)
        .unwrap();
    let b = host
        .open_project(&fixtures.join("case-003.json"), None)
        .unwrap();
    let a_before = host.calculation_snapshot(&a.id).unwrap().encode().unwrap();
    let before = host
        .calculate_draft(Some(&a.id), &a.draft, None, &runtime.skill_rules, false)
        .unwrap();
    let request = |filter| {
        serde_json::from_value(json!({"entries":[
        {"entryId":1,"source":{"nativeId":a.id,"draft":a.draft}},
        {"entryId":2,"source":{"nativeId":b.id,"draft":b.draft}},
        {"entryId":3,"source":{"nativeId":"missing","draft":b.draft}}
    ],"baseline":2,"baselineMonster":filter}))
        .unwrap()
    };
    let comparison = analysis::compare(&host, &runtime.skill_rules, request(false)).unwrap();
    let filtered = analysis::compare(&host, &runtime.skill_rules, request(true)).unwrap();
    assert_eq!(
        comparison["columns"], filtered["columns"],
        "display filter changes calculation"
    );
    let a_result = &comparison["columns"][0];
    assert_eq!(comparison["schemaVersion"], 2);
    let pair = &a_result["delta"]["damage"][0];
    assert_eq!(pair["selection_index"], 0);
    assert_eq!(pair["current_skill"], a_result["skills"][0]["skillId"]);
    assert_eq!(pair["current_level"], a_result["skills"][0]["level"]);
    assert_eq!(
        pair["totals"]["current"]["maximum"],
        a_result["skills"][0]["maximum"]
    );
    assert_eq!(
        pair["totals"]["baseline"]["maximum"],
        comparison["columns"][1]["skills"][0]["maximum"]
    );
    let exact = |value: &Value| value.as_str().unwrap().parse::<i128>().unwrap();
    assert_eq!(
        exact(&pair["maximum"]["absolute"]),
        exact(&pair["totals"]["current"]["maximum"])
            - exact(&pair["totals"]["baseline"]["maximum"])
    );
    assert_eq!(pair["maximum"]["relative_status"], "available");
    assert!(pair["attack"]["current"]["matkf"].is_string());
    assert!(pair["segments"][0]["current"]["per_hit"]["maximum"].is_string());
    assert!(pair["segments"][0]["current"]["input"]["skill_special_atk"].is_string());
    let live = serde_json::to_value(CalculationView::from_project(
        &before,
        None,
        &runtime,
        &runtime.skill_rules,
    ))
    .unwrap();
    let live_input = &live["damage"]["segments"][0]["input"];
    assert_eq!(live_input, &pair["segments"][0]["current"]["input"]);
    assert_eq!(
        live["damage"]["attack"]["matkf"],
        pair["attack"]["current"]["matkf"]
    );
    assert_eq!(
        live["damage"]["attack"]["front_atk"],
        pair["attack"]["current"]["front_atk"]
    );
    // All wide integer fields in the comparison AttackBase, including
    // nested refinements, are exact while the remaining raw keys/values
    // retain the original Core representation.
    let mut expected_attack = serde_json::to_value(before.calculation.skills[0].attack).unwrap();
    for pointer in [
        "/refine_weapon_min",
        "/refine_weapon_max",
        "/special_atk_min",
        "/special_atk_max",
        "/investigate",
        "/natk",
        "/fatk",
        "/front_atk",
        "/effective_cri",
        "/matkf",
        "/magic_min",
        "/magic_max",
        "/right_refine/trait_attack",
        "/right_refine/variance",
        "/right_refine/variance_min",
        "/left_refine/trait_attack",
        "/left_refine/variance",
        "/left_refine/variance_min",
    ] {
        let value = expected_attack.pointer_mut(pointer).unwrap();
        *value = json!(value.as_i64().unwrap().to_string());
    }
    assert_eq!(pair["attack"]["current"], expected_attack);
    assert!(!pair["segments"][0]["stages"].as_array().unwrap().is_empty());
    assert_eq!(
        comparison["columns"][2]["issues"][0]["code"],
        "comparison_source_unavailable"
    );
    assert_eq!(
        comparison["columns"][2]["blockingIssues"][0]["location"]["entry_id"],
        3
    );
    let effect_rows = comparison["effects"].as_array().unwrap();
    assert!(effect_rows
        .iter()
        .any(|row| row["exactDeltas"][0]["numerator"].is_string()));
    for effect in effect_rows {
        assert!(
            effect.get("deltas").is_none(),
            "lossy effect delta must not cross the host boundary"
        );
        assert!(
            effect["exactDeltas"][1].is_null(),
            "baseline must have no delta"
        );
        assert!(
            effect["exactDeltas"][2].is_null(),
            "rejected column has no delta"
        );
        assert!(effect["key"].is_object());
    }

    assert_eq!(
        a_result["skills"][0]["maximum"],
        before.calculation.skills[0].damage.total_damage.to_string()
    );
    assert!(
        comparison["columns"][1]["delta"].is_null(),
        "baseline must have no delta"
    );
    assert!(
        comparison["columns"][2]["error"].is_string(),
        "invalid column must remain explicit"
    );
    // These four source-verified costume visual effects do not have damage
    // programs. A different character's equipment remains a usable comparison.
    let cosmetic = host
        .open_project(&fixtures.join("case-008.json"), None)
        .unwrap();
    let comparison = analysis::compare(
        &host,
        &runtime.skill_rules,
        serde_json::from_value(json!({"entries":[
            {"entryId":1,"source":{"nativeId":a.id,"draft":a.draft}},
            {"entryId":2,"source":{"nativeId":cosmetic.id,"draft":cosmetic.draft}}
        ],"baseline":1,"baselineMonster":false}))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(comparison["columns"][1]["complete"], true);
    assert_eq!(comparison["columns"][1]["blockingDiagnostics"], json!([]));
    assert_eq!(comparison["columns"][1]["blockingIssues"], json!([]));
    assert!(comparison["columns"][1]["issues"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["code"] == "visual_only_attachment" && d["impact"] == "none"));

    let diagnostics = comparison["columns"][1]["diagnostics"].as_array().unwrap();
    for item in [29727, 29160, 313724, 314171] {
        assert!(diagnostics.iter().any(|d| d.as_str().is_some_and(|s| s
            .contains("VisualOnlyAttachment")
            && s.contains(&format!("item: {item}")))));
    }
    let oracle: Value =
        serde_json::from_str(include_str!("../../../fixtures/rotation.json")).unwrap();
    let case = &oracle["real"][0];
    let session = host
        .open_project(&fixtures.join(case["case"].as_str().unwrap()), None)
        .unwrap();
    let skill = &case["skills"][0];
    let skill_id = skill["skill_id"]
        .as_u64()
        .map(|v| v.to_string())
        .or_else(|| skill["skill_id"].as_str().map(str::to_owned))
        .unwrap();
    let rotation_request=serde_json::from_value(json!({"source":{"nativeId":session.id,"draft":session.draft},
        "cards":[{"entryId":1,"skillId":skill_id,"level":skill["level"],"elementOverride":null,"autoCastTarget":null,"autoOnly":false,"motionMs":null}],
        "durationMs":10000,"mode":"priority"})).unwrap();
    let timeline = analysis::rotation(&host, &runtime.skill_rules, rotation_request).unwrap();
    assert_eq!(timeline["cards"][0]["entryId"], 1);
    assert!(timeline["cards"][0]["appliedElement"].is_number());
    let temp = std::env::temp_dir().join(format!(
        "ro-rotation-test-overlay-{}.json",
        std::process::id()
    ));
    let store = ro_host_core::skill_store::SkillStore::load(&data, temp).unwrap();
    let picker = analysis::rotation_catalog(&runtime, &store, session.draft.job_id);
    let rows = picker.as_array().unwrap();
    assert!(rows.iter().any(|r| r["id"] == skill_id
        && r["name"].as_str().is_some_and(|n| !n.starts_with('#'))
        && r["attack"] == true));
    assert!(rows
        .iter()
        .any(|r| r["attack"] == false && r["formulaAvailable"] == false));
    assert!(rows
        .iter()
        .any(|r| r["id"] == "5460" && r["name"].as_str().is_some_and(|n| !n.starts_with('#'))));

    assert_eq!(timeline["durationMs"], 10000);
    assert!(!timeline["events"].as_array().unwrap().is_empty());
    assert!(timeline["totalDamage"].as_f64().unwrap() > 0.0);
    assert_eq!(
        host.calculation_snapshot(&a.id).unwrap().encode().unwrap(),
        a_before,
        "comparison mutates snapshot"
    );
}
