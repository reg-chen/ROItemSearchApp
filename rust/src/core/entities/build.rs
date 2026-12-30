//! Stable build IDs and shared domain records.
use std::{
    fmt::Display,
    num::{NonZeroU32, NonZeroU64},
};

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

/// Canonical positive decimal identity; never truncate or round a u64 item ID.
pub fn parse_official_id(value: &str) -> Option<NonZeroU64> {
    let id = value.parse::<NonZeroU64>().ok()?;
    (id.to_string() == value).then_some(id)
}

/// Narrow canonical official identity range used by skills and monsters.
pub fn parse_official_u32(value: &str) -> Option<NonZeroU32> {
    parse_official_id(value)
        .and_then(|id| u32::try_from(id.get()).ok())
        .and_then(NonZeroU32::new)
}

/// Stored V3 identity syntax. All-zero values are representable historical
/// observations, not necessarily active commands. Active skill IDs reject zero.
pub fn parse_custom_id(value: &str) -> Option<u128> {
    let hex = value.strip_prefix("custom:")?;
    if hex.len() != 32
        || !hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    u128::from_str_radix(hex, 16).ok()
}

/// Active skill selection/overlay uses the same canonical syntax, with a
/// 32-bit official range and a nonzero custom identity.
pub fn parse_skill_id(value: &str) -> Result<SkillId, String> {
    if value.starts_with("custom:") {
        let id = parse_custom_id(value).ok_or("invalid custom skill ID")?;
        if id == 0 {
            return Err("zero custom skill ID".into());
        }
        return Ok(SkillId(Id::Custom(id)));
    }
    parse_official_u32(value)
        .map(|id| SkillId(Id::Official(id)))
        .ok_or_else(|| "invalid official skill ID".into())
}

/// Buff and trigger catalogs historically accepted 32-character mixed-case
/// radix strings (including a leading plus) and always normalized output.
/// Keep their existing domain policy and diagnostics; no change to save data.
pub(crate) fn parse_legacy_effect_id(value: &str, kind: &str) -> Result<u128, String> {
    let hex = value
        .strip_prefix("custom:")
        .ok_or_else(|| format!("invalid {kind} namespace"))?;
    if hex.len() != 32 {
        return Err(format!("invalid {kind} ID length"));
    }
    let id = u128::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
    if id == 0 {
        return Err(format!("zero {kind} ID"));
    }
    Ok(id)
}

pub fn format_custom_id(id: u128) -> String {
    format!("custom:{id:032x}")
}

pub fn format_id<T: Display>(id: &Id<T>) -> String {
    match id {
        Id::Official(id) => id.to_string(),
        Id::Custom(id) => format_custom_id(*id),
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_identity_official_is_exact_and_canonical() {
        let largest = "18446744073709551615";
        let id = parse_official_id(largest).unwrap();
        assert_eq!(id.get(), u64::MAX);
        assert_eq!(format_id(&Id::Official(id)), largest);
        for invalid in [
            "",
            "0",
            "01",
            "+1",
            "-1",
            " 1",
            "1\n",
            "1.0",
            "18446744073709551616",
        ] {
            assert_eq!(parse_official_id(invalid), None, "{invalid:?}");
        }
        assert_eq!(parse_official_u32("4294967295").unwrap().get(), u32::MAX);
        assert!(parse_skill_id("4294967296").is_err());
        assert_eq!(
            parse_skill_id("4294967295").unwrap().0,
            Id::Official(NonZeroU32::MAX)
        );
    }

    #[test]
    fn stable_identity_custom_storage_and_active_policies_are_distinct() {
        let zero = format_custom_id(0);
        assert_eq!(parse_custom_id(&zero), Some(0));
        assert!(parse_skill_id(&zero).is_err());
        assert!(parse_legacy_effect_id(&zero, "buff").is_err());
        let full = format_custom_id(u128::MAX);
        assert_eq!(parse_custom_id(&full), Some(u128::MAX));
        assert_eq!(format_id(&parse_skill_id(&full).unwrap().0), full);
        for invalid in [
            "custom:0000000000000000000000000000000",
            "custom:0000000000000000000000000000000g",
            "CUSTOM:00000000000000000000000000000001",
        ] {
            assert!(parse_custom_id(invalid).is_none());
            assert!(parse_skill_id(invalid).is_err());
        }
        // Effects intentionally retain their historical radix input policy.
        for legacy in [
            "custom:0000000000000000000000000000000A",
            "custom:+000000000000000000000000000000a",
        ] {
            assert!(parse_skill_id(legacy).is_err());
            assert!(parse_custom_id(legacy).is_none());
            assert_eq!(parse_legacy_effect_id(legacy, "trigger"), Ok(10));
            assert_eq!(
                format_custom_id(10),
                "custom:0000000000000000000000000000000a"
            );
        }
    }
}
