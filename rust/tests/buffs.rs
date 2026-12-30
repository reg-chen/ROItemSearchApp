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

// Source-backed deviations from the frozen Python catalog, not exceptions in
// the calculation engine. See official notices 3932 / 216252 and item IDs
// 12883, 23899, 14886, 14887. Compare every other field to the untouched oracle.
const ALL_STAT_FOODS: [&str; 2] = [
    "custom:2d69467e53385de0b910cd9abfe13230",
    "custom:09b5ec0830555a2b8c6b6d561befefb8",
];

fn assert_effect_delta<K: Ord + std::fmt::Debug>(
    actual: &mut BTreeMap<K, f64>,
    frozen: &BTreeMap<K, f64>,
    key: K,
    delta: f64,
    case: &str,
) {
    let baseline = frozen.get(&key).copied().unwrap_or(0.0);
    assert_eq!(
        actual.get(&key).copied().unwrap_or(0.0) - baseline,
        delta,
        "{case}: reviewed source-backed delta {key:?}"
    );
    if let Some(&value) = frozen.get(&key) {
        actual.insert(key, value);
    } else {
        actual.remove(&key);
    }
}

#[test]
#[ignore = "requires frozen data and buff_reference.py"]
fn frozen_buff_stages() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let data = BuffCatalog::load(
        root.join("fixtures/migrated_catalogs/buff_entries.json"),
        root.join("../data/skillbuff.lua"),
    )
    .unwrap();
    assert_eq!(data.selected_ids().count(), 226);
    assert_eq!(data.passive_ids().count(), 42);
    let expected: Oracle =
        serde_json::from_slice(&std::fs::read(root.join("target/reference/buffs.json")).unwrap())
            .unwrap();
    assert_eq!(expected.cases.len(), 333);
    let jobs = JobCatalog::load(root.join("data/json/jobs.json")).unwrap();
    let items = LoadoutCatalog::read(&expected.blocks).unwrap();
    let equipment = gear();
    let mut context = Context::default();
    let mut corrected_cases = 0;
    for case in expected.cases {
        let corrected = ALL_STAT_FOODS.contains(&case.name.as_str());
        let perfume = case.name == "custom:fb3943eb2d0e51618c01ddbdea14afa4";
        let infinity = case.name == "custom:6ba4053c7cbb504ba6b156ce99bae671";
        let tyr = case.name == "custom:ad79da120c9254b0b8b1c484f3edbf6e";
        if corrected {
            assert_eq!(case.selected, vec![case.name.clone()]);
            corrected_cases += 1;
        }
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
        let mut phases = [
            result.after_equipment.total,
            result.before_deferred.total,
            result.character.final_stats.total,
        ];
        if corrected {
            // Food executes in the selected-buff stage, not the earlier
            // equipment phase. Assert exact delta for the six base stats.
            for (actual, frozen) in phases[1..].iter_mut().zip(&case.phases[1..]) {
                for (value, baseline) in actual.0[..6].iter_mut().zip(&frozen.0[..6]) {
                    assert_eq!(*value - *baseline, 10, "{} basic stat", case.name);
                    *value -= 10;
                }
            }
        }
        assert_eq!(phases, case.phases.as_slice(), "{} stats", case.name);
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
        if corrected {
            for param in 103..=108 {
                assert_effect_delta(
                    &mut actual,
                    &expected,
                    (param, String::new()),
                    10.0,
                    &case.name,
                );
            }
        }
        if tyr {
            for param in [49, 50] {
                assert_effect_delta(
                    &mut actual,
                    &expected,
                    (param, String::new()),
                    30.0,
                    &case.name,
                );
            }
        }
        assert_eq!(actual, expected, "{} parameters", case.name);
        let mut actual: BTreeMap<_, _> = result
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
        if corrected {
            for param in 103..=108 {
                let key = [
                    format!("Parameter({param})"),
                    "Global".to_owned(),
                    "Neutral".to_owned(),
                    "Flat".to_owned(),
                ];
                assert_effect_delta(&mut actual, &expected, key, 10.0, &case.name);
            }
        }
        if perfume {
            for (metric, delta) in [("SpConsumption", -5.0), ("FixedCast", -30.0)] {
                let key = [
                    metric.to_owned(),
                    "Global".to_owned(),
                    "Neutral".to_owned(),
                    "Percent".to_owned(),
                ];
                assert_effect_delta(&mut actual, &expected, key, delta, &case.name);
            }
        }
        if tyr {
            for param in [49, 50] {
                let key = [
                    format!("Parameter({param})"),
                    "Global".to_owned(),
                    "Neutral".to_owned(),
                    "Flat".to_owned(),
                ];
                assert_effect_delta(&mut actual, &expected, key, 30.0, &case.name);
            }
        }
        if infinity {
            assert!(result
                .effects
                .flags
                .contains(&ro_core::effects::Flag::UninterruptibleCast));
        }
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
    assert_eq!(corrected_cases, ALL_STAT_FOODS.len());
}

