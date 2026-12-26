//! Zenith: a terminal's text as a string with its colours, and that string put back above what a
//! new shell printed (`zenith.terminal.restore_text`, plan 38 "Restore"). The files and the rules
//! for when to save live in `terminal_view::zenith_restore_text`.

use std::fmt::Write as _;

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
    Event, Terminal, TerminalType,
    alacritty::{AlacrittyTerm, OutputParser},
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
