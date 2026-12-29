//! The project switcher: the popover under the project-name button (plan 44, B; board 15).
//! A filter, the projects open in windows, the recent projects, and Open… / New Window /
//! Clone… in the footer. Open Remote and the recent-projects modal are in the File menu.

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use fuzzy_nucleo::{MaxResults, StringMatchCandidate, StringMatchOptions, match_strings};
use gpui::{
    Action as _, AnyElement, App, AppContext as _, BoxShadow, Context, DismissEvent, ElementId,
    Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Hsla, IntoElement, Render, Role,
    Subscription, Task, WeakEntity, Window, WindowHandle, WindowId, actions,
};
use picker::{ErasedEditor, Picker, PickerDelegate};
use project::ProjectGroupKey;
use recent_projects::{RecentProjects, RemoteSettings, open_remote_project};
use remote::RemoteConnectionOptions;
use settings::Settings as _;
use ui::prelude::*;
use util::ResultExt as _;
use workspace::{
    ModalView, MultiWorkspace, OpenMode, OpenOptions, RecentWorkspace, SerializedWorkspaceLocation,
    Workspace, WorkspaceDb, notifications::DetachAndPromptErr as _,
};
use zenith_ui::{
    Badge, DIALOG_CONTEXT, FocusNextControl, FocusPreviousControl, KeyCap, Tone, ZButton,
    keycaps::keystroke_glyphs, move_focus, tokens,
};
use zenith_welcome::{
    DetectCache,
    detect::{self, Framework, ProjectInfo},
    row_muted,
};

use crate::{
    ZenithTitleBarSettings,
    switcher_rows::{Entry, badge_for, display_path, entries},
};

actions!(
    zenith_title_bar,
    [
        /// Opens the project switcher, or closes it when it is open.
        ToggleProjectSwitcher,
    ]
);

/// Opens the switcher from the keyboard, as a modal. The popover under the project-name
/// button needs a handle held by the upstream title bar, which would cost upstream lines.
pub(crate) fn init(cx: &mut App) {
    cx.observe_new(
        |workspace: &mut Workspace, _: Option<&mut Window>, _: &mut Context<Workspace>| {
            workspace.register_action(|workspace, _: &ToggleProjectSwitcher, window, cx| {
                if !ZenithTitleBarSettings::get_global(cx).enabled {
                    cx.propagate();
                    return;
                }
                if workspace.active_modal::<ProjectSwitcher>(cx).is_some() {
                    workspace.hide_modal(window, cx);
                    return;
                }
                let weak = cx.weak_entity();
                let focus = workspace.focus_handle(cx);
                // The workspace is being updated: its projects are read after this returns.
                window.defer(cx, move |window, cx| {
                    let open = open_projects(window, cx);
                    let fs = weak
                        .upgrade()
                        .map(|workspace| workspace.read(cx).app_state().fs.clone());
                    weak.update(cx, |workspace, cx| {
                        let weak = cx.weak_entity();
                        workspace.toggle_modal(window, cx, |window, cx| {
                            ProjectSwitcher::zenith(weak, open, fs, focus, window, cx)
                        });
                    })
                    .log_err();
                });
            });
        },
    )
    .detach();
}

/// Detection runs for this many rows per open; the list shows what is cached for the rest.
const MAX_DETECT_ROOTS: usize = 30;

/// The popup's width at a 16 px UI font; a smaller window caps it.
const WIDTH: f32 = 640.;

/// A project row's margin and padding, avatar and the gaps around the name column.
const ROW_FIXED: f32 = 8. + 28. + 24. + 10. + 10.;
/// What the name column keeps before the branch, then the framework badge, are dropped.
const NAME_MIN: f32 = 180.;
const BADGE_CELL: f32 = 90.;
const BRANCH_LABEL_MAX: f32 = 110.;
/// Gap, icon, gap, label.
const BRANCH_CELL: f32 = 8. + 12. + 8. + BRANCH_LABEL_MAX;

/// Heights at a 16 px UI font.
const FIELD_HEIGHT: f32 = 30.;
const HEADER_HEIGHT: f32 = 25.;
const ROW_HEIGHT: f32 = 44.;
/// Narrower than this at a 16 px UI font, the footer's key hint takes a second line.
const FOOTER_WRAP: f32 = 440.;

/// `WIDTH`, or what the window leaves of it.
fn popup_width(window: &Window) -> Pixels {
    rems(WIDTH / 16.)
        .to_pixels(window.rem_size())
        .min(window.viewport_size().width - px(32.))
}

/// Caps the popup to the window as it is now: the width, which also drops a recent row's
/// branch and badge, and the height, so the list scrolls and the footer stays on screen.
/// `set_embedded_size` is the picker's size override for a picker that already exists.
fn fit(picker: &Entity<Picker<SwitcherDelegate>>, window: &Window, cx: &mut App) {
    let rem_size = window.rem_size();
    let width = popup_width(window);
    // The modal layer starts 5 rems down; the popover starts higher.
    let max_height = window.viewport_size().height - rems(5.).to_pixels(rem_size) - px(16.);
    picker.update(cx, |picker, cx| {
        picker.delegate.width = width;
        let natural = picker.delegate.natural_height(width, rem_size);
        let height = (natural > max_height).then_some(max_height);
        picker.set_embedded_size((width, height), cx);
    });
}

/// The popover body: Zenith's switcher, or upstream's list with `zenith.title_bar.enabled` off.
pub struct ProjectSwitcher {
    body: Body,
    /// The Zenith popup's root: it holds the filter and the footer buttons, so focus moving
    /// between them does not close the popup. Focusing it focuses the filter.
    focus: FocusHandle,
    /// Focus has left: "reopen last picker" may bring the popup back with old lists.
    left: bool,
    _subscriptions: Vec<Subscription>,
    _tasks: Vec<Task<()>>,
}

enum Body {
    Zenith(Entity<Picker<SwitcherDelegate>>),
    Upstream(Entity<RecentProjects>),
}

impl EventEmitter<DismissEvent> for ProjectSwitcher {}

impl Focusable for ProjectSwitcher {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.body {
            Body::Zenith(_) => self.focus.clone(),
            Body::Upstream(recent) => recent.focus_handle(cx),
        }
    }
}

impl ModalView for ProjectSwitcher {}

impl Render for ProjectSwitcher {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Body::Zenith(picker) = &self.body {
            fit(picker, window, cx);
        }
        match &self.body {
            Body::Zenith(picker) => div()
                .id("zenith-project-switcher")
                .debug_selector(|| "zenith-switcher".into())
                .role(Role::Dialog)
                .aria_label("Switch Project")
                .key_context(DIALOG_CONTEXT)
                .track_focus(&self.focus)
                .on_action(cx.listener(|this, _: &FocusNextControl, window, cx| {
                    move_focus(&this.focus, true, window, cx)
                }))
                .on_action(cx.listener(|this, _: &FocusPreviousControl, window, cx| {
                    move_focus(&this.focus, false, window, cx)
                }))
                .child(picker.clone())
                .into_any_element(),
            Body::Upstream(recent) => recent.clone().into_any_element(),
        }
    }
}

/// Same arguments as upstream's `RecentProjects::popover`, which this replaces.
pub fn project_switcher(
    workspace: WeakEntity<Workspace>,
    window_project_groups: Vec<ProjectGroupKey>,
    create_new_window: Option<bool>,
    focus_handle: FocusHandle,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ProjectSwitcher> {
    if !ZenithTitleBarSettings::get_global(cx).enabled {
        let recent = RecentProjects::popover(
            workspace,
            window_project_groups,
            create_new_window,
            focus_handle,
            window,
            cx,
        );
        return cx.new(|cx| ProjectSwitcher {
            _subscriptions: vec![
                cx.subscribe(&recent, |_, _, _: &DismissEvent, cx| cx.emit(DismissEvent)),
            ],
            body: Body::Upstream(recent),
            focus: cx.focus_handle(),
            left: false,
            _tasks: Vec::new(),
        });
    }
    let open = open_projects(window, cx);
    let fs = workspace
        .upgrade()
        .map(|workspace| workspace.read(cx).app_state().fs.clone());
    cx.new(|cx| ProjectSwitcher::zenith(workspace, open, fs, focus_handle, window, cx))
}

impl ProjectSwitcher {
    fn zenith(
        workspace: WeakEntity<Workspace>,
        open: Vec<(ProjectGroupKey, OpenTarget)>,
        fs: Option<Arc<dyn fs::Fs>>,
        focus_handle: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let info = cx
            .try_global::<DetectCache>()
            .map(|cache| cache.0.clone())
            .unwrap_or_default();
        let rem_size = window.rem_size();
        let width = popup_width(window);
        let focus = cx.focus_handle();
        // The modal layer looks for the modal's own handle, not the filter's.
        workspace::register_reopenable_picker(&focus, cx);
        let delegate = SwitcherDelegate {
            workspace,
            focus_handle,
            root: focus.clone(),
            window: window.window_handle().window_id(),
            width,
            open,
            recent: Vec::new(),
            rows: Vec::new(),
            shown: Vec::new(),
            info,
            fs: fs.clone(),
            query: String::new(),
            selected_index: 0,
            preselect: true,
        }
        .built();
        let picker = cx.new(|cx| {
            Picker::list(delegate, window, cx)
                .list_measure_all()
                .initial_width(rems(width / rem_size))
                .show_scrollbar(true)
        });
        let picker_focus = picker.focus_handle(cx);
        picker_focus.focus(window, cx);
        let subscriptions = vec![
            cx.subscribe(&picker, |_, _, _: &DismissEvent, cx| cx.emit(DismissEvent)),
            cx.on_focus(&focus, window, move |this, window, cx| {
                picker_focus.focus(window, cx);
                if std::mem::take(&mut this.left) {
                    this.reload(window, cx);
                }
            }),
            cx.on_focus_out(&focus, window, |this, _, _, cx| {
                this.left = true;
                cx.emit(DismissEvent)
            }),
        ];
        let load = Self::load_recent(fs, window, cx);
        Self {
            body: Body::Zenith(picker),
            focus,
            left: false,
            _subscriptions: subscriptions,
            _tasks: vec![load],
        }
    }

    /// The database read is async: the open projects show at once, recent ones follow.
    fn load_recent(
        fs: Option<Arc<dyn fs::Fs>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let db = WorkspaceDb::global(cx);
        cx.spawn_in(window, async move |this, cx| {
            let Some(fs) = fs else { return };
            let recent = db
                .recent_project_workspaces(fs.as_ref())
                .await
                .log_err()
                .unwrap_or_default();
            this.update_in(cx, |this, window, cx| this.set_recent(recent, window, cx))
                .log_err();
        })
    }

    /// Lists the windows and recent projects as they are now.
    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Body::Zenith(picker) = &self.body else {
            return;
        };
        let picker = picker.clone();
        let open = open_projects(window, cx);
        let fs = picker.update(cx, |picker, cx| {
            picker.delegate.open = open;
            picker.refresh(window, cx);
            picker.delegate.fs.clone()
        });
        self._tasks = vec![Self::load_recent(fs, window, cx)];
    }

    /// Shows the recent projects, then refreshes branches in the background.
    fn set_recent(
        &mut self,
        recent: Vec<RecentWorkspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Body::Zenith(picker) = &self.body else {
            return;
        };
        let picker = picker.clone();
        let (roots, fs) = picker.update(cx, |picker, cx| {
            picker.delegate.set_recent(recent);
            picker.refresh(window, cx);
            picker.delegate.preselect = false;
            (
                picker.delegate.local_roots(MAX_DETECT_ROOTS),
                picker.delegate.fs.clone(),
            )
        });
        let Some(fs) = fs else { return };
        // Never a file read on the main thread: `detect` runs on the background executor.
        let detect = cx.spawn(async move |this, cx| {
            let found = cx
                .background_spawn(async move {
                    let mut found = Vec::with_capacity(roots.len());
                    for root in roots {
                        let info = detect::detect(fs.as_ref(), &root).await;
                        found.push((root, info));
                    }
                    found
                })
                .await;
            this.update(cx, |_, cx| {
                cx.default_global::<DetectCache>().0.extend(found.clone());
                picker.update(cx, |picker, cx| {
                    picker.delegate.info.extend(found);
                    cx.notify();
                });
            })
            .log_err();
        });
        self._tasks.push(detect);
    }
}

