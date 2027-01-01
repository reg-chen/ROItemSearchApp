//! Explicit coverage of small, source-defined skill/formula/stage domains.
//! Unit-context checks are distinguished from actual catalog-driven combat.
use ro_core::buffs::BuffId;
use ro_core::character::CharacterRequest;
use ro_core::combat::{CombatRequest, DamageModifiers, SkillUse, SkillWeights};
use ro_core::core::io::runtime_catalog::RuntimeCatalog;
use ro_core::damage::{SpecialDamage, TargetDamage};
use ro_core::effects::{Action, Instruction, SelectorValue};
use ro_core::skill_rules::{FormulaValues, SkillDamageEnvironment};
use ro_core::stats::StatVector;
use ro_core::status::PoolInput;
use ro_core::{Build, Equipment, Id, ItemId, SkillId};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    io::{self, BufRead, Write},
    num::{NonZeroU32, NonZeroU64},
    path::Path,
};
#[derive(Deserialize)]
struct Gear {
    slot: u16,
    item: u64,
    refine: u8,
    grade: u8,
    cards: Vec<Option<u64>>,
    enchants: Vec<Option<u64>>,
}
#[derive(Deserialize)]
struct Case {
    index: u64,
    job_id: u32,
    equipment: Vec<Gear>,
    get_values: BTreeMap<u32, i128>,
}
#[derive(Deserialize)]
struct Request {
    case: Case,
    learned: BTreeMap<u32, u16>,
    skill: u32,
    mode: String,
}
fn iid(id: u64) -> ItemId {
    ItemId(Id::Official(NonZeroU64::new(id).unwrap()))
}
fn sid(id: u32) -> SkillId {
    SkillId(Id::Official(NonZeroU32::new(id).unwrap()))
}
fn run(rt: &RuntimeCatalog, r: Request) -> Result<Value, String> {
    let id = sid(r.skill);
    let rule = rt.skill_rules.get(&id).ok_or("unknown rule")?;
    let spec = rule.spec();
    let tree = rt.skill_allocation(r.case.job_id)?;
    // The five elemental Buster variants are explicit official attack IDs
    // in skillneme.csv; the learned occupation entry is parent ID 5380.
    // This is directed fixture selection, not a second game rule.
    let learned_id = if r.mode == "elemental_variant" && (5389..=5393).contains(&r.skill) {
        5380
    } else {
        r.skill
    };
    if !tree.contains_skill(learned_id) {
        return Err("skill not in occupation tree".into());
    }
    let actual_level = r.learned.get(&learned_id).copied().unwrap_or(0);
    if r.mode == "elemental_variant" && actual_level == 0 {
        return Err("parent skill must actually be learned".into());
    }
    // Preserve the actual learned state; the original's explicit default-level
    // attack selection is legal even if the character has not learned that level.
    let level = if actual_level > 0 && actual_level <= spec.max_level {
        actual_level
    } else {
        spec.max_level
    };
    let mut gear: Vec<_> = r
        .case
        .equipment
        .into_iter()
        .map(|g| Equipment {
            slot: g.slot,
            item: iid(g.item),
            refine: g.refine,
            grade: g.grade,
            cards: g.cards.into_iter().map(|v| v.map(iid)).collect(),
            enchants: g.enchants.into_iter().map(|v| v.map(iid)).collect(),
        })
        .collect();
    if r.mode == "cannonball" {
        gear.push(Equipment {
            slot: 110,
            item: iid(18000),
            refine: 0,
            grade: 0,
            cards: vec![],
            enchants: vec![],
        });
    }
    let stats = StatVector(std::array::from_fn(|i| {
        *r.case
            .get_values
            .get(&(if i < 6 { 32 + i as u32 } else { 249 + i as u32 }))
            .unwrap_or(&if i < 6 { 1 } else { 0 })
    }));
    let mut target_id = if r.mode == "betelgeuse" { 20994 } else { 21064 };
    if matches!(r.mode.as_str(), "special" | "elemental_variant") && !spec.special_races.is_empty()
    {
        if let Some(id) = [
            21064, 20381, 21955, 21379, 22155, 22144, 22146, 22148, 21981, 22178, 22509,
        ]
        .into_iter()
        .find(|id| {
            rt.monster_snapshot(*id)
                .is_ok_and(|m| spec.special_races.contains(&(m.race_id as u32)))
        }) {
            target_id = id;
        }
    }
    let target = rt.monster_snapshot(target_id)?;
    let build = Build {
        job_id: r.case.job_id,
        equipment: gear,
        skills: r
            .learned
            .iter()
            .map(|(&id, &level)| (sid(id), level))
            .collect(),
        target: target.id(),
    };
    let mut buffs: Vec<BuffId> = Vec::new();
    if r.mode == "special" {
        for d in rt.buffs.displays() {
            let matches=rt.buffs.display_program(d.id).is_some_and(|p|p.iter().any(|i|match i.instruction.as_ref(){
     Instruction::Mapped(m)=>m.actions.iter().any(|a|matches!(a, Action::UseSkill(SelectorValue::Id(id)) if spec.special_buffs.contains(id))),
     _=>false
   }));
            if matches {
                buffs.push(d.id);
                if rt.buffs.validate_selection(&buffs).is_err() {
                    buffs.pop();
                }
            }
        }
    }
    let choices = [SkillUse {
        id: id.clone(),
        level,
        element_override: matches!(r.mode.as_str(), "element_tolerance" | "attribute_seal")
            .then_some(2),
        formula_override: None,
        weights: SkillWeights::default(),
    }];
    let mut modifiers = DamageModifiers::default();
    match r.mode.as_str() {
        "element_tolerance" => modifiers.special.wanzih = true,
        "attribute_seal" => modifiers.special.attribute_seal = true,
        "lex_aeterna" => modifiers.special.lex_aeterna = true,
        "physical_special" => modifiers.special.dark_crow = true,
        "magic_special" => modifiers.special.sneak_attack = true,
        "target_multiplier" => modifiers.multiplier_percent = 10.0,
        "betelgeuse" => modifiers.betelgeuse_reduction_percent = 40.0,
        _ => {}
    }
    let request = |selected| CombatRequest {
        character: CharacterRequest {
            build: &build,
            base_level: 275,
            job_level: 60,
            base_stats: stats,
            include_job_bonus: true,
            hp: PoolInput {
                manual: 0,
                current_percent: 100,
            },
            sp: PoolInput {
                manual: 0,
                current_percent: 100,
            },
            use_logout_values: false,
            selected_buffs: selected,
            notes: &[],
            attack_selections: &[],
            dynamic_skills: &[],
            rune: None,
            target: Some(target),
            traced: false,
        },
        custom_target: None,
        skills: &choices,
        modifiers,
    };
    let combat = rt
        .calculate_combat(request(&buffs))
        .map_err(|e| format!("{e:?}"))?;
    if !combat.complete() {
        return Err(format!("incomplete {:?}", combat.issues()));
    }
    let calc = &combat.skills[0];
    let sources = |plan: &ro_core::skill_rules::SkillPlan| {
        plan.segments
            .iter()
            .map(|s| format!("{:?}", s.source))
            .collect::<std::collections::BTreeSet<_>>()
    };
    let actual = sources(&calc.plan);
    let mut changed = std::collections::BTreeSet::new();
    for s in &calc.damage.raw_segments {
        for step in &s.steps {
            if step.max.after != step.max.before
                || step.min.as_ref().is_some_and(|m| m.after != m.before)
            {
                changed.insert(format!("{:?}", step.stage));
            }
        }
    }
    // A separate unit-level branch exercise uses the real calculated inputs
    // and an explicitly declared used-skill ID. It is not claimed as an
    // actual activation in the player's selected catalog/loadout.
    let unit = if r.mode == "special" && !actual.contains("Special") {
        if spec.special_buffs.is_empty() && spec.special_races.is_empty() {
            json!({"state":"no_declared_trigger"})
        } else {
            let mut used = combat.character.used_skills.clone();
            used.extend(spec.special_buffs.iter().copied());
            let c = &combat.character;
            let ctx = FormulaValues {
                stats: c.effects.character.final_stats,
                base_level: 275,
                job_level: 60,
                skill_level: level,
                max_hp: c.status.hp.maximum,
                max_sp: c.status.sp.maximum,
                current_hp: c.status.hp.current,
                current_sp: c.status.sp.current,
                weapon_weight: 0,
                cart_weight: 0,
                shield_weight: 0,
                weapon_level: c.right_weapon.level,
                left_refine: c.left_weapon.refine,
            }
            .context(
                &calc.attack,
                &c.enabled_skills,
                &used,
                c.right_weapon.class,
                calc.inputs.target.size,
            );
            let race = spec
                .special_races
                .first()
                .copied()
                .unwrap_or(calc.inputs.target.race);
            let plan = rule.plan(&id, &ctx, race, calc.inputs.attack_element, None)?;
            let unit_damage = plan.calculate(&SkillDamageEnvironment {
                tables: &rt.combat_tables,
                inputs: calc.inputs,
                base: &calc.attack,
                effects: &c.effects.effects,
                target_damage: TargetDamage {
                    mdefc: target.mdef_before as f64,
                    damage_multiplier_percent: 100.0,
                    betelgeuse_reduction_percent: 0.0,
                },
                special: SpecialDamage::default(),
                learned: &c.enabled_skills,
                used: &used,
            })?;
            json!({"state":"declared_rule_context_only","sources":sources(&plan),"total":unit_damage.total_damage})
        }
    } else {
        Value::Null
    };
    Ok(
        json!({"index":r.case.index,"job":r.case.job_id,"skill":r.skill,"actual_level":actual_level,"selected_level":level,"mode":r.mode,"buffs":buffs,"actual_sources":actual,"unit":unit,"changed":changed,"damage":calc.damage.total_damage}),
    )
}
fn main() {
    let rt = RuntimeCatalog::load_with_embedded_profiles(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"),
    )
    .unwrap();
    let stdin = io::stdin();
    let mut output = io::BufWriter::new(io::stdout().lock());
    for line in stdin.lock().lines() {
        let r: Request = serde_json::from_str(&line.unwrap()).unwrap();
        let id = r.skill;
        let mode = r.mode.clone();
        let job = r.case.job_id;
        let result =
            run(&rt, r).unwrap_or_else(|e| json!({"skill":id,"mode":mode,"job":job,"error":e}));
        serde_json::to_writer(&mut output, &result).unwrap();
        writeln!(&mut output).unwrap();
        output.flush().unwrap();
    }
}
