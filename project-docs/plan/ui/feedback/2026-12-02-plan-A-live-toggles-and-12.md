# Plan: A (live feature toggles) and item 12 spike (2026-12-02)

Owner decision: "do A now and B next". This plan was written by Opus lead-engineer, read-only, at `0d8840ec0f`. Nothing in it has been compiled.

## A. Tools-menu features apply live, so the restart notice goes away

Today, toggling a feature writes its setting (`zenith_menus.rs:130-143`). Every row with `restart == true` (`tools.rs:93-181`, 22 rows) then shows "Restart Zenith…" (`zenith_menus.rs:150-166`).

| Chunk | Feature(s) | What is fixed only at startup today | Change | Est. |
|---|---|---|---|---|
| A1 | navbar | status item only when `init` sees the feature on (`zenith_navbar.rs:69-84`) | always add it; draw nothing when off | 0.5 d |
| A2 | templates, search | `init` returns early (`zenith_templates.rs:68-79`, `zenith_search.rs:131-150`) | always register; the settings observer sets or removes `zenith_search::Active` | 1.25 d |
| A3 | todo | panel added once per workspace (`zenith_todo.rs:146-151`) | add or remove it on settings change | 0.5 d |
| A4 | wordpress, laravel, nextjs | turning on is live; turning off leaves the panel and index | turning off removes the panel and drops the index | 0.5 d |
| A5 | scratches, editor_menu | attached when the editor is created (`zenith_scratches.rs:231-238`, `editor_menu.rs:437-442`) | always attach; check the setting when used | 0.75 d |
| A6 | inspections | attached when created (`zenith_inspections.rs:1235-1250`) | always register; check the setting when used | 0.75 d |
| A7 | islands, rails | globals set once (`zenith_rails.rs:47-104`) | set or remove the globals in the observer, then refresh windows | 1.5 d |
| A8 | deploy, external_libraries | probably already live | tests only | 0.25 d |
| A9 | cleanup | the "restart" doc comments in `settings_content/src/zenith.rs` | `restart` flags false; only **look** keeps the notice | 0.25 d |

- **Total:** about 6 days.
- **Upstream lines:** 0.
- **Each chunk's test:** change the setting after `init` and assert the effect. Every such test fails today.
- **Look stays restart-only:** it uses global editor hooks.

## Item 12 (B), design after the spike

- **New crate:** `zenith_terminal`.
- **Settings:**
  - `zenith.terminal.persistent_sessions` (default false);
  - optional `tmux_path`.
- **Missing tmux:**
  - look in `/opt/homebrew/bin`, `/usr/local/bin`, `/usr/bin`, then PATH, using `tmux -V` in the background;
  - if tmux is not found, show a one-time "brew install tmux" notice and start a plain shell.
- **Hooks:** 4 of 5. Plus an appended block in `terminals.rs`.

  | Hook | What it does |
  |---|---|
  | `Cargo.toml` (×2) | adds the crate |
  | `project/src/terminals.rs:331` | wraps the terminal settings; also turns off `detect_venv` for wrapped shells |
  | `agent_panel.rs:2255` | agent terminals are not wrapped |
- **Command (argv, no `sh -c`):** `tmux -L zenith -f <data_dir>/tmux.conf new-session -A -s z-<hash8(cwd)>-<n> -c <cwd>`.
  - Remote terminals and terminals with no cwd are left as they are.
- **Reattach:** each restored tab takes the lowest detached session for its folder, otherwise max+1.
  - A stable id per terminal was rejected: it needs 7 of 5 hooks.
  - Matching by folder never loses a session. It can only swap tabs that share a folder.
- **Kill on close:**
  - the `Pane` event `RemovedItem` for a `TerminalView` starts the check;
  - if the view is gone one tick later, it was a close, not a move;
  - then run `kill-session -t =<name>` (exact match).
  - Quit and reload never kill.
  - A "Kill Detached Sessions" action is added.
- **Chunks:** 12.1 (setting and detection), 12.2 (hook and argv), 12.3 (reattach and kill).
  - Tier T2.
  - Security and performance reviewers.

**UNKNOWN:**
- whether closing a window removes items one by one, which would kill that window's sessions. The 12.3 tests must cover this;
- the exact `detect_venv` off variant;
- the `remove_global` API;
- the upstream fallback for the editor menu.

**RISK:**
- the `-L zenith` socket is shared by the dev and release builds. Consider `-S <data_dir>/tmux.sock`;
- the environment is frozen when the tmux server starts;
- scrolling enters tmux copy mode;
- the macOS GUI PATH may not include Homebrew.

**Corrections to `2026-12-02-plan-batch2-and-12.md`:**
- the reload notice is at `zenith_menus.rs:150-166`;
- the hook goes in `create_terminal_shell_internal` (`:331`);
- the hook count is 4, including `agent_panel`.
