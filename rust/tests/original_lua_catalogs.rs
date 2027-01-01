use ro_core::core::io::custom_catalogs::{original_attack_triggers, original_skill_triggers};
use ro_core::skills::SkillIndex;
use ro_core::trigger_rules::{AttackTriggerCatalog, SkillTriggerCatalog};
use serde_json::{json, Value};

const BUFF_ID: &str = "custom:30e490f107c251859a97a9502c6f79d0";

#[test]
fn original_skill_binding_prefers_stable_id_over_chinese_legacy_key() {
    let index = SkillIndex::read(include_bytes!("../../data/skillneme.csv")).unwrap();
    let buffs = json!({"entries":[{"id":BUFF_ID,"legacy_label":"怒爆"}],"custom_entries":[]});
    // Historical label-only syntax still resolves by exact label, only at IO.
    let legacy = original_skill_triggers(
        r#"Bindings = {["怒爆"]={"SM_MAGNUM"}} Triggers = {}"#,
        &index,
        &buffs,
    )
    .unwrap();
    let stable = format!(
        r#"Bindings = {{["怒爆"]={{"UNKNOWN_CODE"}}, ["{BUFF_ID}"]={{"SM_MAGNUM"}}}} Triggers = {{}}"#
    );
    assert_eq!(
        original_skill_triggers(&stable, &index, &buffs).unwrap(),
        legacy
    );
    let stable_first = format!(
        r#"Bindings = {{["{BUFF_ID}"]={{"SM_MAGNUM"}}, ["怒爆"]={{"UNKNOWN_CODE"}}}} Triggers = {{}}"#
    );
    assert_eq!(
        original_skill_triggers(&stable_first, &index, &buffs).unwrap(),
        legacy
    );
    assert!(SkillTriggerCatalog::read(&serde_json::to_vec(&legacy).unwrap()).is_ok());
    for invalid in [
        r#"Bindings = {["custom:11111111111111111111111111111111"]={"SM_MAGNUM"}, ["怒爆"]={"SM_MAGNUM"}} Triggers = {}"#,
        r#"Bindings = {["怒爆"]={"UNKNOWN_CODE"}} Triggers = {}"#,
        r#"Bindings = {["Unknown"]={"SM_MAGNUM"}} Triggers = {}"#,
    ] {
        assert!(original_skill_triggers(invalid, &index, &buffs).is_err());
    }
    let ambiguous = json!({"entries":[{"id":BUFF_ID,"legacy_label":"怒爆"},
        {"id":"custom:11111111111111111111111111111111","legacy_label":"怒爆"}]});
    assert!(original_skill_triggers(
        r#"Bindings = {["怒爆"]={"SM_MAGNUM"}} Triggers = {}"#,
        &index,
        &ambiguous
    )
    .is_err());
}

#[test]
fn original_attack_lua_requires_id_and_keeps_explicit_groups() {
    let source = r#"UserAttackTriggers = {
        [1] = {Name="item", Kind="equipment",
            {Attack="", Transform="", ChancePct=nil, Seconds=10,
             Source="顯示用名稱", Requires="2+3|4",
             RuleId="custom:11111111111111111111111111111111",
             OnTrigger = function()
               if GetRefineLevel(GetLocation()) >= 9 then
                 AddExtParam(0, 41, 200)
               end
             end },
        },
    }"#;
    let normalized = original_attack_triggers(source).unwrap();
    let rule = &normalized["items"][0]["rules"][0];
    assert_eq!(rule["requires_any_of"], json!([[2, 3], [4]]));
    assert_eq!(rule["requirement_source"], "explicit");
    assert_eq!(rule["effect_lines"].as_array().unwrap().len(), 3);
    assert!(AttackTriggerCatalog::read(&serde_json::to_vec(&normalized).unwrap()).is_ok());
    // Lua permits eliding a final table separator; whitespace around the
    // function terminator is unrelated to effect semantics.
    for closing in ["end},", "end }", "end} ;"] {
        let variant = source.replace("end },", closing);
        assert_eq!(original_attack_triggers(&variant).unwrap(), normalized);
    }
    let with_comment = source.replace(
        "AddExtParam(0, 41, 200)",
        "-- nested effect\n                 AddExtParam(0, 41, 200) -- comment",
    );
    let normalized_comment = original_attack_triggers(&with_comment).unwrap();
    assert!(AttackTriggerCatalog::read(&serde_json::to_vec(&normalized_comment).unwrap()).is_ok());
    let missing_id = source.replace("RuleId=\"custom:11111111111111111111111111111111\",", "");
    let no_id = original_attack_triggers(&missing_id).unwrap();
    assert!(AttackTriggerCatalog::read(&serde_json::to_vec(&no_id).unwrap()).is_err());
    let duplicate = source.replace("Kind=\"equipment\",", "Kind=\"equipment\", Kind=\"card\",");
    assert!(original_attack_triggers(&duplicate).is_err());
    let malformed = source.replace("end },", "end,");
    assert!(original_attack_triggers(&malformed).is_err());
    for invalid in ["0", "02", "2||3", "2+", "+2", "2 | 3"] {
        assert!(original_attack_triggers(&source.replace("2+3|4", invalid)).is_err());
    }
    let bad_program = source.replace("AddExtParam(0, 41, 200)", "os.execute(\"bad\")");
    let normalized = original_attack_triggers(&bad_program).unwrap();
    assert!(AttackTriggerCatalog::read(&serde_json::to_vec(&normalized).unwrap()).is_err());
}

#[test]
#[ignore = "one-time exact migration equivalence; maintained sources may subsequently change"]
fn original_author_catalogs_preserve_all_frozen_rule_ids_and_effects() {
    let index = SkillIndex::read(include_bytes!("../../data/skillneme.csv")).unwrap();
    let parse = |bytes: &[u8]| serde_json::from_slice::<Value>(bytes).unwrap();
    let buffs = parse(include_bytes!(
        "../fixtures/migrated_catalogs/buff_entries.json"
    ));
    let skills = original_skill_triggers(
        include_str!("../../data/USER_SkillTriggers.lua"),
        &index,
        &buffs,
    )
    .unwrap();
    assert_eq!(
        skills,
        parse(include_bytes!(
            "../fixtures/migrated_catalogs/skill_triggers.json"
        ))
    );
    let attacks =
        original_attack_triggers(include_str!("../../data/USER_AttackTriggers.lua")).unwrap();
    assert_eq!(
        attacks,
        parse(include_bytes!(
            "../fixtures/migrated_catalogs/attack_triggers.json"
        ))
    );
}
