//! Zenith: a terminal's text as a string with its colours, and that string put back above what a
//! new shell printed (`zenith.terminal.restore_text`, plan 38 "Restore"). The files and the rules
//! for when to save live in `terminal_view::zenith_restore_text`.

use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
};

use alacritty_terminal::{
    grid::Dimensions as _,
    index::{Column, Line},
    term::{
        TermMode,
        cell::{Cell, Flags},
    },
};
use gpui::Context;
use vte::ansi::{Color, NamedColor};

use crate::{
    Event, PtyResources, TaskStatus, Terminal, TerminalType,
    alacritty::{AlacrittyTerm, OutputParser},
    foreground_process_command_from_argv, normalize_path_command_name,
};

/// An invisible character after the first letter of the "Restored" line, so the view can find
/// that line and draw it with its rules. It is saved with the text, like any other character.
pub const RESTORED_MARK: char = '\u{2063}';

/// `text` without the "Restored" lines of earlier restarts: only the newest one says something.
pub fn without_restored_lines(text: &str) -> String {
    // As `restored_line` writes it, and `rows_to_text` saves it.
    let start = format!("\x1b[0;2mR{RESTORED_MARK}estored · ");
    let lines = text.split('\n').filter(|line| !line.starts_with(&start));
    lines.collect::<Vec<_>>().join("\n")
}

/// The "Restored · …" line, ready to be written into a terminal.
pub fn restored_line(when: &str) -> String {
    format!("\x1b[0;2mR{RESTORED_MARK}estored · {when}\x1b[0m")
}

/// The program that closing a terminal would stop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningProgram {
    /// A task's label, else the program's or script's plain name. `None` when it cannot be told.
    pub name: Option<String>,
    /// How it was started. Empty for a task and for a process that cannot be read.
    pub argv: Vec<String>,
}

/// `None` for a shell that only waits at its prompt.
fn front_program(argv: Vec<String>, is_shell: fn(&str) -> bool) -> Option<RunningProgram> {
    let name = match argv.split_first() {
        Some((program, arguments)) if is_shell(program) => {
            let (options, operands) = split_shell_arguments(arguments);
            let takes_command = options.iter().any(|argument| {
                argument.starts_with("--command")
                    || (argument.starts_with('-')
                        && !argument.starts_with("--")
                        && argument.contains('c'))
            });
            let script = operands.iter().find(|argument| !argument.is_empty());
            match script {
                None if !takes_command => return None,
                Some(script) if !takes_command => file_name(script),
                _ => program_name(&argv),
            }
        }
        _ => program_name(&argv),
    };
    Some(RunningProgram { name, argv })
}

/// The shell's own options, without their values, and what follows them: a script and the
/// script's arguments, or the command for `-c`.
fn split_shell_arguments(arguments: &[String]) -> (Vec<&String>, &[String]) {
    let mut options = Vec::new();
    let mut index = 0;
    while let Some(argument) = arguments.get(index) {
        if !argument.is_empty() && !argument.starts_with(['-', '+']) {
            break;
        }
        options.push(argument);
        // Also the end of a group, as in `-euo pipefail`.
        let takes_value = matches!(argument.as_str(), "--rcfile" | "--init-file")
            || (!argument.starts_with("--") && argument.ends_with(['o', 'O']));
        index += if takes_value { 2 } else { 1 };
    }
    (options, arguments.get(index..).unwrap_or_default())
}

/// Also for a program started by its full path, or one that renamed itself ("npm run dev").
fn program_name(argv: &[String]) -> Option<String> {
    foreground_process_command_from_argv(argv).or_else(|| {
        let program = argv.first()?;
        program
            .starts_with('/')
            .then(|| file_name(program))
            .flatten()
            .or_else(|| file_name(program.split_whitespace().next()?))
    })
}

fn file_name(path: &str) -> Option<String> {
    normalize_path_command_name(Path::new(path).file_name()?.to_str()?)
}

/// The end of `text` that fits in `max_bytes`, from a line start. A single line that is too long
/// is cut between two characters, and not inside a colour sequence.
fn last_lines_within(mut text: String, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text;
    }
    let excess = text.len() - max_bytes;
    let line_end = text
        .as_bytes()
        .iter()
        .skip(excess - 1)
        .position(|&byte| byte == b'\n');
    if let Some(line_end) = line_end {
        return text.split_off(excess + line_end);
    }
    let mut start = text.ceil_char_boundary(excess);
    // All of `style`'s sequences end with `m`.
    if let Some(escape) = text[..start].rfind('\x1b')
        && !text[escape..start].contains('m')
    {
        start = text[start..]
            .find('m')
            .map_or(text.len(), |end| start + end + 1);
    }
    text.split_off(start)
}

/// What was typed at the prompt, as far as it can be told from the keys alone: text that was
/// typed and then erased still counts.
#[derive(Default)]
pub(crate) struct TypedLine {
    typed: bool,
    /// The cursor may not be at the end of the line.
    moved: bool,
    sent: bool,
}

