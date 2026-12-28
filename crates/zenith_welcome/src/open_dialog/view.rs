use std::{ops::Range, path::Path, sync::Arc, time::Duration};

use editor::{Editor, EditorEvent};
use fs::Fs;
use futures::{FutureExt as _, pin_mut, select_biased};
use gpui::{
    App, BoxShadow, ClickEvent, Context, DismissEvent, Entity, EventEmitter, FocusHandle,
    Focusable, FontWeight, MouseButton, Role, ScrollStrategy, SharedString, Subscription, Task,
    TextStyleRefinement, UniformListScrollHandle, WeakEntity, Window, uniform_list,
};
use project::DirectoryLister;
use ui::{ToggleState, prelude::*};
use util::paths::PathExt as _;
use workspace::{AppState, DismissDecision, ModalView, OpenPathPromptMode, Workspace};
use zenith_ui::{
    Badge, DIALOG_CONTEXT, FocusNextControl, FocusPreviousControl, Skeleton, ZButton, ZCheckbox,
    move_focus, tokens,
};

use crate::{
    detect::{self, Framework},
    open_choice,
};

use super::model::{self, Answer, Failure};

/// How long a listing may take before the loading rows stand in for it.
const LOADING_DELAY: Duration = Duration::from_millis(150);
const SKELETON_WIDTHS: [f32; 5] = [140., 200., 110., 170., 150.];
/// The board's sizes in pixels at a 16 px UI font; `scaled` follows the font.
const WIDTH: f32 = 740.;
const LIST_HEIGHT: f32 = 284.;
const EMPTY_HEIGHT: f32 = 216.;
const ROW_HEIGHT: f32 = 24.;
/// The board's 20 px side padding, measured from the outer edge of the 1 px border.
const SIDE: f32 = 19.;

fn scaled(px_at_16: f32) -> Rems {
    rems(px_at_16 / 16.)
}

/// The line under the list.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Status {
    pub(super) text: SharedString,
    pub(super) kind: StatusKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StatusKind {
    Loading,
    Found,
    Error,
    Note,
}

pub struct OpenDialog {
    lister: DirectoryLister,
    fs: Arc<dyn Fs>,
    app_state: Arc<AppState>,
    workspace: WeakEntity<Workspace>,
    mode: OpenPathPromptMode,
    pub(super) editor: Entity<Editor>,
    /// The field text last asked for.
    queried: Option<String>,
    /// `answer` is for an older text than the field's.
    pending: bool,
    /// The read has taken longer than `LOADING_DELAY`.
    slow: bool,
    /// Open was pressed while `pending`: open the folder once it has been read.
    open_when_found: bool,
    pub(super) answer: Answer,
    /// The folder names under `answer` that are shown.
    names: Vec<String>,
    pub(super) framework: Option<Framework>,
    pub(super) show_hidden: bool,
    selected: Option<usize>,
    listing: Task<()>,
    focus_handle: FocusHandle,
    pub(super) cancel_focus: FocusHandle,
    pub(super) open_focus: FocusHandle,
    scroll: UniformListScrollHandle,
    _editor_events: Subscription,
}

impl OpenDialog {
    pub(super) fn new(
        lister: DirectoryLister,
        fs: Arc<dyn Fs>,
        app_state: Arc<AppState>,
        workspace: WeakEntity<Workspace>,
        mode: OpenPathPromptMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let start = lister.default_query(cx);
        let start = Path::new(&start).compact().to_string_lossy().into_owned();
        let start = match start.trim_end_matches('/') {
            "" => start,
            trimmed => trimmed.to_string(),
        };
        let buffer_font = theme::theme_settings(cx).buffer_font(cx).clone();
        let editor = cx.new(|cx| {
            let mut editor = Editor::single_line(window, cx);
            editor.set_text_style_refinement(TextStyleRefinement {
                font_family: Some(buffer_font.family.clone()),
                font_features: Some(buffer_font.features.clone()),
                font_size: Some(tokens::FS_BASE.into()),
                ..Default::default()
            });
            editor.set_text(start, window, cx);
            editor
        });
        let editor_events = cx.subscribe_in(
            &editor,
            window,
            |this, _, event: &EditorEvent, window, cx| {
                if matches!(event, EditorEvent::BufferEdited) {
                    this.query(window, cx);
                }
            },
        );
        // A click on the dialog's own background must not take the keys from the field.
        let focus_handle = cx.focus_handle();
        cx.on_focus(&focus_handle, window, |this, window, cx| {
            this.editor.focus_handle(cx).focus(window, cx)
        })
        .detach();
        let mut this = Self {
            lister,
            fs,
            app_state,
            workspace,
            mode,
            editor,
            queried: None,
            pending: false,
            slow: false,
            open_when_found: false,
            answer: Answer::Empty,
            names: Vec::new(),
            framework: None,
            show_hidden: false,
            selected: None,
            listing: Task::ready(()),
            focus_handle,
            cancel_focus: cx.focus_handle(),
            open_focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            _editor_events: editor_events,
        };
        this.query(window, cx);
        this
    }

