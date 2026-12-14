## Handoff (deep) — Zenith — 2026-12-15 (branch `ui/00-design-tokens`)

Supersedes the two older `.claude/handoff-*.md`. Standing rules unchanged: push only on the owner's explicit word as its own command; agents never push; commit named paths (`git commit --only`, `git add` new files first); Sonnet builds, Opus reviews T2, never Fable; run gates unpiped and check rc; every new test gets a sabotage run (cp backup, trap restore, `cmp`; must FAIL not fail to compile; hang = fail); UI "done" needs a render else UNKNOWN; `df -h ~` >= 30 GiB before cargo; never `cargo clean`. Home env: `export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`. Autopilot (full, session scope) was turned on 2026-12-15 ~23:10 for 8 h; re-check with `/sc-autopilot status`.

### Done
- Merged `sync/beta4-local` into `ui/00-design-tokens` (ff-only), pushed (`origin` at `ff254ba1c3`, owner said "push"), deleted the local branch. `worktree-agent-a8caac8c51a6ef136` was already gone.
- 06.8a-3 committed locally: `d7369729af` (16 files, +1964/-160), NOT pushed. Wires `http::serve` into `crates/zenith_ide_server/src/server.rs`: setting `mcp_http` (default false), HTTP token Global + private file, `lockfile.rs` `write_private`/`remove_private`, `status.rs` texts, `ws::Conns` shared numbering + `split()` per-listener caps, listener handover on same-port restart, symmetric start (`Started{running,ws_error,http_error}`), new `http_server_tests.rs`, consent/deny/Forget end-to-end rows in `consent_tests.rs`. Detail: `project-docs/docs/guides/fork-findings.md` "2026-12-15", `project-docs/HANDOFF.md` §2 row "06.8a MCP over HTTP".
- Engineering notes + HANDOFF §2/§4 updated (this brief's commit). Brief `project-docs/plan/ui/feedback/2026-12-07-plan06-06.8-brief.md` status text and upstream-lines note corrected.

### In Flight
- Nothing half-built. 06.8a-4 (docs: plan 06 status, HANDOFF, brief fix: `check` returns `Result<usize, Refusal>`, O3 note about 06.8b) not started; owner said "go" is the gate between steps.
- `d7369729af` + the docs commit of this handoff are local only.

### Decisions Made
- Per-listener caps, shared numbering only (security R1 SHOULD): an HTTP flood must not lock out the Claude Code WebSocket.
- Token kept only for a reused listener; port change = new token (security LOW, a local user squatting the old port could capture a still-valid token).
- `applied` always `Some(key)` while something runs; cleared when nothing runs (code R2 MUST then R3 MUST).
- DELETE/eviction behaviour left as is: up to INBOX+1 queued messages still dispatch, then waits cancel and the diff closes unapplied; a call already executing is not interrupted (doc comment on `Shared::end` corrected, no code change). Owner has not decided otherwise.
- Merged unreviewed: the R3 fix (`if self.running.is_none() { self.applied = None; }`) had no 4th Opus pass (T2 cap 3). Verified by main-session gates and my own sabotage (removing it fails `http_port_in_use` and `a_lock_file_that_failed_alone_is_tried_again_after_the_fix`). Stated in the commit body.

### What Failed
- "Always set `applied`" alone (R2 fix): removed lock-file self-recovery (stuck on "IDE server error" after the user fixes `~/.claude/ide`). Caught by code R3, fixed.
- First builder pass: restart on a fixed port got `AddrInUse` (old listener dropped asynchronously). Fixed by listener handover.
- Sabotage that only touched one of two `conns.split()` calls, or one of two head-limit guards, did not fail (redundant guards): sabotage both.

### Blockers
- Owner-only checks still nobody has done: DMG from CI run `49277188999`; Claude Code probe P1-P11 (`/private/tmp/claude-501/s/172021584041/scratchpad/ide_probe.py`, may be gone after reboot); real Codex/Gemini HTTP client against `mcp_http`; VoiceOver announcement of status changes (gpui has no live-region API).
- Owner decisions unanswered (asked at session start, not answered): GPUI split (my rec: option 3 then 1), `gpui_macos` glyph hook, `terminal_element.rs` hook-count rule, Gemini G1-G9 incl. G9, "Send to Claude Code" toast for HTTP-only agents, DELETE/eviction cancelling running calls. None blocks 06.8a-4.

### Worktrees
- none (only the main checkout). Local branches `develop`, `main`, `ui-07b-b4-r3` (merged) left alone.

### Files Touched
- `crates/zenith_ide_server/src/{server,ws,http,lockfile,status}.rs`, tests (`http_server_tests.rs` new, `consent_tests.rs`, `http_serve_tests.rs`, `status_tests.rs`, `tests.rs`), `zenith_ide_server.rs`, `Cargo.toml` (+`paths`), `Cargo.lock` (+1), `crates/settings_content/src/zenith.rs` (+9/-2), `assets/settings/default.json` (+14, inside the fork's `"zenith"` block).
- Docs: `project-docs/HANDOFF.md`, `project-docs/docs/guides/fork-findings.md`, the 06.8 brief.

### Measurements
- nextest `zenith_ide_server`: 304 (start) -> 324 -> 334 -> 339 -> 340 passed, all rc=0, ~6 s run. `settings_content` 58, `settings` 52 passed. Builder sabotage count: 28 + 13 + 7 + 3 runs, each restored with `cmp`.
- Disk: 64 GiB free at the last gate.
- Env limits changed: HTTP `INBOX` 32 -> 8 (ceiling ~264 MiB -> ~72 MiB; >9 simultaneous POSTs on one session get "busy").

### Rejected — do not rebuild
- One shared connection cap across WS and HTTP: held POSTs (8 sessions x `MAX_HELD` 16 = 128 > 64) or an unauthenticated flood lock out the WebSocket; shipped version splits caps.
- Retrying the lock file on every settings change while HTTP runs: each retry restarts the run (drops sessions, approvals, diffs; port 0 changes port).
- Keeping the HTTP token across a port change: another local uid can bind the freed old port and capture the bearer.

### Dead ends
- Editor diagnostics (`conns`/`ws_port` dead code, `Conns::open`, `VisualContext as _`, `text_system.rs:1418`, `editor_tests.rs:53320`) are stale/test-only: `cargo check -p zenith` and clippy `--tests -D warnings` were clean.
- Reviewers have no cargo; their "not run" notes are not findings.

### Open questions
- UNVERIFIED: does VoiceOver announce `Role::Status` changes in this gpui? (manual step in a11y review).
- UNVERIFIED: that a project `.zed/settings.json` cannot enable `mcp_http` (security reviewer believes only the global value counts; not re-read in this tree).
- UNVERIFIED: `cargo check -p zed --tests` after the sync merge; full workspace tests.
- UNVERIFIED: real HTTP clients (Codex/Gemini) against the server; the Gemini discovery-file facts are read from source, not run.
- Who pushes `ui/00-design-tokens` unprompted (4 earlier occurrences, see memory zenith-push-rules): today the only push was mine, at the owner's word.

### Reproduce
`cd ~/GithubProjects/zenith && export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer && cargo nextest run -p zenith_ide_server` (340), `cargo clippy -p zenith_ide_server --tests -- -D warnings`, `cargo check -p zenith`, `cargo nextest run -p settings_content` (58). Final-fix sabotage: remove lines `if self.running.is_none() { self.applied = None; }` in `server.rs` `sync`, run `cargo nextest run -p zenith_ide_server a_lock_file_that_failed_alone http_port_in_use` (both must fail), restore from backup.

### Resume With
Read this file + `CLAUDE.md`. Ask the owner for the DMG/probe notes and the pending decisions (one line each), and whether to push `d7369729af` + the handoff commit. Then 06.8a-4 docs (S) and the 06.8 brief fix; 06.8b Gemini needs G1-G9 first. Do not push without the owner's word.

### Start With
none (no guard fired unexplained, no rebase in flight). `/sc-autopilot status` if long unattended work is planned.
