# UI-18 — Notifications (tool window, toasts, rail bell)

| | |
|---|---|
| Boards | v3 `g2-find/20-notifications.html` (+ `.png`); NOTES `g2-find/NOTES.md` §20 |
| Feature plan | project-docs/plan/36-notifications.md |
| Depends on | UI-00 (0.1, 0.2), UI-01 (`ToastCard`, `EmptyState`, `Pill`, `Count`, `ZButton`, `motion::toast_in`, `Tone`), UI-03 chunk 3.2 (`ToolWindowHeader`) |
| Tier | T1 (upstream hooks in `workspace`) |
| Size | L, 4 chunks, about 14 builder-hours |
| Upstream lines | 4 hook lines in `crates/workspace/src/notifications.rs` (3) and `crates/workspace/src/workspace.rs` (1) + 1 appended block (about 70 lines) at the end of `notifications.rs` |
| Crates | NEW `zenith_notifications` (GPL-3.0-or-later); `zenith_ui` (`ToastCard::eyebrow`); `workspace` (hooks); `zenith` umbrella; call-site edits in `zenith_deploy`, `zenith_php_tools`, `zenith_inspections`, `zenith_scratches` |

Verified against the fork `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. `c.` = `cx.theme().colors()`, `s.` = `cx.theme().status()`, `T::` = `zenith_ui::tokens::`.

## 1. Target (what the board shows)

- **Tool window** "Notifications", right dock, bell on the right rail. Header = `ToolWindowHeader` (title, ⋯, ×). Under it the **Timeline row**: "Timeline" (14 px 600), pill "3 unread" (accent), right ghost "🗑 Clear all" (disabled when empty).
- **Groups by source**, newest group first, each collapsible (`.gh`, 28 px, padding 0 10, margin-top 6): chevron, source icon, caps name ("DEPLOYMENT · STAGING", "ZENITH", "PHP TOOLS", "GIT") in `--text-2`, pill "1 new" (accent) when unread, count.
- **Card** (`.nc`, margin 4 8, padding 8 10 6 10, radius 8 (`--r-card`), bg `--bg-field`, 1 px ring, gap 10): severity icon (error ⓧ red, warning △ amber, info ⓘ blue, success ✓ green); body gap 4: header (title 13 px 500, 700 when unread; right: accent dot when unread + time "just now" / "2 min ago" / "1 h ago", 12 px `--text-3`); message 13 px `--text-2`, line-height 1.45, inline code mono 12 `--text`; action links (accent text, underline on hover, margin 2 -6 0, gap 2). Unread = 3 px accent left edge inside the ring. Hover = card lifts (`--hover`). Keyboard focus on an action link = 2 px accent ring. A card without actions is not a button.
- **Empty**: bell, "No notifications", "Messages from Zenith, the language server, Composer and deployments are kept here for this session."; Clear all disabled.
- **Toasts** (`.toast`, 360 px, radius 8, bg `--bg-hint`, `shadow-pop`, padding 10 8 6 12): severity icon, source line (11 px `--text-3`, "Deployment · staging"), title 13 px 600, message, action links, × at 6/6, 2 px progress bar along the bottom (`--accent-text`). Corner: right 14 px, above the status bar. One per severity, stacked. Info and success close after 8 s with a bar; warning 12 s; error stays until dismissed. Hover pauses. Dismissing keeps the Timeline entry.
- **More menu** (⋯): Clear All, Mark All as Read, ✓ Group by Source, Notification Settings….
- **Rail bell**: unread = dot on the bell (8 px `--agent`) + count in the label; all read = plain bell (unread resets when the panel is focused); panel open = selected rail button.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Notification stack (bottom right) | BUILT (upstream) | `Workspace::render_notifications` `crates/workspace/src/workspace.rs:7218-7240` (`right_3 bottom_3 w_112`, live views) | Cards look upstream; no source line, no bar. |
| Notices from Zenith crates | BUILT (upstream APIs) | `show_toast` ×7, `show_error` ×14, `show_notification` ×8, `show_app_notification` ×2 across `crates/zenith_*` (`rg -o` count) | No source, no severity for toasts, text often inside a closure. |
| Show / dismiss plumbing | BUILT (upstream) | `show_notification` `notifications.rs:97`, push at `show_notification_without_handling_dismiss_events` `:127-142`, `show_toast` `:163-188` (5 s autohide), `show_error` `:144-150`, `dismiss_notification` `:152`, `clear_all_notifications` `:194` | No history: a dismissed notice is gone. |
| Text of a notice | PARTIAL | `Toast.message` (private fields, `workspace.rs:735-740`, readable inside the `workspace` crate); `WorkspaceError::primary_message/secondary_message/severity/primary_action` (`workspace_error.rs:111-125`); `MessageNotification::new` keeps text only inside a closure (`notifications.rs:708-716`) | Capture at `show_toast` and `show_error`; other notices keep only the live view. |
| Status toast (undo-style) | BUILT (upstream) | `ToastLayer` `toast_layer.rs:98`: one toast, bottom-centre, 10 s (`DEFAULT_TOAST_DURATION` :15), hover pause (:240-247) | Not this board's toast; §10 Q4. |
| Timeline tool window, groups, cards, unread | MISSING | `crates/notifications` is collab's channel store, not a timeline | New crate. |
| Rail bell with unread dot | MISSING (cheap) | rails draw each right-dock panel's `Panel::icon` (`crates/zenith_rails/src/zenith_rails.rs:65`); `Panel::icon` is dynamic (`dock.rs:71`), `icon_label` exists (`dock.rs:74`) | `IconName::Bell` / `IconName::BellDot` (both exist) + `icon_label`. No hook. |
| Toast timings 8/12/stays, hover pause, bar | MISSING | upstream timers: toast 5 s, errors by `ErrorSeverity::auto_dismiss_delay` (`workspace_error.rs:14`) | §10 Q2. |

## 3. Decisions

- **D1. One rich Zenith notice API in an appended upstream block.** Feature crates must not depend on each other, and they all depend on `workspace`. So the block at the end of `crates/workspace/src/notifications.rs` defines:
  ```rust
  // ---- Zenith: notification timeline hooks (plan 36, UI-18) ----
  #[derive(Clone, Copy, Debug, PartialEq, Eq)]
  pub enum ZenithSeverity { Info, Success, Warning, Error }
  #[derive(Clone)]
  pub struct ZenithNoticeAction { pub label: SharedString, pub on_click: Arc<dyn Fn(&mut Window, &mut App)> }
  #[derive(Clone)]
  pub struct ZenithNotice {
      pub id: NotificationId, pub source: SharedString, pub severity: ZenithSeverity,
      pub title: SharedString, pub message: Option<SharedString>, pub actions: Vec<ZenithNoticeAction>,
  }
  /// Set by `zenith_notifications`: records a notice, and draws its toast card.
  pub struct ZenithNoticeHooks {
      pub record: fn(&ZenithNotice, &mut App),
      pub shown: fn(&NotificationId, &AnyView, &mut App),
      pub card: fn(&NotificationId, &AnyView, &mut Window, &mut App) -> Option<AnyElement>,
  }
  impl Global for ZenithNoticeHooks {}
  impl Workspace {
      /// Zenith notices: kept in the Notifications timeline; shown as a toast.
      pub fn zenith_notify(&mut self, notice: ZenithNotice, cx: &mut Context<Self>) { .. }
  }
  pub(crate) fn zenith_record(notice: &ZenithNotice, cx: &mut App) { .. }
  pub(crate) fn zenith_shown(id: &NotificationId, view: &AnyView, cx: &mut App) { .. }
  pub(crate) fn zenith_card(id: &NotificationId, view: &AnyView, window: &mut Window, cx: &mut App) -> Option<AnyElement> { .. }
  ```
  `zenith_notify` calls `zenith_record` then shows a plain `MessageNotification` (title + message + up to 2 buttons) through `show_notification`, so it still works when `zenith_notifications` is off. Rejected: a `notify` API in `zenith_notifications` (plan 36): every caller would depend on a feature crate.
- **D2. Four hook lines** (all `// Zenith` one-liners):
  1. `show_toast` (`notifications.rs:163`, first line): `zenith_record(&ZenithNotice::from_toast(&toast), cx);` (`from_toast` in the block: source "Zenith", Info, title = message, action from `toast.on_click`).
  2. `show_error` (`:144`, first line): `zenith_record(&ZenithNotice::from_error(&err), cx);` (Error/Warning from `err.severity()`, title = `primary_message`, message = `secondary_message`; `ErrorActionHandler::Action(a)` becomes an action that dispatches `a.boxed_clone()`).
  3. `show_notification_without_handling_dismiss_events` (`:138-139`): after the push, `zenith_shown(id, &self.notifications.last().unwrap().1, cx);` (written as `if let Some((_, view)) = self.notifications.last() { zenith_shown(id, view, cx) }` on one line).
  4. `render_notifications` (`workspace.rs:7236`): `.map(|(id, notification)| notifications::zenith_card(id, notification, window, cx).unwrap_or_else(|| notification.clone().into_any_element()))` (rename `_window`/`_cx` to `window`/`cx` in the signature; same line count).