    /// Reads what the field says. Replacing `listing` cancels the read before it, so a late
    /// answer for an older text is never applied.
    fn query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.editor.read(cx).text(cx);
        if self.queried.as_ref() == Some(&typed) {
            return;
        }
        self.queried = Some(typed.clone());
        self.pending = true;
        self.open_when_found = false;
        let lister = self.lister.clone();
        let fs = self.fs.clone();
        self.listing = cx.spawn_in(window, async move |this, cx| {
            let read = model::read(lister, fs.clone(), typed, (**cx).clone()).fuse();
            let delay = cx.background_executor().timer(LOADING_DELAY).fuse();
            pin_mut!(read, delay);
            let answer = select_biased! {
                answer = read => answer,
                _ = delay => {
                    this.update(cx, |this, cx| {
                        this.slow = true;
                        cx.notify();
                    })
                    .ok();
                    read.await
                }
            };
            let folder = match &answer {
                Answer::Found { folder, .. } => Some(folder.clone()),
                _ => None,
            };
            let applied = this.update_in(cx, |this, window, cx| {
                this.apply(answer, cx);
                if std::mem::take(&mut this.open_when_found) {
                    this.open(window, cx);
                }
            });
            if applied.is_err() {
                return;
            }
            if let Some(folder) = folder {
                // The badge needs the framework only, not the branch.
                let framework = cx
                    .background_spawn(async move { detect::framework(fs.as_ref(), &folder).await })
                    .await;
                this.update(cx, |this, cx| {
                    this.framework = framework;
                    cx.notify();
                })
                .ok();
            }
        });
        cx.notify();
    }

    fn apply(&mut self, answer: Answer, cx: &mut Context<Self>) {
        self.answer = answer;
        self.refresh_names();
        self.framework = None;
        self.pending = false;
        self.slow = false;
        self.selected = None;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    fn refresh_names(&mut self) {
        let names = self.answer.rows(self.show_hidden);
        self.names = names.into_iter().map(str::to_string).collect();
    }

    pub(super) fn loading(&self) -> bool {
        self.pending && self.slow
    }

    /// Whether the Open button is on.
    pub(super) fn can_open(&self) -> bool {
        !self.pending && matches!(self.answer, Answer::Found { .. })
    }

    /// The typed folder's own row comes first, only when the typed path is a folder.
    fn own_rows(&self) -> usize {
        usize::from(matches!(self.answer, Answer::Found { .. }))
    }

    /// Nothing at the typed path, as far as the box lets us see.
    fn nothing_there(&self) -> bool {
        matches!(self.answer, Answer::Partial { .. }) && self.names.is_empty()
    }

    pub(super) fn status(&self) -> Option<Status> {
        let status = |text: String, kind| {
            Some(Status {
                text: text.into(),
                kind,
            })
        };
        if self.loading() {
            return status("Reading folder… Esc cancels".into(), StatusKind::Loading);
        }
        let missing = |shown: &str| {
            let text = format!("{} does not exist", visible(shown));
            status(text, StatusKind::Error)
        };
        match &self.answer {
            Answer::Empty => None,
            Answer::Found { shown, .. } => status(
                format!("Folder found: {}", visible(shown)),
                StatusKind::Found,
            ),
            Answer::Partial { shown, .. } if self.nothing_there() => missing(shown),
            Answer::Partial { .. } => None,
            Answer::Failed { failure, shown } => match failure {
                Failure::Missing => missing(shown),
                Failure::IsFile => status(
                    format!("{} is a file, not a folder", visible(shown)),
                    StatusKind::Error,
                ),
                Failure::NotAllowed => status(
                    "Open stays disabled until a readable folder is chosen.".into(),
                    StatusKind::Note,
                ),
            },
        }
    }

    /// Opens the folder in the field, never the selected row.
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending {
            self.open_when_found = true;
            return;
        }
        let Answer::Found { folder, .. } = &self.answer else {
            return;
        };
        let paths = vec![folder.clone()];
        let (mode, workspace, app_state) =
            (self.mode, self.workspace.clone(), self.app_state.clone());
        cx.emit(DismissEvent);
        window
            .spawn(cx, async move |cx| {
                open_choice::route(paths, mode, workspace, app_state, cx).await
            })
            .detach();
    }

    /// Puts row `ix` in the field.
    fn enter_row(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = ix
            .checked_sub(self.own_rows())
            .and_then(|ix| self.names.get(ix))
        else {
            return;
        };
        let text = format!("{}{name}", self.answer.base());
        self.editor
            .update(cx, |editor, cx| editor.set_text(text, window, cx));
    }

    fn set_show_hidden(&mut self, show: bool, cx: &mut Context<Self>) {
        self.show_hidden = show;
        self.refresh_names();
        self.selected = None;
        cx.notify();
    }

    fn render_rows(
        &mut self,
        range: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let own = self.own_rows();
        let rows: Vec<(usize, SharedString)> = range
            .filter_map(|ix| {
                let name = match &self.answer {
                    Answer::Found { folder, .. } if ix == 0 => folder
                        .file_name()
                        .map_or_else(|| "/".into(), |name| name.to_string_lossy().into_owned()),
                    _ => self.names.get(ix.checked_sub(own)?)?.clone(),
                };
                Some((ix, visible(&name).into()))
            })
            .collect();
        rows.into_iter()
            .map(|(ix, name)| self.render_row(ix, name, cx))
            .collect()
    }

    fn render_row(&self, ix: usize, name: SharedString, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors();
        let selected = self.selected == Some(ix);
        let itself = ix < self.own_rows();
        let framework = self.framework.filter(|_| itself);
        let marker = match (&self.answer, framework) {
            (Answer::Found { files, .. }, Some(framework)) => model::marker(framework, files),
            _ => None,
        };
        let kind = framework.map(|framework| format!("{} project", framework.label()));
        let spoken: SharedString = match &kind {
            Some(kind) => format!("{name}, {kind}").into(),
            None => name.clone(),
        };
        let hover = c.ghost_element_hover;
        h_flex()
            .id(("zenith-open-row", ix))
            .debug_selector(move || format!("zenith-open-row-{ix}"))
            .role(Role::ListBoxOption)
            .aria_label(spoken)
            .aria_selected(selected)
            .h(scaled(ROW_HEIGHT))
            .w_full()
            .px(px(12.))
            .gap(px(8.))
            .map(|row| {
                if selected {
                    row.bg(c.element_selected)
                } else {
                    row.hover(move |style| style.bg(hover))
                }
            })
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.click_count() == 2 {
                    this.enter_row(ix, window, cx);
                } else {
                    this.selected = Some(ix);
                    cx.notify();
                }
            }))
            .child(
                Icon::new(IconName::ChevronRight)
                    .size(IconSize::XSmall)
                    .color(Color::Placeholder),
            )
            .child(folder_icon(if itself {
                Color::Success
            } else {
                Color::Muted
            }))
            .child(
                div().flex_1().min_w_0().child(
                    Label::new(name)
                        .size(LabelSize::Custom(tokens::FS_BASE))
                        .truncate(),
                ),
            )
            .when_some(framework.zip(kind), |row, (framework, kind)| {
                row.child(
                    div()
                        .debug_selector(|| "zenith-open-kind".into())
                        .child(Badge::new(kind, framework.tone())),
                )
            })
            .when_some(marker, |row, marker| {
                row.child(
                    Label::new(marker)
                        .size(LabelSize::Custom(tokens::FS_SMALL))
                        .color(Color::Muted),
                )
            })
            .into_any_element()
    }

    fn render_list(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.loading() {
            return v_flex()
                .debug_selector(|| "zenith-open-loading".into())
                .gap(px(12.))
                .children(SKELETON_WIDTHS.into_iter().enumerate().map(|(ix, width)| {
                    h_flex()
                        .debug_selector(move || format!("zenith-open-loading-{ix}"))
                        .h(scaled(ROW_HEIGHT))
                        .flex_none()
                        .px(px(12.))
                        .gap(px(8.))
                        .child(folder_icon(Color::Placeholder))
                        .child(Skeleton::new(
                            ("zenith-open-skeleton", ix),
                            px(width),
                            px(10.),
                        ))
                }))
                .into_any_element();
        }
        let missing = || {
            empty_state(
                "zenith-open-missing",
                IconName::Folder,
                32.,
                "No folder at this path",
                "Check the spelling or pick a folder from the list.",
                cx,
            )
        };
        match &self.answer {
            Answer::Empty => div().into_any_element(),
            Answer::Failed {
                failure: Failure::NotAllowed,
                ..
            } => empty_state(
                "zenith-open-denied",
                IconName::Lock,
                28.,
                "Cannot read this folder",
                "macOS denied access. Grant Full Disk Access or pick another folder.",
                cx,
            ),
            Answer::Failed { .. } => missing(),
            Answer::Partial { .. } if self.nothing_there() => missing(),
            Answer::Found { .. } | Answer::Partial { .. } => {
                let count = self.own_rows() + self.names.len();
                v_flex()
                    .id("zenith-open-list")
                    .role(Role::ListBox)
                    .aria_label("Folders")
                    .flex_1()
                    .min_h_0()
                    .child(
                        uniform_list("zenith-open-rows", count, cx.processor(Self::render_rows))
                            .track_scroll(&self.scroll)
                            .size_full(),
                    )
                    .into_any_element()
            }
        }
    }

    fn render_field(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors();
        let handle = self.editor.focus_handle(cx).tab_index(0).tab_stop(true);
        let focused = handle.contains_focused(window, cx);
        let error = !self.loading()
            && (matches!(self.answer, Answer::Failed { .. }) || self.nothing_there());
        h_flex()
            .id("zenith-open-path")
            .debug_selector(|| "zenith-open-path".into())
            .role(Role::TextInput)
            .aria_label("Folder path")
            .aria_value(self.editor.read(cx).text(cx))
            .track_focus(&handle)
            .flex_none()
            .mx(px(SIDE))
            .mb(px(10.))
            .h(scaled(32.))
            .px(px(9.))
            .gap(px(8.))
            .rounded(tokens::R_CTL)
            .bg(tokens::bg_field(cx))
            .border_1()
            .border_color(c.border_variant)
            .when(focused, |field| {
                field.border_color(c.border_focused).shadow(vec![
                    BoxShadow::new(px(0.), px(0.), tokens::rgba(tokens::FOCUS_HALO))
                        .spread_radius(px(2.)),
                ])
            })
            .when(error, |field| {
                field.border_color(cx.theme().status().error_border)
            })
            .child(folder_icon(Color::Muted))
            .child(div().flex_1().min_w_0().child(self.editor.clone()))
    }

    fn render_status(&self) -> impl IntoElement {
        let line = self.status().map(|status| {
            let (icon, icon_color, text_color) = match status.kind {
                StatusKind::Loading => (
                    Some(IconName::Clock),
                    Color::Placeholder,
                    Color::Placeholder,
                ),
                StatusKind::Found => (Some(IconName::Check), Color::Success, Color::Placeholder),
                StatusKind::Error => (Some(IconName::Warning), Color::Error, Color::Error),
                StatusKind::Note => (None, Color::Placeholder, Color::Placeholder),
            };
            h_flex()
                .id("zenith-open-status")
                .debug_selector(|| "zenith-open-status".into())
                .role(if status.kind == StatusKind::Error {
                    Role::Alert
                } else {
                    Role::Status
                })
                .aria_label(status.text.clone())
                .h(scaled(17.))
                .gap(px(6.))
                .when_some(icon, |line, icon| {
                    line.child(
                        Icon::new(icon)
                            .size(IconSize::Custom(scaled(13.)))
                            .color(icon_color),
                    )
                })
                .child(
                    div().min_w_0().child(
                        Label::new(status.text)
                            .size(LabelSize::Custom(tokens::FS_SMALL))
                            .color(text_color)
                            .truncate_start(),
                    ),
                )
        });
        div()
            .flex_none()
            .h(scaled(30.))
            .pt(px(10.))
            .px(px(SIDE))
            .children(line)
    }

    fn render_footer(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let show = self.show_hidden;
        // Space toggles the box; Enter, as in a native dialog, presses Open.
        let hidden = h_flex()
            .gap(px(8.))
            .min_w_0()
            .capture_action(cx.listener(|this, _: &menu::Confirm, window, cx| {
                this.open(window, cx);
                cx.stop_propagation();
            }))
            .child(
                div().debug_selector(|| "zenith-open-hidden".into()).child(
                    ZCheckbox::new(
                        "zenith-open-hidden-box",
                        if show {
                            ToggleState::Selected
                        } else {
                            ToggleState::Unselected
                        },
                    )
                    .aria_label("Show hidden folders")
                    .tab_index(1)
                    .on_click(cx.listener(
                        |this, state: &ToggleState, _, cx| {
                            this.set_show_hidden(*state == ToggleState::Selected, cx)
                        },
                    )),
                ),
            )
            .child(
                div()
                    .id("zenith-open-hidden-label")
                    .cursor_pointer()
                    .min_w_0()
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .on_click(cx.listener(move |this, _, _, cx| this.set_show_hidden(!show, cx)))
                    .child(
                        Label::new("Show hidden folders")
                            .size(LabelSize::Custom(tokens::FS_SMALL))
                            .color(Color::Placeholder)
                            .truncate(),
                    ),
            );
        h_flex()
            .key_context(DIALOG_CONTEXT)
            .flex_none()
            .pt(px(10.))
            .px(px(SIDE))
            .pb(px(15.))
            .gap(px(10.))
            .child(hidden)
            .child(div().flex_1())
            .child(
                div()
                    .debug_selector(|| "zenith-open-dialog-cancel".into())
                    .child(
                        ZButton::secondary("zenith-open-dialog-cancel", "Cancel")
                            .large()
                            .key_hint("Esc")
                            .tab_index(2)
                            .track_focus(&self.cancel_focus)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                    ),
            )
            .child(
                div()
                    .debug_selector(|| "zenith-open-dialog-open".into())
                    .child(
                        ZButton::primary("zenith-open-dialog-open", "Open")
                            .large()
                            .key_hint("↵")
                            // Enter presses the focused button.
                            .key_hint_hidden(self.cancel_focus.is_focused(window))
                            .tab_index(3)
                            .track_focus(&self.open_focus)
                            .disabled(!self.can_open())
                            .on_click(cx.listener(|this, _, window, cx| this.open(window, cx))),
                    ),
            )
    }
}

