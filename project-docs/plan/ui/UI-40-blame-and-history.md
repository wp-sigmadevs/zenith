# UI-40 — Blame and history

| | |
|---|---|
| Boards | v3 `g6-vcs/41-blame-and-history.html` (+ `.png`), `g6-vcs/NOTES.md` |
| Feature plan | project-docs/plan/10-git-merge-rebase.md (log, file history, cherry-pick / revert) |
| Depends on | UI-00 0.1 (`T::AVATAR`, `T::AGENT`), UI-01 1.2-1.3 (`ZButton`, `Badge`), **UI-36 36.4** (`zenith_git::runner`), **UI-37 37.2** (`OpenMergeView` for a conflicting cherry-pick / revert) |
| Tier | T2 for 40.1 (`git cherry-pick` / `git revert` run hooks and rewrite the working tree); T1 for 40.2 |
| Size | M, 2 chunks, about 9 builder-hours |
| Upstream lines | 1 (`crates/git_ui/src/git_ui.rs` + `pub use blame_ui::GitBlameRenderer;`) |
| Crates | `zenith_git` (modules `pick_revert`, `blame_renderer`), `zenith_menus` (fork, menu rows); upstream `git_ui` hooked |

Verified against the fork `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. Colours per UI-00. ERRATA-UI-00-01.md patterns apply.

## 1. Target (what the board shows)

- **Annotate gutter** left of the code (292 px, `--bg-editor`, right border `--indent-guide`), header row "BLAME · AUTHOR · AGE · COMMIT ×" (caps 11 px). Rows 24 px, shown once per commit run: 3 px age bar (`--accent` at opacity 1 / .6 / .28 by age, `--agent` for your uncommitted lines), 18 px round avatar with initials (bold 11 px; colours vary), name 76 px (ellipsis), age 34 px right-aligned tabular ("8 mo", "2 d", "3 w", "2 h"), short hash 54 px mono `--text-3`. Hovered / current run highlighted `--sel`-ish. Pill top right of the breadcrumb row "Annotate with Git Blame on".
- **Hover card** (≈ 470 px, radius 10, `T::shadow_popup()`): 28 px avatar, "Maya Chen maya@example.com", "Nov 28, 2026 14:07 · 2 days ago", hash link "2d6a118" (`--accent-text`); subject bold, body; chip "2 branches: main, feat/checkout-v2", "+38 −12 in 4 files"; buttons "Show Diff ⌘D" (focus ring), "Open in Log", "Copy Hash", "Cherry-pick", "Revert…".
- **File History** tool window (bottom): "File History: OrderController.php", "Filter history", "Author: all ▾", "7 commits touch this file"; rows 30 px (hash mono, subject, chips "working copy" / "merge" / "ignored in blame", author, age); selected row `--sel`; right: commit header with avatar, subject, "2d6a118 · Maya Chen · Nov 28, 2026 14:07 · parent c90f3a7", buttons "Open in Log", "Cherry-pick", "Revert…"; "This file in this commit · +1 −1 · 3 other files changed" and the file diff.
- State cards: (1) uncommitted line "You uncommitted", "Line 19 changed locally and is not committed yet. Hover shows no hash; click opens the working-copy diff.", "Commit… ⌘K". (2) annotating: skeleton rows, "Gutter keeps its width so code does not jump." (3) untracked: warning card "… is not tracked. Blame and history need at least one commit.", primary "Add to Git ⌥⌘A", "Close". (4) ignored formatting commit (`.git-blame-ignore-revs`): "91e3c5f "Run Pint on all files" is skipped, so lines keep the author of the real change. Hover shows "via ignored commit 91e3c5f"."

NOTES.md assumptions (§10): initials avatars, `.git-blame-ignore-revs` support, Revert / Cherry-pick on the card (from the parity checklist).

## 2. Today (verified in code)

| Board element | Status | Where | Gap |
|---|---|---|---|
| Blame gutter on / off | BUILT | `git::Blame` (`crates/git/src/git.rs:59-61`), `cmd-alt-g b` (`assets/keymaps/default-macos.json:142`); Zenith menu rows "Annotate with Git Blame" (`crates/zenith_menus/src/bar_items.rs:134`) and editor menu Git › Blame (`crates/zenith_menus/src/editor_menu.rs:210-215`) | none |
| Gutter row layout | PARTIAL | `GitBlameRenderer::render_blame_entry` (`crates/git_ui/src/blame_ui.rs:176-306`): sha (coloured), avatar (`CommitAvatar`, remote avatar or fallback), name, long relative time; settings `git.blame.date_style`, `show_avatar` (`assets/settings/default.json:1913-1917`) | Order, short ages, initials, age bar differ. Renderer is a swappable global: `editor::set_blame_renderer` (`crates/editor/src/git.rs:3012`), set by `git_ui::init` (`crates/git_ui/src/git_ui.rs:67`) before `zenith::init` (`crates/zed/src/main.rs:782,788`). But `GitBlameRenderer` is in a private module (`git_ui.rs:7`). |
| Hover card | PARTIAL | `CommitTooltip::blame_entry` (`crates/git_ui/src/commit_tooltip.rs:227`, `pub mod commit_tooltip` `git_ui.rs:42`): author, email, date, message, PR link, sha copy, tags, "Fetch Missing History" | No Show Diff / Open in Log / Cherry-pick / Revert buttons, no branches chip, no +/− stats. |
| Right-click menu on a blame row | BUILT | `deploy_blame_entry_context_menu` (`blame_ui.rs:585-640`): Copy Commit SHA, Open Commit Permalink, Blame Revision, Blame Previous Revision | Private function: a custom renderer must rebuild it (40.2). |
| Click opens the commit | BUILT | `CommitView::open` (`crates/git_ui/src/commit_view.rs:203`) | none |
| File History | BUILT (look differs) | `git::FileHistory` (`git.rs:62-63`) → `git_ui_core::set_file_history_opener` → `git_graph::open_or_reuse_graph` with a file log source (`git_ui.rs:83-101`); `GitGraph` has search, author, details, changed files (`crates/git_ui/src/git_graph.rs`) | Center tab, not a bottom window; no "ignored in blame" chip. Accept (§10 Q3). |
| Open in Log | BUILT | `git_graph::OpenAtCommit { sha }` (`git_graph.rs:601-606`) | reused |
| Cherry-pick, Revert | MISSING | no method in `GitRepository` (`crates/git/src/repository.rs:800-1120`); git graph context menu only runs user tasks tagged `git-command` (`crates/git_ui/src/commit_context_menu.rs:172-190`, `crates/project/src/task_inventory.rs:33`) | 40.1 |
| Uncommitted line | PARTIAL | upstream blames with `--contents -` (`crates/git/src/blame.rs:92-96`); uncommitted lines get the zero sha | Our renderer shows "You" + "uncommitted" (40.2). |
| Loading skeleton, untracked card | OUT | upstream shows nothing while loading and an error for untracked files | §10 Q4 |
| `.git-blame-ignore-revs` | BUILT via git config | `git blame` reads `blame.ignoreRevsFile` from the repo config; upstream passes no flag that disables it (`blame.rs:92`) | Users run `git config blame.ignoreRevsFile .git-blame-ignore-revs`. "via ignored commit" text: OUT (§10 Q5). |
| "Annotate with Git Blame on" pill | OUT | UI-04 owns the breadcrumb row | n/a |

## 3. Decisions

- **D1. Cherry-pick and Revert are `zenith_git` actions with a sha**, run through `runner::run_git` (UI-36 D7): `["cherry-pick", "--end-of-options", sha]`, `["revert", "--no-edit", "--end-of-options", sha]`. Each asks first (`window.prompt`, info level, "Cherry-pick 2d6a118 onto feat/checkout-v2?"). Conflict (exit non-zero and stdout or stderr contains `CONFLICT`) ⇒ toast "Stopped with conflicts" with button "Resolve" → `zenith_git::OpenMergeView` (UI-37). The `sha` is validated as 7-64 hex characters before use. "At cursor" variants take the sha of the line under the cursor from `git blame -L <row>,<row> --porcelain -- <path>` (first token of the output), so they work with the gutter off.
- **D2. One upstream line exports `GitBlameRenderer`.** `ZenithBlameRenderer` wraps it: delegates `render_inline_blame_entry`, `render_blame_entry_popover`, `open_blame_commit`, `open_blame_revision`, and re-implements only `render_blame_entry` (the gutter row) plus the three width methods. Installed by `zenith_git::init` with `editor::set_blame_renderer(ZenithBlameRenderer, cx)`, which runs after `git_ui::init`. Rejected: copying the whole upstream renderer (600+ lines that drift every sync).
- **D3. Hover card = upstream card + a Zenith button row.** `ZenithBlameCard` is a view holding `Entity<CommitTooltip>` (built with `CommitTooltip::blame_entry`) and renders it followed by `h_flex` buttons: Show Diff (`CommitView::open`), Open in Log (`git_graph::OpenAtCommit`), Copy Hash, Cherry-pick, Revert… (D1). Rejected: editing `commit_tooltip.rs`.
- **D4. The right-click menu is rebuilt** (upstream's is private): Copy Commit SHA, Show Diff, Open in Log, Blame Revision (delegates to the wrapped renderer's `open_blame_revision`), Cherry-pick, Revert…. "Open Commit Permalink" and "Blame Previous Revision" are dropped (they need private helpers; §10 Q2).
- **D5. A setting switches the Zenith gutter off**: `zenith.git.blame_gutter` (bool, default true) in `ZenithSettingsContent` (`crates/settings_content/src/zenith.rs`, fork file). Off ⇒ `zenith_git::init` does not replace the renderer (needs a restart; documented in the setting's doc comment).
- **D6. Short ages:** `< 1 h` "now", `< 24 h` "N h", `< 7 d` "N d", `< 30 d` "N w", `< 365 d` "N mo", else "N y". Age bar opacity: ≤ 7 days 1.0, ≤ 30 days 0.6, older 0.28; uncommitted = `T::AGENT`. Avatar = initials (first letter of the first two words, upper case; one word ⇒ first two letters) on `T::AVATAR[hash(author) % 3]` with `T::ON_PRIMARY` text; uncommitted "You" on `T::AGENT`.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Gutter row | `h_flex().id(("zenith-blame", ix)).gap(px(6.)).font(style.font()).line_height(style.line_height)` (copy upstream's font lines, `blame_ui.rs:240-246`) | text `c.text_muted`; hover `c.element_hover`; highlighted sha `c.element_selected` | row = editor line height |
| Age bar | `div().w(px(3.)).h_full().bg(c.border_focused.opacity(a))` | `--accent` = `c.border_focused` (UI-00), `T::rgb(T::AGENT)` | 3 px |
| Initials avatar | `div().size(px(18.)).rounded_full().flex().items_center().justify_center().bg(T::rgb(T::AVATAR[i])).child(Label::new(initials).size(LabelSize::Custom(T::FS_PILL)).weight(FontWeight::BOLD).color(Color::Custom(T::rgb(T::ON_PRIMARY))))` (`FontWeight` from `gpui`) | `T::AVATAR`, `T::ON_PRIMARY` | 18 px |
| Name | `div().w(px(76.)).overflow_hidden().child(Label::new(name).truncate())` | `c.text_muted` | 76 px |
| Age | `div().w(px(34.)).text_right().child(short_age)` | `c.text_placeholder` | 34 px |
| Hash | `div().w(px(54.)).child(short_sha)` mono via `style.font()` | `c.text_placeholder` | 54 px |
| "uncommitted" | `zenith_ui::Badge::new("uncommitted", Tone::Warn)` | UI-01 | 18 px |
| Card button row | `h_flex().gap_1().pt_2()` with `ZButton::secondary("show-diff","Show Diff").icon(IconName::Diff)`, `ZButton::ghost(..)` × 4 | UI-01 | 24 px |

## 5. Build chunks

Gate preamble (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
```

