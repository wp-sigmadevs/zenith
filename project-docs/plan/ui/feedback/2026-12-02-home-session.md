# Home session guide (2026-12-02 evening)

Branch `ui/00-design-tokens`. Work machine state was pushed before leaving.

## 1. Start
```
cd ~/GithubRepos/zenith && git fetch && git switch ui/00-design-tokens && git pull
df -h ~        # need >= 30 GiB free before any cargo run
```

## 2. Prompt to paste
```
Zenith, branch ui/00-design-tokens. Build UI-08 Welcome, starting with chunk 8.1.
Plan: project-docs/plan/ui/UI-08-welcome.md — read its "Verification 2026-12-02 (Opus)"
section first; owner answers are recorded there (Q2/Q3/Q4/Q8 decided). Follow the
plan's builder prompt one chunk at a time (8.1 → 8.5): Sonnet builds, fail-first tests,
`cargo check -p zenith` after every commit, `df -h ~` >= 30 GiB before cargo, commit
locally, never push. After each chunk: Sonnet T1 review, then give me a
"Do this | It should" table and wait for my "go".
Also read project-docs/plan/ui/feedback/2026-12-02-home-session.md (open feedback, rules).
```

## 3. Order of work
| # | Work | State |
|---|---|---|
| 1 | UI-08 Welcome 8.1 → 8.5 | All verified ready (none built yet) |
| 2 | Open feedback below | Waiting; do only when asked |
| 3 | UI-09 Trust dialog (T2: Opus review + security review) | Verified; 9.1-9.4 ready, 9.5 waits on Q1 |
| 4 | UI-10 Project switcher / Open | Verified; all chunks ready |

## 4. Open feedback from the afternoon (not yet in `2026-12-02.md`)
| Problem | Cause / decision | Next step |
|---|---|---|
| Merged window tabs show only one project; Next/Previous Tab do nothing | Upstream bug: `SystemWindowTabController` is filled once at window creation (`crates/gpui/src/window.rs:1725`) and never re-read after a native macOS merge; the tab row falls back to the current window (`crates/platform_title_bar/src/system_window_tabs.rs:399`). Also `gpui/src/app.rs:759` vs `:785` can overwrite a tab group. | Owner chose **A**: Opus plan for a resync from `tabbedWindows` (append block to `gpui/src/app.rs` + one-line calls), then build |
| Rail labels clip ("Proble") | The 9-character limit was an estimate | Test the measured text width, not a character count; shorten what does not fit |
| Search everywhere box is dark in light themes | Not investigated | Make it follow the theme |
| WordPress tools notification blends into the background | Ours has no title, icon, accent or shadow | One shared toast to the mockup: `project-docs/mockups/claude-design-v3/g9-components/g9.css:159-162` (360 px, border, shadow, 3 px colour strip, icon, bold title, muted text) |
| Title-bar logo mark | Owner: wasted space, removed (do not add back, even though the board shows it) | Done |
| Dark title bar | Off by default (owner, option A) until the title bar is rebuilt from the mockup; upstream items stay dark-on-dark when on | Done |
| Splash screen has no on/off option | Owner 2026-12-02: add a setting to show or hide it. `crates/zenith_splash` (plan 34) has no setting today | New setting `zenith.splash.enabled` (default true), read before the splash window opens; a test that `false` opens no splash window. Small T1 chunk |

Live security bug to fix in UI-09 9.1: the "trust parent folder" checkbox can trust a different parent than it shows, because `trust_path_input` is filled only in `new` (`crates/workspace/src/security_modal.rs:365`) and not in `refresh_restricted_paths` (`:511`).

## 5. Rules that saved or cost time today
| Rule | Why |
|---|---|
| One builder in the main clone at a time; a worktree only for work on other files, deleted right after merge | Builders share `target/` and wait on each other anyway |
| `df -h ~` >= 30 GiB before cargo. If low and no cargo runs: delete `target/debug/build/*/*` folders older than ~5 h (`find target/debug/build -mindepth 2 -maxdepth 2 -type d -mmin +300`) | Freed 71 GiB (29 → 101). `target/debug/incremental` only gives 4-8 GiB and grows back |
| `cargo check -p zenith` after every commit | Tests and clippy enable `test-support` and hid an app build break (item 10) |
| Look at the running app before "done" on UI work | Label clipping and the dark search box passed every test |
| Measure sizes in tests; never estimate text width | The 9-character label guess was wrong |
| New session per chunk, `/sc-handoff` at the end | Long sessions make every call expensive |
| No python `open(p, "w")` in-place edits | It truncated `dock.rs` to 0 bytes once |
| Settings files under `~/.config` are edited by the owner; Claude gives the exact text | A guard blocks it; a tmux setting broke the terminal (tmux not installed) |
| Push only on the owner's "push", after `git show --stat` | Agents never push |

## 6. Launch the dev build
Cmd+Q every Zenith, then `~/GithubRepos/zenith/target/debug/zed ~/GithubRepos/zenith`.
The macOS menu bar says "zed" only for this dev binary; the DMG says Zenith.
