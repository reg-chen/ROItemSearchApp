use ro_core::aggregation::AggregateUnit;
use ro_core::buffs::{BuffCatalog, BuffId};
use ro_core::effects::Metric;
use ro_core::eval::{Context, ContextInputs, Value};
use ro_core::loadout::{CharacterEvaluation, LoadoutCatalog};
use ro_core::stats::{CharacterStatInputs, JobCatalog, StatVector};
use ro_core::{Equipment, Id, ItemId};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::num::NonZeroU64;
use std::path::Path;

#[derive(Deserialize)]
struct Oracle {
    blocks: HashMap<u64, String>,
    base: StatVector,
    job: u32,
    get: HashMap<u32, i128>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    gear: bool,
    learned: Vec<(u32, i128)>,
    selected: Vec<String>,
    phases: Vec<StatVector>,
    enabled: HashMap<u32, i128>,
    used: HashSet<u32>,
    parameters: Vec<(u32, String, f64)>,
    buckets: Vec<([String; 4], f64)>,
    perfect_size: bool,
}

fn gear() -> [Equipment; 1] {
    [Equipment {
        slot: 4,
        item: ItemId(Id::Official(NonZeroU64::MIN)),
        refine: 0,
        grade: 0,
        cards: vec![],
        enchants: vec![],
    }]
}

#[test]
#[ignore = "requires frozen data and buff_reference.py"]
fn frozen_buff_stages() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let data = BuffCatalog::load(
        root.join("data/json/buff_entries.json"),
        root.join("../data/skillbuff.lua"),
    )
    .unwrap();
    assert_eq!(data.selected_ids().count(), 205);
    assert_eq!(data.passive_ids().count(), 42);
    let expected: Oracle =
        serde_json::from_slice(&std::fs::read(root.join("target/reference/buffs.json")).unwrap())
            .unwrap();
    assert_eq!(expected.cases.len(), 333);
    let jobs = JobCatalog::load(root.join("data/json/jobs.json")).unwrap();
    let items = LoadoutCatalog::read(&expected.blocks).unwrap();
    let equipment = gear();
    let mut context = Context::default();
    for case in expected.cases {
        let inputs = ContextInputs {
            get_values: expected
                .get
                .iter()
                .map(|(&k, &v)| (k, Value::Int(v)))
                .collect(),
            learned_skills: case.learned.iter().copied().collect(),
            ..Default::default()
        };
        let order: Vec<_> = case.learned.iter().map(|&(id, _)| id).collect();
        let selected: Vec<_> = case
            .selected
            .iter()
            .map(|id| BuffId::parse(id).unwrap())
            .collect();
        let request = || CharacterEvaluation {
            gear: if case.gear { &equipment } else { &[] },
            stats: CharacterStatInputs {
                job_id: expected.job,
                base: expected.base,
                include_job_bonus: true,
            },
            jobs: &jobs,
            context_inputs: &inputs,
            learned_skill_order: Some(&order),
            selected_buffs: &selected,
            traced: false,
        };
        let result = items
            .evaluate_character_with_buffs(request(), &data, &mut context)
            .unwrap_or_else(|err| panic!("{}: {err}", case.name));
        assert_eq!(
            [
                result.after_equipment.total,
                result.before_deferred.total,
                result.character.final_stats.total
            ],
            case.phases.as_slice(),
            "{} stats",
            case.name
        );
        assert_eq!(
            context.enabled_skills, case.enabled,
            "{} learned",
            case.name
        );
        assert_eq!(context.used_skills, case.used, "{} used", case.name);
        let mut actual = BTreeMap::new();
        for bucket in &result.effects.totals {
            if let Metric::Parameter(id) = bucket.key.metric {
                let unit = match bucket.key.unit {
                    AggregateUnit::Percent => "%",
                    AggregateUnit::Flat => "",
                    _ => unreachable!(),
                };
                *actual.entry((id, unit.to_owned())).or_insert(0.0) += bucket.exact.as_f64();
            }
        }
        let expected: BTreeMap<_, _> = case
            .parameters
            .into_iter()
            .map(|(id, unit, value)| ((id, unit), value))
            .collect();
        assert_eq!(actual, expected, "{} parameters", case.name);
        let actual: BTreeMap<_, _> = result
            .effects
            .totals
            .iter()
            .map(|bucket| {
                (
                    [
                        format!("{:?}", bucket.key.metric),
                        format!("{:?}", bucket.key.target),
                        format!("{:?}", bucket.key.direction),
                        format!("{:?}", bucket.key.unit),
                    ],
                    bucket.exact.as_f64(),
                )
            })
            .collect();
        let expected: BTreeMap<_, _> = case.buckets.into_iter().collect();
        assert_eq!(actual, expected, "{} effect buckets", case.name);
        assert_eq!(
            result
                .effects
                .flags
                .contains(&ro_core::effects::Flag::PerfectSizeModifier),
            case.perfect_size,
            "{} perfect size",
            case.name
        );
        let mut fresh_context = Context::default();
        let fresh = items
            .evaluate_character_with_buffs(request(), &data, &mut fresh_context)
            .unwrap();
        assert_eq!(
            fresh.character, result.character,
            "{} fresh stats",
            case.name
        );
        assert_eq!(fresh.buffs, result.buffs, "{} fresh buffs", case.name);
        assert_eq!(fresh_context, context, "{} fresh context", case.name);
    }
}

#[test]
fn stable_buff_identity_and_selection() {
    let data = BuffCatalog::read(include_bytes!("../data/json/buff_entries.json"), "").unwrap();
    let ids: Vec<_> = data.selected_ids().collect();
    let first = ids[0];
    let second = ids[1];
    assert!(data.validate_selection(&[first]).is_ok());
    assert!(data.validate_selection(&[first, first]).is_err());
    assert!(data.validate_selection(&[first, second]).is_err());
    let unknown = BuffId::parse("custom:00000000000000000000000000000001").unwrap();
    assert!(data.validate_selection(&[unknown]).is_err());
    let serialized = serde_json::to_string(&first).unwrap();
    assert_eq!(serde_json::from_str::<BuffId>(&serialized).unwrap(), first);
    assert!(
        serde_json::from_str::<BuffId>(r#""custom:00000000000000000000000000000000""#).is_err()
    );
}
