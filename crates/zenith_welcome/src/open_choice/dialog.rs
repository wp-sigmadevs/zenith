//! The "Open Project" dialog: This Window (default) / New Window / Attach / Cancel, and a
//! "Don't ask again" box that is saved only together with a real choice.

use std::{path::PathBuf, sync::Arc};

use fs::Fs;
use gpui::{App, Context, DismissEvent, EventEmitter, FocusHandle, Focusable, WeakEntity, Window};
use ui::{ToggleState, prelude::*};
use util::paths::PathExt as _;
use workspace::{ModalView, Workspace};

use zenith_ui::{AlertDialog, Tone, ZButton, ZCheckbox};

use super::{Choice, apply};

/// The button Enter presses: the focused one, else (the box, or nothing) This Window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EnterTarget {
    Cancel,
    Attach,
    NewWindow,
    ThisWindow,
}

pub struct OpenProjectDialog {
    paths: Vec<PathBuf>,
    workspace: WeakEntity<Workspace>,
    fs: Arc<dyn Fs>,
    pub(super) remember: bool,
    pub(super) focus_handle: FocusHandle,
    /// "This Window", the default button: where focus lands on open.
    pub(super) default_focus: FocusHandle,
    pub(super) cancel_focus: FocusHandle,
    pub(super) attach_focus: FocusHandle,
    pub(super) new_focus: FocusHandle,
}

impl OpenProjectDialog {
    pub fn new(
        paths: Vec<PathBuf>,
        workspace: WeakEntity<Workspace>,
        fs: Arc<dyn Fs>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let default_focus = cx.focus_handle();
        default_focus.focus(window, cx);
        // The layer that shows this focuses the root; focus still starts on the default button.
        let focus_handle = cx.focus_handle();
        cx.on_focus(&focus_handle, window, |this, window, cx| {
            this.default_focus.focus(window, cx)
        })
        .detach();
        Self {
            paths,
            workspace,
            fs,
            remember: false,
            focus_handle,
            default_focus,
            cancel_focus: cx.focus_handle(),
            attach_focus: cx.focus_handle(),
            new_focus: cx.focus_handle(),
        }
    }

    fn choose(&mut self, choice: Choice, window: &mut Window, cx: &mut Context<Self>) {
        if self.remember {
            let window_setting = choice.content();
            settings::update_settings_file(self.fs.clone(), cx, move |content, _| {
                content
                    .zenith
                    .get_or_insert_default()
                    .open_project
                    .get_or_insert_default()
                    .window = Some(window_setting);
            });
        }
        let paths = std::mem::take(&mut self.paths);
        let workspace = self.workspace.clone();
        cx.emit(DismissEvent);
        window
            .spawn(cx, async move |cx| {
                apply(choice, paths, workspace, cx).await
            })
            .detach();
    }

    pub(super) fn enter_target(&self, window: &Window) -> EnterTarget {
        [
            (&self.cancel_focus, EnterTarget::Cancel),
            (&self.attach_focus, EnterTarget::Attach),
            (&self.new_focus, EnterTarget::NewWindow),
        ]
        .into_iter()
        .find(|(handle, _)| handle.is_focused(window))
        .map_or(EnterTarget::ThisWindow, |(_, target)| target)
    }

