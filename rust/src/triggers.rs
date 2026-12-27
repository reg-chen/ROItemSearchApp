//! Data-only reader for USER_SkillTriggers.lua. No Lua runtime.
use crate::{Build, Id, ItemId, SkillId};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU32;

#[derive(Debug, PartialEq)]
pub enum Term {
    Constant(i32),
    Weapon,
    Refine,
    AboveSix,
}

#[derive(Debug, PartialEq)]
pub struct Effect {
    pub opcode: String,
    pub selectors: Vec<i32>,
    // A sum of products, in source order.
    pub amount: Vec<Vec<Term>>,
}

impl Effect {
    pub fn parse(source: &str) -> Result<Self, String> {
        let (name, args) = source
            .strip_suffix(')')
            .and_then(|s| s.split_once('('))
            .ok_or_else(|| format!("invalid call: {source}"))?;
        let arity = match name {
            "Magicimmune" => 1,
            "AddDamage_SKID" | "AddExtParam" | "AddDamage_Size" | "AddMDamage_Size" => 3,
            "AddSkillMDamage"
            | "SubSkillDelay"
            | "AddRangeAttackDamage"
            | "AddDamage_CRI"
            | "SetIgnoreDefClass_Percent"
            | "AddSkillDelay"
            | "AddDamage_HIT"
            | "AddMeleeAttackDamage"
            | "AddIgnore_RES_RacePercent"
            | "RaceAddDamage" => 2,
            _ => return Err(format!("unsupported operation: {source}")),
        };
        let mut fields: Vec<_> = args.split(',').map(str::trim).collect();
        if fields.len() != arity {
            return Err(format!("wrong arity: {source}"));
        }
        let expression = fields.pop().unwrap();
        let number = |s: &str| s.parse::<i32>().map_err(|_| format!("invalid number: {s}"));
        let selectors = fields.into_iter().map(number).collect::<Result<_, _>>()?;
        let mut amount = Vec::new();
        for product in expression.split('+') {
            let mut factors = Vec::new();
            for factor in product.split('*') {
                factors.push(match factor.trim() {
                    "{weapon}" => Term::Weapon,
                    "{refine}" => Term::Refine,
                    "{above6}" => Term::AboveSix,
                    literal => Term::Constant(number(literal)?),
                });
            }
            amount.push(factors);
        }
        Ok(Self {
            opcode: name.into(),
            selectors,
            amount,
        })
    }
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
pub struct Rule {
    pub item: NonZeroU32,
    pub skills: Vec<String>,
    pub seconds: u32,
    pub description: String,
    pub follow_up: Option<String>,
    pub chance: Option<u8>,
    #[serde(default)]
    pub grade: u8,
    #[serde(default)]
    pub refine: u8,
    pub sum: Option<u16>,
    #[serde(default)]
    pub partners: Vec<u32>,
    #[serde(default)]
    pub requires: Vec<u32>,
    #[serde(default)]
    pub jobs: Vec<u32>,
    pub pure_job: Option<u32>,
    #[serde(default)]
    pub weapon_types: Vec<u32>,
    #[serde(default)]
    pub learned: Vec<(u32, u16)>,
    #[serde(deserialize_with = "read_effects")]
    pub effects: Vec<Effect>,
}

fn read_effects<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Vec<Effect>, D::Error> {
    Vec::<String>::deserialize(input)?
        .iter()
        .map(|s| Effect::parse(s).map_err(serde::de::Error::custom))
        .collect()
}

#[derive(Default)]
pub struct Loadout {
    pub items: HashMap<u32, (u8, u8)>,
    pub learned: HashMap<u32, u16>,
    pub jobs: HashSet<u32>,
    pub weapon_type: Option<u32>,
}

impl Loadout {
    pub fn from_build(build: &Build) -> Self {
        let mut state = Self::default();
        state.jobs.insert(build.job_id);
        for piece in &build.equipment {
            let stats = (piece.refine, piece.grade);
            if let ItemId(Id::Official(id)) = &piece.item {
                state.items.insert(id.get(), stats);
            }
            for socket in piece.cards.iter().chain(&piece.enchants).flatten() {
                if let ItemId(Id::Official(id)) = socket {
                    state.items.insert(id.get(), stats);
                }
            }
        }
        for (skill, level) in &build.skills {
            if let SkillId(Id::Official(id)) = skill {
                state.learned.insert(id.get(), *level);
            }
        }
        state
    }
}

impl Rule {
    /// Return the partner refine once per rule. Zero is a valid match.
    pub fn partner_refine(&self, state: &Loadout) -> Option<u8> {
        let &(level, grade) = state.items.get(&self.item.get())?;
        if level < self.refine || grade < self.grade {
            return None;
        }
        if self.requires.iter().any(|id| !state.items.contains_key(id))
            || (!self.jobs.is_empty() && !self.jobs.iter().any(|job| state.jobs.contains(job)))
            || self.pure_job.is_some_and(|job| !state.jobs.contains(&job))
            || (!self.weapon_types.is_empty()
                && !state
                    .weapon_type
                    .is_some_and(|w| self.weapon_types.contains(&w)))
        {
            return None;
        }
        for (skill, minimum) in &self.learned {
            if state.learned.get(skill).copied().unwrap_or(0) < *minimum {
                return None;
            }
        }
        let partners = if self.partners.is_empty() && self.sum.is_some() {
            &self.requires
        } else {
            &self.partners
        };
        if partners.is_empty() {
            return self.sum.is_none().then_some(0);
        }
        for id in partners {
            if let Some(&(other, rank)) = state.items.get(id) {
                let total = u16::from(level) + u16::from(other);
                if rank >= self.grade && total >= self.sum.unwrap_or(0) {
                    return Some(other);
                }
            }
        }
        None
    }
}

pub struct Catalog {
    pub bindings: HashMap<String, Vec<String>>,
    pub rules: Vec<Rule>,
}

// Only accept literal tables, quoted strings and unsigned integers.
struct Reader<'a> {
    rest: &'a str,
}

