//! Zenith: agent tab detection for the terminal (plan: terminal agent tab, chunk C1).
//!
//! Pure logic, no UI. AI CLIs such as Claude Code put a status glyph and a session name in the
//! terminal title (OSC 0/2). The title is untrusted program output, so every string that leaves
//! this module went through [`sanitize`]: input capped at 512 bytes before any scan, control,
//! bidi, zero-width and tag characters dropped, whitespace collapsed. No regex, no allocation
//! beyond the 512-byte cap, no indexing that can panic.

use unicode_segmentation::UnicodeSegmentation as _;

/// What the agent is doing, as far as the title glyph says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentState {
    Idle,
    Working,
}

/// A title that carries a known agent glyph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentTitle {
    pub state: AgentState,
    /// Sanitised session name; may be empty, or the placeholder `Claude Code`.
    pub name: String,
}

/// The one place the glyph set lives (inclusive `char` ranges). Captured from Claude Code
/// v2.1.337: idle `✳`; working `◐ ◑` (◒ ◓ assumed). The Braille spinner range U+2800-28FF is
/// deliberately absent (not in the capture; npm/ora/cargo spinners would show as agent tabs).
/// Re-add it here, in this one table, after a capture of a program that needs it.
pub const GLYPHS: &[(char, char, AgentState)] = &[
    ('\u{2733}', '\u{2733}', AgentState::Idle),
    ('\u{25D0}', '\u{25D3}', AgentState::Working),
];

/// Longest input any function here scans, in bytes.
pub const MAX_INPUT_BYTES: usize = 512;
/// Longest tab label, in grapheme clusters (before the ellipsis).
pub const MAX_NAME_GRAPHEMES: usize = 28;
/// The title Claude Code shows before it has named the session.
const PLACEHOLDER_NAME: &str = "Claude Code";

fn cap_input(s: &str) -> &str {
    let mut end = s.len().min(MAX_INPUT_BYTES);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn glyph_state(c: char) -> Option<AgentState> {
    GLYPHS
        .iter()
        .find(|(lo, hi, _)| (*lo..=*hi).contains(&c))
        .map(|(_, _, state)| *state)
}

/// Characters that are dropped outright (controls are handled by `char::is_control`): line and
/// paragraph separators plus the Unicode Default_Ignorable_Code_Point set, except U+FE0E/FE0F
/// (text/emoji presentation selectors, which real titles use).
fn is_invisible(c: char) -> bool {
    matches!(c,
        '\u{00AD}' // soft hyphen
        | '\u{034F}' // combining grapheme joiner
        | '\u{061C}' // Arabic letter mark
        | '\u{115F}' | '\u{1160}' // Hangul fillers
        | '\u{17B4}' | '\u{17B5}' // Khmer inherent vowels
        | '\u{180B}'..='\u{180F}' // Mongolian variation selectors, vowel separator
        | '\u{200B}'..='\u{200F}' // zero-width space/joiners, LRM, RLM
        | '\u{2028}' | '\u{2029}' // line and paragraph separators
        | '\u{202A}'..='\u{202E}' // bidi embeddings and overrides
        | '\u{2060}'..='\u{206F}' // word joiner, invisible operators, bidi isolates, deprecated
        | '\u{3164}' | '\u{FFA0}' // Hangul fillers
        | '\u{FE00}'..='\u{FE0D}' // variation selectors 1-14
        | '\u{FEFF}' // BOM / zero-width no-break space
        | '\u{FFF0}'..='\u{FFFB}' // unassigned, interlinear annotation
        | '\u{1BCA0}'..='\u{1BCA3}' // shorthand format controls
        | '\u{1D173}'..='\u{1D17A}' // musical format controls
        | '\u{E0000}'..='\u{E0FFF}' // tag characters, variation selectors supplement
    )
}

/// Marks that attach to the previous character (combining marks, selectors, skin tones, tags).
fn is_extend(c: char) -> bool {
    matches!(c,
        '\u{0300}'..='\u{036F}'
        | '\u{1AB0}'..='\u{1AFF}'
        | '\u{1DC0}'..='\u{1DFF}'
        | '\u{20D0}'..='\u{20FF}'
        | '\u{FE00}'..='\u{FE0F}'
        | '\u{FE20}'..='\u{FE2F}'
        | '\u{1F3FB}'..='\u{1F3FF}'
        | '\u{E0020}'..='\u{E007F}'
        | '\u{E0100}'..='\u{E01EF}'
    )
}

/// Most extend marks kept in a row; the rest are dropped (stops stacked-mark "zalgo" titles).
const MAX_MARK_RUN: usize = 4;
/// Most chars kept in one grapheme cluster (a Devanagari conjunct is ~6; stacked Thai or
/// Indic marks that [`MAX_MARK_RUN`] does not see are cut here).
const MAX_CLUSTER_CHARS: usize = 8;

/// Cleans untrusted text for display: caps the input at [`MAX_INPUT_BYTES`] first, drops
/// controls (C0, C1, DEL, ESC), bidi, zero-width, default-ignorable and separator characters,
/// keeps at most [`MAX_MARK_RUN`] combining marks in a row and [`MAX_CLUSTER_CHARS`] chars per
/// grapheme cluster, turns every run of whitespace into one space and trims.
pub fn sanitize(raw: &str) -> String {
    let raw = cap_input(raw);
    let mut out = String::with_capacity(raw.len());
    let mut pending_space = false;
    let mut mark_run = 0;
    for c in raw.chars() {
        // U+0085 (NEL) is a C1 control and is dropped below, not treated as a space.
        if c != '\u{85}' && (c.is_whitespace() && !is_invisible(c)) {
            pending_space = true;
        } else if c.is_control() || is_invisible(c) {
            continue;
        } else {
            if pending_space && !out.is_empty() {
                out.push(' ');
                mark_run = 0;
            }
            pending_space = false;
            if is_extend(c) {
                mark_run += 1;
                if mark_run > MAX_MARK_RUN {
                    continue;
                }
            } else {
                mark_run = 0;
            }
            out.push(c);
        }
    }
    // Second pass over at most 512 bytes: bound every grapheme cluster.
    let mut bounded = String::with_capacity(out.len());
    for cluster in out.graphemes(true) {
        bounded.extend(cluster.chars().take(MAX_CLUSTER_CHARS));
    }
    bounded
}

/// Parses a terminal title. `Some` only when it starts with a glyph from [`GLYPHS`] followed by
/// a space or the end of the title (one optional U+FE0E/FE0F selector may sit between). An
/// empty title (Claude's reset on exit) is `None`.
pub fn parse_title(raw: &str) -> Option<AgentTitle> {
    let raw = cap_input(raw);
    let glyph = raw.chars().next()?;
    let state = glyph_state(glyph)?;
    let rest = &raw[glyph.len_utf8()..];
    let rest = rest.strip_prefix(['\u{FE0E}', '\u{FE0F}']).unwrap_or(rest);
    if !rest.chars().next().is_none_or(char::is_whitespace) {
        return None;
    }
    Some(AgentTitle {
        state,
        name: sanitize(rest),
    })
}

/// The tab label for an agent: the session name, or the cwd folder name when the name is empty
/// or the placeholder `Claude Code`; at most [`MAX_NAME_GRAPHEMES`] clusters then `…`.
pub fn display_name(name: &str, cwd_folder: &str) -> String {
    let chosen = chosen_name(name, cwd_folder);
    let cut = chosen
        .grapheme_indices(true)
        .nth(MAX_NAME_GRAPHEMES)
        .map(|(i, _)| i);
    match cut {
        Some(cut) => format!("{}…", &chosen[..cut]),
        None => chosen,
    }
}

/// The sanitised session name, or the sanitised cwd folder when the name shows nothing (empty,
/// only marks, selectors or U+2800) or is the placeholder `Claude Code`. Not truncated.
fn chosen_name(name: &str, cwd_folder: &str) -> String {
    let name = sanitize(name);
    let blank = name
        .chars()
        .all(|c| c == ' ' || c == '\u{2800}' || is_extend(c) || is_invisible(c));
    if blank || name == PLACEHOLDER_NAME {
        sanitize(cwd_folder)
    } else {
        name
    }
}

/// Which agent is in the foreground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentKind {
    Claude,
    Codex,
    Gemini,
    Agy,
    Unknown,
}

fn basename(cmd: &str) -> &str {
    let cmd = cmd.trim_end_matches(['/', '\\']);
    cmd.rsplit(['/', '\\']).next().unwrap_or(cmd)
}

/// Basename, one leading `-` (login shell) and a trailing `.exe` removed.
fn command_name(cmd: &str) -> &str {
    let name = basename(cmd);
    let name = name.strip_prefix('-').unwrap_or(name);
    match name.get(name.len().saturating_sub(4)..) {
        Some(tail) if tail.eq_ignore_ascii_case(".exe") => &name[..name.len() - 4],
        _ => name,
    }
}

/// `command_name` (taken first, so a long path keeps its real basename) capped at
/// [`MAX_INPUT_BYTES`], compared ASCII case-insensitively
/// against `list` (no allocation).
fn command_is(cmd: &str, list: &[&str]) -> bool {
    let name = cap_input(command_name(cmd));
    list.iter().any(|known| name.eq_ignore_ascii_case(known))
}

const SHELLS: &[&str] = &[
    "zsh",
    "bash",
    "fish",
    "sh",
    "dash",
    "nu",
    "pwsh",
    "ksh",
    "tcsh",
    "csh",
    "powershell",
    "cmd",
    "xonsh",
    "elvish",
];

