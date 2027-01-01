//! Read official per-level SP amounts without executing client Lua.
use super::query_tables::{read_assignments, Lua};
use crate::skills::SkillIndex;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug)]
pub struct SkillCostCatalog {
    rows: BTreeMap<u32, Vec<Option<u32>>>,
}

impl SkillCostCatalog {
    pub fn read(source: &str, skills: &SkillIndex) -> Result<Self, String> {
        let symbols =
            regex::Regex::new(r"SKID\.([A-Za-z_][A-Za-z0-9_]*)").map_err(|e| e.to_string())?;
        let names: BTreeSet<_> = symbols
            .captures_iter(source)
            .map(|c| c[1].to_owned())
            .collect();
        let key = |s: &str| Lua::Text(s.to_owned());
        let job_symbols =
            regex::Regex::new(r"JOBID\.([A-Za-z_][A-Za-z0-9_]*)").map_err(|e| e.to_string())?;
        let jobs: BTreeSet<_> = job_symbols
            .captures_iter(source)
            .map(|c| c[1].to_owned())
            .collect();
        let mut ns = Lua::Table(vec![
            (
                key("SKID"),
                Lua::Table(names.iter().map(|s| (key(s), key(s))).collect()),
            ),
            (
                key("JOBID"),
                Lua::Table(jobs.iter().map(|s| (key(s), key(s))).collect()),
            ),
        ]);
        read_assignments(source, &mut ns)?;
        let mut codes = BTreeMap::<&str, BTreeSet<u32>>::new();
        for label in skills.labels() {
            codes.entry(&label.code).or_default().insert(label.id.get());
        }
        let mut rows = BTreeMap::new();
        let mut ambiguous = BTreeSet::new();
        for (code, record) in ns.field("SKILL_INFO_LIST")?.rows()? {
            let Some(ids) = codes.get(code.text()?).filter(|ids| ids.len() == 1) else {
                continue;
            };
            let id = *ids.first().expect("one ID");
            let Ok(max) = record
                .field("MaxLv")
                .and_then(Lua::int)
                .and_then(|n| u16::try_from(n).map_err(|_| "invalid max level".into()))
            else {
                continue;
            };
            if max == 0 || max > 1000 {
                continue;
            }
            let Ok(values) = record.field("SpAmount") else {
                continue;
            };
            let amounts = (1..=max)
                .map(|level| {
                    values
                        .index(i64::from(level))
                        .and_then(Lua::int)
                        .ok()
                        .and_then(|v| u32::try_from(v).ok())
                })
                .collect::<Vec<_>>();
            if rows.insert(id, amounts).is_some() {
                ambiguous.insert(id);
            }
        }
        for id in ambiguous {
            rows.remove(&id);
        }
        Ok(Self { rows })
    }

    /// A missing level or malformed source entry is not a cost of zero.
    pub fn cost(&self, id: u32, level: u16) -> Option<u32> {
        let index = usize::from(level.checked_sub(1)?);
        self.rows.get(&id)?.get(index).copied().flatten()
    }
}
