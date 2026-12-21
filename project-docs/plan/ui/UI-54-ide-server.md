# UI-54 — IDE server (MCP) for external agents

| | |
|---|---|
| Boards | v3 `g11-system-agents/62-ide-server.html` (+ `.png`); v3 `g8-run-agents/50-accounts-and-mcp.html` part B (reconciled here, see UI-52) |
| Feature plan | project-docs/plan/06-ide-mcp-server.md (in progress: 06.1-06.6 done, 06.7 plan written 2026-12-07 (owner sign-offs pending), owner manual gate pending; see plan 06 §0.4) |
| Depends on | UI-00, UI-01 (all chunks: `ZButton`, `Badge`, `StatusDot`, `TextField`, `AlertDialog` (consent modal; not `DialogFrame`, plan 06 §0.4 06.5), `ZBanner`, `EmptyState`, `FocusRingExt`); UI-11 (Settings) only for the final embedding (Q2) |
| Tier | **T2 (security).** Listens on a socket, takes requests from other processes, parses untrusted JSON, writes a token file, applies edits to user files. Opus plan (this), gates per chunk, Opus R1 (full diff) + `security-engineer` on every chunk marked (S), R2 on the fix diff only, cap 3. |
| Size | L, 9 chunks, about 45 builder-hours (plan 06 says 2-3 weeks) |
| Upstream lines | 2 (root `Cargo.toml`: one `members` line, one `[workspace.dependencies]` line) |
| Crates | `zenith_ide_server` (NEW), `settings_content` (fork file `src/zenith.rs`), `zenith` (umbrella feature), `assets/keymaps/zenith.json` (none needed) |

> **2026-12-03 update:** build order, protocol facts and extra security rows are in plan 06 §0 (`project-docs/plan/06-ide-mcp-server.md`), which wins where it differs from this file. Order is now Claude Code first: 06.1 = 54.1, 06.2 = WS + RPC core + lifecycle, 06.3 = `selection_changed` + read tools, then status/log, consent, diagnostics/openFile, openDiff, HTTP + page (54.3/54.6/54.9). Fixed below: S4 Host check, S5 `CLAUDE_CONFIG_DIR`, Decision 9 argument shapes.

> **2026-12-06 update:** security review `feedback/2026-12-06-plan06-security-review.md` MUST M1-M2 and SHOULD S1-S4 applied (S5, S6, S8, 54.1, 54.2, 54.4, 54.5, 54.8, §8). Plan 06 §0.3 holds the full text.

Fork checked at `e18075c028` (branch `develop`). Claude Code IDE protocol facts come from `coder/claudecode.nvim` PROTOCOL.md (reverse-engineered from the VS Code extension, read 2026-11-30); they are flagged where used and listed in §10.

## 1. Target (what the board shows)

### 1a. Settings page "IDE server" (board 62 main)
- Title "IDE server" 16 px semibold + `Listening on 127.0.0.1:52814` ok tag (18 px, `Tone::Ok`), subtitle 13 px `c.text_muted`: "Zenith serves your open files, selection and diagnostics to agents running in a terminal." Top-right `Open call log` secondary button with a file icon.
- Setting rows (label 13 px weight 500, description 12 px muted, control right, row separator 1 px `c.border_variant`):
  1. "Enable IDE server" / "Lets Claude Code, Codex and Gemini CLI read context and propose edits in this window." / switch (on, `T::PRIMARY`).
  2. "Listen address" / "Local only. The server never binds to a network interface. Not configurable." / read-only field `127.0.0.1` with shield icon and "Fixed".
  3. "Port" / "0 picks a free port each time. Currently listening on 52814." / numeric field `0` with suffix "auto".
  4. "Auth token" / "Random per session. Agents read it from the lockfile, mode 0600." / masked field `••••••••••••••••` with eye (reveal) and copy icons + `Regenerate` button.
  5. "Claude Code lockfile" / "Writes a file in ~/.claude/ide/ so /ide finds this window." / switch (on).
  6. "Allow run_task and terminal tools" / "Off by default. Agents can then run tasks and shell commands in this project." / switch (off).
- "CONNECTED AGENTS · 2" caps header; table (header 11 px caps muted: AGENT, STATUS, PROJECT, LAST TOOL CALL, CALLS): rows 44 px: avatar circle letter (agent colours as UI-50), name 13 px, status tag (`Connected` ok, `Not connected` neutral), project mono, "get_diagnostics · 2 s ago", call count, `Disconnect` button (or `Remove`). Row 2 shows the focus ring (2 px `c.border_focused`, radius 6).
- "TOOLS OFFERED": pills `✓ get_active_editor`, `get_open_files`, `get_diagnostics`, `open_file`, `open_diff`, `find_definition`, `workspace_symbols`, `× run_task (off)` (dim).
- Status bar left: "⚡ IDE: Claude Code, Codex".
- Keyboard: Tab order Enable → Auth token actions → Regenerate → lockfile → tools switch → agents list. Esc denies the prompt.

### 1b. States strip
1. First-connection prompt: avatar + "Claude Code wants to connect" + "Project wp-content/plugins/larkspur-shop"; "IT WILL BE ABLE TO" ✓ "Read open files, selection and diagnostics", ✓ "Open files and show diffs for your approval"; "IT WILL NOT BE ABLE TO" ✗ "Run tasks or terminal commands (off in settings)"; buttons `Allow until Zenith closes`, `Always allow for this project` (primary), `Deny Esc` (focus ring; initial focus is on Deny, label and focus changed 2026-12-09, 706bad1627).
2. Status bar indicator, 5 states: "IDE server off · Click to enable"; "IDE :52814 listening · No agents"; "IDE: Claude Code · 1 connected"; "IDE: approve Codex · Waiting" (amber); "IDE server error · Port in use" (red).
3. Error: "Port 52814 is already in use / The IDE server is stopped. Agents cannot connect." + `Use another port` (primary), `Retry`, `Open call log`; warning "Gemini CLI disconnected / Its process exited at 14:02. Reconnect from the terminal."
4. Server off: switch off, "Agents cannot connect while this is off."; port field disabled "Applies when enabled."; "No agents listed. Turn the server on to accept connections."
5. No agents: "No agents connected yet / Run this in a terminal inside the project, or type /ide in Claude Code." + command block `claude mcp add --transport http zenith http://127.0.0.1:52814/mcp` + `Copy command`.
6. Call log: rows "14:08:12 ● get_diagnostics(OrderController.php) 18 ms", "open_diff(src/Support/Money.php) awaiting you", newest first, "Every tool call is logged. Newest first."

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Any IDE / MCP server that external agents connect to | MISSING | none (`rg "ide_server"` finds nothing in `crates/`) | Whole plan |
| MCP server helper upstream | PARTIAL (not usable as is) | `crates/context_server/src/listener.rs:34 McpServer` (Unix socket in a temp dir, newline JSON-RPC, no auth, `:55-85`), tool trait `:402 McpServerTool`, types `crates/context_server/src/types.rs` (`Tool`, `CallToolParams`, `CallToolResponse`, `ListToolsResponse`, `ToolResponseContent`) | Wrong transport (Unix socket, no token). Reuse the `types` module only |
| Loopback HTTP listener | BUILT upstream (pattern) | `crates/oauth_callback_server/src/oauth_callback_server.rs:247-300,375-425` (`tiny_http::Server::http("127.0.0.1:0")`, `recv_timeout`, `server_addr().to_ip()`), dep `tiny_http = "0.12"` (`Cargo.toml:1007`) | Copy the pattern |
| WebSocket server accept | BUILT upstream (pattern) | `crates/gpui/src/hot_reload.rs:138-143` (`smol::net::TcpListener::bind("127.0.0.1:0")`, `async_tungstenite::accept_async`); `accept_hdr_async(stream, callback)` in `async-tungstenite-0.33.0/src/lib.rs:195`; dep `async-tungstenite = "0.33"` (`Cargo.toml:637`) | Copy the pattern |
| Persisted per-project decisions | BUILT upstream (pattern) | `crates/zenith_inspections/src/new_since_branch.rs:42-72` (`KeyValueStore::global(cx).scoped(NS).read/write`, `db::write_and_log`) | Copy |
| Diff with accept/reject surface | BUILT upstream | `crates/git_ui_core/src/file_diff_view.rs:105 FileDiffView::new(old_buffer, new_buffer, diff, project, workspace, window, cx)`, `:223 build_buffer_diff`; fork use `crates/zenith_local_history/src/history_view.rs:285-306` | Wrap in a Zenith Item with Accept/Reject |
| Project navigation | BUILT upstream | `project/src/project.rs:4482 definitions`, `:4567 references`, `:4663 symbols`, `:5522 diagnostic_summaries`, `:5573 find_project_path`, `:3362 open_buffer`; `language/src/buffer.rs:5285 diagnostics_in_range`; `worktree/src/worktree.rs:1332 is_path_private` | Use as is |
| Settings struct home | BUILT | `crates/settings_content/src/zenith.rs:7 ZenithSettingsContent` (fork file; e.g. `agent_review` `:43,151-159`) | Add `ide_server` |
| Settings page in the Settings window | UPSTREAM-HEAVY | `crates/settings_ui/src/page_data.rs` has no Zenith section | Owned by UI-11; this plan ships its own Item first (Decision 6) |
| Status bar item | BUILT (pattern) | `crates/zenith_agent_review/src/status.rs:26-34,131-139` (`add_left_item`, `StatusItemView`) | Copy |

