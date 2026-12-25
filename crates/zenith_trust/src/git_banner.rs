//! The "Read-only repository" strip under the tab bar, drawn like the Restricted Mode one of
//! board 14. Shown while the app runs git read-only for the active repository
//! (`git::zenith_containment`), until the user approves the repository or dismisses the strip.

use std::{path::PathBuf, sync::Arc};

use collections::HashSet;
use gpui::{
    App, Context, Entity, EventEmitter, FontWeight, HighlightStyle, IntoElement, Render, Role,
    StyledText, Subscription, Task, WeakEntity, Window, actions,
};
use project::{
    Project,
    git_store::{GitStoreEvent, Repository},
};
use ui::{Icon, IconName, IconSize, prelude::*};
use workspace::{
    ItemHandle, Pane, ToolbarItemEvent, ToolbarItemLocation, ToolbarItemView, Workspace,
    notifications::{NotificationId, simple_message_notification::MessageNotification},
};
use zenith_local_settings_trust::containment;
use zenith_ui::{ZButton, ZButtonVariant, tokens as T};

use crate::banner::banner_colours;

actions!(
    zenith_trust,
    [
        /// Approves the active repository, which git may then change and run hooks in.
        ApproveRepository,
        /// Hides the read-only strip of the active repository, which stays read-only.
        DismissReadOnlyBanner
    ]
);

const TITLE: &str = "Read-only repository.";
const TEXT: &str = "Read-only repository. This repository appeared where the agent can write. It is read-only until you approve it.";
const UNREADABLE_TITLE: &str = "Read-only repositories.";
const UNREADABLE_TEXT: &str = "Read-only repositories. Zenith can't read its database, so Git is read-only until you restart.";
const APPROVE: &str = "Approve Repository";
const DISMISS: &str = "Dismiss banner (the repository stays read-only)";

/// Work folders whose strip the user dismissed this session. Also touched after an approval, so
/// that every strip looks again.
#[derive(Default)]
struct DismissedRepositories(HashSet<Arc<std::path::Path>>);

impl gpui::Global for DismissedRepositories {}

pub fn init(cx: &mut App) {
    cx.set_global(DismissedRepositories::default());
    cx.observe_new(|workspace: &mut Workspace, window, cx| {
        workspace.register_action(|workspace, _: &ApproveRepository, _, cx| approve(workspace, cx));
        workspace.register_action(|workspace, _: &DismissReadOnlyBanner, _, cx| {
            if let Some(repository) = local_repository(workspace.project(), cx) {
                dismiss(repository.read(cx).work_directory_abs_path.clone(), cx);
            }
        });
        let Some(window) = window else {
            return;
        };
        let project = workspace.project().clone();
        let this = cx.entity().downgrade();
        for pane in workspace.panes().to_vec() {
            attach(&pane, this.clone(), &project, window, cx);
        }
        cx.subscribe_in(&cx.entity(), window, move |_, _, event, window, cx| {
            if let workspace::Event::PaneAdded(pane) = event {
                attach(pane, this.clone(), &project, window, cx);
            }
        })
        .detach();
    })
    .detach();
}

fn attach(
    pane: &Entity<Pane>,
    workspace: WeakEntity<Workspace>,
    project: &Entity<Project>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    pane.update(cx, |pane, cx| {
        pane.toolbar().update(cx, |toolbar, cx| {
            let this = cx.entity().downgrade();
            let banner = cx.new(|cx| ReadOnlyBanner::new(workspace, this, project, cx));
            toolbar.add_item(banner, window, cx);
        });
    });
}

/// The active repository, if git runs in it on this computer.
fn local_repository(project: &Entity<Project>, cx: &App) -> Option<Entity<Repository>> {
    let project = project.read(cx);
    project
        .is_local()
        .then(|| project.active_repository(cx))
        .flatten()
}

fn dismiss(work_directory: Arc<std::path::Path>, cx: &mut App) {
    cx.update_global::<DismissedRepositories, _>(|dismissed, _| {
        dismissed.0.insert(work_directory);
    });
}

