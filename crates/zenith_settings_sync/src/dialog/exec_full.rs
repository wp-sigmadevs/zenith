//! The full-value view of the exec confirm step (plan UI-56 56.6e-4c): both full values of one
//! change, the synced copy's and this Mac's, so they can be compared. It replaces the list inside
//! the exec dialog and is left with Back, Enter or Esc (`exec_step::exec_wrap`); none of them
//! declines or applies anything.
//!
//! Each value is up to 256 KiB, so only where its rows start is made when the view opens
//! ([`FullText`], one pass over the text); a row is escaped when `uniform_list` draws it, so only
//! the rows in view exist as text or elements. The text is the model's escaped text (printable
//! ASCII only), set in the buffer font at one height per row, at a size at which a whole row
//! fits the list's width ([`fitted_size`]): a row never wraps. When even the smallest size does
//! not fit, rows would clip: the view says so and counts nothing as shown.
//!
//! The view records which rows of each value were shown. A row counts only when it lies whole
//! inside the list (a sliver of it does not). The change counts as opened only when every row of
//! the synced value was shown (`ExecView::note_drawn`): a payload in the middle of a long value
//! that was scrolled past cannot reach `Apply` unseen. The list says how many rows are
//! not yet shown. The local value is the user's own and is not required.
//!
//! The lists follow the active-descendant pattern: the list holds focus, a cursor row is the
//! selected one (Up, Down, Page Up, Page Down, Home, End move it and scroll to it).
//!
//! [`FullText`]: super::exec::FullText
use std::{
    cell::{Cell, RefCell},
    ops::Range,
    rc::Rc,
};

use gpui::{
    AnyElement, App, Context, ElementId, FocusHandle, FontFeatures, FontWeight, Pixels, Role,
    ScrollHandle, ScrollStrategy, UniformListScrollHandle, Window, point, uniform_list,
};
use ui::prelude::*;
use zenith_ui::{AlertDialog, Badge, Tone, ZButton, surface::extra_wide_width, tokens};

use super::{
    SYNCING_HINT, SettingsSyncModal,
    conflicts::first_click,
    exec::{FullText, Opened, ROW_CHARS},
    exec_step::{ExecView, NOT_SET, REMOVED},
    paragraph,
};

const BACK_HINT: &str = "Returns to the list of changes; nothing is applied or declined; \
    Shift-Tab reaches the values.";
const KEYS_HINT: &str = "Up, Down, Page Up, Page Down, Home and End move through the rows";
const KEYS: &str = "Up Down PageUp PageDown Home End";
const NARROW: &str = "Widen the window to read this value";
/// The smallest size a row is shrunk to (a window narrower than this fits clips instead).
const MIN_TEXT: Pixels = px(6.);

/// Which rows of a value `uniform_list` has drawn.
struct Drawn {
    seen: Vec<bool>,
    count: usize,
}

impl Drawn {
    fn new(rows: usize) -> Self {
        Self {
            seen: vec![false; rows],
            count: 0,
        }
    }

    fn mark(&mut self, rows: impl Iterator<Item = usize>) {
        for ix in rows {
            if let Some(slot) = self.seen.get_mut(ix)
                && !*slot
            {
                *slot = true;
                self.count += 1;
            }
        }
    }

    fn missing(&self) -> usize {
        self.seen.len() - self.count
    }
}

/// Slack for rounding of row positions.
const SLOP: Pixels = px(0.5);

/// The rows of `range` that lie whole inside the list. `view` is how far the list is scrolled and
/// how tall its inside is; `None` before the list has measured itself (then no row counts).
pub(super) fn whole_rows(
    range: Range<usize>,
    row_h: Pixels,
    view: Option<(Pixels, Pixels)>,
) -> impl Iterator<Item = usize> {
    range.filter(move |&ix| {
        view.is_some_and(|(top, height)| {
            row_h * ix as f32 >= top - SLOP && row_h * (ix + 1) as f32 <= top + height + SLOP
        })
    })
}

/// One value of the view: its rows, or why there are none.
pub(super) struct Side {
    caption: &'static str,
    /// What shows instead of rows when this side has no value.
    empty: &'static str,
    text: Option<Rc<FullText>>,
    /// The rows the list has drawn (the list's callback fills it).
    drawn: Rc<RefCell<Drawn>>,
    /// Rows not drawn yet, as the last render said: the view is drawn again when it moves.
    rendered: Cell<usize>,
    /// The selected row: the one Up and Down move from.
    cursor: Rc<Cell<usize>>,
    cut: bool,
    scroll: UniformListScrollHandle,
    /// The list is a Tab stop, so the keyboard can move through it.
    focus: FocusHandle,
    label: SharedString,
    name: &'static str,
}

