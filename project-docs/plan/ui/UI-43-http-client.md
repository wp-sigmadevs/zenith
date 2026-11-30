# UI-43 — HTTP client

| | |
|---|---|
| Boards | v3 `g7-deploy-data/44-http-client.html` + `.png` (NOTES.md §44) |
| Feature plan | project-docs/plan/08-http-client.md (wired; parser, env store, runner, gutter ▶, disk history, cURL import/export built; settings not built) |
| Depends on | UI-00, UI-01 (all chunks), UI-03 (dock panel header), UI-18 (none required; errors move off toasts here) |
| Tier | **T2.** Requests carry credentials from env files (`Authorization`, tokens); 43.2 adds cancel of in-flight network work; 43.5 parses clipboard text (untrusted input) on every keystroke. Opus plan, gates, Opus R1 full diff, R2 fix diff, cap 3. `security-engineer` on 43.2, 43.4, 43.5; `accessibility-engineer` on every chunk. |
| Size | L, 5 chunks, about 16 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_http` (existing); new dependency `zenith_rails` (tab-bar end slot, same as `zenith_markdown`) and `zenith_ui` |

Verified against `~/GithubRepos/zed`, branch `develop` @ `e18075c028`.

## 1. Target (what the board shows)

Main frame:
- **Left dock: "HTTP History" panel.** Header (UI-03) with ⋮ ×. Group captions `--fs-caps` caps `--text-2`: "TODAY · ORDERS.HTTP", "YESTERDAY". Rows 2 lines (≈48 px), radius `--r-ctl`, pad 6 10: method pill (POST/PUT green `p-ok`, GET blue `p-acc`, DELETE red `p-err`), mono path; second line status pill (✓ 201 green, ⚠ 404 amber, ⊗ 500 red), "148 ms", time right "11:42". Selected row bg `--sel`; focused row 2 px `--accent` ring. Bottom bar: "Compare with current", "Clear".
- **Editor `orders.http`.** Tab row right end: chip "⊕ Environment: dev ⌄". Gutter ▶ (green) on each request line. `{{var}}` in `--syn-*` colours; an undefined `{{orderId}}` wavy red underline + hover card "⚠ Variable orderId is not defined · Not in dev or in the private env file. Define it in http-client.env.json." Footer strip: keycap `^↩` "run request at cursor", right "4 requests".
- **Right split: "Response · POST /api/orders" tab.** Header row: pill "✓ 201 Created" (green), "⏱ 148 ms", "📄 1.2 KB", buttons "Copy cURL", "Copy body", ⋮. Tabs Body / Headers / Raw / Request Info (`ZTab`). Body = pretty JSON with line numbers and syntax colours. Footer "↺ Saved to history · application/json · pretty-printed".
- **Status bar right:** chip "⊕ Env: dev ⌄".

States strip:
- **Environment picker**: rows "✓ dev  3 variables", "staging  🔒 private overrides", "production  🔒 private overrides", "No environment". Note "Reads http-client.env.json, then http-client.private.env.json on top. Private file is suggested for .gitignore." "Variables in dev: host = https://shop.test · token = ••••••••".
- **History empty**: history icon, "No requests yet", "Run a request from the gutter ▶ or press ^↩."
- **Keyboard note**: ↑ ↓ move, ↩ open response, ⌘↩ compare with current; gutter ▶ is a button labelled "Run request: Create order".
- **Response states**: 404 ("⚠ 404 Not Found", 61 ms, 148 B, "Client error" + body snippet); 500 ("Server error" + first line + "Open trace"); Sending ("◌ Sending…" pill, "POST https://shop.test/api/orders", "Cancel ⌘.", "Waiting for response · 1.2 s elapsed"); No response ("Timed out after 30 s" + "Retry"); "Certificate not trusted … Insecure TLS is off (allow_insecure_tls: false)" + "Open settings".
- **Headers tab**: two-column table, names in `--syn-key` colour, mono, `Set-Cookie` value masked "wp_session=••••••••; Secure". **Raw tab**: status line green, headers, body, mono.
- **Import from cURL dialog**: title, mono text area with the command, parsed preview block ("Request POST https://shop.test/api/orders", "Headers Content-Type, Authorization (2)", "Body JSON · 44 B"), note "Inserted after the last request in orders.http. The token is replaced by a {token} variable.", Cancel `esc`, Import `⌘↩`. Error variant: red text area border, banner "⊗ Could not parse the command. Unterminated quote at line 4, column 40. Nothing was imported.", Import disabled.

Decoration only: the left rail, title bar, breadcrumb text.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Run request at cursor, `ctrl-enter` | BUILT | `crates/zenith_http/src/editor_actions.rs:39-47`; `assets/keymaps/zenith.json:253-256` | none |
| Gutter ▶ per request | BUILT | `crates/zenith_http/src/gutter.rs:65-129` | aria label "Run request" (board: "Run request: {name}"); icon `PlayOutlined` XSmall |
| `.http` syntax colours | OUT | plan 08 checklist line 1 | grammar = extension bucket (plan 16), not this plan |
| Undefined variable underline + hover | MISSING | `substitute_variables_with` `parser.rs:282` | diagnostics + hover = language-server bucket (§3 D5) |
| Environment picker | PARTIAL | `select_environment` `editor_actions.rs:208-250` (`ChoicePicker`) | names only; no variable count, no private marker, no "No environment" row |
| Env chip in tab row / status bar | MISSING | session env Global `editor_actions.rs:30-31`, `selected_environment` `:203` | no visible current env |
| Response viewer | PARTIAL | `HttpResponseView` `http_response_view.rs:20-283`, opened as a modal `editor_actions.rs:26-27`, `:366`, `:409` | modal, not a right split tab; body is a `Label`, not an editor; no Copy buttons row look |
| Sending state, Cancel | MISSING | `run_requests` `editor_actions.rs:280-351` | task is `detach()`ed; nothing shown while waiting; no cancel |
| Error states (timeout, TLS, network) | PARTIAL | `workspace.show_error` `editor_actions.rs:347`, `:369` | toast; no Retry |
| 4xx / 5xx banners | PARTIAL | status colour `http_response_view.rs:51-65` | no "Client error / Server error" line |
| Headers / Raw / Request Info tabs | BUILT (look PARTIAL) | `http_response_view.rs` | restyle: `ZTab`, mono table |
| Secret masking (headers, cookies, bodies) | BUILT for history | `history.rs:21-34`, `:183` | response view shows raw `Set-Cookie`; board masks it (§3 D7) |
| History storage (disk, per project, cap) | BUILT | `history.rs:782-1060`, `history_view.rs:23-98` | none |
| History panel (left dock) | MISSING | picker `history_view.rs:100-143` | board: dock panel with groups and pills |
| Clear history | BUILT (action) | `ClearHistory` `history_view.rs:19`, `:145` | button in panel |
| Compare with current | OUT | n/a | not in plan 08; §10 Q2 |
| Import from cURL | PARTIAL | `import_from_curl` `editor_actions.rs:254-276`, `parse_curl` `parser.rs:326` | reads clipboard and inserts at once; no dialog, no preview; error as toast |
| Settings `zenith.http.*` (timeout_ms, allow_insecure_tls) | MISSING | `REQUEST_TIMEOUT` 60 s const `zenith_http.rs:43` | board text "30 s", "allow_insecure_tls" (§10 Q4) |
| "Open trace", "Open settings" | OUT | n/a | NOTES.md assumptions |
| Editor footer strip ("run request at cursor", "4 requests") | OUT | n/a | needs an editor-bottom slot; §10 Q5 |

## 3. Decisions

- **D1. Response = a center `Item` in a right split, reused.** One `HttpResponseView` tab per workspace; a new run updates it in place. Open: existing item → update + activate; else `Workspace::split_item(SplitDirection::Right, ..)` (`crates/workspace/src/workspace.rs:5207`, `SplitDirection` `pane_group.rs:1003`); focus returns to the `.http` editor. Rejected: keeping the modal (blocks the editor; board shows a tab).
- **D2. Keep `HttpResponseView::new(response, request, cx: &mut App)`** (test `http_response_view.rs:291-312` uses it). Add a `phase` field; `new` sets `Phase::Done`.
- **D3. Body = read-only `Editor`** (`Editor::multi_line` `crates/editor/src/editor.rs:1834`, `set_read_only` `:3451`) with the JSON language when the content type is JSON. Gives line numbers, colours, folding and search. Rejected: hand-coloured labels.
- **D4. Run task is owned, not detached.** Stored on the response view (`_run: Option<Task<()>>`); Cancel (`zenith_http::CancelRequest`, `cmd-.`) drops it, which cancels the background work (dropped `Task` cancels).
- **D5. Undefined-variable diagnostics are a language-server job** (plan 16 A3: diagnostics + hover = LS). Not in this plan; §10 Q1.
- **D6. Env chip uses `zenith_rails::tab_bar_end`** (`crates/zenith_rails/src/tab_bar_end.rs:57-65`), the pattern `zenith_markdown` uses (`zenith_markdown.rs:66-87`). Adds `zenith_rails` as a dependency of `zenith_http` (feature crate → shared shell crate; same as `zenith_markdown/Cargo.toml:25`). Status bar chip: `StatusItemView` (pattern `zenith_agent_review/src/status.rs:27-33`).
- **D7. Mask secret response headers in the view as well** (`Set-Cookie`, `Authorization`, …) using `history::is_secret_name` (`history.rs:34`, make it `pub(crate)`), with a per-view "Show secrets" toggle off by default. The Raw tab masks the same lines.
- **D8. History panel replaces nothing.** `ShowHistory` keeps the picker (palette users); the panel is new. Grouping is by day only: the index has no file name (`HistoryIndexEntry`, `history.rs:782-793`); timestamps are epoch seconds `"{n}s"` (`response.rs:84-90`).
- **D9. cURL import becomes a dialog** prefilled from the clipboard; Import inserts at the cursor (today's behaviour). The board's "after the last request" and "token is replaced by a {token} variable" are not built (§10 Q3).

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Method pill | `zenith_ui::Badge::new(method, tone)`; GET `Tone::Info`, POST/PUT/PATCH `Tone::Ok`, DELETE `Tone::Error`, other `Tone::Neutral` | per UI-01 `.bdg` | 18 px |
| Status pill | `Badge::new(format!("{status}"), tone)`: 2xx `Ok`, 3xx `Info`, 4xx `Warn`, 5xx `Error` | per UI-01 | 18 px |
| History row | `v_flex().id(..).h(rems(3.)).px(px(10.)).rounded(T::R_CTL)` + `focus_ring_inset(cx)` | selected `c.element_selected` | 48 px |
| Group caption | `Label::new(..).size(LabelSize::Custom(T::FS_CAPS)).color(Color::Muted)` | `c.text_muted` | 11 px |
| Empty history | `EmptyState::new(IconName::History, "No requests yet").description(..)` | per UI-01 | n/a |
| Env chip | `zenith_ui::Select::new("http-env", "Environment", label)` inside `ui::PopoverMenu`, menu `ContextMenu::build` | per UI-01 `.dd` | 20 px chip |
| Response header | `h_flex().h(T::H_PANEL_HEAD).px(px(12.)).gap(px(12.))` | `c.text_muted` for ms/size | 36 px |
| Copy buttons | `ZButton::ghost("http-copy-curl", "Copy cURL").icon(IconName::Copy)` | per UI-01 | 24 px |
| Tabs | `h_flex().role(Role::TabList)` + `ZTab` | `c.tab_active_background`, `c.icon_accent` | 36 px |
| Body | read-only `Editor` | editor theme | fills |
| Headers table | `h_flex` rows, name col `w(rems(10.))` mono coloured `syntax().style_for_name("property")` fallback `c.text_accent`, value mono | `c.text` | 22 px rows |
| Error / sending banner | `ZBanner::new(Tone::Error/Warn/Info, ..).title(..).action(..)`; sending: `Spinner` + `ZButton::secondary("http-cancel","Cancel").key_hint(KeyCaps::for_action(&CancelRequest, window))` | per UI-01 | n/a |
| Response footer | `h_flex().h(px(28.)).px(px(12.)).border_t_1()` small muted | `c.border` | 28 px |
| cURL dialog | `DialogFrame::new("http-curl-import", "Import from cURL", &focus)` + multi-line `Editor` (mono) + preview `v_flex().bg(c.border).rounded(T::R_CARD).p(px(10.))` | per UI-01 | 560 px |

## 5. Build chunks

Gate preamble (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_http
cargo clippy -p zenith_http --tests -- -D warnings
```
Every chunk: README.md keeps its `> [!IMPORTANT]` line; never delete or loosen a test; a test that breaks because of a planned change → stop and report its name. Test settings init: `let store = SettingsStore::test(cx); cx.set_global(store);` (never `cx.set_global(SettingsStore::test(cx))`).