#[test]
fn almighty_and_ultimate_food_grant_only_six_base_stats() {
    let data = BuffCatalog::read(
        include_bytes!("../fixtures/migrated_catalogs/buff_entries.json"),
        "",
    )
    .unwrap();
    let foods = ALL_STAT_FOODS.map(|id| BuffId::parse(id).unwrap());
    assert_eq!(data.restore_legacy_ids(&[1034]), vec![foods[0]]);
    assert_eq!(data.restore_legacy_ids(&[685]), vec![foods[1]]);
    assert!(data.validate_selection(&foods).is_err());
    let mall = data.restore_legacy_ids(&[241])[0];
    let alchemist = data.restore_legacy_ids(&[491])[0];
    assert!(data.validate_selection(&[foods[0], mall]).is_err());
    assert!(data.validate_selection(&[foods[1], alchemist]).is_ok());
    let jobs = JobCatalog::load(Path::new(env!("CARGO_MANIFEST_DIR")).join("data/json/jobs.json"))
        .unwrap();
    let items = LoadoutCatalog::read(&HashMap::new()).unwrap();
    let inputs = ContextInputs::default();
    let calculate = |selected: &[BuffId]| {
        items
            .evaluate_character_with_buffs(
                CharacterEvaluation {
                    gear: &[],
                    stats: CharacterStatInputs {
                        job_id: 4307,
                        base: StatVector([10, 20, 30, 40, 50, 60, 7, 8, 9, 10, 11, 12]),
                        include_job_bonus: true,
                    },
                    jobs: &jobs,
                    context_inputs: &inputs,
                    learned_skill_order: None,
                    selected_buffs: selected,
                    traced: true,
                },
                &data,
                &mut Context::default(),
            )
            .unwrap()
    };
    let before = calculate(&[]);
    for food in foods {
        let after = calculate(&[food]);
        assert_eq!(after.after_equipment.total, before.after_equipment.total);
        let mut expected = before.character.final_stats.total;
        for value in &mut expected.0[..6] {
            *value += 10;
        }
        assert_eq!(after.character.final_stats.total, expected);
        let totals: BTreeMap<_, _> = after
            .effects
            .totals
            .iter()
            .filter_map(|entry| match entry.key.metric {
                Metric::Parameter(id) => Some((id, entry.exact.as_f64())),
                _ => None,
            })
            .collect();
        assert_eq!(totals.len(), 8);
        assert_eq!(totals[&41], 30.0);
        assert_eq!(totals[&200], 30.0);
        for stat in 103..=108 {
            assert_eq!(totals[&stat], 10.0);
        }
        assert_eq!(calculate(&[]).character, before.character);
    }
}

