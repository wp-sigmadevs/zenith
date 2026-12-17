//! The exec confirm step of the Settings Sync dialog (plan UI-56 56.6e-4b): the settings a pull
//! would change that run commands or redirect traffic (`SettingsSync::pending_exec`), as a list
//! the user reads before anything is applied. It draws [`ExecModel`] and calls
//! `approve_exec` / `decline_exec`; what is escaped and when `Apply` is possible is the model's.
//!
//! The step is built when the status turns into `NeedsYou(ConfirmExec)` (the dialog opening on it
//! counts), kept while a run goes (its buttons are off) and dropped for any other status. Nothing
//! is recorded before `Apply`: closing the dialog any other way records nothing either.
//!
//! `Not now` is the default and the landing of focus: Enter (on the dialog or on the button) and
//! Esc both decline every file and close the dialog; sync asks again at the next run. `Apply` is
//! a danger button that nothing else answers: no Enter on the dialog, no repeated click, and it
//! stays off until every page was shown and every cut value was opened. The text of the rows (the
//! path and both values) is the remote copy's, escaped by the model; it wraps and is never cut or
//! ellipsized, so padding cannot push other text out of view.
//!
//! The values of a cut row open in their own view (56.6e-4c). Until that is built `Show full
//! value` only marks the row opened (the model's `open_row`) and says so: the step must not ship
//! before 4c.
use std::rc::Rc;

use gpui::{
    AnyElement, ClickEvent, Context, DismissEvent, ElementId, FocusHandle, Role, ScrollHandle,
    Window, point,
};
use ui::prelude::*;
use zenith_ui::{AlertDialog, Badge, InlineMessage, Tone, ZButton, tokens};

use super::{
    SYNCING_HINT, SettingsSyncModal,
    conflicts::first_click,
    exec::{ExecModel, PAGE_ROWS, Row},
    paragraph,
};
use crate::{NeedsYou, Status, classify::ExecChange};

const TITLE: &str = "Synced settings change commands Zenith can run";
const NOT_NOW_HINT: &str = "Applies nothing; sync asks again at the next sync";
pub(super) const STALE_NOTE: &str = "The changes on GitHub changed while this was open. Nothing was applied; \
    check them and choose again.";
const CUT_NOTE: &str = "This value is longer than shown. Open the full value before applying.";
const NOT_SET: &str = "Not set";
const REMOVED: &str = "Removed by the synced copy";
const APPLY_HINT: &str = "Records your approval and syncs now";
const APPLY_READY: &str = "Apply is now available";

/// A row of the page on show with the texts its elements read, built once per page (and for the
/// row whose button was pressed), so drawing escapes and formats nothing.
#[derive(Clone)]
struct ShownRow {
    row: Row,
    path: SharedString,
    in_file: SharedString,
    /// What the card and nothing else reads: the path and the file.
    group_label: SharedString,
    local: SharedString,
    local_label: SharedString,
    remote: SharedString,
    remote_label: SharedString,
    show_label: SharedString,
}

impl ShownRow {
    fn new(row: Row) -> Self {
        let value = |caption: &str, shown: Option<&str>, empty: &str, cut: bool| {
            let spoken = shown.unwrap_or(empty);
            let label = if cut {
                format!("{caption} (cut, longer than shown): {spoken}")
            } else {
                format!("{caption}: {spoken}")
            };
            (
                SharedString::from(spoken.to_owned()),
                SharedString::from(label),
            )
        };
        let (local, local_label) = value("On this Mac", row.local.as_deref(), NOT_SET, false);
        let (remote, remote_label) = value(
            "In the synced copy",
            row.remote.as_deref(),
            REMOVED,
            row.cut,
        );
        let show_label = if row.opened {
            format!("Full value of {} opened", row.path)
        } else {
            format!("Show full value of {}", row.path)
        };
        Self {
            path: row.path.clone().into(),
            in_file: format!("In {}", row.file).into(),
            group_label: format!("{} in {}", row.path, row.file).into(),
            local,
            local_label,
            remote,
            remote_label,
            show_label: show_label.into(),
            row,
        }
    }
}

/// The step on show: the model and what the view needs around it.
pub(super) struct ExecView {
    model: ExecModel,
    /// The page on show, built when the page changes (not on every frame).
    rows: Rc<Vec<ShownRow>>,
    /// The list changed behind the dialog; the rebuilt step says so.
    stale: bool,
    prev_focus: FocusHandle,
    next_focus: FocusHandle,
    /// One handle for each `Show full value` button of a page.
    show_focus: Vec<FocusHandle>,
    scroll: ScrollHandle,
    /// The row the list last scrolled to because its button took focus.
    followed: Option<usize>,
}

