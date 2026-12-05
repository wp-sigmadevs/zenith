//! A small JSON-with-comments reader that keeps byte spans (plan UI-56 §4.4, T3, T7).
use crate::{files::MAX_FILE_BYTES, strip::StripError};

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    Object(Vec<Member>),
    Array(Vec<Value>),
    Str(String),
    Scalar(serde_json::Value),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Member {
    pub key: String,
    /// Byte range of the key through the end of the value.
    pub start: usize,
    pub end: usize,
    /// Byte offset of the comma after the value, when there is one.
    pub comma: Option<usize>,
    pub value: Value,
}

/// Byte range of a comment, delimiters included.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Comment {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug)]
pub(crate) struct Parsed {
    pub root: Value,
    pub comments: Vec<Comment>,
    /// Byte offset of the root `{`, when the root is an object.
    pub root_open: usize,
    /// Byte range of each item of the root array (empty when the root is not an array).
    pub root_items: Vec<(usize, usize)>,
}

/// Deeper nesting is refused: it bounds the recursion on hostile input.
const MAX_DEPTH: usize = 64;

/// Parses JSON with `//` and `/* */` comments and trailing commas (what settings files allow).
/// Errors carry a position only, never the text.
pub(crate) fn parse(text: &str) -> Result<Parsed, StripError> {
    if text.len() > MAX_FILE_BYTES {
        return Err(StripError::TooLarge);
    }
    let mut parser = Parser {
        src: text,
        pos: 0,
        comments: Vec::new(),
        root_open: 0,
        root_items: Vec::new(),
    };
    let root = parser.value(0)?;
    parser.skip_trivia()?;
    if parser.peek().is_some() {
        return Err(parser.error());
    }
    Ok(Parsed {
        root,
        comments: parser.comments,
        root_open: parser.root_open,
        root_items: parser.root_items,
    })
}

pub(crate) fn to_json(value: &Value) -> serde_json::Value {
    match value {
        Value::Object(members) => serde_json::Value::Object(
            members
                .iter()
                .map(|member| (member.key.clone(), to_json(&member.value)))
                .collect(),
        ),
        Value::Array(items) => serde_json::Value::Array(items.iter().map(to_json).collect()),
        Value::Str(text) => serde_json::Value::String(text.clone()),
        Value::Scalar(value) => value.clone(),
    }
}

struct Parser<'a> {
    src: &'a str,
    pos: usize,
    comments: Vec<Comment>,
    root_open: usize,
    root_items: Vec<(usize, usize)>,
}

