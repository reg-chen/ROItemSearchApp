//! Read-only navigation projection from decompiled official client tables.
//! These records describe spawn locations, not combat snapshots.
use super::query_tables::{read_assignments, Lua};
use serde::Serialize;
use std::{collections::BTreeMap, num::NonZeroU32};

#[derive(Clone, Serialize)]
pub struct Hit {
    pub kind: &'static str,
    pub id: String,
    pub name: String,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Spawn {
    pub map_code: String,
    pub map_name: String,
    pub monster_id: u32,
    pub monster_name: String,
    pub level: i64,
    pub count: i64,
    pub mvp: bool,
}
/// Display grouping only: monsters may occur on multiple maps, and this does
/// not change any monster-ID-based calculation condition.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MonsterScopeMap {
    pub map_code: String,
    pub map_name: String,
    pub monster_ids: Vec<u32>,
}
pub struct Navigation {
    maps: BTreeMap<String, String>,
    monsters: BTreeMap<u32, (String, String)>,
    monster_order: Vec<u32>,
    spawns: Vec<Spawn>,
}
impl Navigation {
    pub fn read(maps: &str, mobs: &str) -> Result<Self, String> {
        Self::read_mobs(mobs)?.with_maps(maps)
    }

    /// Mob identities remain available even when the independent map source is missing.
    pub(crate) fn read_mobs(mobs: &str) -> Result<Self, String> {
        if mobs.len() > 4 * 1024 * 1024 {
            return Err("navigation source exceeds bounds".into());
        }
        let mut ns = Lua::Table(vec![]);
        read_assignments(mobs, &mut ns)?;
        let mut monsters = BTreeMap::new();
        let mut monster_order = Vec::new();
        let mut grouped: BTreeMap<(String, u32), Spawn> = BTreeMap::new();
        for (_, row) in ns.field("Navi_Mob")?.rows()? {
            let map = row.index(1)?.text()?.trim();
            if map.is_empty() || map == "NULL" {
                continue;
            }
            let packed = row.index(4)?.int()?;
            let id = (packed & 0xffff) as u32;
            if id == 0 || packed < 0 {
                continue;
            }
            let count = packed >> 16;
            let name = row.index(5)?.text()?.trim();
            let internal = row.index(6)?.text()?.trim();
            let name = if !name.is_empty() {
                name.to_owned()
            } else if !internal.is_empty() {
                internal.to_owned()
            } else {
                id.to_string()
            };
            let level = row.index(7)?.int()?;
            let mvp = row.index(3)?.int()? == 301;
            monsters.entry(id).or_insert_with(|| {
                monster_order.push(id);
                (name.clone(), internal.to_owned())
            });
            let spawn = grouped
                .entry((map.to_owned(), id))
                .or_insert_with(|| Spawn {
                    map_code: map.into(),
                    map_name: map.into(),
                    monster_id: id,
                    monster_name: name,
                    level,
                    count: 0,
                    mvp,
                });
            spawn.count = spawn
                .count
                .checked_add(count)
                .ok_or("navigation count overflow")?;
            spawn.mvp |= mvp;
        }
        if monsters.is_empty() {
            return Err("empty monster navigation".into());
        }
        Ok(Self {
            maps: BTreeMap::new(),
            monsters,
            monster_order,
            spawns: grouped.into_values().collect(),
        })
    }

    pub(crate) fn with_maps(mut self, maps: &str) -> Result<Self, String> {
        if maps.len() > 4 * 1024 * 1024 {
            return Err("navigation source exceeds bounds".into());
        }
        let mut ns = Lua::Table(vec![]);
        read_assignments(maps, &mut ns)?;
        for (_, row) in ns.field("Navi_Map")?.rows()? {
            let code = row.index(1)?.text()?.trim();
            if code.is_empty() || code == "NULL" {
                continue;
            }
            let name = row.index(2)?.text()?.trim();
            self.maps.insert(
                code.to_owned(),
                if name.is_empty() { code } else { name }.to_owned(),
            );
        }
        if self.maps.is_empty() {
            return Err("empty map navigation".into());
        }
        for spawn in &mut self.spawns {
            if let Some(name) = self.maps.get(&spawn.map_code) {
                spawn.map_name = name.clone();
            }
        }
        Ok(self)
    }

    pub(crate) fn presets(&self) -> impl Iterator<Item = crate::monster::Preset> + '_ {
        self.monster_order
            .iter()
            .enumerate()
            .filter_map(|(source_index, &id)| {
                Some(crate::monster::Preset {
                    source_index,
                    name: self.monsters.get(&id)?.0.clone(),
                    id: NonZeroU32::new(id)?,
                })
            })
    }

    pub fn search(&self, query: &str) -> Vec<Hit> {
        search_catalog(
            query,
            Some(self),
            self.monsters.iter().map(|(&id, row)| (id, row.0.as_str())),
        )
    }
    pub fn scope_maps(&self, ids: &[u32]) -> Vec<MonsterScopeMap> {
        if ids.is_empty() {
            return vec![];
        }
        let ids: std::collections::BTreeSet<_> = ids.iter().copied().collect();
        let mut maps = BTreeMap::<&str, MonsterScopeMap>::new();
        for row in &self.spawns {
            if ids.contains(&row.monster_id) {
                maps.entry(&row.map_code)
                    .or_insert_with(|| MonsterScopeMap {
                        map_code: row.map_code.clone(),
                        map_name: row.map_name.clone(),
                        monster_ids: Vec::new(),
                    })
                    .monster_ids
                    .push(row.monster_id);
            }
        }
        maps.into_values().collect()
    }
    pub fn locations(&self, id: u32) -> Vec<Spawn> {
        self.spawns
            .iter()
            .filter(|r| r.monster_id == id)
            .take(512)
            .cloned()
            .collect()
    }
    pub fn map_monsters(&self, map: &str) -> Vec<Spawn> {
        self.spawns
            .iter()
            .filter(|r| r.map_code == map)
            .take(512)
            .cloned()
            .collect()
    }
}
/// Rank all native monster-name sources and navigation aliases in one pass.
pub fn search_catalog<'a>(
    query: &str,
    navigation: Option<&Navigation>,
    names: impl IntoIterator<Item = (u32, &'a str)>,
) -> Vec<Hit> {
    search_catalog_with_aliases(query, navigation, names, std::iter::empty())
}

