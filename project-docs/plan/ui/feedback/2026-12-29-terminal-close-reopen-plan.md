# Plan: ask before closing a busy terminal tab (A), reopen a closed one (B)

Facts read from source @ `44055808e0`. No cargo or LSP was run, so nothing here has been compiled. Points I could not confirm are marked **unverified**.

## DECISION
- **A:** one guard inside `Pane::close_items`, the function behind every user close. It asks one question per close request. It reads the process fresh, not from the cache.
- **B:** handle the existing `pane::ReopenClosedItem` action inside the terminal. That needs no new action and no keymap edit. cmd-shift-t is bound only at `default-macos.json:750`; the `Terminal` context, `zenith.json` and the macOS JetBrains map leave it free. The menu bar's "Reopen Closed Tab" then follows focus too.
- **Reuse:** `placeholder()` and `start_shell()` (`zenith_restore.rs`), `put_text_above`, and the `quit_guard.rs` names and ignore list.
- **Not built:**
  - restarting the program, or a Resume Session offer in a reopened tab
  - detecting background or suspended jobs
  - asking in remote projects (only the local `ssh` process is visible)
  - asking on Windows, except for tasks
  - reopening task tabs (rerun the task instead)

**Buckets:** both are fork code; a language server or extension cannot reach tabs or the pty. **Upstream overlap:** none in `settings_content/src/terminal.rs` or zed.dev/docs/terminal.

## WHAT HAPPENS TODAY
| Case | Today |
|---|---|
| Close a tab, program in the shell | Never asks. |
| Close one running task tab | Closes silently. `is_dirty` is true (`terminal_view.rs:1861`), but `save_item` asks only when the item can be saved (`pane.rs:2376`); terminals cannot (`item.rs:296`, `terminal_view.rs:1872`). |
| Close 2+ running task tabs, or tabs with a bell | Asks "Do you want to save changes to the following files?" with an empty list (`pane.rs:1988`). |
| Quit, restart, close window, close project | **Already asks** since 2026-12-09, whatever `confirm_quit` says: `workspace.rs:3897` → `:3907` → `quit_guard::check`. Callers: `multi_workspace.rs:615`, `:1940`, `:2159`; `workspace.rs:12766`. |
| Switch project | AI on: the old project stays loaded, shells keep running, no question (`multi_workspace.rs:1456-1468`). AI off: opening another project replaces it and asks (`:2159`). |
| Quit with one task running in the editor area | **Does not ask.** `quit_guard::classify` skips it, assuming upstream asks; upstream asks only for 2+ (`workspace.rs:4185`). |

**Recommendation:** keep window, quit and project closing out of A. Fix their gaps in chunk 4 only if the owner agrees (Q1).

## A. DESIGN

**When a tab counts as busy** (new `Terminal::running_program`, checked in this order):
1. Task tab: busy only while `TaskStatus::Running`. Name = task label. Also works in remote projects.
2. Remote project, placeholder without a shell, or exited shell: not busy.
3. The front process group (`tcgetpgrp`) is the process we spawned: idle.
4. The front process is a shell with only flags and no `-c`: idle. This covers macOS `login` → `-zsh` and nested shells. `bash deploy.sh` is busy and named "deploy.sh"; today's `is_shell` calls it idle.
5. The arguments of the front process cannot be read (sudo, `top`, or a pipeline whose first program ended): busy, also when it is a shell. It is named by its file, or not at all where that cannot be read either.
6. `tmux screen less more man top htop`: not busy, same list as the quit guard. vim, ssh and Claude are busy, also an idle Claude.

- **Cost:** one ioctl plus a two-pid refresh per closing tab, on the main thread. `saved_text_reader` already does the same. Performance reviewer should confirm; I estimate well under 1 ms, unmeasured.
- **Name:** `foreground_process_command_from_argv`, then two fallbacks: file name of a full path, first word of a retitled process ("npm run dev" → npm). Today both cases give no name, so the quit guard treats them as idle. That npm retitles itself this way is **unverified**.
- **Claude's name:** use "Claude" when an agent title is present, `AgentKind::detect` matches, or the name is only digits and dots.

