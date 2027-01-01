use crate::core::io::query_tables::{read_assignments, Lua};
use serde::Serialize;
use std::path::Path;
pub const FILES: [&str; 6] = [
    "runesystemid.lua",
    "rune_info.lua",
    "rune_desc.lua",
    "runeset_info.lua",
    "runeset_desc.lua",
    "runeSystem_table.lua",
];
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RuneMaterial {
    pub item_id: u64,
    pub quantity: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Rune {
    pub slot: u64,
    pub rune_id: u64,
    pub name: String,
    pub materials: Vec<RuneMaterial>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Upgrade {
    pub from_level: i64,
    pub to_level: i64,
    pub materials: Vec<RuneMaterial>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Stone {
    pub item_id: u64,
    pub name: String,
    pub tag_id: u64,
    pub activation: Vec<RuneMaterial>,
    pub runes: Vec<Rune>,
    pub upgrades: Vec<Upgrade>,
}
fn positive(v: &Lua) -> Result<u64, String> {
    v.int()?
        .try_into()
        .map_err(|_| "negative rune id or quantity".into())
}
pub fn load(dir: &Path) -> Result<Vec<Stone>, String> {
    load_from_snapshot(&crate::io::source_snapshot::SourceSnapshot::capture(dir)?)
}

pub fn load_from_snapshot(
    source: &crate::io::source_snapshot::SourceSnapshot,
) -> Result<Vec<Stone>, String> {
    let mut ns = Lua::Table(vec![]);
    for name in FILES {
        read_assignments(source.text(name)?, &mut ns).map_err(|err| format!("{name}: {err}"))?;
    }
    parse(&ns)
}
fn parse(ns: &Lua) -> Result<Vec<Stone>, String> {
    let lists = ns.field("RuneTable_itemList")?;
    let materials = |id: &Lua| -> Result<Vec<RuneMaterial>, String> {
        lists
            .get(id)?
            .rows()?
            .iter()
            .map(|(_, r)| {
                Ok(RuneMaterial {
                    item_id: positive(r.index(1)?)?,
                    quantity: positive(r.index(2)?)?,
                })
            })
            .collect()
    };
    let mut stones = Vec::new();
    for (tag, sets) in ns.field("RuneSettbl_info")?.rows()? {
        for (id, info) in sets.rows()? {
            let desc = ns.field("RuneSettbl_desc")?.get(tag)?.get(id)?;
            let mut runes = Vec::new();
            for (slot, rune_id) in info.field("RuneSet_SlotList")?.rows()? {
                if rune_id.int()? == 0 {
                    continue;
                }
                let rune = ns.field("Runetbl_info")?.get(tag)?.get(rune_id)?;
                runes.push(Rune {
                    slot: positive(slot)?,
                    rune_id: positive(rune_id)?,
                    name: ns
                        .field("Runetbl_desc")?
                        .get(tag)?
                        .get(rune_id)?
                        .field("Rune_DisplayName")?
                        .text()?
                        .to_owned(),
                    materials: materials(rune.field("Rune_ActiveList")?)?,
                });
            }
            let upgrades = info
                .field("RuneSet_UpGradeList")?
                .rows()?
                .iter()
                .map(|(level, l)| {
                    Ok(Upgrade {
                        from_level: level.int()? - 1,
                        to_level: level.int()?,
                        materials: materials(l)?,
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            stones.push(Stone {
                item_id: positive(id)?,
                name: desc.field("RuneSetDisplayName")?.text()?.to_owned(),
                tag_id: positive(tag)?,
                activation: materials(info.field("RuneSetActiveList")?)?,
                runes,
                upgrades,
            });
        }
    }
    stones.sort_by_key(|s| s.item_id);
    Ok(stones)
}