impl Reader<'_> {
    fn skip(&mut self) {
        self.rest = self.rest.trim_start();
        while self.rest.starts_with("--") {
            self.rest = self
                .rest
                .split_once('\n')
                .map_or("", |(_, tail)| tail.trim_start());
        }
    }

    fn take(&mut self, token: &str) -> bool {
        self.skip();
        if let Some(tail) = self.rest.strip_prefix(token) {
            self.rest = tail;
            return true;
        }
        false
    }

    fn expect(&mut self, token: &str) -> Result<(), String> {
        if self.take(token) {
            Ok(())
        } else {
            Err(format!(
                "expected {token} near {:?}",
                self.rest.chars().take(32).collect::<String>()
            ))
        }
    }

    fn string(&mut self) -> Result<String, String> {
        self.skip();
        let mut stream = serde_json::Deserializer::from_str(self.rest).into_iter::<String>();
        let value = stream
            .next()
            .ok_or("missing string")?
            .map_err(|e| e.to_string())?;
        self.rest = &self.rest[stream.byte_offset()..];
        Ok(value)
    }

    fn key(&mut self) -> Result<String, String> {
        if self.take("[") {
            let label = self.string()?;
            self.expect("]")?;
            return Ok(label);
        }
        let end = self
            .rest
            .bytes()
            .take_while(u8::is_ascii_alphabetic)
            .count();
        if end == 0 {
            return Err("expected field name".into());
        }
        let key = self.rest[..end].to_owned();
        self.rest = &self.rest[end..];
        Ok(key)
    }

    fn value(&mut self, depth: u8) -> Result<serde_json::Value, String> {
        use serde_json::Value;
        if depth > 6 {
            return Err("table nesting limit exceeded".into());
        }
        if self.take("{") {
            self.skip();
            let keyed = matches!(
                self.rest.as_bytes().first().copied(),
                Some(b'[' | b'A'..=b'Z')
            );
            let mut fields = serde_json::Map::new();
            let mut rows = Vec::new();
            while !self.take("}") {
                if keyed {
                    let name = self.key()?;
                    self.expect("=")?;
                    if fields
                        .insert(name.clone(), self.value(depth + 1)?)
                        .is_some()
                    {
                        return Err(format!("duplicate field {name}"));
                    }
                } else {
                    rows.push(self.value(depth + 1)?);
                }
                if !self.take(",") {
                    self.expect("}")?;
                    break;
                }
            }
            return Ok(if keyed {
                Value::Object(fields)
            } else {
                Value::Array(rows)
            });
        }
        if self.rest.starts_with('"') {
            return self.string().map(Value::String);
        }
        let end = self.rest.bytes().take_while(u8::is_ascii_digit).count();
        let number = self.rest[..end]
            .parse::<u32>()
            .map_err(|_| "expected literal")?;
        self.rest = &self.rest[end..];
        Ok(Value::from(number))
    }
}

impl Catalog {
    pub fn parse(source: &str) -> Result<Self, String> {
        let mut reader = Reader {
            rest: source.trim_start_matches('\u{feff}'),
        };
        let result = (|| -> Result<Self, String> {
            reader.expect("Bindings")?;
            reader.expect("=")?;
            let bindings = serde_json::from_value(reader.value(0)?).map_err(|e| e.to_string())?;
            reader.expect("Triggers")?;
            reader.expect("=")?;
            let data = reader.value(0)?;
            reader.skip();
            if !reader.rest.is_empty() {
                return Err("unexpected trailing input".into());
            }
            let mut rules = Vec::new();
            for (index, row) in data
                .as_array()
                .ok_or("expected trigger array")?
                .iter()
                .enumerate()
            {
                let rule: Rule = serde_json::from_value(row.clone())
                    .map_err(|e| format!("Triggers[{}]: {e}", index + 1))?;
                if rule.skills.is_empty() || rule.effects.is_empty() {
                    return Err(format!("empty rule at {}", index + 1));
                }
                rules.push(rule);
            }
            Ok(Self { bindings, rules })
        })();
        result.map_err(|error| {
            let offset = source.len() - reader.rest.len();
            let line = source[..offset].bytes().filter(|b| *b == b'\n').count() + 1;
            format!("USER_SkillTriggers.lua:{line}: {error}")
        })
    }

    pub fn active<'a>(
        &'a self,
        state: &'a Loadout,
        checked: &'a HashSet<String>,
    ) -> impl Iterator<Item = (&'a Rule, u8)> {
        self.rules.iter().filter_map(move |rule| {
            if !rule.skills.iter().any(|code| checked.contains(code)) {
                return None;
            }
            rule.partner_refine(state).map(|level| (rule, level))
        })
    }
}
