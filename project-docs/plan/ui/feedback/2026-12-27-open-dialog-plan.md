<!-- Written by the lead-engineer agent (Opus), 2026-12-27. Owner decisions: 2026-12-27-board-batch-decisions.md -->
# P4 plan refresh: board 15, project switcher and Open Project dialog

Read at `3aec534b13`. Nothing was built, run or rendered. Every path starts at `/Users/radiustheme/GithubRepos/zenith/`. "Kit" = `crates/zenith_ui`.

**DECISION: three chunks.**
- **A** is the whole switcher (look and footer).
- **B** is the in-app Open Project dialog with all its states.
- **C** is the new keys and switching the dialog on.

A new upstream line is needed only if the owner says yes to Q9 (1 line). B also edits one line in `zed.rs` that is already ours. Everything is fork-crate UI; a language server or extension cannot do any of it.

**Rule used where boards disagree:** the owner's audit decision Q6, "tokens.css first, then the newest group". So shared kit parts keep their board 52 look: badge 18 px (board 15: 20), field focus halo, plain key hints inside buttons.

---

## Chunk A: switcher (T1, 0 upstream lines)

**Files**
- `crates/zenith_title_bar/src/project_switcher.rs`, `switcher_rows.rs`, `Cargo.toml` (add `ui_input`)
- `crates/zenith_ui/src/badge.rs` (add `Badge::icon`), `button.rs` (only if Q8 is yes)
- `crates/zenith_welcome/src/view.rs:98` (make `row_muted` public)
- new `assets/icons/zenith_window.svg`, used through `icon_path`. The existing `this_window.svg` is a different drawing.

| Part | Board | Code now |
|---|---|---|
| Width | 640 | 320, `project_switcher.rs:170` |
| Filter field | h 30, 12 from top, 10 from sides, radius 6, `--bg-field`, magnifier 14, "Filter projects", one keycap at right | upstream field, "Search projects…" `:599` |
| Section header | total h 25 (8/14/4 padding), 11 px 600 capitals, muted: WINDOWS, RECENT PROJECTS | "Open Projects" / "Recent Projects", `switcher_rows.rs:60,64`; drawn at `:736` |
| Row | h 44, margin 0 4, padding 0 14, gap 10, radius 6, selected `#2a4371` | `ListItem` with 3 lines, from `:747` |
| Avatar | 24, radius 6, 11 px bold | 20, radius 5 (`badge()`, `zenith_title_bar.rs:92`) |
| Name / path | 13 px 600 / mono 12 muted. Window rows have no path line | bold / UI font |
| Right side, recent | grey framework badge, branch icon 12, branch; gap 8, 12 px | branch on a third line `:778`; framework loaded but not drawn |
| Right side, window | green "This window" with a check, or window icon + "Switch to window" + key | none |
| Footer | top border, padding 8 14, gap 10, margin-top 6; 32 px Open…, New Window, Clone…; hint at right | list rows, `switcher_rows.rs:58` |

**Build notes**
- The list adds 4 px above and below itself (`picker.rs:1558`). Use 2 px, not 6, under the field and above the footer.
- Cap the width at the window minus 32 px when the picker is built. The picker's minimum equals its opening width, so a plain 640 overflows windows under about 674 px. Drop the branch first, then the badge, as `Cells` does in `zenith_welcome/src/projects.rs`.
- **UI-10 missed this:** moving focus from the filter to a footer button closes the popup, through `picker.rs:1192` and through our own `on_focus_out` at `:177`. Fix in our crate:
  - give the root its own focus handle and forward its focus to the filter, as `OpenProjectDialog::new` does
  - watch focus-out on that root handle
  - override `has_another_open_menu` to return true while the root contains focus
- Draw the shortcut as one `KeyCap` holding all the glyphs, which is the board's shape. Per the owner's 2026-12-02 answer the real keys show: ⌥⇧⌘K for the switcher, and `↑↓ ↵ ⌘↵` as the hint. Open… and New Window have no key in Zenith, so no cap.
- Framework badge is `Tone::Neutral` here. Welcome uses `f.tone()`; board 15 is grey.

**Reuse:** `render_editor` and row code in `zenith_welcome/src/projects.rs`, `DetectCache`, `Framework::label`, `avatar::badge_for`, `ZButton`, `move_focus`, the `ZenithDialog` Tab bindings.

**Tests that fail today** (set `ui_font_size` 16)
1. Sizes at 1000x700: width 640, field 30, header 25, row 44, avatar 24. Content height is 329 with 1 window and 3 recent rows.
2. Row list is `["# Windows", "app, /code/app", "# Recent projects", "b, /code/b", "c, /code/c"]`.
3. A folder with `artisan` and a branch shows `Laravel` and the branch on one 44 px row.
4. Only the project on screen has "This window".
5. Clicking the three footer buttons records `["workspace::Open", "workspace::NewWindow", "git::Clone"]`.
6. Tab lands on Open… and the popup stays open; Esc closes it and returns focus.
7. In a 600 px wide window the right edge is at most 600.

