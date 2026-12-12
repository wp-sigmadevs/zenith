//! The Restricted Mode strip under the tab bar (UI-09 9.2). It is a secondary toolbar item on
//! every centre pane, shown while the project has a restricted worktree. The only state is
//! `TrustedWorktrees::has_restricted_worktrees`, read every time, plus a session-only "dismissed"
//! set. The Trust button only opens the trust dialog; nothing here trusts a folder, and
//! dismissing never does either.

use collections::HashSet;
use gpui::{
    App, Context, Entity, EntityId, EventEmitter, Hsla, IntoElement, Render, Role, Subscription,
    WeakEntity, Window,
};
use project::{
    trusted_worktrees::{TrustedWorktrees, TrustedWorktreesEvent},
    worktree_store::{WorktreeStore, WorktreeStoreEvent},
};
use ui::{Icon, IconName, IconSize, Label, LabelSize, prelude::*};
use workspace::{
    ItemHandle, Pane, ToolbarItemEvent, ToolbarItemLocation, ToolbarItemView, Workspace,
};
use zenith_ui::{ZButton, ZButtonVariant, tokens as T};

const TEXT: &str = "Restricted Mode: tasks, debugging and project language servers are off until you trust this project.";
const DISMISS: &str = "Dismiss banner (the badge stays)";

/// Worktree stores whose banner the user dismissed this session. Keyed by the store (one per
/// project), so a new project starts with the banner showing, and cleared for a store when a
/// new restricted folder appears in it.
#[derive(Default)]
pub(crate) struct DismissedBanners(pub(crate) HashSet<EntityId>);

impl gpui::Global for DismissedBanners {}

fn is_dismissed(store: EntityId, cx: &App) -> bool {
    cx.try_global::<DismissedBanners>()
        .is_some_and(|dismissed| dismissed.0.contains(&store))
}

/// Adds the banner to every pane's toolbar, current and future. Same wiring as
/// `zenith_external_libraries::banner::init`.
pub fn init(cx: &mut App) {
    cx.set_global(DismissedBanners::default());
    cx.observe_new(|workspace: &mut Workspace, window, cx| {
        let Some(window) = window else {
            return;
        };
        let store = workspace.project().read(cx).worktree_store();
        let this = cx.entity().downgrade();
        for pane in workspace.panes().to_vec() {
            attach(&pane, this.clone(), store.clone(), window, cx);
        }
        cx.subscribe_in(&cx.entity(), window, move |_, _, event, window, cx| {
            if let workspace::Event::PaneAdded(pane) = event {
                attach(pane, this.clone(), store.clone(), window, cx);
            }
        })
        .detach();
    })
    .detach();
}

fn attach(
    pane: &Entity<Pane>,
    workspace: WeakEntity<Workspace>,
    store: Entity<WorktreeStore>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    pane.update(cx, |pane, cx| {
        pane.toolbar().update(cx, |toolbar, cx| {
            let banner = cx.new(|cx| RestrictedBanner::new(workspace, &store, cx));
            toolbar.add_item(banner, window, cx);
        });
    });
}

pub struct RestrictedBanner {
    workspace: WeakEntity<Workspace>,
    worktree_store: WeakEntity<WorktreeStore>,
    _subscriptions: Vec<Subscription>,
}