/// What activating an open project needs. The workspace is only a fallback and is held
/// weakly: a popover that owned it could re-insert a workspace closed in the meantime.
#[derive(Clone)]
struct OpenTarget {
    window: WindowHandle<MultiWorkspace>,
    fallback: WeakEntity<Workspace>,
    /// The project its window is showing.
    on_screen: bool,
}

/// Every project open in any window, one row per project group. Windows without a
/// `MultiWorkspace` root (welcome-only) are skipped.
fn open_projects(window: &mut Window, cx: &mut App) -> Vec<(ProjectGroupKey, OpenTarget)> {
    let current = window.window_handle();
    let mut open: Vec<(ProjectGroupKey, OpenTarget)> = Vec::new();
    let mut add = |handle: WindowHandle<MultiWorkspace>, multi: &MultiWorkspace, cx: &App| {
        let shown = multi.workspace().read(cx).project_group_key(cx);
        for workspace in multi.workspaces() {
            let key = workspace.read(cx).project_group_key(cx);
            if key.path_list().paths().is_empty() || open.iter().any(|(known, _)| *known == key) {
                continue;
            }
            let target = OpenTarget {
                window: handle,
                fallback: workspace.downgrade(),
                on_screen: key == shown,
            };
            open.push((key, target));
        }
    };
    // The current window is being updated, so it is read through `window`, not its handle.
    if let (Some(handle), Some(Some(multi))) = (
        current.downcast::<MultiWorkspace>(),
        window.root::<MultiWorkspace>(),
    ) {
        add(handle, multi.read(cx), cx);
    }
    let cx: &App = cx;
    for handle in cx.windows() {
        if handle == current {
            continue;
        }
        let Some(handle) = handle.downcast::<MultiWorkspace>() else {
            continue;
        };
        // Err while that window is itself mid-update: skipped.
        if let Ok(multi) = handle.read(cx) {
            add(handle, multi, cx);
        }
    }
    open
}

pub struct SwitcherDelegate {
    workspace: WeakEntity<Workspace>,
    /// The workspace's focus: actions are dispatched from there, not from the closing popover.
    focus_handle: FocusHandle,
    /// The popup's own root, for focus on a footer button.
    root: FocusHandle,
    /// The window the popup is in.
    window: WindowId,
    /// The popup's width, which decides the cells a recent row has room for.
    width: Pixels,
    open: Vec<(ProjectGroupKey, OpenTarget)>,
    recent: Vec<RecentWorkspace>,
    rows: Vec<Entry<OpenTarget>>,
    /// Indices into `rows` that match the query.
    shown: Vec<usize>,
    info: HashMap<PathBuf, ProjectInfo>,
    fs: Option<Arc<dyn fs::Fs>>,
    /// The query `shown` was built for: the same query keeps the selected row on a rebuild.
    query: String,
    selected_index: usize,
    /// The first recent project is still to be selected: true until the recent list first
    /// lands, or the user moves the selection or types before that.
    preselect: bool,
}

/// One project row, ready to draw.
struct Row {
    names: String,
    path: String,
    branch: Option<String>,
    /// Recent rows only.
    framework: Option<Framework>,
    /// Letters and colour; `None` for a name with no letter (no empty coloured box).
    badge: Option<(String, Hsla)>,
    /// What a screen reader says:
    /// `<names>, <path>[, <framework>][, branch <b>][, this window]`.
    label: String,
}

impl SwitcherDelegate {
    fn built(mut self) -> Self {
        self.rebuild("");
        self
    }

    fn set_recent(&mut self, recent: Vec<RecentWorkspace>) {
        self.recent = recent;
    }

    /// The row list for an empty query; `shown` is then filtered by [`Self::rebuild`].
    fn rebuild(&mut self, query: &str) {
        self.preselect &= query.is_empty();
        let query = query.trim();
        // The recent list landing (same query) must not throw the user's selection to row 0.
        let keep = (query == self.query)
            .then(|| {
                self.shown
                    .get(self.selected_index)
                    .map(|&ix| self.rows[ix].id())
            })
            .flatten();
        self.rows = entries(self.open.clone(), self.recent.clone());
        self.shown = if query.is_empty() {
            (0..self.rows.len()).collect()
        } else {
            self.filter(query)
        };
        self.query = query.to_string();
        let first_recent = self
            .shown
            .iter()
            .position(|&ix| matches!(self.rows[ix], Entry::Recent(_)))
            .filter(|_| self.preselect);
        self.selected_index = first_recent
            .or_else(|| {
                keep.and_then(|id| self.shown.iter().position(|&ix| self.rows[ix].id() == id))
            })
            .or_else(|| {
                self.shown
                    .iter()
                    .position(|&ix| !matches!(self.rows[ix], Entry::Header(_)))
            })
            .unwrap_or(0);
    }

    /// Project rows whose names or path match; headers only above a kept row.
    fn filter(&self, query: &str) -> Vec<usize> {
        let candidates: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(ix, entry)| {
                let row = self.row(entry)?;
                Some(StringMatchCandidate::new(
                    ix,
                    &format!("{} {}", row.names, row.path),
                ))
            })
            .collect();
        let matched: std::collections::HashSet<usize> = match_strings(
            &candidates,
            query,
            StringMatchOptions {
                max_results: MaxResults::limit::<100>(),
                ..Default::default()
            },
        )
        .into_iter()
        .map(|hit| hit.candidate_id)
        .collect();
        let mut shown = Vec::new();
        let mut header = None;
        for (ix, entry) in self.rows.iter().enumerate() {
            match entry {
                Entry::Header(_) => header = Some(ix),
                Entry::OpenProject(..) | Entry::Recent(_) if matched.contains(&ix) => {
                    shown.extend(header.take());
                    shown.push(ix);
                }
                _ => {}
            }
        }
        shown
    }

    /// First root of each local project row, for branch detection.
    fn local_roots(&self, max: usize) -> Vec<PathBuf> {
        self.rows
            .iter()
            .filter_map(|entry| match entry {
                Entry::OpenProject(key, _) if key.host().is_none() => {
                    key.path_list().ordered_paths().next().cloned()
                }
                Entry::Recent(project)
                    if matches!(project.location, SerializedWorkspaceLocation::Local) =>
                {
                    project.paths.paths().first().cloned()
                }
                _ => None,
            })
            .take(max)
            .collect()
    }

    fn row(&self, entry: &Entry<OpenTarget>) -> Option<Row> {
        let (paths, root, host) = match entry {
            Entry::OpenProject(key, _) => (
                key.path_list().ordered_paths().cloned().collect::<Vec<_>>(),
                key.path_list().ordered_paths().next().cloned(),
                key.host().map(|host| host.display_name()),
            ),
            Entry::Recent(project) => (
                project.identity_paths.ordered_paths().cloned().collect(),
                project.paths.paths().first().cloned(),
                match &project.location {
                    SerializedWorkspaceLocation::Local => None,
                    SerializedWorkspaceLocation::Remote(options) => Some(options.display_name()),
                },
            ),
            Entry::Header(_) => return None,
        };
        let names: Vec<String> = paths
            .iter()
            .filter_map(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect();
        let name_refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let badge = badge_for(&name_refs);
        let names = names.join(", ");
        let mut path = paths
            .iter()
            .map(|path| display_path(path))
            .collect::<Vec<_>>()
            .join(", ");
        if let Some(host) = host.as_deref() {
            path = format!("{host}: {path}");
        }
        let info = root
            .filter(|_| host.is_none())
            .and_then(|root| self.info.get(&root));
        let branch = info.and_then(|info| info.branch.clone());
        let framework = info
            .and_then(|info| info.framework)
            .filter(|_| matches!(entry, Entry::Recent(_)));
        let this_window = matches!(
            entry,
            Entry::OpenProject(_, target) if self.is_this_window(target)
        );
        let mut label = format!("{names}, {path}");
        if let Some(framework) = framework {
            label = format!("{label}, {}", framework.label());
        }
        if let Some(branch) = &branch {
            label = format!("{label}, branch {branch}");
        }
        if this_window {
            label.push_str(", this window");
        }
        Some(Row {
            badge,
            names,
            path,
            branch,
            framework,
            label,
        })
    }

    /// Another open project shows the same folder names: only the path tells them apart.
    fn shares_names(&self, names: &str) -> bool {
        self.rows
            .iter()
            .filter(|entry| matches!(entry, Entry::OpenProject(..)))
            .filter_map(|entry| self.row(entry))
            .filter(|row| row.names == names)
            .nth(1)
            .is_some()
    }

    /// The popup's height with every shown row: the filter, the list and the footer.
    fn natural_height(&self, width: Pixels, rem_size: Pixels) -> Pixels {
        let at = |height: f32| rems(height / 16.).to_pixels(rem_size);
        let rows = self.shown.iter().fold(px(0.), |height, &row| {
            height
                + match self.rows[row] {
                    Entry::Header(_) => at(HEADER_HEIGHT),
                    _ => at(ROW_HEIGHT),
                }
        });
        let rows = rows.min(picker::DEFAULT_MODAL_MAX_HEIGHT.to_pixels(rem_size));
        let button = tokens::H_BTN_LG.to_pixels(rem_size);
        // Around the field 12 + 2 and its 2 border, around the list 4 + 4, and around the
        // footer's buttons 2 + 1 + 8 + 8.
        let mut height = px(14. + 8. + 19.) + at(FIELD_HEIGHT) + rows + button;
        if width < at(FOOTER_WRAP) {
            height += px(10.) + button;
        }
        height
    }

    /// Whether the project is the one on screen in the popup's window.
    fn is_this_window(&self, target: &OpenTarget) -> bool {
        target.on_screen && target.window.window_id() == self.window
    }

    /// The glyphs of the key that runs `action` from the workspace, in one string.
    fn key_for(&self, action: &dyn gpui::Action, window: &Window) -> Option<SharedString> {
        let binding =
            window.highest_precedence_binding_for_action_in(action, &self.focus_handle)?;
        let first = binding.keystrokes().first()?;
        let glyphs: String = keystroke_glyphs(first)
            .iter()
            .map(ToString::to_string)
            .collect();
        Some(glyphs.into())
    }

    /// A window row's right side: "This window" on the project on screen here, else the way
    /// to it, with the window switching key when that key can only lead to it.
    fn render_window_state(
        &self,
        ix: usize,
        target: &OpenTarget,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        if self.is_this_window(target) {
            return div()
                .debug_selector(|| format!("zenith-switcher-this-window-{ix}"))
                .child(Badge::new("This window", Tone::Ok).icon(IconName::Check))
                .into_any_element();
        }
        let muted = row_muted(cx);
        let hint = if target.window.window_id() == self.window {
            "Switch to project"
        } else {
            "Switch to window"
        };
        // ActivateNextWindow cycles every window: it names a destination only with one other.
        let mut others = cx
            .windows()
            .into_iter()
            .filter(|handle| handle.window_id() != self.window);
        let only_other = others
            .next()
            .is_some_and(|other| other.window_id() == target.window.window_id())
            && others.next().is_none();
        let key = (only_other && target.on_screen)
            .then(|| self.key_for(&workspace::ActivateNextWindow, window))
            .flatten();
        h_flex()
            .debug_selector(|| format!("zenith-switcher-switch-{ix}"))
            .gap(px(8.))
            .child(
                Icon::from_path("icons/zenith_window.svg")
                    .size(IconSize::XSmall)
                    .color(muted),
            )
            .child(
                div()
                    .debug_selector(move || format!("zenith-switcher-hint-{ix}-{hint}"))
                    .child(
                        Label::new(hint)
                            .size(LabelSize::Custom(tokens::FS_SMALL))
                            .color(muted),
                    ),
            )
            .when_some(key, |this, key| {
                let name = key.clone();
                this.child(
                    div()
                        .debug_selector(move || format!("zenith-switcher-row-key-{name}"))
                        .child(KeyCap::new(key)),
                )
            })
            .into_any_element()
    }

    /// A recent row's right side: the framework badge and the branch, the branch dropped
    /// first when the row is narrow.
    fn render_recent_meta(
        &self,
        ix: usize,
        framework: Option<Framework>,
        branch: Option<String>,
        cx: &App,
    ) -> AnyElement {
        let width = f32::from(self.width);
        let badge_from = ROW_FIXED + NAME_MIN + BADGE_CELL;
        let framework = framework.filter(|_| width >= badge_from);
        let branch = branch.filter(|_| width >= badge_from + BRANCH_CELL);
        let muted = row_muted(cx);
        h_flex()
            .flex_none()
            .gap(px(8.))
            .children(framework.map(|framework| {
                div()
                    .debug_selector(|| format!("zenith-switcher-badge-{ix}"))
                    .child(Badge::new(framework.label(), Tone::Neutral))
            }))
            .children(branch.map(|branch| {
                h_flex()
                    .debug_selector(|| format!("zenith-switcher-branch-{ix}"))
                    .gap(px(8.))
                    .child(
                        Icon::new(IconName::GitBranch)
                            .size(IconSize::XSmall)
                            .color(muted),
                    )
                    .child(
                        div().max_w(px(BRANCH_LABEL_MAX)).child(
                            Label::new(branch)
                                .size(LabelSize::Custom(tokens::FS_SMALL))
                                .color(muted)
                                .single_line()
                                .truncate(),
                        ),
                    )
            }))
            .into_any_element()
    }

    /// Closes the popover, then runs `action` from the workspace's focus.
    fn dispatch(
        &self,
        action: Box<dyn gpui::Action>,
        window: &mut Window,
        cx: &mut Context<Picker<Self>>,
    ) {
        let focus = self.focus_handle.clone();
        cx.emit(DismissEvent);
        window.defer(cx, move |window, cx| {
            focus.focus(window, cx);
            window.dispatch_action(action, cx);
        });
    }
}