impl ExecView {
    /// `None` when nothing waits.
    pub(super) fn new(
        pending: Vec<(String, ExecChange)>,
        stale: bool,
        cx: &mut Context<SettingsSyncModal>,
    ) -> Option<Self> {
        let model = ExecModel::new(pending)?;
        let mut view = Self {
            model,
            rows: Rc::default(),
            stale,
            prev_focus: cx.focus_handle(),
            next_focus: cx.focus_handle(),
            show_focus: (0..PAGE_ROWS).map(|_| cx.focus_handle()).collect(),
            scroll: ScrollHandle::new(),
            followed: None,
        };
        view.refresh_rows();
        Some(view)
    }

    /// Builds the rows of the page on show.
    fn refresh_rows(&mut self) {
        self.rows = Rc::new(self.model.rows().into_iter().map(ShownRow::new).collect());
    }
}

/// The ids of a page's row buttons differ from page to page, so the accessibility tree sees new
/// controls (and reads them again) after paging.
fn row_id(name: &'static str, page: usize, row: usize) -> ElementId {
    ElementId::from((name, page * PAGE_ROWS + row))
}

/// Not now is a new element for each page, for the same reason.
fn not_now_id(page: usize) -> ElementId {
    ElementId::from(("zenith-settings-sync-exec-not-now", page))
}

fn changes_text(count: usize) -> String {
    if count == 1 {
        "1 change".to_owned()
    } else {
        format!("{count} changes")
    }
}

/// What stops `Apply`, in words (`None` when nothing does).
fn apply_reason(model: &ExecModel) -> Option<String> {
    let mut parts = Vec::new();
    let pages = model.unseen_pages();
    if pages > 0 {
        let noun = if pages == 1 { "page" } else { "pages" };
        parts.push(format!("show the {pages} {noun} you have not seen"));
    }
    let cut = model.unopened();
    if cut > 0 {
        let noun = if cut == 1 { "change" } else { "changes" };
        parts.push(format!("open the full value of {cut} cut {noun}"));
    }
    if parts.is_empty() {
        None
    } else {
        Some(format!("To apply: {}.", parts.join(" and ")))
    }
}

/// What Previous and Next say besides their names: the page on show.
pub(super) fn pager_hint(syncing: bool, page: usize, pages: usize) -> String {
    if syncing {
        SYNCING_HINT.to_owned()
    } else {
        page_text(page, pages)
    }
}

fn page_text(page: usize, pages: usize) -> String {
    format!("Page {} of {pages}", page + 1)
}

/// What Not now says besides its name: the note about a changed list, the page (the list behind
/// it is long), and what it does.
pub(super) fn not_now_hint(syncing: bool, stale: bool, page: usize, pages: usize) -> String {
    if syncing {
        return SYNCING_HINT.to_owned();
    }
    let mut parts = Vec::new();
    if stale {
        parts.push(STALE_NOTE.to_owned());
    }
    if pages > 1 {
        parts.push(format!("{} shown.", page_text(page, pages)));
    }
    parts.push(NOT_NOW_HINT.to_owned());
    parts.join(" ")
}

/// What `Show full value` says besides its name: why it matters, or that Apply is ready.
pub(super) fn show_hint(
    syncing: bool,
    opened: bool,
    can_apply: bool,
    reason: Option<&SharedString>,
) -> Option<SharedString> {
    if syncing {
        Some(SYNCING_HINT.into())
    } else if opened && can_apply {
        Some(APPLY_READY.into())
    } else {
        reason.cloned()
    }
}

#[cfg(test)]
impl SettingsSyncModal {
    /// (page from 0, pages, `Apply` possible, the rebuilt-after-a-change note shows).
    pub(super) fn exec_state(&self) -> Option<(usize, usize, bool, bool)> {
        self.exec.as_ref().map(|view| {
            (
                view.model.page(),
                view.model.pages(),
                view.model.can_apply(),
                view.stale,
            )
        })
    }

    /// The rows on show, as drawn.
    pub(super) fn exec_rows(&self) -> Vec<Row> {
        self.exec
            .as_ref()
            .map(|view| view.rows.iter().map(|shown| shown.row.clone()).collect())
            .unwrap_or_default()
    }

