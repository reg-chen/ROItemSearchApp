use ro_core::buffs::BuffCatalog;
use ro_core::trigger_rules::{AttackTriggerCatalog, SkillTriggerCatalog};

#[test]
fn handoff_trigger_catalogs_load() {
    let buffs = BuffCatalog::read(
        include_bytes!("../fixtures/migrated_catalogs/buff_entries.json"),
        "",
    )
    .unwrap();
    let skills = SkillTriggerCatalog::read(include_bytes!(
        "../fixtures/migrated_catalogs/skill_triggers.json"
    ))
    .unwrap();
    let attacks = AttackTriggerCatalog::read(include_bytes!(
        "../fixtures/migrated_catalogs/attack_triggers.json"
    ))
    .unwrap();
    assert_eq!(skills.rule_count(), 83);
    assert_eq!(attacks.rule_count(), 346);
    skills.validate_bindings(buffs.selected_ids()).unwrap();
    let fractional = TriggerId::parse("custom:c8b8dbe24dfd50cbb42543e0dcc9987e").unwrap();
    assert_eq!(attacks.timing(fractional), Some((Some(5), Some(0.3))));
    let mut invalid: Json = serde_json::from_slice(include_bytes!(
        "../fixtures/migrated_catalogs/skill_triggers.json"
    ))
    .unwrap();
    invalid["rules"][0]["unknown_gate"] = json!(1);
    assert!(SkillTriggerCatalog::read(&serde_json::to_vec(&invalid).unwrap()).is_err());
}

use ro_core::buffs::BuffId;
use ro_core::effects::{DamageKind, Flag, Metric, SelectorKind, Unit};
use ro_core::eval::{Context, ContextInputs, Value};
use ro_core::execute::{EvaluatedAction, Report, ResolvedTarget, TraceValue};
use ro_core::loadout::{AuxiliaryInputs, CharacterEvaluation, LoadoutCatalog, SlotNote};
use ro_core::stats::{CharacterStatInputs, JobCatalog, StatVector};
use ro_core::trigger_rules::{AttackSelection, SkillActivation, TriggerId};
use ro_core::triggers::Loadout;
use ro_core::{Equipment, Id, ItemId};
use serde::Deserialize;
use serde_json::{json, Value as Json};
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU64;
use std::path::Path;

#[derive(Clone, Deserialize)]
struct Piece {
    slot: u16,
    item: u64,
    refine: u8,
    grade: u8,
    cards: Vec<Option<u64>>,
    enchants: Vec<Option<u64>>,
}

impl From<&Piece> for Equipment {
    fn from(p: &Piece) -> Self {
        let item = |id| ItemId(Id::Official(NonZeroU64::new(id).unwrap()));
        Self {
            slot: p.slot,
            item: item(p.item),
            refine: p.refine,
            grade: p.grade,
            cards: p.cards.iter().map(|x| x.map(item)).collect(),
            enchants: p.enchants.iter().map(|x| x.map(item)).collect(),
        }
    }
}

#[derive(Deserialize)]
struct Step {
    line: usize,
    kind: String,
    value: Json,
    #[serde(default)]
    scalars: Vec<(String, i128)>,
    #[serde(default)]
    state: Vec<Json>,
}

#[derive(Deserialize)]
struct OracleTrace {
    steps: Vec<Step>,
}

fn compare_trace(name: &str, report: &Report, expected: &OracleTrace) {
    assert!(
        report.diagnostics.is_empty(),
        "{name} {:?}",
        report.diagnostics
    );
    assert_eq!(
        report.trace.len(),
        expected.steps.len(),
        "{name} trace length"
    );
    for (actual, expected) in report.trace.iter().zip(&expected.steps) {
        let (kind, value) = match &actual.value {
            TraceValue::Condition(v) => ("condition", json!(v)),
            TraceValue::Assignment(v) => ("assignment", json!(v)),
            TraceValue::Call(v) => ("call", json!(v)),
        };
        assert_eq!(
            (actual.line, kind, value),
            (
                expected.line,
                expected.kind.as_str(),
                expected.value.clone()
            ),
            "{name} step {}",
            expected.line
        );
        // Frozen cooldowns accumulate in the parser and emit after the loop;
        // preserve the exact numeric per-line state rather than counting a
        // non-existent per-line display scalar.
        let mut state = Vec::new();
        let scalars: Vec<_> = report
            .events
            .iter()
            .filter(|e| e.source.line == actual.line)
            .filter_map(|event| match &event.action {
                EvaluatedAction::Modify(m) => {
                    if m.metric == Metric::SkillCooldown {
                        let ResolvedTarget::Selected(_, skill) = m.target else {
                            unreachable!()
                        };
                        state.push(json!(["cooldown", skill, m.numerator]));
                        return None;
                    }
                    let (unit, scale) = match m.unit {
                        Unit::Milliseconds => ("秒", 1),
                        Unit::Permille => ("%", 100),
                        Unit::Percent => ("%", 1000),
                        _ => ("", 1000),
                    };
                    Some((unit.to_owned(), m.numerator * scale / i128::from(m.divisor)))
                }
                EvaluatedAction::Flag(Flag::PerfectSizeModifier) => Some(("%".into(), 100_000)),
                _ => None,
            })
            .collect();
        assert_eq!(
            scalars, expected.scalars,
            "{name} effect at {}",
            expected.line
        );
        assert_eq!(
            state, expected.state,
            "{name} cooldown state at {}",
            expected.line
        );
    }
}