impl Side {
    fn new(
        name: &'static str,
        caption: &'static str,
        empty: &'static str,
        text: Option<FullText>,
        cut: bool,
        tab: isize,
        cx: &mut Context<SettingsSyncModal>,
    ) -> Self {
        let text = text.filter(|text| text.count() > 0).map(Rc::new);
        let count = text.as_ref().map_or(0, |text| text.count());
        let mut label = match &text {
            Some(text) => format!("{caption}: {}", rows_text(text.count())),
            None => format!("{caption}: {empty}"),
        };
        if cut && text.is_some() {
            label.push_str(", shortened in the list");
        }
        Self {
            caption,
            empty,
            text,
            drawn: Rc::new(RefCell::new(Drawn::new(count))),
            rendered: Cell::new(count),
            cursor: Rc::new(Cell::new(0)),
            cut,
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle().tab_stop(true).tab_index(tab),
            label: label.into(),
            name,
        }
    }

    fn count(&self) -> usize {
        self.text.as_ref().map_or(0, |text| text.count())
    }

    /// Rows not drawn yet.
    fn missing(&self) -> usize {
        self.drawn.borrow().missing()
    }
}

/// The view on show: the row of the page it belongs to and the two values.
pub(super) struct FullView {
    /// The row (on the page) whose `Show full value` button opened the view.
    pub row: usize,
    /// "Full value of <path>, row N of M".
    label: SharedString,
    remote: Side,
    local: Side,
    /// The text size the rows were set at in the last render.
    fit: Cell<Pixels>,
    /// A whole row fits the list's width at that size (else rows clip and none count as shown).
    fits: Cell<bool>,
}

impl FullView {
    /// `path` is escaped text; `place` is (the change's index among all, how many there are).
    pub(super) fn new(
        row: usize,
        path: &str,
        place: (usize, usize),
        opened: Opened,
        cut: (bool, bool),
        cx: &mut Context<SettingsSyncModal>,
    ) -> Self {
        Self {
            row,
            label: format!("Full value of {path}, row {} of {}", place.0 + 1, place.1).into(),
            remote: Side::new(
                "zenith-settings-sync-exec-full-remote",
                "In the synced copy",
                REMOVED,
                opened.remote,
                cut.0,
                1,
                cx,
            ),
            local: Side::new(
                "zenith-settings-sync-exec-full-local",
                "On this Mac",
                NOT_SET,
                opened.local,
                cut.1,
                2,
                cx,
            ),
            fit: Cell::new(px(0.)),
            fits: Cell::new(true),
        }
    }

    /// Rows of the synced value not drawn yet (0 when it has none).
    pub(super) fn remote_missing(&self) -> usize {
        self.remote.missing()
    }

    /// Rows in the synced value.
    pub(super) fn remote_count(&self) -> usize {
        self.remote.count()
    }

    /// The count of rows not drawn yet is not what the last render said.
    pub(super) fn count_moved(&self) -> bool {
        self.remote.rendered.get() != self.remote.missing()
    }

    #[cfg(test)]
    /// (rows of the synced value, rows of the local value); `None`: that side has no value.
    pub(super) fn row_counts(&self) -> (Option<usize>, Option<usize>) {
        (
            self.remote.text.as_ref().map(|text| text.count()),
            self.local.text.as_ref().map(|text| text.count()),
        )
    }

    #[cfg(test)]
    /// The text of every row of each side, put together.
    pub(super) fn texts(&self) -> (String, String) {
        let join = |side: &Side| {
            side.text
                .iter()
                .flat_map(|text| (0..text.count()).filter_map(|ix| text.row(ix)))
                .collect::<String>()
        };
        (join(&self.remote), join(&self.local))
    }

    #[cfg(test)]
    /// What the view is called for a screen reader.
    pub(super) fn label(&self) -> &str {
        &self.label
    }

    #[cfg(test)]
    /// The Tab stops of the two lists: synced, local.
    pub(super) fn list_focus(&self) -> [FocusHandle; 2] {
        [self.remote.focus.clone(), self.local.focus.clone()]
    }

    #[cfg(test)]
    /// What each list is called for a screen reader: synced, local.
    pub(super) fn list_labels(&self) -> [String; 2] {
        [self.remote.label.to_string(), self.local.label.to_string()]
    }

