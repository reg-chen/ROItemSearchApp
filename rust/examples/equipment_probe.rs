//! JSON-lines differential test adapter. Not part of the desktop API.
use ro_core::aggregation::{aggregate, AggregateUnit, EffectKey};
use ro_core::effects::{Metric, Sign, Unit};
use ro_core::eval::{Context, ContextInputs, Value};
use ro_core::execute::{EvaluatedAction, Report, ResolvedTarget, TraceValue};
use ro_core::loadout::{LoadoutCatalog, Pass};
use ro_core::{Equipment, Id, ItemId};
use serde::Deserialize;
use serde_json::{json, Value as Json};
use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, Write};
use std::num::NonZeroU64;

#[derive(Deserialize)]
struct Slot {
    slot: u16,
    item: NonZeroU64,
    refine: u8,
    grade: u8,
    cards: Vec<Option<NonZeroU64>>,
    enchants: Vec<Option<NonZeroU64>>,
}

impl From<Slot> for Equipment {
    fn from(slot: Slot) -> Self {
        let item = |id| ItemId(Id::Official(id));
        let sockets =
            |ids: Vec<Option<NonZeroU64>>| ids.into_iter().map(|id| id.map(item)).collect();
        Self {
            slot: slot.slot,
            item: item(slot.item),
            refine: slot.refine,
            grade: slot.grade,
            cards: sockets(slot.cards),
            enchants: sockets(slot.enchants),
        }
    }
}

#[derive(Deserialize)]
struct Case {
    equipment: Vec<Slot>,
    get_values: HashMap<u32, i128>,
    variables: HashMap<String, i128>,
    enabled_skills: HashMap<u32, i128>,
    used_skills: HashSet<u32>,
    pure_jobs: HashSet<u32>,
}

fn key(
    metric: Metric,
    target: &ResolvedTarget,
    direction: ro_core::effects::Direction,
    unit: AggregateUnit,
) -> Json {
    json!([
        format!("{metric:?}"),
        format!("{target:?}"),
        format!("{direction:?}"),
        format!("{unit:?}")
    ])
}

fn effect_key(key_: &EffectKey) -> Json {
    key(key_.metric, &key_.target, key_.direction, key_.unit)
}

fn scalar(unit: Unit, numerator: i128, divisor: u32) -> Json {
    let (suffix, scale) = match unit {
        Unit::Milliseconds => ("秒", 1),
        Unit::Permille => ("%", 100),
        Unit::Percent => ("%", 1000),
        _ => ("", 1000),
    };
    json!([suffix, numerator * scale / i128::from(divisor)])
}

fn report(report: &Report) -> Json {
    let steps: Vec<_> = report
        .trace
        .iter()
        .map(|step| match &step.value {
            TraceValue::Condition(value) => json!([step.line, "condition", value]),
            TraceValue::Assignment(value) => json!([step.line, "assignment", value]),
            TraceValue::Call(value) => json!([step.line, "call", value]),
        })
        .collect();
    let events: Vec<_> = report
        .events
        .iter()
        .map(|event| {
            let line = event.source.line;
            match &event.action {
                EvaluatedAction::Modify(m) => {
                    let unit = match m.unit {
                        Unit::Milliseconds => AggregateUnit::Milliseconds,
                        Unit::Percent | Unit::Permille => AggregateUnit::Percent,
                        _ => AggregateUnit::Flat,
                    };
                    let bucket = key(m.metric, &m.target, m.direction, unit);
                    if m.metric == Metric::SkillCooldown {
                        let ResolvedTarget::Selected(_, skill) = m.target else {
                            unreachable!();
                        };
                        json!({"line":line,"bucket":bucket,"state":["cooldown",skill,m.numerator]})
                    } else {
                        json!({"line":line,"display":true,"bucket":bucket,"scalar":scalar(m.unit,m.numerator,m.divisor)})
                    }
                }
                EvaluatedAction::GrantSkill { skill, level } => {
                    json!({"line":line,"state":["grant",skill,level]})
                }
                EvaluatedAction::UseSkill(skill) => {
                    json!({"line":line,"display":true,"state":["use",skill]})
                }
                EvaluatedAction::SetTemporary { index, value } => {
                    json!({"line":line,"state":["temporary",index,value]})
                }
                EvaluatedAction::Drain { sign, chance, .. } => {
                    let value = if *sign == Sign::Add { *chance } else { -*chance };
                    json!({"line":line,"display":true,"scalar":scalar(Unit::Percent,value,1)})
                }
                EvaluatedAction::Flag(_) | EvaluatedAction::Status { .. } => {
                    json!({"line":line,"display":true})
                }
            }
        })
        .collect();
    let diagnostics: Vec<_> = report
        .diagnostics
        .iter()
        .map(|d| json!({"line":d.source.line,"source":d.source.source,"error":d.error}))
        .collect();
    json!({"steps":steps,"events":events,"diagnostics":diagnostics})
}

