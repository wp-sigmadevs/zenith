# UI-42 — Remote Host panel

| | |
|---|---|
| Boards | v3 `g7-deploy-data/43-remote-host.html` + `.png` (NOTES.md §43) |
| Feature plan | project-docs/plan/37-deployment.md (IN PROGRESS; M3 upload/download/sync and C4 compare NOT built) |
| Depends on | UI-00, UI-01 (all chunks), UI-41 (chunk 41.4 merged: server badge code is extracted here), UI-03 (tool-window header: title "Remote Host", ⋮, ×) |
| Tier | **T2.** The panel opens FTP/FTPS/SFTP sessions with stored credentials and renders names that come from the server (untrusted text). Opus plan, gates, Opus review R1 full diff, R2 fix diff, cap 3. `security-engineer` on 42.3 (error rows show server text, Retry reconnects); `accessibility-engineer` on every chunk. |
| Size | M, 4 chunks, about 10 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_deploy` (existing) |

Verified against `~/GithubRepos/zed`, branch `develop` @ `e18075c028`.

## 1. Target (what the board shows)

Main frame: Remote Host panel docked right, compare tab in the centre, Transfers panel at the bottom.
- **Panel header** 36 px "Remote Host" + ⋮ + × (UI-03 owns it).
- **Host dropdown** (field style 28 px, `--bg-ring`): lock icon, "Staging" 600 weight, pill "FTPS" (green), chevron. Toolbar right of it: ↑ Upload, ↓ Download, Sync, Refresh, Disconnect (24 px ghost icon buttons).
- **Path header** (`--h-crumb` 28, bg `--bg-ring`, top border `--bg-ring`): mono `--fs-small` "…/plugins/larkspur-shop", right a green pill "✓ Connected" (16 px).
- **Tree** (`role=tree`), rows `--h-row` 24, indent 16 px per level from 8 px: chevrons, folder/file icons; right column `--text-2` `--fs-small` meta "12.4 KB · 11:42"; selected row `--sel`; "differs" amber pill; error child row 28 px bg `--err-bg` radius `--r-ctl` "550 Permission denied: includes/cache" + link "Retry"; symlink row "latest → releases/204" + tag "symlink"; loading row spinner + "Loading…".
- **Panel footer** 30 px, top border `--bg-ring`, `--fs-small` `--text-2`: "🔒 FTPS · TLS 1.3 · 214 ms" left, "13 items" right.
- **Status bar** (left): "Remote Host: Staging connected", "Upload on save: on · Staging".
- **Compare tab** (centre): "Compare: larkspur-shop.php ⇄ Staging", Upload local / Download remote, "2 differences", side-by-side diff.
- **Transfers panel** (bottom): "Transfers 5", Clear finished, rows with direction, name, remote dir, progress bar, %, size, status pill (Uploading, Queued, Done, Failed + Retry).

States strip:
- **None**: `<None>` dropdown, server icon, "No server selected", "Choose a server above or add one in Deployment.", primary "Configure servers…".
- **Connecting**: spinner, "Connecting…", "staging.example.com:21 · negotiating TLS", "Cancel".
- **Error**: red X circle, "Could not connect", "Connection to staging.example.com timed out after 30 s.", primary "Retry", "Edit server…".
- **Empty folder**: folder icon, "This folder is empty", "/public_html/wp-content/mu-plugins", "↑ Upload here…".
- **Confirmation before upload on save** (FTPS and FTP cards): title "Upload on save to Staging?", body, mono block Server / Root / Maps, tone note, "Not now esc" / "Enable upload on save".
- **Toasts**: Uploading (spinner, Hide), Uploaded (Compare), Upload failed (Retry), Upload on save paused (Reconnect).
- **Dropdown open**: entries with check, name and type pill (FTP with warning), `<None>`, separator, "Configure servers…".
- Footnote: palette "zenith deploy: select opened file in remote host", no default key.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Panel, right dock, activation 15, `ToggleFocus` | BUILT | `crates/zenith_deploy/src/panel.rs:2347-2398` | none |
| Panel header | UI-03 | n/a | owned by UI-03 |
| Host dropdown with `<None>` | PARTIAL | `panel.rs:1568-1600`, `:1630-1688` | server icon + name only; no lock/type badge; menu entries text only; no "Configure servers…" entry (the "…" button `:1672-1687` opens the dialog) |
| Toolbar collapse / refresh / disconnect / select opened | BUILT | `panel.rs:1689-1755` | restyle only; refresh is green, disconnect red (`:1712`, `:1727`): board uses neutral icons |
| Upload / Download / Sync buttons | OUT | plan 37 M3 not built | no engine |
| Path header + Connected pill | PARTIAL | `root_header` `panel.rs:2299-2327` | shows "Name (host)"; no path, no connected state |
| Tree rows, icons, loading | BUILT | `render_row` `panel.rs:1511-1566` | no size/time meta; symlink row has no "symlink" tag |
| "differs" badge | OUT | needs compare (C4) | n/a |
| Error as child row with Retry | PARTIAL | `fail` `panel.rs:583-592`, error line `:2213-2246` | one panel-level line; plan 37 lists the child row as planned |
| Panel footer (type, ms, items) | MISSING | n/a | connect time not recorded |
| Empty / connecting / error panel states | PARTIAL | `panel.rs:2160-2173` | one muted label; no actions |
| "Empty" row under an empty sub-folder | BUILT | `panel.rs:1515-1536` | keep |
| Status bar items | MISSING | pattern `crates/zenith_agent_review/src/status.rs:27-33` | none in `zenith_deploy` |
| Compare tab | OUT | plan 37 C4 not built | separate feature plan |
| Transfers panel | OUT | plan 37 M3 not built | separate feature plan |
| Upload-on-save confirmation | BUILT (native prompt) | `dialog.rs:819-860` (`window.prompt`), panel M4a prompt `panel.rs:1142-1198` | board draws a custom card; text differs. Kept (§3 D4) |
| Upload toasts | PARTIAL | `toast_with` `panel.rs:1416-1450` (`workspace::Toast`) | look = UI-18 toast host |
| Select opened file action | BUILT | `panel.rs:48-67`, `:419` | none |

## 3. Decisions

- **D1. Do not show controls for unbuilt features.** Upload, Download, Sync, "Upload here…", "differs", Compare tab and Transfers panel wait for plan 37 M3/C4. Rejected: disabled placeholders (they read as broken).
- **D2. One server look for dialog and panel.** Extract UI-41's type badge and icon into `crates/zenith_deploy/src/look.rs` (NEW) and use it in both. Rejected: a second copy.
- **D3. Keep the panel-level error line; add the child row for a folder refusal.** Tests read `"remote-host-error"` / `"remote-host-error-text"` geometry (`panel.rs:3962-3966`, `:5440-5447`). The child row is added for a `ServerRefused` on a non-root folder; the line stays (§10 Q2 asks to drop the duplicate later).
- **D4. Confirmations stay `window.prompt`.** They are answered in tests through the prompt API (`dialog.rs:5144` `turn_on`), and macOS shows them natively. The board's wording "without asking again this session" is wrong for upload on save (stored per server fingerprint, `config.rs:105-120`), so the code text stays. Rejected: a custom modal (test churn, wrong text).
- **D5. Toast look is UI-18's job.** This plan keeps `workspace::Toast`.
- **D6. Row meta = size only.** `RemoteEntry` has `size` and `modified` (`transport.rs:45-50`); formatting the time needs new crate dependencies (`time`, `time_format`) on `zenith_deploy`: §10 Q3. Size uses `util::size::format_file_size(size, true)` (`crates/util/src/size.rs:1`).
- **D7. No TLS version in the footer.** No API reports it (same as UI-41 D6). Footer: `"{TYPE} · {ms} ms"` left, `"{n} items"` right.
- **D8. Connecting Cancel = `disconnect`** (`panel.rs:374`): it drops the session and operations, which cancels the login.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Dropdown trigger content | `DropdownMenu::new_with_element` (`crates/ui/src/components/dropdown_menu.rs:67`), element = `look::server_label(&server)` | n/a | 28 px |
| Type pill | `look::type_badge(ServerType)` → `zenith_ui::Badge` `Tone::Ok` / `Tone::Warn` | `s.success*` / `s.warning*` | 18 px |
| Menu entries | `ContextMenu::custom_entry(render, handler)` (`crates/ui/src/components/context_menu.rs:756`), `separator()` (`:590`), `entry(..)` (`:609`) | menu | n/a |
| Toolbar icons | `IconButton` as today, `.icon_color(Color::Muted)` | `c.icon_muted` | 24 px |
| Path header | `h_flex().h(T::H_CRUMB).bg(c.border).border_t_1().border_color(c.border)` + mono `Label` `LabelSize::Small` + `Badge::new("Connected", Tone::Ok)` | `c.border` | 28 px |
| Row meta | `ListItem::end_slot(Label::new(size).size(LabelSize::Small).color(Color::Muted))` (pattern `panel.rs:1557-1563`) | `c.text_muted` | 24 px rows |
| Loading meta | `zenith_ui::Spinner::new("Loading").size(px(12.))` + "Loading…" | `c.icon_accent` | n/a |
| Folder error row | `h_flex().h(rems(1.75)).bg(s.error_background).rounded(T::R_CTL)` + `Label` small + `ZButton::ghost("…-retry", "Retry")` | `s.error_background`, text `s.error` | 28 px |
| Panel states | `zenith_ui::EmptyState::new(icon, title).description(..).action(..)` | per UI-01 | n/a |
| Footer | `h_flex().h(px(30.)).border_t_1().border_color(c.border).px(px(12.))` + 2 small muted labels | `c.text_muted` | 30 px |
| Status items | `StatusItemView` entity, `bar.add_left_item` (`crates/workspace/src/status_bar.rs:355`) | `c.text_muted` | `T::H_STATUS` |

## 5. Build chunks

Gate preamble (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_deploy
cargo clippy -p zenith_deploy --tests -- -D warnings
```
Every chunk: README.md keeps its `> [!IMPORTANT]` review line; keep every existing `debug_selector` id in `panel.rs` (grep before and after: the set only grows); server text reaches the screen only through `shown(..)` / `plain_text(..)` (`panel.rs:2003`, `:2052`).

