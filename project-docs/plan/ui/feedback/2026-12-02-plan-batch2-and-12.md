# Plan: feedback items 6, 7, 8, 12 (2026-12-02)

This plan covers items 6, 7, 8 and 12 of [2026-12-02.md](2026-12-02.md). It was written by Opus lead-engineer, read-only, against `0562872da2`.
- **UNKNOWN** marks a point that has not been checked yet.
- Owner decisions go in the **Decision** lines.

## Item 6: Merge project windows (T1, small)

**Facts**
- `use_system_window_tabs: false` is set at `assets/settings/default.json:629`.
- The actions already exist:
  - `window::{ShowNextWindowTab, ShowPreviousWindowTab, MergeAllWindows, MoveTabToNewWindow}` at `crates/platform_title_bar/src/system_window_tabs.rs:18-26`. Merge is enabled only when more than one tab group exists.
  - `workspace::ActivateNextWindow` / `ActivatePreviousWindow` at `workspace.rs:408-410`. No key is bound to them.
- The upstream Window menu holds only Minimize and Zoom (`crates/zed/src/zed/app_menus.rs:294-302`). macOS adds the list of open windows itself (`setWindowsMenu`); this has not been seen in the app yet (UNKNOWN).

**Chunk 6.1** (`zenith_menus`, `zenith.json`; 1 line in default.json)
1. Set `use_system_window_tabs` to `true`.
2. Add these to the Window menu, built by action name:
   - Next Project Window
   - Previous Project Window
   - Merge All Project Windows
