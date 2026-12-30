use std::sync::Arc;

use fuzzy_nucleo::{
    MaxResults, StringMatch, StringMatchCandidate, StringMatchOptions, match_strings,
};
use gpui::{
    Action, AnyElement, App, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable,
    Subscription, Task, TaskExt, WeakEntity, Window,
};
use picker::{
    Picker, PickerDelegate,
    highlighted_match_with_paths::{HighlightedMatch, HighlightedMatchWithPaths},
};
use remote::RemoteConnectionOptions;
use settings::Settings;
use ui::{ButtonLike, KeyBinding, ListItem, ListItemSpacing, Tooltip, prelude::*};
use util::{ResultExt, paths::PathExt};
use workspace::{
    MultiWorkspace, OpenMode, OpenOptions, PathList, ProjectGroupKey, RecentWorkspace,
    SerializedWorkspaceLocation, Workspace, WorkspaceDb, notifications::DetachAndPromptErr,
};

use zed_actions::OpenRemote;

use crate::{highlights_for_path, icon_for_remote_connection, open_remote_project};

pub struct SidebarRecentProjects {
    pub picker: Entity<Picker<SidebarRecentProjectsDelegate>>,
    _subscription: Subscription,
}

impl SidebarRecentProjects {
    pub fn popover(
        workspace: WeakEntity<Workspace>,
        window_project_groups: Vec<ProjectGroupKey>,
        _focus_handle: FocusHandle,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let fs = workspace
            .upgrade()
            .map(|ws| ws.read(cx).app_state().fs.clone());

        cx.new(|cx| {
            let delegate = SidebarRecentProjectsDelegate {
                workspace,
                window_project_groups,
                workspaces: Vec::new(),
                filtered_workspaces: Vec::new(),
                selected_index: 0,
                has_any_non_local_projects: false,
                focus_handle: cx.focus_handle(),
            };

            let picker: Entity<Picker<SidebarRecentProjectsDelegate>> = cx.new(|cx| {
                Picker::list(delegate, window, cx)
                    .list_measure_all()
                    .show_scrollbar(true)
                    .initial_width(rems(18.))
                    .popover()
            });

            let picker_focus_handle = picker.focus_handle(cx);
            picker.update(cx, |picker, _| {
                picker.delegate.focus_handle = picker_focus_handle;
            });

            let _subscription =
                cx.subscribe(&picker, |_this: &mut Self, _, _, cx| cx.emit(DismissEvent));

            let db = WorkspaceDb::global(cx);
            cx.spawn_in(window, async move |this, cx| {
                let Some(fs) = fs else { return };
                let workspaces = db
                    .recent_project_workspaces(fs.as_ref())
                    .await
                    .log_err()
                    .unwrap_or_default();
                this.update_in(cx, move |this, window, cx| {
                    this.picker.update(cx, move |picker, cx| {
                        picker.delegate.set_workspaces(workspaces);
                        picker.update_matches(picker.query(cx), window, cx)
                    })
                })
                .ok();
            })
            .detach();

            picker.focus_handle(cx).focus(window, cx);

            Self {
                picker,
                _subscription,
            }
        })
    }
}

impl EventEmitter<DismissEvent> for SidebarRecentProjects {}

impl Focusable for SidebarRecentProjects {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.picker.focus_handle(cx)
    }
}

impl Render for SidebarRecentProjects {
    fn render(&mut self, _: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .key_context("SidebarRecentProjects")
            .w(rems(18.))
            .child(self.picker.clone())
    }
}

pub struct SidebarRecentProjectsDelegate {
    workspace: WeakEntity<Workspace>,
    window_project_groups: Vec<ProjectGroupKey>,
    workspaces: Vec<RecentWorkspace>,
    filtered_workspaces: Vec<StringMatch>,
    selected_index: usize,
    has_any_non_local_projects: bool,
    focus_handle: FocusHandle,
}

impl SidebarRecentProjectsDelegate {
    pub fn set_workspaces(&mut self, workspaces: Vec<RecentWorkspace>) {
        self.has_any_non_local_projects = workspaces
            .iter()
            .any(|workspace| !matches!(workspace.location, SerializedWorkspaceLocation::Local));
        self.workspaces = workspaces;
    }
}

impl EventEmitter<DismissEvent> for SidebarRecentProjectsDelegate {}

impl PickerDelegate for SidebarRecentProjectsDelegate {
    type ListItem = AnyElement;

