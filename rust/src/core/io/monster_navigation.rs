//! Read-only navigation projection from decompiled official client tables.
//! These records describe spawn locations, not combat snapshots.
use super::query_tables::{read_assignments, Lua};
use serde::Serialize;
use std::collections::BTreeMap;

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
pub struct Navigation {
    maps: BTreeMap<String, String>,
    monsters: BTreeMap<u32, (String, String)>,
    spawns: Vec<Spawn>,
}
impl Navigation {
    pub fn read(maps: &str, mobs: &str) -> Result<Self, String> {
        if maps.len() > 4 * 1024 * 1024 || mobs.len() > 4 * 1024 * 1024 {
            return Err("navigation source exceeds bounds".into());
        }
        let mut ns = Lua::Table(vec![]);
        read_assignments(maps, &mut ns)?;
        read_assignments(mobs, &mut ns)?;
        let mut map_names = BTreeMap::new();
        for (_, row) in ns.field("Navi_Map")?.rows()? {
            let code = row.index(1)?.text()?.trim();
            if code.is_empty() || code == "NULL" {
                continue;
            }
            let name = row.index(2)?.text()?.trim();
            map_names.insert(
                code.to_owned(),
                if name.is_empty() { code } else { name }.to_owned(),
            );
        }
        let mut monsters = BTreeMap::new();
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
            monsters
                .entry(id)
                .or_insert_with(|| (name.clone(), internal.to_owned()));
            let spawn = grouped
                .entry((map.to_owned(), id))
                .or_insert_with(|| Spawn {
                    map_code: map.into(),
                    map_name: map_names.get(map).cloned().unwrap_or_else(|| map.into()),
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
        if map_names.is_empty() || monsters.is_empty() {
            return Err("empty monster navigation".into());
        }
        Ok(Self {
            maps: map_names,
            monsters,
            spawns: grouped.into_values().collect(),
        })
    }
    pub fn search(&self, query: &str) -> Vec<Hit> {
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
        for (id, (name, internal)) in &self.monsters {
            let id = id.to_string();
            if let Some(rank) = score(&[&id, name, internal]) {
                found.push((
                    rank,
                    Hit {
                        kind: "monster",
                        id,
                        name: name.clone(),
                    },
                ));
            }
        }
        for (code, name) in &self.maps {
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
        found.sort_by(|(a, x), (b, y)| {
            (a, x.kind, &x.name, &x.id).cmp(&(b, y.kind, &y.name, &y.id))
        });
        found.into_iter().take(160).map(|(_, hit)| hit).collect()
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
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_exact_ids_spawn_counts_and_map_names() {
        let maps = include_str!("../../../../data/navi_map_tw.lub");
        let mobs = include_str!("../../../../data/navi_mob_tw.lub");
        let n = Navigation::read(maps, mobs).unwrap();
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
}
