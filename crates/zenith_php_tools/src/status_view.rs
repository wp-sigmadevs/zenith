//! "PHP tools: status" (plan 44): the PHP version and where each tool resolves from, as a popover
//! anchored to the status bar item, or as a modal when that item is not drawn (a non-PHP project,
//! or the palette action).

use crate::php_modal::{FocusNextControl, FocusPreviousControl};
use crate::{
    Profile, ProjectKind, Reinstall, Remove, ShowInstallLog, Source, StatusReport, Tool, Update,
    collect, detect_php, display_path, environment, managed_bin,
};
use gpui::{
    Action as _, Anchor, App, ClipboardItem, Context, DismissEvent, Entity, EventEmitter,
    FocusHandle, Focusable, FontWeight, Hsla, MouseDownEvent, Rems, Role, SharedString, Task,
    WeakEntity, Window,
};
use std::path::{Path, PathBuf};
use ui::{
    ContextMenu, PopoverMenu, PopoverMenuHandle, StatefulInteractiveElement as _, Tooltip,
    prelude::*,
};
use workspace::ModalView;
use zenith_ui::{Badge, Tone, ZButton, tokens as T};

/// Board 14: the title-bar badge popover is 340 px wide, padded 12 px 14 px.
const W_POPOVER: Rems = rems(340. / 16.);
const NOT_USED: &str = "Not used by this project";

/// One tool of the popover. `found` is the resolved path and, for a tool (not PHP), its source.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ToolRow {
    label: &'static str,
    version: Option<String>,
    found: Option<(PathBuf, Option<Source>)>,
    /// What to do when it is missing.
    hint: Option<&'static str>,
}

/// The rows the project's profile expects (PHP first), then the other tools. PHPStan is
/// expected only where the project uses it.
fn split_rows(report: &StatusReport) -> (Vec<ToolRow>, Vec<ToolRow>) {
    let expected: Vec<Tool> = Profile::for_project(report.kind)
        .expected_tools()
        .iter()
        .copied()
        .filter(|tool| *tool != Tool::Phpstan || report.phpstan_used)
        .collect();
    let tool_row = |tool: Tool| {
        let resolved = report
            .tools
            .iter()
            .find(|(t, _)| *t == tool)
            .and_then(|(_, resolved)| resolved.as_ref());
        ToolRow {
            label: tool.binary(),
            version: None,
            found: resolved.map(|r| (r.path.clone(), Some(r.source))),
            hint: (tool == Tool::Phpstan).then_some("Run composer require --dev phpstan/phpstan"),
        }
    };
    let php = ToolRow {
        label: "PHP",
        version: report.php.as_ref().map(|(version, _)| version.clone()),
        found: report.php.as_ref().map(|(_, path)| (path.clone(), None)),
        hint: Some("Install Herd or Homebrew PHP"),
    };
    let used = std::iter::once(php)
        .chain(expected.iter().map(|tool| tool_row(*tool)))
        .collect();
    let unused = Tool::ALL
        .into_iter()
        .filter(|tool| !expected.contains(tool))
        .map(tool_row)
        .collect();
    (used, unused)
}

/// What the popover says about the project: PHP plus the tools its profile expects, counted. A
/// tool the profile does not use is never counted.
fn summary(report: &StatusReport) -> (Tone, String) {
    let (used, _) = split_rows(report);
    let missing = used.iter().filter(|row| row.found.is_none()).count();
    if missing == 0 {
        (
            Tone::Ok,
            format!("All {} tools found. No setup needed.", report.kind.label()),
        )
    } else {
        (
            Tone::Warn,
            format!("{missing} of {} tools missing", used.len()),
        )
    }
}

/// A status icon or word colour on the card: from the theme and tokens, readable on both a dark
/// and a light theme.
fn tone_color(tone: Tone, cx: &App) -> Hsla {
    match tone {
        Tone::Warn => T::warn_soft(cx),
        tone => T::readable_on_min(
            tone.mark(cx.theme()),
            cx.theme().colors().background,
            T::MIN_ICON_CONTRAST,
        ),
    }
}

pub struct PhpStatusView {
    /// The whole view: what the popover or modal layer focuses and restores focus from.
    focus_handle: FocusHandle,
    /// The first button, "PHP Settings…": where focus lands on open.
    settings_focus: FocusHandle,
    /// "Copy" ran: shown as a status line.
    copied: bool,
    root: PathBuf,
    home: PathBuf,
    /// `None` while the lookup runs.
    report: Option<StatusReport>,
    more: PopoverMenuHandle<ContextMenu>,
    _load: Task<()>,
}

