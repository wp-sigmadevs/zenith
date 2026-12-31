# 06 — Zenith as IDE/MCP Server for External Agents

## 0. Verification / plan update (2026-12-03)

Trigger: owner, 2026-12-03: "Claude Code can't see the open file" when `claude` runs in Zenith's terminal. Cause: nothing in the fork serves Claude Code's IDE protocol (verified below). The UI build plan is `ui/UI-54-ide-server.md` (9 chunks); it put the Claude Code adapter last (54.8). This section re-orders the work so the owner's problem is fixed by chunk 06.3, and records the protocol facts. UI-54 stays the source for code shapes, file lists and the S1-S11 security steps; where this section and UI-54 disagree, this section wins.

Security review 2026-12-06 (`ui/feedback/2026-12-06-plan06-security-review.md`): MUST M1-M2 and SHOULD S1-S4 applied here and in UI-54 (2026-12-06). CONSIDER C1-C6 not applied.

### 0.1 How Claude Code finds an IDE

| Fact | Status | Source |
|---|---|---|
| IDE writes `~/.claude/ide/<port>.lock`; with `CLAUDE_CONFIG_DIR` set (non-empty) it is `$CLAUDE_CONFIG_DIR/ide/<port>.lock` | VERIFIED (official doc) | code.claude.com/docs/en/ide-integrations ("If `CLAUDE_CONFIG_DIR` is set, the lock file is written to `$CLAUDE_CONFIG_DIR/ide/` instead"); claudecode.nvim README |
| Lock file `0600` in a `0700` directory; fresh random token per activation | VERIFIED (official doc) | same page |
| CLI sends the token as header `X-Claude-Code-Ide-Authorization` (compare header names case-insensitively) | VERIFIED (official doc) | same page |
| Server binds `127.0.0.1`, random port 10000-65535 | VERIFIED (official doc, VS Code) | same page |
| Lock JSON: `pid`, `workspaceFolders` (abs paths), `ideName`, `transport: "ws"`, `authToken` (32 lower hex) | VERIFIED (reverse-engineered) | coder/claudecode.nvim PROTOCOL.md, read 2026-12-03 |
| Transport: WebSocket, JSON-RPC 2.0, MCP `2025-03-26`; after `initialize` the CLI sends notification `ide_connected` (with its pid) | VERIFIED (reverse-engineered) | PROTOCOL.md |
| The CLI adds "current selection + active file path" to every prompt (transcript line `⧉ Selected N lines from <file>`) | VERIFIED (official doc) | ide-integrations page |
| That context arrives by IDE→CLI notification `selection_changed` `{text, filePath, fileUrl, selection:{start:{line,character}, end:{line,character}, isEmpty}}`, 0-based, end exclusive, `character` in UTF-16 units (VS Code) | VERIFIED (reverse-engineered) | PROTOCOL.md |
| "Send to Claude Code" is the IDE→CLI notification `at_mentioned` `{filePath, lineStart, lineEnd}` (the plugin action behind ⌥⌘K in PhpStorm). Zenith sends `filePath` alone for a bare cursor. Line base: code sends rows as the editor counts them, `LINE_BASE = 0` (`crates/zenith_ide_server/src/mention.rs`); `lineEnd` is inclusive and a selection ending in column 0 of a later row leaves that row out | UNVERIFIED against Claude Code 2.1.346: the wire format (line base, empty-selection form, inclusive end) waits for the owner's probe (`ide_probe.py` + README, scratchpad `/private/tmp/claude-501/s/867278810756/scratchpad/`; not in the repo) | claudecode.nvim PROTOCOL.md names the notification (plan 43 notes) |
| Auto-connect in the IDE's own terminal: the IDE sets `CLAUDE_CODE_SSE_PORT=<port>` and `ENABLE_IDE_INTEGRATION=true` in the terminal env; the CLI connects to the lock file with that port | VERIFIED that the env is set (README/PROTOCOL); its exact effect is UNVERIFIED (not in the official doc) | PROTOCOL.md, claudecode.nvim README |
| Without the env: `/ide` (or `claude --ide`) lists lock files and the user picks one | VERIFIED (README: "`claude --ide`, or ... `/ide`") | claudecode.nvim README |
| `/ide` only lists lock files whose `workspaceFolders` contain the CLI's cwd, and whose `pid` is alive | UNVERIFIED (no source states it) | — ⇒ chunk 06.2 manual gate |
| Tool names and shapes (`getCurrentSelection`, `getLatestSelection`, `getOpenEditors` ⇒ `{tabs:[{uri,isActive,label,languageId,isDirty}]}`, `getWorkspaceFolders` ⇒ `{success,folders:[{name,uri,path}],rootPath}`, `getDiagnostics(uri?)`, `openFile(filePath,preview,startText,endText,selectToEndOfLine,makeFrontmost)`, `openDiff(old_file_path,new_file_path,new_file_contents,tab_name)` blocking ⇒ `FILE_SAVED`/`DIFF_REJECTED`, `checkDocumentDirty`, `saveDocument`, `close_tab` ⇒ `TAB_CLOSED`, `closeAllDiffTabs` ⇒ `CLOSED_<n>_DIFF_TABS`, `executeCode` Jupyter only) | VERIFIED (reverse-engineered) | PROTOCOL.md. `getDiagnostics` takes `uri` (a `file://` URI), not a path; `openFile` takes text anchors, not line numbers — UI-54 Decision 9 corrected below |

Codex speaks plain MCP (chunk 06.8 covers it). Gemini CLI, Codex `/ide` and agy: see "Gemini / Codex / agy adapters (2026-12-14 research)" at the end of this file (read from source, not run against a real CLI).

### 0.2 What upstream Zed already ships (checked in this tree, 2026-12-03)

| Thing | Status | Where |
|---|---|---|
| Claude Code IDE server / lock file / `selection_changed` | MISSING. `rg -i 'claude/ide\|CLAUDE_CODE_SSE_PORT\|x-claude-code-ide'` over `crates/` finds nothing | — |
| Claude Code inside Zed | Exists, other direction: Agent Panel hosts agents over ACP (`crates/agent_servers`, `acp_thread`). Not used by `claude` in a terminal | — |
| MCP server helper | `crates/context_server/src/listener.rs` (Unix socket, no auth). Do not use; reuse `context_server::types` only (UI-54 §2) | — |
| WS accept / loopback listener patterns, deps | `async-tungstenite = "0.33"` (root `Cargo.toml:637`), `tiny_http = "0.12"` (`:1011`), `hex` (`:721`), `rand 0.9` (`:936`); no `rmcp` | root `Cargo.toml` |
| Terminal env | `insert_zed_terminal_env` sets `TERM_PROGRAM=zed`, `ZED_TERM=true` (`crates/terminal/src/terminal.rs:649-658`); per-project env merged at `crates/project/src/terminals.rs:137,406,579` (`env.extend(settings.env)`). No per-window hook | chunk 06.9 |
| Editor events | `EditorEvent::SelectionsChanged` (`editor/src/editor.rs:12817`), `workspace::Event::ActiveItemChanged` (`workspace.rs:1568`), `Workspace::active_item_as` (`:4528`). Debounce pattern: `CursorPosition` subscribes to `SelectionsChanged` and updates after `UPDATE_DEBOUNCE` (`go_to_line/src/cursor_position.rs:269-283`) | chunk 06.3 |

### 0.3 Security (T2) — additions to UI-54 S1-S11

