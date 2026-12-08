//! Zenith: agent tab detection for the terminal (plan: terminal agent tab, chunk C1).
//!
//! Pure logic, no UI. AI CLIs such as Claude Code put a status glyph and a session name in the
//! terminal title (OSC 0/2). The title is untrusted program output, so every string that leaves
//! this module went through [`sanitize`]: input capped at 512 bytes before any scan, control,
//! bidi, zero-width and tag characters dropped, whitespace collapsed. No regex, no allocation
//! beyond the 512-byte cap, no indexing that can panic.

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

/// Marks that attach to the previous character (the classes `cluster_starts` joins, ZWJ aside).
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

/// Cleans untrusted text for display: caps the input at [`MAX_INPUT_BYTES`] first, drops
/// controls (C0, C1, DEL, ESC), bidi, zero-width, default-ignorable and separator characters,
/// keeps at most [`MAX_MARK_RUN`] combining marks in a row, turns every run of whitespace into
/// one space and trims.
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
    out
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

/// Joins a following character onto the previous grapheme cluster. Approximation of UAX #29:
/// combining marks, variation selectors, emoji skin tones, tag modifiers, ZWJ sequences and
/// regional-indicator pairs. `unicode-segmentation` is not a dependency of `terminal_view`
/// (only transitive), and adding one for a 28-character label is not worth a Cargo edit.
fn cluster_starts(s: &str) -> impl Iterator<Item = usize> + '_ {
    let mut prev_zwj = false;
    let mut ri_open = false;
    s.char_indices().filter_map(move |(i, c)| {
        let extend = is_extend(c) || c == '\u{200D}';
        let regional = ('\u{1F1E6}'..='\u{1F1FF}').contains(&c);
        let joins = extend || prev_zwj || (regional && ri_open);
        ri_open = regional && !ri_open;
        prev_zwj = c == '\u{200D}';
        (!joins).then_some(i)
    })
}

/// The tab label for an agent: the session name, or the cwd folder name when the name is empty
/// or the placeholder `Claude Code`; at most [`MAX_NAME_GRAPHEMES`] clusters then `…`.
pub fn display_name(name: &str, cwd_folder: &str) -> String {
    let name = sanitize(name);
    let chosen = if name.is_empty() || name == PLACEHOLDER_NAME {
        sanitize(cwd_folder)
    } else {
        name
    };
    let cut = cluster_starts(&chosen).nth(MAX_NAME_GRAPHEMES);
    match cut {
        Some(cut) => format!("{}…", &chosen[..cut]),
        None => chosen,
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

/// `command_name` of the input capped at [`MAX_INPUT_BYTES`], compared ASCII case-insensitively
/// against `list` (no allocation).
fn command_is(cmd: &str, list: &[&str]) -> bool {
    let name = command_name(cap_input(cmd));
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
    /// An npm install runs as `node .../claude-code/cli.js`, which shows up as `cli`, so a
    /// `claude-code` path segment in the first few arguments also means Claude.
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
        let in_claude_package = argv.iter().take(8).any(|arg| {
            cap_input(arg)
                .split(['/', '\\'])
                .any(|seg| seg == "claude-code")
        });
        if in_claude_package {
            AgentKind::Claude
        } else {
            AgentKind::Unknown
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn title(raw: &str) -> AgentTitle {
        parse_title(raw).expect("expected an agent title")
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
