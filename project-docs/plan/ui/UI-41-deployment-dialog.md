# UI-41 — Deployment dialog

| | |
|---|---|
| Boards | v3 `g7-deploy-data/42-deployment-dialog.html` + `.png` (NOTES.md §42) |
| Feature plan | project-docs/plan/37-deployment.md (IN PROGRESS: M1a, M1b, M4a, M4b core merged; M2 SFTP password not built) |
| Depends on | UI-00 (chunks 0.1, 0.2), UI-01 (chunks 1.1 to 1.6 all merged: `DialogFrame`, `ZButton`, `KeyCaps`, `Segmented`, `ZTab`, `Badge`, `ZBanner`, `InlineMessage`, `Spinner`) |
| Tier | **T2.** The dialog stores credentials (Keychain), opens FTP/FTPS/SFTP connections and spawns `sftp`/`ssh`; chunk 41.5 parses `ssh` stderr (untrusted input). Opus plan (this file), gates, Opus review round 1 on the full diff, round 2 on the fix diff only, cap 3. `security-engineer` reviews 41.5; `accessibility-engineer` reviews every chunk. |
| Size | M, 6 chunks, about 14 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_deploy` (existing), `zenith_ui` (two small additions in 41.1) |

Verified against `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. Every `path:line` is in that checkout. Kit types are the ones UI-01 defines (see `UI-00-01-NAMES.md`); they do not exist in the tree until UI-01 lands.

## 1. Target (what the board shows)

Main dialog, floating over a dimmed window (`--scrim`):
- **Frame** 980 x 704 px, radius `--r-modal` 12, ring `--border` + `--shadow-dialog-lg`. Header 44 px: "Deployment" (`--fs-head` 14 semibold), pad 0 10 0 18, close X icon button 24 px on the right.
- **Body** pad 6 18 12, gap 16, two columns:
  - **Server list** 236 px wide. Toolbar: + / - / check icon buttons (24 px, `--r-ctl`). List box: 1 px `--border`, `--r-ctl`, bg `--bg-ring`, pad 4 0. Rows 28 px, margin 0 4, radius `--r-ctl`: leading icon (lock for FTPS/SFTP, warning triangle in amber for FTP), name 600 weight, "(default)" in `--text-2` `--fs-small`, type pill on the right (height 18, `--fs-pill` 600): FTPS and SFTP green (`p-ok`), FTP amber (`p-warn`). Selected row bg `--sel`.
  - **Right side**: tab row (Connection, Mappings, Excluded Paths), `--h-tab` 36, selected tab text `--text`, bg `--tab-active`, 2 px `--accent` underline; margin-bottom 14.
  - **Connection form**: grid, label column 112 px, gap 8 x 12, labels `--text-2` `--fs-base`. Fields 28 px, 1 px `--border`, `--r-ctl`, bg `--bg-ring`; focused field: 2 px `--accent` ring, 1 px offset. Rows in this order: Name; Type (segmented FTPS | FTP | SFTP, selected item bg `--sel`, 1 px `--accent`, check icon); Host; Port (90 px wide); Username; checkbox "Anonymous login"; Password (placeholder "Leave empty to keep the saved password"); checkbox "Save password in the Keychain" + lock icon; Root path field + "Browse…" + "Autodetect" buttons; Web URL; checkbox "Visible only for this project"; disclosure "Advanced · passive mode, encoding, LIST command".
  - **Type note** under the form (margin-top 14), one per type: FTPS info "Explicit TLS. The server certificate is validated; self-signed certificates are refused."; FTP error "**Insecure.** Plain FTP sends the password and files in clear text. Use FTPS or SFTP when the server supports it." + button "Switch to FTPS"; SFTP info "Uses your SSH key or agent and `known_hosts`. Password login is not available yet." Callout: pad 10 12, `--r-card`, 3 px inset left bar in the tone colour.
- **Footer** 56 px, pad 0 18, top border `--bg-ring`. Left: "Test Connection" button (plug icon) + status text ("Not tested yet", `--text-2`). Right: "Cancel" + keycap `esc`, primary "OK" + keycap `⌘↩` (keycap on primary: transparent bg, `--line-on-primary` border).

State strips (same dialog, other states):
- **Test Connection**: Idle ("Not tested yet"); Testing (button disabled "Testing…" with spinner; "Connecting to staging.example.com:21 · negotiating TLS…" + "Cancel"); Success (ok callout "**Connected.** FTPS (explicit TLS 1.3), certificate valid for … · root /public_html listed, 18 entries · 214 ms"); Failure (error callout "**Login failed.** 530 Login incorrect. Check the username and the saved password." + "Show details" link); Host key changed (warn callout "**Host key for staging.example.com has changed.** Zenith did not connect. Known: SHA256:… · Offered: SHA256:…. If you did not expect this, stop. If the server was rebuilt, remove the old line from ~/.ssh/known_hosts and test again." + "Copy fingerprint" + "Open known_hosts").
- **Type control**: three cards, see Type note above; Port 21 / 21 / 22.
- **Mappings tab**: table with header Local path | Deployment path | Web path (pill "planned"), rows in mono, selected row `--sel`, X per row; buttons "+ Add mapping", "Browse local…", "Browse remote…"; checkbox "Upload changed files on save" + pill "off by default" + note "Asks once per server per session before the first upload. Stored per server, never in project settings."
- **Excluded Paths tab**: + / - toolbar, "Skipped by upload, sync and compare"; list of folder rows (`.git` default, `node_modules` default, `vendor`, `storage/logs`, `.env` never uploaded); add field + "Add" button.
- **Validation**: Host empty → red border + "Host is required" (error icon); Username empty → amber "Username is not specified"; OK disabled. Footnote: "OK stays disabled until Name and Host are set. Errors use an icon and text, never colour alone."
- **Password / Keychain / keyboard**: unchecked Keychain → info "Unchecked: the password is kept for this session only and asked again after a restart."; keycap legend Tab next field, Shift-Tab previous, ⌘↩ OK, esc Cancel. Focus order: server list, Name, Type, Host, Port, Username, Anonymous, Password, Keychain, Root path, Browse, Autodetect, Web URL, Visible, Advanced, Test Connection, Cancel, OK.