impl AgentKind {
    /// `name` is the foreground process name, `argv` its arguments (argv[0] may be included).
    /// An npm install runs as `node .../claude-code/cli.js`, which shows up as `cli`, and `npx`
    /// runs it behind `npm exec`: the npm package in either place also means Claude.
    pub fn detect(name: &str, argv: &[String]) -> AgentKind {
        for (names, kind) in [
            (&["claude", "claude-code"][..], AgentKind::Claude),
            (&["codex"][..], AgentKind::Codex),
            (&["gemini"][..], AgentKind::Gemini),
            (&["agy"][..], AgentKind::Agy),
        ] {
            if command_is(name, names) {
                return kind;
            }
        }
        if node_runs_claude_package(name, argv) || npm_execs_claude_package(argv) {
            AgentKind::Claude
        } else {
            AgentKind::Unknown
        }
    }
}

/// Whether the script `node` or `bun` runs is a file of Claude's npm package. Any other program
/// given such a file, as an editor is, is not Claude.
fn node_runs_claude_package(name: &str, argv: &[String]) -> bool {
    let is_node = |program: &str| command_is(program, &["node", "bun"]);
    let arguments = match argv.split_first() {
        Some((program, arguments)) if is_node(program) => arguments,
        _ if is_node(name) => argv,
        _ => return false,
    };
    // The script is the first argument that is no option; later ones are only its input.
    let script = arguments
        .iter()
        .take(8)
        .find(|argument| !argument.starts_with('-'));
    script.is_some_and(|script| {
        // The npm package, not any folder called claude-code.
        let mut segments = cap_input(script).split(['/', '\\']);
        segments.any(|segment| segment == "@anthropic-ai") && segments.next() == Some("claude-code")
    })
}

/// `npm exec @anthropic-ai/claude-code`, which is what `npx` shows: npm names itself so in one
/// argument, so the words are read, however they are split.
fn npm_execs_claude_package(argv: &[String]) -> bool {
    let mut words = argv
        .iter()
        .take(8)
        .flat_map(|argument| cap_input(argument).split_whitespace());
    words.next().is_some_and(|word| command_is(word, &["npm"]))
        && words.next() == Some("exec")
        && words.next().is_some_and(|package| {
            package
                .strip_prefix("@anthropic-ai/claude-code")
                .is_some_and(|version| version.is_empty() || version.starts_with('@'))
        })
}

/// True for an interactive shell (`-zsh` login shells included).
pub fn is_shell(cmd: &str) -> bool {
    command_is(cmd, SHELLS)
}

/// The agent tab shows only for a title with a known glyph, a non-shell foreground command (a
/// shell means the agent exited and the title is stale) and a terminal that is not a task.
pub fn should_show(title: Option<&AgentTitle>, foreground_cmd: &str, is_task: bool) -> bool {
    title.is_some() && !is_task && !is_shell(foreground_cmd)
}

// ---- UI (chunk C2): tab label, state dot, tab-switcher text ----

use std::collections::HashMap;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Div, ElementId, EntityId, Global, Hsla, Role,
    SharedString, pulsating_between,
};
use theme::ActiveTheme as _;
use ui::prelude::*;
use workspace::item::ItemEvent;
use zenith_ui::{Tone, ZTooltip, tokens};

use crate::TerminalView;

mod close_guard;
mod quit_guard;

/// Set by [`init`]. Without it every hook below is a no-op, so upstream's tests see Zed's tabs.
struct AgentTabsEnabled;

impl Global for AgentTabsEnabled {}

/// Test seam: the foreground command of every terminal (a test terminal has no real process).
#[cfg(test)]
struct TestForeground(Option<String>);

#[cfg(test)]
impl Global for TestForeground {}

/// Per-view tracking, kept here so the view needs no new field. An ordinary terminal never has an
/// entry; an entry is removed when the view is released.
///
/// Waiting never touches upstream's `has_bell`: `is_dirty` reads it, and a dirty terminal makes
/// Cmd-Q and Close All ask "save all changes?". The orange tag is the only indicator.
#[derive(Default)]
struct Tracked(HashMap<EntityId, ViewState>);

impl Global for Tracked {}

#[derive(Default)]
struct ViewState {
    /// What the tab last showed; changes are detected against it.
    last: Option<Snapshot>,
    /// The last raw (capped) title: only a changed title re-pins, so a breadcrumb toggle does not.
    title: Option<String>,
    /// Foreground command at the last title change. A different command later (the agent died,
    /// a shell, `vim`) hides the tab until the next title change: a stale glyph title must not
    /// decorate another program. Cosmetic only, never a trust input. Behind `ssh` or `tmux` the
    /// pin is `ssh`/`tmux`, so a stale remote title can decorate a remote program.
    pin: Option<String>,
    /// The agent went from working to idle while nobody looked at the tab. Cleared when the tab
    /// gains focus, the agent works again, the title resets or the pin drops the agent.
    waiting: bool,
}

/// Turns the agent tab on and keeps the tab fresh when the title or the foreground process
/// changes. Called from `zenith::init` (feature `terminal_agent_tabs`).
pub fn init(cx: &mut App) {
    cx.set_global(AgentTabsEnabled);
    cx.set_global(Tracked::default());
    cx.set_global(workspace::ZenithCloseGuard(quit_guard::check));
    close_guard::init(cx);
    cx.observe_new(|view: &mut TerminalView, window: Option<&mut Window>, cx| {
        let id = cx.entity_id();
        cx.on_release(move |_, cx| {
            cx.default_global::<Tracked>().0.remove(&id);
        })
        .detach();
        // Listening to the view (not the terminal) survives `set_terminal` swapping the
        // terminal: the view re-emits the title event as `UpdateBreadcrumbs` and a process
        // change as `UpdateTab`.
        match window {
            Some(window) => {
                cx.subscribe_in(
                    &cx.entity(),
                    &*window,
                    |view, _, event: &ItemEvent, window, cx| {
                        on_item_event(view, event, Some(&*window), cx)
                    },
                )
                .detach();
                // The user looked at the tab: the wait is over.
                cx.on_focus_in(&view.focus_handle.clone(), window, |view, window, cx| {
                    let id = cx.entity_id();
                    if let Some(st) = cx.default_global::<Tracked>().0.get_mut(&id) {
                        st.waiting = false;
                    }
                    refresh(view, false, Some(&*window), cx);
                })
                .detach();
            }
            None => cx
                .subscribe_self(|view, event: &ItemEvent, cx| on_item_event(view, event, None, cx))
                .detach(),
        }
    })
    .detach();
}

fn on_item_event(
    view: &mut TerminalView,
    event: &ItemEvent,
    window: Option<&Window>,
    cx: &mut Context<TerminalView>,
) {
    match event {
        ItemEvent::UpdateBreadcrumbs => refresh(view, true, window, cx),
        ItemEvent::UpdateTab => refresh(view, false, window, cx),
        _ => {}
    }
}

/// Re-evaluates one view. O(1) and idempotent: `UpdateTab` goes out only when the snapshot
/// changed, so a program flipping the title at frame rate costs one tab update per flip and
/// nothing grows.
fn refresh(
    view: &mut TerminalView,
    breadcrumbs: bool,
    window: Option<&Window>,
    cx: &mut Context<TerminalView>,
) {
    let id = cx.entity_id();
    let detected = detect(view, cx);
    // An ordinary terminal has no entry: no map write per wakeup.
    let known = cx
        .try_global::<Tracked>()
        .is_some_and(|tracked| tracked.0.contains_key(&id));
    if detected.is_none() && !known {
        return;
    }
    let mut st = cx
        .default_global::<Tracked>()
        .0
        .remove(&id)
        .unwrap_or_default();
    // Only a changed title is a title event (a breadcrumb setting toggle re-emits the same one).
    let raw = cap_input(&view.terminal().read(cx).breadcrumb_text);
    let title_event = breadcrumbs && st.title.as_deref() != Some(raw);
    if title_event {
        st.title = Some(raw.to_string());
    }
    if title_event || st.pin.is_none() {
        st.pin = detected.as_ref().map(|(_, command)| command.clone());
    }
    let shown = detected.filter(|(_, command)| st.pin.as_deref() == Some(command.as_str()));
    match shown.as_ref().map(|(title, _)| title.state) {
        Some(AgentState::Idle) => {
            let was_working = st
                .last
                .as_ref()
                .is_some_and(|last| last.state == AgentState::Working);
            // A tab the user is looking at needs no nag; one in an inactive window (Alt-Tab to
            // another app) does, and the focus-in on return clears it.
            let focused = window
                .is_some_and(|w| w.is_window_active() && view.focus_handle.contains_focused(w, cx));
            if was_working && !focused {
                st.waiting = true;
            }
        }
        // Working again, or the agent is gone: the wait is over.
        _ => st.waiting = false,
    }
    let now = shown.map(|(title, command)| build(view, title, &command, st.waiting, cx));
    if now != st.last {
        st.last = now;
        cx.emit(ItemEvent::UpdateTab);
    }
    if st.last.is_some() || st.pin.is_some() {
        cx.global_mut::<Tracked>().0.insert(id, st);
    }
}

/// What the tab shows for an agent terminal. Equal snapshots render the same tab.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Snapshot {
    kind: AgentKind,
    state: AgentState,
    /// Label part, cut to [`MAX_NAME_GRAPHEMES`]; empty when there is no name at all.
    name: String,
    /// The whole sanitised name, for the tooltip and the screen reader.
    full_name: String,
    /// Idle after working while nobody looked: the agent waits for the user.
    waiting: bool,
}

impl Snapshot {
    /// The dot the tab shows: `None` for a plain idle agent.
    fn dot(&self) -> Option<Dot> {
        dot_for(self.state, self.waiting)
    }

    /// The hover tooltip for the dot, e.g. `Claude is working`; `None` without a dot.
    fn dot_tooltip(&self) -> Option<String> {
        self.dot().map(|dot| tooltip_for(self.kind, dot))
    }

