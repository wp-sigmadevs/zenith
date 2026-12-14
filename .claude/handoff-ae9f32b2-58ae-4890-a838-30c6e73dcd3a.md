## Handoff (deep) — Zenith — 2026-12-14 night (local branch `sync/beta4-local`, NOT pushed)

Supersedes the earlier text of this file. Standing rules: push only on the owner's explicit word as its own command ("push", "push and go"); agents never push; commit named paths (`git commit --only`, `git add` new files first); Sonnet builds, Opus plans/reviews T2, never Fable; I rerun gates unpiped and check rc (zsh: `${pipestatus[1]}`); every fix test-first with a sabotage run (cp backup to scratchpad, trap restore, `cmp`; must FAIL not fail to compile; a hang = fail); UI "done" needs a render else UNKNOWN; `df -h ~` >= 30 GiB before cargo; never `cargo clean`; `gh -R wp-sigmadevs/zenith`. Home env: `export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`. Push only `ui/00-design-tokens` (owner rule); this work sits on the scratch branch until the owner decides. Autopilot (full) ended 04:27 or earlier, re-enable only if asked.

### State of `sync/beta4-local` (all local, unpushed; base `ui/00-design-tokens` `2e265ad6c1` + `f4464257b2`)
- `d0c9fa5b27` merge of `origin/sync/upstream-9c4be02` (beta.4 prep). Second half (merging `upstream/main` `b30d01564e`, +48 commits) ABORTED: 16 conflicts, upstream `2b464f8cac` moves GPUI to its own repo, our fork carries ~2000 lines in `crates/gpui` (`app.rs`, `window.rs`) + `gpui_apple` (Bangla). Owner decision needed (see below).
- `4c453bc4f9` sync-log row; `b98c4356c9` + `f7945a837b` glyph audit (chord skip, unbind blocks in `assets/keymaps/zenith.json`, KNOWN 81 -> 64 by arithmetic, not recounted); `7bf1df2ff4` HANDOFF §2/§4.
- `bbf386797c` docs: plan 06 "Gemini / Codex / agy adapters (2026-12-14 research)" + G1-G9 table; 06.8 brief dep refs fixed.
- `7e21b61977` 06.8a-1 `http.rs` gate + `read_request` (T2, R1 security review: ship; fixes in the same commit).
- `a1ea15f42b` 06.8a-2 `ws::session` extraction (`conn` 4th arg; HTTP conns = `(1<<63)|n`), `http::serve`, session table (8, LRU), Router, Duplex, drain-before-close, bounded inbox (`Shared::send`), `rpc::is_notification`, leading CR/LF -> 400. R1 (code + security) fixed; R2 security: ship. `d6e53583ad` pins inbox bound `INBOX+1` exactly.
- Gates on `d6e53583ad` (after the last edit, unpiped): fmt rc=0, `cargo nextest run -p zenith_ide_server` 304/304 rc=0, `cargo clippy -p zenith_ide_server --tests -- -D warnings` rc=0; `cargo check -p zenith` rc=0 at `a1ea15f42b` (only tests/docs changed after).
- NOTHING calls `http::serve` yet (06.8a-3 wires it).

