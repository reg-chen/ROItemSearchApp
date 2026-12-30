//! Data-only reader for official lookup tables. Never executes Lua.
use regex::Regex;
use std::sync::LazyLock;

#[derive(Clone, Debug, PartialEq)]
pub enum Lua {
    Integer(i64),
    Number(f64),
    Nil,
    Text(String),
    Bool(bool),
    Table(Vec<(Lua, Lua)>),
}
impl Lua {
    pub fn rows(&self) -> Result<&[(Lua, Lua)], String> {
        if let Self::Table(rows) = self {
            Ok(rows)
        } else {
            Err("expected Lua table".into())
        }
    }
    pub fn get(&self, key: &Lua) -> Result<&Lua, String> {
        self.rows()?
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
            .ok_or_else(|| format!("missing Lua key {key:?}"))
    }
    pub fn field(&self, key: &str) -> Result<&Lua, String> {
        self.get(&Self::Text(key.into()))
    }
    pub fn index(&self, key: i64) -> Result<&Lua, String> {
        self.get(&Self::Integer(key))
    }
    pub fn int(&self) -> Result<i64, String> {
        if let Self::Integer(n) = self {
            Ok(*n)
        } else {
            Err("expected Lua integer".into())
        }
    }
    pub fn text(&self) -> Result<&str, String> {
        if let Self::Text(s) = self {
            Ok(s)
        } else {
            Err("expected Lua string".into())
        }
    }
    pub fn bool(&self) -> Result<bool, String> {
        if let Self::Bool(b) = self {
            Ok(*b)
        } else {
            Err("expected Lua boolean".into())
        }
    }
    pub fn int_or(&self, name: &str, default: i64) -> i64 {
        self.field(name).and_then(Self::int).unwrap_or(default)
    }
    pub fn bool_or(&self, name: &str, default: bool) -> bool {
        self.field(name).and_then(Self::bool).unwrap_or(default)
    }
    pub fn text_or(&self, name: &str, default: &str) -> String {
        self.field(name)
            .and_then(Self::text)
            .unwrap_or(default)
            .to_owned()
    }
}

pub fn decode_lua(s: &str) -> String {
    // Same small escape set as frozen Lapine reader, preserving other sequences.
    s.replace("\\\\", "\\")
        .replace("\\\"", "\"")
        .replace("\\'", "'")
        .replace("\\n", "\n")
        .replace("\\r", "\r")
        .replace("\\t", "\t")
}
static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)\A(?:\s+|--\[\[.*?\]\]|--[^\n]*|"(?:\\.|[^"\\])*"|-?\d+(?:\.\d+)?|[A-Za-z_]\w*(?:\.[A-Za-z_]\w*)*|[{}\[\]=,;])"#).unwrap()
});

