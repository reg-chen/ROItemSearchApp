use ro_core::aggregation::aggregate;
use ro_core::effects::{Direction, Metric, Sign, Unit};
use ro_core::eval::{Context, ContextInputs, Value};
use ro_core::execute::{EvaluatedAction, Event, Report, ResolvedModifier, ResolvedTarget, Source};
use ro_core::item_metadata::{ItemField, ItemMetadata};
use ro_core::loadout::LoadoutCatalog;
use ro_core::stats::{
    CharacterStatInputs, JobCatalog, Stat, StatBreakdown, StatVector, StaticStats,
};
use ro_core::{Equipment, Id, ItemId};
use serde::Deserialize;
use std::collections::HashMap;
use std::num::NonZeroU64;

fn static_stats(block: &str) -> StaticStats {
    ItemMetadata::parse(block).unwrap().static_stats()
}

fn item(id: u64) -> ItemId {
    ItemId(Id::Official(NonZeroU64::new(id).unwrap()))
}

fn gear() -> [Equipment; 2] {
    [
        Equipment {
            slot: 10,
            item: item(1),
            refine: 0,
            grade: 0,
            cards: vec![Some(item(3)), Some(item(3))],
            enchants: vec![Some(item(3))],
        },
        Equipment {
            slot: 2,
            item: item(2),
            refine: 0,
            grade: 0,
            cards: vec![],
            enchants: vec![],
        },
    ]
}

fn event(stat: Stat, raw: i128, tenths: bool) -> Event {
    Event {
        source: Source {
            origin: ro_core::effects::EffectOrigin::Item(NonZeroU64::MIN),
            line: 1,
            source: "test".into(),
        },
        action: EvaluatedAction::Modify(ResolvedModifier {
            metric: Metric::Parameter(stat.parameter_id()),
            target: ResolvedTarget::Global,
            direction: Direction::Neutral,
            unit: if tenths {
                Unit::TenthsExact
            } else {
                Unit::Flat
            },
            sign: Sign::Add,
            raw_value: raw,
            numerator: raw,
            divisor: if tenths { 10 } else { 1 },
        }),
    }
}