fn pass(pass: &Pass) -> Vec<Json> {
    pass.invocations
        .iter()
        .zip(&pass.reports)
        .map(|(invocation, result)| {
            json!({"slot":invocation.slot,"item":invocation.item,"combo":invocation.combo,"report":report(result)})
        })
        .collect()
}

fn probe(catalog: &LoadoutCatalog, case: Case) -> Result<Json, String> {
    let gear: Vec<Equipment> = case.equipment.into_iter().map(Equipment::from).collect();
    let inputs = ContextInputs {
        target_monster_id: None,
        get_values: case
            .get_values
            .into_iter()
            .map(|(id, value)| (id, Value::Int(value)))
            .collect(),
        premium_pc_cafe: case.variables.get("premium_pc_cafe").copied().unwrap_or(0),
        job_group2: case.variables.get("job_group2").copied(),
        seed_variables: case
            .variables
            .into_iter()
            .map(|(id, value)| (id, Value::Int(value)))
            .collect(),
        learned_skills: case.enabled_skills,
        used_skills: case.used_skills,
        pure_jobs: case.pure_jobs,
    };
    let mut context = Context::default();
    let result = catalog.evaluate(&gear, &inputs, &mut context, true)?;
    let totals = match aggregate(&result.effects.reports) {
        Ok(effects) => {
            let mut totals = Vec::new();
            for bucket in effects.totals {
                let terms = if bucket.key.unit == AggregateUnit::Milliseconds {
                    bucket.timing_seconds()?
                } else {
                    bucket
                        .contributions
                        .iter()
                        .map(|entry| entry.value.as_f64())
                        .collect()
                };
                totals.push(json!({"key":effect_key(&bucket.key),"terms":terms,
                    "numerator":bucket.exact.numerator(),"divisor":bucket.exact.divisor()}));
            }
            json!({"totals":totals,"grants":effects.granted_skills})
        }
        Err(error) => json!({"error":error}),
    };
    Ok(
        json!({"prepass":pass(&result.prepass),"effects":pass(&result.effects),
        "aggregate":totals,"enabled_skills":context.enabled_skills,"used_skills":context.used_skills}),
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let catalog = LoadoutCatalog::read_with_overrides(
        include_str!("../../data/EquipmentProperties.lua"),
        include_bytes!("../data/json/equipment_overrides.json"),
        include_str!("../data/lua/custom/equipment_overrides.lua"),
    )?;
    let input = io::stdin();
    let mut output = io::BufWriter::new(io::stdout().lock());
    for line in input.lock().lines() {
        let line = line?;
        let reply = serde_json::from_str::<Case>(&line)
            .map_err(|error| error.to_string())
            .and_then(|case| probe(&catalog, case))
            .unwrap_or_else(|error| json!({"error":error}));
        serde_json::to_writer(&mut output, &reply)?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
    Ok(())
}
