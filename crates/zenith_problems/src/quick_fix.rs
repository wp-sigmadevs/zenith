//! The quick-fix menu of a problem row (board 32): PHPCBF for the file, the tool's own
//! ignore comment, and the jump to the source.

use super::*;
use anyhow::Context as _;
use gpui::{DismissEvent, MouseButton, MouseDownEvent, Stateful, anchored, deferred};
use project::LspAction;
use text::Bias;
use ui::ContextMenuEntry;
use workspace::notifications::NotifyTaskExt as _;
use zenith_inspections::SuppressProvider;

pub(super) struct QuickFixMenu {
    menu: Entity<ContextMenu>,
    /// The row it was opened on.
    ix: usize,
    /// Where the pointer was; a menu opened by key hangs under its row.
    position: Option<gpui::Point<Pixels>>,
    _dismiss: Subscription,
}

/// A finding as its row shows it, to be found again in the buffer as it is now: unsaved
/// edits move lines that the row does not follow.
#[derive(Clone)]
pub(super) struct Finding {
    message: SharedString,
    rule: Option<SharedString>,
    source: Option<SharedString>,
    point: Point,
    /// Its place among the equal findings of the file, and how many there are.
    nth: usize,
    count: usize,
}

impl Finding {
    pub(super) fn of(problems: &[Problem], ix: usize) -> Self {
        let problem = &problems[ix];
        let mut finding = Self {
            message: problem.message.clone(),
            rule: problem.rule.clone(),
            source: problem.source.clone(),
            point: problem.point,
            nth: 0,
            count: 0,
        };
        finding.nth = problems[..ix]
            .iter()
            .filter(|other| finding.is(other))
            .count();
        finding.count = problems.iter().filter(|other| finding.is(other)).count();
        finding
    }

    fn is(&self, problem: &Problem) -> bool {
        problem.message == self.message
            && problem.rule == self.rule
            && problem.source == self.source
    }

    /// `None` when equal findings came or went, so that the order says nothing.
    fn find(&self, snapshot: &BufferSnapshot) -> Option<Point> {
        let mut equal = collect(snapshot);
        equal.retain(|problem| self.is(problem));
        if equal.len() != self.count {
            return None;
        }
        equal.get(self.nth).map(|problem| problem.point)
    }

    /// Where to put the cursor in `editor`: the row's place when the finding is not found.
    pub(super) fn live_point(&self, editor: &Editor, cx: &App) -> Point {
        editor
            .buffer()
            .read(cx)
            .as_singleton()
            .and_then(|buffer| self.find(&buffer.read(cx).snapshot()))
            .unwrap_or(self.point)
    }
}

/// What the menu acts on, copied from the row so that a refresh cannot change it.
#[derive(Clone)]
pub(super) struct Target {
    path: ProjectPath,
    finding: Finding,
}

impl ProblemsPanel {
    pub(super) fn target(&self, ix: usize) -> Option<Target> {
        let Some(Row::Problem(group_ix, problem_ix)) = self.rows.get(ix).copied() else {
            return None;
        };
        let (path, finding) = self.finding(group_ix, problem_ix);
        Some(Target { path, finding })
    }

    /// alt-enter in the open quick-fix menu: the menu's file, not the selected row's.
    pub(super) fn fix_selected(
        &mut self,
        _: &FixFromQuickFixes,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(path) = self.menu_fix.take() {
            self.fix_file(&path, window, cx);
        }
    }

    pub(super) fn show_quick_fixes(
        &mut self,
        _: &ShowQuickFixes,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(ix) = self.selected {
            self.open_quick_fixes(ix, None, window, cx);
        }
    }