    fn name() -> &'static str {
        "sidebar recent projects"
    }

    fn placeholder_text(&self, _window: &mut Window, _cx: &mut App) -> Arc<str> {
        "Search projects…".into()
    }

    fn match_count(&self) -> usize {
        self.filtered_workspaces.len()
    }

    fn selected_index(&self) -> usize {
        self.selected_index
    }

    fn set_selected_index(
        &mut self,
        ix: usize,
        _window: &mut Window,
        _cx: &mut Context<Picker<Self>>,
    ) {
        self.selected_index = ix;
    }

    fn update_matches(
        &mut self,
        query: String,
        _: &mut Window,
        cx: &mut Context<Picker<Self>>,
    ) -> Task<()> {
        let query = query.trim_start();
        let is_empty_query = query.is_empty();

        let current_workspace_id = self
            .workspace
            .upgrade()
            .and_then(|ws| ws.read(cx).database_id());

        let candidates: Vec<_> = self
            .workspaces
            .iter()
            .enumerate()
            .filter(|(_, workspace)| {
                Some(workspace.workspace_id) != current_workspace_id
                    && !self
                        .window_project_groups
                        .iter()
                        .any(|key| key.matches_identity(&workspace.project_group_key()))
            })
            .map(|(id, workspace)| {
                let combined_string = workspace
                    .identity_paths
                    .ordered_paths()
                    .map(|path| path.compact().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .concat();
                StringMatchCandidate::new(id, &combined_string)
            })
            .collect();

        if is_empty_query {
            self.filtered_workspaces = candidates
                .into_iter()
                .map(|candidate| StringMatch {
                    candidate_id: candidate.id,
                    score: 0.0,
                    positions: Vec::new(),
                    string: candidate.string,
                })
                .collect();
        } else {
            self.filtered_workspaces = match_strings(
                &candidates,
                query,
                StringMatchOptions {
                    max_results: MaxResults::limit::<100>(),
                    ..Default::default()
                },
            );
        }

        self.selected_index = 0;
        Task::ready(())
    }

    fn confirm(&mut self, _secondary: bool, window: &mut Window, cx: &mut Context<Picker<Self>>) {
        let Some(hit) = self.filtered_workspaces.get(self.selected_index) else {
            return;
        };
        let Some(recent_workspace) = self.workspaces.get(hit.candidate_id) else {
            return;
        };

        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };

        match &recent_workspace.location {
            SerializedWorkspaceLocation::Local => {
                if let Some(handle) = window.window_handle().downcast::<MultiWorkspace>() {
                    let paths = recent_workspace.paths.paths().to_vec();
                    cx.defer(move |cx| {
                        if let Some(task) = handle
                            .update(cx, |multi_workspace, window, cx| {
                                // Zenith: asks which window, unless this window already holds
                                // the project. Deferred, so no workspace is being updated when
                                // it is updated here.
                                if multi_workspace
                                    .workspace_for_paths(&PathList::new(&paths), None, cx)
                                    .is_none()
                                {
                                    let workspace = multi_workspace.workspace().clone();
                                    workspace.update(cx, |workspace, cx| {
                                        zenith_welcome::open_choice::open_with_choice(
                                            paths, workspace, window, cx,
                                        )
                                    });
                                    return None;
                                }
                                Some(multi_workspace.open_project(
                                    paths,
                                    OpenMode::Activate,
                                    window,
                                    cx,
                                ))
                            })
                            .log_err()
                            .flatten()
                        {
                            task.detach_and_log_err(cx);
                        }
                    });
                }
            }
            SerializedWorkspaceLocation::Remote(connection) => {
                let mut connection = connection.clone();
                workspace.update(cx, |workspace, cx| {
                    let app_state = workspace.app_state().clone();
                    let replace_window = window.window_handle().downcast::<MultiWorkspace>();
                    let open_options = OpenOptions {
                        requesting_window: replace_window,
                        ..Default::default()
                    };
                    if let RemoteConnectionOptions::Ssh(connection) = &mut connection {
                        crate::RemoteSettings::get_global(cx)
                            .fill_connection_options_from_settings(connection);
                    };
                    let paths = recent_workspace.paths.paths().to_vec();
                    cx.spawn_in(window, async move |_, cx| {
                        open_remote_project(connection.clone(), paths, app_state, open_options, cx)
                            .await
                    })
                    .detach_and_prompt_err(
                        "Failed to open project",
                        window,
                        cx,
                        |_, _, _| None,
                    );
                });
            }
        }
        cx.emit(DismissEvent);
    }

    fn dismissed(&mut self, _window: &mut Window, _cx: &mut Context<Picker<Self>>) {}

    fn no_matches_text(&self, _window: &mut Window, _cx: &mut App) -> Option<SharedString> {
        let text = if self.workspaces.is_empty() {
            "Recently opened projects will show up here"
        } else {
            "No matches"
        };
        Some(text.into())
    }

    fn render_match(
        &self,
        ix: usize,
        selected: bool,
        window: &mut Window,
        cx: &mut Context<Picker<Self>>,
    ) -> Option<Self::ListItem> {
        let hit = self.filtered_workspaces.get(ix)?;
        let workspace = self.workspaces.get(hit.candidate_id)?;

        let ordered_paths: Vec<_> = workspace
            .identity_paths
            .ordered_paths()
            .map(|p| p.compact().to_string_lossy().to_string())
            .collect();

        let tooltip_path: SharedString = match &workspace.location {
            SerializedWorkspaceLocation::Remote(options) => {
                let host = options.display_name();
                if ordered_paths.len() == 1 {
                    format!("{} ({})", ordered_paths[0], host).into()
                } else {
                    format!("{}\n({})", ordered_paths.join("\n"), host).into()
                }
            }
            _ => ordered_paths.join("\n").into(),
        };

        let mut path_start_offset = 0;
        let match_labels: Vec<_> = workspace
            .identity_paths
            .ordered_paths()
            .map(|p| p.compact())
            .map(|path| {
                let (label, path_match) = highlights_for_path(
                    path.as_ref(),
                    workspace.effective_path_style(),
                    &hit.positions,
                    path_start_offset,
                );
                path_start_offset += path_match.text.len();
                label
            })
            .collect();

        let prefix = match &workspace.location {
            SerializedWorkspaceLocation::Remote(options) => {
                Some(SharedString::from(options.display_name()))
            }
            _ => None,
        };

        let highlighted_match = HighlightedMatchWithPaths {
            prefix,
            match_label: HighlightedMatch::join(match_labels.into_iter(), ", "),
            paths: Vec::new(),
            active: false,
        };

        // Zenith: a local project asks which window, so its tooltip does not name one.
        let tooltip_title = match &workspace.location {
            SerializedWorkspaceLocation::Local => "Open Project",
            SerializedWorkspaceLocation::Remote(_) => "Open Project in This Window",
        };

        let icon = icon_for_remote_connection(match &workspace.location {
            SerializedWorkspaceLocation::Local => None,
            SerializedWorkspaceLocation::Remote(options) => Some(options),
        });

        Some(
            ListItem::new(ix)
                .toggle_state(selected)
                .inset(true)
                .spacing(ListItemSpacing::Sparse)
                .child(
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .gap_3()
                        .flex_grow_1()
                        .when(self.has_any_non_local_projects, |this| {
                            this.child(Icon::new(icon).color(Color::Muted))
                        })
                        .child(highlighted_match.render(window, cx)),
                )
                .tooltip(move |_, cx| {
                    Tooltip::with_meta(tooltip_title, None, tooltip_path.clone(), cx)
                })
                .into_any_element(),
        )
    }

    fn render_footer(&self, _: &mut Window, cx: &mut Context<Picker<Self>>) -> Option<AnyElement> {
        let focus_handle = self.focus_handle.clone();

        Some(
            v_flex()
                .p_1p5()
                .flex_1()
                .gap_1()
                .border_t_1()
                .border_color(cx.theme().colors().border_variant)
                .child({
                    let open_action = workspace::Open {
                        create_new_window: Some(false),
                    };

                    ButtonLike::new("open_local_folder")
                        .child(
                            h_flex()
                                .w_full()
                                .gap_1()
                                .justify_between()
                                .child(Label::new("Open Local Folders"))
                                .child(KeyBinding::for_action_in(&open_action, &focus_handle, cx)),
                        )
                        .on_click(cx.listener(move |_, _, window, cx| {
                            window.dispatch_action(open_action.boxed_clone(), cx);
                            cx.emit(DismissEvent);
                        }))
                })
                .child(
                    ButtonLike::new("open_remote_folder")
                        .child(
                            h_flex()
                                .w_full()
                                .gap_1()
                                .justify_between()
                                .child(Label::new("Open Remote Folder"))
                                .child(KeyBinding::for_action(
                                    &OpenRemote {
                                        from_existing_connection: false,
                                        create_new_window: Some(false),
                                    },
                                    cx,
                                )),
                        )
                        .on_click(cx.listener(|_, _, window, cx| {
                            window.dispatch_action(
                                OpenRemote {
                                    from_existing_connection: false,
                                    create_new_window: Some(false),
                                }
                                .boxed_clone(),
                                cx,
                            );
                            cx.emit(DismissEvent);
                        })),
                )
                .into_any(),
        )
    }
}