### Next, in order (owner said "go as you recommend")
1. **06.8a-3 (M)**: `server.rs` (`Running` optional WS part + `http: Option<{port,_serve}>`; sync want = `enabled && (claude_code_lockfile || mcp_http)`; restart on `(claude_code_lockfile, mcp_http, port)` change; token Global + file, removed on quit only if content matches), `lockfile.rs` (`write_private(dir,name,bytes)` / `remove_private(path, expected)`; owner == `getuid()` check), `status.rs` ("IDE: N agent(s) connected", `HttpError`), setting `mcp_http` in `crates/settings_content/src/zenith.rs` + `zenith_ide_server.rs`, `settings_defaults` test `mcp_http:false`. MUST also: ONE shared connection-number counter from `Running` across WS and HTTP (R1 security 5/10: HTTP conn numbers restart at `HTTP_CONN|0` per `serve`; a transport-only restart without `end_diffs` could let a new session reuse an old session's number and affect its diffs). Add the 7 missing socket rows with the real pump: `http_consent_pending_holds`, `http_deny`, `http_forget_revokes`, `http_too_many_held`, `http_ping_while_tool_waits`, `http_oversize_then_ok`, `http_concurrent_sessions_same_id`. Opus R1 + security-engineer + accessibility-engineer (status text). Consider R2 trims: HTTP `INBOX` 8 (264 MiB ceiling -> ~72 MiB), `drop(message); drop(request)` before `answer.await`. Open: should DELETE/eviction cancel already-queued tool calls (owner decision).
2. **06.8a-4 docs (S)**; then fix the 06.8 brief (`check` returns `Result<usize, Refusal>`; O3 note about 06.8b).
3. **06.8b Gemini adapter** (needs owner G1-G9, esp. G9: plan 06 upstream lines 6 of 5 if 06.9 built as written; allow 6 or cut 06.9 to one call site). 06.8b-3 (Gemini `openDiff`) needs 06.7c merged and a re-plan after reading `open_diff.rs`. Plan, sizes, test table and 9 sabotage runs are in the lead-engineer report (plan 06 new section holds the facts; re-run lead-engineer to regenerate the test table if needed).

### Owner decisions pending (none blocking 06.8a-3)
- GPUI: option 1 keep in-tree + merge the other 47 upstream commits selectively (skip `2b464f8cac`); option 2 separate gpui fork repo; option 3 stay on first merge (my rec: 3 then 1).
- Glyph audit: remaining KNOWN rows; `gpui_macos` hook (`platform.rs:351` `find_or_first` -> `find` with `mode=full`, ~48 rows); real bug: under JetBrains keymap, cmd-6 opens Diagnostics not Zenith Problems (unbind in `zenith.json` has no effect: JetBrains keymap loads after).
- Hook-count rule for `terminal_element.rs` (replaced line = 1, my rec, vs counting `-` lines = 8); ZWJ/ZWNJ exemption in the filename refusal (rec yes); build the refusal even if probe shows no injection (rec yes); per-project `disable_ai`; Code-menu greying on remote workspaces; push `sync/beta4-local` into `ui/00-design-tokens`.
- Gemini: G1-G9 in plan 06 section.

### Owner-only checks still outstanding (nobody has done them)
- DMG from CI run `49277188999` (success, head `f7da4d798d`): Bangla red-dot repro `printf 'আমার\e[31m.\e[0mtxt\n'`, Open Recent, menu bar, Run labels, F3 bookmarks, ctrl-shift Run keys, Search Everywhere / Recent Files / Find in Files, Send to Claude Code, VoiceOver steps (plan 06 chunk 06.10, UI-07b).
- Claude Code probe P1-P11: script + README at `/private/tmp/claude-501/s/172021584041/scratchpad/ide_probe.py` (stdlib; may be cleared by reboot; copy into the repo if wanted). Settles `LINE_BASE`, `EMPTY_SELECTION`, the filename refusal (T2 plan exists: `mention_path`, `MENTION_BAD_NAME`, tests F1-F14, sabotage S1-S5), plan 06 §0.1 row.
- After DMG: Bangla R1-R3 (plan: all code in new `crates/terminal_view/src/terminal_element/zenith.rs`, `terminal_element.rs` hook lines 6 -> 5), click-to-move cursor in terminal prompt.
- Gemini gate (when 06.8b exists): `gemini` in a Zenith terminal -> `/ide enable` -> consent -> selection -> openDiff Accept/Reject -> Forget (needs `/ide enable` again, SDK does not re-init after 404) -> `ls -l "$TMPDIR"/gemini-ide-$(id -u)`; record real clientInfo, Host, Origin.

### Research facts (read from source, not run; full list in plan 06 new section)
Gemini CLI: documented; discovery file `$TMPDIR/gemini-ide-<uid>/gemini-ide-server-<pid>-<port>.json` (dir 0700, `ideInfo` zenith/Zenith, never "Zed"; `TERM_PROGRAM=zed` lowercase fails its auto-detect); MCP Streamable HTTP + Bearer + GET `/mcp` SSE; `ide/contextUpdate`, `openDiff`/`closeDiff`. Codex `/ide`: reverse-engineered Unix-socket router, low priority. agy: `agy acp` over stdio may already work in the agent panel (unchecked); MCP via `~/.gemini/config/mcp_config.json`.

### Known RISKs
- Blank line before the request line now gets 400 (RFC allows tolerance; every response is `Connection: close`).
- Refusal drain holds a connection slot up to 1 s; 64 KiB drain cap; same-user DoS (token holder) accepted in the brief's Risks; disconnect of a waiting POST not noticed.
- `terminal_element.rs` upstream hook budget 6 vs 5 (pre-existing).
- Stale IDE diagnostics (`text_system.rs:1418`, `editor_tests.rs:53320`, "unlinked file", `Head` Debug) were not reproduced by cargo; `cargo check -p zenith`/clippy are clean. If `cargo check -p zed --tests` fails after the sync merge, investigate.
- Secrets-scanner warnings on subagent output = test fixtures (fake bearer token strings), not real secrets.

### Worktrees / leftovers
- Local branch `worktree-agent-a8caac8c51a6ef136` (3 commits not patch-equivalent) not deleted; needs the owner's word. `.claude/agent-memory` files stay uncommitted. Scratchpad has sabotage leftovers only.

### Reproduce
`cd ~/GithubProjects/zenith && export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer && cargo nextest run -p zenith_ide_server` (304), `cargo clippy -p zenith_ide_server --tests -- -D warnings`, `cargo check -p zenith`; scratch-branch full gate was `cargo nextest run -p zed` (153 + 1 skipped incl. `zenith_glyph_audit`).

### Resume With
Read this file + `CLAUDE.md`. Ask the owner for DMG/probe notes and the pending decisions (one line each). Then start 06.8a-3: Opus plan is not needed beyond the 06.8 brief + the connection-counter note above; Sonnet builder (`agentic-integrations-engineer`), then my unpiped gates, Opus R1 (security-engineer + code-reviewer), fixes, R2, commit named paths. Do not push without the owner's word.
