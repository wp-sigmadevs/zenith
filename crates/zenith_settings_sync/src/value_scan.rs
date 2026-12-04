//! Value scan for secrets inside text (plan UI-56 T3, R0 R4).
//!
//! Name-only detection misses `["--api-key", "abc"]`, `https://u:p@host` and a pasted `ghp_…`,
//! so every synced file's strings (and comments) also go through this. A hit refuses the file.
use crate::secret_name::is_secret_name;

#[cfg(test)]
mod tests;

/// Token prefixes that count only at a word start (`skip-this` is not `sk-`).
const PREFIXES: [&str; 9] = [
    "sk-",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "github_pat_",
    "glpat-",
    "AKIA",
    "AIza",
];
const SECRET_FLAGS: [&str; 6] = [
    "--token",
    "--api-key",
    "--apikey",
    "--password",
    "--secret",
    "--key",
];

/// Flags after which the next argument is a header line.
const HEADER_FLAGS: [&str; 3] = ["--header", "--headers", "-h"];

/// `text` holds a token prefix, a URL password, or a URL query / fragment field with a secret
/// name. `text` is one string value (or a whole template), never a name.
pub fn text_has_secret(text: &str) -> bool {
    has_token_prefix(text) || has_url_password(text) || has_secret_url_field(text)
}

/// An argument list that carries a secret: a flag named like a secret before a value
/// (`--token abc`, `--github-token=abc`), a `NAME=value` element with a secret name (`-e` then
/// `API_KEY=x`), or a header flag followed by a secret header line.
pub fn args_have_secret(items: &[&str]) -> bool {
    items
        .iter()
        .enumerate()
        .any(|(ix, item)| arg_has_secret(item, items.get(ix + 1).copied()))
}

fn arg_has_secret(item: &str, next: Option<&str>) -> bool {
    if !item.starts_with('-') {
        return assignment_has_secret(item);
    }
    let (flag, inline) = match item.split_once('=') {
        Some((flag, value)) => (flag.to_ascii_lowercase(), Some(value)),
        None => (item.to_ascii_lowercase(), None),
    };
    let secret_flag =
        SECRET_FLAGS.contains(&flag.as_str()) || is_secret_name(flag.trim_start_matches('-'));
    let header_flag = HEADER_FLAGS.contains(&flag.as_str());
    match inline {
        Some(value) => {
            (secret_flag && !value.is_empty())
                || assignment_has_secret(value)
                || (header_flag && header_has_secret(value))
        }
        None => {
            (secret_flag && next.is_some()) || (header_flag && next.is_some_and(header_has_secret))
        }
    }
}

/// `NAME=value` with a non-empty value and a secret name, as an env var or `-e` argument.
fn assignment_has_secret(text: &str) -> bool {
    text.split_once('=').is_some_and(|(name, value)| {
        !value.is_empty()
            && !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
            && is_secret_name(name)
    })
}

/// `Name: value` where `Name` is a secret header name.
fn header_has_secret(text: &str) -> bool {
    text.split_once(':')
        .is_some_and(|(name, value)| !value.trim().is_empty() && is_secret_name(name.trim()))
}

/// A comment is scanned as text, and also for a secret-looking name being assigned
/// (`"api_key": …`, `token = …`), which the JSON re-scan cannot see.
pub fn comment_has_secret(text: &str) -> bool {
    if text_has_secret(text) {
        return true;
    }
    let is_name_char = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
    let chars: Vec<char> = text.chars().collect();
    let mut ix = 0;
    while ix < chars.len() {
        if !chars.get(ix).copied().is_some_and(is_name_char) {
            ix += 1;
            continue;
        }
        let start = ix;
        while chars.get(ix).copied().is_some_and(is_name_char) {
            ix += 1;
        }
        let name: String = chars.get(start..ix).unwrap_or_default().iter().collect();
        let mut after = ix;
        while chars
            .get(after)
            .is_some_and(|c| c.is_whitespace() || matches!(c, '"' | '\''))
        {
            after += 1;
        }
        if matches!(chars.get(after), Some(':' | '=')) && is_secret_name(&name) {
            return true;
        }
    }
    false
}

fn at_word_start(text: &str, ix: usize) -> bool {
    text.get(..ix)
        .and_then(|before| before.chars().next_back())
        .is_none_or(|c| !c.is_alphanumeric())
}

fn has_token_prefix(text: &str) -> bool {
    let simple = PREFIXES.iter().chain(&["-----BEGIN"]).any(|prefix| {
        text.match_indices(prefix)
            .any(|(ix, _)| at_word_start(text, ix))
    });
    simple
        || text.match_indices("xox").any(|(ix, _)| {
            at_word_start(text, ix)
                && text.get(ix + 3..).is_some_and(|rest| {
                    let mut chars = rest.chars();
                    matches!(chars.next(), Some('a' | 'b' | 'p' | 'r' | 's'))
                        && chars.next() == Some('-')
                })
        })
}

fn is_url_boundary(c: char) -> bool {
    c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '`')
}

/// `://user:pass@host`: a user name with no password (`ssh://git@host`) is not a secret.
fn has_url_password(text: &str) -> bool {
    text.match_indices("://").any(|(ix, _)| {
        let rest = text.get(ix + 3..).unwrap_or_default();
        let authority = rest
            .split(|c: char| is_url_boundary(c) || matches!(c, '/' | '?' | '#'))
            .next()
            .unwrap_or_default();
        authority
            .rsplit_once('@')
            .and_then(|(userinfo, _)| userinfo.split_once(':'))
            .is_some_and(|(_, password)| !password.is_empty())
    })
}

/// `?name=value` and `#name=value` in a URL where `name` is a secret name.
fn has_secret_url_field(text: &str) -> bool {
    text.split(is_url_boundary)
        .filter(|chunk| chunk.contains("://"))
        .any(|chunk| {
            chunk
                .split(['?', '#'])
                .skip(1)
                .flat_map(|part| part.split(['&', ';']))
                .any(|pair| {
                    pair.split_once('=')
                        .is_some_and(|(name, value)| !value.is_empty() && is_secret_name(name))
                })
        })
}
