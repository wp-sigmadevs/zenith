//! Reads route files. Their text is untrusted: one pass over the tokens with a stack of open
//! groups. What cannot be read is left out, never shown with a wrong address or name. A name that
//! can be read while its address cannot is handed back apart, for completion only.

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::{MAX_ROUTE_FIELD_BYTES, MAX_ROUTE_LINE_BYTES, MAX_ROUTES_PER_FILE, RouteDefinition};

/// Routes under more groups than this are left out.
const MAX_GROUP_DEPTH: usize = 64;

/// The action of a route that answers with a closure.
const CLOSURE: &str = "Closure";

const VERBS: [&str; 7] = ["get", "post", "put", "patch", "delete", "any", "match"];

/// Calls before a verb, `group` or `resource` that change neither address nor name.
const NEUTRAL: [&str; 19] = [
    "middleware",
    "withoutMiddleware",
    "domain",
    "namespace",
    "where",
    "whereNumber",
    "whereAlpha",
    "whereAlphaNumeric",
    "whereUuid",
    "whereUlid",
    "whereIn",
    "scopeBindings",
    "withoutScopedBindings",
    "missing",
    "can",
    "block",
    "withTrashed",
    "defaults",
    "metadata",
];

/// Calls after `resource` or `singleton` that change neither address nor name. Any other call
/// but `only`, `except`, a one-string `names` and a singleton's `creatable` and `destroyable`
/// leaves it out.
const RESOURCE_NEUTRAL: [&str; 14] = [
    "middleware",
    "middlewareFor",
    "withoutMiddleware",
    "withoutMiddlewareFor",
    "where",
    "whereNumber",
    "whereAlpha",
    "whereAlphaNumeric",
    "whereUuid",
    "scoped",
    "withTrashed",
    "missing",
    "can",
    "metadata",
];

/// Action, method, whether the address takes the resource's parameter, and what follows it.
const RESOURCE: [(&str, &str, bool, &str); 7] = [
    ("index", "GET", false, ""),
    ("create", "GET", false, "create"),
    ("store", "POST", false, ""),
    ("show", "GET", true, ""),
    ("edit", "GET", true, "edit"),
    ("update", "PUT", true, ""),
    ("destroy", "DELETE", true, ""),
];

/// The same for a singleton, in the order Laravel adds them: one thing, so no parameter.
const SINGLETON: [(&str, &str, bool, &str); 6] = [
    ("show", "GET", false, ""),
    ("edit", "GET", false, "edit"),
    ("update", "PUT", false, ""),
    ("create", "GET", false, "create"),
    ("store", "POST", false, ""),
    ("destroy", "DELETE", false, ""),
];

/// The controllers Laravel gives `Route::view` and the redirects.
const VIEW_CONTROLLER: &str = r"Illuminate\Routing\ViewController";
const REDIRECT_CONTROLLER: &str = r"Illuminate\Routing\RedirectController";

/// Calls of `Route` that Laravel's attribute chain does not have.
const UNCHAINED: [&str; 3] = ["view", "redirect", "permanentRedirect"];

/// One route of a route file, named or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteEntry {
    pub name: Option<String>,
    pub method: String,
    pub uri: String,
    pub action: Option<String>,
    pub file_path: PathBuf,
    pub line: usize,
    pub column: usize,
    /// A resource's update route answers PATCH as well as the PUT it is listed under.
    pub also_patch: bool,
}

/// The routes that have a name. A closure's action stays empty here, as the panel shows it.
pub(crate) fn named_routes(routes: &[RouteEntry]) -> Vec<RouteDefinition> {
    routes
        .iter()
        .filter_map(|route| {
            Some(RouteDefinition {
                name: route.name.clone()?,
                method: route.method.clone(),
                uri: route.uri.clone(),
                action: route.action.clone().filter(|action| action != CLOSURE),
                file_path: route.file_path.clone(),
                line: route.line,
                column: route.column,
            })
        })
        .collect()
}

// Run at each scan, so a test can tell whether the index is locked then.
#[cfg(test)]
thread_local! {
    pub(crate) static ON_SCAN: std::cell::RefCell<Option<Box<dyn Fn()>>> = Default::default();
}

/// Every route of one file, in the order written, at most [`MAX_ROUTES_PER_FILE`]. `api_prefix`
/// is what the application puts in front of the whole file, empty for nothing.
pub(crate) fn scan_routes(file_path: &Path, content: &str, api_prefix: &str) -> Vec<RouteEntry> {
    scan_file(file_path, content, Some(api_prefix)).routes
}

/// What one route file holds.
pub(crate) struct Scan {
    pub(crate) routes: Vec<RouteEntry>,
    /// Names of routes whose address cannot be worked out. Never listed as routes.
    pub(crate) unplaced_names: Vec<String>,
    /// How many routes have such an address, named or not.
    pub(crate) unplaced: usize,
    /// The file's brackets do not pair, as while it is being typed. Only what stands before the
    /// break is read then.
    pub(crate) unpaired: bool,
    /// At least one route past [`MAX_ROUTES_PER_FILE`] was left out.
    pub(crate) cut: bool,
}

/// Reads a file the application puts `api_prefix` in front of: empty for nothing, `None` when it
/// cannot be read, so that no route of the file has a known address.
pub(crate) fn scan_file(file_path: &Path, content: &str, api_prefix: Option<&str>) -> Scan {
    #[cfg(test)]
    ON_SCAN.with_borrow(|probe| {
        if let Some(probe) = probe {
            probe();
        }
    });
    let mut scanner = Scanner::new(file_path, content);
    if let Some(cut) = scanner.unpaired {
        scanner.tokens.truncate(cut);
    }
    scanner.walk(Group {
        prefix: api_prefix.unwrap_or_default().to_string(),
        unplaced: api_prefix.is_none(),
        ..Group::default()
    });
    Scan {
        routes: scanner.routes,
        unplaced_names: scanner.unplaced_names,
        unplaced: scanner.unplaced,
        unpaired: scanner.unpaired.is_some(),
        cut: scanner.cut,
    }
}

/// What `bootstrap/app.php` puts in front of `routes/api.php`: empty for nothing, `None` when it
/// cannot be read.
pub(crate) fn api_prefix(bootstrap: &str) -> Option<String> {
    let scanner = Scanner::new(Path::new(""), bootstrap);
    let Some(call) = (0..scanner.tokens.len())
        .find(|&at| scanner.is(at, "withRouting") && scanner.is(at + 1, "("))
    else {
        return Some(String::new());
    };
    let (mut loads_api, mut written) = (false, None);
    for argument in scanner.arguments(call + 1) {
        if !scanner.is(argument.start + 1, ":") {
            continue;
        }
        let value = argument.start + 2..argument.end;
        if scanner.is(argument.start, "api") {
            loads_api = value.clone().any(|at| {
                scanner.tokens.get(at).is_some_and(|token| {
                    token.kind == Kind::Text && token.text.ends_with("routes/api.php")
                })
            });
        } else if scanner.is(argument.start, "apiPrefix") {
            written = Some(scanner.literal(&value));
        }
    }
    if !loads_api {
        return Some(String::new());
    }
    match written {
        None => Some("api".to_string()),
        Some(value) => value
            .filter(|value| value.len() <= MAX_ROUTE_FIELD_BYTES)
            .map(|value| value.trim_matches('/').to_string()),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Word,
    /// A quoted string with nothing put into it; `text` is what stands between the quotes.
    Text,
    /// A string that cannot be read: interpolated, heredoc, backtick or left open.
    Opaque,
    Open,
    Close,
    Punct,
}

#[derive(Clone, Copy)]
struct Token<'a> {
    kind: Kind,
    text: &'a str,
    start: usize,
    line: usize,
    column: usize,
    /// On a line over [`MAX_ROUTE_LINE_BYTES`].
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
/// open tag is all PHP.
fn lex(source: &str) -> Vec<Token<'_>> {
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
            .is_some_and(|text| text.trim_end_matches('\r').len() > MAX_ROUTE_LINE_BYTES)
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
    tokens
}