### Chunk 42.1 — Shared server look and host dropdown

- Goal: dropdown trigger and menu show lock/warning icon, name and type badge; "Configure servers…" entry.
- Files: NEW `crates/zenith_deploy/src/look.rs`; EDIT `crates/zenith_deploy/src/zenith_deploy.rs` (add `mod look;` next to the other `mod` lines), `panel.rs`, `dialog.rs` (use the helpers in `render_server_list`).
- Steps:
  1. `look.rs`:
     ```rust
     //! How a server is drawn: icon by security, type badge. Used by the dialog and the panel.
     use gpui::{AnyElement, IntoElement, ParentElement, Styled};
     use ui::{Color, Icon, IconName, IconSize, Label, LabelCommon, h_flex};
     use zenith_ui::{Badge, Tone};
     use crate::ServerType;

     pub(crate) fn type_label(server_type: ServerType) -> &'static str {
         match server_type { ServerType::Ftps => "FTPS", ServerType::Ftp => "FTP", ServerType::Sftp => "SFTP" }
     }
     pub(crate) fn type_badge(server_type: ServerType) -> Badge {
         Badge::new(type_label(server_type), if server_type == ServerType::Ftp { Tone::Warn } else { Tone::Ok })
     }
     pub(crate) fn security_icon(server_type: ServerType) -> Icon {
         if server_type == ServerType::Ftp {
             Icon::new(IconName::Warning).size(IconSize::Small).color(Color::Warning)
         } else {
             Icon::new(IconName::Lock).size(IconSize::Small).color(Color::Muted)
         }
     }
     /// Icon, name (already made safe by the caller with `shown`), badge.
     pub(crate) fn server_label(name: String, server_type: ServerType) -> AnyElement {
         h_flex().gap_1p5().min_w_0()
             .child(security_icon(server_type))
             .child(Label::new(name).weight(gpui::FontWeight::SEMIBOLD).truncate())
             .child(type_badge(server_type))
             .into_any_element()
     }
     #[cfg(test)]
     mod tests {
         use super::*;
         #[test]
         fn labels() { assert_eq!(type_label(ServerType::Ftps), "FTPS"); assert_eq!(type_label(ServerType::Ftp), "FTP"); assert_eq!(type_label(ServerType::Sftp), "SFTP"); }
     }
     ```
  2. `dialog.rs` `render_server_list`: replace UI-41.4's inline icon and badge with `look::security_icon(server.server_type)` and `look::type_badge(server.server_type)`.
  3. `panel.rs` `render_toolbar` (`:1630`): `host` element = `look::server_label(shown(&server.name, 60), server.server_type)` when a server is shown; else `Label::new("<None>").color(Color::Placeholder)`. Keep `.aria_label("Remote host")` and `.aria_value(name)`; aria value becomes `"{name}, {TYPE}"`.
  4. `host_menu` (`:1568`): keep `<None>` as a `toggleable_entry` (as today). For each server use
     ```rust
     let render_name = shown(&server.name, 60);
     let server_type = server.server_type;
     menu = menu.custom_entry(
         move |_, _| h_flex().gap_1()
             .child(if toggled { Icon::new(IconName::Check).size(IconSize::Small).into_any_element() } else { div().w(px(14.)).into_any_element() })
             .child(look::server_label(render_name.clone(), server_type))
             .into_any_element(),
         move |_, cx| { panel.update(cx, |panel, cx| panel.select_server(id.clone(), cx)).log_err(); },
     );
     ```
     Then `.separator()` and `.entry("Configure servers…", None, move |window, cx| panel2.update(cx, |p, cx| p.open_dialog(window, cx)).log_err())`. `ContextMenu::entry(label, action: Option<Box<dyn Action>>, handler: impl Fn(&mut Window, &mut App))`, `context_menu.rs:609-613`.
  5. Toolbar icon colours: drop `.icon_color(Color::Success)` (`:1712`) and `.icon_color(Color::Error)` (`:1727`); use default.