- **D3. Timeline entries.** `zenith_shown` creates an entry for every notice; if a `ZenithNotice` with the same `id` was recorded in the same call (pending map), the entry gets its text and actions, else it is a *view entry*: title = "Notification", body = the live `AnyView` (kept alive by the timeline), source "Zenith". View entries cover language-server prompts and other upstream notices whose text is unreachable.
> **Superseded 2026-12-03 by UI-55 (55.4):** D2.4 and its `workspace.rs` hook line are dropped; toast chrome comes from 3 hook lines in `notifications.rs`, and `zenith_notify` uses `MessageNotification::zenith`.

- **D4. Toasts = the upstream stack, drawn as `ToastCard`.** Only entries with text get a card (D2.4); view entries keep their upstream look. Position stays upstream's (`right_3 bottom_3` = 12 px; board 14 px, §10 Q3). Timing stays upstream's in v1 (toast 5 s, errors by severity); the 8 s / 12 s / stays policy, hover pause and progress bar are §10 Q2. Dismissing (×) calls `workspace.dismiss_notification(id)`: the timeline entry stays (it lives in `zenith_notifications`, not in `Workspace.notifications`).
- **D5. Timeline is per window, in memory, per session** (plan 36 v1). One `Timeline` entity per `Workspace`, held in a `gpui::Global` map keyed by the workspace entity id (dropped on release). The hooks are called inside `Workspace` methods, so the block passes `cx.entity().downgrade()`: the final hook types are `record: fn(WeakEntity<Workspace>, &ZenithNotice, &mut App)` and `shown: fn(WeakEntity<Workspace>, &NotificationId, &AnyView, &mut App)` (these replace the D1 sketch), and `zenith_record`/`zenith_shown` take the same first argument.
- **D6. Rail bell without a hook.** `NotificationsPanel::icon` returns `IconName::BellDot` when unread > 0, else `IconName::Bell`; `icon_label` returns the unread count; `icon_tooltip` "Notifications". The 8 px `--agent` dot drawn by the board is the icon's own dot (§10 Q5). Unread resets when the panel gains focus (`on_focus_in`).
- **D7. Group by source** default on; ⋯ toggles it (off = one flat newest-first list). Source of upstream notices = "Zenith". "Notification Settings…" is omitted in v1 (no settings exist, plan 36).
- **Component gap:** `ToastCard::eyebrow` (source line) added in 18.3. Cards in the timeline are a private `notice_card` fn (they differ from `ToastCard`: in-flow, unread edge, time).

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Header | `ToolWindowHeader::new("zenith-notifications-header", "Notifications")` + ⋯ `PopoverMenu` with `ContextMenu::build` (Clear All, Mark All as Read, separator, toggle Group by Source) | kit | 36 |
| Timeline row | `h_flex().h(px(32.)).px(px(12.)).gap(px(8.))`; `Label "Timeline"` `T::FS_HEAD` SEMIBOLD (`gpui::FontWeight`); `Pill::new(.., format!("{n} unread"))` accent; `ZButton::ghost("zenith-notif-clear", "Clear all").icon(IconName::Trash).disabled(empty)` | kit | 32 |
| Group header | `h_flex().id(("zenith-notif-group", ix)).h(px(28.)).px(px(10.)).mt(px(6.)).gap(px(6.))`, `Disclosure`, source icon, `Label(name.to_uppercase()).size(Custom(T::FS_CAPS)).weight(SEMIBOLD).color(Color::Muted)`, `Pill` "N new" accent, `Count::new(n)` | `c.text_muted` | 28 |
| Card | `h_flex().id(("zenith-notif-card", ix)).mx(px(8.)).my(px(4.)).pt(px(8.)).px(px(10.)).pb(px(6.)).gap(px(10.)).rounded(T::R_CARD).bg(T::rgb(T::BG_FIELD)).border_1().border_color(c.border_variant)`; unread: `.child(div().absolute().left_0().top_0().bottom_0().w(px(3.)).bg(c.border_focused))`; hover `.hover(|s| s.bg(c.element_hover))` | `c.border_variant`, `c.border_focused` | auto |
| Severity icon | `Icon::new(IconName::XCircle).color(Color::Error)` / `Warning` + `Color::Warning` / `Info` + `Color::Info` / `Check` + `Color::Success` | status colours | 14 |
| Title / time | `Label(title).weight(if unread {BOLD} else {MEDIUM})`; dot `div().size(px(6.)).rounded_full().bg(c.border_focused)`; `Label(relative_time).size(Custom(T::FS_SMALL)).color(Color::Placeholder)` | | 13 / 12 |
| Message | `Label(message).color(Color::Muted)` with `line_height(rems(1.45))`; inline code: split on backticks, code parts `.buffer_font(cx).size(Custom(T::FS_SMALL)).color(Color::Default)` | `c.text_muted` | 13 |
| Action link | UI-01 has no link variant, so: `ui::Button::new(id, label).style(ButtonStyle::Transparent).color(Color::Accent)` + `.focus_ring(..)` (`FocusRingExt`); hover underline is not available on `Button`: accept the button hover background (§7 note) | `c.text_accent`, hover `c.link_text_hover` | 20 |
| Empty | `EmptyState::new(IconName::Bell, "No notifications").description("Messages from Zenith, the language server, Composer and deployments are kept here for this session.")` | kit | |
| Toast | `zenith_ui::ToastCard::new(("zenith-toast", ix), tone, title).eyebrow(source).message(..).action(..).on_close(..)` (`eyebrow` is the one kit addition, 18.3 step 2); wrapped in `motion::toast_in(.., "zenith-toast-in")` | kit | 360 |
| Rail bell | `Panel::icon` Bell / BellDot; `icon_label` count | n/a | rail |