### Chunk 43.1 — Response view as a right-split tab

- Goal: responses open in a "Response · METHOD /path" tab in a right split, reused for every run; history picker opens it too.
- Files: EDIT `crates/zenith_http/Cargo.toml` (add `zenith_ui.workspace = true`), `src/http_response_view.rs`, `src/editor_actions.rs`, `src/history_view.rs`.
- Steps:
  1. `editor_actions.rs:26-27`: delete `impl EventEmitter<DismissEvent> for HttpResponseView {}` and `impl ModalView for HttpResponseView {}`.
  2. `http_response_view.rs`: add `impl EventEmitter<()> for HttpResponseView {}` and `impl workspace::Item for HttpResponseView { type Event = (); fn tab_content_text(&self, _: usize, _: &App) -> SharedString { format!("Response · {} {}", self.request.method, short_url(&self.request.url)).into() } fn tab_icon(&self, _: &Window, _: &App) -> Option<Icon> { Some(Icon::new(IconName::Send).color(Color::Muted)) } }` (`IconName::Send` exists; there is no `Globe`). Pattern: `crates/zenith_local_history/src/history_view.rs:800-820`. `short_url` = the path and query of the URL (text after the host), whole URL if it does not parse (pure fn, tested).
  3. Add `pub(crate) fn show_response(workspace: &mut Workspace, request: HttpRequest, response: HttpResponse, window: &mut Window, cx: &mut Context<Workspace>)` in `http_response_view.rs`:
     ```rust
     let editor_focus = window.focused(cx); // gpui/src/window.rs:2753
     if let Some(view) = workspace.items_of_type::<HttpResponseView>(cx).next() {
         view.update(cx, |view, cx| view.set_result(request, response, window, cx));
         workspace.activate_item(&view, false, false, window, cx);
     } else {
         let view = cx.new(|cx| HttpResponseView::new(response, request, cx));
         workspace.split_item(SplitDirection::Right, Box::new(view), window, cx);
     }
     if let Some(focus) = editor_focus { window.focus(&focus, cx); }
     ```
     (`items_of_type` and `activate_item` as used in `zenith_local_history/src/history_view.rs:77-83`.)
     `set_result` replaces `request`, `response`, sets `active_tab = ResponseTab::Body`, rebuilds the body editor (step 4), `cx.notify()`.
  4. Body editor: field `body: Option<Entity<Editor>>` built lazily in `render` when `None` (needs `window`): `cx.new(|cx| { let mut e = Editor::multi_line(window, cx); e.set_text(self.response.format_body(), window, cx); e.set_read_only(true); e })`. JSON language: field `languages: Option<Arc<LanguageRegistry>>` passed by `show_response` (`workspace.project().read(cx).languages().clone()`); when the content type contains `json`, spawn `languages.language_for_name("JSON")` (returns `impl Future<Output = Result<Arc<Language>>>`, `crates/language/src/language_registry.rs:636-642`) and on success `editor.buffer().read(cx).as_singleton()` → `buffer.update(cx, |b, cx| b.set_language(Some(language), cx))` (`crates/language/src/buffer.rs:1494`). Store the task in `_language: Option<Task<()>>`.
  5. Header row + tabs + footer per §4: status `Badge`, `"{duration} ms"`, size via `util::size::format_file_size(size as u64, true)` (`crates/util/src/size.rs:1`), Copy cURL (`request.to_curl()` → `cx.write_to_clipboard(ClipboardItem::new_string(..))`), Copy body. Tabs: `ZTab` row with ids `http-tab-body`, `http-tab-headers`, `http-tab-raw`, `http-tab-request` calling `set_active_tab`. Footer: `"Saved to history · {content type} · pretty-printed"` (content type from headers; "pretty-printed" only when `format_body() != body`).
  6. Replace the three `toggle_modal(.. HttpResponseView::new ..)` calls (`editor_actions.rs:366`, `:409`; `history_view.rs:134-136`) with `show_response(..)`.
