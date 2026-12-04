# Home sessions from 2026-12-04: work queue (maximum throughput)

Start state: `main` = `develop` = `ui/00-design-tokens` = `8e762bfe4a` (+ docs commits if pushed). Tag `zenith-v0.2.0-beta.1`, CI run `47091202291`. Older queue: `2026-12-03.md`. Status: `project-docs/HANDOFF.md` § 2026-12-03 work machine.

Work straight down the build track. Never idle the planning track: while a builder runs, an Opus planner verifies the next plans (docs only, no cargo). T2 = Opus review before merge. Every chunk: fail-first tests at 1000×700 / 1400×900 / 1000×420 in One Light and Zenith Dark, gates, then the owner's app check before "done".

## Setup (once per session)
1. Home clone `~/GithubProjects/zenith`: `git fetch && git checkout ui/00-design-tokens && git pull --ff-only`.
2. `df -h ~` ≥ 30 GiB; if low, list stale build hashes (fork-findings § 2026-12-03 "Disk") and let the owner delete them.
3. Home env: no `DEVELOPER_DIR` (xcode-select = `/Applications/Xcode.app`); own `CARGO_TARGET_DIR` for that clone; `sccache --stop-server` if `webrtc-sys` fails.
4. To run 2 builders at once: owner adds `{"additionalRoots": ["/Users/radiustheme/GithubProjects"]}` to the clone's `.supercharger.json` and frees ~40 GiB; then a second builder gets its own worktree (`git worktree add -b <branch> ../zenith-<topic>`), sharing `CARGO_TARGET_DIR`.

## Owner (anytime, unblocks later items)
| # | Task |
|---|---|
| O1 | Publish the beta draft after the remote-dev note is added; install the DMG; run the plan 13 QA checklist + today's checks; list issues in `feedback/2026-12-04.md` |
| O2 | Answer UI-09 9.3b (6th upstream site + restart on Revoke; revoke untrusts children — recommended yes/yes) |
| O3 | Answer plan 06 (consent before write tools only; `/ide` first; Gemini later — recommended yes/yes/yes) |
| O4 | Register the "Zenith Settings Sync" GitHub OAuth App (device flow) under wp-sigmadevs before UI-56 56.4 |
| O5 | Say "push" at each release point (B12, B24, B36) |