3. Keys: ⌥⌘\` → next, ⇧⌥⌘\` → previous.

**Tests**
- `test_window_menu_has_project_window_items`
- `test_system_window_tabs_default_on`
- Run the `workspace`, `title_bar`, `platform_title_bar` and `zed` tests, because a default changes.

**Risks**
- macOS may add duplicate "Merge All Windows" / "Show Tab Bar" items. If it does, drop ours.
- The upstream tab strip is drawn whenever there is more than one tab. Check it with islands.

**Decision**: tabs on by default? Use PhpStorm keys? Recommended: yes and yes.

## Item 7: This Window / New Window / Attach (T1, small)

**Facts**
- Already built:
  - File → Open and the switcher's "Open…" row show `OpenProjectDialog` (`crates/zenith_welcome/src/open_choice.rs:117-215`).
  - Setting `zenith.open_project.window` takes `ask | this_window | new_window | attach`.
  - "Don't ask again" and the "Confirm Window" reset both exist.
- The gap: **recent rows** in the title-bar switcher open directly and skip the prompt (`crates/zenith_title_bar/src/project_switcher.rs:505-524`). This is UI-10 Q4.
- The prompt is also skipped when a choice was remembered, or when `default_open_behavior: "new_window"` is set.

**Chunk 7.1** (`project_switcher.rs` only, 0 upstream lines)
- Recent rows call `open_choice::open_with_choice`.
- ⌘↵ still opens a new window without asking.
- Remote rows and open-window rows are unchanged.

**Tests**
- `test_recent_row_asks_where_to_open`
- `test_recent_row_remembered_attach_adds_worktree`

**Decision**: should a recent row ask even in an empty window? Recommended: no, open it here.

## Item 8: Dark top bar; bigger labelled rail icons (T1, medium)

**Facts**
- The title-bar colour is the theme's `title_bar_background` (`platform_title_bar.rs:113-123`).
- gpui has a single global theme, so one bar cannot use a different theme.
- If only the background is made dark, the upstream project-name and branch text (`title_bar.rs:818`, `:1022`, `:1059`) stay dark grey on dark in light themes.

**Escalation** (pick one):
- **(a)** Dark only in dark themes. This changes nothing for light themes.
- **(b)** Dark in every theme, plus Zenith text colours on the project name and branch. This costs 2 more hooks in `title_bar.rs`. **Recommended.**
- **(c)** A "Zenith Light" theme with a dark bar. Other light themes keep a light bar.

**Chunks**
- **8.1 Rails** (`zenith_rails`): `IconSize::Medium` icons with an XSmall label under each, controlled by the setting `zenith.rails.labels` (default true until 2026-12-07, now false). `RAIL_WIDTH` becomes about 60 px.
  - Test: `test_rail_buttons_show_labels`.
- **8.2 Title-bar icons**: Zenith buttons use `IconSize::Medium`.
- **8.3 Dark bar**: setting `zenith.title_bar.dark` (default true). `zenith_look` patches the title-bar keys of the active theme when the theme or settings change. It must never observe `GlobalTheme`, or the patch would retrigger itself in a loop.
  - Test: `test_dark_title_bar_in_light_theme`.

**Risks**
- Long labels ("Structure", "Notifications") get cut off.
- Wider rails take room from the editor on small windows.
- Needs accessibility and performance reviewers.

**Decision**:
- Choose (a), (b) or (c). Recommended: (b).
- Keep one rail width when labels are off? Recommended: yes.

## Item 12: Terminals survive reload/restart (T2, large)

**Facts**
- "Reload" is `workspace::Reload` (`workspace.rs:460`, `:12439-12475`). It is a full app restart.
- Zenith's restart notices send users to it (`zenith_menus.rs:131`).
- Restore starts a new shell in the saved folder (`terminal_view/src/persistence.rs:279-285`). No process survives today.

**Design**
- New crate `zenith_terminal`, with the setting `zenith.terminal.persistent_sessions` (default false).
- One inline hook in `project/src/terminals.rs` `create_terminal_shell`.
- When the setting is on and tmux is found, the shell runs as:
  - argv `tmux -L zenith -f <data_dir>/tmux.conf new -A -s zenith-<hash8>-<n> -c <cwd>`;
  - no `sh -c`;
  - its own socket, so the user's own tmux sessions are never touched.
- Tasks are never wrapped.
- **Restore**: list the detached sessions once, in the background, and hand them out in order. A new tab takes the highest number + 1.
- **Closing**: closing a tab kills its session. Quitting or reloading keeps it.
- **No tmux**: show a notice ("brew install tmux") and start a plain shell.
- `tmux.conf`: status bar off, mouse on, titles on, 50k history, extended keys.

**Chunks**
- **12.0** Opus spike: the `create_terminal_shell` signature, restore ordering, and how to tell a closed tab from an app quit.
- **12.1** Setting, tmux detection, notice.
- **12.2** Hook and command builder.
- **12.3** Restore mapping and kill on close.

Every chunk gets fail-first tests. Security and performance reviews are required.

**Upstream touches**: 3 of the 5 allowed (Cargo.toml ×2, `terminals.rs` ×1). Possibly 4, if restore needs a `terminal_view` hook.

**Risks**
- The working folder is tracked from the tmux client, not the shell inside it.
- Scrollback lives in tmux, so the wheel enters tmux copy mode.
- The tab title may show "tmux".
- The environment is frozen at the time the tmux server starts.
- Sessions are left behind after a crash. A "Kill Detached Sessions" action is needed.
- On macOS, the GUI PATH may not include Homebrew.

**Workaround today, with no code** (all tabs share one session):
`"terminal": {"shell": {"with_arguments": {"program": "/opt/homebrew/bin/tmux", "args": ["new", "-A", "-s", "main"]}}}`

**Decision**:
- Use Zenith's own `tmux.conf`, ignoring `~/.tmux.conf`? Recommended: yes.
- Kill the session when its tab is closed? Recommended: yes.

## Fixes to the feedback doc
- Item 7: the setting already exists as `zenith.open_project.window`; don't add `open_project_target`. The fix is: switcher recent rows go through `open_with_choice`.
- Item 6: macOS supplies the list of open windows. Next/Previous reuse existing workspace actions.

## Owner decisions (2026-12-02: "all as recommended")
- 6: window tabs on by default; ⌥⌘\` and ⇧⌥⌘\` for next and previous project window.
- 7: switcher recent rows ask where to open. An empty window opens there without asking.
- 8: option **(b)**: a dark title bar in every theme, with the project name and branch text recoloured (2 more `title_bar.rs` hooks approved). The rail keeps one width when labels are off.
- 12: deferred to UI-35 (see `UI-35-terminal.md`).
