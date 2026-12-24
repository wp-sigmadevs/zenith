//! The amber "Restricted" badge at the start of the status bar (UI-09 9.2). It cannot be hidden
//! and is not clickable: the banner and the dialog are where trust is decided. The state is read
//! from the trust store in `render`; the subscriptions only repaint.

use gpui::{App, Context, IntoElement, Render, Role, Subscription, WeakEntity, Window};
use project::{
    trusted_worktrees::{TrustedWorktrees, TrustedWorktreesEvent},
    worktree_store::{WorktreeStore, WorktreeStoreEvent},
};
use ui::prelude::*;
use workspace::{HideStatusItem, StatusItemView, Workspace, item::ItemHandle};
use zenith_ui::{Badge, Tone};

pub(crate) fn init(cx: &mut App) {
    cx.observe_new(|workspace: &mut Workspace, window, cx| {
        let Some(window) = window else { return };
        let store = workspace.project().read(cx).worktree_store();
        let item = cx.new(|cx| RestrictedStatus::new(store.downgrade(), cx));
        workspace
            .status_bar()
            .update(cx, |bar, cx| bar.add_left_item(item, window, cx));
    })
    .detach();
}

pub struct RestrictedStatus {
    worktree_store: WeakEntity<WorktreeStore>,
    _subscriptions: Vec<Subscription>,
}

impl RestrictedStatus {
    fn new(worktree_store: WeakEntity<WorktreeStore>, cx: &mut Context<Self>) -> Self {
        let mut subscriptions = Vec::new();
        if let Some(trusted) = TrustedWorktrees::try_get_global(cx) {
            subscriptions
                .push(cx.subscribe(&trusted, |_, _, _: &TrustedWorktreesEvent, cx| cx.notify()));
        }
        if let Some(store) = worktree_store.upgrade() {
            subscriptions.push(cx.subscribe(&store, |_, _, event, cx| {
                if matches!(
                    event,
                    WorktreeStoreEvent::WorktreeAdded(_)
                        | WorktreeStoreEvent::WorktreeRemoved(..)
                        | WorktreeStoreEvent::WorktreeReleased(..)
                ) {
                    cx.notify()
                }
            }));
        }
        Self {
            worktree_store,
            _subscriptions: subscriptions,
        }
    }
}

impl Render for RestrictedStatus {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let restricted = self
            .worktree_store
            .upgrade()
            .is_some_and(|store| TrustedWorktrees::has_restricted_worktrees(&store, cx));
        // The id and role live on the badge only, so a trusted project adds nothing to the bar.
        div().when(restricted, |this| {
            this.child(
                div()
                    .id("zenith-restricted-status")
                    .debug_selector(|| "zenith-restricted-status".into())
                    .role(Role::Status)
                    .aria_label("Restricted Mode")
                    .child(Badge::new("Restricted", Tone::Warn)),
            )
        })
    }
}

impl StatusItemView for RestrictedStatus {
    fn set_active_pane_item(
        &mut self,
        _: Option<&dyn ItemHandle>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) {
    }

    fn hide_setting(&self, _: &App) -> Option<HideStatusItem> {
        None
    }
}