    /// The element ids of the `Show full value` buttons on show.
    pub(super) fn exec_show_ids(&self) -> Vec<ElementId> {
        let Some(view) = self.exec.as_ref() else {
            return Vec::new();
        };
        let page = view.model.page();
        (0..view.rows.len())
            .map(|row| row_id("zenith-settings-sync-exec-show", page, row))
            .collect()
    }

    /// The element id of Not now.
    pub(super) fn exec_not_now_id(&self) -> Option<ElementId> {
        self.exec.as_ref().map(|view| not_now_id(view.model.page()))
    }

    /// The `Show full value` focus handle of a row.
    pub(super) fn exec_show_focus(&self, row: usize) -> Option<FocusHandle> {
        self.exec.as_ref().map(|view| view.show_focus[row].clone())
    }

    /// The pager's focus handles: Previous, Next.
    pub(super) fn exec_pager_focus(&self) -> Option<[FocusHandle; 2]> {
        self.exec
            .as_ref()
            .map(|view| [view.prev_focus.clone(), view.next_focus.clone()])
    }

    /// Replaces the step's list by one the session does not hold (a list that changed behind the
    /// dialog).
    pub(super) fn exec_replace(
        &mut self,
        pending: Vec<(String, ExecChange)>,
        cx: &mut Context<Self>,
    ) {
        self.exec = ExecView::new(pending, false, cx);
        cx.notify();
    }

    /// The offset of the row list (0 at the top).
    pub(super) fn exec_scroll_y(&self) -> Option<Pixels> {
        self.exec.as_ref().map(|view| view.scroll.offset().y)
    }
}

impl SettingsSyncModal {
    /// Builds the step when the status needs an exec confirm (and no sign-in step is open), keeps
    /// it while a run goes (its buttons are off), and drops it for any other status.
    pub(super) fn refresh_exec(&mut self, status: &Status, cx: &mut Context<Self>) {
        if *status == Status::NeedsYou(NeedsYou::ConfirmExec) {
            let pending = self.sync.read(cx).pending_exec();
            self.exec = ExecView::new(pending, false, cx);
            self.exec_stale = false;
        } else if *status != Status::Syncing {
            self.exec = None;
        } else {
            self.exec_stale = false;
        }
    }

    /// `Show full value` for a row of the page on show. Until 56.6e-4c this only marks the row
    /// opened.
    fn exec_open(&mut self, row: usize, cx: &mut Context<Self>) {
        if self.syncing(cx) {
            return;
        }
        let Some(view) = self.exec.as_mut() else {
            return;
        };
        let wanted = view
            .model
            .row_flags(row)
            .is_some_and(|(cut, opened)| cut && !opened);
        if wanted && view.model.mark_opened(row) {
            // Only this row changes: its button now reads as opened.
            let rows = Rc::make_mut(&mut view.rows);
            if let Some(shown) = rows.get_mut(row) {
                let mut opened = shown.row.clone();
                opened.opened = true;
                *shown = ShownRow::new(opened);
            }
        }
        cx.notify();
    }

    /// Previous or Next. Focus rests on Not now afterwards, whichever button was pressed.
    fn exec_page(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.syncing(cx) {
            return;
        }
        let Some(view) = self.exec.as_mut() else {
            return;
        };
        let moved = if forward {
            view.model.next_page()
        } else {
            view.model.prev_page()
        };
        if moved {
            view.refresh_rows();
            view.scroll.set_offset(point(px(0.), px(0.)));
            view.followed = None;
        }
        self.cancel_focus.clone().focus(window, cx);
        cx.notify();
    }

    /// Not now (Enter, Esc, the button): every file is declined, nothing is applied, the dialog
    /// closes. While a run goes there is nothing to answer, so Esc only closes the dialog.
    pub(super) fn exec_not_now(&mut self, cx: &mut Context<Self>) {
        if self.syncing(cx) {
            cx.emit(DismissEvent);
            return;
        }
        let Some(view) = self.exec.take() else {
            return;
        };
        let files: Vec<String> = view.model.files().into_iter().map(str::to_owned).collect();
        self.sync.update(cx, |sync, _| {
            for file in &files {
                sync.decline_exec(file);
            }
        });
        cx.emit(DismissEvent);
    }

