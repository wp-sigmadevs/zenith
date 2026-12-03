use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

use extension_host::{ExtensionStatus, ExtensionStore};
use fs::Fs;
use gpui::{
    Action as _, AnyElement, App, AsyncWindowContext, Context, Entity, EntityId, FocusHandle,
    Focusable as _, Global, Render, Subscription, Task, WeakEntity, Window, actions,
};
use picker::{Picker, PickerDelegate as _};
use ui::prelude::*;
use util::ResultExt as _;
use workspace::{
    Open, RecentWorkspace, SerializedWorkspaceLocation, Workspace, WorkspaceDb,
    notifications::NotifyTaskExt as _,
};
use zenith_ui::FocusRingExt as _;

use crate::detect::{self, ProjectInfo};
use crate::projects::{self, ProjectsDelegate};

actions!(
    zenith_welcome,
    [
        /// Asks for a name and location, creates that folder and opens it as a project.
        NewProject,
        /// Leaves the setup page for the projects list.
        FinishSetup,
        /// Shows the Projects page of the welcome screen.
        ShowProjects,
        /// Shows the Customize page of the welcome screen.
        ShowCustomize,
        /// Shows the Plugins page of the welcome screen.
        ShowPlugins,
        /// Shows the Learn page of the welcome screen.
        ShowLearn,
        /// Moves focus to the project search field.
        FocusProjectSearch,
        /// Removes the selected project from the recent list (the folder stays on disk).
        RemoveRecentProject,
    ]
);

/// Detection results for this app session, keyed by project root.
#[derive(Default)]
pub struct DetectCache(pub HashMap<PathBuf, ProjectInfo>);
impl Global for DetectCache {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Projects,
    Customize,
    Plugins,
    Learn,
}

impl Page {
    const ALL: [Page; 4] = [Page::Projects, Page::Customize, Page::Plugins, Page::Learn];

    fn label(self) -> &'static str {
        match self {
            Page::Projects => "Projects",
            Page::Customize => "Customize",
            Page::Plugins => "Plugins",
            Page::Learn => "Learn",
        }
    }

    fn icon(self) -> IconName {
        match self {
            Page::Projects => IconName::Folder,
            Page::Customize => IconName::Sparkle, // no palette icon in icons.rs
            Page::Plugins => IconName::Blocks,
            Page::Learn => IconName::Book,
        }
    }

    fn action(self) -> Box<dyn gpui::Action> {
        match self {
            Page::Projects => Box::new(ShowProjects),
            Page::Customize => Box::new(ShowCustomize),
            Page::Plugins => Box::new(ShowPlugins),
            Page::Learn => Box::new(ShowLearn),
        }
    }
}

/// Asks the welcome screen of one workspace to switch to a page.
/// Consumed by the first matching `ZenithWelcome`.
pub(crate) struct PageRequest(pub Option<(EntityId, Page)>);
impl Global for PageRequest {}

/// Muted text on one of the page's rows, resting, hovered or picked: the theme's muted colour,
/// nudged until it reads at 4.5:1 on each.
pub(crate) fn row_muted(cx: &App) -> Color {
    let colors = cx.theme().colors();
    let page = colors.background;
    let text = [
        zenith_ui::tokens::composite(colors.element_hover, page),
        zenith_ui::tokens::composite(colors.element_selected, page),
    ]
    .into_iter()
    .fold(Color::Muted.color(cx), zenith_ui::tokens::readable_on);
    Color::Custom(text)
}

/// A theme text colour (placeholder, error) nudged until it reads at 4.5:1 on the page.
pub(crate) fn on_page(color: Color, cx: &App) -> Color {
    Color::Custom(zenith_ui::tokens::readable_on(
        color.color(cx),
        cx.theme().colors().background,
    ))
}

pub struct ZenithWelcome {
    workspace: WeakEntity<Workspace>,
    focus_handle: FocusHandle,
    /// One per nav item: the four pages in `Page::ALL` order, then Settings.
    nav_focus: Vec<FocusHandle>,
    page: Page,
    projects: Entity<Picker<ProjectsDelegate>>,
    /// Extension id → newer version on the server; fetched when Plugins first shows.
    plugin_updates: HashMap<Arc<str>, Arc<str>>,
    plugin_updates_task: Option<Task<()>>,
    /// Extensions whose Install or Retry was clicked and has not finished yet.
    pub(crate) pending_installs: HashSet<Arc<str>>,
    /// Installs that ended without the extension; the row offers Retry.
    pub(crate) failed_installs: HashSet<Arc<str>>,
    _subscriptions: Vec<Subscription>,
}

