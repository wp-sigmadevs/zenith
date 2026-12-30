//! The question "may this program connect?": one modal over the workspace that follows the
//! server's queue of waiting clients. It closes only through an answer (Allow until quit,
//! Always allow, Deny, Esc) or when nobody is waiting any more; a click outside or another modal
//! cannot dismiss it.

use crate::{consent::Consent, server::IdeServer};
use gpui::{
    App, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Role,
    SharedString, Stateful, Subscription, Window,
};
use project::Project;
use std::time::{Duration, Instant};
use ui::prelude::*;
use workspace::{DismissDecision, ModalView, Workspace};
use zenith_ui::{AlertDialog, Tone, ZButton, tokens};

/// How long the two Allow buttons ignore input after a client is shown, so a key or click
/// meant for what was on screen before cannot approve a program whose name was not read yet.
/// Deny and Esc always work.
const INPUT_GUARD: Duration = Duration::from_millis(500);

/// Shows the modal for `front` unless it is already open. A modal that refuses to close keeps
/// the way blocked; `ApproveConnection` tries again.
pub(crate) fn open(
    workspace: &mut Workspace,
    server: &Entity<IdeServer>,
    front: (u64, SharedString),
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    // `toggle_modal` of the type that is open would hide it.
    if workspace.active_modal::<ConsentModal>(cx).is_some() {
        return;
    }
    let server = server.clone();
    let project = workspace.project().clone();
    workspace.toggle_modal(window, cx, move |window, cx| {
        ConsentModal::new(server, front, project, window, cx)
    });
}

pub(crate) struct ConsentModal {
    server: Entity<IdeServer>,
    project: Entity<Project>,
    /// The waiting client asked about: its decision id and name. `None` once answered or gone,
    /// which is what lets the modal close.
    current: Option<(u64, SharedString)>,
    /// When `current` was last put on screen (executor clock, so tests can move it).
    shown_at: Instant,
    /// True for the one frame in which focus rests on the dialog itself after a swap.
    swapping: bool,
    focus_handle: FocusHandle,
    pub(crate) allow_once_focus: FocusHandle,
    pub(crate) always_focus: FocusHandle,
    pub(crate) deny_focus: FocusHandle,
    _follow: Subscription,
}

impl ConsentModal {
    // Built while the server is being updated: this only subscribes to it and never reads it.
    fn new(
        server: Entity<IdeServer>,
        front: (u64, SharedString),
        project: Entity<Project>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let deny_focus = cx.focus_handle();
        // Focus starts on Deny so a stray Enter can never grant access.
        deny_focus.focus(window, cx);
        // The layer that shows this focuses the root; focus still starts on Deny.
        let focus_handle = cx.focus_handle();
        cx.on_focus(&focus_handle, window, |this, window, cx| {
            if !this.swapping {
                this.deny_focus.focus(window, cx)
            }
        })
        .detach();
        let follow = cx.observe_in(&server, window, |this, _, window, cx| {
            this.follow(window, cx)
        });
        Self {
            server,
            project,
            current: Some(front),
            shown_at: cx.background_executor().now(),
            swapping: false,
            focus_handle,
            allow_once_focus: cx.focus_handle(),
            always_focus: cx.focus_handle(),
            deny_focus,
            _follow: follow,
        }
    }

