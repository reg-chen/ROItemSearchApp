//! Stable build IDs and shared domain records.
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

#[derive(Clone, Debug, PartialEq, Eq)]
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
