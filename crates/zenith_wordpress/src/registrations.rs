//! What a PHP file registers with WordPress besides hooks: its REST routes. Read from the
//! tokens, and PHP is never run. A value is followed only within the file; what cannot be told
//! is `{…}` or "not known", never a guess. The file is untrusted: every step is bounded.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    path::Path,
    sync::Arc,
};

use zenith_php_tools::php_lex::{Kind, Lexed};

use crate::{CallbackTarget, MAX_CLASS_NAME_BYTES, prefix};

/// The function that is looked for; a file without its name is not read into tokens.
const REGISTER_ROUTE: &str = "register_rest_route";
/// A part of a value that is not known, as in hook names.
const UNKNOWN: &str = "{…}";
/// Most rows taken from one file.
const MAX_ENTRIES: usize = 10_000;
/// Most tokens read of one file.
const MAX_TOKENS: usize = 500_000;
/// Most bytes of text the rows of one file keep.
const MAX_TEXT_BYTES: usize = 1024 * 1024;
/// Most bytes of one shown value.
const MAX_VALUE_BYTES: usize = 500;
/// Most steps spent on finding the values of one file.
const MAX_STEPS: usize = 100_000;
/// Most constants, properties and variables followed one into the next.
const MAX_DEPTH: usize = 4;

/// The method of a route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    /// `WP_REST_Server::EDITABLE`: POST, PUT or PATCH.
    Editable,
    /// `WP_REST_Server::ALLMETHODS`.
    Any,
    Unknown,
}

/// Who may call a route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Permission {
    /// No `permission_callback`, or `null`.
    Missing,
    /// The endpoint takes keys from elsewhere, so there may be one.
    Unknown,
    Callback(CallbackTarget),
}

/// One method of one endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestRoute {
    pub method: RestMethod,
    /// Without its outer slashes.
    pub namespace: String,
    /// `/namespace/route`.
    pub route: String,
    /// `None` where it is not known.
    pub callback: Option<CallbackTarget>,
    pub permission: Permission,
    pub file_path: Arc<Path>,
    /// From 1: the call, or the endpoint where a call has several.
    pub line: usize,
}

/// What the list of routes is missing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RestNotRead {
    /// Calls whose address is not known at all.
    pub calls: usize,
    /// Files with a limit reached, or never read through, so that not all their routes are read or
    /// known.
    pub cut_files: usize,
}

/// What one file registers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FileExtras {
    /// By line.
    pub(crate) routes: Vec<RestRoute>,
    pub(crate) not_readable: usize,
    pub(crate) cut: bool,
}

/// What `content` registers. `None` when its brackets do not pair, as in a half-typed save, so
/// that it cannot be told.
pub(crate) fn scan(path: &Path, content: &str) -> Option<FileExtras> {
    // Without an open tag the tokenizer reads all of it as PHP.
    let is_php = || {
        content.contains("<?=")
            || content
                .as_bytes()
                .windows(5)
                .any(|tag| tag.eq_ignore_ascii_case(b"<?php"))
    };
    if !content.contains(REGISTER_ROUTE) || !is_php() {
        return Some(FileExtras::default());
    }
    let lexed = Lexed::up_to(content, usize::MAX, MAX_TOKENS);
    // A cut file has brackets left open; what was read of it counts.
    if !lexed.cut && lexed.unpaired.is_some() {
        return None;
    }
    let names = Names::collect(content, &lexed);
    let mut reader = Reader {
        source: content,
        path: Arc::from(path),
        names: &names,
        lexed: &lexed,
        steps: MAX_STEPS,
        following: Vec::new(),
        text: 0,
        full: false,
        found: FileExtras {
            cut: lexed.cut,
            ..FileExtras::default()
        },
    };
    for &(at, scope) in &names.calls {
        if reader.full {
            break;
        }
        reader.call(at, scope);
    }
    let mut found = reader.found;
    // An outer call may have an endpoint below a call written inside it.
    found.routes.sort_by_key(|route| route.line);
    Some(found)
}

/// Where a value is read from: the class and the function around it, 0 for none.
#[derive(Clone, Copy, Default)]
struct Scope {
    class: usize,
    function: usize,
    /// Directly in a class body, where a variable is a property.
    declares: bool,
}

/// What is written to one name.
#[derive(Clone, Copy, Default)]
struct Written {
    times: usize,
    /// Where the value of a plain `=` starts.
    value: Option<(usize, Scope)>,
}

impl Written {
    fn add(&mut self, value: Option<(usize, Scope)>) {
        self.times += 1;
        self.value = value;
    }
}

