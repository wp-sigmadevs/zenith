//! Render helpers for Search Everywhere's inside (tab strip, search row), kept out of
//! the big delegate file. UI-14 chunk 14.2.

use std::sync::Arc;

use gpui::{App, Div, Role, SharedString, Stateful, Window, div, px};
use picker::ErasedEditor;
use ui::{IconButton, IconName, IconSize, Tooltip, prelude::*};
use zenith_ui::{KeyCap, tokens as T};

/// Tooltip and accessible description of the disabled Hooks tab.
pub(crate) const NO_WORDPRESS: &str = "No WordPress code in this project";

/// A tab of the strip: 24 px, radius 6, selected = ghost-selected fill. Not focusable
/// (Tab is bound to `NextTab`); the caller adds `.on_click` when it is enabled.
pub(crate) fn tab(label: &'static str, selected: bool, enabled: bool, cx: &App) -> Stateful<Div> {
    let c = cx.theme().colors();
    let name = label.to_lowercase();
    let hover = c.ghost_element_hover;
    div()
        .id(SharedString::from(format!("zenith-se-tab-{name}")))
        .debug_selector(move || format!("zenith-se-tab-{name}"))
        .role(Role::Tab)
        .aria_label(label)
        .aria_selected(selected)
        .when(!enabled, |this| this.aria_description(NO_WORDPRESS))
        .h(T::H_BTN)
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(T::R_CTL)
        .when(selected, |this| this.bg(c.ghost_element_selected))
        .when(enabled && !selected, |this| {
            this.hover(move |style| style.bg(hover))
        })
        .when(enabled, |this| this.cursor_pointer())
        .when(!enabled, |this| this.tooltip(Tooltip::text(NO_WORDPRESS)))
        .child(
            Label::new(label)
                .size(LabelSize::Custom(T::FS_SMALL))
                .color(if !enabled {
                    Color::Disabled
                } else if selected {
                    Color::Default
                } else {
                    Color::Muted
                }),
        )
}

/// The 44 px search row: magnifier, the query, then `esc` while empty or a clear
/// button once there is text. Lines above and below, 6 px gap under it.
pub(crate) fn search_row(editor: &Arc<dyn ErasedEditor>, window: &mut Window, cx: &mut App) -> Div {
    let empty = editor.text(cx).is_empty();
    let clear = editor.clone();
    h_flex()
        .debug_selector(|| "zenith-search-field".into())
        .flex_none()
        .h(px(44.))
        .px(px(14.))
        .gap(px(10.))
        .mb(px(6.))
        .border_t_1()
        .border_b_1()
        .border_color(cx.theme().colors().border_variant)
        .child(
            Icon::new(IconName::MagnifyingGlass)
                .size(IconSize::Small)
                .color(Color::Placeholder),
        )
        .child(div().flex_1().child(editor.render(window, cx)))
        .when(empty, |row| {
            row.child(
                div()
                    .debug_selector(|| "zenith-se-esc".into())
                    .child(KeyCap::new("esc")),
            )
        })
        .when(!empty, |row| {
            row.child(
                div().debug_selector(|| "zenith-se-clear".into()).child(
                    IconButton::new("zenith-se-clear", IconName::Close)
                        .icon_size(IconSize::XSmall)
                        .tooltip(Tooltip::text("Clear"))
                        .on_click(move |_, window, cx| {
                            clear.clear(window, cx);
                            clear.focus_handle(cx).focus(window, cx);
                        }),
                ),
            )
        })
}
