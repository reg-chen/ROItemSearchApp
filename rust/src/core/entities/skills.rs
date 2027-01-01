//! Resolve client codes once when loading the skill trigger catalog.
use crate::triggers::{Catalog, Loadout, Rule};
use crate::{Id, SkillId};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU32;

#[derive(Deserialize)]
struct Row {
    #[serde(rename = "ID")]
    id: String,
    #[serde(rename = "Code")]
    code: String,
    #[serde(rename = "Name", default)]
    name: String,
    #[serde(rename = "Slv", default)]
    damage_level: String,
    #[serde(rename = "Calculation", default)]
    formula: String,
}

pub struct SkillIndex {
    by_code: HashMap<String, SkillId>,
    labels: Vec<SkillLabel>,
    source_names: Vec<SkillSourceName>,
    by_id: HashMap<NonZeroU32, Vec<usize>>,
}

/// Exact indexed identity; ambiguous names and codes are independently unavailable.
pub struct SkillIdentity<'a> {
    pub id: NonZeroU32,
    pub name: Option<&'a str>,
    pub code: Option<&'a str>,
}

/// Source name record retained even when a client code is absent.
#[derive(Debug, Clone)]
pub struct SkillSourceName {
    pub id: NonZeroU32,
    pub canonical_id: bool,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct SkillLabel {
    pub id: NonZeroU32,
    pub code: String,
    pub name: String,
    /// Frozen damage selector marker (Slv); never infer from learned tree.
    pub damage_max: Option<u16>,
    pub formula_present: bool,
}

impl SkillIndex {
    pub fn read(data: &[u8]) -> Result<Self, String> {
        let mut reader = csv::ReaderBuilder::new().flexible(true).from_reader(data);
        let mut ids = HashMap::new();
        let mut labels = Vec::new();
        let mut source_names = Vec::new();
        let mut by_id: HashMap<NonZeroU32, Vec<usize>> = HashMap::new();
        for row in reader.deserialize::<Row>() {
            let row = row.map_err(|error| error.to_string())?;
            let Ok(id) = row.id.trim().parse::<NonZeroU32>() else {
                continue;
            };
            source_names.push(SkillSourceName {
                id,
                canonical_id: row.id.trim() == id.to_string(),
                name: row.name.clone(),
            });
            let code = row.code.trim();
            if !code.is_empty() {
                ids.insert(code.to_owned(), SkillId(Id::Official(id)));
                by_id.entry(id).or_default().push(labels.len());
                labels.push(SkillLabel {
                    id,
                    code: code.to_owned(),
                    name: row.name.trim().to_owned(),
                    damage_max: row
                        .damage_level
                        .trim()
                        .parse::<u16>()
                        .ok()
                        .filter(|n| *n > 0),
                    formula_present: !row.formula.trim().is_empty() && row.formula.trim() != "0",
                });
            }
        }
        Ok(Self {
            by_code: ids,
            labels,
            source_names,
            by_id,
        })
    }

    pub fn source_names(&self) -> &[SkillSourceName] {
        &self.source_names
    }

    pub fn labels(&self) -> &[SkillLabel] {
        &self.labels
    }

    /// ID query returns the source-backed identity, without copying its strings.
    pub fn identity_by_id(&self, id: u32) -> Option<SkillIdentity<'_>> {
        let id = NonZeroU32::new(id)?;
        let indices = self.by_id.get(&id)?;
        let rows = || indices.iter().map(|i| &self.labels[*i]);
        fn unique<'a>(mut values: impl Iterator<Item = &'a str>) -> Option<&'a str> {
            let first = values.next()?;
            values.all(|value| value == first).then_some(first)
        }
        Some(SkillIdentity {
            id,
            name: unique(
                rows()
                    .map(|row| row.name.as_str())
                    .filter(|name| !name.is_empty()),
            ),
            code: unique(rows().map(|row| row.code.as_str())),
        })
    }

    pub fn name_by_id(&self, id: u32) -> Option<&str> {
        self.identity_by_id(id)?.name
    }

    pub fn resolve(&self, code: &str) -> Result<SkillId, String> {
        let key = match code {
            "BA_FROSTJOKER" => "BA_FROSTJOKE",
            other => other,
        };
        self.by_code
            .get(key)
            .cloned()
            .ok_or_else(|| format!("unknown skill code: {code}"))
    }
}

pub struct SkillTriggers {
    rules: Vec<(Rule, Vec<SkillId>)>,
    pub bindings: HashMap<String, Vec<String>>,
}

impl SkillTriggers {
    pub fn link(catalog: Catalog, index: &SkillIndex) -> Result<Self, String> {
        let mut rules = Vec::new();
        for rule in catalog.rules {
            let mut ids = Vec::new();
            for code in &rule.skills {
                let id = index
                    .resolve(code)
                    .map_err(|error| format!("item {}: {error}", rule.item))?;
                ids.push(id);
            }
            rules.push((rule, ids));
        }
        Ok(Self {
            rules,
            bindings: catalog.bindings,
        })
    }

    pub fn active<'a>(
        &'a self,
        state: &'a Loadout,
        checked: &'a HashSet<SkillId>,
    ) -> impl Iterator<Item = (&'a Rule, u8)> {
        self.rules.iter().filter_map(move |(rule, ids)| {
            if !ids.iter().any(|id| checked.contains(id)) {
                return None;
            }
            rule.partner_refine(state).map(|level| (rule, level))
        })
    }
}

#[cfg(test)]
mod identity_tests {
    use super::*;
    #[test]
    fn identity_resolves_name_and_code_independently() {
        let index = SkillIndex::read(
            b"ID,Code,Name\n1,A,First\n1,B,First\n2,C,Second\n2,C,Other\n3,D,\n3,D,Third\n",
        )
        .unwrap();
        let one = index.identity_by_id(1).unwrap();
        assert_eq!(one.name, Some("First"));
        assert_eq!(one.code, None);
        let two = index.identity_by_id(2).unwrap();
        assert_eq!(two.name, None);
        assert_eq!(two.code, Some("C"));
        assert_eq!(index.name_by_id(3), Some("Third"));
        assert!(index.identity_by_id(0).is_none());
        assert!(index.identity_by_id(99).is_none());
    }
}
