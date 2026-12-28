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

pub fn references(block: &str) -> Result<Vec<u64>, String> {
    fields(&REFERENCES, block)
        .map(|raw| raw.parse().map_err(|_| format!("invalid Combiitem: {raw}")))
        .collect()
}

fn ordered_members(block: &str) -> Vec<u64> {
    let mut seen = HashSet::new();
    fields(&MEMBERS, block)
        .filter(|raw| raw.bytes().all(|b| b.is_ascii_digit()))
        .filter_map(|raw| raw.parse().ok())
        .filter(|id| seen.insert(*id))
        .collect()
}
pub fn members(block: &str) -> HashSet<u64> {
    ordered_members(block).into_iter().collect()
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Sets {
    references: HashMap<u64, Vec<u64>>,
    requirements: HashMap<u64, HashSet<u64>>,
    // Presentation only: preserve the official Item list order.
    display_requirements: HashMap<u64, Vec<u64>>,
}

pub struct Activation<'a> {
    pub combo: u64,
    pub source: u64,
    pub owner: &'a Equipment,
}

/// Frozen common owner order: right weapon first, then stable slot number;
/// a duplicated item ID uses the first occurrence for set/skill-rule gates.
pub(crate) fn item_owners(gear: &[Equipment]) -> HashMap<u64, &Equipment> {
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
    owners
}

impl Sets {
    pub fn read(blocks: &HashMap<u64, String>) -> Result<Self, String> {
        Self::read_with_static(blocks, HashMap::new())
    }

    /// Static metadata rows replace entire Lua rows (including their set
    /// references), never contribute a second independent equipment source.
    pub(crate) fn read_with_static(
        blocks: &HashMap<u64, String>,
        mut static_refs: HashMap<u64, Vec<u64>>,
    ) -> Result<Self, String> {
        for (&id, block) in blocks {
            let ids = references(block).map_err(|err| format!("item {id}: {err}"))?;
            if static_refs.insert(id, ids).is_some() {
                return Err(format!("overlapping equipment sources for item {id}"));
            }
        }
        let mut sets = Self::default();
        for (id, ids) in static_refs {
            for combo in &ids {
                if let Some(rule) = blocks.get(combo).filter(|text| !text.is_empty()) {
                    if let std::collections::hash_map::Entry::Vacant(entry) =
                        sets.requirements.entry(*combo)
                    {
                        let ordered = ordered_members(rule);
                        entry.insert(ordered.iter().copied().collect());
                        sets.display_requirements.insert(*combo, ordered);
                    }
                }
            }
            if !ids.is_empty() {
                sets.references.insert(id, ids);
            }
        }
        Ok(sets)
    }

    /// Referenced source set and required member IDs. A missing definition
    /// is distinct from a valid empty member list.
    pub(crate) fn referenced(&self, item: u64) -> impl Iterator<Item = (u64, Option<&[u64]>)> + '_ {
        self.references
            .get(&item)
            .into_iter()
            .flatten()
            .copied()
            .map(|id| (id, self.display_requirements.get(&id).map(Vec::as_slice)))
    }

    /// Existing authoritative member IDs for one specific set definition.
    pub(crate) fn references_item(&self, item: u64) -> bool {
        self.references.contains_key(&item)
            || self
                .requirements
                .values()
                .any(|members| members.contains(&item))
    }

    pub(crate) fn required_members(&self, combo: u64) -> Option<&HashSet<u64>> {
        self.requirements.get(&combo)
    }

    pub fn active<'a>(&self, gear: &'a [Equipment]) -> Vec<Activation<'a>> {
        let owners = item_owners(gear);
        let slots = owners.iter().map(|(&id, piece)| (id, piece.slot)).collect();
        self.active_slots(&slots)
            .into_iter()
            .map(|(combo, source, _)| Activation {
                combo,
                source,
                owner: owners[&source],
            })
            .collect()
    }

    /// Exact set membership from actual executable item occurrences, including
    /// a slot-scoped enchant that has no physical equipment host.
    pub(crate) fn active_slots(&self, owners: &HashMap<u64, u16>) -> Vec<(u64, u64, u16)> {
        let mut sources: Vec<_> = owners.iter().map(|(&id, &slot)| (id, slot)).collect();
        sources.sort_by_key(|(id, slot)| (*slot != 4, *id));
        let equipped: HashSet<_> = sources.iter().map(|(id, _)| *id).collect();
        let mut claimed = HashSet::new();
        let mut active = Vec::new();
        for (source, slot) in sources {
            for &combo in self.references.get(&source).into_iter().flatten() {
                let Some(required) = self.requirements.get(&combo) else {
                    continue;
                };
                if required.is_subset(&equipped) && claimed.insert(combo) {
                    active.push((combo, source, slot));
                }
            }
        }
        active
    }
}

static BLOCKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[(\d+)\]\s*=\s*\{").unwrap());

/// Mirror the frozen Python block boundaries, including its trailing braces.
pub fn parse_blocks(source: &str) -> Result<HashMap<u64, String>, String> {
    parse_blocks_inner(source, false)
}

/// The custom ruleset is under our control; reject duplicate declarations
/// there while preserving the frozen official parser's last-entry semantics.
pub(crate) fn parse_unique_blocks(source: &str) -> Result<HashMap<u64, String>, String> {
    parse_blocks_inner(source, true)
}

fn parse_blocks_inner(source: &str, unique: bool) -> Result<HashMap<u64, String>, String> {
    let source = source.replace("\r\n", "\n").replace('\r', "\n");
    let source = source.strip_prefix('\u{feff}').unwrap_or(&source);
    let mut blocks = HashMap::new();
    let mut matches = BLOCKS.captures_iter(source).peekable();
    while let Some(current) = matches.next() {
        let id = current[1]
            .parse::<u64>()
            .map_err(|_| format!("invalid equipment id: {}", &current[1]))?;
        let start = current.get(0).unwrap().end();
        let end = matches
            .peek()
            .map_or(source.len(), |next| next.get(0).unwrap().start());
        let body = source[start..end].trim().trim_end_matches(',');
        if blocks.insert(id, format!("{{{body}}}")).is_some() && unique {
            return Err(format!("duplicate equipment block {id}"));
        }
    }
    Ok(blocks)
}

/// The two raw TWRO tables; derived attack-trigger items are added separately.
pub fn twro_blocks(base: &str, overrides: &str) -> Result<HashMap<u64, String>, String> {
    let mut blocks = parse_blocks(base)?;
    blocks.extend(parse_blocks(overrides)?);
    Ok(blocks)
}

static EQUIP_HOOK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^OnStartEquip\s*=\s*function\s*\(\s*\)\s*$").unwrap());

/// Read the ordinary OnStartEquip body without treating pretend-equip as active.
/// Line numbers are relative to the preserved equipment block.
pub fn equip_script(block: &str) -> Result<Vec<crate::script::ScriptLine>, String> {
    use crate::script::{parse_lines, Statement};
    let mut started = false;
    let mut depth = 0usize;
    let mut statements = Vec::new();
    for (index, raw) in block.lines().enumerate() {
        let line = raw.split("--").next().unwrap_or("").trim();
        if !started {
            if EQUIP_HOOK.is_match(line) {
                started = true;
            } else if line.contains("OnStartEquip") {
                return Err(format!(
                    "unsupported OnStartEquip header at line {}",
                    index + 1
                ));
            }
            continue;
        }
        if line.trim_end_matches(',').trim() == "end" && depth == 0 {
            return Ok(statements);
        }
        for parsed in parse_lines(raw, index + 1) {
            match &parsed.statement {
                Statement::If(_) => depth += 1,
                Statement::Unsupported(_)
                    if line
                        .strip_prefix("if")
                        .is_some_and(|s| s.starts_with(char::is_whitespace)) =>
                {
                    depth += 1;
                }
                Statement::End => depth = depth.saturating_sub(1),
                _ => {}
            }
            statements.push(parsed);
        }
    }
    if started {
        Err("unclosed OnStartEquip hook".into())
    } else {
        Ok(statements)
    }
}