    /// Apply: approves what the dialog showed, only while the session still holds exactly that,
    /// then runs one sync. A list that changed since is rebuilt from the session and nothing is
    /// recorded.
    fn exec_apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.syncing(cx) {
            return;
        }
        let Some(view) = self.exec.take() else {
            return;
        };
        let Some(approval) = view.model.approve() else {
            self.exec = Some(view);
            return;
        };
        let fresh = self.sync.read(cx).pending_exec();
        let current = view.model.is_current(&fresh);
        let recorded = if current {
            self.sync.update(cx, |sync, _| sync.approve_exec(approval))
        } else {
            0
        };
        if !current || recorded != view.model.len() {
            if recorded > 0 {
                // Whatever was recorded is not what the user looked at: forget it.
                let files: Vec<String> =
                    view.model.files().into_iter().map(str::to_owned).collect();
                self.sync.update(cx, |sync, _| {
                    for file in &files {
                        sync.decline_exec(file);
                    }
                });
            }
            let pending = self.sync.read(cx).pending_exec();
            self.exec = ExecView::new(pending, true, cx);
            // Nothing is left to confirm: the status view says nothing was applied.
            self.exec_stale = self.exec.is_none();
            let status = *self.sync.read(cx).status();
            self.landing(&status).clone().focus(window, cx);
            cx.notify();
            return;
        }
        drop(view);
        self.sync.update(cx, |sync, cx| sync.sync_now(cx));
        // The run is under way: the step is gone and focus rests on the status row (it names the
        // run).
        let status = *self.sync.read(cx).status();
        self.refresh_exec(&status, cx);
        self.landing(&status).clone().focus(window, cx);
        cx.notify();
    }

    /// The root of the step: Esc and Enter are Not now (and stop there), unless focus is on a
    /// control that answers Enter itself.
    fn exec_wrap(&self, dialog: impl IntoElement, cx: &mut Context<Self>) -> AnyElement {
        div()
            .on_action(cx.listener(|this, _: &menu::Cancel, _, cx| {
                this.exec_not_now(cx);
                cx.stop_propagation();
            }))
            .on_action(cx.listener(|this, _: &menu::Confirm, _, cx| {
                // While a run goes the buttons are off and Enter has nothing to answer.
                if !this.syncing(cx) {
                    this.exec_not_now(cx);
                }
            }))
            .child(dialog)
            .into_any_element()
    }

    /// The list of changes, a page at a time.
    pub(super) fn exec_step(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let syncing = self.syncing(cx);
        let Some(view) = self.exec.as_mut() else {
            return self.exec_wrap(div(), cx);
        };
        // Tab moved focus to a button below the fold: the list follows it.
        let focused = view.show_focus.iter().position(|h| h.is_focused(window));
        if let Some(row) = focused.filter(|row| view.followed != Some(*row)) {
            view.scroll.scroll_to_item(row);
        }
        view.followed = focused;
        let (page, pages, total) = (view.model.page(), view.model.pages(), view.model.len());
        let (rows, can_apply) = (Rc::clone(&view.rows), view.model.can_apply());
        let reason: Option<SharedString> = apply_reason(&view.model).map(Into::into);
        let (stale, scroll) = (view.stale, view.scroll.clone());
        let show_focus = view.show_focus.clone();
        let (prev_focus, next_focus) = (view.prev_focus.clone(), view.next_focus.clone());
        let page_text = SharedString::from(page_text(page, pages));

        // The dialog's own chrome (title, message, pager, note, footer) takes about 300 px of the
        // window at the standard text size, and grows with it: the list gets the rest, and scrolls.
        let chrome = rems(300. / 16.).to_pixels(window.rem_size());
        let list_height = (window.viewport_size().height - chrome).max(px(160.));
        let colors = cx.theme().colors();
        let (text, muted) = (colors.text, colors.text_muted);
        let mut dialog = AlertDialog::new(
            "zenith-settings-sync-exec-step",
            Tone::Warn,
            TITLE,
            &self.focus_handle,
        )
        .icon(IconName::Warning)
        .extra_wide()
        .message(format!(
            "The synced copy changes {} that run commands or redirect traffic. Nothing is \
             applied until you choose Apply.",
            changes_text(total)
        ));

        let mut body = v_flex().pt(px(8.)).gap(px(8.));
        if stale {
            body = body.child(
                div()
                    .debug_selector(|| "zenith-settings-sync-exec-stale".into())
                    .child(InlineMessage::new(Tone::Warn, STALE_NOTE)),
            );
        }
        // Tab order: the pager, the rows' buttons, then the footer.
        let mut index = 0;
        let mut next = move || {
            index += 1;
            index
        };
        if pages > 1 {
            let pager_hint = SharedString::from(pager_hint(syncing, page, pages));
            body = body.child(
                h_flex()
                    .gap(px(8.))
                    .items_center()
                    .child(
                        div()
                            .debug_selector(|| "zenith-settings-sync-exec-prev".into())
                            .child(
                                ZButton::secondary(
                                    ElementId::from(("zenith-settings-sync-exec-prev", page)),
                                    "Previous",
                                )
                                .medium()
                                .disabled(syncing || page == 0)
                                .aria_label("Previous page")
                                .aria_description(pager_hint.clone())
                                .tab_index(next())
                                .track_focus(&prev_focus)
                                .on_click(cx.listener(
                                    |this, event: &ClickEvent, window, cx| {
                                        // A double click would page twice, past a page the user
                                        // never saw.
                                        if first_click(event) {
                                            this.exec_page(false, window, cx)
                                        }
                                    },
                                )),
                            ),
                    )
                    .child(paragraph("zenith-settings-sync-exec-page", page_text, text))
                    .child(
                        div()
                            .debug_selector(|| "zenith-settings-sync-exec-next".into())
                            .child(
                                ZButton::secondary(
                                    ElementId::from(("zenith-settings-sync-exec-next", page)),
                                    "Next",
                                )
                                .medium()
                                .disabled(syncing || page + 1 == pages)
                                .aria_label("Next page")
                                .aria_description(pager_hint)
                                .tab_index(next())
                                .track_focus(&next_focus)
                                .on_click(cx.listener(
                                    |this, event: &ClickEvent, window, cx| {
                                        if first_click(event) {
                                            this.exec_page(true, window, cx)
                                        }
                                    },
                                )),
                            ),
                    ),
            );
        }
        let row_elements: Vec<AnyElement> = rows
            .iter()
            .enumerate()
            .map(|(ix, row)| {
                let tab = next();
                self.exec_row(
                    ExecRowArgs {
                        page,
                        ix,
                        syncing,
                        can_apply,
                        tab,
                        reason: reason.as_ref(),
                    },
                    row,
                    &show_focus[ix],
                    cx,
                )
            })
            .collect();
        body = body.child(
            v_flex()
                .id("zenith-settings-sync-exec-rows")
                .debug_selector(|| "zenith-settings-sync-exec-rows".into())
                .max_h(list_height)
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .gap(px(8.))
                .children(row_elements),
        );
        if let Some(reason) = reason.clone() {
            body = body.child(paragraph("zenith-settings-sync-exec-reason", reason, muted));
        }
        dialog = dialog.child(body);

        let apply_name = if total == 1 {
            "Apply this change".to_owned()
        } else {
            format!("Apply these {total} changes")
        };
        let apply_hint: SharedString = if syncing {
            SYNCING_HINT.into()
        } else {
            reason.unwrap_or_else(|| APPLY_HINT.into())
        };
        let not_now_hint = SharedString::from(not_now_hint(syncing, stale, page, pages));
        dialog = dialog
            .footer(
                div()
                    .debug_selector(|| "zenith-settings-sync-exec-apply".into())
                    .child(
                        ZButton::danger("zenith-settings-sync-exec-apply", "Apply")
                            .medium()
                            .disabled(syncing || !can_apply)
                            .aria_label(apply_name)
                            .aria_description(apply_hint)
                            .tab_index(next())
                            .track_focus(&self.submit_focus)
                            .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                                // A double click is one answer, not two.
                                if first_click(event) {
                                    this.exec_apply(window, cx)
                                }
                            })),
                    ),
            )
            .footer(
                div()
                    .debug_selector(|| "zenith-settings-sync-exec-not-now".into())
                    .child(
                        ZButton::primary(not_now_id(page), "Not now")
                            .medium()
                            .disabled(syncing)
                            .aria_description(not_now_hint)
                            .tab_index(next())
                            .track_focus(&self.cancel_focus)
                            .on_click(cx.listener(|this, _, _, cx| this.exec_not_now(cx))),
                    ),
            );
        self.exec_wrap(dialog, cx)
    }

    /// One change: its place, the two values, and for a cut value the badge and the button.
    fn exec_row(
        &self,
        args: ExecRowArgs,
        shown: &ShownRow,
        focus: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ExecRowArgs {
            page,
            ix,
            syncing,
            can_apply,
            tab,
            reason,
        } = args;
        let row = &shown.row;
        let colors = cx.theme().colors();
        let (text, muted) = (colors.text, colors.text_muted);
        let global = page * PAGE_ROWS + ix;
        let value = |name: &'static str, set: bool, shown: &SharedString, label: &SharedString| {
            let body = div()
                .id(ElementId::from((name, global)))
                .debug_selector(move || format!("{name}-{ix}"))
                .role(Role::Label)
                .aria_label(label.clone())
                .min_w_0()
                .text_size(tokens::FS_BASE);
            let body = if set {
                body.font_buffer(cx).text_color(text)
            } else {
                body.text_color(muted)
            };
            body.child(shown.clone())
        };
        let local = value(
            "zenith-settings-sync-exec-local",
            row.local.is_some(),
            &shown.local,
            &shown.local_label,
        );
        let remote = value(
            "zenith-settings-sync-exec-remote",
            row.remote.is_some(),
            &shown.remote,
            &shown.remote_label,
        );
        let caption = |text: &'static str| {
            div()
                .text_size(tokens::FS_SMALL)
                .text_color(muted)
                .child(text)
        };
        let mut remote_head = h_flex()
            .gap(px(6.))
            .items_center()
            .child(caption("In the synced copy"));
        if row.cut {
            remote_head = remote_head.child(
                div()
                    .debug_selector(move || format!("zenith-settings-sync-exec-cut-{ix}"))
                    .child(Badge::new("Cut", Tone::Warn)),
            );
        }
        // The two values sit side by side so a row stays short; each half wraps.
        let values = h_flex()
            .gap(px(12.))
            .items_start()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(caption("On this Mac"))
                    .child(local),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(remote_head)
                    .child(remote),
            );
        let mut card = v_flex()
            .id(ElementId::from(("zenith-settings-sync-exec-row", global)))
            .debug_selector(move || format!("zenith-settings-sync-exec-row-{ix}"))
            .role(Role::Group)
            .aria_label(shown.group_label.clone())
            .flex_none()
            .gap(px(4.))
            .px(px(10.))
            .py(px(6.))
            .rounded(tokens::R_CARD)
            .bg(colors.element_background)
            .child(
                div()
                    .id(ElementId::from(("zenith-settings-sync-exec-path", global)))
                    .debug_selector(move || format!("zenith-settings-sync-exec-path-{ix}"))
                    .role(Role::Label)
                    // The group already reads the file: the path alone, so it is not read twice.
                    .aria_label(shown.path.clone())
                    .min_w_0()
                    .font_buffer(cx)
                    .text_size(tokens::FS_BASE)
                    .text_color(text)
                    .child(shown.path.clone()),
            )
            .child(
                div()
                    .min_w_0()
                    .text_size(tokens::FS_SMALL)
                    .text_color(muted)
                    .child(shown.in_file.clone()),
            )
            .child(values);
        if row.cut {
            let label = if row.opened {
                "Opened"
            } else {
                "Show full value"
            };
            let hint = show_hint(syncing, row.opened, can_apply, reason);
            card = card
                .child(cut_note(ix, if row.opened { "" } else { CUT_NOTE }, muted))
                .child(
                    div()
                        .debug_selector(move || format!("zenith-settings-sync-exec-show-{ix}"))
                        .child(
                            ZButton::secondary(
                                row_id("zenith-settings-sync-exec-show", page, ix),
                                label,
                            )
                            .medium()
                            .disabled(syncing)
                            .aria_label(shown.show_label.clone())
                            .when_some(hint, |b, hint| b.aria_description(hint))
                            .tab_index(tab)
                            .track_focus(focus)
                            .on_click(cx.listener(move |this, _, _, cx| this.exec_open(ix, cx))),
                        ),
                );
        }
        card.into_any_element()
    }
}

/// What `exec_row` needs besides the row.
struct ExecRowArgs<'a> {
    page: usize,
    ix: usize,
    syncing: bool,
    can_apply: bool,
    tab: isize,
    /// What stops `Apply`, in words.
    reason: Option<&'a SharedString>,
}

/// The note under a cut value (nothing once it is opened).
fn cut_note(ix: usize, text: &'static str, color: gpui::Hsla) -> AnyElement {
    if text.is_empty() {
        return div().into_any_element();
    }
    div()
        .debug_selector(move || format!("zenith-settings-sync-exec-cut-note-{ix}"))
        .min_w_0()
        .text_size(tokens::FS_SMALL)
        .text_color(color)
        .child(text)
        .into_any_element()
}