impl PhpStatusView {
    pub fn new(root: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings_focus = cx.focus_handle();
        settings_focus.focus(window, cx);
        // The layer that shows this focuses the root; focus still starts on the first button.
        let focus_handle = cx.focus_handle();
        cx.on_focus(&focus_handle, window, |this, window, cx| {
            this.settings_focus.focus(window, cx)
        })
        .detach();
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        #[cfg(test)]
        let test_candidates = crate::TEST_CANDIDATES.with(|candidates| candidates.borrow().clone());
        let load = cx.spawn({
            let (root, home) = (root.clone(), home.clone());
            async move |this, cx| {
                let executor = cx.background_executor().clone();
                let report = cx
                    .background_spawn(async move {
                        #[cfg(test)]
                        let (candidates, path_dirs, managed) = match test_candidates {
                            // A test must not see this machine's tools.
                            Some(candidates) => (candidates, Vec::new(), None),
                            None => lookup_environment(&home),
                        };
                        #[cfg(not(test))]
                        let (candidates, path_dirs, managed) = lookup_environment(&home);
                        let info = detect_php(&executor, &root, &candidates).await;
                        let managed = managed.map(|home: PathBuf| {
                            managed_bin(&home, crate::Profile::for_project(info.kind))
                        });
                        collect(&root, &info, managed.as_deref(), &path_dirs)
                    })
                    .await;
                this.update(cx, |this, cx| {
                    this.report = Some(report);
                    cx.notify();
                })
                .ok();
            }
        });
        Self {
            focus_handle,
            settings_focus,
            copied: false,
            root,
            home,
            report: None,
            more: PopoverMenuHandle::default(),
            _load: load,
        }
    }

    fn short(&self, path: &Path) -> String {
        display_path(path, &self.root, &self.home)
    }

