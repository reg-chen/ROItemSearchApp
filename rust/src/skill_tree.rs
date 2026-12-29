//! Resolve prerequisites at the stage where each skill is introduced.
use crate::skills::SkillIndex;
use crate::SkillId;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Requirement {
    pub code: String,
    pub level: u16,
}

#[derive(Deserialize)]
pub struct Definition {
    pub maximum: u16,
    pub quest: bool,
    pub defaults: Vec<Requirement>,
    pub overrides: HashMap<String, Vec<Requirement>>,
}

#[derive(Default, Deserialize)]
pub struct Sources {
    pub positions: HashMap<String, Vec<String>>,
    pub definitions: HashMap<String, Definition>,
    pub extras: HashMap<String, Vec<String>>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Node {
    pub code: String,
    pub maximum: u16,
    pub quest: bool,
    pub requires: Vec<Requirement>,
}

pub type ResolvedSkill = (SkillId, Vec<(SkillId, u16)>);

impl Node {
    pub fn resolve(&self, index: &SkillIndex) -> Result<ResolvedSkill, String> {
        let mut requires = Vec::new();
        for need in &self.requires {
            requires.push((index.resolve(&need.code)?, need.level));
        }
        Ok((index.resolve(&self.code)?, requires))
    }
}

impl Sources {
    pub fn tree(&self, chain: &[String]) -> Result<Vec<Node>, String> {
        let mut slots = HashMap::new();
        let mut rows = Vec::new();
        for (position, stage) in chain.iter().enumerate() {
            let codes = self.positions.get(stage).into_iter().flatten();
            let extra = self.extras.get(stage).into_iter().flatten();
            for code in codes.chain(extra) {
                let source = self
                    .definitions
                    .get(code)
                    .ok_or_else(|| format!("{stage}: missing skill {code}"))?;
                if source.maximum == 0 {
                    return Err(format!("{stage}: invalid MaxLv for {code}"));
                }
                let requires = chain[..=position]
                    .iter()
                    .rev()
                    .find_map(|job| source.overrides.get(&format!("JT_{}", job.to_uppercase())))
                    .unwrap_or(&source.defaults);
                let node = Node {
                    code: code.clone(),
                    maximum: source.maximum,
                    quest: source.quest || self.extras.get(stage).is_some_and(|v| v.contains(code)),
                    requires: requires.clone(),
                };
                // Python dict replacement preserves the original insertion position.
                let slot = *slots.entry(code).or_insert(rows.len());
                if slot == rows.len() {
                    rows.push(node);
                } else {
                    rows[slot] = node;
                }
            }
        }
        Ok(rows)
    }
}
