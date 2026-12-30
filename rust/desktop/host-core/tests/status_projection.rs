use ro_core::stats::Stat;
use ro_host_core::{
    persistence::{Draft, EquipmentDraft, LearnedSkillDraft},
    status_projection::{project_live, StatRow},
};
use std::path::Path;
fn str_row(rows: &[StatRow]) -> &StatRow {
    rows.iter().find(|r| r.stat == "STR").unwrap()
}
#[test]
fn real_job_equipment_and_job_level_input_projection() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data").canonicalize().unwrap();
    let loaded = ro_host_core::startup::LoadedData::load(
        &data,
        std::env::temp_dir().join(format!("ro-status_projection-{}.json", std::process::id())),
    )
    .unwrap();
    let runtime = loaded.runtime;
    let mut persistence = ro_host_core::persistence::Persistence::new(loaded.persistence_catalogs);
    persistence.replace_runtime(Some(runtime.clone()));
    let project = |draft: &Draft| project_live(&persistence, None, draft, &runtime.skill_rules);
    let mut draft = Draft {
        job_id: 4255,
        base_level: 260,
        job_level: 60,
        ..Default::default()
    };
    draft.stats.insert("STR".into(), 10);
    let actual_job = runtime.jobs.get(4255).unwrap().bonus.get(Stat::Str);
    let baseline = project(&draft).unwrap();
    assert_eq!(baseline.stage, "evaluated", "{:?}", baseline.warnings);
    let points = baseline.allocation_points.as_ref().unwrap();
    assert_eq!(points.stat_remaining, "4133");
    assert_eq!(points.trait_remaining, "235");
    assert_eq!(
        str_row(&baseline.rows).job.as_deref(),
        Some(actual_job.to_string().as_str())
    );
    assert_eq!(str_row(&baseline.rows).equipment.as_deref(), Some("0"));
    assert_eq!(str_row(&baseline.rows).next_cost.as_deref(), Some("2"));
    assert!(baseline.rows[6..].iter().all(|row| row.next_cost.is_none()));
    draft.equipment.insert(
        7,
        EquipmentDraft {
            slot: None,
            item_id: Some("490976".into()),
            refine: 0,
            grade: 0,
            cards: vec![None; 4],
            enchants: vec![None; 4],
            note: String::new(),
        },
    );
    let gear = project(&draft).unwrap();
    assert_eq!(gear.stage, "evaluated", "{:?}", gear.warnings);
    assert_eq!(
        gear.allocation_points.as_ref().unwrap().stat_remaining,
        "4133"
    );
    assert_eq!(
        gear.allocation_points.as_ref().unwrap().trait_remaining,
        "235"
    );
    assert_eq!(str_row(&gear.rows).equipment.as_deref(), Some("4"));
    assert_eq!(str_row(&gear.rows).next_cost.as_deref(), Some("2"));
    assert_eq!(
        str_row(&gear.rows).total.as_deref(),
        Some((10 + actual_job + 4).to_string().as_str())
    );
    draft.include_job_bonus = false;
    let no_job = project(&draft).unwrap();
    assert_eq!(str_row(&no_job.rows).job.as_deref(), Some("0"));
    assert_eq!(no_job.allocation_points.unwrap().stat_remaining, "4133");
    assert_eq!(str_row(&no_job.rows).total.as_deref(), Some("14"));
    draft.equipment.get_mut(&7).unwrap().note = "AddExtParam(0, 103, get(12))".into();
    draft.job_level = 5;
    let first = project(&draft).unwrap();
    assert_eq!(first.stage, "evaluated", "{:?}", first.warnings);
    assert_eq!(str_row(&first.rows).equipment.as_deref(), Some("9"));
    draft.job_level = 6;
    let next = project(&draft).unwrap();
    assert_eq!(str_row(&next.rows).equipment.as_deref(), Some("10"));
    draft.equipment.get_mut(&7).unwrap().cards[0] = Some("4058".into());
    let invalid = project(&draft).unwrap();
    assert!(
        !invalid.complete
            && invalid.warnings.iter().any(|w| w.contains("attachment")
                || w.contains("cards[")
                || w.contains("wrong card/enchant field")),
        "{:?}",
        invalid.warnings
    );
    assert!(invalid.issues.iter().any(|issue| issue.blocks_completion()));
    assert_eq!(str_row(&invalid.rows).equipment, None);
    assert_eq!(str_row(&invalid.rows).next_cost.as_deref(), Some("2"));
    assert!(invalid.effects.is_none());
    draft.equipment.get_mut(&7).unwrap().cards[0] = None;
    draft.skills.push(LearnedSkillDraft {
        id: "2214".into(),
        level: 3,
    });
    let learned = project(&draft).unwrap();
    let row = learned.skills.iter().find(|s| s.id == "2214").unwrap();
    assert_eq!(row.learned, Some(3));
    assert_eq!(row.maximum, Some(5));
}