impl TypedLine {
    pub(crate) fn input(&mut self, input: &[u8]) {
        // A bracketed paste stays at the prompt, also with line ends in it.
        if input.starts_with(b"\x1b[200~") {
            self.typed = true;
            return;
        }
        for byte in input {
            match byte {
                // Ctrl+O runs the line too, in bash and zsh.
                b'\r' | b'\n' | 0x0f => {
                    self.sent |= std::mem::take(&mut self.typed);
                    self.moved = false;
                }
                // Ctrl+C drops the line.
                0x03 => (self.typed, self.moved) = (false, false),
                // So does Ctrl+U, but bash and fish keep what is after the cursor.
                0x15 => self.typed &= self.moved,
                // Ctrl+A, Ctrl+B, and the arrow and Alt keys.
                0x01 | 0x02 | 0x1b => (self.typed, self.moved) = (true, true),
                // Ctrl+L only clears the screen.
                0x0c => {}
                _ => self.typed = true,
            }
        }
    }
}

impl Terminal {
    /// Reads the text to save, away from the main thread. `None` when there is nothing new to
    /// save: a task, a terminal without a shell, or a shell that got no command since it started
    /// (its saved text is still right). The reader gives `None` while a full-screen program covers the
    /// text, and an empty string when the terminal was cleared. With the shell in front (and
    /// not a program it runs), the cursor's line is its prompt.
    pub fn saved_text_reader(
        &self,
        max_rows: usize,
        is_shell: fn(&str) -> bool,
    ) -> Option<impl FnOnce() -> Option<String> + Send + 'static + use<>> {
        let TerminalType::Pty { info, .. } = &self.terminal_type else {
            return None;
        };
        if self.task.is_some() || !self.command_was_sent() {
            return None;
        }
        // Now, and not in the reader: at quit the shell is gone before the reader runs.
        // The plain name: a login shell is called `-zsh`.
        let front = info.zenith_foreground_program();
        let at_prompt = front.is_some_and(|program| is_shell(&program));
        let term = self.term.clone();
        Some(move || {
            let term = term.lock_unfair();
            (!term.mode().contains(TermMode::ALT_SCREEN))
                .then(|| saved_text(&term, max_rows, at_prompt))
        })
    }

    /// Reads what a closed tab showed, also for a shell that got no command. `None` for a task and
    /// a terminal without a shell. Only for a terminal whose tab is gone: under a full-screen
    /// program the reader switches back to the text behind it, and the program's screen is lost.
    pub fn closed_text_reader(
        &self,
        max_rows: usize,
        max_bytes: usize,
        is_shell: fn(&str) -> bool,
    ) -> Option<impl FnOnce() -> String + Send + 'static + use<>> {
        let TerminalType::Pty { info, .. } = &self.terminal_type else {
            return None;
        };
        if self.task.is_some() {
            return None;
        }
        let front = info.zenith_foreground_program();
        let at_prompt = front.is_some_and(|program| is_shell(&program));
        let term = self.term.clone();
        Some(move || {
            let mut term = term.lock_unfair();
            if term.mode().contains(TermMode::ALT_SCREEN) {
                term.swap_alt();
            }
            last_lines_within(saved_text(&term, max_rows, at_prompt), max_bytes)
        })
    }

    /// The program that closing this terminal would stop, read now: a running task, or what the
    /// shell runs. `None` for an idle shell, and where it cannot be seen: in a remote project, after
    /// the shell ended and without a shell. A name is not yet made safe to show.
    pub fn running_program(&self, is_shell: fn(&str) -> bool) -> Option<RunningProgram> {
        if let Some(task) = &self.task {
            return (task.status == TaskStatus::Running).then(|| RunningProgram {
                name: Some(task.spawned_task.label.clone()).filter(|label| !label.is_empty()),
                argv: Vec::new(),
            });
        }
        if self.is_remote_terminal || self.child_exited.is_some() {
            return None;
        }
        let TerminalType::Pty {
            resources: PtyResources::Active(_),
            info,
        } = &self.terminal_type
        else {
            return None;
        };
        let argv = info.zenith_front_argv()?;
        if argv.is_empty() {
            // Never idle, also not a shell: it is another user's, as after `su`.
            let file = info.zenith_front_file();
            let name = file.and_then(|file| file_name(file.to_str()?));
            return Some(RunningProgram { name, argv });
        }
        // A subshell has the arguments of the shell it was forked from. What it runs cannot be told.
        front_program(argv.clone(), is_shell).or_else(|| {
            info.zenith_front_is_forked()
                .then(|| RunningProgram { name: None, argv })
        })
    }

    /// Whether it has a shell on this machine, not one on the server of a remote project.
    pub fn has_local_shell(&self) -> bool {
        self.is_pty() && !self.is_remote_terminal
    }

    /// The folder the terminal is in, or was in when its shell ended. `None` for a shell on a
    /// server, as in `working_directory`.
    pub fn last_folder(&self) -> Option<PathBuf> {
        match &self.terminal_type {
            TerminalType::Pty { info, .. } if !self.is_remote_terminal => {
                info.zenith_last_folder.lock().clone()
            }
            _ => None,
        }
    }

    /// Whether a command was given to the shell since it started: typed, pasted or sent by a key
    /// binding. Enter on an empty prompt is none.
    pub fn command_was_sent(&self) -> bool {
        self.is_pty() && self.zenith_typed.sent
    }

    /// The program in front as it was started, read now.
    pub fn foreground_program(&self) -> Option<String> {
        match &self.terminal_type {
            TerminalType::Pty { info, .. } => info.zenith_foreground_program(),
            TerminalType::DisplayOnly => None,
        }
    }

    /// Puts `text` above everything this terminal shows, also when the shell already printed
    /// something. The cursor stays at the same place in the shell's own output.
    pub fn put_text_above(&mut self, text: &str, cx: &mut Context<Self>) {
        let mut term = self.term.lock();
        if term.mode().contains(TermMode::ALT_SCREEN) {
            return;
        }
        let cursor = term.grid().cursor.clone();
        let last = last_used_row(&term);
        // Long lines wrap, also when the shell turned that off for a moment.
        let wraps_lines = term.mode().contains(TermMode::LINE_WRAP);
        let mut output = String::from("\x1b[?7h\x1b[0m\x1b[H\x1b[2J\x1b[3J");
        output.push_str(&text.replace('\n', "\r\n"));
        output.push_str("\r\n");
        output.push_str(&rows_to_text(&term, term.topmost_line().0, last).replace('\n', "\r\n"));
        let up = last - cursor.point.line.0;
        if up > 0 {
            write!(output, "\x1b[{up}A").ok();
        }
        write!(output, "\x1b[{}G", cursor.point.column.0 + 1).ok();
        if !wraps_lines {
            output.push_str("\x1b[?7l");
        }
        OutputParser::new().advance(&mut term, output.as_bytes());
        let new_cursor = &mut term.grid_mut().cursor;
        new_cursor.template = cursor.template;
        new_cursor.charsets = cursor.charsets;
        new_cursor.input_needs_wrap = cursor.input_needs_wrap;
        drop(term);
        cx.emit(Event::Wakeup);
    }
}

