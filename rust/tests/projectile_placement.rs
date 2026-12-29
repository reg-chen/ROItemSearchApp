//! Cannon projectile placement is independently sourced from typed metadata,
//! official iteminfo series, and the validated learned-skill allocation graph.
use ro_core::{
    core::io::{
        adapters::rrf_project::from_observations,
        project_json::{BuildDetails, Metadata, NativeProject, StoredEquipment, StoredId},
        rrf::import::{ObservedBuild, ObservedGear},
        runtime_catalog::RuntimeCatalog,
    },
    damage::Stage,
    item_metadata::{ItemField, ItemKind},
    legality::{Attachment, Player},
    skill_allocation::{LearnedSkill, SkillEditStatus},
    Equipment, Id, ItemId,
};
use serde_json::json;
use std::{num::NonZeroU64, path::Path, sync::LazyLock};

static RUNTIME: LazyLock<RuntimeCatalog> = LazyLock::new(|| {
    RuntimeCatalog::load_with_embedded_profiles(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"),
    )
    .unwrap()
});
fn id(value: u64) -> ItemId {
    ItemId(Id::Official(NonZeroU64::new(value).unwrap()))
}
fn player(job_id: u32) -> Player {
    Player {
        job_id,
        base_level: 260,
    }
}
#[test]
fn actual_cannonball_scope_and_rrf_dormant_occupation() {
    let c = &*RUNTIME;
    let p = &c.placements.catalog;
    let meta = c.programs.item_metadata(18000).unwrap();
    assert_eq!(meta.kind, ItemKind::Cannonball);
    assert_eq!(meta.value(ItemField::CannonballAtk), Some(100));
    for job in [4253, 4259] {
        assert!(
            p.equipment_candidate(player(job), 110, &id(18000)).is_ok(),
            "job {job}"
        );
    }
    for job in [4255, 4260, 4307] {
        assert!(p.equipment_candidate(player(job), 110, &id(18000)).is_err());
    }
    assert!(p.equipment_candidate(player(4253), 4, &id(18000)).is_err());
    assert!(p
        .equipment_candidate(player(4253), 110, &id(13200))
        .is_err());
    let mut piece = Equipment {
        slot: 110,
        item: id(18000),
        refine: 0,
        grade: 0,
        cards: vec![None; 4],
        enchants: vec![None; 4],
    };
    assert!(p.validate_piece(&c.programs, player(4253), &piece).is_ok());
    piece.refine = 1;
    assert!(p.validate_piece(&c.programs, player(4253), &piece).is_err());
    piece.refine = 0;
    piece.grade = 1;
    assert!(p.validate_piece(&c.programs, player(4253), &piece).is_err());
    for class in [Attachment::Card, Attachment::Enchant] {
        assert!(p
            .attachment_candidate(player(4253), 110, &id(18000), 0, class, &id(4058))
            .is_err());
    }
    let observed = ObservedBuild {
        job: Some(4260),
        base_level: Some(250),
        job_level: Some(60),
        gear: vec![
            ObservedGear {
                slot: 4,
                item: 510139,
                cards: [0; 4],
                refine: 0,
                grade: 0,
                random_options: vec![],
                unparsed_options: vec![],
            },
            ObservedGear {
                slot: 110,
                item: 18000,
                cards: [0; 4],
                refine: 0,
                grade: 0,
                random_options: vec![],
                unparsed_options: vec![],
            },
        ],
        ..Default::default()
    };
    let imported = from_observations(c, observed).unwrap();
    assert!(!imported.project.equipment.iter().any(|e| e.slot == 110));
    assert!(imported.warnings.iter().any(|w| w.contains("18000")));
}

#[test]
fn actual_learned_cannon_skill_uses_cannonball_atk_stage() {
    let c = &*RUNTIME;
    let job = 4253;
    let tree = c.skill_allocation(job).unwrap();
    let skill = 2261;
    let node = tree.node(skill).unwrap();
    let mut learned = Vec::<LearnedSkill>::new();
    // Fill only earlier locked regions using real allocation editing rules,
    // checking every increment against the current official prerequisite graph.
    for region in 0..node.region {
        loop {
            let report = tree.inspect(&learned);
            let point = &report.points[region];
            if point.used == point.maximum {
                break;
            }
            let mut advanced = false;
            for n in tree.nodes().filter(|n| n.region <= region && !n.quest) {
                let level = learned.iter().find(|s| s.id == n.id).map_or(0, |s| s.level);
                if level >= n.maximum {
                    continue;
                }
                let Ok(edit) = tree.edit(&learned, n.id, level + 1) else {
                    continue;
                };
                if edit.status == SkillEditStatus::Applied
                    && edit.report.is_valid()
                    && edit.report.points[region].used > point.used
                {
                    learned = edit.levels;
                    advanced = true;
                    break;
                }
            }
            assert!(advanced, "unable to fill earlier job region {region}");
        }
    }
    let edit = tree.edit(&learned, skill, 1).unwrap();
    assert_eq!(edit.status, SkillEditStatus::Applied);
    let learned = edit.levels;
    assert!(tree.validate(&learned).is_ok());
    assert!(learned.iter().any(|s| s.id == skill && s.level == 1));
    let details = BuildDetails {
        attack_skill: Some(StoredId::Official(skill.into())),
        attack_level: Some(1),
        ..Default::default()
    };
    let mut project=NativeProject{
        metadata:Metadata::default(),region:"TWRO".into(),job_id:job,
        stats:[("base_level",260),("job_level",60),("str",1),("agi",1),("vit",1),("int",1),("dex",1),("luk",1),
            ("pow",0),("sta",0),("wis",0),("spl",0),("con",0),("crt",0)].into_iter().map(|(k,v)|(k.to_owned(),v)).collect(),
        equipment:vec![],skills:learned.iter().map(|s|(StoredId::Official(s.id.into()),s.level)).collect(),
        target:None,details,
        combat:json!({"size":0,"element":0,"element_lv":1,"race":0,"class":0,"def":0,"defc":0,"mdef":0,"mdefc":0,"res":0,"mres":0,"monster_luk":0}).as_object().unwrap().clone(),
    };
    let calc = |p: &NativeProject| c.calculate_project(p, None, &c.skill_rules, true).unwrap();
    let empty = calc(&project);
    project.equipment.push(StoredEquipment {
        slot: 110,
        item: StoredId::Official(18000),
        refine: 0,
        grade: 0,
        cards: vec![],
        enchants: vec![],
    });
    let equipped = calc(&project);
    let stage = |r: &ro_core::core::io::adapters::project_calculation::ProjectCalculation| {
        r.calculation.skills[0].damage.raw_segments[0]
            .steps
            .iter()
            .find(|step| step.stage == Stage::Cannonball)
            .unwrap()
            .max
            .bonus
    };
    assert_eq!(stage(&empty), 0.0);
    assert_eq!(stage(&equipped), 100.0);
    assert!(
        equipped.calculation.skills[0].damage.total_damage
            > empty.calculation.skills[0].damage.total_damage
    );
}