impl Parser<'_> {
    fn error(&self) -> StripError {
        self.error_at(self.pos)
    }

    fn error_at(&self, pos: usize) -> StripError {
        let before = self.src.get(..pos).unwrap_or_default();
        let line = before.matches('\n').count() + 1;
        let column = before
            .rsplit('\n')
            .next()
            .unwrap_or_default()
            .chars()
            .count()
            + 1;
        StripError::Malformed { line, column }
    }

    fn peek(&self) -> Option<u8> {
        self.src.as_bytes().get(self.pos).copied()
    }

    fn expect(&mut self, byte: u8) -> Result<(), StripError> {
        if self.peek() != Some(byte) {
            return Err(self.error());
        }
        self.pos += 1;
        Ok(())
    }

    /// Skips whitespace and records comments.
    fn skip_trivia(&mut self) -> Result<(), StripError> {
        loop {
            match self.peek() {
                Some(b' ' | b'\t' | b'\n' | b'\r') => self.pos += 1,
                Some(b'/') => {
                    let start = self.pos;
                    let rest = self.src.get(start..).unwrap_or_default();
                    let len = if rest.starts_with("//") {
                        rest.find('\n').unwrap_or(rest.len())
                    } else if rest.starts_with("/*/") {
                        // serde_json_lenient reads the `*` of `/*` as the `*` of `*/`, so there
                        // `/*/` is a whole comment; reading it as open would hide keys from us
                        // that Zed then applies.
                        return Err(self.error());
                    } else if rest.starts_with("/*") {
                        let close = rest.get(2..).and_then(|body| body.find("*/"));
                        close.map(|ix| ix + 4).ok_or_else(|| self.error())?
                    } else {
                        return Ok(());
                    };
                    self.pos = start + len;
                    self.comments.push(Comment {
                        start,
                        end: self.pos,
                    });
                }
                _ => return Ok(()),
            }
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value, StripError> {
        self.skip_trivia()?;
        match self.peek() {
            Some(b'{') => self.object(depth),
            Some(b'[') => self.array(depth),
            Some(b'"') => self.string().map(Value::Str),
            Some(_) => self.scalar(),
            None => Err(self.error()),
        }
    }

    fn object(&mut self, depth: usize) -> Result<Value, StripError> {
        if depth >= MAX_DEPTH {
            return Err(StripError::TooDeep);
        }
        if depth == 0 {
            self.root_open = self.pos;
        }
        self.pos += 1;
        let mut members = Vec::new();
        loop {
            self.skip_trivia()?;
            match self.peek() {
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Value::Object(members));
                }
                Some(b'"') => {}
                _ => return Err(self.error()),
            }
            let start = self.pos;
            let key = self.string()?;
            self.skip_trivia()?;
            self.expect(b':')?;
            let value = self.value(depth + 1)?;
            let end = self.pos;
            self.skip_trivia()?;
            let comma = (self.peek() == Some(b',')).then_some(self.pos);
            if comma.is_some() {
                self.pos += 1;
            } else if self.peek() != Some(b'}') {
                return Err(self.error());
            }
            members.push(Member {
                key,
                start,
                end,
                comma,
                value,
            });
        }
    }

    fn array(&mut self, depth: usize) -> Result<Value, StripError> {
        if depth >= MAX_DEPTH {
            return Err(StripError::TooDeep);
        }
        self.pos += 1;
        let mut items = Vec::new();
        loop {
            self.skip_trivia()?;
            if self.peek() == Some(b']') {
                self.pos += 1;
                return Ok(Value::Array(items));
            }
            let item_start = self.pos;
            items.push(self.value(depth + 1)?);
            if depth == 0 {
                self.root_items.push((item_start, self.pos));
            }
            self.skip_trivia()?;
            if self.peek() == Some(b',') {
                self.pos += 1;
            } else if self.peek() != Some(b']') {
                return Err(self.error());
            }
        }
    }

    /// A string with its escapes decoded, so a scan sees `\u0073k-` as `sk-`.
    fn string(&mut self) -> Result<String, StripError> {
        let start = self.pos;
        let rest = self.src.get(start + 1..).ok_or_else(|| self.error())?;
        let mut out = String::new();
        let mut chars = rest.char_indices();
        while let Some((ix, c)) = chars.next() {
            match c {
                '"' => {
                    self.pos = start + 1 + ix + 1;
                    return Ok(out);
                }
                '\\' => {
                    let escape = chars.next().map(|(_, e)| e);
                    match escape {
                        Some('"') => out.push('"'),
                        Some('\\') => out.push('\\'),
                        Some('/') => out.push('/'),
                        Some('b') => out.push('\u{8}'),
                        Some('f') => out.push('\u{c}'),
                        Some('n') => out.push('\n'),
                        Some('r') => out.push('\r'),
                        Some('t') => out.push('\t'),
                        Some('u') => {
                            let unit = hex4(&mut chars).ok_or_else(|| self.error_at(start))?;
                            out.push(self.code_point(unit, &mut chars, start)?);
                        }
                        _ => return Err(self.error_at(start)),
                    }
                }
                c => out.push(c),
            }
        }
        Err(self.error_at(start))
    }

    /// A UTF-16 unit, joined with a following low surrogate when there is one. A lone
    /// surrogate becomes U+FFFD.
    fn code_point(
        &self,
        unit: u32,
        chars: &mut std::str::CharIndices<'_>,
        start: usize,
    ) -> Result<char, StripError> {
        if (0xD800..0xDC00).contains(&unit) {
            let mut ahead = chars.clone();
            if ahead.next().map(|(_, c)| c) == Some('\\')
                && ahead.next().map(|(_, c)| c) == Some('u')
            {
                let low = hex4(&mut ahead).ok_or_else(|| self.error_at(start))?;
                if (0xDC00..0xE000).contains(&low) {
                    *chars = ahead;
                    let joined = 0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00);
                    return Ok(char::from_u32(joined).unwrap_or(char::REPLACEMENT_CHARACTER));
                }
            }
        }
        Ok(char::from_u32(unit).unwrap_or(char::REPLACEMENT_CHARACTER))
    }

    /// `true`, `false`, `null` or a JSON number; anything else (an unquoted secret) is refused.
    fn scalar(&mut self) -> Result<Value, StripError> {
        let start = self.pos;
        let rest = self.src.get(start..).unwrap_or_default();
        let len = rest
            .find(|c: char| c.is_whitespace() || matches!(c, ',' | ']' | '}' | '/' | ':' | '"'))
            .unwrap_or(rest.len());
        let token = rest.get(..len).unwrap_or_default();
        let value = match token {
            "true" => serde_json::Value::Bool(true),
            "false" => serde_json::Value::Bool(false),
            "null" => serde_json::Value::Null,
            _ if token.starts_with(|c: char| c == '-' || c.is_ascii_digit()) => token
                .parse::<serde_json::Number>()
                .map(serde_json::Value::Number)
                .map_err(|_| self.error())?,
            _ => return Err(self.error()),
        };
        self.pos = start + len;
        Ok(Value::Scalar(value))
    }
}

fn hex4(chars: &mut std::str::CharIndices<'_>) -> Option<u32> {
    let mut unit = 0;
    for _ in 0..4 {
        unit = unit * 16 + chars.next()?.1.to_digit(16)?;
    }
    Some(unit)
}
