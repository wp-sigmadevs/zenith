# UI-33 — Scratches

| | |
|---|---|
| Boards | v3 `g5-panels/34-scratches.html` + `.png` (notes: `g5-panels/NOTES.md` §34) |
| Feature plan | project-docs/plan/04-scratches.md (new, list, rename, trash, reveal, run, settings built); project-docs/plan/39-external-libraries.md (a) (project-panel node built) |
| Depends on | UI-00, UI-01 chunks 1.3 (`Badge`), 1.2 (`KeyCaps` via 1.1). The Run tool window with Rerun/Stop/Clear and "Process finished with exit code" is UI-48. Breadcrumb "Scratches › PHP › scratch_3.php" is UI-04. Status-bar "Scratch · not in project" is UI-05. Toasts look is UI-18. |
| Tier | T1 (UI; the run path already exists and is unchanged) |
| Size | S, 2 chunks, about 5 builder-hours |
| Upstream lines | 0 (edits in the fork-owned file `crates/project_panel/src/zenith_libraries/scratches_node.rs`, created by plan 39; no upstream-authored line changes) |
| Crates | `zenith_scratches`, `project_panel` (fork module `zenith_libraries/scratches_node.rs` only) |

Verified against `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. `c.` = `cx.theme().colors()`, `T::` = `zenith_ui::tokens::`. Paths without a crate are in `crates/zenith_scratches/src/zenith_scratches.rs`.

## 1. Target (what the board shows)

1. **Project tree** (left island, rows 24 px): after `External Libraries`, a `Scratches` node (doc icon) with language folders `PHP`, `JavaScript`, `Shell`, `HTTP` (each with a muted count `1` at the right), and files `scratch_3.php` (selected), `scratch_1.php`, `scratch_2.js`, `scratch_4.sh`, `scratch_5.http`.
2. **Context menu** on `scratch_3.php`: `＋ New Scratch File…  ⌘⇧N`, `▶ Run  ⌃R` (highlighted), separator, `✎ Rename…`, `🗀 Reveal in Finder`, separator, `🗑 Move to Trash` (red icon). Menu 26 px rows, radius 10, `--shadow-pop`.
3. **Editor** tab `scratch_3.php`, breadcrumb `Scratches › PHP › scratch_3.php` (UI-04).
4. **Run tool window** `Run: scratch_3.php` (UI-48): command `php ~/Library/Application Support/Zenith/scratches/scratch_3.php`, `cwd: ~/Sites/... (project context)`, output, green `Process finished with exit code 0 in 0.18 s`; left column Rerun (focus ring), Stop, Clear.
5. **Status bar** `Scratch · not in project` (UI-05).
6. **Keyboard note**: "Tab order: tree → editor → Run toolbar → output. ⌘⇧N new scratch, ⌃R run scratch. Runnable state is an icon plus the word 'runnable'; language is a coloured mark plus its name and extension."

State cards:
- **New Scratch File dialog**: title `New Scratch File` + ×; search field `ph|`; rows: coloured dot + name + mono `.ext` + right `▶ runs` (green tag) or `no runner` (muted): PHP `.php` runs (selected), HTML `.html` no runner, JavaScript `.js` runs, TypeScript `.ts` runs, Shell `.sh` runs, HTTP Request `.http` runs, JSON `.json` no runner, SQL `.sql` no runner. Footer: `Creates scratch_6.php`, `Cancel esc`, `Create ↩` (primary).
- **Rename** inline in the tree: `scratch_2` + selected `.js`; help text "Changing the extension changes the language and the runner. Esc cancels."
- **Trash** toast: "Moved scratch_2.js to Trash. It stays in the Trash until you empty it." + `Undo ⌘Z`.
- **Run states** (UI-48): Running (`php scratch_3.php`, `Fetching totals…`, Stop, spinner `2.4 s`); Failed (red fatal error with a link `scratch_3.php:6`, `Process finished with exit code 255`).
- **Empty node**: `Scratches` › `No scratches yet ⌘⇧N`.
- **No runner**: amber card `No runner for .sql` / "Add one under zenith.scratches.runners to run it." + `Open settings`.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Scratch store, New (⌘⇧N), Rename, Trash, Reveal, Run (⌃R in editor) | BUILT | actions `:43-58`, `init` `:229-273`, `run_scratch` `:327-368`, keymap `assets/keymaps/zenith.json:35`, `:279-289` | none |
| Project-tree node after External Libraries | BUILT | `crates/project_panel/src/zenith_libraries/scratches_node.rs:133-172` (`zenith_scratch_rows`) | Label `Scratches and Consoles` › `Scratches` (`NODE_LABEL`, `FOLDER_LABEL` `:12-13`; pinned by tests `:493`, `:562`). Board: `Scratches` › language folders. §10 Q1, Q2. |
| Language folders with counts in the tree | MISSING | store is flat; rows are real worktree entries | Synthetic folder rows inside upstream `project_panel` row machinery. Not built (D2, §10 Q2). The left-dock `ScratchesPanel` already groups by language (`grouped` `:463`). |
| Tree menu: New Scratch File…, Rename…, Trash, Reveal, Copy Path | BUILT | `scratch_menu_items` `scratches_node.rs:18-43`, menu `:188-222` | No `Run` entry. Label `Trash` (board `Move to Trash`) and `Copy Path` are pinned by `test_scratch_menu_has_no_remove_from_project` `:559-604`. |
| ⌃R key hint in the tree menu | MISSING | `ctrl-r` bound only in `Editor && zenith_scratch` and `ScratchesPanel` (`zenith.json:279-289`) | The menu shows a key only when the action is bound in the panel's context; see D3. |
| New Scratch File picker | PARTIAL | `KindPicker` `:1002-1041`, `KindDelegate` `:1043-1142`, `KINDS` `:65-77` | No title, no `.ext`, no runs/no-runner tag, no colour dot, no footer. No `HTTP Request` kind. |
| Inline rename in the tree | BUILT | upstream project panel rename (stem selected) | Help text missing: §10 Q4. |
| Trash with undo | PARTIAL | upstream `Trash { skip_prompt: false }` prompt `project_panel.rs:2689`; undo manager `project_panel/src/undo.rs` (Trash → Restore) bound to ⌘Z in the panel | Board shows no prompt and a toast with Undo; NOTES call that wording an assumption. Kept as is (§10 Q3). |
| No-runner message | PARTIAL | toast `:338-344` "No runner for .{ext} files. Add one under zenith.scratches.runners in settings." | No `Open settings` button. |
| Empty node placeholder | MISSING | | Needs a non-entry row in the project panel: §10 Q5. |
| Run output, running, failed states | UI-48 | runs as a terminal task `schedule_resolved_task` `:360` | |

## 3. Decisions

- **D1. Scope of this plan: tree menu Run, picker look, no-runner button.** Everything else on the board is built, owned by another UI plan, or needs an owner call (§10).
- **D2. No language folders in the project tree.** They would be synthetic directory rows inside upstream `project_panel`'s entry list (`VisibleEntriesForWorktree`), with their own ids, expansion and keyboard rules: risky in hot upstream code and beyond a one-crate chunk. The flat list keeps file icons per language. Rejected: storing scratches in per-language subfolders (moves every existing scratch, breaks `next_free_name` and the left-dock panel's grouping).
- **D3. Tree `Run` = a path-carrying action.** New `RunScratchFile { path }` (`#[action(namespace = zenith_scratches, no_json)]`, pattern `crates/editor/src/hover_links.rs:28-30`), handled on the workspace by the existing `run_scratch`. The menu cannot show `⌃R` because `RunScratch` acts on the active editor, not the tree row; binding `ctrl-r` in `ProjectPanel` would run the wrong file. Accept no key hint in the tree menu.
- **D4. Picker keeps its order and gains `HTTP Request` at the end.** `KINDS` order is used by `new_scratch(cx, down_presses)` tests (`:1331-1339`); appending keeps every index. `.http` has no built-in runner, so it shows `no runner` (board says `runs`: §10 Q6).
- **D5. Language colour dots** from `zenith_ui::tokens`: php `LANG_PHP`, js/mjs `LANG_JS`, ts `LANG_TS`, sh `LANG_SH`, http `LANG_HTTP`; every other kind `c.text_muted`.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key | Size |
|---|---|---|---|
| Menu `Run` row | `ContextMenu::action(label, action)` (`crates/ui/src/components/context_menu.rs:786`) via the `scratch_menu_items` fold `scratches_node.rs:212-219` | upstream menu | upstream |
| Picker title | `PickerDelegate::render_header` (`crates/picker/src/picker.rs:397`) → `h_flex().h(px(44.)).px(px(12.)).child(Label::new("New Scratch File").size(LabelSize::Custom(T::FS_HEAD)).weight(FontWeight::SEMIBOLD))` | `c.text` | 44 |
| Picker row | `ListItem` (existing `render_match` `:1123-1141`) + dot `div().size(px(8.)).rounded_full().bg(colour)` + `Label` name + `Label::new(format!(".{ext}")).buffer_font(cx).color(Color::Muted)` (`LabelCommon::buffer_font` `crates/ui/src/components/label/label_like.rs:66`) | D5 | row upstream |
| `runs` tag | `ListItem::end_slot(h_flex().gap_1().child(Icon::new(IconName::PlayFilled).size(IconSize::XSmall).color(Color::Success)).child(Badge::new("runs", Tone::Ok)))` | `s.success_background` / `s.success` | 18 |
| `no runner` | `end_slot(Label::new("no runner").size(LabelSize::Small).color(Color::Muted))` | `c.text_muted` | |
| Picker footer | `PickerDelegate::render_footer` (`picker.rs:409`) → `h_flex().p(px(8.)).gap(px(8.)).border_t_1().border_color(c.border_variant)`: `Label` "Creates " + mono name, `div().flex_1()`, `Button::new("cancel","Cancel").key_binding(KeyBinding::for_action(&menu::Cancel, cx))`, `Button::new("create","Create").style(ButtonStyle::Filled).key_binding(KeyBinding::for_action(&menu::Confirm, cx))` | | 24 |
| No-runner toast button | `Toast::new(..).on_click("Open settings", |window, cx| window.dispatch_action(Box::new(zed_actions::OpenSettingsFile), cx))` (`crates/workspace/src/workspace.rs:752`, `crates/zed_actions/src/lib.rs:46`) | UI-18 | |

