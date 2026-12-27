//! Read positive host/socket evidence from the frozen official enchant
//! tables. This is a name-migration aid, not a full enchant simulator or a
//! replacement for Core's equipment legality checks.
use super::names::{NameIndex, NameResult};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

static ITEM_DB: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\["([^"]+)"\]\s*=\s*(\d+)"#).unwrap());
static TABLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Table\[(\d+)\]\s*=\s*CreateEnchantInfo\(\s*\)").unwrap());
static TARGET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"AddTargetItem(?:_Duplicate)?\(\s*"([^"]+)"\s*\)"#).unwrap());
static RANDOM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\.Slot\[(\d+)\]:SetEnchant\(\s*\d+\s*,\s*"([^"]+)""#).unwrap());
static PERFECT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\.Slot\[(\d+)\]:AddPerfectEnchant\(\s*"([^"]+)""#).unwrap());
static UPGRADE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"\.Slot\[(\d+)\]:Add(?:Perfect|Random)?UpgradeEnchant\(\s*"([^"]+)"\s*,\s*"([^"]+)""#,
    )
    .unwrap()
});

#[derive(Default, Debug)]
pub struct EnchantRoutes {
    // Numeric host, zero-based physical socket → positive enchant IDs.
    candidates: BTreeMap<(u64, u8), BTreeSet<u64>>,
}

impl EnchantRoutes {
    pub fn read(item_db: &str, enchant_list: &str) -> Result<Self, String> {
        let mut codes: BTreeMap<String, BTreeSet<u64>> = BTreeMap::new();
        for item in ITEM_DB.captures_iter(item_db) {
            let id = item[2].parse::<u64>().map_err(|e| e.to_string())?;
            if id > 0 {
                codes.entry(item[1].into()).or_default().insert(id);
            }
        }
        let mut result = Self::default();
        let mut tables = TABLE.captures_iter(enchant_list).peekable();
        while let Some(table) = tables.next() {
            let start = table.get(0).unwrap().end();
            let end = tables
                .peek()
                .map_or(enchant_list.len(), |m| m.get(0).unwrap().start());
            let body = &enchant_list[start..end];
            let hosts: BTreeSet<u64> = TARGET
                .captures_iter(body)
                .filter_map(|m| codes.get(&m[1]))
                .flatten()
                .copied()
                .collect();
            let mut socket_codes: BTreeMap<u8, BTreeSet<String>> = BTreeMap::new();
            for pattern in [&*RANDOM, &*PERFECT, &*UPGRADE] {
                for row in pattern.captures_iter(body) {
                    let socket = row[1].parse::<u8>().map_err(|e| e.to_string())?;
                    let stored = socket_codes.entry(socket).or_default();
                    stored.insert(row[2].into());
                    if let Some(destination) = row.get(3) {
                        stored.insert(destination.as_str().into());
                    }
                }
            }
            for (socket, names) in socket_codes {
                let enchant_ids: BTreeSet<_> = names
                    .iter()
                    .filter_map(|name| codes.get(name))
                    .flatten()
                    .copied()
                    .collect();
                for &host in &hosts {
                    result
                        .candidates
                        .entry((host, socket))
                        .or_default()
                        .extend(&enchant_ids);
                }
            }
        }
        Ok(result)
    }

    /// Narrow only ambiguity in a known non-card socket. If the official data
    /// supplies no evidence, preserve the original ambiguity. An explicit ID
    /// or unique name is never changed by this aid.
    pub fn narrow(
        &self,
        index: &NameIndex,
        host: u64,
        socket: u8,
        matches: NameResult,
    ) -> NameResult {
        let NameResult::Ambiguous(ids) = &matches else {
            return matches;
        };
        if !index
            .socket_count(host)
            .is_some_and(|count| u32::from(socket) >= count)
        {
            return matches;
        }
        let Some(known) = self.candidates.get(&(host, socket)) else {
            return matches;
        };
        let intersection: Vec<_> = ids
            .iter()
            .copied()
            .filter(|id| known.contains(id))
            .collect();
        match intersection.as_slice() {
            [] => matches,
            [id] => NameResult::Unique(*id),
            _ => NameResult::Ambiguous(intersection),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn official_mad_bunny_upgrade_resolves_only_the_correct_socket() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
        let read = |name| std::fs::read_to_string(root.join(name)).unwrap();
        let index =
            NameIndex::from_iteminfo(&read("iteminfo_new.lua"), &read("USER_iteminfo_new.lua"))
                .unwrap();
        let routes =
            EnchantRoutes::read(&read("ItemDBNameTbl.lua"), &read("EnchantList.lua")).unwrap();
        let ambiguous = index.resolve("技能後延遲Lv.3", |_| true);
        assert_eq!(ambiguous, NameResult::Ambiguous(vec![4950, 310853]));
        assert_eq!(
            routes.narrow(&index, 460020, 3, ambiguous.clone()),
            NameResult::Unique(310853)
        );
        assert_eq!(
            routes.narrow(&index, 460020, 0, ambiguous.clone()),
            ambiguous
        );
        assert_eq!(
            routes.narrow(&index, 999999, 3, ambiguous.clone()),
            ambiguous
        );
    }
}
