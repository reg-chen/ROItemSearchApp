//! Domain types shared by the desktop and compatibility adapters.
pub mod aggregation;
pub mod attack;
pub mod buffs;
pub mod combat_tables;
pub mod core;
pub mod damage;
pub mod effects;
pub mod enchant_source;
pub mod equipment;
pub mod eval;
pub mod execute;
pub use core::io;
pub mod item_info;
pub mod item_metadata;
pub mod legality;
pub mod loadout;
pub mod monster;
pub mod official_placement;
pub use core::replay;
pub(crate) use io::query_tables;
pub mod rune_rules;
pub use io::lua as script;
pub mod skill_formula;
pub mod skill_rules;
pub mod skill_tree;
pub mod skills;
pub mod stats;
pub mod status;
pub mod timing;
pub mod trigger_rules;
pub mod triggers;

use std::num::{NonZeroU32, NonZeroU64};

pub const BUILD_VERSION: u32 = 3;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Id<T = NonZeroU32> {
    Official(T),
    Custom(u128),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ItemId(pub Id<NonZeroU64>);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SkillId(pub Id);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MonsterId(pub Id);

#[derive(Clone)]
pub struct Equipment {
    pub slot: u16,
    pub item: ItemId,
    pub refine: u8,
    pub grade: u8,
    pub cards: Vec<Option<ItemId>>,
    pub enchants: Vec<Option<ItemId>>,
}

pub struct Build {
    pub job_id: u32,
    pub equipment: Vec<Equipment>,
    pub skills: Vec<(SkillId, u16)>,
    pub target: Option<MonsterId>,
}

#[derive(Debug, PartialEq)]
pub enum LookupError {
    Missing,
    Ambiguous(Vec<Id>),
}

pub fn resolve_name(mut candidates: Vec<Id>) -> Result<Id, LookupError> {
    match candidates.len() {
        0 => Err(LookupError::Missing),
        1 => Ok(candidates.remove(0)),
        _ => Err(LookupError::Ambiguous(candidates)),
    }
}

/// Returns (DEF, RES) in the same operation order as ro_core.py.
pub fn armor_bonus(refine: i32, level: i32) -> Result<(f64, i32), &'static str> {
    if !(0..=20).contains(&refine) {
        return Err("refine outside 0..=20");
    }
    let units: i32 = (0..refine).map(|step| 1 + step / 4).sum();
    Ok(match level {
        1 => (f64::from(units), 0),
        2 => {
            let defense = (f64::from(units) * 1.2 * 10.0).round_ties_even() / 10.0;
            (defense, refine * 2)
        }
        _ => (0.0, 0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_names_require_one_match() {
        let ids = vec![Id::Custom(1), Id::Official(NonZeroU32::MIN)];
        assert_eq!(resolve_name(vec![]), Err(LookupError::Missing));
        assert_eq!(resolve_name(vec![Id::Custom(1)]), Ok(Id::Custom(1)));
        assert_eq!(resolve_name(ids.clone()), Err(LookupError::Ambiguous(ids)));
    }

    #[test]
    fn frozen_armor_results() {
        assert!(armor_bonus(-1, 1).is_err());
        assert!(armor_bonus(21, 2).is_err());
        let rows = include_str!("../fixtures/armor.csv");
        assert_eq!(rows.lines().count(), 63);
        for row in rows.lines() {
            let mut fields = row.split(',');
            let mut next = || fields.next().unwrap().parse::<i32>().unwrap();
            let actual = armor_bonus(next(), next()).unwrap();
            assert_eq!(actual, (f64::from(next()) / 10.0, next()), "{row}");
        }
    }
}