## Build track (one builder at a time, in order; max 3 items per builder brief)
| # | Item | Tier | Blocked by |
|---|---|---|---|
| B1 | **DONE (published).** Beta draft: add release-notes line "Remote development over SSH downloads Zed's remote server; Zenith's own comes in a later release." | me | CI success |
| B2 | **DONE (`73e36ee49f`).** "Update Zed" → "Update" (`zeta.rs` ~675) | T1 | — |
| B3 | **DONE (`73e36ee49f`).** `#[ignore = "Zenith never starts Zed's updater; block tested in zenith_look::upstream_updater_tests"]` on `auto_update::tests::test_auto_update_downloads` (owner approved) | T1 | — |
| B4 | **IN PROGRESS.** Light-theme pass 2: badge agent/err tones, surface AGENT colours, Welcome amber, search icon colour — contrast ≥ 4.5:1 in One Light | T1 | — |
| B5 | **DONE (`73e36ee49f`).** Terminal Nerd Font fallback: Symbols Nerd Font Mono v3.5.1 (`NerdFontsSymbolsOnly.zip` sha256 `fdca3682534f6f65e1ccb2345b0362ccf67d9b8eca7c8025330946e93e2473bc`, MIT) in `assets/fonts/` + default `terminal.font_fallbacks` | T1 | — |
| B6 | Beta QA fixes from O1 (highest first) | T1/T2 | O1 |
| B7 | UI-13 13.1 `zenith_about` + About window, reads `ZENITH_VERSION` ("dev" fallback) | T1 | — | **done in code, not seen in app** |
| B8 | UI-13 13.2 release-feed + checksum parsers | T2 | — | **done in code** (pure parsers, Opus + security reviewed; security reqs in UI-13 §6b) |
| B9 | UI-13 13.3 GitHub check every 4 h + "Check for Updates…" + "Update available" notice | T2 | B8 | **done in code, not seen in app** (Opus x3 rounds, security, a11y; Install button is "Open release page" until B10) |
| B10 | UI-13 13.5 download → size + SHA-256 + `codesign --verify` → install → restart; downgrade blocked | T2 | B9 | **done in code, not seen in app** (`0adbf0bbda`; Opus + security + a11y round 1, Opus round 2 no MUST). Follow-ups: writability pre-check before download, `detach_now` timeout, version gate needs bundle-mac version stamp before `ZENITH_TEAM_ID` is set |
| B11a | UI-13 13.4 release stamps (tag regex, Info.plist version, ad-hoc version gate): **done in code 2026-12-04** (`a4d4e62aab`, `c4cca9e74c`); never run in a real CI/bundle build | T2 (CI) | done |
| B11b | UI-13 13.6 CI publishes `zenith-remote-server`; remote dev downloads it from GitHub Releases, not Zed | T2 (CI) | owner "go" on CI edit |
| B12 | **Release `zenith-v0.2.0-beta.2`** (or plain `0.2.0` after O1 QA passes) | owner "push" | B7-B10 |
| B13 | UI-55 55.1 kit: `AlertDialog`, `alert_icon`, `alert_colors`, `dialog_surface`, `ZButton::track_focus` | T1 | — |
| B14 | UI-55 55.2 Zenith prompt renderer replaces native alerts (560 px, no cmd-D) | T2 | B13 |
| B15 | UI-55 55.3 `use_system_prompts` default false | T1 | B14 |
| B16 | UI-55 55.4 toast chrome (3 hook lines `notifications.rs`, width 448) | T1 | B13 |
| B17 | UI-55 55.5 nine call sites → `MessageNotification::zenith` | T1 | B16 |
| B18 | UI-55 55.6 Open Project dialog on `AlertDialog` | T1 | B13 |
| B19 | UI-55 55.7 `dialog_surface` on the 7 fork modals | T1 | B13 |
| B20 | UI-09 9.2 restricted banner (all panes) + status item | T2 | — |
| B21 | UI-09 9.3a title-bar badge + popover + Trusted chip | T2 | B20 |
| B22 | UI-09 9.3b "Trusted via <parent>" + Revoke | T2 | O2 |
| B23 | UI-09 9.4 Run/Debug/Rerun gated while restricted | T2 | — |
| B24 | **Release `zenith-v0.2.0` / `0.2.1-beta`** | owner "push" | B13-B23 |
| B25 | UI-07b B1-B3 PhpStorm menu bar (menus, Settings Files submenu) | T1 | — |
| B26 | UI-07b B4-B6 (glyph hook last; B6 before glyph hook) | T1 | B25 |
| B27 | UI-07b B7 live Open Recent | T1 | B25 |
| B28 | Plan 06 security-engineer review of the plan (docs) | Opus | O3 |
| B29 | Plan 06 06.1 crate, settings (off by default), token, lock file 0600 | T2 | B28 |
| B30 | Plan 06 06.2 WebSocket listener, handshake (token, Host, Origin), JSON-RPC; manual `/ide` check | T2 | B29 |
| B31 | Plan 06 06.3 selection push + getCurrentSelection/getOpenEditors/getWorkspaceFolders (**owner item 8 fixed**) | T2 | B30 |
| B32 | UI-56 56.1 crate, envelope, crypto (`ring`, PBKDF2 600k, 12-char passphrase) | T2 | — |
| B33 | UI-56 56.2 collect/strip/classify, secret + value scan | T2 | B32 |
| B34 | UI-56 56.3 decision engine, merge, backups | T1 | B33 |
| B35 | UI-56 56.4 GitHub client, device flow, Keychain | T2 | O4 |
| B36 | **Release** after owner QA | owner "push" | — |
| B37 | UI-56 56.5-56.7 runtime, UI (dialog), extensions list | T2 | B35 |
| B38 | Plan 06 06.4-06.7 status item, consent, diagnostics/openFile, openDiff on Accept | T2 | B31 |
| B39 | UI-10 project switcher / open (P1 done 2026-12-03; plan §0 lists the corrections). Brief A 10.1-10.3, Brief B 10.4-10.5b | per plan | B13, B18 |
| B40a | UI-11 settings pages 11.1-11.3 (P1 done) | per plan | — |
| B40b | UI-11 11.5 "Settings Sync" ActionLink in the Tools page | per plan | B37 (UI-56 56.5) |

## Planning track (Opus, docs only, beside the builder)
| # | Item |
|---|---|
| P1 | Verify UI-10, UI-11, UI-12 plans against code (same method as UI-13/55/09): light + dark tests, real sizes, owner questions |
| P2 | Verify UI-14 onward in plan order, 3 plans per planner run |
| P3 | Re-run the build-status audit after each release (README "Build status") |
| P4 | Keep `project-docs/HANDOFF.md`, fork-findings, ID-MAP and plan 02 hook table current after each merge |

## Not without the owner's word
Signing / notarisation; pushing; tags; deleting caches, worktrees or branches; CI edits beyond B11.
