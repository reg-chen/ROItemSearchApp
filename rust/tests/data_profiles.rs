#[path = "support/ruleset_fixture.rs"]
mod ruleset_fixture;

use ro_core::equipment::{parse_blocks, references};
use ro_core::item_metadata::{ItemKind, ItemMetadata};
use ro_core::skills::SkillIndex;
use ro_core::triggers::{Catalog, Rule};
use ro_core::Id;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

fn skill_id(index: &SkillIndex, code: &str) -> u32 {
    match index.resolve(code).unwrap().0 {
        Id::Official(id) => id.get(),
        Id::Custom(_) => panic!("expected official skill id"),
    }
}

#[test]
fn migrated_skill_triggers_preserve_every_field_and_effect_ast() {
    let old = Catalog::parse(include_str!("../../data/USER_SkillTriggers.lua")).unwrap();
    let new: Value = serde_json::from_str(include_str!(
        "../fixtures/migrated_catalogs/skill_triggers.json"
    ))
    .unwrap();
    let index = SkillIndex::read(include_bytes!("../../data/skillneme.csv")).unwrap();
    let buffs: Value = serde_json::from_str(include_str!(
        "../fixtures/migrated_catalogs/buff_entries.json"
    ))
    .unwrap();
    let buff_entries: HashMap<_, _> = buffs["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| (row["id"].as_str().unwrap(), row))
        .collect();
    assert_eq!(buff_entries.len(), 205);
    let mut bindings = HashMap::new();
    for row in new["bindings"].as_array().unwrap() {
        let label = row["legacy_label"].as_str().unwrap();
        let codes: Vec<String> = serde_json::from_value(row["source_skill_codes"].clone()).unwrap();
        let ids: Vec<u32> = codes.iter().map(|code| skill_id(&index, code)).collect();
        assert_eq!(json!(ids), row["skill_ids"]);
        assert_eq!(
            buff_entries[row["buff_entry_id"].as_str().unwrap()]["skill_ids"],
            row["skill_ids"]
        );
        assert!(bindings
            .insert(row["buff_entry_id"].as_str().unwrap().to_owned(), codes)
            .is_none());
        assert_eq!(
            buff_entries[row["buff_entry_id"].as_str().unwrap()]["legacy_label"],
            label
        );
    }
    // New source-backed status identities are runtime additions, not part
    // of the frozen migration fixture. Check them explicitly before proving
    // every original binding unchanged.
    let mut original_bindings = old.bindings;
    for (id, code) in [
        ("custom:fcaaf51ed11257cdbc417e75d2a50695", "WS_CARTBOOST"),
        ("custom:3055d07ebba8513eadad57eb34a42b63", "MG_ENERGYCOAT"),
    ] {
        assert_eq!(original_bindings.remove(id), Some(vec![code.to_owned()]));
    }
    assert_eq!(bindings, original_bindings);
    let mut unique = HashSet::new();
    let rows = new["rules"].as_array().unwrap();
    assert_eq!(old.rules.len(), rows.len());
    for (before, row) in old.rules.iter().zip(rows) {
        let mut fields = Map::new();
        for (key, value) in row.as_object().unwrap() {
            let target = match key.as_str() {
                "rule_code" => {
                    assert!(unique.insert(value.as_str().unwrap()));
                    continue;
                }
                "skill_ids" => continue,
                "item_id" => "Item",
                "source_skill_codes" => "Skills",
                "seconds" => "Seconds",
                "description" => "Description",
                "follow_up" => "FollowUp",
                "chance_pct" => "Chance",
                "minimum_grade" => "Grade",
                "minimum_refine" => "Refine",
                "minimum_combined_refine" => "Sum",
                "partner_item_ids" => "Partners",
                "required_item_ids" => "Requires",
                "job_ids" => "Jobs",
                "pure_job_id" => "PureJob",
                "weapon_type_ids" => "WeaponTypes",
                "learned_skill_requirements" => "Learned",
                "effect_lines" => "Effects",
                _ => panic!("unexpected migrated field {key}"),
            };
            fields.insert(target.into(), value.clone());
        }
        let after: Rule = serde_json::from_value(Value::Object(fields)).unwrap();
        let ids: Vec<u32> = before
            .skills
            .iter()
            .map(|code| skill_id(&index, code))
            .collect();
        assert_eq!(json!(ids), row["skill_ids"]);
        assert_eq!(before.item, after.item);
        assert_eq!(before.skills, after.skills);
        assert_eq!(before.seconds, after.seconds);
        assert_eq!(before.description, after.description);
        assert_eq!(before.follow_up, after.follow_up);
        assert_eq!(before.chance, after.chance);
        assert_eq!(before.grade, after.grade);
        assert_eq!(before.refine, after.refine);
        assert_eq!(before.sum, after.sum);
        assert_eq!(before.partners, after.partners);
        assert_eq!(before.requires, after.requires);
        assert_eq!(before.jobs, after.jobs);
        assert_eq!(before.pure_job, after.pure_job);
        assert_eq!(before.weapon_types, after.weapon_types);
        assert_eq!(before.learned, after.learned);
        assert_eq!(before.effects, after.effects);
    }
}

#[test]
fn static_equipment_json_preserves_original_positional_metadata() {
    let old = parse_blocks(include_str!("../../data/USER_EquipmentProperties.lua")).unwrap();
    let new: Value = serde_json::from_str(include_str!(
        "../fixtures/migrated_catalogs/equipment_overrides.json"
    ))
    .unwrap();
    let mut covered = HashSet::new();
    for row in new["items"].as_array().unwrap() {
        let id = row["item_id"].as_u64().unwrap();
        let raw = &old[&id];
        let meta = ItemMetadata::parse(raw).unwrap();
        let expected = match row["kind"].as_str().unwrap() {
            "ammo" => ItemKind::Ammo,
            "Cannonball" => ItemKind::Cannonball,
            other => panic!("unexpected static kind {other}"),
        };
        let values: Vec<Option<i128>> = serde_json::from_value(row["stat"].clone()).unwrap();
        assert_eq!(meta.kind, expected);
        assert_eq!(meta.stats.unwrap().values, values);
        let combos: Vec<u64> = row
            .get("combo_ids")
            .map_or_else(Vec::new, |x| serde_json::from_value(x.clone()).unwrap());
        assert_eq!(references(raw).unwrap(), combos);
        assert!(covered.insert(id));
    }
    for row in new["retain_lua_items"].as_array().unwrap() {
        assert!(covered.insert(row["item_id"].as_u64().unwrap()));
    }
    assert_eq!(covered.len(), old.len());
}

#[test]
fn ruleset_selects_existing_catalog_data_without_fallback() {
    let registry_text = include_str!("../data/json/rulesets.json");
    let registry: Value = serde_json::from_str(registry_text).unwrap();
    let typed = ro_core::core::io::rulesets::RulesetRegistry::read(registry_text).unwrap();
    assert_eq!(typed.select(None).unwrap().region, "TWRO");
    assert!(typed.select(Some("unknown")).is_err());
    for key in ro_core::io::rulesets::REQUIRED_CATALOGS {
        let mut missing = registry.clone();
        missing["profiles"][0]["catalogs"]
            .as_object_mut()
            .unwrap()
            .remove(key);
        assert!(
            ro_core::core::io::rulesets::RulesetRegistry::read(&missing.to_string()).is_err(),
            "{key}"
        );
    }
    let mut invalid = registry.clone();
    invalid["profiles"][0]["catalogs"]["jobs"]["path"] = json!("../jobs.json");
    assert!(ro_core::core::io::rulesets::RulesetRegistry::read(&invalid.to_string()).is_err());
    let profile = &registry["profiles"][0];
    assert_eq!(registry["default_ruleset_id"], profile["id"]);
    assert_eq!(profile["region"], "TWRO");
    let catalogs = profile["catalogs"].as_object().unwrap();
    let expected = [
        "combat_tables",
        "jobs",
        "job_status",
        "buff_entries",
        "pet_relations",
        "monster_aliases",
        "skill_tree_profile",
        "placement_profiles",
        "npc_enchants",
        "lapine_refine_tools",
        "legacy_job_names",
        "legacy_confirmed_attachments",
        "roc_job_codes",
        "damage_job_prefixes",
        "movement_rules",
        "physical_hit_rules",
        "skill_critical_rules",
        "skill_rule_corrections",
        "skill_rule_supplements",
        "replay_noncombat_statuses",
        "refinement_budget",
        "exchange_recipes",
    ];
    assert_eq!(catalogs.len(), expected.len());
    for key in expected {
        assert_eq!(catalogs[key]["path"], format!("{key}.json"));
        assert!(typed.select(None).unwrap().catalogs.contains_key(key));
    }
    assert_eq!(
        catalogs["skill_tree_profile"]["path"],
        "skill_tree_profile.json"
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/json");
    for entry in catalogs.values() {
        let path = entry["path"].as_str().unwrap();
        assert!(!path.contains(['/', '\\']));
        assert!(root.join(path).is_file(), "{path}");
        assert_eq!(entry["sha256"].as_str().unwrap().len(), 64);
    }
}

#[test]
fn attack_records_have_stable_explicit_ids_and_ordered_effects() {
    let new: Value = serde_json::from_str(include_str!(
        "../fixtures/migrated_catalogs/attack_triggers.json"
    ))
    .unwrap();
    let mut ids = HashSet::new();
    let mut count = 0;
    let mut effects = 0;
    for item in new["items"].as_array().unwrap() {
        assert!(item["item_id"].as_u64().unwrap() > 0);
        for row in item["rules"].as_array().unwrap() {
            assert!(ids.insert(row["rule_code"].as_str().unwrap()));
            for group in row["requires_any_of"].as_array().unwrap() {
                assert!(group
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|x| x.as_u64().unwrap() > 0));
            }
            effects += row["effect_lines"].as_array().unwrap().len();
            count += 1;
        }
    }
    assert_eq!((count, effects), (346, 765));
}

#[test]
fn external_ruleset_replacement_uses_manifest_and_keeps_snapshot_immutable() {
    use ro_core::core::io::rulesets::RulesetAssets;
    use sha2::{Digest, Sha256};
    use std::{
        fs,
        path::Path,
        time::{SystemTime, UNIX_EPOCH},
    };
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
    let dir = std::env::temp_dir().join(format!(
        "ro-ruleset-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(dir.clone());
    ruleset_fixture::copy_packaged_ruleset(&source, &dir);
    assert!(!dir.join("json/compiled").exists());
    let old = RulesetAssets::load(&dir).unwrap();
    let path = dir.join("json/placement_profiles.json");
    let mut next: Value =
        serde_json::from_slice(old.catalog("placement_profiles.json").unwrap()).unwrap();
    next["explicit_gradable_weapons"]
        .as_array_mut()
        .unwrap()
        .retain(|id| id.as_u64() != Some(510076));
    let bytes = serde_json::to_vec(&next).unwrap();
    fs::write(path, &bytes).unwrap();
    assert!(RulesetAssets::load(&dir)
        .err()
        .unwrap()
        .contains("SHA256 mismatch"));
    let path = dir.join("json/rulesets.json");
    let mut manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    manifest["profiles"][0]["catalogs"]["placement_profiles"]["sha256"] =
        json!(Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>());
    fs::write(&path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    let new = RulesetAssets::load(&dir).unwrap();
    assert_eq!(new.catalog("placement_profiles.json").unwrap(), bytes);
    assert_ne!(old.catalog("placement_profiles.json").unwrap(), bytes);

    // A valid hash alone cannot select different aliases when the common
    // transport parser uses embedded data. Never silently ignore a replacement.
    let alias_path = dir.join("json/monster_aliases.json");
    let mut aliases: Value =
        serde_json::from_slice(new.catalog("monster_aliases.json").unwrap()).unwrap();
    aliases["element"]["neutral"] = json!(9);
    let alias_bytes = serde_json::to_vec(&aliases).unwrap();
    fs::write(alias_path, &alias_bytes).unwrap();
    manifest["profiles"][0]["catalogs"]["monster_aliases"]["sha256"] =
        json!(Sha256::digest(&alias_bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>());
    fs::write(&path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert!(RulesetAssets::load(&dir)
        .err()
        .unwrap()
        .contains("monster aliases are embedded transport data"));

    // Every formal v1 asset is mandatory, including transport aliases.
    manifest["profiles"][0]["catalogs"]
        .as_object_mut()
        .unwrap()
        .remove("monster_aliases");
    fs::write(path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert!(RulesetAssets::load(&dir).is_err());
}

#[test]
#[ignore = "one-time source migration equivalence audit; author-edited rules are versioned independently"]
fn canonical_lua_catalogs_normalize_to_exact_frozen_values() {
    use ro_core::core::io::custom_catalogs;
    let index = SkillIndex::read(include_bytes!("../../data/skillneme.csv")).unwrap();
    let expected = |source: &[u8]| serde_json::from_slice::<Value>(source).unwrap();
    assert_eq!(
        custom_catalogs::original_skill_triggers(
            include_str!("../../data/USER_SkillTriggers.lua"),
            &index,
            &expected(include_bytes!(
                "../fixtures/migrated_catalogs/buff_entries.json"
            ))
        )
        .unwrap(),
        expected(include_bytes!(
            "../fixtures/migrated_catalogs/skill_triggers.json"
        ))
    );
    assert_eq!(
        custom_catalogs::original_attack_triggers(include_str!(
            "../../data/USER_AttackTriggers.lua"
        ))
        .unwrap(),
        expected(include_bytes!(
            "../fixtures/migrated_catalogs/attack_triggers.json"
        ))
    );
    assert_eq!(
        custom_catalogs::buff_entries(
            include_bytes!("../data/json/buff_entries.json"),
            include_str!("../data/lua/custom/skill_buffs.lua")
        )
        .unwrap(),
        expected(include_bytes!(
            "../fixtures/migrated_catalogs/buff_entries.json"
        ))
    );
}

#[test]
fn custom_lua_literal_reader_rejects_ambiguous_or_executable_data() {
    use ro_core::core::io::custom_catalogs;
    for malicious in [
        "UserAttackTriggers = {} UserAttackTriggers = {}",
        "UserAttackTriggers = {}; print(1)",
        "UserAttackTriggers = {{Item=1, Item=2}}",
        "UserAttackTriggers = {{Item=os.execute}}",
        "UserAttackTriggers = {{Item=1, Unknown=2}}",
    ] {
        assert!(
            custom_catalogs::original_attack_triggers(malicious).is_err(),
            "{malicious}"
        );
    }
}
