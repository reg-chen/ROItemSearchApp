//! Rune monument group evidence is independent of enchant/refinement grade.
//! Missing official group rows keep the frozen UI's explicit 0..=6 fallback
//! for a known monument ID; the result never claims authoritative coverage.
use crate::loadout::LoadoutCatalog;
use crate::query_tables::{read_assignments, Lua};
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::num::NonZeroU64;
use std::sync::LazyLock;

pub const LEGACY_GROUP_LIMIT: u8 = 6;
pub const RUNE_GROUP_GET: u32 = 263;
pub const RUNE_REFINE_GET: u32 = 264;

static STONE_ROW: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\s*RUNESETIDTBL\.(\w+)\s*\]\s*=\s*\{").unwrap());
static SLOT_LIST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)\bRuneSet_SlotList\s*=\s*\{([^}]*)\}").unwrap());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuneLimit {
    Official(u8),
    /// Frozen _sync_rune_grade_limit uses item.get("rune_max_groups", 6).
    LegacyFallback,
}

impl RuneLimit {
    pub fn maximum(self) -> u8 {
        match self {
            Self::Official(value) => value,
            Self::LegacyFallback => LEGACY_GROUP_LIMIT,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuneSelection {
    pub item: NonZeroU64,
    pub groups: u8,
    pub refine: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuneError {
    UnknownMonument,
    MissingProgram,
    GroupLimit { actual: u8, maximum: u8 },
    RefineLimit(u8),
}

/// Separate state rather than ordinary Equipment.grade; the Build facade
/// will derive get(263)/get(264) from this validated input.
#[derive(Clone, Copy)]
pub struct ValidatedRune<'a> {
    selection: RuneSelection,
    limit: RuneLimit,
    programs: &'a LoadoutCatalog,
}

impl ValidatedRune<'_> {
    pub(crate) fn programs(&self) -> &LoadoutCatalog {
        self.programs
    }
    pub fn selection(self) -> RuneSelection {
        self.selection
    }
    pub fn limit(self) -> RuneLimit {
        self.limit
    }
    pub fn get_values(self) -> [(u32, i128); 2] {
        [
            (RUNE_GROUP_GET, i128::from(self.selection.groups)),
            (RUNE_REFINE_GET, i128::from(self.selection.refine)),
        ]
    }
}

pub struct RuneCatalog {
    limits: BTreeMap<NonZeroU64, RuneLimit>,
    /// Source row errors by known ID; absence of info is visible as fallback.
    problems: BTreeMap<NonZeroU64, String>,
    unknown_codes: HashSet<String>,
    display_names: BTreeMap<NonZeroU64, String>,
    display_descriptions: BTreeMap<NonZeroU64, BTreeMap<u8, Vec<String>>>,
    display_name_problems: Vec<String>,
}

impl RuneCatalog {
    /// Only identifier and slot-list tables are required; descriptions,
    /// material recipes and activation costs belong to Tools. Parse each
    /// slot-list row with Dot's common safe data reader so one bad reference
    /// cannot destroy all unrelated valid group limits.
    pub fn read(ids: &str, set_info: Option<&str>) -> Result<Self, String> {
        let mut ns = Lua::Table(vec![]);
        read_assignments(ids, &mut ns)?;
        let mut codes = HashMap::new();
        let mut limits = BTreeMap::new();
        for (key, value) in ns.field("RUNESETIDTBL")?.rows()? {
            let id = u64::try_from(value.int()?)
                .ok()
                .and_then(NonZeroU64::new)
                .ok_or("invalid monument ID")?;
            codes.insert(key.text()?.to_owned(), id);
            limits.insert(id, RuneLimit::LegacyFallback);
        }
        let mut catalog = Self {
            limits,
            problems: BTreeMap::new(),
            unknown_codes: HashSet::new(),
            display_names: BTreeMap::new(),
            display_descriptions: BTreeMap::new(),
            display_name_problems: vec![],
        };
        let Some(info) = set_info else {
            return Ok(catalog);
        };
        let mut matches = STONE_ROW.captures_iter(info).peekable();
        let mut seen = HashSet::new();
        while let Some(row) = matches.next() {
            let Some(&id) = codes.get(&row[1]) else {
                catalog.unknown_codes.insert(row[1].to_owned());
                continue;
            };
            if !seen.insert(id) {
                catalog.limits.insert(id, RuneLimit::LegacyFallback);
                catalog
                    .problems
                    .insert(id, "duplicate monument group row".into());
                continue;
            }
            let body = &info[row.get(0).unwrap().end()
                ..matches
                    .peek()
                    .map_or(info.len(), |next| next.get(0).unwrap().start())];
            let parsed = (|| {
                let list = SLOT_LIST.captures(body).ok_or("missing RuneSet_SlotList")?;
                let source = format!("SelectedSlots = {{{}}}", &list[1]);
                read_assignments(&source, &mut ns)?;
                let values = ns.field("SelectedSlots")?.rows()?;
                if values.len() != usize::from(LEGACY_GROUP_LIMIT) {
                    return Err("incomplete rune slot list".into());
                }
                let mut count = 0;
                for (_, value) in values {
                    let value = value.int()?;
                    if value < 0 {
                        return Err("negative rune group ID".into());
                    }
                    count += u8::from(value != 0);
                }
                Ok(count)
            })();
            match parsed {
                Ok(count) => {
                    catalog.limits.insert(id, RuneLimit::Official(count));
                }
                Err(reason) => {
                    catalog.problems.insert(id, reason);
                }
            }
        }
        Ok(catalog)
    }

    /// Read official display names using the same safe table parser as the
    /// original RuneSet description merge. Names are not guessed from iteminfo.
    /// Incomplete description source does not invalidate independently known limits.
    pub fn with_display_names(mut self, ids: &str, desc: Option<&str>) -> Self {
        let Some(desc) = desc else {
            self.display_name_problems
                .push("runeset_desc.lua missing".into());
            return self;
        };
        let result = (|| -> Result<(), String> {
            let mut ns = Lua::Table(vec![]);
            read_assignments(ids, &mut ns)?;
            read_assignments(desc, &mut ns)?;
            let mut conflicting = HashSet::new();
            let mut conflicting_descriptions = HashSet::new();
            for (_, sets) in ns.field("RuneSettbl_desc")?.rows()? {
                for (key, row) in sets.rows()? {
                    let id = u64::try_from(key.int()?)
                        .ok()
                        .and_then(NonZeroU64::new)
                        .ok_or("invalid rune description ID")?;
                    if !self.limits.contains_key(&id) {
                        self.display_name_problems
                            .push(format!("rune description without known ID {id}"));
                        continue;
                    }
                    let name = row.field("RuneSetDisplayName")?.text()?.trim();
                    if name.is_empty() {
                        self.display_name_problems
                            .push(format!("empty rune display name {id}"));
                        continue;
                    }
                    if conflicting.contains(&id) {
                        continue;
                    }
                    if let Some(prior) = self.display_names.get(&id) {
                        if prior != name {
                            self.display_name_problems
                                .push(format!("conflicting rune display name {id}"));
                            self.display_names.remove(&id);
                            self.display_descriptions.remove(&id);
                            conflicting.insert(id);
                        }
                    } else {
                        self.display_names.insert(id, name.into());
                    }
                    if conflicting.contains(&id) || conflicting_descriptions.contains(&id) {
                        continue;
                    }
                    // Source descriptions are independent from eligibility and
                    // formula evaluation. Reject ambiguous/malformed descriptions
                    // per rune rather than discarding unrelated known names.
                    let parsed = (|| -> Result<BTreeMap<u8, Vec<String>>, String> {
                        let mut groups = BTreeMap::new();
                        for (threshold, lines) in row.field("RuneSetDescription")?.rows()? {
                            let threshold = u8::try_from(threshold.int()?)
                                .ok()
                                .filter(|value| *value > 0)
                                .ok_or("invalid rune description threshold")?;
                            let lines = lines
                                .rows()?
                                .iter()
                                .map(|(_, line)| line.text().map(str::to_owned))
                                .collect::<Result<Vec<_>, _>>()?;
                            if lines.is_empty() || groups.insert(threshold, lines).is_some() {
                                return Err("empty or duplicate rune description group".into());
                            }
                        }
                        Ok(groups)
                    })();
                    match parsed {
                        Ok(groups) => {
                            if let Some(prior) = self.display_descriptions.get(&id) {
                                if prior != &groups {
                                    self.display_descriptions.remove(&id);
                                    conflicting_descriptions.insert(id);
                                    self.display_name_problems
                                        .push(format!("conflicting rune description {id}"));
                                }
                            } else {
                                self.display_descriptions.insert(id, groups);
                            }
                        }
                        Err(error) => self
                            .display_name_problems
                            .push(format!("rune description {id}: {error}")),
                    }
                }
            }
            Ok(())
        })();
        if let Err(error) = result {
            self.display_name_problems.push(error);
        }
        self
    }
    pub fn display_names(&self) -> &BTreeMap<NonZeroU64, String> {
        &self.display_names
    }
    pub fn description_groups(&self, id: NonZeroU64) -> Option<&BTreeMap<u8, Vec<String>>> {
        self.display_descriptions.get(&id)
    }
    pub fn display_name_problems(&self) -> &[String] {
        &self.display_name_problems
    }
    pub fn limits(&self) -> &BTreeMap<NonZeroU64, RuneLimit> {
        &self.limits
    }
    pub fn problems(&self) -> &BTreeMap<NonZeroU64, String> {
        &self.problems
    }
    pub fn unknown_codes(&self) -> &HashSet<String> {
        &self.unknown_codes
    }

    /// A fallback group limit is only valid for a known ID and an existing
    /// executable program. We do not invent an item or its effects.
    pub fn validate<'a>(
        &self,
        programs: &'a LoadoutCatalog,
        selection: RuneSelection,
    ) -> Result<ValidatedRune<'a>, RuneError> {
        let limit = *self
            .limits
            .get(&selection.item)
            .ok_or(RuneError::UnknownMonument)?;
        programs
            .item_metadata(selection.item.get())
            .map_err(|_| RuneError::MissingProgram)?;
        if selection.groups > limit.maximum() {
            return Err(RuneError::GroupLimit {
                actual: selection.groups,
                maximum: limit.maximum(),
            });
        }
        if selection.refine > 20 {
            return Err(RuneError::RefineLimit(selection.refine));
        }
        Ok(ValidatedRune {
            selection,
            limit,
            programs,
        })
    }
}
