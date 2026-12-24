//! Status-bar line for the IDE server: hidden while it is off, otherwise one short sentence.

use crate::{ApproveConnection, server::IdeServer};
use gpui::{Entity, Hsla, Role, SharedString, Subscription};
use theme::ActiveTheme as _;
use ui::prelude::*;
use workspace::{HideStatusItem, StatusItemView, item::ItemHandle};
use zenith_ui::ZTooltip;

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

/// The text and tone of the status item; `None` hides it. Plain words, no ports or ids: those go
/// in `status_tooltip`.
pub fn status_text(kind: &StatusKind) -> Option<(SharedString, Tone)> {
    Some(match kind {
        StatusKind::Off => return None,
        StatusKind::Listening { .. } => ("Agents: ready".into(), Tone::Muted),
        StatusKind::Pending(name) => (format!("Agents: approve {name}").into(), Tone::Warning),
        StatusKind::HttpError(_) => ("Agents: MCP off".into(), Tone::Warning),
        StatusKind::Connected(1) => ("Agents: 1 connected".into(), Tone::Muted),
        StatusKind::Connected(n) => (format!("Agents: {n} connected").into(), Tone::Muted),
        StatusKind::Error(_) => ("Agents: server error".into(), Tone::Error),
    })
}

/// The details behind the short text: the port, the reason, what to do next.
pub fn status_tooltip(kind: &StatusKind) -> Option<SharedString> {
    Some(match kind {
        StatusKind::Off => return None,
        StatusKind::Listening { port } => format!(
            "IDE server on 127.0.0.1:{port}. Run `claude` in the terminal and type /ide to connect."
        )
        .into(),
        StatusKind::Pending(name) => {
            format!("{name} wants to connect to the IDE server. Click to review the request.")
                .into()
        }
        StatusKind::HttpError(why) => format!(
            "MCP over HTTP could not start: {why}. Agents that connect another way still work."
        )
        .into(),
        StatusKind::Connected(1) => "1 agent is connected to the IDE server.".into(),
        StatusKind::Connected(n) => format!("{n} agents are connected to the IDE server.").into(),
        StatusKind::Error(why) => {
            format!("The IDE server failed: {why}. Agents cannot connect.").into()
        }
    })
}

/// What a screen reader reads after the label: the tooltip's details, then `status_description`.
pub(crate) fn status_hint(
    kind: &StatusKind,
    connected: usize,
    http_port: Option<u16>,
) -> Option<SharedString> {
    match (
        status_tooltip(kind),
        status_description(kind, connected, http_port),
    ) {
        (Some(tip), Some(more)) => Some(format!("{tip} {more}").into()),
        (tip, more) => tip.or(more),
    }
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
                        status_hint(&self.kind, self.connected, self.http_port),
                        |this, hint| this.aria_description(hint),
                    )
                    .when_some(status_tooltip(&self.kind), |this, tip| {
                        this.tooltip(ZTooltip::text(tip))
                    })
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
