//! Standalone Rune, Pet and learned-skill preset wire formats. The legacy
//! source editor writes the same equip/cards/note/refine/grade envelope for
//! these pseudo-slots; only their actual displayed fields are interpreted.
use super::{
    adapters::names::{NameIndex, NameResult},
    official_placement::SourceKind,
    project_json::{StoredId, StoredPet, StoredRune},
    runtime_catalog::RuntimeCatalog,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeSet, num::NonZeroU64};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PresetKind {
    Rune,
    Pet,
    Skill,
}
impl PresetKind {
    fn schema(self) -> &'static str {
        match self {
            Self::Rune => "ROItemSearchApp.RunePreset",
            Self::Pet => "ROItemSearchApp.PetPreset",
            Self::Skill => "ROItemSearchApp.SkillPreset",
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CategoryPreset {
    Rune(Option<StoredRune>),
    Pet(Option<StoredPet>),
    Skill(Vec<(StoredId, u16)>),
}
impl CategoryPreset {
    pub fn kind(&self) -> PresetKind {
        match self {
            Self::Rune(_) => PresetKind::Rune,
            Self::Pet(_) => PresetKind::Pet,
            Self::Skill(_) => PresetKind::Skill,
        }
    }
    pub fn validate(&self, runtime: &RuntimeCatalog) -> Result<(), String> {
        match self {
            Self::Rune(Some(r)) => {
                let item = official(&r.item)?;
                runtime
                    .runes
                    .validate(
                        &runtime.programs,
                        crate::rune_rules::RuneSelection {
                            item,
                            groups: r.groups,
                            refine: r.refine,
                        },
                    )
                    .map_err(|e| format!("invalid rune preset: {e:?}"))?;
            }
            Self::Pet(Some(p)) => {
                let id = official(&p.item)?.get();
                if p.intimacy > 4
                    || !runtime
                        .placements
                        .search_kinds
                        .get(&id)
                        .is_some_and(|k| k.contains(&SourceKind::Pet))
                {
                    return Err("invalid pet preset identity/intimacy".into());
                }
            }
            Self::Skill(skills) => {
                if skills.len() > 4096 {
                    return Err("skill preset exceeds limit".into());
                }
                let mut seen = BTreeSet::new();
                for (id, _) in skills {
                    let id = official(id)?.get();
                    if id > u32::MAX as u64
                        || !seen.insert(id)
                        || !runtime
                            .skills
                            .labels()
                            .iter()
                            .any(|skill| u64::from(skill.id.get()) == id)
                    {
                        return Err(format!("duplicate or unknown learned skill ID {id}"));
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
    pub fn encode(&self, runtime: &RuntimeCatalog) -> Result<Vec<u8>, String> {
        self.validate(runtime)?;
        let value = match self {
            Self::Rune(v) => serde_json::to_value(v),
            Self::Pet(v) => serde_json::to_value(v),
            Self::Skill(v) => serde_json::to_value(v),
        }
        .map_err(|e| e.to_string())?;
        serde_json::to_vec_pretty(&Envelope {
            metadata: PresetMetadata {
                schema: self.kind().schema().into(),
                version: 1,
            },
            value,
        })
        .map_err(|e| e.to_string())
    }
    pub fn decode(
        bytes: &[u8],
        kind: PresetKind,
        items: &NameIndex,
        runtime: &RuntimeCatalog,
    ) -> Result<Self, String> {
        let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
        let raw: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let preset = if raw.get("_roitemsearch_category_preset").is_some() {
            let data: Envelope = serde_json::from_value(raw).map_err(|e| e.to_string())?;
            if data.metadata.schema != kind.schema() || data.metadata.version != 1 {
                return Err("wrong preset category/schema/version".into());
            }
            match kind {
                PresetKind::Rune => {
                    Self::Rune(serde_json::from_value(data.value).map_err(|e| e.to_string())?)
                }
                PresetKind::Pet => {
                    Self::Pet(serde_json::from_value(data.value).map_err(|e| e.to_string())?)
                }
                PresetKind::Skill => {
                    Self::Skill(serde_json::from_value(data.value).map_err(|e| e.to_string())?)
                }
            }
        } else {
            Self::legacy(
                serde_json::from_value(raw).map_err(|e| e.to_string())?,
                kind,
                items,
                runtime,
            )?
        };
        preset.validate(runtime)?;
        Ok(preset)
    }
    fn legacy(
        p: LegacyPreset,
        kind: PresetKind,
        items: &NameIndex,
        runtime: &RuntimeCatalog,
    ) -> Result<Self, String> {
        if p.cards.len() > 4 || p.cards.iter().any(|x| !x.trim().is_empty()) {
            return Err("unexpected attachments in category preset".into());
        }
        let equip = p.equip.trim();
        if kind != PresetKind::Skill && !p.note.trim().is_empty() {
            return Err("special-slot script requires explicit migration".into());
        }
        if kind == PresetKind::Skill {
            if !equip.is_empty() {
                return Err("unexpected equipment in skill preset".into());
            }
            let mut skills = vec![];
            for line in p.note.lines().map(str::trim).filter(|x| !x.is_empty()) {
                let (id, level) = parse_learned_skill_line(line)
                    .ok_or("mixed skill note requires explicit migration")?;
                skills.push((StoredId::Official(u64::from(id)), level));
            }
            return Ok(Self::Skill(skills));
        }
        if equip.is_empty() {
            return Ok(match kind {
                PresetKind::Rune => Self::Rune(None),
                PresetKind::Pet => Self::Pet(None),
                PresetKind::Skill => unreachable!(),
            });
        }
        let allowed = |id: u64| match kind {
            PresetKind::Rune => {
                NonZeroU64::new(id).is_some_and(|id| runtime.runes.limits().contains_key(&id))
            }
            PresetKind::Pet => runtime
                .placements
                .search_kinds
                .get(&id)
                .is_some_and(|k| k.contains(&SourceKind::Pet)),
            PresetKind::Skill => false,
        };
        let NameResult::Unique(item) = items.resolve(equip, allowed) else {
            return Err("unresolved or ambiguous category preset identity".into());
        };
        match kind {
            PresetKind::Rune => Ok(Self::Rune(Some(StoredRune {
                item: StoredId::Official(item),
                groups: parse_range(&p.grade, 6)?,
                refine: parse_range(&p.refine, 20)?,
            }))),
            PresetKind::Pet => Ok(Self::Pet(Some(StoredPet {
                item: StoredId::Official(item),
                intimacy: match p.grade.trim() {
                    "" | "非常陌生" | "Very Unfamiliar" => 0,
                    "有點陌生" | "稍微陌生" | "Slightly Unfamiliar" => 1,
                    "普通" | "Neutral" => 2,
                    "有點親密" | "稍微親密" | "Slightly Close" => 3,
                    "非常親密" | "Very Close" => 4,
                    _ => return Err("invalid legacy pet intimacy".into()),
                },
            }))),
            PresetKind::Skill => unreachable!(),
        }
    }
}
fn official(id: &StoredId) -> Result<NonZeroU64, String> {
    match id {
        StoredId::Official(id) => NonZeroU64::new(*id).ok_or("invalid zero preset identity".into()),
        StoredId::Custom(_) => Err("custom identity is not registered for this category".into()),
    }
}
fn parse_range(s: &str, max: u8) -> Result<u8, String> {
    if s.trim().is_empty() {
        return Ok(0);
    }
    s.trim()
        .parse::<u8>()
        .ok()
        .filter(|v| *v <= max)
        .ok_or("invalid legacy category preset range".into())
}
/// Shared exact frozen skill-note grammar. Never evaluate arbitrary script.
pub(crate) fn parse_learned_skill_line(line: &str) -> Option<(u32, u16)> {
    let (id, level) = line
        .strip_prefix("EnableSkill(")?
        .strip_suffix(')')?
        .split_once(',')?;
    Some((id.trim().parse().ok()?, level.trim().parse().ok()?))
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    #[serde(rename = "_roitemsearch_category_preset")]
    metadata: PresetMetadata,
    value: Value,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PresetMetadata {
    schema: String,
    version: u32,
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct LegacyPreset {
    equip: String,
    cards: Vec<String>,
    note: String,
    refine: String,
    grade: String,
}