    #[cfg(test)]
    /// The selected row of each list: synced, local.
    pub(super) fn cursors(&self) -> [usize; 2] {
        [self.remote.cursor.get(), self.local.cursor.get()]
    }

    #[cfg(test)]
    /// The text size the rows were set at in the last render.
    pub(super) fn fit(&self) -> Pixels {
        self.fit.get()
    }

    #[cfg(test)]
    /// A whole row fits the list's width at the size the rows were set at.
    pub(super) fn fits(&self) -> bool {
        self.fits.get()
    }

    #[cfg(test)]
    /// Whether row `ix` of the synced value was shown.
    pub(super) fn remote_shown(&self, ix: usize) -> bool {
        self.remote.drawn.borrow().seen.get(ix).copied() == Some(true)
    }

    #[cfg(test)]
    /// How far the synced list is scrolled and how tall it is inside (`None` before layout).
    pub(super) fn remote_view(&self) -> Option<(Pixels, Pixels)> {
        let state = self.remote.scroll.0.borrow();
        let size = state.last_item_size?;
        Some((-state.base_handle.offset().y, size.item.height))
    }

    #[cfg(test)]
    /// Rows of the synced value not drawn yet, and how many it has.
    pub(super) fn drawn_counts(&self) -> (usize, usize) {
        (self.remote.missing(), self.remote.count())
    }
}

fn rows_text(count: usize) -> String {
    if count == 1 {
        "1 row".to_owned()
    } else {
        format!("{count} rows")
    }
}

/// Where the selected row goes for a key (`up`, `down`, `pageup`, `pagedown`, `home`, `end`) and
/// which edge of the list it is brought to; `None` for any other key or a list without rows. A
/// page is `page` rows.
fn move_cursor(
    key: &str,
    cursor: usize,
    count: usize,
    page: usize,
) -> Option<(usize, ScrollStrategy)> {
    let last = count.checked_sub(1)?;
    Some(match key {
        "up" => (cursor.saturating_sub(1), ScrollStrategy::Top),
        "down" => ((cursor + 1).min(last), ScrollStrategy::Bottom),
        "pageup" => (cursor.saturating_sub(page), ScrollStrategy::Top),
        "pagedown" => ((cursor + page).min(last), ScrollStrategy::Bottom),
        "home" => (0, ScrollStrategy::Top),
        "end" => (last, ScrollStrategy::Bottom),
        _ => return None,
    })
}

/// Moves `handle` for a scroll key (`up`, `down`, `pageup`, `pagedown`, `home`, `end`) and says
/// whether the key was one. The offset stays inside the content.
pub(super) fn scroll_key(handle: &ScrollHandle, key: &str, line: Pixels, page: Pixels) -> bool {
    let (offset, max) = (handle.offset(), handle.max_offset().y);
    let target = match key {
        "up" => offset.y + line,
        "down" => offset.y - line,
        "pageup" => offset.y + page,
        "pagedown" => offset.y - page,
        "home" => px(0.),
        "end" => -max,
        _ => return false,
    };
    handle.set_offset(point(offset.x, target.min(px(0.)).max(-max)));
    true
}

/// The text size at which [`ROW_CHARS`] of the widest printable character of the buffer font fit
/// in `avail`, and whether they do: `base` when they fit, else smaller, never under [`MIN_TEXT`].
/// The widest, not the advance of one letter, so a proportional buffer font fits as well. Not
/// fitting (the floor is still too wide, or no advance could be measured) is `false`.
fn fitted_size(base: Pixels, avail: Pixels, window: &Window, cx: &App) -> (Pixels, bool) {
    let family = theme::theme_settings(cx).buffer_font(cx).family.clone();
    let system = window.text_system();
    // The font the rows are set in: the buffer family, normal weight (`side_block` sets both).
    let mut style = window.text_style();
    style.font_family = family;
    style.font_weight = FontWeight::NORMAL;
    style.font_features = FontFeatures::default();
    let font_id = system.resolve_font(&style.font());
    let widest = (' '..='~')
        .filter_map(|ch| system.advance(font_id, base, ch).ok())
        .fold(px(0.), |widest, size| widest.max(size.width));
    // A little room over the sum of the advances: glyph positions are rounded.
    let need = widest * (ROW_CHARS as f32 * 1.02);
    if need <= px(0.) {
        return (base, false);
    }
    if need <= avail {
        return (base, true);
    }
    let size = base * (avail / need);
    if size >= MIN_TEXT {
        (size, true)
    } else {
        (MIN_TEXT, false)
    }
}

