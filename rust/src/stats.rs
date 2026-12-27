//! Frozen character stat stages. Lua variable strings exist only at the evaluator
//! boundary; all calculation and storage use stat IDs, not display names.
use crate::aggregation::{AggregateUnit, AggregatedEffects};
use crate::effects::{Direction, Metric, Sign, Unit};
use crate::eval::{Context, Value};
use crate::execute::{EvaluatedAction, Event, ResolvedModifier, ResolvedTarget, Source};
use regex::Regex;
use serde::Deserialize;
use std::collections::HashMap;
use std::num::NonZeroU64;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Stat {
    Str,
    Agi,
    Vit,
    Int,
    Dex,
    Luk,
    Pow,
    Sta,
    Wis,
    Spl,
    Con,
    Crt,
}

impl Stat {
    pub const ALL: [Self; 12] = [
        Self::Str,
        Self::Agi,
        Self::Vit,
        Self::Int,
        Self::Dex,
        Self::Luk,
        Self::Pow,
        Self::Sta,
        Self::Wis,
        Self::Spl,
        Self::Con,
        Self::Crt,
    ];

    pub fn get_id(self) -> u32 {
        [32, 33, 34, 35, 36, 37, 255, 256, 257, 258, 259, 260][self as usize]
    }

    pub fn parameter_id(self) -> u32 {
        [103, 104, 105, 106, 107, 108, 234, 235, 236, 237, 238, 239][self as usize]
    }

    fn lua_symbol(self) -> &'static str {
        [
            "STR", "AGI", "VIT", "INT", "DEX", "LUK", "POW", "STA", "WIS", "SPL", "CON", "CRT",
        ][self as usize]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct StatVector(pub [i128; 12]);

impl StatVector {
    pub fn get(self, stat: Stat) -> i128 {
        self.0[stat as usize]
    }

    pub fn checked_add(self, other: Self) -> Result<Self, String> {
        let mut out = self;
        for stat in Stat::ALL {
            let i = stat as usize;
            out.0[i] = self.0[i].checked_add(other.0[i]).ok_or("stat overflow")?;
        }
        Ok(out)
    }
}

#[derive(Debug, Deserialize)]
pub struct JobStats {
    pub id: u32,
    pub bonus: StatVector,
    pub pure_jobs: Vec<u32>,
}

pub struct JobCatalog(HashMap<u32, JobStats>);

impl JobCatalog {
    pub fn frozen() -> Result<Self, String> {
        let rows: Vec<JobStats> = serde_json::from_str(include_str!("../data/jobs.json"))
            .map_err(|error| error.to_string())?;
        let mut jobs = HashMap::new();
        for row in rows {
            if jobs.insert(row.id, row).is_some() {
                return Err("duplicate job ID".into());
            }
        }
        Ok(Self(jobs))
    }

