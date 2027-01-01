//! Shared user-facing search syntax. Quoted identity is literal; unquoted
//! patterns retain existing substring semantics with SQL-style wildcards.
use regex::Regex;

pub(crate) enum Pattern {
    Literal(String),
    Wildcard(Regex),
}
impl Pattern {
    fn new(text: &str) -> Self {
        if !text.contains(['%', '_']) {
            return Self::Literal(text.into());
        }
        let mut expr = String::new();
        for c in text.chars() {
            match c {
                '%' => expr.push_str("(?s:.*)"),
                '_' => expr.push_str("(?s:.)"),
                _ => expr.push_str(&regex::escape(&c.to_string())),
            }
        }
        Regex::new(&expr)
            .map(Self::Wildcard)
            .unwrap_or_else(|_| Self::Literal(text.into()))
    }
    pub(crate) fn matches_lower(&self, lower: &str) -> bool {
        match self {
            Self::Literal(s) => lower.contains(s),
            Self::Wildcard(r) => r.is_match(lower),
        }
    }
    pub(crate) fn matches(&self, text: &str) -> bool {
        self.matches_lower(&text.to_lowercase())
    }
}

pub(crate) struct SearchQuery {
    text: String,
    exact: bool,
    numeric: bool,
    terms: Vec<Pattern>,
    phrase: Pattern,
}
impl SearchQuery {
    pub(crate) fn new(query: &str) -> Self {
        let query = query.trim();
        let inner = query.strip_prefix('"').and_then(|s| s.strip_suffix('"'));
        let text = inner.unwrap_or(query).to_lowercase();
        let exact = inner.is_some();
        let numeric = exact && !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
        let terms = if exact {
            vec![]
        } else {
            text.split_whitespace().map(Pattern::new).collect()
        };
        let phrase = if exact {
            Pattern::Literal(text.clone())
        } else {
            Pattern::new(&text)
        };
        Self {
            text,
            exact,
            numeric,
            terms,
            phrase,
        }
    }
    pub(crate) fn empty(&self) -> bool {
        !self.exact && self.text.is_empty()
    }
    pub(crate) fn exact(&self) -> bool {
        self.exact
    }
    pub(crate) fn exact_identity(&self, id: &str, name: &str) -> bool {
        if self.text.is_empty() {
            return false;
        }
        if self.numeric {
            self.text
                .parse::<u64>()
                .ok()
                .zip(id.parse::<u64>().ok())
                .is_some_and(|(a, b)| a == b)
        } else {
            name.to_lowercase() == self.text
        }
    }
    pub(crate) fn terms(&self, predicate: impl FnMut(&Pattern) -> bool) -> bool {
        self.terms.iter().all(predicate)
    }
    pub(crate) fn phrase(&self, text: &str) -> bool {
        self.phrase.matches(text)
    }
    pub(crate) fn rank(&self, id: &str, name: &str) -> u8 {
        if self.exact || id == self.text || name.to_lowercase() == self.text {
            0
        } else {
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn market_syntax_matches_unicode_and_keeps_quoted_metacharacters_literal() {
        assert!(SearchQuery::new("封印%卡片").phrase("封印火焰卡片"));
        assert!(SearchQuery::new("封印%卡片").phrase("封印卡片"));
        assert!(SearchQuery::new("愛子____卡片").phrase("愛子甲乙丙丁卡片"));
        assert!(!SearchQuery::new("愛子____卡片").phrase("愛子甲乙丙卡片"));
        assert!(SearchQuery::new("愛子_卡片").phrase("愛子🌙卡片"));
        assert!(SearchQuery::new("\"501\"").exact_identity("501", "Other"));
        assert!(!SearchQuery::new("\"501\"").exact_identity("1501", "501"));
        assert!(SearchQuery::new("\"鐵錘\"").exact_identity("1", "鐵錘"));
        assert!(!SearchQuery::new("\"鐵錘\"").exact_identity("2", "大鐵錘"));
        assert!(SearchQuery::new("\"A_B%\"").exact_identity("1", "a_b%"));
        assert!(!SearchQuery::new("\"A_B%\"").exact_identity("1", "axbxyz"));
        assert!(!SearchQuery::new("\"\"").exact_identity("1", ""));
    }
}