/// The one place a recent project is opened. Enter goes through the open-choice dialog (a
/// remembered choice or an empty window skips it); `new_window` is the secondary confirm
/// (cmd-enter): no dialog, new window.
pub fn open_recent_paths(
    workspace: &WeakEntity<Workspace>,
    paths: Vec<PathBuf>,
    new_window: bool,
    window: &mut Window,
    cx: &mut App,
) {
    workspace
        .update(cx, |workspace, cx| {
            if new_window {
                workspace
                    .open_workspace_for_paths(OpenMode::NewWindow, paths, window, cx)
                    .detach_and_log_err(cx);
            } else {
                zenith_welcome::open_choice::open_with_choice(paths, workspace, window, cx);
            }
        })
        .log_err();
}

/// Brings a project group forward. Like upstream, the group's last active workspace wins
/// over the first one with its key (a repo and its linked worktrees share a key), and the
/// work runs deferred, after the popover's own update. `new_window` (cmd-enter) moves a
/// local group to its own window when its window holds several.
fn activate(key: &ProjectGroupKey, target: &OpenTarget, new_window: bool, cx: &mut App) {
    let (key, target) = (key.clone(), target.clone());
    // `cx.defer`, not `window.defer`: that one runs inside an update of this very window.
    cx.defer(move |cx| {
        target
            .window
            .update(cx, |multi, window, cx| {
                if new_window && key.host().is_none() && multi.project_group_keys().len() >= 2 {
                    multi
                        .open_project_group_in_new_window(&key, window, cx)
                        .detach_and_log_err(cx);
                    return;
                }
                let workspace = multi.last_active_workspace_for_group(&key, cx).or_else(|| {
                    // Only a workspace the window still holds: activating re-inserts it.
                    let fallback = target.fallback.upgrade()?;
                    multi
                        .workspaces()
                        .any(|held| *held == fallback)
                        .then_some(fallback)
                });
                if let Some(workspace) = workspace {
                    multi.activate(workspace, None, window, cx);
                    window.activate_window();
                }
            })
            .log_err();
    });
}

/// A recent project on another machine, through upstream's remote open path: the open
/// mode and cmd-enter choose between this window and a new one, as for local projects.
fn open_remote_recent(
    workspace: &WeakEntity<Workspace>,
    mut connection: RemoteConnectionOptions,
    paths: Vec<PathBuf>,
    new_window: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let replace_window = (!new_window
        && matches!(zenith_welcome::open_mode(cx), OpenMode::Activate))
    .then(|| window.window_handle().downcast::<MultiWorkspace>())
    .flatten();
    workspace
        .update(cx, |workspace, cx| {
            let app_state = workspace.app_state().clone();
            let open_options = OpenOptions {
                requesting_window: replace_window,
                ..Default::default()
            };
            if let RemoteConnectionOptions::Ssh(connection) = &mut connection {
                RemoteSettings::get_global(cx).fill_connection_options_from_settings(connection);
            }
            cx.spawn_in(window, async move |_, cx| {
                open_remote_project(connection, paths, app_state, open_options, cx).await
            })
            .detach_and_prompt_err("Failed to open project", window, cx, |_, _, _| None);
        })
        .log_err();
}

impl PickerDelegate for SwitcherDelegate {
    type ListItem = AnyElement;

