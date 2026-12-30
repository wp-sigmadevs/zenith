//! Running the analyzers from the panel (board 32): the toolbar controls, the running
//! block, the banners and the empty states. The run itself lives in `zenith_inspections`.

use super::*;
use project::WorktreeId;
use settings::Settings as _;
use zenith_inspections::{Base, Failure, InspectionSettings, Job, Phase, Scope};
use zenith_ui::{EmptyState, Progress, Spinner, Tone, ZBanner, ZButton};

/// What `zenith_inspections` reports when it may not run git.
const UNTRUSTED: &str = "The project is not trusted.";
const NOT_RUN: &str = "Run the analyzers to see the problems on this branch.";

/// The last run of one of the two git scopes. The run state is shared by every scope, and a
/// fix replaces its files, so the lists keep their own copy.
#[derive(Default)]
pub(crate) struct GitRun {
    pub(crate) files: Vec<PathBuf>,
    pub(crate) paths: HashSet<ProjectPath>,
    pub(crate) ran: bool,
    pub(crate) base: Option<Result<Base, String>>,
    pub(crate) listing_error: Option<String>,
    pub(crate) elapsed: Option<Duration>,
    pub(crate) analyzers: Vec<Analyzer>,
    pub(crate) failed: bool,
    /// Findings left out because they are on unchanged lines.
    pub(crate) hidden: usize,
    /// Dismissed, or the switch behind it has been changed since.
    pub(crate) banner_closed: bool,
}

/// What the run state says now.
struct View {
    job: Job,
    phase: Phase,
    done: usize,
    total: usize,
    analyzers: Vec<(Analyzer, Option<Failure>)>,
}

impl View {
    fn running(&self) -> bool {
        matches!(self.phase, Phase::Listing | Phase::Running)
    }
}

fn files_label(count: usize) -> String {
    match count {
        1 => "1 file".to_string(),
        count => format!("{count} files"),
    }
}

fn name_of(analyzer: Analyzer) -> SharedString {
    analyzer_label(analyzer.name())
}

/// The centred line of an empty list.
pub(super) fn empty_message(message: &'static str) -> AnyElement {
    v_flex()
        .id("zenith-problems-empty")
        .role(Role::Status)
        .aria_label(message)
        .flex_1()
        .items_center()
        .justify_center()
        .child(Label::new(message).color(Color::Muted))
        .into_any_element()
}

impl ProblemsPanel {
    fn view(&self, cx: &App) -> Option<View> {
        let run = self.run.as_ref()?.read(cx);
        Some(View {
            job: run.job,
            phase: run.phase,
            done: run.done,
            total: run.files.len(),
            analyzers: run.analyzers.clone(),
        })
    }

    pub(super) fn running(&self, cx: &App) -> bool {
        self.run
            .as_ref()
            .is_some_and(|run| run.read(cx).is_running())
    }

    /// Whether the running block stands where the rows would.
    pub(super) fn covered(&self, cx: &App) -> bool {
        self.tab != Tab::File && self.running(cx)
    }

    fn can_run(&self, cx: &App) -> bool {
        self.run.is_some()
            && !self.running(cx)
            && !InspectionSettings::get_global(cx).analyzers().is_empty()
    }

    pub(super) fn hidden_in(&self, ix: usize, cx: &App) -> usize {
        zenith_inspections::hidden_findings(&self.git_runs[ix].files, cx)
    }

    /// Counts what the switch left out of the Current File or Project scope.
    pub(super) fn count_hidden(&mut self, cx: &App) {
        self.older_hidden = match self.tab {
            Tab::File => self.active_file.as_ref().map_or(0, |path| {
                zenith_inspections::hidden_findings(std::slice::from_ref(path), cx)
            }),
            Tab::Project => zenith_inspections::hidden_findings(&self.inspected, cx),
            Tab::Since | Tab::Changed => 0,
        };
    }