- Tests: `look::tests::labels` (above). Panel: `host_menu_lists_configure_servers` builds the menu and asserts the panel's `host_menu` is `Some` and that activating its last item opens the dialog (`is_open` helper pattern `dialog.rs:3259`). If any existing panel test selects a server by menu label text, STOP and report it.
- Commit: `feat(zenith_deploy): shared server badge and host dropdown look`

### Chunk 42.2 — Path header, row meta, footer

- Goal: path + Connected pill; size meta on file rows; "symlink" tag; footer with type, ms, item count.
- Files: EDIT `panel.rs`.
- Steps:
  1. Add fields: `connected_in: Option<std::time::Duration>`, `connect_started: Option<std::time::Instant>`. In `session()` (`:565`) when a new session starts set `connect_started = Some(Instant::now())`, `connected_in = None`. In `list` (`:614-616`) after `session.await` succeeds the first time, record the elapsed time: return it out of the async block (`let elapsed = started.map(|s| s.elapsed());` captured before spawning) and in the `Ok` arm set `this.connected_in.get_or_insert(elapsed)`. In `reset` (`:354`) and `disconnect` (`:374`) set both to `None`.
  2. `root_header` (`:2299`): keep the outer `div` with id/role/aria/`debug_selector("remote-host-root")` and the inner `"remote-host-root-label"` div. Content: `h_flex().h(T::H_CRUMB).px(px(12.)).bg(c.border)` with mono label of the root path shortened to its last 2 segments prefixed `…/` (`fn short_path(path: &str) -> String`, pure, tested), `div().flex_1()`, then `Badge::new("Connected", Tone::Ok)` when `self.connected_in.is_some()`. The aria label stays `"{name} ({host})"` plus `", connected"` when connected.
  3. `render_row` (`:1511`): for `EntryKind::File` add `.end_slot(Label::new(util::size::format_file_size(row.entry.size, true)).size(LabelSize::Small).color(Color::Muted))`; for `EntryKind::Symlink` end slot `Label::new("symlink")` small muted. Loading keeps `"Loading…"` and adds `zenith_ui::Spinner::new("Loading").size(px(12.))` before it.
  4. Footer after `body` (`:2278`), only when a server is shown: `h_flex().id("remote-host-footer").debug_selector(|| "remote-host-footer".into()).h(px(30.)).px(px(12.)).border_t_1().border_color(c.border)` with left `format!("{} · {} ms", look::type_label(t), d.as_millis())` (only when `connected_in` is `Some`; else `look::type_label(t)`), right `format!("{n} items")` where `n` = `self.rows.iter().filter(|r| !r.placeholder).count()`. Keep the `HINT` line (`:2279-2290`) above the footer.
