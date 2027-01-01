use ro_core::{
    aggregation::aggregate,
    buffs::BuffId,
    character::CharacterRequest,
    core::io::{
        adapters::rrf_project::from_observations,
        rrf::import::{ObservedBuild, ObservedGear},
        runtime_catalog::RuntimeCatalog,
    },
    defense::{DefenseTarget, EnergyCoatProfile},
    effects::Metric,
    eval::{Context, ContextInputs},
    loadout::{CharacterEvaluation, LoadoutCatalog},
    stats::{CharacterStatInputs, StatVector},
    status::PoolInput,
    Build, Equipment, Id, ItemId,
};
use std::{collections::HashMap, num::NonZeroU64, path::Path};

fn runtime() -> RuntimeCatalog {
    RuntimeCatalog::load_with_embedded_profiles(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"),
    )
    .unwrap()
}

fn selected_mastery(result: &ro_core::loadout::CharacterEffectResult) -> f64 {
    aggregate(&result.buffs.selected)
        .unwrap()
        .totals
        .iter()
        .filter(|r| r.key.metric == Metric::MasteryAtk)
        .map(|r| r.exact.as_f64())
        .sum()
}

#[test]
fn selected_buff_levels_and_actual_status_identity() {
    let runtime = runtime();
    let catalog = &runtime.buffs;
    let ws = catalog.restore_status_ids(&[118]);
    let gn = catalog.restore_status_ids(&[461]);
    assert_eq!(ws.len(), 1);
    assert_eq!(gn.len(), 1);
    assert_ne!(ws, gn);
    assert_eq!(
        catalog
            .displays()
            .find(|r| r.id == ws[0])
            .unwrap()
            .skill_ids,
        &[387]
    );
    assert_eq!(
        catalog
            .displays()
            .find(|r| r.id == gn[0])
            .unwrap()
            .skill_ids,
        &[2478]
    );
    // Preserve the historical JSON checkbox meaning, not the erroneous EFST.
    assert_eq!(catalog.restore_legacy_ids(&[118]), gn);
    let items = LoadoutCatalog::read(&HashMap::new()).unwrap();
    let mut ctx = Context::default();
    let run = |selected: &[BuffId], levels: &[(u32, i128)], ctx: &mut Context| {
        items
            .evaluate_character_with_buffs(
                CharacterEvaluation {
                    gear: &[],
                    stats: CharacterStatInputs {
                        job_id: 4307,
                        base: StatVector::default(),
                        include_job_bonus: true,
                    },
                    jobs: &runtime.jobs,
                    context_inputs: &ContextInputs {
                        learned_skills: levels.iter().copied().collect(),
                        ..Default::default()
                    },
                    learned_skill_order: None,
                    selected_buffs: selected,
                    traced: true,
                },
                catalog,
                ctx,
            )
            .unwrap()
    };
    for level in 1..=5 {
        let result = run(&gn, &[(2478, level)], &mut ctx);
        assert_eq!(selected_mastery(&result), (level * 10) as f64);
        assert_eq!(ctx.enabled_skills.get(&2478), Some(&level));
        assert!(ctx.selected_buff_level.is_none());
        assert!(result
            .buffs
            .selected
            .iter()
            .all(|r| r.diagnostics.is_empty()));
    }
    assert_eq!(selected_mastery(&run(&ws, &[(387, 1)], &mut ctx)), 0.0);
    assert_eq!(selected_mastery(&run(&gn, &[], &mut ctx)), 50.0);
    assert!(!ctx.enabled_skills.contains_key(&2478));
    assert_eq!(selected_mastery(&run(&[], &[], &mut ctx)), 0.0);

    // Every corrected program must execute at all valid levels. At preset
    // level it must produce the unchanged frozen program's exact events.
    let frozen = ro_core::buffs::BuffCatalog::read(
        include_bytes!("../fixtures/migrated_catalogs/buff_entries.json"),
        include_str!("../../data/skillbuff.lua"),
    )
    .unwrap();
    for row in catalog.displays().filter(|r| r.level_policy.is_some()) {
        let policy = row.level_policy.unwrap();
        let base = items
            .evaluate_character_with_buffs(
                CharacterEvaluation {
                    gear: &[],
                    stats: CharacterStatInputs {
                        job_id: 4307,
                        base: StatVector::default(),
                        include_job_bonus: true,
                    },
                    jobs: &runtime.jobs,
                    context_inputs: &ContextInputs::default(),
                    learned_skill_order: None,
                    selected_buffs: &[row.id],
                    traced: false,
                },
                &frozen,
                &mut Context::default(),
            )
            .unwrap();
        let base_events: Vec<_> = base
            .buffs
            .selected
            .iter()
            .chain(&base.buffs.deferred)
            .flat_map(|r| r.events.iter().map(|e| &e.action))
            .collect();
        for level in 1..=policy.max_level {
            let result = run(&[row.id], &[(policy.skill_id, i128::from(level))], &mut ctx);
            let reports = result.buffs.selected.iter().chain(&result.buffs.deferred);
            assert!(
                reports.clone().all(|r| r.diagnostics.is_empty()),
                "skill {} level {level}",
                policy.skill_id
            );
            let events: Vec<_> = reports
                .flat_map(|r| r.events.iter().map(|e| &e.action))
                .collect();
            if level == policy.preset_level {
                assert_eq!(events, base_events, "preset skill {}", policy.skill_id);
            }
        }
    }
}