/// What the groups around a route give it.
#[derive(Clone, Default)]
struct Group {
    /// Without surrounding slashes.
    prefix: String,
    name: String,
    controller: Option<String>,
    /// A prefix cannot be read, so the address of a route under it is not known.
    unplaced: bool,
}

/// What one group, or the calls before a verb, set.
#[derive(Default)]
struct Attributes {
    prefix: Option<String>,
    name: Option<String>,
    controller: Option<String>,
    /// A prefix is set that cannot be read.
    unplaced: bool,
}

impl Group {
    fn with(&self, attributes: Attributes) -> Option<Group> {
        let mut group = self.clone();
        group.unplaced |= attributes.unplaced;
        if let Some(prefix) = attributes.prefix {
            group.prefix = join(&[&group.prefix, &prefix]);
        }
        if let Some(name) = attributes.name {
            group.name.push_str(&name);
        }
        if attributes.controller.is_some() {
            group.controller = attributes.controller;
        }
        (group.prefix.len() <= MAX_ROUTE_FIELD_BYTES && group.name.len() <= MAX_ROUTE_FIELD_BYTES)
            .then_some(group)
    }
}

/// The parts of an address with single slashes between them and none around.
fn join(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|part| part.trim_matches('/'))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

/// The parameter a resource's address takes for `segment`.
/// ponytail: English endings only, so `movies` or `people` come out wrong; `route:list` is the
/// way to the real names.
fn wildcard(segment: &str) -> String {
    let stem = |cut: usize| {
        segment
            .get(..segment.len().saturating_sub(cut))
            .unwrap_or(segment)
    };
    let singular = if segment.ends_with("ies") {
        format!("{}y", stem(3))
    } else if ["sses", "shes", "ches", "xes", "zes"]
        .iter()
        .any(|ending| segment.ends_with(ending))
    {
        stem(2).to_string()
    } else if segment.ends_with("ss") || !segment.ends_with('s') {
        segment.to_string()
    } else {
        stem(1).to_string()
    };
    singular.replace('-', "_")
}

struct Scanner<'a> {
    source: &'a str,
    file_path: &'a Path,
    tokens: Vec<Token<'a>>,
    /// For each opening bracket, its closing one; the token count when it is never closed.
    matching: Vec<usize>,
    /// Set when the brackets do not pair: the outermost one still open at the first that does
    /// not fit (or is never closed), the first token where none is open. From there on, which
    /// routes a group covers cannot be told.
    unpaired: Option<usize>,
    /// Scopes waiting for the walk to reach their opening bracket. `None` cannot be read.
    pending: HashMap<usize, Option<Rc<Group>>>,
    routes: Vec<RouteEntry>,
    unplaced_names: Vec<String>,
    unplaced: usize,
    /// A route was left out for the per-file ceiling; the rest of the file is not read.
    cut: bool,
}