#[derive(Deserialize)]
struct SkillExpected {
    rule: TriggerId,
    item: u64,
    refine: u8,
    partner_refine: u8,
    seconds: u32,
    trace: Option<OracleTrace>,
}
impl SkillExpected {
    fn activation(&self) -> SkillActivation {
        SkillActivation {
            rule: self.rule,
            item: self.item,
            refine: self.refine,
            partner_refine: self.partner_refine,
            seconds: self.seconds,
        }
    }
}
#[derive(Deserialize)]
struct SkillCase {
    name: String,
    gear: Vec<Piece>,
    job: u32,
    weapon_type: u32,
    learned: HashMap<u32, u16>,
    selected: Vec<BuffId>,
    dynamic: Vec<u32>,
    available: bool,
    active: Vec<SkillExpected>,
    execute: bool,
}
#[derive(Deserialize)]
struct AttackCase {
    name: String,
    gear: Vec<Piece>,
    selection: AttackSelection,
    trace: OracleTrace,
    requires: Vec<Vec<u64>>,
}
#[derive(Deserialize)]
struct Oracle {
    skill_cases: Vec<SkillCase>,
    attack_cases: Vec<AttackCase>,
    stage_cases: Vec<StageCase>,
    registered: Vec<u64>,
    initial_ids: Vec<u64>,
}