    /// One tool: status icon, name (and PHP's version), the source chip or "Not found", and under
    /// them the resolved path cut to the column (the full path in a tooltip). `used` is whether the
    /// project's profile expects the tool: an unused tool is muted and never reads as a problem.
    fn tool_row(&self, row: &ToolRow, used: bool, cx: &App) -> impl IntoElement {
        let colors = cx.theme().colors();
        let label = row.label;
        let state = match &row.found {
            Some((path, _)) => self.short(path),
            None => "Not found".to_string(),
        };
        let selector = format!("zenith-php-row {label} = {state}");
        let (icon, tone) = match (&row.found, used) {
            (Some(_), true) => (IconName::Check, Tone::Ok),
            (None, true) => (IconName::Warning, Tone::Warn),
            (Some(_), false) => (IconName::Check, Tone::Neutral),
            (None, false) => (IconName::Dash, Tone::Neutral),
        };
        let aria = match &row.found {
            Some((path, source)) => {
                let version = row.version.as_deref().map(|v| format!(" {v}"));
                let source = source.map(|s| format!(", {}", s.label()));
                format!(
                    "{label}{}: found{}, {}{}",
                    version.unwrap_or_default(),
                    source.unwrap_or_default(),
                    path.display(),
                    if used {
                        ""
                    } else {
                        ", not used by this project"
                    }
                )
            }
            None if used => match row.hint {
                Some(hint) => format!("{label}: not found, {hint}"),
                None => format!("{label}: not found"),
            },
            None => format!("{label}: not used by this project"),
        };
        let name_color = if used { colors.text } else { colors.text_muted };
        h_flex()
            .id(SharedString::from(format!("zenith-php-status-row-{label}")))
            .debug_selector(move || selector)
            .role(Role::ListItem)
            .aria_label(aria)
            .items_start()
            .gap(px(8.))
            .py(px(4.))
            .child(
                div().flex_none().pt(px(1.)).child(
                    Icon::new(icon)
                        .size(IconSize::Small)
                        .color(Color::Custom(tone_color(tone, cx))),
                ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.))
                    .child(
                        h_flex()
                            .gap(px(6.))
                            .items_center()
                            .child(
                                Label::new(label)
                                    .size(LabelSize::Custom(T::FS_BASE))
                                    .color(Color::Custom(name_color)),
                            )
                            .when_some(row.version.clone(), |d, version| {
                                d.child(
                                    Label::new(version)
                                        .size(LabelSize::Custom(T::FS_SMALL))
                                        .color(Color::Muted),
                                )
                            })
                            .child(div().flex_1())
                            .when_some(row.found.as_ref().and_then(|f| f.1), |d, source| {
                                d.child(Badge::new(source.label(), Tone::Neutral))
                            })
                            .when(row.found.is_none() && used, |d| {
                                d.child(
                                    div()
                                        .debug_selector(move || {
                                            format!("zenith-php-notfound {label}")
                                        })
                                        .child(
                                            Label::new("Not found")
                                                .size(LabelSize::Custom(T::FS_SMALL))
                                                .color(Color::Custom(tone_color(tone, cx))),
                                        ),
                                )
                            }),
                    )
                    .when_some(row.found.as_ref().map(|f| &f.0), |d, path| {
                        let full = SharedString::from(path.display().to_string());
                        d.child(
                            div()
                                .id(SharedString::from(format!(
                                    "zenith-php-status-path-{label}"
                                )))
                                .debug_selector(move || format!("zenith-php-path {label}"))
                                .min_w_0()
                                .truncate()
                                .font_buffer(cx)
                                .text_size(T::FS_SMALL)
                                .text_color(colors.text_muted)
                                .child(self.short(path))
                                .tooltip(Tooltip::text(full)),
                        )
                    })
                    .when_some(row.hint.filter(|_| row.found.is_none()), |d, hint| {
                        d.child(
                            Label::new(hint)
                                .size(LabelSize::Custom(T::FS_SMALL))
                                .color(Color::Muted),
                        )
                    }),
            )
    }

    /// The one-line truthful summary, then the rows the profile expects, then (under a divider)
    /// the tools it does not.
    fn render_report(&self, report: &StatusReport, cx: &App) -> gpui::AnyElement {
        let colors = cx.theme().colors();
        let (tone, text) = summary(report);
        let (used, unused) = split_rows(report);
        let icon = match tone {
            Tone::Ok => IconName::Check,
            _ => IconName::Warning,
        };
        let selector = format!("zenith-php-summary {text}");
        v_flex()
            .min_h_0()
            .gap(px(8.))
            .child(
                h_flex()
                    .id("zenith-php-status-summary")
                    .debug_selector(move || selector)
                    .role(Role::Status)
                    .aria_label(text.clone())
                    .gap(px(6.))
                    .items_center()
                    .child(
                        Icon::new(icon)
                            .size(IconSize::Small)
                            .color(Color::Custom(tone_color(tone, cx))),
                    )
                    .child(
                        Label::new(text)
                            .size(LabelSize::Custom(T::FS_SMALL))
                            .color(Color::Muted),
                    ),
            )
            // The rows scroll when the window is too short for the card. A list holds only list
            // items, so the "not used" group is the list's sibling, with a list of its own.
            .child(
                v_flex()
                    .id("zenith-php-status-scroll")
                    .debug_selector(|| "zenith-php-status-scroll".into())
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        v_flex()
                            .id("zenith-php-status-rows")
                            .role(Role::List)
                            .aria_label("PHP and tool locations")
                            .children(used.iter().map(|row| self.tool_row(row, true, cx))),
                    )
                    .when(!unused.is_empty(), |d| {
                        d.child(
                            v_flex()
                                .id("zenith-php-status-unused")
                                .role(Role::Group)
                                .aria_label(NOT_USED)
                                .mt(px(6.))
                                .pt(px(8.))
                                .border_t_1()
                                .border_color(colors.border_variant)
                                .child(
                                    div()
                                        .debug_selector(|| "zenith-php-not-used".into())
                                        .pb(px(2.))
                                        .child(
                                            Label::new(NOT_USED)
                                                .size(LabelSize::Custom(T::FS_CAPS))
                                                .weight(FontWeight::MEDIUM)
                                                .color(Color::Muted),
                                        ),
                                )
                                .child(
                                    v_flex()
                                        .id("zenith-php-status-unused-rows")
                                        .role(Role::List)
                                        .aria_label("Tools not used by this project")
                                        .children(
                                            unused.iter().map(|row| self.tool_row(row, false, cx)),
                                        ),
                                ),
                        )
                    }),
            )
            .into_any_element()
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.emit(DismissEvent);
        window.dispatch_action(
            zenith_external_libraries::ConfigurePhpIncludePaths.boxed_clone(),
            cx,
        );
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        if let Some(report) = &self.report {
            cx.write_to_clipboard(ClipboardItem::new_string(report.to_string()));
            self.copied = true;
            cx.notify();
        }
    }

    /// Tab and Shift-Tab stay inside the view: past the last control they wrap.
    fn move_focus(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if forward {
            window.focus_next(cx);
        } else {
            window.focus_prev(cx);
        }
        if !self.focus_handle.contains_focused(window, cx) {
            // Focusing the root would bounce to the first button (`on_focus`): go there directly.
            self.settings_focus.focus(window, cx);
        }
    }
}