fn approve(workspace: &mut Workspace, cx: &mut Context<Workspace>) {
    struct ApprovalFailed;

    let Some(repository) = local_repository(workspace.project(), cx) else {
        return;
    };
    let Some(containment) = containment::handle(cx) else {
        return;
    };
    let (work_directory, paths) = {
        let repository = repository.read(cx);
        let paths: Vec<PathBuf> = [
            &repository.dot_git_abs_path,
            &repository.repository_dir_abs_path,
            &repository.common_dir_abs_path,
        ]
        .map(|path| path.to_path_buf())
        .into();
        (repository.work_directory_abs_path.clone(), paths)
    };
    let approval = cx.background_spawn(async move {
        if !git::zenith_containment::is_contained(&paths[1], &work_directory) {
            return Ok(());
        }
        containment.approve(&paths).await
    });
    cx.spawn(async move |workspace, cx| {
        let result = approval.await;
        workspace
            .update(cx, |workspace, cx| {
                let id = NotificationId::unique::<ApprovalFailed>();
                match result {
                    Ok(()) => workspace.dismiss_toast(&id, cx),
                    Err(error) => {
                        log::error!("approving a repository: {error:#}");
                        let message =
                            SharedString::from(format!("Repository not approved. {error}"));
                        workspace.dismiss_toast(&id, cx);
                        // Like a toast, but a screen reader can read it.
                        workspace.show_notification(id, cx, |cx| {
                            cx.new(|cx| {
                                MessageNotification::new_from_builder(cx, move |_, _| {
                                    div()
                                        .id("zenith-approval-failed")
                                        .role(Role::Alert)
                                        .aria_label(message.clone())
                                        .child(Label::new(message.clone()))
                                        .into_any_element()
                                })
                            })
                        });
                    }
                }
                cx.update_global::<DismissedRepositories, _>(|_, _| {});
            })
            .ok();
    })
    .detach();
}

pub struct ReadOnlyBanner {
    workspace: WeakEntity<Workspace>,
    toolbar: WeakEntity<workspace::Toolbar>,
    project: WeakEntity<Project>,
    /// The active repository's work folder while git is read-only in it.
    read_only: Option<Arc<std::path::Path>>,
    /// Every repository is read-only, and there is nothing to approve.
    database_unreadable: bool,
    check: Task<()>,
    _subscriptions: [Subscription; 2],
}

impl ReadOnlyBanner {
    fn new(
        workspace: WeakEntity<Workspace>,
        toolbar: WeakEntity<workspace::Toolbar>,
        project: &Entity<Project>,
        cx: &mut Context<Self>,
    ) -> Self {
        let git_store = project.read(cx).git_store().clone();
        let subscriptions = [
            // A repository is marked before git first runs in it, so its first update comes later.
            cx.subscribe(&git_store, |this, _, event, cx| {
                if matches!(
                    event,
                    GitStoreEvent::ActiveRepositoryChanged(_)
                        | GitStoreEvent::RepositoryUpdated(_, _, true)
                ) {
                    this.check(cx);
                }
            }),
            cx.observe_global::<DismissedRepositories>(|this, cx| this.check(cx)),
        ];
        let mut this = Self {
            workspace,
            toolbar,
            project: project.downgrade(),
            read_only: None,
            database_unreadable: false,
            check: Task::ready(()),
            _subscriptions: subscriptions,
        };
        this.check(cx);
        this
    }

    fn check(&mut self, cx: &mut Context<Self>) {
        let repository = self
            .project
            .upgrade()
            .and_then(|project| local_repository(&project, cx));
        let Some(repository) = repository else {
            self.check = Task::ready(());
            self.set_read_only(None, cx);
            return;
        };
        let repository = repository.read(cx);
        let git_directory = repository.repository_dir_abs_path.clone();
        let work_directory = repository.work_directory_abs_path.clone();
        if self.read_only.as_ref() != Some(&work_directory) {
            // Never offer to approve one repository under another one's strip.
            self.set_read_only(None, cx);
        }
        let containment = containment::handle(cx);
        self.check = cx.spawn(async move |this, cx| {
            let (read_only, database_unreadable) = cx
                .background_spawn(async move {
                    git::zenith_containment::is_contained(&git_directory, &work_directory)
                        .then(|| {
                            let unreadable = containment.is_some_and(|it| it.is_unreadable());
                            (Some(work_directory), unreadable)
                        })
                        .unwrap_or_default()
                })
                .await;
            this.update(cx, |this, cx| {
                this.database_unreadable = database_unreadable;
                this.set_read_only(read_only, cx)
            })
            .ok();
        });
    }