**Dialog:** `window.prompt`, drawn by the existing `ZenithPrompt` / `zenith_ui::AlertDialog` (`zenith_look/src/dialogs.rs`), warning level, no detail text. Buttons `["Cancel", "Close"]`: the first is Enter and the primary; Esc and cmd-. also cancel.

| Case | Text |
|---|---|
| One program | `npm is still running. Close and stop it?` |
| Same program, several tabs | `npm is still running in 2 tabs. Close and stop them?` |
| Different programs | `3 programs are still running: npm, vim, Claude. Close and stop them?` |
| More than three names | `5 programs are still running: npm, vim, php and 2 more. Close and stop them?` |
| Unknown name | `A program is still running. Close and stop it?` |
| Several, all unknown | `2 programs are still running. Close and stop them?` |

Names go through `sanitize`, max 32 characters. Unknown ones count in "and N more".

**Behaviour**
- Cancel keeps every tab of that request, idle ones too. The question comes before any file-save question.
- One question per window, stored by `WindowId`. Requests arriving before it is drawn join it (Close All Items and Panes starts one per pane), deduplicated by tab id. A request while it is open is ignored.
- The program ends meanwhile: the question stays; Close closes the tab. The tab itself ends meanwhile: the answer does nothing.
- `exit` never asks (rules 2 and 3).
- `SaveIntent::Skip` (forced close) never asks.
- Setting: reuse `zenith.terminal.confirm_quit_with_running`; extend its doc comment to "or a terminal tab".

**Files**
- `crates/terminal/src/{zenith_saved_text,pty_info}.rs`: `running_program(is_shell) -> Option<RunningProgram { name, argv }>`, and the front process with argv. Both go in existing Zenith blocks.
- New `crates/terminal_view/src/zenith_agent_tab/close_guard.rs`: `check`, `message`, `Questions`. Registered in `zenith_agent_tab::init` next to `ZenithCloseGuard`. It honours the `TestForeground` override.
- `crates/workspace/src/pane.rs`, block after `:10032`: `pub struct ZenithTabCloseGuard(pub fn(&[Box<dyn ItemHandle>], &mut Window, &mut App) -> Option<Task<bool>>)` and `zenith_confirm_close`.

## B. DESIGN

**Remember.** New `crates/terminal_view/src/zenith_reopen.rs`; `init` watches every `Pane` for `Event::RemovedItem`.
- Subscribe with `App::subscribe`, not `subscribe_self`: the handler reads panes, and a pane in mid-update panics.
- Moved tabs also emit `RemovedItem`. Skip the tab if any centre or terminal-panel pane still holds it.
- Skip task tabs, read-only terminals, and panes that are neither centre nor terminal panel (debugger, agent panel).
- Keep: workspace and pane (weak), panel or centre, folder, custom name, text (read in the background).
- Folder of an unstarted placeholder comes from `PendingShells`, its text from `SavedText.above`.
- New `Terminal::closed_text_reader`: like `saved_text_reader`, but also for a shell that got no command. In a full-screen program it first calls alacritty's public `swap_alt()`, safe only because the tab is gone.

**Limits:** 20 tabs for the whole app, oldest dropped. Per tab 1,000 rows and 512 KiB, cut at a line start. At most 10 MiB.

**Reopen**
1. Take the newest entry of this workspace. None: do nothing, and do not pass the action on.
2. Check the folder in the background. If gone, use `default_working_directory` and add a dim line: `The folder <path> no longer exists. This shell started in <path>.` Without this the shell silently starts in the app's own folder, because alacritty ignores a failed `chdir`.
3. Add a placeholder with name, old text and the usual "Restored · date" line. Focus starts the one shell.
4. Pane: the original if still in the layout, else the panel's active pane or the active editor pane. Show the panel if hidden.

- A terminal in the agent panel (`show_workspace_actions == Some(false)`) passes the action on, as today.
- A tab closed by `exit` can be reopened.

