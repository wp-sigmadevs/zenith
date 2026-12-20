//! The settings sync icon in the status bar (plan UI-56 56.5e-1) and its one action.
//!
//! The icon shows `SettingsSync`'s status and is hidden while sync is off. A click, Enter on the
//! focused icon and the palette send [`SyncNow`] while the status is ready, synced or syncing: sync
//! when the session is ready, otherwise try to get it ready again. Every other status sends
//! [`Open`], which shows the Settings Sync dialog (56.6a).
use gpui::{Action as _, App, Context, Entity, Subscription, Window, actions};
use ui::{
    ButtonLike, Color, CommonAnimationExt as _, Icon, IconName, IconSize, Tooltip, prelude::*,
};
use workspace::{HideStatusItem, StatusItemView, Workspace, item::ItemHandle};

use crate::{GlobalSettingsSync, SettingsSync, Status};

#[cfg(test)]
mod tests;

actions!(
    zenith_settings_sync,
    [
        /// Syncs settings now, or tries again when sync has stopped.
        SyncNow,
        /// Opens Settings Sync: turn sync on, sign in with GitHub and see what sync needs from you.
        Open,
        /// Changes the sync passphrase: opens the Settings Sync form that re-encrypts the synced
        /// copy under a new passphrase. Does nothing unless sync is on and signed in.
        ChangePassphrase
    ]
);

/// How one status is drawn. The text is the tooltip, so the screen reader and the hover agree.
#[derive(Debug, PartialEq)]
pub(crate) struct Look {
    pub(crate) icon: IconName,
    pub(crate) color: Color,
    pub(crate) spin: bool,
    pub(crate) label: String,
    /// What a click does, for the screen reader (the description of the button).
    pub(crate) hint: &'static str,
    /// A click sends [`Open`] (the dialog) instead of [`SyncNow`].
    pub(crate) opens: bool,
}

/// `None` while sync is off: nothing is drawn.
pub(crate) fn look(status: &Status) -> Option<Look> {
    let label = status.tooltip()?;
    const SYNC: &str = "Press to sync now";
    const OPEN: &str = "Press to open Settings Sync";
    let (icon, color, spin, hint) = match status {
        Status::Off => return None,
        Status::Syncing => (IconName::ArrowCircle, Color::Accent, true, SYNC),
        Status::Ready | Status::Synced(_) => (IconName::Check, Color::Muted, false, SYNC),
        Status::NeedsYou(_) | Status::RateLimited(_) => {
            (IconName::Warning, Color::Warning, false, OPEN)
        }
        Status::Failed(_) => (IconName::XCircle, Color::Error, false, OPEN),
    };
    Some(Look {
        icon,
        color,
        spin,
        label,
        hint,
        opens: hint == OPEN,
    })
}

/// gpui already repaints a view when an entity it read in `render` notifies; the observer makes
/// the repaint explicit so it does not depend on that tracking.
pub struct SyncStatusItem {
    sync: Option<Entity<SettingsSync>>,
    _observe: Option<Subscription>,
}

impl SyncStatusItem {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let sync = cx
            .try_global::<GlobalSettingsSync>()
            .map(|global| global.0.clone());
        let observe = sync
            .as_ref()
            .map(|sync| cx.observe(sync, |_, _, cx| cx.notify()));
        Self {
            sync,
            _observe: observe,
        }
    }
}

impl Render for SyncStatusItem {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = self
            .sync
            .as_ref()
            .and_then(|sync| look(sync.read(cx).status()));
        // A flex row, so the selector box below is as wide as the icon, not the whole window.
        h_flex().when_some(look, |this, look| {
            let icon = Icon::new(look.icon).size(IconSize::Small).color(look.color);
            let icon = if look.spin {
                icon.with_rotate_animation(2).into_any_element()
            } else {
                icon.into_any_element()
            };
            let tip = look.label.clone();
            let opens = look.opens;
            this.child(
                div()
                    .debug_selector(|| "zenith-settings-sync-status".into())
                    .child(
                        ButtonLike::new("zenith-settings-sync-status")
                            .tab_index(0isize)
                            .aria_label(look.label)
                            .aria_description(look.hint)
                            .child(icon)
                            .tooltip(Tooltip::text(tip))
                            .on_click(move |_, window, cx| {
                                let action = if opens {
                                    Open.boxed_clone()
                                } else {
                                    SyncNow.boxed_clone()
                                };
                                window.dispatch_action(action, cx)
                            }),
                    ),
            )
        })
    }
}

impl StatusItemView for SyncStatusItem {
    fn set_active_pane_item(
        &mut self,
        _: Option<&dyn ItemHandle>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) {
    }

    /// The icon follows `zenith.sync.enabled`; it has no setting of its own.
    fn hide_setting(&self, _: &App) -> Option<HideStatusItem> {
        None
    }
}

/// Registers `SyncNow`, `Open` and `ChangePassphrase` and adds the icon to every workspace's status bar.
pub(crate) fn init(cx: &mut App) {
    cx.on_action(|_: &SyncNow, cx| {
        if let Some(sync) = cx.try_global::<GlobalSettingsSync>().map(|g| g.0.clone()) {
            sync.update(cx, |sync, cx| sync.sync_now_or_retry(cx));
        }
    });
    cx.observe_new(|workspace: &mut Workspace, window, cx| {
        let Some(window) = window else { return };
        workspace.register_action(|workspace, _: &Open, window, cx| {
            crate::dialog::open(workspace, window, cx)
        });
        workspace.register_action(|workspace, _: &ChangePassphrase, window, cx| {
            crate::dialog::open_change_passphrase(workspace, window, cx)
        });
        let item = cx.new(SyncStatusItem::new);
        workspace
            .status_bar()
            .update(cx, |bar, cx| bar.add_right_item(item, window, cx));
    })
    .detach();
}