impl<'a> Scanner<'a> {
    fn new(file_path: &'a Path, source: &'a str) -> Self {
        let tokens = lex(source);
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
            unpaired,
            source,
            file_path,
            tokens,
            matching,
            pending: HashMap::new(),
            routes: Vec::new(),
            unplaced_names: Vec::new(),
            unplaced: 0,
            cut: false,
        }
    }

    /// How much of the per-file ceiling is used.
    fn kept(&self) -> usize {
        self.routes.len() + self.unplaced
    }

    fn is(&self, at: usize, text: &str) -> bool {
        self.tokens.get(at).is_some_and(|token| {
            !matches!(token.kind, Kind::Text | Kind::Opaque) && token.text == text
        })
    }

    fn word(&self, at: usize) -> Option<&'a str> {
        self.tokens
            .get(at)
            .filter(|token| token.kind == Kind::Word)
            .map(|token| token.text)
    }

    fn long(&self, at: usize) -> bool {
        self.tokens.get(at).is_some_and(|token| token.long)
    }

    fn close(&self, open: usize) -> usize {
        self.matching
            .get(open)
            .copied()
            .unwrap_or(self.tokens.len())
    }

    /// The token ranges between the commas of the bracket at `open`. Nested brackets are jumped.
    fn arguments(&self, open: usize) -> Vec<Range<usize>> {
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
    fn literal(&self, range: &Range<usize>) -> Option<&'a str> {
        if range.len() != 1 {
            return None;
        }
        self.tokens
            .get(range.start)
            .filter(|token| token.kind == Kind::Text && !token.long)
            .map(|token| token.text)
    }

    /// `Name::class` as `Name`.
    fn class(&self, range: &Range<usize>) -> Option<&'a str> {
        let at = range.start;
        (range.len() == 3 && self.is(at + 1, "::") && self.is(at + 2, "class"))
            .then(|| self.word(at))
            .flatten()
            .map(|name| name.trim_start_matches('\\'))
    }

    fn value(&self, range: &Range<usize>) -> Option<&'a str> {
        self.class(range)
            .or_else(|| self.literal(range))
            .filter(|value| value.len() <= MAX_ROUTE_FIELD_BYTES)
    }

    /// The calls of the chain at `Route`, each with its `(`, and the token after the last one.
    fn chain(&self, start: usize) -> (Vec<(&'a str, usize)>, usize) {
        let mut calls = Vec::new();
        let mut at = start + 1;
        loop {
            let linked = if calls.is_empty() {
                self.is(at, "::")
            } else {
                self.is(at, "->") || self.is(at, "?->")
            };
            let Some(name) = self.word(at + 1) else {
                break;
            };
            if !linked || !self.is(at + 2, "(") {
                break;
            }
            calls.push((name, at + 2));
            at = self.close(at + 2) + 1;
        }
        (calls, at)
    }

    /// Whether a function written right after `before` is kept for later: assigned, a value or
    /// element of a list, or a branch of a choice. `open` holds the brackets around it.
    fn keeps(&self, before: usize, open: &[usize]) -> bool {
        if ["=", "=>", "?"].iter().any(|text| self.is(before, text)) {
            return true;
        }
        if self.is(before, ":") {
            // `name:` right after `(` or `,` is a named argument, not the second branch.
            let named_argument = before >= 2
                && self.word(before - 1).is_some()
                && (self.is(before - 2, "(") || self.is(before - 2, ","));
            return !named_argument;
        }
        let Some((&list, around)) = open.split_last() else {
            return false;
        };
        let is_list = self.is(list, "[") || list > 0 && self.is(list - 1, "array");
        // `group` takes a list of the functions that hold its routes.
        let for_group = around
            .last()
            .is_some_and(|&call| call > 0 && self.is(call - 1, "group"));
        is_list && !for_group && (before == list || self.is(before, ","))
    }

    fn walk(&mut self, root: Group) {
        let root = Rc::new(root);
        // Where each open scope ends, and what it gives the routes inside.
        let mut scopes: Vec<(usize, Option<Rc<Group>>)> = Vec::new();
        // Routes before this token sit under more groups than are kept.
        let mut too_deep = 0usize;
        // The brackets around the token; their number is its depth.
        let mut open: Vec<usize> = Vec::new();
        // The depth of a kept or named `function` whose body has not opened yet.
        let mut closure_at = None;
        // The depth of a kept `fn`, up to where its expression ends.
        let mut arrow_at = None;
        for at in 0..self.tokens.len() {
            while scopes.last().is_some_and(|(end, _)| *end <= at) {
                scopes.pop();
            }
            if self.cut {
                break;
            }
            let Some(token) = self.tokens.get(at).copied() else {
                break;
            };
            match token.kind {
                Kind::Open => {
                    let scope = match self.pending.remove(&at) {
                        Some(group) => Some(group),
                        None => {
                            // A `group` on something else than a `Route::` chain, or routes
                            // kept in a variable: what is put in front of them is not known.
                            let other_group = token.text == "("
                                && at >= 2
                                && self.is(at - 1, "group")
                                && (self.is(at - 2, "->") || self.is(at - 2, "::"));
                            let closure = token.text == "{" && closure_at == Some(open.len());
                            if closure {
                                closure_at = None;
                            }
                            (other_group || closure).then_some(None)
                        }
                    };
                    if let Some(group) = scope {
                        let end = self.close(at);
                        if scopes.len() >= MAX_GROUP_DEPTH {
                            too_deep = too_deep.max(end);
                        } else {
                            scopes.push((end, group));
                        }
                    }
                    open.push(at);
                }
                Kind::Close => {
                    open.pop();
                    arrow_at = arrow_at.filter(|&arrow| arrow <= open.len());
                }
                Kind::Punct if matches!(token.text, ";" | ",") => {
                    arrow_at = arrow_at.filter(|&arrow| arrow != open.len());
                    if token.text == ";" && closure_at == Some(open.len()) {
                        closure_at = None;
                    }
                }
                Kind::Word
                    if token.text.rsplit('\\').next() == Some("Route") && self.is(at + 1, "::") =>
                {
                    let group = if at < too_deep || arrow_at.is_some() {
                        None
                    } else {
                        match scopes.last() {
                            Some((_, group)) => group.clone(),
                            None => Some(Rc::clone(&root)),
                        }
                    };
                    self.statement(at, group);
                }
                Kind::Word if matches!(token.text, "function" | "fn") => {
                    let back = if at >= 1 && self.is(at - 1, "static") {
                        2
                    } else {
                        1
                    };
                    let kept = at
                        .checked_sub(back)
                        .is_some_and(|before| self.keeps(before, &open));
                    let named = self.word(at + 1).is_some()
                        || self.is(at + 1, "&") && self.word(at + 2).is_some();
                    if token.text == "fn" {
                        if kept {
                            arrow_at.get_or_insert(open.len());
                        }
                    } else if kept || named {
                        closure_at = Some(open.len());
                    }
                }
                _ => {}
            }
        }
    }

    /// Reads the chain at `Route`: a route, a resource, a group, or a call that is none of them.
    fn statement(&mut self, start: usize, group: Option<Rc<Group>>) {
        let (calls, after) = self.chain(start);
        let terminal = calls.iter().position(|(name, _)| {
            matches!(
                *name,
                "group" | "resource" | "apiResource" | "singleton" | "apiSingleton"
            ) || VERBS.contains(name)
                || UNCHAINED.contains(name)
        });
        let mut attributes = Some(Attributes::default());
        for &(name, open) in calls.iter().take(terminal.unwrap_or(calls.len())) {
            if !matches!(name, "prefix" | "name" | "as" | "controller") && !NEUTRAL.contains(&name)
            {
                // Routes handed to a call that is not known are not known either.
                self.pending.insert(open, None);
                return;
            }
            attributes = attributes.and_then(|mut attributes| {
                self.attribute(&mut attributes, name, open)?;
                Some(attributes)
            });
        }
        let Some(terminal) = terminal else {
            return;
        };
        let Some(&(name, open)) = calls.get(terminal) else {
            return;
        };
        if name == "group" {
            // `Route::group([...], …)` sets its attributes in the array, a chain before it.
            let attributes = if terminal == 0 {
                self.arguments(open)
                    .first()
                    .and_then(|first| self.group_array(first))
            } else {
                attributes
            };
            let inner = group
                .zip(attributes)
                .and_then(|(group, attributes)| group.with(attributes))
                .map(Rc::new);
            for &(name, open) in calls.iter().skip(terminal) {
                if name == "group" {
                    self.pending.insert(open, inner.clone());
                }
            }
            return;
        }
        let ended = [";", ")", "]", ",", "?"]
            .iter()
            .any(|end| self.is(after, end));
        let long = self.long(start)
            || self.long(after)
            || calls.iter().any(|&(_, open)| {
                self.long(open.saturating_sub(1)) || self.long(open) || self.long(self.close(open))
            });
        let (Some(group), Some(attributes)) = (group, attributes) else {
            return;
        };
        if !ended || long {
            return;
        }
        if VERBS.contains(&name) {
            self.verb(start, &calls, terminal, &group, attributes);
        } else if UNCHAINED.contains(&name) {
            // Chained, the line throws in Laravel, so it gives no route.
            if terminal == 0 {
                self.verb(start, &calls, terminal, &group, attributes);
            }
        } else if attributes.prefix.is_none()
            && !attributes.unplaced
            && attributes.name.is_none()
            && attributes.controller.is_none()
        {
            // Laravel hands a chain's prefix or name to a resource as an option, with results
            // of its own, so such a resource is left out.
            self.resource(start, &calls, terminal, &group);
        }
    }

    fn attribute(&self, attributes: &mut Attributes, name: &str, open: usize) -> Option<()> {
        let arguments = self.arguments(open);
        match name {
            "prefix" => match self.literal(arguments.first()?) {
                Some(prefix) => attributes.prefix = Some(prefix.to_string()),
                None => attributes.unplaced = true,
            },
            "name" | "as" => attributes.name = Some(self.literal(arguments.first()?)?.to_string()),
            "controller" => {
                attributes.controller = Some(self.value(arguments.first()?)?.to_string())
            }
            _ => {}
        }
        Some(())
    }

    /// The attributes of `['prefix' => …, 'as' => …]`; `None` if any of it cannot be read.
    fn group_array(&self, range: &Range<usize>) -> Option<Attributes> {
        let open = if self.is(range.start, "[") {
            range.start
        } else if self.is(range.start, "array") && self.is(range.start + 1, "(") {
            range.start + 1
        } else {
            return None;
        };
        if self.close(open) + 1 != range.end {
            return None;
        }
        let mut attributes = Attributes::default();
        for entry in self.arguments(open) {
            let key = self.literal(&(entry.start..entry.start + 1))?;
            if !self.is(entry.start + 1, "=>") {
                return None;
            }
            let value = entry.start + 2..entry.end;
            match key {
                "prefix" => match self.literal(&value) {
                    Some(prefix) => attributes.prefix = Some(prefix.to_string()),
                    None => attributes.unplaced = true,
                },
                "as" => attributes.name = Some(self.literal(&value)?.to_string()),
                "controller" => attributes.controller = Some(self.value(&value)?.to_string()),
                _ => {}
            }
        }
        Some(attributes)
    }

    /// The action of a route; the outer `None` leaves the route out.
    fn action(&self, range: &Range<usize>, controller: Option<&str>) -> Option<Option<String>> {
        let first = range.start;
        if let Some(text) = self.literal(range) {
            return Some(Some(match controller {
                Some(controller) if !text.contains(['@', '\\']) => format!("{controller}@{text}"),
                _ => text.to_string(),
            }));
        }
        if let Some(class) = self.class(range) {
            return Some(Some(class.to_string()));
        }
        if ["function", "fn", "static"]
            .iter()
            .any(|word| self.is(first, word))
        {
            return Some(Some(CLOSURE.to_string()));
        }
        let open = if self.is(first, "[") {
            first
        } else if self.is(first, "array") && self.is(first + 1, "(") {
            first + 1
        } else {
            return Some(None);
        };
        // `['as' => …]` names the route in a way that is not read here.
        if self
            .arguments(open)
            .iter()
            .any(|entry| self.is(entry.start + 1, "=>"))
        {
            return None;
        }
        if !self.is(open, "[") {
            return Some(None);
        }
        let start = self.tokens.get(open)?.start;
        let end = self.tokens.get(self.close(open))?.start + 1;
        // Arrays can hold arrays, so joining one of any length costs that again at every level.
        let array = self
            .source
            .get(start..end)
            .filter(|array| array.len() <= MAX_ROUTE_LINE_BYTES)?;
        let lines: Vec<&str> = array.lines().map(str::trim).collect();
        Some(Some(lines.join(" ")))
    }

    fn verb(
        &mut self,
        start: usize,
        calls: &[(&str, usize)],
        terminal: usize,
        group: &Group,
        attributes: Attributes,
    ) -> Option<()> {
        let &(verb, open) = calls.get(terminal)?;
        let arguments = self.arguments(open);
        // The view or the destination is required.
        if UNCHAINED.contains(&verb) && arguments.len() < 2 {
            return None;
        }
        // `match` takes its list of verbs before the address.
        let uri_at = usize::from(verb == "match");
        let uri = self.literal(arguments.get(uri_at)?);
        let mut unplaced = group.unplaced || attributes.unplaced;
        // A view's or a redirect's second argument is no action, and Laravel adds GET with
        // HEAD for the one and every method for the other.
        let (method, action) = match verb {
            "view" => ("GET".to_string(), Some(VIEW_CONTROLLER.to_string())),
            "redirect" | "permanentRedirect" => {
                ("ANY".to_string(), Some(REDIRECT_CONTROLLER.to_string()))
            }
            _ => {
                let action = match arguments.get(uri_at + 1) {
                    Some(argument) => self.action(argument, group.controller.as_deref())?,
                    None => None,
                };
                (verb.to_uppercase(), action)
            }
        };
        let mut names = String::new();
        let mut prefixes: Vec<&str> = Vec::new();
        for &(call, open) in calls.iter().skip(terminal + 1) {
            match call {
                "name" => names.push_str(self.literal(self.arguments(open).first()?)?),
                "prefix" => match self.literal(self.arguments(open).first()?) {
                    Some(prefix) => prefixes.push(prefix),
                    None => unplaced = true,
                },
                "setUri" => unplaced = true,
                "uses" => return None,
                _ => {}
            }
        }
        // A chain name ending in a dot is a prefix waiting for the rest, not a name.
        let named = !names.is_empty()
            || attributes
                .name
                .as_deref()
                .is_some_and(|name| !name.ends_with('.'));
        let name = named.then(|| {
            let chain = attributes.name.as_deref().unwrap_or("");
            format!("{}{chain}{names}", group.name)
        });
        // Laravel puts a route's own prefix in front of its groups' prefixes.
        prefixes.reverse();
        prefixes.extend(attributes.prefix.as_deref());
        prefixes.push(&group.prefix);
        let prefix = join(&prefixes);
        let uri = uri.filter(|_| !unplaced).map(|uri| {
            if prefix.is_empty() {
                uri.to_string()
            } else {
                format!("/{}", join(&[&prefix, uri]))
            }
        });
        self.push(start, name, method, uri, action, false);
        Some(())
    }

    /// The strings of `only` or `except`, given as a list or one by one.
    fn strings(&self, open: usize) -> Option<Vec<&'a str>> {
        let mut arguments = self.arguments(open);
        let list = arguments
            .first()
            .map(|first| first.start)
            .filter(|&first| arguments.len() == 1 && self.is(first, "["));
        if let Some(list) = list {
            arguments = self.arguments(list);
        }
        arguments
            .iter()
            .map(|argument| self.literal(argument))
            .collect()
    }

    fn resource(
        &mut self,
        start: usize,
        calls: &[(&str, usize)],
        terminal: usize,
        group: &Group,
    ) -> Option<()> {
        let &(kind, open) = calls.get(terminal)?;
        let arguments = self.arguments(open);
        // A third argument is an array of options, which is not read.
        let [name, controller] = arguments.as_slice() else {
            return None;
        };
        let name = self.literal(name)?;
        let controller = self.value(controller)?;
        let singleton = matches!(kind, "singleton" | "apiSingleton");
        let mut only = match kind {
            "apiResource" => Some(vec!["index", "store", "show", "update", "destroy"]),
            "apiSingleton" => Some(vec!["store", "show", "update", "destroy"]),
            _ => None,
        };
        let mut except = Vec::new();
        let (mut creatable, mut destroyable) = (false, false);
        let mut base = None;
        let mut unplaced = group.unplaced;
        for &(call, open) in calls.iter().skip(terminal + 1) {
            match call {
                "only" => only = Some(self.strings(open)?),
                "except" => except = self.strings(open)?,
                "names" => base = Some(self.literal(self.arguments(open).first()?)?),
                // They rename what the address takes, not the routes.
                "parameters" | "parameter" => unplaced = true,
                "creatable" if singleton => creatable = true,
                "destroyable" if singleton => destroyable = true,
                // A resource's only: a singleton has no such method.
                "scoped" | "withTrashed" | "missing" | "can" | "metadata" if singleton => {
                    return None;
                }
                call if RESOURCE_NEUTRAL.contains(&call) => {}
                _ => return None,
            }
        }
        // `admin/photos` is the resource `photos` under `admin`.
        let (slash, resource) = name.rsplit_once('/').unwrap_or(("", name));
        let segments: Vec<&str> = resource.split('.').collect();
        if segments.iter().any(|segment| segment.is_empty()) {
            return None;
        }
        let (last, parents) = segments.split_last()?;
        let own = wildcard(last);
        let mut path: Vec<String> = parents
            .iter()
            .map(|parent| {
                // Laravel cuts a singleton's own parameter out of its address, from a parent
                // of the same one too.
                let outer = wildcard(parent);
                if singleton && outer == own {
                    parent.to_string()
                } else {
                    format!("{parent}/{{{outer}}}")
                }
            })
            .collect();
        path.push(last.to_string());
        let path = join(&[&group.prefix, slash, &path.join("/")]);
        let parameter = format!("{{{own}}}");
        let base = base.unwrap_or(resource);
        let actions: &[_] = if singleton { &SINGLETON } else { &RESOURCE };
        for &(action, method, member, suffix) in actions {
            let added = match action {
                "create" | "store" => creatable,
                "destroy" => creatable || destroyable,
                _ => true,
            };
            if singleton && !added {
                continue;
            }
            if only.as_ref().is_some_and(|only| !only.contains(&action)) || except.contains(&action)
            {
                continue;
            }
            let parameter = if member { parameter.as_str() } else { "" };
            let uri = (!unplaced).then(|| format!("/{}", join(&[&path, parameter, suffix])));
            let own = format!("{base}.{action}");
            let name = format!("{}{}", group.name, own.trim_matches('.'));
            self.push(
                start,
                Some(name),
                method.to_string(),
                uri,
                Some(format!("{controller}@{action}")),
                action == "update",
            );
        }
        Some(())
    }

    fn push(
        &mut self,
        start: usize,
        name: Option<String>,
        method: String,
        uri: Option<String>,
        action: Option<String>,
        also_patch: bool,
    ) {
        let refused = |text: &str| text.len() > MAX_ROUTE_FIELD_BYTES || text.contains('\n');
        if name.as_deref().is_some_and(refused)
            || action.as_deref().is_some_and(refused)
            || uri.as_deref().is_some_and(refused)
        {
            return;
        }
        if self.kept() >= MAX_ROUTES_PER_FILE {
            self.cut = true;
            return;
        }
        let name = name.filter(|name| !name.is_empty());
        let Some(uri) = uri else {
            self.unplaced += 1;
            self.unplaced_names.extend(name);
            return;
        };
        let Some(token) = self.tokens.get(start) else {
            return;
        };
        self.routes.push(RouteEntry {
            name,
            method,
            uri,
            action,
            file_path: self.file_path.to_path_buf(),
            line: token.line,
            column: token.column,
            also_patch,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(source: &str) -> Vec<RouteEntry> {
        scan_routes(Path::new("routes/web.php"), source, "")
    }

    /// Method, address, name and action of each route; `-` where there is none.
    fn rows(source: &str) -> Vec<String> {
        scan(source)
            .into_iter()
            .map(|route| {
                format!(
                    "{} {} {} {}",
                    route.method,
                    route.uri,
                    route.name.as_deref().unwrap_or("-"),
                    route.action.as_deref().unwrap_or("-"),
                )
            })
            .collect()
    }

    #[test]
    fn test_a_resource_is_seven_routes_on_its_line() {
        let source = "<?php\n\n\n\nRoute::resource('orders', OrderController::class);\n";
        assert_eq!(
            rows(source),
            [
                "GET /orders orders.index OrderController@index",
                "GET /orders/create orders.create OrderController@create",
                "POST /orders orders.store OrderController@store",
                "GET /orders/{order} orders.show OrderController@show",
                "GET /orders/{order}/edit orders.edit OrderController@edit",
                "PUT /orders/{order} orders.update OrderController@update",
                "DELETE /orders/{order} orders.destroy OrderController@destroy",
            ]
        );
        let routes = scan(source);
        assert!(routes.iter().all(|route| route.line == 5));
        let patched: Vec<bool> = routes.iter().map(|route| route.also_patch).collect();
        assert_eq!(patched, [false, false, false, false, false, true, false]);
    }

    #[test]
    fn test_an_api_resource_has_no_forms() {
        assert_eq!(
            rows("Route::apiResource('orders', OrderController::class);"),
            [
                "GET /orders orders.index OrderController@index",
                "POST /orders orders.store OrderController@store",
                "GET /orders/{order} orders.show OrderController@show",
                "PUT /orders/{order} orders.update OrderController@update",
                "DELETE /orders/{order} orders.destroy OrderController@destroy",
            ]
        );
    }

    fn names(source: &str) -> Vec<String> {
        scan(source)
            .into_iter()
            .filter_map(|route| route.name)
            .collect()
    }

    #[test]
    fn test_only_and_except_pick_the_routes_of_a_resource() {
        assert_eq!(
            names("Route::resource('orders', C::class)->only(['index','show']);"),
            ["orders.index", "orders.show"]
        );
        assert_eq!(
            names("Route::resource('orders', C::class)->except('destroy');"),
            [
                "orders.index",
                "orders.create",
                "orders.store",
                "orders.show",
                "orders.edit",
                "orders.update",
            ]
        );
        assert!(names("Route::resource('orders', C::class)->only($actions);").is_empty());
    }

    fn show_of(source: &str) -> (String, String) {
        scan(source)
            .into_iter()
            .find(|route| route.action.as_deref() == Some("C@show"))
            .map(|route| (route.uri, route.name.unwrap_or_default()))
            .unwrap_or_default()
    }

    #[test]
    fn test_resource_names_give_the_parameters() {
        for (resource, uri) in [
            ("photos.comments", "/photos/{photo}/comments/{comment}"),
            ("categories", "/categories/{category}"),
            ("classes", "/classes/{class}"),
            ("dishes", "/dishes/{dish}"),
            ("boxes", "/boxes/{box}"),
            ("glass", "/glass/{glass}"),
            ("user-profiles", "/user-profiles/{user_profile}"),
        ] {
            let source = format!("Route::resource('{resource}', C::class);");
            assert_eq!(show_of(&source), (uri.into(), format!("{resource}.show")));
        }
        assert_eq!(
            show_of("Route::resource('admin/photos', C::class);"),
            ("/admin/photos/{photo}".into(), "photos.show".into())
        );
        assert_eq!(
            show_of("Route::resource('photos', C::class)->names('pictures');"),
            ("/photos/{photo}".into(), "pictures.show".into())
        );
    }

    #[test]
    fn test_a_resource_that_cannot_be_worked_out_is_left_out() {
        for source in [
            "Route::resource('a', C::class)->shallow();",
            "Route::resource('a', C::class)->parameters(['a' => 'b']);",
            "Route::resource('a', C::class)->names(['index' => 'x']);",
            "Route::resource('a', C::class, ['only' => ['index']]);",
            "Route::resource($name, C::class);",
            "Route::name('admin.')->resource('a', C::class);",
            "Route::prefix('admin')->apiResource('a', C::class);",
        ] {
            assert_eq!(rows(source), [""; 0], "{source}");
        }
        assert_eq!(
            names("Route::middleware('auth')->resource('a', C::class)->only('index');"),
            ["a.index"]
        );
    }

    #[test]
    fn test_group_prefixes_and_names_add_up() {
        let outer = "Route::prefix('admin')->name('admin.')->group(function () { Route::get('/a','C@a')->name('a'); });";
        assert_eq!(rows(outer), ["GET /admin/a admin.a C@a"]);
        let inner = "Route::prefix('admin')->name('admin.')->group(function () { Route::prefix('b')->name('b.')->group(function () { Route::get('/a','C@a')->name('a'); }); });";
        assert_eq!(rows(inner), ["GET /admin/b/a admin.b.a C@a"]);
        let array = "Route::group(['prefix'=>'admin','as'=>'admin.'], function () { Route::get('/a','C@a')->name('a'); });";
        assert_eq!(rows(array), ["GET /admin/a admin.a C@a"]);
        let resource = "Route::group(['prefix'=>'admin','as'=>'admin.'], function () { Route::resource('a', C::class)->only('show'); });";
        assert_eq!(rows(resource), ["GET /admin/a/{a} admin.a.show C@show"]);
    }

    #[test]
    fn test_a_controller_group_gives_the_action() {
        let source = "Route::controller(OrderController::class)->group(function () { Route::get('/orders/{id}','show'); });";
        assert_eq!(rows(source), ["GET /orders/{id} - OrderController@show"]);
    }

    #[test]
    fn test_calls_before_a_verb_prefix_the_address_and_name() {
        assert_eq!(
            rows("Route::prefix('admin')->get('/a','C@a')->name('a');"),
            ["GET /admin/a a C@a"]
        );
        assert_eq!(
            rows("Route::name('admin.')->get('/c','C@c')->name('c');"),
            ["GET /c admin.c C@c"]
        );
        assert_eq!(
            rows("Route::name('home')->get('/', 'C@h'); Route::name('x.')->get('/x', 'C@x');"),
            ["GET / home C@h", "GET /x - C@x"]
        );
        // As Laravel's Route constructor does it: the route's own prefix goes outermost.
        assert_eq!(
            rows("Route::prefix('g')->group(fn () => Route::prefix('own')->get('/a', 'C@a'));"),
            ["GET /own/g/a - C@a"]
        );
    }

    #[test]
    fn test_what_cannot_be_read_in_a_group_leaves_its_routes_out() {
        for open in [
            "Route::prefix($x)->group(",
            "Route::prefix(config('a'))->group(",
            "Route::prefix(\"a/$x\")->group(",
            "Route::group(['prefix' => $x], ",
            "Route::group($attributes, ",
            "$router->group(['prefix' => 'a'], ",
            "Route::localized(",
            "$routes = function () { x(); }; $routes = static function () use ($a) ",
        ] {
            let close = if open.ends_with("($a) ") { ";" } else { ");" };
            let body = "{ Route::get('/in', 'C@i')->name('in'); }";
            let function = if open.ends_with("($a) ") {
                ""
            } else {
                "function () "
            };
            let source = format!("{open}{function}{body}{close}\nRoute::get('/out', 'C@o');");
            assert_eq!(rows(&source), ["GET /out - C@o"], "{source}");
        }
    }

    #[test]
    fn test_closures_and_invokable_controllers_are_named_as_such() {
        assert_eq!(
            rows("Route::get('/up', fn () => 'ok');"),
            ["GET /up - Closure"]
        );
        assert_eq!(
            rows("Route::get('/dashboard', DashboardController::class)->name('dashboard');"),
            ["GET /dashboard dashboard DashboardController"]
        );
        assert_eq!(
            rows(
                "Route::get('/x', function () { return 1; })->name('x');\nRoute::post('/y', [\n    C::class,\n    'y',\n]);"
            ),
            ["GET /x x Closure", "POST /y - [ C::class, 'y', ]"]
        );
    }

    #[test]
    fn test_a_route_after_a_group_has_none_of_its_prefix() {
        let source = "Route::prefix('admin')->group(function () {\n    Route::get('/a', 'C@a');\n});\nRoute::get('/b', 'C@b');";
        assert_eq!(rows(source), ["GET /admin/a - C@a", "GET /b - C@b"]);
    }

    #[test]
    fn test_a_prefix_in_a_comment_or_string_is_not_used() {
        for before in [
            "// Route::prefix('x')->group(function () {\n",
            "# Route::prefix('x')->group(function () {\n",
            "/* Route::prefix('x')->group(function () { */\n",
            "$a = \"Route::prefix('x')->group(function () {\";\n",
            "$a = <<<TXT\nit's Route::prefix('x')->group(function () {\nTXT;\n",
        ] {
            let source = format!("{before}Route::get('/a', 'C@a');");
            assert_eq!(rows(&source), ["GET /a - C@a"], "{source}");
        }
    }

    #[test]
    fn test_a_route_that_would_show_wrong_is_left_out() {
        for source in [
            "Route::get('/a/'.$b, 'C@a');",
            "Route::get(\"/a/{$b}\", 'C@a');",
            "Route::get('/a', 'C@a')->name('a.'.$b);",
            "Route::get('/a', 'C@a')->name($b);",
            "Route::get('/a', ['as' => 'home', 'uses' => 'C@a']);",
            "Route::get('/a', 'C@a')",
            "Route::localized()->get('/a', 'C@a');",
            "Route::prefix($x)->get('/a', 'C@a');",
        ] {
            assert_eq!(rows(source), [""; 0], "{source}");
        }
        assert_eq!(
            rows("Route::get(\"/a/{id}\", 'C@a');"),
            ["GET /a/{id} - C@a"]
        );
    }

    fn nested(levels: usize) -> String {
        format!(
            "{}Route::get('/x', 'C@x');\n{}",
            "Route::prefix('a')->group(function () {\n".repeat(levels),
            "});\n".repeat(levels)
        )
    }

    #[test]
    fn test_groups_are_kept_64_deep() {
        let kept = scan(&nested(MAX_GROUP_DEPTH));
        let uris: Vec<&str> = kept.iter().map(|route| route.uri.as_str()).collect();
        assert_eq!(uris, [format!("/{}x", "a/".repeat(64))]);
        assert!(scan(&nested(65)).is_empty());
    }

    #[test]
    fn test_groups_left_open_end_quickly() {
        let mut source = "Route::prefix('a')->group(function () {\n".repeat(100_000);
        source.push_str("Route::get('/x', 'C@x');\n");
        source.push_str(&"Route::group([".repeat(100_000));
        let started = std::time::Instant::now();
        assert!(scan(&source).is_empty());
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
    }

    #[test]
    fn test_an_over_long_controller_leaves_its_routes_out() {
        let sources = |controller: &str| {
            [
                format!(
                    "Route::controller({controller}::class)->group(function () {{ Route::get('/a', 'C@a'); }});"
                ),
                format!(
                    "Route::group(['controller' => {controller}::class], function () {{ Route::get('/a', 'C@a'); }});"
                ),
                format!("Route::controller({controller}::class)->get('/a', 'C@a');"),
            ]
        };
        for source in sources(&"A".repeat(MAX_ROUTE_FIELD_BYTES)) {
            assert_eq!(rows(&source), ["GET /a - C@a"]);
        }
        for source in sources(&"A".repeat(MAX_ROUTE_FIELD_BYTES + 1)) {
            assert_eq!(rows(&source), [""; 0]);
        }
    }

    #[test]
    fn test_the_groups_of_one_chain_are_shared() {
        let source = format!("Route::controller(C::class){};", "->group()".repeat(1_000));
        let mut scanner = Scanner::new(Path::new(""), &source);
        scanner.statement(0, Some(Default::default()));
        assert_eq!(scanner.pending.len(), 1_000);
        let kept: std::collections::HashSet<*const u8> = scanner
            .pending
            .values()
            .flatten()
            .filter_map(|group| group.controller.as_deref())
            .map(str::as_ptr)
            .collect();
        assert_eq!(
            kept.len(),
            1,
            "one copy of the controller for all the groups"
        );
    }

    #[test]
    fn test_nested_array_actions_end_quickly() {
        let source = format!(
            "{}{}{}",
            format!("{}\n", "Route::get('',[".repeat(200)).repeat(8),
            "\n".repeat(100_000),
            format!("{}\n", "])".repeat(200)).repeat(8),
        );
        let started = std::time::Instant::now();
        assert!(scan(&source).is_empty());
        let spent = started.elapsed();
        assert!(spent < std::time::Duration::from_secs(3), "{spent:?}");
    }

    #[test]
    fn test_unpaired_brackets_give_no_address() {
        for source in [
            "Route::prefix('admin')->group(function () { Route::get('/a', [C::class, 'a'); }); Route::get('/b', 'C@b');",
            "Route::prefix('admin')->group(function () { x()); Route::get('/a', 'C@a'); });",
            "Route::prefix('admin')->group(function () { Route::get('/a', 'C@a');\nRoute::get('/b', 'C@b');",
        ] {
            assert_eq!(rows(source), [""; 0], "{source}");
        }
    }

    #[test]
    fn test_routes_kept_in_a_function_are_left_out() {
        for kept in [
            "$r = fn () => Route::get('/in', 'C@i')->name('in');",
            "$r = static fn () => Route::get('/in', 'C@i');",
            "$r = fn () => [1, Route::get('/in', 'C@i')];",
            "function r() { Route::get('/in', 'C@i'); }",
            "function &r(): void { Route::get('/in', 'C@i'); }",
            "$r = ['k' => function () { Route::get('/in', 'C@i'); }];",
            "$r = ['k' => fn () => Route::get('/in', 'C@i')];",
        ] {
            let source = format!(
                "{kept}\nRoute::get('/out', 'C@o');\nRoute::prefix('x')->name('x.')->group($r);"
            );
            assert_eq!(rows(&source), ["GET /out - C@o"], "{source}");
        }
        // An arrow function also ends at a comma, and with the bracket it stands in.
        for after in [
            "x($a = fn () => 1, Route::get('/out', 'C@o'));",
            "x($a = fn () => 1) || Route::get('/out', 'C@o');",
        ] {
            assert_eq!(rows(after), ["GET /out - C@o"], "{after}");
        }
    }

    #[test]
    fn test_a_broken_file_lists_what_stands_before_the_break() {
        let first = "Route::get('/a', 'C@a')->name('a');\n";
        for broken in [
            "Route::get('/x', [C::class, 'x');\n",
            "Route::prefix('p')->group(function () {\n Route::get('/y', 'C@y');\n Route::get('/x', [C::class, 'x');\n",
            "Route::prefix('p')->group(function () {\n Route::get('/x', 'C@x');\n",
            "Route::prefix('p')->group(function () { Route::get('/x', [C::class, 'x'); });\nRoute::get('/y', 'C@y');\n",
        ] {
            let source = format!("<?php\n{first}{broken}");
            assert_eq!(rows(&source), ["GET /a a C@a"], "{source}");
        }
        // A group closed before the break is read.
        let closed = "Route::prefix('p')->group(function () {\n Route::get('/x', 'C@x');\n});\n";
        assert_eq!(
            rows(&format!(
                "<?php\n{first}{closed}Route::prefix('q')->group(function () {{\n"
            )),
            ["GET /a a C@a", "GET /p/x - C@x"]
        );
        // With no bracket open where it breaks, an early closer may have ended a group.
        assert_eq!(
            rows("Route::prefix('p')->group(function () { });\nRoute::get('/in', 'C@i');\n});"),
            [""; 0]
        );
    }

    #[test]
    fn test_html_between_php_tags_is_not_read() {
        let source = "<?php\nRoute::get('/a','C@a')->name('a'); Route::get('/b', function () { ?>\n<p>Don't panic</p>\n<?php })->name('b');";
        assert_eq!(rows(source), ["GET /a a C@a", "GET /b b Closure"]);
        for source in [
            "<p>Don't ) panic</p>\n<?php\nRoute::get('/a','C@a');",
            "<?php // a ?>\n<p>)</p>\n<?PHP Route::get('/a','C@a');",
            "<?php # a ?>\n<p>)</p>\n<?= 1 ?>\n<p>'</p>\n<?php Route::get('/a','C@a');",
            "<?php Route::get('/a','C@a') ?>\n<p>(</p>",
        ] {
            assert_eq!(rows(source), ["GET /a - C@a"], "{source}");
        }
    }

    const KEPT_BODY: &str = "function () { Route::get('/in','C@i')->name('in'); }";

    #[test]
    fn test_functions_in_lists_and_choices_are_left_out() {
        for kept in [
            "$g = [BODY];",
            "$g = [1, static BODY];",
            "$g = array(BODY);",
            "$g = array(1, BODY);",
            "$r = $c ? BODY : null;",
            "$r = $c ? null : BODY;",
            "$r = $c ? $d : BODY;",
            "$r = $x ?: BODY;",
            "$r = $x ?? BODY;",
            "$r = $x ?? fn () => Route::get('/in','C@i')->name('in');",
            "$g = [fn () => Route::get('/in','C@i')];",
        ] {
            let kept = kept.replace("BODY", KEPT_BODY);
            let source = format!("{kept}\nRoute::prefix('admin')->name('admin.')->group($g[0]);");
            assert_eq!(rows(&source), [""; 0], "{source}");
        }
    }

    #[test]
    fn test_functions_handed_on_are_still_read() {
        for source in [
            "app(routes: BODY);",
            "app($a, routes: BODY);",
            "Route::when($a, BODY);",
            "$r->when($a, fn () => Route::get('/in','C@i')->name('in'));",
            "collect([1])->each(BODY);",
            "Route::group([BODY]);",
        ] {
            let source = source.replace("BODY", KEPT_BODY);
            let expected: &[&str] = if source.starts_with("Route::") {
                // A `Route::` call that is not known, and a group with a list for attributes.
                &[]
            } else {
                &["GET /in in C@i"]
            };
            assert_eq!(rows(&source), expected, "{source}");
        }
        for source in [
            "Route::prefix('p')->group([BODY]);",
            "Route::group(['prefix' => 'p'], [BODY]);",
            "Route::prefix('p')->group(array(BODY));",
        ] {
            let source = source.replace("BODY", KEPT_BODY);
            assert_eq!(rows(&source), ["GET /p/in in C@i"], "{source}");
        }
        for source in [
            "Route::get('/a','C@a')->missing(BODY); Route::get('/b','C@b');",
            "Route::get('/a','C@a')->defaults('x', [BODY, 'y' => fn () => 1]); Route::get('/b','C@b');",
        ] {
            let source = source.replace("BODY", KEPT_BODY);
            let found = rows(&source);
            assert!(found.contains(&"GET /a - C@a".to_string()), "{source}");
            assert!(found.contains(&"GET /b - C@b".to_string()), "{source}");
        }
    }

    #[test]
    fn test_closed_groups_nested_very_deep_are_walked() {
        let mut source = nested(100_000);
        source.push_str("Route::get('/after', 'C@a');\n");
        let started = std::time::Instant::now();
        assert_eq!(rows(&source), ["GET /after - C@a"]);
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
    }

    #[test]
    fn test_the_api_prefix_comes_from_bootstrap_app() {
        let app = |arguments: &str| {
            format!(
                "<?php\nreturn Application::configure(basePath: dirname(__DIR__))\n    ->withRouting(\n        web: __DIR__.'/../routes/web.php',\n        {arguments}\n    )->create();\n"
            )
        };
        let api = "api: __DIR__.'/../routes/api.php',";
        assert_eq!(api_prefix(&app(api)), Some("api".into()));
        assert_eq!(
            api_prefix(&app(&format!("{api} apiPrefix: 'api/admin',"))),
            Some("api/admin".into())
        );
        assert_eq!(
            api_prefix(&app(&format!("{api} apiPrefix: env('P'),"))),
            None
        );
        for as_written in [
            app(""),
            app(&format!("// {api}")),
            app("api: __DIR__.'/../routes/other.php',"),
            "<?php\n$app = new Application();\n".to_string(),
        ] {
            assert_eq!(api_prefix(&as_written), Some(String::new()), "{as_written}");
        }
        let under = scan_routes(
            Path::new("routes/api.php"),
            "Route::prefix('v1')->group(fn () => Route::get('/users', 'C@u'));",
            "api",
        );
        let uris: Vec<&str> = under.iter().map(|route| route.uri.as_str()).collect();
        assert_eq!(uris, ["/api/v1/users"]);
    }

    #[test]
    fn test_view_and_redirect_routes_are_listed() {
        const VIEW: &str = r"Illuminate\Routing\ViewController";
        const TO: &str = r"Illuminate\Routing\RedirectController";
        for (source, row) in [
            (
                "Route::view('/welcome', 'welcome')->name('welcome');",
                format!("GET /welcome welcome {VIEW}"),
            ),
            (
                "Route::redirect('/here', '/there');",
                format!("ANY /here - {TO}"),
            ),
            (
                "Route::redirect('/here', $to, 301)->name('here');",
                format!("ANY /here here {TO}"),
            ),
            (
                "Route::permanentRedirect('/old', '/new')->name('old');",
                format!("ANY /old old {TO}"),
            ),
            (
                "Route::prefix('admin')->name('admin.')->controller(C::class)->group(fn () => Route::view('help', $view)->name('help'));",
                format!("GET /admin/help admin.help {VIEW}"),
            ),
            (
                "Route::view('/p', 'v')->middleware('x')->whatever()->name('p');",
                format!("GET /p p {VIEW}"),
            ),
        ] {
            assert_eq!(rows(source), [row], "{source}");
        }
        // Laravel's attribute chain has none of these methods: the line fails when it runs.
        for source in [
            "Route::middleware('web')->view('/m', 'v');",
            "Route::prefix('x')->redirect('/a', '/b');",
            "Route::name('x.')->permanentRedirect('/a', '/b');",
            // The second argument is required.
            "Route::view('/x');",
            "Route::redirect('/x');",
            "Route::permanentRedirect('/x')->name('x');",
            "Route::view($uri);",
        ] {
            let scan = scan_file(Path::new("web.php"), source, Some(""));
            assert_eq!((scan.routes.len(), scan.unplaced), (0, 0), "{source}");
        }
        let scan = scan_file(
            Path::new("web.php"),
            "Route::view($uri, 'x')->name('dyn');",
            Some(""),
        );
        assert_eq!((scan.routes.len(), scan.unplaced), (0, 1));
        assert_eq!(scan.unplaced_names, ["dyn"]);
    }

    #[test]
    fn test_a_singleton_has_the_routes_laravel_gives_it() {
        let show = "GET /profile profile.show P@show";
        let edit = "GET /profile/edit profile.edit P@edit";
        let update = "PUT /profile profile.update P@update";
        let create = "GET /profile/create profile.create P@create";
        let store = "POST /profile profile.store P@store";
        let destroy = "DELETE /profile profile.destroy P@destroy";
        for (kind, chain, expected) in [
            ("singleton", "", vec![show, edit, update]),
            (
                "singleton",
                "->creatable()",
                vec![show, edit, update, create, store, destroy],
            ),
            (
                "singleton",
                "->destroyable()",
                vec![show, edit, update, destroy],
            ),
            ("apiSingleton", "", vec![show, update]),
            (
                "apiSingleton",
                "->creatable()",
                vec![show, update, store, destroy],
            ),
            (
                "apiSingleton",
                "->destroyable()",
                vec![show, update, destroy],
            ),
            (
                "singleton",
                "->only(['show', 'update'])",
                vec![show, update],
            ),
            (
                "singleton",
                "->creatable()->except('edit', 'update')",
                vec![show, create, store, destroy],
            ),
            ("apiSingleton", "->only('edit')", vec![edit]),
            (
                "singleton",
                "->middleware('auth')->only('show')",
                vec![show],
            ),
        ] {
            let source = format!("Route::{kind}('profile', P::class){chain};");
            assert_eq!(rows(&source), expected, "{source}");
        }
        let patched: Vec<bool> = scan("Route::singleton('profile', P::class);")
            .iter()
            .map(|route| route.also_patch)
            .collect();
        assert_eq!(patched, [false, false, true]);
        assert_eq!(
            rows("Route::middleware('auth')->singleton('profile', P::class)->only('show');"),
            [show]
        );
        for (source, row) in [
            (
                "Route::singleton('photos.thumbnail', T::class)->only('show');",
                "GET /photos/{photo}/thumbnail photos.thumbnail.show T@show",
            ),
            (
                "Route::group(['prefix' => 'me', 'as' => 'me.', 'controller' => X::class], fn () => Route::singleton('admin/profile', P::class)->only('show'));",
                "GET /me/admin/profile me.profile.show P@show",
            ),
            (
                "Route::singleton('profile', 'P')->only('show')->names('account');",
                "GET /profile account.show P@show",
            ),
            // Laravel cuts the singleton's own parameter out wherever it stands.
            (
                "Route::singleton('photos.photo', P::class)->only('show');",
                "GET /photos/photo photos.photo.show P@show",
            ),
            (
                "Route::singleton('blog-posts.cover', C::class)->only('show');",
                "GET /blog-posts/{blog_post}/cover blog-posts.cover.show C@show",
            ),
        ] {
            assert_eq!(rows(source), [row], "{source}");
        }
        for source in [
            "Route::singleton($name, P::class);",
            "Route::singleton('profile', $controller);",
            "Route::singleton('profile', P::class, ['creatable' => true]);",
            "Route::singleton('profile', P::class)->only($these);",
            "Route::singleton('profile', P::class)->shallow();",
            "Route::singleton('profile', P::class)->name('show', 'x');",
            "Route::prefix('x')->singleton('profile', P::class);",
            "Route::name('x.')->apiSingleton('profile', P::class);",
            "Route::resource('profile', P::class)->creatable();",
            // Of a resource only: a singleton has no such method.
            "Route::singleton('profile', P::class)->scoped([]);",
            "Route::singleton('profile', P::class)->withTrashed();",
            "Route::singleton('profile', P::class)->missing(fn () => 1);",
            "Route::singleton('profile', P::class)->can('see');",
            "Route::apiSingleton('profile', P::class)->metadata([]);",
        ] {
            let scan = scan_file(Path::new("web.php"), source, Some(""));
            assert_eq!((scan.routes.len(), scan.unplaced), (0, 0), "{source}");
        }
        let scan = scan_file(
            Path::new("web.php"),
            "Route::prefix($p)->group(fn () => Route::singleton('profile', P::class));",
            Some(""),
        );
        assert_eq!((scan.routes.len(), scan.unplaced), (0, 3));
        assert_eq!(
            scan.unplaced_names,
            ["profile.show", "profile.edit", "profile.update"]
        );
    }

    #[test]
    fn test_a_refused_route_past_the_ceiling_is_not_a_cut() {
        let full = "Route::get('/a', 'C@m');\n".repeat(MAX_ROUTES_PER_FILE);
        let cut = |last: &str| {
            let source = format!("<?php\n{full}Route::get('/{last}', 'C@m');\n");
            scan_file(Path::new("routes/web.php"), &source, Some("")).cut
        };
        assert!(!cut(&"y".repeat(MAX_ROUTE_FIELD_BYTES + 1)));
        assert!(cut("y"));
    }
}