    /// Drops what an untrusted run left behind, once the project is trusted.
    pub(super) fn forget_untrusted(&mut self, cx: &mut Context<Self>) {
        for run in &mut self.git_runs {
            if run.listing_error.as_deref() == Some(UNTRUSTED)
                || matches!(&run.base, Some(Err(error)) if error == UNTRUSTED)
            {
                *run = GitRun::default();
            }
        }
        cx.notify();
    }

    pub(super) fn read_phpcs_label(&mut self, cx: &mut Context<Self>) {
        if self.run.is_none() {
            return;
        }
        let root = self
            .project
            .read(cx)
            .visible_worktrees(cx)
            .find(|worktree| !worktree.read(cx).is_single_file())
            .map(|worktree| worktree.read(cx).abs_path());
        let Some(root) = root else {
            return;
        };
        let label = cx.background_spawn(async move { zenith_inspections::phpcs_label(&root) });
        cx.spawn(async move |this, cx| {
            let label = label.await;
            this.update(cx, |this, cx| {
                this.phpcs_label = Some(label);
                cx.notify();
            })
            .log_err();
        })
        .detach();
    }

    /// Follows the run state: keeps what a git scope lists, and counts what was found.
    pub(super) fn run_changed(&mut self, run: Entity<InspectionRun>, cx: &mut Context<Self>) {
        let run = run.read(cx);
        // What changed counts from the start of a run to the end of any job.
        if run.phase != Phase::Running {
            self.changed_in_run.clear();
        }
        if run.job != Job::Inspect {
            cx.notify();
            return;
        }
        let (scope, phase) = (run.scope, run.phase);
        // The files are known when the tools start, and settled when the run ends.
        let capture = match phase {
            Phase::Running => run.done == 0,
            Phase::Finished(_) => true,
            Phase::Stopped => !run.files.is_empty(),
            Phase::Idle | Phase::Listing => false,
        };
        let captured = capture.then(|| GitRun {
            files: run.files.iter().map(|(_, path)| path.clone()).collect(),
            paths: HashSet::new(),
            ran: true,
            base: run.base.clone(),
            listing_error: run.listing_error.clone(),
            elapsed: match phase {
                Phase::Finished(elapsed) => Some(elapsed),
                _ => None,
            },
            analyzers: run
                .analyzers
                .iter()
                .map(|(analyzer, _)| *analyzer)
                .collect(),
            failed: run.analyzers.iter().any(|(_, failure)| failure.is_some()),
            hidden: 0,
            banner_closed: false,
        });
        if let Some(mut captured) = captured {
            let project = self.project.read(cx);
            captured.paths = captured
                .files
                .iter()
                .filter_map(|path| project.project_path_for_absolute_path(path, cx))
                .collect();
            self.run_paths = captured.paths.clone();
            self.inspected.extend(captured.files.iter().cloned());
            self.inspected.sort();
            self.inspected.dedup();
            let git = match scope {
                Some(Scope::SinceBranch) => Some(0),
                Some(Scope::ChangedFiles) => Some(1),
                _ => None,
            };
            if let Some(ix) = git {
                // This run replaced the findings the other git scope listed.
                self.git_runs[1 - ix] = GitRun::default();
                self.git_runs[ix] = captured;
                self.git_runs[ix].hidden = self.hidden_in(ix, cx);
                if let Some(listed) = self.list_tab.git_index() {
                    // The other scope's rows all go, so it is read from the start.
                    self.load(self.loading || listed != ix, false, cx);
                    self.rebuild_rows(cx);
                }
            } else if scope.is_none() {
                // The branch switch ran its files again, so the banner may no longer be true.
                self.git_runs[0].banner_closed = true;
            }
        }
        self.found = self.count_found(cx);
        self.count_hidden(cx);
        cx.notify();
    }

    fn count_found(&self, cx: &App) -> usize {
        let tools = [Analyzer::Phpcs.server_id(), Analyzer::Phpstan.server_id()];
        // While running, what is left from before the run is not counted.
        let running = self.running(cx);
        self.project
            .read(cx)
            .diagnostic_summaries(false, cx)
            .filter(|(path, server, _)| {
                tools.contains(server)
                    && self.run_paths.contains(path)
                    && (!running || self.changed_in_run.contains(path))
            })
            .map(|(_, _, summary)| summary.error_count + summary.warning_count)
            .sum()
    }