- Tests: `short_path("/public_html/wp-content/plugins/larkspur-shop") == "…/plugins/larkspur-shop"`, `short_path("/www") == "/www"`, `short_path("/") == "/"`. Panel test `footer_counts_rows`: fixture with remote tree (existing `fn remote()` `panel.rs:2419`), list root → `debug_bounds("remote-host-footer")` drawn and the item count equals `row_names(..).len()` (helper `:2472`). `file_rows_show_size`: `format_file_size(12_700, true) == "12.7KB"` (`util/src/size.rs:1-8`, no space); a file entry of size 12_700 renders a label `"12.7KB"`.
- Commit: `feat(zenith_deploy): remote host path header, sizes and footer`

### Chunk 42.3 — Panel states and folder error rows (security review)

- Goal: none / connecting / could not connect / empty-root states as `EmptyState`; a refused sub-folder shows a child error row with Retry.
- Files: EDIT `panel.rs`.
- Steps:
  1. In `render` (`:2160-2173`) replace the label body with:
     - no server → `EmptyState::new(IconName::Server, "No server selected").description("Choose a server above or add one in Deployment.").action(ZButton::primary("remote-host-configure", "Configure servers…"))` → `open_dialog`.
     - `!self.loading.is_empty()` and `connected_in.is_none()` → `v_flex` with `Spinner::new("Connecting")`, title "Connecting…", description `format!("{}:{}", shown(&server.host, 100), server.port)`, action `ZButton::secondary("remote-host-cancel", "Cancel")` → `this.disconnect(cx)`.
     - `self.status.is_some()` and `self.session.is_none()` → `EmptyState::new(IconName::XCircle, "Could not connect").description(status)` + `ZButton::primary("remote-host-retry", "Retry")` → `this.refresh(cx)` + `ZButton::secondary("remote-host-edit", "Edit server…")` → `open_dialog`.
     - root listed and empty → `EmptyState::new(IconName::Folder, "This folder is empty").description(shown(&root, 200))`. No "Upload here…" (D1).
     - else → the old label (`"Nothing to show. Refresh to list the root again."`) so existing tests keep their text.
     All buttons go through `Self::pressed(true, ..)` (`:1606`) so Enter does not reach the panel's `menu::Confirm`.
  2. Folder error rows: add `folder_errors: HashMap<String, SharedString>`. In `list`'s `Err` arm (`:639`): when `error.downcast_ref::<ServerRefused>().is_some()` and the path is not the root, insert `plain_text(&format!("{error:#}"), 200)` under `path` (then `fail` as today). On a successful list of `path` remove its entry; `reset` clears the map. In `push_rows` (`:692`) after a folder row whose path has an error, push a `Row { placeholder: true, .. }`-like marker: add a field `error: Option<SharedString>` to `Row` (default `None`), and `render_row` draws error rows: `h_flex().id(..).debug_selector(|| "remote-host-folder-error".into()).role(Role::Alert).h(rems(1.75)).ml(px(8. + INDENT * (depth + 1) as f32)).px(px(8.)).bg(s.error_background).rounded(T::R_CTL)` with `Label::new(text).size(LabelSize::Small).color(Color::Error)`, spacer, and `ZButton::ghost(("remote-host-folder-retry", index), "Retry")` → `this.list(path.clone(), cx)` (re-expand: `this.expanded.insert(path.clone())` first). Error rows are not selectable: `select_next`/`select_previous` (`:1475-1504`) skip rows with `placeholder || error.is_some()` (read both fns; they already skip placeholders: extend the same condition).