The picker footer uses upstream `ui::Button` (not `ZButton`) because the picker is an upstream surface whose other controls are upstream; UI-01's `ZButton` needs a `DialogFrame` focus context to behave as designed. APIs: `KeyBinding::for_action(action: &dyn Action, cx: &App)` `crates/ui/src/components/keybinding.rs:84`; `Button::key_binding(impl Into<Option<KeyBinding>>)` `crates/ui/src/components/button/button.rs:210`.

## 5. Build chunks

Gate preamble (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p <crates of the chunk>
cargo clippy -p <crates of the chunk> --tests -- -D warnings
```
README `> [!IMPORTANT]` line: add if missing, never remove. Existing tests in `zenith_scratches` and `project_panel` (scratches node) pass unchanged.

### Chunk 33.1 — Run from the tree menu; Open settings on the no-runner toast

- Files: EDIT `crates/zenith_scratches/src/zenith_scratches.rs`, `crates/project_panel/src/zenith_libraries/scratches_node.rs`.
- Steps:
  1. In `zenith_scratches.rs`, after the `actions!` block (`:43-58`):
     ```rust
     /// Runs the scratch at `path` (the project tree's Run entry).
     #[derive(Clone, PartialEq, gpui::Action)]
     #[action(namespace = zenith_scratches, no_json)]
     pub struct RunScratchFile {
         pub path: PathBuf,
     }

     /// Whether a scratch at `path` has a runner (built-in or from settings).
     pub fn has_runner(path: &Path, cx: &App) -> bool {
         let ext = path.extension().and_then(|ext| ext.to_str()).unwrap_or_default();
         runner(ext, &ScratchesSettings::get_global(cx).runners).is_some()
     }
     ```
  2. In `init`'s workspace block (`:242-265`), next to the `RunScratch` handler: `workspace.register_action(|workspace, action: &RunScratchFile, window, cx| run_scratch(workspace, &action.path, window, cx));`.
  3. `run_scratch` no-runner branch (`:338-344`): replace `show_toast(workspace, message, cx)` with `workspace.show_toast(Toast::new(NotificationId::unique::<RunScratch>(), message).on_click("Open settings", |window, cx| window.dispatch_action(Box::new(zed_actions::OpenSettingsFile), cx)), cx);` Add `zed_actions.workspace = true` to `crates/zenith_scratches/Cargo.toml` if missing (it is not in the current dependency list). Message text unchanged.
  4. In `scratches_node.rs`, add:
     ```rust
     /// The Run entry for a scratch file that has a runner.
     pub(super) fn scratch_run_item(abs_path: &Path, cx: &App) -> Option<(SharedString, Box<dyn Action>)> {
         zenith_scratches::has_runner(abs_path, cx).then(|| {
             (SharedString::from("Run"), Box::new(zenith_scratches::RunScratchFile { path: abs_path.to_path_buf() }) as Box<dyn Action>)
         })
     }
     ```
     In `zenith_scratch_menu` (`:188-222`): compute `abs_path = worktree.absolutize(&entry.path)` for the entry (`Worktree::absolutize` used at `crates/zenith_inspections/src/zenith_inspections.rs:1351`), build `let mut items = scratch_menu_items(is_root);` and, when `!is_root` and `scratch_run_item(..)` is `Some(item)`, `items.insert(1, Some(item));` then fold `items` as today. `scratch_menu_items` keeps its signature (the test calls it).
  5. `scratches_off.rs` (the no-feature stub, `crates/project_panel/src/zenith_libraries/scratches_off.rs`) needs nothing: `scratch_run_item` is private to `scratches_node.rs` and called only there.
- Tests:
  - `zenith_scratches`: `has_runner_follows_built_ins_and_settings`: with default settings `has_runner(Path::new("/s/a.php"), cx) == true`, `/s/a.sql` → `false`; with `set_scratches(cx, ZenithScratchesSettingsContent { runners: Some([("sql".into(), vec!["psql".into(), "-f".into(), "$ZED_FILE".into()])].into()), ..Default::default() })` (helper `:1455`) → `true`.
  - `project_panel` (scratches node tests module): `test_scratch_menu_has_run_for_runnable_files`: `open(cx, json!({..}))`, toggle `Scratches and Consoles`, call `scratch_run_item(&store.join("rest-api.http"), cx)` → `None`; for a `.php` file created in the store fixture → `Some(("Run", _))` with `action.name() == "zenith_scratches::RunScratchFile"`. If the fixture store has no `.php`, add one in the test's own `insert_tree` (do not edit the shared fixture).
- Gate: crates `zenith_scratches project_panel`. Commit: `feat(zenith_scratches): run a scratch from the project tree menu`.
- Done when: right-click a `.php` scratch in the tree → `Run` → the task runs in the terminal; `.sql` has no Run entry; ⌃R on a `.sql` scratch shows the toast with `Open settings`.

### Chunk 33.2 — New Scratch File picker look

- Files: EDIT `crates/zenith_scratches/src/zenith_scratches.rs`, `crates/zenith_scratches/Cargo.toml` (add `zenith_ui.workspace = true`).
- Steps:
  1. `KINDS` (`:65`): change the type to `[(&str, &str); 12]` and append `("HTTP Request", "http")`.
  2. `KindDelegate` (`:1043`): add `taken: HashSet<String>`. In `KindPicker::new` (`:1007`), after building the picker, spawn `cx.spawn(async move |this, cx| { let names = read_paths(fs.as_ref(), &dir).await.unwrap_or_default().iter().filter_map(|p| Some(p.file_name()?.to_str()?.to_string())).collect::<HashSet<_>>(); this.update(cx, |this, cx| this.picker.update(cx, |picker, cx| { picker.delegate.taken = names; cx.notify(); })).ok(); }).detach();` with `dir = store_dir(cx)`. (A detached read is fine: it only fills a label.)
  3. `render_header` → title row (§4). `render_footer` → `Creates <next_free_name(ext, &self.taken)>` (`next_free_name` `:391`) for the selected kind, Cancel, Create (§4). Cancel dispatches `menu::Cancel`, Create `menu::Confirm`, so the picker's own handlers run.
  4. `render_match` (`:1123`): keep `ListItem::new(ix).inset(true).spacing(ListItemSpacing::Sparse).toggle_state(selected)`; replace the start slot icon with the D5 dot; child `h_flex().gap(px(8.))` name + `.ext`; `end_slot` = runs tag when `runner(ext, &ScratchesSettings::get_global(cx).runners).is_some()`, else `no runner`. Accessible label: `.aria_label(format!("{label}, .{ext}, {}", if runs {"runnable"} else {"no runner"}))` (the board note's "runnable" word).
  5. `placeholder_text` (`:1059`): `"Search languages"`.
- Tests:
  - `picker_footer_names_the_next_file`: `fn footer_name(&self) -> String` on `KindDelegate`; with `taken = {"scratch.php", "scratch_1.php"}` and PHP selected → `"scratch_2.php"`.
  - `http_kind_is_last`: `KINDS.last() == Some(&("HTTP Request", "http"))`.
  - Existing `new_scratch(cx, n)` tests pass unchanged (order kept).
- Gate: crates `zenith_scratches`. Commit: `feat(zenith_scratches): language picker with runner tags and file name footer`.
- Done when: ⌘⇧N shows the titled picker with dots, `.ext`, runs/no runner, and the footer name.

## 6. Upstream hooks

None. `crates/project_panel/src/zenith_libraries/scratches_node.rs` is a fork file (plan 39, merge `5e71fb6096`); no upstream-authored line is edited. Total 0/5.

## 7. Visual acceptance

Owner, app on Zenith Dark, next to `34-scratches.png`:

1. Right-click `scratch_3.php` under the Scratches node: menu `New Scratch File… ⌘⇧N`, `Run`, separator, `Rename…`, `Trash`, separator, `Reveal in Finder`, `Copy Path`. Known differences: no `⌃R` hint on Run (D3), `Trash` not `Move to Trash` (pinned by a test, §10 Q3).
2. `Run` runs the scratch with the project folder as working directory (terminal task; Run tool window look is UI-48).
3. A `.sql` scratch has no `Run`; ⌃R in its editor shows "No runner for .sql files…" with `Open settings`, which opens settings.json.
4. ⌘⇧N: picker titled `New Scratch File`, rows with a coloured dot, name, mono `.php`, a green `runs` tag or grey `no runner`; footer `Creates scratch_N.php`, `Cancel esc`, `Create ↩`. Typing `ph` keeps PHP selected; Enter creates and opens the file.
5. Keyboard: ↑↓ in the picker, Enter creates, Esc cancels; the tree menu opens with the context-menu key or Shift-F10 as upstream does.

## 8. Risks and pitfalls

- **R1. Pinned labels.** `Scratches and Consoles`, `Trash`, `Copy Path` and the first item `New Scratch File…` are asserted (`scratches_node.rs:493`, `:596-602`). Insert `Run` at index 1, after the first item.
- **R2. Feature gating.** `scratches_node.rs` compiles only with `project_panel/scratches`; the default build enables it (`crates/zenith/Cargo.toml` `scratches = ["dep:zenith_scratches", "project_panel/scratches"]`). Run `cargo check -p zenith` and `cargo check -p project_panel` (no features) to catch a missing stub.
- **R3. `no_json` action** must not be put in `zenith.json` (it has no JSON form); it is dispatched only from the menu.
- **R4. KINDS order** is test-visible: append only.
- **R5. Test patterns (ERRATA-UI-00-01):** settings init in two statements; `FontWeight` from `gpui`.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop; create branch ui/33-scratches.
Follow UI-33-scratches.md, chunk 33.1, then chunk 33.2 (one commit each).
Rules:
- Edit only crates/zenith_scratches/** and crates/project_panel/src/zenith_libraries/scratches_node.rs (a fork file). No other upstream file.
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Never delete, skip or weaken a test; keep pinned labels ("Scratches and Consoles", "Trash", "Copy Path").
- Never push. Use the chunk's commit message.
- If an API in the plan does not compile, stop and report the error; do not guess.
Gates after the last edit (report each exit code):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo check -p project_panel
  cargo nextest run -p zenith_scratches -p project_panel
  cargo clippy -p zenith_scratches -p project_panel --tests -- -D warnings
Report: files changed, gate commands with exit codes, tests added, §7 items for the owner.
```

## 10. Open questions for the owner

1. **Node label.** Plan 44 D7 says "Scratches and Consoles" › "Scratches"; the board shows "Scratches" › language folders. Recommendation: keep plan 44's label (tests pin it).
2. **Language folders in the tree** (D2). Recommendation: no; the left-dock Scratches panel already groups by language. Say yes only if you accept a larger project-panel change.
3. **Trash flow.** Today: upstream confirm prompt, then ⌘Z in the tree restores. Board: no prompt, toast with Undo (NOTES: assumption). Recommendation: keep the prompt; rename `Trash` → `Move to Trash` only with your approval of the test change.
4. **Rename help text** "Changing the extension changes the language and the runner." needs a hook in the upstream inline rename editor. Recommendation: skip.
5. **Empty node row** "No scratches yet ⌘⇧N" needs a non-entry row in the project panel. Recommendation: skip; the node menu already offers New Scratch File….
6. **`.http` runner.** Board marks HTTP Request as `runs`. Running `.http` belongs to the HTTP client (UI-43, plan 08). Recommendation: `no runner` until UI-43 exposes a run entry point.
