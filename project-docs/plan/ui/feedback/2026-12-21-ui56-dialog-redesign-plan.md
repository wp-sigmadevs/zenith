# UI-56 item 4 — Settings Sync dialog redesign (plan, 2026-12-21)

> Visuals superseded by `2026-12-21-ui56-option-c-plan.md` (built in `43950b0b87`, `3c722478cf`). Its ids, tab order and behaviour still hold unless the option C plan lists them.

Planner: lead-engineer (Opus), read-only, anchors at `b4d9d96059`. Spec: owner 2026-12-20 (handoff "Deep handoff" block). Owner calls on the planner's choices: end of file.

## Shape

All inside `zenith_settings_sync`: new `src/dialog/section.rs` (`mod section;` in dialog.rs), tests in `dialog/tests/section.rs` (registered like `mod sync_kinds;`, tests.rs:4224). No zenith_ui change; 0 upstream lines.

## Decisions (rejected in brackets)

- DialogFrame title stays "Settings Sync" (accessible name, surface.rs:136-137; matches "Press to open Settings Sync"). Tile + "Sync your settings with GitHub" (Role::Heading, as consent_modal.rs:210) + subtitle "Same editor on every Mac." form a block at the top of the body. [Replace the frame title: a 44 px tile does not fit the 44 px header.]
- Private `github_tile()`: 44 px, `tokens::R_ISLAND`, `tokens::bg_field(cx)`, `Icon::new(IconName::Github).size(IconSize::Custom(rems(2.))).color(Color::Default)`, copying the EmptyState tile (surface.rs:676-686). github.svg is an outline, so "full colour" = `Color::Default`. [New zenith_ui tile on first use.]
- Hero shows when `status == Off || wanted.sign_in` (as dialog.rs:692), so "unlisted, not private" shows wherever it does now. Rows are `paragraph()`s with decorative `Lock`, `Eye`, `FileCode` (no gist icon ships) in a container keeping id `zenith-settings-sync-body`. Off keeps OFF_HINT. [New zenith_gist.svg.]
- Sign-in state: the visible SIGN_IN_HINT paragraph goes (row 3 says it); the button keeps it as `aria_description` (:849).
- Signed-out banner only for `NeedsYou::SignIn | SignInAgain` with no account (OtherAccount keeps its message in the card). ZBanner Warn inside a wrapper div that keeps id/debug_selector `zenith-settings-sync-signed-out`, `track_focus(&self.status_focus)`, Role::Status, the banner text as label, the UNCLEAR description, `focus_ring_inset` — so `landing()` (:364-403) and status-focus tests stay. [Focus landing on Sign in.]
- Card: tile + column with `@login` (id `zenith-settings-sync-account`; aria "Signed in to GitHub as @login") and the status line = `status_row_element` (:526) without its own bg/padding, `px(4)` on both lines, then `gist_link`, in `h_flex().flex_wrap()`. Shown for every non-Off state except the banner state; drops its tile when the hero is also shown (OtherAccount). Per state only icon + colour change via `look()`; no tinted background (light-theme contrast).
- `gist_link` (sync_kinds.rs:169-201): visible "Open gist" + decorative `ArrowUpRight` (not ↗); aria "Open gist on GitHub" kept; padding `px(10) py(6)` → `px(4) py(2)`.
- "Never synced": existing NEVER_SYNCED text with `line_clamp(2)` collapsed, full when expanded; aria label always the full text. [Separate summary string that can drift.]
- Footer: sign-out wrapper `.mr_auto()` (unverified in gpui; fallback a `flex_1` spacer). Order: sign_out, set_up_again, change_passphrase, try_again, sync_now, sign_in, turn_on. [A `DialogFrame::footer_start`: zenith_ui change hitting every dialog crate.]
- `.icon(IconName::Github)` on Sign in and Turn on.

## Anchors

dialog.rs constants :51-59; `buttons()` :112; `follow()` gone-list :486-503, kinds/link-gone :469-480 (add `details_gone`); struct :188-253 (add `never_open: bool`, `pub(crate) details_focus`; set in `new()` :278-321); body :680-760; footer :763-871. `change_passphrase_button` rekey_step.rs:166. zenith_ui: ZBanner surface.rs:389 (Warn = Role::Alert), ZButton button.rs:118 `.icon` (:237), ZCheckbox choice.rs:11, DialogFrame surface.rs:37 (footer justify_end + flex_wrap :123-124). Icons (icons.rs): Github :172, Lock :190, Eye :122, FileCode :128, ArrowUpRight :41, ChevronRight :66, ChevronDown :63. `aria_expanded` gpui div.rs:1446; `line_clamp` styled.rs:145.

## Tests

New:

