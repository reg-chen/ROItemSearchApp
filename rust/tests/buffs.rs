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

#[test]
fn source_backed_npc_buffs_are_additive_only_for_matching_target() {
    use ro_core::effects::{DamageKind, SelectorKind};
    use ro_core::execute::ResolvedTarget;
    let data = BuffCatalog::read_with_npc(
        include_bytes!("../data/json/buff_entries.json"),
        include_bytes!("../data/json/npc_buffs.json"),
        "",
    )
    .unwrap();
    assert_eq!(data.selected_ids().count(), 215);
    assert_eq!(data.displays().filter(|b| b.category == "npc").count(), 12);
    // All seven statuses may be selected together. Both former DAIDAI
    // categories are migrated without changing their existing IDs/effects.
    let seven = data.restore_legacy_ids(&(1462..=1468).collect::<Vec<_>>());
    assert_eq!(seven.len(), 7);
    let diamonds = data.restore_legacy_ids(&[1481, 1482, 1483]);
    assert_eq!(diamonds.len(), 3);
    let selected = seven.iter().chain(&diamonds).copied().collect::<Vec<_>>();
    let jobs = JobCatalog::load(Path::new(env!("CARGO_MANIFEST_DIR")).join("data/json/jobs.json"))
        .unwrap();
    let items = LoadoutCatalog::read(&HashMap::new()).unwrap();
    let calculate = |target: Option<u32>| {
        let inputs = ContextInputs {
            target_monster_id: target,
            ..Default::default()
        };
        let input = CharacterEvaluation {
            gear: &[],
            stats: CharacterStatInputs {
                job_id: 4307,
                base: StatVector::default(),
                include_job_bonus: true,
            },
            jobs: &jobs,
            context_inputs: &inputs,
            learned_skill_order: None,
            selected_buffs: &selected,
            traced: true,
        };
        items
            .evaluate_character_with_buffs(input, &data, &mut Context::default())
            .unwrap()
            .effects
    };
    let totals = calculate(Some(22436));
    let exact = |totals: &ro_core::aggregation::AggregatedEffects, metric, target| {
        totals
            .totals
            .iter()
            .filter(|row| row.key.metric == metric && row.key.target == target)
            .map(|row| row.exact.as_f64())
            .sum::<f64>()
    };
    for (parameter, value) in [(207, 10.0), (140, 10.0), (167, -10.0)] {
        assert_eq!(
            exact(
                &totals,
                Metric::Parameter(parameter),
                ResolvedTarget::Global
            ),
            value
        );
    }
    assert_eq!(
        exact(&totals, Metric::VariableCast, ResolvedTarget::Global),
        -10.0
    );
    for race in 0..=9 {
        for kind in [DamageKind::Physical, DamageKind::Magical] {
            assert_eq!(
                exact(
                    &totals,
                    Metric::Damage(kind),
                    ResolvedTarget::Selected(SelectorKind::Race, race)
                ),
                15.0
            );
        }
    }
    for (target, eligible) in [
        (Some(22436), true),
        (Some(22395), true),
        (Some(22383), true),
        (Some(22140), true),
        (Some(22192), true),
        (Some(22216), true),
        (Some(22438), false),
        (Some(22404), false),
        (Some(22394), false),
        (Some(1002), false),
        (None, false),
    ] {
        let totals = calculate(target);
        assert_eq!(
            exact(
                &totals,
                Metric::Damage(DamageKind::SpecificMonsterPhysical),
                ResolvedTarget::Global
            ),
            if eligible { 35.0 } else { 0.0 },
            "{target:?}"
        );
        assert_eq!(
            exact(
                &totals,
                Metric::Damage(DamageKind::SpecificMonsterMagical),
                ResolvedTarget::Global
            ),
            if eligible { 20.0 } else { 0.0 },
            "{target:?}"
        );
    }
}

#[test]
fn diamond_monster_ids_match_frozen_navigation_and_exclude_mvp() {
    // Independent source reconstruction: original frozen navigation parser
    // uses low 16 bits of the fourth field for class ID, type 301 for MVP.
    let source = include_str!("../../data/navi_mob_tw.lub");
    let pattern = regex::Regex::new(
        r#"(?m)^\s*\{ "([^"]+)", \d+, (\d+), (\d+), "[^"]+", "[^"]+", \d+, \d+ \},?\s*$"#,
    )
    .unwrap();
    let rows = pattern
        .captures_iter(source)
        .map(|m| {
            (
                m[1].to_owned(),
                m[2].parse::<u32>().unwrap(),
                m[3].parse::<u32>().unwrap() & 0xffff,
            )
        })
        .collect::<Vec<_>>();
    let mvp = rows
        .iter()
        .filter(|(_, kind, _)| *kind == 301)
        .map(|(_, _, id)| *id)
        .collect::<HashSet<_>>();
    let document: serde_json::Value =
        serde_json::from_str(include_str!("../data/json/npc_buffs.json")).unwrap();
    let mut all = HashSet::new();
    for (status, maps, count) in [
        (1483, vec!["cmd_bhole", "moc_akhet", "nif_fild03"], 28),
        (1481, vec!["bl_depth1"], 16),
        (1482, vec!["for_dun01", "for_dun02"], 32),
    ] {
        let expected = rows
            .iter()
            .filter(|(map, kind, id)| {
                maps.contains(&map.as_str()) && *kind == 300 && !mvp.contains(id)
            })
            .map(|(_, _, id)| *id)
            .collect::<HashSet<_>>();
        let entry = document["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["buff_ids"] == serde_json::json!([status]))
            .unwrap();
        let actual: HashSet<u32> =
            serde_json::from_value(entry["target_monster_ids"].clone()).unwrap();
        assert_eq!(actual, expected);
        assert_eq!(actual.len(), count);
        assert!(actual.is_disjoint(&mvp));
        for id in actual {
            assert!(all.insert(id));
        }
    }
    assert_eq!(all.len(), 76);
}
