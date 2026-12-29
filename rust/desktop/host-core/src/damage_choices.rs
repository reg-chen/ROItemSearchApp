//! Frozen original damage selector eligibility: actual Slv and job selectskill
//! prefix evidence, distinct from the skill-tree and the learned selection.
use crate::persistence::Draft;
use ro_core::{core::io::runtime_catalog::RuntimeCatalog, skills::SkillIndex};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};
#[derive(Deserialize)]
struct Prefixes {
    schema_version: u32,
    jobs: BTreeMap<u32, Vec<String>>,
}
static PREFIXES: LazyLock<Prefixes> = LazyLock::new(|| {
    serde_json::from_slice(include_bytes!(
        "../../../data/json/damage_job_prefixes.json"
    ))
    .expect("frozen damage job prefix profile")
});
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DamageSkillChoice {
    pub id: String,
    pub name: String,
    pub maximum: u16,
    pub learned: Option<u16>,
    pub learned_valid: bool,
    pub formula_available: bool,
}
pub fn choices(runtime: &RuntimeCatalog, draft: &Draft) -> Vec<DamageSkillChoice> {
    choices_with_rules(runtime, draft, &runtime.skill_rules)
}
pub fn choices_with_rules(
    runtime: &RuntimeCatalog,
    draft: &Draft,
    rules: &ro_core::skill_rules::SkillRuleCatalog,
) -> Vec<DamageSkillChoice> {
    if PREFIXES.schema_version != 1 {
        return Vec::new();
    }
    let Some(prefixes) = PREFIXES.jobs.get(&draft.job_id) else {
        return Vec::new();
    };
    let learned = draft
        .skills
        .iter()
        .map(|s| (s.id.as_str(), s.level))
        .collect::<BTreeMap<_, _>>();
    let mut seen = BTreeSet::new();
    runtime
        .skills
        .labels()
        .iter()
        .filter_map(|s| {
            let skill = ro_core::SkillId(ro_core::Id::Official(s.id));
            let effective = rules.get(&skill);
            let max = effective.map(|r| r.spec().max_level).or(s.damage_max)?;
            let (prefix, _) = s.code.split_once('_')?;
            if !prefixes.iter().any(|p| p == prefix) || !seen.insert(s.id.get()) {
                return None;
            }
            let id = s.id.to_string();
            let level = learned.get(id.as_str()).copied();
            let name = label(&runtime.skills, s.id.get());
            Some(DamageSkillChoice {
                id,
                name,
                maximum: max,
                learned: level,
                learned_valid: level.is_some_and(|l| l > 0 && l <= max),
                formula_available: effective.is_some_and(|r| r.spec().formula.trim() != "0"),
            })
        })
        .collect()
}
fn label(index: &SkillIndex, id: u32) -> String {
    index
        .name_by_id(id)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("#{id}"))
}