| Test | Asserts |
|---|---|
| `the_section_texts_are_the_approved_text` | TITLE "Sync your settings with GitHub"; SUBTITLE "Same editor on every Mac."; ROWS = the 3 spec strings; SIGNED_OUT "Sync is on but signed out. Sign in to keep syncing." |
| `off_shows_the_header_and_three_rows` | `fixture(cx,false)`: header, 3 rows, hint shown; status-row and signed-out not; a11y Label "Kept in a secret gist: unlisted, not private" |
| `signed_out_shows_the_banner_not_the_row` | `fixture(cx,true,\|_\|{})`: signed-out shown; status-row and hint not; status_focus focused |
| `the_tile_is_44_and_the_mark_32` | debug_bounds sizes |
| `the_card_names_the_account_and_the_status` | a11y "Signed in to GitHub as @octo-cat"; `x(status-row)==x(account)`; link's vertical centre inside the status row |
| `details_toggles_with_enter` | Button "Details" expanded=false → Enter → true, height grows → Enter → false; paragraph label NEVER_SYNCED both states |
| `the_footer_puts_sign_out_left_and_sync_now_right` | `x(sign-out) < x(change) < x(sync-now)`; sync-now largest right edge |
| `the_card_shows_a_failure_as_an_alert` | Failed: role alert with its label, inside the card |
| `focus_on_details_moves_when_it_goes` | Sign out while Details focused → status_focus |

Changed (owner approved changing order/wording tests):
- tests.rs:437 `tab_cycles_the_section`: after the 4-checkbox loop (:462) add `tab` + `assert!(focused(cx,&details),"then Details")`; comment :460-461 → "…then Details".
- tests/sync_kinds.rs:280: rename `tab_goes_status_link_checkboxes_details_buttons`; first `tab` lands on the link (moves before the KEYS loop); then details, "Sign out", "Change passphrase", "Sync now"; backwards `"shift-tab shift-tab"`+link → `"shift-tab shift-tab shift-tab"`+details, then one `shift-tab` → Themes.
- tests/rekey_step.rs:458: order status, link, 4 kinds, Details, Sign out, Change passphrase, Sync now; :496 `focused(cx,&change)` → `focused(cx,&sync_now)`; doc :455-456 follows.
- Must stay green unchanged: tests.rs:281, :294, :425-426; sync_kinds:419, :500; rekey:932.

## Keyboard and aria

Tab: close 0, status row or banner 1, link 2, kinds 3-6, Details 7, footer left→right. Details (`zenith-settings-sync-never-details`, div like `gist_link`): Role::Button, label "Details" both states, `aria_expanded(never_open)`, description "Shows everything that is never synced", Enter via `on_action(menu::Confirm)`, Space via `on_click`, chevron decorative. Open gist: Role::Link, label/hint unchanged. Tile and row icons: no a11y node.

## Screenshots

Agent (sync off only; Keychain token is shared with the owner's install, desktop input blocked): Off in dark and light, default and ~500 px wide. Owner, real app: (a) signed in + Synced, dark and light; (b) Syncing; (c) error (Wi-Fi off + Sync now); (d) Details expanded + Tab focus on Details and Open gist; (e) sign-in banner (needs Sign out — removes the Keychain token; sign in again after); (f) VoiceOver on (e): banner read twice? Warning card cannot be produced on demand.

## Tier and order

T1 per sub-chunk: one Sonnet review + accessibility-engineer + ux-reviewer. Upstream 0/5.
- 4a: section.rs hero, rows, banner wrapper, primary icons; new tests 1-4.
- 4b: card, link move, Details, footer order; new tests 5-9 and the 3 changed tests; then clippy.
Check each: `cargo test -p zenith_settings_sync dialog && cargo check -p zenith`.

Mockup: board 50 is a Settings-page section implying a Zenith account service (UI-52 rules it out); spec wins.

Doc fixes (UI-56-settings-sync.md): §1 :45-46 new layouts; :48 "before Sync now, Sync now far right"; :993 A9 resolved (Sign out left, owner 2026-12-20).

Risks: banner wrapper (Role::Status) around ZBanner's Role::Alert may make VoiceOver read the text twice (C4) — if so ZBanner needs a role option (zenith_ui change, run every ZBanner crate's tests). `mr_auto` unverified. Primary-button icon has no test hook (screenshot).

## Owner calls (2026-12-21)

- Frame title stays "Settings Sync"; heading + tile at the top of the body: yes.
- Sign-in state drops the visible SIGN_IN_HINT paragraph (kept as the button's aria description): yes.
- GitHub icon on both Sign in and Turn on: yes.
- Details description "Shows everything that is never synced": planner's copy, not separately asked; review may adjust.
