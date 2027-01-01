//! Data-only syntax shared by equipment and skill-trigger scripts.
//!
//! This layer never evaluates a script. Unknown syntax retains its source line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Add,
    Sub,
    Mul,
    Div,
    FloorDiv,
    Mod,
    Pow,
    Not,
}

impl Op {
    fn is_comparison(self) -> bool {
        matches!(
            self,
            Self::Eq | Self::Ne | Self::Lt | Self::Le | Self::Gt | Self::Ge
        )
    }

    fn precedence(self) -> Option<u8> {
        Some(match self {
            Self::Or => 1,
            Self::And => 2,
            Self::Eq | Self::Ne | Self::Lt | Self::Le | Self::Gt | Self::Ge => 3,
            Self::Add | Self::Sub => 4,
            Self::Mul | Self::Div | Self::FloorDiv | Self::Mod => 5,
            Self::Pow => 7,
            Self::Not => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub opcode: String,
    pub args: Vec<Expr>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    // Preserve literal spelling, avoiding early float conversion or rounding.
    Number(String),
    Symbol(String),
    Placeholder(String),
    Call(Call),
    Group(Box<Expr>),
    Unary(Op, Box<Expr>),
    Binary(Op, Box<Expr>, Box<Expr>),
}

#[derive(Debug, PartialEq, Eq)]
enum Token {
    Number(String),
    Name(String),
    Placeholder(String),
    Operator(Op),
    Open,
    Close,
    Comma,
}

fn tokenize(source: &str, formula: bool) -> Result<Vec<Token>, String> {
    let limit = if formula { 4096 } else { 2048 };
    if source.len() > limit {
        return Err(format!("expression exceeds {limit} bytes"));
    }
    let mut rest = source;
    let mut tokens = Vec::new();
    while !rest.is_empty() {
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        let bytes = rest.as_bytes();
        let first = bytes[0];
        let token = if first.is_ascii_digit()
            || (first == b'.' && bytes.get(1).is_some_and(u8::is_ascii_digit))
        {
            let end = if formula {
                static NUMBER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
                    regex::Regex::new(
                    r"^(?:0[xX](?:_?[0-9a-fA-F])+|0[bB](?:_?[01])+|0[oO](?:_?[0-7])+|(?:(?:[0-9](?:_?[0-9])*)?\.[0-9](?:_?[0-9])*|[0-9](?:_?[0-9])*\.(?:[0-9](?:_?[0-9])*)?|[0-9](?:_?[0-9])*)(?:[eE][+-]?[0-9](?:_?[0-9])*)?)").unwrap()
                });
                NUMBER.find(rest).ok_or("invalid number")?.end()
            } else {
                let mut end = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
                if bytes.get(end) == Some(&b'.') {
                    end += 1;
                    end += bytes[end..]
                        .iter()
                        .take_while(|b| b.is_ascii_digit())
                        .count();
                }
                end
            };
            let number = rest[..end].to_owned();
            rest = &rest[end..];
            Token::Number(number)
        } else if first.is_ascii_alphabetic() || first == b'_' {
            let end = bytes
                .iter()
                .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_' || **b == b'.')
                .count();
            let name = &rest[..end];
            rest = &rest[end..];
            match name {
                "and" => Token::Operator(Op::And),
                "or" => Token::Operator(Op::Or),
                "not" => Token::Operator(Op::Not),
                _ => Token::Name(name.to_owned()),
            }
        } else if first == b'{' {
            let end = rest.find('}').ok_or("unclosed placeholder")?;
            let name = &rest[1..end];
            if !matches!(name, "weapon" | "refine" | "above6") {
                return Err(format!("unknown placeholder: {name}"));
            }
            rest = &rest[end + 1..];
            Token::Placeholder(name.to_owned())
        } else {
            let (token, length) = match (first, bytes.get(1).copied()) {
                (b'=', Some(b'=')) => (Token::Operator(Op::Eq), 2),
                (b'~' | b'!', Some(b'=')) => (Token::Operator(Op::Ne), 2),
                (b'<', Some(b'=')) => (Token::Operator(Op::Le), 2),
                (b'>', Some(b'=')) => (Token::Operator(Op::Ge), 2),
                (b'&', Some(b'&')) => (Token::Operator(Op::And), 2),
                (b'|', Some(b'|')) => (Token::Operator(Op::Or), 2),
                (b'/', Some(b'/')) => (Token::Operator(Op::FloorDiv), 2),
                (b'*', Some(b'*')) => (Token::Operator(Op::Pow), 2),
                (b'<', _) => (Token::Operator(Op::Lt), 1),
                (b'>', _) => (Token::Operator(Op::Gt), 1),
                (b'+', _) => (Token::Operator(Op::Add), 1),
                (b'-', _) => (Token::Operator(Op::Sub), 1),
                (b'*', _) => (Token::Operator(Op::Mul), 1),
                (b'/', _) => (Token::Operator(Op::Div), 1),
                (b'%', _) => (Token::Operator(Op::Mod), 1),
                (b'(', _) => (Token::Open, 1),
                (b')', _) => (Token::Close, 1),
                (b',', _) => (Token::Comma, 1),
                _ => return Err(format!("unsupported expression token: {rest}")),
            };
            rest = &rest[length..];
            token
        };
        tokens.push(token);
        if tokens.len() > if formula { 1024 } else { 256 } {
            return Err("expression token limit exceeded".into());
        }
    }
    Ok(tokens)
}

struct Parser {
    tokens: std::vec::IntoIter<Token>,
    next: Option<Token>,
}

impl Parser {
    fn advance(&mut self) -> Option<Token> {
        std::mem::replace(&mut self.next, self.tokens.next())
    }