### Chunk 40.1 — Cherry-pick and Revert actions

- Goal: the board's Cherry-pick / Revert…, from the palette, the editor menu and (after 40.2) the blame card and menu.
- Files: NEW `crates/zenith_git/src/pick_revert.rs`; EDIT `zenith_git.rs`, `crates/zenith_menus/src/editor_menu.rs`.
- Steps:
  1. Actions (`zenith_git.rs`):
     ```rust
     /// Applies the changes of a commit onto the current branch.
     #[derive(Clone, Debug, Default, PartialEq, Deserialize, JsonSchema, Action)]
     #[action(namespace = zenith_git)]
     #[serde(deny_unknown_fields)]
     pub struct CherryPick { pub sha: String }

     /// Creates a commit that undoes a commit.
     #[derive(Clone, Debug, Default, PartialEq, Deserialize, JsonSchema, Action)]
     #[action(namespace = zenith_git)]
     #[serde(deny_unknown_fields)]
     pub struct RevertCommit { pub sha: String }

     actions!(zenith_git, [
         /// Cherry-picks the commit that last changed the line under the cursor.
         CherryPickAtCursor,
         /// Reverts the commit that last changed the line under the cursor.
         RevertAtCursor,
     ]);
     ```
     (Same derive set as `git::RenameBranch`, `crates/git/src/git.rs` right after its `actions!`. Add `serde` and `schemars` to `zenith_git` deps.)
  2. `pick_revert.rs`:
     ```rust
     pub fn valid_sha(s: &str) -> bool { (7..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit()) }
     /// First token of `git blame --porcelain` output.
     pub fn sha_from_porcelain(out: &str) -> Option<&str> { out.split_whitespace().next().filter(|s| valid_sha(s)) }
     pub enum PickOutcome { Done, Conflict, Failed(String) }
     pub fn classify(status: Option<i32>, stdout: &str, stderr: &str) -> PickOutcome
     ```
  3. Handlers (registered on the workspace in `init`): resolve the repo (`project.active_repository(cx)`, `crates/project/src/project.rs:6807`); `valid_sha` or error toast "Not a commit hash"; prompt; `run_git`; map `classify` to toasts (UI-36 36.5 pattern, `Workspace::show_toast` `crates/workspace/src/notifications.rs:163`, `Toast::on_click("Resolve", ..)` `crates/workspace/src/workspace.rs:752`). An all-zero sha (uncommitted line) ⇒ toast "This line is not committed yet."
  4. At-cursor: active editor → `editor.project_path(cx)` → `(repo, repo_path)` via `git_store.read(cx).repository_and_path_for_project_path(&path, cx)` (`crates/project/src/git_store.rs:3380`); row = `editor.selections.newest_anchor().head().to_point(&snapshot).row + 1`; `run_git(["blame", "-L", "<row>,<row>", "--porcelain", "--", <repo_path as unix str>])`; `sha_from_porcelain`; continue as step 3. Dirty buffers blame the saved file: say so in the prompt detail ("Uses the saved file.").
  5. Editor menu: `crates/zenith_menus/src/editor_menu.rs:210-215`, inside `Menu("Git", vec![...])` after `("Blame", "git::Blame"),` add `("Cherry-pick Line's Commit…", "zenith_git::CherryPickAtCursor"),` and `("Revert Line's Commit…", "zenith_git::RevertAtCursor"),`; in the enable table at `editor_menu.rs:257` extend the pattern `"editor::CopyPermalinkToLine" | "git::FileHistory" | "git::Blame"` with the two new names.
