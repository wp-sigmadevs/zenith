//! The tokens of a PHP file and how its brackets pair. The text is untrusted: one pass, no
//! recursion. [`Lexed::new`] has no ceiling on the number of tokens, so its caller limits the size
//! of the source it passes; [`Lexed::up_to`] stops at one.

use std::ops::Range;

/// What a token is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A name, keyword, number or `$variable`, with any `\` of a qualified name.
    Word,
    /// A quoted string with nothing put into it; `text` is what stands between the quotes.
    Text,
    /// A string that cannot be read: interpolated, heredoc, backtick or left open.
    Opaque,
    /// `(`, `[` or `{`.
    Open,
    /// `)`, `]` or `}`.
    Close,
    /// Any other sign; `?>` reads as `;`.
    Punct,
}

/// One token of a PHP file.
#[derive(Clone, Copy)]
pub struct Token<'a> {
    pub kind: Kind,
    pub text: &'a str,
    /// Byte offset in the source; a string's quote stands there.
    pub start: usize,
    /// From 1.
    pub line: usize,
    /// In bytes, from 1.
    pub column: usize,
    /// On a line over the `max_line_bytes` given to [`Lexed::new`].
    long: bool,
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'\\' | b'$') || byte >= 0x80
}

/// The kind of the string opening at `at` and where it ends.
fn quoted(bytes: &[u8], at: usize, quote: u8) -> (Kind, usize) {
    let mut kind = if quote == b'`' {
        Kind::Opaque
    } else {
        Kind::Text
    };
    let mut next = at + 1;
    while let Some(&byte) = bytes.get(next) {
        if byte == b'\\' {
            next += 2;
            continue;
        }
        if byte == quote {
            return (kind, next + 1);
        }
        if quote == b'"'
            && byte == b'$'
            && bytes.get(next + 1).is_some_and(|&after| {
                after == b'{' || after.is_ascii_alphabetic() || after == b'_' || after >= 0x80
            })
        {
            kind = Kind::Opaque;
        }
        next += 1;
    }
    (Kind::Opaque, bytes.len())
}

/// Where the heredoc or nowdoc whose `<<<` stands at `at` ends.
fn heredoc_end(source: &str, at: usize) -> Option<usize> {
    let after = source
        .get(at + 3..)?
        .trim_start_matches([' ', '\t'])
        .trim_start_matches(['\'', '"']);
    let length = after
        .bytes()
        .take_while(|&byte| byte.is_ascii_alphanumeric() || byte == b'_')
        .count();
    let label = after.get(..length).filter(|label| !label.is_empty())?;
    let mut offset = source.len() - after.len();
    for (number, line) in after.split_inclusive('\n').enumerate() {
        if number > 0
            && let Some(tail) = line.trim_start().strip_prefix(label)
            && !tail.starts_with(|next: char| next.is_ascii_alphanumeric() || next == '_')
        {
            return Some(offset + line.len() - tail.len());
        }
        offset += line.len();
    }
    Some(source.len())
}

/// Where the PHP goes on after the first `<?php` or `<?=` at or after `from`.
fn after_open_tag(source: &str, from: usize) -> Option<usize> {
    let rest = source.get(from..)?;
    rest.match_indices("<?").find_map(|(at, _)| {
        let tag = rest.get(at + 2..)?;
        if tag.starts_with('=') {
            return Some(from + at + 3);
        }
        tag.get(..3)
            .is_some_and(|word| word.eq_ignore_ascii_case("php"))
            .then_some(from + at + 5)
    })
}

