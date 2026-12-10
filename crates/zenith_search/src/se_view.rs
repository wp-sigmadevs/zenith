//! Render helpers for Search Everywhere's inside (tab strip, search row), kept out of
//! the big delegate file. UI-14 chunk 14.2.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Div, FontWeight, Pixels, Role, SharedString, Stateful, Window, div, px,
};
use picker::ErasedEditor;
use ui::{HighlightedLabel, IconButton, IconName, IconSize, Tooltip, prelude::*};
use zenith_ui::{EmptyState, KeyCap, KeyCaps, Spinner, Tone, ZBanner, ZButton, tokens as T};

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

/// What one result row shows; the caller resolves it from the match.
pub(crate) struct RowSpec {
    pub ix: usize,
    pub selected: bool,
    pub icon: Option<AnyElement>,
    pub name: SharedString,
    /// Matched characters of `name`, painted in the accent colour.
    pub positions: Vec<usize>,
    pub detail: Option<SharedString>,
    /// Right end: the group's kind caps, or the split marker on the picked file.
    pub end: Option<AnyElement>,
    /// Readable muted colour for the detail text.
    pub muted: Color,
}

/// Height of a one-line result row on the board (UI-16 needs 32, UI-19 needs 26).
pub(crate) const ROW_HEIGHT: Pixels = px(30.);
/// Height of a two-line row (Recent Locations: title, then the code line).
pub(crate) const ROW_HEIGHT_TWO_LINE: Pixels = px(44.);

/// One result row, `height` px, inset 6, radius 6. A11y: `ListBoxOption`, labelled with the
/// name, `aria-selected`, and `aria-activedescendant` on the picked row.
pub(crate) fn row(height: Pixels, spec: RowSpec, cx: &App) -> AnyElement {
    build_row(height, spec, None, cx)
}

/// A row with the code line under the title, 44 px.
pub(crate) fn row_two_line(spec: RowSpec, snippet: AnyElement, cx: &App) -> AnyElement {
    build_row(ROW_HEIGHT_TWO_LINE, spec, Some(snippet), cx)
}

fn build_row(height: Pixels, spec: RowSpec, below: Option<AnyElement>, cx: &App) -> AnyElement {
    let c = cx.theme().colors();
    let ix = spec.ix;
    let title = h_flex()
        .debug_selector(|| "zenith-row-title".into())
        .gap(px(8.))
        .min_w_0()
        .child(
            HighlightedLabel::new(spec.name.clone(), spec.positions)
                .size(LabelSize::Custom(T::FS_BASE))
                .weight(FontWeight::SEMIBOLD)
                .truncate(),
        )
        .children(spec.detail.map(|detail| {
            Label::new(detail)
                .size(LabelSize::Custom(T::FS_SMALL))
                .color(spec.muted)
                .truncate()
        }));
    let content = match below {
        Some(below) => v_flex()
            .min_w_0()
            .child(title)
            .child(below)
            .into_any_element(),
        None => title.into_any_element(),
    };
    h_flex()
        .id(("zenith-se-row", ix))
        .debug_selector(|| format!("zenith-se-row-{ix}"))
        .role(Role::ListBoxOption)
        .aria_label(spec.name)
        .aria_selected(spec.selected)
        .when(spec.selected, |this| this.aria_active_descendant())
        .h(height)
        .mx(px(6.))
        .px(px(12.))
        .gap(px(10.))
        .rounded(T::R_CTL)
        .when(spec.selected, |this| this.bg(c.ghost_element_selected))
        .when(!spec.selected, |this| {
            this.hover(|s| s.bg(c.ghost_element_hover))
        })
        .children(spec.icon)
        .child(content)
        .child(div().flex_1())
        .children(spec.end)
        .into_any_element()
}

/// The kind a group is labelled with ("CLASS"), on its first row only.
pub(crate) fn kind_caps(ix: usize, kind: &str, color: Color) -> AnyElement {
    div()
        .debug_selector(|| format!("zenith-se-kind-{ix}"))
        .child(
            Label::new(kind.to_uppercase())
                .size(LabelSize::Custom(T::FS_CAPS))
                .weight(FontWeight::SEMIBOLD)
                .color(color),
        )
        .into_any_element()
}

/// One footer hint: a selector slug (for tests), its keycaps and its label.
pub(crate) type Hint = (&'static str, KeyCaps, &'static str);

