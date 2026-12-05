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
        // Enter presses the focused control and nothing else: the "↵" hint belongs to This Window
        // only while it has focus. Its space is always reserved, so the row never shifts.
        let this_focused = self.default_focus.is_focused(window);
        let choice_button = |id: &'static str,
                             label: &'static str,
                             description: &'static str,
                             tab: isize,
                             focus: &FocusHandle,
                             choice: Choice,
                             cx: &mut Context<Self>| {
            div().debug_selector(|| id.into()).child(
                ZButton::secondary(id, label)
                    .aria_description(description)
                    .medium()
                    .tab_index(tab)
                    .track_focus(focus)
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.choose(choice, window, cx)),
                    ),
            )
        };
        let remember = div()
            .debug_selector(|| "zenith-open-remember".into())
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
            cx,
        ))
        .footer(choice_button(
            "zenith-open-new",
            "New Window",
            "Opens the folder in a new window",
            4,
            &self.new_focus,
            Choice::NewWindow,
            cx,
        ))
        .footer(
            div().debug_selector(|| "zenith-open-this".into()).child(
                ZButton::primary("zenith-open-this", "This Window")
                    .aria_description("Adds the folder and switches to it in this window")
                    .medium()
                    .key_hint("↵")
                    .key_hint_hidden(!this_focused)
                    .tab_index(5)
                    .track_focus(&self.default_focus)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.choose(Choice::ThisWindow, window, cx)
                    })),
            ),
        );
        // No `menu::Confirm` handler here: Enter belongs to the focused control (a button presses,
        // the box toggles), so it can never choose a window by accident. Tab and Shift-Tab are
        // `AlertDialog`'s (`ZenithDialog` context in `assets/keymaps/zenith.json`).
        div()
            .on_action(cx.listener(|_, _: &menu::Cancel, _, cx| cx.emit(DismissEvent)))
            .child(dialog)
    }
}