    pub fn get(&self, id: u32) -> Option<&JobStats> {
        self.0.get(&id)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// First Stat declaration; positional indexes intentionally preserve empty and
/// invalid tokens, matching Python's precompute scan. Ammo carries no stats.
static KIND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"Type\s*=\s*"([^"]+)""#).unwrap());
static STAT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"Stat\s*=\s*\{([^}]*)\}").unwrap());

#[derive(Clone, Debug, Default)]
pub struct StaticStats {
    pub values: StatVector,
    line: usize,
}

impl StaticStats {
    pub fn read(block: &str) -> Self {
        let Some(stat) = STAT.captures(block) else {
            return Self::default();
        };
        let kind = KIND.captures(block);
        let indexes = match kind.as_ref().map(|k| &k[1]).unwrap_or("armor") {
            "Mweapon" => [4, 8, 6, 5, 7, 9, 11, 13, 14, 12, 15, 16],
            "Rweapon" => [2, 6, 4, 3, 5, 7, 9, 11, 12, 10, 13, 14],
            "ammo" | "Cannonball" => return Self::default(),
            _ => [1, 5, 3, 2, 4, 6, 11, 13, 14, 12, 15, 16],
        };
        let raw: Vec<_> = stat[1].split(',').collect();
        Self {
            values: StatVector(
                indexes.map(|i| raw.get(i).and_then(|s| s.trim().parse().ok()).unwrap_or(0)),
            ),
            line: block[..stat.get(0).unwrap().start()]
                .bytes()
                .filter(|&b| b == b'\n')
                .count()
                + 1,
        }
    }

    pub(crate) fn events(&self, item: NonZeroU64) -> Vec<Event> {
        Stat::ALL
            .into_iter()
            .filter_map(|stat| {
                let value = self.values.get(stat);
                (value != 0).then(|| Event {
                    source: Source {
                        item,
                        line: self.line,
                        source: "Stat".into(),
                    },
                    action: EvaluatedAction::Modify(ResolvedModifier {
                        metric: Metric::Parameter(stat.parameter_id()),
                        target: ResolvedTarget::Global,
                        direction: Direction::Neutral,
                        unit: Unit::Flat,
                        sign: Sign::Add,
                        raw_value: value,
                        numerator: value,
                        divisor: 1,
                    }),
                })
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterStatInputs {
    pub job_id: u32,
    pub base: StatVector,
    pub include_job_bonus: bool,
}

/// Keep base equipment separate: it is the pre-Lua baseline and is NOT an
/// additional term in the final total.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct StatBreakdown {
    pub base: StatVector,
    pub job: StatVector,
    pub equip: StatVector,
    pub base_equip: StatVector,
    pub job_equip: StatVector,
    pub total: StatVector,
    pub focus: StatVector,
}

impl StatBreakdown {
    pub fn new(
        base: StatVector,
        job: StatVector,
        base_equip: StatVector,
        equip: StatVector,
    ) -> Result<Self, String> {
        Ok(Self {
            base,
            job,
            equip,
            base_equip,
            job_equip: job.checked_add(equip)?,
            total: base.checked_add(job)?.checked_add(equip)?,
            focus: base.checked_add(job)?.checked_add(base_equip)?,
        })
    }

    /// Recompute after each equipment or buff aggregation stage.
    pub fn with_effects(self, effects: &AggregatedEffects) -> Result<Self, String> {
        Self::new(
            self.base,
            self.job,
            self.base_equip,
            equipment_stats(effects)?,
        )
    }

    pub fn sync(&self, context: &mut Context) {
        for stat in Stat::ALL {
            let symbol = stat.lua_symbol();
            for (prefix, vector) in [
                ("base", self.base),
                ("job", self.job),
                ("base_equip", self.base_equip),
                ("equip", self.equip),
                ("total", self.total),
            ] {
                context
                    .variables
                    .insert(format!("{prefix}_{symbol}"), Value::Int(vector.get(stat)));
            }
            context
                .get_values
                .insert(stat.get_id(), Value::Int(self.base.get(stat)));
        }
        context.variables.insert(
            "skill_focus_AGI".into(),
            Value::Int(self.focus.get(Stat::Agi)),
        );
        context.variables.insert(
            "skill_focus_DEX".into(),
            Value::Int(self.focus.get(Stat::Dex)),
        );
    }
}

/// Preserve source order and truncation toward zero after summation, rather
/// than rounding each individual contribution. Most stat operands are ints.
pub fn equipment_stats(effects: &AggregatedEffects) -> Result<StatVector, String> {
    let mut out = StatVector::default();
    for stat in Stat::ALL {
        let mut integer = 0i128;
        let mut float = None;
        for bucket in &effects.totals {
            if bucket.key.metric != Metric::Parameter(stat.parameter_id())
                || bucket.key.target != ResolvedTarget::Global
                || bucket.key.direction != Direction::Neutral
                || bucket.key.unit != AggregateUnit::Flat
            {
                continue;
            }
            for entry in &bucket.contributions {
                let fractional = matches!(&entry.event.action, EvaluatedAction::Modify(m) if m.unit == Unit::TenthsExact);
                if let Some(sum) = &mut float {
                    *sum += entry.value.as_f64();
                } else if fractional || entry.value.divisor() != 1 {
                    float = Some(integer as f64 + entry.value.as_f64());
                } else {
                    integer = integer
                        .checked_add(entry.value.numerator())
                        .ok_or("stat overflow")?;
                }
            }
        }
        out.0[stat as usize] = match float {
            Some(sum) => Value::Float(sum).integer()?,
            None => integer,
        };
    }
    Ok(out)
}
