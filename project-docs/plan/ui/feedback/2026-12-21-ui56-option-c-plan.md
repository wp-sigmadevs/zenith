# UI-56 Settings Sync dialog: option C plan (2026-12-21)

Owner picked option C ("best of both", HTML mockup) after the 4a/4b dialog looked unprofessional in the real app. Planned by lead-engineer (Opus) from code at `5e8474729d`; no cargo runs. Supersedes the visuals of `2026-12-21-ui56-dialog-redesign-plan.md` (its ids, tab order and behaviour still hold unless listed here). Upstream touches: 0/5. Tier T1 per chunk.

## Facts (verified at 5e8474729d)
- Width today: 560. `DialogFrame` uses `dialog_width` = min(W_DIALOG 560, viewport−32) (`zenith_ui/src/surface.rs:16,84,138`); only caller `dialog.rs:693`. Steps use `AlertDialog`, 440 (`W_ALERT`), extra-wide for exec (`steps.rs:642`, `rekey_step.rs:203`, `exec_step.rs:731`).
- Tokens: FS_SMALL 12, FS_BASE 13, FS_HEAD 14, FS_TITLE 16, R_CARD 8, R_ISLAND 10, R_PILL 999, H_PILL 20 (`tokens.rs:205-250`), `bg_field(cx)` (:107), `readable_on` (:160).
- Pill colours: `banner_colors` is crate-private; use public `Tone::Warn.colors(theme)` (warning_background + AA text, `badge.rs:22-34`). Dot: `StatusDot::new(id, Tone::Warn)`, 8 px (`badge.rs:264`). `Badge` and `Pill` don't fit; the pill is built locally.
- Toasts: `show_app_notification` + `MessageNotification::zenith` (`toasts.rs:86`, `rekey_step.rs:141`). Toasts are not spoken (`notifications.rs:2753`), so the status stop carries the notice for screen readers.
- Notice flow: set at `runtime.rs:649`, taken by the dialog (`dialog.rs:277,420`), drawn at :746. Session API unchanged; runtime tests :616-797 stay green.

## 1. Element tree (frame: title "Settings Sync" + close)
Frame `.narrow()` = min(420, viewport−32); `max_h` = viewport−32; body scrolls, footer does not.

**Off / signed out** — `zenith-settings-sync-body`, centred v_flex, px 4:
- Tile 44, R_ISLAND, bg_field, GitHub mark 24, `Color::Default` (selectors `-tile`, `-mark`).
- `-title` Heading level 2, FS_TITLE semibold; `-subtitle` FS_BASE muted, 2 px above.
- Signed out only, 10 px above: pill `zenith-settings-sync-signed-out` = status stop (status_focus), Role::Status, `focus_ring(R_PILL)`, H_PILL, px 10, gap 6, colours from `Tone::Warn.colors`, StatusDot Warn. Text `SIGNED_OUT` = "Sync paused · sign in to resume" (FS_SMALL medium); aria_label `SIGNED_OUT_SPOKEN` = "Sync paused. Sign in to resume."; aria_description = UNCLEAR if unclear, else the held notice. Replaces the ZBanner (Alert node and the C4 double-read risk go).
- Card, 16 px above: bg_field, 1 px border_variant, R_CARD; 3 rows px 12 py 8 gap 10, `border_t_1` between; icon 16 Muted in a one-line-tall box; text FS_SMALL `readable_on(text_muted, bg_field)`; ids `-row-0..2`, `-row-icon-i` stay.
- Off only: OFF_HINT stays (`-hint`), centred FS_SMALL muted under the card.
- Footer signed out: left (`mr_auto`) `zenith-settings-sync-sign-in-note` "Opens github.com" (FS_SMALL, `readable_on(text_muted, c.border)`, no a11y node; SIGN_IN_HINT description covers it); right Sign in with GitHub.
- Footer off: "Turn on" only (TURN_ON, GitHub icon, description OFF_HINT). No "Opens github.com" (Turn on only writes the setting, `dialog.rs:521`).

**Signed in:**
- Header `-card`: h_flex items_center gap 12; tile 40, mark 22; column gap 2: `@login` (`-account`, FS_HEAD semibold, px 4, aria unchanged); status line (wrap, gap 6): status row (id/role/label unchanged, FS_SMALL, colours.text); icon StatusDot Ok (`zenith-settings-sync-status-dot`) for Ready/Synced, other states keep the `look` icon/spinner; decorative muted "·"; Open gist (FS_SMALL).
- Kinds `zenith-settings-sync-kinds` (roles unchanged) in a card: bg_field, border, R_CARD, px 12 py 10; caption FS_SMALL muted, 8 px gap; checkboxes gap_x 18 gap_y 8.
- Never line `-never`: visible `NEVER_SHORT` = "Never synced: API keys, tokens, server env, binary paths, window layout." FS_SMALL muted, `line_clamp(2)` + ellipsis; expanded draws NEVER_SYNCED; aria label always NEVER_SYNCED; Details FS_SMALL, 4 px above.
- Footer: Sign out `ZButton::ghost` + `mr_auto`, Change passphrase…, Sync now. Other states keep their buttons/order.
- OtherAccount: today's mix (welcome without pill + header without tile).

