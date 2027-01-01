use ro_core::core::io::{roc, runtime_catalog::RuntimeCatalog};
use ro_host_core::{
    persistence::{Persistence, PersistenceCatalogs},
    roc_export,
};
use std::{fs, path::Path, sync::Arc};

#[test]
fn export_live_legacy_draft_matches_core_without_mutating_source() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data");
    let runtime = Arc::new(RuntimeCatalog::load_with_embedded_profiles(&data).unwrap());
    let mut host = Persistence::new(Some(
        PersistenceCatalogs::load_embedded_jobs(&data).unwrap(),
    ));
    host.replace_runtime(Some(runtime.clone()));
    let dir = std::env::temp_dir().join(format!("ro-roc-export-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("legacy.json");
    let output = dir.join("export.roc");
    let source = fs::read(root.join("rust/fixtures/real_builds/case-001.json")).unwrap();
    fs::write(&input, &source).unwrap();
    let opened = host.open_project(&input, None).unwrap();
    let rules = &runtime.skill_rules;
    let calculation = host
        .calculate_draft(Some(&opened.id), &opened.draft, None, rules, false)
        .unwrap();
    let projection = runtime.roc_projection(&calculation, 0).unwrap();
    let template = serde_json::from_str(include_str!("../../../../data/default.txt")).unwrap();
    let native = host.resolve_draft(Some(&opened.id), &opened.draft).unwrap();
    let expected = roc::export_native(
        &template,
        &projection,
        runtime.roc_codes.as_ref().unwrap(),
        &runtime,
        &native,
        &calculation,
        0,
    )
    .unwrap();
    let prepared = roc_export::prepare(&host, Some(&opened.id), &opened.draft, rules).unwrap();
    prepared.write(&output).unwrap();
    assert_eq!(fs::read_to_string(&output).unwrap(), expected.encoded);
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&expected.encoded)
        .unwrap();
    let wire: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(wire["Equip"].as_array().unwrap().len(), 46);
    assert_eq!(wire["Equip"][0]["effectlist"], serde_json::json!([]));
    assert_eq!(
        wire["SkillEdit"]["level"],
        calculation.calculation.skills[0].level
    );
    assert_eq!(
        wire["Enemy"]["size"],
        calculation.calculation.skills[0].inputs.target.size
    );
    assert!(wire["Equip"]
        .as_array()
        .unwrap()
        .iter()
        .any(|part| part["gameItem"]["id"].as_u64().is_some_and(|id| id > 0)));
    // A receiver may ignore the hostless socket, but export preserves its
    // numeric identity and position without inventing an equipment body.
    let mut detached = opened.draft.clone();
    detached.force = true;
    let row = detached.equipment.get_mut(&2).unwrap();
    row.item_id = None;
    row.cards = vec![Some("4005".into()), None, None, None];
    row.enchants = vec![None; 4];
    let exported = roc_export::prepare(&host, Some(&opened.id), &detached, rules).unwrap();
    let detached_output = dir.join("detached.roc");
    exported.write(&detached_output).unwrap();
    let detached_bytes = base64::engine::general_purpose::STANDARD
        .decode(fs::read_to_string(detached_output).unwrap())
        .unwrap();
    let detached_wire: serde_json::Value = serde_json::from_slice(&detached_bytes).unwrap();
    assert_eq!(detached_wire["Equip"][5]["gameItem"]["id"], 0);
    assert_eq!(detached_wire["Equip"][5]["gameItem"]["slots"][0], 4005);
    assert!(prepared.write(&input).is_err());
    assert_eq!(fs::read(&input).unwrap(), source);
    let mut missing = opened.draft.clone();
    missing.attack_skill = None;
    assert!(
        roc_export::prepare(&host, Some(&opened.id), &missing, rules)
            .err()
            .unwrap()
            .issues
            .iter()
            .any(|issue| issue.code == "missing_roc_skill")
    );
    missing.attack_skill = Some("custom:1234567890abcdef1234567890abcdef".into());
    assert!(
        roc_export::prepare(&host, Some(&opened.id), &missing, rules)
            .err()
            .unwrap()
            .issues
            .iter()
            .any(|issue| issue.code == "custom_skill_roc_unavailable"
                && issue.location.skill_id.as_deref() == missing.attack_skill.as_deref())
    );
    let mut override_draft = opened.draft.clone();
    override_draft.formula_override = Some("100".into());
    let prepared = roc_export::prepare(&host, Some(&opened.id), &override_draft, rules).unwrap();
    assert!(prepared.has_unexportable_formula);
    assert!(prepared
        .issues
        .iter()
        .any(|issue| issue.code == "roc_custom_formula_unavailable" && !issue.blocks_completion()));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn native_synthetic_fixture_preserves_equipment_skill_and_target() {
    use base64::Engine;
    use ro_core::io::project_json::{
        BuildDetails, Metadata, NativeProject, StoredEquipment, StoredId,
    };
    use serde_json::json;
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let runtime = RuntimeCatalog::load_with_embedded_profiles(&data).unwrap();
    let native = NativeProject {
        metadata: Metadata::default(), region:"TWRO".into(),job_id:4255,
        stats:[("base_level",260),("job_level",55),("str",1),("agi",1),("vit",1),("int",100),("dex",100),("luk",1),("pow",0),("sta",0),("wis",0),("spl",0),("con",0),("crt",0)].into_iter().map(|(k,v)|(k.to_owned(),v)).collect(),
        equipment: vec![StoredEquipment {slot:4,item:StoredId::Official(550089),refine: 14,grade:4,cards:vec![],enchants:vec![]},StoredEquipment {slot:3,item:StoredId::Official(460020),refine:9,grade:0,cards:vec![Some(StoredId::Official(4058)),None,None,None],enchants:vec![None,None,None,Some(StoredId::Official(310853))]}],
        skills:vec![],target:None,
        details:BuildDetails{attack_skill:Some(StoredId::Official(5215)),attack_level:Some(3),selected_buffs:vec![ro_core::buffs::BuffId::parse("custom:793775c4c8225cd28fa55f9ad8a013b2").unwrap()],slot_notes:vec![ro_core::loadout::SlotNote{slot:3,refine:9,grade:0,script:"AddExtParam(1,200,20)".into()}],..Default::default()},
        combat:json!({"size":1,"element":1,"element_lv":1,"race":6,"class":1,"def":10,"defc":5,"mdef":23,"mdefc":17,"res":0,"mres":10,"monster_luk":0}).as_object().unwrap().clone()
    };
    let calculation = runtime
        .calculate_project(&native, None, &runtime.skill_rules, false)
        .unwrap();
    let projection = runtime.roc_projection(&calculation, 0).unwrap();
    let template = serde_json::from_str(include_str!("../../../../data/default.txt")).unwrap();
    let wire = roc::export_native(
        &template,
        &projection,
        runtime.roc_codes.as_ref().unwrap(),
        &runtime,
        &native,
        &calculation,
        0,
    )
    .unwrap();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&wire.encoded)
        .unwrap();
    let decoded: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(decoded["Equip"][0]["gameItem"]["id"], 550089);
    assert_eq!(decoded["Equip"][0]["gameItem"]["refine"], 14);
    assert_eq!(decoded["Equip"][0]["effectlist"], json!([]));
    assert_eq!(decoded["Equip"][1]["gameItem"]["id"], 460020);
    assert_eq!(
        decoded["Equip"][1]["gameItem"]["slots"],
        json!([4058, 0, 0, 310853])
    );
    assert!(decoded["Equip"][1]["effectlist"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["EffectType"]["id"] == "Matk" && x["EffectNumber"] == 20.0));
    assert_eq!(decoded["Consumable"], json!([12202]));
    assert_eq!(decoded["SkillEdit"]["level"], 3);
    assert_eq!(decoded["Enemy"]["elemental"], 2);
    assert_eq!(decoded["Enemy"]["StatusMDEF"], 17.0);
    assert_eq!(decoded["Enemy"]["WeaponMDEF"], 23.0);
    assert_eq!(decoded["Enemy"]["size"], 1);
    // Optional local-only artifact for the headless external importer check.
    if let Some(path) = std::env::var_os("ROC_SYNTHETIC_OUTPUT") {
        fs::write(path, wire.encoded).unwrap();
        eprintln!(
            "SYNTHETIC_CORE_DAMAGE={}",
            calculation.calculation.skills[0].damage.total_damage
        );
    }
}

