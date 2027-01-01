//! Exact legacy name lookup. The index is intentionally a multimap: names are
//! never identities, including after stripping a verified explicit ID suffix.
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, LazyLock};

static ENTRY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*\[(\d+)\]\s*=\s*\{").unwrap());
static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bidentifiedDisplayName\s*=\s*"([^"]+)""#).unwrap());
static RESOURCE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bidentifiedResourceName\s*=\s*"([^"]+)""#).unwrap());
static SLOTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bslotCount\s*=\s*(\d+)").unwrap());
static ID_SUFFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(.*?)\s+\(ID:(\d+)\)$").unwrap());

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameResult {
    Missing,
    Unique(u64),
    Ambiguous(Vec<u64>),
    ExplicitIdMismatch(u64),
}

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct NameIndex {
    data: Arc<NameIndexData>,
}

#[derive(Clone, Default, Debug, PartialEq, Eq)]
struct NameIndexData {
    by_id: BTreeMap<u64, BTreeSet<String>>,
    by_name: BTreeMap<String, BTreeSet<u64>>,
    socket_counts: BTreeMap<u64, u32>,
    resources: BTreeMap<String, BTreeSet<u64>>,
}

impl NameIndex {
    pub fn from_iteminfo(base: &str, overrides: &str) -> Result<Self, String> {
        fn parse(source: &str) -> Result<BTreeMap<u64, (String, u32, String)>, String> {
            let source = source.trim_start_matches('\u{feff}');
            let mut entries = ENTRY.captures_iter(source).peekable();
            let mut result = BTreeMap::new();
            while let Some(entry) = entries.next() {
                let id = entry[1].parse::<u64>().map_err(|err| err.to_string())?;
                if id == 0 {
                    continue;
                }
                let start = entry.get(0).unwrap().end();
                let end = entries
                    .peek()
                    .map_or(source.len(), |next| next.get(0).unwrap().start());
                let body = &source[start..end];
                if let (Some(name), Some(slots)) = (NAME.captures(body), SLOTS.captures(body)) {
                    let count = slots[1].parse::<u32>().map_err(|err| err.to_string())?;
                    let name = name[1].trim();
                    if !name.is_empty() {
                        let display = if count > 0 {
                            format!("{name} [{count}]")
                        } else {
                            name.into()
                        };
                        let resource = RESOURCE
                            .captures(body)
                            .map(|r| r[1].trim().to_owned())
                            .unwrap_or_default();
                        result.insert(id, (display, count, resource));
                    }
                }
            }
            Ok(result)
        }
        let mut items = parse(base)?;
        items.extend(parse(overrides)?);
        Self::from_lookup_records(items)
    }

    /// Construct the legacy projection using the already parsed iteminfo rows.
    pub(crate) fn from_lookup_records(
        items: BTreeMap<u64, (String, u32, String)>,
    ) -> Result<Self, String> {
        let mut index = Self::default();
        for (id, (name, count, resource)) in items {
            if !resource.is_empty() {
                Arc::make_mut(&mut index.data)
                    .resources
                    .entry(resource)
                    .or_default()
                    .insert(id);
            }
            index.add_alias(id, &name)?;
            Arc::make_mut(&mut index.data)
                .socket_counts
                .insert(id, count);
        }
        Ok(index)
    }