/// `text` for the screen: control, invisible and bidirectional characters are escaped. The set
/// is `zenith_trust`'s, which keeps the joiners between non-ASCII letters (Bangla).
fn visible(text: &str) -> String {
    let mut shown = String::new();
    let mut characters = text.chars().peekable();
    let mut previous = '"';
    while let Some(character) = characters.next() {
        let hidden_joiner = matches!(character, '\u{200c}' | '\u{200d}')
            && (previous.is_ascii() || characters.peek().is_none_or(char::is_ascii));
        previous = character;
        match character {
            _ if hidden_joiner => shown.extend(character.escape_unicode()),
            '\u{ad}'
            | '\u{34f}'
            | '\u{115f}'
            | '\u{1160}'
            | '\u{3164}'
            | '\u{ffa0}'
            | '\u{e0000}'..='\u{e0fff}'
            | '\u{61c}'
            | '\u{180e}'
            | '\u{200b}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}' => shown.extend(character.escape_unicode()),
            _ if character.is_control() => shown.extend(character.escape_unicode()),
            _ => shown.push(character),
        }
    }
    shown
}

fn folder_icon(color: Color) -> Icon {
    Icon::new(IconName::Folder)
        .size(IconSize::Custom(scaled(15.)))
        .color(color)
}

fn empty_state(
    id: &'static str,
    icon: IconName,
    icon_size: f32,
    title: &'static str,
    note: &'static str,
    cx: &App,
) -> AnyElement {
    v_flex()
        .id(id)
        .debug_selector(|| id.into())
        .role(Role::Status)
        .aria_label(format!("{title}. {note}"))
        .h(scaled(EMPTY_HEIGHT))
        .min_h_0()
        .px(px(12.))
        .items_center()
        .justify_center()
        .gap(px(8.))
        .text_center()
        .child(
            Icon::new(icon)
                .size(IconSize::Custom(scaled(icon_size)))
                .color(Color::Placeholder),
        )
        .child(
            div()
                .text_size(tokens::FS_BASE)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().colors().text)
                .child(title),
        )
        .child(
            div()
                .text_size(tokens::FS_SMALL)
                .text_color(cx.theme().colors().text_placeholder)
                .child(note),
        )
        .into_any_element()
}