struct Reader<'a> {
    rest: &'a str,
    next: Option<&'a str>,
    depth: usize,
    literal_only: bool,
}
impl<'a> Reader<'a> {
    fn new(source: &'a str) -> Result<Self, String> {
        let mut reader = Self {
            rest: source.trim_start_matches('\u{feff}'),
            next: None,
            depth: 0,
            literal_only: false,
        };
        reader.advance()?;
        Ok(reader)
    }
    fn advance(&mut self) -> Result<(), String> {
        loop {
            if self.rest.is_empty() {
                self.next = None;
                return Ok(());
            }
            let token = TOKEN
                .find(self.rest)
                .ok_or_else(|| {
                    format!(
                        "unsupported Lua lookup syntax near {:?}",
                        self.rest.chars().take(40).collect::<String>()
                    )
                })?
                .as_str();
            self.rest = &self.rest[token.len()..];
            if !token.trim().is_empty() && !token.starts_with("--") {
                self.next = Some(token);
                return Ok(());
            }
        }
    }
    fn take(&mut self) -> Result<&'a str, String> {
        let t = self.next.ok_or("unexpected Lua EOF")?;
        self.advance()?;
        Ok(t)
    }
    fn expect(&mut self, expected: &str) -> Result<(), String> {
        let actual = self.take()?;
        if actual != expected {
            return Err(format!("expected {expected}, got {actual}"));
        }
        Ok(())
    }
    fn value(&mut self, ns: &Lua) -> Result<Lua, String> {
        let t = self.take()?;
        self.value_after(t, ns)
    }
    fn value_after(&mut self, t: &str, ns: &Lua) -> Result<Lua, String> {
        match t {
            "{" => {
                self.depth += 1;
                if self.depth > 64 {
                    return Err("Lua nested data depth exceeds 64".into());
                }
                let mut rows: Vec<(Lua, Lua)> = Vec::new();
                let mut i = 1;
                while self.next != Some("}") {
                    let first = self.take()?;
                    let (key, value) = if first == "[" {
                        let key = self.value(ns)?;
                        self.expect("]")?;
                        self.expect("=")?;
                        (key, self.value(ns)?)
                    } else if self.next == Some("=") {
                        self.expect("=")?;
                        (Lua::Text(first.into()), self.value(ns)?)
                    } else {
                        let key = Lua::Integer(i);
                        i += 1;
                        (key, self.value_after(first, ns)?)
                    };
                    if let Some(existing) = rows.iter_mut().find(|(k, _)| *k == key) {
                        if self.literal_only {
                            return Err(format!("duplicate custom Lua key {key:?}"));
                        }
                        existing.1 = value;
                    } else {
                        rows.push((key, value));
                    }
                    if matches!(self.next, Some("," | ";")) {
                        self.take()?;
                    } else if self.next != Some("}") {
                        return Err("missing Lua table separator".into());
                    }
                }
                self.depth -= 1;
                self.take()?;
                Ok(Lua::Table(rows))
            }
            "true" => Ok(Lua::Bool(true)),
            "false" => Ok(Lua::Bool(false)),
            "nil" if self.literal_only => Ok(Lua::Nil),
            _ if t.starts_with('"') && self.literal_only => serde_json::from_str::<String>(t)
                .map(Lua::Text)
                .map_err(|error| error.to_string()),
            _ if t.starts_with('"') => Ok(Lua::Text(decode_lua(&t[1..t.len() - 1]))),
            _ if t.parse::<i64>().is_ok() => Ok(Lua::Integer(t.parse::<i64>().unwrap())),
            _ if self.literal_only && t.parse::<f64>().is_ok_and(f64::is_finite) => {
                Ok(Lua::Number(t.parse().unwrap()))
            }
            _ if self.literal_only => Err(format!("nonliteral custom Lua value {t}")),
            _ => {
                let mut v = ns;
                for part in t.split('.') {
                    v = v.field(part)?;
                }
                Ok(v.clone())
            }
        }
    }
}

/// Parse top-level data assignments, with references only to previously loaded tables.
pub fn read_assignments(source: &str, ns: &mut Lua) -> Result<(), String> {
    let mut reader = Reader::new(source)?;
    while reader.next.is_some() {
        let name = reader.take()?;
        reader.expect("=")?;
        let val = reader.value(ns)?;
        if let Lua::Table(rows) = ns {
            rows.push((Lua::Text(name.into()), val));
        } else {
            return Err("expected Lua namespace".into());
        }
        if reader.next == Some(";") {
            reader.take()?;
        }
    }
    Ok(())
}
/// The returned table begins at the named block; subsequent code is never evaluated.
pub fn read_table(source: &str) -> Result<Lua, String> {
    Reader::new(source)?.value(&Lua::Table(vec![]))
}

/// Strict custom declaration reader: reject duplicate names/keys, references,
/// executable expressions, trailing code and nonliteral values. Effect
/// source strings are subsequently compiled by the existing program parser.
pub fn read_literal_assignments(source: &str) -> Result<Lua, String> {
    let mut reader = Reader::new(source)?;
    reader.literal_only = true;
    let empty = Lua::Table(vec![]);
    let mut rows = Vec::new();
    while reader.next.is_some() {
        let name = reader.take()?;
        if !name
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || rows.iter().any(|(key, _)| key == &Lua::Text(name.into()))
        {
            return Err(format!("invalid or duplicate custom Lua assignment {name}"));
        }
        reader.expect("=")?;
        let value = reader.value(&empty)?;
        value.rows()?;
        rows.push((Lua::Text(name.into()), value));
        if reader.next == Some(";") {
            reader.take()?;
        }
    }
    Ok(Lua::Table(rows))
}
