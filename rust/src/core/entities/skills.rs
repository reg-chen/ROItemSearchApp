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

pub struct SkillIndex(
    HashMap<String, SkillId>,
    Vec<SkillLabel>,
    Vec<SkillSourceName>,
);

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
        Ok(Self(ids, labels, source_names))
    }

    pub fn source_names(&self) -> &[SkillSourceName] {
        &self.2
    }

    pub fn labels(&self) -> &[SkillLabel] {
        &self.1
    }

    /// Exact numeric display label. Conflicting nonempty labels are not guessed.
    pub fn name_by_id(&self, id: u32) -> Option<&str> {
        let mut names = self
            .1
            .iter()
            .filter(|s| s.id.get() == id && !s.name.is_empty())
            .map(|s| s.name.as_str());
        let first = names.next()?;
        names.all(|n| n == first).then_some(first)
    }

    pub fn resolve(&self, code: &str) -> Result<SkillId, String> {
        let key = match code {
            "BA_FROSTJOKER" => "BA_FROSTJOKE",
            other => other,
        };
        self.0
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