impl ModalView for OpenDialog {
    fn on_before_dismiss(&mut self, _: &mut Window, _: &mut Context<Self>) -> DismissDecision {
        self.open_when_found = false;
        DismissDecision::Dismiss(true)
    }

    fn fade_out_background(&self) -> bool {
        true
    }

    fn vertically_centered(&self) -> bool {
        true
    }
}

impl EventEmitter<DismissEvent> for OpenDialog {}

impl Focusable for OpenDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor.focus_handle(cx)
    }
}

impl Render for OpenDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let width = scaled(WIDTH)
            .to_pixels(window.rem_size())
            .min((viewport.width - px(32.)).max(px(0.)));
        let (next, previous) = (self.focus_handle.clone(), self.focus_handle.clone());
        let title = div()
            .flex_none()
            .pt(px(15.))
            .px(px(SIDE))
            .pb(px(10.))
            .child(
                h_flex()
                    .h(scaled(19.))
                    .text_size(tokens::FS_TITLE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Open Project"),
            );
        let list = v_flex()
            .debug_selector(|| "zenith-open-box".into())
            .mx(px(SIDE))
            .h(scaled(LIST_HEIGHT))
            .min_h_0()
            .py(px(4.))
            .rounded(tokens::R_CARD)
            .bg(cx.theme().colors().editor_background)
            .overflow_hidden()
            .child(self.render_list(cx));
        v_flex()
            .id("zenith-open-dialog")
            .debug_selector(|| "zenith-open-dialog".into())
            .key_context(DIALOG_CONTEXT)
            .track_focus(&self.focus_handle)
            .tab_group()
            .role(Role::Dialog)
            .aria_label("Open Project")
            .on_action(move |_: &FocusNextControl, window, cx| move_focus(&next, true, window, cx))
            .on_action(move |_: &FocusPreviousControl, window, cx| {
                move_focus(&previous, false, window, cx)
            })
            .on_action(cx.listener(|_, _: &menu::Cancel, _, cx| cx.emit(DismissEvent)))
            .on_action(cx.listener(|this, _: &menu::Confirm, window, cx| this.open(window, cx)))
            .map(|dialog| zenith_ui::dialog_surface(dialog, cx))
            .text_color(cx.theme().colors().text)
            .w(width)
            .max_h((viewport.height - px(32.)).max(px(0.)))
            .overflow_hidden()
            .child(title)
            .child(self.render_field(window, cx))
            .child(list)
            .child(self.render_status())
            .child(self.render_footer(window, cx))
    }
}