Decoration only: the window behind the scrim, the status-bar text "Deployment · Staging not connected" (status item = UI-42 / UI-05).

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Dialog as `ModalView`, Esc closes, focus trap with wrap | BUILT | `crates/zenith_deploy/src/dialog.rs:295`, `:1507`, `:1513` | none |
| Frame look (980 px, header with X, 56 px footer, scrim) | PARTIAL | `dialog.rs:2649-2723` | `elevation_3`, width `rems(48.)` (768 px), title is a bold `Label`, no close button, no header/footer bands, no scrim (`fade_out_background` default false, `crates/workspace/src/modal_layer.rs:58`) |
| Server list, + / - / default buttons | PARTIAL | `dialog.rs:1582-1695` | no type pill, no lock/warning icon, rows are `ListItem` (not 28 px), width 14 rem (224 px), no bg `--bg-ring` |
| Tabs Connection / Mappings / Excluded Paths | PARTIAL | `dialog.rs:1941-1990` | pill-shaped tabs (bg + border); board: `ZTab` underline tabs |
| Name, Host, Port, Username, Password, Root path, Web URL fields | PARTIAL | `dialog.rs:1843-1900` (`row`, `labeled_field`) | label column 7 rem (112 px, matches); field border `c.border`, no field bg, no height, focus ring = editor caret only |
| Type control | PARTIAL | `dialog.rs:2174-2222` (`DropdownMenu`) | board: segmented FTPS / FTP / SFTP |
| Anonymous, Save password, Visible only checkboxes | PARTIAL | `dialog.rs:1904-1939`, `:2233`, `:2314`, `:2344` | labels differ ("Login as anonymous", "Save password"); "Visible only…" is the first row (board: after Web URL); checkboxes sit beside fields (board: own row under the field) |
| Root path Browse… / Autodetect + remote folder picker | BUILT | `dialog.rs:2390-2431`, `:1699` | restyle only (kit buttons) |
| Advanced disclosure (passive, LIST, LIST compat, hidden files) | BUILT | `dialog.rs:2433-2544` | add the summary text after "Advanced" |
| Insecure FTP callout | PARTIAL | `dialog.rs:58`, `:2545-2557` | `ui::Callout`; no "Switch to FTPS" action; FTPS and SFTP notes missing (SFTP has a muted label `:2383-2389`) |
| "Username is not specified" | BUILT (as callout) | `dialog.rs:65`, `:936` | board shows it as inline message under the field |
| "Host is required", OK disabled until Name and Host set | MISSING | `can_save` `dialog.rs:1338-1343` | no empty-name / empty-host check |
| Test Connection idle / running / passed / failed | PARTIAL | `dialog.rs:1002-1047`, `:2560-2602` | no idle text, no Cancel while running, no elapsed ms, no "Show details"; button sits in the form (board: footer left) |
| Host key changed state with fingerprints | PARTIAL | `crates/zenith_deploy/src/sftp.rs:88-99` | plain anyhow text; no fingerprint, no Copy / Open known_hosts |
| Cancel / OK with keycaps, ⌘↩ = OK | PARTIAL | `dialog.rs:2622-2645`; keymap `assets/keymaps/zenith.json:80-98` | no keycaps; `cmd-enter` not bound (Enter already saves through `menu::Confirm`, `dialog.rs:1345`) |
| Mappings tab (local, remote, Browse…, Remove, Add, upload-on-save + confirmation) | PARTIAL | `dialog.rs:1992-2123` | two-line cards; board: 3-column table. "Web path" column = plan 44 planned → OUT (show as "planned" pill only, see §10 Q3). "Browse remote…" MISSING |
| Excluded Paths tab | PARTIAL | `dialog.rs:2125-2160` | one multi-line editor; board: list rows + add field. Fixed exclusions shown as text (`on_save::fixed_exclusions_text`, `on_save.rs:226`) |
| Keychain session-only note | OUT for now | n/a | behaviour not verified (see §10 Q4) |
| Focus order of the board | PARTIAL | render order `dialog.rs:2228-2557` | Visible first; Test Connection inside the form |

## 3. Decisions