## 5. Build chunks

Gate preamble for every chunk (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_notifications
cargo clippy -p zenith_notifications --tests -- -D warnings
```
Fork rule: README.md must start with the `> [!IMPORTANT]` review line; add it if missing, never remove it. Test settings init (ERRATA 1): `let store = SettingsStore::test(cx); cx.set_global(store);`.

### Chunk 18.1 — Upstream block and hooks

- Files: EDIT `crates/workspace/src/notifications.rs` (3 hook lines + appended block), `crates/workspace/src/workspace.rs` (1 line in `render_notifications`).
- Steps:
  1. Append the block of D1 with the D5 signatures. `ZenithNotice::from_toast(&Toast)` and `from_error<E: WorkspaceError>(&E)` live in the block (child module of the crate root, so `Toast`'s private fields are readable). Map `ErrorSeverity::{Critical, Error}` → `Error`, `Warning` → `Warning`.
  2. `zenith_notify`: `zenith_record(..)`; then `self.show_notification(notice.id.clone(), cx, |cx| cx.new(|cx| MessageNotification::new(title, cx) ...))` with `secondary_content` = message and `primary_message`/`primary_on_click` from the first action, `secondary_message`/`secondary_on_click` from the second (`notifications.rs:754` onwards).
  3. Hook lines D2.1–D2.4. Each `zenith_*` fn returns immediately (or `None`) when `cx.try_global::<ZenithNoticeHooks>()` is `None`.
- Tests (in `crates/workspace/src/notifications.rs` test module, inside the appended block as `#[cfg(test)] mod zenith_tests`):
  - `test_zenith_hooks_record_toast_and_error`: set `ZenithNoticeHooks` with fns that push into a `static` `Mutex<Vec<String>>`; `show_toast(Toast::new(id, "Saved"))` and `show_error(BasicError)` → recorded titles `["Saved", "Failed to save the file."]`.
  - `test_zenith_card_falls_back_without_hooks`: no global → `zenith_card(..)` is `None`.
  - `test_zenith_notify_shows_a_notification`: `zenith_notify(..)` → `workspace.notification_ids()` contains the id.
- Gate: add `cargo nextest run -p workspace notifications` and `cargo clippy -p workspace --tests -- -D warnings`.
- Commit: `feat(workspace): Zenith notice hooks for the notifications timeline`
- Reviewers: `code-reviewer` (upstream hook budget: 4 lines + appended block).

### Chunk 18.2 — Crate, timeline model, tool window

- Files: NEW `crates/zenith_notifications/{Cargo.toml,LICENSE-GPL -> ../../LICENSE-GPL,src/zenith_notifications.rs,src/timeline.rs,src/panel.rs}`; EDIT root `Cargo.toml`, `crates/zenith/Cargo.toml` (feature `notifications`, default on), `crates/zenith/src/zenith.rs` (`#[cfg(feature = "notifications")] zenith_notifications::init(cx);`).
- Steps:
  1. `timeline.rs`: `Entry { id: u64, notice_id: NotificationId, source, severity, title, message, actions, view: Option<AnyView>, at: Instant, unread: bool }`; `Timeline { entries: Vec<Entry>, pending: HashMap<NotificationId, ZenithNotice>, group_by_source: bool }` with `record`, `shown`, `clear_all`, `mark_all_read`, `unread_count`, `groups() -> Vec<(SharedString, Vec<&Entry>)>` (newest group first = group whose newest entry is newest). `relative_time(at, now) -> SharedString`: "just now" (< 60 s), "N min ago", "N h ago", "N d ago". Registry `Timelines(HashMap<EntityId, Entity<Timeline>>)` global; created in `cx.observe_new(|_: &mut Workspace, ..|)`, removed on release.
  2. `init` sets `ZenithNoticeHooks { record, shown, card }` (card returns `None` until 18.3).
  3. `panel.rs`: `NotificationsPanel` (`workspace::Panel`): right dock, `persistent_name` "Notifications", `icon` per D6, `icon_label` unread count, `toggle_action` `ToggleFocus`, `activation_priority` = next unused (grep `fn activation_priority` in `crates/zenith_*`). Body per §4 in a `gpui::list` (cards vary in height). Focus in → `mark_all_read`.
  4. Actions `actions!(zenith_notifications, [ToggleFocus, ClearAll, MarkAllRead, ToggleGroupBySource])` with doc comments. No default keys (plan 36: keys not chosen).
- Tests:
  - `test_relative_time_labels`: 10 s → "just now", 120 s → "2 min ago", 3700 s → "1 h ago".
  - `test_toast_recorded_and_kept_after_dismiss`: workspace `show_toast(..)`, `dismiss_toast(..)` → timeline has 1 entry, title = message.
  - `test_view_entry_for_plain_notification`: `show_notification(id, cx, |cx| cx.new(|cx| MessageNotification::new("x", cx)))` → 1 entry with `view.is_some()`, title "Notification".
  - `test_clear_all_empties_timeline` and `test_panel_focus_marks_read` (unread 2 → focus panel → 0, icon `Bell`).
  - `test_groups_newest_first`: record "Deployment" then "Zenith" → groups order `["Zenith", "Deployment"]`.
- Commit: `feat(zenith_notifications): session timeline and Notifications tool window`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 18.3 — Cards, toasts, empty state, menu

- Files: EDIT `panel.rs`, NEW `src/card.rs`, `src/toast.rs`.
- Steps:
  1. `card.rs`: `notice_card(entry, ix, window, cx) -> AnyElement` per §4; view entries render the live view inside the card frame. Actions: each a focusable button (`.tab_index(0)`, `focus_ring`), click runs `on_click(window, cx)`. Card root `.id(..)` before `.hover`/`.group` (ERRATA 2). Card root gets `aria_label(title)` and no role; a card without actions has no click handler (board: "card is not a button").
  2. `toast.rs`: the `card` hook finds the entry by scanning `Timelines` for the newest entry with that `notice_id` (the hook gets only `id`, the view, `window` and `cx`). Entry without text → `None`. Else `ToastCard::new(("zenith-toast", entry.id as usize), tone, entry.title)` with `.message(message)`, `.action(..)` per action, `.on_close(move |window, cx| dismiss)` where dismiss = `workspace.update(cx, |w, cx| w.dismiss_notification(&id, cx))` via the `WeakEntity<Workspace>` stored on the entry. Source line: add `pub fn eyebrow(self, text: impl Into<SharedString>) -> Self` to `ToastCard` in `crates/zenith_ui/src/surface.rs` (new field `eyebrow: Option<SharedString>`, drawn above the title as `Label` `T::FS_PILL` `Color::Placeholder`; about 8 lines, the one kit addition, §3). Wrap in `motion::toast_in(card, ("zenith-toast-in", entry.id))`.
  3. Empty state, Timeline row, ⋯ menu (§4).
- Tests:
  - `test_card_hook_returns_toast_for_text_entry` and `..._none_for_view_entry`.
  - `test_toast_close_keeps_timeline_entry`: show toast, call the on_close path → `notification_ids()` lacks id, timeline still 1.
  - `test_clear_all_disabled_when_empty`: pure `fn clear_disabled(&Timeline) -> bool` (used by the Timeline row) is true with no entries, false with one.
  - Action link by keyboard: focus the link, `simulate_keystrokes("space")` then `cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("space").unwrap() });` (ERRATA 3) → action ran.
- Commit: `feat(zenith_notifications): timeline cards, toast cards and menu`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 18.4 — Zenith call sites with sources

- Files: EDIT `crates/zenith_deploy/src/panel.rs:1428`, `crates/zenith_deploy/src/dialog.rs:1497`, `crates/zenith_php_tools/src/zenith_php_tools.rs:1274`, `crates/zenith_inspections/src/zenith_inspections.rs:1021,1047,1128`, `crates/zenith_scratches/src/zenith_scratches.rs:376`.
- Steps: replace each `show_toast`/`show_notification` with `workspace.zenith_notify(ZenithNotice { id, source, severity, title, message, actions }, cx)`. Sources: deploy → `format!("Deployment · {server}")`, php_tools → "PHP tools", inspections → "Inspections", scratches → "Scratches". Keep the same `NotificationId`s (existing tests such as `zenith_deploy/src/panel.rs:4398` assert `has_notification` on them). Severity: failures `Error`, "finished" `Success`, the rest `Info`.
- Tests: the touched crates' own suites must stay green; add one in `zenith_deploy`: `test_deploy_failure_notice_has_source` (hooks global set by a test fn capturing `source`) → "Deployment · staging".
- Gate: add `-p zenith_deploy -p zenith_php_tools -p zenith_inspections -p zenith_scratches` to nextest and clippy.
- Commit: `feat: Zenith notices carry their source and severity`
- Reviewers: `code-reviewer`.

## 6. Upstream hooks

| File | Line | Change | Lines |
|---|---|---|---|
| `crates/workspace/src/notifications.rs` | 144 (`show_error`) | `zenith_record(..from_error..)` | 1 |
| same | 163 (`show_toast`) | `zenith_record(..from_toast..)` | 1 |
| same | 139 (after push) | `zenith_shown(..)` | 1 |
| `crates/workspace/src/workspace.rs` | 7236 (`render_notifications`) | `zenith_card(..).unwrap_or_else(..)` | 1 (changed) |
| `crates/workspace/src/notifications.rs` | end of file | appended Zenith block (types, global, `zenith_notify`, 3 fns, tests) | about 70, appended |

Total: 4 of 5 hook lines, plus one appended block.

## 7. Visual acceptance

Against `20-notifications.png`, screenshots of the running app:
- [ ] Bell on the right rail; with unread notices it shows the dot and the count label; opening the panel clears it.
- [ ] Timeline row: "Timeline", "N unread" pill, "Clear all".
- [ ] Groups "DEPLOYMENT · STAGING", "ZENITH", "PHP TOOLS" newest first, "1 new" pills, counts, collapsible.
- [ ] Cards: severity icon, bold title + dot when unread, relative time, message with mono code, accent action links; unread accent edge; hover lift; focus ring on a link.
- [ ] Trigger a deploy failure: a 360 px toast bottom right with source line, title, message, Retry / Open log, ×; close it → the timeline keeps it.
- [ ] Language server prompt (upstream view): stays an upstream toast, appears in the timeline as a view entry under ZENITH.
- [ ] ⋯ menu: Clear All, Mark All as Read, Group by Source toggle.
- [ ] Empty: bell, "No notifications", text; Clear all disabled.

## 8. Risks and pitfalls

- Hooks sit in a hot upstream file (`notifications.rs`, `workspace.rs`): every upstream sync must re-check the four lines (plan 13). The appended block keeps the diff small.
- `zenith_shown` runs inside `Workspace::update`; the hook must not `update` the workspace again (re-entrancy panic). Timelines are separate entities; update only those, or `cx.defer`.
- Live `AnyView` kept in the timeline after dismiss: its buttons may act on stale state. Acceptable for v1; view entries could drop the view after N entries (cap the timeline at 200 entries, oldest dropped).
- App-level notifications (`show_app_notification`, `notifications.rs:1534`) are pushed into every workspace: each window's timeline records one entry (correct per window).
- Upstream's 5 s autohide for `show_toast` remains, so the board's 8 s is not met in v1 (§10 Q2).

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch `develop` with UI-00, UI-01 and UI-03 chunk 3.2 merged; create `ui/18-notifications`.
Follow UI-18-notifications.md, chunk 18.1 only, then stop and report. Then 18.2, 18.3, 18.4, one chunk per session.
Fork rules:
- Upstream edits only in chunk 18.1: exactly the four `// Zenith` lines and the appended block at the end of crates/workspace/src/notifications.rs.
- New code in crates/zenith_notifications (GPL-3.0-or-later). Feature crates never depend on zenith_notifications; they call Workspace::zenith_notify.
- README.md must start with the `> [!IMPORTANT]` review line; add it if missing, never remove it.
- Nothing user-visible says "Zed". Colours from cx.theme() or zenith_ui::tokens; no hex literals.
- Tests: `let store = SettingsStore::test(cx); cx.set_global(store);`; `.id(..)` before group/hover/click; key-press tests send a KeyUpEvent after simulate_keystrokes.
- Never push, never delete or weaken a test, never run cargo clean. A test that contradicts the plan: stop and report.
Gates (unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_notifications   (plus crates the chunk names)
  cargo clippy -p zenith_notifications --tests -- -D warnings
If an API in the plan does not compile, STOP and report; do not guess.
Report: files changed, gate commands with exit codes, tests added, screenshots for the owner (§7).
```

## 10. Open questions for the owner

1. **Four hook lines + an appended block in `workspace`** (plan 36 asked for one call site): OK? It is the only way to get text, severity and source without feature crates depending on each other.
2. **Toast timings**: board 8 s / 12 s / error stays, hover pause, progress bar. v1 keeps upstream timers (toast 5 s, errors by severity). Doing the board's needs a fifth hook (skip upstream's autohide when Zenith is on) and a timer in `zenith_notifications`. Recommendation: later chunk, after use.
3. **Toast corner**: upstream stack is 12 px from the edge, board 14 px. Recommendation: keep 12 (no extra hook).
4. **Undo-style toasts (UI-01 D9 says UI-18 owns a 6 s undo timer on `ToastLayer`)**: `ToastLayer` has a fixed 10 s timer (`toast_layer.rs:15`) and bottom-centre placement; changing it is upstream. Recommendation: consumers implement `ToastView` with a `ToastCard` body and accept 10 s; flag to the UI-01 owner.
5. **Rail dot**: the board's 8 px orange dot vs the `BellDot` icon's own dot. Recommendation: `BellDot` (no rail hook).
6. **Persistence**: timeline per session only (plan 36 v1). OK?