impl SettingsSyncModal {
    /// The full-value view: the synced value above this Mac's, each with its own list.
    pub(super) fn exec_full_step(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let syncing = self.syncing(cx);
        let Some((full, back)) = self
            .exec
            .as_ref()
            .and_then(|view| Some((view.full.as_ref()?, view.back_focus.clone())))
        else {
            return self.exec_wrap(div(), None, cx);
        };
        let rem = window.rem_size();
        // Snapped to a device pixel as the layout does: the list places row `ix` at the snapped
        // height times `ix`, so the whole-row test must use the same height.
        let row_h = window.pixel_snap(rems(1.5).to_pixels(rem));
        // The dialog's chrome (title, message, two headings, footer) takes about 360 px at the
        // standard text size and grows with it: the two lists share the rest.
        let chrome = rems(360. / 16.).to_pixels(rem);
        // At least one whole row, so a very large text size still lets a row be shown. The focus
        // ring is a 2 px border against the 1 px one (2 px less inside the list): a row more than
        // that, so a row is whole with the keyboard focus on the list as well.
        let room = ((window.viewport_size().height - chrome).max(px(160.)) / 2.)
            .max(px(80.))
            .max(row_h + px(2.));
        // A row's text may use the dialog's width less its frame (2), its body padding (40), the
        // list's border (2), the row's padding (16) and a little more.
        let avail = extra_wide_width(window.viewport_size().width, rem) - px(64.);
        let (size, fits) = fitted_size(tokens::FS_BASE.to_pixels(rem), avail, window, cx);
        full.fit.set(size);
        full.fits.set(fits);
        full.remote.rendered.set(full.remote.missing());
        let body = v_flex()
            .pt(px(8.))
            .gap(px(10.))
            .when(!fits, |body| {
                body.child(paragraph(
                    "zenith-settings-sync-exec-full-narrow",
                    NARROW,
                    cx.theme().colors().text,
                ))
            })
            .child(side_block(
                &full.remote,
                true,
                (row_h, room, size, fits),
                cx,
            ))
            .child(side_block(
                &full.local,
                false,
                (row_h, room, size, fits),
                cx,
            ))
            .when(full.remote.missing() > 0, |body| {
                // The synced value waits for its last rows: read what was drawn after painting.
                body.child(super::exec_step::measure_after_paint(
                    cx,
                    ExecView::note_drawn,
                ))
            });
        let hint: SharedString = if syncing {
            SYNCING_HINT.into()
        } else {
            BACK_HINT.into()
        };
        let dialog = AlertDialog::new(
            "zenith-settings-sync-exec-full",
            Tone::Warn,
            "Full value",
            &self.focus_handle,
        )
        .icon(IconName::Warning)
        .extra_wide()
        .message(full.label.clone())
        .child(body)
        .footer(
            div()
                .debug_selector(|| "zenith-settings-sync-exec-back".into())
                .child(
                    ZButton::primary("zenith-settings-sync-exec-back", "Back")
                        .medium()
                        .disabled(syncing)
                        .aria_label("Back to the list of changes")
                        .aria_description(hint)
                        .tab_index(3)
                        .track_focus(&back)
                        .on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| {
                            // A double click is one answer: the second click would land on the
                            // list's footer.
                            if first_click(event) {
                                this.exec_back(window, cx)
                            }
                        })),
                ),
        );
        self.exec_wrap(dialog, None, cx)
    }
}

