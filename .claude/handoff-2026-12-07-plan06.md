## Handoff: Zenith plan 06 (IDE/MCP server) and UI-56 56.4, 2026-12-07 (`~/GithubRepos/zenith`, branch `ui/00-design-tokens`)

Supersedes the two older plan 06 handoffs (`handoff-e17051ea-...md`, `handoff-plan06-2026-12-06-evening.md`; both stay). Where they disagree with this file, this file wins.

### State at HEAD `d2c88e01b8`
- Plan 06 chunks 06.1-06.6 built 2026-12-06 (crate `zenith_ide_server`); details and hashes in `project-docs/plan/06-ide-mcp-server.md` and `project-docs/HANDOFF.md` section 2.
- The `.git` privacy fix is DONE: `4a34ab4f0f` ("paths the project scan excludes are private to every tool"). The older handoffs call it unfinished or "in progress": that is wrong.
- `d2c88e01b8` (2026-12-07): default `private_files` gained `auth.json`, `.npmrc`, `.netrc`, `.htpasswd`, `id_rsa`, `id_ed25519`.
- `project-docs/plan/README.md` row 06 now reads 🔨 (was ⬜).

### Local-only commits (NOT pushed)
`1b18e13831`, `a98179febc`, `028ddc9865`, `0e36073fec`, `d2c88e01b8`. Push only on the owner's word, as its own command.

### Briefs (all under `project-docs/plan/ui/feedback/`, status PLANNED)
| File | Chunk |
|---|---|
| `2026-12-07-plan06-06.7-brief.md` | 06.7 `openDiff` with approval + close_tab, closeAllDiffTabs, checkDocumentDirty, saveDocument (steps 06.7a-e) |
| `2026-12-07-plan06-06.8-brief.md` | 06.8a plain MCP over HTTP (Codex); 06.8b navigation tools and 06.8c IDE Server page follow |
| `2026-12-07-plan06-06.9-brief.md` | 06.9 auto-connect env in Zenith terminals (two steps, 06.9a/b) |
| `2026-12-07-ui56-56.4-brief.md` | UI-56 56.4 GitHub device flow + gist client |

### Owner sign-off lists pending
06.7: 14 items. 06.8a: O1-O13. 06.9: 10 items. 56.4: 8 items. Each list has a recommendation in bold at the end of its brief. Nothing is decided until the owner answers.

### App check pending
Nothing in 06.1-06.6 has run against real Claude Code. The owner is building a release `Zenith.app` from worktree `.worktrees/prod-build` at `d2c88e01b8` (started 2026-12-07). When it is ready, run the manual gate in plan 06 section 0.4 (06.2 `/ide` gate, 06.5c gate, 06.6 status) and record results in `project-docs/docs/guides/fork-findings.md` (real `Host`/`Origin` headers, `clientInfo.name`, severity casing, `/ide` cwd/pid filtering). Do this BEFORE 06.7c.

### Builders in flight (uncommitted; check `git status` and `git log` first)
- 06.7a pump rework (a call waiting on the user must not occupy the pump; connection + revocation generation on every `Call::Tool`; `zenithTestWait` test tool). Working tree shows modified `crates/zenith_ide_server/src/{server,tools,ws,tests,zenith_ide_server,open_file_tests,selection_tests}.rs` and new `waits.rs`, `waits_tests.rs`.
- 56.4 step A (UI-56). The working tree showed no UI-56 files when this was written: its state is UNKNOWN; confirm with the builder or `git status`.
Neither has passed gates or review yet. Run gates yourself (real exit codes) before any review.

### Recommended order
1. Finish 06.7a: gates, then Opus T2 review (security-engineer + code-reviewer), commit named paths.
2. Owner runs the app check on the release build; record findings.
3. Owner answers the 06.7 sign-off list; build 06.7b, then 06.7c/d (after the app check).
4. 56.4 after its sign-offs (8 items); steps by the brief, Opus security review each.
5. 06.8a after 06.7 merges (it extracts `ws.rs`); 06.9 last (optional, about 4 upstream lines, owner sign-offs).
6. Docs: plan 06 section 0.4 lines for 06.7 ("plan being written", `.git` "In progress") and `project-docs/HANDOFF.md` section 2 ("06.7 plan NOT written yet") are stale; update when the next docs pass runs.

### Standing rules
- Push only on the owner's word, as its own command; agents never push.
- Sonnet builds; Opus plans, security work and T2 reviews; never Fable.
- Gates with real exit codes, run after the last edit, unpiped (zsh: do not read rc through `| tail`).
- Never commit `crates/workspace/src/security_modal.rs` (formatter-only, unrelated) or anything under `.claude/agent-memory/`. Commit named paths only (`git commit --only`).
- Env: `CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=$PWD/target`; `df -h ~` at least 30 GiB before test/clippy/bundle runs.