- **D1. Keep the dialog's own editors and key context.** The dialog's 3 700 lines of tests drive `fields.*` as `Entity<Editor>` (`dialog.rs:70-78`) and 30 `debug_bounds` selectors. Moving to `zenith_ui::TextField` would rewrite those tests. So: keep `Entity<Editor>`, restyle `labeled_field` to the kit `TextField` look with the same tokens. Rejected: migrating to `TextField` now (test churn; follow-up in §10 Q6).
- **D2. Wrap the content in `DialogFrame`** (UI-01 1.6) with a width override and a left footer slot (41.1). The outer div keeps `key_context("DeploymentDialog")` and `track_focus(&self.focus_handle)`; `DialogFrame` sits inside with the same focus handle. Inner context `ZenithDialog` is deeper, so Tab resolves to `zenith_ui::FocusNextControl` and `DialogFrame` handles it with `focus::move_focus` (same behaviour as `dialog.rs:1513`). The dialog's own `FocusNextControl` handlers stay (panel still uses them, `zenith.json:168-173`).
- **D3. Width 980 px** = `rems(61.25)`, clamped to viewport minus 32 px. Below a dialog width of 760 px the body becomes one column (server list on top, 7.5 rem high). Reason: the narrow layout test (`dialog.rs:3680-3800`, windows 900 and 600 px) must keep passing.
- **D4. Kit tokens win over board one-offs.** Field height `T::H_INPUT` 26 (board draws 28), button height `T::H_BTN` 24, footer buttons `.large()` 32 per UI-01. Field bg = `c.border` (board `.fld` uses `--bg-ring`, which UI-00 maps to `c.border`).
- **D5. Segmented type control replaces the dropdown** (41.3). This breaks test `enter_on_the_type_dropdown_opens_it_and_does_not_save` (`dialog.rs:4302-4328`). Tests are the contract: chunk 41.3 waits for the owner (§10 Q1).
- **D6. Test Connection result shows as a `ZBanner` at the bottom of the Connection tab; the footer keeps a one-line status.** The board's footer has room for "Not tested yet" only. Success text: `"Connected. {TYPE} · initial directory {dir} · {ms} ms"`. Keeps the `"Connected."` prefix (test `dialog.rs:5699`) and the existing one-`pwd` remote log (test `dialog.rs:2889-2895`). TLS version and "root listed, N entries" are not built (no API gives the TLS version; listing adds a remote call that breaks that log test): §10 Q2.
- **D7. Host-key changed = typed error** `HostKeyChanged { user_at_host, offered: Option<String>, known_hosts_line: Option<u32> }` in `sftp.rs`, like `ServerRefused` (`transport.rs:26-34`). The offered fingerprint is parsed from ssh stderr with a strict line parser, no regex. "Known" fingerprint is not shown (ssh does not print it; reading it needs another `ssh-keygen` spawn): §10 Q5. "Open known_hosts" opens the fixed path `util::paths::home_dir().join(".ssh/known_hosts")` (`crates/util/src/paths.rs:27`), never a path read from stderr.
- **D8. Excluded Paths becomes a row list** stored in the same `excluded_local: Vec<String>` (`config.rs:103`). The fixed exclusions stay as the existing footnote. "default" / "never uploaded" tags come from `on_save` fixed lists only.
- **D9. "Web path" column: show the header with a `Badge::new("planned", Tone::Neutral)` and no cells** (plan 37 says planned, not built).

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Frame | `zenith_ui::DialogFrame::new("zenith-deploy-frame", "Deployment", &self.focus_handle).width(..).on_close(..)` (UI-01 1.6 + 41.1) | `c.background`, `c.border_variant`, `T::shadow_popup()` | 980 px max, header 44 |
| Scrim | `impl ModalView { fn fade_out_background(&self) -> bool { true } }` (`modal_layer.rs:58`) | upstream scrim | n/a |
| Server toolbar buttons | `ZButton::icon_only(id, IconName::Plus/Dash/Check, label, ZButtonVariant::Ghost)` | ghost | 24 px |
| Server list box | `v_flex().role(Role::ListBox)` | bg `c.border`, border `c.border_variant`, `T::R_CTL` | w 236 px (`rems(14.75)`) |
| Server row | `focusable_press` (`dialog.rs:1554`) + `h_flex().h(rems(1.75))` | selected `c.element_selected`; FTP icon `s.warning` | 28 px |
| Type pill | `zenith_ui::Badge::new("FTPS", Tone::Ok)` / `Tone::Warn` for FTP | `s.success_background`/`s.success`, `s.warning_background`/`s.warning` | 18 px |
| Tab row | `h_flex().role(Role::TabList)` + `ZTab::new(tab.id(), tab.label(), selected)` | `c.tab_active_background`, underline `c.icon_accent` | `T::H_TAB` 36 |
| Field | `labeled_field` restyled: `.h(T::H_INPUT).bg(c.border).border_color(c.border_variant).rounded(T::R_CTL).focus_ring(T::R_CTL, cx)` | focus `c.border_focused` | 26 px |
| Type control | `zenith_ui::Segmented::new("zenith-deploy-type", "Type", ["FTPS","FTP","SFTP"], ix)` | per UI-01 `.seg` | 22 px items |
| Checkbox rows | `Self::checkbox` (`dialog.rs:1904`), keep; label strings updated | n/a | 24 px |
| Type note | `ZBanner::new(Tone::Info / Tone::Error, text).title(..)`; FTP `.action(ZButton::secondary("zenith-deploy-switch-ftps", "Switch to FTPS"))` | per UI-01 `.bn` | n/a |
| Inline validation | `zenith_ui::InlineMessage::new(Tone::Error, "Host is required")` / `Tone::Warn` | `s.error` / `s.warning` | `T::FS_SMALL` |
| Footer left | `DialogFrame::footer_start(..)` (41.1): `ZButton::secondary("zenith-deploy-test", "Test Connection").icon(IconName::Link)` + status label | `c.text_muted` | 24 px |
| Running status | `zenith_ui::Spinner::new("Testing")` + label + `ZButton::ghost("zenith-deploy-test-cancel", "Cancel")` | `c.icon_accent` | 14 px |
| Footer right | `ZButton::secondary("zenith-deploy-cancel","Cancel").large().key_hint(KeyCaps::new(vec![KeyCap::new("esc")]))`, `ZButton::primary("zenith-deploy-ok","OK").large().key_hint(KeyCaps::for_action(&menu::SecondaryConfirm, window))` | `T::PRIMARY` | 32 px |
| Result banner | `ZBanner::new(Tone::Ok / Tone::Error / Tone::Warn, ..)` | per UI-01 | n/a |
| Mappings table | `v_flex` rows, 3 columns `flex_1`, `flex_1`, `w(rems(6.))`; mono text `.font_buffer(cx)` | header `c.text_muted` | rows 24 px (`T::H_ROW`) |
| Excluded list | rows `h(T::H_ROW)` + `IconName::Folder` + tag label right | selected `c.element_selected` | 24 px |

`ZButton::key_hint` and `KeyCaps::for_action` are UI-01 chunk 1.1/1.2 APIs.

## 5. Build chunks