impl RestrictedBanner {
    fn new(
        workspace: WeakEntity<Workspace>,
        store: &Entity<WorktreeStore>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subscriptions = Vec::new();
        if let Some(trusted) = TrustedWorktrees::try_get_global(cx) {
            let weak_store = store.downgrade();
            subscriptions.push(cx.subscribe(&trusted, move |this, _, event, cx| {
                // A newly restricted folder brings a dismissed banner back (the owner's call).
                if let TrustedWorktreesEvent::Restricted(restricted, _) = event
                    && *restricted == weak_store
                {
                    let id = weak_store.entity_id();
                    if is_dismissed(id, cx) {
                        cx.update_global::<DismissedBanners, _>(|dismissed, _| {
                            dismissed.0.remove(&id);
                        });
                    }
                }
                this.refresh(cx);
            }));
        }
        // Removing the last restricted worktree emits no trust event, so watch the store too.
        // Only the events that add or remove a worktree can change the answer.
        subscriptions.push(cx.subscribe(store, |this, _, event, cx| {
            if matches!(
                event,
                WorktreeStoreEvent::WorktreeAdded(_)
                    | WorktreeStoreEvent::WorktreeRemoved(..)
                    | WorktreeStoreEvent::WorktreeReleased(..)
            ) {
                this.refresh(cx);
            }
        }));
        subscriptions.push(cx.observe_global::<DismissedBanners>(|this, cx| this.refresh(cx)));
        Self {
            workspace,
            worktree_store: store.downgrade(),
            _subscriptions: subscriptions,
        }
    }

    /// The only place the answer is computed, from the trust store each time.
    pub(crate) fn location(&self, cx: &App) -> ToolbarItemLocation {
        let Some(store) = self.worktree_store.upgrade() else {
            return ToolbarItemLocation::Hidden;
        };
        if !is_dismissed(store.entity_id(), cx)
            && TrustedWorktrees::has_restricted_worktrees(&store, cx)
        {
            ToolbarItemLocation::Secondary
        } else {
            ToolbarItemLocation::Hidden
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        cx.emit(ToolbarItemEvent::ChangeLocation(self.location(cx)));
        cx.notify();
    }
}

impl EventEmitter<ToolbarItemEvent> for RestrictedBanner {}

impl ToolbarItemView for RestrictedBanner {
    fn set_active_pane_item(
        &mut self,
        _: Option<&dyn ItemHandle>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> ToolbarItemLocation {
        self.location(cx)
    }
}

/// `(background, text)`: the warning wash composited on the page, so the text colour is
/// checked against the colour that is really painted. Text and icon are at least 4.5:1.
pub(crate) fn banner_colours(cx: &App) -> (Hsla, Hsla) {
    let theme = cx.theme();
    let bg = T::composite(theme.status().warning_background, theme.colors().background);
    (bg, T::readable_on(T::warn_soft(cx), bg))
}

impl Render for RestrictedBanner {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (bg, fg) = banner_colours(cx);
        let workspace = self.workspace.clone();
        let store = self.worktree_store.entity_id();
        h_flex()
            .id("zenith-restricted-banner")
            .debug_selector(|| "zenith-restricted-banner".into())
            .role(Role::Group)
            .aria_label("Restricted Mode")
            .w_full()
            .min_h(T::H_TAB)
            .px_3()
            .py_1()
            .gap_3()
            .items_center()
            .bg(bg)
            .border_b_1()
            .border_color(cx.theme().status().warning_border)
            .child(
                Icon::new(IconName::Warning)
                    .size(IconSize::Small)
                    .color(Color::Custom(fg)),
            )
            .child(
                div().flex_1().min_w_0().child(
                    Label::new(TEXT)
                        .size(LabelSize::Small)
                        .color(Color::Custom(fg)),
                ),
            )
            .child(
                div().debug_selector(|| "zenith-banner-trust".into()).child(
                    ZButton::primary("zenith-banner-trust", "Trust…")
                        .aria_label("Review and trust this project")
                        .on_click(move |_, window, cx| {
                            // Opens the dialog; the dialog's own buttons decide.
                            workspace
                                .update(cx, |workspace, cx| {
                                    workspace.show_worktree_trust_security_modal(true, window, cx)
                                })
                                .ok();
                        }),
                ),
            )
            .child(
                div()
                    .debug_selector(|| "zenith-banner-dismiss".into())
                    .child(
                        ZButton::icon_only(
                            "zenith-banner-dismiss",
                            IconName::Close,
                            DISMISS,
                            ZButtonVariant::Ghost,
                        )
                        .on_click(move |_, _, cx| {
                            cx.update_global::<DismissedBanners, _>(|dismissed, _| {
                                dismissed.0.insert(store);
                            });
                        }),
                    ),
            )
    }
}