- Security steps (security-engineer):
  1. Error text from the server only through `plain_text(.., 200)` (strips control and bidi chars, `panel.rs:2052`).
  2. Retry reuses `list` → `session()`: no new credential path, no password prompt from the panel.
  3. Retry never follows a symlink: it lists `path`, which came from a validated listing (`validate_remote_path`, `panel.rs:595`).
  4. Error rows are excluded from `activate_row` (`:722`): guard at its top `if row.error.is_some() { return }`.
- Tests: `refused_folder_shows_error_row_and_retry_lists_again`: FakeRemote refusing `/www/cache` once (pattern: grep `ServerRefused` in panel tests) → expand it → `debug_bounds("remote-host-folder-error")` drawn; click retry → listing succeeds → not drawn. `arrow_keys_skip_error_rows`. `no_server_state_has_configure_button`: no server → `debug_bounds("remote-host-configure")` drawn. Existing `remote-host-error` tests must pass unchanged.
- Commit: `feat(zenith_deploy): remote host panel states and folder error rows`

### Chunk 42.4 — Status bar items

- Goal: status bar left shows "Remote Host: {name} connected" (or "connecting…", "not connected") and "Upload on save: on · {name}" when on.
- Files: NEW `crates/zenith_deploy/src/status.rs`; EDIT `zenith_deploy.rs` (`mod status;` and call `status::init(cx)` from the crate `init`).
- Steps:
  1. `RemoteHostStatus { panel: Option<WeakEntity<RemoteHostPanel>>, store: Entity<ServerStore>, project: Option<String>, _subscriptions: Vec<Subscription> }` implementing `Render` + `workspace::StatusItemView` (`status_bar.rs:42`; `set_active_pane_item` does nothing).
  2. `init`: copy `crates/zenith_agent_review/src/status.rs:27-33` (`observe_new` on `Workspace`, `cx.new(..)`, `status_bar().update(.., add_left_item)`). The panel is added in another `observe_new` (`panel.rs:79-112`), so look it up lazily in `render` with `workspace.panel::<RemoteHostPanel>(cx)` through a stored `WeakEntity<Workspace>`, and `cx.observe(&panel, |_, _, cx| cx.notify())` the first time it is found.
  3. Text: add to `RemoteHostPanel` `pub(crate) fn status_summary(&self, cx: &App) -> Option<(String, bool)>`: `None` without a server; `Some((format!("Remote Host: {} connected", name), true))` when `connected_in.is_some()`; `"… connecting…"` while connecting; `"… not connected"` else. Upload line: the project's default server (`ServerStore` default for `project`) with `server.upload_on_save && on_save::confirmation_matches(&server)` (`on_save.rs:73`); the default server id comes from `Servers::default_for(project)` (`zenith_deploy.rs:318`) → `"Upload on save: on · {name}"`.
  4. Render: `h_flex().gap(px(14.))` of two `Label::new(..).size(LabelSize::Small).color(Color::Muted)`; clicking the first runs `ToggleFocus`; give it `.id("remote-host-status").tooltip(Tooltip::text("Show Remote Host"))` and `role(Role::Button)`.
