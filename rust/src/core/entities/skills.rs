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
}

pub struct SkillIndex(HashMap<String, SkillId>, Vec<SkillLabel>);

#[derive(Debug, Clone)]
pub struct SkillLabel {
    pub id: NonZeroU32,
    pub code: String,
    pub name: String,
}

impl SkillIndex {
    pub fn read(data: &[u8]) -> Result<Self, String> {
        let mut reader = csv::ReaderBuilder::new().flexible(true).from_reader(data);
        let mut ids = HashMap::new();
        let mut labels = Vec::new();
        for row in reader.deserialize::<Row>() {
            let row = row.map_err(|error| error.to_string())?;
            let Ok(id) = row.id.trim().parse::<NonZeroU32>() else {
                continue;
            };
            let code = row.code.trim();
            if !code.is_empty() {
                ids.insert(code.to_owned(), SkillId(Id::Official(id)));
                labels.push(SkillLabel {
                    id,
                    code: code.to_owned(),
                    name: row.name.trim().to_owned(),
                });
            }
        }
        Ok(Self(ids, labels))
    }

    pub fn labels(&self) -> &[SkillLabel] {
        &self.1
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
