use ro_core::aggregation::{aggregate, AggregateUnit, AggregatedEffects};
use ro_core::effects::{Direction, Metric, Sign, Unit};
use ro_core::eval::{Context, ContextInputs};
use ro_core::execute::{EvaluatedAction, Event, Report, ResolvedModifier, ResolvedTarget, Source};
use ro_core::loadout::LoadoutCatalog;
use ro_core::stats::{CharacterStatInputs, JobCatalog, StatBreakdown, StatVector};
use ro_core::status::{
    calculate_status, AspdUnavailable, Hands, JobStatusCatalog, OffHand, PoolInput, StatusInputs,
};
use ro_core::{Equipment, Id, ItemId};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::num::NonZeroU64;

#[derive(Deserialize)]
struct Term {
    id: u32,
    percent: bool,
    value: i128,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    inputs: StatusInputs,
    hands: Hands,
    base: StatVector,
    job: StatVector,
    equip: StatVector,
    base_equip: StatVector,
    terms: Vec<Term>,
    expected: Value,
}

impl Case {
    fn stats(&self) -> StatBreakdown {
        StatBreakdown::new(self.base, self.job, self.base_equip, self.equip).unwrap()
    }

    fn aggregate(&self) -> AggregatedEffects {
        let events = self
            .terms
            .iter()
            .enumerate()
            .map(|(line, term)| Event {
                source: Source {
                    origin: ro_core::effects::EffectOrigin::Item(NonZeroU64::MIN),
                    line: line + 1,
                    source: "frozen status ingress".into(),
                },
                action: EvaluatedAction::Modify(ResolvedModifier {
                    metric: Metric::Parameter(term.id),
                    direction: Direction::Neutral,
                    target: ResolvedTarget::Global,
                    unit: if term.percent {
                        Unit::Percent
                    } else {
                        Unit::Flat
                    },
                    sign: Sign::Add,
                    raw_value: term.value,
                    numerator: term.value,
                    divisor: 1,
                }),
            })
            .collect();
        aggregate(&[Report {
            events,
            ..Report::default()
        }])
        .unwrap()
    }

    fn check(
        &self,
        catalog: &JobStatusCatalog,
        stats: &StatBreakdown,
        effects: &AggregatedEffects,
    ) {
        let result = calculate_status(catalog, self.inputs, self.hands, stats, effects)
            .unwrap_or_else(|error| panic!("{}: {error}", self.name));
        assert_json(
            &serde_json::to_value(result).unwrap(),
            &self.expected,
            &self.name,
        );
    }
}

fn assert_json(actual: &Value, expected: &Value, path: &str) {
    match (actual, expected) {
        (Value::Object(a), Value::Object(b)) => {
            assert_eq!(
                a.keys().collect::<Vec<_>>(),
                b.keys().collect::<Vec<_>>(),
                "{path}: fields"
            );
            for (name, value) in b {
                assert_json(&a[name], value, &format!("{path}.{name}"));
            }
        }
        (Value::Number(a), Value::Number(b)) => {
            if let (Some(a), Some(b)) = (a.as_i64(), b.as_i64()) {
                assert_eq!(a, b, "{path}");
            } else {
                let a = a.as_f64().unwrap();
                let b = b.as_f64().unwrap();
                assert!(
                    (a - b).abs() <= 1e-10_f64.max(b.abs() * 1e-12),
                    "{path}: {a} != {b}"
                );
            }
        }
        _ => assert_eq!(actual, expected, "{path}"),
    }
}

#[derive(Deserialize)]
struct Gear {
    slot: u16,
    item: u64,
    cards: Vec<u64>,
}

fn id(value: u64) -> ItemId {
    ItemId(Id::Official(NonZeroU64::new(value).unwrap()))
}

#[derive(Deserialize)]
struct Integrated {
    case: Case,
    gear: Vec<Gear>,
    include_job_bonus: bool,
}

#[derive(Deserialize)]
struct Reference {
    synthetic: Vec<Case>,
    real: Vec<Case>,
    integrated: Vec<Integrated>,
    blocks: HashMap<u64, String>,
    pools: Vec<(u32, u16, i64, i64)>,
}