    fn body(&self) -> String {
        let names = self
            .paths
            .iter()
            .filter_map(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(", ");
        let places = self
            .paths
            .iter()
            .map(|path| path.compact().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(", ");
        format!("Open “{names}” ({places}) in:")
    }
}

impl ModalView for OpenProjectDialog {
    fn fade_out_background(&self) -> bool {
        true
    }

    fn vertically_centered(&self) -> bool {
        true
    }
}

impl EventEmitter<DismissEvent> for OpenProjectDialog {}

impl Focusable for OpenProjectDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for OpenProjectDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The "↵" hint sits on the button Enter presses: the focused one; with the box focused
        // (Enter chooses This Window there, see `remember`) or nothing, This Window. Every button
        // reserves the hint's space, so the row never shifts when focus moves.
        let enter = self.enter_target(window);
        let choice_button = |id: &'static str,
                             label: &'static str,
                             description: &'static str,
                             tab: isize,
                             focus: &FocusHandle,
                             choice: Choice,
                             target: EnterTarget,
                             cx: &mut Context<Self>| {
            div().debug_selector(|| id.into()).child(
                ZButton::secondary(id, label)
                    .aria_description(description)
                    .medium()
                    .key_hint("↵")
                    .key_hint_hidden(enter != target)
                    .tab_index(tab)
                    .track_focus(focus)
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.choose(choice, window, cx)),
                    ),
            )
        };
        // Space toggles the box; Enter, as in a native dialog, presses the default button, which
        // the hint shows.
        let remember = div()
            .debug_selector(|| "zenith-open-remember".into())
            .capture_action(cx.listener(|this, _: &menu::Confirm, window, cx| {
                this.choose(Choice::ThisWindow, window, cx);
                cx.stop_propagation();
            }))
            .child(
                ZCheckbox::new(
                    "zenith-open-remember-box",
                    if self.remember {
                        ToggleState::Selected
                    } else {
                        ToggleState::Unselected
                    },
                )
                .label("Don't ask again")
                .tab_index(1)
                .on_click(cx.listener(|this, state: &ToggleState, _, cx| {
                    this.remember = *state == ToggleState::Selected;
                    cx.notify();
                })),
            );
        // Left to right is the Tab order; the default answer is rightmost, as in every dialog.
        let dialog = AlertDialog::new(
            "zenith-open-project",
            Tone::Info,
            "Open Project",
            &self.focus_handle,
        )
        .icon(IconName::Folder)
        .wide()
        .message(self.body())
        .child(
            v_flex()
                .pt(px(8.))
                .gap(px(8.))
                .child(h_flex().child(remember))
                .child(
                    Label::new("Attach adds the folder to this window's project tree.")
                        .size(LabelSize::Custom(zenith_ui::tokens::FS_SMALL))
                        .color(Color::Muted),
                ),
        )
        .footer(
            div().debug_selector(|| "zenith-open-cancel".into()).child(
                ZButton::secondary("zenith-open-cancel", "Cancel")
                    .medium()
                    .key_hint("↵")
                    .key_hint_hidden(enter != EnterTarget::Cancel)
                    .tab_index(2)
                    .track_focus(&self.cancel_focus)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
            ),
        )
        .footer(choice_button(
            "zenith-open-attach",
            "Attach",
            "Adds the folder to this window's project tree",
            3,
            &self.attach_focus,
            Choice::Attach,
            EnterTarget::Attach,
            cx,
        ))
        .footer(choice_button(
            "zenith-open-new",
            "New Window",
            "Opens the folder in a new window",
            4,
            &self.new_focus,
            Choice::NewWindow,
            EnterTarget::NewWindow,
            cx,
        ))
        .footer(
            div().debug_selector(|| "zenith-open-this".into()).child(
                ZButton::primary("zenith-open-this", "This Window")
                    .aria_description("Adds the folder and switches to it in this window")
                    .medium()
                    .key_hint("↵")
                    .key_hint_hidden(enter != EnterTarget::ThisWindow)
                    .tab_index(5)
                    .track_focus(&self.default_focus)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.choose(Choice::ThisWindow, window, cx)
                    })),
            ),
        );
        // No `menu::Confirm` handler here: Enter belongs to the focused control (a button presses;
        // the box hands it to This Window, see `remember`). Tab and Shift-Tab are
        // `AlertDialog`'s (`ZenithDialog` context in `assets/keymaps/zenith.json`).
        div()
            .on_action(cx.listener(|_, _: &menu::Cancel, _, cx| cx.emit(DismissEvent)))
            .child(dialog)
    }
}