## 3. Decisions

1. **New crate `zenith_ide_server`**, umbrella feature `ide_server`, **on by default in settings** (`zenith.ide_server.enabled` default `true`; owner 2026-12-09 reversed the original `false`, see Q1). The first-connection consent modal still guards every client.
2. **Two listeners, both on 127.0.0.1 only.**
   - Generic MCP: Streamable HTTP, `POST /mcp`, JSON responses only (no SSE stream; `GET /mcp` ⇒ 405), on `zenith.ide_server.port` (0 = random). Implemented with `tiny_http` on a dedicated OS thread (blocking `recv_timeout`), handing requests to the main thread through a channel.
   - Claude Code IDE adapter: WebSocket on a random port, announced in `~/.claude/ide/<port>.lock` when `claude_code_lockfile` is on. Implemented with `smol::net::TcpListener` + `async_tungstenite::accept_hdr_async`.
   Rejected: one port serving both (needs hand-written HTTP upgrade sniffing, more untrusted parsing). The board shows one port; the page shows the HTTP port as "Address" and the lockfile path shows the WS port (§7 notes the difference).
3. **One server per workspace window** (plan 06). The server is an `Entity<IdeServer>` owned by a per-workspace global map; it starts when the setting is on and the project is local, stops (unblock listener, delete lockfile) when the setting goes off or the workspace is released.
4. **Tools run on the main thread** through `AsyncApp` + `WeakEntity<Workspace>`; network threads never touch entities.
5. **One shared JSON-RPC core** (`initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call`). The Claude Code adapter maps its camelCase tool names onto the same implementations (Decision 9).
6. **UI first ships as a Zenith Item "IDE Server"** (opened by `zenith_ide_server::OpenSettings`, command palette), with the exact content of 1a. UI-11 later embeds the same `render_page` into Settings > Agents (Q2). Rejected: editing `settings_ui/src/page_data.rs` now (upstream-heavy, UI-11's call).
7. **Consent prompt** on the first `initialize` from each client name per project: `Allow until Zenith closes` (until the IDE server is turned off or Zenith quits; was "Allow once", renamed 2026-12-09, 706bad1627), `Always allow for this project` (KeyValueStore), `Deny` (this app session). Client names are self-reported, so the prompt is consent, not authentication; the token is the authentication.
8. **Permissions model = board 62** (one switch for run/terminal tools, `open_diff` always needs the user's Accept). Board 50's per-tool Allow/Ask/Off table is not built (Q3).
9. **Tool set v1:** `get_active_editor`, `get_open_files`, `get_diagnostics`, `open_file`, `open_diff`, `find_definition`, `find_references`, `workspace_symbols`, `get_workspace_folders`. Claude Code names, as built in 06.3 (plan 06 §0.4): `getCurrentSelection` ⇒ `{success:true, text, filePath, selection:{start,end,isEmpty}}` (no `fileUrl`; the `selection_changed` notification keeps `fileUrl`), errors `{success:false, message}`; `getLatestSelection` same shape, the newest selection kept after focus leaves the editor; `getOpenEditors` ⇒ `{tabs:[{uri,isActive,label,languageId,isDirty}]}` (no `success` field); `getWorkspaceFolders` ⇒ `{success, folders:[{name,uri,path}], rootPath}`. Generic names for 06.8: `getCurrentSelection`, `getLatestSelection` → `get_active_editor`; `getOpenEditors` → `get_open_files`; `getDiagnostics` → `get_diagnostics` (argument `uri`, a `file://` URI); `openFile` → `open_file` (arguments `filePath`, `startText`, `endText`, `selectToEndOfLine`, `makeFrontmost`: text anchors, not line numbers); plus the `selection_changed` notification pushed to clients (plan 06 §0.4 chunk 06.3); `openDiff` → `open_diff` (returns text `FILE_SAVED` / `DIFF_REJECTED`); `getWorkspaceFolders`; `checkDocumentDirty`; `saveDocument`; `close_tab`; `closeAllDiffTabs`. `run_task` and terminal are not in v1 (Q4); "Allow run_task and terminal tools" is shown disabled with "Not available yet".
10. **Copy command includes the token** as a header: `claude mcp add --transport http zenith http://127.0.0.1:<port>/mcp --header "Authorization: Bearer <token>"`. The board's header-free command would let any local process connect. Rejected: token-less HTTP (Q5).

### Preconditions for 06.7 (openDiff/Accept)

Same list as plan 06 §0.4a:
- (a) `resolve` must return the canonical path, or `paths_guard::check` must run again immediately before any write or Accept (TOCTOU: symlink swapped between resolve and Accept).
- (b) The tool pump runs one call at a time with no timeout, and the connection does not read its socket while waiting for a reply. Rework (pending replies in a `FuturesUnordered` inside the select loop; never block inside the pump) before the blocking `openDiff`.
- (c) Decide whether `file_scan_exclusions` paths such as `.git/**` are refused. Decided (owner, 2026-12-06): private for all tools; done (`4a34ab4f0f`).
- (d) Hardlinks (nlink > 1) on write.

Status 2026-12-06: 06.6a `getDiagnostics` (`1a673270bb`, fix `691eb1c4be`) and 06.6b `openFile` (`ca1a55f05e`, fix `9f1fe87977`) are DONE; shapes, caps, errors and known gaps in plan 06 §06.6. 06.7 plan is being written.

### Security steps (every one is a test row or a review item)
S1. Bind address is the literal `127.0.0.1`, never a setting, never `0.0.0.0`/`localhost` resolution.
S2. Token: 16 bytes from `rand::rng()` (ChaCha CSPRNG seeded from the OS), hex-encoded (32 chars), new on every server start and on Regenerate. Compared in constant time (`ct_eq`). Never written to logs, the call log or error messages; masked in the UI unless revealed.
S3. HTTP request gate, in this order, before reading the body: method `POST` and path exactly `/mcp` (else 404/405); `Host` header equals `127.0.0.1:<port>` or `localhost:<port>` (DNS-rebinding defence, else 403); any `Origin` header present ⇒ 403 (browsers send it, CLI agents do not); `Authorization` equals `Bearer <token>` by `ct_eq` (else 401); `Content-Length` ≤ 1 MiB and body read through `.take(1 MiB + 1)` (over ⇒ 413). Parse errors answer JSON-RPC `-32700` without echoing the body.
S4. WebSocket handshake callback rejects (401) unless `x-claude-code-ide-authorization` (name matched case-insensitively) equals the token by `ct_eq`; rejects any `Origin` header (403); rejects a missing `Host` or one other than `127.0.0.1:<port>` / `localhost:<port>` (403); `WebSocketConfig.max_message_size = Some(1 << 20)` and `max_frame_size = Some(1 << 20)`. Check order as built (06.2): Host, then Origin, then token.
S5. Lockfile: directory `$CLAUDE_CONFIG_DIR/ide` when that env var is set and non-empty, else `~/.claude/ide` (official Claude Code doc), created with mode 0700 when missing; refuse to write if `symlink_metadata` says the directory or the target is a symlink; write to `<port>.lock.<16 hex>.tmp` opened with `create_new(true)` and mode 0600, then rename to `<port>.lock`; delete exactly our file on stop (before closing the listener), on drop and in `cx.on_app_quit` (pattern `lsp_store.rs:5003`); on start sweep `*.lock` with `ideName == "Zenith"` and a dead `pid` (ESRCH), never other IDEs' files. Content: `{"pid","workspaceFolders","ideName":"Zenith","transport":"ws","authToken"}`.
S6. Every path argument: reject if it contains a `..` component; resolve with `Project::find_project_path` in a visible worktree; then `paths_guard::check` (built in 06.3b, `crates/zenith_ide_server/src/paths_guard.rs`): canonicalise the path, "path is outside the project" when it leaves the visible worktrees (symlink escape, CWE-59), "path is private" when it or its target is private; for a single-file worktree root it tests the file name and every parent directory. Precedence private > outside > multi-file > too large. Applies to reads that return text and to `open_diff`. Selections and open-editor lists use the same filter: check the buffer holding the newest selection; multi-buffer, untitled or outside ⇒ nothing sent and `getCurrentSelection` errors.
S7. `open_diff` never writes unless the user clicks Accept in Zenith. Accept applies the new text as one buffer transaction (undoable) and saves. Closing the tab, Reject, client disconnect or server stop ⇒ rejected. A diff belongs to the connection that opened it.
S8. Consent prompt before the first tool call of a client (Decision 7). Denied clients get JSON-RPC error `-32001 "Denied by the user"` for every call. Consent is `Pending` from WebSocket accept; `selection_changed` goes only to `AllowedOnce`/`AllowedAlways` clients.
S9. Call log records time, client, tool, the path argument (project-relative), duration and outcome. Never file contents, never the token.
S10. Disconnect button closes that client's WS connection, or for HTTP clients revokes "Allow until Zenith closes" so the next call prompts again.
S11. Tools that would run code (`run_task`, terminal) are absent in v1 (Q4). When added later they must check `TrustedWorktrees::can_trust` (pattern `workspace/src/tasks.rs:245-252`) and only run labels from the task inventory.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / setting | Size |
|---|---|---|---|
| Page container | `v_flex().id("zenith-ide-server").track_focus(..).key_context("IdeServerView").max_w(px(980.)).p(px(24.))` | `c.background` | |
| Title + tag | `Label::new("IDE server").size(LabelSize::Custom(T::FS_TITLE)).weight(SEMIBOLD)`; `Badge::new(format!("Listening on 127.0.0.1:{port}"), Tone::Ok)` | `c.text`, Tone::Ok | 16 px, tag 18 px |
| Setting row | `h_flex().py(px(12.)).border_b_1().border_color(c.border_variant)` + `v_flex` label/description + control | `c.text`, `c.text_muted` | |
| Switches | `ui::Switch::new(id, state).color(SwitchColor::Custom(T::rgb(T::PRIMARY))).tab_index(0).on_click(..)` | `T::PRIMARY` | upstream |
| Address field | read-only `h_flex` styled like a field: `bg(T::rgb(T::BG_FIELD))`, border `c.border_variant`, radius `T::R_CTL`, `IconName::Lock` (`icons.rs:190`) | | h `T::H_INPUT` 26 |
| Port field | `zenith_ui::TextField` (entity) with numeric validation on blur | | 26 px |
| Token field | read-only field showing 16 bullets, `IconButton` eye (`IconName::Eye`/`EyeOff`) and copy (`IconName::Copy`), `ZButton::secondary("regenerate", "Regenerate").icon(IconName::RotateCw)` | | 26 px |
| Agents table | `v_flex` rows `h_flex().h(px(44.))` with `.focus_ring(T::R_CTL, cx)` on the focusable row | header `c.text_muted` caps 11 px | 44 px |
| Status tags | `Badge::new("Connected", Tone::Ok)`, `Badge::new("Not connected", Tone::Neutral)`, `Badge::new("Waiting for approval", Tone::Warn)` | | 18 px |
| Tools offered | `Pill::new(id, name).icon(IconName::Check)`; off tool: `Pill` with `IconName::Close`, `c.text_disabled` | | `T::H_PILL` 20 |
| Error card | `ZBanner::new(Tone::Error, "The IDE server is stopped. Agents cannot connect.").title("Port 52814 is already in use").action(ZButton::primary(..,"Use another port")).action(ZButton::secondary(..,"Retry"))` | `s.error_background`, `s.error` | |
| Disconnected warning | `ZBanner::new(Tone::Warn, ..).title("Gemini CLI disconnected")` | `s.warning_background` | |
| Empty agents | `EmptyState::new(IconName::ZenithBot, "No agents connected yet").description(..)` + mono command block (`bg(c.editor_background)`, `.font_buffer(cx)` from `crates/ui/src/styles/typography.rs:13`) + `ZButton::secondary("copy-command","Copy command").icon(IconName::Copy)` | | |
| Call log | `uniform_list` rows 24 px mono 12 px: time, 8 px `StatusDot` per client colour, `tool(arg)`, duration or "awaiting you" `Color::Warning` | `c.text_muted` | 24 px |
| Prompt | `AlertDialog::new("zenith-ide-consent", Tone::Info, "<Agent> wants to connect", &focus).wide()` in a `ModalView` (not `DialogFrame`; plan 06 §0.4 06.5); footer `ZButton::secondary("allow-once","Allow until Zenith closes")` (was "Allow once"; initial focus is on Deny, tab order Allow 1, Always 2, Deny 3; 706bad1627), `ZButton::primary("allow-always","Always allow for this project")`, `ZButton::ghost("deny","Deny").key_hint("Esc")` | | `W_DIALOG` 560 |
| Status bar item | `ButtonLike` + `Icon::new(IconName::BoltOutlined)` + `Label::new(text).size(LabelSize::Small)`; colours `Color::Muted` / `Color::Warning` / `Color::Error` | | `H_STATUS` 26 |

Icons verified in `crates/icons/src/icons.rs`: `BoltOutlined` `:55`, `Eye` `:122`, `EyeOff` `:123`, `RotateCw` `:228`, `ZenithBot` `:305`. There is no shield or plug icon: use `IconName::Lock` (`:190`) for the address field and `IconName::ZenithBot` for the empty state. Do not add icons in this plan.

## 5. Build chunks

Common to every chunk: branch `ui/54-ide-server` from `develop`; gates
`export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target`
`df -h ~` (stop if < 30 GiB free)
`cargo check -p zenith` ; `cargo nextest run -p zenith_ide_server` ; `cargo clippy -p zenith_ide_server --tests -- -D warnings`.
A test that hangs is a failure (fork rule).

### Chunk 54.1 — Crate, settings, token, lockfile (S)

- Goal: an empty crate wired into the app, its settings, and the two security primitives.
- Files: NEW `crates/zenith_ide_server/Cargo.toml`, `src/zenith_ide_server.rs`, `src/token.rs`, `src/lockfile.rs`; EDIT root `Cargo.toml` (2 lines, §6), `crates/zenith/Cargo.toml` (feature + optional dep), `crates/zenith/src/zenith.rs` (init + `linked` match arm), `crates/settings_content/src/zenith.rs`.
- Steps:
  1. `script/new-crate zenith_ide_server` (GPL-3.0-or-later, `[lib] path = "src/zenith_ide_server.rs"`). Dependencies: `anyhow`, `async-tungstenite`, `collections`, `context_server`, `db`, `fs`, `futures`, `gpui`, `hex`, `language`, `log`, `paths`, `project`, `rand`, `serde`, `serde_json`, `settings`, `smol`, `tiny_http`, `ui`, `util`, `workspace`, `zenith_ui`, `git_ui_core`, `buffer_diff`, `editor`, `notifications` (all `.workspace = true`). Dev: `gpui`/`project`/`settings`/`workspace`/`editor` with `features = ["test-support"]`, `serde_json`, `tempfile`.
  2. Root `Cargo.toml`: after the line `    "crates/zenith_agent_review",` add `    "crates/zenith_ide_server",`; after `zenith_agent_review = { path = "crates/zenith_agent_review" }` add `zenith_ide_server = { path = "crates/zenith_ide_server" }`.
  3. `crates/zenith/Cargo.toml`: add `"ide_server"` to `default`, `ide_server = ["dep:zenith_ide_server"]`, `zenith_ide_server = { workspace = true, optional = true }`. `crates/zenith/src/zenith.rs`: after `zenith_agent_review::init(cx);` block add `#[cfg(feature = "ide_server")] zenith_ide_server::init(cx);`; in `fn linked` add `"zenith_ide_server" => cfg!(feature = "ide_server"),`.
  4. `settings_content/src/zenith.rs`: in `ZenithSettingsContent` after `pub agent_review: …` add
     ```rust
     /// Settings for the IDE server that external agents connect to.
     pub ide_server: Option<ZenithIdeServerSettingsContent>,
     ```
     and, after `ZenithAgentReviewSettingsContent`:
     ```rust
     /// Settings for the IDE server (MCP) that external agents connect to.
     #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
     pub struct ZenithIdeServerSettingsContent {
         /// Whether this window serves agents on 127.0.0.1. Default: true (was false until 2026-12-09)
         pub enabled: Option<bool>,
         /// HTTP port for MCP clients; 0 picks a free port each start. Default: 0
         pub port: Option<u16>,
         /// Whether to write a Claude Code lockfile in ~/.claude/ide. Default: true
         pub claude_code_lockfile: Option<bool>,
     }
     ```
     (No `allow_run_tools` until Q4 is decided.) This rebuilds `settings_content` dependants: run the gate's `cargo check -p zenith` only.
  5. `zenith_ide_server.rs`: `IdeServerSettings { enabled: bool, port: u16, claude_code_lockfile: bool }` with `#[derive(Clone, Copy, Debug, PartialEq, Eq, RegisterSetting)]` and `impl Settings` copying `zenith_agent_review.rs:36-53` (defaults true, 0, true; `enabled` was false until 2026-12-09). `pub fn init(cx: &mut App) { IdeServerSettings::register(cx); }`.
  6. `token.rs`:
     ```rust
     /// 32 lowercase hex chars from a CSPRNG.
     pub fn new_token() -> String { use rand::Rng as _; hex::encode(rand::rng().random::<[u8; 16]>()) }
     /// Constant-time equality for secrets of any length.
     pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
         if a.len() != b.len() { return false; }
         a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
     }
     ```
  7. `lockfile.rs`:
     ```rust
     #[derive(serde::Serialize)]
     #[serde(rename_all = "camelCase")]
     pub struct LockContent<'a> { pub pid: u32, pub workspace_folders: Vec<String>, pub ide_name: &'a str, pub transport: &'a str, pub auth_token: &'a str }
     /// Writes `<dir>/<port>.lock` (0600) through a create_new temp file and a rename.
     /// Refuses symlinked dir or target. Creates `dir` with 0700 when missing.
     pub fn write_lockfile(dir: &Path, port: u16, content: &LockContent) -> anyhow::Result<PathBuf>
     /// Removes the file only if it is a regular file (not a symlink).
     pub fn remove_lockfile(path: &Path)
     pub fn claude_ide_dir() -> PathBuf { ide_dir_from(std::env::var_os("CLAUDE_CONFIG_DIR").as_deref(), util::paths::home_dir()) }
     /// `$CLAUDE_CONFIG_DIR/ide` when set and non-empty, else `<home>/.claude/ide`. Pure for tests.
     pub fn ide_dir_from(config_dir: Option<&OsStr>, home: &Path) -> PathBuf
     ```
     (`util/src/paths.rs:27 pub fn home_dir() -> &'static PathBuf`.) Use `std::fs::DirBuilder::new().mode(0o700)` and `std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600)` via `std::os::unix::fs::{DirBuilderExt, OpenOptionsExt}` under `#[cfg(unix)]`; on non-unix, plain create (Zenith ships macOS; keep it compiling).
- Tests (`src/tests.rs`, `#[cfg(test)] mod tests;`):
  - `token_is_32_lower_hex_and_unique`: two tokens differ, both `len() == 32`, all chars in `0-9a-f`.
  - `ct_eq_cases`: `ct_eq(b"abc", b"abc")`, `!ct_eq(b"abc", b"abd")`, `!ct_eq(b"abc", b"abcd")`, `ct_eq(b"", b"")`.
  - `lockfile_is_0600_and_named_by_port` (unix): tempdir; `write_lockfile(dir.join("ide"), 51724, ..)`; file `51724.lock` exists, `metadata.permissions().mode() & 0o777 == 0o600`, dir mode `0o700`, JSON has keys `pid`, `workspaceFolders`, `ideName == "Zenith"`, `transport == "ws"`, `authToken`.
  - `lockfile_refuses_symlinked_dir` (unix): `dir/ide` is a symlink to another tempdir ⇒ `Err`, nothing written in the target.
  - `remove_lockfile_ignores_symlink` (unix): a symlink named `1.lock` pointing at a real file ⇒ after `remove_lockfile`, the real file still exists.
  - `settings_defaults`: with `let store = SettingsStore::test(cx); cx.set_global(store);` (errata 1) and `init(cx)`, `IdeServerSettings::get_global(cx) == IdeServerSettings { enabled: true, port: 0, claude_code_lockfile: true }` (changed 2026-12-09; was `enabled: false``.
- Commit: `feat(zenith_ide_server): crate, settings, token and lockfile`
- Reviewers: `code-reviewer`, `security-engineer`.

### Chunk 54.2 — JSON-RPC core and read tools (S)

- Goal: transport-free request handling with `initialize`, `tools/list`, `tools/call` and the read tools.
- Files: NEW `src/rpc.rs`, `src/tools.rs`, `src/paths_guard.rs`; EDIT `zenith_ide_server.rs`, `tests.rs`.
- Steps:
  1. `paths_guard.rs`:
     ```rust
     /// Resolves an agent-supplied path to a project path inside a visible worktree, or why not.
     pub async fn resolve(project: &Entity<Project>, raw: &str, cx: &mut AsyncApp) -> Result<ProjectPath, PathError>
     #[derive(Debug, PartialEq, Eq)] pub enum PathError { ParentDir, OutsideProject, Private }
     ```
     As built (06.3b-c, plan 06 wins): `resolve`, `resolve_target` (canonical path relative to its worktree) and `check` (canonical absolute path) in `paths_guard.rs`; the signature above is the original sketch.
     Order: `Path::new(raw).components().any(|c| matches!(c, Component::ParentDir))` ⇒ `ParentDir`; `project.find_project_path(raw, cx)` (`project.rs:5573`) else `OutsideProject`; `fs.canonicalize(abs)` must start with `fs.canonicalize(worktree.abs_path())` else `OutsideProject` (`Fs::canonicalize` is async, so `resolve` is async with `AsyncApp`; `raw` must be an absolute path; the textual `starts_with` check is removed (review M1); exact signature to confirm when built in 06.3b); `worktree.read(cx).is_path_private(..)` (`worktree.rs:1332`) on the link's `pp.path` AND on the canonical target's project-relative path ⇒ `Private`. Error text for clients: "path is outside the project", "path is private", "path must not contain ..".
  2. `rpc.rs`: types `RpcRequest { jsonrpc: String, id: Option<serde_json::Value>, method: String, params: Option<serde_json::Value> }`; `fn response_ok(id, result) -> serde_json::Value`, `fn response_err(id, code: i64, message: &str) -> serde_json::Value`. `pub async fn handle(ctx: &ToolCtx, client: &ClientId, req: RpcRequest, cx: &mut AsyncApp) -> Option<serde_json::Value>`: `initialize` ⇒ `{"protocolVersion": "2025-03-26" (as built in 06.2: always this value, never an echo), "capabilities": {"tools": {}}, "serverInfo": {"name": "zenith", "version": env!("CARGO_PKG_VERSION")}}`; `notifications/*` ⇒ `None`; `ping` ⇒ `{}`; `tools/list` ⇒ `context_server::types::ListToolsResponse { tools, next_cursor: None, meta: None }` serialized; `tools/call` ⇒ dispatch by `params.name` to `tools::call`, wrapping into `context_server::types::CallToolResponse { content: vec![ToolResponseContent::Text { text }], is_error: Some(false|true), meta: None, structured_content }` (`types.rs`; the same struct is built in `listener.rs:283-300`). Unknown method ⇒ `-32601`.
  3. `tools.rs`: `pub struct ToolCtx { pub workspace: WeakEntity<Workspace>, pub project: WeakEntity<Project> }`; `pub fn list() -> Vec<context_server::types::Tool>` with name, description and `input_schema` JSON for each v1 tool (write the schemas as `serde_json::json!` literals); `pub async fn call(ctx, name, args, cx) -> anyhow::Result<serde_json::Value>`:
     - `get_active_editor` ⇒ `{path, language, selections: [{start:{line,character}, end:{..}}], selectedText}` from `workspace.active_item_as::<Editor>(cx)` (`workspace.rs:4530`), selection via the pattern in `git_ui/src/text_diff_view.rs:52-60` (`editor.selections.newest_anchor()`, `multibuffer_snapshot.anchor_range_to_buffer_anchor_range`). Lines 0-based. S6 is checked on the buffer holding the newest selection; selection across more than one buffer, a buffer with no file, a file outside the visible worktrees, or a private file ⇒ error (no path, no text) and no `selection_changed` (plan 06 §0.3 M2 wins over the old "path only" rule).
     - `get_open_files` ⇒ list of `{path, isActive, isDirty, language}` from every pane's items that are editors with a project path that passes the S6 filter (`Workspace::items()` at `workspace.rs:4500` has no worktree filter; we filter ourselves, visible-worktree pattern at `workspace.rs:4551` in `most_recent_active_path`; hidden, outside and private files omitted).
     - `get_diagnostics(path?)` ⇒ with path: resolve, `project.open_buffer` (`:3362`), `snapshot.diagnostics_in_range::<_, Point>(0..len, false)` (`buffer.rs:5285`) ⇒ `[{message, severity: "error"|"warning"|"info"|"hint", range, source}]`; without path: `project.diagnostic_summaries(false, cx)` (`:5522`) ⇒ `[{path, errors, warnings}]`.
     - `get_workspace_folders` ⇒ visible worktrees' `{name, path}`.
- Tests (FakeFs project `/dir` with `a.php`, `.env`, opened in a test workspace):
  - `resolve_rejects_parent_dir`: `"/dir/../etc/passwd"` ⇒ `Err(ParentDir)`.
  - `resolve_rejects_outside`: `"/etc/passwd"` ⇒ `Err(OutsideProject)`.
  - `resolve_rejects_private`: `"/dir/.env"` ⇒ `Err(Private)` (default `private_files` includes `**/.env*`; if the test settings differ, set `project.worktree.private_files` in the test settings to `["**/.env*"]`).
  - `resolve_rejects_symlink_escape`: `/dir/notes.md -> /etc/hosts` ⇒ `Err(OutsideProject)`.
  - `resolve_rejects_symlink_to_private`: `/dir/config.txt -> /dir/.env` ⇒ `Err(Private)`.
  - `notify_multibuffer_private_excerpt`: selection across excerpts of `/dir/a.php` and `/dir/.env` ⇒ 0 notifications + `{"success":false,"message":"path is private"}` (plan 06 06.3).
  - `notify_untitled`: selection in an untitled buffer ⇒ 0 notifications + `{"success":false,"message":"path is outside the project"}` (plan 06 06.3).
  - `open_editors_skips_outside`: `/other/x.txt` open ⇒ not in `tabs`.
  - `initialize_echoes_supported_version` (built as `rpc_initialize`): `"2025-03-26"` and `"1999-01-01"` both ⇒ `protocolVersion == "2025-03-26"`, `serverInfo.name == "zenith"`.
  - `tools_list_names`: names equal `["get_active_editor","get_open_files","get_diagnostics","open_file","open_diff","find_definition","find_references","workspace_symbols","get_workspace_folders"]` (sorted compare).
  - `unknown_method_is_32601`, `unknown_tool_is_error_result` (`isError: true`, text "unknown tool: nope").
  - `get_open_files_lists_the_open_editor`: open `a.php` ⇒ one entry `path == "a.php"` (project-relative).
- Commit: `feat(zenith_ide_server): JSON-RPC core and read tools`
- Reviewers: `code-reviewer`, `security-engineer` (path guard).

### Chunk 54.3 — HTTP transport with the request gate (S)

- Goal: `POST /mcp` on 127.0.0.1 with S3.
- Files: NEW `src/http.rs`; EDIT `tests.rs`.
- Steps:
  1. Pure gate, unit-testable without sockets:
     ```rust
     pub struct HttpHead<'a> { pub method: &'a str, pub path: &'a str, pub host: Option<&'a str>, pub origin: Option<&'a str>, pub authorization: Option<&'a str>, pub content_length: Option<u64> }
     #[derive(Debug, PartialEq, Eq)] pub enum Gate { Ok, NotFound, MethodNotAllowed, Forbidden, Unauthorized, TooLarge }
     pub const MAX_BODY: u64 = 1 << 20;
     pub fn check(head: &HttpHead, port: u16, token: &str) -> Gate
     ```
     Order exactly as S3. `path` is compared without the query string. `Host` matches `127.0.0.1:{port}` or `localhost:{port}` case-insensitively.
  2. `pub struct HttpServer { server: Arc<tiny_http::Server>, port: u16, _thread: std::thread::JoinHandle<()> }` with `pub fn start(port: u16, token: String, tx: futures::channel::mpsc::UnboundedSender<HttpCall>) -> anyhow::Result<Self>`: `tiny_http::Server::http(format!("127.0.0.1:{port}"))` (map `AddrInUse` to a typed `StartError::PortInUse(port)`), read the bound port via `server_addr().to_ip()` (pattern `oauth_callback_server.rs:247-252`). Thread loop: `server.recv()`; build `HttpHead` from `request.method()`, `request.url()`, `request.headers()` (`Header::field.equiv("Host")`); `check`; on non-Ok respond with the status (404/405/403/401/413) and an empty body; on Ok read the body with `request.as_reader().take(MAX_BODY + 1)`, if longer ⇒ 413; send `HttpCall { body: Vec<u8>, request }` over `tx`. `Drop` calls `server.unblock()`.
  3. The main-thread side (wired in 54.4) parses the body, calls `rpc::handle`, and answers on the background executor with `request.respond(Response::from_string(json).with_header("Content-Type: application/json"))`; notifications ⇒ 202 empty.
- Tests:
  - `gate_order` table: wrong path ⇒ `NotFound`; GET ⇒ `MethodNotAllowed`; host `evil.com:1234` ⇒ `Forbidden`; `Origin: http://evil.com` ⇒ `Forbidden`; missing auth ⇒ `Unauthorized`; `Bearer wrong` ⇒ `Unauthorized`; `content_length = Some(MAX_BODY + 1)` ⇒ `TooLarge`; all good ⇒ `Ok`; `localhost:<port>` ⇒ `Ok`.
  - `http_end_to_end_rejects_then_accepts` (real loopback socket, `#[test]` with `smol::block_on`, no gpui): start on port 0, send raw HTTP with `std::net::TcpStream` without auth ⇒ status line `HTTP/1.1 401`; with auth ⇒ a `HttpCall` arrives on the channel with the exact body bytes. Bound with a 5 s timeout so a hang fails.
  - `port_in_use_is_reported`: bind a `std::net::TcpListener` on 127.0.0.1:0, start `HttpServer` on that port ⇒ `Err(StartError::PortInUse(p))`.
- Commit: `feat(zenith_ide_server): MCP over HTTP on 127.0.0.1 with token, host and origin checks`
- Reviewers: `code-reviewer`, `security-engineer`, `performance-engineer` (thread + channel, no main-thread blocking).

### Chunk 54.4 — Server lifecycle, clients, call log, status bar item

- Goal: per-window `IdeServer` entity that starts/stops with the setting; status bar text.
- Files: NEW `src/server.rs`, `src/status.rs`; EDIT `zenith_ide_server.rs`, `tests.rs`.
- Steps:
  1. `server.rs`:
     ```rust
     pub enum ServerState { Off, Listening { http_port: u16, ws_port: Option<u16> }, Error(SharedString) }
     pub struct ClientInfo { pub id: ClientId, pub name: SharedString, pub transport: Transport, pub consent: Consent, pub last_call: Option<(SharedString, Instant)>, pub calls: u32, pub connected: bool }
     pub struct CallLogEntry { pub at: chrono::DateTime<chrono::Local>, pub client: SharedString, pub tool: SharedString, pub arg: Option<SharedString>, pub outcome: CallOutcome }
     pub enum CallOutcome { Ok(Duration), Error(SharedString), Waiting }
     pub struct IdeServer { state: ServerState, token: String, clients: Vec<ClientInfo>, log: VecDeque<CallLogEntry>, http: Option<HttpServer>, ws: Option<WsServer>, lockfile: Option<PathBuf>, ctx: ToolCtx, _tasks: Vec<Task<()>>, _settings: Subscription }
     pub enum IdeServerEvent { Changed }
     ```
     Log cap 200 (`pop_back` beyond). `fn sync_to_settings(&mut self, cx)` reads `IdeServerSettings`: enabled and not running ⇒ `start`; disabled ⇒ `stop`; port changed ⇒ restart. Subscribe with `cx.observe_global::<SettingsStore>(..)`.
     `start`: new token; `HttpServer::start(settings.port, token.clone(), tx)`; on `PortInUse(p)` ⇒ `state = Error(format!("Port {p} is already in use"))`; In 06.2 there is no main-thread loop: RPC runs in the per-connection task and the channel arrives in 06.3. Spawn the foreground loop `cx.spawn(async move |this, cx| while let Some(call) = rx.next().await { … })` that parses, checks consent (54.5), runs `rpc::handle`, logs, and responds via `cx.background_spawn`. Store the task in `_tasks` (dropping it stops the loop).
     `stop`: `remove_lockfile` first, then drop `http`, `ws`; state `Off`; clients `connected = false`. Also remove the lock file in `cx.on_app_quit` (pattern `lsp_store.rs:5003`); `start` sweeps stale Zenith locks (S5).
     `pub fn regenerate_token(&mut self, cx)` ⇒ `stop` + `start` (new token, lockfile rewritten).
     Per-window ownership: `cx.observe_new(|workspace: &mut Workspace, window, cx| { if window.is_none() || !workspace.project().read(cx).is_local() { return } let server = cx.new(|cx| IdeServer::new(workspace, cx)); /* store in IdeServers */ })`. Workspace has no generic slot: keep `IdeServers(HashMap<EntityId /*workspace*/, Entity<IdeServer>>)` as a `Global`, inserted here and removed on workspace release (`cx.on_release` of the workspace entity). Local check: `project.read(cx).is_local()` (`project/src/project.rs:3155`).
  2. `status.rs`: `IdeStatus` item added with `status_bar.add_left_item` (copy `zenith_agent_review/src/status.rs:26-34`), text by `pub fn status_text(state: &ServerState, clients: &[ClientInfo]) -> Option<(String, Color)>`: Off ⇒ `None` (hidden; Decision 1); Listening, no connected ⇒ `("Agents: ready", Muted)` (port in the tooltip); any client `consent == Pending` ⇒ `("Agents: approve {name}", Warning)`; connected ⇒ `("Agents: {n} connected", Muted)`; Error ⇒ `("Agents: server error", Error)`. Click ⇒ `OpenSettings`.
  3. Actions: `actions!(zenith_ide_server, [OpenSettings, RegenerateToken, CopyMcpCommand])` (OpenSettings view in 54.7).
- Tests:
  - `status_text_cases`: the five literal strings above for constructed states.
  - `server_starts_and_stops_with_setting` (`#[gpui::test]`, real loopback socket): enable via `SettingsStore::update_user_settings`, `run_until_parked` ⇒ state `Listening` with a port > 0; disable ⇒ `Off`, and a `TcpStream::connect` to that port fails.
  - `log_is_capped_at_200`: push 205 ⇒ len 200, newest first.
  - `lifecycle_app_quit_removes_lockfile`: server on, app quit ⇒ lock file gone.
  - `stale_zenith_lock_swept`: before start, a lock with `ideName "Zenith"` and `pid 2147483647` plus a VS Code lock ⇒ after start the Zenith lock is gone, the VS Code lock is kept.
- Commit: `feat(zenith_ide_server): per-window server lifecycle, call log and status item`
- Reviewers: `code-reviewer`, `security-engineer`, `performance-engineer`.

### Chunk 54.5 — Consent prompt (S)

- Goal: board strip 1.
- Files: NEW `src/consent.rs`; EDIT `server.rs`, `tests.rs`.
- Steps:
  1. `pub enum Consent { Pending, AllowedOnce, AllowedAlways, Denied }`. Key for "always": namespace `"zenith_ide_server_consent"`, key = all sorted visible root paths joined by `\u{0}`, then `\u{0}`, then the client name (not one root; no roots ⇒ session only), value `"allow"`, through `KeyValueStore::global(cx).scoped(NS)` and `db::write_and_log` (copy `zenith_inspections/src/new_since_branch.rs:42-72`).
  2. Consent starts `Pending` at WebSocket accept (a `tools/call` before `initialize` is held too); `selection_changed` is sent only to `AllowedOnce`/`AllowedAlways` clients. On a client's `initialize`: stored "allow" ⇒ `AllowedAlways`; else `Pending`, show the modal in the server's window, and hold every `tools/call` from that client (respond after the decision; `tools/list` and `initialize` answer at once). Denied ⇒ `-32001 "Denied by the user"`.
  3. `ConsentModal` (`ModalView`, `fade_out_background` true) rendering `AlertDialog::new("zenith-ide-consent", Tone::Info, format!("{name} wants to connect"), &focus).wide()` (not `DialogFrame`) with: project line "Project {project name}"; caps header "IT WILL BE ABLE TO" and two ✓ rows; "IT WILL NOT BE ABLE TO" and one ✗ row "Run tasks or terminal commands"; footer `Allow until Zenith closes` (secondary, tab 1; was "Allow once"), `Always allow for this project` (primary, tab 2), `Deny` (ghost, Esc key cap, tab 3, initial focus; label and focus changed 2026-12-09, 706bad1627). A 500 ms input guard after opening ignores Allow answers but never Deny/Esc. Enter activates the focused button, so a stray Enter denies. `menu::Cancel` (Esc) ⇒ Deny. Tab cycling is built into `AlertDialog` (errata 4 is obsolete).
  4. One modal at a time: queue further pending clients; show the next after a decision.
- Tests:
  - `consent_key_format`: `key("/p", "claude-code") == "/p\u{0}claude-code"`.
  - `pending_client_calls_wait_and_deny_errors`: fake client `initialize` then `tools/call getOpenEditors`; assert no response yet; resolve Deny ⇒ response is error `-32001`.
  - `always_allow_is_remembered`: resolve AllowedAlways; restart server; new `initialize` with the same name ⇒ `AllowedAlways` without a modal (assert no `ConsentModal` in `workspace.active_modal::<ConsentModal>(cx)`).
  - `esc_denies` (`VisualTestContext`): open the modal, `simulate_keystrokes("escape")` ⇒ client `Denied`.
  - `denied_client_gets_no_selection`: client A Denied, client B AllowedOnce, select in `a.php` ⇒ A gets 0 `selection_changed`, B gets 1.
  - `tools_call_before_initialize_is_held`: WebSocket accepted, `tools/call` before `initialize` ⇒ no reply while `Pending`; Deny ⇒ `-32001`.
- Commit: `feat(zenith_ide_server): first-connection consent prompt`
- Reviewers: `code-reviewer`, `security-engineer`, `accessibility-engineer`.

### Chunk 54.6 — Navigation tools

- Goal: `open_file`, `find_definition`, `find_references`, `workspace_symbols`.
- Files: EDIT `tools.rs`, `tests.rs`.
- Steps:
  - `open_file(path, line?, column?)`: `resolve`; `workspace.open_path(pp, None, true, window, cx)` (`workspace.rs:5268`) inside `workspace.update_in`; then `editor.change_selections(SelectionEffects::default(), window, cx, |s| s.select_ranges([p..p]))` (`editor/src/selection.rs:50`) with `p = Point::new(line, column)`; return `"ok"`.
  - `find_definition(path, line, column)` / `find_references(..)`: `project.open_buffer`, then `project.definitions(&buffer, PointUtf16::new(line, column), cx)` (`:4482`, returns `Option<Vec<LocationLink>>`) or `project.references(..)` (`:4567`); map each target to `{path (project-relative), line, column}`; drop locations outside visible worktrees or private (run `resolve` on the absolute path).
  - `workspace_symbols(query)`: `project.symbols(&query, cx)` (`:4663`), first 100, `{name, kind, path, line}`, private paths dropped.
- Tests: with a fake language server (`FakeLspAdapter` as in existing upstream project tests; copy the setup from `crates/project/src/project_tests.rs` `test_definition`), `find_definition` returns the literal location; `open_file` on `a.php:3` makes `a.php` the active editor with the cursor on row 3; `workspace_symbols` drops a symbol in `.env`.
- Commit: `feat(zenith_ide_server): open file and LSP navigation tools`

### Chunk 54.7 — `open_diff` with approval (S)

- Goal: plan 06 milestone 3.
- Files: NEW `src/diff_item.rs`; EDIT `tools.rs`, `tests.rs`.
- Steps:
  1. `IdeDiffItem` (`Item`, copy the Item skeleton from `zenith_local_history/src/history_view.rs:800-840`): holds `Entity<FileDiffView>`, the target buffer, the proposed text, `client: ClientId`, and `reply: Option<oneshot::Sender<DiffOutcome>>`. Tab text `"Proposed: {file name}"`, icon `IconName::ZenithBot`. Toolbar row above the diff: "{client} proposes changes to {path}", `ZButton::primary("ide-diff-accept","Accept").key_hint(..)`, `ZButton::secondary("ide-diff-reject","Reject")`.
  2. Tool: `resolve(path)` (S6). Open the real buffer; `let new = cx.new(|cx| Buffer::local(new_content, cx))` with the same language (pattern `history_view.rs:291-296`); `build_buffer_diff(&old, &new, cx)` (`file_diff_view.rs:223`) where old = the real buffer's current text copied into a local buffer; `FileDiffView::new(old_local, new, diff, project, workspace, window, cx)` (`:105`); add the item with `workspace.add_item_to_active_pane(Box::new(item), None, true, window, cx)`. Log `Waiting`. Await the oneshot.
  3. Accept: `buffer.update(cx, |b, cx| b.set_text(new_text, cx))` inside one transaction (`start_transaction`/`end_transaction` around it), then `project.save_buffer(buffer, cx)`; reply `Accepted { text }`; close the item. Reject or item dropped (`impl Drop` sends `Rejected` if `reply` is still `Some`) ⇒ `Rejected`. Client disconnect or server stop ⇒ close its diff items (they reject).
  4. Result: generic MCP ⇒ `{"accepted": bool, "content": text?}`; Claude Code adapter (54.8) ⇒ text `FILE_SAVED` or `DIFF_REJECTED`.
- Tests: `open_diff_reject_leaves_file`: call, find the item, click Reject (dispatch its handler) ⇒ result `accepted: false`, FakeFs file unchanged; `open_diff_accept_writes_and_is_undoable`: Accept ⇒ file text equals proposed; `editor::Undo` on the buffer restores the old text; `open_diff_closing_tab_rejects`; `open_diff_refuses_private`: `.env` ⇒ error "path is private", no item opened.
- Commit: `feat(zenith_ide_server): open_diff with accept and reject in Zenith`
- Reviewers: `code-reviewer`, `security-engineer`, `accessibility-engineer`.

### Chunk 54.8 — Claude Code adapter: WebSocket + lockfile (S)

- Goal: `/ide` in Claude Code finds and uses this window.
- Files: NEW `src/ws.rs`, `src/claude_code.rs`; EDIT `server.rs`, `tests.rs`.
- Steps:
  1. `ws.rs`: `smol::net::TcpListener::bind("127.0.0.1:0")` (S1); accept loop on the background executor that spawns one task per connection (a stalled handshake must not block it; handshake timeout 5 s); per connection `async_tungstenite::accept_hdr_async_with_config(stream, callback, Some(config))` (`async-tungstenite-0.33.0/src/lib.rs:206`) where `callback` checks S4 using `tungstenite::handshake::server::{Request, Response, ErrorResponse}` and `config.max_message_size` and `config.max_frame_size = Some(1 << 20)`. Built in 06.2: RPC runs in the per-connection task (pure `rpc::handle`); the main-thread channel arrives in 06.3. `smol::Timer::after` is clippy-banned, use `BackgroundExecutor::timer` for the handshake timeout. Each text frame ⇒ `RpcRequest` ⇒ channel to the main thread (same loop as HTTP, `Transport::ClaudeCode`); replies go back on that connection's sender. Close ⇒ client `connected = false`, its diffs rejected.
  2. Lockfile: when `claude_code_lockfile` is on, after binding write `LockContent { pid: std::process::id(), workspace_folders: <visible worktree abs paths>, ide_name: "Zenith", transport: "ws", auth_token: &token }` with `write_lockfile(claude_ide_dir()?, ws_port, ..)`; remove on stop.
  3. `claude_code.rs`: `pub fn map_tool(name: &str) -> Option<&'static str>` (table in Decision 9) and result adapters: `openDiff` args `{old_file_path, new_file_path, new_file_contents, tab_name}` ⇒ `open_diff(new_file_path, new_file_contents)`, result text `FILE_SAVED`/`DIFF_REJECTED`; `close_tab(tab_name)` ⇒ close the diff with that tab name (reject) and return text `TAB_CLOSED`; `closeAllDiffTabs` ⇒ `CLOSED_{n}_DIFF_TABS`; `getCurrentSelection` ⇒ `{success, text, filePath, selection:{start,end,isEmpty}}`, no editor ⇒ `{success:false, message:"No active editor found"}`; `checkDocumentDirty(filePath)` ⇒ `{success, filePath, isDirty, isUntitled:false}`; `saveDocument(filePath)` ⇒ saves only an already open buffer, `{success, filePath, saved, message:"Document saved successfully"}`.
- Tests: `ws_rejects_bad_token` (real socket: connect with `async_tungstenite::client_async` and a wrong header ⇒ handshake error 401); `ws_rejects_origin`; `ws_tools_list_roundtrip` with the right header; `map_tool` table; `lockfile_written_and_removed_with_server`; `ws_stalled_client_does_not_block` (client A opens TCP and sends nothing; client B with the right header completes its handshake; A is closed after 5 s).
- Commit: `feat(zenith_ide_server): Claude Code IDE adapter over WebSocket with lockfile`
- Reviewers: `code-reviewer`, `security-engineer`.
- Manual check (owner, running app): `claude` in a terminal inside the project, `/ide` lists "Zenith", connect, ask it to read the selection and propose an edit.

### Chunk 54.9 — "IDE Server" Item (board 62 page)

- Goal: 1a and strip 3-6.
- Files: NEW `src/view.rs`; EDIT `zenith_ide_server.rs`, `tests.rs`.
- Steps:
  1. `IdeServerView` Item (tab "IDE Server", icon `IconName::ZenithBot`), opened by `OpenSettings` (registered on the workspace; reuse an existing view if already open: `workspace.active_pane().read(cx).items_of_type::<IdeServerView>().next()`). Holds `Entity<IdeServer>` of its window and observes it.
  2. `pub fn render_page(server: &Entity<IdeServer>, window, cx) -> AnyElement` builds §4 rows so UI-11 can embed it (Q2). Switch clicks write settings with `settings::update_settings_file(<dyn fs::Fs>::global(cx), cx, |content, _| { content.zenith.get_or_insert_default().ide_server.get_or_insert_default().enabled = Some(on) })` (`settings/src/settings_file.rs:269`, pattern `zenith_menus/src/zenith_menus.rs:119`).
  3. Port field: `TextField`; on blur parse `u16` (0..=65535); invalid ⇒ `set_error("Enter 0 or a port from 1024 to 65535")` and do not write; ports 1-1023 refused (privileged).
  4. Token: bullets by default; eye toggles a `revealed: bool` on the view (resets when the view closes); copy writes `cx.write_to_clipboard(ClipboardItem::new_string(token))`; Regenerate ⇒ `server.update(cx, |s, cx| s.regenerate_token(cx))`.
  5. "Copy command": `format!("claude mcp add --transport http zenith http://127.0.0.1:{port}/mcp --header \"Authorization: Bearer {token}\"")` (Decision 10).
  6. Agents table (columns AGENT, CONNECTION, STATUS, PROJECT, LAST TOOL CALL, CALLS; CONNECTION from board 50 via UI-52: `pub fn connection_label(t: Transport) -> &'static str` = `"IDE lockfile · /ide"` for `Transport::ClaudeCode`, `"MCP over HTTP"` for `Transport::Http`), tools pills, call log (`uniform_list`, newest first), error/disconnected banners, empty state, server-off state exactly as §1.
  7. "Allow run_task and terminal tools": a switch rendered `.disabled(true)` with description "Not available yet." (Q4).
- Tests: `connection_label_cases` (both literals); `copy_command_has_token_header` (literal string with port 52814 and token "t"); `port_validation` (`"80"` ⇒ error, `"0"` ⇒ ok, `"52814"` ⇒ ok, `"70000"` ⇒ error); `view_renders_each_state` (Off, Listening, Error) without panic in a `VisualTestContext`; `token_hidden_by_default` (rendered text contains 16 "•" and not the token).
- Commit: `feat(zenith_ide_server): IDE Server settings view`
- Reviewers: `code-reviewer`, `accessibility-engineer`, `security-engineer` (token display/copy).

## 6. Upstream hooks

| File | Anchor line | Inserted line(s) | Why |
|---|---|---|---|
| `Cargo.toml` (root) | `    "crates/zenith_agent_review",` | `    "crates/zenith_ide_server",` | workspace members are explicit |
| `Cargo.toml` (root) | `zenith_agent_review = { path = "crates/zenith_agent_review" }` | `zenith_ide_server = { path = "crates/zenith_ide_server" }` | workspace dependency |

Total 2. `crates/settings_content/src/zenith.rs` and `crates/zenith/**` are fork files. `Cargo.lock` changes automatically.

## 7. Visual acceptance

Running app, `"zenith": { "ide_server": { "enabled": true } }`, next to board 62:
- [ ] Command palette "zenith ide server: open settings" opens the "IDE Server" tab.
- [ ] Title with green "Listening on 127.0.0.1:<port>" tag.
- [ ] Six rows with label, description, control; Listen address shows `127.0.0.1` + "Fixed"; port field `0` "auto"; token 16 bullets with eye, copy, Regenerate; run/terminal switch disabled "Not available yet."
- [ ] Lockfile row says `~/.claude/ide/<ws port>.lock` (board shows one port; Decision 2).
- [ ] `claude` in a Zenith terminal, `/ide`: consent modal "Claude Code wants to connect", focus ring starts on `Deny` (a stray Enter denies), Tab → `Allow until Zenith closes` → `Always allow…` → `Deny`, Esc denies.
- [ ] After Allow: table row "Claude Code · Connected · <project> · <last tool> · <calls>"; status bar "IDE: Claude Code".
- [ ] Ask Claude Code to edit a file: "Proposed: <file>" tab with diff, Accept writes and ⌘Z undoes; Reject leaves the file.
- [ ] Set the port to one in use: red banner "Port N is already in use", status bar "Agents: server error" in red.
- [ ] Turn off: status item disappears; server-off texts shown; port field disabled.
- [ ] No agents: empty text and the copy command includes `--header "Authorization: Bearer …"`.
- [ ] Call log lists each call newest first with ms or "awaiting you".
- [ ] `ls -l ~/.claude/ide` shows `-rw-------`; the file is gone after turning the server off.
- [ ] `curl -i -X POST http://127.0.0.1:<port>/mcp` ⇒ 401; with `-H "Origin: http://x"` and the token ⇒ 403.

## 8. Risks and pitfalls

- Main thread: never call `tiny_http` `recv` or socket reads on the main thread; never `update` an entity from the network thread. All tool work goes through the channel into `cx.spawn`.
- Dropped tasks stop the server silently: keep the loop tasks in `_tasks`; keep `HttpServer` and the WS accept task in fields.
- Re-entrancy: the settings observer may fire while the workspace updates; start/stop in `cx.defer`.
- Holding a `tools/call` while the consent modal is open must not block other clients: hold per client, with a oneshot per pending call.
- `open_diff` from a disconnected client: reject and close its items; never leave an Accept button that writes for a client that is gone.
- Lockfile left behind after a crash: on start, sweep only locks with `ideName == "Zenith"` and a dead pid (S5); never delete other IDEs' files.
- Tests with real sockets must use port 0 and time out (5 s) so CI never hangs (a hang = fail).
- Protocol drift: Claude Code's IDE protocol is undocumented; keep `claude_code.rs` thin (plan 06 risk).
- Do not use the upstream `context_server::listener::McpServer`: it has no auth and listens on a Unix socket in a temp dir.

## 9. Builder prompt (paste-ready)

```
You are a Rust implementer on Zenith, a fork of the Zed editor. This plan is tier T2 (security): it opens a local server for other processes.
Repo: /Users/radiustheme/GithubRepos/zed, branch develop. Create branch ui/54-ide-server from develop.
Follow UI-54-ide-server.md, chunk 54.1 only, then stop and report. (Repeat for 54.2 to 54.9 in order, one commit each, each after its review.)
Fork rules:
- New code only in crates/zenith_ide_server (GPL-3.0-or-later). Upstream edits: only the 2 root Cargo.toml lines in plan §6. settings_content/src/zenith.rs and crates/zenith/** are fork files you may edit as the plan says.
- Bind only the literal 127.0.0.1. Never log the token or file contents.
- Keys only in assets/keymaps/zenith.json (none in this plan).
- Nothing user-visible says "Zed" (except "Zed Agent").
- Never touch entities from a network thread; never drop a Task you need.
- Use zenith_ui components and theme keys from the plan; no hard-coded hex.
Gates (after the last edit, unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if less than 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_ide_server
  cargo clippy -p zenith_ide_server --tests -- -D warnings
A hanging test is a failed test.
Stop and report instead of guessing when an API in the plan does not compile.
Never push. Never edit upstream files beyond plan §6. Never delete, skip or weaken a test.
Report: files changed, gate commands with exit codes, the security steps (S1-S11) this chunk implements and the test that proves each.
```

## 10. Open questions for the owner

1. Default on or off? Plan 06 says `enabled: true`. Recommendation was: off by default. **Answer: reversed by the owner 2026-12-09, on by default; consent prompt unchanged.** Security review: no MUST; mitigations: consent focus on Deny and the rename "Allow once" → "Allow until Zenith closes" are DONE (706bad1627); capping new client names (prompt flood) is still pending. Open review notes: client-name spoofing inherits Allow-until-close and Always allow (by design: the name is self-reported, the token is the authentication); stale-lock / cross-user port question is UNKNOWN (not checked). Turn off with `{"zenith":{"ide_server":{"enabled":false}}}`.
2. Where does the page live long term: its own "IDE Server" tab (this plan) or Settings > Agents (board 62, UI-11)? Recommendation: ship the tab now, embed `render_page` when UI-11 adds a Zenith section.
3. Board 50 shows per-tool Allow / Ask / Off. Board 62 shows one switch. Recommendation: board 62's model for v1; per-tool later only if asked.
4. `run_task` and terminal tools: build now (off by default, trusted worktrees, task labels only) or later? Recommendation: later, as a separate T2 chunk after real use of v1.
5. The board's copy command has no token. Recommendation: include `--header "Authorization: Bearer <token>"` (token changes each start; users re-run the command). Alternative: a fixed token stored in the Keychain via `cx.write_credentials` so the command stays valid; needs your call.
6. Claude Code IDE protocol facts (lockfile fields, `x-claude-code-ide-authorization`, tool names, `FILE_SAVED`/`DIFF_REJECTED`) come from a reverse-engineered description (coder/claudecode.nvim PROTOCOL.md). Recommendation: accept, and make chunk 54.8's manual `/ide` check a merge gate.
7. Should IDE-server `open_diff` edits land in the Agent Review queue (plan 23 lists it as a capture source)? Recommendation: later; accepted diffs are already approved one by one.
