//! The settings sync icon in the status bar (plan UI-56 56.5e-1) and its one action.
//!
//! The icon shows `SettingsSync`'s status and is hidden while sync is off. A click, Enter on the
//! focused icon and the palette send [`SyncNow`] while the status is ready, synced or syncing: sync
//! when the session is ready, otherwise try to get it ready again. Every other status sends
//! [`Open`], which shows the Settings Sync dialog (56.6a).
use gpui::{Action as _, App, Context, Entity, SharedString, Subscription, Window, actions};
use ui::{ButtonLike, Color, IconName, IconSize, Tooltip, prelude::*};
use workspace::{HideStatusItem, StatusItemView, Workspace, item::ItemHandle};
use zenith_ui::StatusIcon;

use crate::{GlobalSettingsSync, NeedsYou, SettingsSync, Status};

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
    /// An embedded icon path, e.g. `icons/zenith_cloud_sync.svg`.
    pub(crate) icon: SharedString,
    pub(crate) color: Color,
    pub(crate) spin: bool,
    pub(crate) label: String,
    /// What a click does, for the screen reader (the description of the button).
    pub(crate) hint: &'static str,
    /// A click sends [`Open`] (the dialog) instead of [`SyncNow`].
    pub(crate) opens: bool,
}

/// The status-bar words of a calm status show from this window width up; below it the icon
/// stands alone (see [`text_always`]).
pub(crate) const TEXT_MIN_WIDTH: Pixels = px(900.);

/// The cloud icon of a session that is on and healthy (Lucide cloud-sync, `assets/icons`).
const CLOUD_SYNC: &str = "icons/zenith_cloud_sync.svg";

/// Problems keep their words at every width: their glyphs alone are hard to see in a light theme.
/// Only the calm states (syncing, on, synced) drop the words in a narrow window.
pub(crate) fn text_always(status: &Status) -> bool {
    matches!(
        status,
        Status::NeedsYou(_) | Status::RateLimited(_) | Status::Failed(_)
    )
}

/// The few words beside the icon; the tooltip has the full sentence. `None` while sync is off.
pub(crate) fn text(status: &Status) -> Option<String> {
    let text = match status {
        Status::Off => return None,
        Status::Syncing => "Syncing…".to_string(),
        Status::Ready => "Sync on".to_string(),
        Status::Synced(time) => format!("Synced {time}"),
        Status::NeedsYou(NeedsYou::SignIn | NeedsYou::SignInAgain) => "Sync: sign in".to_string(),
        Status::NeedsYou(_) => "Sync: needs you".to_string(),
        Status::RateLimited(_) => "Sync paused".to_string(),
        Status::Failed(_) => "Sync failed".to_string(),
    };
    Some(text)
}

/// What a screen reader says for the item: it starts with the visible [`text`] (WCAG 2.5.3, label
/// in name) and then says what the status means. The tooltip keeps its own wording. `None` while
/// sync is off.
pub(crate) fn aria_label(status: &Status) -> Option<SharedString> {
    // The reason after the "Settings sync ...: " lead of the tooltip, e.g. "resolve a sync conflict".
    let detail = || {
        status
            .tooltip()
            .and_then(|tip| tip.split_once(": ").map(|(_, detail)| detail.to_owned()))
            .unwrap_or_default()
    };
    let label = match status {
        Status::Off => return None,
        Status::Syncing => "Syncing… your settings".to_string(),
        Status::Ready => "Sync on: settings sync is running".to_string(),
        Status::Synced(time) => format!("Synced {time}: settings are up to date"),
        Status::NeedsYou(NeedsYou::SignIn) => "Sync: sign in with GitHub".to_string(),
        Status::NeedsYou(NeedsYou::SignInAgain) => "Sync: sign in to GitHub again".to_string(),
        Status::NeedsYou(_) => {
            let detail = detail();
            let mut chars = detail.chars();
            let lowered = chars
                .next()
                .map(|first| first.to_lowercase().chain(chars).collect::<String>())
                .unwrap_or_default();
            format!("Sync: needs you, {lowered}")
        }
        Status::RateLimited(_) => format!("Sync paused: {}", detail()),
        Status::Failed(_) => format!("Sync failed: {}", detail()),
    };
    Some(label.into())
}

