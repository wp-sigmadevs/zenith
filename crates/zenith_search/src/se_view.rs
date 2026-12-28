//! Render helpers for Search Everywhere's inside (tab strip, search row), kept out of
//! the big delegate file. UI-14 chunk 14.2.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Div, FontWeight, Pixels, Role, SharedString, Stateful, Window, div, px,
};
use picker::ErasedEditor;
use ui::{HighlightedLabel, IconButton, IconName, IconSize, Tooltip, prelude::*};
use zenith_ui::{
    EmptyState, KeyCap, KeyCaps, Segmented, Spinner, Tone, ZBanner, ZButton, tokens as T,
};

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

/// Recent Files' and Recent Locations' whole header row (the picker's editor slot): title,
/// the 32 px filter field, the Opened | Edited switch (Recent Files only) and the key that
/// opens the popup. 52 px, lines below. `width` is the popup's whole inner width when the
/// picker holding this row is narrower (Recent Files: the list column), so the row spans the
/// popup and overflows its column.
pub(crate) fn recent_header(
    title: &'static str,
    filter_label: &'static str,
    editor: &Arc<dyn ErasedEditor>,
    switch: Option<Segmented>,
    keys: Option<KeyCaps>,
    width: Option<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let c = cx.theme().colors();
    let focused = editor.focus_handle(cx).is_focused(window);
    h_flex()
        .debug_selector(|| "zenith-popup-header".into())
        .flex_none()
        .when_some(width, |this, width| this.w(width))
        .h(px(52.))
        .pl(px(16.))
        .pr(px(12.))
        .gap(px(10.))
        .border_b_1()
        .border_color(c.border_variant)
        .child(
            div()
                .id("zenith-recent-title")
                .debug_selector(|| "zenith-recent-title".into())
                .role(Role::Heading)
                .aria_label(title)
                .child(
                    Label::new(title)
                        .size(LabelSize::Custom(T::FS_HEAD))
                        .weight(FontWeight::SEMIBOLD),
                ),
        )
        .child(
            h_flex()
                .id("zenith-recent-filter")
                .role(Role::Group)
                .aria_label(filter_label)
                .debug_selector(|| "zenith-search-field".into())
                .flex_1()
                .min_w_0()
                .h(px(32.))
                .px(px(10.))
                .gap(px(8.))
                .rounded(T::R_CTL)
                .bg(T::bg_field(cx))
                .border_1()
                .border_color(if focused {
                    c.border_focused
                } else {
                    c.border_variant
                })
                .when(focused, |this| {
                    this.shadow(vec![
                        gpui::BoxShadow::new(px(0.), px(0.), T::rgba(T::FOCUS_HALO))
                            .spread_radius(px(2.)),
                    ])
                })
                .child(
                    Icon::new(IconName::MagnifyingGlass)
                        .size(IconSize::Small)
                        .color(Color::Placeholder),
                )
                .child(div().flex_1().child(editor.render(window, cx))),
        )
        // The key context is the nearest one above the switch's segments, so the keymap's
        // Tab binding for it ties with the base keymap's context-less `tab`.
        .children(switch.map(|switch| div().key_context("RecentFilesSwitch").child(switch)))
        .children(keys.map(|keys| {
            div()
                .debug_selector(|| "zenith-recent-keys".into())
                .child(keys)
        }))
}

/// The tag at a Recent Files row's right end: pencil and "edited", or bot and "agent" (the
/// agent's orange). An icon and a word, never colour alone.
pub(crate) fn tag(agent: bool, cx: &App) -> AnyElement {
    let (slug, icon, color) = if agent {
        ("agent", IconName::ZenithBot, T::agent_for(cx.theme()))
    } else {
        ("edited", IconName::Pencil, cx.theme().colors().text_accent)
    };
    h_flex()
        .debug_selector(move || format!("zenith-se-tag-{slug}"))
        .flex_none()
        .gap(px(4.))
        .child(
            Icon::new(icon)
                .size(IconSize::XSmall)
                .color(Color::Custom(color)),
        )
        .child(
            Label::new(slug)
                .size(LabelSize::Custom(T::FS_PILL))
                .color(Color::Custom(color)),
        )
        .into_any_element()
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
    /// Announced after the name by assistive technology ("Edited", the toggle's key).
    pub description: Option<SharedString>,
    /// Readable muted colour for the detail text.
    pub muted: Color,
    /// Recent Files: the detail (a folder) is cut in the middle and the name is never cut.
    pub detail_middle: bool,
}