- Tests: `status_summary` unit cases with a fixture panel: no server → `None`; connected → `"Remote Host: Live connected"`.
- Commit: `feat(zenith_deploy): remote host status bar items`

## 6. Upstream hooks

None. Total 0/5.

## 7. Visual acceptance

Owner, `cargo run`, Zenith Dark, Remote Host panel open on an FTPS server, next to `43-remote-host.png`:
1. Dropdown shows lock + bold name + green "FTPS"; an FTP server shows amber triangle + amber "FTP". Open it: check on the current one, `<None>`, separator, "Configure servers…" opens the Deployment dialog.
2. Toolbar icons are neutral grey (no green refresh, no red disconnect).
3. Path header 28 px, darker band, "…/last/two" in mono, green "Connected" pill after the first listing.
4. File rows show size on the right ("12.4KB", `format_file_size` has no space); a symlink row says "symlink"; a loading folder shows a spinner and "Loading…".
5. Footer: "FTPS · N ms" left, "N items" right.
6. Pick `<None>`: "No server selected" with "Configure servers…". Point a server at an unreachable host: "Connecting…" with Cancel, then "Could not connect" with Retry and Edit server….
7. A folder with no permission shows a red-tinted child row with the server's message and Retry.
8. Status bar left: "Remote Host: Staging connected" and, when upload on save is on for the default server, "Upload on save: on · Staging".
9. Keyboard: Tab from dropdown through toolbar icons into the tree; Up/Down skip error rows; Enter on Retry retries and does not open a file.