**Existing tests that change:** four rewrites were approved on 2026-12-02 (`test_arrows_skip_headers`, `test_first_two_rows_dispatch_open_and_clone`, `test_footer_rows_dispatch_remote_and_recent`, `test_search_drops_action_rows_and_empty_sections`). Not covered by that approval:
- `test_recent_row_shows_branch…` and `test_remote_recent_row…`: row numbers only.
- `test_selection_survives…`: needs a new setup, because its "More" row goes away.
- Both tests in `switcher_rows.rs` (`:146-164`): new expected lists.

**Reviewers:** code, accessibility, then ux on a screenshot.

---

## Chunk B: Open Project dialog, look and states (T2: typed paths, a timer, cancelled tasks)

**Files**
- new `crates/zenith_welcome/src/open_dialog.rs`, `open_dialog/{model,view,tests}.rs`
- `open_choice.rs`, `detect.rs`, `zenith_welcome/Cargo.toml` (move `editor` to normal dependencies)
- `crates/zenith/src/zenith.rs:14-17`

**Upstream: 0 new lines, 1 existing hook line changed.** `crates/zed/src/zed.rs:1085`, `zenith::prompt_for_open_path_and_open` → `zenith::open_project`. It is needed because Open… and "Open File…" (`:1108`) pass identical options on macOS, so our code cannot tell them apart. **Needs owner approval.**

There is no in-app dialog today. All values below are new:

| Part | Board |
|---|---|
| Frame | 740 wide, 459 high, radius 12, 1 px border |
| Title | 16 px 600, padding 16 20 10 |
| Path field | h 32, sides 20, folder icon 15, mono 13, keycap ⌘↑ |
| List | h 284, sides 20, radius 8, `#282c34`, padding 4 0 |
| Row | h 24, padding 0 12, gap 8, chevron 12, folder 15 |
| First row | the folder itself, green icon; at right a green "Laravel project" badge and `composer.json` |
| Status line | h 30, 12 px: "Folder found: …" with a green check and grey text, or a red triangle and "… does not exist" |
| Footer | padding 10 20 16; checkbox "Show hidden folders ⇧⌘." as plain text; Cancel Esc; Open ↵ |
| Bad path | red border, 32 px bare folder icon, "No folder at this path", "Check the spelling or pick a folder from the list.", Open off |
| Loading | 5 rows, bars 10 px high, widths 140, 200, 110, 170, 150; clock and "Reading folder… Esc cancels" |
| Not allowed | red border, 28 px lock, "Cannot read this folder", "macOS denied access. Grant Full Disk Access or pick another folder.", status "Open stays disabled until a readable folder is chosen." |

**Build notes**
- Use `zenith_ui::dialog_surface` (`surface.rs:228`) with its own layout. `DialogFrame` and `AlertDialog` have the wrong header and footer. `EmptyState` puts the icon in a tile and wraps the text at 240 px, so draw the empty states inline.
- The kit `TextField` is 26 px, 14 px UI font, with no right-hand slot. Use an `Editor` directly with a mono 13 px style.
- **Two errors in UI-10:**
  - Its `classify` looks for `std::io::Error`, but on macOS `read_dir` returns a `rustix` error (`crates/fs/src/fs.rs:798`), so "Not allowed" would never show. Ask `fs.metadata` after a failed listing instead: folder → not allowed; file → "is a file, not a folder"; nothing → missing; error → not allowed.
  - It marks a path without a final slash as not a folder. List the typed path first; only if that fails, list its parent.
- **Do not use `set_prompt_for_open_path` as UI-10 says.** It would also replace the prompts for remote projects, Open File… and Add Folder, and those need files.
- Show the dialog only when `use_system_path_prompts` is false, so the owner can try it. The default stays.
- Show the loading rows after 150 ms, using gpui's timer. Dropping the task cancels it.

**Reuse:** `DirectoryLister::{list_directory, default_query, resolve_tilde}`, `detect::detect`, `open_choice::route`, `Badge`, `ZCheckbox`, `ZButton`, `Skeleton`. Copy `get_dir_and_suffix` with its tests (private, `open_path_prompt.rs:1261`).

**Tests**
1. 740x459 at 1000x700; at 1000x420 the list shrinks and Open stays inside the window.
2. `/sites/larkspur-shop`, with and without a final slash, lists itself then `["app"]`; `.git` appears only with the box on.
3. `/sites/nope` shows "/sites/nope does not exist" and Open does nothing.
4. The state function returns "not allowed" for a failed listing of an existing folder, and "file" for a file.
5. No loading rows at 149 ms, five at 150 ms, none after the answer.
6. A late answer for an old path does not replace the new one.
7. Enter opens the folder; Esc opens nothing.
8. "Open File…" still gets the system panel.

**Reviewers:** Opus code review (round 1 full, round 2 fixes only), security, performance, accessibility, then ux.

---

## Chunk C: new behaviour (T1)