/// Height of a one-line result row on the board (UI-16 needs 32, UI-19 needs 26).
pub(crate) const ROW_HEIGHT: Pixels = px(30.);
/// Height of a Recent Files row (the board's 32 px).
pub(crate) const ROW_HEIGHT_RECENT: Pixels = px(32.);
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
    let middle = spec.detail_middle;
    let title = h_flex()
        .debug_selector(|| "zenith-row-title".into())
        .gap(px(8.))
        .min_w_0()
        .child(
            div().when(middle, |this| this.flex_none()).child(
                HighlightedLabel::new(spec.name.clone(), spec.positions)
                    .size(LabelSize::Custom(T::FS_BASE))
                    .weight(FontWeight::SEMIBOLD)
                    .truncate(),
            ),
        )
        .children(spec.detail.map(|detail| {
            if middle {
                HighlightedLabel::new(detail, Vec::new())
                    .size(LabelSize::Custom(T::FS_SMALL))
                    .color(spec.muted)
                    .truncate_middle()
                    .into_any_element()
            } else {
                Label::new(detail)
                    .size(LabelSize::Custom(T::FS_SMALL))
                    .color(spec.muted)
                    .truncate()
                    .into_any_element()
            }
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
        .when_some(spec.description, |this, description| {
            this.aria_description(description)
        })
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
        .children(spec.end.map(|end| {
            div()
                .debug_selector(|| format!("zenith-se-end-{ix}"))
                .flex_none()
                .child(end)
        }))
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
    footer_with(path, hints, px(30.), cx)
}

/// Recent Files' footer: the board's 34 px band (33 and its top line), hints only.
pub(crate) const RECENT_FOOTER_HEIGHT: Pixels = px(34.);

pub(crate) fn recent_footer(hints: Vec<Hint>, cx: &App) -> AnyElement {
    footer_with(None, hints, RECENT_FOOTER_HEIGHT - px(1.), cx)
}

fn footer_with(path: Option<String>, hints: Vec<Hint>, row: Pixels, cx: &App) -> AnyElement {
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
                .h(row)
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
    // Recent Files' headings carry no count (`total` 0): the board shows the caps alone.
    let count = if total == 0 {
        String::new()
    } else if shown < total {
        format!("{shown} of {total}, press \u{21e5} for all")
    } else {
        format!("{shown} of {total}")
    };
    h_flex()
        .id(("zenith-se-header", ix))
        .debug_selector(|| format!("zenith-se-header-{ix}"))
        .role(Role::Heading)
        .aria_label(if count.is_empty() {
            kind.to_string()
        } else {
            format!("{kind}, {count}")
        })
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
    // ZBanner lines its parts up at the top. Its icon is centred 9 px down (2 + half of 14),
    // so the text's line and the spinner's box are 18 px: one centre line for all three.
    let line = rems_from_px(18_f32);
    div()
        .debug_selector(|| "zenith-se-indexing".into())
        .line_height(line)
        .child(
            ZBanner::new(Tone::Warn, "Indexing files, results may be incomplete.").action(
                h_flex()
                    .debug_selector(|| "zenith-se-indexing-spinner".into())
                    .h(line)
                    .child(Spinner::new("Indexing")),
            ),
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

/// Recent Files with a filter that matched nothing: in the list column, with the way back.
pub(crate) fn recent_empty_state(query: &str, clear: ZButton) -> AnyElement {
    let state = EmptyState::new(
        IconName::MagnifyingGlass,
        format!(
            "Nothing matches \u{201c}{}\u{201d}",
            util::truncate_and_trailoff(query, 40)
        ),
    )
    .description("No recent file or tool window has that name.")
    .action(
        div()
            .debug_selector(|| "zenith-recent-clear".into())
            .child(clear),
    );
    v_flex()
        .id("zenith-recent-empty")
        .debug_selector(|| "zenith-recent-empty".into())
        .role(Role::Status)
        .flex_1()
        .min_h_0()
        .items_center()
        .justify_center()
        .child(state)
        .into_any_element()
}

/// The preview's 30 px header: the file's icon and name, its folder, and what the preview
/// shows ("line 24 · last position"), the pill at the right end.
pub(crate) fn preview_header(
    icon: Option<AnyElement>,
    name: SharedString,
    folder: Option<String>,
    pill: String,
    muted: Color,
    cx: &App,
) -> AnyElement {
    h_flex()
        .debug_selector(|| "zenith-recent-preview-header".into())
        .flex_none()
        .h(px(30.))
        .px(px(14.))
        .gap(px(8.))
        .border_b_1()
        .border_color(cx.theme().colors().border_variant)
        .children(icon)
        .child(
            div().flex_none().child(
                Label::new(name)
                    .size(LabelSize::Custom(T::FS_BASE))
                    .weight(FontWeight::SEMIBOLD),
            ),
        )
        .children(folder.map(|folder| {
            HighlightedLabel::new(folder, Vec::new())
                .size(LabelSize::Custom(T::FS_SMALL))
                .color(muted)
                .truncate_middle()
        }))
        .child(div().flex_1())
        .child(
            div()
                .debug_selector(|| "zenith-recent-preview-pill".into())
                .flex_none()
                .child(zenith_ui::Pill::new("zenith-recent-preview-pill", pill)),
        )
        .into_any_element()
}

/// What the preview shows when nothing is to be shown: a tool window is picked, or no rows.
pub(crate) fn no_preview() -> AnyElement {
    v_flex()
        .id("zenith-recent-no-preview")
        .debug_selector(|| "zenith-recent-no-preview".into())
        .role(Role::Status)
        .flex_1()
        .items_center()
        .justify_center()
        .child(EmptyState::new(IconName::File, "No preview"))
        .into_any_element()
}
