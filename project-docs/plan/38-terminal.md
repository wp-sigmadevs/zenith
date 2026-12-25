# 38 — Terminal Parity

Status: ⬜ not started. Facts verified against fork @ b4130a774e.

## Goal

Close the JetBrains terminal gap with config first, upstream PR for what config cannot do.

## What exists

- 24-bit colour via alacritty.
- ANSI palette comes from the theme (`theme/src/styles/colors.rs:277`).
- Font settings: `settings_content/src/terminal.rs:125`.
- No OSC 133 anywhere: `TerminalBackendEvent` (`terminal.rs:725-739`) has no prompt event, and alacritty checkout `4c12966` lacks "133".

## Plan (config only)

- Audit Driftwood `terminal.ansi.*`.
- Add a Symbols Nerd Font asset (assets auto-load: `assets/src/assets.rs:49-62`). Check licence and size first. Put the font fallback in `zenith_look`, not `default.json`.
- Autosuggestions come from user shell plugins: zsh-autosuggestions, fzf, atuin; fish has it natively.
- OSC 133 shell scripts ship in `zed-kit`.
- Agent CLIs (Claude Code, Gemini CLI, Codex) run via Zed ACP agents + tasks + plan 06 + plan 22 M4.

## Restore (built 2026-12-07: chunks A and B)

Zed restores every saved terminal at launch, so every shell starts at once even with the panel closed; that makes startup laggy. Setting `zenith.terminal.restore` (code default `when_opened` since 2026-12-08; it was `off` from 2026-12-07 to 2026-12-08):

| Value | Behaviour |
|---|---|
| `off` | The saved layout is not read; editor-area terminals fail to deserialize and are dropped (one error log line each). Saved terminals are not restored. An open terminal panel still starts ONE fresh shell at launch (`finish_restoration` / `set_active` -> `add_terminal_shell`, as upstream); a closed panel starts none. |
| `when_opened` (default) | Tabs and splits come back at once as display-only placeholders showing one dim line ("Restored · shell starts when you open this tab · <folder>"). Since 2026-12-25 the tab each pane shows starts its shell at launch, also in a closed panel (`start_visible_tabs`), so it is ready when the panel opens (not in a project with an untrusted folder: there every tab waits); the first focus of any other tab starts its shell in the saved folder (`create_terminal_shell` then `TerminalView::set_terminal`, the task-rerun pattern); a failed spawn writes the error into the tab. An unopened tab saves its folder and title under its new item id, so it keeps them across the next restart. |
| `at_startup` | Zed's behaviour. |

Code: `crates/terminal_view/src/zenith_restore.rs` (logic and tests), hooks in the plan 02 table. Unset means `when_opened`, except under `cfg(test)` or the `test-support` feature, where it means `at_startup` so Zed's restore tests run unchanged (`mode_or`). Known limits: after a failed spawn, focusing the tab again never retries (close and reopen the tab); with `when_opened` the active editor-area terminal still starts at launch because it is focused (so does the active panel tab when the panel is open). Not built: chunk C. Rendered result unchecked until the owner runs the table in the handoff.

## Upstream PR (human-owned, uncertain)

Command blocks and jump-to-prompt: alacritty `osc_dispatch` → `TerminalBackendEvent::PromptMark` → `ScrollToPrevPrompt` / `ScrollToNextPrompt`. Listed in plan 16 A2.

## Not building

Terminal completion menu; command-block copy-output.

## Owner decisions pending

- OSC 133: upstream-only, or a fork patch?
- Autosuggest from shell plugins only?

## Effort

Config part: days. PR part: not estimated.