#[test]
fn native_explicit_buff_mappings() {
    use base64::Engine;
    use ro_core::buffs::BuffId;
    use serde_json::json;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data");
    let runtime = Arc::new(RuntimeCatalog::load_with_embedded_profiles(&data).unwrap());
    let mut host = Persistence::new(Some(
        PersistenceCatalogs::load_embedded_jobs(&data).unwrap(),
    ));
    host.replace_runtime(Some(runtime.clone()));
    let dir = std::env::temp_dir().join(format!("ro-roc-buff-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("legacy.json");
    fs::copy(root.join("rust/fixtures/real_builds/case-003.json"), &input).unwrap();
    let opened = host.open_project(&input, None).unwrap();
    let mut native = host.resolve_draft(Some(&opened.id), &opened.draft).unwrap();
    native.details.selected_buffs = [
        "custom:38d88c3bcdae5054b14eb3c590710d5b",
        "custom:3d126485aefb507e9253259c5b4d93aa",
        "custom:1b2727bd4acd56f1aa98b157dbfa66b9",
        "custom:44bd6bcd20d05c3e82408bc5c4d91a05",
    ]
    .into_iter()
    .map(|id| BuffId::parse(id).unwrap())
    .collect();
    let calculation = runtime
        .calculate_project(&native, None, &runtime.skill_rules, false)
        .unwrap();
    let projection = runtime.roc_projection(&calculation, 0).unwrap();
    let template = serde_json::from_str(include_str!("../../../../data/default.txt")).unwrap();
    let wire = roc::export_native(
        &template,
        &projection,
        runtime.roc_codes.as_ref().unwrap(),
        &runtime,
        &native,
        &calculation,
        0,
    )
    .unwrap();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&wire.encoded)
        .unwrap();
    let decoded: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let effects = decoded["Equip"][13]["effectlist"].as_array().unwrap();
    for (key, amount) in [
        ("AllStatus", 10.0),
        ("PATK", 15.0),
        ("SMATK", 15.0),
        ("HP", 75000.0),
    ] {
        assert!(
            effects
                .iter()
                .any(|e| e["EffectType"]["id"] == key && e["EffectNumber"] == json!(amount)),
            "{key}: {effects:?}"
        );
    }
    assert!(!effects
        .iter()
        .any(|e| e["EffectType"]["id"] == "AGI" || e["EffectNumber"] == 500.0));
    // Concentration is not duplicated; the separately learned Owl's Eye is
    // emitted as its exact passive contribution because the receiver toggle
    // has a fixed +10 display effect but an explicit level of zero.
    let dex: f64 = effects
        .iter()
        .filter(|e| e["EffectType"]["id"] == "DEX")
        .map(|e| e["EffectNumber"].as_f64().unwrap())
        .sum();
    let owl = calculation
        .calculation
        .character
        .enabled_skills
        .get(&43)
        .copied()
        .unwrap_or_default();
    assert_eq!(dex, owl as f64);
    let support = decoded["SupportSkill"].as_array().unwrap();
    let idx = support
        .iter()
        .position(|v| v == "AC_CONCENTRATION")
        .unwrap();
    use ro_core::core::calculation::stats::Stat;
    let equipment = calculation
        .calculation
        .character
        .effects
        .character
        .final_stats;
    assert_eq!(
        support[idx + 1],
        json!(
            equipment
                .concentration_basis(Stat::Agi)
                .unwrap()
                .intrinsic_equipment
        )
    );
    assert_eq!(
        support[idx + 2],
        json!(
            equipment
                .concentration_basis(Stat::Dex)
                .unwrap()
                .intrinsic_equipment
        )
    );
    assert!(wire.issues.iter().all(|issue| !issue
        .message
        .as_deref()
        .unwrap_or_default()
        .contains("lacks an exact native mapping")));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn native_preserves_occupied_costume_attachment_and_confirmed_skill_trigger() {
    use base64::Engine;
    use serde_json::json;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data");
    let runtime = Arc::new(RuntimeCatalog::load_with_embedded_profiles(&data).unwrap());
    let mut host = Persistence::new(Some(
        PersistenceCatalogs::load_embedded_jobs(&data).unwrap(),
    ));
    host.replace_runtime(Some(runtime.clone()));
    let dir = std::env::temp_dir().join(format!("ro-roc-occurrences-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("legacy.json");
    fs::copy(root.join("rust/fixtures/real_builds/case-040.json"), &input).unwrap();
    let opened = host.open_project(&input, None).unwrap();
    let mut native = host.resolve_draft(Some(&opened.id), &opened.draft).unwrap();
    if !native.details.dynamic_skills.contains(&5076) {
        native.details.dynamic_skills.push(5076);
    }
    let calculation = runtime
        .calculate_project(&native, None, &runtime.skill_rules, false)
        .unwrap();
    let projection = runtime.roc_projection(&calculation, 0).unwrap();
    let template = serde_json::from_str(include_str!("../../../../data/default.txt")).unwrap();
    let wire = roc::export_native(
        &template,
        &projection,
        runtime.roc_codes.as_ref().unwrap(),
        &runtime,
        &native,
        &calculation,
        0,
    )
    .unwrap();
    let d: serde_json::Value = serde_json::from_slice(
        &base64::engine::general_purpose::STANDARD
            .decode(wire.encoded)
            .unwrap(),
    )
    .unwrap();
    let magic = |i: usize| {
        d["Equip"][i]["effectlist"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["EffectType"]["id"] == "ElementalMagicPercent")
            .map(|e| e["EffectNumber"].as_f64().unwrap())
            .sum::<f64>()
    };
    // Both the stone and the combo are now received natively, not as
    // duplicate manual effects.
    assert_eq!(magic(11), 0.0);
    assert_eq!(magic(12), 0.0);
    assert!(d["Equip"][13]["effectlist"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["EffectType"]["id"] == "DEX" && e["EffectNumber"] == 10.0));
    assert!(!d["SupportSkill"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e == "AC_OWL"));
    assert_eq!(magic(33), 0.0);
    assert_eq!(magic(34), 15.0);
    assert_eq!(d["Equip"][11]["gameItem"]["id"], json!(430001));
    assert_eq!(d["Equip"][11]["gameItem"]["slots"][1], json!(310665));
    assert_eq!(d["Equip"][11]["gameItem"]["slots"][3], json!(300419));
    assert_eq!(d["Equip"][33]["gameItem"]["slots"], json!([0, 0, 0, 0]));
    assert_eq!(d["Equip"][34]["gameItem"]["slots"][2], json!(312405));
    fs::remove_dir_all(dir).unwrap();
}
