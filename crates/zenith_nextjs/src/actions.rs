//! Server actions: the exported `async` functions of a script whose file starts with the
//! `'use server'` directive. One pass over the lines; a function marked inside its own body is
//! not listed.

use std::path::{Path, PathBuf};

use crate::{ComponentBoundary, detect_component_boundary};

/// The directive is looked for in this much of a script before the rest is read.
pub(crate) const ACTION_HEAD_BYTES: u64 = 512;

/// Most actions listed per file.
/// ponytail: a file of actions holds a handful. Raise it if a generated one is cut off.
const MAX_ACTIONS_PER_FILE: usize = 500;

/// Longer lines are not looked at: a minified file is one huge line.
const MAX_LINE_BYTES: usize = 4 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerAction {
    pub name: String,
    pub file_path: PathBuf,
    pub line: usize,
}

/// What a line starts inside of.
#[derive(Clone, Copy, PartialEq)]
enum State {
    Code,
    Comment,
    Template,
}

#[cfg(test)]
pub(crate) fn server_actions(path: &Path, content: &str) -> Vec<ServerAction> {
    server_actions_cut(path, content).0
}

/// The server actions of a file, and whether it has more than are listed.
pub(crate) fn server_actions_cut(path: &Path, content: &str) -> (Vec<ServerAction>, bool) {
    if detect_component_boundary(content) != ComponentBoundary::ServerAction {
        return (Vec::new(), false);
    }
    let mut actions = Vec::new();
    let mut state = State::Code;
    for (index, line) in content.lines().enumerate() {
        if state == State::Code
            && line.len() <= MAX_LINE_BYTES
            && let Some(name) = exported_async(line)
        {
            if actions.len() == MAX_ACTIONS_PER_FILE {
                return (actions, true);
            }
            actions.push(ServerAction {
                name: name.to_string(),
                file_path: path.to_path_buf(),
                line: index + 1,
            });
        }
        state = state_after(state, line);
    }
    (actions, false)
}

/// The name in `export async function name` or `export const name = async`.
fn exported_async(line: &str) -> Option<&str> {
    let rest = keyword(line.trim_start(), "export")?;
    let rest = keyword(rest, "default").unwrap_or(rest);
    if let Some(rest) = keyword(rest, "async") {
        return identifier(keyword(rest, "function")?);
    }
    let rest = keyword(rest, "const").or_else(|| keyword(rest, "let"))?;
    let name = identifier(rest)?;
    let after = rest.strip_prefix(name)?.trim_start();
    let value = match after.strip_prefix('=') {
        Some(value) => value.trim_start(),
        // `name: Type = async`
        None if after.starts_with(':') => after.get(after.find("= async")? + 2..)?,
        None => return None,
    };
    keyword(value, "async")?;
    Some(name)
}

fn is_name_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_' || character == '$'
}

/// What follows `word`, when `text` starts with it as a whole word.
fn keyword<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(word)?;
    (!rest.starts_with(is_name_character)).then(|| rest.trim_start())
}

fn identifier(text: &str) -> Option<&str> {
    let end = text
        .find(|character| !is_name_character(character))
        .unwrap_or(text.len());
    let name = text.get(..end)?;
    let first = name.chars().next()?;
    (!first.is_numeric()).then_some(name)
}

/// Whether a `/` after `before` opens a regex literal, as where a value is expected. After a
/// name, a number or a closing bracket it divides.
fn regex_expected(before: &str) -> bool {
    let before = before.trim_end();
    before.is_empty()
        || before.ends_with(['(', ',', '=', ':', '[', '!', '&', '|', '?', '{', ';', '>'])
        || before.ends_with("return")
}

/// Moves `bytes`, just past the `/` that opens a regex literal, past the one that closes it.
/// `false` when the line ends first.
fn skip_regex(bytes: &mut impl Iterator<Item = (usize, u8)>) -> bool {
    let mut in_class = false;
    while let Some((_, byte)) = bytes.next() {
        match byte {
            b'\\' => {
                bytes.next();
            }
            b'[' => in_class = true,
            b']' => in_class = false,
            b'/' if !in_class => return true,
            _ => {}
        }
    }
    false
}