/// The title-bar button for this status. While sync is off it invites the user to sign in.
pub(crate) fn title_look_for(status: &Status) -> StatusIcon {
    match look(status) {
        // One shape while all is well, so the button is easy to find; the label still says which.
        Some(look) if matches!(status, Status::Ready | Status::Synced(_)) => StatusIcon {
            path: IconName::Person.path().into(),
            color: Color::Default,
            spin: false,
            label: look.label.into(),
        },
        Some(look) => StatusIcon {
            path: look.icon,
            color: look.color,
            spin: look.spin,
            label: look.label.into(),
        },
        None => StatusIcon {
            path: IconName::Person.path().into(),
            color: Color::Default,
            spin: false,
            label: "Sign in to Settings Sync".into(),
        },
    }
}

/// What the title bar draws: `None` until the session exists (no sync in this build or the state
/// folder is unusable). Read at render time, so gpui repaints the title bar when the status changes.
pub fn title_look(cx: &App) -> Option<StatusIcon> {
    let sync = cx.try_global::<GlobalSettingsSync>()?;
    Some(title_look_for(sync.0.read(cx).status()))
}

/// `None` while sync is off: nothing is drawn.
pub(crate) fn look(status: &Status) -> Option<Look> {
    let label = status.tooltip()?;
    const SYNC: &str = "Press to sync now";
    const OPEN: &str = "Press to open Settings Sync";
    let (icon, color, spin, hint) = match status {
        Status::Off => return None,
        Status::Syncing => (
            IconName::ArrowCircle.path().into(),
            Color::Accent,
            true,
            SYNC,
        ),
        Status::Ready | Status::Synced(_) => (CLOUD_SYNC.into(), Color::Muted, false, SYNC),
        Status::NeedsYou(_) | Status::RateLimited(_) => {
            (IconName::Warning.path().into(), Color::Warning, false, OPEN)
        }
        Status::Failed(_) => (IconName::XCircle.path().into(), Color::Error, false, OPEN),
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (look, words, spoken, always) =
            self.sync
                .as_ref()
                .map_or((None, None, None, false), |sync| {
                    let status = sync.read(cx).status();
                    (
                        look(status),
                        text(status),
                        aria_label(status),
                        text_always(status),
                    )
                });
        let show_text = window.viewport_size().width >= TEXT_MIN_WIDTH;
        // A flex row, so the selector box below is as wide as the icon, not the whole window.
        h_flex().when_some(look, |this, look| {
            let icon = StatusIcon {
                path: look.icon.clone(),
                color: look.color,
                spin: look.spin,
                label: look.label.clone().into(),
            }
            .render(IconSize::Small);
            let (tip, hint) = (look.label.clone(), look.hint);
            let opens = look.opens;
            this.child(
                div()
                    .debug_selector(|| "zenith-settings-sync-status".into())
                    .child(
                        ButtonLike::new("zenith-settings-sync-status")
                            .tab_index(0isize)
                            .aria_label(spoken.unwrap_or_else(|| look.label.clone().into()))
                            .aria_description(look.hint)
                            .child(h_flex().gap_1().child(icon).when_some(
                                words.filter(|_| show_text || always),
                                |this, words| {
                                    this.child(
                                        div()
                                            .debug_selector(|| "zenith-settings-sync-text".into())
                                            .child(
                                                Label::new(words)
                                                    .size(LabelSize::Small)
                                                    .color(Color::Muted),
                                            ),
                                    )
                                },
                            ))
                            .tooltip(move |_, cx| Tooltip::with_meta(tip.clone(), None, hint, cx))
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
