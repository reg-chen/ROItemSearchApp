//! Bounded, read-only source view of actual item and set data. No evaluation.
use super::runtime_catalog::RuntimeCatalog;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

const MAX_IDS: usize = 64;
const MAX_LINES: usize = 96;
const MAX_LINE_CHARS: usize = 320;
const MAX_SETS: usize = 128;
const MAX_MEMBERS: usize = 64;
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemSource {
    pub id: String,
    pub name: Option<String>,
    pub description: Vec<String>,
    pub raw_program: Vec<String>,
    pub program_state: &'static str,
    pub item_type: Option<String>,
    pub static_values: Option<Vec<Option<String>>>,
    pub truncated: bool,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetMember {
    pub id: String,
    pub name: Option<String>,
    pub present: bool,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetSource {
    pub id: String,
    pub members: Vec<SetMember>,
    pub raw_program: Vec<String>,
    pub source_complete: bool,
    pub all_members_present: bool,
    pub truncated: bool,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemSources {
    pub items: Vec<ItemSource>,
    pub sets: Vec<SetSource>,
    pub evaluation_status: &'static str,
    pub truncated: bool,
}
fn bounded(value: &str) -> String {
    value.chars().take(MAX_LINE_CHARS).collect()
}
fn lines<'a>(values: impl Iterator<Item = &'a str>) -> (Vec<String>, bool) {
    let mut truncated = false;
    let mut rows = Vec::new();
    for value in values {
        if rows.len() >= MAX_LINES {
            truncated = true;
            break;
        }
        let mut chars = value.chars();
        rows.push(chars.by_ref().take(MAX_LINE_CHARS).collect());
        truncated |= chars.next().is_some();
    }
    (rows, truncated)
}
impl RuntimeCatalog {
    /// Request is a set of displayed item IDs, not a validated Build. Set
    /// membership presence here never means an evaluated active effect.
    pub fn item_sources(&self, ids: &[String]) -> Result<ItemSources, String> {
        if ids.len() > MAX_IDS {
            return Err("too many item source IDs".into());
        }
        let mut selected = BTreeSet::new();
        for id in ids {
            let n = id
                .parse::<u64>()
                .ok()
                .filter(|n| *n > 0 && n.to_string() == *id)
                .ok_or("invalid official item source ID")?;
            selected.insert(n);
        }
        let name = |id| self.items.get(id).map(|item| bounded(&item.display_name()));
        let mut items = Vec::new();
        let mut groups = BTreeMap::new();
        for &id in &selected {
            let (description, desc_truncated) = self
                .items
                .get(id)
                .map(|i| lines(i.description.iter().map(String::as_str)))
                .unwrap_or_default();
            let program = self.programs.item_source(id);
            let (raw_program, program_truncated) = program
                .as_ref()
                .map(|p| lines(p.iter().map(|l| l.source.as_str())))
                .unwrap_or_default();
            let metadata = self.programs.item_metadata(id).ok();
            let program_state = if program.is_err() {
                "missing"
            } else if metadata.is_none() {
                "metadata_error"
            } else {
                "available"
            };
            for (set, members) in self.programs.referenced_sets(id) {
                groups.entry(set).or_insert(members);
            }
            items.push(ItemSource {
                id: id.to_string(),
                name: name(id),
                description,
                raw_program,
                program_state,
                item_type: metadata.map(|m| format!("{:?}", m.kind)),
                static_values: metadata.and_then(|m| {
                    m.stats.as_ref().map(|s| {
                        s.values
                            .iter()
                            .take(64)
                            .map(|v| v.map(|v| v.to_string()))
                            .collect()
                    })
                }),
                truncated: desc_truncated
                    || program_truncated
                    || metadata
                        .and_then(|m| m.stats.as_ref())
                        .is_some_and(|s| s.values.len() > 64),
            });
        }
        let mut truncated = groups.len() > MAX_SETS;
        let mut sets = Vec::new();
        for (id, required) in groups.into_iter().take(MAX_SETS) {
            let prog = self.programs.item_source(id);
            let (raw_program, prog_truncated) = prog
                .as_ref()
                .map(|p| lines(p.iter().map(|l| l.source.as_str())))
                .unwrap_or_default();
            let required = required.map(|r| r.iter().copied().collect::<BTreeSet<_>>());
            let source_complete = required.is_some() && prog.is_ok();
            let all_members_present = required
                .as_ref()
                .is_some_and(|r| !r.is_empty() && r.is_subset(&selected));
            let member_truncated = required.as_ref().is_some_and(|r| r.len() > MAX_MEMBERS);
            let members = required
                .into_iter()
                .flatten()
                .take(MAX_MEMBERS)
                .map(|n| SetMember {
                    id: n.to_string(),
                    name: name(n),
                    present: selected.contains(&n),
                })
                .collect();
            sets.push(SetSource {
                id: id.to_string(),
                members,
                raw_program,
                source_complete,
                all_members_present,
                truncated: prog_truncated || member_truncated,
            });
        }
        truncated |= items.iter().any(|i| i.truncated) || sets.iter().any(|s| s.truncated);
        Ok(ItemSources {
            items,
            sets,
            evaluation_status: "source_only",
            truncated,
        })
    }
}