/// The tokens of a PHP file, comments and the HTML outside its tags left out. A source with no
/// open tag is all PHP. The flag says that there was more than `max_tokens`.
fn lex(source: &str, max_line_bytes: usize, max_tokens: usize) -> (Vec<Token<'_>>, bool) {
    let bytes = source.as_bytes();
    let line_starts: Vec<usize> = std::iter::once(0)
        .chain(source.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let is_long = |line: usize| {
        let start = line_starts.get(line).copied().unwrap_or(0);
        let end = line_starts
            .get(line + 1)
            .map_or(source.len(), |next| next - 1);
        source
            .get(start..end)
            .is_some_and(|text| text.trim_end_matches('\r').len() > max_line_bytes)
    };
    let mut tokens = Vec::new();
    let start = after_open_tag(source, 0).unwrap_or(0);
    let (mut at, mut line, mut long) = (start, 0, is_long(0));
    while let Some(rest) = bytes.get(at..).filter(|rest| !rest.is_empty()) {
        let Some(&byte) = rest.first() else {
            break;
        };
        if byte.is_ascii_whitespace() {
            at += 1;
            continue;
        }
        if rest.starts_with(b"//") || (byte == b'#' && !rest.starts_with(b"#[")) {
            // A line comment ends at `?>` too.
            at += (0..rest.len())
                .find(|&next| {
                    rest.get(next..)
                        .is_some_and(|tail| tail.starts_with(b"\n") || tail.starts_with(b"?>"))
                })
                .unwrap_or(rest.len());
            continue;
        }
        if rest.starts_with(b"/*") {
            at = source
                .get(at + 2..)
                .and_then(|body| body.find("*/"))
                .map_or(bytes.len(), |end| at + end + 4);
            continue;
        }
        while line_starts.get(line + 1).is_some_and(|&next| next <= at) {
            line += 1;
            long = is_long(line);
        }
        let heredoc = rest
            .starts_with(b"<<<")
            .then(|| heredoc_end(source, at))
            .flatten();
        let (kind, end) = if matches!(byte, b'\'' | b'"' | b'`') {
            quoted(bytes, at, byte)
        } else if let Some(end) = heredoc {
            (Kind::Opaque, end)
        } else if is_word(byte) {
            let length = rest.iter().take_while(|&&byte| is_word(byte)).count();
            (Kind::Word, at + length)
        } else if rest.starts_with(b"?>") {
            let resume = after_open_tag(source, at + 2).unwrap_or(bytes.len());
            (Kind::Punct, resume)
        } else {
            let length = if rest.starts_with(b"?->") {
                3
            } else if rest.starts_with(b"->") || rest.starts_with(b"::") || rest.starts_with(b"=>")
            {
                2
            } else {
                1
            };
            let kind = match byte {
                b'(' | b'[' | b'{' => Kind::Open,
                b')' | b']' | b'}' => Kind::Close,
                _ => Kind::Punct,
            };
            (kind, at + length)
        };
        let text = match kind {
            Kind::Text => source.get(at + 1..end.saturating_sub(1)),
            Kind::Opaque => None,
            // `?>` ends a statement, as `;` does.
            _ if rest.starts_with(b"?>") => Some(";"),
            _ => source.get(at..end),
        };
        if tokens.len() == max_tokens {
            return (tokens, true);
        }
        tokens.push(Token {
            kind,
            text: text.unwrap_or(""),
            start: at,
            line: line + 1,
            column: at - line_starts.get(line).copied().unwrap_or(0) + 1,
            long,
        });
        at = end;
    }
    (tokens, false)
}

/// The tokens of a PHP file with its brackets paired.
pub struct Lexed<'a> {
    pub tokens: Vec<Token<'a>>,
    /// For each opening bracket, its closing one; the token count when it is never closed.
    matching: Vec<usize>,
    /// Set when the brackets do not pair: the outermost one still open at the first that does
    /// not fit (or is never closed), 0 where none is open.
    pub unpaired: Option<usize>,
    /// Set when the ceiling given to [`Lexed::up_to`] stopped the reading.
    pub cut: bool,
}

impl<'a> Lexed<'a> {
    /// Reads `source`, comments and the HTML outside its PHP tags left out. A source with no open
    /// tag is all PHP. Tokens on a line over `max_line_bytes` are marked `long`.
    pub fn new(source: &'a str, max_line_bytes: usize) -> Self {
        Self::up_to(source, max_line_bytes, usize::MAX)
    }

    /// Like [`Lexed::new`], but holds `max_tokens` at most and sets `cut` when there are more.
    pub fn up_to(source: &'a str, max_line_bytes: usize, max_tokens: usize) -> Self {
        let (tokens, cut) = lex(source, max_line_bytes, max_tokens);
        let mut matching = vec![tokens.len(); tokens.len()];
        let mut open = Vec::new();
        let mut unpaired = None;
        for (at, token) in tokens.iter().enumerate() {
            match token.kind {
                Kind::Open => open.push(at),
                Kind::Close => {
                    let outermost = open.first().copied();
                    let start = open.pop();
                    let fits = start
                        .and_then(|start| tokens.get(start))
                        .is_some_and(|opener| {
                            matches!(
                                (opener.text, token.text),
                                ("(", ")") | ("[", "]") | ("{", "}")
                            )
                        });
                    if !fits {
                        unpaired.get_or_insert(outermost.unwrap_or(0));
                    }
                    if let Some(slot) = start.and_then(|start| matching.get_mut(start)) {
                        *slot = at;
                    }
                }
                _ => {}
            }
        }
        let unpaired = unpaired.or(open.first().copied());
        Self {
            tokens,
            matching,
            unpaired,
            cut,
        }
    }

