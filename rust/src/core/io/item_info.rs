//! Shared, read-only official iteminfo ingress. The names/resources are for
//! lookup/display and source classification only; Core calculations use IDs.
use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

static ENTRY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[(\d+)\]\s*=\s*\{").unwrap());
static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bidentifiedDisplayName\s*=\s*"([^"]+)""#).unwrap());
static RESOURCE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bidentifiedResourceName\s*=\s*"([^"]+)""#).unwrap());
static SLOTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bslotCount\s*=\s*(\d+)").unwrap());
static DESCRIPTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)\bidentifiedDescriptionName\s*=\s*\{(.*?)\}").unwrap());
static LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""([^"]*)""#).unwrap());
static CONTROL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\^?[a-fA-F0-9]+$").unwrap());

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemInfo {
    pub id: u64,
    pub base_name: String,
    pub resource: String,
    pub sockets: u32,
    pub description: Vec<String>,
}

impl ItemInfo {
    pub fn display_name(&self) -> String {
        if self.sockets == 0 {
            self.base_name.clone()
        } else {
            format!("{} [{}]", self.base_name, self.sockets)
        }
    }
}

#[derive(Default)]
pub struct ItemInfoCatalog {
    items: HashMap<u64, ItemInfo>,
    /// Incomplete source rows are not eligible for any placement just because
    /// their ID occurs in the file. Keep diagnostics without dumping descriptions.
    incomplete: Vec<u64>,
}

impl ItemInfoCatalog {
    pub fn read(base: &str, overrides: &str) -> Result<Self, String> {
        let mut result = Self::default();
        result.merge(base)?;
        result.merge(overrides)?;
        if result.items.is_empty() {
            return Err("no complete iteminfo entries".into());
        }
        Ok(result)
    }

    fn merge(&mut self, source: &str) -> Result<(), String> {
        let source = source.trim_start_matches('\u{feff}');
        let mut entries = ENTRY.captures_iter(source).peekable();
        while let Some(entry) = entries.next() {
            let id = entry[1].parse::<u64>().map_err(|e| e.to_string())?;
            if id == 0 {
                continue;
            }
            let start = entry.get(0).unwrap().end();
            let end = entries
                .peek()
                .map_or(source.len(), |e| e.get(0).unwrap().start());
            let body = &source[start..end];
            let (Some(name), Some(resource), Some(slots)) = (
                NAME.captures(body),
                RESOURCE.captures(body),
                SLOTS.captures(body),
            ) else {
                self.incomplete.push(id);
                continue;
            };
            let sockets = slots[1]
                .parse::<u32>()
                .map_err(|e| format!("item {id}: {e}"))?;
            let description = DESCRIPTION.captures(body).map_or_else(Vec::new, |desc| {
                LINE.captures_iter(desc.get(1).unwrap().as_str())
                    .map(|line| line.get(1).unwrap().as_str().trim())
                    .filter(|line| !CONTROL.is_match(line))
                    .map(str::to_owned)
                    .collect()
            });
            // Frozen TWRO: later entry in a file wins, user table replaces
            // the base. No fallback to another same-named item.
            self.items.insert(
                id,
                ItemInfo {
                    id,
                    base_name: name[1].trim().into(),
                    resource: resource[1].trim().into(),
                    sockets,
                    description,
                },
            );
        }
        Ok(())
    }

    pub fn get(&self, id: u64) -> Option<&ItemInfo> {
        self.items.get(&id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &ItemInfo> {
        self.items.values()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn incomplete_ids(&self) -> &[u64] {
        &self.incomplete
    }
}