**Files:** `assets/keymaps/zenith.json`, `open_dialog/*`, `open_choice/dialog.rs` and its tests, `crates/settings_content/src/zenith.rs:169` (our file). **0 upstream lines.**

- Keys in the dialog: ⌘↑ parent, ⇧⌘. hidden folders, ↑↓ move, → go into a row. Bind ⌘↑ and → under `… > Editor`, because the editor has its own. → must pass through unless the caret is at the end of the text.
- "Open in…" prompt: ⌘↵ picks New Window (missing at `dialog.rs:266-275`).
- Switch the dialog on (Q10), only after the owner has tried B.

**Tests:** one per key with literal field text (`/sites/larkspur-shop` + ⌘↑ → `/sites`); → in the middle of the text moves the caret; ⌘↵ makes a second window; the default setting opens our dialog.

---

## Audit and UI-10: done or outdated

- **Done:**
  - popup colour `#2b2d30` and status colours (`dd75e2151b`), popup corner 10 (`e1233c3e52`)
  - recent rows ask where to open (`d675cd5864`)
  - "Open in…" dialog with checkbox and Attach note (`8871b80950`)
  - avatars and Next.js detection (`c79ea952f8`)
- **Still true:** width 320, 3-line rows, no framework badge in the switcher, no in-app dialog.
- **Board overridden, do not rebuild:** the look of the "Open in…" card. Owner feedback of 2026-12-05 and UI-55 set 560 px, 28 px buttons, This Window at the right. The tight popup shadow and the missing title-bar logo are also owner decisions.
- **Outdated in UI-10:** dialog frame, `classify`, install method, skeleton widths, keycaps on the checkbox, "Zenith Dark" as the theme, line numbers.

## Owner questions

| # | Before | Question | Recommendation |
|---|---|---|---|
| 1 | A | The board has no "Open Remote…" or "More…" in the popup. Drop them? | Yes. Both are in the File menu (`bar_items.rs:422,427`). `test_footer_rows_…` is replaced by a test that the popup has only the board's rows. |
| 3 | A | The board shows one other window with ⌘`. What with several windows? | Show the real key, ⌥⌘`, only when exactly one other window is open. "This window" goes only on the project on screen. |
| 8 | A | 32 px buttons: boards 12-16 and 64-70 use 13 px text and at least 12 px sides; the kit has 12 and 10. Change the kit? | Yes. It also changes Welcome and the trust dialog. |
| 2 | B | Width 740, or your earlier 560? | 740. The reason for 560 was a kit limit that `dialog_surface` does not have. |
| 5 | B | A row is selected and you press Enter: what opens? | The folder in the field, as the status line says. → or double-click goes into the row. |
| 6 | B | Half a name is typed? | List matching folders with Open off. Show the empty state only when nothing matches. |
| 7 | B | Open… can pick files and several folders today; the board picks one folder. | Accept. "Open File…" stays in the File menu. |
| 4 | C | Show ⌘↵ on New Window all the time? It changes a test that allows only one visible hint. | Yes, as on the board. |
| 10 | C | How does the dialog become the default? | A new key, `zenith.open_project.dialog`. Turning off `use_system_path_prompts` would also change Save As and Open File. |
| 9 | any time | Picker and kit field text is 14 px, boards 13. One upstream line: `crates/editor/src/editor.rs:12945`. | Yes, as its own small commit; it touches every picker. |

## Build order

1. **A**, then a screenshot. 2. **B**, then the owner tries it. 3. **C**.

- A and B share no source file except possibly `zenith_welcome` (A changes one word in `view.rs`) and `Cargo.lock`, so two worktrees work. Cargo runs stay one at a time, and a second `target/` costs disk.
- Gate per chunk: `cargo test --locked -p <crate>`, one crate per command: `zenith_ui`, `zenith_title_bar`, `zenith_welcome`, plus `zenith_trust` if Q8 is yes. Then `cargo check --locked -p zenith -p zed`, and clippy on the same crates.

**Docs to fix after:** UI-10 (points above), audit row 15 and P4, plan 02 hook table for `zed.rs:1085`.

## Not verified

- Nothing compiled: focus fix, → pass-through, editor style and settings key come from reading code.
- Popup position. The board puts it 4 px under the title bar and about 47 px right of the button; ours is left-aligned and touches the button. Matching needs upstream lines, so I left it. A screenshot decides.
- Pixel heights 25, 329 and 459 are worked out from the CSS and checked against the PNG by eye.
- Whether Esc reaches the dialog from a direct `Editor`.
- Light themes: the board has none.

## Issues

- **RISK** Following UI-10 as written gives a popup that closes on Tab and a "Not allowed" state that never shows. Fix: use this plan; UI-10 not edited.
- **RISK** With no window open, Open… uses upstream's own path (`workspace.rs:940`) and keeps the system panel. Fix: not done, needs an upstream line.
- **RISK** B is the largest chunk. If the builder runs long, split after the model and its tests.
- **NOT DONE** Badge height, focus ring and boxed key hints differ from board 15 on purpose (rule at the top).
- **UNKNOWN** Everything under "Not verified".