    /// The state as a word, `Waiting` included.
    fn word(&self) -> &'static str {
        if self.waiting {
            "Waiting"
        } else {
            state_word(self.state)
        }
    }

    fn kind_word(&self) -> &'static str {
        match self.kind {
            AgentKind::Claude => "claude",
            AgentKind::Codex => "codex",
            AgentKind::Gemini => "gemini",
            AgentKind::Agy => "agy",
            AgentKind::Unknown => "agent",
        }
    }

    fn kind_title(&self) -> &'static str {
        match self.kind {
            AgentKind::Claude => "Claude Code",
            AgentKind::Codex => "Codex",
            AgentKind::Gemini => "Gemini",
            AgentKind::Agy => "Agy",
            AgentKind::Unknown => "Agent",
        }
    }

    fn label(&self) -> String {
        if self.name.is_empty() {
            self.kind_word().to_string()
        } else {
            format!("{} · {}", self.kind_word(), self.name)
        }
    }

    /// `Claude Code · <name> · Running`: the tab switcher, the screen reader and the tooltip.
    fn text(&self) -> String {
        let state = self.word();
        if self.full_name.is_empty() {
            format!("{} · {state}", self.kind_title())
        } else {
            format!("{} · {} · {state}", self.kind_title(), self.full_name)
        }
    }
}

/// The state as a word (a state is never shown by colour alone).
fn state_word(state: AgentState) -> &'static str {
    match state {
        AgentState::Working => "Running",
        AgentState::Idle => "Idle",
    }
}

/// The state dot on an agent tab. The words live in the tooltip, the screen reader label and
/// the tab switcher, so the dot is never the only channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dot {
    /// Blue, pulsing.
    Running,
    /// Amber, static.
    Waiting,
}

/// Idle shows no dot; `waiting` wins over the (idle) state.
fn dot_for(state: AgentState, waiting: bool) -> Option<Dot> {
    if waiting {
        Some(Dot::Waiting)
    } else if state == AgentState::Working {
        Some(Dot::Running)
    } else {
        None
    }
}

fn tooltip_for(kind: AgentKind, dot: Dot) -> String {
    let who = match kind {
        AgentKind::Claude => "Claude",
        AgentKind::Codex => "Codex",
        AgentKind::Gemini => "Gemini",
        AgentKind::Agy => "Agy",
        AgentKind::Unknown => "The agent",
    };
    match dot {
        Dot::Running => format!("{who} is working"),
        Dot::Waiting => format!("{who} is waiting for you"),
    }
}

fn dot_color(dot: Dot, theme: &theme::Theme) -> Hsla {
    match dot {
        Dot::Running => tokens::rgb(tokens::PRIMARY),
        Dot::Waiting => Tone::Agent.mark(theme),
    }
}

/// Slowest redraw rate of the pulse: enough for a 1.6 s fade, and it cuts the per-frame
/// re-render of the tab bar while an agent runs.
const PULSE_MAX_FPS: f32 = 30.;
/// Lowest opacity of the breathing dot.
const PULSE_MIN_OPACITY: f32 = 0.4;

/// Whether the dot animates. Off under `App::reduce_motion`: gpui would otherwise freeze the
/// dot at the start of the sine (about 0.7 opacity), dimmer than the static Waiting dot.
fn pulse_animates(reduce_motion: bool) -> bool {
    !reduce_motion
}

/// The Running dot: slow breathing, opacity 1.0 to 0.4 over `DUR_PULSE` (1.6 s, sine-eased,
/// capped at [`PULSE_MAX_FPS`]), or the plain full-opacity dot under reduced motion. The one
/// place to gate or retune the pulse. Built here, not on `zenith_ui::StatusDot`: that dot takes
/// its colour from a `Tone` (Running is `tokens::PRIMARY`, no tone matches), is 8 px not 7, has
/// no frame cap and a 0.6 floor.
fn pulse(dot: Div, id: impl Into<ElementId>, cx: &App) -> AnyElement {
    if !pulse_animates(cx.reduce_motion()) {
        return dot.into_any_element();
    }
    dot.with_animation(
        id,
        Animation::new(tokens::DUR_PULSE)
            .repeat()
            .with_easing(pulsating_between(PULSE_MIN_OPACITY, 1.))
            .with_max_fps(PULSE_MAX_FPS),
        |el, t| el.opacity(t),
    )
    .into_any_element()
}

fn foreground(terminal: &terminal::Terminal, cx: &App) -> Option<String> {
    #[cfg(test)]
    if let Some(over) = cx.try_global::<TestForeground>() {
        return over.0.clone();
    }
    let _ = cx;
    terminal.foreground_process_command_name()
}

/// The title, the foreground command and the gate of [`should_show`]; `None` for an ordinary
/// terminal tab (or when [`init`] has not run, the title has no agent glyph, the foreground
/// process is unknown or a shell, or the terminal runs a task). Ignores the pin.
fn detect(view: &TerminalView, cx: &App) -> Option<(AgentTitle, String)> {
    if !cx.has_global::<AgentTabsEnabled>() {
        return None;
    }
    let terminal = view.terminal().read(cx);
    let title = parse_title(&terminal.breadcrumb_text)?;
    let command = foreground(terminal, cx)?;
    should_show(Some(&title), &command, terminal.task().is_some()).then_some((title, command))
}