Gate preamble for every chunk (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_deploy -p zenith_ui
cargo clippy -p zenith_deploy -p zenith_ui --tests -- -D warnings
```
Fork rule for every chunk: README.md must start with the `> [!IMPORTANT]` review line; add it if missing, never remove it.
Rule for every chunk: keep every existing `debug_selector` id in `dialog.rs` (tests find controls by them; `grep -n debug_selector crates/zenith_deploy/src/dialog.rs` before and after: the set of ids must only grow).

### Chunk 41.1 — `DialogFrame` width override and left footer slot (zenith_ui)

- Goal: `DialogFrame` can be wider than 560 px and can hold left-aligned footer items.
- Files: EDIT `crates/zenith_ui/src/surface.rs` (created by UI-01 1.6).
- Steps:
  1. Add fields to `DialogFrame`: `max_width: Option<Pixels>`, `footer_start: Vec<AnyElement>`.
  2. Add builders:
     ```rust
     /// Wider dialogs (Deployment 980 px). Still clamped to viewport − 32 px.
     pub fn max_width(mut self, width: Pixels) -> Self { self.max_width = Some(width); self }
     /// Left-aligned footer items (Test Connection and its status).
     pub fn footer_start(mut self, child: impl IntoElement) -> Self { self.footer_start.push(child.into_any_element()); self }
     ```
  3. Add `pub fn dialog_width_max(viewport_width: Pixels, max: Pixels) -> Pixels { max.min(viewport_width - px(32.)).max(px(0.)) }` and make `dialog_width` call it with `rems(T::W_DIALOG)`-in-px. In `render`, use `dialog_width_max(viewport, self.max_width.unwrap_or(<560 px>))`.
  4. Footer: `h_flex().justify_between()` with `h_flex().gap(px(12.)).children(footer_start)` on the left and the existing right group. Keep footer padding from UI-01.
- Tests (in `surface.rs` test module):
  - `dialog_width_max(px(1200.), px(980.)) == px(980.)`; `dialog_width_max(px(600.), px(980.)) == px(568.)`; `dialog_width_max(px(20.), px(980.)) == px(0.)`.
  - `test_footer_start_renders_left_of_footer`: probe with `.footer_start(div().debug_selector(|| "start".into()).w(px(10.)))` and `.footer(div().debug_selector(|| "end".into()).w(px(10.)))`; assert `cx.debug_bounds("start").unwrap().left() < cx.debug_bounds("end").unwrap().left()`.
- Commit: `feat(zenith_ui): dialog frame width override and footer start slot`
- Done when: tests pass; no other kit test changes.

### Chunk 41.2 — Frame, footer and scrim

- Goal: the dialog has the board frame (header, X, 980 px, footer with Test Connection left and Cancel/OK with keycaps right) over a dimmed window; ⌘↩ saves.
- Files: EDIT `crates/zenith_deploy/Cargo.toml` (add `zenith_ui.workspace = true` under `[dependencies]`, keep alphabetical order after `workspace`… place it last), EDIT `crates/zenith_deploy/src/dialog.rs`, EDIT `assets/keymaps/zenith.json`.
- Steps:
  1. `impl ModalView for DeploymentDialog {}` (`dialog.rs:295`) becomes:
     ```rust
     impl ModalView for DeploymentDialog {
         fn fade_out_background(&self) -> bool {
             true
         }
     }
     ```
  2. In `Render::render` (`dialog.rs:2649`): keep the outer `v_flex()` with `.debug_selector(|| "zenith-deploy-dialog".to_string())`, `.key_context("DeploymentDialog")`, `.tab_group()`, `.track_focus(&self.focus_handle)` and all four `.on_action(..)` lines. Remove `.elevation_3(cx)`, `.border_1()`, `.border_color(..)`, `.p_4()`, `.gap_3()` and the `Label::new("Deployment")` child. Replace `let width = rems(48.)…` with `let width = rems(61.25).to_pixels(window.rem_size());` and give the outer div `.w(zenith_ui::surface::dialog_width_max(window.viewport_size().width, width))`. Its one child:
     ```rust
     zenith_ui::DialogFrame::new("zenith-deploy-frame", "Deployment", &self.focus_handle)
         .max_width(width)
         .on_close({
             let this = cx.weak_entity();
             move |_, cx| { this.update(cx, |_, cx| cx.emit(DismissEvent)).ok(); }
         })
         .child(/* existing h_flex(server list, tabs + panel) */)
         .footer_start(self.render_test_area(window, cx))
         .footer(self.render_cancel(cx))
         .footer(self.render_ok(window, cx))
     ```
  3. Split `render_footer` (`dialog.rs:2560-2646`) into `render_test_area`, `render_cancel`, `render_ok`. `render_test_area` returns `h_flex().gap(px(12.))` with: the Test Connection button (moved from `render_form`, `dialog.rs:2359-2374`; keep id `"zenith-deploy-test"`, wrap in `Self::pressed`, kit `ZButton::secondary("zenith-deploy-test", if running { "Testing…" } else { "Test Connection" }).icon(IconName::Link).disabled(self.selected.is_none() || running)`), then the status:
     - `None` → `div().debug_selector(|| "zenith-deploy-test-idle".to_string()).child(Label::new("Not tested yet").color(Color::Muted))`. Do NOT use the `"zenith-deploy-status"` selector here: the layout test expects it only when a status exists (`dialog.rs:3775`).
     - `Running` → keep the `"zenith-deploy-status-line"`/`"zenith-deploy-status"`/`"zenith-deploy-status-text"` elements, but icon = `zenith_ui::Spinner::new("Testing")`, text `format!("Connecting to {host}:{port}…")` from the selected server, plus `ZButton::ghost("zenith-deploy-test-cancel", "Cancel")` whose press runs `self._test = None; self.test_status = None; cx.notify();`.
     - `Passed` / `Failed` → keep the existing status line (icon + first 80 chars of the message); the full text goes to the result banner (41.4).
     Keep the `self.error` alert line and the `"Saving…"` line: put them in the body under the tab panel (they are long).
  4. `render_cancel`: `Self::pressed(|this, window, cx| this.cancel(&menu::Cancel, window, cx), |on_click| ZButton::secondary("zenith-deploy-cancel", "Cancel").large().key_hint(KeyCaps::new(vec![KeyCap::new("esc")])).on_click(on_click), cx)`.
  5. `render_ok`: `ZButton::primary("zenith-deploy-ok", "OK").large().key_hint(KeyCaps::for_action(&menu::SecondaryConfirm, window)).disabled(!can_save).on_click(cx.listener(|this, _, _, cx| this.save(cx)))`. Keep it outside `Self::pressed`: Enter on OK must reach the dialog's `menu::Confirm`, as today (`dialog.rs:2636`).
  6. Add `.on_action(cx.listener(|this, _: &menu::SecondaryConfirm, _, cx| this.save(cx)))` on the outer div. `menu::SecondaryConfirm` is `crates/menu/src/menu.rs:20`.
  7. `zenith.json`: in the `"DeploymentDialog"` block (anchor line `"context": "DeploymentDialog",`) add `"cmd-enter": "menu::SecondaryConfirm",`; same in the `"DeploymentDialog > Editor"` block (deeper context beats the base editor's `cmd-enter` → `editor::NewlineBelow`).
  8. Narrow layout (D3): compute `let narrow = width_px < px(760.)`. When narrow, the body is `v_flex()` with the server list `h(rems(7.5))` full width; otherwise `h_flex().gap(px(16.))`.
- Tests (add to `dialog.rs` tests):
  - `cmd_enter_saves_from_a_field`: open with one server, set Name "Edited", focus Name, `simulate_keystrokes("cmd-enter")` after `load_keymaps`; store's `servers[0].name == "Edited"`.
  - `idle_test_status_says_not_tested_yet`: after open, `cx.debug_bounds("zenith-deploy-test-idle").is_some()` and `cx.debug_bounds("zenith-deploy-status").is_none()`.
  - `cancel_stops_a_running_test`: `FakeRemote` that never finishes connecting (pattern: grep `fn remote_tree` / `FakeRemote` in tests; if no hanging fake exists, add a `gate: Option<oneshot::Receiver<()>>` to it in the test module only), start `test_connection`, click `"zenith-deploy-test-cancel"`, `run_until_parked`; `test_status` is `None` and `remote.log()` has no `"disconnect"` after a pwd.
  - `close_button_dismisses`: click the frame close button (`debug_bounds` of the close button id from UI-01), `is_open` (`dialog.rs:3259`) is false.
  - Existing test `the narrow layout keeps every row inside the dialog` (the one at `dialog.rs:3680-3800`) must still pass unchanged.
- Commit: `feat(zenith_deploy): deployment dialog frame, footer and cmd-enter`
- Done when: dialog opens 980 px wide over a dimmed window; Test Connection is bottom-left; ⌘↩ saves.

### Chunk 41.3 — Connection form: order, fields, segmented type, type notes (owner gate: §10 Q1)

- Goal: the Connection tab matches the board order and look.
- Files: EDIT `crates/zenith_deploy/src/dialog.rs`.
- Steps:
  1. `labeled_field` (`dialog.rs:1877`): add `.h(rems_from_px(26.))` → use `zenith_ui::tokens::H_INPUT`, `.bg(cx.theme().colors().border)`, `.border_color(cx.theme().colors().border_variant)`, `.rounded(zenith_ui::tokens::R_CTL)`, `.flex().items_center()`, and `.focus_ring(zenith_ui::tokens::R_CTL, cx)` via `use zenith_ui::FocusRingExt;`. Keep `id`, `role`, `aria_*`, `track_focus` exactly.
  2. `render_form` order (`dialog.rs:2228`): Name, Type, Host, Port (own row, field `w(px(90.))`, label "Port" in the 112 px column; keep selectors `zenith-deploy-row-Port` and `zenith-deploy-field-Port`), Username (+ `InlineMessage::new(Tone::Warn, NO_USERNAME)` under it when `warnings()` holds `NO_USERNAME`, wrapped in `div().debug_selector(|| "zenith-deploy-no-username".to_string())`), checkbox "Anonymous login" (FTP/FTPS only; id unchanged), Password (FTP/FTPS and not anonymous), checkbox "Save password in the Keychain" + `Icon::new(IconName::Lock).size(IconSize::Small).color(Color::Muted)`, Root path + Browse… + Autodetect (unchanged handlers), remote browser, Web URL, checkbox "Visible only for this project" (moved here), Advanced toggle with the label `"Advanced"` followed by `Label::new("· passive mode, LIST command, hidden files").color(Color::Placeholder)`. Checkbox rows get `.ml(rems(7.75))` (112 px label + 12 px gap) so they line up under the fields.
  3. Type control: delete the `DropdownMenu` block (`dialog.rs:2174-2222`), the `type_menu_handle` field (`:257`, `:435`). Add:
     ```rust
     let selected = match server.server_type { ServerType::Ftps => 0, ServerType::Ftp => 1, ServerType::Sftp => 2 };
     let this = cx.weak_entity();
     zenith_ui::Segmented::new("zenith-deploy-type", "Type", ["FTPS", "FTP", "SFTP"], selected)
         .on_select(move |ix, window, cx| {
             let server_type = [ServerType::Ftps, ServerType::Ftp, ServerType::Sftp][ix];
             this.update(cx, |this, cx| this.set_type(server_type, window, cx)).ok();
         })
     ```
     `set_type` is `dialog.rs:897`.
  4. Type note at the bottom of the form, replacing the `warnings()` callout loop (`dialog.rs:2545-2557`) and the SFTP muted label (`:2383-2389`):
     - FTPS: `ZBanner::new(Tone::Info, "Explicit TLS. The server certificate is validated; self-signed certificates are refused.")`, selector `"zenith-deploy-note-ftps"`.
     - FTP: `ZBanner::new(Tone::Error, "Plain FTP sends the password and files in clear text. Use FTPS or SFTP when the server supports it.").title("Insecure.").action(Self::pressed(|this, window, cx| this.set_type(ServerType::Ftps, window, cx), |on_click| ZButton::secondary("zenith-deploy-switch-ftps", "Switch to FTPS").on_click(on_click), cx))`, wrapped in `div().debug_selector(|| "zenith-deploy-insecure".to_string())` (selector kept for tests `:2834-2865`, `:3763`). Keep the `INSECURE_FTP` const (`dialog.rs:58`) for `warnings()` callers.
     - SFTP: `ZBanner::new(Tone::Info, "Uses your SSH key or agent and known_hosts. Password login is not available yet.")`, selector `"zenith-deploy-note-sftp"`.
     The password-removed callout (`:2375-2382`) stays, as `ZBanner::new(Tone::Warn, PASSWORD_REMOVED_NOTE)` with its selector.
  5. Replace test `enter_on_the_type_dropdown_opens_it_and_does_not_save` ONLY after the owner approves §10 Q1, with `enter_on_a_type_segment_selects_it_and_does_not_save`: focus Name, "tab" (lands on the first segment), "tab" (second), "tab" (third, SFTP), "enter" → `servers[selected].server_type == ServerType::Sftp` in the working copy, `!dialog.saving`, store name still "Live", dialog open. Same guard as before: Enter on the type control never saves.
- Tests (new): `switch_to_ftps_sets_type_and_port`: server FTP port 21, click `"zenith-deploy-switch-ftps"` → type Ftps, port field text "21", `"zenith-deploy-insecure"` not drawn, `"zenith-deploy-note-ftps"` drawn. `sftp_shows_its_note_and_hides_password`: set SFTP → `"zenith-deploy-note-sftp"` drawn, `"zenith-deploy-field-Password"` not drawn.
- Commit: `feat(zenith_deploy): connection form order, segmented type and type notes`
- Done when: Tab walk matches board focus order (§7).

### Chunk 41.4 — Server list, tabs, validation, result banners

- Goal: list rows with icon and pill, underline tabs, Name/Host required, Test result banners with "Show details".
- Files: EDIT `crates/zenith_deploy/src/dialog.rs`.
- Steps:
  1. `render_server_list` (`dialog.rs:1582`): width `rems(14.75)`; toolbar buttons: keep the three `IconButton`s as they are (they already are 24 px ghost icon buttons, and the Add button needs `IconButton::track_focus(&self.add_server_focus)`, which the kit `ZButton` does not offer). List box: `.bg(c.border).border_color(c.border_variant).rounded(T::R_CTL).py(px(4.))`. Row content replaces `ListItem` (keep the outer `focusable_press` with all its aria and the `zenith-deploy-server-{index}` selector): `h_flex().h(rems(1.75)).mx(px(4.)).px(px(10.)).gap(px(6.)).rounded(T::R_CTL).when(selected, |r| r.bg(c.element_selected))` with: `Icon::new(if ftp { IconName::Warning } else { IconName::Lock }).size(IconSize::Small).color(if ftp { Color::Warning } else { Color::Muted })`, name `Label` `.weight(gpui::FontWeight::SEMIBOLD)` (`FontWeight` is not in any prelude), `"(default)"` muted small when default, spacer `div().flex_1()`, `Badge::new(type_label, if ftp { Tone::Warn } else { Tone::Ok })`. The row's aria label adds the type: `"{label}, FTP, default"`.
  2. `render_tabs` (`dialog.rs:1941`): replace each tab's `h_flex()` with `ZTab::new(tab.id(), tab.label(), selected).tab_index(0).on_click(cx.listener(move |this, _, _, cx| this.set_tab(tab, cx)))`. Keep the row `id`, role, aria label and `debug_selector`. Keep `aria_position_in_set`/`aria_size_of_set` on a wrapping `div()` if `ZTab` does not take them. `ZTab` handles Enter (UI-01 D5), so remove the per-tab `menu::Confirm` listener only if UI-01 test `test_tab_enter_selects_and_does_not_reach_parent` exists; existing test `tab_and_shift_tab_walk_the_controls_and_wrap_inside_the_dialog` (`dialog.rs:4189`) must pass. `tab_label_weight` (`:226`) and its test (`:4297`): keep, pass the weight into `ZTab` if it exposes one, otherwise leave the fn and test untouched (unused fn: add `#[cfg_attr(not(test), allow(dead_code))]`, never delete the test).
  3. Validation: add
     ```rust
     const NAME_REQUIRED: &str = "Name is required";
     const HOST_REQUIRED: &str = "Host is required";
     fn missing_required(&self) -> Option<&'static str> {
         let server = self.selected_server()?;
         if server.name.trim().is_empty() { Some(NAME_REQUIRED) }
         else if server.host.trim().is_empty() { Some(HOST_REQUIRED) }
         else { None }
     }
     ```
     Only the SELECTED server is checked, and only once its field was edited or OK was pressed: add `touched: bool` set in `read_fields` (`dialog.rs:721`) and in `save`. `can_save` (`:1338`) adds `&& !(self.touched && self.missing_required().is_some())`; `save` (`:1349`) returns early with `self.touched = true; cx.notify();` when `missing_required()` is `Some`. Under the Name / Host field: `div().debug_selector(|| "zenith-deploy-required".to_string()).child(InlineMessage::new(Tone::Error, msg))`; field border `s.error_border`.
     Risk: an existing test that saves a server with an empty name or host would now fail. Run the suite; if one does, STOP and report the test name (do not change it).
  4. Result banner (bottom of Connection tab, after the type note): `Passed(msg)` → `ZBanner::new(Tone::Ok, rest).title("Connected.")` where `rest` = msg without the `"Connected. "` prefix; `Failed(msg)` → `ZBanner::new(Tone::Error, first_line(msg)).title("Connection failed.")` + `.action(ZButton::ghost("zenith-deploy-show-details", if self.details_open { "Hide details" } else { "Show details" }))`; when open, a `Label::new(msg)` (already `plain_text`-capped, `dialog.rs:1038`) under it. Selector `"zenith-deploy-result"`.
  5. `test_connection` (`dialog.rs:1002`): record `let started = std::time::Instant::now();` before spawn; success text becomes `format!("Connected. {} · initial directory {} · {} ms", type_label, shown(&directory, 200), started.elapsed().as_millis())`. Keep the `"Connected."` prefix (`dialog.rs:5699`) and the directory (`:2897` checks `/www`).
- Tests: `ok_is_disabled_until_host_is_set` (add server, type Name only, OK press → store unchanged, `"zenith-deploy-required"` drawn; type Host "h.example.com" → OK saves). `server_rows_show_type_badge`: three servers FTPS/FTP/SFTP, the FTP row's aria label contains `"FTP"`; `debug_bounds("zenith-deploy-server-1")` drawn. `show_details_reveals_full_error`: `test_status = Failed("Connection failed: a\nb")`, click show details → `"zenith-deploy-result-details"` drawn.
- Commit: `feat(zenith_deploy): server list badges, underline tabs, required fields, result banner`

### Chunk 41.5 — Host key changed state (T2: untrusted stderr)

- Goal: an SFTP host-key change shows the warn banner with the offered fingerprint, Copy fingerprint and Open known_hosts.
- Files: EDIT `crates/zenith_deploy/src/sftp.rs`, `crates/zenith_deploy/src/transport.rs` (export), `crates/zenith_deploy/src/dialog.rs`.
- Steps:
  1. In `transport.rs` next to `ServerRefused` (`:26`):
     ```rust
     /// SFTP refused because the server's host key differs from known_hosts. Never auto-accepted.
     #[derive(Debug, Clone, PartialEq, Eq)]
     pub struct HostKeyChanged { pub user_at_host: String, pub offered: Option<String>, pub known_hosts_line: Option<u32> }
     impl std::fmt::Display for HostKeyChanged { /* "the host key of {user_at_host} changed; check ~/.ssh/known_hosts before connecting" (same text as today, sftp.rs:91) */ }
     impl std::error::Error for HostKeyChanged {}
     ```
  2. In `sftp.rs` add a pure parser:
     ```rust
     /// Reads ssh's "host identification has changed" report. stderr is capped by read_capped.
     pub(crate) fn parse_host_key_change(stderr: &str) -> (Option<String>, Option<u32>) {
         let mut offered = None;
         let mut line_no = None;
         for line in stderr.lines().take(64) {
             let line = line.trim();
             if offered.is_none() { if let Some(fp) = line.strip_prefix("SHA256:") {
                 let fp = fp.trim_end_matches('.');
                 if (40..=44).contains(&fp.len()) && fp.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=') {
                     offered = Some(format!("SHA256:{fp}"));
                 }
             }}
             if line_no.is_none() && line.starts_with("Offending ") {
                 if let Some((_, n)) = line.rsplit_once(':') { line_no = n.trim().parse::<u32>().ok().filter(|n| *n > 0); }
             }
         }
         (offered, line_no)
     }
     ```
     In `failure` (`sftp.rs:88-93`) return `anyhow::Error::new(HostKeyChanged { user_at_host: self.user_at_host.clone(), offered, known_hosts_line })`.
  3. `dialog.rs` `test_connection` error branch (`:1035`): `if let Some(change) = error.downcast_ref::<HostKeyChanged>() { this.test_status = Some(TestStatus::HostKey(change.clone())) }`. Add the variant `HostKey(HostKeyChanged)` to `TestStatus` (`dialog.rs:219`) and handle it in `status_text` (test helper `:5583`) as `"host key"`, and in every `match` on `TestStatus` (compiler lists them).
  4. Banner: `ZBanner::new(Tone::Warn, format!("Zenith did not connect. Offered: {fp}. If you did not expect this, stop. If the server was rebuilt, remove the old line{line} from ~/.ssh/known_hosts and test again.")).title(format!("Host key for {} has changed.", shown(host, 200)))`, where `line` = `format!(" ({n})")` when known. Actions: `ZButton::secondary("zenith-deploy-copy-fp", "Copy fingerprint").icon(IconName::Copy)` → `cx.write_to_clipboard(ClipboardItem::new_string(fp))` (`gpui/src/app.rs:2022`), hidden when `offered` is `None`; `ZButton::secondary("zenith-deploy-open-known-hosts", "Open known_hosts")` → `workspace.open_abs_path(util::paths::home_dir().join(".ssh/known_hosts"), OpenOptions::default(), window, cx).detach_and_log_err(cx)` (`workspace.rs:5218`), then dismiss the dialog.
- Security steps (security-engineer checks each):
  1. The fingerprint shown and copied is only the validated `SHA256:` + 40..44 base64 chars; nothing else from stderr reaches the clipboard.
  2. The known_hosts path is fixed (`home_dir()/.ssh/known_hosts`); no path from stderr is opened.
  3. No "accept new key" or "remove line" button: Zenith never edits known_hosts (plan 37 Security 2).
  4. The host in the title goes through `shown(..)` (control chars stripped).
  5. Parser is linear: `lines().take(64)`, input already capped by `read_capped`.
- Tests (`sftp.rs`): `parses_offered_fingerprint_and_line` with the literal OpenSSH text below → `(Some("SHA256:q3Zk8mAabcdefghijklmnopqrstuvwxyz0123456789".into()), Some(12))`; `rejects_junk_fingerprint` (`"SHA256:abc;rm -rf"` → `None`); `ignores_huge_input` (1 MB of `"x\n"` returns `(None, None)` quickly). Literal input:
  ```
  @@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@
  @    WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED!     @
  @@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@
  The fingerprint for the ED25519 key sent by the remote host is
  SHA256:q3Zk8mAabcdefghijklmnopqrstuvwxyz0123456789.
  Offending ED25519 key in /Users/me/.ssh/known_hosts:12
  Host key verification failed.
  ```
  (43-char fingerprint.) Dialog test `host_key_change_shows_copy_and_open`: FakeRemote connect error `HostKeyChanged{..offered: Some(..)}` → `"zenith-deploy-copy-fp"` drawn; click → clipboard text equals the fingerprint (`cx.read_from_clipboard()`).
- Commit: `feat(zenith_deploy): host key changed state with fingerprint and known_hosts`
- Reviewers: security-engineer, code-reviewer (Opus).

### Chunk 41.6 — Mappings table and Excluded Paths list

- Goal: Mappings as a 3-column table; Excluded Paths as rows with + / - and an add field.
- Files: EDIT `crates/zenith_deploy/src/dialog.rs`.
- Steps:
  1. `render_mappings` (`dialog.rs:1992`): header row `h_flex().h(T::H_ROW)` with `Label`s "Local path", "Deployment path", and "Web path" + `Badge::new("planned", Tone::Neutral)`; each row: local `labeled_field` (`flex_1`), remote `labeled_field` (`flex_1`), `div().w(rems(6.))` (empty web path cell), `ZButton::icon_only(("zenith-deploy-map-remove", index), IconName::Close, format!("Remove mapping {number}"), Ghost)`. Keep the existing Browse… per row as an icon button `IconName::Folder` with the existing id `("zenith-deploy-map-browse", index)` and aria label. Keep every `debug_selector` id. Under the table: `ZButton::secondary("zenith-deploy-map-add", "Add mapping").icon(IconName::Plus)` (keep `track_focus(&self.add_mapping_focus)`). Upload-on-save checkbox: label `"Upload changed files on save"` + `Badge::new("off by default", Tone::Neutral)`, note under it in muted small: `"Asks once per server before the first upload. Stored per server, never in project settings."` (board says "per session": the code stores a confirmation per server fingerprint, `config.rs:105-120`, so the session words are dropped). Keep `blocker` note and `toggle_upload_on_save` as is.
  2. "Browse remote…": NOT in this chunk (no remote folder picker for mappings yet; the root-path picker `render_remote_browser` is tied to the root field). §10 Q3.
  3. `render_excluded` (`dialog.rs:2125`): replace the multi-line editor with rows built from `server.excluded_local`: each row `h(T::H_ROW)`, `IconName::Folder`, mono label, selected row `c.element_selected`, `focusable_press` select. Toolbar: `ZButton::icon_only("zenith-deploy-excl-add", IconName::Plus, "Add Excluded Path", Ghost)` (focuses the add field), `ZButton::icon_only("zenith-deploy-excl-remove", IconName::Dash, "Remove Excluded Path", Ghost)` (removes the selected row through `update_selected`). Add field: keep the `self.excluded` editor but make it single-line (`Editor::single_line`, same constructor the other fields use at `dialog.rs:354-460`), plus `ZButton::secondary("zenith-deploy-excl-add-button", "Add")`; Add trims, rejects empty and duplicates, pushes to `excluded_local`, clears the field. Keep `read_excluded` (`:606`) semantics for the stored list; keep the fixed-exclusions footnote and selector `"zenith-deploy-excluded-fixed"`.
  4. Excluded tests: run the existing ones first. Any test that types multiple lines into `excluded` will fail; STOP and report it (it tests the old input model; owner decides, §10 Q7).
- Tests (new): `adding_an_excluded_path_appends_once` (type "vendor", Add, Add again → `excluded_local == ["vendor"]`); `removing_an_excluded_path` (select row 0, remove → empty).
- Commit: `feat(zenith_deploy): mappings table and excluded paths list`

## 6. Upstream hooks

None. `assets/keymaps/zenith.json` and `crates/zenith_*` are fork files. Total 0/5.

## 7. Visual acceptance

Owner, `cargo run` on Zenith Dark, palette "zenith deploy: open deployment", next to `42-deployment-dialog.png`:
1. Window behind dims. Dialog 980 px wide (clamped on small windows), radius 12, header "Deployment" 14 semibold with X at right.
2. Server list 236 px, bg darker than the dialog (`#1e1f22`), rows 28 px; Staging has lock + green "FTPS" pill + "(default)"; an FTP server shows an amber triangle + amber "FTP" pill.
3. Tabs: underline style, selected tab has blue 2 px underline and `#233558` bg.
4. Fields 26 px, dark bg, 1 px `#393b40` border; Tab onto Name shows a 2 px `#538af9` ring with 1 px gap.
5. Type is a segmented FTPS | FTP | SFTP; picking FTP shows the red "Insecure." banner with "Switch to FTPS"; clicking it selects FTPS and the banner becomes the blue FTPS note.
6. Clear Host and press OK: red border + "Host is required" with an icon; OK greyed.
7. Footer: Test Connection bottom-left with "Not tested yet"; Cancel with `esc` keycap; blue OK with `⌘↩` keycap. ⌘↩ saves and closes.
8. Test Connection on a good server: green banner "Connected. FTPS · initial directory /… · N ms". On a bad password: red banner, "Show details" expands the full error.
9. SFTP host with a changed key: amber banner with the offered SHA256 fingerprint; Copy fingerprint copies it; Open known_hosts opens `~/.ssh/known_hosts` in an editor tab.
10. Mappings: 3 columns with "planned" pill in the Web path header. Excluded Paths: list rows, + / -, add field + Add.
11. Keyboard walk from the server list: Name, Type (3 segments), Host, Port, Username, Anonymous, Password, Keychain, Root path, Browse…, Autodetect, Web URL, Visible, Advanced, Test Connection, Cancel, OK, back to the list. Shift-Tab reverses. Esc closes.

## 8. Risks and pitfalls

- **Renamed selectors break 30 `debug_bounds` checks.** Keep every id; the layout test (`dialog.rs:3680-3800`) fails loudly on a missing one.
- **"zenith-deploy-status" must not exist when idle** (layout test expects it only with a status). Use `"zenith-deploy-test-idle"` for the idle text.
- **Enter on OK must still save, Enter on any other button must not** (`Self::pressed`, `dialog.rs:1538`). Every new kit button that is not OK goes through `Self::pressed` or relies on the kit's own `menu::Confirm` stop (UI-01 D5).
- **Tests are the contract.** 41.3 needs owner approval to replace one test (§10 Q1); 41.4 and 41.6 may hit tests built on the old behaviour: stop and report, never edit them.
- **Host-key parsing is untrusted input.** Bounded loop, strict charset, fixed known_hosts path. Never add an "accept key" path.
- **Narrow windows.** 600 px window → dialog 568 px; the two-column body overflows: the D3 column switch is required.
- **Dropped Task cancels.** Cancel during Testing sets `self._test = None`; that drop closes the connection (existing pattern `dialog.rs:281-286`). Do not `detach()` the test task.
- **Key-press tests.** `simulate_keystrokes` sends KeyDown only; a kit button's click (Space) fires on key-up. For a Space test add `cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("space").unwrap() });` (pattern `dialog.rs:4357-4359`). Enter and cmd-enter are key bindings to actions and need no key-up.
- **Focus cycling** stays the dialog's `move_focus` (`dialog.rs:1511-1532`); do not copy `php_modal.rs:531-541` (wraps Shift-Tab wrong).
- **Entity re-entrancy.** `DialogFrame::on_close` runs with `&mut App`: use the weak entity `update`, never hold a borrow of the dialog.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith (a Zed fork). Repo: /Users/radiustheme/GithubRepos/zed. Branch: create ui/41-deployment-dialog from develop.
Follow /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-41-deployment-dialog.md, chunk 41.1 only. (Repeat for chunk 41.N when told "go".)
Prerequisite: crates/zenith_ui exists with DialogFrame, ZButton, Segmented, ZTab, Badge, ZBanner, InlineMessage, KeyCaps (UI-01). If it does not, stop and report.
Fork rules:
- New code only in crates/zenith_* and assets/keymaps/zenith.json; no upstream file edits (this plan has 0).
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Keep every existing debug_selector id in dialog.rs.
- Never delete, skip, loosen or rewrite a test. If an existing test fails because of the planned change, stop and report its name.
- Commit with the exact conventional message in the chunk; never push.
Gates (run unpiped, report each exit code):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_deploy -p zenith_ui
  cargo clippy -p zenith_deploy -p zenith_ui --tests -- -D warnings
If an API named in the plan does not compile, stop and report the error; do not guess another API.
Report: files changed, each gate command with its exit code, test names added, screenshots the owner must take (from §7 of the plan).
```

## 10. Open questions for the owner

1. **Replace the type dropdown with the segmented control?** It needs test `enter_on_the_type_dropdown_opens_it_and_does_not_save` replaced by `enter_on_a_type_segment_selects_it_and_does_not_save` (same "Enter never saves" guard). Recommend: yes.
2. **Richer success line** (TLS version, "root listed, N entries")? No API exposes the TLS version from `suppaftp`; listing the root adds a remote call and changes test `test_connection_uses_the_typed_password_and_reports_the_result`. Recommend: no for now; show type, initial directory and ms.
3. **"Browse remote…" for mappings and the Web path column**: both are plan 44 "planned". Recommend: separate chunk after plan 44 item 9; security review (connects with stored credentials).
4. **Keychain unchecked note** ("kept for this session only and asked again after a restart"): is that the behaviour? The plan did not verify it. Recommend: verify in M2, add the note then.
5. **"Known" fingerprint** needs `ssh-keygen -l -F <host>` (a second spawn). Recommend: skip; offered fingerprint + known_hosts line number is enough to act.
6. **Migrate the dialog's editors to `zenith_ui::TextField`** later? Recommend: only when the dialog's tests are reworked for another reason.
7. **Excluded Paths list replaces the multi-line box**: existing tests that type several lines will fail. Recommend: approve replacing them with list-based tests of the same rules (trim, no duplicates, fixed exclusions always on).
8. **Plain Enter in a field still saves** (today) while the board shows ⌘↩ for OK. Recommend: keep both.