    /// A control that is disabled or gone would take the keyboard with it.
    pub(super) fn keep_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.run.is_none() {
            return;
        }
        let running = self.running(cx);
        let can_run = self.can_run(cx);
        let can_fix = !running && self.has_fixable;
        let lost = (!can_run && self.run_focus.is_focused(window))
            || (!running && self.stop_focus.is_focused(window))
            || (!can_fix && self.fix_focus.is_focused(window))
            || (running && self.analyzers_focus.contains_focused(window, cx));
        if lost {
            let target = if running {
                &self.stop_focus
            } else if can_run {
                &self.run_focus
            } else {
                &self.list_focus
            };
            window.focus(target, cx);
        }
    }

    fn run_scope_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scope = match self.tab {
            Tab::File => Scope::CurrentFile,
            Tab::Project => Scope::Project,
            Tab::Since => Scope::SinceBranch,
            Tab::Changed => Scope::ChangedFiles,
        };
        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };
        workspace.update(cx, |workspace, cx| {
            zenith_inspections::run_scope(workspace, scope, window, cx)
        });
    }

    /// "Run" from the command palette, with the button's checks.
    pub(super) fn run_if_able(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.can_run(cx) {
            self.run_scope_now(window, cx);
        }
    }

    /// "Fix All" from the command palette, with the button's checks.
    pub(super) fn fix_all_if_able(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.run.is_some() && !self.running(cx) && self.has_fixable {
            self.fix_all(window, cx);
        }
    }

    /// The files of the list with a fixable finding, whatever the switches and filter hide.
    fn fix_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.project.read(cx);
        let files: Vec<(WorktreeId, PathBuf)> = self
            .files()
            .iter()
            .filter(|file| file.problems.iter().any(|problem| problem.fixable))
            .filter_map(|file| {
                let path = project.absolute_path(&file.path, cx)?;
                Some((file.path.worktree_id, path))
            })
            .collect();
        #[cfg(test)]
        self.fixed
            .push(files.iter().map(|(_, path)| path.clone()).collect());
        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };
        workspace.update(cx, |workspace, cx| {
            zenith_inspections::fix_files(workspace, files, window, cx)
        });
    }

    /// Turns "since branch" off, which checks the files with findings again.
    pub(super) fn show_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.git_runs[0].banner_closed = true;
        // The button goes away with the banner.
        window.focus(&self.list_focus, cx);
        if let Some(workspace) = self.workspace.upgrade() {
            workspace.update(cx, |workspace, cx| {
                zenith_inspections::set_since_branch(false, workspace, window, cx)
            });
        }
        cx.notify();
    }

    /// The tool's whole message, in a read-only tab.
    fn show_output(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };
        workspace.update(cx, |workspace, cx| {
            let buffer = cx.new(|cx| language::Buffer::local(text, cx));
            let editor = cx.new(|cx| {
                let mut editor = Editor::for_buffer(buffer, None, window, cx);
                editor.set_read_only(true);
                editor
            });
            workspace.add_item_to_active_pane(Box::new(editor), None, true, window, cx);
        });
    }

    /// Analyzers, Run, Stop and Fix All; empty when inspections are switched off.
    pub(super) fn render_run_controls(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(run) = self.run.clone() else {
            return Vec::new();
        };
        let running = run.read(cx).is_running();
        let settings = *InspectionSettings::get_global(cx);
        let value = [(settings.phpstan, "PHPStan"), (settings.phpcs, "PHPCS")]
            .into_iter()
            .filter_map(|(on, name)| on.then_some(name))
            .collect::<Vec<_>>()
            .join(", ");
        let value = if value.is_empty() {
            "none".to_string()
        } else {
            value
        };
        let fs = self.project.read(cx).fs().clone();
        let phpcs_name: SharedString = match &self.phpcs_label {
            Some(label) => format!("PHPCS ({label})").into(),
            None => "PHPCS".into(),
        };
        let menu = PopoverMenu::new("zenith-problems-analyzers")
            .trigger(
                Select::new("zenith-problems-analyzers-select", "Analyzers", value)
                    .toolbar()
                    .prefix("Analyzers:")
                    .disabled(running),
            )
            .menu(move |window, cx| {
                let fs = fs.clone();
                let phpcs_name = phpcs_name.clone();
                Some(ContextMenu::build(window, cx, move |menu, _, cx| {
                    let settings = *InspectionSettings::get_global(cx);
                    let (phpstan, phpcs) = (settings.phpstan, settings.phpcs);
                    let other_fs = fs.clone();
                    menu.fixed_width(px(186.).into())
                        .header("Analyzers")
                        .toggleable_entry(
                            "PHPStan",
                            phpstan,
                            IconPosition::Start,
                            None,
                            move |_, cx| {
                                settings::update_settings_file(
                                    fs.clone(),
                                    cx,
                                    move |content, _| {
                                        content
                                            .zenith
                                            .get_or_insert_default()
                                            .inspections
                                            .get_or_insert_default()
                                            .phpstan = Some(!phpstan);
                                    },
                                );
                            },
                        )
                        .toggleable_entry(
                            phpcs_name,
                            phpcs,
                            IconPosition::Start,
                            None,
                            move |_, cx| {
                                settings::update_settings_file(
                                    other_fs.clone(),
                                    cx,
                                    move |content, _| {
                                        content
                                            .zenith
                                            .get_or_insert_default()
                                            .inspections
                                            .get_or_insert_default()
                                            .phpcs = Some(!phpcs);
                                    },
                                );
                            },
                        )
                }))
            });
        // The first to give way in a narrow panel.
        let mut analyzers = div()
            .min_w_0()
            .debug_selector(|| "zenith-problems-analyzers".into())
            .track_focus(&self.analyzers_focus)
            .child(menu);
        analyzers.style().flex_shrink = Some(100.);

        let mut run_button = ZButton::primary("zenith-problems-run-button", "Run")
            .icon(IconName::PlayFilled)
            .toolbar()
            .disabled(!self.can_run(cx))
            .track_focus(&self.run_focus)
            .on_click(cx.listener(|this, _, window, cx| this.run_scope_now(window, cx)));
        if settings.analyzers().is_empty() {
            run_button = run_button.aria_description("Switch on an analyzer first.");
        }

        let button = |selector: &'static str, button: ZButton| {
            div()
                .flex_none()
                .debug_selector(move || selector.into())
                .child(button)
                .into_any_element()
        };
        vec![
            analyzers.into_any_element(),
            button("zenith-problems-run", run_button),
            button(
                "zenith-problems-stop",
                ZButton::secondary("zenith-problems-stop-button", "Stop")
                    .icon(IconName::Stop)
                    .toolbar()
                    .disabled(!running)
                    .track_focus(&self.stop_focus)
                    .on_click(move |_, _, cx| run.update(cx, |run, cx| run.stop(cx))),
            ),
            button(
                "zenith-problems-fix",
                ZButton::secondary("zenith-problems-fix-button", "Fix All (this scope)")
                    .icon(IconName::ZenithWrench)
                    .icon_color(Color::Success)
                    .toolbar()
                    .disabled(running || !self.has_fixable)
                    .track_focus(&self.fix_focus)
                    .on_click(cx.listener(|this, _, window, cx| this.fix_all(window, cx))),
            ),
        ]
    }

    /// Spinner, name, count and bar of one analyzer, or of the fix.
    fn progress_row(ix: usize, name: SharedString, done: usize, total: usize) -> impl IntoElement {
        let id = ("zenith-problems-progress", ix);
        let label = format!("{name} progress");
        let bar = if total == 0 {
            Progress::indeterminate(id, label)
        } else {
            Progress::new(id, done as f32 / total as f32, label)
        };
        div()
            .py(px(8.))
            .px(px(12.))
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(Spinner::new(format!("{name} running")))
                    .child(
                        div().flex_1().child(
                            Label::new(name)
                                .size(LabelSize::Custom(T::FS_BASE))
                                .weight(FontWeight::SEMIBOLD),
                        ),
                    )
                    .when(total > 0, |row| {
                        row.child(
                            Label::new(format!("{done} / {total} files"))
                                .size(LabelSize::Custom(T::FS_SMALL))
                                .color(Color::Muted),
                        )
                    }),
            )
            .child(div().pt(px(4.)).child(bar))
    }

    pub(super) fn render_running(&self, cx: &App) -> Option<AnyElement> {
        if !self.covered(cx) {
            return None;
        }
        let view = self.view(cx)?;
        let block = v_flex()
            .id("zenith-problems-running")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .py(px(6.));
        if view.job != Job::Inspect {
            let row = Self::progress_row(0, "PHPCBF".into(), view.done, view.total);
            return Some(block.child(row).into_any_element());
        }
        // The analyzers take turns on each file, so their counts move together.
        let rows = view
            .analyzers
            .iter()
            .enumerate()
            .map(|(ix, (analyzer, _))| {
                Self::progress_row(ix, name_of(*analyzer), view.done, view.total)
            });
        Some(
            block
                .children(rows)
                .child(
                    h_flex().py(px(6.)).px(px(12.)).justify_end().child(
                        Label::new(format!("{} so far", problems_label(self.found)))
                            .size(LabelSize::Custom(T::FS_SMALL))
                            .color(Color::Muted),
                    ),
                )
                .into_any_element(),
        )
    }

    /// What a git scope shows when it has no files with findings.
    pub(super) fn render_git_empty(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ix = self.tab.git_index()?;
        if !self.files().is_empty() {
            return None;
        }
        let run = &self.git_runs[ix];
        if !run.ran {
            return Some(empty_message(NOT_RUN));
        }
        let base = match &run.base {
            Some(Ok(base)) => Some(visible(&base.name)),
            _ => None,
        };
        let failed = run.failed
            || run.listing_error.is_some()
            || matches!(run.base, Some(Err(_)))
            || (ix == 0 && base.is_none());
        let explained = run.listing_error.is_some() || matches!(run.base, Some(Err(_)));
        if run.failed && !explained && !self.loading {
            return Some(empty_message("The last run had errors. Run it again."));
        }
        if run.elapsed.is_none() && !explained && !self.loading && !self.running(cx) {
            return Some(empty_message("The last run was stopped. Run it again."));
        }
        // A banner says what went wrong, or the findings are still loading.
        let Some(elapsed) = run.elapsed.filter(|_| !failed && !self.loading) else {
            return Some(div().flex_1().into_any_element());
        };
        let title = match &base {
            Some(base) if ix == 0 => format!("No problems since {base}"),
            _ => "No problems in the changed files".to_string(),
        };
        let checked = run.files.len();
        let changed = match checked {
            1 => "1 changed file".to_string(),
            count => format!("{count} changed files"),
        };
        let analyzers = run
            .analyzers
            .iter()
            .rev()
            .map(|analyzer| name_of(*analyzer).to_string())
            .collect::<Vec<_>>()
            .join(" and ");
        let mut description = format!(
            "{changed} checked in {:.1} s with {analyzers}.",
            elapsed.as_secs_f64()
        );
        match run.hidden {
            0 => {}
            1 => description.push_str(" 1 older problem is hidden."),
            hidden => description.push_str(&format!(" {hidden} older problems are hidden.")),
        }
        // Closing the banner does not take this away.
        let show_all = ix == 0 && zenith_inspections::is_since_branch_on(&self.project, cx);
        let label = format!("{title}. {description}");
        let mut state = EmptyState::new(IconName::Check, title)
            .success()
            .description(description);
        if show_all {
            state = state.action(
                ZButton::secondary("zenith-problems-empty-show-all", "Show all problems")
                    .toolbar()
                    .on_click(cx.listener(|this, _, window, cx| this.show_all(window, cx))),
            );
        }
        state = state.action(
            ZButton::secondary("zenith-problems-run-again", "Run again")
                .icon(IconName::PlayOutlined)
                .toolbar()
                .disabled(!self.can_run(cx))
                .on_click(cx.listener(|this, _, window, cx| {
                    window.focus(&this.run_focus, cx);
                    this.run_scope_now(window, cx);
                })),
        );
        Some(
            v_flex()
                .id("zenith-problems-success")
                .role(Role::Status)
                .aria_label(label)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .justify_center()
                .child(state)
                .into_any_element(),
        )
    }

    fn untrusted_banner(title: &'static str) -> ZBanner {
        ZBanner::new(
            Tone::Warn,
            "This project is not trusted, so git is not run.",
        )
        .strip()
        .icon(IconName::ZenithShield)
        .title(title)
        .action(
            ZButton::secondary("zenith-problems-trust", "Trust project…")
                .toolbar()
                .on_click(|_, window, cx| {
                    window.dispatch_action(Box::new(workspace::ToggleWorktreeSecurity), cx)
                }),
        )
    }

    /// Between the toolbar and the list: failed analyzers, then what a git scope compares with.
    pub(super) fn render_banners(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(view) = self.view(cx) else {
            return Vec::new();
        };
        let mut banners = Vec::new();
        let mut add = |ix: usize, banner: ZBanner| {
            banners.push(
                div()
                    .id(("zenith-problems-banner", ix))
                    .flex_none()
                    .child(banner)
                    .into_any_element(),
            );
        };
        for (ix, (analyzer, failure)) in view.analyzers.iter().enumerate() {
            let Some(failure) = failure else {
                continue;
            };
            let code = failure
                .code
                .map(|code| format!("(exit {code})"))
                .unwrap_or_default();
            let first_line = visible(failure.text.lines().next().unwrap_or_default());
            let output = failure.text.clone();
            let spoken = format!("Show {} output", name_of(*analyzer));
            add(
                ix,
                ZBanner::new(Tone::Error, code)
                    .strip()
                    .title(format!("{} failed", name_of(*analyzer)))
                    .detail(first_line)
                    .action(
                        ZButton::secondary(("zenith-problems-output", ix), "Show output")
                            .aria_label(spoken)
                            .toolbar()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.show_output(output.clone(), window, cx)
                            })),
                    ),
            );
        }
        let Some(ix) = self.tab.git_index() else {
            let hidden = self.older_hidden;
            // With the switch off too: files not run again still hide findings.
            if !view.running() && hidden > 0 {
                let message = match hidden {
                    1 => "1 older problem hidden.".to_string(),
                    hidden => format!("{hidden} older problems hidden."),
                };
                add(
                    12,
                    ZBanner::new(Tone::Info, message)
                        .strip()
                        .icon(IconName::GitBranch)
                        .title("Older problems are hidden.")
                        .action(
                            ZButton::secondary(
                                "zenith-problems-scope-show-all",
                                "Show all problems",
                            )
                            .toolbar()
                            .on_click(cx.listener(|this, _, window, cx| this.show_all(window, cx))),
                        ),
                );
            }
            return banners;
        };
        let run = &self.git_runs[ix];
        if view.running() || !run.ran {
            return banners;
        }
        // Without a list, nothing is "showing".
        let off = if self.files().is_empty() {
            "Branch comparison is off."
        } else {
            "Showing all problems."
        };
        // Numbered past the analyzers, of which there are two.
        match &run.listing_error {
            Some(error) if error == UNTRUSTED => add(10, Self::untrusted_banner(off)),
            Some(error) => add(
                10,
                ZBanner::new(
                    Tone::Error,
                    visible(&error.lines().collect::<Vec<_>>().join(" ")),
                )
                .strip()
                .title("Files not listed."),
            ),
            None => {}
        }
        match &run.base {
            Some(Err(error)) if error == UNTRUSTED => {
                if run.listing_error.as_deref() != Some(UNTRUSTED) {
                    add(11, Self::untrusted_banner(off));
                }
            }
            Some(Err(error)) => add(
                11,
                ZBanner::new(
                    Tone::Warn,
                    visible(&error.lines().collect::<Vec<_>>().join(" ")),
                )
                .strip()
                .title(off),
            ),
            Some(Ok(base)) if ix == 0 && run.elapsed.is_some() && !run.banner_closed => {
                let shown: usize = self.files().iter().map(|file| file.problems.len()).sum();
                let merge_base = base
                    .merge_base
                    .as_deref()
                    .map(|id| format!(" (merge base {})", id.get(..7).unwrap_or(id)))
                    .unwrap_or_default();
                let lines = match run.hidden {
                    1 => "1 older problem hidden.".to_string(),
                    hidden => format!("{hidden} older problems hidden."),
                };
                let message = format!(
                    "{} on lines changed since {}{merge_base}. {lines}",
                    problems_label(shown),
                    visible(&base.name)
                );
                let banner = ZBanner::new(Tone::Info, message)
                    .strip()
                    .icon(IconName::GitBranch)
                    .title("New since branch:")
                    .action(
                        ZButton::secondary("zenith-problems-show-all", "Show all problems")
                            .toolbar()
                            .on_click(cx.listener(|this, _, window, cx| this.show_all(window, cx))),
                    )
                    .action(
                        IconButton::new("zenith-problems-banner-close", IconName::Close)
                            .icon_size(IconSize::XSmall)
                            .tab_index(0isize)
                            .aria_label("Dismiss")
                            .tooltip(Tooltip::text("Dismiss"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.git_runs[0].banner_closed = true;
                                window.focus(&this.list_focus, cx);
                                cx.notify();
                            })),
                    );
                add(
                    11,
                    if base.baseline {
                        banner.detail(
                            "Baseline phpstan-baseline.neon applied · stale entries are not listed",
                        )
                    } else {
                        banner
                    },
                );
            }
            _ => {}
        }
        banners
    }

    /// The bottom line after Stop.
    pub(super) fn render_stopped(&self, cx: &App) -> Option<AnyElement> {
        let view = self.view(cx)?;
        if view.phase != Phase::Stopped || view.job != Job::Inspect || view.total == 0 {
            return None;
        }
        let message = format!("Stopped after {} of {} files.", view.done, view.total);
        Some(
            div()
                .px_2()
                .child(
                    Label::new(message)
                        .color(Color::Muted)
                        .size(LabelSize::Small),
                )
                .into_any_element(),
        )
    }

    /// Changes at the start, at each quarter of a long run and at the end, so that a screen
    /// reader is not told of every file.
    pub(super) fn announcement(&self, cx: &App) -> Option<String> {
        let view = self.view(cx)?;
        let (done, total) = (view.done, view.total);
        match view.job {
            Job::Inspect => {}
            Job::Fix => {
                return (view.phase == Phase::Running && total > 0)
                    .then(|| format!("Fixing {}.", files_label(total)));
            }
            Job::UndoFix => return None,
        }
        match view.phase {
            Phase::Running if total > 0 => {
                // The last quarter is left to "finished".
                let quarter = if total >= 20 {
                    (done * 4 / total).min(3)
                } else {
                    0
                };
                Some(if quarter == 0 {
                    format!("Inspecting {}.", files_label(total))
                } else {
                    format!("Inspected {} of {total} files.", quarter * total / 4)
                })
            }
            Phase::Finished(_) => {
                let mut message = format!(
                    "Inspection finished. {} in {}.",
                    problems_label(self.found),
                    files_label(total)
                );
                for (analyzer, failure) in &view.analyzers {
                    if failure.is_some() {
                        message.push_str(&format!(" {} failed.", name_of(*analyzer)));
                    }
                }
                Some(message)
            }
            Phase::Stopped if total == 0 => Some("Stopped.".to_string()),
            Phase::Stopped => Some(format!("Stopped after {done} of {total} files.")),
            Phase::Listing => Some("Finding files.".to_string()),
            Phase::Idle | Phase::Running => None,
        }
    }

    pub(super) fn render_announcement(&self, cx: &App) -> Option<AnyElement> {
        let message = self.announcement(cx)?;
        Some(
            div()
                .id("zenith-problems-announcement")
                .role(Role::Status)
                .aria_label(message)
                .into_any_element(),
        )
    }
}