/// The footer, always shown: the picked file's path (when there is one), then one keycap
/// group and label per hint.
pub(crate) fn footer(path: Option<String>, hints: Vec<Hint>, cx: &App) -> AnyElement {
    let c = cx.theme().colors();
    v_flex()
        .debug_selector(|| "zenith-popup-footer".into())
        .bg(c.background)
        .border_t_1()
        .border_color(c.border_variant)
        .children(path.map(|path| {
            h_flex().h(px(28.)).px(px(12.)).child(
                Label::new(path)
                    .size(LabelSize::Custom(T::FS_SMALL))
                    .color(Color::Muted)
                    .truncate(),
            )
        }))
        .child(
            h_flex()
                .h(px(30.))
                .px(px(12.))
                .gap(px(14.))
                .overflow_hidden()
                .children(hints.into_iter().map(|(slug, keys, label)| {
                    h_flex()
                        .debug_selector(|| format!("zenith-se-hint-{slug}"))
                        .flex_none()
                        .gap(px(6.))
                        .child(keys)
                        .child(
                            Label::new(label)
                                .size(LabelSize::Custom(T::FS_SMALL))
                                .color(Color::Muted),
                        )
                })),
        )
        .into_any_element()
}

/// Height of a group header row (the board's caps row).
pub(crate) const HEADER_HEIGHT: Pixels = px(24.);

/// The line under the empty All tab. Hooks join the list in UI-14 chunk 14.4.
pub(crate) const TYPE_HINT: &str = "Type to search classes, files, symbols and actions.";

/// A group header of the All tab: the kind in caps, then "3 of 8" (and how to see them all).
/// It is a heading, never a result: the picker skips it and `confirm` ignores it.
pub(crate) fn header(
    ix: usize,
    kind: &'static str,
    shown: usize,
    total: usize,
    color: Color,
) -> AnyElement {
    let count = if shown < total {
        format!("{shown} of {total}, press \u{21e5} for all")
    } else {
        format!("{shown} of {total}")
    };
    h_flex()
        .id(("zenith-se-header", ix))
        .debug_selector(|| format!("zenith-se-header-{ix}"))
        .role(Role::Heading)
        .aria_label(format!("{kind}, {count}"))
        .h(HEADER_HEIGHT)
        .px(px(18.))
        .justify_between()
        .child(kind_caps(ix, kind, color))
        .child(
            Label::new(count)
                .size(LabelSize::Custom(T::FS_SMALL))
                .color(color),
        )
        .into_any_element()
}

/// The hint under an empty query on All.
pub(crate) fn type_hint(color: Color) -> AnyElement {
    h_flex()
        .debug_selector(|| "zenith-se-type-hint".into())
        .h(px(28.))
        .px(px(18.))
        .child(
            Label::new(TYPE_HINT)
                .size(LabelSize::Custom(T::FS_SMALL))
                .color(color)
                .truncate(),
        )
        .into_any_element()
}

/// The warning under the search row while the project's files are still being read.
pub(crate) fn indexing_banner() -> AnyElement {
    div()
        .debug_selector(|| "zenith-se-indexing".into())
        .child(
            ZBanner::new(Tone::Warn, "Indexing files, results may be incomplete.")
                .action(Spinner::new("Indexing")),
        )
        .into_any_element()
}

/// "Nothing found" with the ways on: widen the search (when it can be widened), or search
/// the file contents.
pub(crate) fn empty_state(query: &str, include: Option<ZButton>, find: ZButton) -> AnyElement {
    let description = if include.is_some() {
        "Check the spelling, turn on Include non-project items, or search the file contents."
    } else {
        "Check the spelling, or search the file contents."
    };
    let mut state = EmptyState::new(
        IconName::MagnifyingGlass,
        format!(
            "Nothing found for \u{201c}{}\u{201d}",
            util::truncate_and_trailoff(query, 40)
        ),
    )
    .description(description);
    if let Some(include) = include {
        state = state.action(
            div()
                .debug_selector(|| "zenith-se-include".into())
                .child(include),
        );
    }
    state = state.action(div().debug_selector(|| "zenith-se-find".into()).child(find));
    v_flex()
        .id("zenith-se-empty")
        .debug_selector(|| "zenith-se-empty".into())
        .role(Role::Status)
        .size_full()
        .items_center()
        .justify_center()
        .child(state)
        .into_any_element()
}
