//! Status-bar line for the IDE server: hidden while it is off, otherwise one short sentence.

use crate::{ApproveConnection, server::IdeServer};
use gpui::{Entity, Hsla, Role, SharedString, Subscription};
use theme::ActiveTheme as _;
use ui::prelude::*;
use workspace::{HideStatusItem, StatusItemView, item::ItemHandle};

/// What the server is doing, as far as the status bar cares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatusKind {
    Off,
    Listening {
        port: u16,
    },
    /// A client waits for the user's consent; holds its reported name.
    Pending(SharedString),
    Connected,
    Error(SharedString),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Muted,
    Warning,
    Error,
}

/// The text and tone of the status item; `None` hides it.
pub fn status_text(kind: &StatusKind) -> Option<(SharedString, Tone)> {
    Some(match kind {
        StatusKind::Off => return None,
        StatusKind::Listening { port } => (format!("IDE :{port} listening").into(), Tone::Muted),
        StatusKind::Pending(name) => (format!("IDE: approve {name}").into(), Tone::Warning),
        StatusKind::Connected => ("IDE: Claude Code".into(), Tone::Muted),
        StatusKind::Error(_) => ("IDE server error".into(), Tone::Error),
    })
}

pub(crate) fn tone_color(tone: Tone, cx: &App) -> Hsla {
    match tone {
        Tone::Muted => cx.theme().colors().text_muted,
        Tone::Warning => cx.theme().status().warning,
        Tone::Error => cx.theme().status().error,
    }
}

pub struct IdeStatus {
    pub(crate) kind: StatusKind,
    _server: Option<Subscription>,
}

impl IdeStatus {
    pub(crate) fn new(server: &Entity<IdeServer>, cx: &mut Context<Self>) -> Self {
        Self {
            kind: server.read(cx).status_kind(),
            _server: Some(cx.observe(server, |this, server, cx| {
                this.kind = server.read(cx).status_kind();
                cx.notify();
            })),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_kind(kind: StatusKind) -> Self {
        Self {
            kind,
            _server: None,
        }
    }
}

impl Render for IdeStatus {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let waiting = matches!(self.kind, StatusKind::Pending(_));
        div().when_some(status_text(&self.kind), |this, (text, tone)| {
            this.child(
                div()
                    .id("zenith-ide-status")
                    .debug_selector(|| "zenith-ide-status".into())
                    .role(if waiting { Role::Button } else { Role::Status })
                    .aria_label(text.clone())
                    // Only while a client waits: a click asks the question (the same action as
                    // the palette's "approve connection").
                    .when(waiting, |this| {
                        // A tab stop: Enter and Space on it click it, like the mouse.
                        this.tab_index(0)
                            .cursor_pointer()
                            .on_click(|_, window, cx| {
                                window.dispatch_action(Box::new(ApproveConnection), cx)
                            })
                    })
                    .child(
                        Label::new(text)
                            .size(LabelSize::Small)
                            .color(Color::Custom(tone_color(tone, cx))),
                    ),
            )
        })
    }
}

impl StatusItemView for IdeStatus {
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
