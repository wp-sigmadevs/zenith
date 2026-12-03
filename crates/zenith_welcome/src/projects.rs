use std::{collections::HashMap, path::PathBuf, sync::Arc};

use crate::detect::ProjectInfo;
use chrono::{DateTime, Utc};
use fuzzy_nucleo::{
    MaxResults, StringMatch, StringMatchCandidate, StringMatchOptions, match_strings,
};
use gpui::{Action as _, App, Context, Task, WeakEntity, Window};
use picker::{Picker, PickerDelegate};
use settings::Settings as _;
use ui::{HighlightedLabel, Tooltip, VisibleOnHover as _, prelude::*};
use util::{ResultExt as _, paths::PathExt as _};
use workspace::{
    OpenMode, RecentWorkspace, SerializedWorkspaceLocation, Workspace, WorkspaceDb,
    WorkspaceSettings,
};

pub struct ProjectsDelegate {
    workspace: WeakEntity<Workspace>,
    projects: Vec<RecentWorkspace>,
    info: HashMap<PathBuf, ProjectInfo>,
    matches: Vec<StringMatch>,
    selected_index: usize,
    /// Set once the recent list has been read, so the empty state never flashes while it loads.
    loaded: bool,
    /// Row width, handed over by the page; decides which row cells fit (see [`Cells`]).
    width: Pixels,
}

/// Which optional row cells fit in a row of a given width. A cell is drawn only while the name
/// column would still get `NAME` px (180); the name text itself can shrink to its 120 px `min_w`
/// (the avatar, name and remove button always stay). Cells drop out as the row narrows: branch
/// first, then the framework badge, then the time.
struct Cells {
    time: bool,
    badge: bool,
    branch: bool,
}

impl Cells {
    /// Padding, avatar, the two gaps around the name column and the remove cell.
    const FIXED: f32 = 24. + 32. + 12. + 12. + 24.;
    const NAME: f32 = 180.;
    const TIME: f32 = 14. + 84.;
    const BADGE: f32 = 14. + 90.;
    const BRANCH: f32 = 14. + 14. + Self::BRANCH_LABEL_MAX;
    const BRANCH_LABEL_MAX: f32 = 110.;

    fn for_width(width: Pixels) -> Self {
        let width = f32::from(width);
        let time = Self::FIXED + Self::NAME + Self::TIME;
        let badge = time + Self::BADGE;
        let branch = badge + Self::BRANCH;
        Self {
            time: width >= time,
            badge: width >= badge,
            branch: width >= branch,
        }
    }
}

impl ProjectsDelegate {
    pub fn new(workspace: WeakEntity<Workspace>) -> Self {
        Self {
            workspace,
            projects: Vec::new(),
            info: HashMap::new(),
            matches: Vec::new(),
            selected_index: 0,
            loaded: false,
            // Everything shows until the page has measured the list.
            width: px(10_000.),
        }
    }

    pub fn set_width(&mut self, width: Pixels) {
        self.width = width;
    }

    pub fn set_projects(&mut self, projects: Vec<RecentWorkspace>) {
        self.projects = projects;
        self.loaded = true;
    }

    /// True once the list is loaded and holds no recent project at all (not "no search match").
    pub fn shows_empty_state(&self) -> bool {
        self.loaded && self.projects.is_empty()
    }

    /// Takes the project at match `ix` and its whole group (same identity paths and host,
    /// as upstream's delete does) out of the list. The caller refreshes the picker.
    fn take_group(&mut self, ix: usize) -> Option<RecentWorkspace> {
        let project = self
            .matches
            .get(ix)
            .and_then(|hit| self.projects.get(hit.candidate_id))
            .cloned()?;
        let key = project.project_group_key();
        self.projects.retain(|p| p.project_group_key() != key);
        Some(project)
    }

    pub fn set_info(&mut self, info: HashMap<PathBuf, ProjectInfo>) {
        self.info = info;
    }

