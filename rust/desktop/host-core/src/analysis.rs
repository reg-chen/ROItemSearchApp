//! Presentation-only projection of the shared native comparison and rotation facades.
//! No damage, effect, timing or scheduling formulas live here.
use crate::{
    effect_projection::labels,
    persistence::{Draft, Persistence},
};
use ro_core::{
    core::calculation::diagnostics::Issue,
    core::calculation::rotation::{RotationCard, RotationMode, RotationOptions, MAX_EVENTS},
    core::io::{
        adapters::project_comparison::{ColumnDelta, ComparisonCandidate},
        project_json::NativeProject,
        runtime_catalog::RuntimeCatalog,
    },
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
// The Core comparison DTO already serializes integral deltas and ranges as
// exact decimal strings. Its underlying AttackBase and SkillSegmentInput
// are shared calculation types; adapt their remaining i64 display fields
// at the host wire boundary without modifying their calculation semantics.
fn attack_wire(attack: &ro_core::attack::AttackBase) -> Value {
    let mut wire = json!(attack);
    macro_rules! exact {
        ($($field:ident),* $(,)?) => {$(
            wire[stringify!($field)] = json!(attack.$field.to_string());
        )*};
    }
    exact!(
        refine_weapon_min,
        refine_weapon_max,
        special_atk_min,
        special_atk_max,
        investigate,
        natk,
        fatk,
        front_atk,
        effective_cri,
        matkf,
        magic_min,
        magic_max
    );
    for (field, refinement) in [
        ("right_refine", attack.right_refine),
        ("left_refine", attack.left_refine),
    ] {
        wire[field]["trait_attack"] = json!(refinement.trait_attack.to_string());
        wire[field]["variance"] = json!(refinement.variance.to_string());
        wire[field]["variance_min"] = json!(refinement.variance_min.to_string());
    }
    wire
}

fn comparison_wire(delta: &ColumnDelta) -> Value {
    let mut wire = json!(delta);
    if let Some(rows) = wire["damage"].as_array_mut() {
        for (row, damage) in rows.iter_mut().zip(&delta.damage) {
            row["attack"]["baseline"] = attack_wire(&damage.attack.baseline);
            row["attack"]["current"] = attack_wire(&damage.attack.current);
            if let Some(segments) = row["segments"].as_array_mut() {
                for (segment, data) in segments.iter_mut().zip(&damage.segments) {
                    for (side, value) in [("baseline", data.baseline), ("current", data.current)] {
                        if let Some(value) = value {
                            segment[side]["input"]["skill_special_atk"] =
                                json!(value.input.skill_special_atk.to_string());
                        }
                    }
                }
            }
        }
    }
    wire
}
fn column_issues(entry_id: u64, mut issues: Vec<Issue>) -> Vec<Issue> {
    for issue in &mut issues {
        issue.location.entry_id.get_or_insert(entry_id);
    }
    issues
}
pub fn compare(
    host: &Persistence,
    rules: &SkillRuleCatalog,
    request: CompareRequest,
) -> Result<Value, String> {
    let runtime = host.runtime().ok_or("Select runtime catalog first")?;
    let projects = resolve_comparison(host, &request)?;
    compare_resolved(runtime, rules, request, projects)
}
pub fn comparison_index(request: &CompareRequest) -> Result<usize, String> {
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
    Ok(base_index)
}
pub fn resolve_comparison(
    host: &Persistence,
    request: &CompareRequest,
) -> Result<Vec<Result<NativeProject, String>>, String> {
    comparison_index(request)?;
    Ok(request
        .entries
        .iter()
        .map(|e| host.resolve_draft(e.source.native_id.as_deref(), &e.source.draft))
        .collect())
}
pub fn compare_resolved(
    runtime: &RuntimeCatalog,
    rules: &SkillRuleCatalog,
    request: CompareRequest,
    projects: Vec<Result<NativeProject, String>>,
) -> Result<Value, String> {
    let base_index = comparison_index(&request)?;
    if projects.len() != request.entries.len() {
        return Err("comparison snapshot size mismatch".into());
    }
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
        if let Err(reason)=p{
            let issues=column_issues(e.entry_id,vec![Issue::rejected("comparison_source_unavailable","project").message(reason)]);
            return json!({"entryId":e.entry_id,"complete":false,"error":reason,"issues":issues,"blockingIssues":issues});
        }
        let c=result.columns.iter().find(|c|c.entry_id==e.entry_id).expect("validated candidate");
        match &c.result {
            Err(err)=>{
                let issues=column_issues(e.entry_id,err.issues());
                let blocking=issues.iter().filter(|x|x.blocks_completion()).collect::<Vec<_>>();
                json!({"entryId":e.entry_id,"complete":false,"error":err.to_string(),"issues":issues,"blockingIssues":blocking})
            },
            Ok(p)=>{
                let a=&p.calculation.character;
                let stats= Stat::ALL.map(|s| a.effects.character.final_stats.total.get(s).to_string());
                let skills=p.calculation.skills.iter().map(|s|json!({"skillId":sid(&s.id),"level":s.level,"minimum":s.damage.total_damage_min.to_string(),"maximum":s.damage.total_damage.to_string()})).collect::<Vec<_>>();
                let issues=column_issues(e.entry_id,p.issues());
                let blocking=issues.iter().filter(|x|x.blocks_completion()).collect::<Vec<_>>();
                json!({"entryId":e.entry_id,"complete":p.complete(),"diagnostics":p.diagnostics.iter().map(|x|format!("{x:?}")).collect::<Vec<_>>(),"blockingDiagnostics":p.diagnostics.iter().filter(|x|x.blocks_completion()).map(|x|format!("{x:?}")).collect::<Vec<_>>(),"issues":issues,"blockingIssues":blocking,"stats":stats,"hp":a.status.hp.maximum.to_string(),"sp":a.status.sp.maximum.to_string(),"aspd":a.status.aspd.as_ref().ok().map(|v|v.rounded),"skills":skills,"delta":c.delta.as_ref().map(comparison_wire)})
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
            result.columns.iter().position(|c|c.entry_id==entry.entry_id).and_then(|i|effect.values[i])
        }).collect::<Vec<_>>();
        let exact_deltas=request.entries.iter().map(|entry|{
            result.columns.iter().position(|c|c.entry_id==entry.entry_id).and_then(|i|effect.exact_deltas[i])
        }).collect::<Vec<_>>();
        json!({"id":id,"key":effect.key,"label":label,"labelEn":label_en,"unit":format!("{:?}",effect.key.unit),"values":values,"exactDeltas":exact_deltas})
    }).collect::<Vec<_>>();
    Ok(json!({"schemaVersion":2,"baseline":request.baseline,"columns":columns,"effects":effects}))
}
/// Exact original rotation picker: profession source max-level entries by
/// default, every named source skill searchable, including non-damage skills.
pub fn rotation_catalog(
    runtime: &ro_core::core::io::runtime_catalog::RuntimeCatalog,
    store: &crate::skill_store::SkillStore,
    job_id: u32,
) -> Value {
    let job = crate::damage_choices::choices_with_rules(
        runtime,
        &Draft {
            job_id,
            ..Default::default()
        },
        store.rules(),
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
        let gap = runtime.skill_rules.source_gap(&id);
        let maximum = effective
            .map(|s| s.max_level)
            .or(label.damage_max)
            .or_else(|| gap.is_none().then_some(1));
        rows.push(json!({"id":key,"name":name,"code":label.code,"maximum":maximum,
            "profession":job.contains(&key),"attack":label.formula_present||formula,"formulaAvailable":formula,"sourceGap":gap,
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
    validate_rotation(&request)?;
    let runtime = host.runtime().ok_or("Select runtime catalog first")?;
    let project = host.resolve_draft(request.source.native_id.as_deref(), &request.source.draft)?;
    rotation_resolved(runtime, rules, request, project)
}
pub fn validate_rotation(request: &RotationRequest) -> Result<(), String> {
    if request.cards.len() > 32 || !(100..=600_000).contains(&request.duration_ms) {
        return Err("invalid rotation limits".into());
    }
    Ok(())
}
pub fn rotation_resolved(
    runtime: &RuntimeCatalog,
    rules: &SkillRuleCatalog,
    request: RotationRequest,
    project: NativeProject,
) -> Result<Value, String> {
    validate_rotation(&request)?;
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