#[test]
#[ignore = "requires the frozen Python status export from reference job"]
fn frozen_status_stages() {
    let reference: Reference =
        serde_json::from_slice(&std::fs::read("target/reference/status.json").unwrap()).unwrap();
    let catalog = JobStatusCatalog::read(include_str!("../data/json/job_status.json")).unwrap();
    assert_eq!(reference.pools.len(), 21 * 77);
    for (job, level, hp, sp) in reference.pools {
        assert_eq!(
            catalog.base_pools(job, level),
            (hp, sp),
            "job {job} level {level}"
        );
    }
    assert_eq!(reference.synthetic.len(), 214);
    assert_eq!(reference.real.len(), 41);
    for case in reference.synthetic.iter().chain(&reference.real) {
        case.check(&catalog, &case.stats(), &case.aggregate());
    }

    let jobs = JobCatalog::read(include_str!("../data/json/jobs.json")).unwrap();
    let loadouts = LoadoutCatalog::read(&reference.blocks).unwrap();
    assert_eq!(reference.integrated.len(), 6);
    // Reuse a context deliberately across shield/dual/(no off hand), job
    // bonus switches and effects to exercise the existing request boundary.
    let mut context = Context::default();
    for fixture in reference.integrated {
        let case = fixture.case;
        let gear = fixture
            .gear
            .iter()
            .map(|g| Equipment {
                slot: g.slot,
                item: id(g.item),
                cards: g.cards.iter().map(|&i| Some(id(i))).collect(),
                enchants: vec![],
                refine: 0,
                grade: 0,
            })
            .collect::<Vec<_>>();
        let result = loadouts
            .evaluate_character_stats(
                &gear,
                CharacterStatInputs {
                    job_id: case.inputs.job_id,
                    base: case.base,
                    include_job_bonus: fixture.include_job_bonus,
                },
                &jobs,
                &ContextInputs::default(),
                &mut context,
                false,
            )
            .unwrap();
        let hands = loadouts.hands(&gear).unwrap();
        assert_eq!(hands, case.hands, "{}", case.name);
        assert_eq!(result.final_stats, case.stats(), "{}", case.name);
        let effects = aggregate(&result.loadout.effects.reports).unwrap();
        let mut expected = BTreeMap::new();
        for term in &case.terms {
            expected
                .entry((term.id, term.percent))
                .or_insert_with(Vec::new)
                .push(term.value as f64);
        }
        let mut actual = BTreeMap::new();
        for bucket in &effects.totals {
            let Metric::Parameter(id) = bucket.key.metric else {
                continue;
            };
            if !matches!(id, 109..=112 | 301 | 302 | 167 | 54) {
                continue;
            }
            assert_eq!(bucket.key.target, ResolvedTarget::Global);
            assert_eq!(bucket.key.direction, Direction::Neutral);
            actual.insert(
                (id, bucket.key.unit == AggregateUnit::Percent),
                bucket
                    .contributions
                    .iter()
                    .map(|c| c.value.as_f64())
                    .collect::<Vec<_>>(),
            );
        }
        assert_eq!(actual, expected, "{}: ordered status terms", case.name);
        case.check(&catalog, &result.final_stats, &effects);
    }
    println!("Status reference verified: 1,617 job/level rows, 214 synthetic, 41 real projections, 6 equipment stages");
}

#[test]
fn status_catalog_and_absent_aspd_table() {
    let jobs = JobStatusCatalog::read(include_str!("../data/json/job_status.json")).unwrap();
    let zero = StatVector::default();
    let stats = StatBreakdown::new(zero, zero, zero, zero).unwrap();
    let inputs = StatusInputs {
        job_id: 0,
        base_level: 200,
        hp: PoolInput::default(),
        sp: PoolInput::default(),
        use_logout_values: false,
    };
    let status = calculate_status(
        &jobs,
        inputs,
        Hands::default(),
        &stats,
        &AggregatedEffects::default(),
    )
    .unwrap();
    assert_eq!(status.aspd, Err(AspdUnavailable::MissingJob));
    assert_eq!(status.hp.maximum, 0);
    assert_eq!(status.hp.current_percent, 100);
    assert_eq!(status.no_cast.gap, 265);
    assert_eq!(status.no_cast.needed_int, 530);
    assert_eq!(jobs.base_pools(4252, 200), (0, 0));
    assert_eq!(jobs.base_pools(4252, 276), (0, 0));
    assert!(jobs.base_pools(4252, 201).0 > 0);
}

#[test]
fn hands_are_resolved_only_from_primary_slots() {
    let blocks = HashMap::from([
        (1, "Type = \"Mweapon\", Stat = {0,1,200,0}".to_owned()),
        (2, "Type = \"armor\", Stat = {10}".to_owned()),
        (3, "Type = \"Mweapon\", Stat = {0,2,200,0}".to_owned()),
    ]);
    let catalog = LoadoutCatalog::read(&blocks).unwrap();
    let gear = [
        Equipment {
            slot: 4,
            item: id(1),
            cards: vec![Some(id(3))],
            enchants: vec![],
            refine: 0,
            grade: 0,
        },
        Equipment {
            slot: 3,
            item: id(2),
            cards: vec![],
            enchants: vec![],
            refine: 0,
            grade: 0,
        },
    ];
    assert_eq!(
        catalog.hands(&gear).unwrap(),
        Hands {
            right: 1,
            left: OffHand::Shield
        }
    );
    assert_eq!(
        catalog.hands(&gear[..1]).unwrap(),
        Hands {
            right: 1,
            left: OffHand::Empty
        }
    );
    assert_eq!(catalog.hands(&[]).unwrap(), Hands::default());
}