- Tests: `short_url("https://shop.test/api/orders?status=1") == "/api/orders?status=1"`, `short_url("not a url") == "not a url"`. `#[gpui::test] second_run_reuses_the_response_tab`: workspace with a `.http` buffer (pattern: existing `history_view.rs` tests around `:220-240` build a workspace), call `show_response` twice → `workspace.items_of_type::<HttpResponseView>(cx).count() == 1` and its `request.url` equals the second one. Existing `test_http_response_view_tab_switch` passes unchanged.
- Commit: `feat(zenith_http): response opens in a reusable right split tab`

### Chunk 43.2 — Sending, cancel, errors and retry (T2)

- Goal: the response tab shows Sending with elapsed time and Cancel; failures show a banner with Retry instead of a toast; 4xx/5xx show a one-line summary.
- Files: EDIT `src/http_response_view.rs`, `src/editor_actions.rs`, `src/zenith_http.rs` (action), `assets/keymaps/zenith.json`.
- Steps:
  1. Action: add `CancelRequest` to the `actions!` list in `zenith_http.rs:28-37` with doc comment `/// Cancels the HTTP request that is being sent.`
  2. `HttpResponseView` field `phase: Phase`:
     ```rust
     pub enum Phase { Sending { started: std::time::Instant }, Done, Failed(SharedString) }
     ```
     plus `_run: Option<Task<()>>`, `_tick: Option<Task<()>>` and `retry: Option<(Vec<HttpRequest>, Option<PathBuf>)>`.
  3. `run_requests` (`editor_actions.rs:280`): first call `show_sending(workspace, &requests[0], window, cx)` which opens/reuses the view (as `show_response`) with `phase = Sending`; then the spawned task is stored in the view (`view.update(cx, |v, _| v._run = Some(task))`) instead of `.detach()`. On completion call `show_response` (success) or `view.set_failed(request, plain_text_of(error))`. `_tick`: a `cx.spawn` loop `loop { cx.background_executor().timer(Duration::from_millis(100)).await; this.update(cx, |_, cx| cx.notify())?; }` that ends when `phase` is not `Sending` (check inside the loop) so the elapsed time redraws.
  4. Cancel: `on_action(cx.listener(|this, _: &CancelRequest, _, cx| { this._run = None; this._tick = None; this.phase = Phase::Failed("Cancelled. Nothing was received.".into()); cx.notify(); }))` and a `ZButton::secondary("http-cancel", "Cancel")` with `key_hint`. Keymap `zenith.json`: add a block `{ "context": "HttpResponseView", "bindings": { "cmd-.": "zenith_http::CancelRequest" } }` and add `"cmd-.": "zenith_http::CancelRequest"` to the existing `"Editor && mode == full && extension == http"` block (anchor `"ctrl-enter": "zenith_http::RunRequest",`). Give the view root `.key_context("HttpResponseView")`.
  5. Failed banner: `ZBanner::new(Tone::Error, message).title(title)` where `title` = `"Timed out"` when the error chain contains `"timed out"`, `"Certificate not trusted"` when it contains `"certificate"`, else `"No response"`; action `ZButton::primary("http-retry", "Retry")` → re-run `retry`. Text through `plain_text`-style cleaning: strip control characters and cap at 500 chars (write `fn clean(text: &str) -> String` in this file: `text.chars().filter(|c| !c.is_control() || *c == '\n').take(500).collect()`).
  6. 4xx/5xx: above the tabs, `ZBanner::new(Tone::Warn, first_line(body, 160)).title("Client error")` for 4xx and `Tone::Error` + `"Server error"` for 5xx.
  7. Remove `workspace.show_error(error, cx)` at `editor_actions.rs:347` and `:369` (replaced by the banner). Keep it for "no .http file" errors.
