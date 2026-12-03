# Home sessions 2026-12-04 and 2026-12-05: next steps

Start state: `main` = `develop` = `ui/00-design-tokens` = `8e762bfe4a` (+ docs `8b99db68c6` if pushed). Tag `zenith-v0.2.0-beta.1`, CI run `47091202291`. Full queue: `2026-12-03.md` in this folder. Status: `project-docs/HANDOFF.md` § 2026-12-03 work machine.

## Before anything (both days)
1. Home clone `~/GithubProjects/zenith`: `git fetch && git checkout ui/00-design-tokens && git pull --ff-only`.
2. `df -h ~` ≥ 30 GiB. If low, list stale build hashes (fork-findings § 2026-12-03 "Disk") and let the owner delete them.
3. Home env: no `DEVELOPER_DIR` (xcode-select = `/Applications/Xcode.app`); own `CARGO_TARGET_DIR` for that clone; `sccache --stop-server` if `webrtc-sys` fails.
4. One builder at a time in the main clone. Docs-only Opus planners may run beside it. Agents never push.

## Day 1 (2026-12-04): beta follow-up and small fixes

| # | Task | Who | Done when |
|---|---|---|---|
| 1 | Check CI run `47091202291`; add to the draft release: "Remote development over SSH downloads Zed's remote server; Zenith's own comes in a later release." Publish. | me, then owner | Release published, DMG downloads |
| 2 | Install the beta DMG; run the plan 13 QA checklist plus today's items (Welcome, light theme, lens, splash, hints, title-bar click, search box, Check for Updates shows the GitHub notice) | owner | Issues listed in a new `feedback/2026-12-04.md` |
| 3 | Small fixes, one builder: "Update Zed" → "Update" (`zeta.rs` ~675); `#[ignore = "…"]` on `auto_update::tests::test_auto_update_downloads` (owner approved); badge agent/err tones and Welcome amber readable in One Light (contrast ≥ 4.5:1 tests) | Sonnet builder, T1 review | gates green, review no MUST |
| 4 | Terminal Nerd Font fallback: bundle Symbols Nerd Font Mono v3.5.1 (`NerdFontsSymbolsOnly.zip` sha256 `fdca3682534f6f65e1ccb2345b0362ccf67d9b8eca7c8025330946e93e2473bc`, MIT) under `assets/fonts/`, default `terminal.font_fallbacks` | Sonnet builder | font test + settings tests green; owner sees Powerlevel10k icons |
| 5 | Beta QA fixes from #2 (highest first) | builder | per item |

## Day 2 (2026-12-05): version, updates, dialogs

| # | Task | Who | Done when |
|---|---|---|---|
| 6 | UI-13 13.1: `zenith_about` crate + About window, reads `ZENITH_VERSION` (fallback "dev"); 13.2 release-feed + checksum parsers (T2, Opus review) | Sonnet builder, Opus review for 13.2 | About shows the stamped version in a locally stamped build |
| 7 | UI-13 13.3: GitHub check every 4 h + menu "Check for Updates…" + "Update available" notice (T2) | builder, Opus review | tests per plan; no install yet (13.5 later) |
| 8 | UI-55 55.1 kit (`AlertDialog`, `dialog_surface`, `ZButton::track_focus`) → 55.2 Zenith prompts replace native alerts (T2) → 55.3 default → 55.4 toast chrome | builder, Opus review for 55.2 | light + dark tests at 1000×700 / 1400×900 / 1000×420 |
| 9 | If time: UI-09 9.2 banner/status and 9.3a badge (T2) | builder, Opus review | per plan |
| 10 | Release candidate: when 6-7 are in and #2 issues are fixed, tag `zenith-v0.2.0-beta.2` (or plain `0.2.0` after the owner's QA) | owner says "push" | draft release |

## Owner decisions needed (ask at the start of day 1)
- UI-09 9.3b: accept a 6th upstream site (~50 lines appended to `trusted_worktrees.rs`) and a restart on Revoke? Revoke also untrusts projects inside the folder? (Recommended: yes, yes.)
- Plan 06 IDE server: consent prompt only before write tools (06.5)? `/ide` first, auto-connect later? Gemini later? (Recommended: yes, yes, yes.) Then a security-engineer review of plan 06 before 06.2.
- Parallel builders: add `{"additionalRoots": ["/Users/radiustheme/GithubProjects"]}` (home path) to the clone's `.supercharger.json`?
- UI-56 56.4: register the "Zenith Settings Sync" GitHub OAuth App when UI-56 starts.

## Not before the owner says so
Signing / notarisation; pushing anything; deleting caches or worktrees.