**Passphrase steps (Create, Join, Rekey):** `DialogFrame::new("zenith-settings-sync-pass-step", "Settings Sync")`, narrow, close (emits DismissEvent, same path as Esc), `.aria_description(body)`. Header: neutral tile 44 (Lock 24, `-pass-tile`/`-pass-mark`) + column: Heading level 2 = step title (FS_HEAD semibold) + `-pass-account` visible "@login" (FS_SMALL muted; aria "Signed in to GitHub as @login"). Then body as plain text (FS_BASE muted, not a Label), fields, Show, line, unclear; copy/cut capture actions move with the fields unchanged. Footer: Cancel, primary.

**Toast:** id `SignedOutNote`; title "Signed out", message = rest; both from `SIGNED_OUT_TEXT.split_once(". ")` (const and its tests stay). `IconName::Info`, Muted, no suppress. Shown where the dialog takes the notice. `dismiss_signed_out_note` in `sign_in` (`runtime.rs:843`, beside `notice.take()`). Dialog clears `self.notice` when the step turns to Code.

**Copy:** JOIN_BODY (`steps.rs:164`) → "Your synced settings are encrypted. Enter the passphrase you chose when you set up sync. We keep it in this Mac's Keychain." `status_item.rs:143` → "Click to sync now".

**Crates:** zenith_ui: `tokens.rs` `W_DIALOG_SM = r(420.)`; `surface.rs` `narrow_width()`, `DialogWidth::Narrow`, DialogFrame `width` + `narrow()`, `aria_description()`, `max_h`, scrolling body with id, `debug_selector("zenith-dialog-frame")`; defaults unchanged. zenith_settings_sync: dialog.rs, section.rs (`tile(icon, side, mark, sel)` replaces `github_tile`), card.rs, sync_kinds.rs, steps.rs, status_item.rs, runtime.rs (1 line).

## 2. Ids and Tab order
All existing ids stay. New: `-sign-in-note`, `-status-dot`, `-pass-tile`, `-pass-mark`, `zenith-dialog-frame`.

| View | Tab order |
|---|---|
| Off | close(0), Turn on (focus lands) |
| Signed out | close, pill(1, focus lands), Sign in |
| Signed in | close, status row, Open gist, 4 kinds, Details, Sign out, Change, Sync now (unchanged) |
| Join | close(0), field(1), Show(2), Cancel(3), primary(4) |
| Create / Rekey | close, field1, field2, Show, Cancel, primary (focus on field 1) |

## 3. Existing tests that change (owner approval needed)
1. `tests/section.rs:43`: SIGNED_OUT → "Sync paused · sign in to resume"; add `SIGNED_OUT_SPOKEN == "Sync paused. Sign in to resume."`.
2. `tests/section.rs:79,89`: rename `signed_out_shows_the_pill_not_the_row`; `a11y_with(cx,"Status",SIGNED_OUT_SPOKEN)`.
3. `tests/section.rs:294`: SIGNED_OUT → SIGNED_OUT_SPOKEN (count 0).
4. `tests/section.rs:93,103`: mark 32 → 24; rename `…_mark_24`.
5. `tests/section.rs:336` `the_sign_out_notice_wraps_inside_the_dialog`: replaced by N3 (no in-dialog notice).
6. `tests.rs:263`: `shown(notice)` → `has_note::<SignedOutNote>`; dismiss first (process-wide list, `rekey_step.rs:128`).
7. `tests.rs:271/:276`: :271 same has_note; :276 reopened dialog's Status SIGNED_OUT_SPOKEN description null.
8. `tests.rs:1386-1391` `tab_order_in_the_passphrase_dialog`: add the close stop (submit → tab → none focused → tab → first; first → shift-tab → none → shift-tab → submit); ×3 back-tab stays.
9. `tests/rekey_step.rs:385-388` `tab_order_in_the_rekey_step`: same.
10. `tests/rekey_step.rs:205-224` `rekey_caveat_shown`: node role "Dialog" named "Settings Sync" with same description; add Heading "Change your sync passphrase" ×1.
11. `status_item/tests.rs:52`: "Click to sync now".