    fn expression(&mut self, minimum: u8) -> Result<Expr, String> {
        let mut left = match self.advance() {
            Some(Token::Number(value)) => Expr::Number(value),
            Some(Token::Placeholder(value)) => Expr::Placeholder(value),
            Some(Token::Name(name)) => {
                if self.next == Some(Token::Open) {
                    self.advance();
                    let mut args = Vec::new();
                    if self.next != Some(Token::Close) {
                        loop {
                            args.push(self.expression(1)?);
                            if self.next != Some(Token::Comma) {
                                break;
                            }
                            self.advance();
                        }
                    }
                    if self.advance() != Some(Token::Close) {
                        return Err(format!("unclosed call: {name}"));
                    }
                    Expr::Call(Call { opcode: name, args })
                } else {
                    Expr::Symbol(name)
                }
            }
            Some(Token::Open) => {
                let inner = self.expression(1)?;
                if self.advance() != Some(Token::Close) {
                    return Err("unclosed group".into());
                }
                Expr::Group(Box::new(inner))
            }
            Some(Token::Operator(op @ (Op::Add | Op::Sub | Op::Not))) => {
                let precedence = if op == Op::Not { 3 } else { 6 };
                Expr::Unary(op, Box::new(self.expression(precedence)?))
            }
            other => return Err(format!("expected expression, got {other:?}")),
        };
        while let Some(Token::Operator(op)) = &self.next {
            let op = *op;
            let Some(precedence) = op.precedence() else {
                break;
            };
            if precedence < minimum {
                break;
            }
            if op.is_comparison()
                && matches!(&left, Expr::Binary(previous, _, _) if previous.is_comparison())
            {
                return Err("comparison chain requires explicit support".into());
            }
            self.advance();
            let right = self.expression(precedence + u8::from(op != Op::Pow))?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }
}

impl Expr {
    pub fn parse(source: &str) -> Result<Self, String> {
        Self::parse_dialect(source, false)
    }

    pub(crate) fn parse_formula(source: &str) -> Result<Self, String> {
        Self::parse_dialect(source, true)
    }

    fn parse_dialect(source: &str, formula: bool) -> Result<Self, String> {
        let mut tokens = tokenize(source, formula)?.into_iter();
        let next = tokens.next();
        let mut parser = Parser { tokens, next };
        let expression = parser.expression(1)?;
        if parser.next.is_some() {
            return Err("unexpected trailing expression tokens".into());
        }
        Ok(expression)
    }
}

impl Call {
    pub fn parse(source: &str) -> Result<Self, String> {
        match Expr::parse(source)? {
            Expr::Call(call) => Ok(call),
            _ => Err(format!("expected operation call: {source}")),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Statement {
    If(Expr),
    ElseIf(Expr),
    Else,
    End,
    Assign { name: String, value: Expr },
    Invoke(Call),
    Unsupported(String),
}

#[derive(Debug, PartialEq, Eq)]
pub struct ScriptLine {
    pub line: usize,
    pub source: String,
    pub statement: Statement,
}

fn is_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn statement(line: &str) -> Result<Statement, String> {
    if line == "else" {
        return Ok(Statement::Else);
    }
    if line == "end" {
        return Ok(Statement::End);
    }
    for (prefix, elseif) in [("if", false), ("elseif", true), ("elif", true)] {
        if let Some(condition) = line
            .strip_prefix(prefix)
            .filter(|s| s.starts_with(char::is_whitespace))
        {
            let condition = condition
                .strip_suffix("then")
                .filter(|s| s.ends_with(char::is_whitespace))
                .ok_or("expected condition ending in then")?;
            let expression = Expr::parse(condition.trim())?;
            return Ok(if elseif {
                Statement::ElseIf(expression)
            } else {
                Statement::If(expression)
            });
        }
    }
    let line = line.strip_prefix("local ").unwrap_or(line).trim();
    if let Some((name, value)) = line.split_once('=') {
        let name = name.trim();
        if is_name(name) {
            return Ok(Statement::Assign {
                name: name.to_owned(),
                value: Expr::parse(value.trim())?,
            });
        }
    }
    Ok(Statement::Invoke(Call::parse(line)?))
}

/// Preserve source order and line numbers; do not interpret branches or effects.
pub fn parse_lines(source: &str, first_line: usize) -> Vec<ScriptLine> {
    source
        .lines()
        .enumerate()
        .filter_map(|(index, raw)| {
            let line = raw.split("--").next().unwrap_or("").trim();
            if line.is_empty() {
                return None;
            }
            Some(ScriptLine {
                line: first_line + index,
                source: raw.to_owned(),
                statement: statement(line).unwrap_or_else(Statement::Unsupported),
            })
        })
        .collect()
}