#[test]
fn super_novice_granted_cart_boost_and_energy_coat() {
    let runtime = runtime();
    let gn = runtime.buffs.restore_status_ids(&[461]);
    let coat = runtime.buffs.restore_status_ids(&[31]);
    assert_eq!(coat.len(), 1);
    assert_eq!(
        runtime
            .buffs
            .displays()
            .find(|r| r.id == coat[0])
            .unwrap()
            .skill_ids,
        &[157]
    );

    let id = |n| ItemId(Id::Official(NonZeroU64::new(n).unwrap()));
    // Official set 2000001379, headgear + fourth-slot enchant.
    let build = Build {
        job_id: 4307,
        equipment: vec![Equipment {
            slot: 10,
            item: id(400039),
            refine: 0,
            grade: 0,
            cards: vec![None; 4],
            enchants: vec![None, Some(id(300066)), None, None],
        }],
        skills: vec![],
        target: None,
    };
    let run = |build: &Build, buffs: &[BuffId], sp| {
        runtime
            .calculate_character(CharacterRequest {
                build,
                base_level: 260,
                job_level: 60,
                base_stats: StatVector::default(),
                include_job_bonus: true,
                hp: PoolInput::default(),
                sp: PoolInput {
                    manual: 0,
                    current_percent: sp,
                },
                use_logout_values: false,
                selected_buffs: buffs,
                notes: &[],
                attack_selections: &[],
                dynamic_skills: &[],
                rune: None,
                target: None,
                traced: true,
            })
            .unwrap()
    };
    let result = run(&build, &gn, 100);
    assert_eq!(result.enabled_skills.get(&2478), Some(&3));
    assert_eq!(selected_mastery(&result.effects), 30.0);
    let without = run(&build, &[], 100);
    assert_eq!(selected_mastery(&without.effects), 0.0);
    let buff_atk = |r: &ro_core::character::CharacterCalculation| {
        aggregate(&r.effects.auxiliary.skill_reports)
            .unwrap()
            .totals
            .iter()
            .filter(|v| v.key.metric == Metric::Parameter(41))
            .map(|v| v.exact.as_f64())
            .sum::<f64>()
    };
    assert_eq!(buff_atk(&result) - buff_atk(&without), 50.0);

    let target = DefenseTarget {
        size: 1,
        element: 0,
        race: 7,
        class: 0,
        attack_element: Some(0),
    };
    for (percent, reduction, cost) in [
        (0, 0, 0),
        (1, 6, 10),
        (20, 6, 10),
        (21, 12, 15),
        (40, 12, 15),
        (41, 18, 20),
        (60, 18, 20),
        (61, 24, 25),
        (80, 24, 25),
        (81, 30, 30),
        (100, 30, 30),
    ] {
        let ordinary = run(&build, &[], percent)
            .defense_profile(260, target)
            .unwrap();
        let buffed = run(&build, &coat, percent);
        let profile = buffed.defense_profile(260, target).unwrap();
        let expected = (percent != 0).then_some(EnergyCoatProfile {
            reduction_percent: reduction,
            sp_cost_tenths_percent: cost,
        });
        assert_eq!(buffed.energy_coat_profile(), expected);
        let factor = expected.map_or(1.0, EnergyCoatProfile::multiplier);
        assert_eq!(
            profile.back_physical_multiplier,
            ordinary.back_physical_multiplier
        );
        assert_eq!(
            profile.full_melee_multiplier,
            ordinary.full_melee_multiplier * factor
        );
        assert_eq!(
            profile.full_range_multiplier,
            ordinary.full_range_multiplier * factor
        );
        assert_eq!(
            profile.full_magic_multiplier,
            ordinary.full_magic_multiplier * factor
        );
    }

    // The importer consumes current EFST identities, never old checkbox IDs.
    for (status, expected) in [
        (118, runtime.buffs.restore_status_ids(&[118])),
        (461, gn),
        (31, coat),
    ] {
        let imported = from_observations(
            &runtime,
            ObservedBuild {
                job: Some(4307),
                base_level: Some(260),
                job_level: Some(60),
                efst: vec![status],
                efst_levels: if status == 461 {
                    [(461, 3)].into()
                } else {
                    Default::default()
                },
                gear: vec![ObservedGear {
                    slot: 10,
                    item: 400039,
                    cards: [0, 0, 0, 300066],
                    refine: 0,
                    grade: 0,
                    random_options: vec![],
                    unparsed_options: vec![],
                }],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(imported.project.details.selected_buffs, expected);
        let saved = imported.project.encode().unwrap();
        let project = ro_core::core::io::project_json::NativeProject::decode(&saved).unwrap();
        if status == 461 {
            assert_eq!(
                project.details.selected_buff_levels.get(&expected[0]),
                Some(&3)
            );
            let blank = Build {
                job_id: 4307,
                equipment: vec![],
                skills: vec![],
                target: None,
            };
            let extras = ro_core::special::CharacterExtras::try_from(&project.details).unwrap();
            let result = runtime
                .calculate_character_with_extras(
                    CharacterRequest {
                        build: &blank,
                        base_level: 260,
                        job_level: 60,
                        base_stats: StatVector::default(),
                        include_job_bonus: true,
                        hp: PoolInput::default(),
                        sp: PoolInput::default(),
                        use_logout_values: false,
                        selected_buffs: &expected,
                        notes: &[],
                        attack_selections: &[],
                        dynamic_skills: &[],
                        rune: None,
                        target: None,
                        traced: true,
                    },
                    &ro_core::special::CharacterExtras {
                        selected_buff_levels: extras.selected_buff_levels,
                        ..Default::default()
                    },
                )
                .unwrap();
            assert_eq!(selected_mastery(&result.effects), 30.0);
            assert!(!result.enabled_skills.contains_key(&2478));
        } else {
            assert!(project.details.selected_buff_levels.is_empty());
        }
    }
}

/// Private replay inputs are intentionally excluded from the repository.
#[test]
#[ignore = "requires user-provided RRF directory (RO_BUFF_RRF_DIR)"]
fn supplied_replays_confirm_status_identity_and_level() {
    use ro_core::core::io::{
        adapters::rrf_project::from_snapshot,
        rrf::{import::observe, read},
    };
    let runtime = runtime();
    let directory = std::env::var("RO_BUFF_RRF_DIR").unwrap();
    for (file, status, level) in [
        ("teset.rrf", 461, Some(3)),
        ("te3.rrf", 461, Some(3)),
        ("test.rrf", 461, Some(3)),
        ("all.rrf", 31, None),
    ] {
        let snapshot = read(&std::fs::read(Path::new(&directory).join(file)).unwrap()).unwrap();
        let observation = observe(&snapshot);
        assert!(observation.active_efst.contains(&status));
        assert_eq!(observation.efst_levels.get(&status).copied(), level);
        let imported = from_snapshot(&runtime, &snapshot).unwrap();
        let buff = runtime.buffs.restore_status_ids(&[status])[0];
        assert!(imported.project.details.selected_buffs.contains(&buff));
        assert_eq!(
            imported
                .project
                .details
                .selected_buff_levels
                .get(&buff)
                .copied(),
            level
        );
    }
}
