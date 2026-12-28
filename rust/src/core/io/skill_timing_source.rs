//! Read official delay arrays without executing Lua or looking up display names.
use super::query_tables::{read_assignments, Lua};
use crate::{skills::SkillIndex, timing::SkillTimingBase};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug)]
struct TimingRow {
    fixed: Vec<u32>,
    variable: Vec<u32>,
    global_post: Vec<u32>,
    cooldown: Vec<u32>,
}

#[derive(Debug)]
pub struct SkillTimingCatalog {
    rows: BTreeMap<u32, TimingRow>,
    unresolved: Vec<String>,
}

impl SkillTimingCatalog {
    pub fn read(source: &str, skills: &SkillIndex) -> Result<Self, String> {
        // Bind source symbols to themselves, including codes absent from the
        // CSV; this avoids silently equating an unknown code with ID 0.
        let symbols =
            Regex::new(r"\[\s*SKID\.([A-Za-z_][A-Za-z0-9_]*)\s*\]").map_err(|e| e.to_string())?;
        let mut codes = BTreeSet::new();
        for capture in symbols.captures_iter(source) {
            if !codes.insert(capture[1].to_owned()) {
                // The frozen text reader uses the first occurrence, whereas
                // Lua table assignment uses the last. Never silently choose.
                return Err(format!("duplicate skill delay code {}", &capture[1]));
            }
        }
        let key = |s: &str| Lua::Text(s.to_owned());
        let mut ns = Lua::Table(vec![
            (
                key("SKID"),
                Lua::Table(codes.iter().map(|s| (key(s), key(s))).collect()),
            ),
            (key("SKFLAG_NOREDUCT"), Lua::Integer(1)),
            (
                key("SKFLAG_DISABLE_FIXEDCASTING_REDUCTION"),
                Lua::Integer(2),
            ),
        ]);
        read_assignments(source, &mut ns)?;
        let mut ids = BTreeMap::<&str, BTreeSet<u32>>::new();
        for label in skills.labels() {
            ids.entry(&label.code).or_default().insert(label.id.get());
        }
        let mut rows = BTreeMap::new();
        let mut unresolved = Vec::new();
        for (code, record) in ns.field("SKILL_DELAY_LIST")?.rows()? {
            let code = code.text()?;
            let Some(matches) = ids.get(code).filter(|m| m.len() == 1) else {
                unresolved.push(code.to_owned());
                continue;
            };
            let id = *matches.first().expect("exactly one ID");
            let array = |field: &str| -> Result<Vec<u32>, String> {
                let entries = record.rows()?;
                let Some((_, values)) = entries.iter().find(|(name, _)| *name == key(field)) else {
                    return Ok(vec![0]);
                };
                let mut result = Vec::new();
                for (index, (k, v)) in values.rows()?.iter().enumerate() {
                    if k.int()? != index as i64 + 1 {
                        return Err(format!("{code}: nonsequential {field}"));
                    }
                    result.push(
                        u32::try_from(v.int()?)
                            .map_err(|_| format!("{code}: invalid {field} milliseconds"))?,
                    );
                }
                if result.is_empty() {
                    result.push(0);
                }
                Ok(result)
            };
            let row = TimingRow {
                fixed: array("SkillCastFixedDelay")?,
                variable: array("SkillCastStatDelay")?,
                global_post: array("SkillGlobalPostDelay")?,
                cooldown: array("SkillSinglePostDelay")?,
            };
            if rows.insert(id, row).is_some() {
                return Err(format!("multiple skill delay codes for ID {id}"));
            }
        }
        unresolved.sort();
        Ok(Self { rows, unresolved })
    }

    pub fn get(&self, id: u32) -> Option<SkillTimingBase<'_>> {
        let row = self.rows.get(&id)?;
        Some(SkillTimingBase {
            fixed_ms: &row.fixed,
            variable_ms: &row.variable,
            global_post_ms: &row.global_post,
            cooldown_ms: &row.cooldown,
        })
    }

    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.rows.keys().copied()
    }

    pub fn unresolved_codes(&self) -> &[String] {
        &self.unresolved
    }
}