Stay green unchanged: section off/rows/details/footer/card/failure/OtherAccount; tests.rs:437, :950; sync_kinds tab test; rekey_step.rs:458 and A1/A2 at 925-970 (A2 needs frame `max_h`); keychain.rs:617; status/tests.rs:100; runtime/setup notice tests.

## 4. New tests
- N1 `narrow_width_is_420_and_clamps` (zenith_ui): (1200,16)→420; (452,16)→420; (400,16)→368; (20,16)→0.
- N2 `the_dialog_is_420_in_every_view`: frame width 420 in Off, signed out, signed in, Create; 368 at a 400 px window.
- N3 `the_sign_out_notice_is_a_toast_and_the_status_stop_says_it`: has_note true; `-notice` not shown; Status description SIGNED_OUT_TEXT; status_focus focused; after `sign_in` (CODE queued) has_note false.
- N4 `signed_out_toast_parts` = ("Signed out", "Zenith removed the GitHub token and the sync key from this Mac's Keychain. To revoke the token on GitHub too, remove Zenith at github.com/settings/applications.").
- N5 `the_signed_out_view_has_a_pill_and_no_alert`: no Alert; pill height 20; sign-in-note right < sign-in x.
- N6 `the_signed_in_tile_is_40_and_the_mark_22`; `-status-dot` shown when Synced, not when Failed.
- N7 texts: NEVER_SHORT, TURN_ON "Turn on", SIGN_IN_NOTE "Opens github.com", JOIN_BODY.
- N8 `the_passphrase_step_has_the_frame`: Dialog "Settings Sync" ×1; Heading "Choose a sync passphrase" ×1; Button "Close" ×1; Label "Signed in to GitHub as @<login>" ×1; pass tile 44×44.
- N9 `dialog_frame_body_scrolls_in_a_short_window` (zenith_ui): 40 lines in 1000×300; footer button bottom ≤ 300.
- Sabotage: (a) drop `.narrow()` → N2 fails; (b) skip `show_app_notification` → N3 fails; (c) drop frame `max_h` → rekey A2 fails.

## 5. Chunks
| Chunk | Content | Tests |
|---|---|---|
| C1 | zenith_ui frame options + plain view + toast + "Click" copy | N1-N7, N9; changes 1-7, 11 |
| C2 | passphrase frame + JOIN_BODY | N8; changes 8-10 |

Gates: fmt, nextest `-p zenith_settings_sync -p zenith_ui -p zenith_search` (ZBanner/DialogFrame users), clippy `--tests -D warnings`, `cargo check -p zenith`. Reviews: code (Sonnet), accessibility, ux on real-app screenshots (dark + light); C2 also security (passphrase copy/cut guards).

## Risks
- Toast may sit behind the dialog's dim until it closes (screenshot).
- Unchecked ZCheckbox on a bg_field card may lose fill contrast.
- Body scroll may hide a focused field in a short window.
- Width still jumps 420↔440 on code, choice, failed and Done steps.
- Notification list is process-wide: tests dismiss the toast.
- Status text: was "Settings synced 17:30" (shared tooltip/aria). Resolved in D1 as "Synced at 17:30"; the status-bar item text stays "Synced 17:30".

## Built
C1 `43950b0b87`, C2 `3c722478cf`. Deferred: 420 px for the code, choice, failed and Done steps (follow-up chunk).
D1 polish (code step frame, pill rule, copy): e7a7e5fcb5

## Doc fixes after build (done 2026-12-23)
- UI-56-settings-sync.md :55, :792 "Press to sync now" → "Click to sync now"; §1 layouts → option C.
- Mark the 4a/4b plan's visuals superseded.

## Owner questions
1. Approve test changes 1-11 (esp. #5 replaced, #10 role change, mark 32→24, close Tab stop in #8/#9).
2. Off view without "Opens github.com", OFF_HINT kept as a fine line?
3. Code, gist-choice, failed, Done steps stay 440: follow-up chunk to 420?
4. "Press to open Settings Sync" → "Click…" too (`status_item.rs:144`, `zenith_title_bar/src/sync_button.rs:20`, `status_item/tests.rs:27`)?

## Owner calls (2026-12-21)
- Q1 test changes 1-11: approved.
- Q2 Off view without "Opens github.com", OFF_HINT kept as a fine line: yes.
- Q3 code, choice, failed and Done steps stay 440 now; a 420 follow-up chunk later: yes.
- Q4 "Press to open Settings Sync" → "Click to open Settings Sync" (`status_item.rs:144`, `zenith_title_bar/src/sync_button.rs:20`, `status_item/tests.rs:27` and any title-bar test pinning it): yes, in C1; those test literal changes are approved.