/// The "⋯" menu: the install actions of `zenith_php_tools`. Each closes the status first, so the
/// action runs from the editor's focus; `focus` is the status view's, which is in the workspace.
fn more_menu(
    this: WeakEntity<PhpStatusView>,
    focus: FocusHandle,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ContextMenu> {
    ContextMenu::build(window, cx, move |menu, _, _| {
        let item =
            |menu: ContextMenu, label: &'static str, action: fn() -> Box<dyn gpui::Action>| {
                let this = this.clone();
                menu.entry(label, None, move |window, cx| {
                    this.update(cx, |_, cx| cx.emit(DismissEvent)).ok();
                    window.dispatch_action(action(), cx);
                })
            };
        let menu = menu.context(focus.clone());
        let menu = item(menu, "Update PHP Tools", || Update.boxed_clone());
        let menu = item(menu, "Reinstall PHP Tools", || Reinstall.boxed_clone());
        let menu = item(menu, "Remove PHP Tools", || Remove.boxed_clone());
        item(menu, "Show Install Log", || ShowInstallLog.boxed_clone())
    })
}

/// PHP candidates, `PATH` directories and `HOME` (for the managed tools).
fn lookup_environment(home: &Path) -> (Vec<PathBuf>, Vec<PathBuf>, Option<PathBuf>) {
    let (candidates, path_dirs) = environment();
    (
        candidates,
        path_dirs,
        (!home.as_os_str().is_empty()).then(|| home.to_path_buf()),
    )
}

impl ModalView for PhpStatusView {}

impl EventEmitter<DismissEvent> for PhpStatusView {}