/// The names a file gives values to, and its calls.
#[derive(Default)]
struct Names<'a> {
    /// The name of each class by its number; `None` for number 0 and classes without one.
    classes: Vec<Option<&'a str>>,
    /// `None` for a name that several classes have.
    class_numbers: HashMap<&'a str, Option<usize>>,
    /// The numbers of those a child class may give other values than the ones written in them.
    replaceable: HashSet<usize>,
    /// The names that stand after `extends`.
    extended: HashSet<&'a str>,
    private_properties: HashSet<(usize, &'a str)>,
    private_constants: HashSet<(usize, &'a str)>,
    /// Classes that write a property whose name is computed.
    dynamic_properties: HashSet<usize>,
    /// Property names written through something other than `$this`.
    written_outside: HashSet<&'a str>,
    /// The numbers of the traits.
    traits: HashSet<usize>,
    /// Functions that write a variable whose name is computed.
    opaque_functions: HashSet<usize>,
    /// By function, the names it takes with `global`.
    globals: HashSet<(usize, &'a str)>,
    /// Class 0 holds `define` and the constants of the file.
    constants: HashMap<(usize, &'a str), Written>,
    properties: HashMap<(usize, &'a str), Written>,
    /// By function; 0 is the file itself.
    locals: HashMap<(usize, &'a str), Written>,
    calls: Vec<(usize, Scope)>,
}

/// `name` without the `\` that says it is global.
fn global(name: &str) -> &str {
    name.strip_prefix('\\').unwrap_or(name)
}

/// Whether the word at `at` is called as a plain function.
fn is_plain_call(lexed: &Lexed, at: usize) -> bool {
    let before = at.wrapping_sub(1);
    let reference = if lexed.is(before, "&") {
        at.wrapping_sub(2)
    } else {
        before
    };
    lexed.is(at + 1, "(")
        && !["->", "?->", "::", "new"]
            .iter()
            .any(|sign| lexed.is(before, sign))
        && !lexed.is(reference, "function")
}

/// The sign that starts at `at`, put together from the tokens that touch.
fn operator<'a>(source: &'a str, lexed: &Lexed, at: usize) -> &'a str {
    let Some(first) = lexed.tokens.get(at) else {
        return "";
    };
    let mut end = first.start;
    for token in lexed.tokens.iter().skip(at).take(3) {
        if token.kind != Kind::Punct || token.start != end {
            break;
        }
        end += token.text.len();
    }
    source.get(first.start..end).unwrap_or("")
}

/// Whether a plain `=` stands at `at`.
fn is_assigned(source: &str, lexed: &Lexed, at: usize) -> bool {
    let sign = operator(source, lexed, at);
    sign.starts_with('=') && !sign.starts_with("==") && !sign.starts_with("=>")
}

/// What the code around the variable that starts at `start` and ends before `at` does to it:
/// `None` reads it, `Some(None)` changes it, `Some(value)` gives it the value that starts there.
fn write_of(source: &str, lexed: &Lexed, start: usize, mut at: usize) -> Option<Option<usize>> {
    let (before, twice) = (start.wrapping_sub(1), start.wrapping_sub(2));
    // By reference (`&&` is not one), `++$x` and `--$x`.
    if lexed.is(before, "&") && !lexed.is(twice, "&")
        || lexed.is(before, "+") && lexed.is(twice, "+")
        || lexed.is(before, "-") && lexed.is(twice, "-")
    {
        return Some(None);
    }
    let mut element = false;
    while lexed.is(at, "[") {
        element = true;
        at = lexed.close(at).saturating_add(1);
    }
    if is_assigned(source, lexed, at) {
        return Some((!element).then_some(at + 1));
    }
    let sign = operator(source, lexed, at);
    [
        "++", "--", ".=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "**=", "<<=", ">>=",
        "??=",
    ]
    .iter()
    .any(|change| sign.starts_with(change))
    .then_some(None)
}

impl<'a> Names<'a> {
    /// One pass over the tokens.
    fn collect(source: &'a str, lexed: &Lexed<'a>) -> Self {
        let mut names = Names {
            classes: vec![None],
            ..Names::default()
        };
        let mut open: Vec<usize> = Vec::new();
        // The bodies around the token, each with where it ends.
        let mut scopes: Vec<(usize, Scope)> = Vec::new();
        // A `class` or `function` whose body has not opened, with the bracket depth of its word.
        let mut class: Option<(usize, usize)> = None;
        let mut function: Option<(usize, usize)> = None;
        let mut functions = 0;
        // The depth of a `const`, of a `global` or `static` statement, and of the `fn` whose
        // parameters are being read.
        let (mut constant, mut declaring, mut arrow) = (None, None, None);
        // Variables before this token are written by `as`, `catch` or `[…] =`.
        let mut written_until = 0;
        // Where the `use (…)` of a closure ends, and the bracket that closed last.
        let (mut use_end, mut just_closed) = (0usize, 0usize);
        // The depth of a `private` member, and whether the next parameter is a property.
        let (mut private, mut promoted) = (None, false);
        // Where the object of the last `->` or `::` chain starts.
        let mut receiver = 0;
        for (at, token) in lexed.tokens.iter().enumerate() {
            while scopes.last().is_some_and(|(end, _)| *end <= at) {
                scopes.pop();
            }
            let scope = scopes
                .last()
                .map_or_else(Scope::default, |(_, scope)| *scope);
            let depth = open.len();
            let before = at.wrapping_sub(1);
            if token.kind == Kind::Word
                && !["->", "?->", "::"]
                    .iter()
                    .any(|sign| lexed.is(before, sign))
            {
                receiver = at;
            }
            match token.kind {
                Kind::Open => {
                    if token.text == "{" {
                        // A property with hooks ends here, without a `;`.
                        private = None;
                        if let Some((_, number)) = function.filter(|(at, _)| *at == depth) {
                            let body = Scope {
                                class: scope.class,
                                function: number,
                                declares: false,
                            };
                            scopes.push((lexed.close(at), body));
                            function = None;
                        } else if let Some((_, number)) = class.filter(|(at, _)| *at == depth) {
                            let body = Scope {
                                class: number,
                                function: scope.function,
                                declares: true,
                            };
                            scopes.push((lexed.close(at), body));
                            class = None;
                        }
                    }
                    // `[$a, $b] = …` and `list($a) = …`; `$a[$b] = …` does not write `$b`.
                    let after_condition = lexed.is(before, ")")
                        && ["if", "elseif", "while", "for", "foreach"]
                            .iter()
                            .any(|word| lexed.is(just_closed.wrapping_sub(1), word));
                    let after_value = lexed.is(before, "]")
                        || lexed.is(before, ")") && !after_condition
                        || lexed
                            .word(before)
                            .is_some_and(|word| !matches!(word, "else" | "do"));
                    let list = token.text == "[" && !after_value
                        || token.text == "(" && lexed.is(before, "list");
                    let end = lexed.close(at);
                    if list && is_assigned(source, lexed, end.saturating_add(1)) {
                        written_until = written_until.max(end);
                    }
                    open.push(at);
                }
                Kind::Close => {
                    just_closed = open.pop().unwrap_or(0);
                }
                Kind::Punct if token.text == ";" => {
                    // An abstract function has no body.
                    function = function.filter(|(at, _)| *at != depth);
                    constant = constant.filter(|&at| at != depth);
                    declaring = declaring.filter(|&(at, _)| at != depth);
                    private = private.filter(|&at| at != depth);
                }
                Kind::Punct if token.text == "=>" => {
                    arrow = arrow.filter(|&at| at != depth);
                }
                Kind::Word if token.text == "$this" => {
                    if !lexed.is(at + 1, "->") && !lexed.is(at + 1, "?->") {
                        continue;
                    }
                    let name = lexed.word(at + 2);
                    if let Some(name) = name.filter(|name| !name.starts_with('$')) {
                        let write = write_of(source, lexed, at, at + 3)
                            .or_else(|| (written_until > at).then_some(None));
                        if !lexed.is(at + 3, "(")
                            && let Some(value) = write
                        {
                            let value = value.map(|value| (value, scope));
                            names
                                .properties
                                .entry((scope.class, name))
                                .or_default()
                                .add(value);
                        }
                    } else {
                        // `$this->$name` and `$this->{…}`: any property may be the one written.
                        let after = if lexed.is(at + 2, "{") {
                            lexed.close(at + 2).saturating_add(1)
                        } else {
                            at + 3
                        };
                        if write_of(source, lexed, at, after).is_some() || written_until > at {
                            names.dynamic_properties.insert(scope.class);
                        }
                    }
                }
                Kind::Word if token.text.starts_with('$') => {
                    let name = token.text.trim_start_matches('$');
                    if lexed.is(before, "::") {
                        continue;
                    }
                    // `$$name` and `${…}`: any variable of the function may be the one written.
                    let braced = token.text == "$" && lexed.is(at + 1, "{");
                    let after = if braced {
                        lexed.close(at + 1).saturating_add(1)
                    } else {
                        at + 1
                    };
                    let write = write_of(source, lexed, at, after);
                    if braced || token.text.starts_with("$$") {
                        if write.is_some() || written_until > at {
                            names.opaque_functions.insert(scope.function);
                        }
                    } else if token.text == "$GLOBALS" && lexed.is(at + 1, "[") {
                        if write.is_some() || written_until > at {
                            let key = lexed
                                .tokens
                                .get(at + 2)
                                .filter(|key| key.kind == Kind::Text)
                                .filter(|_| lexed.close(at + 1) == at + 3);
                            match key {
                                Some(key) => {
                                    names.locals.entry((0, key.text)).or_default().add(None)
                                }
                                // Any variable of the file may be the one written.
                                None => {
                                    names.opaque_functions.insert(0);
                                }
                            }
                        }
                    } else if let Some((_, number)) = function {
                        // A parameter, or a name in `use (…)`.
                        names.locals.entry((number, name)).or_default().add(None);
                        // `use (&$name)` writes the variable around the closure.
                        if at < use_end && lexed.is(before, "&") {
                            names
                                .locals
                                .entry((scope.function, name))
                                .or_default()
                                .add(None);
                        }
                        // A promoted parameter writes the property too.
                        if std::mem::take(&mut promoted) {
                            names
                                .properties
                                .entry((scope.class, name))
                                .or_default()
                                .add(None);
                        }
                    } else if scope.declares {
                        if private.is_some() {
                            names.private_properties.insert((scope.class, name));
                        }
                        if let Some(value) = write {
                            let value = value.map(|value| (value, scope));
                            names
                                .properties
                                .entry((scope.class, name))
                                .or_default()
                                .add(value);
                        }
                    } else {
                        if declaring.is_some_and(|(_, global)| global) {
                            names.globals.insert((scope.function, name));
                        }
                        let elsewhere =
                            written_until > at || declaring.is_some() || arrow.is_some();
                        let write = if elsewhere { Some(None) } else { write };
                        if let Some(value) = write {
                            let value = value.map(|value| (value, scope));
                            names
                                .locals
                                .entry((scope.function, name))
                                .or_default()
                                .add(value);
                        }
                    }
                }
                Kind::Word => {
                    let member = lexed.is(before, "::") || lexed.is(before, "->");
                    if constant == Some(depth) && is_assigned(source, lexed, at + 1) {
                        let class = if scope.declares { scope.class } else { 0 };
                        names
                            .constants
                            .entry((class, token.text))
                            .or_default()
                            .add(Some((at + 2, scope)));
                        if private.is_some() {
                            names.private_constants.insert((class, token.text));
                        }
                        continue;
                    }
                    // `$other->name = …`: the object may be one of this class.
                    if (lexed.is(before, "->") || lexed.is(before, "?->"))
                        && !lexed.is(at.wrapping_sub(2), "$this")
                        && (write_of(source, lexed, receiver, at + 1).is_some()
                            || written_until > at)
                    {
                        names.written_outside.insert(token.text);
                    }
                    if member {
                        continue;
                    }
                    match global(token.text) {
                        "class" | "trait" | "interface" | "enum" => {
                            let anonymous = lexed.is(before, "new");
                            let name = lexed.word(at + 1).filter(|_| !anonymous);
                            if anonymous || name.is_some() {
                                let number = names.classes.len();
                                names.classes.push(name);
                                if let Some(name) = name {
                                    names
                                        .class_numbers
                                        .entry(name)
                                        .and_modify(|number| *number = None)
                                        .or_insert(Some(number));
                                }
                                // `abstract class` and `abstract readonly class`.
                                if (1..=2).any(|back| lexed.is(at.wrapping_sub(back), "abstract")) {
                                    names.replaceable.insert(number);
                                }
                                if token.text == "trait" {
                                    names.traits.insert(number);
                                }
                                class = Some((depth, number));
                            }
                        }
                        "extends" => {
                            if let Some(parent) = lexed.word(at + 1) {
                                let parent = parent.rsplit('\\').next().unwrap_or(parent);
                                // `class Controller extends \Acme\Controller` names another one.
                                let own = class.and_then(|(_, number)| {
                                    names.classes.get(number).copied().flatten()
                                });
                                if own != Some(parent) {
                                    names.extended.insert(parent);
                                }
                            }
                        }
                        visibility @ ("public" | "protected" | "private" | "readonly") => {
                            promoted = function.is_some();
                            if visibility == "private" && function.is_none() {
                                private = Some(depth);
                            }
                        }
                        "use" if function.is_some() && lexed.is(at + 1, "(") => {
                            use_end = lexed.close(at + 1);
                        }
                        "extract" if is_plain_call(lexed, at) => {
                            names.opaque_functions.insert(scope.function);
                        }
                        "function" => {
                            (private, promoted) = (None, false);
                            functions += 1;
                            function = Some((depth, functions));
                        }
                        "fn" => arrow = Some(depth),
                        "as" => {
                            if let Some(&list) = open.last()
                                && lexed.is(list.wrapping_sub(1), "foreach")
                            {
                                written_until = written_until.max(lexed.close(list));
                            }
                        }
                        "catch" if lexed.is(at + 1, "(") => {
                            written_until = written_until.max(lexed.close(at + 1));
                        }
                        "global" | "static"
                            if lexed.word(at + 1).is_some_and(|name| name.starts_with('$')) =>
                        {
                            declaring = Some((depth, global(token.text) == "global"));
                        }
                        "const" => constant = Some(depth),
                        "define" if is_plain_call(lexed, at) => {
                            let arguments = lexed.arguments(at + 1);
                            if let Some(name) =
                                arguments.first().and_then(|name| lexed.literal(name))
                                && let Some(value) = arguments.get(1)
                            {
                                names
                                    .constants
                                    .entry((0, name))
                                    .or_default()
                                    .add(Some((value.start, scope)));
                            }
                        }
                        REGISTER_ROUTE if is_plain_call(lexed, at) => {
                            names.calls.push((at, scope));
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        // By number, so that a name is not hashed again at every lookup.
        for (number, name) in names.classes.iter().enumerate() {
            if name.is_some_and(|name| names.extended.contains(name)) {
                names.replaceable.insert(number);
            }
        }
        // A variable that a function changes under `global` is changed in the file too.
        for &(function, name) in &names.globals {
            let changed = names
                .locals
                .get(&(function, name))
                .is_some_and(|written| written.times > 1);
            if function != 0 && changed {
                names.locals.entry((0, name)).or_default().add(None);
            }
        }
        names
    }
}

/// The text of a quoted string as PHP reads it; `None` where it holds a line break or an escape
/// that is not followed here.
fn unescaped(raw: &str, quote: u8) -> Option<String> {
    let double = quote == b'"';
    let mut text = String::with_capacity(raw.len());
    let mut characters = raw.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            text.push(character);
            continue;
        }
        match characters.next() {
            Some('\\') => text.push('\\'),
            Some('\'') if !double => text.push('\''),
            Some(next @ ('"' | '$')) if double => text.push(next),
            Some('n' | 'r' | 't' | 'v' | 'e' | 'f' | 'x' | 'u' | '0'..='7') if double => {
                return None;
            }
            Some(next) => {
                text.push('\\');
                text.push(next);
            }
            None => text.push('\\'),
        }
    }
    (!text.contains(['\n', '\r'])).then_some(text)
}

/// How many bytes of a callback are shown.
fn shown_bytes(target: &CallbackTarget) -> usize {
    match target {
        CallbackTarget::Function(name) => name.len(),
        CallbackTarget::Method {
            class_name,
            method_name,
            ..
        } => class_name.as_ref().map_or(0, String::len) + method_name.len(),
        CallbackTarget::Closure => 0,
        CallbackTarget::Unknown(text) => text.len(),
    }
}

/// The keys of an array that matter for a route.
#[derive(Default)]
struct Endpoint {
    methods: Option<Range<usize>>,
    callback: Option<Range<usize>>,
    permission: Option<Range<usize>>,
    /// There is a `callback` key, whether or not its value is still the one used.
    has_callback: bool,
    /// The entries without a key.
    positional: Vec<Range<usize>>,
    /// Where a `...` stands.
    spread: Option<usize>,
    /// A spread, or a key that cannot be read: there may be more keys than are seen.
    opaque: bool,
}

impl Endpoint {
    /// A spread, or a key that cannot be read, may replace what stands before it.
    fn may_replace(&mut self) {
        self.opaque = true;
        (self.methods, self.callback, self.permission) = (None, None, None);
    }
}

/// What all endpoints of one call share.
struct Address {
    namespace: String,
    route: String,
    scope: Scope,
}

struct Reader<'r, 'a> {
    source: &'a str,
    path: Arc<Path>,
    names: &'r Names<'a>,
    lexed: &'r Lexed<'a>,
    /// Steps left for finding values.
    steps: usize,
    /// Where the values being followed start, the outermost first.
    following: Vec<usize>,
    /// Bytes of text kept.
    text: usize,
    /// No more rows are taken.
    full: bool,
    found: FileExtras,
}

impl<'a> Reader<'_, 'a> {
    /// Takes one step; `false` when none is left.
    fn step(&mut self) -> bool {
        let Some(left) = self.steps.checked_sub(1) else {
            self.found.cut = true;
            return false;
        };
        self.steps = left;
        true
    }

    fn give_up(&mut self) -> String {
        self.found.cut = true;
        UNKNOWN.to_string()
    }

    /// The value of the expression that starts at `at`: strings, constants, properties and
    /// variables, joined with `.`.
    fn value(&mut self, mut at: usize, scope: Scope) -> String {
        let mut value = String::new();
        loop {
            if !self.step() {
                return UNKNOWN.to_string();
            }
            let (piece, next) = self.term(at, scope);
            let piece = match piece.strip_prefix(UNKNOWN) {
                // One mark for unknown parts that follow each other.
                Some(rest) if value.ends_with(UNKNOWN) => rest,
                _ => &piece,
            };
            if value.len() + piece.len() > MAX_VALUE_BYTES {
                return self.give_up();
            }
            value.push_str(piece);
            if self.lexed.is(next, ".") {
                at = next + 1;
                continue;
            }
            let ended =
                self.lexed.tokens.get(next).is_none_or(|token| {
                    token.kind == Kind::Close || matches!(token.text, "," | ";")
                });
            // Anything else after it changes what the whole expression is.
            return if ended { value } else { UNKNOWN.to_string() };
        }
    }

    /// The value of one part of an expression, and the token after it.
    fn term(&mut self, at: usize, scope: Scope) -> (String, usize) {
        let lexed = self.lexed;
        let names = self.names;
        let unknown = || UNKNOWN.to_string();
        let Some(token) = lexed.tokens.get(at) else {
            return (unknown(), at);
        };
        if token.kind == Kind::Text {
            let quote = self.source.as_bytes().get(token.start).copied();
            // Unescaping at most halves a string.
            if token.text.len() > 2 * MAX_VALUE_BYTES {
                return (self.give_up(), at + 1);
            }
            let text = quote.and_then(|quote| unescaped(token.text, quote));
            return (text.unwrap_or_else(unknown), at + 1);
        }
        let more = |at: usize| {
            ["->", "?->", "::", "(", "["]
                .iter()
                .any(|sign| lexed.is(at, sign))
        };
        // A name is hashed at each lookup, so a huge one is not followed.
        let short = |name: &&str| name.len() <= MAX_VALUE_BYTES;
        if token.kind == Kind::Word && short(&token.text) {
            let word = token.text;
            let found = if word == "$this" {
                lexed
                    .word(at + 2)
                    .filter(short)
                    .filter(|_| lexed.is(at + 1, "->") && !more(at + 3))
                    .map(|name| {
                        let hidden = names.dynamic_properties.contains(&scope.class)
                            || names.written_outside.contains(name)
                            // A trait's property, private or not, belongs to the class using it.
                            || names.traits.contains(&scope.class)
                            || names.replaceable.contains(&scope.class)
                                && !names.private_properties.contains(&(scope.class, name));
                        let written = names.properties.get(&(scope.class, name));
                        (written.filter(|_| !hidden), at + 3)
                    })
            } else if let Some(name) = word.strip_prefix('$') {
                (!more(at + 1)).then(|| {
                    let hidden = names.opaque_functions.contains(&scope.function);
                    let written = names.locals.get(&(scope.function, name));
                    (written.filter(|_| !hidden), at + 1)
                })
            } else if lexed.is(at + 1, "::") {
                let class = match word {
                    "self" | "static" => Some(scope.class),
                    _ => names.class_numbers.get(global(word)).copied().flatten(),
                };
                lexed
                    .word(at + 2)
                    .filter(short)
                    .filter(|_| !more(at + 3))
                    .zip(class.filter(|&class| class != 0))
                    .map(|(name, class)| {
                        let private = names.private_constants.contains(&(class, name));
                        let hidden = if names.traits.contains(&class) {
                            word == "static" || !private
                        } else {
                            word == "static" && names.replaceable.contains(&class) && !private
                        };
                        let written = names.constants.get(&(class, name));
                        (written.filter(|_| !hidden), at + 3)
                    })
            } else {
                (!more(at + 1)).then(|| (names.constants.get(&(0, global(word))), at + 1))
            };
            if let Some((written, next)) = found {
                let value = written
                    .filter(|written| written.times == 1)
                    .and_then(|written| written.value);
                let value = match value {
                    // One that is being followed holds itself, so that part is not known.
                    Some((from, _)) if self.following.contains(&from) => unknown(),
                    Some((from, scope)) if self.following.len() < MAX_DEPTH => {
                        self.following.push(from);
                        let value = self.value(from, scope);
                        self.following.pop();
                        value
                    }
                    Some(_) => self.give_up(),
                    None => unknown(),
                };
                return (value, next);
            }
        }
        // Something that is not followed: step over it with what hangs on it.
        let mut next = match token.kind {
            Kind::Open => lexed.close(at).saturating_add(1),
            Kind::Close => at,
            _ => at + 1,
        };
        while self.step() {
            if lexed.is(next, "->") || lexed.is(next, "?->") || lexed.is(next, "::") {
                next += 2;
            } else if lexed.is(next, "(") || lexed.is(next, "[") {
                next = lexed.close(next).saturating_add(1);
            } else {
                break;
            }
        }
        (unknown(), next)
    }

    fn call(&mut self, at: usize, scope: Scope) {
        let lexed = self.lexed;
        // Not closed: the reading stopped inside the call.
        if lexed.close(at + 1) >= lexed.tokens.len() {
            return;
        }
        let arguments = lexed.arguments(at + 1);
        let mut part = |index: usize| {
            arguments.get(index).map_or_else(
                || UNKNOWN.to_string(),
                |range| self.value(range.start, scope).trim_matches('/').to_string(),
            )
        };
        let (namespace, route) = (part(0), part(1));
        let known = |value: &str| !value.replace(UNKNOWN, "").replace('/', "").is_empty();
        if !known(&namespace) && !known(&route) {
            self.found.not_readable += 1;
            return;
        }
        let mut full_route = format!("/{namespace}/{route}");
        if full_route.len() > MAX_VALUE_BYTES {
            full_route = prefix(&full_route, MAX_VALUE_BYTES).to_string();
            self.found.cut = true;
        }
        let address = Address {
            namespace,
            route: full_route,
            scope,
        };
        let line = lexed.tokens.get(at).map_or(1, |token| token.line);
        // `$args`, `array_merge(…)`, or nothing at all.
        let Some(list) = arguments.get(2).and_then(|range| self.array(range)) else {
            self.unknown_endpoint(&address, line);
            return;
        };
        let top = self.endpoint(list);
        // WordPress takes an array with a `callback` key as the one endpoint, and else each
        // entry without a key as one; the other keys are options of the route.
        if top.has_callback || top.positional.is_empty() {
            self.rows(&address, &top, line);
            return;
        }
        let line_of = |at: usize| lexed.tokens.get(at).map_or(line, |token| token.line);
        if let Some(spread) = top.spread {
            self.unknown_endpoint(&address, line_of(spread));
        }
        for entry in &top.positional {
            if self.full {
                break;
            }
            match self.array(entry) {
                Some(list) => {
                    let endpoint = self.endpoint(list);
                    self.rows(&address, &endpoint, line_of(entry.start));
                }
                None => self.unknown_endpoint(&address, line_of(entry.start)),
            }
        }
    }

    /// The bracket of `[…]` or `array(…)` that is the whole of `range`.
    fn array(&self, range: &Range<usize>) -> Option<usize> {
        let open = if self.lexed.is(range.start, "[") {
            range.start
        } else if self.lexed.is(range.start, "array") && self.lexed.is(range.start + 1, "(") {
            range.start + 1
        } else {
            return None;
        };
        (self.lexed.close(open) + 1 == range.end).then_some(open)
    }

    fn endpoint(&self, list: usize) -> Endpoint {
        let lexed = self.lexed;
        let mut endpoint = Endpoint::default();
        for entry in lexed.arguments(list) {
            let start = entry.start;
            if lexed.is(start, ".") && lexed.is(start + 1, ".") {
                endpoint.spread = Some(start);
                endpoint.may_replace();
            } else if lexed.is(start + 1, "=>") {
                let value = start + 2..entry.end;
                match lexed.literal(&(start..start + 1)) {
                    Some("methods") => endpoint.methods = Some(value),
                    Some("callback") => {
                        endpoint.callback = Some(value);
                        endpoint.has_callback = true;
                    }
                    Some("permission_callback") => endpoint.permission = Some(value),
                    Some(_) => {}
                    None if lexed
                        .word(start)
                        .is_some_and(|key| key.bytes().all(|byte| byte.is_ascii_digit())) =>
                    {
                        endpoint.positional.push(value);
                    }
                    None => endpoint.may_replace(),
                }
            } else {
                // `self::KEY => …` is a key that cannot be read, not an endpoint.
                let mut at = start;
                let mut keyed = false;
                while at < entry.end && !keyed {
                    keyed = lexed.is(at, "=>");
                    at = match lexed.tokens.get(at) {
                        Some(token) if token.kind == Kind::Open => {
                            lexed.close(at).saturating_add(1)
                        }
                        _ => at + 1,
                    };
                }
                if keyed {
                    endpoint.may_replace();
                } else {
                    endpoint.positional.push(entry);
                }
            }
        }
        endpoint
    }

    /// The methods that one value names.
    fn method(&mut self, range: &Range<usize>, scope: Scope, methods: &mut Vec<RestMethod>) {
        let mut add = |method| {
            if !methods.contains(&method) {
                methods.push(method);
            }
        };
        let lexed = self.lexed;
        if range.len() == 3
            && lexed.word(range.start).map(global) == Some("WP_REST_Server")
            && lexed.is(range.start + 1, "::")
        {
            add(match lexed.word(range.start + 2) {
                Some("READABLE") => RestMethod::Get,
                Some("CREATABLE") => RestMethod::Post,
                Some("EDITABLE") => RestMethod::Editable,
                Some("DELETABLE") => RestMethod::Delete,
                Some("ALLMETHODS") => RestMethod::Any,
                _ => RestMethod::Unknown,
            });
            return;
        }
        let value = self.value(range.start, scope);
        if value.contains(UNKNOWN) {
            add(RestMethod::Unknown);
            return;
        }
        // WordPress splits at commas, trims and reads any letter case.
        for name in value
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
        {
            add(match name.to_ascii_uppercase().as_str() {
                "GET" => RestMethod::Get,
                "POST" => RestMethod::Post,
                "PUT" => RestMethod::Put,
                "PATCH" => RestMethod::Patch,
                "DELETE" => RestMethod::Delete,
                _ => RestMethod::Unknown,
            });
        }
    }

    /// The whole of `range` as one string, as PHP reads it.
    fn string(&self, range: &Range<usize>) -> Option<String> {
        let token = self.lexed.tokens.get(range.start).filter(|token| {
            range.len() == 1 && token.kind == Kind::Text && token.text.len() <= 2 * MAX_VALUE_BYTES
        })?;
        unescaped(token.text, *self.source.as_bytes().get(token.start)?)
    }

    /// Whether PHP reads the whole of `range` as empty.
    fn is_empty_value(&self, range: &Range<usize>) -> bool {
        if let Some(list) = self.array(range) {
            return self.lexed.arguments(list).is_empty();
        }
        range.len() == 1
            && self
                .lexed
                .tokens
                .get(range.start)
                .is_some_and(|token| match token.kind {
                    Kind::Word => ["null", "false", "0"]
                        .iter()
                        .any(|word| token.text.eq_ignore_ascii_case(word)),
                    Kind::Text => matches!(token.text, "" | "0"),
                    _ => false,
                })
    }

    /// What a string, a closure or an array of two names stands for; `None` for anything else.
    fn named(&self, range: &Range<usize>, class: Option<&str>) -> Option<CallbackTarget> {
        let lexed = self.lexed;
        if range.len() == 1 {
            return self.string(range).map(CallbackTarget::Function);
        }
        let start = range.start + usize::from(lexed.is(range.start, "static"));
        // The body of an arrow function is all that follows.
        if lexed.is(start, "fn") && (lexed.is(start + 1, "(") || lexed.is(start + 1, "&")) {
            return Some(CallbackTarget::Closure);
        }
        if lexed.is(start, "function") {
            let mut at = start + 1;
            while at < range.end {
                if lexed.is(at, "{") {
                    let whole = lexed.close(at).saturating_add(1) == range.end;
                    return whole.then_some(CallbackTarget::Closure);
                }
                at = match lexed.tokens.get(at) {
                    Some(token) if token.kind == Kind::Open => lexed.close(at).saturating_add(1),
                    _ => at + 1,
                };
            }
            return None;
        }
        let parts = lexed.arguments(self.array(range)?);
        let [owner, method] = parts.as_slice() else {
            return None;
        };
        let method_name = self.string(method)?;
        let (class_name, is_static) = if owner.len() == 1 && lexed.is(owner.start, "$this") {
            (class.map(str::to_string), class.is_some())
        } else {
            let name = if owner.len() == 1 {
                self.string(owner)
                    .or_else(|| lexed.word(owner.start).map(str::to_string))?
            } else if owner.len() == 3
                && lexed.is(owner.start + 1, "::")
                && lexed.is(owner.start + 2, "class")
            {
                lexed.word(owner.start)?.to_string()
            } else {
                return None;
            };
            let name = match (name.as_str(), class) {
                ("self" | "static" | "__CLASS__", Some(class)) => class.to_string(),
                _ => name,
            };
            (Some(name), true)
        };
        Some(CallbackTarget::Method {
            class_name,
            method_name,
            is_static,
        })
    }

    /// `None` for `null`. What is computed is kept as it is written.
    fn callback(&mut self, range: &Range<usize>, scope: Scope) -> Option<CallbackTarget> {
        let null = |word: &str| word.eq_ignore_ascii_case("null");
        if range.len() == 1 && self.lexed.word(range.start).is_some_and(null) {
            return None;
        }
        let class = self.names.classes.get(scope.class).copied().flatten();
        // Cut as for hooks: every callback of the class keeps a copy.
        let class = class.map(|name| prefix(name, MAX_CLASS_NAME_BYTES));
        let target = match self.named(range, class) {
            Some(target) => target,
            None => {
                // Up to the `,` or bracket that ends it.
                let tokens = &self.lexed.tokens;
                let written = tokens
                    .get(range.start)
                    .zip(tokens.get(range.end))
                    .and_then(|(first, end)| self.source.get(first.start..end.start))
                    .unwrap_or("")
                    .trim_end();
                if written.len() > 2 * MAX_VALUE_BYTES {
                    return Some(CallbackTarget::Unknown(self.give_up()));
                }
                // One line in the list, whatever the call was spread over.
                let words: Vec<&str> = written.split_whitespace().collect();
                CallbackTarget::Unknown(words.join(" "))
            }
        };
        if shown_bytes(&target) > MAX_VALUE_BYTES {
            return Some(CallbackTarget::Unknown(self.give_up()));
        }
        Some(target)
    }

    fn rows(&mut self, address: &Address, endpoint: &Endpoint, line: usize) {
        let mut methods = Vec::new();
        match &endpoint.methods {
            Some(range) => match self.array(range) {
                Some(list) => {
                    for item in self.lexed.arguments(list) {
                        self.method(&item, address.scope, &mut methods);
                    }
                }
                None => self.method(range, address.scope, &mut methods),
            },
            None if endpoint.opaque => {}
            None => methods.push(RestMethod::Get),
        }
        if methods.is_empty() {
            methods.push(RestMethod::Unknown);
        }
        let callback = endpoint
            .callback
            .as_ref()
            .and_then(|range| self.callback(range, address.scope));
        let permission = match &endpoint.permission {
            // WordPress checks nothing where the value is empty.
            Some(range) if self.is_empty_value(range) => Permission::Missing,
            Some(range) => self
                .callback(range, address.scope)
                .map_or(Permission::Missing, Permission::Callback),
            None if endpoint.opaque => Permission::Unknown,
            None => Permission::Missing,
        };
        for method in methods {
            self.push(address, method, callback.clone(), permission.clone(), line);
        }
    }

    fn unknown_endpoint(&mut self, address: &Address, line: usize) {
        self.push(
            address,
            RestMethod::Unknown,
            None,
            Permission::Unknown,
            line,
        );
    }

    fn push(
        &mut self,
        address: &Address,
        method: RestMethod,
        callback: Option<CallbackTarget>,
        permission: Permission,
        line: usize,
    ) {
        let text = address.namespace.len()
            + address.route.len()
            + callback.as_ref().map_or(0, shown_bytes)
            + match &permission {
                Permission::Callback(target) => shown_bytes(target),
                Permission::Missing | Permission::Unknown => 0,
            };
        if self.full || self.found.routes.len() >= MAX_ENTRIES || self.text + text > MAX_TEXT_BYTES
        {
            self.full = true;
            self.found.cut = true;
            return;
        }
        self.text += text;
        self.found.routes.push(RestRoute {
            method,
            namespace: address.namespace.clone(),
            route: address.route.clone(),
            callback,
            permission,
            file_path: self.path.clone(),
            line,
        });
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::WordPressIndex;

    fn read(php: &str) -> FileExtras {
        scan(Path::new("/p/Rest.php"), &format!("<?php\n{php}\n")).expect("the brackets pair")
    }

    fn routes(php: &str) -> Vec<RestRoute> {
        read(php).routes
    }

    fn one(php: &str) -> RestRoute {
        let mut routes = routes(php);
        assert_eq!(routes.len(), 1, "{php}: {routes:?}");
        routes.remove(0)
    }

    fn methods(php: &str) -> Vec<RestMethod> {
        routes(php).iter().map(|route| route.method).collect()
    }

    fn function(name: &str) -> Option<CallbackTarget> {
        Some(CallbackTarget::Function(name.into()))
    }

    fn method(class: &str, name: &str) -> Option<CallbackTarget> {
        Some(CallbackTarget::Method {
            class_name: Some(class.into()),
            method_name: name.into(),
            is_static: true,
        })
    }

    fn allowed(name: &str) -> Permission {
        Permission::Callback(CallbackTarget::Function(name.into()))
    }

    fn call(args: &str) -> String {
        format!("register_rest_route('shop/v1','/orders',{args});")
    }

    const R1: &str = "register_rest_route('shop/v1','/orders',['methods'=>'GET','callback'=>[Orders::class,'index'],'permission_callback'=>'can_view']);";

    #[test]
    fn test_r1_a_route_with_its_callback_and_permission() {
        let route = one(R1);
        assert_eq!(route.method, RestMethod::Get);
        assert_eq!(route.route, "/shop/v1/orders");
        assert_eq!(route.namespace, "shop/v1");
        assert_eq!(route.callback, method("Orders", "index"));
        assert_eq!(route.permission, allowed("can_view"));
        assert_eq!(route.line, 2);
        assert_eq!(route.file_path.as_ref(), Path::new("/p/Rest.php"));
    }

    #[test]
    fn test_r2_the_server_constants() {
        for (constant, expected) in [
            ("READABLE", RestMethod::Get),
            ("CREATABLE", RestMethod::Post),
            ("EDITABLE", RestMethod::Editable),
            ("DELETABLE", RestMethod::Delete),
            ("ALLMETHODS", RestMethod::Any),
        ] {
            for class in ["WP_REST_Server", "\\WP_REST_Server"] {
                let php = call(&format!("['methods'=>{class}::{constant},'callback'=>'c']"));
                assert_eq!(methods(&php), [expected], "{class}::{constant}");
            }
        }
    }

    #[test]
    fn test_r3_no_methods_is_get() {
        assert_eq!(methods(&call("['callback'=>'c']")), [RestMethod::Get]);
    }

    #[test]
    fn test_r4_a_list_of_methods_gives_a_row_each() {
        for list in ["['GET','POST']", "'get, post'", "array('GET', 'POST')"] {
            let php = call(&format!("['methods'=>{list},'callback'=>'c']"));
            assert_eq!(methods(&php), [RestMethod::Get, RestMethod::Post], "{list}");
        }
    }

    #[test]
    fn test_r5_a_method_that_cannot_be_told_is_unknown() {
        let php = call("['methods'=>$m,'callback'=>'c']");
        assert_eq!(methods(&php), [RestMethod::Unknown]);
    }

    #[test]
    fn test_r6_each_endpoint_has_its_line() {
        let found = routes(
            "register_rest_route('shop/v1','/orders',[\n\
             ['methods'=>'GET','callback'=>'a'],\n\
             ['methods'=>'POST','callback'=>'b'],\n\
             'schema'=>'s' ]);",
        );
        let rows: Vec<_> = found
            .iter()
            .map(|route| (route.method, route.line, route.callback.clone()))
            .collect();
        assert_eq!(
            rows,
            [
                (RestMethod::Get, 3, function("a")),
                (RestMethod::Post, 4, function("b")),
            ]
        );
    }

    #[test]
    fn test_r7_an_endpoint_does_not_take_the_permission_of_the_route() {
        let route = one(&call(
            "['permission_callback'=>'p', ['methods'=>'GET','callback'=>'a']]",
        ));
        assert_eq!(route.callback, function("a"));
        assert_eq!(route.permission, Permission::Missing);
    }

    #[test]
    fn test_r8_no_permission_callback_is_missing() {
        for args in [
            "['callback'=>'c']",
            "['callback'=>'c','permission_callback'=>null]",
            "['callback'=>'c','permission_callback'=>NULL]",
        ] {
            assert_eq!(one(&call(args)).permission, Permission::Missing, "{args}");
        }
    }

    #[test]
    fn test_r9_a_spread_may_hold_the_permission() {
        let route = one(&call("[...$common, 'methods'=>'GET','callback'=>'c']"));
        assert_eq!(route.permission, Permission::Unknown);
        assert_eq!(route.method, RestMethod::Get);
        let route = one(&call("['methods'=>'GET', ...$common]"));
        assert_eq!(
            (route.method, route.callback, route.permission),
            (RestMethod::Unknown, None, Permission::Unknown)
        );
        let route = one(&call("['callback'=>'c', ...$common]"));
        assert_eq!(route.method, RestMethod::Unknown);
        let route = one(&call("['callback'=>'c', self::KEY => 'p']"));
        assert_eq!(route.permission, Permission::Unknown);
    }

    #[test]
    fn test_r10_arguments_from_elsewhere_are_unknown() {
        for args in ["$args", "array_merge($a, ['callback'=>'c'])"] {
            let route = one(&call(args));
            assert_eq!(
                (route.method, route.callback, route.permission),
                (RestMethod::Unknown, None, Permission::Unknown),
                "{args}"
            );
        }
    }

    #[test]
    fn test_r11_return_true_is_a_name_like_any_other() {
        let route = one(&call(
            "['callback'=>'c','permission_callback'=>'__return_true']",
        ));
        assert_eq!(route.permission, allowed("__return_true"));
    }

    #[test]
    fn test_r12_callbacks_read_as_hook_callbacks_do() {
        let found = routes(
            "class Orders { function routes() {\n\
             register_rest_route('s','/a',['callback'=>[$this,'index']]);\n\
             register_rest_route('s','/b',['callback'=>[self::class,'index']]);\n\
             register_rest_route('s','/c',['callback'=>function () {}]);\n\
             register_rest_route('s','/d',['callback'=>static fn () => 1]);\n\
             } }",
        );
        let callbacks: Vec<_> = found.into_iter().map(|route| route.callback).collect();
        assert_eq!(
            callbacks,
            [
                method("Orders", "index"),
                method("Orders", "index"),
                Some(CallbackTarget::Closure),
                Some(CallbackTarget::Closure),
            ]
        );
    }

    #[test]
    fn test_r13_values_are_followed_within_the_file() {
        let sources = [
            "class A { const NS='shop/v1'; function r() { register_rest_route(self::NS,'/orders'); } }",
            "class A { const NS='shop/v1'; } register_rest_route(A::NS,'/orders');",
            "define('SHOP_NS','shop/v1'); register_rest_route(SHOP_NS,'/orders');",
            "const SHOP_NS = 'shop' . '/v1'; register_rest_route(SHOP_NS,'/orders');",
            "class A { private $namespace = 'shop/v1'; function r() { register_rest_route($this->namespace,'/orders'); } }",
            "class A { private $rest_base; function __construct() { $this->rest_base = 'orders'; }\n\
             function r() { register_rest_route('shop/v1','/'.$this->rest_base); } }",
            "function r() { $ns='shop/v1'; register_rest_route($ns,'/orders'); }",
            // A comparison, an element and `&&` do not write.
            "function r() { $ns='shop/v1'; if ($ns == 'x' && $ns) { $a[$ns] = 1; } register_rest_route($ns,'/orders'); }",
        ];
        for source in sources {
            assert_eq!(one(source).route, "/shop/v1/orders", "{source}");
        }
    }

    #[test]
    fn test_r14_what_cannot_be_told_is_marked() {
        let sources = [
            "class A { function r() { register_rest_route($this->namespace,'/orders'); } }",
            "register_rest_route(sprintf('%s/v1', 'shop'),'/orders');",
            "register_rest_route(\"{$ns}/v1\",'/orders');",
            "$ns='a'; $ns='b'; register_rest_route($ns,'/orders');",
            "$ns='a'; $ns .= 'b'; register_rest_route($ns,'/orders');",
            "function r($ns) { $ns='a'; register_rest_route($ns,'/orders'); }",
            "$ns='a'; foreach ($all as $ns) {} register_rest_route($ns,'/orders');",
            "$ns='a'; [$ns] = f(); register_rest_route($ns,'/orders');",
            "register_rest_route($a ? 'x' : 'y','/orders');",
            "class A { private $ns = 'a'; function s($n) { $this->ns = $n; } function r() { register_rest_route($this->ns,'/orders'); } }",
        ];
        for source in sources {
            assert_eq!(one(source).route, "/{…}/orders", "{source}");
        }
    }

    #[test]
    fn test_r15_an_address_not_known_at_all_is_counted() {
        let found = read("register_rest_route($a,$b,['callback'=>'c']);");
        assert_eq!((found.routes.len(), found.not_readable), (0, 1));
    }

    #[test]
    fn test_r16_the_outer_slashes_are_cut() {
        let route = one("register_rest_route('shop/v1/','orders/');");
        assert_eq!(route.route, "/shop/v1/orders");
    }

    #[test]
    fn test_r17_strings_are_unescaped_by_their_quote() {
        for source in [
            r"register_rest_route('shop/v1','/orders/(?P<id>\d+)');",
            r#"register_rest_route('shop/v1',"/orders/(?P<id>\\d+)");"#,
            r"register_rest_route('shop/v1','/orders/(?P<id>\\d+)');",
        ] {
            assert_eq!(
                one(source).route,
                r"/shop/v1/orders/(?P<id>\d+)",
                "{source}"
            );
        }
    }

    #[test]
    fn test_r18_only_a_plain_call_is_a_registration() {
        for source in [
            "// register_rest_route('a','/b');",
            "$x = \"register_rest_route('a','/b');\";",
            "$x = <<<X\nregister_rest_route('a','/b');\nX;",
            "$this->register_rest_route('a','/b');",
            "Api::register_rest_route('a','/b');",
            "function register_rest_route($a, $b) {}",
            "function &register_rest_route($a, $b) {}",
            "new register_rest_route('a','/b');",
            "Acme\\register_rest_route('a','/b');",
        ] {
            assert_eq!(read(source), FileExtras::default(), "{source}");
        }
        assert_eq!(one("\\register_rest_route('a','/b');").route, "/a/b");
        // Without an open tag the file is not PHP.
        let bare = scan(Path::new("/p/a.php"), "register_rest_route('a','/b');");
        assert_eq!(bare, Some(FileExtras::default()));
    }

    #[test]
    fn test_r19_a_long_call_is_read() {
        let padding = "'x'=>1,\n".repeat(30);
        let route = one(&call(&format!("[\n{padding}'callback'=>'c']")));
        assert_eq!(route.callback, function("c"));
    }

    #[test]
    fn test_r20_a_line_break_is_not_shown() {
        let route = one("register_rest_route('shop/v1','/or\nders');");
        assert_eq!(route.route, "/shop/v1/{…}");
    }

    #[test]
    fn test_l1_constants_that_grow_end_at_the_step_limit() {
        let started = Instant::now();
        let doubling: String = (0..30)
            .map(|n| format!("const C{n} = C{} . C{};\n", n + 1, n + 1))
            .collect();
        let found = read(&format!(
            "{doubling}const C30 = 'x';\nregister_rest_route('s', C0);"
        ));
        assert_eq!(
            found.routes.first().map(|r| r.route.as_str()),
            Some("/s/{…}")
        );
        assert!(found.cut);
        // Wide and empty: neither the depth nor the length of the value ends this one.
        let wide: String = ["A", "B", "C", "D"]
            .windows(2)
            .map(|pair| match pair {
                [name, next] => {
                    format!("const {name} = {};\n", vec![*next; 600].join("."))
                }
                _ => String::new(),
            })
            .collect();
        let found = read(&format!(
            "{wide}const D = '';\nregister_rest_route('s', A);"
        ));
        assert_eq!(
            found.routes.first().map(|r| r.route.as_str()),
            Some("/s/{…}")
        );
        assert!(found.cut);
        // A huge name, reached again and again.
        let found = read(&format!(
            "const A = {};\nconst B = {};\nconst C = {};\nregister_rest_route('s', A);",
            vec!["B"; 600].join("."),
            vec!["C"; 600].join("."),
            "N".repeat(1024 * 1024),
        ));
        assert_eq!(
            found.routes.first().map(|r| r.route.as_str()),
            Some("/s/{…}")
        );
        assert!(started.elapsed() < Duration::from_secs(3));
        // A huge class name, asked about at every property.
        let found = read(&format!(
            "class O extends Z {{}} class {} {{ function r() {{ $a = {}; $b = {}; register_rest_route('s', $a); }} }}",
            "N".repeat(512 * 1024),
            vec!["$b"; 600].join("."),
            vec!["$this->p"; 600].join("."),
        ));
        assert_eq!(
            found.routes.first().map(|r| r.route.as_str()),
            Some("/s/{…}")
        );
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn test_l1_values_are_followed_four_deep() {
        let chain = |length: usize| {
            let links: String = (1..length)
                .map(|n| format!("const C{n} = C{};\n", n + 1))
                .collect();
            read(&format!(
                "{links}const C{length} = 'x';\nregister_rest_route('s', C1);"
            ))
        };
        let four = chain(4);
        assert_eq!(four.routes.first().map(|r| r.route.as_str()), Some("/s/x"));
        assert!(!four.cut);
        let five = chain(5);
        assert_eq!(
            five.routes.first().map(|r| r.route.as_str()),
            Some("/s/{…}")
        );
        assert!(five.cut);
    }

    #[test]
    fn test_l2_a_file_of_brackets_ends_at_the_token_limit() {
        let started = Instant::now();
        let source = format!(
            "<?php register_rest_route('a','/b'); register_rest_route({}",
            "(".repeat(2 * 1024 * 1024)
        );
        let found = scan(Path::new("/p/a.php"), &source).expect("cut, not half typed");
        assert!(found.cut);
        assert_eq!(found.routes.len(), 1);
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn test_l3_the_text_kept_is_bounded() {
        let calls = "register_rest_route(NS, '/a');\n".repeat(10_000);
        let found = read(&format!("const NS = '{}';\n{calls}", "n".repeat(500)));
        let kept: usize = found
            .routes
            .iter()
            .map(|route| route.namespace.len() + route.route.len())
            .sum();
        assert!(kept > 0 && kept <= 1024 * 1024, "{kept}");
        assert!(found.cut);
    }

    #[test]
    fn test_the_rows_of_one_file_are_bounded() {
        let found = read(&"register_rest_route('a','/b');\n".repeat(10_001));
        assert_eq!(found.routes.len(), 10_000);
        assert!(found.cut);
    }

    #[test]
    fn test_a_long_value_is_not_shown() {
        let found = read(&format!(
            "register_rest_route('s','/{}',['callback'=>$a{}]);",
            "r".repeat(501),
            "->b".repeat(300),
        ));
        let route = found.routes.first().expect("a row");
        assert_eq!(route.route, "/s/{…}");
        assert_eq!(route.callback, Some(CallbackTarget::Unknown("{…}".into())));
        assert!(found.cut);
    }

    #[test]
    fn test_i9_wordpress_own_routes_are_not_listed() {
        let mut index = WordPressIndex::new();
        index.add_root(Path::new("/p"));
        for path in [
            "/p/wp-includes/rest-api.php",
            "/p/wp-admin/a.php",
            "/p/wp-content/plugins/shop/wp-includes/a.php",
        ] {
            index.index_source(
                PathBuf::from(path),
                "<?php register_rest_route('a','/b'); register_rest_route($a,$b);",
            );
        }
        let files: Vec<_> = index
            .rest_routes()
            .into_iter()
            .map(|route| route.file_path.to_path_buf())
            .collect();
        assert_eq!(
            files,
            [PathBuf::from(
                "/p/wp-content/plugins/shop/wp-includes/a.php"
            )]
        );
        assert_eq!(index.rest_not_read().calls, 1);
    }

    fn unread(source: &str) -> Vec<(String, String)> {
        routes(source)
            .into_iter()
            .map(|route| (source.to_string(), route.route))
            .collect()
    }

    /// Each source gives the one route with an unknown namespace.
    fn assert_namespace_unknown(sources: &[&str]) {
        let wrong: Vec<_> = sources
            .iter()
            .flat_map(|source| unread(source))
            .filter(|(_, route)| route != "/{…}/orders")
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
        for source in sources {
            assert_eq!(routes(source).len(), 1, "{source}");
        }
    }

    #[test]
    fn test_a_computed_callback_is_not_read_as_a_name() {
        for value in [
            "'can_'.$type",
            "[$this,'get_'.$type]",
            "function_exists('wc_can') ? 'wc_can' : '__return_true'",
            "array(Plugin::get('rest', VERSION),'index')",
            "static function () {} ?: 'x'",
            "[$this,'index','more']",
            "[$this->api,'index']",
        ] {
            let route = one(&format!(
                "class Orders {{ function r() {{ {} }} }}",
                call(&format!(
                    "['callback'=>{value},'permission_callback'=>{value}]"
                ))
            ));
            let unknown = CallbackTarget::Unknown(value.to_string());
            assert_eq!(route.callback, Some(unknown.clone()), "{value}");
            assert_eq!(route.permission, Permission::Callback(unknown), "{value}");
        }
    }

    #[test]
    fn test_a_callback_is_read_from_its_tokens() {
        let in_class = |value: &str| {
            one(&format!(
                "class Orders {{ function r() {{ {} }} }}",
                call(&format!("['callback'=>{value}]"))
            ))
            .callback
        };
        assert_eq!(
            in_class("[$this, /* v2 */ 'index']"),
            method("Orders", "index")
        );
        assert_eq!(in_class("[__CLASS__, 'index']"), method("Orders", "index"));
        assert_eq!(
            in_class(r"['Acme\\Orders', 'index']"),
            method(r"Acme\Orders", "index")
        );
        assert_eq!(
            in_class(r"array('Acme\\Orders', 'index')"),
            method(r"Acme\Orders", "index")
        );
        assert_eq!(
            in_class(r"'Acme\\Orders::index'"),
            function(r"Acme\Orders::index")
        );
        assert_eq!(
            in_class("function () use ($a): array { return []; }"),
            Some(CallbackTarget::Closure)
        );
    }

    #[test]
    fn test_an_empty_permission_callback_checks_nothing() {
        for value in [
            "null", "false", "FALSE", "''", "\"\"", "'0'", "\"0\"", "0", "[]", "array()",
        ] {
            let route = one(&call(&format!(
                "['callback'=>'c','permission_callback'=>{value}]"
            )));
            assert_eq!(route.permission, Permission::Missing, "{value}");
        }
        // Only the permission: a callback is shown as written.
        let route = one(&call("['callback'=>'0']"));
        assert_eq!(route.callback, function("0"));
    }

    #[test]
    fn test_what_a_child_class_may_replace_is_unknown() {
        let route = |class: &str| format!("register_rest_route('shop/v1','/'.{class});");
        for (head, member, read) in [
            ("abstract class B", "protected $base='';", "$this->base"),
            ("abstract class B", "const BASE='';", "static::BASE"),
            ("class B", "public $base='a';", "$this->base"),
            ("class B", "const BASE='a';", "static::BASE"),
        ] {
            let child = if head.starts_with("abstract") {
                ""
            } else {
                "class O extends \\B {}"
            };
            let source = format!(
                "{head} {{ {member} function r() {{ {} }} }} {child}",
                route(read)
            );
            assert_eq!(one(&source).route, "/shop/v1/{…}", "{source}");
        }
        // `private` of a parameter or of a hooked property does not reach the next member.
        for before in [
            "function __construct(private $x) {}",
            "private $x { get => 1; }",
            "private $x='y';",
            "private const X='y';",
        ] {
            let source = format!(
                "abstract class B {{ {before} protected $base='a'; function r() {{ {} }} }}",
                route("$this->base")
            );
            assert_eq!(one(&source).route, "/shop/v1/{…}", "{source}");
        }
        for (member, read) in [
            ("private $base='orders';", "$this->base"),
            ("private ?string $a='x', $base='orders';", "$this->base"),
            ("private const BASE='orders';", "static::BASE"),
            ("const BASE='orders';", "self::BASE"),
            ("const BASE='orders';", "B::BASE"),
        ] {
            let source = format!(
                "abstract class B {{ {member} function r() {{ {} }} }}",
                route(read)
            );
            assert_eq!(one(&source).route, "/shop/v1/orders", "{source}");
        }
    }

    #[test]
    fn test_a_value_that_holds_itself_is_unknown_once() {
        let found = read(
            "class A { private $base; function __construct() { $this->base = $this->base.'/orders'; }\n\
             function r() { register_rest_route('shop/v1', $this->base); } }",
        );
        assert_eq!(
            found.routes.first().map(|route| route.route.as_str()),
            Some("/shop/v1/{…}/orders")
        );
        assert!(!found.cut);
    }

    #[test]
    fn test_writes_that_do_not_look_like_one() {
        assert_namespace_unknown(&[
            "class A { private $ns='a'; function __construct($p) { foreach ($p as $k=>$v) { $this->$k = $v; } } function r() { register_rest_route($this->ns,'/orders'); } }",
            "class A { private $ns='a'; function s($k,$v) { $this->{$k} = $v; } function r() { register_rest_route($this->ns,'/orders'); } }",
            "$ns='a'; $f = function () use (&$ns) { $ns='b'; }; $f(); register_rest_route($ns,'/orders');",
            "class A { function __construct(private string|null $ns) { if (!$ns) { $this->ns='a'; } } function r() { register_rest_route($this->ns,'/orders'); } }",
            "if ($x) { class A { const NS='a'; } } else { class A { const NS='b'; } } register_rest_route(A::NS,'/orders');",
            "namespace X { class A { const NS='a'; } } namespace Y { class A { const NS='b'; } register_rest_route(A::NS,'/orders'); }",
            "$ns='a'; if ($x) [$ns] = f(); register_rest_route($ns,'/orders');",
            "$ns='a'; if ($x) {} else [$ns] = f(); register_rest_route($ns,'/orders');",
            "function r($args) { $ns='a'; extract($args); register_rest_route($ns,'/orders'); }",
            "$ns='a'; $$name = 'b'; register_rest_route($ns,'/orders');",
            "$ns='a'; ${'n'.'s'} = 'b'; register_rest_route($ns,'/orders');",
            "$ns='a'; function f() { global $ns; $ns='b'; } f(); register_rest_route($ns,'/orders');",
        ]);
        // Reading through these changes nothing.
        for source in [
            "$ns='shop/v1'; function f() { global $ns; echo $ns; } register_rest_route($ns,'/orders');",
            "$ns='shop/v1'; $f = function () use ($ns) {}; register_rest_route($ns,'/orders');",
            "$ns='shop/v1'; function f(&$ns) {} register_rest_route($ns,'/orders');",
            "$ns='shop/v1'; function f() { static $ns; $ns='b'; } register_rest_route($ns,'/orders');",
            "class A { private $ns='shop/v1'; function r($m) { $this->$m(); echo $this->{$m}; register_rest_route($this->ns,'/orders'); } }",
        ] {
            assert_eq!(one(source).route, "/shop/v1/orders", "{source}");
        }
    }

    #[test]
    fn test_the_guards_against_other_writes() {
        assert_namespace_unknown(&[
            "$ns='a'; $b = &$ns; register_rest_route($ns,'/orders');",
            "$ns='a'; $ns++; register_rest_route($ns,'/orders');",
            "$ns='a'; ++$ns; register_rest_route($ns,'/orders');",
            "$ns='a'; --$ns; register_rest_route($ns,'/orders');",
            "function r() { $ns='a'; global $ns; register_rest_route($ns,'/orders'); }",
            "function r() { $ns='a'; static $ns; register_rest_route($ns,'/orders'); }",
            "$ns='a'; try {} catch (E $ns) {} register_rest_route($ns,'/orders');",
            "$ns='a'; $f = fn ($ns) => 1; register_rest_route($ns,'/orders');",
            "$ns='a'; list($ns) = f(); register_rest_route($ns,'/orders');",
            "class A { function __construct(private $ns) { $this->ns='a'; } function r() { register_rest_route($this->ns,'/orders'); } }",
        ]);
    }

    #[test]
    fn test_the_rows_are_by_line() {
        let found = routes(
            "register_rest_route('s','/a',[\n\
             ['callback'=>function () {\n\
             register_rest_route('s','/inner');\n\
             }],\n\
             ['callback'=>'b'],\n\
             ]);",
        );
        let lines: Vec<_> = found.iter().map(|route| route.line).collect();
        assert_eq!(lines, [3, 4, 6]);
    }

    #[test]
    fn test_a_spread_after_a_key_may_replace_it() {
        let keys = "'methods'=>'POST','callback'=>'c','permission_callback'=>'can'";
        let route = one(&call(&format!("[{keys}, ...$common]")));
        assert_eq!(
            (route.method, route.callback, route.permission),
            (RestMethod::Unknown, None, Permission::Unknown)
        );
        let route = one(&call(&format!("[...$common, {keys}]")));
        assert_eq!(
            (route.method, route.callback, route.permission),
            (RestMethod::Post, function("c"), allowed("can"))
        );
    }

    #[test]
    fn test_a_callback_key_before_a_spread_still_makes_one_endpoint() {
        let route = one(&call("['callback'=>'c', ['methods'=>'GET'], ...$common]"));
        assert_eq!(route.method, RestMethod::Unknown);
    }

    #[test]
    fn test_nested_callbacks_are_not_copied_again_and_again() {
        let started = Instant::now();
        let found = read(&format!(
            "{}{}",
            "register_rest_route('a','b',['callback'=>x(".repeat(20_000),
            ")]);".repeat(20_000)
        ));
        assert!(!found.routes.is_empty());
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn test_a_property_written_through_another_variable() {
        assert_namespace_unknown(&[
            "class A { private $ns='a'; static function make() { $i = new self; $i->ns = 'b'; return $i; } function r() { register_rest_route($this->ns,'/orders'); } }",
            "class A { private static $one; private $ns='a'; static function make() { self::$one = new self; self::$one->ns = 'b'; } function r() { register_rest_route($this->ns,'/orders'); } }",
            "class A { public $ns='a'; function r() { register_rest_route($this->ns,'/orders'); } } $a = new A; $a->ns = 'b'; $a->r();",
            "class A { public $ns='a'; function r() { register_rest_route($this->ns,'/orders'); } } $a = new A; ++$a->ns; $a->r();",
            "class A { public $ns='a'; function r() { register_rest_route($this->ns,'/orders'); } } $a = new A; [$a->ns] = f(); $a->r();",
            // A static property is never read as a value.
            "class A { private static $ns='a'; static function r() { self::$ns = 'b'; register_rest_route(self::$ns,'/orders'); } }",
        ]);
        let reads = "class A { private $ns='shop/v1'; function r($o) { echo $o->ns; $o->ns(); register_rest_route($this->ns,'/orders'); } }";
        assert_eq!(one(reads).route, "/shop/v1/orders");
    }

    #[test]
    fn test_a_trait_cannot_tell_what_its_user_gives_it() {
        let source = "trait T { private $base='a'; function r() { register_rest_route('shop/v1','/'.$this->base); } } class A { use T; function __construct() { $this->base='b'; } }";
        assert_eq!(one(source).route, "/shop/v1/{…}");
        for (member, read, route) in [
            ("private const B='a';", "static::B", "/shop/v1/{…}"),
            ("const B='a';", "self::B", "/shop/v1/{…}"),
            ("private const B='a';", "self::B", "/shop/v1/a"),
        ] {
            let source = format!(
                "trait T {{ {member} function r() {{ register_rest_route('shop/v1','/'.{read}); }} }}"
            );
            assert_eq!(one(&source).route, route, "{source}");
        }
    }

    #[test]
    fn test_a_key_that_cannot_be_read_may_replace_the_ones_before() {
        let keys = "'methods'=>'GET','callback'=>'c','permission_callback'=>'p'";
        for unreadable in ["self::KEY=>'x'", "$key=>'x'"] {
            let route = one(&call(&format!("[{keys}, {unreadable}]")));
            assert_eq!(
                (route.method, route.callback, route.permission),
                (RestMethod::Unknown, None, Permission::Unknown),
                "{unreadable}"
            );
        }
        let route = one(&call(
            "['callback'=>'c', ['methods'=>'GET'], self::KEY=>'x']",
        ));
        assert_eq!(route.method, RestMethod::Unknown);
    }

    #[test]
    fn test_a_write_through_globals() {
        assert_namespace_unknown(&[
            "$ns='a'; function f() { $GLOBALS['ns'] = 'b'; } f(); register_rest_route($ns,'/orders');",
            "$ns='a'; function f($k) { $GLOBALS[$k] = 'b'; } f('ns'); register_rest_route($ns,'/orders');",
            "$ns='a'; function f() { [$GLOBALS['ns']] = g(); } f(); register_rest_route($ns,'/orders');",
            "$ns='a'; function f($s) { $GLOBALS['n'.$s] = 'b'; } f('s'); register_rest_route($ns,'/orders');",
        ]);
        let other = "$GLOBALS['shop'] = new Shop(); echo $GLOBALS[$k]; $ns='shop/v1'; register_rest_route($ns,'/orders');";
        assert_eq!(one(other).route, "/shop/v1/orders");
    }

    #[test]
    fn test_a_parent_of_the_same_short_name_is_not_the_class() {
        let source = "namespace Shop; class Controller extends \\Acme\\Controller { protected $base='orders'; function r() { register_rest_route('shop/v1','/'.$this->base); } }";
        assert_eq!(one(source).route, "/shop/v1/orders");
        let child = format!("{source} class Child extends Controller {{}}");
        assert_eq!(one(&child).route, "/shop/v1/{…}");
    }

    #[test]
    fn test_a_file_never_read_through_says_so() {
        let mut index = WordPressIndex::new();
        let mut save = |source: &str| {
            index.index_source(PathBuf::from("/p/a.php"), source);
            (index.rest_routes().len(), index.rest_not_read().cut_files)
        };
        assert_eq!(save("<?php register_rest_route('a','/b'"), (0, 1));
        assert_eq!(save("<?php register_rest_route('a','/b');"), (1, 0));
        assert_eq!(save("<?php register_rest_route('a','/b'"), (1, 0));
    }
}
