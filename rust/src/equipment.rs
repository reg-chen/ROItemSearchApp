//! Resolve official set bonuses without evaluating their effect scripts.
use crate::{Equipment, Id, ItemId};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

static REFERENCES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Combiitem\s*=\s*\{([^}]*)}").unwrap());
static MEMBERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"Item\s*=\s*\{([^}]*)}").unwrap());

fn fields<'a>(pattern: &Regex, block: &'a str) -> impl Iterator<Item = &'a str> {
    pattern
        .captures(block)
        .and_then(|caps| caps.get(1))
        .into_iter()
        .flat_map(|body| body.as_str().split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

pub fn references(block: &str) -> Result<Vec<u32>, String> {
    fields(&REFERENCES, block)
        .map(|raw| raw.parse().map_err(|_| format!("invalid Combiitem: {raw}")))
        .collect()
}

pub fn members(block: &str) -> HashSet<u32> {
    fields(&MEMBERS, block)
        .filter(|raw| raw.bytes().all(|b| b.is_ascii_digit()))
        .filter_map(|raw| raw.parse().ok())
        .collect()
}

#[derive(Default)]
pub struct Sets {
    references: HashMap<u32, Vec<u32>>,
    requirements: HashMap<u32, HashSet<u32>>,
}

pub struct Activation<'a> {
    pub combo: u32,
    pub source: u32,
    pub owner: &'a Equipment,
}

impl Sets {
    pub fn read(blocks: &HashMap<u32, String>) -> Result<Self, String> {
        let mut sets = Self::default();
        for (&id, block) in blocks {
            let ids = references(block).map_err(|err| format!("item {id}: {err}"))?;
            for combo in &ids {
                if let Some(rule) = blocks.get(combo).filter(|text| !text.is_empty()) {
                    sets.requirements
                        .entry(*combo)
                        .or_insert_with(|| members(rule));
                }
            }
            if !ids.is_empty() {
                sets.references.insert(id, ids);
            }
        }
        Ok(sets)
    }

    pub fn active<'a>(&self, gear: &'a [Equipment]) -> Vec<Activation<'a>> {
        let mut owners = HashMap::new();
        let mut slots: Vec<_> = gear.iter().collect();
        slots.sort_by_key(|piece| (piece.slot != 4, piece.slot));
        for piece in slots {
            let sockets = piece.cards.iter().chain(&piece.enchants).flatten();
            for item in std::iter::once(&piece.item).chain(sockets) {
                if let ItemId(Id::Official(id)) = item {
                    owners.entry(id.get()).or_insert(piece);
                }
            }
        }
        let mut sources: Vec<_> = owners.into_iter().collect();
        sources.sort_by_key(|(id, piece)| (piece.slot != 4, *id));
        let equipped: HashSet<_> = sources.iter().map(|(id, _)| *id).collect();
        let mut claimed = HashSet::new();
        let mut active = Vec::new();
        for (source, owner) in sources {
            for &combo in self.references.get(&source).into_iter().flatten() {
                let Some(required) = self.requirements.get(&combo) else {
                    continue;
                };
                if required.is_subset(&equipped) && claimed.insert(combo) {
                    active.push(Activation {
                        combo,
                        source,
                        owner,
                    });
                }
            }
        }
        active
    }
}