/// Keeps text, line breaks and colours. Everything else that could make a terminal act (moving
/// the cursor, setting the clipboard or the title) is dropped: the text comes from a file.
pub fn clean_saved_text(text: &str) -> String {
    let mut clean = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(character) = rest.chars().next() {
        if character == '\x1b'
            && let Some(sequence) = rest.strip_prefix("\x1b[")
            && let Some(end) = sequence.find(|c: char| !matches!(c, '0'..='9' | ';' | ':'))
            && sequence[end..].starts_with('m')
        {
            let length = 2 + end + 1;
            clean.push_str(&rest[..length]);
            rest = &rest[length..];
            continue;
        }
        if character == '\n' || !character.is_control() {
            clean.push(character);
        }
        rest = &rest[character.len_utf8()..];
    }
    clean
}

fn wraps(term: &AlacrittyTerm, row: i32) -> bool {
    term.grid()[Line(row)][term.last_column()]
        .flags
        .contains(Flags::WRAPLINE)
}

/// The cursor's row, or a lower one that has text.
fn last_used_row(term: &AlacrittyTerm) -> i32 {
    let cursor = term.grid().cursor.point.line.0;
    (cursor + 1..term.screen_lines() as i32)
        .rev()
        .find(|&row| !term.grid()[Line(row)].is_clear())
        .unwrap_or(cursor)
}

/// The last `max_rows` rows. At a prompt, the prompt itself is left out: the new shell prints one.
fn saved_text(term: &AlacrittyTerm, max_rows: usize, at_prompt: bool) -> String {
    let top = term.topmost_line().0;
    let mut last = if at_prompt {
        let mut prompt = term.grid().cursor.point.line.0;
        while prompt > top && wraps(term, prompt - 1) {
            prompt -= 1;
        }
        prompt - 1
    } else {
        last_used_row(term)
    };
    while last >= top && term.grid()[Line(last)].is_clear() {
        last -= 1;
    }
    if last < top {
        return String::new();
    }
    let earliest = top.max(last + 1 - max_rows as i32);
    // Start with a whole line, unless one line is longer than all the rows we keep.
    let mut first = earliest;
    while first > top && first <= last && wraps(term, first - 1) {
        first += 1;
    }
    rows_to_text(term, if first > last { earliest } else { first }, last)
}