    /// Shows whoever waits first now; closes when nobody does.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let front = self.server.read(cx).pending_front();
        match (front, &self.current) {
            (None, None) => {}
            (None, Some(_)) => {
                self.current = None;
                cx.emit(DismissEvent);
            }
            (Some((id, _)), Some((shown, _))) if id == *shown => {}
            (Some(front), previous) => {
                let swapped = previous.is_some();
                self.current = Some(front);
                self.shown_at = cx.background_executor().now();
                if swapped {
                    // Focus already sits on Deny, so moving it there says nothing: rest
                    // on the dialog for a frame, which makes a screen reader read its title and
                    // description again.
                    self.swapping = true;
                    self.focus_handle.focus(window, cx);
                    cx.on_next_frame(window, |this, window, cx| {
                        this.swapping = false;
                        this.deny_focus.focus(window, cx);
                    });
                } else {
                    self.deny_focus.focus(window, cx);
                }
                cx.notify();
            }
        }
    }

    /// Hands the answer to the server; `follow` then closes or swaps the modal.
    fn choose(&mut self, consent: Consent, window: &mut Window, cx: &mut Context<Self>) {
        let too_early = cx.background_executor().now().duration_since(self.shown_at) < INPUT_GUARD;
        if consent != Consent::Denied && too_early {
            return;
        }
        if let Some((id, _)) = self.current {
            self.server
                .update(cx, |server, cx| server.decide(id, consent, cx));
        }
        // A stale answer changes nothing in the server, so look again here.
        self.follow(window, cx);
    }

    fn roots(&self, cx: &App) -> Vec<String> {
        let mut names: Vec<String> = self
            .project
            .read(cx)
            .visible_worktrees(cx)
            .map(|worktree| {
                let path = worktree.read(cx).abs_path();
                path.file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    }

    #[cfg(test)]
    pub(crate) fn title(&self) -> Option<SharedString> {
        self.current
            .as_ref()
            .map(|(_, name)| format!("{name} wants to connect").into())
    }
}

impl ModalView for ConsentModal {
    /// Only an answer (or an empty queue) closes it: `current` is `None` then.
    fn on_before_dismiss(&mut self, _: &mut Window, _: &mut Context<Self>) -> DismissDecision {
        DismissDecision::Dismiss(self.current.is_none())
    }

    fn fade_out_background(&self) -> bool {
        true
    }

    fn vertically_centered(&self) -> bool {
        true
    }
}

impl EventEmitter<DismissEvent> for ConsentModal {}

impl Focusable for ConsentModal {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// One line of what the program can or cannot do. The mark differs in shape as well as colour.
fn capability(id: &'static str, allowed: bool, text: &'static str) -> impl IntoElement {
    let (icon, color, state) = if allowed {
        (IconName::Check, Color::Success, "will")
    } else {
        (IconName::Close, Color::Error, "will not")
    };
    h_flex()
        .id(id)
        .role(Role::ListItem)
        .aria_label(format!("It {state} be able to: {text}"))
        .gap(px(8.))
        .child(Icon::new(icon).size(IconSize::Small).color(color))
        .child(
            // Without `min_w_0` the line is as wide as its text and never wraps.
            div()
                .flex_1()
                .min_w_0()
                .debug_selector(move || format!("{id}-text"))
                .child(Label::new(text).size(LabelSize::Custom(tokens::FS_SMALL))),
        )
}

/// A group's title, shown in capitals; assistive technology gets `spoken`.
fn heading(id: &'static str, text: &'static str, spoken: &'static str) -> impl IntoElement {
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(3)
        .aria_label(spoken)
        .child(
            Label::new(text)
                .size(LabelSize::Custom(tokens::FS_SMALL))
                .color(Color::Muted)
                .weight(FontWeight::SEMIBOLD),
        )
}

/// A group of capability lines, announced as a list.
fn group(id: &'static str, spoken: &'static str) -> Stateful<Div> {
    v_flex()
        .id(id)
        .role(Role::List)
        .aria_label(spoken)
        .gap(px(6.))
}

impl Render for ConsentModal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self
            .current
            .as_ref()
            .map_or_else(|| "A program".into(), |(_, name)| name.clone());
        let roots = self.roots(cx);
        let project = if roots.is_empty() {
            "No folder is open, so Always allow is not saved.".to_string()
        } else {
            format!("Project {}.", roots.join(", "))
        };
        let message = format!(
            "{project} The name is reported by the program; Zenith cannot verify it. \"Allow \
             until quit\" lasts until the IDE server is turned off or Zenith quits."
        );
        let dialog = AlertDialog::new(
            "zenith-ide-consent",
            Tone::Info,
            format!("{name} wants to connect"),
            &self.focus_handle,
        )
        .wide()
        .message(message)
        .child(
            v_flex()
                .pt(px(8.))
                .gap(px(6.))
                .child(heading(
                    "zenith-ide-can-heading",
                    "IT WILL BE ABLE TO",
                    "It will be able to",
                ))
                .child(
                    group("zenith-ide-can-list", "It will be able to")
                        .child(capability(
                            "zenith-ide-can-selection",
                            true,
                            "See your current selection, also in scratches, and open project files",
                        ))
                        .child(capability(
                            "zenith-ide-can-folders",
                            true,
                            "List workspace folders",
                        )),
                )
                .child(div().pt(px(4.)).child(heading(
                    "zenith-ide-cannot-heading",
                    "IT WILL NOT BE ABLE TO",
                    "It will not be able to",
                )))
                .child(
                    group("zenith-ide-cannot-list", "It will not be able to").child(capability(
                        "zenith-ide-cannot-run",
                        false,
                        "Run tasks or terminal commands",
                    )),
                ),
        )
        .footer(
            div()
                .debug_selector(|| "zenith-ide-allow-once".into())
                .child(
                    ZButton::secondary("zenith-ide-allow-once", "Allow until quit")
                        .medium()
                        .tab_index(1)
                        .track_focus(&self.allow_once_focus)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.choose(Consent::AllowedOnce, window, cx)
                        })),
                ),
        )
        .footer(
            div()
                .debug_selector(|| "zenith-ide-allow-always".into())
                .child(
                    ZButton::primary("zenith-ide-allow-always", "Always allow for this project")
                        .medium()
                        .tab_index(2)
                        .track_focus(&self.always_focus)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.choose(Consent::AllowedAlways, window, cx)
                        })),
                ),
        )
        .footer(
            div().debug_selector(|| "zenith-ide-deny".into()).child(
                ZButton::ghost("zenith-ide-deny", "Deny")
                    .medium()
                    .key_hint("Esc")
                    .tab_index(3)
                    .track_focus(&self.deny_focus)
                    .on_click(
                        cx.listener(|this, _, window, cx| this.choose(Consent::Denied, window, cx)),
                    ),
            ),
        );
        // Esc denies. Enter belongs to the focused button; Tab is `AlertDialog`'s.
        div()
            .on_action(cx.listener(|this, _: &menu::Cancel, window, cx| {
                this.choose(Consent::Denied, window, cx)
            }))
            .child(dialog)
    }
}