    fn name() -> &'static str {
        "zenith project switcher"
    }

    fn placeholder_text(&self, _window: &mut Window, _cx: &mut App) -> Arc<str> {
        "Filter projects".into()
    }

    fn match_count(&self) -> usize {
        self.shown.len()
    }

    fn selected_index(&self) -> usize {
        self.selected_index
    }

    fn set_selected_index(&mut self, ix: usize, _: &mut Window, _: &mut Context<Picker<Self>>) {
        self.selected_index = ix;
        self.preselect = false;
    }

    fn can_select(&self, ix: usize, _: &mut Window, _: &mut Context<Picker<Self>>) -> bool {
        self.shown
            .get(ix)
            .is_some_and(|&row| !matches!(self.rows[row], Entry::Header(_)))
    }

    fn update_matches(
        &mut self,
        query: String,
        _: &mut Window,
        _: &mut Context<Picker<Self>>,
    ) -> Task<()> {
        self.rebuild(&query);
        Task::ready(())
    }

    fn no_matches_text(&self, _: &mut Window, _: &mut App) -> Option<SharedString> {
        Some("No matching projects".into())
    }

    fn confirm(&mut self, secondary: bool, window: &mut Window, cx: &mut Context<Picker<Self>>) {
        let Some(entry) = self
            .shown
            .get(self.selected_index)
            .map(|&ix| &self.rows[ix])
        else {
            return;
        };
        match entry {
            Entry::Header(_) => {}
            Entry::OpenProject(key, target) => {
                activate(key, target, secondary, cx);
                cx.emit(DismissEvent);
            }
            Entry::Recent(project) => {
                let paths = project.paths.paths().to_vec();
                match &project.location {
                    SerializedWorkspaceLocation::Local => {
                        open_recent_paths(&self.workspace, paths, secondary, window, cx)
                    }
                    SerializedWorkspaceLocation::Remote(connection) => open_remote_recent(
                        &self.workspace,
                        connection.clone(),
                        paths,
                        secondary,
                        window,
                        cx,
                    ),
                }
                cx.emit(DismissEvent);
            }
        }
    }

    fn dismissed(&mut self, _: &mut Window, cx: &mut Context<Picker<Self>>) {
        cx.emit(DismissEvent);
    }

    /// The picker closes itself when the filter loses focus. A footer button holding it is
    /// still inside the popup.
    fn has_another_open_menu(&self, window: &Window, cx: &App) -> bool {
        self.root.contains_focused(window, cx)
    }

    fn render_editor(
        &self,
        editor: &Arc<dyn ErasedEditor>,
        window: &mut Window,
        cx: &mut Context<Picker<Self>>,
    ) -> Option<Div> {
        let colors = cx.theme().colors();
        let handle = editor.focus_handle(cx).tab_index(0).tab_stop(true);
        let focused = handle.is_focused(window);
        let key = self.key_for(&ToggleProjectSwitcher, window);
        Some(
            div()
                .debug_selector(|| "zenith-switcher-top".into())
                .pt(px(12.))
                .px(px(10.))
                // The list adds 4 px of its own below.
                .pb(px(2.))
                .child(
                    h_flex()
                        .id("zenith-switcher-field")
                        .debug_selector(|| "zenith-switcher-field".into())
                        .role(Role::Group)
                        .aria_label("Filter projects")
                        .track_focus(&handle)
                        .h(rems(FIELD_HEIGHT / 16.))
                        .px(px(10.))
                        .gap(px(8.))
                        .rounded(tokens::R_CTL)
                        .bg(tokens::bg_field(cx))
                        .border_1()
                        .border_color(colors.border_variant)
                        .when(focused, |field| {
                            field.border_color(colors.border_focused).shadow(vec![
                                BoxShadow::new(px(0.), px(0.), tokens::rgba(tokens::FOCUS_HALO))
                                    .spread_radius(px(2.)),
                            ])
                        })
                        .child(
                            Icon::new(IconName::MagnifyingGlass)
                                .size(IconSize::Small)
                                .color(Color::Muted),
                        )
                        .child(div().flex_1().min_w_0().child(editor.render(window, cx)))
                        .children(key.map(|key| {
                            let name = key.clone();
                            div()
                                .flex_none()
                                .debug_selector(move || {
                                    format!("zenith-switcher-filter-key-{name}")
                                })
                                .child(KeyCap::new(key))
                        })),
                ),
        )
    }

    fn render_footer(&self, _: &mut Window, cx: &mut Context<Picker<Self>>) -> Option<AnyElement> {
        let button = |id: &'static str, button: ZButton| {
            div().debug_selector(|| id.into()).child(button.large())
        };
        Some(
            h_flex()
                .flex_wrap()
                // Deeper than the picker's context, where Tab steps the list instead.
                .key_context(DIALOG_CONTEXT)
                // cmd-enter would reach the picker and open the highlighted row: it presses
                // the focused button.
                .on_action(|_: &menu::SecondaryConfirm, window, cx| {
                    window.dispatch_action(menu::Confirm.boxed_clone(), cx)
                })
                // The list adds 4 px of its own above.
                .mt(px(2.))
                .px(px(14.))
                .py(px(8.))
                .gap(px(10.))
                .border_t_1()
                .border_color(cx.theme().colors().border_variant)
                .child(button(
                    "zenith-switcher-open",
                    ZButton::secondary("zenith-switcher-open-button", "Open…")
                        .icon(IconName::FolderOpen)
                        .on_click(cx.listener(|picker, _, window, cx| {
                            let open = workspace::Open {
                                create_new_window: None,
                            };
                            picker.delegate.dispatch(open.boxed_clone(), window, cx)
                        })),
                ))
                .child(button(
                    "zenith-switcher-new-window",
                    ZButton::secondary("zenith-switcher-new-window-button", "New Window")
                        .icon_path("icons/zenith_window.svg")
                        .on_click(cx.listener(|picker, _, window, cx| {
                            let action = workspace::NewWindow.boxed_clone();
                            picker.delegate.dispatch(action, window, cx)
                        })),
                ))
                .child(button(
                    "zenith-switcher-clone",
                    ZButton::secondary("zenith-switcher-clone-button", "Clone…")
                        .icon(IconName::GitBranchPlus)
                        .on_click(cx.listener(|picker, _, window, cx| {
                            picker
                                .delegate
                                .dispatch(git::Clone.boxed_clone(), window, cx)
                        })),
                ))
                .child(
                    div().ml_auto().child(
                        Label::new("↑↓ ↵ ⌘↵")
                            .size(LabelSize::Custom(tokens::FS_SMALL))
                            .color(Color::Muted),
                    ),
                )
                .into_any_element(),
        )
    }

    fn render_match(
        &self,
        ix: usize,
        selected: bool,
        window: &mut Window,
        cx: &mut Context<Picker<Self>>,
    ) -> Option<Self::ListItem> {
        let entry = &self.rows[*self.shown.get(ix)?];
        // Ids follow the row, not its position, so they hold when the list loads.
        let row_id = ElementId::from(format!("zenith-switcher-row-{:x}", entry.id()));
        if let Entry::Header(title) = entry {
            return Some(
                div()
                    .id(row_id)
                    .debug_selector(|| format!("zenith-switcher-header-{ix}"))
                    .role(Role::Heading)
                    .aria_label(*title)
                    .h(rems(HEADER_HEIGHT / 16.))
                    .px(px(14.))
                    .pt(px(8.))
                    .text_size(tokens::FS_CAPS)
                    .line_height(rems(13. / 16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().colors().text_muted)
                    .child(title.to_uppercase())
                    .into_any_element(),
            );
        }
        let row = self.row(entry)?;
        let colors = cx.theme().colors();
        let avatar = div().flex_none().size(rems(24. / 16.));
        let avatar = match row.badge {
            Some((letters, fill)) => avatar
                .debug_selector(|| format!("zenith-switcher-avatar-{ix}"))
                .rounded(tokens::R_CTL)
                .bg(fill)
                .flex()
                .items_center()
                .justify_center()
                .child(
                    Label::new(letters)
                        .size(LabelSize::Custom(tokens::FS_CAPS))
                        .weight(FontWeight::BOLD)
                        .color(Color::Custom(tokens::rgb(tokens::ON_PRIMARY))),
                ),
            // No letters, no badge; the space keeps the names aligned.
            None => avatar,
        };
        let path = (matches!(entry, Entry::Recent(_)) || self.shares_names(&row.names))
            .then_some(row.path);
        let meta = match entry {
            Entry::OpenProject(_, target) => self.render_window_state(ix, target, window, cx),
            _ => self.render_recent_meta(ix, row.framework, row.branch, cx),
        };
        Some(
            h_flex()
                .id(row_id)
                .debug_selector(|| format!("zenith-switcher-row-{ix}"))
                .role(Role::ListItem)
                .aria_label(row.label)
                .aria_selected(selected)
                // Until gpui exposes the active descendant this has no effect.
                .when(selected, |this| this.aria_active_descendant())
                .h(rems(ROW_HEIGHT / 16.))
                .mx(px(4.))
                .px(px(14.))
                .gap(px(10.))
                .rounded(tokens::R_CTL)
                .when(selected, |this| this.bg(colors.element_selected))
                .when(!selected, |this| {
                    this.hover(|style| style.bg(colors.element_hover))
                })
                .child(avatar)
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            Label::new(row.names)
                                .size(LabelSize::Custom(tokens::FS_BASE))
                                .weight(FontWeight::SEMIBOLD)
                                .single_line()
                                .truncate(),
                        )
                        .children(path.map(|path| {
                            let name = path.clone();
                            div()
                                .debug_selector(move || format!("zenith-switcher-path-{ix}-{name}"))
                                .child(
                                    Label::new(path)
                                        .size(LabelSize::Custom(tokens::FS_SMALL))
                                        .color(row_muted(cx))
                                        .buffer_font(cx)
                                        .single_line()
                                        .truncate(),
                                )
                        })),
                )
                .child(meta)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fs::FakeFs;
    use gpui::{TestAppContext, VisualTestContext, size};
    use project::Project;
    use settings::{SettingsStore, ZenithOpenProjectWindow};
    use std::{cell::RefCell, path::Path, rc::Rc};
    use ui::{PopoverMenu, PopoverMenuHandle};
    use workspace::ModalView;
    use zenith_welcome::open_choice::OpenProjectDialog;

    /// Hosts the switcher in the workspace's modal layer: focus and key dispatch as in a window.
    struct TestModal(
        Entity<ProjectSwitcher>,
        // Held so the forwarded DismissEvent keeps flowing.
        #[allow(dead_code)] Subscription,
    );

    impl ModalView for TestModal {}
    impl EventEmitter<DismissEvent> for TestModal {}
    impl Focusable for TestModal {
        fn focus_handle(&self, cx: &App) -> FocusHandle {
            self.0.focus_handle(cx)
        }
    }
    impl Render for TestModal {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.0.clone()
        }
    }

    fn init_test(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let store = SettingsStore::test(cx);
            cx.set_global(store);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
            zenith_welcome::open_choice::init(cx);
            init(cx);
        });
    }

    fn recent(path: &str) -> RecentWorkspace {
        RecentWorkspace {
            workspace_id: workspace::WorkspaceId::from_i64(1),
            location: SerializedWorkspaceLocation::Local,
            paths: workspace::PathList::new(&[path]),
            identity_paths: workspace::PathList::new(&[path]),
            path_style: None,
            timestamp: chrono::Utc::now(),
        }
    }

    /// A workspace on `/code/app`, with the switcher open in its modal layer.
    async fn open_switcher(
        fs: Arc<FakeFs>,
        cx: &mut TestAppContext,
    ) -> (Entity<Workspace>, &mut VisualTestContext) {
        open_switcher_on(fs, &["/code/app"], cx).await
    }

    async fn open_switcher_on<'a>(
        fs: Arc<FakeFs>,
        roots: &[&str],
        cx: &'a mut TestAppContext,
    ) -> (Entity<Workspace>, &'a mut VisualTestContext) {
        let roots: Vec<&Path> = roots.iter().map(Path::new).collect();
        let project = Project::test(fs, roots, cx).await;
        let (multi, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi.read_with(cx, |multi, _| multi.workspace().clone());
        show(&workspace, cx);
        (workspace, cx)
    }

    /// Built outside a workspace update, as the popover is: it reads the workspace.
    fn build(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<ProjectSwitcher> {
        let (focus, weak) = workspace.read_with(cx, |w, cx| (w.focus_handle(cx), w.weak_handle()));
        cx.update(|window, cx| project_switcher(weak, vec![], None, focus, window, cx))
    }

    fn show(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
        let switcher = build(workspace, cx);
        host(workspace, switcher, cx);
    }

    /// The switcher before the database has answered: its load is dropped, so the test
    /// lands the recent list itself.
    fn show_before_recents(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
        let switcher = build(workspace, cx);
        switcher.update(cx, |switcher, _| switcher._tasks.clear());
        host(workspace, switcher, cx);
    }

    fn host(
        workspace: &Entity<Workspace>,
        switcher: Entity<ProjectSwitcher>,
        cx: &mut VisualTestContext,
    ) {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.toggle_modal(window, cx, |_, cx| {
                let forward = cx.subscribe(&switcher, |_, _, _: &DismissEvent, cx| {
                    cx.emit(DismissEvent)
                });
                TestModal(switcher, forward)
            });
        });
        cx.run_until_parked();
    }

    fn switcher(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
    ) -> Entity<ProjectSwitcher> {
        workspace.read_with(cx, |workspace, cx| {
            workspace
                .active_modal::<TestModal>(cx)
                .expect("switcher open")
                .read(cx)
                .0
                .clone()
        })
    }

    fn picker(
        workspace: &Entity<Workspace>,
        cx: &mut VisualTestContext,
    ) -> Entity<Picker<SwitcherDelegate>> {
        switcher(workspace, cx).read_with(cx, |switcher, _| match &switcher.body {
            Body::Zenith(picker) => picker.clone(),
            Body::Upstream(_) => panic!("upstream body"),
        })
    }

    fn set_recent(workspace: &Entity<Workspace>, paths: &[&str], cx: &mut VisualTestContext) {
        let recent = paths.iter().map(|path| recent(path)).collect();
        switcher(workspace, cx).update_in(cx, |switcher, window, cx| {
            switcher.set_recent(recent, window, cx)
        });
    }

    fn selected(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> usize {
        picker(workspace, cx).read_with(cx, |picker, _| picker.delegate.selected_index())
    }

    /// Labels of the rows, headers as `# title`.
    fn rows(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<String> {
        picker(workspace, cx).read_with(cx, |picker, _| {
            let delegate = &picker.delegate;
            delegate
                .shown
                .iter()
                .map(|&ix| match &delegate.rows[ix] {
                    Entry::Header(title) => format!("# {title}"),
                    entry => delegate
                        .row(entry)
                        .map_or_else(|| "action row".into(), |row| row.label),
                })
                .collect()
        })
    }

    fn actions_seen(cx: &mut VisualTestContext) -> Rc<RefCell<Vec<&'static str>>> {
        let seen = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, cx| {
            let log = seen.clone();
            cx.on_action(move |_: &workspace::Open, _| log.borrow_mut().push("workspace::Open"));
            let log = seen.clone();
            cx.on_action(move |_: &workspace::NewWindow, _| {
                log.borrow_mut().push("workspace::NewWindow")
            });
            let log = seen.clone();
            cx.on_action(move |_: &git::Clone, _| log.borrow_mut().push("git::Clone"));
            let log = seen.clone();
            cx.on_action(move |_: &zed_actions::OpenRemote, _| {
                log.borrow_mut().push("projects::OpenRemote")
            });
            let log = seen.clone();
            cx.on_action(move |_: &zed_actions::OpenRecent, _| {
                log.borrow_mut().push("projects::OpenRecent")
            });
        });
        seen
    }

    fn project_open(root: &str, cx: &mut VisualTestContext) -> bool {
        cx.cx.update(|cx| {
            cx.windows()
                .into_iter()
                .filter_map(|window| window.downcast::<MultiWorkspace>())
                .any(|window| {
                    window.read(cx).is_ok_and(|multi| {
                        multi.workspaces().any(|workspace| {
                            workspace
                                .read(cx)
                                .project()
                                .read(cx)
                                .visible_worktrees(cx)
                                .any(|tree| tree.read(cx).abs_path().as_ref() == Path::new(root))
                        })
                    })
                })
        })
    }

    #[gpui::test]
    async fn test_arrows_skip_headers(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        set_recent(&workspace, &["/code/b", "/code/c"], cx);
        cx.run_until_parked();
        assert_eq!(
            rows(&workspace, cx),
            [
                "# Windows",
                "app, /code/app, this window",
                "# Recent projects",
                "b, /code/b",
                "c, /code/c",
            ]
        );
        assert_eq!(selected(&workspace, cx), 1);
        for expected in [3, 4, 1] {
            cx.dispatch_action(menu::SelectNext);
            assert_eq!(selected(&workspace, cx), expected);
        }
        cx.dispatch_action(menu::SelectPrevious);
        assert_eq!(selected(&workspace, cx), 4);
        for expected in [3, 1] {
            cx.dispatch_action(menu::SelectPrevious);
            assert_eq!(selected(&workspace, cx), expected);
        }
    }

    #[gpui::test]
    async fn test_footer_open_and_clone_from_the_keyboard(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        bind_keymaps(cx);
        let seen = actions_seen(cx);
        cx.simulate_keystrokes("tab enter");
        cx.run_until_parked();
        assert_eq!(*seen.borrow(), ["workspace::Open"]);
        // The popover closed itself.
        assert!(!is_open(&workspace, cx));

        show(&workspace, cx);
        // Shift-Tab from the filter wraps to the last button.
        cx.simulate_keystrokes("shift-tab enter");
        cx.run_until_parked();
        assert_eq!(*seen.borrow(), ["workspace::Open", "git::Clone"]);
    }

    #[gpui::test]
    async fn test_recent_row_shows_branch_and_cached_branch_at_once(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = FakeFs::new(cx.executor());
        fs.insert_tree(
            "/code",
            serde_json::json!({
                "app": {},
                "b": { ".git": { "HEAD": "ref: refs/heads/master\n" } },
                "c": {},
            }),
        )
        .await;
        cx.update(|cx| {
            cx.set_global(DetectCache(
                [(
                    PathBuf::from("/code/c"),
                    ProjectInfo {
                        framework: None,
                        branch: Some("cached".into()),
                    },
                )]
                .into_iter()
                .collect(),
            ))
        });
        let (workspace, cx) = open_switcher(fs, cx).await;
        // The switcher was built after the cache was set: cached branch before any read.
        set_recent(&workspace, &["/code/b", "/code/c"], cx);
        let before = rows(&workspace, cx);
        assert_eq!(before[3], "b, /code/b");
        assert_eq!(before[4], "c, /code/c, branch cached");
        cx.run_until_parked();
        let after = rows(&workspace, cx);
        assert_eq!(after[3], "b, /code/b, branch master");
        // Detection replaced the cached entry with what is on disk.
        assert_eq!(after[4], "c, /code/c");
    }

    #[gpui::test]
    async fn test_setting_off_builds_the_upstream_body(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        assert!(matches!(
            switcher(&workspace, cx).read_with(cx, |s, _| matches!(s.body, Body::Zenith(_))),
            true
        ));
        cx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store
                    .set_user_settings(r#"{"zenith": {"title_bar": {"enabled": false}}}"#, cx)
                    .result()
                    .expect("valid settings");
            });
        });
        let upstream =
            build(&workspace, cx).read_with(cx, |s, _| matches!(s.body, Body::Upstream(_)));
        assert!(upstream);
    }

    fn remember(window: ZenithOpenProjectWindow, cx: &mut VisualTestContext) {
        cx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content
                        .zenith
                        .get_or_insert_default()
                        .open_project
                        .get_or_insert_default()
                        .window = Some(window);
                });
            })
        });
    }

    fn dialog_open(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
        workspace.read_with(cx, |workspace, cx| {
            workspace.active_modal::<OpenProjectDialog>(cx).is_some()
        })
    }

    /// Selects the recent row "b" (found by label, as the empty window has no group rows).
    fn confirm_recent_b(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
        let index = rows(workspace, cx)
            .iter()
            .position(|row| row == "b, /code/b")
            .expect("recent row b");
        // `rows` lists `shown` entries; `selected_index` counts them the same way.
        select_row(workspace, index, cx);
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
    }

    async fn fs_with_projects(cx: &mut TestAppContext) -> Arc<FakeFs> {
        let fs = FakeFs::new(cx.executor());
        fs.insert_tree("/code", serde_json::json!({ "app": {}, "b": {}, "c": {} }))
            .await;
        // The open-choice path reads it.
        cx.update(|cx| <dyn fs::Fs>::set_global(fs.clone(), cx));
        fs
    }

    #[gpui::test]
    async fn test_recent_row_asks_where_to_open(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = fs_with_projects(cx).await;
        let (workspace, cx) = open_switcher(fs, cx).await;
        set_recent(&workspace, &["/code/b", "/code/c"], cx);
        cx.run_until_parked();
        let before = windows(cx);
        confirm_recent_b(&workspace, cx);
        assert!(dialog_open(&workspace, cx));
        assert!(!project_open("/code/b", cx));
        assert_eq!(windows(cx), before);
    }

    #[gpui::test]
    async fn test_recent_row_remembered_this_window_opens_the_project(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = fs_with_projects(cx).await;
        let (workspace, cx) = open_switcher(fs, cx).await;
        remember(ZenithOpenProjectWindow::ThisWindow, cx);
        set_recent(&workspace, &["/code/b", "/code/c"], cx);
        cx.run_until_parked();
        assert!(!project_open("/code/b", cx));
        confirm_recent_b(&workspace, cx);
        assert!(!dialog_open(&workspace, cx));
        assert!(project_open("/code/b", cx));
        assert!(!project_open("/code/c", cx));
    }

    #[gpui::test]
    async fn test_recent_row_remembered_attach_adds_worktree(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = fs_with_projects(cx).await;
        let (workspace, cx) = open_switcher(fs, cx).await;
        remember(ZenithOpenProjectWindow::Attach, cx);
        set_recent(&workspace, &["/code/b", "/code/c"], cx);
        cx.run_until_parked();
        let before = windows(cx);
        confirm_recent_b(&workspace, cx);
        let roots = workspace.read_with(cx, |workspace, cx| {
            workspace
                .project()
                .read(cx)
                .visible_worktrees(cx)
                .map(|tree| tree.read(cx).abs_path().to_path_buf())
                .collect::<Vec<_>>()
        });
        assert_eq!(
            roots,
            [PathBuf::from("/code/app"), PathBuf::from("/code/b")]
        );
        assert_eq!(windows(cx), before);
        assert!(!dialog_open(&workspace, cx));
    }

    #[gpui::test]
    async fn test_recent_row_in_an_empty_window_opens_without_asking(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = fs_with_projects(cx).await;
        let (workspace, cx) = open_switcher_on(fs, &[], cx).await;
        set_recent(&workspace, &["/code/b", "/code/c"], cx);
        cx.run_until_parked();
        confirm_recent_b(&workspace, cx);
        assert!(!dialog_open(&workspace, cx));
        assert!(project_open("/code/b", cx));
    }

    #[gpui::test]
    async fn test_search_drops_action_rows_and_empty_sections(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        set_recent(&workspace, &["/code/bravo", "/code/charlie"], cx);
        cx.run_until_parked();
        picker(&workspace, cx).update_in(cx, |picker, window, cx| {
            picker.set_query("char", window, cx)
        });
        cx.run_until_parked();
        assert_eq!(
            rows(&workspace, cx),
            ["# Recent projects", "charlie, /code/charlie"]
        );
        assert_eq!(selected(&workspace, cx), 1);
    }

    fn windows(cx: &mut VisualTestContext) -> usize {
        cx.cx.update(|cx| cx.windows().len())
    }

    fn multi(cx: &mut VisualTestContext) -> Entity<MultiWorkspace> {
        cx.update(|window, _| {
            window
                .root::<MultiWorkspace>()
                .flatten()
                .expect("multi workspace")
        })
    }

    fn close(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.hide_modal(window, cx);
        });
    }

    /// Arrows down (headers are skipped) until row `index` is selected.
    fn select_row(workspace: &Entity<Workspace>, index: usize, cx: &mut VisualTestContext) {
        for _ in 0..12 {
            if selected(workspace, cx) == index {
                return;
            }
            cx.dispatch_action(menu::SelectNext);
        }
        panic!("row {index} not reached");
    }

    #[gpui::test]
    async fn test_group_row_keeps_the_last_active_workspace(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = FakeFs::new(cx.executor());
        let second_project = Project::test(fs.clone(), [Path::new("/code/app")], cx).await;
        let (first, cx) = open_switcher(fs, cx).await;
        close(&first, cx);
        let multi = multi(cx);
        // A repo and a linked worktree share a project group key: two workspaces, one row.
        let second = multi.update_in(cx, |multi, window, cx| {
            multi.test_add_workspace(second_project, window, cx)
        });
        assert!(multi.read_with(cx, |multi, _| multi.workspace() == &second));
        assert!(multi.read_with(cx, |multi, _| multi.workspaces().count() == 2));
        show(&second, cx);
        assert_eq!(
            rows(&second, cx)[..2],
            ["# Windows", "app, /code/app, this window"]
        );
        select_row(&second, 1, cx);
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        assert!(multi.read_with(cx, |multi, _| multi.workspace() == &second));
    }

    #[gpui::test]
    async fn test_cmd_enter_on_a_group_moves_it_to_its_own_window(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = FakeFs::new(cx.executor());
        fs.insert_tree("/code", serde_json::json!({ "app": {}, "other": {} }))
            .await;
        let other = Project::test(fs.clone(), [Path::new("/code/other")], cx).await;
        let (first, cx) = open_switcher(fs, cx).await;
        close(&first, cx);
        let second = multi(cx).update_in(cx, |multi, window, cx| {
            multi.test_add_workspace(other, window, cx)
        });
        show(&second, cx);
        let before = windows(cx);
        select_row(&second, 1, cx);
        cx.dispatch_action(menu::SecondaryConfirm);
        cx.run_until_parked();
        assert_eq!(windows(cx), before + 1);
    }

    #[gpui::test]
    async fn test_cmd_enter_on_a_recent_row_opens_a_new_window(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = FakeFs::new(cx.executor());
        fs.insert_tree("/code", serde_json::json!({ "app": {}, "b": {} }))
            .await;
        let (workspace, cx) = open_switcher(fs, cx).await;
        set_recent(&workspace, &["/code/b"], cx);
        cx.run_until_parked();
        let before = windows(cx);
        select_row(&workspace, 3, cx);
        cx.dispatch_action(menu::SecondaryConfirm);
        cx.run_until_parked();
        assert_eq!(windows(cx), before + 1);
        assert!(project_open("/code/b", cx));
    }

    #[gpui::test]
    async fn test_popup_holds_only_the_board_rows(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        let seen = actions_seen(cx);
        // Open Remote and More live in the File menu only.
        assert_eq!(
            rows(&workspace, cx),
            ["# Windows", "app, /code/app, this window"]
        );
        // The last selectable row is a project: Enter on it opens no dialog.
        cx.dispatch_action(menu::SelectPrevious);
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        assert_eq!(*seen.borrow(), Vec::<&str>::new());
    }

    #[gpui::test]
    async fn test_escape_closes_and_returns_focus(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        let switcher_focus = switcher(&workspace, cx).read_with(cx, |s, cx| s.focus_handle(cx));
        cx.update(|window, cx| assert!(switcher_focus.contains_focused(window, cx)));
        cx.dispatch_action(menu::Cancel);
        cx.run_until_parked();
        assert!(workspace.read_with(cx, |w, cx| w.active_modal::<TestModal>(cx).is_none()));
        // Focus left the switcher, back inside the workspace.
        let workspace_focus = workspace.read_with(cx, |w, cx| w.focus_handle(cx));
        cx.update(|window, cx| {
            assert!(!switcher_focus.contains_focused(window, cx));
            assert!(workspace_focus.contains_focused(window, cx));
        });
    }

    #[gpui::test]
    async fn test_selection_survives_the_recent_list_landing(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        set_recent(&workspace, &["/code/b", "/code/c"], cx);
        cx.run_until_parked();
        // The user moved to the last row before the list changed under them.
        cx.dispatch_action(menu::SelectPrevious);
        assert_eq!(selected(&workspace, cx), 4);
        set_recent(&workspace, &["/code/d", "/code/b", "/code/c"], cx);
        cx.run_until_parked();
        assert_eq!(selected(&workspace, cx), 5);
        assert_eq!(rows(&workspace, cx)[5], "c, /code/c");
    }

    #[gpui::test]
    async fn test_remote_recent_row_opens_without_the_recent_modal(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        let mut remote = recent("/srv/site");
        remote.location = SerializedWorkspaceLocation::Remote(RemoteConnectionOptions::Mock(
            remote::MockConnectionOptions { id: 7 },
        ));
        switcher(&workspace, cx).update_in(cx, |switcher, window, cx| {
            switcher.set_recent(vec![remote], window, cx)
        });
        cx.run_until_parked();
        let seen = actions_seen(cx);
        select_row(&workspace, 3, cx);
        cx.dispatch_action(menu::Confirm);
        cx.run_until_parked();
        // Upstream's remote open path ran; the Recent Projects modal was not asked for.
        assert_eq!(*seen.borrow(), Vec::<&str>::new());
        assert!(workspace.read_with(cx, |w, cx| w.active_modal::<TestModal>(cx).is_none()));
    }

    #[gpui::test]
    async fn test_toggle_action_opens_and_closes_the_switcher(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = FakeFs::new(cx.executor());
        let project = Project::test(fs, [Path::new("/code/app")], cx).await;
        let (multi, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi.read_with(cx, |multi, _| multi.workspace().clone());
        let open = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, cx| w.active_modal::<ProjectSwitcher>(cx).is_some())
        };
        assert!(!open(cx));
        cx.dispatch_action(ToggleProjectSwitcher);
        cx.run_until_parked();
        assert!(open(cx));
        cx.dispatch_action(ToggleProjectSwitcher);
        cx.run_until_parked();
        assert!(!open(cx));
    }

    fn is_open(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
        workspace.read_with(cx, |w, cx| w.active_modal::<TestModal>(cx).is_some())
    }

    /// The shipped keymaps, so keys and key caps are the real ones.
    fn bind_keymaps(cx: &mut VisualTestContext) {
        cx.update(|_, cx| {
            for path in ["keymaps/default-macos.json", "keymaps/zenith.json"] {
                let bindings = settings::KeymapFile::load_asset_allow_partial_failure(path, cx)
                    .expect("keymap");
                cx.bind_keys(bindings);
            }
        });
        cx.run_until_parked();
    }

    /// Reopens the switcher in a window of this size, at a 16 px UI font.
    fn show_at(workspace: &Entity<Workspace>, width: f32, height: f32, cx: &mut VisualTestContext) {
        show_at_font(workspace, 16, width, height, cx)
    }

    fn show_at_font(
        workspace: &Entity<Workspace>,
        font: u32,
        width: f32,
        height: f32,
        cx: &mut VisualTestContext,
    ) {
        close(workspace, cx);
        cx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store
                    .set_user_settings(&format!(r#"{{"ui_font_size": {font}}}"#), cx)
                    .result()
                    .expect("valid settings");
            });
        });
        cx.simulate_resize(size(px(width), px(height)));
        cx.run_until_parked();
        show(workspace, cx);
    }

    fn bounds(selector: &'static str, cx: &mut VisualTestContext) -> gpui::Bounds<Pixels> {
        cx.debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} is not drawn"))
    }

    fn has(selector: &'static str, cx: &mut VisualTestContext) -> bool {
        cx.debug_bounds(selector).is_some()
    }

    async fn laravel_fs(cx: &mut TestAppContext) -> Arc<FakeFs> {
        let fs = FakeFs::new(cx.executor());
        fs.insert_tree(
            "/code",
            serde_json::json!({
                "app": {},
                "crm": {
                    "artisan": "",
                    ".git": { "HEAD": "ref: refs/heads/feat/invoices\n" },
                },
            }),
        )
        .await;
        fs
    }

    #[gpui::test]
    async fn test_board_sizes_at_1000_by_700(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        bind_keymaps(cx);
        show_at(&workspace, 1000., 700., cx);
        assert_eq!(bounds("zenith-switcher-top", cx).size.width, px(640.));
        let field = bounds("zenith-switcher-field", cx);
        assert_eq!(field.size.height, px(30.));
        assert_eq!(field.size.width, px(620.));
        assert_eq!(bounds("zenith-switcher-header-0", cx).size.height, px(25.));
        assert_eq!(bounds("zenith-switcher-row-1", cx).size.height, px(44.));
        assert_eq!(bounds("zenith-switcher-row-1", cx).size.width, px(632.));
        assert_eq!(
            bounds("zenith-switcher-avatar-1", cx).size,
            size(px(24.), px(24.))
        );
        assert_eq!(bounds("zenith-switcher-open", cx).size.height, px(32.));
        assert!(has("zenith-switcher-filter-key-⌥⇧⌘K", cx));
    }

    #[gpui::test]
    async fn test_rows_for_one_window_and_two_recents(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        set_recent(&workspace, &["/code/b", "/code/c"], cx);
        cx.run_until_parked();
        assert_eq!(
            rows(&workspace, cx),
            [
                "# Windows",
                "app, /code/app, this window",
                "# Recent projects",
                "b, /code/b",
                "c, /code/c",
            ]
        );
    }

    #[gpui::test]
    async fn test_laravel_recent_row_shows_framework_and_branch_on_one_row(
        cx: &mut TestAppContext,
    ) {
        init_test(cx);
        let fs = laravel_fs(cx).await;
        let (workspace, cx) = open_switcher(fs, cx).await;
        show_at(&workspace, 1000., 700., cx);
        set_recent(&workspace, &["/code/crm"], cx);
        cx.run_until_parked();
        assert_eq!(
            rows(&workspace, cx)[3],
            "crm, /code/crm, Laravel, branch feat/invoices"
        );
        let row = bounds("zenith-switcher-row-3", cx);
        assert_eq!(row.size.height, px(44.));
        let badge = bounds("zenith-switcher-badge-3", cx);
        let branch = bounds("zenith-switcher-branch-3", cx);
        assert_eq!(badge.size.height, px(18.));
        assert!(row.contains(&badge.center()));
        assert!(row.contains(&branch.center()));
        assert!(badge.right() < branch.left());
        assert!((badge.center().y - branch.center().y).abs() <= px(1.));
        // A window row has neither.
        assert!(!has("zenith-switcher-badge-1", cx));
    }

    #[gpui::test]
    async fn test_narrow_popup_drops_the_branch_before_the_badge(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = laravel_fs(cx).await;
        let (workspace, cx) = open_switcher(fs, cx).await;
        show_at(&workspace, 440., 700., cx);
        set_recent(&workspace, &["/code/crm"], cx);
        cx.run_until_parked();
        assert_eq!(bounds("zenith-switcher-top", cx).size.width, px(408.));
        assert!(has("zenith-switcher-badge-3", cx));
        assert!(!has("zenith-switcher-branch-3", cx));
        show_at(&workspace, 360., 700., cx);
        set_recent(&workspace, &["/code/crm"], cx);
        cx.run_until_parked();
        assert!(!has("zenith-switcher-badge-3", cx));
        assert!(!has("zenith-switcher-branch-3", cx));
    }

    #[gpui::test]
    async fn test_only_the_project_on_screen_says_this_window(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = FakeFs::new(cx.executor());
        fs.insert_tree("/code", serde_json::json!({ "app": {}, "other": {} }))
            .await;
        let other = Project::test(fs.clone(), [Path::new("/code/other")], cx).await;
        let (first, cx) = open_switcher(fs, cx).await;
        close(&first, cx);
        let second = multi(cx).update_in(cx, |multi, window, cx| {
            multi.test_add_workspace(other, window, cx)
        });
        show(&second, cx);
        assert_eq!(
            rows(&second, cx),
            [
                "# Windows",
                "app, /code/app",
                "other, /code/other, this window",
            ]
        );
        assert!(!has("zenith-switcher-this-window-1", cx));
        assert!(has("zenith-switcher-switch-1", cx));
        assert!(has("zenith-switcher-this-window-2", cx));
        assert!(!has("zenith-switcher-switch-2", cx));
    }

    #[gpui::test]
    async fn test_footer_buttons_dispatch_open_new_window_and_clone(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        let seen = actions_seen(cx);
        for selector in [
            "zenith-switcher-open",
            "zenith-switcher-new-window",
            "zenith-switcher-clone",
        ] {
            if !is_open(&workspace, cx) {
                show(&workspace, cx);
            }
            let button = bounds(selector, cx);
            cx.simulate_click(button.center(), Default::default());
            cx.run_until_parked();
            assert!(!is_open(&workspace, cx), "{selector}");
        }
        assert_eq!(
            *seen.borrow(),
            ["workspace::Open", "workspace::NewWindow", "git::Clone"]
        );
    }

    #[gpui::test]
    async fn test_tab_keeps_the_popup_open_and_escape_closes_it(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        bind_keymaps(cx);
        let filter = picker(&workspace, cx).read_with(cx, |picker, cx| picker.focus_handle(cx));
        let switcher_focus = switcher(&workspace, cx).read_with(cx, |s, cx| s.focus_handle(cx));
        cx.update(|window, _| assert!(filter.is_focused(window)));
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
        assert!(is_open(&workspace, cx));
        cx.update(|window, cx| {
            assert!(!filter.is_focused(window));
            assert!(switcher_focus.contains_focused(window, cx));
        });
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!is_open(&workspace, cx));
        let workspace_focus = workspace.read_with(cx, |w, cx| w.focus_handle(cx));
        cx.update(|window, cx| assert!(workspace_focus.contains_focused(window, cx)));
    }

    #[gpui::test]
    async fn test_popup_fits_a_600px_window(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        show_at(&workspace, 600., 700., cx);
        assert_eq!(bounds("zenith-switcher-top", cx).size.width, px(568.));
        let popup = bounds("zenith-switcher", cx);
        assert!(popup.left() >= px(0.), "{popup:?}");
        assert!(popup.right() <= px(600.), "{popup:?}");
    }

    #[gpui::test]
    async fn test_switch_key_shows_only_with_one_other_window(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = FakeFs::new(cx.executor());
        fs.insert_tree("/code", serde_json::json!({ "app": {}, "b": {}, "c": {} }))
            .await;
        let b = Project::test(fs.clone(), [Path::new("/code/b")], cx).await;
        let c = Project::test(fs.clone(), [Path::new("/code/c")], cx).await;
        let (workspace, cx) = open_switcher(fs, cx).await;
        bind_keymaps(cx);
        close(&workspace, cx);
        cx.cx
            .add_window(|window, cx| MultiWorkspace::test_new(b, window, cx));
        cx.run_until_parked();
        show(&workspace, cx);
        assert_eq!(rows(&workspace, cx)[2], "b, /code/b");
        assert!(has("zenith-switcher-switch-2", cx));
        assert!(has("zenith-switcher-row-key-⌥⌘`", cx));
        close(&workspace, cx);
        cx.cx
            .add_window(|window, cx| MultiWorkspace::test_new(c, window, cx));
        cx.run_until_parked();
        show(&workspace, cx);
        assert!(has("zenith-switcher-switch-2", cx));
        assert!(!has("zenith-switcher-row-key-⌥⌘`", cx));
    }

    /// The title-bar button's host: a popover, with no modal layer to manage its focus.
    struct PopoverHost {
        workspace: WeakEntity<Workspace>,
        focus: FocusHandle,
        handle: PopoverMenuHandle<ProjectSwitcher>,
        built: Rc<RefCell<Option<Entity<ProjectSwitcher>>>>,
    }

    impl Render for PopoverHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (workspace, focus) = (self.workspace.clone(), self.focus.clone());
            let built = self.built.clone();
            PopoverMenu::new("switcher-popover")
                .with_handle(self.handle.clone())
                .menu(move |window, cx| {
                    let switcher = project_switcher(
                        workspace.clone(),
                        vec![],
                        None,
                        focus.clone(),
                        window,
                        cx,
                    );
                    *built.borrow_mut() = Some(switcher.clone());
                    Some(switcher)
                })
                .trigger(Button::new("switcher-trigger", "Project"))
        }
    }

    #[gpui::test]
    async fn test_title_bar_popover_survives_tab_and_closes_when_focus_leaves(
        cx: &mut TestAppContext,
    ) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        bind_keymaps(cx);
        close(&workspace, cx);
        let handle = PopoverMenuHandle::<ProjectSwitcher>::default();
        let (focus, weak) = workspace.read_with(cx, |w, cx| (w.focus_handle(cx), w.weak_handle()));
        workspace.update_in(cx, |workspace, window, cx| {
            let host = cx.new(|_| PopoverHost {
                workspace: weak,
                focus: focus.clone(),
                handle: handle.clone(),
                built: Default::default(),
            });
            workspace.set_titlebar_item(host.into(), window, cx);
        });
        cx.run_until_parked();
        cx.update(|window, cx| handle.show(window, cx));
        cx.run_until_parked();
        assert!(handle.is_deployed());
        assert!(has("zenith-switcher-field", cx));
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
        assert!(
            handle.is_deployed(),
            "Tab to a footer button closed the popover"
        );
        cx.update(|window, cx| focus.focus(window, cx));
        cx.run_until_parked();
        assert!(!handle.is_deployed(), "focus left and the popover stayed");
    }

    #[gpui::test]
    async fn test_tab_walks_all_the_footer_buttons(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        bind_keymaps(cx);
        let seen = actions_seen(cx);
        let mut expected = Vec::new();
        for (keys, action) in [
            ("tab enter", "workspace::Open"),
            ("tab tab enter", "workspace::NewWindow"),
            ("tab tab tab enter", "git::Clone"),
            ("shift-tab shift-tab enter", "workspace::NewWindow"),
        ] {
            if !is_open(&workspace, cx) {
                show(&workspace, cx);
            }
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
            expected.push(action);
            assert_eq!(*seen.borrow(), expected, "{keys}");
        }
        show(&workspace, cx);
        let filter = picker(&workspace, cx).read_with(cx, |picker, cx| picker.focus_handle(cx));
        cx.simulate_keystrokes("tab tab tab tab");
        cx.run_until_parked();
        assert!(is_open(&workspace, cx));
        cx.update(|window, _| assert!(filter.is_focused(window), "Tab did not wrap"));
    }

    #[gpui::test]
    async fn test_cmd_enter_on_a_footer_button_runs_that_button(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = fs_with_projects(cx).await;
        let (workspace, cx) = open_switcher(fs, cx).await;
        bind_keymaps(cx);
        let seen = actions_seen(cx);
        let mut expected = Vec::new();
        let before = windows(cx);
        for (keys, action) in [
            ("tab cmd-enter", "workspace::Open"),
            ("tab tab cmd-enter", "workspace::NewWindow"),
            ("tab tab tab cmd-enter", "git::Clone"),
        ] {
            close(&workspace, cx);
            show(&workspace, cx);
            set_recent(&workspace, &["/code/b"], cx);
            cx.run_until_parked();
            // The highlighted row is a recent project, which cmd-enter would open.
            cx.simulate_keystrokes("down");
            assert_eq!(selected(&workspace, cx), 3);
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
            expected.push(action);
            assert_eq!(*seen.borrow(), expected, "{keys}");
            assert_eq!(windows(cx), before, "{keys}");
            assert!(!project_open("/code/b", cx), "{keys}");
            assert!(!is_open(&workspace, cx), "{keys}");
        }
    }

    #[gpui::test]
    async fn test_reopen_last_picker_brings_the_switcher_back(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        close(&workspace, cx);
        bind_keymaps(cx);
        let open = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, cx| w.active_modal::<ProjectSwitcher>(cx))
        };
        cx.dispatch_action(ToggleProjectSwitcher);
        cx.run_until_parked();
        assert!(open(cx).is_some());
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(open(cx).is_none());
        cx.dispatch_action(workspace::ReopenLastPicker);
        cx.run_until_parked();
        let switcher = open(cx).expect("the switcher is reopened");
        let filter = switcher.read_with(cx, |switcher, cx| match &switcher.body {
            Body::Zenith(picker) => picker.focus_handle(cx),
            Body::Upstream(_) => panic!("upstream body"),
        });
        cx.update(|window, _| assert!(filter.is_focused(window)));
    }

    #[gpui::test]
    async fn test_resizing_the_window_refits_the_popup(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = laravel_fs(cx).await;
        let (workspace, cx) = open_switcher(fs, cx).await;
        show_at(&workspace, 1000., 700., cx);
        set_recent(&workspace, &["/code/crm"], cx);
        cx.run_until_parked();
        assert_eq!(bounds("zenith-switcher-top", cx).size.width, px(640.));
        assert!(has("zenith-switcher-branch-3", cx));
        for (window_width, width, badge, branch) in [
            (500., 468., true, false),
            (360., 328., false, false),
            (1000., 640., true, true),
        ] {
            cx.simulate_resize(size(px(window_width), px(700.)));
            cx.run_until_parked();
            assert_eq!(bounds("zenith-switcher-top", cx).size.width, px(width));
            let popup = bounds("zenith-switcher", cx);
            assert!(popup.left() >= px(0.), "{popup:?}");
            assert!(popup.right() <= px(window_width), "{popup:?}");
            assert_eq!(has("zenith-switcher-badge-3", cx), badge, "{window_width}");
            assert_eq!(
                has("zenith-switcher-branch-3", cx),
                branch,
                "{window_width}"
            );
        }
    }

    const SIX: [&str; 6] = [
        "/code/b", "/code/c", "/code/d", "/code/e", "/code/f", "/code/g",
    ];

    fn assert_footer_inside(height: f32, cx: &mut VisualTestContext) {
        let field = bounds("zenith-switcher-field", cx);
        assert!(field.top() >= px(0.), "field {field:?}");
        for selector in [
            "zenith-switcher-open",
            "zenith-switcher-new-window",
            "zenith-switcher-clone",
        ] {
            let button = bounds(selector, cx);
            assert!(
                button.top() >= field.bottom() && button.bottom() <= px(height),
                "{selector} {button:?} in a window {height} high"
            );
        }
    }

    #[gpui::test]
    async fn test_short_window_keeps_the_footer_on_screen(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        for (width, height) in [(1000., 420.), (360., 420.), (1000., 360.)] {
            show_at(&workspace, width, height, cx);
            set_recent(&workspace, &SIX, cx);
            cx.run_until_parked();
            assert_footer_inside(height, cx);
            // The list still scrolls to its last row.
            cx.dispatch_action(menu::SelectPrevious);
            cx.run_until_parked();
            let last = bounds("zenith-switcher-row-8", cx);
            assert!(
                last.bottom() <= bounds("zenith-switcher-open", cx).top(),
                "{last:?}"
            );
        }
        // A tall window is not stretched to the cap.
        show_at(&workspace, 1000., 1000., cx);
        set_recent(&workspace, &SIX, cx);
        cx.run_until_parked();
        let gap =
            bounds("zenith-switcher-open", cx).top() - bounds("zenith-switcher-row-8", cx).bottom();
        assert!(gap <= px(20.), "{gap:?}");
    }

    #[gpui::test]
    async fn test_short_window_keeps_the_popover_footer_on_screen(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        close(&workspace, cx);
        let handle = PopoverMenuHandle::<ProjectSwitcher>::default();
        let built: Rc<RefCell<Option<Entity<ProjectSwitcher>>>> = Default::default();
        let (focus, weak) = workspace.read_with(cx, |w, cx| (w.focus_handle(cx), w.weak_handle()));
        workspace.update_in(cx, |workspace, window, cx| {
            let host = cx.new(|_| PopoverHost {
                workspace: weak,
                focus,
                handle: handle.clone(),
                built: built.clone(),
            });
            workspace.set_titlebar_item(host.into(), window, cx);
        });
        for height in [420., 360.] {
            cx.update(|_, cx| handle.hide(cx));
            cx.simulate_resize(size(px(1000.), px(height)));
            cx.run_until_parked();
            cx.update(|window, cx| handle.show(window, cx));
            cx.run_until_parked();
            let switcher = built.borrow().clone().expect("built");
            let recent = SIX.iter().map(|path| recent(path)).collect();
            switcher.update_in(cx, |switcher, window, cx| {
                switcher.set_recent(recent, window, cx)
            });
            cx.run_until_parked();
            assert_footer_inside(height, cx);
        }
    }

    #[gpui::test]
    async fn test_many_recents_keep_the_list_cap(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        show_at(&workspace, 1000., 1000., cx);
        let paths: Vec<String> = (0..30).map(|ix| format!("/code/r{ix:02}")).collect();
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        set_recent(&workspace, &paths, cx);
        cx.run_until_parked();
        let whole = bounds("zenith-switcher", cx).size.height;
        assert!(whole < px(500.), "{whole:?}");
        // Still more rows than the list shows: the popup keeps its height.
        picker(&workspace, cx)
            .update_in(cx, |picker, window, cx| picker.set_query("r1", window, cx));
        cx.run_until_parked();
        assert!((10..20).contains(&rows(&workspace, cx).len()));
        assert_eq!(bounds("zenith-switcher", cx).size.height, whole);
    }

    #[gpui::test]
    async fn test_large_font_keeps_the_footer_on_screen(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        show_at_font(&workspace, 32, 600., 900., cx);
        for count in 0..=SIX.len() {
            set_recent(&workspace, &SIX[..count], cx);
            cx.run_until_parked();
            let popup = bounds("zenith-switcher", cx);
            assert_footer_inside(900., cx);
            // The key hint takes the footer's last line.
            assert!(popup.bottom() <= px(900.), "{count}: {popup:?}");
        }
    }

    #[gpui::test]
    async fn test_reopened_switcher_lists_the_windows_open_now(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = FakeFs::new(cx.executor());
        fs.insert_tree("/code", serde_json::json!({ "app": {}, "b": {} }))
            .await;
        let b = Project::test(fs.clone(), [Path::new("/code/b")], cx).await;
        let (workspace, cx) = open_switcher(fs, cx).await;
        close(&workspace, cx);
        bind_keymaps(cx);
        cx.dispatch_action(ToggleProjectSwitcher);
        cx.run_until_parked();
        let first = workspace
            .read_with(cx, |w, cx| w.active_modal::<ProjectSwitcher>(cx))
            .expect("the switcher is open");
        let labels = |switcher: &Entity<ProjectSwitcher>, cx: &mut VisualTestContext| {
            switcher.read_with(cx, |switcher, cx| match &switcher.body {
                Body::Zenith(picker) => {
                    let delegate = &picker.read(cx).delegate;
                    delegate
                        .rows
                        .iter()
                        .filter_map(|entry| Some(delegate.row(entry)?.label))
                        .collect::<Vec<_>>()
                }
                Body::Upstream(_) => panic!("upstream body"),
            })
        };
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        cx.cx
            .add_window(|window, cx| MultiWorkspace::test_new(b, window, cx));
        cx.run_until_parked();
        assert_eq!(labels(&first, cx), ["app, /code/app, this window"]);
        // The other window is the active one now; reopening comes from this one.
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        cx.dispatch_action(workspace::ReopenLastPicker);
        cx.run_until_parked();
        let switcher = workspace
            .read_with(cx, |w, cx| w.active_modal::<ProjectSwitcher>(cx))
            .expect("the switcher is reopened");
        assert_eq!(
            labels(&switcher, cx),
            ["app, /code/app, this window", "b, /code/b"]
        );
    }

    #[gpui::test]
    async fn test_open_projects_sharing_a_folder_name_show_their_paths(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = FakeFs::new(cx.executor());
        let home = util::paths::home_dir();
        fs.insert_tree(home.join("work"), serde_json::json!({ "app": {} }))
            .await;
        fs.insert_tree("/code", serde_json::json!({ "app": {}, "other": {} }))
            .await;
        let twin = Project::test(fs.clone(), [home.join("work/app").as_path()], cx).await;
        let other = Project::test(fs.clone(), [Path::new("/code/other")], cx).await;
        let (first, cx) = open_switcher(fs, cx).await;
        close(&first, cx);
        let shown = multi(cx).update_in(cx, |multi, window, cx| {
            multi.test_add_workspace(twin, window, cx);
            multi.test_add_workspace(other, window, cx)
        });
        show(&shown, cx);
        assert_eq!(
            rows(&shown, cx),
            [
                "# Windows",
                "app, /code/app",
                "app, ~/work/app",
                "other, /code/other, this window",
            ]
        );
        assert!(has("zenith-switcher-path-1-/code/app", cx));
        assert!(has("zenith-switcher-path-2-~/work/app", cx));
        // A name of its own: the row stays without a path.
        assert!(!has("zenith-switcher-path-3-/code/other", cx));
        // The board's sizes are for a 16 px UI font.
        show_at(&shown, 1000., 700., cx);
        assert_eq!(bounds("zenith-switcher-row-2", cx).size.height, px(44.));
    }

    #[gpui::test]
    async fn test_a_project_in_this_window_says_switch_to_project(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = FakeFs::new(cx.executor());
        fs.insert_tree("/code", serde_json::json!({ "app": {}, "b": {}, "c": {} }))
            .await;
        let b = Project::test(fs.clone(), [Path::new("/code/b")], cx).await;
        let c = Project::test(fs.clone(), [Path::new("/code/c")], cx).await;
        let (first, cx) = open_switcher(fs, cx).await;
        close(&first, cx);
        let shown = multi(cx).update_in(cx, |multi, window, cx| {
            multi.test_add_workspace(b, window, cx)
        });
        cx.cx
            .add_window(|window, cx| MultiWorkspace::test_new(c, window, cx));
        cx.run_until_parked();
        show(&shown, cx);
        assert_eq!(
            rows(&shown, cx),
            [
                "# Windows",
                "app, /code/app",
                "b, /code/b, this window",
                "c, /code/c",
            ]
        );
        assert!(has("zenith-switcher-hint-1-Switch to project", cx));
        assert!(!has("zenith-switcher-hint-1-Switch to window", cx));
        assert!(has("zenith-switcher-hint-3-Switch to window", cx));
        assert!(!has("zenith-switcher-hint-3-Switch to project", cx));
    }

    #[gpui::test]
    async fn test_first_recent_project_is_preselected_when_the_list_lands(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        close(&workspace, cx);
        show_before_recents(&workspace, cx);
        assert_eq!(selected(&workspace, cx), 1);
        set_recent(&workspace, &["/code/b", "/code/c"], cx);
        cx.run_until_parked();
        assert_eq!(selected(&workspace, cx), 3);
        assert_eq!(rows(&workspace, cx)[3], "b, /code/b");
        // A refresh lists a newer project above: the selection stays on its row.
        set_recent(&workspace, &["/code/d", "/code/b", "/code/c"], cx);
        cx.run_until_parked();
        assert_eq!(selected(&workspace, cx), 4);
        assert_eq!(rows(&workspace, cx)[4], "b, /code/b");
    }

    #[gpui::test]
    async fn test_refresh_after_an_empty_recent_list_keeps_the_selection(cx: &mut TestAppContext) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        close(&workspace, cx);
        show_before_recents(&workspace, cx);
        set_recent(&workspace, &[], cx);
        cx.run_until_parked();
        assert_eq!(selected(&workspace, cx), 1);
        set_recent(&workspace, &["/code/b"], cx);
        cx.run_until_parked();
        assert_eq!(selected(&workspace, cx), 1);
    }

    #[gpui::test]
    async fn test_users_own_selection_survives_the_late_recent_list(cx: &mut TestAppContext) {
        init_test(cx);
        let fs = FakeFs::new(cx.executor());
        fs.insert_tree("/code", serde_json::json!({ "app": {}, "other": {} }))
            .await;
        let other = Project::test(fs.clone(), [Path::new("/code/other")], cx).await;
        let (first, cx) = open_switcher(fs, cx).await;
        close(&first, cx);
        let shown = multi(cx).update_in(cx, |multi, window, cx| {
            multi.test_add_workspace(other, window, cx)
        });
        show_before_recents(&shown, cx);
        cx.dispatch_action(menu::SelectNext);
        assert_eq!(selected(&shown, cx), 2);
        set_recent(&shown, &["/code/b"], cx);
        cx.run_until_parked();
        assert_eq!(selected(&shown, cx), 2);
        assert_eq!(rows(&shown, cx)[2], "other, /code/other, this window");
    }

    #[gpui::test]
    async fn test_typing_before_the_recent_list_lands_stops_the_preselection(
        cx: &mut TestAppContext,
    ) {
        init_test(cx);
        let (workspace, cx) = open_switcher(FakeFs::new(cx.executor()), cx).await;
        close(&workspace, cx);
        show_before_recents(&workspace, cx);
        // Typed, then erased: the query is empty again when the list lands.
        for query in ["app", ""] {
            picker(&workspace, cx)
                .update_in(cx, |picker, window, cx| picker.set_query(query, window, cx));
            cx.run_until_parked();
        }
        set_recent(&workspace, &["/code/b"], cx);
        cx.run_until_parked();
        assert_eq!(selected(&workspace, cx), 1);
    }
}