## 8. Risks and pitfalls

- **Selectors**: tests check `remote-host-error`, `-error-text`, `-root`, `-root-label`, `-hint`, `-upload-status`, `-empty` geometry. Never rename.
- **Server text is untrusted**: always `shown`/`plain_text`; never `format!` a raw `entry.name` into a label.
- **Dropped Task cancels** (`operations`, `panel.rs:177-178`): do not `detach()` new listings; store them like `list` does.
- **Re-entrancy**: menu handlers run outside the panel; use `WeakEntity::update` (as `host_menu` does) and `window.defer` for opening the dialog (`open_dialog` `:1462-1473` already defers).
- **Status item lookup**: the panel may not exist when the status item is created; a strong `Entity` held in the status item keeps the panel alive after the workspace drops it. Hold `WeakEntity` only.
- **Key-press tests**: `simulate_keystrokes` sends key-down only; for Space on a kit button add `cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("space").unwrap() })`. `FontWeight` is imported from `gpui`.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith (a Zed fork). Repo: /Users/radiustheme/GithubRepos/zed. Branch: create ui/42-remote-host-panel from develop (after UI-41 is merged).
Follow /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-42-remote-host-panel.md, chunk 42.1 only. Repeat for chunk 42.N when told "go".
Fork rules:
- Code only in crates/zenith_*; no upstream file edits (this plan has 0).
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Keep every existing debug_selector id in panel.rs and dialog.rs.
- Text from the server goes through shown()/plain_text() only.
- Never delete, skip, loosen or rewrite a test; if an existing test fails because of the planned change, stop and report its name. Never push.
Gates (run unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_deploy
  cargo clippy -p zenith_deploy --tests -- -D warnings
If an API in the plan does not compile, stop and report the error instead of guessing.
Report: files changed, gate commands with exit codes, tests added, screenshots the owner must take (§7).
```

## 10. Open questions for the owner

1. **Transfers panel and Compare tab**: they need plan 37 M3 (upload/download/sync engine) and C4 (compare). Recommend: a feature plan for M3 first; a UI plan for both after it.
2. **Drop the panel-level error line** once the folder error rows exist? It duplicates the message for a refused folder; tests read it. Recommend: keep it for connection errors only, in a later chunk with updated tests you approve.
3. **Modified time in row meta** needs `time` + `time_format` as new dependencies of `zenith_deploy` (both already in the workspace). Recommend: yes, small.
4. **Custom confirmation card** instead of the native prompt? Recommend: no; native prompt is tested and the board's "this session" wording is wrong for the stored confirmation.
5. **Toasts** ("Uploading… Hide", "Uploaded … Compare", "Upload on save paused · Reconnect"): Compare and Reconnect need C4 and a queue. Recommend: restyle when UI-18 lands; add actions with M3.