/// Rows `first..=last` with their colours. A wrapped line stays one line.
fn rows_to_text(term: &AlacrittyTerm, first: i32, last: i32) -> String {
    let mut text = String::new();
    let plain = style(&Cell::default());
    for row in first..=last {
        let cells = &term.grid()[Line(row)];
        let wrapped = wraps(term, row);
        let columns = if wrapped {
            term.columns()
        } else {
            (0..term.columns())
                .rev()
                .find(|&column| cells[Column(column)] != Cell::default())
                .map_or(0, |column| column + 1)
        };
        let mut current = plain.clone();
        let mut previous: Option<&Cell> = None;
        for column in 0..columns {
            let cell = &cells[Column(column)];
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            // Neighbours mostly look the same. This runs with the terminal locked, so be quick.
            let same = previous.is_some_and(|previous| {
                (previous.fg, previous.bg, previous.flags) == (cell.fg, cell.bg, cell.flags)
            });
            if !same {
                let next = style(cell);
                if next != current {
                    text.push_str(&next);
                    current = next;
                }
            }
            previous = Some(cell);
            text.push(if cell.c.is_control() { ' ' } else { cell.c });
            text.extend(cell.zerowidth().into_iter().flatten());
        }
        if current != plain {
            text.push_str(&plain);
        }
        if !wrapped && row < last {
            text.push('\n');
        }
    }
    text
}

/// The escape sequence that sets the cell's colours and style from scratch.
fn style(cell: &Cell) -> String {
    let mut codes = String::from("\x1b[0");
    for (flag, code) in [
        (Flags::BOLD, ";1"),
        (Flags::DIM, ";2"),
        (Flags::ITALIC, ";3"),
        (Flags::ALL_UNDERLINES, ";4"),
        (Flags::INVERSE, ";7"),
        (Flags::HIDDEN, ";8"),
        (Flags::STRIKEOUT, ";9"),
    ] {
        if cell.flags.intersects(flag) {
            codes.push_str(code);
        }
    }
    push_color(&mut codes, cell.fg, 30);
    push_color(&mut codes, cell.bg, 40);
    codes.push('m');
    codes
}