/// A value: its heading (what it is, the cut badge, how many rows, for the synced value how many
/// were not drawn yet) and its list. `sizes` is (row height, room for the list, text size, whether
/// a whole row fits the width at that size).
fn side_block(
    side: &Side,
    synced: bool,
    sizes: (Pixels, Pixels, Pixels, bool),
    cx: &mut Context<SettingsSyncModal>,
) -> AnyElement {
    let (row_h, room, text_size, fits) = sizes;
    let colors = cx.theme().colors();
    let (text, muted) = (colors.text, colors.text_muted);
    let name = side.name;
    let mut heading = h_flex().gap(px(6.)).items_center().child(
        div()
            .text_size(tokens::FS_SMALL)
            .text_color(muted)
            .child(side.caption),
    );
    if side.cut {
        heading = heading.child(
            div()
                .debug_selector(move || format!("{name}-cut"))
                .child(Badge::new("Cut", Tone::Warn)),
        );
    }
    let content = match &side.text {
        Some(rows) => {
            let count = rows.count();
            heading = heading.child(
                div()
                    .text_size(tokens::FS_SMALL)
                    .text_color(muted)
                    .child(rows_text(count)),
            );
            let missing = side.missing();
            // Once the list has drawn its first rows (before that nothing is known).
            let not_shown = (synced && missing > 0 && missing < count)
                .then(|| format!("{missing} of {count} rows not yet shown"));
            if let Some(not_shown) = not_shown.clone() {
                heading = heading.child(paragraph(
                    "zenith-settings-sync-exec-full-missing",
                    not_shown,
                    muted,
                ));
            }
            let inner = (row_h * count as f32).min(room);
            let height = inner + px(2.);
            // A page is the rows in view less one, so paging draws every row.
            let page = ((inner / row_h).floor() as usize).saturating_sub(1).max(1);
            let (shown, drawn) = (Rc::clone(rows), Rc::clone(&side.drawn));
            let (cursor, focus) = (Rc::clone(&side.cursor), side.focus.clone());
            let (this, scroll) = (cx.entity_id(), side.scroll.clone());
            let handle = side.scroll.clone();
            let list = uniform_list(
                ElementId::from(SharedString::from(format!("{name}-rows"))),
                count,
                {
                    let (cursor, focus) = (Rc::clone(&cursor), focus);
                    move |range, window, cx| {
                        // Only rows whole inside the list count, and only when they do not clip.
                        // The list measured itself before it asks for rows (and `None` is its
                        // first measuring call): a row it has not placed counts for nothing.
                        if fits {
                            let view = {
                                let state = handle.0.borrow();
                                state
                                    .last_item_size
                                    .map(|size| (-state.base_handle.offset().y, size.item.height))
                            };
                            drawn
                                .borrow_mut()
                                .mark(whole_rows(range.clone(), row_h, view));
                        }
                        let colors = cx.theme().colors();
                        let (selected, active) = (cursor.get(), focus.is_focused(window));
                        range
                            .map(|ix| {
                                let line = SharedString::from(shown.row(ix).unwrap_or_default());
                                let current = ix == selected;
                                div()
                                    .id(ElementId::from((name, ix)))
                                    .debug_selector(move || format!("{name}-row-{ix}"))
                                    .role(Role::ListItem)
                                    .aria_label(line.clone())
                                    .aria_position_in_set(ix + 1)
                                    .aria_size_of_set(count)
                                    .when(current, |row| {
                                        row.aria_selected(true).bg(colors.element_selected)
                                    })
                                    // Only the list that holds focus claims it: two claims in one
                                    // frame panic in debug builds.
                                    .when(current && active, |row| row.aria_active_descendant())
                                    .h(row_h)
                                    .px(px(8.))
                                    .flex()
                                    .items_center()
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .font_buffer(cx)
                                    // The width the text was fitted with.
                                    .font_weight(FontWeight::NORMAL)
                                    .font_features(FontFeatures::default())
                                    .text_size(text_size)
                                    .text_color(colors.text)
                                    .child(line)
                            })
                            .collect()
                    }
                },
            )
            .track_scroll(&side.scroll)
            .size_full();
            let mut description = KEYS_HINT.to_owned();
            if let Some(not_shown) = &not_shown {
                description = format!("{description}. {not_shown}");
            }
            div()
                .id(ElementId::from(SharedString::from(format!("{name}-list"))))
                .debug_selector(move || format!("{name}-list"))
                .role(Role::List)
                .aria_label(side.label.clone())
                .aria_description(description)
                .aria_keyshortcuts(KEYS)
                .track_focus(&side.focus)
                .focus_visible(|style| style.border_2().border_color(colors.border_focused))
                .on_key_down(move |event, _, cx| {
                    let key = event.keystroke.key.as_str();
                    let Some((to, strategy)) = move_cursor(key, cursor.get(), count, page) else {
                        return;
                    };
                    cursor.set(to);
                    scroll.scroll_to_item(to, strategy);
                    cx.notify(this);
                    cx.stop_propagation();
                })
                .h(height)
                .w_full()
                .border_1()
                .border_color(colors.border_variant)
                .rounded(tokens::R_CARD)
                .bg(colors.element_background)
                .text_color(text)
                .child(list)
                .into_any_element()
        }
        None => div()
            .id(ElementId::from(SharedString::from(format!("{name}-empty"))))
            .debug_selector(move || format!("{name}-empty"))
            .role(Role::Label)
            .aria_label(side.label.clone())
            .text_size(tokens::FS_BASE)
            .text_color(muted)
            .child(side.empty)
            .into_any_element(),
    };
    v_flex()
        .gap(px(4.))
        .child(heading)
        .child(content)
        .into_any_element()
}
