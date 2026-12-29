//! Single typed interpretation of item Type/Stat declarations. Catalog loading
//! parses once; both Lua query metadata and character-stat effects use this data.
use crate::effects::{Direction, EffectOrigin, Metric, Sign, Unit};
use crate::execute::{EvaluatedAction, Event, ResolvedModifier, ResolvedTarget, Source};
use crate::stats::{Stat, StatVector, StaticStats};
use regex::Regex;
use std::fmt;
use std::num::NonZeroU64;
use std::sync::LazyLock;

static TYPE_DECL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bType\s*=\s*").unwrap());
static STAT_DECL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bStat\s*=\s*").unwrap());
static TYPE_VALUE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^"([^"]+)""#).unwrap());
static STAT_VALUE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\{([^}]*)\}").unwrap());

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Unspecified,
    Armor,
    MeleeWeapon,
    RangedWeapon,
    Ammo,
    Cannonball,
    Card,
    Special,
    Other(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemField {
    Character(Stat),
    Defense,
    MagicDefense,
    MaxHp,
    MaxSp,
    ArmorLevel,
    WeaponLevel,
    WeaponClass,
    WeaponAtk,
    WeaponMatk,
    WeaponElement,
    ProjectileElement,
    AmmoAtk,
    CannonballAtk,
}

use ItemField::*;
use Stat::*;

const ARMOR: &[ItemField] = &[
    Defense,
    Character(Str),
    Character(Int),
    Character(Vit),
    Character(Dex),
    Character(Agi),
    Character(Luk),
    MaxHp,
    MaxSp,
    MagicDefense,
    ArmorLevel,
    Character(Pow),
    Character(Spl),
    Character(Sta),
    Character(Wis),
    Character(Con),
    Character(Crt),
];
const MELEE: &[ItemField] = &[
    WeaponElement,
    WeaponClass,
    WeaponAtk,
    WeaponMatk,
    Character(Str),
    Character(Int),
    Character(Vit),
    Character(Dex),
    Character(Agi),
    Character(Luk),
    WeaponLevel,
    Character(Pow),
    Character(Spl),
    Character(Sta),
    Character(Wis),
    Character(Con),
    Character(Crt),
];
const RANGED: &[ItemField] = &[
    WeaponClass,
    WeaponAtk,
    Character(Str),
    Character(Int),
    Character(Vit),
    Character(Dex),
    Character(Agi),
    Character(Luk),
    WeaponLevel,
    Character(Pow),
    Character(Spl),
    Character(Sta),
    Character(Wis),
    Character(Con),
    Character(Crt),
];

impl ItemKind {
    pub(crate) fn from_name(name: &str) -> Self {
        match name {
            "armor" => Self::Armor,
            "Mweapon" => Self::MeleeWeapon,
            "Rweapon" => Self::RangedWeapon,
            "ammo" => Self::Ammo,
            "Cannonball" => Self::Cannonball,
            "card" => Self::Card,
            "special" => Self::Special,
            _ => Self::Other(name.into()),
        }
    }

    fn layout(&self) -> Option<&'static [ItemField]> {
        Some(match self {
            Self::Armor => ARMOR,
            Self::MeleeWeapon => MELEE,
            Self::RangedWeapon => RANGED,
            Self::Ammo => &[ProjectileElement, AmmoAtk],
            Self::Cannonball => &[ProjectileElement, CannonballAtk],
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Declaration {
    Type,
    Stat,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MetadataProblem {
    Duplicate,
    Malformed,
    InvalidValue { index: usize, token: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetadataError {
    pub field: Declaration,
    pub line: usize,
    pub problem: MetadataProblem,
}

impl fmt::Display for MetadataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} at line {}: {:?}",
            self.field, self.line, self.problem
        )
    }
}

impl std::error::Error for MetadataError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatArray {
    pub line: usize,
    /// A missing positional value is None, not shifted out of the array.
    pub values: Vec<Option<i128>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemMetadata {
    pub kind: ItemKind,
    pub stats: Option<StatArray>,
}

fn line_at(block: &str, offset: usize) -> usize {
    block[..offset].bytes().filter(|&b| b == b'\n').count() + 1
}

fn declaration<'a>(
    block: &'a str,
    prefix: &Regex,
    value: &Regex,
    field: Declaration,
) -> Result<Option<(usize, &'a str)>, MetadataError> {
    let mut declarations = prefix.find_iter(block);
    let Some(first) = declarations.next() else {
        return Ok(None);
    };
    if let Some(duplicate) = declarations.next() {
        return Err(MetadataError {
            field,
            line: line_at(block, duplicate.start()),
            problem: MetadataProblem::Duplicate,
        });
    }
    let line = line_at(block, first.start());
    let value = value
        .captures(&block[first.end()..])
        .and_then(|m| m.get(1))
        .ok_or(MetadataError {
            field,
            line,
            problem: MetadataProblem::Malformed,
        })?;
    Ok(Some((line, value.as_str())))
}

impl ItemMetadata {
    /// Structured metadata has no Lua source line; line zero identifies a
    /// stat array supplied by a declarative data source.
    pub(crate) fn from_values(kind: ItemKind, values: Option<Vec<Option<i128>>>) -> Self {
        Self {
            kind,
            stats: values.map(|values| StatArray { line: 0, values }),
        }
    }

    pub fn parse(block: &str) -> Result<Self, MetadataError> {
        let kind = declaration(block, &TYPE_DECL, &TYPE_VALUE, Declaration::Type)?
            .map(|(_, name)| ItemKind::from_name(name))
            .unwrap_or(ItemKind::Unspecified);
        let stats = match declaration(block, &STAT_DECL, &STAT_VALUE, Declaration::Stat)? {
            None => None,
            Some((line, raw)) => {
                let values = if raw.trim().is_empty() {
                    vec![]
                } else {
                    raw.split(',')
                        .enumerate()
                        .map(|(index, token)| {
                            let token = token.trim();
                            if token.is_empty() {
                                Ok(None)
                            } else {
                                token.parse::<i128>().map(Some).map_err(|_| MetadataError {
                                    field: Declaration::Stat,
                                    line,
                                    problem: MetadataProblem::InvalidValue {
                                        index,
                                        token: token.into(),
                                    },
                                })
                            }
                        })
                        .collect::<Result<Vec<_>, _>>()?
                };
                Some(StatArray { line, values })
            }
        };
        Ok(Self { kind, stats })
    }

    fn value_in(&self, layout: &[ItemField], field: ItemField) -> Option<i128> {
        let index = layout.iter().position(|&candidate| candidate == field)?;
        self.stats.as_ref()?.values.get(index).copied().flatten()
    }

    /// Metadata for the query and damage stages is defined only for recognized
    /// equipment kinds, following frozen _prepare_equipment_context.
    pub fn value(&self, field: ItemField) -> Option<i128> {
        self.value_in(self.kind.layout()?, field)
    }

    pub fn value_or_zero(&self, field: ItemField) -> i128 {
        self.value(field).unwrap_or(0)
    }

    /// Frozen precompute defaults missing/other Type to armor for the *12
    /// character stats*, but not for weapon/armor metadata. Both projections
    /// nevertheless consume the exact same parsed, unshifted Stat positions.
    pub fn static_stats(&self) -> StaticStats {
        let Some(stats) = &self.stats else {
            return StaticStats::default();
        };
        let layout = self.kind.layout().unwrap_or(ARMOR);
        let values =
            StatVector(Stat::ALL.map(|stat| self.value_in(layout, Character(stat)).unwrap_or(0)));
        StaticStats::from_values(values, stats.line)
    }

    /// Stat-derived numeric effects. Weapon ATK/MATK remain weapon metadata,
    /// not ordinary equipment ATK/MATK buckets. The legacy parser falls back
    /// to the armor layout on unknown/missing Type for raw Stat effects.
    pub(crate) fn static_effects(&self, item: NonZeroU64) -> Vec<Event> {
        let mut events = self.static_stats().events(item);
        if let Some(stats) = &self.stats {
            let layout = self.kind.layout().unwrap_or(ARMOR);
            for (field, metric) in [
                (MaxHp, Metric::Parameter(109)),
                (MaxSp, Metric::Parameter(110)),
                (Defense, Metric::Parameter(45)),
                (MagicDefense, Metric::Parameter(47)),
                (AmmoAtk, Metric::AmmoAtk),
                (CannonballAtk, Metric::CannonballAtk),
            ] {
                let value = self.value_in(layout, field).unwrap_or(0);
                if value != 0 {
                    events.push(Event {
                        source: Source {
                            origin: EffectOrigin::Item(item),
                            line: stats.line,
                            source: "Stat".into(),
                        },
                        action: EvaluatedAction::Modify(ResolvedModifier {
                            metric,
                            direction: Direction::Neutral,
                            target: ResolvedTarget::Global,
                            unit: Unit::Flat,
                            sign: Sign::Add,
                            raw_value: value,
                            numerator: value,
                            divisor: 1,
                        }),
                    });
                }
            }
        }
        events
    }
}