/// `base` is 30 for the text colour and 40 for the background.
fn push_color(codes: &mut String, color: Color, base: usize) {
    match color {
        Color::Named(NamedColor::Foreground | NamedColor::Background) => {}
        Color::Named(name) => match name as usize {
            index @ 0..=7 => {
                write!(codes, ";{}", base + index).ok();
            }
            index @ 8..=15 => {
                write!(codes, ";{}", base + 60 + index - 8).ok();
            }
            _ => {}
        },
        Color::Indexed(index) => {
            write!(codes, ";{};5;{index}", base + 8).ok();
        }
        Color::Spec(rgb) => {
            write!(codes, ";{};2;{};{};{}", base + 8, rgb.r, rgb.g, rgb.b).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        TerminalBuilder,
        terminal_settings::{AlternateScroll, CursorShape},
    };
    use gpui::{AppContext as _, Entity, TestAppContext};
    use util::paths::PathStyle;

    fn terminal(cx: &mut TestAppContext, output: &str) -> Entity<Terminal> {
        cx.new(|cx| {
            let mut terminal = TerminalBuilder::new_display_only(
                CursorShape::default(),
                AlternateScroll::On,
                None,
                0,
                cx.background_executor(),
                PathStyle::local(),
            )
            .subscribe(cx);
            terminal.write_output(output.as_bytes(), cx);
            terminal
        })
    }

    fn saved(cx: &mut TestAppContext, output: &str, max_rows: usize, at_prompt: bool) -> String {
        terminal(cx, output).read_with(cx, |terminal, _| {
            saved_text(&terminal.term.lock_unfair(), max_rows, at_prompt)
        })
    }

    #[gpui::test]
    fn colours_wide_characters_and_long_lines_survive_a_round_trip(cx: &mut TestAppContext) {
        let long = "x".repeat(250);
        let output = format!(
            "\x1b[1;31mred\x1b[0m plain \x1b[48;5;33mblue\x1b[0m \x1b[38;2;1;2;3mrgb\x1b[0m\n\
             日本 e\u{301} \x1b[93mbright\x1b[0m\n\n{long}\nend"
        );
        let first = saved(cx, &output, 1000, false);
        assert!(first.contains("\x1b[0;1;31mred\x1b[0m plain \x1b[0;48;5;33mblue\x1b[0m"));
        assert!(first.contains("日本 e\u{301} \x1b[0;93mbright"));
        assert!(first.contains(&format!("\n\n{long}\nend")), "{first:?}");
        assert_eq!(clean_saved_text(&first), first);
        assert_eq!(saved(cx, &first, 1000, false), first);
    }

    #[gpui::test]
    fn the_prompt_and_empty_rows_at_the_end_are_left_out(cx: &mut TestAppContext) {
        let wrapped_prompt = "p".repeat(130);
        assert_eq!(saved(cx, "one\ntwo\n\n$ ", 1000, true), "one\ntwo");
        assert_eq!(
            saved(cx, &format!("one\n{wrapped_prompt}"), 1000, true),
            "one"
        );
        assert_eq!(saved(cx, "one\ntwo", 1000, false), "one\ntwo");
        assert_eq!(saved(cx, "$ ", 1000, true), "");
    }

    #[gpui::test]
    fn only_the_last_rows_are_kept_and_start_with_a_whole_line(cx: &mut TestAppContext) {
        let lines: Vec<_> = (0..50).map(|line| line.to_string()).collect();
        assert_eq!(saved(cx, &lines.join("\n"), 3, false), "47\n48\n49");
        let long = "x".repeat(250);
        assert_eq!(saved(cx, &format!("{long}\na\nb"), 3, false), "a\nb");
        assert_eq!(saved(cx, &long, 2, false).len(), 150);
    }

    #[gpui::test]
    fn old_text_goes_above_what_the_shell_printed(cx: &mut TestAppContext) {
        // More rows than the terminal is high, and a cursor in the middle of a line.
        let shell = "a\nb\nc\nd\ne\nf\ng\n\x1b[32m$ abc\x1b[0m\x1b[2D";
        for (shell, expected) in [
            (shell, "old\nline\na\nb\nc\nd\ne\nf\ng\n$ aX"),
            ("", "old\nline\nX"),
        ] {
            let terminal = terminal(cx, shell);
            terminal.update(cx, |terminal, cx| {
                terminal.put_text_above("old\nline", cx);
                terminal.write_output(b"X\x1b[K", cx);
            });
            let text = terminal.read_with(cx, |terminal, _| terminal.get_content());
            assert_eq!(text.trim_end(), expected);
        }
    }

    #[gpui::test]
    fn old_lines_wrap_although_the_shell_turned_wrapping_off(cx: &mut TestAppContext) {
        let long = "x".repeat(250);
        let terminal = terminal(cx, "\x1b[?7l$ ");
        terminal.update(cx, |terminal, cx| {
            terminal.put_text_above(&long, cx);
            let term = terminal.term.lock_unfair();
            assert!(!term.mode().contains(TermMode::LINE_WRAP));
            assert_eq!(saved_text(&term, 1000, true), long);
        });
    }

    #[test]
    fn only_text_and_colours_are_read_back() {
        assert_eq!(
            clean_saved_text(
                "a\x1b[1;31mb\x1b[0m\x1b]52;c;aGk=\x07\x1b[2J\x1b[5n\x1bc\r\u{9b}d\ne"
            ),
            "a\x1b[1;31mb\x1b[0m]52;c;aGk=[2J[5ncd\ne"
        );
        assert_eq!(clean_saved_text("x\x1b["), "x[");
        assert_eq!(clean_saved_text("x\x1b[31"), "x[31");
        let line = restored_line("Dec 25, 10:43 PM");
        assert_eq!(clean_saved_text(&line), line);
    }
}

#[cfg(all(test, unix))]
mod running_program_tests {
    use std::{
        path::PathBuf,
        sync::Arc,
        time::{Duration, Instant},
    };

    use alacritty_terminal::term::TermMode;
    use collections::HashMap;
    use gpui::{AppContext as _, Entity, TestAppContext};
    use task::{Shell, SpawnInTerminal};
    use util::paths::PathStyle;

    use super::{RunningProgram, front_program, last_lines_within, program_name};
    use crate::{
        Terminal, TerminalBuilder, TerminalMode, TerminalType,
        pty_info::PtyProcessInfo,
        terminal_settings::{AlternateScroll, CursorShape},
    };

    fn is_shell(program: &str) -> bool {
        let name = program.rsplit('/').next().unwrap_or(program);
        matches!(name.trim_start_matches('-'), "sh" | "bash" | "zsh")
    }

    /// Ends the shell and what runs in it, also when the test fails.
    struct RealShell {
        terminal: Entity<Terminal>,
        info: Arc<PtyProcessInfo>,
    }

    impl Drop for RealShell {
        fn drop(&mut self) {
            // Once the shell has ended, its pty number can belong to another test's shell.
            let shell = self.info.pid_getter().fallback_pid().as_u32();
            // SAFETY: signal 0 only asks whether the process is there.
            if unsafe { libc::kill(shell as i32, 0) } == 0 {
                self.info.kill_current_process();
                self.info.kill_child_process();
            }
        }
    }

    async fn spawn(
        cx: &mut TestAppContext,
        args: &[&str],
        directory: Option<PathBuf>,
        task: Option<&str>,
    ) -> RealShell {
        cx.executor().allow_parking();
        cx.update(|cx| {
            let settings_store = settings::SettingsStore::test(cx);
            cx.set_global(settings_store);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
        });
        let mode = match task {
            Some(label) => TerminalMode::task(SpawnInTerminal {
                label: label.to_string(),
                ..Default::default()
            }),
            None => TerminalMode::interactive(),
        };
        // Nothing of the user's own shell setup.
        let env = [
            ("ENV", ""),
            ("BASH_ENV", ""),
            ("PROMPT_COMMAND", ""),
            ("HISTFILE", "/dev/null"),
            ("PS1", "$ "),
        ]
        .map(|(name, value)| (name.to_string(), value.to_string()));
        let shell = Shell::WithArguments {
            program: "/bin/sh".to_string(),
            args: args.iter().map(|argument| argument.to_string()).collect(),
            title_override: None,
        };
        let builder = cx
            .update(|cx| {
                TerminalBuilder::new(
                    directory,
                    mode,
                    shell,
                    HashMap::from_iter(env),
                    CursorShape::default(),
                    AlternateScroll::On,
                    None,
                    Vec::new(),
                    Duration::ZERO,
                    false,
                    0,
                    cx,
                    Vec::new(),
                    PathStyle::local(),
                )
            })
            .await
            .expect("/bin/sh starts");
        let terminal = cx.new(|cx| builder.subscribe(cx));
        let info = terminal.read_with(cx, |terminal, _| match &terminal.terminal_type {
            TerminalType::Pty { info, .. } => info.clone(),
            TerminalType::DisplayOnly => panic!("no pty"),
        });
        RealShell { terminal, info }
    }

    /// Real processes: waits in real time.
    fn wait_until(cx: &mut TestAppContext, mut done: impl FnMut(&mut TestAppContext) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            cx.run_until_parked();
            if done(cx) {
                return;
            }
            assert!(Instant::now() < deadline, "timed out");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Types `line` and waits until the program in front was started as `argv`.
    fn run(cx: &mut TestAppContext, shell: &RealShell, line: &str, argv: &[&str]) {
        shell.terminal.update(cx, |terminal, _| {
            terminal.input(format!("{line}\r").into_bytes())
        });
        let argv: Vec<String> = argv.iter().map(|part| part.to_string()).collect();
        wait_until(cx, |_| {
            shell.info.zenith_front_argv().as_ref() == Some(&argv)
        });
    }

    fn running(cx: &mut TestAppContext, shell: &RealShell) -> Option<RunningProgram> {
        shell
            .terminal
            .read_with(cx, |terminal, _| terminal.running_program(is_shell))
    }

    fn program(name: Option<&str>, argv: &[&str]) -> Option<RunningProgram> {
        Some(RunningProgram {
            name: name.map(str::to_string),
            argv: argv.iter().map(|part| part.to_string()).collect(),
        })
    }

    #[gpui::test]
    async fn a_program_the_shell_runs_is_running(cx: &mut TestAppContext) {
        let shell = spawn(cx, &["-i"], None, None).await;
        assert_eq!(running(cx, &shell), None);
        run(cx, &shell, "sleep 60", &["sleep", "60"]);
        assert_eq!(
            running(cx, &shell),
            program(Some("sleep"), &["sleep", "60"])
        );

        let mut slowest = Duration::ZERO;
        let start = Instant::now();
        for _ in 0..200 {
            let call = Instant::now();
            assert!(running(cx, &shell).is_some());
            slowest = slowest.max(call.elapsed());
        }
        eprintln!(
            "running_program: mean {:?}, slowest {slowest:?} of 200",
            start.elapsed() / 200
        );

        shell.terminal.update(cx, |terminal, _| {
            assert!(terminal.has_local_shell());
            terminal.is_remote_terminal = true;
            assert!(!terminal.has_local_shell());
        });
        assert_eq!(running(cx, &shell), None);
    }

    #[gpui::test]
    async fn a_shell_running_a_script_is_running(cx: &mut TestAppContext) {
        let directory = std::env::temp_dir().join(format!("zenith-running-{}", std::process::id()));
        std::fs::create_dir_all(&directory).expect("temporary directory");
        std::fs::write(directory.join("deploy.sh"), "sleep 60\necho done\n").expect("script");
        let shell = spawn(cx, &["-i"], Some(directory.clone()), None).await;
        run(cx, &shell, "/bin/sh deploy.sh", &["/bin/sh", "deploy.sh"]);
        let found = running(cx, &shell);
        std::fs::remove_dir_all(&directory).expect("remove temporary directory");
        assert_eq!(found, program(Some("deploy.sh"), &["/bin/sh", "deploy.sh"]));
    }

    #[gpui::test]
    async fn a_nested_shell_at_its_prompt_is_idle(cx: &mut TestAppContext) {
        let shell = spawn(cx, &["-i"], None, None).await;
        run(cx, &shell, "/bin/sh -i", &["/bin/sh", "-i"]);
        // Until it runs `exec`, the new process looks like a subshell.
        wait_until(cx, |_| !shell.info.zenith_front_is_forked());
        assert_eq!(running(cx, &shell), None);
    }

    #[gpui::test]
    async fn a_subshell_is_running(cx: &mut TestAppContext) {
        let shell = spawn(cx, &["-i"], None, None).await;
        let argv = ["/bin/sh", "-i"];
        run(cx, &shell, "(sleep 60; echo done)", &argv);
        assert_eq!(running(cx, &shell), program(None, &argv));
    }

    #[gpui::test]
    async fn a_loop_piped_to_a_program_is_running(cx: &mut TestAppContext) {
        let shell = spawn(cx, &["-i"], None, None).await;
        let argv = ["/bin/sh", "-i"];
        run(cx, &shell, "while true; do sleep 1; done | cat", &argv);
        assert_eq!(running(cx, &shell), program(None, &argv));
    }

    #[gpui::test]
    async fn a_pipeline_whose_first_program_ended_has_no_name(cx: &mut TestAppContext) {
        let shell = spawn(cx, &["-i"], None, None).await;
        run(cx, &shell, "/usr/bin/true | sleep 60", &[]);
        assert_eq!(running(cx, &shell), program(None, &[]));
    }

    #[gpui::test]
    async fn a_task_is_running_until_it_ends(cx: &mut TestAppContext) {
        let shell = spawn(cx, &["-c", "sleep 60"], None, Some("build 日本")).await;
        assert_eq!(running(cx, &shell), program(Some("build 日本"), &[]));
        shell.terminal.read_with(cx, |terminal, _| {
            assert!(terminal.closed_text_reader(10, 100, is_shell).is_none());
        });
        let ended = shell
            .terminal
            .read_with(cx, |terminal, cx| terminal.wait_for_completed_task(cx));
        shell.info.kill_child_process();
        ended.await;
        assert_eq!(running(cx, &shell), None);
    }

    fn closed_text(
        cx: &mut TestAppContext,
        shell: &RealShell,
        max_rows: usize,
        max_bytes: usize,
    ) -> Option<String> {
        let read = shell.terminal.read_with(cx, |terminal, _| {
            terminal.closed_text_reader(max_rows, max_bytes, is_shell)
        });
        read.map(|read| read())
    }

    // `top` runs as root on macOS, so its arguments cannot be read.
    #[cfg(target_os = "macos")]
    #[gpui::test]
    async fn a_program_of_another_user_is_named_by_its_file(cx: &mut TestAppContext) {
        let shell = spawn(cx, &["-i"], None, None).await;
        run(cx, &shell, "/usr/bin/top", &[]);
        assert_eq!(running(cx, &shell), program(Some("top"), &[]));
    }

    #[cfg(target_os = "macos")]
    #[gpui::test]
    async fn a_program_of_another_user_in_place_of_a_shell_is_running(cx: &mut TestAppContext) {
        let shell = spawn(cx, &["-i"], None, None).await;
        run(cx, &shell, "/bin/sh -i", &["/bin/sh", "-i"]);
        wait_until(cx, |_| !shell.info.zenith_front_is_forked());
        // The same process, so its old arguments must not be taken for its own.
        run(cx, &shell, "exec /usr/bin/top", &[]);
        assert_eq!(running(cx, &shell), program(Some("top"), &[]));
    }

    #[gpui::test]
    async fn a_shell_that_ends_at_once_keeps_its_folder(cx: &mut TestAppContext) {
        let folder = std::fs::canonicalize(env!("CARGO_MANIFEST_DIR")).ok();
        let shell = spawn(cx, &["-c", "exit 1"], folder.clone(), None).await;
        wait_until(cx, |cx| {
            shell
                .terminal
                .read_with(cx, |terminal, _| terminal.child_exited.is_some())
        });
        let last = shell
            .terminal
            .read_with(cx, |terminal, _| terminal.last_folder());
        assert_eq!(last, folder);
    }

    #[gpui::test]
    async fn the_last_folder_outlives_the_shell(cx: &mut TestAppContext) {
        let folder = std::fs::canonicalize(env!("CARGO_MANIFEST_DIR")).ok();
        let shell = spawn(cx, &["-i"], folder.clone(), None).await;
        let folders = |cx: &mut TestAppContext| {
            shell.terminal.read_with(cx, |terminal, _| {
                (terminal.working_directory(), terminal.last_folder())
            })
        };
        wait_until(cx, |cx| folders(cx) == (folder.clone(), folder.clone()));
        assert!(shell.info.kill_child_process());
        wait_until(cx, |cx| folders(cx).0.is_none());
        assert_eq!(folders(cx).1, folder);

        shell
            .terminal
            .update(cx, |terminal, _| terminal.is_remote_terminal = true);
        assert_eq!(folders(cx).1, None);
    }

    #[gpui::test]
    async fn a_closed_shell_keeps_its_text_without_a_command(cx: &mut TestAppContext) {
        let script = "printf 'one\\ntwo\\n'; exec sleep 60";
        let shell = spawn(cx, &["-c", script], None, None).await;
        wait_until(cx, |cx| {
            shell
                .terminal
                .read_with(cx, |terminal, _| terminal.get_content().contains("two"))
        });
        // The process we spawned is in front, whatever it became.
        assert_eq!(running(cx, &shell), None);
        shell.terminal.read_with(cx, |terminal, _| {
            assert!(terminal.saved_text_reader(10, is_shell).is_none());
        });
        assert_eq!(
            closed_text(cx, &shell, 1000, 100).as_deref(),
            Some("one\ntwo")
        );
        assert_eq!(closed_text(cx, &shell, 1, 100).as_deref(), Some("two"));
        assert_eq!(closed_text(cx, &shell, 1000, 6).as_deref(), Some("two"));
    }

    #[gpui::test]
    async fn a_closed_full_screen_program_leaves_the_text_behind_it(cx: &mut TestAppContext) {
        let script = "printf 'one\\n\\033[?1049hfullscreen'; exec sleep 60";
        let shell = spawn(cx, &["-c", script], None, None).await;
        wait_until(cx, |cx| {
            shell.terminal.read_with(cx, |terminal, _| {
                terminal
                    .term
                    .lock_unfair()
                    .mode()
                    .contains(TermMode::ALT_SCREEN)
                    && terminal.get_content().contains("fullscreen")
            })
        });
        assert_eq!(closed_text(cx, &shell, 1000, 100).as_deref(), Some("one"));
    }

    fn arguments(argv: &[&str]) -> Vec<String> {
        argv.iter().map(|part| part.to_string()).collect()
    }

    #[test]
    fn programs_are_named_however_they_were_started() {
        for (argv, expected) in [
            (&["npm run dev"][..], Some("npm")),
            (&["/usr/bin/vim", "a"], Some("vim")),
            (&["node", "/x/bin/npm", "run"], Some("npm")),
            (&["/Applications/My Tools/bin/php", "artisan"], Some("php")),
            (&["./bin/serve --port 1"], Some("serve")),
            (&["日本"], None),
            (&[""], None),
            (&[], None),
        ] {
            let name = program_name(&arguments(argv));
            assert_eq!(name.as_deref(), expected, "{argv:?}");
        }
    }

    #[test]
    fn only_a_shell_with_nothing_to_run_is_idle() {
        // The outer `None` is idle.
        for (argv, expected) in [
            (&["-zsh"][..], None),
            (&["bash", "--norc", "-i"], None),
            (&["/bin/bash", "./x/deploy.sh"], Some(Some("deploy.sh"))),
            (&["bash", "-c", "make all"], Some(Some("bash"))),
            (&["bash", "-lc"], Some(Some("bash"))),
            (&["sh", "日本.sh"], Some(None)),
            (&["tmux"], Some(Some("tmux"))),
            (&["bash", "--rcfile", "/tmp/rc", "-i"], None),
            (&["bash", "--init-file", "/tmp/rc"], None),
            (&["bash", "-o", "vi"], None),
            (&["bash", "+O", "extglob"], None),
            (&["bash", "-euo", "pipefail"], None),
            (
                &["/bin/bash", "./deploy.sh", "-c", "staging"],
                Some(Some("deploy.sh")),
            ),
            (&[], Some(None)),
        ] {
            let found = front_program(arguments(argv), is_shell).map(|program| program.name);
            let expected = expected.map(|name: Option<&str>| name.map(str::to_string));
            assert_eq!(found, expected, "{argv:?}");
        }
    }

    #[test]
    fn kept_text_is_cut_at_a_line_or_a_character() {
        for (text, max_bytes, expected) in [
            ("one\ntwo", 7, "one\ntwo"),
            ("one\ntwo\nthree", 9, "two\nthree"),
            ("one\ntwo\nthree", 8, "three"),
            ("日本語", 7, "本語"),
            ("a\n日本語", 4, "語"),
            ("\x1b[0;31mabc", 6, "abc"),
            ("abc", 0, ""),
        ] {
            let kept = last_lines_within(text.to_string(), max_bytes);
            assert_eq!(kept, expected, "{text:?} in {max_bytes}");
        }
    }
}

#[cfg(test)]
mod typed_line_tests {
    use super::{TypedLine, restored_line, without_restored_lines};

    #[test]
    fn restored_lines_of_earlier_restarts_go_away() {
        let old = restored_line("Dec 25, 10:43 PM");
        let text = format!("a\n{old}\nLast login\n\x1b[0;1mb\x1b[0m\n{old}\nRestored · by hand");
        assert_eq!(
            without_restored_lines(&text),
            "a\nLast login\n\x1b[0;1mb\x1b[0m\nRestored · by hand"
        );
        for before in ["$ grep ", "\x1b[0;35mfile\x1b[0m:"] {
            let printed = format!("{before}{old}");
            assert_eq!(without_restored_lines(&printed), printed);
        }
    }

    #[test]
    fn only_a_line_with_something_in_it_is_a_command() {
        for (keys, sent) in [
            (&["\r", "\r", "\r"][..], false),
            (&["l", "s", "\x03", "\r"], false),
            (&["l", "s", "\x15", "\r"], false),
            (&["sudo ls", "\x1bb", "\x15", "\r"], true),
            (&["ls", "\x01", "\x03", "l", "\x15", "\r"], false),
            (&["ls", "\x0f"], true),
            (&["\x0c", "\r"], false),
            (&["l", "\x0c", "\r"], true),
            (&["\x1b[200~ls\nls\x1b[201~"], false),
            (&["\x1b[200~ls\x1b[201~", "\r"], true),
            (&["\r", "l", "\r"], true),
            (&["\x1b[A", "\r"], true),
            (&["claude\r"], true),
        ] {
            let mut line = TypedLine::default();
            for key in keys {
                line.input(key.as_bytes());
            }
            assert_eq!(line.sent, sent, "{keys:?}");
        }
    }
}
