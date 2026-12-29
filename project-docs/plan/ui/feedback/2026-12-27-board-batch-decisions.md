# Board batch: owner decisions, 2026-12-27

1. TODO panel: remove the summary row, project row and left strip, as on the board; about 4 tests get new expected values.
2. Next.js: left and right fold the tree; the filter stays on the chips and in the command palette.
3. Next.js: the list becomes a tree; the 3 tests named in the plan get its new literals.
4. Open dialog: `crates/zed/src/zed.rs`, `zenith::prompt_for_open_path_and_open` becomes `zenith::open_project` (one existing line of ours).
5. The Problems panel opens on Current File.
6. Laravel keeps the Views tab.
7. The WordPress, Laravel and Next.js panels open wider for new users, as on the boards; saved widths stay.
8. Project switcher: no "Open Remote…" or "More…"; the switch-window key shows only with exactly one other window; the large button is 13 px with 12 px sides everywhere.
9. Settings: 17 line edits in Zed's files; Reasoning effort and Audio Test use the normal dropdown size; chevron 12 px in the text colour with a 10 px gap; "+N" looks like the file-switch segments; the sub-page header follows the boards and keeps its back arrow; the "Provider" texts wait.

Not asked yet: `fixable: false` in 8 Problems test literals; running `php artisan`; reading names from `.env`; the REST, Blocks and Enqueue tabs.

## 2026-12-28 (owner)

- Builds handed over for testing are production (release) builds, never debug.
- The two row ids in Zed's `settings_ui.rs` may change, so that number and text fields save to the settings file on screen.

## 2026-12-29 (owner): project switcher

- Two open projects with the same folder name: show the path.
- A second project in the same window says "Switch to project", not "Switch to window".
- The first recent project is preselected, as on board 15.

## 2026-12-29 (owner): terminal, from user feedback

- Closing a terminal that is still running a program asks first; an idle one closes at once.
- cmd-shift-t in a terminal reopens the last closed terminal: same folder, tab name and old text, new shell. The text of closed tabs is kept in memory only, until quit. In the editor the shortcut keeps reopening files.
- Both belong to this batch, after the Problems and TODO panels. The warning comes first.
- Plan: `2026-12-29-terminal-close-reopen-plan.md`. Its four questions, all answered yes: (1) quitting and closing a window use the new check too (chunk 4); (2) everything asks except tmux, screen, less, more, man, top and htop, and an idle Claude or Codex asks when its tab closes; (3) Enter stays Cancel here and Quit in the quit question; (4) a tab closed by `exit` can be reopened.
- The lines the plan names in Zed's `pane.rs`, `terminal_view.rs`, `terminal_panel.rs` and `workspace.rs` are approved.

## 2026-12-29 (owner): Intel Mac and Windows

- Intel Mac: in the next update, after the current batch passes its tests, with the updater choosing the file for the Mac's processor. Marked beta until someone has opened it on a real Intel Mac; without a tester it is built but not put on the release page.
- Windows: a project of its own. Plan now, then one trial compile on GitHub, then the owner decides. No release without a tester. No signing certificate yet.

Answers to the plan's four questions (owner, 2026-12-29; plan: `2026-12-29-intel-mac-and-windows-plan.md`):

1. A colleague has an Intel MacBook Pro with macOS 12 (Monterey), the oldest version Zenith supports, and can test. So the switch starts at `beta`, and becomes `yes` after their report.
2. While Intel is on the release page, a failed Intel build holds the release back.
3. On Windows, a project's PHP tools stay off until a sandbox works.
4. Publisher name of the Windows installer: "WP SigmaDevs".