- Security steps (security-engineer):
  1. Cancel must drop the task that owns the request future (not a clone): assert in a test that the fake client future is dropped.
  2. Error text from the server or network goes through `clean` (no control characters, capped).
  3. Retry re-reads the environment (calls `run_requests` again), it never reuses resolved secrets kept in the view; the view stores requests unresolved (`HttpRequest` with `{{vars}}`).
  4. No secret appears in the Failed text: errors are built from `reqwest`/`http_client` errors; add a test that a URL with `user:pass@` (pattern `history.rs:646` `strip_url_userinfo`) does not appear with its password in the banner text (run it through `strip_url_userinfo` when present).
- Tests: `cancel_drops_the_request` (FakeHttpClient from `http_client` test-support that waits on a channel; dispatch `CancelRequest`; the channel's sender sees the receiver dropped). `failed_request_shows_banner_not_toast` (client returns error "operation timed out" → `phase` is `Failed`, banner title "Timed out"). `server_error_shows_summary` (500 with body `"Illuminate\\Database\\QueryException: SQLSTATE"` → `debug_bounds("http-status-summary")` drawn). Fake client: `FakeHttpClient::create(handler)` returns `Arc<HttpClientWithUrl>` (`crates/http_client/src/http_client.rs:432-440`, test-support); the handler is an async closure, so a hanging handler awaits a `futures::channel::oneshot::Receiver` the test holds.
- Commit: `feat(zenith_http): sending state with cancel, error banner and retry`

### Chunk 43.3 — Environment chip and picker details

- Goal: tab-row chip and status-bar chip show the current env; picker rows show variable count, private marker and "No environment".
- Files: EDIT `Cargo.toml` (add `zenith_rails.workspace = true`), `src/editor_actions.rs`, `src/environment.rs`; NEW `src/env_chip.rs`.
- Steps:
  1. Make `SessionEnvironment` and `selected_environment` `pub(crate)` (`editor_actions.rs:30-31`, `:203`). Add `pub(crate) fn set_environment(name: Option<String>, cx: &mut App)` that sets the global (body of `editor_actions.rs:237`) so both chips and the picker share it; `cx.observe_global::<SessionEnvironment>` redraws the chips.
  2. `EnvironmentStore` (`environment.rs:5`): add `pub fn summary(&self) -> Vec<EnvSummary>` with `pub struct EnvSummary { pub name: String, pub variables: usize, pub private_overrides: bool }`. `private_overrides` = the private file defined at least one key for that env. Read `environment.rs:10-166` first; if the store does not keep public and private apart, add a `private_names: HashSet<String>` filled where the private file is merged (one line at the merge site).
  3. Picker (`select_environment`): replace `ChoicePicker` items with labels `"{name} — {n} variables"` and `"{name} — private overrides"`; add a last item `"No environment"` mapping to `set_environment(None)`. (Keep `ChoicePicker`; its rows are text.)
  4. `env_chip.rs`: `EnvChip` view (`Render` + `ToolbarItemView` returning `ToolbarItemLocation::Hidden`, pattern `zenith_markdown.rs:387-402`) that renders `Select::new("http-env-chip", "Environment", format!("Environment: {}", name_or("none")))` and on click dispatches `SelectEnvironment`. Register per pane like `zenith_markdown::attach` (`zenith_markdown.rs:66-87`) with `zenith_rails::tab_bar_end(chip, 2, |pane, cx| pane.active_item().and_then(|i| i.act_as::<Editor>(cx)).is_some_and(|e| is_http_editor(&e, cx)), cx)`; `is_http_editor` uses `gutter::is_http_path` (`gutter.rs:52`).
  5. Status bar: `EnvStatus` `StatusItemView` (`crates/workspace/src/status_bar.rs:42`) added with `add_right_item` (`:373`), visible only while the active item is a `.http` editor (`set_active_pane_item`), label `"Env: {name}"`, click → `SelectEnvironment`.
- Tests: `summary_counts_variables_and_private` (public `{"dev":{"host":"a","token":"b","x":"c"}}`, private `{"staging":{"token":"s"}}` → dev 3 vars no private; staging private true). `chip_hidden_for_non_http_editor` (active item is a `.rs` buffer → `tab_bar_end` `visible` closure returns false).
- Commit: `feat(zenith_http): environment chip in tab row and status bar`

### Chunk 43.4 — HTTP History panel

- Goal: left-dock panel listing responses grouped by day with method and status pills; Enter opens the response; Clear; empty state.
- Files: NEW `src/history_panel.rs`; EDIT `src/zenith_http.rs` (`mod history_panel;`, call `history_panel::init(cx)` from `init`), `src/history_view.rs` (make `project_history` `pub(crate)`), `src/history.rs` (expose `HistoryDir::entries()` if not public: check the fn that `show_history` uses, `history_view.rs:86-98`).
- Steps:
  1. Copy the panel skeleton of `crates/zenith_deploy/src/panel.rs:2347-2398` (Panel impl) and registration `panel.rs:79-112`: `persistent_name` "HTTP History Panel", `panel_key` "HttpHistoryPanel", position `DockPosition::Left`, default size `px(300.)`, icon `IconName::History`, tooltip "HTTP History", toggle action `zenith_http::ToggleHistoryPanel` (new, in `history_view.rs` actions), activation priority 16.
  2. Data: on `set_active(true)` and after each `record` (`history_view.rs:62`; emit a global notify via `cx.refresh_windows()` is NOT ok: instead keep a `Global` counter `HistoryRevision(u64)` bumped in `record` and `clear_history`, observed with `cx.observe_global`), load entries on a background task (`HistoryDir` is blocking IO: `cx.background_spawn`).
  3. Rows: `uniform_list` over a flattened `Vec<RowKind>` (`Caption(String)` | `Entry(HistoryIndexEntry)`). Caption from the entry timestamp `"{secs}s"`: today / yesterday / `YYYY-MM-DD` computed against `SystemTime::now()` in UTC (`fn day_caption(secs: u64, now: u64) -> String`, pure, tested). Time column `HH:MM` UTC from the same secs (pure fn). Entry row per §4: method `Badge`, mono path (`short_url`), status `Badge`, `"{ms} ms"`, time. Role `ListBoxOption`, aria label `"{method} {path}, {status}, {ms} ms"`.
  4. Keys: `menu::SelectNext`/`SelectPrevious` move over entries only; `menu::Confirm` loads the entry (`history.load(id)` on background) and calls `show_response`. Context `"HttpHistoryPanel"`.
  5. Bottom bar: `ZButton::ghost("http-history-clear", "Clear").icon(IconName::Trash)` → dispatch `ClearHistory`. No "Compare with current" (§10 Q2).
  6. Empty: `EmptyState::new(IconName::History, "No requests yet").description("Run a request from the gutter ▶ or press ⌃↩.")`.
  7. Gutter aria label: `run_button` (`gutter.rs:106`) gets the request name: pass `name: Option<String>` from `request_rows` → label `format!("Run request: {name}")` when named, else "Run request".
- Security steps: the panel shows only the index (masked at record time, `history.rs:183-205`); never render raw bodies in the list. URL shown through `short_url` after `strip_url_userinfo` (`history.rs:646`).
- Tests: `day_caption(now, now) == "Today"`, `day_caption(now - 86_400, now) == "Yesterday"`, `day_caption(0, 86_400 * 3) == "1970-01-01"`. `panel_lists_recorded_entries` (record two results with a temp `HistoryRoot` like the existing tests, open panel → 2 entry rows + 1 caption). `enter_opens_response_tab`.
- Commit: `feat(zenith_http): HTTP history dock panel`

### Chunk 43.5 — Import from cURL dialog (T2: untrusted text)

- Goal: `ImportFromCurl` opens a dialog prefilled from the clipboard, shows a parsed preview or the parse error, Import inserts at the cursor.
- Files: NEW `src/curl_dialog.rs`; EDIT `src/editor_actions.rs` (`import_from_curl` opens the dialog), `src/parser.rs` (error position, see step 3), `assets/keymaps/zenith.json`.
- Steps:
  1. `CurlImportDialog { editor: Entity<Editor> /* multi_line, mono */, target: WeakEntity<Editor>, parsed: Result<HttpRequest, String>, focus_handle: FocusHandle }`, `ModalView` with `fade_out_background → true`, rendered in `DialogFrame::new("http-curl-import", "Import from cURL", &self.focus_handle)` with footer Cancel (`esc` keycap) and Import (`⌘↩` via `KeyCaps::for_action(&menu::SecondaryConfirm, window)`, disabled while `parsed` is `Err`).
  2. Reparse on `EditorEvent::BufferEdited` (subscribe, pattern `dialog.rs` in zenith_deploy uses `EditorEvent`), but only when the text is ≤ 64 KiB; larger → `parsed = Err("The command is longer than 64 KB.")`. Parsing runs on the main thread (it is linear and capped).
  3. Preview: `Request {method} {url}`, `Headers {names joined} ({n})`, `Body {JSON|text} · {bytes} B`. Header values are never shown (they may hold tokens). Error: `ZBanner::new(Tone::Error, "{error} Nothing was imported.").title("Could not parse the command.")`, editor container border `s.error_border`. `parse_curl` returns `Err(String)` (`parser.rs:326`); line/column are shown only if the message already has them (do not add a position tracker in this chunk).
  4. Import: `target.update(cx, |e, cx| e.insert(&request.to_http_text(), window, cx))` (same as today, `editor_actions.rs:268-269`), then `DismissEvent`. Note text under preview: `"Inserted at the cursor in {file name}."`
  5. Keymap: block `{ "context": "CurlImportDialog", "bindings": { "cmd-enter": "menu::SecondaryConfirm" } }` and the same for `"CurlImportDialog > Editor"` (deeper than the editor's own `cmd-enter`).
- Security steps (security-engineer): clipboard text is untrusted: 64 KiB cap before parsing; preview never prints header values or body content; nothing runs or sends on import (insert only); the inserted text is what the user sees in the dialog (no hidden transformation).
- Tests: `parse_preview_hides_header_values` (input `curl -H "Authorization: Bearer abc" https://x.test` → preview text has `"Authorization (1)"` and not `"abc"`). `oversize_input_is_refused` (70 000 chars → Import disabled). `import_inserts_at_cursor` (editor text contains `"###\nPOST https://shop.test/api/orders"` after Import). `bad_quote_disables_import` (`curl -d '{"a":1` → `parsed.is_err()`).
- Commit: `feat(zenith_http): import from cURL dialog with preview`

## 6. Upstream hooks

None. `assets/keymaps/zenith.json` and `crates/zenith_*` only. Total 0/5.

## 7. Visual acceptance

Owner, `cargo run`, Zenith Dark, a project with `http-client.env.json` (dev, staging) and an `orders.http` with 4 requests:
1. Tab row right end shows "Environment: dev" chip only on `.http` tabs; status bar right "Env: dev". Clicking either opens the picker with "dev — 3 variables", "staging — private overrides", "No environment".
2. Click a gutter ▶: a right split opens with tab "Response · POST /api/orders"; while waiting, a "Sending…" banner with elapsed seconds and "Cancel ⌘."; ⌘. cancels.
3. Done: green "201" pill, "148 ms", "1.2KB", Copy cURL, Copy body; Body tab shows pretty JSON with line numbers and colours; Headers tab table with masked `Set-Cookie`; Raw tab mono; footer "Saved to history · application/json · pretty-printed".
4. Run again: the same tab updates (no second response tab); focus stays in `orders.http`.
5. 404: amber pill + "Client error" line; 500: red + "Server error"; unreachable host: red banner "No response" + Retry.
6. HTTP History panel (left): "Today" caption, rows with coloured method and status pills, ms, time; ↑/↓ move, Enter opens the response; Clear empties it and shows "No requests yet".
7. Copy a cURL command, palette "zenith http: import from curl": dialog shows the command, preview without header values, Import ⌘↩ inserts at the cursor. Break a quote: red banner, Import disabled.
8. Keyboard: every button reachable by Tab with a 2 px blue ring; gutter ▶ announces "Run request: Create order".

## 8. Risks and pitfalls

- **Dropped `Task` cancels**: the run task must be stored on the view; `.detach()` would make Cancel a no-op. Conversely, replacing `_run` with a new run cancels the old one (intended).
- **Main thread**: never load history or env files on the main thread (`HistoryDir` is blocking IO). Body editor text set once per result, not per render.
- **Re-entrancy**: `show_response` runs inside `workspace.update`; do not `workspace.update` again inside it. Use the `&mut Workspace` you have.
- **Split focus**: `split_item` focuses the new pane; restore the previous focus right after.
- **Secrets**: never show env values (`token`) in pickers or previews; the board's "Variables in dev: token = ••••••••" line is not built (§10 Q6).
- **Key-press tests**: `simulate_keystrokes` sends key-down only; for Space on a kit button add `cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("space").unwrap() })`. `FontWeight` comes from `gpui`.
- **Feature-crate dependency**: `zenith_http → zenith_rails` is new; `zenith_rails` must not depend back on `zenith_http`.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith (a Zed fork). Repo: /Users/radiustheme/GithubRepos/zed. Branch: create ui/43-http-client from develop.
Follow /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-43-http-client.md, chunk 43.1 only. Repeat for chunk 43.N when told "go".
Prerequisite: crates/zenith_ui exists (UI-01). If not, stop and report.
Fork rules:
- Code only in crates/zenith_* and assets/keymaps/zenith.json; no upstream file edits.
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Never show secret values (env variables, header values) in new UI.
- Never delete, skip, loosen or rewrite a test; if an existing test fails because of the planned change, stop and report its name. Never push.
- Commit with the chunk's exact conventional message.
Gates (run unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_http
  cargo clippy -p zenith_http --tests -- -D warnings
Where the plan says "check with grep ... if it differs, stop and report", do exactly that. If any API does not compile, stop and report the error instead of guessing.
Report: files changed, gate commands with exit codes, tests added, screenshots the owner must take (§7).
```

## 10. Open questions for the owner

1. **Undefined-variable underline + hover**: build as a small `http-ls` language server (diagnostics + hover, also works in stock editors) or skip? Recommend: language server, separate plan (plan 16 bucket).
2. **"Compare with current"** (history entry vs latest response): not in plan 08. Recommend: later, reuse the diff view from UI-39 when it exists.
3. **cURL import placement and token rewrite** ("after the last request", "token replaced by {token}"). Recommend: keep insert at cursor; token rewrite later (it must not guess which value is a secret).
4. **Settings `zenith.http.timeout_ms` (board: 30 s) and `allow_insecure_tls`**: not built; timeout is a 60 s constant. Recommend: a small settings chunk in plan 08 first; then "Open settings" links can point at them.
5. **Editor footer strip** ("⌃↩ run request at cursor · 4 requests"): needs a bottom slot in the editor pane. Recommend: skip; the status bar env chip and gutter cover it.
6. **"Variables in dev: host = … · token = ••••"** line in the picker: safe only with masking by name. Recommend: later, reusing `history::is_secret_name`.
7. **`.http` syntax colours**: a tree-sitter grammar extension. Recommend: check for an existing community grammar first (plan 08 checklist).