- S1 stands: literal `127.0.0.1`. Background: the VS Code extension once shipped a WebSocket without auth that websites could reach (CVE-2025-52882, from memory) — every gate row below is a test.
- S4 gains a Host check: WebSocket handshake order is Host, then Origin, then token. `Host` must be `127.0.0.1:<port>` or `localhost:<port>` (else 403), any `Origin` ⇒ 403, token by `ct_eq` (else 401), header name matched case-insensitively, `max_message_size = 1 MiB` and `max_frame_size = 1 MiB`.
- S5 directory: `claude_ide_dir()` honours `CLAUDE_CONFIG_DIR` (non-empty) else `~/.claude/ide`; create with 0700; refuse a symlinked dir or target; temp file `create_new` + 0600 + rename.
- S6 applies to `selection_changed` too: no notification and no text for a private file. Check S6 on the buffer holding the newest selection. Selection across more than one buffer (multi-buffer) or a buffer with no file (untitled) ⇒ no notification, and `getCurrentSelection` returns an error (review M2, CWE-200).
- Scratches (owner 2026-12-30): of the files outside the project, the selection route (`selection_changed`, `getCurrentSelection`, `getLatestSelection`, `at_mentioned`) reports scratches only: the link and its target both lie in the scratches folder (`zenith.scratches.directory`, else `<data dir>/scratches`), and the selection is in that one file. Leaving (owner 2026-12-31): a scratch is reported only while it is the last item that was active, terminals aside; any other item becoming active, or closing its tab, ends it until the scratch is active again. A Markdown preview of the scratch counts as the scratch: while one is open, closing the editor tab does not end it. A pushed scratch selection that is left is taken back with one empty `selection_changed` for the same file, to the clients that got it, unless the next file is pushed. A terminal tab or panel keeps it (Claude Code is asked there), and any terminal does, as the server cannot tell which one runs Claude Code. A terminal is told by its saved item kind `"Terminal"`. Folder (owner 2026-12-31): a scratches folder that is `/`, the home folder, Zenith's data folder, a folder above one of them, or written with `..` shares nothing outside the project: `zenith_ide_server` compares it as written and as resolved, and fails closed when it, the home or the data folder cannot be resolved. `zenith_scratches` applies the same rule, falls back to `<data dir>/scratches` and says so in a notice, once for each refused value (a link is resolved off the main thread, so for a moment after the change the panel still lists where it leads); those scratches are not shared either while the setting stays. Private files stay refused. Every other outside file is "path is outside the project". Code: `paths_guard::check_selected`, used by `selection::guarded_link` only. Tools that take a path from the CLI, and `getOpenEditors`, still refuse scratches.
- S6 resolves symlinks (review M1, CWE-59): `find_project_path` strips the prefix textually (`crates/project/src/project.rs:5582`) and save writes through symlinks (`fs.rs:1154` via `worktree.rs:1891`), so a repo link `docs/notes.md -> ~/.zshrc` would let `openDiff` overwrite `~/.zshrc`. After `find_project_path`: `fs.canonicalize(abs)` must start with `fs.canonicalize(worktree.abs_path())`, else `OutsideProject`; run `is_path_private` on the link's path AND on the target's project-relative path. The old "`absolute_path` starts with the worktree `abs_path`" check is dropped (always true).
- Lock file lifecycle (review S1, CWE-459): remove our lock file in `cx.on_app_quit` (pattern `lsp_store.rs:5003`); on start, sweep `*.lock` whose `ideName == "Zenith"` and whose `pid` is dead (ESRCH), never other IDEs' files; on stop, remove the lock file before closing the listener; temp name `<port>.lock.<16 hex>.tmp`.
- WebSocket accept (review S2, CWE-400): spawn one task per connection; handshake timeout 5 s, so a stalled client never blocks the accept loop.
- Consent gates pushed selections (review S3): from 06.5, `selection_changed` goes only to clients with consent `AllowedOnce` or `AllowedAlways`; consent is `Pending` from WebSocket accept (not from `initialize`), so a `tools/call` before `initialize` is held too.
- `getOpenEditors` (review S4): same filter as S6. `Workspace::items()` (`workspace.rs:4500`, checked 2026-12-06) has no worktree filter, so we filter ourselves (visible-worktree pattern at `workspace.rs:4551` in `most_recent_active_path`). Hidden worktrees, files outside the visible worktrees and private files are not listed.
- `enabled` defaults to **true** (owner 2026-12-09, reverses UI-54 Q1's "off"; code `.unwrap_or(true)` in `crates/zenith_ide_server/src/zenith_ide_server.rs`). Turn it off with `{"zenith":{"ide_server":{"enabled":false}}}`; `claude_code_lockfile: false` also stops Claude Code finding it. The consent prompt, not the switch, guards each client. The first-connection consent prompt (06.5) lands before any write tool (06.7) and, per owner decision A (2026-12-06), also gates read tools and `selection_changed` from 06.5b on.
- `openDiff` never writes without the user's Accept in Zenith (S7).

### 0.4 Chunks (replaces UI-54 §5 order; one commit and one review round each)

Gates per chunk as UI-54 §5 (`cargo check -p zenith`, `cargo nextest run -p zenith_ide_server`, `cargo clippy -p zenith_ide_server --tests -- -D warnings`; hang = fail). Every test below is written first and must fail before the code exists. Tier T2: Opus R1 + `security-engineer` on every chunk.

**06.1 — crate, settings, token, lock file** (= UI-54 54.1 with fixes). **DONE** (`746ad83529`). No socket. Temp file `<port>.lock.<16 hex>.tmp` (review S1). `remove_lockfile(path, pid, token)` removes the file only if it is a regular file whose JSON `pid` and `authToken` match.

| Test | Input | Expected |
|---|---|---|
| `settings_defaults` | no user settings | `IdeServerSettings { enabled: true, port: 0, claude_code_lockfile: true }` (changed 2026-12-09; was `enabled: false`) |
| `token_is_32_lower_hex_and_unique` | two `new_token()` | both len 32, chars `0-9a-f`, differ |
| `ct_eq_cases` | `abc/abc`, `abc/abd`, `abc/abcd`, `""/""` | true, false, false, true |
| `ide_dir_from_env` | pure `ide_dir_from(config_dir: Option<&OsStr>, home: &Path)`: `None`, `Some("")`, `Some("/cfg")`, `Some("rel/cfg")` (relative) with home `/h` | `/h/.claude/ide`, `/h/.claude/ide`, `/cfg/ide`, `/h/.claude/ide` |
| `lockfile_is_0600_and_named_by_port` | tempdir, port 51724 | `51724.lock` mode `0o600`, dir `0o700`, JSON `ideName == "Zenith"`, `transport == "ws"`, keys `pid`, `workspaceFolders`, `authToken` |
| `lockfile_refuses_symlinked_dir` | `ide` is a symlink | `Err`, nothing written in the link target |
| `remove_lockfile_ignores_symlink` | `1.lock` symlink to a real file | real file still exists |
| `remove_lockfile_checks_owner` | wrong token / wrong pid / right pid and token / non-JSON file | kept / kept / removed / kept |

**06.2 — WebSocket listener, handshake gate, JSON-RPC core, per-window lifecycle** (UI-54 54.8 step 1 + 54.2 `rpc.rs` + 54.4 lifecycle, without UI). `tools/list` returns `[]`. Lock file lifecycle and per-connection accept per §0.3 (review S1, S2). **DONE** (`2cbf61972b`; fix `43794b97aa`, Opus R2 clean). RPC runs in the per-connection task (pure `rpc::handle`); the main-thread channel arrives in 06.3. Test notes: gpui tests with real sockets need `cx.executor().allow_parking()`; `Workspace::test_new` leaks a ref, so also call `window.remove_window()`. `smol::Timer::after` is clippy-banned, use `BackgroundExecutor::timer`.

| Test | Input | Expected |
|---|---|---|
| `ws_gate` (pure `check(head, port, token)`) | no token header | `Unauthorized` (401) |
| | token wrong, same length | `Unauthorized` |
| | right token, `Origin: http://evil.com` | `Forbidden` (403) |
| | right token, `Host: evil.com:<port>` | `Forbidden` |
| | right token, no `Host` | `Forbidden` |
| | right token, `Host: 127.0.0.1:<port>` / `localhost:<port>` | `Ok` / `Ok` |
| | header spelled `X-Claude-Code-Ide-Authorization` | `Ok` |
| `rpc_initialize` | `protocolVersion "2025-03-26"` / `"1999-01-01"` | result always returns `"2025-03-26"` (both inputs); `serverInfo.name == "zenith"`; `capabilities.tools == {}` |
| `rpc_notifications_get_no_reply` | `ide_connected`, `notifications/initialized` | `None` (superseded in 06.3a by `rpc_routes`) |
| `rpc_tools` | `tools/list` / `tools/call` `getOpenEditors` | `{"tools":[]}` / `isError: true`, text `unknown tool` (superseded in 06.3a by `rpc_routes` + `tools_list_names`) |
| `rpc_errors` | `ping` / `nope` / frame `not json{` | `{}` / `-32601` / `-32700` whose message does not contain `not json` |
| `ws_end_to_end` (real loopback, 5 s timeout) | bad token / right token + `initialize` | handshake fails with 401 / reply with `serverInfo.name == "zenith"` |
| `ws_oversize_frame_closes` | 1 MiB + 1 byte text frame | connection closed, server still accepts a new client |
| `lifecycle_follows_setting` (`#[gpui::test]`) | enable ⇒ disable | lock file `<port>.lock` exists with port ≥ 1024 and `workspaceFolders == ["/dir"]` ⇒ file gone and connect refused |
| `lifecycle_two_windows` | two local workspaces | two lock files, different ports |
| `lifecycle_remote_project_has_no_server` | remote project | no lock file |
| `lifecycle_release_removes_lockfile` | drop the workspace | lock file gone |
| `lifecycle_app_quit_removes_lockfile` | server on, then app quit (`cx.on_app_quit`) | lock file gone |
| `stale_zenith_lock_swept` | before start: a `*.lock` with `ideName "Zenith"`, `pid 2147483647`, and a VS Code lock | on start the Zenith lock is gone; the VS Code lock is kept |
| `sweep_cases` | lock files: dead Zenith pid, own pid, VS Code with dead pid, symlink, pid 0, non-JSON, `.txt`, over 64 KB | only the dead-pid Zenith lock is removed; the rest stay, symlink target untouched |
| `pid_alive_cases` | own pid / 2147483647 / 0 / 4294967295 | true / false / false / false |
| `remove_lockfile_checks_owner` | see 06.1 | see 06.1 |
| `ws_stalled_client_does_not_block` (real loopback, 5 s timeout) | client A opens TCP and sends nothing; client B connects with the right token | B's handshake succeeds while A is stalled; A is closed after the 5 s handshake timeout |

Manual merge gate (owner, running app, decides the UNVERIFIED rows of 0.1): `"zenith": {"ide_server": {"enabled": true}}`; `ls -l ~/.claude/ide` shows `-rw-------`; `claude` in a Zenith terminal at the project root ⇒ `/ide` lists "Zenith" ⇒ select ⇒ `/status` shows it connected. Repeat from a subfolder and from a folder outside the project; record what `/ide` lists in fork-findings. If `/ide` does not list Zenith, stop and debug before 06.3.

**06.3 — `selection_changed` + read tools** (fixes the owner's problem). Tools: `getCurrentSelection`, `getLatestSelection`, `getOpenEditors`, `getWorkspaceFolders`; path guard = UI-54 54.2 `paths_guard::resolve`, with the §0.3 canonicalise step (M1). S6 checked on the buffer holding the newest selection; multi-buffer, untitled or outside ⇒ nothing sent (M2); scratches as in §0.3. `getOpenEditors` lists only project files that pass the guard (S4). Broadcast to every connected client on `ActiveItemChanged` and `SelectionsChanged`, debounced 100 ms trailing (one timer `Task` per server, replaced on each event). Positions via `PointUtf16`. `languageId` = language name lowercased, `"plaintext"` when none.

**06.3 status (2026-12-06).** 06.3a DONE (`0a55d5e14e`, Opus R1 clean). 06.3b DONE (`56d4c71a62`; fixes `dad620ecd2` single-file-root privacy, `928b7c5900` every parent directory; Opus R2 clean). 06.3c DONE (`9c9d589b24`; tests `de8f086852`; Opus R1: no MUST). A project cannot remove the user's `private_files`: upstream merges the list with `ExtendingVec` (extend, never replace; settings_content.rs:1584), pinned by tests `project_cannot_remove_private_files` and `project_can_add_private_files` (the 06.3c review's 6/10 finding rested on a wrong premise). Pending: the manual `/ide` gate.

**06.3a:** tool relay, per-client outbox, `Route` in `rpc.rs`, `getWorkspaceFolders`. 06.2's `rpc_tools` and `rpc_notifications_get_no_reply` are superseded by `rpc_routes` + `tools_list_names` (owner approved 2026-12-06). Test `disable_closes_outboxes` is built. 06.3b is the path guard (`paths_guard.rs`); 06.3c is selection push and the three selection/editor tools (`selection.rs`, `selection_tests.rs`).

Built behaviour (06.3b-c):
- Error precedence: private > outside/untitled > multi-file > too large. "path is outside the project" from a selection means: untitled, remote, a project link that leaves the project, an outside file that is not a scratch, a missing link target, or a multi-file selection that reaches outside.
- Messages: "path is private", "path is outside the project", "selection spans more than one file", "selection too large" (cap 1 MiB, counted in bytes).
- The guard checks the names of a single-file worktree root and every parent directory.
- The selection is pushed when a client becomes ready.
- `selection_changed` is pushed for any editor whose selection changed.
- `getOpenEditors` omits private and outside files, and lists a file twice if it is open in two panes.
- A cursor at an excerpt boundary, and one buffer shown in several excerpts, give the multi-file message.

Rules added 2026-12-06:
- Push the current selection once when a client becomes ready (`ide_connected` or `notifications/initialized`). Zenith choice; PROTOCOL.md is silent; verify at the manual gate.
- Selection text is capped at 1 MiB.
- A JSON-RPC `id` that is not a string or an integer gets `-32600` (built: `rpc_rejects_ids_that_are_not_string_or_integer`).
- Record shapes: `getCurrentSelection` success = `{success:true, text, filePath, selection}` (no `fileUrl`; the notification keeps `fileUrl`); `getOpenEditors` result = `{tabs:[...]}` with no `success` field; `getWorkspaceFolders` = `{success, folders:[{name, uri, path}], rootPath}`.
- `paths_guard::resolve` is async (`AsyncApp`) and requires an absolute path (UI-54 54.2).

| Test | Input | Expected |
|---|---|---|
| `notify_selection` | `/dir/a.php` row 1 `hello world`, select cols 0..5 | one notification `{"text":"hello","filePath":"/dir/a.php","fileUrl":"file:///dir/a.php","selection":{"start":{"line":1,"character":0},"end":{"line":1,"character":5},"isEmpty":false}}` |
| `notify_cursor_only` | cursor at 1:3 | `text ""`, `isEmpty true`, start == end == `{1,3}` |
| `notify_utf16` | row 0 `é😀x`, select `x` | start `{0,3}`, end `{0,4}` |
| `notify_debounced` | 10 selection changes inside 50 ms, then `advance_clock(150 ms)` | exactly 1 notification, last selection |
| `notify_on_ready` | `/dir/a.php` active, cursor 0:0, then a client becomes ready | exactly 1 notification, `filePath "/dir/a.php"`, `isEmpty true` |
| `selection_spanning_two_files` | multi-buffer selection across two files | 0 notifications; `getCurrentSelection` ⇒ `{"success":false,"message":"selection spans more than one file"}` |
| `notify_skips_symlink_escape` | active file is a symlink to a target outside the worktree | 0 notifications |
| `current_selection_ok` | selection in `/dir/a.php` | `{"success":true,"text":…,"filePath":"/dir/a.php","selection":{…}}` (no `fileUrl`) |
| `notify_skips_private` | activate `/dir/.env` | no notification; `getCurrentSelection` ⇒ `{"success":false,"message":"path is private"}` |
| `notify_skips_outside` | open `/other/x.txt` (not a worktree) | no notification; `getCurrentSelection` ⇒ `{"success":false,"message":"path is outside the project"}` |
| `notify_multibuffer_private_excerpt` | multi-buffer editor with excerpts from `/dir/a.php` and `/dir/.env`, select across both | 0 notifications; `getCurrentSelection` ⇒ `{"success":false,"message":"path is private"}` |
| `notify_untitled` | untitled buffer (no file), select text | 0 notifications; `getCurrentSelection` ⇒ `{"success":false,"message":"path is outside the project"}` |
| `resolve_ok` | a file inside the worktree | `Ok(ProjectPath)` |
| `resolve_rejects_parent_dir` | `/dir/../etc/passwd` | `Err(ParentDir)` |
| `resolve_rejects_outside` | `/etc/passwd` | `Err(OutsideProject)` |
| `resolve_rejects_private` | `/dir/.env` | `Err(Private)` |
| `resolve_dangling_fails_closed` | dangling symlink (canonicalise fails) | `Err` (fails closed; variant to fix when written) |
| `disable_closes_outboxes` (built in 06.3a) | server disabled | client outboxes closed (test exists in `tests.rs`) |
| `resolve_rejects_symlink_escape` | `/dir/notes.md -> /etc/hosts` | `Err(OutsideProject)` |
| `resolve_rejects_symlink_to_private` | `/dir/config.txt -> /dir/.env` | `Err(Private)` |
| `open_editors_skips_outside` | `a.php` and `/other/x.txt` open | `/other/x.txt` not in `tabs` |
| `current_selection_no_editor` | no editor | `{"success":false,"message":"No active editor found"}` |
| `latest_selection` | before any selection / after selecting in `a.php` then focusing a non-editor item | `{"success":false,"message":"No selection available"}` / the `a.php` selection |
| `open_editors` | `a.php` active clean, `b.php` dirty, `.env` open | `tabs == [{"uri":"file:///dir/a.php","isActive":true,"label":"a.php","languageId":"php","isDirty":false},{"uri":"file:///dir/b.php","isActive":false,"label":"b.php","languageId":"php","isDirty":true}]` (`.env` omitted) |
| `workspace_folders` | worktree `/dir` | `{"success":true,"folders":[{"name":"dir","uri":"file:///dir","path":"/dir"}],"rootPath":"/dir"}` |
| `tools_list_names` | `tools/list` | sorted names `["getCurrentSelection","getLatestSelection","getOpenEditors","getWorkspaceFolders"]` |

Manual gate (owner): select 3 lines in Zenith, ask Claude "what did I select?" ⇒ transcript shows `⧉ Selected 3 lines from a.php`.

### 0.4a Preconditions for 06.7 (openDiff/Accept)

Decide or build these before the blocking `openDiff`:
- (a) `resolve` must return the canonical path, or `paths_guard::check` must run again immediately before any write or Accept (TOCTOU: a symlink swapped between resolve and Accept).
- (b) Connection half done by 06.5a (pending replies in a `FuturesUnordered` inside the select loop). Pump half open for 06.7: it runs one call at a time with no timeout; never block inside the pump.
- (c) Decide whether `file_scan_exclusions` paths such as `.git/**` are refused. **Decided (owner, 2026-12-06): yes, private for all tools; DONE `4a34ab4f0f` (Opus R1 ship). `file_scan_exclusions` is a SplicingVec (a project list without "..." REPLACES the inherited one), so the check also tests the GLOBAL list (`WorktreeSettings::try_get`) and the worktree's own list. Default list: `.git .svn .hg .jj .sl .repo CVS .DS_Store Thumbs.db .classpath .settings`.** Known: other secret files are not in the default `private_files` (Composer `auth.json`, `.npmrc`, `.netrc`, `.htpasswd`, `id_rsa`): owner decision pending; a user who removes `**/.git` from their own exclusions also exposes `.git/config`; case-folding Linux folders could pass `.GIT`.
- (d) Hardlinks (nlink > 1) on write.

Preconditions for 06.6 (`getDiagnostics`, `openFile`):
- `openFile` and `getDiagnostics` must call `paths_guard::check` and use the canonical path it returns.
- The selection text cap and the pump rework stay for 06.7.

### 0.4b Known gaps (after 06.3)

- `CLAUDE_CONFIG_DIR` is read before the login-shell env loads (Dock launch).
- Connection cap is 64 (`MAX_CONNECTIONS`, `43794b97aa`), but a local process can fill all 64 slots with unauthenticated stalled connections (5 s handshake timeout), so new clients are refused meanwhile: DoS only, no token exposure (C2). A smaller separate handshake limit would fix it.
- Orphan empty lock file after a power loss (C3; no `sync_all`).
- Test-only globals `CallsTap`, `LockDirOverride`, `ServeEndsImmediately` are compiled into release; gate with `cfg(test)` by 06.9.
- `rootPath` is null with no folders; unverified whether Claude Code accepts that.
- Denied calls are not in the call log (from 06.5b).
- Connected text is the constant "IDE: Claude Code".
- Held Enter could approve the next queued client (not built); with the 06.5c guard a held key can approve queued clients one per 500 ms. Changed 2026-12-09 (706bad1627): focus now starts on Deny, so a held Enter denies queued clients; it cannot approve them.
- "Always allow" binds to a client-chosen name; the token is the real authentication.
- Known gaps after 06.5c:
  - The input-guard timer starts when the modal is created, not when the window is visible (reset on window activation is not built).
  - (Changed 2026-12-09, 706bad1627: focus now starts and ends on Deny; on a swap it rests on the dialog for one frame for the re-announcement, then returns to Deny.)
  - A token holder can keep changing the queue front so that Allow never registers (same-user DoS).
  - `invisible()` misses U+180B-180D, U+180F, U+17B4-17B5 and space-like characters, so lookalike names get a different key.
  - Two windows of one workspace may open the modal off-screen (unverified).
  - A stored "Always allow" written while a Forget delete is pending may be removed (the user is asked again).
  - No test asserts the list/heading roles (gpui test helpers cannot read the a11y tree).
- Unverified, all decided at the manual gate: Claude Code `Host`/`Origin` headers, acceptance of push-on-ready, `/ide` cwd/pid filtering.

**06.4 — status bar item + call log** (UI-54 54.4 step 2; S9). DONE (`c1003311b6`, fix `f6a52e2c6e`; Opus R1: no security finding, one correctness MUST fixed). UI: tests run in "One Light" and "Zenith Dark" (activate helper as `zenith_ui/src/theme_tests.rs:97`).

| Test | Input | Expected |
|---|---|---|
| `status_text_cases` | Off / listening no clients / pending / connected Claude Code / error | `None` / `("Agents: ready", Muted)` / `("Agents: approve Claude Code", Warning)` / `("Agents: 1 connected", Muted)` / `("Agents: server error", Error)` |
| `status_item_renders_light_and_dark` | each state × both themes, `VisualTestContext` | no panic; Warning label colour == `cx.theme().status().warning`, Error == `.error` in each theme |
| `log_is_capped_at_200` | 205 entries | len 200, newest first |
| `log_never_holds_token_or_text` | call with selection text `SECRET` and token `t0k` | no entry string contains `SECRET` or `t0k` |

**06.5 — consent prompt** (= UI-54 54.5; split a/b/c on 2026-12-06; no release between 06.5b and 06.5c). Owner decisions 2026-12-06 ("as recommended"):
- A: consent gates read tools too: all `tools/call` and `selection_changed` (§0.3, review S3, S8). The first `/ide` per project prompts.
- B: a Deny is remembered until the server is turned off and on, or the app restarts.
- C: `ForgetConnectionApprovals` action revokes "Always allow" (`ScopedKeyValueStore::delete_all`, `kvp.rs:134`), built in 06.5c.
- D: the `ConsentModal` closes only by Allow until quit (was "Allow once"), Always allow for this project, Deny, or Esc (Esc = Deny). Click-outside does not dismiss.
- E: the test changes listed under 06.5b are approved.

**06.5a — connection concurrency refactor.** **DONE** (`1056fdffa2`; fix `7905361418`: `MAX_IN_FLIGHT` = 8 per connection, the 9th call gets -32000 "Too many calls in flight", `drop(replies)` before `Gone`; Opus R1: no MUST). Tool replies live in a `FuturesUnordered` inside the connection `select` loop, so `ping`, `Close`, `initialize` and `tools/list` are serviced while a call waits. Existing tests unchanged.

| Test | Input | Expected |
|---|---|---|
| `ws_ping_answered_while_tool_waits` | `tools/call` whose reply is withheld, then `ping` | `ping` answered at once |
| `ws_close_while_tool_waits` | `tools/call` whose reply is withheld, then a Close frame | connection ends; pump sees `Gone` |

**06.5b — per-connection consent state machine, no UI.** **DONE** (`dcc28e06d2`; fix `eef1b4f6d7`: decision ids never repeat across server restarts; Opus R1: no MUST, one SHOULD fixed). The owner approved the setup reorder of `ws_close_cancels_calls_before_gone_parks`; its assertions are unchanged.
- `Call` becomes `Hello{client, decision}`, `Ready(outbox)` (sent only once consent allows), `Tool{client, name, args, reply}`, `Gone` (also sent after `Hello`).
- `Route::Hello` carries the sanitised `clientInfo.name`: drop control and bidi/invisible chars (U+061C, U+200B-U+200F, U+202A-U+202E, U+2060-U+2069, U+FEFF), cap 64 chars, trim, empty ⇒ "unknown client".
- Consent is `Pending` from WebSocket accept. `initialize`, `ping` and `tools/list` answer at once. `tools/call` is held in the connection task (cap `MAX_HELD` = 16; the 17th gets JSON-RPC error -32000 "Too many calls waiting for approval"). Denied ⇒ -32001 "Denied by the user". A canceled decision ⇒ Denied (not remembered).
- The pump keeps `session: HashMap<key, Consent>`, a `pending` FIFO, `on_hello` and `decide(id, consent)`.
- `StatusKind::Pending(name)` ⇒ "Agents: approve {name}" (Warning). The call log records the client name.

Tests changed on purpose (owner approved; no assertion loosened): `fake_pump` and `ws_relays_calls_and_notes` gain a `Hello` arm answering `AllowedOnce`; `ws_tells_the_pump_when_a_ready_client_leaves` expectation changes (a client that only sends `initialize` now produces `Gone`: 0 ⇒ 1; the second client must initialize and be allowed before `initialized` makes it ready); the `reply()` helper also accepts `Route::Hello`; `status_tests` `StatusKind::Pending` ⇒ `Pending("Claude Code".into())`; `Call::Tool` gains `client` at its call sites.

| Test | Input | Expected |
|---|---|---|
| `rpc_hello_carries_client_name` | `initialize` with `clientInfo.name` containing control/bidi chars, over 64 chars, blank | `Route::Hello` name sanitised, capped at 64, trimmed; empty ⇒ "unknown client" |
| `rpc_denied_shape` | denied `tools/call` | error `-32001` "Denied by the user" |
| `tools_call_before_initialize_is_held` | WebSocket accepted, `tools/call getOpenEditors` sent before `initialize` | no reply while consent is `Pending`; Deny ⇒ error `-32001` |
| `pending_client_calls_wait_and_allow` | `tools/call` while Pending, then Allow | call runs after Allow and replies |
| `denied_client_gets_no_selection` | client A Denied, client B AllowedOnce; select text in `a.php` | A gets 0 `selection_changed`; B gets 1 |
| `ready_waits_for_consent` | `initialized` while Pending | no `Ready` until consent allows |
| `held_calls_capped` | 17 `tools/call` while Pending | 17th gets `-32000` "Too many calls waiting for approval" |
| `canceled_decision_denies` | decision channel dropped | client Denied, not remembered |
| `second_initialize_keeps_first_name` | two `initialize` with different names | first name kept |
| `gone_after_hello` | client leaves after `Hello` | pump receives `Gone` |
| `status_pending_row` | `Pending("Claude Code")` | `("Agents: approve Claude Code", Warning)` |
| `once_remembered_for_the_session` | Allow until quit, same key reconnects | not asked again until restart |
| `deny_remembered_until_restart` | Deny, same key reconnects | Denied without a prompt; asked again after server off/on |
| `same_key_resolved_together` | two clients, same key, one decision | both resolved |
| `gone_prunes_pending` | queued client leaves | removed from `pending` |
| `closed_while_pending` | server disabled while Pending | held calls end, no panic |
| `log_names_the_client` | allowed call | call log entry holds the client name |

**06.5c — `ConsentModal`.** *06.7 precondition (Opus R3): every `Call::Tool` carries the generation its connection held when it sent the call. Before any tool that changes state (openDiff, save, close tabs, anything that writes or runs) the pump compares it with `running.revoked`; if it moved, the pump answers `denied`, logs the call as revoked and runs nothing. A tool that waits on the user (openDiff) checks again when the user answers (generation unchanged and `!reply.is_canceled()`) and applies nothing otherwise. Test: queue a write call behind a held or slow call, press Forget, assert no file or editor change and a revoked log row. Known: answering a client that waited across a Forget closes its connection (it reconnects and is answered from the session); a failed delete of stored answers is only logged; Forget is per window but its delete clears stored answers for every project.* **Built** (`d5632269c3`; fix `bfcd9315fd`: revocation generation, 500 ms input guard, a11y announcements; Opus R1 found 2 MUST, both fixed; R2 found a bypass in the revoke sampling, fixed in `8bff0e1609` (generation sampled at Hello, checked when the answer is read and at the top of every connection event); R3 (final): ship, no MUST; the Decision-time check is pinned by `eb8837243d`). Manual gate below not yet run. `AlertDialog::new("zenith-ide-consent", Tone::Info, "{name} wants to connect", &focus).wide()`, not `DialogFrame`. Buttons: Allow until quit (secondary; was "Allow once"), Always allow for this project (primary), Deny (ghost, key hint Esc, initial focus); label and focus changed 2026-12-09, 706bad1627 (originally initial focus was on Allow once). Tab order Allow 1, Always 2, Deny 3. Message: "Project {roots}. The name is reported by the program; Zenith cannot verify it."
- Persistence: KVS namespace `zenith_ide_server_consent`; key = all sorted visible roots joined by NUL, then NUL, then the client name. No roots ⇒ session only.
- Actions: `ApproveConnection` (status item click while Pending), `ForgetConnectionApprovals` (decision C).
- Manual gate (owner), run after the revoke fix lands:

| Do this | It should |
|---|---|
| Set `"zenith": {"ide_server": {"enabled": true}}`, open a project, connect Claude Code with `/ide` | A centred dialog "<name> wants to connect" over a dimmed window; the project name; check rows for what the client can do and a cross row for what it cannot; focus on Deny; status bar "Agents: approve <name>". Record the real `clientInfo.name` in fork-findings |
| Tab three times | Allow until quit, Always allow, back to Deny |
| Shift+Tab | Moves backwards |
| Click outside the dialog, or open the palette | The dialog stays; the client is still Pending |
| Hold Enter right after the dialog opens | Nothing is approved during the first 500 ms |
| Esc | Dialog closes; the client gets "Denied by the user" |
| Reconnect the same client in the same run | Not asked again (Deny is remembered until the server is turned off and on, or Zenith restarts) |
| Allow until quit, then restart Zenith | Asked again |
| Always allow, then restart | No prompt |
| Palette "zenith ide server: forget connection approvals" | The connected client is dropped and asked again |
| Two clients at once | One dialog at a time; the next is shown with a re-announcement, Deny focused |
| Click the "Agents: approve" status item, or palette "approve connection" | The dialog opens |
| VoiceOver | Announced as an alert dialog with its title and a message saying Allow until quit lasts until the server is turned off or Zenith restarts |
| One Light and Zenith Dark | Readable; icons and text distinct |
| A 64-character client name | The title wraps or truncates; no overflow |

| Test | Input | Expected |
|---|---|---|
| `consent_key_format` | roots `/b`, `/a`, client `X` | `"/a\0/b\0X"` (sorted, NUL-joined) |
| `always_allow_is_remembered` | Always allow, new session | no prompt |
| `allow_once_is_not_stored` | Allow until quit | nothing in KVS |
| `esc_denies` | Esc | Deny |
| `modal_survives_hide` | modal hidden and shown | still pending |
| `queue_shows_next` | two pending clients, decide first | modal shows the second |
| `modal_closes_when_client_leaves` | client leaves while modal open | modal closes |
| `consent_modal_renders_light_and_dark` | both themes | no panic; focus ring starts on `Deny`, Tab visits Allow until quit, Always, Deny, in both |
| `approve_action_reopens` | `ApproveConnection` while Pending | modal reopens |
| `consent_end_to_end` | real loopback client | prompt, Allow, call answered |

**06.6 — `getDiagnostics` + `openFile`** (UI-54 54.6 subset, Claude shapes). Rows: `getDiagnostics` with `uri "file:///dir/a.php"` ⇒ `[{"uri":"file:///dir/a.php","diagnostics":[{"message":"m","severity":"Error","range":{...},"source":"fake"}]}]`; `uri` of `.env` ⇒ error `path is private`; `uri "file:///dir/../etc/passwd"` ⇒ error `path must not contain ..`; no `uri` ⇒ only files inside worktrees; `openFile {"filePath":"/dir/a.php","startText":"foo","makeFrontmost":true}` ⇒ text `Opened file: /dir/a.php`, active editor `a.php`, selection on the first `foo`; `openFile` `/etc/hosts` ⇒ error `path is outside the project`, nothing opened. (Severity strings: confirm VS Code's casing against PROTOCOL.md in the chunk.) Preconditions: see §0.4a (06.6).

**06.6 status (2026-12-06).** 06.6a `getDiagnostics` DONE (`1a673270bb`; fix `691eb1c4be`; Opus R1: no MUST; tests: all-files mode against symlinked files, `source` capped at 1000 chars). 06.6b `openFile` DONE (`ca1a55f05e`; fix `9f1fe87977`; Opus R1: no MUST/SHOULD; the fix makes `openFile` skip the selection when the buffer version changed between the search snapshot and the apply). Tests changed on purpose (owner approved): `tools_list_names` FOUR → FIVE → SIX, `rpc_tools` length and schemas. Pending: owner manual gate (nothing has run against real Claude Code); it also decides the severity strings.

Built shapes (06.6):
- `getDiagnostics {uri?}` ⇒ `[{"uri","diagnostics":[{"message","severity","range","source"}]}]`. Severity is Error / Warning / Information / Hint; only Error is confirmed against Claude Code, the others are VS Code names (check at the owner gate). Caps: 500 entries, 1000 chars per message and per `source`, 100 files, 16 MiB per file, 10 s deadline (`with_deadline`). The uri is decoded once (`uri_path`; `file://` with no host); `..` is refused AFTER the decode. No tab opens; primary diagnostics only. All-files mode reads `diagnostic_summaries` and runs `paths_guard::check` per file. A bare `open_buffer` does not send `didOpen` (read from code).
- `openFile {filePath, preview, startText, endText, selectToEndOfLine, makeFrontmost}` opens the CANONICAL path (`paths_guard::resolve_target`); the literal search runs on a background thread. Reply: plain text `Opened file: {filePath}` (`makeFrontmost` true) or JSON `{success,filePath,languageId,lineCount}`. Errors: `invalid arguments`, `path is not a file`, `file is too large`, `could not open file`, `timed out`, `path is private`, `path is outside the project`, `path must not contain ..`. The call log records only the project-relative path, never `startText`/`endText`.

Known gaps (06.6):
- Truncation is silent (the 100-file limit applies before private files are dropped; 500 entries).
- A timed-out call is logged without its path.
- No test proves `with_deadline` drops a REAL stalled open (only a `cfg(test)` `Stall` hook).
- `bounded()` strips Cc, not Cf (bidi), in logged args.
- Worst-case `getDiagnostics` reply is about 3 MB.
- No FIFO test (`FakeFs` cannot create FIFOs).
- A second tab opens if the file is already open under its link path.
- A file that does not open as a text editor (an image) opens a tab but replies `could not open file`.
- TOCTOU between guard and `open_buffer`/open (local race; the requested link cannot redirect the open).

**06.7 — `openDiff` with approval** (= UI-54 54.7 + `close_tab`, `closeAllDiffTabs`, `checkDocumentDirty`, `saveDocument` per 0.1). Requires 06.5 merged. **Status: plan written 2026-12-07** in `project-docs/plan/ui/feedback/2026-12-07-plan06-06.7-brief.md`; owner sign-offs pending. Preconditions:
- §0.4a (a), (b), (d), and the revocation precondition in 06.5c (generation check before any state-changing tool).
- §0.4a (c) is decided by the owner (2026-12-06): scan-excluded paths (`.git/**` etc.) become private for all tools. **DONE** (`4a34ab4f0f`). Default `private_files` also gained `auth.json`, `.npmrc`, `.netrc`, `.htpasswd`, `id_rsa`, `id_ed25519` (`d2c88e01b8`, 2026-12-07).
- Owner manual gate for 06.1-06.6: first real app check ran 2026-12-07 and FAILED: `/ide` printed "Couldn't connect to Zenith." although the server logged "client connected" (handshake gates passed). Lead hypothesis: the `mcp` WebSocket subprotocol is not echoed in the handshake response (fix in progress, unverified). Not yet passed.
- **06.7a built and reviewed (2026-12-07, `f214e2dbd7`, "pump rework"):** `conn`/`generation` on `Call::Tool`, long waits (`waits.rs`), stale-generation denial. Gates rc=0, Opus R1 ship, no MUST.
- **06.7b built and reviewed twice (2026-12-07, `a653b6bc80`):** `openDiff` backend, `close_tab`, `closeAllDiffTabs`, `resolve_new`, per-connection wait caps. The tools are not yet listed in `tools/list`; 06.7c lists them.
- **06.7c preconditions** (from the "06.7b built and reviewed" section of the 06.7 brief): `DiffUi` show/close callbacks run inside `IdeServer.update`, so the view must not call `IdeServer.update` synchronously (events or defer; close safe after the user closed the tab and when called twice); bound and clean `tab_name` (shorten, strip control and bidi characters), view leads with `Proposal.name`, a same-name replacement must not move focus or the Accept button; lower the diff limit to 4 MiB; consider a case-insensitive private match for new names (`.ENV.local`); tag a user reject in the call log (e.g. `zenithError` "rejected"); one client with 4 connections can fill all 16 diff slots (known, agents only). Fail-closed and documented: replacing a same-named diff at the cap is refused; non-unix refuses existing files.
- **06.8a built (2026-12-15):** 06.8a-1 `7e21b61977` (gate, request reader), 06.8a-2 `a1ea15f42b` + `d6e53583ad` (serve loop, shared `ws::session`, bounded session inbox), 06.8a-3 `d7369729af` (wired into the server: `mcp_http` setting, default false). T2: three review rounds. Not run against a real HTTP client (Codex/Gemini) and not seen in an app. 06.9 not built.

Extra rows: same `tab_name` twice replaces the first diff (first call returns `DIFF_REJECTED`); client disconnect ⇒ its diff tabs close, file unchanged; diff item renders in both themes.

**06.8 — generic MCP over HTTP + navigation tools + IDE Server page** (= UI-54 54.3, 54.6 LSP tools, 54.9). For Codex and other MCP clients. Page tests in both themes.

Brief (06.8a, HTTP MCP): `project-docs/plan/ui/feedback/2026-12-07-plan06-06.8-brief.md`.

**06.9 — auto-connect env in Zenith terminals** (optional; upstream hook). Set `CLAUDE_CODE_SSE_PORT=<this window's port>` and `ENABLE_IDE_INTEGRATION=true` in terminals of a project whose window runs the server. Needs a hook where `crates/project/src/terminals.rs` builds env (3 sites) and a new dependency from `project` on a tiny fork crate holding a `Global` map project → port. Rows: server on ⇒ env has both vars with the live port; server off ⇒ neither; remote project ⇒ neither. See Q2.

Brief: `project-docs/plan/ui/feedback/2026-12-07-plan06-06.9-brief.md`.

**06.10 — Send to Claude Code** (PhpStorm parity for the Claude Code plugin action; key `secondary-alt-k` = ⌥⌘K on macOS). BUILT locally 2026-12-14, not pushed, not seen in the app. Sends the file and line range only, never the text. 0 upstream lines.

- **06.10a — action and server side** (`da6e53834b`, R2 `711d86e3a8`, R3 `01931ce730`). Action `zenith_ide_server::SendToClaudeCode`, registered on the workspace in `server.rs`. `mention.rs` builds the `at_mentioned` params from the newest selection; the path goes through the same guard as `selection_changed` (private, untitled, split selection refused the same way; scratches as in §0.3). `IdeServer::send_mention` broadcasts at once to every connected, approved client (consent path as in §0.3: a pending client gets nothing; the notice names the approval). No size cap, no text is built. A buffer with unsaved edits still sends, with a caveat, because Claude Code reads the disk. Last-editor fallback when the focus is not an editor. Review: Opus R1 + R2, no MUST.
- **06.10b — menu rows and key** (`29259687cc`). Editor context menu: row "Send to Claude Code" right after "AI Actions". Code menu: last row, after a separator. Key `secondary-alt-k` in context `!AcpThread > Editor && mode == full` (`assets/keymaps/zenith.json`; the base keymaps bind the key only inside `AcpThread > Editor`). The row is hidden when no handler is registered (a remote workspace registers none) or when AI is off (`bar_items.rs` `AI_ONLY`, `editor_menu.rs` `state`). The action is named by string (`zenith_menus` does not depend on `zenith_ide_server`). Review: T1 reviews, no MUST; accessibility SHOULDs fixed. Side effect: glyph-audit KNOWN label renamed (`ec704821a7`, see UI-07b B7); the Code menu gained one row.
- **06.10c — messages and docs** (`ca1e8b1c27`; these docs). Texts as the `MENTION_*` consts in `server.rs` read now, shown as a toast:

| Case | Text |
|---|---|
| AI off (global `disable_ai` only; a per-project setting is not honoured). Checked first | "AI features are turned off." |
| Server off | "The IDE server is off (zenith.ide_server.enabled)." |
| A client is connected but not approved | "Approve Claude Code first: run 'zenith ide server: approve connection' from the command palette, or click 'Agents: approve' in the status bar." |
| No client | "Claude Code is not connected to this window. Run claude in a Zenith terminal, then type /ide." |
| No editor | "Open a file in the editor first." |
| Sent, selection | "Sent selection to Claude Code." |
| Sent, bare cursor (file only) | "Sent file reference to Claude Code." |
| Sent, unsaved edits | "Sent, but there are unsaved changes: Claude Code reads the file on disk." |

Also possible: the path-guard refusals of §0.3 (private, missing or outside the project, split). The server-off, not-connected and approve messages stay until dismissed (`mention_autohide`); the others hide after the default 5 s.

- **Unverified:** the wire format (see §0.1 `at_mentioned` row); every rendered check. Owner probe first, then the manual steps below.
- **Owner manual steps (VoiceOver and keyboard, none done yet):**
  1. Cmd+F5 (VoiceOver on), select a line, press ⌥⌘K with Claude Code connected and approved: expect "Sent selection to Claude Code."
  2. Code menu: last row "Send to Claude Code" shows ⌥⌘K with the editor focused. Record what the row does with the Project panel focused (UNKNOWN: the action is on the workspace, the key binding is editor-only).
  3. Right-click in the editor: the row after "AI Actions" reads its label and shortcut.
  4. Claude Code not connected: the full message stays until dismissed.
  5. Connected but not approved: the message names the palette command "zenith ide server: approve connection".
  6. Turn AI off (`disable_ai`): both rows are gone and ⌥⌘K shows "AI features are turned off."

### 0.5 Upstream lines

06.1: 2 (root `Cargo.toml`, UI-54 §6). 06.2-06.8: 0. 06.9: about 4 (one line per env site in `project/src/terminals.rs` + one `project/Cargo.toml` dep) — only if Q2 says yes.

### 0.6 Open questions (owner)

**Answered 2026-12-06 (owner: "yes to all"):** 1 yes (consent prompt after read-only 06.3, before write tools), 2 yes (`/ide` by hand first, 06.9 later only if needed), 3 yes (Gemini CLI a separate item after 06.8). Trigger: colleague's beta.2 report that Claude Code in the terminal cannot see the open file.

1. Consent prompt after read-only 06.3 rather than before? Recommendation: yes — the token file is user-only (`enabled` was off by default here; it is on since 2026-12-09, the consent prompt is unchanged); the prompt lands before any write tool.
2. Auto-connect env (06.9, ~4 upstream lines) or `/ide` by hand? Recommendation: ship 06.2-06.3 first; build 06.9 only if typing `/ide` once per session annoys you.
3. Gemini CLI's own IDE protocol: separate plan item after 06.8? Recommendation: yes; Codex is covered by 06.8.

## Goal

Let external CLI agents (Claude Code, Codex, Gemini CLI) *drive Zenith* the way Claude Code drives PhpStorm/WebStorm today via their MCP servers: read open files, selection, diagnostics, symbols; open files; show diffs for approval.

Note: Zenith already *hosts* agents (Agent Panel, ACP). This feature is the reverse direction: Zenith *serves* context to agents running in a terminal.

## Parity checklist (vs JetBrains MCP server / Claude Code IDE integration)

- [ ] Current file + selection + open tabs (must) — 06.3
- [ ] Diagnostics for file/project (must) — 06.6
- [ ] Open file at line (must) — 06.6
- [ ] Show proposed edit as diff, user accepts/rejects in Zenith (must) — 06.7
- [ ] Find symbol / references / definition via LSP (must) — 06.8
- [ ] Run task / run configuration (later)
- [ ] Search in project (later; agents usually grep)
- [ ] Execute terminal command in Zenith terminal (later)
- [ ] Local history query (after 05) (later)

## Two protocol targets

1. **Claude Code IDE integration** (first, 06.1-06.7): lock file in `~/.claude/ide/` (or `$CLAUDE_CONFIG_DIR/ide/`), local WebSocket speaking MCP, token header, `selection_changed` notifications, `openDiff` etc. Facts and their sources: §0.1.
2. **Generic MCP server** (06.8): streamable HTTP on 127.0.0.1 for any MCP client (`claude mcp add --transport http zenith http://127.0.0.1:<port>/mcp --header "Authorization: Bearer <token>"`).

Both share one JSON-RPC core and one set of tool implementations; the Claude Code names map onto them (UI-54 Decision 9, corrected in §0.1).

## Architecture

- Crate `zenith_ide_server`: one server per local workspace window when `zenith.ide_server.enabled`; binds literal `127.0.0.1`, random port; token in the 0600 lock file (never listen on 0.0.0.0).
- Tools run on the main thread via `AsyncApp` + `WeakEntity<Workspace>`; network threads never touch entities.
- MCP: no `rmcp` in the tree; minimal JSON-RPC reusing `context_server::types` (verified, UI-54 §2).
- Diff approval: `FileDiffView` wrapped in a Zenith Item with Accept/Reject (UI-54 54.7).
- Lock file `workspaceFolders` = visible worktree abs paths so the agent picks the right window.

## Tools

See §0.1 (Claude Code names) and UI-54 Decision 9 (generic names: `get_active_editor`, `get_open_files`, `get_diagnostics`, `open_file`, `open_diff`, `find_definition`, `find_references`, `workspace_symbols`, `get_workspace_folders`). `run_task` / terminal: not in v1 (UI-54 Q4).

## Settings

```json
"zenith": { "ide_server": { "enabled": true, "port": 0, "claude_code_lockfile": true } }
```

`enabled` defaults to `true` (owner 2026-12-09; was opt-in). `port` is the generic HTTP port (06.8); the WebSocket port is always random.

## Security

UI-54 S1-S11 plus §0.3. Localhost only, per-start random token, lock file 0600 in a 0700 dir, Host/Origin checks, path guard incl. private files, `openDiff` only on Accept, consent prompt before write tools, every call logged without contents or token.

## Milestones

§0.4 chunks 06.1-06.9.

## Tests

Literal tables per chunk in §0.4; UI chunks render in "One Light" and "Zenith Dark".

## Risks

- Claude Code IDE protocol is only partly documented (§0.1 UNVERIFIED rows): keep the adapter thin; the 06.2 manual `/ide` check is a merge gate.
- Main-thread access from server threads: all workspace access via gpui async context.
- Selection spam: debounce 100 ms; never send private text. Text from outside the project leaves only for a scratch being selected in, until another item than a terminal becomes active (§0.3).

## Effort

2-3 weeks total; 06.1-06.3 (owner's problem) about 4-5 builder-days.

## Gemini / Codex / agy adapters (2026-12-14 research)

Source: read from source, not run against a real CLI.

### Gemini CLI

| Item | Fact |
|---|---|
| Discovery file | `$TMPDIR/gemini-ide-<uid>/gemini-ide-server-<pid>-<port>.json`. Dir mode 0700, owned by the user, no symlinks. |
| Fields | `port`, `workspacePath` (paths joined by `:`), `authToken`, `ideInfo{name,displayName}`. Zenith writes `zenith` / `Zenith`, never "Zed". |
| Auto-detect | Gemini detects Zed only via `TERM_PROGRAM=="Zed"`. Zenith sets `"zed"`, so `ideInfo` in the file is required. |
| Transport | MCP Streamable HTTP at `http://127.0.0.1:<port>/mcp` with `Authorization: Bearer`. Needs `GET /mcp` SSE for server pushes. |
| Tools | `openDiff{filePath,newContent}` (returns `content:[]` at once); `closeDiff{filePath,suppressNotification}`. |
| Notifications | `ide/contextUpdate` (workspaceState `openFiles` max 10, `selectedText` max 16 KB, cursor 1-based, about 50 ms debounce); `ide/diffAccepted{filePath,content}`; `ide/diffRejected{filePath}`. |
| After Forget | The SDK gets 404 and does not reconnect. The user re-runs `/ide enable`. |

### Codex `/ide`

Reverse-engineered. Unix socket `~/.codex/ipc/ipc.sock`, u32-LE length-prefixed JSON, pull-only `ide-context` request. A closed-source extension normally hosts the router. Low priority.

### agy

No IDE discovery protocol. `agy acp` over stdio may already work in the agent panel (unchecked). MCP via `~/.gemini/config/mcp_config.json`.

### Plan

- 06.8a stays POST-only (`GET /mcp` => 405).
- New chunk 06.8b (Gemini dialect): per-window listener, SSE, discovery file, `contextUpdate`, `openDiff`/`closeDiff` after 06.7c.

### Open owner decisions

| # | Decision |
|---|---|
| G1 | Build 06.8b after 06.8a and 06.7c. |
| G2 | `gemini_cli` default false until the gate passes. |
| G3 | Only `openDiff` / `closeDiff`. |
| G4 | SSE only on Gemini listeners. |
| G5 | Omit `isTrusted`. |
| G6 | Accept returns content; Zenith does not write. |
| G7 | 1 MiB body cap. |
| G8 | Approve test edits (`Call::Ready` gains `Dialect`, `settings_defaults` gains `gemini_cli:false`). |
| G9 | Plan 06 upstream lines would be 6 of 5 if 06.9 is built as written. |

### UNKNOWN until an owner gate

Gemini `clientInfo` / `Origin` / `Host`; exact notification strings; character units; Codex line base; `agy --ide-mcp-port` format.