fn build(
    view: &TerminalView,
    title: AgentTitle,
    command: &str,
    waiting: bool,
    cx: &App,
) -> Snapshot {
    let terminal = view.terminal().read(cx);
    let folder = terminal
        .working_directory()
        .and_then(|dir| dir.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    Snapshot {
        kind: AgentKind::detect(command, &[]),
        state: title.state,
        name: display_name(&title.name, &folder),
        full_name: chosen_name(&title.name, &folder),
        waiting: waiting && title.state == AgentState::Idle,
    }
}

/// The agent tab state of `view`, or `None` for an ordinary terminal tab or one whose pinned
/// foreground command changed since the last title.
fn snapshot(view: &TerminalView, cx: &App) -> Option<Snapshot> {
    let (title, command) = detect(view, cx)?;
    let st = cx
        .try_global::<Tracked>()
        .and_then(|tracked| tracked.0.get(&view.self_handle.entity_id()));
    if st.is_some_and(|st| st.pin.as_deref().is_some_and(|pin| pin != command)) {
        return None;
    }
    Some(build(
        view,
        title,
        &command,
        st.is_some_and(|st| st.waiting),
        cx,
    ))
}

/// Claude Code runs as `claude`, `node`, `bun` or a version-named binary (`2.1.34`). Anything
/// else with the same kind of title, such as `ssh`, is not a session on this computer.
pub(crate) fn runs_claude(command: &str) -> bool {
    command_is(command, &["claude", "claude-code", "node", "bun"])
        || command_name(command).starts_with(|first: char| first.is_ascii_digit())
}

/// The name of the agent session in front, by its title.
pub(crate) fn session_name(view: &TerminalView, cx: &App) -> Option<String> {
    Some(snapshot(view, cx)?.name)
}

/// Tab title, icon and icon colour: an agent tab gets the orange bot and `claude · <name>`
/// (a user's custom title still wins the text); anything else comes back unchanged.
pub fn label(
    view: &TerminalView,
    title: String,
    icon: IconName,
    icon_color: Color,
    cx: &App,
) -> (SharedString, IconName, Color) {
    let agent = snapshot(view, cx).map(|agent| agent.label());
    // Or the one that ran here before the restart (mockup 36c).
    let resumable = || crate::zenith_restore_text::session(view.self_handle.entity_id(), cx);
    let Some(agent) = agent.or_else(|| Some(resumable()?.tab_label())) else {
        return (title.into(), icon, icon_color);
    };
    let custom = view
        .custom_title
        .as_ref()
        .is_some_and(|title| !title.trim().is_empty());
    let title = if custom { title } else { agent };
    (
        title.into(),
        IconName::ZenithBot,
        Color::Custom(tokens::agent_for(cx.theme())),
    )
}

/// The state dot after the label: a pulsing blue dot for `Running`, a static amber one for
/// `Waiting`. Idle has none (the text for a screen reader says "Idle"). No visible words: the
/// tooltip says "Claude is working" / "Claude is waiting for you" and the accessible label is
/// the full tab text.
pub fn tag(view: &TerminalView, cx: &App) -> Option<impl IntoElement> {
    let agent = snapshot(view, cx)?;
    let dot = agent.dot()?;
    let id = view.self_handle.entity_id();
    let mark = div()
        .size(px(7.))
        .flex_none()
        .rounded_full()
        .bg(dot_color(dot, cx.theme()));
    let mark = match dot {
        Dot::Running => pulse(mark, ("agent-tab-pulse", id), cx),
        Dot::Waiting => mark.into_any_element(),
    };
    Some(
        h_flex()
            .id(("agent-tab-state", id))
            .flex_none()
            .size(px(16.))
            .items_center()
            .justify_center()
            .role(Role::Status)
            .aria_label(agent.text())
            .tooltip(ZTooltip::text(agent.dot_tooltip()?))
            .child(mark),
    )
}

/// Text for the tab switcher and screen readers; `None` when this is not an agent tab.
pub fn text(view: &TerminalView, cx: &App) -> Option<SharedString> {
    snapshot(view, cx).map(|agent| agent.text().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(raw: &str) -> AgentTitle {
        parse_title(raw).expect("expected an agent title")
    }

    #[test]
    fn only_names_claude_code_runs_under_count_as_claude() {
        for command in ["claude", "/opt/bin/node", "bun", "2.1.34"] {
            assert!(runs_claude(command), "{command}");
        }
        for command in ["ssh", "codex", "gemini", "tmux", ""] {
            assert!(!runs_claude(command), "{command}");
        }
    }

    #[test]
    fn claude_idle_glyph_parses_as_idle() {
        assert_eq!(
            title("✳ Implement separate config"),
            AgentTitle {
                state: AgentState::Idle,
                name: "Implement separate config".into()
            }
        );
    }

    #[test]
    fn braille_spinner_is_not_an_agent_title() {
        for glyph in ['\u{2800}', '\u{280B}', '\u{2819}', '\u{28FF}'] {
            assert_eq!(parse_title(&format!("{glyph} Build")), None, "{glyph:?}");
        }
    }

    #[test]
    fn variation_selector_after_glyph_is_accepted() {
        let t = title("✳\u{FE0F} Fix tests");
        assert_eq!((t.state, t.name.as_str()), (AgentState::Idle, "Fix tests"));
        assert_eq!(title("◐\u{FE0E}").state, AgentState::Working);
        assert_eq!(parse_title("✳\u{FE0F}x"), None);
        assert_eq!(parse_title("✳\u{FE0F}\u{FE0F} x"), None);
    }

    #[test]
    fn sanitize_limits_stacked_combining_marks() {
        let zalgo = format!("a{}", "\u{301}".repeat(200));
        assert_eq!(display_name(&zalgo, "f").chars().count(), 5);
        assert_eq!(
            sanitize(&"a\u{301}b\u{301}".repeat(3)),
            "a\u{301}b\u{301}".repeat(3)
        );
    }

    #[test]
    fn long_marks_in_one_cluster_are_bounded() {
        let stacked = format!("a{}", "\u{301}\u{301}\u{301}\u{301}\u{E49}".repeat(46));
        let clean = sanitize(&stacked);
        assert!(clean.chars().count() <= 1 + 8, "{}", clean.chars().count());
        assert!(display_name(&stacked, "f").chars().count() <= 10);
        let thai = sanitize(&format!("ส{}", "\u{E49}".repeat(100)));
        assert!(thai.chars().count() <= 8, "{}", thai.chars().count());
        // A real Devanagari conjunct and a Thai syllable survive whole.
        assert_eq!(sanitize("क्ष्म्य"), "क्ष्म्य");
        assert_eq!(sanitize("ที่"), "ที่");
    }

    #[test]
    fn invisibles_between_marks_do_not_reset_the_mark_run() {
        let s = format!("a{}", "\u{301}\u{200B}".repeat(10));
        assert_eq!(sanitize(&s), format!("a{}", "\u{301}".repeat(4)));
    }

    #[test]
    fn variation_selectors_and_fillers_are_dropped() {
        assert_eq!(
            sanitize("a\u{FE00}\u{FE0D}\u{E0100}\u{115F}\u{17B4}b"),
            "ab"
        );
    }

    #[test]
    fn long_path_keeps_its_real_basename() {
        let shell = format!("/{}/zsh", "a".repeat(600));
        assert!(is_shell(&shell));
        let claude = format!("/{}/claude", "a".repeat(600));
        assert_eq!(AgentKind::detect(&claude, &[]), AgentKind::Claude);
    }

    #[test]
    fn marks_only_or_braille_blank_name_falls_back_to_folder() {
        for raw in ["✳ \u{FE0F}", "✳ \u{2800}", "✳ \u{301}\u{FE0F} \u{2800}"] {
            let name = title(raw).name;
            assert_eq!(
                display_name(&name, "radius-bundles"),
                "radius-bundles",
                "{raw:?}"
            );
        }
    }

    #[test]
    fn sanitize_drops_default_ignorables_and_blank_names_fall_back() {
        assert_eq!(
            sanitize("a\u{AD}\u{34F}\u{180E}\u{206A}\u{FFA0}\u{1D173}b"),
            "ab"
        );
        let blank = parse_title("✳ \u{3164}").unwrap().name;
        assert_eq!(display_name(&blank, "radius-bundles"), "radius-bundles");
        // Emoji presentation selectors survive.
        assert_eq!(sanitize("❤\u{FE0F}"), "❤\u{FE0F}");
    }

    #[test]
    fn circle_frames_parse_as_working() {
        for glyph in ['◐', '◑', '◒', '◓'] {
            assert_eq!(title(&format!("{glyph} x")).state, AgentState::Working);
        }
        // Neighbours of the range are not agent glyphs.
        assert_eq!(parse_title("\u{25CF} x"), None);
        assert_eq!(parse_title("\u{25D4} x"), None);
    }

    #[test]
    fn title_without_known_glyph_is_not_agent() {
        for raw in [
            "Claude Code",
            "vim main.rs",
            "~/projects",
            "  ✳ padded",
            "✳Glued",
            "◐x",
            "\u{2732} near miss",
        ] {
            assert_eq!(parse_title(raw), None, "{raw:?}");
        }
    }

    #[test]
    fn glyph_without_name_falls_back_to_folder() {
        for raw in ["✳", "✳ ", "◐ Claude Code", "✳   \u{200B}  "] {
            let t = title(raw);
            let shown = display_name(&t.name, "radius-bundles");
            assert_eq!(shown, "radius-bundles", "{raw:?}");
        }
        assert_eq!(display_name("orders-fix", "radius-bundles"), "orders-fix");
    }

    #[test]
    fn empty_title_is_a_reset() {
        assert_eq!(parse_title(""), None);
        assert!(!should_show(parse_title("").as_ref(), "claude", false));
    }

    #[test]
    fn sanitize_drops_controls_bidi_and_zero_width() {
        let evil = "a\u{1b}[31mb\u{7}c\u{7f}d\u{85}e\u{202E}f\u{2066}g\u{200B}h\u{200D}i\u{200E}j\u{2060}k\u{FEFF}l\u{2028}m\u{2029}n\u{0}o\u{E0041}p";
        assert_eq!(sanitize(evil), "a[31mbcdefghijklmnop");
    }

    #[test]
    fn sanitize_collapses_whitespace_and_trims() {
        assert_eq!(sanitize("  a \t\n  b\u{a0}\u{3000}c   "), "a b c");
        assert_eq!(sanitize(" \t\n "), "");
    }

    #[test]
    fn sanitize_caps_input_before_scanning() {
        // 512 spaces then text: only the first 512 bytes are scanned, so nothing survives.
        let padded = format!("{}tail", " ".repeat(MAX_INPUT_BYTES));
        assert_eq!(sanitize(&padded), "");
        assert_eq!(sanitize(&"a".repeat(2000)).len(), MAX_INPUT_BYTES);
        // A char straddling byte 512 is cut whole, not split.
        let straddle = format!("{}é", "a".repeat(MAX_INPUT_BYTES - 1));
        assert_eq!(sanitize(&straddle).len(), MAX_INPUT_BYTES - 1);
        // parse_title caps too.
        let long = format!("✳ {}", "b".repeat(2000));
        assert!(title(&long).name.len() <= MAX_INPUT_BYTES);
    }

    #[test]
    fn display_name_truncates_on_grapheme_boundary() {
        let exact = "a".repeat(MAX_NAME_GRAPHEMES);
        assert_eq!(display_name(&exact, "f"), exact);
        let over = "a".repeat(MAX_NAME_GRAPHEMES + 1);
        assert_eq!(
            display_name(&over, "f"),
            format!("{}…", "a".repeat(MAX_NAME_GRAPHEMES))
        );
        // "e" + combining acute is one cluster: the cut lands after whole clusters.
        let combining = "e\u{301}".repeat(MAX_NAME_GRAPHEMES + 1);
        assert_eq!(
            display_name(&combining, "f"),
            format!("{}…", "e\u{301}".repeat(MAX_NAME_GRAPHEMES))
        );
        // Emoji with variation selector and skin tone, and a flag (two regional indicators).
        let emoji = "❤\u{FE0F}👍\u{1F3FD}🇩🇪".repeat(10);
        let shown = display_name(&emoji, "f");
        let body = shown.strip_suffix('…').expect("ellipsis");
        assert_eq!(body, "❤\u{FE0F}👍\u{1F3FD}🇩🇪".repeat(9) + "❤\u{FE0F}");
        // Folder fallback is truncated the same way.
        assert_eq!(
            display_name("", &"z".repeat(40)),
            format!("{}…", "z".repeat(MAX_NAME_GRAPHEMES))
        );
    }

    #[test]
    fn agent_kind_from_known_commands() {
        let none: &[String] = &[];
        assert_eq!(AgentKind::detect("claude", none), AgentKind::Claude);
        assert_eq!(
            AgentKind::detect("/usr/local/bin/claude", none),
            AgentKind::Claude
        );
        assert_eq!(AgentKind::detect("-claude", none), AgentKind::Claude);
        assert_eq!(AgentKind::detect("Codex", none), AgentKind::Codex);
        assert_eq!(AgentKind::detect("gemini", none), AgentKind::Gemini);
        assert_eq!(AgentKind::detect("agy", none), AgentKind::Agy);
        assert_eq!(AgentKind::detect("vim", none), AgentKind::Unknown);
        assert_eq!(AgentKind::detect("", none), AgentKind::Unknown);
    }

    #[test]
    fn npm_claude_cli_maps_to_claude() {
        let argv = vec![
            "node".to_string(),
            "/Users/me/.nvm/versions/node/v22/lib/node_modules/@anthropic-ai/claude-code/cli.js"
                .to_string(),
        ];
        assert_eq!(AgentKind::detect("cli", &argv), AgentKind::Claude);
        assert_eq!(AgentKind::detect("node", &argv), AgentKind::Claude);
        // Only a whole path segment counts.
        let other = vec![
            "node".to_string(),
            "/x/not-claude-code-at-all/cli.js".to_string(),
        ];
        assert_eq!(AgentKind::detect("cli", &other), AgentKind::Unknown);
        assert_eq!(AgentKind::detect("cli", &[]), AgentKind::Unknown);
    }

    #[test]
    fn claude_package_counts_only_when_it_is_what_runs() {
        const SCRIPT: &str = "/lib/node_modules/@anthropic-ai/claude-code/cli.js";
        let claude = AgentKind::Claude;
        let unknown = AgentKind::Unknown;
        let rows: &[(&str, &[&str], AgentKind)] = &[
            ("npm", &["npm exec @anthropic-ai/claude-code"], claude),
            (
                "npm",
                &["npm exec @anthropic-ai/claude-code@2.1.0 --resume"],
                claude,
            ),
            (
                "npm",
                &["npm", "exec", "@anthropic-ai/claude-code@latest"],
                claude,
            ),
            ("npm", &["npm install @anthropic-ai/claude-code"], unknown),
            (
                "npm",
                &["npm", "install", "@anthropic-ai/claude-code"],
                unknown,
            ),
            (
                "npm",
                &["npm exec @anthropic-ai/claude-code-other"],
                unknown,
            ),
            ("npm", &["npm exec other"], unknown),
            ("vim", &["vim", SCRIPT], unknown),
            ("vim", &[SCRIPT], unknown),
            ("cli", &["/opt/homebrew/bin/node", SCRIPT], claude),
            ("cli", &["bun", SCRIPT], claude),
            (
                "cli",
                &["node", "--max-old-space-size=8192", SCRIPT],
                claude,
            ),
            ("node", &[SCRIPT], claude),
            ("bun", &[SCRIPT], claude),
            ("other", &["node", "/work/other.js", SCRIPT], unknown),
        ];
        for (name, argv, expected) in rows {
            let argv: Vec<String> = argv.iter().map(|part| part.to_string()).collect();
            assert_eq!(AgentKind::detect(name, &argv), *expected, "{name} {argv:?}");
        }
    }

    #[test]
    fn shell_foreground_hides_agent_state() {
        let t = title("✳ Current editor detection");
        for shell in [
            "zsh",
            "-zsh",
            "/bin/bash",
            "fish",
            "sh",
            "dash",
            "nu",
            "pwsh",
            "ksh",
            "tcsh",
            "pwsh.exe",
            "PWSH.EXE",
            "csh",
            "powershell",
            "cmd",
            "xonsh",
            "elvish",
        ] {
            assert!(is_shell(shell), "{shell}");
            assert!(!should_show(Some(&t), shell, false), "{shell}");
        }
        for other in ["claude", "node", "cli", "zshrc-tool", ""] {
            assert!(!is_shell(other), "{other:?}");
            assert!(should_show(Some(&t), other, false), "{other:?}");
        }
        assert!(!should_show(None, "claude", false));
    }

    #[test]
    fn task_terminal_never_shows_agent() {
        let t = title("◐ Build");
        assert!(should_show(Some(&t), "claude", false));
        assert!(!should_show(Some(&t), "claude", true));
    }

    #[test]
    fn parse_never_panics_on_arbitrary_input() {
        let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let special = [
            '\u{2733}',
            '◐',
            '\u{2800}',
            '\u{28FF}',
            '\u{1b}',
            '\u{85}',
            '\u{200D}',
            '\u{202E}',
            '\u{FE0F}',
            '\u{301}',
            '\u{1F1E9}',
            '\u{E0041}',
            ' ',
            '\n',
            '\u{FEFF}',
            '\u{FE00}',
            '\u{FE0D}',
            '\u{E0100}',
            '\u{115F}',
            '\u{17B4}',
            '\u{E49}',
        ];
        for round in 0..400 {
            let target = (next() % 4096) as usize;
            let mut s = String::new();
            if round % 2 == 0 {
                let bytes: Vec<u8> = (0..target).map(|_| next() as u8).collect();
                s = String::from_utf8_lossy(&bytes).into_owned();
            } else {
                while s.len() < target {
                    let r = next();
                    let c = if r % 3 == 0 {
                        special[(r >> 8) as usize % special.len()]
                    } else {
                        char::from_u32((r >> 8) as u32 % 0x11_0000).unwrap_or('x')
                    };
                    s.push(c);
                }
            }
            let _ = parse_title(&s);
            let _ = parse_title(&format!("✳ {s}"));
            let clean = sanitize(&s);
            assert!(clean.len() <= MAX_INPUT_BYTES);
            assert!(!clean.chars().any(|c| c.is_control() || is_invisible(c)));
            assert!(!clean.contains("  ") && clean == clean.trim());
            assert!(
                clean
                    .graphemes(true)
                    .all(|g| g.chars().count() <= MAX_CLUSTER_CHARS)
            );
            let shown = display_name(&s, &s);
            assert!(shown.len() <= 4 * MAX_INPUT_BYTES + 3);
            let argv = vec![s.clone(); 3];
            let _ = AgentKind::detect(&s, &argv);
            let _ = is_shell(&s);
        }
    }

    /// The 33 OSC 0 titles captured from Claude Code v2.1.337 (`script -q`), in order. The plan
    /// text says 34; the capture file yields 33 title sequences (the last is the empty reset).
    #[test]
    fn real_claude_session_replays_to_expected_states() {
        use AgentState::{Idle, Working};
        let mut seq: Vec<(&str, Option<(AgentState, &str)>)> = vec![
            ("Claude Code", None),
            ("✳ Claude Code", Some((Idle, "Claude Code"))),
        ];
        for i in 0..12 {
            let glyph = if i % 2 == 0 { "◐" } else { "◑" };
            seq.push((glyph, Some((Working, "Claude Code"))));
        }
        seq.push(("✳ Claude Code", Some((Idle, "Claude Code"))));
        for i in 0..6 {
            let glyph = if i % 2 == 0 { "◑" } else { "◐" };
            seq.push((glyph, Some((Working, "Claude Code"))));
        }
        for i in 0..10 {
            let glyph = if i % 2 == 0 { "◐" } else { "◑" };
            seq.push((glyph, Some((Working, "Current editor detection"))));
        }
        seq.push((
            "✳ Current editor detection",
            Some((Idle, "Current editor detection")),
        ));
        seq.push(("", None));
        assert_eq!(seq.len(), 33);

        let mut prev: Option<AgentTitle> = None;
        for (step, (raw, expected)) in seq.iter().enumerate() {
            // Entries holding a bare glyph take the name of their phase.
            let full = match *raw {
                "◐" | "◑" => {
                    let name = expected.expect("working step").1;
                    format!("{raw} {name}")
                }
                _ => raw.to_string(),
            };
            let parsed = parse_title(&full);
            let want = expected.map(|(state, name)| AgentTitle {
                state,
                name: name.into(),
            });
            assert_eq!(parsed, want, "step {step}: {full:?}");
            if let Some(t) = &parsed {
                assert!(should_show(Some(t), "claude", false), "step {step}");
                let label = display_name(&t.name, "radius-bundles");
                let want_label = if t.name == "Claude Code" {
                    "radius-bundles"
                } else {
                    &t.name
                };
                assert_eq!(label, want_label, "step {step}");
            }
            prev = parsed;
        }
        // The session ends with the reset: no agent state left.
        assert_eq!(prev, None);
    }
}

#[cfg(test)]
mod ui_tests {
    use super::*;
    use gpui::{
        Context, Entity, Focusable as _, KeyDownEvent, Keystroke, Render, TestAppContext,
        VisualTestContext, Window, WindowHandle,
    };
    use std::{cell::Cell, rc::Rc, time::Duration};
    use task::SpawnInTerminal;
    use terminal::Terminal;
    use workspace::{
        MultiWorkspace, SplitDirection,
        item::{Item as _, TabContentParams},
    };

    /// Renders a terminal's tab content, as the pane does.
    struct Probe(Entity<TerminalView>, Rc<Cell<bool>>);

    impl Render for Probe {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.1.set(true);
            self.0
                .read(cx)
                .tab_content(TabContentParams::default(), window, cx)
        }
    }

    const IDLE: &str = "✳ Fix login";
    const RUNNING: &str = "◐ Fix login";

    /// A terminal tab in a test window whose foreground command is `foreground`; `init` runs
    /// first when `enabled` (so the view is seen by `observe_new`, as at startup).
    async fn setup(
        cx: &mut TestAppContext,
        enabled: bool,
        foreground: &str,
        task: bool,
    ) -> (Entity<TerminalView>, Entity<Terminal>) {
        let (_, view, terminal) = setup_window(cx, enabled, foreground, task).await;
        (view, terminal)
    }

    async fn setup_window(
        cx: &mut TestAppContext,
        enabled: bool,
        foreground: &str,
        task: bool,
    ) -> (
        WindowHandle<TerminalView>,
        Entity<TerminalView>,
        Entity<Terminal>,
    ) {
        cx.executor().allow_parking();
        let (project, workspace) = crate::tests::init_test(cx).await;
        cx.update(|cx| {
            if enabled {
                init(cx);
            }
            cx.set_global(TestForeground(Some(foreground.to_string())));
        });
        let terminal = if task {
            let spawn = SpawnInTerminal {
                command: Some("true".into()),
                ..Default::default()
            };
            project
                .update(cx, |project, cx| project.create_terminal_task(spawn, cx))
                .await
                .unwrap()
        } else {
            project
                .update(cx, |project, cx| project.create_terminal_shell(None, cx))
                .await
                .unwrap()
        };
        let window = cx.add_window(|window, cx| {
            TerminalView::new(
                terminal.clone(),
                workspace.downgrade(),
                None,
                project.downgrade(),
                window,
                cx,
            )
        });
        let view = window.root(cx).unwrap();
        (window, view, terminal)
    }

    /// What an OSC 0/2 title does inside `Terminal` (`process_event` is private).
    fn set_title(cx: &mut TestAppContext, terminal: &Entity<Terminal>, title: &str) {
        terminal.update(cx, |terminal, cx| {
            terminal.breadcrumb_text = title.to_string();
            cx.emit(terminal::Event::BreadcrumbsChanged);
        });
    }

    fn text(cx: &mut TestAppContext, view: &Entity<TerminalView>) -> String {
        view.read_with(cx, |view, cx| view.tab_content_text(0, cx).to_string())
    }

    fn upstream_text(cx: &mut TestAppContext, terminal: &Entity<Terminal>) -> String {
        terminal.read_with(cx, |terminal, _| terminal.title(true))
    }

    fn has_tag(cx: &mut TestAppContext, view: &Entity<TerminalView>) -> bool {
        view.read_with(cx, |view, cx| tag(view, cx).is_some())
    }

    #[gpui::test]
    async fn agent_title_sets_tab_text(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", false).await;
        set_title(cx, &terminal, IDLE);
        assert_eq!(text(cx, &view), "Claude Code · Fix login · Idle");
        let (label, icon, _) = view.read_with(cx, |view, cx| {
            super::label(
                view,
                "upstream".into(),
                IconName::Terminal,
                Color::Muted,
                cx,
            )
        });
        assert_eq!(label.as_ref(), "claude · Fix login");
        assert_eq!(icon, IconName::ZenithBot);
    }

    #[gpui::test]
    async fn plain_shell_tab_text_unchanged(cx: &mut TestAppContext) {
        // A shell in the foreground means the agent exited and the glyph title is stale.
        let (view, terminal) = setup(cx, true, "zsh", false).await;
        set_title(cx, &terminal, RUNNING);
        assert_eq!(text(cx, &view), upstream_text(cx, &terminal));
        assert!(!has_tag(cx, &view));
        // No glyph: not an agent either, even with an agent process in the foreground.
        let (view, terminal) = setup(cx, true, "claude", false).await;
        set_title(cx, &terminal, "just a title");
        assert_eq!(text(cx, &view), upstream_text(cx, &terminal));
        let (label, icon, _) = view.read_with(cx, |view, cx| {
            super::label(
                view,
                "upstream".into(),
                IconName::Terminal,
                Color::Muted,
                cx,
            )
        });
        assert_eq!((label.as_ref(), icon), ("upstream", IconName::Terminal));
    }

    #[gpui::test]
    async fn custom_title_kept_for_agent_tab(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", false).await;
        set_title(cx, &terminal, RUNNING);
        view.update(cx, |view, cx| view.set_custom_title(Some("api".into()), cx));
        assert_eq!(text(cx, &view), "api");
        let (label, icon, _) = view.read_with(cx, |view, cx| {
            super::label(view, "api".into(), IconName::Terminal, Color::Muted, cx)
        });
        assert_eq!((label.as_ref(), icon), ("api", IconName::ZenithBot));
        assert!(has_tag(cx, &view), "the state tag still shows");
    }

    #[gpui::test]
    async fn task_terminal_ignores_agent_title(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", true).await;
        set_title(cx, &terminal, RUNNING);
        assert_eq!(text(cx, &view), upstream_text(cx, &terminal));
        assert!(!has_tag(cx, &view));
    }

    #[gpui::test]
    async fn agent_tabs_off_without_init(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, false, "claude", false).await;
        set_title(cx, &terminal, RUNNING);
        assert_eq!(text(cx, &view), upstream_text(cx, &terminal));
        assert!(!has_tag(cx, &view));
        let (label, icon, _) = view.read_with(cx, |view, cx| {
            super::label(
                view,
                "upstream".into(),
                IconName::Terminal,
                Color::Muted,
                cx,
            )
        });
        assert_eq!((label.as_ref(), icon), ("upstream", IconName::Terminal));
    }

    #[gpui::test]
    async fn running_tag_shows_for_working_glyph(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", false).await;
        set_title(cx, &terminal, RUNNING);
        assert!(has_tag(cx, &view));
        assert_eq!(text(cx, &view), "Claude Code · Fix login · Running");
    }

    #[gpui::test]
    async fn idle_has_no_tag(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", false).await;
        set_title(cx, &terminal, IDLE);
        assert!(!has_tag(cx, &view));
    }

    #[gpui::test]
    async fn update_tab_only_on_state_or_name_change(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", false).await;
        let updates = Rc::new(Cell::new(0));
        let counter = updates.clone();
        cx.update(|cx| {
            cx.subscribe(&view, move |_, event: &ItemEvent, _| {
                if matches!(event, ItemEvent::UpdateTab) {
                    counter.set(counter.get() + 1);
                }
            })
            .detach();
        });
        // Frames of the working spinner alternate glyphs but keep state and name.
        for (title, want) in [
            ("◐ Fix login", 1),
            ("◑ Fix login", 1),
            ("◐ Fix login", 1),
            ("◒ Fix login", 1),
            ("✳ Fix login", 2),
            ("✳ Other name", 3),
            ("✳ Other name", 3),
        ] {
            set_title(cx, &terminal, title);
            assert_eq!(updates.get(), want, "after {title:?}");
        }
    }

    #[gpui::test]
    async fn tag_has_text_not_only_colour(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", false).await;
        set_title(cx, &terminal, RUNNING);
        assert_eq!(state_word(AgentState::Working), "Running");
        assert!(text(cx, &view).ends_with("Running"));
        // The tag (icon, word, role, label, tooltip) lays out and paints.
        assert!(has_tag(cx, &view));
        let drawn = Rc::new(Cell::new(false));
        let (_, vcx) = cx.add_window_view(|_, _| Probe(view.clone(), drawn.clone()));
        vcx.run_until_parked();
        assert!(drawn.get(), "the tab content was laid out and painted");
    }

    #[gpui::test]
    async fn exit_reset_drops_agent_state(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", false).await;
        let updates = Rc::new(Cell::new(0));
        let counter = updates.clone();
        cx.update(|cx| {
            cx.subscribe(&view, move |_, event: &ItemEvent, _| {
                if matches!(event, ItemEvent::UpdateTab) {
                    counter.set(counter.get() + 1);
                }
            })
            .detach();
        });
        set_title(cx, &terminal, RUNNING);
        assert!(has_tag(cx, &view));
        assert_eq!(updates.get(), 1);
        // Claude resets the title to the empty string on exit.
        set_title(cx, &terminal, "");
        assert!(!has_tag(cx, &view));
        assert_eq!(text(cx, &view), upstream_text(cx, &terminal));
        assert_eq!(updates.get(), 2, "the tab is redrawn without the agent");
        // A new session with the same title is a change again (the old state was dropped).
        set_title(cx, &terminal, RUNNING);
        assert_eq!(updates.get(), 3);
    }

    // ---- chunk C3: Waiting, stale titles, no churn ----

    fn count_updates(cx: &mut TestAppContext, view: &Entity<TerminalView>) -> Rc<Cell<usize>> {
        let updates = Rc::new(Cell::new(0));
        let counter = updates.clone();
        cx.update(|cx| {
            cx.subscribe(view, move |_, event: &ItemEvent, _| {
                if matches!(event, ItemEvent::UpdateTab) {
                    counter.set(counter.get() + 1);
                }
            })
            .detach();
        });
        updates
    }

    fn bell(cx: &mut TestAppContext, view: &Entity<TerminalView>) -> bool {
        view.read_with(cx, |view, _| view.has_bell())
    }

    fn dirty(cx: &mut TestAppContext, view: &Entity<TerminalView>) -> bool {
        view.read_with(cx, |view, cx| view.is_dirty(cx))
    }

    /// Whether the tab shows Waiting right now.
    fn waiting(cx: &mut TestAppContext, view: &Entity<TerminalView>) -> bool {
        view.read_with(cx, |view, cx| {
            snapshot(view, cx).is_some_and(|agent| agent.waiting)
        })
    }

    fn tracked(cx: &mut TestAppContext) -> usize {
        cx.update(|cx| cx.global::<Tracked>().0.len())
    }

    /// An agent tab on a display-only terminal in a workspace window, beside a second focused
    /// tab in another pane. No shell process whose output could reset the title behind a test's
    /// back, and both panes are laid out before a test sets any title (a new layout makes the
    /// emulator reset it); switching focus between them changes no layout.
    async fn setup_display(
        cx: &mut TestAppContext,
    ) -> (
        WindowHandle<MultiWorkspace>,
        Entity<TerminalView>,
        Entity<TerminalView>,
        Entity<Terminal>,
    ) {
        let (project, workspace, window) = crate::tests::init_test_with_window(cx).await;
        cx.update(|cx| {
            init(cx);
            cx.set_global(TestForeground(Some("claude".into())));
        });
        let (pane, terminal, view) =
            crate::tests::add_display_only_terminal(&project, window, true, false, cx);
        settle(cx, window);
        window
            .update(cx, |_, window, cx| {
                window.activate_window();
                let right = workspace.update(cx, |workspace, cx| {
                    workspace.split_pane(pane, SplitDirection::Right, window, cx)
                });
                let handle = right.read(cx).focus_handle(cx);
                window.focus(&handle, cx);
            })
            .unwrap();
        settle(cx, window);
        let (_, _, other) =
            crate::tests::add_display_only_terminal(&project, window, true, false, cx);
        settle(cx, window);
        settle(cx, window);
        (window, view, other, terminal)
    }

    /// Draws one frame. Callers that need the terminals settled park the executor afterwards;
    /// `focus` does not, because every frame of a display-only terminal queues an emulator
    /// `ResetTitle` that would wipe the title the test just set.
    fn draw(cx: &mut TestAppContext, window: WindowHandle<MultiWorkspace>) {
        cx.update(|cx| {
            cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
                .unwrap()
        });
    }

    fn settle(cx: &mut TestAppContext, window: WindowHandle<MultiWorkspace>) {
        draw(cx, window);
        cx.run_until_parked();
    }

    /// Moves focus to the view the way a click would, in an active window; focus listeners run
    /// at the end of a frame.
    fn focus(
        cx: &mut TestAppContext,
        window: WindowHandle<MultiWorkspace>,
        view: &Entity<TerminalView>,
    ) {
        let handle = view.read_with(cx, |view, _| view.focus_handle.clone());
        window
            .update(cx, |_, window, cx| window.focus(&handle, cx))
            .unwrap();
        draw(cx, window);
    }

    fn emit_terminal(cx: &mut TestAppContext, terminal: &Entity<Terminal>, event: terminal::Event) {
        terminal.update(cx, |_, cx| cx.emit(event));
    }

    fn set_foreground(cx: &mut TestAppContext, command: &str) {
        cx.update(|cx| cx.set_global(TestForeground(Some(command.into()))));
    }

    #[gpui::test]
    async fn working_then_idle_marks_waiting_when_unfocused(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", false).await;
        set_title(cx, &terminal, RUNNING);
        assert!(!waiting(cx, &view));
        set_title(cx, &terminal, IDLE);
        assert!(waiting(cx, &view));
        assert_eq!(text(cx, &view), "Claude Code · Fix login · Waiting");
        assert!(has_tag(cx, &view));
        assert!(!bell(cx, &view), "upstream's bell state is not ours to set");
        assert!(!dirty(cx, &view));
    }

    #[gpui::test]
    async fn working_then_idle_focused_does_not_wait(cx: &mut TestAppContext) {
        let (window, view, _other, terminal) = setup_display(cx).await;
        focus(cx, window, &view);
        set_title(cx, &terminal, RUNNING);
        set_title(cx, &terminal, IDLE);
        assert!(!waiting(cx, &view));
        assert_eq!(text(cx, &view), "Claude Code · Fix login · Idle");
        assert!(!has_tag(cx, &view));
    }

    #[gpui::test]
    async fn first_idle_is_not_waiting(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", false).await;
        set_title(cx, &terminal, "✳ Claude Code");
        set_title(cx, &terminal, IDLE);
        assert!(!waiting(cx, &view));
        assert!(text(cx, &view).ends_with("Idle"));
        assert!(!has_tag(cx, &view));
    }

    #[gpui::test]
    async fn working_again_clears_waiting(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", false).await;
        set_title(cx, &terminal, RUNNING);
        set_title(cx, &terminal, IDLE);
        assert!(waiting(cx, &view));
        set_title(cx, &terminal, RUNNING);
        assert!(!waiting(cx, &view));
        assert_eq!(text(cx, &view), "Claude Code · Fix login · Running");
        // Idle again without a new working phase in between stays a plain Idle.
        set_title(cx, &terminal, IDLE);
        assert!(waiting(cx, &view), "a new working to idle step waits again");
    }

    #[gpui::test]
    async fn focus_clears_waiting(cx: &mut TestAppContext) {
        let (window, view, _other, terminal) = setup_display(cx).await;
        let updates = count_updates(cx, &view);
        set_title(cx, &terminal, RUNNING);
        set_title(cx, &terminal, IDLE);
        assert!(waiting(cx, &view));
        let before = updates.get();
        focus(cx, window, &view);
        assert!(!waiting(cx, &view), "the user looked at the tab");
        assert_eq!(text(cx, &view), "Claude Code · Fix login · Idle");
        assert!(!has_tag(cx, &view));
        assert_eq!(updates.get(), before + 1, "the tab redraws once");
    }

    #[gpui::test]
    async fn focus_then_typing_leaves_no_waiting(cx: &mut TestAppContext) {
        let (window, view, _other, terminal) = setup_display(cx).await;
        set_title(cx, &terminal, RUNNING);
        set_title(cx, &terminal, IDLE);
        assert!(waiting(cx, &view));
        // Keys reach a terminal only when it has focus, and focus ends the wait.
        focus(cx, window, &view);
        window
            .update(cx, |_, window, cx| {
                view.update(cx, |view, cx| {
                    view.key_down(
                        &KeyDownEvent {
                            keystroke: Keystroke::parse("a").unwrap(),
                            is_held: false,
                            prefer_character_input: true,
                        },
                        window,
                        cx,
                    )
                })
            })
            .unwrap();
        assert!(!waiting(cx, &view));
        assert!(!has_tag(cx, &view));
    }

    #[gpui::test]
    async fn waiting_while_the_window_is_inactive_clears_on_return(cx: &mut TestAppContext) {
        let (window, view, _other, terminal) = setup_display(cx).await;
        focus(cx, window, &view);
        // The user switches to another app while this tab has focus.
        VisualTestContext::from_window(window.into(), cx).deactivate_window();
        set_title(cx, &terminal, RUNNING);
        set_title(cx, &terminal, IDLE);
        assert!(
            waiting(cx, &view),
            "a focused tab in an inactive window waits"
        );
        // Alt-Tab back: the window becomes active and the tab gets a fresh focus-in.
        window
            .update(cx, |_, window, _| window.activate_window())
            .unwrap();
        cx.run_until_parked();
        draw(cx, window);
        assert!(!waiting(cx, &view), "the user is back at the tab");
    }

    #[gpui::test]
    async fn waiting_on_an_unfocused_tab_survives_alt_tab_back(cx: &mut TestAppContext) {
        let (window, view, _other, terminal) = setup_display(cx).await;
        VisualTestContext::from_window(window.into(), cx).deactivate_window();
        set_title(cx, &terminal, RUNNING);
        set_title(cx, &terminal, IDLE);
        assert!(waiting(cx, &view));
        window
            .update(cx, |_, window, _| window.activate_window())
            .unwrap();
        cx.run_until_parked();
        draw(cx, window);
        assert!(
            waiting(cx, &view),
            "the other tab has focus, this one still waits"
        );
    }

    #[gpui::test]
    async fn real_bell_is_never_touched(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", false).await;
        // A BEL as upstream records it (`Event::Bell` sets this field).
        view.update(cx, |view, _| view.has_bell = true);
        for title in [RUNNING, IDLE, RUNNING, IDLE, "", IDLE] {
            set_title(cx, &terminal, title);
            assert!(bell(cx, &view), "the real bell survives {title:?}");
            assert!(dirty(cx, &view), "upstream's dirty dot is unchanged");
        }
        // Without a bell nothing becomes dirty, Waiting included.
        let (view, terminal) = setup(cx, true, "claude", false).await;
        set_title(cx, &terminal, RUNNING);
        set_title(cx, &terminal, IDLE);
        assert!(waiting(cx, &view));
        assert!(!bell(cx, &view) && !dirty(cx, &view));
    }

    #[gpui::test]
    async fn waiting_agent_tab_is_not_dirty_and_never_prompts_on_close(cx: &mut TestAppContext) {
        let (project, _workspace, window_handle) = crate::tests::init_test_with_window(cx).await;
        cx.update(|cx| {
            init(cx);
            cx.set_global(TestForeground(Some("claude".into())));
        });
        let (_, terminal_1, view_1) =
            crate::tests::add_display_only_terminal(&project, window_handle, false, false, cx);
        let (_, terminal_2, view_2) =
            crate::tests::add_display_only_terminal(&project, window_handle, false, false, cx);
        for (terminal, view) in [(&terminal_1, &view_1), (&terminal_2, &view_2)] {
            set_title(cx, terminal, RUNNING);
            set_title(cx, terminal, IDLE);
            assert!(waiting(cx, view), "both tabs wait");
            assert!(!dirty(cx, view));
        }
        let quit = |cx: &mut TestAppContext| {
            window_handle
                .update(cx, |multi_workspace, window, cx| {
                    multi_workspace
                        .workspace()
                        .clone()
                        .update(cx, |workspace, cx| {
                            workspace.prepare_to_close(workspace::CloseIntent::Quit, window, cx)
                        })
                })
                .unwrap()
        };
        let task = quit(cx);
        cx.run_until_parked();
        assert!(
            !cx.has_pending_prompt(),
            "no save-all prompt for Waiting tabs"
        );
        assert!(task.await.unwrap());
        // A real bell makes the tabs dirty, but a terminal has no file to save.
        for view in [&view_1, &view_2] {
            view.update(cx, |view, _| view.has_bell = true);
            assert!(dirty(cx, view));
        }
        let task = quit(cx);
        cx.run_until_parked();
        assert!(!cx.has_pending_prompt(), "no save-all prompt for bells");
        assert!(task.await.unwrap());
    }

    #[gpui::test]
    async fn tracked_entry_is_removed_when_the_view_is_released(cx: &mut TestAppContext) {
        let (window, view, terminal) = setup_window(cx, true, "claude", false).await;
        set_title(cx, &terminal, RUNNING);
        set_title(cx, &terminal, IDLE);
        assert!(waiting(cx, &view));
        assert_eq!(tracked(cx), 1);
        drop(view);
        drop(terminal);
        window
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
        assert_eq!(tracked(cx), 0);
    }

    #[gpui::test]
    async fn reset_title_drops_agent_state(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", false).await;
        set_title(cx, &terminal, RUNNING);
        set_title(cx, &terminal, IDLE);
        assert!(waiting(cx, &view));
        set_title(cx, &terminal, "");
        assert!(!waiting(cx, &view));
        assert!(!has_tag(cx, &view));
        assert_eq!(text(cx, &view), upstream_text(cx, &terminal));
        assert_eq!(tracked(cx), 0, "nothing is kept for a reset tab");
        // A new session whose first title is idle is not Waiting (the old wait is gone).
        set_title(cx, &terminal, IDLE);
        assert!(!waiting(cx, &view));
    }

    #[gpui::test]
    async fn foreground_shell_drops_stale_agent_state(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", false).await;
        let updates = count_updates(cx, &view);
        set_title(cx, &terminal, RUNNING);
        set_title(cx, &terminal, IDLE);
        assert!(waiting(cx, &view));
        let before = updates.get();
        // Claude dies without resetting the title; the shell takes the foreground.
        set_foreground(cx, "zsh");
        emit_terminal(cx, &terminal, terminal::Event::TitleChanged);
        assert!(!has_tag(cx, &view));
        assert_eq!(text(cx, &view), upstream_text(cx, &terminal));
        // Upstream re-emits `TitleChanged` as one `UpdateTab`; ours is the second.
        assert_eq!(
            updates.get(),
            before + 2,
            "one redraw of ours without the agent"
        );
        // The stale `✳ name` title must not decorate the next program either.
        set_foreground(cx, "vim");
        emit_terminal(cx, &terminal, terminal::Event::TitleChanged);
        assert!(!has_tag(cx, &view));
        assert_eq!(text(cx, &view), upstream_text(cx, &terminal));
        // A fresh session: the old wait is gone, an idle first title is plain Idle.
        set_foreground(cx, "claude");
        set_title(cx, &terminal, "✳ Fix login 2");
        assert_eq!(text(cx, &view), "Claude Code · Fix login 2 · Idle");
    }

    #[gpui::test]
    async fn unchanged_title_does_not_repin(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", false).await;
        set_title(cx, &terminal, RUNNING);
        set_foreground(cx, "vim");
        emit_terminal(cx, &terminal, terminal::Event::TitleChanged);
        assert!(!has_tag(cx, &view));
        // The same title again (a breadcrumb setting toggle re-emits it) is not a title event.
        set_title(cx, &terminal, RUNNING);
        assert!(!has_tag(cx, &view), "the pin stays on claude");
        // A changed title is one.
        set_title(cx, &terminal, "◑ Fix login");
        assert!(has_tag(cx, &view));
    }

    #[gpui::test]
    async fn late_process_info_still_shows_the_tab(cx: &mut TestAppContext) {
        // The title can arrive before the process cache knows the agent is in the foreground.
        let (view, terminal) = setup(cx, true, "zsh", false).await;
        set_title(cx, &terminal, IDLE);
        assert!(!has_tag(cx, &view));
        set_foreground(cx, "claude");
        emit_terminal(cx, &terminal, terminal::Event::TitleChanged);
        assert_eq!(text(cx, &view), "Claude Code · Fix login · Idle");
    }

    #[gpui::test]
    async fn spinner_frames_emit_single_update_tab(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", false).await;
        let updates = count_updates(cx, &view);
        for frame in ["◐", "◑", "◒", "◓"].iter().cycle().take(100) {
            set_title(cx, &terminal, &format!("{frame} Fix login"));
        }
        assert_eq!(updates.get(), 1);
        assert!(!waiting(cx, &view));
        // Idle after the spinner: state and waiting change together, one update.
        set_title(cx, &terminal, IDLE);
        assert_eq!(updates.get(), 2);
        assert!(waiting(cx, &view));
        // The same idle title again changes nothing.
        set_title(cx, &terminal, IDLE);
        // Only upstream's own `UpdateTab` for `TitleChanged`; the snapshot is unchanged.
        emit_terminal(cx, &terminal, terminal::Event::TitleChanged);
        assert_eq!(updates.get(), 3);
    }

    #[gpui::test]
    async fn rapid_flip_does_not_churn(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", false).await;
        let updates = count_updates(cx, &view);
        let mut waits = 0;
        for i in 0..1000 {
            let idle = i % 2 == 1;
            set_title(cx, &terminal, if idle { IDLE } else { RUNNING });
            // Waiting follows each working to idle step and is gone when working again.
            assert_eq!(waiting(cx, &view), idle);
            waits += usize::from(waiting(cx, &view));
            assert_eq!(tracked(cx), 1, "no state grows per flip");
            assert!(!bell(cx, &view));
        }
        assert_eq!(waits, 500);
        assert_eq!(updates.get(), 1000, "one update per real transition");
        // Stuck on one frame: nothing more, however often it repeats.
        for _ in 0..1000 {
            set_title(cx, &terminal, IDLE);
        }
        assert_eq!(updates.get(), 1000);
        set_title(cx, &terminal, "");
        assert_eq!(tracked(cx), 0);
    }

    #[gpui::test]
    async fn plain_terminal_keeps_no_state(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "zsh", false).await;
        set_title(cx, &terminal, "just a title");
        emit_terminal(cx, &terminal, terminal::Event::Wakeup);
        assert!(!has_tag(cx, &view));
        assert_eq!(tracked(cx), 0);
    }

    #[gpui::test]
    async fn waiting_tag_has_icon_and_word(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", false).await;
        set_title(cx, &terminal, RUNNING);
        set_title(cx, &terminal, IDLE);
        let agent = view.read_with(cx, |view, cx| snapshot(view, cx)).unwrap();
        assert_eq!((agent.dot(), agent.word()), (Some(Dot::Waiting), "Waiting"));
        assert_eq!(agent.text(), "Claude Code · Fix login · Waiting");
        // Running keeps its own icon and word.
        set_title(cx, &terminal, RUNNING);
        let agent = view.read_with(cx, |view, cx| snapshot(view, cx)).unwrap();
        assert_eq!((agent.dot(), agent.word()), (Some(Dot::Running), "Running"));
        // The Waiting tag lays out and paints.
        set_title(cx, &terminal, IDLE);
        assert!(has_tag(cx, &view));
        let drawn = Rc::new(Cell::new(false));
        let (_, vcx) = cx.add_window_view(|_, _| Probe(view.clone(), drawn.clone()));
        vcx.run_until_parked();
        assert!(drawn.get());
    }

    #[gpui::test]
    async fn blank_name_uses_folder_fallback_in_text(cx: &mut TestAppContext) {
        // `✳` + a lone emoji selector shows nothing as a name: the tab falls back like a bare glyph.
        let (view, terminal) = setup(cx, true, "claude", false).await;
        set_title(cx, &terminal, "✳");
        let bare = text(cx, &view);
        set_title(cx, &terminal, "✳ \u{FE0F}");
        assert_eq!(text(cx, &view), bare);
        let folder = terminal.read_with(cx, |terminal, _| {
            terminal
                .working_directory()
                .and_then(|dir| dir.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_default()
        });
        let want = if folder.is_empty() {
            "Claude Code · Idle".to_string()
        } else {
            format!("Claude Code · {folder} · Idle")
        };
        assert_eq!(text(cx, &view), want);
    }

    // ---- state dot (owner 2026-12-09): colour dot, no words on the tab, pulse on Running ----

    #[test]
    fn dot_and_tooltip_per_state() {
        use AgentState::{Idle, Working};
        assert_eq!(dot_for(Idle, false), None);
        assert_eq!(dot_for(Working, false), Some(Dot::Running));
        assert_eq!(dot_for(Idle, true), Some(Dot::Waiting));
        assert_eq!(
            tooltip_for(AgentKind::Claude, Dot::Running),
            "Claude is working"
        );
        assert_eq!(
            tooltip_for(AgentKind::Claude, Dot::Waiting),
            "Claude is waiting for you"
        );
        assert_eq!(
            tooltip_for(AgentKind::Unknown, Dot::Running),
            "The agent is working"
        );
        assert_eq!(
            tooltip_for(AgentKind::Codex, Dot::Waiting),
            "Codex is waiting for you"
        );
    }

    #[gpui::test]
    async fn dot_tooltip_and_text_follow_state(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", false).await;
        let agent =
            |cx: &mut TestAppContext| view.read_with(cx, |view, cx| snapshot(view, cx).unwrap());
        set_title(cx, &terminal, IDLE);
        assert_eq!(agent(cx).dot_tooltip(), None);
        set_title(cx, &terminal, RUNNING);
        assert_eq!(
            agent(cx).dot_tooltip().as_deref(),
            Some("Claude is working")
        );
        assert_eq!(text(cx, &view), "Claude Code · Fix login · Running");
        set_title(cx, &terminal, IDLE);
        assert_eq!(
            agent(cx).dot_tooltip().as_deref(),
            Some("Claude is waiting for you")
        );
        assert_eq!(text(cx, &view), "Claude Code · Fix login · Waiting");
        // Running blue and Waiting amber are different colours.
        let theme = cx.update(|cx| cx.theme().clone());
        assert_ne!(
            dot_color(Dot::Running, &theme),
            dot_color(Dot::Waiting, &theme)
        );
        assert_eq!(
            dot_color(Dot::Running, &theme),
            tokens::rgb(tokens::PRIMARY)
        );
    }

    /// Counts how often the tab content is rendered.
    struct CountProbe(Entity<TerminalView>, Rc<Cell<usize>>);

    impl Render for CountProbe {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.1.set(self.1.get() + 1);
            self.0
                .read(cx)
                .tab_content(TabContentParams::default(), window, cx)
        }
    }

    /// Whether the tab asks to be drawn again by itself (an animation is running) with the
    /// given title and reduce-motion preference.
    fn redraws_on_its_own(
        cx: &mut TestAppContext,
        view: &Entity<TerminalView>,
        reduce_motion: bool,
    ) -> bool {
        cx.update(|cx| cx.set_reduce_motion(reduce_motion));
        let renders = Rc::new(Cell::new(0));
        let (_, vcx) = cx.add_window_view(|_, _| CountProbe(view.clone(), renders.clone()));
        vcx.run_until_parked();
        let first = renders.get();
        assert!(first >= 1, "the tab content was drawn");
        // Past the frame cap (1/30 s) and past any next-frame callback.
        vcx.executor().advance_clock(Duration::from_millis(100));
        vcx.update(|window, cx| window.simulate_next_frame(cx));
        vcx.run_until_parked();
        renders.get() > first
    }

    #[test]
    fn pulse_is_off_under_reduced_motion() {
        assert!(pulse_animates(false));
        assert!(!pulse_animates(true));
        assert_eq!(PULSE_MAX_FPS, 30.);
        assert_eq!(PULSE_MIN_OPACITY, 0.4);
    }

    #[gpui::test]
    async fn only_a_running_dot_redraws_and_not_under_reduced_motion(cx: &mut TestAppContext) {
        let (view, terminal) = setup(cx, true, "claude", false).await;
        // A first idle title: no dot, nothing animates.
        set_title(cx, &terminal, IDLE);
        assert!(!redraws_on_its_own(cx, &view, false), "idle");
        // Running with motion allowed: the pulse keeps asking for frames.
        set_title(cx, &terminal, RUNNING);
        assert!(redraws_on_its_own(cx, &view, false), "running");
        // Running with reduced motion: a still dot, no frames.
        assert!(!redraws_on_its_own(cx, &view, true), "running, reduced");
        // Waiting is a static dot.
        set_title(cx, &terminal, IDLE);
        assert!(waiting(cx, &view));
        assert!(!redraws_on_its_own(cx, &view, false), "waiting");
    }
}