impl ZenithWelcome {
    pub fn new(
        workspace: WeakEntity<Workspace>,
        focus_handle: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let projects = cx.new(|cx| {
            Picker::list(ProjectsDelegate::new(workspace.clone()), window, cx)
                .embedded()
                .show_scrollbar(true)
        });
        Self::load_projects(&workspace, &projects, window, cx);
        let mut _subscriptions = vec![
            cx.observe_global::<PageRequest>(Self::take_page_request),
            // The item focuses our root; hand keys to the picker on Projects.
            cx.on_focus(&focus_handle, window, |this, window, cx| {
                if this.page == Page::Projects && !this.shows_empty_state(cx) {
                    this.projects.focus_handle(cx).focus(window, cx);
                }
            }),
            // The page swaps between the list and the empty state as the list loads or empties.
            // Keys must not stay on a search field that is no longer drawn.
            cx.observe_in(&projects, window, |this, picker, window, cx| {
                if this.shows_empty_state(cx)
                    && picker.focus_handle(cx).contains_focused(window, cx)
                {
                    this.focus_handle.focus(window, cx);
                }
                cx.notify();
            }),
        ];
        // Plugins shows install state; re-render when it changes.
        if let Some(store) = ExtensionStore::try_global(cx) {
            _subscriptions.push(cx.observe(&store, |this, store, cx| {
                this.reconcile_installs(store.read(cx));
                cx.notify();
            }));
        }
        let mut this = Self {
            workspace,
            focus_handle,
            nav_focus: (0..=Page::ALL.len()).map(|_| cx.focus_handle()).collect(),
            page: Page::Projects,
            projects,
            plugin_updates: HashMap::default(),
            plugin_updates_task: None,
            pending_installs: HashSet::default(),
            failed_installs: HashSet::default(),
            _subscriptions,
        };
        this.take_page_request(cx);
        this
    }

    pub fn page(&self) -> Page {
        self.page
    }

    #[cfg(test)]
    pub(crate) fn nav_focus(&self, page: Page) -> &FocusHandle {
        &self.nav_focus[page as usize]
    }

    /// Whether keyboard focus is on the root or something inside the page.
    #[cfg(test)]
    pub(crate) fn has_focus(&self, window: &Window, cx: &App) -> bool {
        self.focus_handle.contains_focused(window, cx)
    }

    #[cfg(test)]
    pub(crate) fn projects(&self) -> &Entity<Picker<ProjectsDelegate>> {
        &self.projects
    }

    fn load_projects(
        workspace: &WeakEntity<Workspace>,
        picker: &Entity<Picker<ProjectsDelegate>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let db = WorkspaceDb::global(cx);
        let workspace = workspace.clone();
        let picker = picker.downgrade();
        // Runs after the caller's update, so reading the workspace is safe here.
        cx.spawn_in(window, async move |_, cx| {
            let Ok(fs) = workspace.read_with(cx, |ws, _| ws.app_state().fs.clone()) else {
                return;
            };
            let projects = db
                .recent_project_workspaces(fs.as_ref())
                .await
                .log_err()
                .unwrap_or_default();
            show_projects(fs, projects, picker, cx).await;
        })
        .detach();
    }

    fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        if page == Page::Plugins {
            self.fetch_plugin_updates(cx);
        }
        cx.notify();
    }

    /// One server query per welcome page, like extensions_ui's update check.
    fn fetch_plugin_updates(&mut self, cx: &mut Context<Self>) {
        if self.plugin_updates_task.is_some() {
            return;
        }
        let Some(store) = ExtensionStore::try_global(cx) else {
            return;
        };
        let fetch = store.update(cx, |store, cx| {
            store.fetch_extensions_with_update_available(cx)
        });
        self.plugin_updates_task = Some(cx.spawn(async move |this, cx| {
            let Some(updates) = fetch.await.log_err() else {
                return;
            };
            this.update(cx, |this, cx| {
                this.plugin_updates = updates
                    .into_iter()
                    .map(|extension| (extension.id, extension.manifest.version))
                    .collect();
                cx.notify();
            })
            .log_err();
        }));
    }

    /// Settles `pending_installs` against the store: `Installed` is done, `NotInstalled`
    /// failed, anything else is still running.
    pub(crate) fn reconcile_installs_with(&mut self, status: impl Fn(&str) -> ExtensionStatus) {
        let failed = &mut self.failed_installs;
        self.pending_installs.retain(|id| match status(id) {
            ExtensionStatus::NotInstalled => {
                failed.insert(id.clone());
                false
            }
            ExtensionStatus::Installed(_) => false,
            _ => true,
        });
        // A failure only means something while the extension is still not installed.
        self.failed_installs
            .retain(|id| matches!(status(id), ExtensionStatus::NotInstalled));
    }

    /// Install and Retry. No store (tests, or a build without extensions) means nothing to do.
    pub(crate) fn install(&mut self, id: Arc<str>, cx: &mut Context<Self>) {
        let Some(store) = ExtensionStore::try_global(cx) else {
            return;
        };
        self.failed_installs.remove(&id);
        self.pending_installs.insert(id.clone());
        store.update(cx, |store, cx| store.install_latest_extension(id, cx));
        // `install_latest_extension` returns without a status change when it cannot build
        // the download URL; settle that now instead of waiting for a store event.
        self.reconcile_installs(store.read(cx));
        cx.notify();
    }

    pub(crate) fn reconcile_installs(&mut self, store: &ExtensionStore) {
        self.reconcile_installs_with(|id| store.extension_status(id));
    }

    fn shows_empty_state(&self, cx: &App) -> bool {
        self.projects.read(cx).delegate.shows_empty_state()
    }

    /// Keys for the Projects page: the search field, or the root when the empty state
    /// is up (the field is not drawn then, and a focus handle outside the tree gets no keys).
    fn focus_projects(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shows_empty_state(cx) {
            self.focus_handle.focus(window, cx);
        } else {
            self.projects.focus_handle(cx).focus(window, cx);
        }
    }

    /// Shows `page` and puts keyboard focus where its keys belong.
    fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.set_page(page, cx);
        if page == Page::Projects {
            self.focus_projects(window, cx);
        } else {
            self.nav_focus[page as usize].focus(window, cx);
        }
    }

    /// Up and Down in the page list: focus the next or previous page item, wrapping.
    fn step_nav(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let pages = &self.nav_focus[..Page::ALL.len()];
        let Some(current) = pages.iter().position(|handle| handle.is_focused(window)) else {
            cx.propagate();
            return;
        };
        let next = (current as isize + delta).rem_euclid(pages.len() as isize) as usize;
        pages[next].focus(window, cx);
    }

    /// Tab and Shift-Tab. A step that leaves the welcome screen wraps to its first (or,
    /// backwards, last) control. `zenith_ui::move_focus` was tried here and failed
    /// `tab_leaves_the_search_field`: from the search field (the last stop) Tab ended on a focus
    /// handle outside the root instead of the first nav item. Cause not isolated; this version
    /// restarts the wrap from the first nav item, which is inside the group and in the tab order.
    fn move_focus(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if forward {
            window.focus_next(cx);
        } else {
            window.focus_prev(cx);
        }
        if self.focus_handle.contains_focused(window, cx) {
            return;
        }
        self.nav_focus[0].focus(window, cx);
        if !forward {
            // ponytail: walks forward to the last control; a page has far fewer than 256.
            for _ in 0..256 {
                window.focus_next(cx);
                if !self.focus_handle.contains_focused(window, cx) {
                    window.focus_prev(cx);
                    break;
                }
            }
        }
    }

    fn finish_setup(&mut self, _: &FinishSetup, window: &mut Window, cx: &mut Context<Self>) {
        self.set_page(Page::Projects, cx);
        self.focus_projects(window, cx);
    }

    fn new_project(&mut self, _: &NewProject, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = self.workspace.clone();
        let prompt = cx.prompt_for_new_path(util::paths::home_dir(), Some("untitled"));
        let task = cx.spawn_in(window, async move |_, cx| {
            // Dropped sender or Cancel: nothing to do.
            let Ok(response) = prompt.await else {
                return anyhow::Ok(());
            };
            let Some(path) = response? else {
                return Ok(());
            };
            let fs = workspace.read_with(cx, |workspace, _| workspace.app_state().fs.clone())?;
            fs.create_dir(&path).await?;
            workspace
                .update_in(cx, |workspace, window, cx| {
                    let open_mode = projects::open_mode(cx);
                    workspace.open_workspace_for_paths(open_mode, vec![path], window, cx)
                })?
                .await?;
            Ok(())
        });
        task.detach_and_notify_err(self.workspace.clone(), window, cx);
    }

    fn take_page_request(&mut self, cx: &mut Context<Self>) {
        let workspace_id = self.workspace.entity_id();
        let Some(&PageRequest(Some((id, page)))) = cx.try_global::<PageRequest>() else {
            return;
        };
        if id != workspace_id {
            return;
        }
        self.set_page(page, cx);
    }

    fn render_nav(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors();
        let item = |id: &'static str,
                    icon: IconName,
                    label: &'static str,
                    selected: bool,
                    role: gpui::Role,
                    action: Box<dyn gpui::Action>,
                    focus: FocusHandle,
                    window: &mut Window,
                    cx: &App| {
            let keys = zenith_ui::KeyCaps::for_action_in(action.as_ref(), &focus, window);
            // `focus_ring` sets its own padding and margin (focus.rs): id, role,
            // tab_index and focus_ring go on this outer element; the 34 px row is its child.
            div()
                .id(id)
                .track_focus(&focus)
                .role(role)
                .aria_label(label)
                .when(role == gpui::Role::Tab, |d| d.aria_selected(selected))
                .focus_ring(zenith_ui::tokens::R_CTL, cx)
                .cursor_pointer()
                // Enter also dispatches the base keymap's menu::Confirm; take it here, as
                // `ZButton` does, so it neither misses the item nor reaches the workspace.
                .on_action({
                    let action = action.boxed_clone();
                    move |_: &menu::Confirm, window, cx| {
                        window.dispatch_action(action.boxed_clone(), cx)
                    }
                })
                .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
                .child(
                    h_flex()
                        .relative()
                        .h(px(34.))
                        .px(px(10.))
                        .gap(px(10.))
                        .rounded(zenith_ui::tokens::R_CTL)
                        .when(selected, |d| d.bg(colors.element_selected))
                        .when(!selected, |d| d.hover(|s| s.bg(colors.element_hover)))
                        .when(selected, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .top(px(7.))
                                    .bottom(px(7.))
                                    .w(px(3.))
                                    .rounded(zenith_ui::tokens::R_HAIR)
                                    .bg(colors.icon_accent),
                            )
                        })
                        .child(Icon::new(icon).size(IconSize::Small).color(if selected {
                            Color::Default
                        } else {
                            row_muted(cx)
                        }))
                        .child(
                            Label::new(label)
                                .size(LabelSize::Custom(zenith_ui::tokens::FS_BASE))
                                .weight(if selected {
                                    gpui::FontWeight::SEMIBOLD
                                } else {
                                    gpui::FontWeight::NORMAL
                                })
                                .color(if selected {
                                    Color::Default
                                } else {
                                    row_muted(cx)
                                }),
                        )
                        .child(
                            div()
                                .ml_auto()
                                .debug_selector(|| format!("zenith-welcome-nav-keycap-{id}"))
                                .children(keys),
                        ),
                )
        };
        let pages: Vec<_> = Page::ALL
            .into_iter()
            .enumerate()
            .map(|(i, page)| {
                item(
                    page.label(),
                    page.icon(),
                    page.label(),
                    self.page == page,
                    gpui::Role::Tab,
                    page.action(),
                    self.nav_focus[i]
                        .clone()
                        .tab_index(i as isize + 1)
                        .tab_stop(true),
                    window,
                    cx,
                )
            })
            .collect();
        v_flex()
            .w(px(232.))
            .flex_none()
            .h_full()
            .py(px(14.))
            .px(px(8.))
            .gap(px(2.))
            .border_r_1()
            .border_color(colors.border_variant)
            .child(
                h_flex()
                    .gap(px(10.))
                    .pt(px(2.))
                    .px(px(10.))
                    .pb(px(16.))
                    .child(zenith_ui::LogoMark::new(28.))
                    .child(
                        Label::new("Zenith")
                            .size(LabelSize::Custom(zenith_ui::tokens::FS_TITLE))
                            .weight(gpui::FontWeight::BOLD),
                    ),
            )
            .child(
                v_flex()
                    .id("zenith-welcome-pages")
                    .on_action(cx.listener(|this, _: &menu::SelectNext, window, cx| {
                        this.step_nav(1, window, cx)
                    }))
                    .on_action(cx.listener(|this, _: &menu::SelectPrevious, window, cx| {
                        this.step_nav(-1, window, cx)
                    }))
                    .role(gpui::Role::TabList)
                    .aria_label("Welcome pages")
                    .gap(px(2.))
                    .children(pages),
            )
            .child(div().flex_1())
            .child(item(
                "Settings",
                IconName::Settings,
                "Settings",
                false,
                gpui::Role::Button,
                Box::new(zed_actions::OpenSettings),
                self.nav_focus[Page::ALL.len()]
                    .clone()
                    .tab_index(Page::ALL.len() as isize + 1)
                    .tab_stop(true),
                window,
                cx,
            ))
    }

    /// First run, or every project removed: the board's centred empty state. Keeps the
    /// "Recent projects" title as the board does; the three actions stack at full width.
    fn render_empty_state(&self) -> AnyElement {
        let action = |id: &'static str, label: &'static str, icon, index, primary: bool| {
            let button = if primary {
                zenith_ui::ZButton::primary(id, label)
            } else {
                zenith_ui::ZButton::secondary(id, label)
            };
            button.large().icon(icon).tab_index(index)
        };
        v_flex()
            .size_full()
            .child(
                Label::new("Recent projects")
                    .size(LabelSize::Custom(zenith_ui::tokens::FS_DISPLAY))
                    .weight(gpui::FontWeight::SEMIBOLD),
            )
            .child(
                v_flex()
                    .id("zenith-welcome-empty")
                    .debug_selector(|| "zenith-welcome-empty".into())
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .child(
                        zenith_ui::EmptyState::new(IconName::Folder, "No recent projects yet")
                            .description(
                                "Start from a template, open a folder or clone a repository.",
                            )
                            .action(
                                v_flex()
                                    .w(px(220.))
                                    .gap(px(8.))
                                    .child(
                                        action("empty-new", "New Project", IconName::Plus, 6, true)
                                            .on_click(|_, window, cx| {
                                                window.dispatch_action(NewProject.boxed_clone(), cx)
                                            }),
                                    )
                                    .child(
                                        action("empty-open", "Open", IconName::Folder, 7, false)
                                            .on_click(|_, window, cx| {
                                                window.dispatch_action(
                                                    Open::DEFAULT.boxed_clone(),
                                                    cx,
                                                )
                                            }),
                                    )
                                    .child(
                                        action(
                                            "empty-clone",
                                            "Clone from VCS",
                                            IconName::GitBranch,
                                            8,
                                            false,
                                        )
                                        .on_click(
                                            |_, window, cx| {
                                                window.dispatch_action(git::Clone.boxed_clone(), cx)
                                            },
                                        ),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// The search field and list take the room between the header and the footer hint and
    /// scroll inside it. A picker only takes a fixed height, so a canvas measures the room the
    /// page left and hands it over (a frame later; the height never depends on the list's own).
    /// The hand-over is deferred out of the draw: a notify during a draw schedules no frame,
    /// so the new height would wait for an unrelated redraw (a mouse move).
    fn render_project_list(&self) -> impl IntoElement {
        let picker = self.projects.clone();
        v_flex()
            .debug_selector(|| "zenith-welcome-list".into())
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(
                gpui::canvas(
                    move |bounds, window, cx| {
                        let width = bounds.size.width;
                        window.defer(cx, move |_, cx| {
                            // A no-op (no notify, no frame) when the size is unchanged.
                            picker.update(cx, |picker, cx| {
                                picker.delegate.set_width(width);
                                picker.set_embedded_size((width, Some(bounds.size.height)), cx)
                            });
                        });
                    },
                    |_, _, _, _| {},
                )
                .size_full()
                .absolute()
                .top_0()
                .left_0(),
            )
            .child(
                div()
                    .debug_selector(|| "zenith-welcome-picker".into())
                    .child(self.projects.clone()),
            )
    }

    fn render_page(&self, cx: &mut Context<Self>) -> AnyElement {
        match self.page {
            Page::Projects if self.shows_empty_state(cx) => self.render_empty_state(),
            Page::Projects => v_flex()
                .size_full()
                .child(
                    h_flex()
                        .debug_selector(|| "zenith-welcome-header".into())
                        .mb(px(14.))
                        .gap(px(10.))
                        .child(
                            Label::new("Recent projects")
                                .size(LabelSize::Custom(zenith_ui::tokens::FS_DISPLAY))
                                .weight(gpui::FontWeight::SEMIBOLD),
                        )
                        .child(div().flex_1())
                        // ⌘N is bound in `ZenithWelcome` (zenith.json); Open and Clone have no key there.
                        .child(
                            zenith_ui::ZButton::primary("new-project", "New Project")
                                .key_hint("⌘N")
                                .large()
                                .icon(IconName::Plus)
                                .tab_index(6)
                                .on_click(|_, window, cx| {
                                    window.dispatch_action(NewProject.boxed_clone(), cx)
                                }),
                        )
                        .child(
                            zenith_ui::ZButton::secondary("open", "Open")
                                .large()
                                .icon(IconName::Folder)
                                .tab_index(7)
                                .on_click(|_, window, cx| {
                                    window.dispatch_action(Open::DEFAULT.boxed_clone(), cx)
                                }),
                        )
                        .child(
                            zenith_ui::ZButton::secondary("clone", "Clone from VCS")
                                .large()
                                .icon(IconName::GitBranch)
                                .tab_index(8)
                                .on_click(|_, window, cx| {
                                    window.dispatch_action(git::Clone.boxed_clone(), cx)
                                }),
                        ),
                )
                .child(self.render_project_list())
                .child(
                    h_flex()
                        .debug_selector(|| "zenith-welcome-footer".into())
                        .flex_none()
                        .pt(px(12.))
                        .gap(px(8.))
                        .child(
                            Icon::new(IconName::Info)
                                .size(IconSize::Custom(rems(14. / 16.)))
                                .color(on_page(Color::Placeholder, cx)),
                        )
                        .child(
                            Label::new(
                                "Framework badges come from files in the project root (artisan, wp-content, next.config.js). ↑ ↓ choose, ↵ open, ⇧⌫ remove from list.",
                            )
                            .size(LabelSize::Custom(zenith_ui::tokens::FS_SMALL))
                            .color(on_page(Color::Placeholder, cx)),
                        ),
                )
                .into_any_element(),
            Page::Customize => v_flex()
                .size_full()
                .child(
                    Label::new("Customize")
                        .size(LabelSize::Custom(zenith_ui::tokens::FS_DISPLAY))
                        .weight(gpui::FontWeight::SEMIBOLD),
                )
                .child(div().h(px(14.)))
                .child(crate::customize::render_customize(cx))
                .child(div().flex_1())
                // Upstream onboarding's Finish only leaves setup; both buttons do that here.
                .child(
                    h_flex()
                        .justify_end()
                        .gap(px(10.))
                        .pt(px(12.))
                        .child(
                            zenith_ui::ZButton::ghost("customize-skip", "Skip")
                                .tab_index(100)
                                .on_click(|_, window, cx| {
                                    window.dispatch_action(FinishSetup.boxed_clone(), cx)
                                }),
                        )
                        .child(
                            zenith_ui::ZButton::primary("customize-finish", "Finish setup")
                                .key_hint("↵")
                                .tab_index(101)
                                .on_click(|_, window, cx| {
                                    window.dispatch_action(FinishSetup.boxed_clone(), cx)
                                }),
                        ),
                )
                .into_any_element(),
            Page::Plugins => {
                crate::plugins::render_plugins(&self.plugin_updates, &self.failed_installs, cx)
                    .into_any_element()
            }
            Page::Learn => crate::learn::render_learn(cx).into_any_element(),
        }
    }
}

impl Render for ZenithWelcome {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .key_context("ZenithWelcome")
            .track_focus(&self.focus_handle)
            .tab_group()
            .on_action(
                cx.listener(|this, _: &zenith_ui::FocusNextControl, window, cx| {
                    this.move_focus(true, window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &zenith_ui::FocusPreviousControl, window, cx| {
                    this.move_focus(false, window, cx)
                }),
            )
            .on_action(cx.listener(Self::new_project))
            .on_action(cx.listener(Self::finish_setup))
            .on_action(
                cx.listener(|this, _: &ShowProjects, window, cx| {
                    this.go(Page::Projects, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ShowCustomize, window, cx| {
                this.go(Page::Customize, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &ShowPlugins, window, cx| this.go(Page::Plugins, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ShowLearn, window, cx| this.go(Page::Learn, window, cx)),
            )
            .on_action(cx.listener(|this, _: &FocusProjectSearch, window, cx| {
                this.go(Page::Projects, window, cx)
            }))
            .on_action(cx.listener(|this, _: &RemoveRecentProject, window, cx| {
                // Only the Projects page has a list; elsewhere the action is a no-op.
                if this.page != Page::Projects {
                    return;
                }
                // Shift is often still down after a capital letter: with text in the query,
                // behave like plain backspace instead of dropping a project.
                if !this.projects.read(cx).query(cx).is_empty() {
                    if let Ok(backspace) = cx.build_action("editor::Backspace", None) {
                        window.dispatch_action(backspace, cx);
                    }
                    return;
                }
                this.projects.update(cx, |picker, cx| {
                    let ix = picker.delegate.selected_index();
                    projects::remove_project(picker, ix, window, cx);
                });
            }))
            .size_full()
            .bg(cx.theme().colors().background)
            .child(self.render_nav(window, cx))
            .child(
                v_flex()
                    .id("zenith-welcome-page")
                    // Takes what the nav leaves; `size_full` made it as wide as the whole pane.
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .py(px(20.))
                    .px(px(28.))
                    .overflow_y_scroll()
                    .child(self.render_page(cx)),
            )
    }
}

/// Fills the picker, then detects frameworks for roots not yet in [`DetectCache`]
/// on the background executor.
pub(crate) async fn show_projects(
    fs: Arc<dyn Fs>,
    projects: Vec<RecentWorkspace>,
    picker: WeakEntity<Picker<ProjectsDelegate>>,
    cx: &mut AsyncWindowContext,
) {
    let roots: Vec<PathBuf> = projects
        .iter()
        .filter(|p| matches!(p.location, SerializedWorkspaceLocation::Local))
        .filter_map(|p| p.paths.paths().first().cloned())
        .collect();
    let Ok(missing) = picker.update_in(cx, |picker, window, cx| {
        let cache = cx.default_global::<DetectCache>();
        let missing: Vec<PathBuf> = roots
            .into_iter()
            .filter(|root| !cache.0.contains_key(root))
            .collect();
        picker.delegate.set_info(cache.0.clone());
        picker.delegate.set_projects(projects);
        picker.refresh(window, cx);
        missing
    }) else {
        return;
    };
    if missing.is_empty() {
        return;
    }
    let found = cx
        .background_spawn(async move {
            let mut found = Vec::with_capacity(missing.len());
            for root in missing {
                let info = detect::detect(fs.as_ref(), &root).await;
                found.push((root, info));
            }
            found
        })
        .await;
    picker
        .update_in(cx, |picker, window, cx| {
            let cache = cx.default_global::<DetectCache>();
            cache.0.extend(found);
            picker.delegate.set_info(cache.0.clone());
            picker.refresh(window, cx);
        })
        .log_err();
}

pub(crate) fn request_page(workspace: EntityId, page: Page, cx: &mut App) {
    cx.set_global(PageRequest(Some((workspace, page))));
    // A workspace can hold two welcome views (the tab and upstream's cached empty-pane
    // one): all of them apply the request, then it is cleared so later views ignore it.
    cx.defer(|cx| cx.set_global(PageRequest(None)));
}