    /// Right-click on a problem row opens its menu.
    pub(super) fn with_quick_fix_click(
        row: Stateful<Div>,
        ix: usize,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        row.on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                // Or the row takes the focus back from the menu.
                window.prevent_default();
                this.open_quick_fixes(ix, Some(event.position), window, cx);
            }),
        )
    }

    /// Nothing opens for a file or group row, or with inspections switched off.
    fn open_quick_fixes(
        &mut self,
        ix: usize,
        position: Option<gpui::Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Row::Problem(group_ix, problem_ix)) = self.rows.get(ix).copied() else {
            return;
        };
        let Some(target) = self.target(ix).filter(|_| self.run.is_some()) else {
            return;
        };
        self.select(ix, cx);
        let (_, problem) = self.problem(group_ix, problem_ix);
        let fixable = problem.fixable;
        let analyzer = match problem.source.as_deref() {
            Some("phpcs") => Some(Analyzer::Phpcs),
            Some("phpstan") => Some(Analyzer::Phpstan),
            _ => None,
        };
        self.menu_fix = fixable.then(|| target.path.clone());
        let panel = cx.weak_entity();
        let list_focus = self.list_focus.clone();
        let menu = ContextMenu::build(window, cx, move |mut menu, _, _| {
            let icon_size = IconSize::Custom(rems(15. / 16.));
            menu = menu.context(list_focus).fixed_width(px(432.).into());
            if fixable {
                let (panel, target) = (panel.clone(), target.clone());
                menu = menu.header("Quick Fix").item(
                    ContextMenuEntry::new("Fix this file with PHPCBF")
                        .icon(IconName::ZenithWrench)
                        .icon_size(icon_size)
                        .icon_position(IconPosition::Start)
                        .icon_color(Color::Success)
                        .action(FixFromQuickFixes.boxed_clone())
                        .handler(move |window, cx| {
                            panel
                                .update(cx, |this, cx| this.fix_file(&target.path, window, cx))
                                .log_err();
                        }),
                );
            }
            if let Some(analyzer) = analyzer {
                let (panel, target) = (panel.clone(), target.clone());
                let comment = match (analyzer, &target.finding.rule) {
                    (Analyzer::Phpcs, Some(rule)) => format!("// phpcs:ignore {rule}"),
                    (Analyzer::Phpcs, None) => "// phpcs:ignore".to_string(),
                    (Analyzer::Phpstan, Some(rule)) => format!("// @phpstan-ignore {rule}"),
                    (Analyzer::Phpstan, None) => "// @phpstan-ignore-next-line".to_string(),
                };
                menu = menu.header("Suppress").item(
                    ContextMenuEntry::new(format!("Add {}", visible(&comment)))
                        .icon(IconName::EyeOff)
                        .icon_size(icon_size)
                        .icon_position(IconPosition::Start)
                        .handler(move |window, cx| {
                            panel
                                .update(cx, |this, cx| {
                                    this.suppress(target.clone(), analyzer, window, cx)
                                })
                                .log_err();
                        }),
                );
            }
            if fixable || analyzer.is_some() {
                menu = menu.separator();
            }
            let mut jump = ContextMenuEntry::new("Jump to source")
                .icon(IconName::File)
                .icon_size(icon_size)
                .icon_position(IconPosition::Start)
                .handler(move |window, cx| {
                    panel
                        .update(cx, |this, cx| {
                            let (path, finding) = (target.path.clone(), target.finding.clone());
                            this.open(path, finding, window, cx)
                        })
                        .log_err();
                });
            // Enter runs the first entry, so only there does the key jump.
            if !fixable && analyzer.is_none() {
                jump = jump.action(menu::Confirm.boxed_clone());
            }
            menu.item(jump)
        });
        let dismiss = cx.subscribe_in(&menu, window, |this, menu, _: &DismissEvent, window, cx| {
            if this
                .quick_fixes
                .as_ref()
                .is_some_and(|open| open.menu == *menu)
            {
                // Closed by a click elsewhere: the focus stays where the user put it.
                if menu.focus_handle(cx).contains_focused(window, cx) {
                    window.focus(&this.list_focus, cx);
                }
                this.quick_fixes = None;
                // The menu closes before its own key's action arrives, which still needs the path.
                cx.defer_in(window, |this, _, _| {
                    if this.quick_fixes.is_none() {
                        this.menu_fix = None;
                    }
                });
                cx.notify();
            }
        });
        window.focus(&menu.focus_handle(cx), cx);
        if position.is_none() {
            menu.update(cx, |menu, cx| {
                menu.select_first(&menu::SelectFirst, window, cx)
            });
        }
        self.quick_fixes = Some(QuickFixMenu {
            menu,
            ix,
            position,
            _dismiss: dismiss,
        });
        cx.notify();
    }

    /// The menu opened by the pointer, or the one that hangs under row `ix`.
    pub(super) fn render_quick_fixes(&self, ix: Option<usize>) -> Option<AnyElement> {
        let open = self.quick_fixes.as_ref()?;
        let place = match (ix, open.position) {
            (None, Some(position)) => anchored().position(position),
            (Some(ix), None) if ix == open.ix => anchored().offset(gpui::point(px(38.), px(24.))),
            _ => return None,
        };
        Some(
            // The context tells the keymap this menu from the panel's others.
            deferred(
                place.snap_to_window().child(
                    div()
                        .key_context("ProblemsQuickFixes")
                        .child(open.menu.clone()),
                ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    fn fix_file(&mut self, path: &ProjectPath, window: &mut Window, cx: &mut Context<Self>) {
        let Some(abs_path) = self.project.read(cx).absolute_path(path, cx) else {
            return;
        };
        #[cfg(test)]
        self.fixed.push(vec![abs_path.clone()]);
        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };
        let files = vec![(path.worktree_id, abs_path)];
        workspace.update(cx, |workspace, cx| {
            zenith_inspections::fix_files(workspace, files, window, cx)
        });
    }

    /// Opens the file and writes the ignore comment there, unsaved.
    pub(super) fn suppress(
        &mut self,
        target: Target,
        analyzer: Analyzer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };
        let open = workspace.update(cx, |workspace, cx| {
            workspace.open_path(target.path.clone(), None, true, window, cx)
        });
        let panel = cx.weak_entity();
        window
            .spawn(cx, async move |cx| {
                let editor = open
                    .await?
                    .downcast::<Editor>()
                    .context("This file is not open in an editor.")?;
                cx.update(|window, cx| -> anyhow::Result<()> {
                    let buffer = editor
                        .read(cx)
                        .buffer()
                        .read(cx)
                        .as_singleton()
                        .context("This file is not open in an editor.")?;
                    let point = target
                        .finding
                        .find(&buffer.read(cx).snapshot())
                        .context("This finding is no longer there.")?;
                    editor.update(cx, |editor, cx| {
                        editor.go_to_singleton_buffer_point(point, window, cx)
                    });
                    let range = {
                        let snapshot = buffer.read(cx).snapshot();
                        let row = snapshot.clip_point(point, Bias::Left).row;
                        let end = Point::new(row, snapshot.line_len(row));
                        snapshot.anchor_before(Point::new(row, 0))..snapshot.anchor_after(end)
                    };
                    let action = SuppressProvider::actions(&buffer, range, cx)
                        .into_iter()
                        .find(|action| {
                            let LspAction::Action(lsp_action) = &action.lsp_action else {
                                return false;
                            };
                            let rule = lsp_action
                                .data
                                .as_ref()
                                .and_then(|data| data.get("rule"))
                                .and_then(|rule| rule.as_str());
                            action.server_id == analyzer.server_id()
                                && rule == target.finding.rule.as_deref()
                        })
                        .context("This finding is no longer there.")?;
                    SuppressProvider::apply(&buffer, &action, true, cx)?;
                    Ok(())
                })??;
                // The comment moved the lines below it.
                panel.update(cx, |panel, cx| {
                    panel.diagnostics_changed(std::slice::from_ref(&target.path), cx)
                })
            })
            .detach_and_notify_err(workspace.downgrade(), window, cx);
    }
}
