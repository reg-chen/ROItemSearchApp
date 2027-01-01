//! Domain types shared by the desktop and compatibility adapters.
pub use core::calculation::attack;
pub use core::calculation::character;
pub use core::calculation::combat;
pub use core::calculation::combat_tables;
pub use core::effects::aggregation;
pub use core::effects::buffs;
pub mod core;
pub use core::calculation::damage;
pub use core::calculation::defense;
pub use core::calculation::rotation;
pub use core::calculation::skill_formula;
pub use core::calculation::skill_rules;
pub use core::calculation::special;
pub use core::calculation::stat_points;
pub use core::calculation::stats;
pub use core::calculation::status;
pub use core::calculation::timing;
pub use core::effects::eval;
pub use core::effects::execute;
pub use core::effects::lowering as effects;
pub use core::effects::trigger_rules;
pub use core::effects::triggers;
pub use core::entities::equipment;
pub use core::entities::item_metadata;
pub use core::entities::legality;
pub use core::entities::monster;
pub use core::entities::rune_rules;
pub use core::entities::skill_allocation;
pub use core::entities::skill_tree;
pub use core::entities::skills;
pub use core::io;
pub use core::io::enchant_source;
pub use core::io::item_info;
pub use core::io::official_placement;
pub use core::loadout;
pub use core::replay;
pub use io::lua as script;
pub(crate) use io::query_tables;

pub use core::calculation::refinement::armor_bonus;
pub use core::entities::build::{
    resolve_name, Build, Equipment, Id, ItemId, LookupError, MonsterId, SkillId, BUILD_VERSION,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::num::NonZeroU32;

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