/// Primary display names retain the shared resolver's precedence; all other
/// verified names for the same stable ID remain searchable, even when an
/// English snapshot overrides a localized preset.
pub fn search_catalog_with_aliases<'a>(
    query: &str,
    navigation: Option<&Navigation>,
    names: impl IntoIterator<Item = (u32, &'a str)>,
    extra_aliases: impl IntoIterator<Item = (u32, &'a str)>,
) -> Vec<Hit> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    let score = |values: &[&str]| {
        values
            .iter()
            .filter_map(|v| {
                let v = v.to_lowercase();
                if v == q {
                    Some(0)
                } else if v.starts_with(&q) {
                    Some(1)
                } else if v.contains(&q) {
                    Some(2)
                } else {
                    None
                }
            })
            .min()
    };
    let mut found = Vec::new();
    let mut additional = BTreeMap::<u32, Vec<&str>>::new();
    for (id, name) in extra_aliases {
        additional.entry(id).or_default().push(name);
    }
    for (id, name) in names {
        let aliases = navigation.and_then(|nav| nav.monsters.get(&id));
        let extra = additional.get(&id);
        let id = id.to_string();
        let alias_name = aliases.map_or("", |entry| entry.0.as_str());
        let internal = aliases.map_or("", |entry| entry.1.as_str());
        let rank = score(&[&id, name, alias_name, internal])
            .into_iter()
            .chain(extra.and_then(|names| score(names)))
            .min();
        if let Some(rank) = rank {
            found.push((
                rank,
                Hit {
                    kind: "monster",
                    id,
                    name: name.to_owned(),
                },
            ));
        }
    }
    if let Some(nav) = navigation {
        for (code, name) in &nav.maps {
            if let Some(rank) = score(&[code, name]) {
                found.push((
                    rank,
                    Hit {
                        kind: "map",
                        id: code.clone(),
                        name: name.clone(),
                    },
                ));
            }
        }
    }
    found.sort_by(|(a, x), (b, y)| (a, x.kind, &x.name, &x.id).cmp(&(b, y.kind, &y.name, &y.id)));
    found.into_iter().take(160).map(|(_, hit)| hit).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_exact_ids_spawn_counts_and_map_names() {
        let maps = include_str!("../../../../data/navi_map_tw.lub");
        let mobs = include_str!("../../../../data/navi_mob_tw.lub");
        let n = Navigation::read(maps, mobs).unwrap();
        // Frozen source order and all 1,665 IDs from the prior line parser.
        let ids: Vec<_> = n.presets().map(|row| row.id.get()).collect();
        assert_eq!(ids.len(), 1665);
        let fingerprint = ids
            .iter()
            .flat_map(|id| id.to_le_bytes())
            .fold(0xcbf29ce484222325u64, |h, b| {
                (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
            });
        assert_eq!(fingerprint, 0xc46c77b3bd956d88);
        assert_eq!(
            Navigation::read_mobs(mobs).unwrap().presets().count(),
            ids.len()
        );
        assert!(Navigation::read("", mobs).is_err());
        let hits = n.search("GHOUL");
        assert!(hits.iter().any(|r| r.kind == "monster" && r.id == "1036"));
        assert!(n
            .search("abbey01")
            .iter()
            .any(|r| r.kind == "map" && r.name == "無名島修道院 1樓"));
        let rows = n.map_monsters("abbey01");
        assert!(rows
            .iter()
            .any(|r| r.monster_id == 1036 && r.count == 56 && r.level == 61));
        assert!(n.locations(1036).iter().any(|r| r.map_code == "abbey01"));
    }
    #[test]
    fn invalid_packed_values_and_independent_fallback_names() {
        let mobs = r#"Navi_Mob = {
            {"map", 0, 301, -1, "invalid", "NEG", 1, 0},
            {"map", 0, 301, 65536, "invalid zero", "ZERO", 1, 0},
            {"map", 0, 301, 65537, "", "INTERNAL", 1, 0},
            {"map", 0, 301, 65538, "", "", 1, 0},
        }"#;
        let nav = Navigation::read_mobs(mobs).unwrap();
        let rows: Vec<_> = nav.presets().map(|row| (row.id.get(), row.name)).collect();
        assert_eq!(rows, [(1, "INTERNAL".into()), (2, "2".into())]);
        let rows = search_catalog("INTERNAL", Some(&nav), [(1, "localized"), (22371, "more")]);
        assert_eq!((&rows[0].id[..], &rows[0].name[..]), ("1", "localized"));
    }
}
