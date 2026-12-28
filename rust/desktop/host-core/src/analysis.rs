//! Presentation-only projection of the shared native comparison and rotation facades.
//! No damage, effect, timing or scheduling formulas live here.
use crate::{
    effect_projection::labels,
    persistence::{Draft, Persistence},
};
use ro_core::{
    core::calculation::rotation::{RotationCard, RotationMode, RotationOptions, MAX_EVENTS},
    core::io::adapters::project_comparison::{ComparisonCandidate, NumericDelta},
    skill_rules::SkillRuleCatalog,
    stats::Stat,
    Id, SkillId,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::HashSet, num::NonZeroU32};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Source {
    pub native_id: Option<String>,
    pub draft: Draft,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Entry {
    pub entry_id: u64,
    pub source: Source,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompareRequest {
    pub entries: Vec<Entry>,
    pub baseline: u64,
    pub baseline_monster: bool,
}
fn sid(id: &SkillId) -> String {
    match id.0 {
        Id::Official(id) => id.to_string(),
        Id::Custom(id) => format!("custom:{id:032x}"),
    }
}
fn parse_skill(raw: &str) -> Result<SkillId, String> {
    if let Some(hex) = raw.strip_prefix("custom:") {
        if hex.len() == 32
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            let id = u128::from_str_radix(hex, 16).map_err(|_| "invalid custom skill ID")?;
            if id != 0 {
                return Ok(SkillId(Id::Custom(id)));
            }
        }
        return Err("invalid custom skill ID".into());
    }
    let id = raw
        .parse::<NonZeroU32>()
        .map_err(|_| "invalid official skill ID")?;
    if id.to_string() != raw {
        return Err("invalid official skill ID".into());
    }
    Ok(SkillId(Id::Official(id)))
}
fn delta(value: NumericDelta) -> Value {
    json!({"absolute":value.absolute,"relativePercent":value.relative_percent})
}
pub fn compare(
    host: &Persistence,
    rules: &SkillRuleCatalog,
    request: CompareRequest,
) -> Result<Value, String> {
    if request.entries.is_empty() || request.entries.len() > 32 {
        return Err("comparison requires 1–32 entries".into());
    }
    let mut seen = HashSet::new();
    if request
        .entries
        .iter()
        .any(|e| e.entry_id == 0 || !seen.insert(e.entry_id))
    {
        return Err("invalid or duplicate comparison entry".into());
    }
    let base_index = request
        .entries
        .iter()
        .position(|e| e.entry_id == request.baseline)
        .ok_or("missing baseline")?;
    let runtime = host.runtime().ok_or("Select runtime catalog first")?;
    let projects = request
        .entries
        .iter()
        .map(|e| host.resolve_draft(e.source.native_id.as_deref(), &e.source.draft))
        .collect::<Vec<_>>();
    // Display filtering does not overwrite targets or recalculate a candidate
    // against another candidate's monster.
    if let Err(e) = &projects[base_index] {
        return Err(format!("baseline: {e}"));
    }
    let candidates = request
        .entries
        .iter()
        .zip(&projects)
        .filter_map(|(e, p)| {
            p.as_ref().ok().map(|project| ComparisonCandidate {
                entry_id: e.entry_id,
                project,
                target: None,
            })
        })
        .collect::<Vec<_>>();
    let result = runtime
        .compare_projects(&candidates, request.baseline, rules, None, false)
        .map_err(|e| e.to_string())?;
    let columns=request.entries.iter().zip(projects.iter()).map(|(e,p)|{
        if let Err(reason)=p{return json!({"entryId":e.entry_id,"error":reason})}
        let c=result.columns.iter().find(|c|c.entry_id==e.entry_id).expect("validated candidate");
        match &c.result {
            Err(err)=>json!({"entryId":e.entry_id,"error":err.to_string()}),
            Ok(p)=>{
                let a=&p.calculation.character;
                let stats= Stat::ALL.map(|s| a.effects.character.final_stats.total.get(s).to_string());
                let skills=p.calculation.skills.iter().map(|s|json!({"skillId":sid(&s.id),"level":s.level,"minimum":s.damage.total_damage_min.to_string(),"maximum":s.damage.total_damage.to_string()})).collect::<Vec<_>>();
                let d=c.delta.as_ref().map(|d|json!({
                    "stats": d.stats.map(|x|x.map(|v|v.to_string())),
                    "hp":d.hp.map(|v|v.to_string()),"sp":d.sp.map(|v|v.to_string()),
                    "aspd":d.aspd.map(delta),
                    "damage":d.damage.iter().map(|v|json!({"baselineSkill":sid(&v.baseline_skill),"baselineLevel":v.baseline_level,"currentSkill":sid(&v.current_skill),"currentLevel":v.current_level,"minimum":delta(v.minimum),"maximum":delta(v.maximum)})).collect::<Vec<_>>()
                }));
                json!({"entryId":e.entry_id,"complete":p.complete(),"diagnostics":p.diagnostics.iter().map(|x|format!("{x:?}")).collect::<Vec<_>>(),"blockingDiagnostics":p.diagnostics.iter().filter(|x|x.blocks_completion()).map(|x|format!("{x:?}")).collect::<Vec<_>>(),"stats":stats,"hp":a.status.hp.maximum.to_string(),"sp":a.status.sp.maximum.to_string(),"aspd":a.status.aspd.as_ref().ok().map(|v|v.rounded),"skills":skills,"delta":d})
            }
        }
    }).collect::<Vec<_>>();
    let effects=result.effects.iter().filter(|effect| {
        use ro_core::{effects::{DamageKind, Metric, SelectorKind}, execute::ResolvedTarget};
        if !request.baseline_monster || matches!(effect.key.metric, Metric::Damage(DamageKind::MagicAttackElement)) { return true; }
        let (field, id)=match effect.key.target {
            ResolvedTarget::Selected(SelectorKind::Size,id)=>("size",id),
            ResolvedTarget::Selected(SelectorKind::Race,id) if id!=9999=>("race",id),
            ResolvedTarget::Selected(SelectorKind::Element,id) if id!=10=>("element",id),
            ResolvedTarget::Selected(SelectorKind::Class,id)=>("class",id),
            _=>return true,
        };
        projects[base_index].as_ref().ok().and_then(|p|p.combat.get(field)).and_then(|v|v.as_u64()).is_none_or(|current|current==u64::from(id))
    }).map(|effect|{
        let (id,label,label_en)=labels(runtime,&effect.key);
        let values=request.entries.iter().map(|entry|{
            result.columns.iter().position(|c|c.entry_id==entry.entry_id).and_then(|i|effect.values[i]).map(|v|json!({"numerator":v.numerator().to_string(),"divisor":v.divisor()}))
        }).collect::<Vec<_>>();
        let deltas=request.entries.iter().map(|entry|{
            result.columns.iter().position(|c|c.entry_id==entry.entry_id).and_then(|i|effect.deltas[i]).map(delta)
        }).collect::<Vec<_>>();
        json!({"id":id,"label":label,"labelEn":label_en,"unit":format!("{:?}",effect.key.unit),"values":values,"deltas":deltas})
    }).collect::<Vec<_>>();
    Ok(json!({"baseline":request.baseline,"columns":columns,"effects":effects}))
}
/// Exact original rotation picker: profession source max-level entries by
/// default, every named source skill searchable, including non-damage skills.
pub fn rotation_catalog(
    runtime: &ro_core::core::io::runtime_catalog::RuntimeCatalog,
    store: &crate::skill_store::SkillStore,
    job_id: u32,
) -> Value {
    let job = crate::damage_choices::choices(
        runtime,
        &Draft {
            job_id,
            ..Default::default()
        },
    )
    .into_iter()
    .map(|r| r.id)
    .collect::<HashSet<_>>();
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    for label in runtime.skills.labels() {
        let id = SkillId(Id::Official(label.id));
        let key = sid(&id);
        let name = runtime
            .skills
            .name_by_id(label.id.get())
            .unwrap_or(&label.name);
        if name.trim().is_empty() || !seen.insert(key.clone()) {
            continue;
        }
        let original = runtime.skill_rules.get(&id).map(|r| r.spec());
        let effective = store.rules().get(&id).map(|r| r.spec());
        let formula =
            effective.is_some_and(|r| !r.formula.trim().is_empty() && r.formula.trim() != "0");
        rows.push(json!({"id":key,"name":name,"code":label.code,"maximum":label.damage_max.unwrap_or(1),
            "profession":job.contains(&key),"attack":label.formula_present||formula,"formulaAvailable":formula,
            "originalElement":original.map(|r|r.element),"configuredElement":effective.map(|r|r.element),
            "timingAvailable":runtime.skill_timing.as_ref().ok().and_then(|c|c.get(label.id.get())).is_some()}));
    }
    for row in store.rows().into_iter().filter(|r| r.source == "custom") {
        if let Some(spec) = row.spec {
            let formula = !spec.formula.trim().is_empty() && spec.formula.trim() != "0";
            rows.push(json!({"id":row.id,"name":row.name,"code":"","maximum":spec.max_level,
                "profession":false,"attack":formula,"formulaAvailable":formula,"originalElement":null,
                "configuredElement":spec.element,"timingAvailable":false}));
        }
    }
    rows.sort_by(|a, b| {
        a["name"]
            .as_str()
            .cmp(&b["name"].as_str())
            .then(a["id"].as_str().cmp(&b["id"].as_str()))
    });
    json!(rows)
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Card {
    pub entry_id: u64,
    pub skill_id: String,
    pub level: u16,
    pub element_override: Option<u32>,
    pub auto_cast_target: Option<u64>,
    pub auto_only: bool,
    pub motion_ms: Option<u32>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RotationRequest {
    pub source: Source,
    pub cards: Vec<Card>,
    pub duration_ms: u32,
    pub mode: String,
}
pub fn rotation(
    host: &Persistence,
    rules: &SkillRuleCatalog,
    request: RotationRequest,
) -> Result<Value, String> {
    if request.cards.len() > 32 || !(100..=600_000).contains(&request.duration_ms) {
        return Err("invalid rotation limits".into());
    }
    let runtime = host.runtime().ok_or("Select runtime catalog first")?;
    let project = host.resolve_draft(request.source.native_id.as_deref(), &request.source.draft)?;
    let mode = match request.mode.as_str() {
        "fixed" => RotationMode::Fixed,
        "priority" => RotationMode::Priority,
        "optimal" => RotationMode::Optimal,
        _ => return Err("invalid rotation mode".into()),
    };
    let cards = request
        .cards
        .iter()
        .map(|card| {
            Ok(RotationCard {
                entry_id: card.entry_id,
                skill_id: parse_skill(&card.skill_id)?,
                level: card.level,
                element_override: card.element_override,
                enabled: true,
                uses_aspd: true,
                auto_cast_target: card.auto_cast_target,
                auto_only: card.auto_only,
                motion_ms: card.motion_ms,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let result = runtime
        .calculate_project_rotation(
            &project,
            None,
            rules,
            &cards,
            RotationOptions {
                duration_ms: request.duration_ms,
                mode,
                max_events: MAX_EVENTS,
            },
            false,
        )
        .map_err(|e| e.to_string())?;
    let resolved_cards=request.cards.iter().zip(&result.project.calculation.skills).map(|(card,calculation)|
       json!({"entryId":card.entry_id,"appliedElement":calculation.inputs.attack_element})
    ).collect::<Vec<_>>();
    let timeline = result.timeline;
    let summary=timeline.by_skill.iter().map(|s|json!({"skillId":sid(&s.skill_id),"level":s.level,"count":s.count,"manualCount":s.manual_count,"autoCount":s.auto_count,"damagePerCast":s.damage_per_cast,"minDamagePerCast":s.min_damage_per_cast,"totalDamage":s.total_damage,"minTotalDamage":s.min_total_damage,"sharePercent":s.share_percent})).collect::<Vec<_>>();
    let events=timeline.events.iter().map(|s|json!({"entryId":s.entry_id,"skillId":sid(&s.skill_id),"level":s.level,"startMs":s.start_ms,"castEndMs":s.cast_end_ms,"gcdEndMs":s.gcd_end_ms,"cooldownEndMs":s.cooldown_end_ms,"aspdEndMs":s.aspd_end_ms,"damage":s.damage,"minDamage":s.min_damage,"triggeredBy":s.triggered_by.as_ref().map(sid),"triggeredByEntry":s.triggered_by_entry,"motionMs":s.motion_ms})).collect::<Vec<_>>();
    Ok(
        json!({"durationMs":timeline.duration_ms,"aspdMs":result.aspd_ms,"totalDamage":timeline.total_damage,"minTotalDamage":timeline.min_total_damage,"dps":timeline.dps,"optimalityProven":timeline.optimality_proven,"bySkill":summary,"events":events,"cards":resolved_cards}),
    )
}