    fn set_read_only(&mut self, read_only: Option<Arc<std::path::Path>>, cx: &mut Context<Self>) {
        self.read_only = read_only;
        cx.emit(ToolbarItemEvent::ChangeLocation(self.location(cx)));
        cx.notify();
    }

    fn location(&self, cx: &App) -> ToolbarItemLocation {
        let shown = self.read_only.as_ref().is_some_and(|work_directory| {
            !cx.global::<DismissedRepositories>()
                .0
                .contains(work_directory)
        });
        if shown {
            ToolbarItemLocation::Secondary
        } else {
            ToolbarItemLocation::Hidden
        }
    }
}

impl EventEmitter<ToolbarItemEvent> for ReadOnlyBanner {}

impl ToolbarItemView for ReadOnlyBanner {
    fn set_active_pane_item(
        &mut self,
        _: Option<&dyn ItemHandle>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> ToolbarItemLocation {
        self.location(cx)
    }
}

impl Render for ReadOnlyBanner {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (bg, warn) = banner_colours(cx);
        let workspace = self.workspace.clone();
        let work_directory = self.read_only.clone();
        let name = work_directory
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        let (title_text, text) = if self.database_unreadable {
            (UNREADABLE_TITLE, UNREADABLE_TEXT)
        } else {
            (TITLE, TEXT)
        };
        let title = HighlightStyle {
            color: Some(warn),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..Default::default()
        };
        let strip = h_flex()
            .id("zenith-read-only-banner")
            .debug_selector(|| "zenith-read-only-banner".into())
            .role(Role::Status)
            .aria_label(text)
            // Edge to edge under the tabs, over the toolbar's own padding.
            .mx(-ui::DynamicSpacing::Base08.px(cx))
            .min_h(T::H_TAB)
            .px(rems_from_px(12_f32))
            .py(rems_from_px(6_f32))
            .gap(rems_from_px(10_f32))
            .items_center()
            .bg(bg)
            .border_b_1()
            .border_color(cx.theme().status().warning_border)
            .text_size(T::FS_BASE)
            .text_color(cx.theme().colors().text)
            .child(
                Icon::new(IconName::ZenithShield)
                    .size(IconSize::Medium)
                    .color(Color::Custom(warn)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(StyledText::new(text).with_highlights([(0..title_text.len(), title)])),
            )
            .when(!self.database_unreadable, |strip| {
                strip.child(
                    div()
                        .id("zenith-approve-repository-tooltip")
                        .flex_none()
                        .debug_selector(|| "zenith-approve-repository".into())
                        // The strip doesn't say which repository it means.
                        .tooltip(ui::Tooltip::text(name.clone()))
                        .child(
                            ZButton::link("zenith-approve-repository", APPROVE)
                                .on_wash(bg)
                                .aria_label(format!("{APPROVE} {name}"))
                                .on_click(move |_, _, cx| {
                                    workspace.update(cx, approve).ok();
                                }),
                        ),
                )
            })
            .child(
                div()
                    .debug_selector(|| "zenith-read-only-banner-dismiss".into())
                    .child(
                        ZButton::icon_only(
                            "zenith-read-only-banner-dismiss",
                            IconName::Close,
                            DISMISS,
                            ZButtonVariant::Ghost,
                        )
                        .on_click(move |_, _, cx| {
                            if let Some(work_directory) = work_directory.clone() {
                                dismiss(work_directory, cx);
                            }
                        }),
                    ),
            );
        // Takes back the toolbar's padding above and below. As margins of the strip itself they
        // move it, but the toolbar keeps its height. Next to other rows it would cover them.
        let alone = self
            .toolbar
            .upgrade()
            .is_some_and(|toolbar| toolbar.read(cx).zenith_has_single_row());
        let padding = || div().when(alone, |this| this.mt(-ui::DynamicSpacing::Base06.px(cx)));
        v_flex().child(padding()).child(strip).child(padding())
    }
}