impl Focusable for PhpStatusView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for PhpStatusView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.weak_entity();
        let kind = self.report.as_ref().map(|report| report.kind);
        let dialog_label = match kind {
            Some(kind) => format!("PHP tools, {} project", kind.label()),
            None => "PHP tools".to_string(),
        };
        let colors = cx.theme().colors();
        let (background, border) = (colors.background, colors.border);
        let max_height = (window.viewport_size().height - px(32.)).max(px(0.));
        v_flex()
            .id("zenith-php-status-view")
            .debug_selector(|| "zenith-php-status-view".into())
            .key_context("ZenithPhpStatus")
            .role(Role::Dialog)
            .aria_label(dialog_label)
            .tab_group()
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|_, _: &menu::Cancel, _, cx| cx.emit(DismissEvent)))
            // The base keymap's Tab is `menu::SelectNext`: `assets/keymaps/zenith.json` takes it
            // over here, so Tab moves focus and Up/Down do nothing.
            .on_action(cx.listener(|this, _: &FocusNextControl, window, cx| {
                this.move_focus(true, window, cx)
            }))
            .on_action(cx.listener(|this, _: &FocusPreviousControl, window, cx| {
                this.move_focus(false, window, cx)
            }))
            // A popover has no layer to close it on an outside click. The "⋯" menu is outside this
            // view's bounds: its own clicks must not close the status.
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                if !this.more.is_deployed() {
                    cx.emit(DismissEvent);
                }
            }))
            // Board 14 popover: window background, 1 px border, popover radius and shadow.
            .w(W_POPOVER)
            .max_h(max_height)
            .bg(background)
            .rounded(T::R_POPOVER)
            .border_1()
            .border_color(border)
            .shadow(T::shadow_popup())
            .px(px(14.))
            .py(px(12.))
            .gap(px(8.))
            .child(
                h_flex()
                    .gap(px(8.))
                    .items_center()
                    .child(
                        Label::new("PHP tools")
                            .size(LabelSize::Custom(T::FS_BASE))
                            .weight(FontWeight::SEMIBOLD),
                    )
                    .when_some(kind, |this, kind: ProjectKind| {
                        this.child(Badge::new(format!("{} project", kind.label()), Tone::Info))
                    }),
            )
            .child(match &self.report {
                Some(report) => self.render_report(report, cx),
                None => div()
                    .id("zenith-php-status-loading")
                    .role(Role::Status)
                    .aria_label("Looking up PHP and its tools")
                    .child(
                        Label::new("Looking up PHP and its tools…")
                            .size(LabelSize::Custom(T::FS_SMALL))
                            .color(Color::Muted),
                    )
                    .into_any_element(),
            })
            .when(self.copied, |this| {
                this.child(
                    div()
                        .id("zenith-php-status-copied")
                        .role(Role::Status)
                        .aria_label("Status copied to the clipboard")
                        .child(
                            Label::new("Copied")
                                .size(LabelSize::Custom(T::FS_SMALL))
                                .color(Color::Muted),
                        ),
                )
            })
            .child(
                h_flex()
                    .debug_selector(|| "zenith-php-status-footer".into())
                    .flex_none()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .debug_selector(|| "zenith-php-status-settings".into())
                            .child(
                                ZButton::secondary("zenith-php-status-settings", "PHP Settings…")
                                    .medium()
                                    .track_focus(&self.settings_focus)
                                    .tab_index(0)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_settings(window, cx)
                                    })),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .child(
                                div()
                                    .debug_selector(|| "zenith-php-status-copy".into())
                                    .child(
                                        IconButton::new("zenith-php-status-copy", IconName::Copy)
                                            .icon_size(IconSize::Small)
                                            .tab_index(1isize)
                                            .aria_label("Copy status")
                                            .disabled(self.report.is_none())
                                            .tooltip(Tooltip::text("Copy status"))
                                            .on_click(cx.listener(|this, _, _, cx| this.copy(cx))),
                                    ),
                            )
                            .child(
                                div()
                                    .debug_selector(|| "zenith-php-status-more".into())
                                    .child(
                                        PopoverMenu::new("zenith-php-status-more")
                                            .with_handle(self.more.clone())
                                            .anchor(Anchor::BottomRight)
                                            .menu({
                                                let focus = self.focus_handle.clone();
                                                move |window, cx| {
                                                    Some(more_menu(
                                                        this.clone(),
                                                        focus.clone(),
                                                        window,
                                                        cx,
                                                    ))
                                                }
                                            })
                                            .trigger_with_tooltip(
                                                IconButton::new(
                                                    "zenith-php-status-more-button",
                                                    IconName::Ellipsis,
                                                )
                                                .icon_size(IconSize::Small)
                                                .tab_index(2isize)
                                                .aria_expanded(self.more.is_deployed())
                                                .aria_label("More PHP tools actions"),
                                                Tooltip::text("More PHP tools actions"),
                                            ),
                                    ),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Resolved;
    use gpui::{Bounds, TestAppContext, VisualTestContext, hsla, size};
    use settings::SettingsStore;
    use std::sync::Arc;
    use theme::{Appearance, GlobalTheme};

    const LONG_PHP: &str =
        "/opt/herd/with/a/very/long/path/that/keeps/going/and/going/forever/and/ever/bin/php";
    const LONG_STAN: &str =
        "/opt/zenith/managed/tools/wordpress/vendor/with/a/very/long/directory/chain/bin/phpstan";

    fn resolved(path: &str, source: Source) -> Option<Resolved> {
        Some(Resolved {
            path: PathBuf::from(path),
            source,
        })
    }

    /// Every tool in `found` resolves under the project; PHP is found.
    fn report(kind: ProjectKind, found: &[Tool]) -> StatusReport {
        StatusReport {
            kind,
            php: Some(("8.4.27".into(), PathBuf::from(LONG_PHP))),
            tools: Tool::ALL
                .into_iter()
                .map(|tool| {
                    let path = format!("/proj/vendor/bin/{}", tool.binary());
                    (
                        tool,
                        found
                            .contains(&tool)
                            .then(|| resolved(&path, Source::Project))
                            .flatten(),
                    )
                })
                .collect(),
            phpstan_used: true,
        }
    }

    const WORDPRESS: [Tool; 3] = [Tool::Phpcs, Tool::Phpcbf, Tool::Phpstan];

    #[test]
    fn test_summary_is_all_found_when_the_profiles_tools_are_found() {
        // pint and php-cs-fixer are not part of a WordPress project: their absence is no problem.
        let all = summary(&report(ProjectKind::WordPress, &WORDPRESS));
        assert_eq!(
            all,
            (
                Tone::Ok,
                "All WordPress tools found. No setup needed.".to_string()
            )
        );
        let php = summary(&report(
            ProjectKind::Php,
            &[Tool::Phpstan, Tool::PhpCsFixer],
        ));
        assert_eq!(php.1, "All PHP tools found. No setup needed.");
    }

    #[test]
    fn test_summary_counts_the_missing_tools_of_the_profile() {
        let missing = summary(&report(ProjectKind::WordPress, &[Tool::Phpcs]));
        assert_eq!(missing, (Tone::Warn, "2 of 4 tools missing".to_string()));
        // PHP itself is one of the tools.
        let mut no_php = report(ProjectKind::WordPress, &WORDPRESS);
        no_php.php = None;
        assert_eq!(
            summary(&no_php),
            (Tone::Warn, "1 of 4 tools missing".to_string())
        );
        // A tool another profile expects does not make this one's summary worse.
        let laravel = summary(&report(ProjectKind::Laravel, &[Tool::Pint, Tool::Phpstan]));
        assert_eq!(laravel.0, Tone::Ok);
    }

    #[test]
    fn test_tools_the_profile_does_not_expect_are_split_off() {
        let (used, unused) = split_rows(&report(ProjectKind::Laravel, &[Tool::Phpcs]));
        let labels = |rows: &[ToolRow]| rows.iter().map(|r| r.label).collect::<Vec<_>>();
        assert_eq!(labels(&used), ["PHP", "pint", "phpstan"]);
        assert_eq!(labels(&unused), ["phpcs", "phpcbf", "php-cs-fixer"]);
        // A found tool the profile does not use keeps its path: it is only muted.
        assert!(unused[0].found.is_some());
    }

    #[test]
    fn test_phpstan_a_project_does_not_use_is_not_a_missing_tool() {
        let mut report = report(ProjectKind::WordPress, &[Tool::Phpcs, Tool::Phpcbf]);
        report.phpstan_used = false;
        let (used, unused) = split_rows(&report);
        let labels = |rows: &[ToolRow]| rows.iter().map(|r| r.label).collect::<Vec<_>>();
        assert_eq!(labels(&used), ["PHP", "phpcs", "phpcbf"]);
        assert!(labels(&unused).contains(&"phpstan"));
        assert_eq!(summary(&report).0, Tone::Ok);
        // Used but absent: counted, and the row says what to run.
        report.phpstan_used = true;
        assert_eq!(summary(&report).1, "1 of 4 tools missing");
        let (used, _) = split_rows(&report);
        let phpstan = used.iter().find(|row| row.label == "phpstan");
        assert_eq!(
            phpstan.and_then(|row| row.hint),
            Some("Run composer require --dev phpstan/phpstan")
        );
    }

    #[test]
    fn test_source_chips_read_project_managed_path() {
        // The chips and the copied report use the same words.
        assert_eq!(Source::Project.label(), "project");
        assert_eq!(Source::Managed.label(), "managed");
        assert_eq!(Source::System.label(), "PATH");
    }

    /// The view takes every colour from the theme or tokens: no colour literal in the code above
    /// this test module.
    #[test]
    fn test_the_view_has_no_colour_literals() {
        let code = include_str!("status_view.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        for literal in ["rgb(", "rgba(", "hsla(", "gpui::red", "gpui::white", "0x"] {
            assert!(!code.contains(literal), "colour literal {literal:?}");
        }
    }

    fn init(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let store = SettingsStore::test(cx);
            cx.set_global(store);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
        });
    }

    /// The view in a window, with `report` shown. The lookup runs on nothing (no PHP candidates)
    /// and is let finish first, so it cannot replace the report.
    fn open(
        cx: &mut TestAppContext,
        report: StatusReport,
    ) -> (Entity<PhpStatusView>, &mut VisualTestContext) {
        init(cx);
        crate::TEST_CANDIDATES.with(|slot| *slot.borrow_mut() = Some(Vec::new()));
        let (view, cx) =
            cx.add_window_view(|window, cx| PhpStatusView::new(PathBuf::from("/proj"), window, cx));
        cx.run_until_parked();
        show(&view, report, cx);
        (view, cx)
    }

    fn show(view: &Entity<PhpStatusView>, report: StatusReport, cx: &mut VisualTestContext) {
        view.update(cx, |view, cx| {
            view.report = Some(report);
            cx.notify();
        });
        draw(cx);
    }

    fn draw(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// The default dark theme, or a light copy of it (the fallback themes have no light one).
    fn use_theme(cx: &mut VisualTestContext, light: bool) {
        cx.update(|_, cx| {
            let mut theme = (**cx.theme()).clone();
            if light {
                theme.appearance = Appearance::Light;
                theme.styles.colors.background = hsla(0., 0., 0.98, 1.);
                theme.styles.colors.text = hsla(0., 0., 0.1, 1.);
                theme.styles.colors.text_muted = hsla(0., 0., 0.35, 1.);
            }
            GlobalTheme::update_theme(cx, Arc::new(theme));
        });
        draw(cx);
    }

    /// `debug_bounds` wants a `'static` selector: leak the few a test builds.
    fn leak(selector: &str) -> &'static str {
        Box::leak(selector.to_string().into_boxed_str())
    }

    fn bounds(cx: &mut VisualTestContext, selector: &str) -> Bounds<Pixels> {
        cx.debug_bounds(leak(selector))
            .unwrap_or_else(|| panic!("no element {selector:?}"))
    }

    fn inside(outer: Bounds<Pixels>, inner: Bounds<Pixels>) -> bool {
        inner.left() >= outer.left()
            && inner.top() >= outer.top()
            && inner.right() <= outer.right()
            && inner.bottom() <= outer.bottom()
    }

    fn wordpress_report() -> StatusReport {
        let mut report = report(ProjectKind::WordPress, &[Tool::Phpcs]);
        let set = |report: &mut StatusReport, tool, found| {
            report.tools.iter_mut().find(|(t, _)| *t == tool).unwrap().1 = found;
        };
        set(
            &mut report,
            Tool::Phpstan,
            resolved(LONG_STAN, Source::Managed),
        );
        set(
            &mut report,
            Tool::PhpCsFixer,
            resolved("/usr/local/bin/php-cs-fixer", Source::System),
        );
        report
    }

    #[gpui::test]
    async fn test_content_stays_inside_the_card_at_real_window_sizes(cx: &mut TestAppContext) {
        let (_view, cx) = open(cx, wordpress_report());
        let rows = [
            format!("zenith-php-row PHP = {LONG_PHP}"),
            "zenith-php-row phpcs = vendor/bin/phpcs".to_string(),
            "zenith-php-row phpcbf = Not found".to_string(),
            format!("zenith-php-row phpstan = {LONG_STAN}"),
            "zenith-php-row pint = Not found".to_string(),
            "zenith-php-row php-cs-fixer = /usr/local/bin/php-cs-fixer".to_string(),
        ];
        for light in [false, true] {
            use_theme(cx, light);
            for (w, h) in [(1000., 700.), (1400., 900.)] {
                cx.simulate_resize(size(px(w), px(h)));
                draw(cx);
                let at = format!("{} {w}x{h}", if light { "light" } else { "dark" });
                let window = Bounds::new(gpui::point(px(0.), px(0.)), size(px(w), px(h)));
                let card = bounds(cx, "zenith-php-status-view");
                assert!(inside(window, card), "{at}: card {card:?}");
                assert_eq!(card.size.width, px(340.), "{at}");
                for row in &rows {
                    let row = bounds(cx, row);
                    assert!(inside(card, row), "{at}: row {row:?} in {card:?}");
                    assert!(row.size.height < px(60.), "{at}: row wrapped {row:?}");
                }
                // A long path is cut to the column, inside the card's padding.
                for label in ["PHP", "phpstan"] {
                    let path = bounds(cx, &format!("zenith-php-path {label}"));
                    assert!(path.right() <= card.right() - px(14.), "{at}: {path:?}");
                }
                for part in [
                    "zenith-php-status-footer",
                    "zenith-php-status-settings",
                    "zenith-php-status-copy",
                    "zenith-php-status-more",
                ] {
                    let part = bounds(cx, part);
                    assert!(inside(card, part), "{at}: footer part {part:?} in {card:?}");
                }
            }
        }
    }

    /// A window too short for every row: the card is capped at the window minus 32 px, the footer
    /// stays inside it, and the rows scroll (the last one is reachable).
    #[gpui::test]
    async fn test_short_window_caps_the_card_and_scrolls_the_rows(cx: &mut TestAppContext) {
        let (_view, cx) = open(cx, wordpress_report());
        let last = "zenith-php-row php-cs-fixer = /usr/local/bin/php-cs-fixer";
        for light in [false, true] {
            use_theme(cx, light);
            cx.simulate_resize(size(px(1000.), px(300.)));
            draw(cx);
            let at = if light { "light" } else { "dark" };
            let window = Bounds::new(gpui::point(px(0.), px(0.)), size(px(1000.), px(300.)));
            let card = bounds(cx, "zenith-php-status-view");
            assert!(inside(window, card), "{at}: card {card:?}");
            assert!(card.size.height <= px(300. - 32.), "{at}: card {card:?}");
            let scroll = bounds(cx, "zenith-php-status-scroll");
            assert!(inside(card, scroll), "{at}: scroll area {scroll:?}");
            for part in [
                "zenith-php-status-footer",
                "zenith-php-status-settings",
                "zenith-php-status-copy",
                "zenith-php-status-more",
            ] {
                let part = bounds(cx, part);
                assert!(inside(card, part), "{at}: {part:?} in {card:?}");
            }
            // The last row starts below the visible rows ...
            let before = bounds(cx, last);
            assert!(
                before.top() >= scroll.bottom(),
                "{at}: {before:?} vs {scroll:?}"
            );
            // ... and a wheel over the rows brings it into view.
            cx.simulate_event(gpui::ScrollEvent {
                position: scroll.center(),
                delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-10_000.))),
                modifiers: gpui::Modifiers::default(),
                touch_phase: gpui::TouchPhase::Moved,
                source: gpui::ScrollSource::Pointer,
            });
            draw(cx);
            let after = bounds(cx, last);
            assert!(inside(scroll, after), "{at}: {after:?} vs {scroll:?}");
            // Back to the top for the next theme.
            cx.simulate_event(gpui::ScrollEvent {
                position: scroll.center(),
                delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(10_000.))),
                modifiers: gpui::Modifiers::default(),
                touch_phase: gpui::TouchPhase::Moved,
                source: gpui::ScrollSource::Pointer,
            });
            draw(cx);
        }
    }

    #[gpui::test]
    async fn test_summary_says_all_found_or_counts_the_missing(cx: &mut TestAppContext) {
        let all = "zenith-php-summary All WordPress tools found. No setup needed.";
        let (view, cx) = open(cx, report(ProjectKind::WordPress, &WORDPRESS));
        bounds(cx, all);
        show(&view, report(ProjectKind::WordPress, &[Tool::Phpcs]), cx);
        bounds(cx, "zenith-php-summary 2 of 4 tools missing");
        assert!(cx.debug_bounds(leak(all)).is_none());
    }

    #[gpui::test]
    async fn test_tools_the_profile_does_not_use_sit_under_the_divider(cx: &mut TestAppContext) {
        let (_view, cx) = open(
            cx,
            report(ProjectKind::WordPress, &[Tool::Phpcs, Tool::Phpcbf]),
        );
        let divider = bounds(cx, "zenith-php-not-used");
        for label in ["phpcs", "phpcbf"] {
            let row = bounds(cx, &format!("zenith-php-row {label} = vendor/bin/{label}"));
            assert!(row.bottom() <= divider.top(), "{label} above the divider");
        }
        // Expected and missing: a problem row. Not expected: only muted, no "Not found" word.
        bounds(cx, "zenith-php-notfound phpstan");
        for label in ["pint", "php-cs-fixer"] {
            let row = bounds(cx, &format!("zenith-php-row {label} = Not found"));
            assert!(row.top() >= divider.bottom(), "{label} under the divider");
            assert!(
                cx.debug_bounds(leak(&format!("zenith-php-notfound {label}")))
                    .is_none(),
                "{label} is not alarming"
            );
        }
    }

    #[gpui::test]
    async fn test_status_colours_come_from_the_theme(cx: &mut TestAppContext) {
        let (_view, cx) = open(cx, report(ProjectKind::WordPress, &WORDPRESS));
        let mut colours = Vec::new();
        for light in [false, true] {
            use_theme(cx, light);
            colours.push(cx.update(|_, cx| {
                let background = cx.theme().colors().background;
                let (ok, warn) = (tone_color(Tone::Ok, cx), tone_color(Tone::Warn, cx));
                for icon in [ok, warn] {
                    assert!(
                        T::contrast(icon, background) >= T::MIN_ICON_CONTRAST,
                        "light={light}: {icon:?} on {background:?}"
                    );
                }
                (ok, warn)
            }));
        }
        assert_ne!(colours[0].0, colours[1].0, "success tick: dark vs light");
        assert_ne!(colours[0].1, colours[1].1, "warning tick: dark vs light");
    }
}