#[test]
fn stat_index_layouts_and_initial_context() {
    let armor =
        static_stats(r#"Type = "armor", Stat = {0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16}"#);
    assert_eq!(armor.values.0, [1, 5, 3, 2, 4, 6, 11, 13, 14, 12, 15, 16]);
    let melee =
        static_stats(r#"Type = "Mweapon", Stat = {0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16}"#);
    assert_eq!(melee.values.0, [4, 8, 6, 5, 7, 9, 11, 13, 14, 12, 15, 16]);
    let ranged = static_stats(r#"Type = "Rweapon", Stat = {0,1,2,3,4,5,6,7,8,9,10,11,12,13,14}"#);
    assert_eq!(ranged.values.0, [2, 6, 4, 3, 5, 7, 9, 11, 12, 10, 13, 14]);
    assert_eq!(static_stats("Stat = {0,1,,3}").values.get(Stat::Vit), 3);
    assert_eq!(
        static_stats(r#"Type = "ammo", Stat = {0,1,2,3,4,5,6}"#).values,
        StatVector::default()
    );

    let jobs = JobCatalog::read(include_str!("../data/json/jobs.json")).unwrap();
    assert_eq!(jobs.len(), 22);
    let job = jobs.get(4255).unwrap();
    assert_eq!(job.bonus.get(Stat::Int), 15);
    let zero = StatVector::default();
    let initial =
        StatBreakdown::new(StatVector([10; 12]), job.bonus, armor.values, armor.values).unwrap();
    let mut context = Context::default();
    initial.sync(&mut context);
    assert_eq!(context.variables["skill_focus_AGI"], Value::Int(22));
    assert_eq!(context.get_values[&32], Value::Int(10));
    let effects = aggregate(&[Report {
        events: vec![event(Stat::Str, -6, true), event(Stat::Str, -6, true)],
        ..Report::default()
    }])
    .unwrap();
    let final_stats = initial.with_effects(&effects).unwrap();
    assert_eq!(final_stats.equip.get(Stat::Str), -1);
    assert_eq!(final_stats.total.get(Stat::Str), 10);
    assert_eq!(final_stats.focus, initial.focus);
    assert_eq!(final_stats.base_equip, armor.values);
    assert_eq!(
        StatBreakdown::new(zero, zero, zero, zero).unwrap().total,
        zero
    );
}

#[derive(Deserialize)]
struct JobRow {
    id: u32,
    bonus: StatVector,
    pure_jobs: Vec<u32>,
}

#[derive(Deserialize)]
struct Stage {
    job_id: u32,
    include: bool,
    expected: StatBreakdown,
}

#[derive(Deserialize)]
struct Real {
    case: String,
    job_id: u32,
    entries: Vec<Vec<(i128, bool)>>,
    main_gear: Vec<(u16, u64)>,
    expected: StatBreakdown,
}

#[derive(Deserialize)]
struct Reference {
    jobs: Vec<JobRow>,
    #[serde(rename = "static")]
    static_stats: HashMap<u64, StatVector>,
    metadata: HashMap<u64, [i128; 5]>,
    blocks: HashMap<u64, String>,
    base: StatVector,
    stages: Vec<Stage>,
    real: Vec<Real>,
}

#[test]
#[ignore = "requires frozen Python stat_reference.py output"]
fn frozen_stat_reference() {
    let read = |name| {
        std::fs::read_to_string(format!(
            "{}/target/reference/{name}.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    };
    let reference: Reference = serde_json::from_str(&read("stats")).unwrap();
    let raw: HashMap<u64, String> = serde_json::from_str(&read("equipment_blocks")).unwrap();
    let jobs = JobCatalog::read(include_str!("../data/json/jobs.json")).unwrap();
    assert_eq!(jobs.len(), reference.jobs.len());
    for row in reference.jobs {
        let job = jobs.get(row.id).unwrap();
        assert_eq!(job.bonus, row.bonus, "job {}", row.id);
        assert_eq!(job.pure_jobs, row.pure_jobs, "job {}", row.id);
    }
    assert_eq!(raw.len(), reference.static_stats.len());
    assert!(raw.len() > 10_000);
    for (&id, block) in &raw {
        let metadata =
            ItemMetadata::parse(block).unwrap_or_else(|error| panic!("item {id}: {error}"));
        assert_eq!(
            metadata.static_stats().values,
            reference.static_stats[&id],
            "item {id}"
        );
        let fields = [
            ItemField::WeaponLevel,
            ItemField::ArmorLevel,
            ItemField::WeaponClass,
            ItemField::WeaponAtk,
            ItemField::WeaponMatk,
        ];
        assert_eq!(
            fields.map(|field| metadata.value_or_zero(field)),
            reference.metadata[&id],
            "item {id} metadata"
        );
    }
    let catalog = LoadoutCatalog::read(&reference.blocks).unwrap();
    assert_eq!(reference.stages.len(), 4);
    for stage in reference.stages {
        let mut context = Context::default();
        let result = catalog
            .evaluate_character_stats(
                &gear(),
                CharacterStatInputs {
                    job_id: stage.job_id,
                    base: reference.base,
                    include_job_bonus: stage.include,
                },
                &jobs,
                &ContextInputs::default(),
                &mut context,
                true,
            )
            .unwrap();
        assert_eq!(
            result.final_stats, stage.expected,
            "job {}, bonus {}",
            stage.job_id, stage.include
        );
        assert_eq!(result.initial.focus, result.final_stats.focus);
        assert_eq!(
            context.variables["total_STR"],
            Value::Int(stage.expected.total.get(Stat::Str))
        );
        assert_eq!(
            context.variables["skill_focus_AGI"],
            Value::Int(stage.expected.focus.get(Stat::Agi))
        );
    }
    assert_eq!(reference.real.len(), 41);
    let real_catalog = LoadoutCatalog::read(&raw).unwrap();
    for case in reference.real {
        let expected = case.expected;
        let job = jobs.get(case.job_id).unwrap();
        assert!(
            expected.job == job.bonus || expected.job == StatVector::default(),
            "{}",
            case.case
        );
        let primary: Vec<_> = case
            .main_gear
            .into_iter()
            .map(|(slot, id)| Equipment {
                slot,
                item: item(id),
                refine: 0,
                grade: 0,
                cards: vec![],
                enchants: vec![],
            })
            .collect();
        let initial = real_catalog
            .initial_character_stats(
                &primary,
                CharacterStatInputs {
                    job_id: case.job_id,
                    base: expected.base,
                    include_job_bonus: expected.job == job.bonus,
                },
                &jobs,
            )
            .unwrap();
        assert_eq!(initial.base_equip, expected.base_equip, "{}", case.case);
        assert_eq!(initial.focus, expected.focus, "{}", case.case);
        assert_eq!(case.entries.len(), 12);
        let events = Stat::ALL
            .into_iter()
            .zip(case.entries)
            .flat_map(|(stat, values)| {
                values
                    .into_iter()
                    .map(move |(value, tenths)| event(stat, value, tenths))
            })
            .collect();
        let effects = aggregate(&[Report {
            events,
            ..Report::default()
        }])
        .unwrap();
        assert_eq!(
            initial.with_effects(&effects).unwrap(),
            expected,
            "{}",
            case.case
        );
    }
}

#[test]
fn character_stat_recalculation_matches_fresh_context_on_job_and_gear_switch() {
    let blocks = HashMap::from([
        (1, "Type = \"armor\", Stat = {0,5,0,0,0,0,0,0,0,0,1}\nOnStartEquip = function()\nEnableSkill(5227, 5)\nSetInvestigate()\nAddExtParam(1, 103, total_STR)\nend".into()),
        (2, "OnStartEquip = function()\nAddExtParam(1, 103, GetSkillLevel(5227))\nend".into()),
    ]);
    let catalog = LoadoutCatalog::read(&blocks).unwrap();
    let jobs = JobCatalog::read(include_str!("../data/json/jobs.json")).unwrap();
    let pieces = [
        Equipment {
            slot: 10,
            item: item(1),
            refine: 0,
            grade: 0,
            cards: vec![],
            enchants: vec![],
        },
        Equipment {
            slot: 2,
            item: item(2),
            refine: 0,
            grade: 0,
            cards: vec![],
            enchants: vec![],
        },
    ];
    let context_inputs = ContextInputs {
        learned_skills: HashMap::from([(28, 1)]),
        ..ContextInputs::default()
    };
    let mut reused = Context::default();
    for (gear, job_id, base, include_job_bonus) in [
        (&pieces[..], 4255, StatVector([50; 12]), true),
        (&pieces[1..], 4255, StatVector([50; 12]), true),
        (&pieces[..0], 4252, StatVector([20; 12]), false),
        (&pieces[..], 4252, StatVector([70; 12]), true),
    ] {
        let inputs = CharacterStatInputs {
            job_id,
            base,
            include_job_bonus,
        };
        let mut fresh = Context::default();
        let actual = catalog
            .evaluate_character_stats(gear, inputs, &jobs, &context_inputs, &mut reused, true)
            .unwrap();
        let expected = catalog
            .evaluate_character_stats(gear, inputs, &jobs, &context_inputs, &mut fresh, true)
            .unwrap();
        assert_eq!(actual, expected);
        assert_eq!(reused, fresh);
        assert_eq!(
            reused.pure_jobs,
            jobs.get(job_id)
                .unwrap()
                .pure_jobs
                .iter()
                .copied()
                .collect()
        );
        if gear.len() < 2 {
            assert_eq!(actual.initial.base_equip, StatVector::default());
            assert!(!reused.enabled_skills.contains_key(&5227));
            assert!(!reused.used_skills.contains(&266));
        }
    }
}
