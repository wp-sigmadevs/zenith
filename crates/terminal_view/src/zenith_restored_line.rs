//! Zenith: draws the "Restored · …" line between a tab's old text and its new shell (mockup 36b):
//! small muted text in the middle of the row with a rule on each side. The line is ordinary
//! terminal text, so it can be selected and searched; only its drawing differs.

use gpui::{App, Bounds, Pixels, Point, TextAlign, TextRun, Window, fill, point, px, size};
use settings::Settings as _;
use terminal::{RESTORED_MARK, TerminalBounds};
use ui::ActiveTheme as _;

use crate::terminal_element::BatchedTextRun;

const GAP: Pixels = px(10.);
const TEXT_SIZE: Pixels = px(12.);

pub(crate) struct RestoredLine {
    row: i32,
    text: String,
    /// The column after the text so far.
    end: i32,
}

/// Separates the "Restored" rows from the text that is painted as a grid.
pub(crate) fn split(runs: Vec<BatchedTextRun>) -> (Vec<BatchedTextRun>, Vec<RestoredLine>) {
    let start = format!("R{RESTORED_MARK}");
    let mut lines: Vec<RestoredLine> = Vec::new();
    let mut grid = Vec::with_capacity(runs.len());
    for run in runs {
        let row = run.start_point.line();
        let column = run.start_point.column();
        let end = column + run.cell_count as i32;
        if let Some(line) = lines.last_mut().filter(|line| line.row == row) {
            // Blank cells are not part of any run.
            let gap = (column - line.end).max(0) as usize;
            line.text.push_str(&" ".repeat(gap));
            line.text.push_str(&run.text);
            line.end = end;
        } else if column == 0 && run.text.starts_with(&start) {
            let text = run.text.replace(RESTORED_MARK, "");
            lines.push(RestoredLine { row, text, end });
        } else {
            grid.push(run);
        }
    }
    (grid, lines)
}

pub(crate) fn paint(
    lines: &[RestoredLine],
    origin: Point<Pixels>,
    dimensions: &TerminalBounds,
    window: &mut Window,
    cx: &mut App,
) {
    if lines.is_empty() {
        return;
    }
    let colors = cx.theme().colors();
    let (text_color, rule_color) = (colors.text_muted, colors.border_variant);
    let font = theme_settings::ThemeSettings::get_global(cx)
        .ui_font
        .clone();
    let width = dimensions.bounds.size.width;
    for line in lines {
        let top = origin.y + line.row as f32 * dimensions.line_height;
        let run = TextRun {
            len: line.text.len(),
            font: font.clone(),
            color: text_color,
            ..Default::default()
        };
        let text =
            window
                .text_system()
                .shape_line(line.text.clone().into(), TEXT_SIZE, &[run], None);
        let text_left = ((width - text.width) / 2.).max(px(0.));
        let rule = (text_left - GAP).max(px(0.));
        let middle = top + (dimensions.line_height / 2.).floor();
        for left in [origin.x, origin.x + width - rule] {
            let bounds = Bounds::new(point(left, middle), size(rule, px(1.)));
            window.paint_quad(fill(bounds, rule_color));
        }
        let place = point(origin.x + text_left, top);
        text.paint(
            place,
            dimensions.line_height,
            TextAlign::Left,
            None,
            window,
            cx,
        )
        .ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal_element::LayoutPoint;

    fn run(row: i32, column: i32, text: &str) -> BatchedTextRun {
        BatchedTextRun {
            start_point: LayoutPoint::new(row, column),
            text: text.into(),
            cell_count: text.chars().filter(|&c| c != RESTORED_MARK).count(),
            style: TextRun::default(),
            font_size: TEXT_SIZE.into(),
        }
    }

    #[test]
    fn only_the_restored_row_leaves_the_grid() {
        let (grid, lines) = split(vec![
            run(0, 0, "Restored by hand"),
            run(1, 0, "R\u{2063}estored"),
            run(1, 9, "·"),
            run(1, 11, "Dec"),
            run(1, 15, "25"),
            run(2, 0, "$ "),
            run(2, 2, "echo R\u{2063}estored"),
        ]);
        let grid: Vec<_> = grid.iter().map(|run| run.text.as_str()).collect();
        assert_eq!(grid, ["Restored by hand", "$ ", "echo R\u{2063}estored"]);
        let lines: Vec<_> = lines
            .iter()
            .map(|line| (line.row, line.text.as_str()))
            .collect();
        assert_eq!(lines, [(1, "Restored · Dec 25")]);
    }
}