    #[cfg(test)]
    pub fn info(&self, root: &std::path::Path) -> Option<&ProjectInfo> {
        self.info.get(root)
    }

    #[cfg(test)]
    pub fn matched_paths(&self) -> Vec<String> {
        self.matches.iter().map(|m| m.string.to_string()).collect()
    }
}

fn search_text(project: &RecentWorkspace) -> String {
    project
        .identity_paths
        .ordered_paths()
        .map(|path| path.compact().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(", ")
}

/// One name per root, as the title bar's project switcher builds them.
fn root_names(project: &RecentWorkspace) -> Vec<String> {
    project
        .identity_paths
        .ordered_paths()
        .filter_map(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect()
}

fn project_name(project: &RecentWorkspace) -> String {
    root_names(project).join(", ")
}

/// The avatar letters and fill of a row: the same `badge_for` input as the title bar and
/// switcher, so one project looks the same everywhere. "?" when no name has a letter.
pub(crate) fn project_badge(project: &RecentWorkspace) -> (String, gpui::Hsla) {
    let names = root_names(project);
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    zenith_ui::avatar::badge_for(&names)
        .unwrap_or_else(|| ("?".into(), zenith_ui::avatar::badge_color("?")))
}

/// Removes the project at match `ix` from the list at once and deletes it (and its group)
/// from the recent-workspace store in the background. The folder stays on disk. Same DB
/// call as upstream's recent projects list. Takes the picker, not the delegate: its list
/// state must be reset when a row disappears.
pub(crate) fn remove_project(
    picker: &mut Picker<ProjectsDelegate>,
    ix: usize,
    window: &mut Window,
    cx: &mut Context<Picker<ProjectsDelegate>>,
) {
    let Some(fs) = picker
        .delegate
        .workspace
        .upgrade()
        .map(|workspace| workspace.read(cx).app_state().fs.clone())
    else {
        return;
    };
    let Some(project) = picker.delegate.take_group(ix) else {
        return;
    };
    picker.refresh(window, cx);
    let last = picker.delegate.match_count().saturating_sub(1);
    picker.set_selected_index(ix.min(last), None, true, window, cx);
    let db = WorkspaceDb::global(cx);
    cx.spawn_in(window, async move |picker, cx| {
        let deleted = db
            .delete_recent_workspace_group(&project, fs.as_ref())
            .await
            .log_err()
            .unwrap_or_default();
        picker
            .update_in(cx, |_, _, cx| {
                if let Some(history) = workspace::HistoryManager::global(cx) {
                    history.update(cx, |history, cx| {
                        for id in deleted {
                            history.delete_history(id, cx);
                        }
                    });
                }
            })
            .log_err();
    })
    .detach();
}

/// Where opened projects go, per the `default_open_behavior` setting.
pub fn open_mode(cx: &App) -> OpenMode {
    match WorkspaceSettings::get_global(cx).default_open_behavior {
        settings::DefaultOpenBehavior::ExistingWindow => OpenMode::Activate,
        settings::DefaultOpenBehavior::NewWindow => OpenMode::NewWindow,
    }
}

/// "just now", "5 minutes ago", "2 hours ago", "yesterday", "3 days ago", "last week",
/// "2 weeks ago", "last month", "3 months ago", or the date.
pub fn relative_time(then: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let minutes = now.signed_duration_since(then).num_minutes();
    let days = minutes / (60 * 24);
    match minutes {
        m if m < 1 => "just now".into(),
        1 => "1 minute ago".into(), // not "1 minutes ago"
        m if m < 60 => format!("{m} minutes ago"),
        m if m < 120 => "1 hour ago".into(),
        m if m < 60 * 24 => format!("{} hours ago", m / 60),
        m if m < 60 * 48 => "yesterday".into(),
        _ if days < 7 => format!("{days} days ago"),
        _ if days < 14 => "last week".into(),
        _ if days < 30 => format!("{} weeks ago", days / 7),
        _ if days < 60 => "last month".into(),
        _ if days < 365 => format!("{} months ago", days / 30),
        _ => then.format("%Y-%m-%d").to_string(),
    }
}

impl PickerDelegate for ProjectsDelegate {
    type ListItem = gpui::Stateful<Div>;

    fn name() -> &'static str {
        "zenith welcome projects"
    }

    fn placeholder_text(&self, _window: &mut Window, _cx: &mut App) -> Arc<str> {
        "Search projects".into()
    }

    fn match_count(&self) -> usize {
        self.matches.len()
    }

    fn selected_index(&self) -> usize {
        self.selected_index
    }

    fn set_selected_index(&mut self, ix: usize, _: &mut Window, _: &mut Context<Picker<Self>>) {
        self.selected_index = ix;
    }

    fn update_matches(
        &mut self,
        query: String,
        _: &mut Window,
        _: &mut Context<Picker<Self>>,
    ) -> Task<()> {
        let candidates: Vec<_> = self
            .projects
            .iter()
            .enumerate()
            .map(|(ix, project)| StringMatchCandidate::new(ix, &search_text(project)))
            .collect();
        let query = query.trim();
        self.matches = if query.is_empty() {
            candidates
                .into_iter()
                .map(|candidate| StringMatch {
                    candidate_id: candidate.id,
                    score: 0.0,
                    positions: Vec::new(),
                    string: candidate.string,
                })
                .collect()
        } else {
            match_strings(
                &candidates,
                query,
                StringMatchOptions {
                    max_results: MaxResults::limit::<100>(),
                    ..Default::default()
                },
            )
        };
        self.selected_index = 0;
        Task::ready(())
    }

    fn confirm(&mut self, _secondary: bool, window: &mut Window, cx: &mut Context<Picker<Self>>) {
        let Some(project) = self
            .matches
            .get(self.selected_index)
            .and_then(|hit| self.projects.get(hit.candidate_id))
        else {
            return;
        };
        if !matches!(project.location, SerializedWorkspaceLocation::Local) {
            // Remote projects need upstream's connection flow.
            window.dispatch_action(zed_actions::OpenRecent::default().boxed_clone(), cx);
            return;
        }
        let paths = project.paths.paths().to_vec();
        self.workspace
            .update(cx, |workspace, cx| {
                crate::open_choice::open_with_choice(paths, workspace, window, cx);
            })
            .log_err();
    }

    fn dismissed(&mut self, _: &mut Window, _: &mut Context<Picker<Self>>) {}

    fn no_matches_text(&self, _: &mut Window, _: &mut App) -> Option<SharedString> {
        Some(if self.projects.is_empty() {
            "Recently opened projects will show up here".into()
        } else {
            "No matches".into()
        })
    }

    fn render_editor(
        &self,
        editor: &Arc<dyn ui_input::ErasedEditor>,
        window: &mut Window,
        cx: &mut Context<Picker<Self>>,
    ) -> Option<Div> {
        let colors = cx.theme().colors();
        let handle = editor.focus_handle(cx).tab_index(9).tab_stop(true);
        let focused = handle.is_focused(window);
        Some(
            div().pb(px(12.)).child(
                h_flex()
                    .id("zenith-welcome-search")
                    .debug_selector(|| "zenith-welcome-search".into())
                    .role(gpui::Role::Group)
                    .aria_label("Search projects")
                    .track_focus(&handle)
                    .h(px(28.))
                    .px(px(10.))
                    .gap(px(8.))
                    .rounded(zenith_ui::tokens::R_SEARCH)
                    .bg(zenith_ui::tokens::bg_field(cx))
                    .border_1()
                    .border_color(if focused {
                        colors.border_focused
                    } else {
                        colors.border_variant
                    })
                    .child(
                        Icon::new(IconName::MagnifyingGlass)
                            .size(IconSize::Small)
                            .color(Color::Muted),
                    )
                    .child(div().flex_1().child(editor.render(window, cx)))
                    // ⌘F, from the keymap (none shown if the user unbound it).
                    .children(
                        zenith_ui::KeyCaps::for_action_in(
                            &crate::view::FocusProjectSearch,
                            &handle,
                            window,
                        )
                        .map(|keys| {
                            div()
                                .debug_selector(|| "zenith-welcome-search-keycap".into())
                                .child(keys)
                        }),
                    ),
            ),
        )
    }

    fn render_match(
        &self,
        ix: usize,
        selected: bool,
        _: &mut Window,
        cx: &mut Context<Picker<Self>>,
    ) -> Option<Self::ListItem> {
        let colors = cx.theme().colors();
        let hit = self.matches.get(ix)?;
        let project = self.projects.get(hit.candidate_id)?;
        let info = project
            .paths
            .paths()
            .first()
            .and_then(|root| self.info.get(root));
        let name = project_name(project);
        let cells = Cells::for_width(self.width);
        let framework = info.and_then(|info| info.framework).filter(|_| cells.badge);
        let branch = info
            .and_then(|info| info.branch.clone())
            .filter(|_| cells.branch);
        let mut time = relative_time(project.timestamp, Utc::now());
        // Only the host may be cut off in the fixed time cell; the time always shows.
        let host = match &project.location {
            SerializedWorkspaceLocation::Remote(options) => Some(options.display_name()),
            _ => None,
        };
        let time_tooltip = host.as_ref().map(|host| format!("{host} · {time}"));
        if host.is_some() {
            time = format!(" · {time}");
        }
        let (letters, fill) = project_badge(project);
        let small = LabelSize::Custom(zenith_ui::tokens::FS_SMALL);
        Some(
            h_flex()
                .id(("zenith-welcome-project", ix))
                .group("zenith-welcome-row")
                .debug_selector(|| format!("zenith-welcome-row-{ix}"))
                .h(px(56.))
                .px(px(12.))
                .gap(px(12.))
                .rounded(zenith_ui::tokens::R_CARD)
                .when(selected, |row| row.bg(colors.element_selected))
                .when(!selected, |row| {
                    row.hover(|style| style.bg(colors.element_hover))
                })
                .child(
                    div()
                        .size(px(32.))
                        .flex_none()
                        .rounded(zenith_ui::tokens::R_RAIL)
                        .bg(fill)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Label::new(letters)
                                .size(small)
                                .weight(gpui::FontWeight::BOLD)
                                .color(Color::Custom(zenith_ui::tokens::rgb(
                                    zenith_ui::tokens::ON_PRIMARY,
                                ))),
                        ),
                )
                .child(
                    v_flex()
                        .id(("zenith-welcome-text", ix))
                        .min_w(px(120.))
                        .flex_1()
                        .overflow_hidden()
                        // One line each, cut with an ellipsis; the tooltip has the full text.
                        .tooltip(Tooltip::text(format!("{name}\n{}", hit.string)))
                        .child(
                            div()
                                .debug_selector(|| format!("zenith-welcome-name-{ix}"))
                                .child(
                                    Label::new(name.clone())
                                        .size(LabelSize::Custom(zenith_ui::tokens::FS_HEAD))
                                        .weight(gpui::FontWeight::SEMIBOLD)
                                        .single_line()
                                        .truncate(),
                                ),
                        )
                        .child(
                            div()
                                .debug_selector(|| format!("zenith-welcome-path-{ix}"))
                                .child(
                                    HighlightedLabel::new(
                                        hit.string.clone(),
                                        hit.positions.clone(),
                                    )
                                    .size(small)
                                    .color(crate::view::row_muted(cx))
                                    .buffer_font(cx)
                                    .single_line()
                                    .truncate(),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(14.))
                        .flex_none()
                        .children(framework.map(|f| {
                            div()
                                .debug_selector(|| format!("zenith-welcome-badge-{ix}"))
                                .child(zenith_ui::Badge::new(f.label(), f.tone()))
                        }))
                        .children(branch.map(|branch| {
                            h_flex()
                                .debug_selector(|| format!("zenith-welcome-branch-{ix}"))
                                .gap(px(4.))
                                .child(
                                    Icon::new(IconName::GitBranch)
                                        .size(IconSize::XSmall)
                                        .color(crate::view::row_muted(cx)),
                                )
                                .child(
                                    div().max_w(px(Cells::BRANCH_LABEL_MAX)).child(
                                        Label::new(branch)
                                            .size(small)
                                            .color(crate::view::row_muted(cx))
                                            .single_line()
                                            .truncate(),
                                    ),
                                )
                        }))
                        .children(cells.time.then(|| {
                            // Fixed width so the time column lines up from row to row.
                            h_flex()
                                .id(("zenith-welcome-time-cell", ix))
                                .w(px(84.))
                                .flex_none()
                                .overflow_hidden()
                                .justify_end()
                                .debug_selector(|| format!("zenith-welcome-time-{ix}"))
                                .when_some(time_tooltip, |cell, full| {
                                    cell.tooltip(Tooltip::text(full))
                                })
                                .children(host.map(|host| {
                                    div().min_w_0().child(
                                        Label::new(host)
                                            .size(small)
                                            .color(crate::view::row_muted(cx))
                                            .single_line()
                                            .truncate(),
                                    )
                                }))
                                .child(
                                    div()
                                        .flex_none()
                                        .debug_selector(|| format!("zenith-welcome-time-text-{ix}"))
                                        .child(
                                            Label::new(time)
                                                .size(small)
                                                .color(crate::view::row_muted(cx))
                                                .single_line(),
                                        ),
                                )
                        }))
                        .child(
                            div()
                                .w(px(24.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .debug_selector(|| format!("zenith-welcome-remove-{ix}"))
                                .child(
                                    div()
                                        .debug_selector(|| {
                                            format!("zenith-welcome-remove-button-{ix}")
                                        })
                                        .child(
                                            IconButton::new(
                                                ("zenith-welcome-remove", ix),
                                                IconName::Close,
                                            )
                                            .icon_size(IconSize::Small)
                                            .tooltip(Tooltip::text("Remove from list"))
                                            .aria_label(format!("Remove {name} from list"))
                                            // Always visible on the selected row.
                                            .when(!selected, |button| {
                                                button.visible_on_hover("zenith-welcome-row")
                                            })
                                            .on_click(
                                                cx.listener(move |picker, _, window, cx| {
                                                    // The row itself opens the project.
                                                    cx.stop_propagation();
                                                    remove_project(picker, ix, window, cx);
                                                }),
                                            ),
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
    use chrono::Duration;

    #[test]
    fn relative_time_buckets() {
        let now = Utc::now();
        assert_eq!(relative_time(now, now), "just now");
        assert_eq!(
            relative_time(now - Duration::minutes(1), now),
            "1 minute ago"
        );
        assert_eq!(
            relative_time(now - Duration::minutes(5), now),
            "5 minutes ago"
        );
        assert_eq!(
            relative_time(now - Duration::minutes(90), now),
            "1 hour ago"
        );
        assert_eq!(relative_time(now - Duration::hours(2), now), "2 hours ago");
        assert_eq!(relative_time(now - Duration::hours(30), now), "yesterday");
        assert_eq!(relative_time(now - Duration::days(3), now), "3 days ago");
        assert_eq!(relative_time(now - Duration::days(8), now), "last week");
        assert_eq!(relative_time(now - Duration::days(20), now), "2 weeks ago");
        assert_eq!(relative_time(now - Duration::days(40), now), "last month");
        assert_eq!(relative_time(now - Duration::days(90), now), "3 months ago");
        let old = now - Duration::days(400);
        assert_eq!(relative_time(old, now), old.format("%Y-%m-%d").to_string());
    }
}