    /// Whether the token at `at` is this word or sign; a string never is.
    pub fn is(&self, at: usize, text: &str) -> bool {
        self.tokens.get(at).is_some_and(|token| {
            !matches!(token.kind, Kind::Text | Kind::Opaque) && token.text == text
        })
    }

    /// The word at `at`.
    pub fn word(&self, at: usize) -> Option<&'a str> {
        self.tokens
            .get(at)
            .filter(|token| token.kind == Kind::Word)
            .map(|token| token.text)
    }

    /// Whether the token at `at` is on an over-long line.
    pub fn long(&self, at: usize) -> bool {
        self.tokens.get(at).is_some_and(|token| token.long)
    }

    /// The bracket that closes the one at `open`; the count of all tokens read when
    /// none does, which is past the end once `tokens` is cut.
    pub fn close(&self, open: usize) -> usize {
        self.matching
            .get(open)
            .copied()
            .unwrap_or(self.tokens.len())
    }

    /// The token ranges between the commas of the bracket at `open`. Nested brackets are jumped.
    pub fn arguments(&self, open: usize) -> Vec<Range<usize>> {
        let end = self.close(open);
        let mut arguments = Vec::new();
        let (mut start, mut at) = (open + 1, open + 1);
        while at < end {
            if self.is(at, ",") {
                arguments.push(start..at);
                start = at + 1;
            }
            at = match self.tokens.get(at) {
                Some(token) if token.kind == Kind::Open => self.close(at) + 1,
                _ => at + 1,
            };
        }
        if start < end {
            arguments.push(start..end);
        }
        arguments
    }

    /// The string that is the whole of `range`.
    pub fn literal(&self, range: &Range<usize>) -> Option<&'a str> {
        if range.len() != 1 {
            return None;
        }
        self.tokens
            .get(range.start)
            .filter(|token| token.kind == Kind::Text && !token.long)
            .map(|token| token.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_the_public_api_reads_a_small_file() {
        let source = concat!(
            "<p>don't (</p>\n",
            "<?php\n",
            "$a = 'it\\'s'; // )\n",
            "f([1, g()], /* ) */ <<<X\n",
            ") X2\n",
            "X);\n",
            "?>\n",
            "<b>)</b>\n",
            "<?php h(\n",
        );
        let lexed = Lexed::new(source, 100);
        let tokens: Vec<_> = lexed
            .tokens
            .iter()
            .map(|token| (token.kind, token.text, token.line))
            .collect();
        assert_eq!(
            tokens,
            [
                (Kind::Word, "$a", 3),
                (Kind::Punct, "=", 3),
                (Kind::Text, "it\\'s", 3),
                (Kind::Punct, ";", 3),
                (Kind::Word, "f", 4),
                (Kind::Open, "(", 4),
                (Kind::Open, "[", 4),
                (Kind::Word, "1", 4),
                (Kind::Punct, ",", 4),
                (Kind::Word, "g", 4),
                (Kind::Open, "(", 4),
                (Kind::Close, ")", 4),
                (Kind::Close, "]", 4),
                (Kind::Punct, ",", 4),
                (Kind::Opaque, "", 4),
                (Kind::Close, ")", 6),
                (Kind::Punct, ";", 6),
                (Kind::Punct, ";", 7),
                (Kind::Word, "h", 9),
                (Kind::Open, "(", 9),
            ]
        );
        assert_eq!(
            lexed.tokens.get(2).map(|token| (token.start, token.column)),
            source.find("'it").map(|start| (start, 6))
        );
        assert_eq!(lexed.word(4), Some("f"));
        assert!(lexed.is(5, "("));
        assert!(!lexed.is(2, "it\\'s"));
        assert_eq!(lexed.literal(&(2..3)), Some("it\\'s"));
        assert_eq!(lexed.close(5), 15);
        assert_eq!(lexed.close(6), 12);
        assert_eq!(lexed.close(19), 20);
        assert_eq!(lexed.arguments(5), [6..13, 14..15]);
        assert_eq!(lexed.arguments(6), [7..8, 9..12]);
        assert_eq!(lexed.unpaired, Some(19));

        let lexed = Lexed::new("a\nbbbbb", 3);
        assert!(!lexed.long(0));
        assert!(lexed.long(1));
    }
}