#[test]
fn combined_consumables_select_existing_statuses_once() {
    let data = BuffCatalog::read(
        include_bytes!("../fixtures/migrated_catalogs/buff_entries.json"),
        "",
    )
    .unwrap();
    let presets = data.selection_presets();
    assert_eq!(presets.len(), 2);
    let basic = presets.iter().find(|row| row.item_id == 102128).unwrap();
    let enhanced = presets.iter().find(|row| row.item_id == 100906).unwrap();
    assert_eq!(basic.member_ids.len(), 3);
    assert_eq!(enhanced.member_ids.len(), 5);
    assert_eq!(basic.seconds, 3600);
    assert_eq!(enhanced.unmodeled_effects.len(), 5);
    let individual = data.restore_legacy_ids(&[996, 867, 1065, 685, 796]);
    let expected: HashSet<_> = individual.iter().copied().collect();
    assert_eq!(
        enhanced.member_ids.iter().copied().collect::<HashSet<_>>(),
        expected
    );
    assert!(basic
        .member_ids
        .iter()
        .all(|id| enhanced.member_ids.contains(id)));
    let overlapping: Vec<_> = basic
        .member_ids
        .iter()
        .chain(&enhanced.member_ids)
        .copied()
        .collect();
    assert!(data.validate_selection(&overlapping).is_err());
    let jobs = JobCatalog::load(Path::new(env!("CARGO_MANIFEST_DIR")).join("data/json/jobs.json"))
        .unwrap();
    let items = LoadoutCatalog::read(&HashMap::new()).unwrap();
    let inputs = ContextInputs::default();
    let compute = |selected: &[BuffId]| {
        items
            .evaluate_character_with_buffs(
                CharacterEvaluation {
                    gear: &[],
                    stats: CharacterStatInputs {
                        job_id: 4307,
                        base: StatVector::default(),
                        include_job_bonus: true,
                    },
                    jobs: &jobs,
                    context_inputs: &inputs,
                    learned_skill_order: None,
                    selected_buffs: selected,
                    traced: true,
                },
                &data,
                &mut Context::default(),
            )
            .unwrap()
    };
    let basic = compute(&basic.member_ids);
    let enhanced = compute(&enhanced.member_ids);
    let manual = compute(&individual);
    assert_eq!(enhanced.character.final_stats, manual.character.final_stats);
    let metrics = |effects: &ro_core::aggregation::AggregatedEffects| {
        effects
            .totals
            .iter()
            .map(|row| (format!("{:?}", row.key), row.exact.as_f64()))
            .collect::<BTreeMap<_, _>>()
    };
    assert_eq!(metrics(&enhanced.effects), metrics(&manual.effects));
    let exact = |effects: &ro_core::aggregation::AggregatedEffects, metric, unit| {
        effects
            .totals
            .iter()
            .filter(|row| row.key.metric == metric && row.key.unit == unit)
            .map(|row| row.exact.as_f64())
            .sum::<f64>()
    };
    for (metric, value) in [(45, 500.0), (47, 200.0), (41, 30.0), (200, 30.0)] {
        let actual = exact(
            &basic.effects,
            Metric::Parameter(metric),
            AggregateUnit::Flat,
        );
        assert_eq!(actual, value);
    }
    for (metric, value) in [(41, 80.0), (200, 80.0), (49, 60.0), (50, 60.0)] {
        assert_eq!(
            exact(
                &enhanced.effects,
                Metric::Parameter(metric),
                AggregateUnit::Flat
            ),
            value
        );
    }
    for result in [&basic, &enhanced] {
        assert_eq!(
            exact(&result.effects, Metric::FixedCast, AggregateUnit::Percent),
            -30.0
        );
        assert_eq!(
            exact(
                &result.effects,
                Metric::SpConsumption,
                AggregateUnit::Percent
            ),
            -5.0
        );
        assert!(result
            .effects
            .flags
            .contains(&ro_core::effects::Flag::UninterruptibleCast));
    }
}

