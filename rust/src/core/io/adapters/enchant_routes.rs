//! Read positive host/socket evidence from the frozen official enchant
//! tables. This is a name-migration aid, not a full enchant simulator or a
//! replacement for Core's equipment legality checks.
use super::names::{NameIndex, NameResult};
use crate::core::tools::{enchant, item_db};
use crate::enchant_source::EnchantTable;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Debug)]
pub struct EnchantRoutes {
    // Numeric host, zero-based physical socket → positive enchant IDs.
    candidates: BTreeMap<(u64, u8), BTreeSet<u64>>,
}

impl EnchantRoutes {
    pub fn read(item_db_source: &str, enchant_list: &str) -> Result<Self, String> {
        Self::read_with_names(item_db_source, enchant_list, &NameIndex::default())
    }

    pub fn read_with_names(
        item_db_source: &str,
        enchant_list: &str,
        names: &NameIndex,
    ) -> Result<Self, String> {
        let codes = item_db(item_db_source)?;
        Ok(Self::from_parsed_with_names(
            &codes,
            &enchant::parse_occurrences(enchant_list)?,
            names,
        ))
    }

    /// Reuse official occurrences and exact item codes already parsed by the runtime.
    pub fn from_parsed(codes: &BTreeMap<String, BTreeSet<u64>>, tables: &[EnchantTable]) -> Self {
        Self::from_parsed_with_names(codes, tables, &NameIndex::default())
    }

    pub fn from_parsed_with_names(
        codes: &BTreeMap<String, BTreeSet<u64>>,
        tables: &[EnchantTable],
        names: &NameIndex,
    ) -> Self {
        let resolve = |code: &str| crate::enchant_source::resolve_item_code(codes, names, code);
        let mut result = Self::default();
        for table in tables {
            let hosts: BTreeSet<u64> = table
                .targets
                .iter()
                .filter_map(|code| resolve(code))
                .collect();
            for (&socket, slot) in &table.slots {
                let enchant_ids: BTreeSet<_> = slot
                    .rows
                    .iter()
                    .flat_map(|row| std::iter::once(&row.output).chain(row.from.iter()))
                    .filter_map(|code| resolve(code))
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
        result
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