/// Follows comments and template strings over one line, so that what they hold is not read as
/// code. A quoted string and a regex literal end with their line.
fn state_after(mut state: State, line: &str) -> State {
    let mut bytes = line.bytes().enumerate().peekable();
    let mut quote = None;
    // Cleared by a `/` with no end, so that a line is walked at most twice.
    let mut look_for_regex = true;
    while let Some((at, byte)) = bytes.next() {
        match state {
            State::Comment => {
                if byte == b'*' && bytes.next_if(|&(_, next)| next == b'/').is_some() {
                    state = State::Code;
                }
            }
            State::Template => match byte {
                b'\\' => {
                    bytes.next();
                }
                b'`' => state = State::Code,
                _ => {}
            },
            State::Code if quote.is_some() => {
                if byte == b'\\' {
                    bytes.next();
                } else if quote == Some(byte) {
                    quote = None;
                }
            }
            State::Code => match byte {
                b'/' if bytes.peek().is_some_and(|&(_, next)| next == b'/') => break,
                b'/' if bytes.next_if(|&(_, next)| next == b'*').is_some() => {
                    state = State::Comment
                }
                b'/' if look_for_regex && regex_expected(line.get(..at).unwrap_or_default()) => {
                    let mut ahead = bytes.clone();
                    if skip_regex(&mut ahead) {
                        bytes = ahead;
                    } else {
                        look_for_regex = false;
                    }
                }
                b'`' => state = State::Template,
                b'\'' | b'"' => quote = Some(byte),
                _ => {}
            },
        }
    }
    state
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(content: &str) -> Vec<(String, usize)> {
        server_actions(Path::new("/p/actions/cart.ts"), content)
            .into_iter()
            .map(|action| (action.name, action.line))
            .collect()
    }

    fn named(actions: &[(&str, usize)]) -> Vec<(String, usize)> {
        actions
            .iter()
            .map(|(name, line)| (name.to_string(), *line))
            .collect()
    }

    #[test]
    fn test_the_exported_async_functions_of_a_use_server_file_are_listed() {
        let content = "'use server'\n\nimport { db } from '@/db';\n\n\n\n\nexport async function addToCart(id: string) {}\nexport const placeOrder = async (cart: Cart) => {};\nexport const typed: Action = async () => {};\nexport default async function checkout() {}\n";
        assert_eq!(
            found(content),
            named(&[
                ("addToCart", 8),
                ("placeOrder", 9),
                ("typed", 10),
                ("checkout", 11)
            ])
        );
    }

    #[test]
    fn test_what_is_no_action_is_not_listed() {
        let inside = "export async function save() {\n  'use server'\n}\n";
        assert!(found(inside).is_empty());

        let others = "'use server'\nexport function sync() {}\nexport const n = 1;\nexport const later = asyncThing;\nasync function hidden() {}\n// export async function commented() {}\n/*\nexport async function blocked() {}\n*/\nconst text = `\nexport async function quoted() {}\n`;\nconst slashes = '/*';\nexport async function real() {}\n";
        assert_eq!(found(others), named(&[("real", 14)]));
    }

    #[test]
    fn test_at_most_500_actions_per_file() {
        let content: String = std::iter::once("'use server'\n".to_string())
            .chain((0..600).map(|n| format!("export async function a{n}() {{}}\n")))
            .collect();
        assert_eq!(found(&content).len(), 500);
    }

    #[test]
    fn test_a_regex_literal_hides_nothing_after_it() {
        for line in [
            r#"const c = (p) => p.replace(/\/*$/, "");"#,
            r#"const t = (s) => s.replace(/`/g, "");"#,
            r#"const u = /[/`]/.test(s);"#,
            r#"const v = () => { return /\/*/; };"#,
        ] {
            let content = format!("'use server'\n{line}\nexport async function save() {{}}\n");
            assert_eq!(found(&content), named(&[("save", 3)]), "{line}");
        }
    }

    #[test]
    fn test_division_is_not_read_as_a_regex_literal() {
        for line in [
            "const h = a / b; /*",
            "const h = (a + 1) / 2; /*",
            "const h = list[0] / total; /*",
            "const h = i++ / 2; /*",
        ] {
            let content = format!(
                "'use server'\n{line}\nexport async function hidden() {{}}\n*/\nexport async function shown() {{}}\n"
            );
            assert_eq!(found(&content), named(&[("shown", 5)]), "{line}");
        }
    }
}
