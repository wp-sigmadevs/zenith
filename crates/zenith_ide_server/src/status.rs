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
    /// The MCP-over-HTTP listener could not start (the other transport, if any, is unaffected);
    /// holds a short reason such as "port 52814 in use".
    HttpError(SharedString),
    /// This many agents are connected and approved.
    Connected(usize),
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
        StatusKind::HttpError(why) => (format!("IDE: MCP off, {why}").into(), Tone::Warning),
        StatusKind::Connected(1) => ("IDE: 1 agent connected".into(), Tone::Muted),
        StatusKind::Connected(n) => (format!("IDE: {n} agents connected").into(), Tone::Muted),
        StatusKind::Error(_) => ("IDE server error".into(), Tone::Error),
    })
}

/// What a screen reader adds after the text. A warning that the HTTP listener is off would hide
/// that agents are connected over the other one, and an error of the lock file's listener would
/// hide that the HTTP one runs (`http_port`).
pub fn status_description(
    kind: &StatusKind,
    connected: usize,
    http_port: Option<u16>,
) -> Option<SharedString> {
    let count = (connected > 0).then(|| format!("{connected} connected"));
    match (kind, http_port) {
        (StatusKind::HttpError(_), _) => count.map(Into::into),
        (StatusKind::Error(_), Some(port)) => {
            let listening = format!("MCP over HTTP is listening on port {port}");
            Some(match count {
                Some(count) => format!("{listening}, {count}").into(),
                None => listening.into(),
            })
        }
        _ => None,
    }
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
    pub(crate) connected: usize,
    pub(crate) http_port: Option<u16>,
    _server: Option<Subscription>,
}

impl IdeStatus {
    pub(crate) fn new(server: &Entity<IdeServer>, cx: &mut Context<Self>) -> Self {
        Self {
            kind: server.read(cx).status_kind(),
            connected: server.read(cx).connected(),
            http_port: server.read(cx).http_port(),
            _server: Some(cx.observe(server, |this, server, cx| {
                this.kind = server.read(cx).status_kind();
                this.connected = server.read(cx).connected();
                this.http_port = server.read(cx).http_port();
                cx.notify();
            })),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_kind(kind: StatusKind) -> Self {
        Self {
            kind,
            connected: 0,
            http_port: None,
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
                    .when_some(
                        status_description(&self.kind, self.connected, self.http_port),
                        |this, hint| this.aria_description(hint),
                    )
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