fn case_catalog(gear: &[Piece], weapon_type: u32) -> LoadoutCatalog {
    let mut blocks = HashMap::new();
    for p in gear {
        for id in
            std::iter::once(p.item).chain(p.cards.iter().chain(&p.enchants).flatten().copied())
        {
            blocks.insert(id, r#"Type = "special""#.to_string());
        }
        if p.slot == 4 && p.item == 9999999991 {
            blocks.insert(
                p.item,
                format!(r#"Type = "Mweapon", Stat = {{0,{weapon_type},0,0,0,0,0,0,0,0,1}}"#),
            );
        }
    }
    LoadoutCatalog::read(&blocks).unwrap()
}

fn job_input(job_id: u32) -> CharacterStatInputs {
    CharacterStatInputs {
        job_id,
        base: StatVector([100; 12]),
        include_job_bonus: true,
    }
}

#[test]
#[ignore = "requires trigger_reference.py frozen oracle"]
fn frozen_trigger_rules() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let oracle: Oracle = serde_json::from_slice(
        &std::fs::read(root.join("target/reference/triggers.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(oracle.skill_cases.len(), 282);
    assert_eq!(oracle.attack_cases.len(), 692);
    let buffs = BuffCatalog::read(
        include_bytes!("../fixtures/migrated_catalogs/buff_entries.json"),
        "",
    )
    .unwrap();
    let skills = SkillTriggerCatalog::read(include_bytes!(
        "../fixtures/migrated_catalogs/skill_triggers.json"
    ))
    .unwrap();
    let attacks = AttackTriggerCatalog::read(include_bytes!(
        "../fixtures/migrated_catalogs/attack_triggers.json"
    ))
    .unwrap();
    let jobs = JobCatalog::load(root.join("data/json/jobs.json")).unwrap();
    let mut context = Context::default();

    for case in oracle.skill_cases {
        let success: Vec<_> = case.active.iter().map(SkillExpected::activation).collect();
        let mut placed = HashMap::new();
        let mut gear_sorted: Vec<_> = case.gear.iter().collect();
        gear_sorted.sort_by_key(|g| (g.slot != 4, g.slot));
        for g in gear_sorted {
            for id in
                std::iter::once(g.item).chain(g.cards.iter().chain(&g.enchants).flatten().copied())
            {
                placed.entry(id).or_insert((g.refine, g.grade));
            }
        }
        let state = Loadout {
            items: placed,
            learned: case.learned.clone(),
            jobs: jobs
                .get(case.job)
                .unwrap()
                .pure_jobs
                .iter()
                .copied()
                .chain(std::iter::once(case.job))
                .collect(),
            weapon_type: Some(case.weapon_type),
        };
        for found in &success {
            assert!(skills.available_rules(&state).contains(found));
            assert!(skills.choices(found.rule).is_some());
        }
        let actual = skills.active(&state, &case.selected, &case.dynamic);
        if !case.dynamic.is_empty() && !case.available {
            assert!(actual.is_err(), "{} stale dynamic selection", case.name);
            continue;
        }
        assert_eq!(
            actual.unwrap_or_else(|e| panic!("{}: {e}", case.name)),
            success,
            "{} gates",
            case.name
        );
        if !case.execute {
            continue;
        }
        let gear: Vec<_> = case.gear.iter().map(Equipment::from).collect();
        let catalog = case_catalog(&case.gear, case.weapon_type);
        let inputs = ContextInputs {
            learned_skills: case
                .learned
                .iter()
                .map(|(&id, &lv)| (id, i128::from(lv)))
                .collect(),
            get_values: HashMap::from([(11, Value::Int(260)), (12, Value::Int(60))]),
            ..Default::default()
        };
        let result = catalog
            .evaluate_character_effects(
                CharacterEvaluation {
                    gear: &gear,
                    stats: job_input(case.job),
                    jobs: &jobs,
                    context_inputs: &inputs,
                    learned_skill_order: None,
                    selected_buffs: &case.selected,
                    traced: true,
                },
                &buffs,
                &AuxiliaryInputs {
                    skill_catalog: Some(&skills),
                    dynamic_skills: &case.dynamic,
                    ..Default::default()
                },
                &mut context,
            )
            .unwrap_or_else(|e| panic!("{}: {e}", case.name));
        assert_eq!(
            result.auxiliary.active_skill_triggers, success,
            "{} integrated gates",
            case.name
        );
        for (report, expected) in result.auxiliary.skill_reports.iter().zip(&case.active) {
            compare_trace(&case.name, report, expected.trace.as_ref().unwrap());
        }
    }

    for case in oracle.attack_cases {
        let gear: Vec<_> = case.gear.iter().map(Equipment::from).collect();
        assert!(attacks.available(&gear).contains(&case.selection));
        attacks
            .validate(&gear, &[case.selection])
            .unwrap_or_else(|e| panic!("{}: {e}", case.name));
        assert!(attacks
            .validate(&gear, &[case.selection, case.selection])
            .is_err());
        assert!(attacks
            .validate(
                &gear,
                &[AttackSelection {
                    slot: 65535,
                    ..case.selection
                }]
            )
            .is_err());
        if !case.requires.is_empty()
            && case.requires.iter().all(|g| {
                g.iter().any(|id| {
                    case.gear
                        .iter()
                        .any(|p| p.slot != case.selection.slot && p.item == *id)
                })
            })
        {
            let remove: HashSet<_> = case.requires.iter().flatten().copied().collect();
            let partial: Vec<_> = case
                .gear
                .iter()
                .filter(|p| p.slot == case.selection.slot || !remove.contains(&p.item))
                .map(Equipment::from)
                .collect();
            assert!(
                attacks.validate(&partial, &[case.selection]).is_err(),
                "{} missing requirements",
                case.name
            );
        }
        let catalog = case_catalog(&case.gear, 1);
        let result = catalog
            .evaluate_character_effects(
                CharacterEvaluation {
                    gear: &gear,
                    stats: job_input(4255),
                    jobs: &jobs,
                    context_inputs: &ContextInputs::default(),
                    learned_skill_order: None,
                    selected_buffs: &[],
                    traced: true,
                },
                &buffs,
                &AuxiliaryInputs {
                    attack_catalog: Some(&attacks),
                    attack_selections: &[case.selection],
                    ..Default::default()
                },
                &mut context,
            )
            .unwrap_or_else(|e| panic!("{}: {e}", case.name));
        assert_eq!(result.auxiliary.slot_reports.len(), 1, "{}", case.name);
        compare_trace(&case.name, &result.auxiliary.slot_reports[0], &case.trace);
    }
}

#[derive(Deserialize)]
struct StageCase {
    name: String,
    gear: Vec<Piece>,
    blocks: HashMap<u64, String>,
    order: Vec<u16>,
    notes: Vec<SlotNote>,
    attack: AttackSelection,
    selected: Vec<BuffId>,
    phases: Vec<StatVector>,
    terms: Vec<(String, u32, Vec<f64>)>,
    enabled: HashMap<u32, i128>,
    used: HashSet<u32>,
    active: bool,
}

#[test]
#[ignore = "requires trigger_reference.py frozen oracle"]
fn frozen_combined_stage_order() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let oracle: Oracle = serde_json::from_slice(
        &std::fs::read(root.join("target/reference/triggers.json")).unwrap(),
    )
    .unwrap();
    let buffs = BuffCatalog::load(
        root.join("fixtures/migrated_catalogs/buff_entries.json"),
        root.join("../data/skillbuff.lua"),
    )
    .unwrap();
    let skills = SkillTriggerCatalog::read(include_bytes!(
        "../fixtures/migrated_catalogs/skill_triggers.json"
    ))
    .unwrap();
    let attacks = AttackTriggerCatalog::read(include_bytes!(
        "../fixtures/migrated_catalogs/attack_triggers.json"
    ))
    .unwrap();
    let jobs = JobCatalog::load(root.join("data/json/jobs.json")).unwrap();
    let mut context = Context::default();
    assert_eq!(oracle.stage_cases.len(), 2);
    // First teach the skill via a note, then remove the note grant while the
    // equipment grant remains: the second request must lose the learned gate.
    for case in oracle.stage_cases.into_iter().rev() {
        let catalog = LoadoutCatalog::read(&case.blocks).unwrap();
        let gear: Vec<_> = case.gear.iter().map(Equipment::from).collect();
        let inputs = ContextInputs {
            get_values: HashMap::from([(11, Value::Int(260)), (12, Value::Int(60))]),
            learned_skills: HashMap::from([(5318, 5)]),
            ..Default::default()
        };
        let req = || CharacterEvaluation {
            gear: &gear,
            stats: job_input(4260),
            jobs: &jobs,
            context_inputs: &inputs,
            learned_skill_order: Some(&[5318]),
            selected_buffs: &case.selected,
            traced: true,
        };
        let aux = AuxiliaryInputs {
            notes: &case.notes,
            attack_catalog: Some(&attacks),
            attack_selections: std::slice::from_ref(&case.attack),
            skill_catalog: Some(&skills),
            dynamic_skills: &[],
            slot_order: Some(&case.order),
        };
        let actual = catalog
            .evaluate_character_effects(req(), &buffs, &aux, &mut context)
            .unwrap_or_else(|e| panic!("{}: {e}", case.name));
        assert_eq!(
            [
                actual.after_equipment.total,
                actual.before_deferred.total,
                actual.character.final_stats.total
            ],
            case.phases.as_slice(),
            "{}",
            case.name
        );
        assert_eq!(
            context.enabled_skills, case.enabled,
            "{} enabled",
            case.name
        );
        assert_eq!(context.used_skills, case.used, "{} used", case.name);
        assert_eq!(
            !actual.auxiliary.active_skill_triggers.is_empty(),
            case.active,
            "{} learned gate",
            case.name
        );
        for (kind, id, expected) in case.terms {
            let terms: Vec<_> = actual
                .effects
                .totals
                .iter()
                .filter(|b| {
                    if kind == "Parameter" {
                        b.key.metric == Metric::Parameter(id)
                    } else {
                        b.key.metric == Metric::Damage(DamageKind::SkillEquipment)
                            && b.key.target == ResolvedTarget::Selected(SelectorKind::Skill, id)
                    }
                })
                .flat_map(|b| b.contributions.iter().map(|v| v.value.as_f64()))
                .collect();
            assert_eq!(
                terms, expected,
                "{} contribution order {kind} {id}",
                case.name
            );
        }
        let mut fresh = Context::default();
        let independently = catalog
            .evaluate_character_effects(req(), &buffs, &aux, &mut fresh)
            .unwrap();
        assert_eq!(context, fresh);
        assert_eq!(actual.auxiliary, independently.auxiliary);
        assert_eq!(actual.character, independently.character);
    }
}

#[test]
#[ignore = "requires trigger_reference.py frozen iteminfo census"]
fn trigger_only_attachment_registration() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let oracle: Oracle = serde_json::from_slice(
        &std::fs::read(root.join("target/reference/triggers.json")).unwrap(),
    )
    .unwrap();
    let attacks = AttackTriggerCatalog::read(include_bytes!(
        "../fixtures/migrated_catalogs/attack_triggers.json"
    ))
    .unwrap();
    let blocks: HashMap<_, _> = oracle
        .initial_ids
        .iter()
        .map(|&id| (id, r#"Type = "card""#.into()))
        .collect();
    let known: HashSet<_> = oracle
        .initial_ids
        .iter()
        .chain(&oracle.registered)
        .copied()
        .collect();
    let catalog =
        LoadoutCatalog::read_with_trigger_attachments(&blocks, &attacks, |id| known.contains(&id))
            .unwrap();
    let plain =
        LoadoutCatalog::read_with_trigger_attachments(&blocks, &attacks, |_| false).unwrap();
    let registered: HashSet<_> = attacks
        .attachment_ids()
        .filter(|id| !blocks.contains_key(id) && catalog.item_metadata(*id).is_ok())
        .collect();
    assert_eq!(registered, oracle.registered.into_iter().collect());
    assert_eq!(registered.len(), 25);
    for id in registered {
        assert!(plain.item_metadata(id).is_err());
        assert_eq!(
            catalog.item_metadata(id).unwrap().kind,
            ro_core::item_metadata::ItemKind::Card
        );
    }
}