- Tests:
  - `valid_sha_cases` (`#[test]`): `"2d6a118"` true, `"2d6a11"` false, `"-x"` false, `"g000000"` false.
  - `porcelain_first_token`: `"2d6a118aaaa 16 16 1\nauthor Maya\n"` → `Some("2d6a118aaaa")`.
  - `classify_conflict`: `(Some(1), "CONFLICT (content): Merge conflict in a.txt", "")` → `Conflict`.
  - Real git (`std::process::Command` setup, `RealFs` project as UI-36 36.4): `cherry_pick_applies` (commit on `feature`, pick onto `main` → file content changed, new commit on main); `revert_creates_commit` (HEAD subject starts with `Revert "`); `cherry_pick_conflict_reports_conflict`; `at_cursor_finds_sha` (row 1 of a committed file → sha equals `git rev-parse HEAD`).
  - `untrusted_cherry_pick_skips_hooks` (copy of UI-36's hook test).
  - `zenith_menus` existing tests still pass (they check every action name resolves).
- Gate: preamble; `cargo nextest run -p zenith_git -p zenith_menus` ; `cargo clippy -p zenith_git --tests -- -D warnings`.
- Reviewers: security, code-reviewer.
- Commit: `feat(zenith_git): cherry-pick and revert, by hash and for the line under the cursor`
- Done when: editor right-click Git › "Cherry-pick Line's Commit…" works on a two-branch repo; conflicts offer "Resolve".

### Chunk 40.2 — Zenith blame gutter and hover card

- Goal: board gutter layout, card buttons, rebuilt context menu.
- Files: EDIT `crates/git_ui/src/git_ui.rs` (+1 upstream line), `crates/settings_content/src/zenith.rs` (fork file), `assets/settings/default.json` (NO change: the setting defaults in code); NEW `crates/zenith_git/src/blame_renderer.rs`, `crates/zenith_git/src/blame_card.rs`; EDIT `zenith_git.rs`.
- Steps:
  1. Upstream hook: `crates/git_ui/src/git_ui.rs` anchor `pub use blame_ui::GitBlameStatus;` (line 63). Add below it: `pub use blame_ui::GitBlameRenderer;`.
  2. Setting: in `crates/settings_content/src/zenith.rs` add to `ZenithSettingsContent` (line 7) a field `pub git: Option<ZenithGitSettingsContent>,` with doc `/// Settings for Zenith's git features.` and the struct (pattern `ZenithInspectionWidgetSettingsContent`, `zenith.rs:87-95`):
     ```rust
     /// Settings for Zenith's git features.
     #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema, MergeFrom)]
     pub struct ZenithGitSettingsContent {
         /// Whether the blame gutter uses Zenith's layout (initials, author, short age, hash, age bar).
         /// Takes effect after a restart.
         ///
         /// Default: true
         pub blame_gutter: Option<bool>,
     }
     ```
     Read it with a `Settings` impl copied from `crates/zenith_problems/src/inspection_widget.rs:26-40` (`struct GitSettings { blame_gutter: bool }`, `content.zenith.as_ref().and_then(|z| z.git.as_ref()?.blame_gutter).unwrap_or(true)`), derive `RegisterSetting` the same way that file does, and call `GitSettings::get_global(cx).blame_gutter` in `init`.
  3. `blame_renderer.rs`:
     ```rust
     pub struct ZenithBlameRenderer(git_ui::GitBlameRenderer);

     impl BlameRenderer for ZenithBlameRenderer {
         fn max_author_length(&self) -> usize { 10 }
         fn max_timestamp_width(&self, _: &App) -> usize { 4 }
         fn blame_entry_non_text_width(&self, window: &Window, _: &App) -> Pixels {
             // bar 3 + avatar 18 + 3 gaps of 6 + right padding 8
             px(3. + 18. + 18. + 8.)
         }
         fn render_blame_entry(&self, style: &TextStyle, entry: BlameEntry, details: Option<ParsedCommitMessage>, tag_names: Vec<SharedString>, repository: Entity<Repository>, workspace: WeakEntity<Workspace>, editor: Entity<Editor>, ix: usize, _sha_color: Hsla, window: &mut Window, cx: &mut App) -> Option<AnyElement> { /* §4 row */ }
         fn render_inline_blame_entry(&self, style: &TextStyle, entry: BlameEntry, cx: &mut App) -> Option<AnyElement> { self.0.render_inline_blame_entry(style, entry, cx) }
         fn render_blame_entry_popover(..) -> Option<AnyElement> { self.0.render_blame_entry_popover(..) }
         fn open_blame_commit(..) { self.0.open_blame_commit(..) }
         fn open_blame_revision(..) { self.0.open_blame_revision(..) }
     }
     ```
     Trait: `crates/editor/src/git/blame.rs:111-176` (copy the exact parameter lists from there). Row content: highlight when `editor.read(cx).blame().is_some_and(|b| b.read(cx).highlighted_sha() == Some(entry.sha))` (upstream `blame_ui.rs:217-220`); click → `CommitView::open(entry.sha.to_string(), repository.downgrade(), workspace.clone(), CommitViewOptions { reveal_file: RepoPath::new(&entry.filename).ok(), ..Default::default() }, window, cx)` (`blame_ui.rs:283-296`); zero sha → click dispatches `git::Diff`; hover → `.hoverable_tooltip(move |_, cx| cx.new(|cx| ZenithBlameCard::new(..)).into())` only when `!editor.read(cx).has_mouse_context_menu()` (`blame_ui.rs:298-299`); right-click → D4 menu via `ui::ContextMenu::build`, deployed exactly as upstream does at the end of `deploy_blame_entry_context_menu` (`blame_ui.rs:585`, deploy at about `:647-650`): `editor.update(cx, move |editor, cx| { editor.hide_blame_popover(false, cx); editor.deploy_mouse_context_menu(position, context_menu, window, cx); })`.
  4. `blame_card.rs`: `pub struct ZenithBlameCard { inner: Entity<CommitTooltip>, sha: Oid, repo: Entity<Repository>, workspace: WeakEntity<Workspace> }`; `new` builds `inner` with `CommitTooltip::blame_entry(&entry, details, tag_names, repo.clone(), workspace.clone(), cx)` (`commit_tooltip.rs:227`); `Render` = `v_flex().child(self.inner.clone()).child(button_row)`. Buttons dispatch: Show Diff → `CommitView::open`; Open in Log → `window.dispatch_action(Box::new(git_graph::OpenAtCommit { sha: sha.to_string() }), cx)`; Copy Hash → `cx.write_to_clipboard(ClipboardItem::new_string(sha.to_string()))`; Cherry-pick / Revert… → `CherryPick { sha }` / `RevertCommit { sha }` (40.1). Each `ZButton` has a tooltip and `tab_index`.
  5. `init`: if the setting is true, `editor::set_blame_renderer(ZenithBlameRenderer(git_ui::GitBlameRenderer), cx)`.
  6. Pure helpers in `blame_renderer.rs` (tested): `short_age(now: i64, then: i64) -> String`, `bar_opacity(now, then) -> f32`, `initials(name: &str) -> String`, `avatar_index(name: &str) -> usize` (sum of bytes % 3).
- Tests:
  - `short_age_cases`: 30 min → `"now"`, 2 h → `"2 h"`, 2 d → `"2 d"`, 21 d → `"3 w"`, 240 d → `"8 mo"`, 800 d → `"2 y"`.
  - `bar_opacity_cases`: 1 d → 1.0, 20 d → 0.6, 100 d → 0.28.
  - `initials_cases`: `"Maya Chen"` → `"MC"`, `"dev"` → `"DE"`, `""` → `"?"`.
  - `#[gpui::test] renderer_is_installed`: after `git_ui::init` then `zenith_git::init`, a `BlameRenderer` call `max_author_length()` on the global returns 10 (read it back through an editor element is heavy; expose `#[cfg(test)] pub fn installed(cx) -> bool` that compares `TypeId`s via a `thread_local` set in `init`).
  - `#[gpui::test] setting_off_keeps_upstream`: setting false → `installed(cx) == false`.
- Gate: preamble; `cargo nextest run -p zenith_git -p git_ui -p settings_content` ; `cargo clippy -p zenith_git --tests -- -D warnings`.
- Reviewers: code-reviewer (delegation completeness, no lost click / hover), accessibility (card buttons reachable: the card is a hover tooltip, so the same actions must exist in the right-click menu and the palette; they do), performance (row render runs per visible line: no allocation beyond the strings upstream already builds).
- Commit: `feat(zenith_git): PhpStorm-style blame gutter and hover card actions`
- Done when: ⌥⌘G B shows initials, author, short age, hash and the age bar; hovering shows the upstream card plus the five buttons.

## 6. Upstream hooks

| File | Anchor line | Inserted line | Why it cannot live in a zenith crate |
|---|---|---|---|
| `crates/git_ui/src/git_ui.rs` | `pub use blame_ui::GitBlameStatus;` | `pub use blame_ui::GitBlameRenderer;` | `blame_ui` is a private module; wrapping needs the type. Upstream-PR candidate (plan 16 A2). |

Total: 1 line.

## 7. Visual acceptance

Against board 41:
- [ ] Blame on: each commit run shows a 3 px bar (bright for this week, dimmer older, orange for uncommitted), 18 px initials circle, name truncated at 76 px, short age right-aligned, 7-char hash; code does not shift when blame finishes loading.
- [ ] Uncommitted lines: "You" + amber "uncommitted"; click opens the working-copy diff.
- [ ] Hover: upstream card (author, date, message, sha) plus a row "Show Diff", "Open in Log", "Copy Hash", "Cherry-pick", "Revert…".
- [ ] Right-click a row: Copy Commit SHA, Show Diff, Open in Log, Blame Revision, Cherry-pick, Revert….
- [ ] Editor right-click Git › "Cherry-pick Line's Commit…" / "Revert Line's Commit…" ask, then run; a conflict toast offers "Resolve".
- [ ] File History (Git › Current File › Show History) opens the Git Graph filtered to the file (upstream look, accepted).
- [ ] `zenith.git.blame_gutter: false` + restart → upstream gutter.
- [ ] Keyboard: palette "zenith git: cherry pick at cursor" works; card buttons have tooltips.

## 8. Risks and pitfalls

- **Lost upstream behaviour in the gutter.** The custom row must keep: click → commit view, hover card, right-click menu, highlighted sha. Review checks each against `blame_ui.rs:176-306`.
- **Wrong trait signature.** Copy parameter lists from `crates/editor/src/git/blame.rs:111-176` exactly; do not invent.
- **Gutter width jumping.** Widths are fixed numbers in `max_author_length` / `max_timestamp_width` / `blame_entry_non_text_width`; never compute them from data.
- **Dangerous refs.** Only `valid_sha` strings reach git, after `--end-of-options`.
- **Re-entrancy.** The right-click handler runs while the editor renders its gutter; deploy the menu with `editor.update` in the mouse handler (as upstream does), never during render.
- **Weak-model trap:** editing `commit_tooltip.rs` or `blame_ui.rs` to add buttons. Forbidden (D2, D3).

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop after UI-36 36.4 and UI-37 37.2 are merged; create branch ui/40-blame-and-history.
Follow ONLY this plan: /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-40-blame-and-history.md
and ERRATA-UI-00-01.md in the same folder. Do chunk 40.1 now, then 40.2, one commit each.
Fork rules:
- New code in crates/zenith_git (GPL-3.0-or-later). The only upstream line is the one in §6 (crates/git_ui/src/git_ui.rs).
- Keys only in assets/keymaps/zenith.json. Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Every git command goes through zenith_git::runner::run_git; only valid hex shas after --end-of-options.
- Conventional commits only.
Gates (unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  the chunk's cargo nextest and cargo clippy lines
If an API in the plan does not compile, STOP and report it with file:line.
Never push. Never edit upstream files beyond §6. Never delete, skip or weaken a test.
Report: files changed, gate commands with exit codes, upstream lines (git diff --numstat develop...HEAD -- . ':!crates/zenith*' ':!assets/keymaps/zenith.json'), screenshots the owner must take (plan §7).
```

## 10. Open questions for the owner

1. Replace upstream's blame gutter with the board layout (1 upstream line, D2) or keep upstream's? Recommendation: replace, with the setting to go back.
2. The rebuilt right-click menu drops "Open Commit Permalink" and "Blame Previous Revision" (upstream helpers are private). OK, or add a second upstream export line for them? Recommendation: OK for now.
3. File History as the board's bottom window with a commit list + file diff, or upstream's Git Graph tab filtered to the file? Recommendation: upstream tab.
4. Loading skeleton and the untracked-file card ("Add to Git ⌥⌘A"): upstream shows none. Build later? Recommendation: later.
5. `.git-blame-ignore-revs`: rely on `git config blame.ignoreRevsFile` (works today) or have Zenith pass `--ignore-revs-file` when the file exists (upstream edit in `crates/git/src/blame.rs:92`)? Recommendation: git config, documented.
6. Avatars: initials only (board) or upstream's remote avatars when available? Recommendation: initials (no network, matches the board).