**Secrets**
- Closing still deletes the file. Closed text is never written to disk.
- A reopened tab is an open tab again, so its text is written under its new id, but only while `restore_text` is on.
- "Clear saved terminal text" also drops all kept text. A tab marked `paused` keeps none.
- `clear` works by itself: only what the tab still holds is kept. Hidden passwords (sudo) are never echoed; typed or printed secrets are kept as shown.
- Clean folder paths with `clean_saved_text` before printing. `placeholder()` prints the raw path today; fix it here too.

**Known limit:** closing the only terminal moves focus to the editor, so the next cmd-shift-t reopens a file.

## UPSTREAM TOUCHES
| Feature | Place | Why |
|---|---|---|
| A | `pane.rs` `close_items`, before `dirty_items` (`:1977`) | `if !zenith_confirm_close(..).await { return Ok(()); }` (3 lines formatted) |
| A | `pane.rs:1982` filter | also require `can_save` or `can_save_as`, so the empty save question never follows ours |
| B | `terminal_view.rs` | `mod zenith_reopen;`, `zenith_reopen::init(cx);` in `init`, one `.on_action(..)` in `render` |
| B | `terminal_panel.rs` `render` | one `.on_action(..)`, for focus on the pane rather than the terminal (tab menu) |

A = 2 touches (4 lines), B = 4 lines; both within 5. The guard and the `:1982` fix are upstream PR candidates.

## STEPS
| # | Chunk | Tier | After | Check |
|---|---|---|---|---|
| 1 | `terminal`: `running_program`, `closed_text_reader` | T1 | – | `cargo test -p terminal --lib zenith_saved_text` |
| 2 | A: `pane.rs`, `close_guard.rs`, setting comment | T2 (shared state) | 1 | `cargo test -p workspace --lib pane::` and `cargo test -p terminal_view --lib zenith_agent_tab` |
| 3 | B: `zenith_reopen.rs`, `zenith_restore*.rs`, hooks | T2 (secrets, shared state) | 1; commit after 2 | `cargo test -p terminal_view --lib zenith_re` |
| 4 | Only if Q1 is yes: quit guard uses `running_program`, counts editor tasks, same filter at `workspace.rs:4143` | T2 | 2 | as 2, plus `-p workspace --lib close_guard` |
| 5 | Docs | T0 | 3 | – |

- All chunks: `CARGO_INCREMENTAL=0`, then `cargo check -p zenith` and `./script/clippy -p <crate>`.
- Parallel: chunk 1 and the `pane.rs` part of 2 (different crates). Chunks 2 and 3 share no file but share a crate, so run them in sequence in one checkout. No overlap with the current builders' files.
- Reviewers: 2 = code, performance, accessibility, ux screenshot. 3 = code, security.