// Zenith: which window a recent local project opens in.
#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use gpui::{TestAppContext, UpdateGlobal as _, WindowHandle};
    use settings::{DefaultOpenBehavior, SettingsStore};
    use util::path;
    use workspace::{AppState, WorkspaceId, open_paths};
    use zenith_welcome::open_choice::OpenProjectDialog;

    use super::*;

    /// Opens a window on `/a`, then confirms the list's only row, a local project at `path`.
    async fn confirm_recent_on_a(
        path: &str,
        new_window_by_default: bool,
        cx: &mut TestAppContext,
    ) -> WindowHandle<MultiWorkspace> {
        let app_state = cx.update(|cx| {
            let app_state = AppState::test(cx);
            crate::init(cx);
            editor::init(cx);
            app_state
        });
        for root in [path!("/a"), path!("/b")] {
            app_state
                .fs
                .as_fake()
                .insert_tree(root, serde_json::json!({}))
                .await;
        }
        cx.update(|cx| {
            open_paths(
                &[PathBuf::from(path!("/a"))],
                app_state,
                OpenOptions::default(),
                cx,
            )
        })
        .await
        .unwrap();
        cx.run_until_parked();
        if new_window_by_default {
            cx.update(|cx| {
                SettingsStore::update_global(cx, |store, cx| {
                    store.update_user_settings(cx, |settings| {
                        settings.workspace.default_open_behavior =
                            Some(DefaultOpenBehavior::NewWindow);
                    });
                });
            });
        }

        let multi_workspace = cx.update(|cx| cx.windows()[0].downcast::<MultiWorkspace>().unwrap());
        let list = multi_workspace
            .update(cx, |multi, window, cx| {
                let workspace = multi.workspace().downgrade();
                let focus_handle = cx.focus_handle();
                SidebarRecentProjects::popover(workspace, Vec::new(), focus_handle, window, cx)
            })
            .unwrap();
        // Lets the database read finish, so it cannot replace the list set below.
        cx.run_until_parked();

        let paths = PathList::new(&[PathBuf::from(path)]);
        multi_workspace
            .update(cx, |_, window, cx| {
                let picker = list.read(cx).picker.clone();
                picker.update(cx, |picker, cx| {
                    picker.delegate.set_workspaces(vec![RecentWorkspace {
                        workspace_id: WorkspaceId::from_i64(999),
                        location: SerializedWorkspaceLocation::Local,
                        paths: paths.clone(),
                        identity_paths: paths,
                        path_style: None,
                        timestamp: Default::default(),
                    }]);
                    picker.update_matches(String::new(), window, cx);
                    picker.delegate.confirm(false, window, cx);
                });
            })
            .unwrap();
        cx.run_until_parked();
        multi_workspace
    }

    /// Whether the window asks which window to use, and the folders it shows.
    fn asked_and_shown(
        multi_workspace: WindowHandle<MultiWorkspace>,
        cx: &mut TestAppContext,
    ) -> (bool, Vec<Arc<Path>>) {
        multi_workspace
            .read_with(cx, |multi, cx| {
                let asked = multi.workspaces().any(|workspace| {
                    workspace
                        .read(cx)
                        .active_modal::<OpenProjectDialog>(cx)
                        .is_some()
                });
                (asked, multi.workspace().read(cx).root_paths(cx))
            })
            .unwrap()
    }

    #[gpui::test]
    async fn a_recent_project_asks_which_window(cx: &mut TestAppContext) {
        let multi_workspace = confirm_recent_on_a(path!("/b"), false, cx).await;

        let (asked, shown) = asked_and_shown(multi_workspace, cx);
        assert!(asked);
        assert_eq!(shown, [Arc::from(Path::new(path!("/a")))]);
        assert_eq!(cx.update(|cx| cx.windows().len()), 1);
    }

    #[gpui::test]
    async fn new_window_by_default_opens_one_without_asking(cx: &mut TestAppContext) {
        let multi_workspace = confirm_recent_on_a(path!("/b"), true, cx).await;

        let (asked, shown) = asked_and_shown(multi_workspace, cx);
        assert!(!asked);
        assert_eq!(shown, [Arc::from(Path::new(path!("/a")))]);
        assert_eq!(cx.update(|cx| cx.windows().len()), 2);
    }

    #[gpui::test]
    async fn a_project_this_window_holds_is_not_asked_about(cx: &mut TestAppContext) {
        let multi_workspace = confirm_recent_on_a(path!("/a"), false, cx).await;

        let (asked, shown) = asked_and_shown(multi_workspace, cx);
        assert!(!asked);
        assert_eq!(shown, [Arc::from(Path::new(path!("/a")))]);
        assert_eq!(cx.update(|cx| cx.windows().len()), 1);
    }
}
