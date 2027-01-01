#[path = "support/ruleset_fixture.rs"]
mod ruleset_fixture;

use ro_core::{
    core::{
        calculation::movement::{MovementRequest, MovementState},
        io::{
            rulesets::{RulesetAssets, REQUIRED_CATALOGS},
            runtime_catalog::RuntimeCatalog,
        },
    },
    io::source_snapshot::SourceSnapshot,
    special::SpecialEffects,
    Id, SkillId,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    num::NonZeroU32,
    path::Path,
};

fn skill(id: u32) -> SkillId {
    SkillId(Id::Official(NonZeroU32::new(id).unwrap()))
}

fn replace(dir: &Path, manifest: &mut Value, key: &str, edit: impl FnOnce(&mut Value)) {
    let path = dir.join("json").join(format!("{key}.json"));
    let mut asset: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    edit(&mut asset);
    let bytes = serde_json::to_vec(&asset).unwrap();
    fs::write(&path, &bytes).unwrap();
    manifest["profiles"][0]["catalogs"][key]["sha256"] = json!(Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>());
}

fn movement(runtime: &RuntimeCatalog) -> Option<u16> {
    runtime
        .movement_rules
        .calculate(MovementRequest {
            region: "TWRO",
            state: MovementState::default(),
            effective_equipment: &[],
            special: &SpecialEffects::default(),
            buff_skills: &BTreeSet::new(),
            selected_buffs: &[],
            buff_catalog: &runtime.buffs,
            job_id: 0,
            active_trigger_items: &BTreeSet::new(),
            available_skills: &HashMap::new(),
            complete: true,
        })
        .delay_ms
}

#[test]
fn current_ruleset_uses_all_five_verified_external_inputs_and_keeps_old_snapshot() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let profile = ruleset_fixture::TempRuleset::staged(&root.join("data"), "reviewed");
    let source = SourceSnapshot::capture(&root.join("../data")).unwrap();
    let old_assets = RulesetAssets::load(&profile.0).unwrap();
    let old = RuntimeCatalog::load_from_snapshot(&source, &old_assets).unwrap();
    let path = profile.0.join("json/rulesets.json");
    let mut manifest: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(manifest["schema_version"], 1);
    assert_eq!(
        manifest["profiles"][0]["catalogs"]
            .as_object()
            .unwrap()
            .len(),
        REQUIRED_CATALOGS.len()
    );

    replace(&profile.0, &mut manifest, "movement_rules", |v| {
        v["base_delay"] = json!(160)
    });
    replace(&profile.0, &mut manifest, "physical_hit_rules", |v| {
        v["5"]["percent_per_level"] = json!(6)
    });
    replace(&profile.0, &mut manifest, "skill_critical_rules", |v| {
        v["382"]["flat"] = json!(60)
    });
    replace(&profile.0, &mut manifest, "skill_rule_supplements", |v| {
        v["400"]["formula"] = json!("71*Sklv*BLV/100")
    });
    replace(&profile.0, &mut manifest, "skill_rule_corrections", |v| {
        v["5215"]["element"] = json!(1)
    });
    assert!(RulesetAssets::load(&profile.0)
        .err()
        .unwrap()
        .contains("SHA256 mismatch"));
    fs::write(&path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    let new_assets = RulesetAssets::load(&profile.0).unwrap();
    let new = RuntimeCatalog::load_from_snapshot(&source, &new_assets).unwrap();
    assert_eq!((movement(&old), movement(&new)), (Some(150), Some(160)));
    let hit = |c: &RuntimeCatalog| {
        c.accuracy_rules
            .skill_adjustment_with_support(5, 2, &HashMap::new())
            .percent
    };
    let critical = |c: &RuntimeCatalog| {
        c.accuracy_rules
            .skill_critical_adjustment(382)
            .unwrap()
            .flat
    };
    assert_eq!((hit(&old), hit(&new)), (10.0, 12.0));
    assert_eq!((critical(&old), critical(&new)), (50.0, 60.0));
    assert_eq!(
        old.skill_rules.get(&skill(400)).unwrap().spec().formula,
        "70*Sklv*BLV/100"
    );
    assert_eq!(
        new.skill_rules.get(&skill(400)).unwrap().spec().formula,
        "71*Sklv*BLV/100"
    );
    assert_eq!(old.skill_rules.get(&skill(5215)).unwrap().spec().element, 3);
    assert_eq!(new.skill_rules.get(&skill(5215)).unwrap().spec().element, 1);

    // Valid hash cannot excuse invalid semantic content.
    replace(&profile.0, &mut manifest, "movement_rules", |v| {
        v["base_delay"] = json!(0)
    });
    fs::write(&path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    let invalid = RulesetAssets::load(&profile.0).unwrap();
    assert!(RuntimeCatalog::load_from_snapshot(&source, &invalid).is_err());
    assert_eq!(movement(&old), Some(150));
    assert_eq!(movement(&new), Some(160));
}
