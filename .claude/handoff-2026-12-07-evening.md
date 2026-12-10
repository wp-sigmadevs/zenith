# Handoff 2026-12-07 evening (supersedes the three older `.claude/handoff-*.md` for plan 06 / UI-56 state; they are left untouched)

## State
- Branch `ui/00-design-tokens`, HEAD `c559634685` ("feat(settings-sync): 56.4c/d gist calls with T4 checks, Keychain storage").
- Unpushed: 11 commits (`git log --oneline origin/ui/00-design-tokens..HEAD | wc -l`, run 2026-12-07).
- Uncommitted at time of writing (not mine to commit blindly): `assets/settings/default.json`, `crates/settings_content/src/zenith.rs`, `crates/settings_ui/src/{page_data,settings_ui,zenith_pages}.rs`, `crates/zenith_ide_server/src/{tests,ws}.rs`, `crates/zenith_rails/src/zenith_rails.rs`, `crates/workspace/src/security_modal.rs`, `.claude/agent-memory/gpui-ui-engineer/*`, older handoff files.

## Built and reviewed (Opus ship, no MUST open)
| Item | Commit |
|---|---|
| 06.7a pump rework (conn/generation on calls, long waits, stale-generation denial) | `f214e2dbd7` |
| 06.7b openDiff backend, close_tab, closeAllDiffTabs, resolve_new, per-connection wait caps (reviewed twice) | `a653b6bc80` |
| 56.4a GitHub transport, token type, error set, rate gate | `adff28b87e` |
| 56.4b device flow, shared rate gate, interval clamp | `65b59f564f` |
| 56.4c/d gist calls with T4 checks, Keychain storage | `c559634685` |

06.7 tools are not yet listed in `tools/list`; 06.7c lists them. 56.5-56.7 planned, not built. 06.8a, 06.9 not built, blocked behind the `ws.rs` changes.

## In flight when this was written (none of it verified or committed)
1. Handshake subprotocol fix in `crates/zenith_ide_server/src/ws.rs` (see app-check result below).
2. A replacement plan for terminal restore.
3. Rail labels default-off plus a settings toggle (`default.json`, `settings_content`, `settings_ui`).
4. Planning 56.5 and 56.6.

## App-check results so far
- 2026-12-07, first real check of the IDE server: `/ide` printed "Couldn't connect to Zenith." although the server logged "client connected" (handshake gates passed). Lead hypothesis: the `mcp` WebSocket subprotocol is not echoed. Fix in progress, UNVERIFIED. Plan 06 owner gate has not passed.
- Prod bundle from a worktree built (`script/bundle-mac` with `ZENITH_SKIP_REMOTE_SERVER=1`; ad-hoc signed DMG 98 MB, version string 1.32.0 as `ZENITH_VERSION` was unset). Details in `project-docs/docs/guides/fork-findings.md` (2026-12-07 block).
- Everything else built since alpha.10 / 56.x: not seen in an app.

## Pending owner decisions
| Item | Count / what |
|---|---|
| 06.7 | 14 sign-offs (`plan/ui/feedback/2026-12-07-plan06-06.7-brief.md`) |
| 06.8a | O1-O13 (`...06.8-brief.md`) |
| 06.9 | 10 sign-offs (`...06.9-brief.md`) |
| 56.4 | D7 keychain test change (split; bad-token rows assert via `GithubToken::parse`) |
| 56.4 | C4: `find_gists` stops at 10 pages (1000 gists); changing it needs owner sign-off |

## Standing rules
- Push only on the owner's word, as its own command. Agents never push.
- Sonnet builds; Opus plans, security, T2 reviews. Never Fable.
- Gates are run by the orchestrator, unpiped, with real exit codes (rc) quoted.
- Never commit `crates/workspace/src/security_modal.rs` or `.claude/agent-memory`.
- Before any test/clippy/bundle run: `df -h ~` >= 30 GiB. See `CLAUDE.md` for the rest.

## Recommended order
1. Land and verify the handshake subprotocol fix (gates, then re-run `/ide` in a real app).
2. Owner answers the 06.7 sign-offs; build 06.7c with the preconditions in `plan/06-ide-mcp-server.md` §0.4 (06.7 entry).
3. Settle the rail-labels default-off change and terminal-restore plan.
4. Plan and build 56.5/56.6 after the D7 and C4 decisions (carry-over list in the 56.4 brief).
5. 06.8a and 06.9 after the `ws.rs` changes settle and sign-offs are in.
