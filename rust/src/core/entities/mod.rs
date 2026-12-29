//! Core entities modules.
pub mod build;
pub mod equipment;
pub mod item_metadata;
pub mod legality;
pub mod monster;
pub mod rune_rules;
pub mod skill_allocation;
pub mod skill_tree;
pub mod skills;
pub use build::{
    resolve_name, Build, Equipment, Id, ItemId, LookupError, MonsterId, SkillId, BUILD_VERSION,
};