#[test]
fn stable_buff_identity_and_selection() {
    let data = BuffCatalog::read(
        include_bytes!("../fixtures/migrated_catalogs/buff_entries.json"),
        "",
    )
    .unwrap();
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
    let data = BuffCatalog::read(
        include_bytes!("../fixtures/migrated_catalogs/buff_entries.json"),
        "",
    )
    .unwrap();
    assert_eq!(data.selected_ids().count(), 226);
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
    let document: serde_json::Value = serde_json::from_str(include_str!(
        "../fixtures/migrated_catalogs/buff_entries.json"
    ))
    .unwrap();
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
        let entry = document["custom_entries"]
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

#[test]
fn concentration_focus_excludes_nonintrinsic_equipment_and_other_buffs() {
    use ro_core::stats::Stat;

    // Synthetic equipment isolates intrinsic fields from regular effect
    // programs, refinement, attachments and set bonuses.
    let items = LoadoutCatalog::read(&HashMap::from([
        (
            1,
            r#"Type = "armor"
Stat = {0,0,0,0,30,20,0,0,0,0,1}
Combiitem = {5}
OnStartEquip = function()
AddExtParam(1, 104, GetRefineLevel(GetLocation()))
AddExtParam(1, 107, 40)
end"#
                .into(),
        ),
        (
            2,
            r#"Type = "armor"
OnStartEquip = function()
end"#
                .into(),
        ),
        (
            3,
            r#"OnStartEquip = function()
AddExtParam(1, 104, 25)
end"#
                .into(),
        ),
        (
            4,
            r#"OnStartEquip = function()
AddExtParam(1, 107, 30)
end"#
                .into(),
        ),
        (
            5,
            r#"Item = {1, 2}
OnStartEquip = function()
AddExtParam(1, 104, 20)
AddExtParam(1, 107, 20)
end"#
                .into(),
        ),
    ]))
    .unwrap();
    let mut primary = gear()[0].clone();
    primary.slot = 10;
    primary.refine = 12;
    primary.cards = vec![Some(ItemId(Id::Official(NonZeroU64::new(3).unwrap())))];
    primary.enchants = vec![Some(ItemId(Id::Official(NonZeroU64::new(4).unwrap())))];
    let secondary = Equipment {
        slot: 2,
        item: ItemId(Id::Official(NonZeroU64::new(2).unwrap())),
        refine: 0,
        grade: 0,
        cards: vec![],
        enchants: vec![],
    };
    let equipment = [primary.clone(), secondary];
    primary.refine = 0;
    primary.cards.clear();
    primary.enchants.clear();
    let intrinsic_only = [primary];
    let runtime = ro_core::core::io::runtime_catalog::RuntimeCatalog::load_with_embedded_profiles(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"),
    )
    .unwrap();
    let data = &runtime.buffs;
    let concentration = data.restore_legacy_ids(&[3])[0];
    let agi_buff = data.restore_legacy_ids(&[10012])[0];
    let dex_buff = data.restore_legacy_ids(&[10010])[0];
    let no_death = data.restore_legacy_ids(&[3043071])[0];
    let jobs = JobCatalog::read(include_str!("../data/json/jobs.json")).unwrap();
    let base = StatVector([1, 80, 1, 1, 120, 1, 0, 0, 0, 0, 0, 0]);
    let inputs = ContextInputs {
        learned_skills: HashMap::from([(43, 10), (45, 10), (29, 10)]),
        ..Default::default()
    };
    let no_owl = ContextInputs {
        learned_skills: HashMap::from([(45, 10), (29, 10)]),
        ..Default::default()
    };
    let calculate = |gear: &[Equipment],
                     context_inputs: &ContextInputs,
                     selected: &[BuffId],
                     context: &mut Context| {
        items
            .evaluate_character_with_buffs(
                CharacterEvaluation {
                    gear,
                    stats: CharacterStatInputs {
                        job_id: 4307,
                        base,
                        include_job_bonus: true,
                    },
                    jobs: &jobs,
                    context_inputs,
                    learned_skill_order: None,
                    selected_buffs: selected,
                    traced: true,
                },
                data,
                context,
            )
            .unwrap()
    };
    let mut context = Context::default();
    for gear in [&equipment[..], &intrinsic_only[..], &[]] {
        for base_buffs in [
            vec![],
            vec![agi_buff, dex_buff],
            vec![no_death],
            vec![no_death, agi_buff, dex_buff],
        ] {
            let mut with_focus = base_buffs.clone();
            with_focus.push(concentration);
            let before = calculate(gear, &inputs, &base_buffs, &mut context);
            let after = calculate(gear, &inputs, &with_focus, &mut context);
            let mut expected_focus = if gear.is_empty() {
                [85, 136]
            } else {
                [105, 166]
            };
            if base_buffs.contains(&no_death) {
                expected_focus = expected_focus.map(|value| value + 10);
            }
            for (stat, expected) in [Stat::Agi, Stat::Dex].into_iter().zip(expected_focus) {
                let prior = before.character.final_stats;
                let current = after.character.final_stats;
                assert_eq!(prior.focus.get(stat), expected);
                assert_eq!(current.focus.get(stat), expected);
                assert_eq!(
                    current.total.get(stat) - prior.total.get(stat),
                    expected * 12 / 100
                );
            }
            assert_eq!(before.after_equipment, after.after_equipment);
        }
    }
    let with_gear = calculate(&equipment, &inputs, &[], &mut context);
    assert_eq!(with_gear.after_equipment.equip.get(Stat::Agi), 77);
    assert_eq!(with_gear.after_equipment.equip.get(Stat::Dex), 120);
    let switched = calculate(&[], &no_owl, &[concentration], &mut context);
    let fresh = calculate(&[], &no_owl, &[concentration], &mut Context::default());
    assert_eq!(switched.character, fresh.character);
    assert_eq!(switched.buffs, fresh.buffs);
    assert_eq!(switched.character.final_stats.focus.get(Stat::Dex), 126);
}

/// Real TWRO observation: Lv.10 Concentration and Owl's Eye, with no-death
/// reward active. Use a synthetic aggregate-equivalent equipment program,
/// not the player's private RRF or full loadout. Verify both selection states.
#[test]
fn concentration_matches_confirmed_live_panel_delta() {
    use ro_core::stats::Stat;
    let items = LoadoutCatalog::read(&HashMap::from([(
        1,
        "Type = \"armor\"\nOnStartEquip = function()\nAddExtParam(1, 104, 5)\nAddExtParam(1, 107, 13)\nend".into(),
    )])).unwrap();
    let runtime = ro_core::core::io::runtime_catalog::RuntimeCatalog::load_with_embedded_profiles(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"),
    )
    .unwrap();
    let data = &runtime.buffs;
    let jobs = JobCatalog::read(include_str!("../data/json/jobs.json")).unwrap();
    let concentration = data.restore_legacy_ids(&[3])[0];
    let no_death = data.restore_legacy_ids(&[3043071])[0];
    let inputs = ContextInputs {
        learned_skills: HashMap::from([(43, 10), (45, 10)]),
        ..Default::default()
    };
    let calculate = |selected: &[BuffId], context: &mut Context| {
        items
            .evaluate_character_with_buffs(
                CharacterEvaluation {
                    gear: &gear(),
                    stats: CharacterStatInputs {
                        job_id: 4307,
                        base: StatVector([1, 80, 1, 1, 120, 1, 0, 0, 0, 0, 0, 0]),
                        include_job_bonus: true,
                    },
                    jobs: &jobs,
                    context_inputs: &inputs,
                    learned_skill_order: None,
                    selected_buffs: selected,
                    traced: true,
                },
                data,
                context,
            )
            .unwrap()
    };
    let mut context = Context::default();
    let before = calculate(&[no_death], &mut context);
    let after = calculate(&[no_death, concentration], &mut context);
    for (stat, prior, next, focus) in [(Stat::Agi, 100, 111, 95), (Stat::Dex, 159, 176, 146)] {
        assert_eq!(before.character.final_stats.total.get(stat), prior);
        assert_eq!(after.character.final_stats.total.get(stat), next);
        assert_eq!(after.character.final_stats.focus.get(stat), focus);
        let basis = after
            .character
            .final_stats
            .concentration_basis(stat)
            .unwrap();
        assert_eq!(basis.intrinsic_equipment, 0);
        assert_eq!(
            basis.eligible_permanent_effects,
            if stat == Stat::Dex { 20 } else { 10 }
        );
        assert_eq!(basis.total, focus);
    }
    let removed = calculate(&[concentration], &mut context);
    assert_eq!(removed.character.final_stats.total.get(Stat::Agi), 100);
    assert_eq!(removed.character.final_stats.total.get(Stat::Dex), 165);
    let fresh = calculate(&[concentration], &mut Context::default());
    assert_eq!(removed.character, fresh.character);
    assert_eq!(removed.buffs, fresh.buffs);
}