    pub fn resource_ids(&self, resource: &str) -> impl Iterator<Item = u64> + '_ {
        self.data
            .resources
            .get(resource)
            .into_iter()
            .flatten()
            .copied()
    }
    pub fn display_name(&self, id: u64) -> Option<&str> {
        self.data.by_id.get(&id)?.iter().next().map(String::as_str)
    }

    pub fn socket_count(&self, id: u64) -> Option<u32> {
        self.data.socket_counts.get(&id).copied()
    }

    /// Allow Core's region/catalog reader to supply other official names (runes,
    /// skill/job names, etc.) without copying its data loaders into this module.
    pub fn add_alias(&mut self, id: u64, name: &str) -> Result<(), String> {
        let value = name.trim();
        if id == 0 || value.is_empty() {
            return Err("legacy name index requires a positive ID and nonempty name".into());
        }
        let data = Arc::make_mut(&mut self.data);
        data.by_id.entry(id).or_default().insert(value.into());
        data.by_name.entry(value.into()).or_default().insert(id);
        Ok(())
    }

    /// The caller supplies the *already verified* context predicate (region,
    /// kind, equip part, host item and socket). An absent predicate never
    /// narrows duplicate names. A suffix is accepted only if its ID and name
    /// agree with the catalog and the same context.
    pub fn resolve(&self, name: &str, eligible: impl Fn(u64) -> bool) -> NameResult {
        let name = name.trim();
        if let Some(captures) = ID_SUFFIX.captures(name) {
            if let Ok(id) = captures[2].parse::<u64>() {
                let valid = self
                    .data
                    .by_id
                    .get(&id)
                    .is_some_and(|names| names.contains(captures[1].trim()));
                return if valid && eligible(id) {
                    NameResult::Unique(id)
                } else {
                    NameResult::ExplicitIdMismatch(id)
                };
            }
            return NameResult::Missing;
        }
        let candidates: Vec<_> = self
            .data
            .by_name
            .get(name)
            .into_iter()
            .flatten()
            .copied()
            .filter(|id| eligible(*id))
            .collect();
        match candidates.as_slice() {
            [] => NameResult::Missing,
            [id] => NameResult::Unique(*id),
            _ => NameResult::Ambiguous(candidates),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ITEMS: &str = r#"tbl = {
        [10] = { unidentifiedDisplayName = "bad", identifiedDisplayName = "物品", slotCount = 1 },
        [20] = { identifiedDisplayName = "物品", slotCount = 1 },
        [30] = { identifiedDisplayName = "物品", slotCount = 0 },
    }"#;

    #[test]
    fn retains_ambiguity_and_requires_explicit_id_to_match_name_and_context() {
        let catalog = NameIndex::from_iteminfo(ITEMS, "").unwrap();
        assert_eq!(
            catalog.resolve("物品 [1]", |_| true),
            NameResult::Ambiguous(vec![10, 20])
        );
        assert_eq!(
            catalog.resolve("物品 [1]", |id| id == 20),
            NameResult::Unique(20)
        );
        assert_eq!(
            catalog.resolve("物品 [1] (ID:20)", |_| true),
            NameResult::Unique(20)
        );
        assert_eq!(
            catalog.resolve("物品 [1] (ID:30)", |_| true),
            NameResult::ExplicitIdMismatch(30)
        );
        assert_eq!(
            catalog.resolve("物品 [1] (ID:20)", |id| id == 10),
            NameResult::ExplicitIdMismatch(20)
        );
        assert_eq!(catalog.resolve("物品", |_| true), NameResult::Unique(30));
        assert_eq!(catalog.resolve("bad", |_| true), NameResult::Missing);
    }

    #[test]
    fn source_override_replaces_name_without_aliasing_wrong_id() {
        let catalog = NameIndex::from_iteminfo(
            ITEMS,
            r#"tbl = {
            [20] = { identifiedDisplayName = "新名稱", slotCount = 1 }
        }"#,
        )
        .unwrap();
        assert_eq!(
            catalog.resolve("物品 [1]", |_| true),
            NameResult::Unique(10)
        );
        assert_eq!(
            catalog.resolve("新名稱 [1]", |_| true),
            NameResult::Unique(20)
        );
    }
}

#[cfg(test)]
#[test]
fn cloned_name_index_shares_storage_until_mutated() {
    let mut original = NameIndex::default();
    original.add_alias(1, "a").unwrap();
    let mut cloned = original.clone();
    assert!(Arc::ptr_eq(&original.data, &cloned.data));
    cloned.add_alias(2, "b").unwrap();
    assert!(!Arc::ptr_eq(&original.data, &cloned.data));
    assert_eq!(original.resolve("b", |_| true), NameResult::Missing);
    assert_eq!(cloned.resolve("b", |_| true), NameResult::Unique(2));
}
