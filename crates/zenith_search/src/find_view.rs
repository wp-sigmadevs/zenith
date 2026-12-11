//! Render helpers for the Find in Files popup's header and its Find and Include rows
//! (UI-15 15.1), kept out of `find_in_files.rs`.

use std::rc::Rc;

use gpui::{
    Action, App, Div, FocusHandle, FontWeight, MouseButton, Pixels, Role, Stateful, Toggled,
    Window, div, px,
};
use ui::{IconName, Tooltip, prelude::*};
use zenith_ui::{FocusRingExt as _, Pill, tokens as T};

use crate::style::FIND_LABEL_WIDTH;

/// Key context of the controls that are not editors (toggle chips, the scope and history
/// buttons). Tab and Shift-Tab have a block for it in `assets/keymaps/zenith.json`: the base
/// keymap's context-less Tab would move the picked result instead of the focus.
pub(crate) const CONTROL_CONTEXT: &str = "FindInFilesControl";

/// 1284 as "1,284".
pub(crate) fn format_count(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (ix, digit) in digits.chars().enumerate() {
        if ix > 0 && (digits.len() - ix).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// "9 in 5 files": the count inside the Find field. A capped search adds a plus.
pub(crate) fn count_text(matches: usize, files: usize, capped: bool) -> String {
    let plus = if capped { "+" } else { "" };
    format!(
        "{matches}{plus} in {files}{plus} {}",
        if files == 1 && !capped {
            "file"
        } else {
            "files"
        }
    )
}

/// The splitter's accessible name: it carries the height, since the value alone is not read.
pub(crate) fn splitter_label(height: Pixels) -> String {
    format!("Resize preview, {} pixels", f64::from(height).round())
}

/// The label column of a row ("Find", "Include"): 74 px, small, muted.
pub(crate) fn row_label(text: &'static str) -> Div {
    div().w(FIND_LABEL_WIDTH).flex_none().child(
        Label::new(text)
            .size(LabelSize::Custom(T::FS_SMALL))
            .color(Color::Muted),
    )
}

/// The header's "1,284 files" pill. The tooltip needs a stateful element, so it sits in one.
pub(crate) fn files_pill(count: usize, capped: bool) -> Stateful<Div> {
    let label = format!(
        "{}{} {}",
        format_count(count),
        if capped { "+" } else { "" },
        if count == 1 && !capped {
            "file"
        } else {
            "files"
        }
    );
    div()
        .id("zenith-find-files-tip")
        .debug_selector(|| "zenith-find-files".into())
        .role(Role::Status)
        .aria_label(format!("{label} searched"))
        .flex_none()
        .tooltip(Tooltip::text("Files searched"))
        .child(Pill::new("zenith-find-files", label).icon(IconName::File))
}

/// What a toggle chip shows.
pub(crate) enum ChipFace {
    Text(&'static str),
    /// "ab", the whole-word chip: the board underlines it.
    Underlined(&'static str),
    Icon(IconName),
}

/// What [`toggle_chip`] needs besides the toggle itself.
pub(crate) struct Chip<'a> {
    /// Also its debug selector.
    pub id: &'static str,
    pub face: ChipFace,
    /// Tooltip and accessible name.
    pub tip: &'static str,
    /// Its key is shown in the tooltip, looked up from `query_focus`'s context.
    pub action: &'a dyn Action,
    pub on: bool,
    pub focus: &'a FocusHandle,
    pub query_focus: &'a FocusHandle,
}

/// A 24 px toggle (board `.tg`): on = selected fill, accent ring and an accent bar under it.
/// Click, Space and Enter flip it; a click leaves the keyboard where it was.
pub(crate) fn toggle_chip(
    chip: Chip<'_>,
    on_toggle: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    let c = cx.theme().colors();
    let Chip {
        id,
        face,
        tip,
        action,
        on,
        focus,
        query_focus,
    } = chip;
    let toggle = Rc::new(on_toggle);
    let on_click = toggle.clone();
    let face = match face {
        ChipFace::Text(text) | ChipFace::Underlined(text) => {
            let label = Label::new(text)
                .size(LabelSize::Custom(T::FS_SMALL))
                .weight(FontWeight::SEMIBOLD)
                .color(if on { Color::Default } else { Color::Muted });
            if matches!(face, ChipFace::Underlined(_)) {
                label.underline().into_any_element()
            } else {
                label.into_any_element()
            }
        }
        ChipFace::Icon(icon) => Icon::new(icon)
            .size(IconSize::Small)
            .color(if on { Color::Accent } else { Color::Muted })
            .into_any_element(),
    };
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .key_context(CONTROL_CONTEXT)
        .track_focus(focus)
        .tab_index(0)
        .role(Role::Button)
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .aria_label(tip)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(T::H_BTN)
        .h(T::H_BTN)
        .rounded(T::R_CTL)
        .border_1()
        .border_color(if on {
            c.border_focused
        } else {
            c.border_transparent
        })
        .when(on, |chip| chip.bg(c.element_selected))
        .when(!on, |chip| {
            chip.hover(|hover| hover.bg(c.ghost_element_hover))
        })
        .focus_ring_inset(cx)
        .cursor_pointer()
        .tooltip(Tooltip::for_action_title_in(tip, action, query_focus))
        // The query keeps the keyboard: typing goes on after a click on a chip.
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .on_click(move |_, window, cx| on_click(window, cx))
        // Enter would otherwise open the picked result.
        .on_action(move |_: &menu::Confirm, window, cx| toggle(window, cx))
        .child(face)
        .when(on, |chip| {
            chip.child(
                div()
                    .absolute()
                    .bottom(px(3.))
                    .left(px(6.))
                    .right(px(6.))
                    .h(px(2.))
                    .rounded(T::R_HAIR)
                    .bg(c.text_accent),
            )
        })
}