## TESTS
Existing helpers: `env`/`add`/`title`/`TestForeground` (`quit_guard.rs`, make `pub(super)`); `with_old_text`/`type_command`/`close_tab`/`shown_text`/`files`/`saved_for`/`settle` (`zenith_restore.rs` tests, so B's rows go there); `init_remote_test`, `load_default_keymap` (`terminal_view.rs`); `add_labeled_item`, `assert_item_labels` (`pane.rs`).

| # | Row | Expected | Red when |
|---|---|---|---|
| 1a | Type `sleep 60` in a real `/bin/sh -i` | name `sleep`; before typing `None` | function missing |
| 1b | Type `/bin/sh deploy.sh` | `deploy.sh` | plain `is_shell` used |
| 1c | Type `/bin/sh -i` | `None` | flag rule removed |
| 1d | Names: `["npm run dev"]`, `["/usr/bin/vim","a"]`, `["node","/x/bin/npm","run"]`, `["日本"]` | `npm`, `vim`, `npm`, none | fallbacks removed |
| 1e | `closed_text_reader`, no command typed | the text; `saved_text_reader` gives `None` | command check kept |
| 1f | Same, under `\033[?1049h` | text from before, no `fullscreen` | `swap_alt` removed |
| 2a | `message` table | the six texts above, literally | wording changes |
| 2b | npm, panel and centre, Cancel then Close | tab stays, then goes | hook removed |
| 2c | `-zsh` in front | no question, closes | shell filter removed |
| 2d | Close All, Others, Left, Right with 3+ npm tabs | exactly one question | asked per tab |
| 2e | Two running `sleep 60` tasks, Close All, answer Close | no second question | `:1982` filter removed |
| 2f | Two editor panes, Close All Items and Panes | one question, both close | joining removed |
| 2g | Close the same tab again while asked, Cancel | one question, tab stays | open check removed |
| 2h | Real shell, type `exit` | closes, no question | rules 2 and 3 removed |
| 2i | Tab removed while asked, answer Close | no panic, other tabs stay | hook removed |
| 2j | Idle Claude (`✳`) / `tmux` | asks "Claude is still running…" / closes | idle skipped / list removed |
| 2k | Remote project with `ssh`; setting off; `SaveIntent::Skip` | no question | that check removed |
| 2l | `BUTTONS` | `["Cancel", "Close"]` | order swapped |
| 2m | `pane.rs`: guard answers no | `assert_item_labels` unchanged | hook removed |
| 3a | Close a named tab, press cmd-shift-t in a terminal | same pane, name and folder; text starts `second old\nR\u{2063}estored · `; live shell | feature missing |
| 3b | Close two, press twice | newest first, then older | queue order |
| 3c | A file was closed, no terminal was; press in a terminal | no file opens | action passed on |
| 3d | Terminal and file closed; press in the editor | the file opens | handled at workspace level |
| 3e | Original split is gone | opens in the panel's active pane | fallback removed |
| 3f | `move_item`, then press | nothing reopens | move check removed |
| 3g | Close, `finish()` / reopen, `finish()` | no file / `saved_for` = old text | text written on close / write missing |
| 3h | ClearSavedText after closing, or before closing | tab returns without old text | clear not wired |
| 3i | Folder deleted | shell in project folder, dim line shown | check removed |
| 3j | 21 closed; 600 KiB text | 20 kept; ≤ 512 KiB, starts at a line | limits removed |
| 3k | Closed in project A, press in project B | nothing | workspace filter removed |
| 3l | Task tab closed / agent-panel terminal focused | not remembered / a file reopens | that check removed |
| 3m | Closed by `exit` | reopens | exits skipped |

## RISKS
- The process can change between the read and the answer. The question is only a warning, so accepted.
- `max_tabs` closes old editor tabs through `_remove_item` and never asks (`pane.rs:1835`). Off unless set; not covered.
- "Reopen Closed Tab" in the menu of a terminal tab **in the editor area** may still reopen a file, because the menu focuses the pane first (`tab_menu.rs:320`). **Unverified**; check on screen.
- Merge hot spot: `close_items`.

## OWNER QUESTIONS
1. **Quit and window closing already ask, but miss cases:** one task running in the editor area, sudo, `bash script.sh`, programs started by full path, probably npm. Use the new check there too? *Recommend yes (chunk 4).* An idle Claude still would not ask at quit, because its tab comes back with Resume Session.
2. **Which programs ask when a tab closes?** *Recommend:* an idle Claude or Codex asks, since closing ends the session; tmux, screen, less, more, man, top and htop do not.
3. **Enter = Cancel here, but Enter = Quit in the quit question (your choice, 2026-12-08).** *Recommend:* leave both.
4. **Can a tab you closed by typing `exit` be reopened?** *Recommend yes.*

## PLAN DOC FIXES
- `project-docs/plan/38-terminal.md`: new section "Closing and reopening tabs"; its status still says "not started" although Restore is built.
- `project-docs/plan/02-fork-architecture.md`: hook rows for `pane.rs`, `terminal_view.rs`, `terminal_panel.rs`.
- `project-docs/plan/16-upstream-and-extensions.md`: A2 table, the two PR candidates.
- `project-docs/docs/guides/fork-findings.md:577`: correct the quit guard's coverage; add that moved tabs emit `RemovedItem` and that `chdir` failures are ignored.
- `project-docs/HANDOFF.md` §2, the next release notes, and the doc comment in `settings_content/src/zenith.rs:94`.
