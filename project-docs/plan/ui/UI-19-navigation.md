# UI-19 — Navigation: Go to Class / File / Symbol, Structure, usages, hierarchy

| | |
|---|---|
| Boards | v3 `g10-editor-run/57-navigation.html` (+ `.png`): cards "Go to Class", "Go to File", "Go to Symbol", "Structure tool window"; NOTES `g10-editor-run/NOTES.md` §57. The Search Everywhere cards on the same board belong to UI-14. |
| Feature plan | project-docs/plan/44 (round 2, navigation), plan 34 (Search Everywhere family) |
| Depends on | UI-00, UI-01 (`ZCheckbox`, `KeyCaps`, `Pill`, `EmptyState`, `InlineMessage`), UI-14 chunks 14.1-14.3 (`se_view::row`, `include_non_project`, frame on tokens) |
| Tier | T1 for 19.1; **T2 for 19.2** (adds a declaration-header scanner = an input loop over file text, workflow escalation rule) |
| Size | M, 3 chunks, about 10 builder-hours |
| Upstream lines | 2 changed lines in `crates/outline_panel/src/outline_panel.rs` + 1 appended block (about 15 lines) |
| Crates | `zenith_search` (existing), `zenith_navbar` (existing, new module `structure.rs`), `zenith` umbrella |

Verified against the fork `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. `c.` = `cx.theme().colors()`, `s.` = status, `T::` = `zenith_ui::tokens::`.

## 1. Target (what the board shows)

- **Go to Class ⌘O / Go to File ⇧⌘O / Go to Symbol ⌥⌘O**: no tab strip. Label "Enter class name" / "Enter file name" / "Enter symbol name" (12 px `--text-2`), then a 32 px focused field: search icon, query, right "☐ Include non-project items" + keycap of the same action (⌘O, ⇧⌘O, ⌥⌘O; pressing it again ticks the box, PhpStorm). Rows 26 px: lettered kind badge (C class, P PHP file, J JS, B Blade, m method, f function, c const), name with matched letters accent, namespace / folder in mono `--text-3`; tags: "library" (neutral pill, non-project), "modified" (amber pill, git-modified file), "core" (neutral pill, WordPress core); right end: folder group ("vendor", "includes", "tests") or value ("const = 3"). Selected row `--sel`. Footer: `↵ Open`, `⇧↵ Open in split` (files), `esc Close`.
- **Structure tool window ⌘7** (left dock): header "Structure" with ⋮ ×; toolbar: sort-by-visibility, sort alphabetically, | show fields, show inherited, show non-public, autoscroll-from-source, right `⌘F12` keycap. Rows 22 px mono: kind badge, visibility glyph `+` public / `-` private / `#` protected, name + parameter types `(string, Cart)`, right type or value (`int = 3`, `array`, `CouponRepository`, `float`, `void`); inherited members italic and dimmed. **Speed search**: typing filters; no match → field red border, "ⓧ No members match. Press esc to clear." in `--err`; matches → matched letters accent, "coup" shows 2 rows.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Go to Class / File / Symbol actions and keys | BUILT | `zenith_search.rs:151-159` open Search Everywhere on `Tab::Classes/Files/Symbols`; keys `assets/keymaps/zenith.json:11-13` | Board: single-kind look (no strip, label, checkbox in the field). |
| Include non-project items | PLANNED (UI-14 D9) | `SearchDelegate.include_non_project` (UI-14 14.3 step 9) | Field-end checkbox + "same key again ticks it". |
| Kind badges | BUILT | `symbol_badge` `zenith_search.rs:1859` (letter + colour by kind) | File-type letters (P/J/B) for Files: reuse the file icon (board badge = icon); no change. |
| library / modified / core tags | MISSING | in-project flag computed at `:978-1008`; git status via `GitStore::project_path_git_status` (`crates/project/src/git_store.rs:2305`), `FileStatus::is_modified` (`crates/git/src/status.rs:173`) | New tags. |
| Open in split | BUILT | `menu::SecondaryConfirm` handled for files (`render_match` split icon `:1711-1718`) | Footer hint only. |
| Show Usages popup | BUILT | `crates/zenith_search/src/usages.rs` (`UsagesModal`, 1008 lines), key `secondary-alt-f7` (`zenith.json:211`) | Frame restyle comes with UI-14 14.1 (it uses the same `Frame`). Nothing else. |
| Call hierarchy | BUILT (upstream) | `crates/call_hierarchy`; menu entries `crates/zenith_menus/src/editor_menu.rs:141-142` | Not on the board. No UI work. |
| Type hierarchy | MISSING | none | Not on the board: OUT (§10 Q4). |
| Structure tool window | PARTIAL | upstream `outline_panel` titled "Structure" by the dock block (`crates/workspace/src/dock.rs:2187,2199`); ⌘7 / ⌘F12 from the JetBrains base keymap (`assets/keymaps/macos/jetbrains.json:81,147`) | Rows are tree-sitter outline text (`outline::render_item`, `outline_panel.rs:2545-2552`): no visibility glyph, no right-aligned type, no kind badge. |
| Structure toolbar (sort, filters) | MISSING | upstream footer has filter field + pin + hide-symbols (`render_filter_footer` `outline_panel.rs:5460`) | §10 Q2 (OUT of v1). |
| Speed search no-match message | PARTIAL | filter editor exists (`outline_panel.rs:143,1072`) | No red state, no message. §10 Q3. |
| Inherited members | MISSING | outline has only the file's own items | OUT (needs a language server type hierarchy). |

## 3. Decisions

- **D1. "Go to" = Search Everywhere in single-kind mode.** `SearchEverywhere.single_kind: bool`, true when opened by `GoToClass/GoToFile/GoToSymbol`. Then: no tab strip, a label row, the checkbox and keycap at the field end, footer per kind. Tab and Shift-Tab still switch tabs (they leave single-kind mode: the strip appears). Rejected: three new pickers (duplicate search code).
- **D2. Same key again ticks "Include non-project items"** in single-kind mode (`open` with the same tab while single-kind → flip `include_non_project`, refresh). Mirrors UI-16 D3 for ⌘E.
- **D3. Tags** computed in `render_match` from data already at hand: `library` = match not in project (`in_project` false; keep it on `SearchMatch::Symbol`/`File` as a `bool`); `modified` = `project.git_store().read(cx).project_path_git_status(&path, cx).is_some_and(|s| s.is_modified())`; `core` = WordPress core path (path contains `/wp-includes/` or `/wp-admin/`; plain string check, no regex). Pills `zenith_ui::Pill` (neutral / `Tone::Warning`).
- **D4. Structure rows via one outline-panel hook.** The label element in `render_outline` asks a Zenith global first; `zenith_navbar::structure` draws badge + visibility glyph + name + params + right type from the outline item and the buffer text of its range. Falls back to upstream when the global is unset or the language is not PHP/JS/TS. Rejected: a second Structure panel (duplicates tree, collapse, filter, autoscroll).
- **D5. Header scanner** (19.2): reads at most the first 512 chars of the item's `range`, single pass: visibility keyword (`public|protected|private`), `static`, parameter types between the first `(` and its matching `)` (depth counter, stops at 512), return type after `):` up to `{` / `;` / newline, property type before `$name`, const value after `=`. Linear time, no regex, no allocation per char. Unit tests with literal expected values.
- **Component gap:** none.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Label row | `Label::new("Enter class name").size(Custom(T::FS_SMALL)).color(Color::Muted)`, `px(18.)` left padding, `pt(px(10.))` | `c.text_muted` | 12 |
| Field | UI-14 `render_editor` field (44 px row) shrunk to 32 px in single-kind mode, end slot: `ZCheckbox::new("zenith-goto-non-project", self.include_non_project.into()).label("Include non-project items")` + `KeyCaps::for_action(action, window)` | kit | 32 |
| Row | UI-14 `se_view::row(..)` at 26 px; end slot: tags then right text | kit | 26 |
| Tags | `Pill::new(("zenith-goto-tag", ix), "library")`, `"modified"` with `Tone::Warning`, `"core"` | kit | 20 |
| Footer | UI-14 `se_view::footer` with `(menu::Confirm, "Open")`, files: `(menu::SecondaryConfirm, "Open in split")`, `(menu::Cancel, "Close")` | kit | 34 |
| Structure row | `h_flex().gap(px(6.))`: `symbol_badge`-style 14 px letter box; glyph `Label("+"/"-"/"#").buffer_font(cx).color(Color::Muted)`; name `HighlightedLabel::new(name, positions).buffer_font(cx)`; params `Label("(string, Cart)").buffer_font(cx).color(Color::Muted)`; spacer; right `Label(ty).buffer_font(cx).size(Custom(T::FS_SMALL)).color(Color::Muted)`; `.italic()` on the name when `static` (board `boot()`, `register()`) | `c.text`, `c.text_muted` | 22 |
| No-match message | `InlineMessage::new(Tone::Error, "No members match. Press esc to clear.")` | `s.error` | 20 |

## 5. Build chunks

Gate preamble (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_search          # 19.2/19.3: -p zenith_navbar -p outline_panel
cargo clippy -p zenith_search --tests -- -D warnings
```
Fork rule: README.md must start with the `> [!IMPORTANT]` review line; add it if missing, never remove it. Test settings init (ERRATA 1): `let store = SettingsStore::test(cx); cx.set_global(store);`. Existing tests `bound_to(&GoToClass, ..)` (`zenith_search.rs:4467-4469`, `:4630-4632`) must stay green.

### Chunk 19.1 — Single-kind Go to popups and tags

- Files: EDIT `zenith_search.rs`, `se_view.rs`.
- Steps:
  1. `SearchEverywhere::open(workspace, tab, single_kind: bool, ..)`: the three actions pass `true`; `Toggle` and the rest `false`. Store `single_kind` on the modal and the delegate.
  2. Render: `single_kind` → skip the tab strip, add the label row (D1 text per tab), field end slot per §4. `cycle_tab` (`:449`) sets `single_kind = false`.
  3. `open` with the same tab while single-kind → flip `include_non_project`, refresh (D2).
  4. Tags (D3): add `in_project: bool` to `SearchMatch::Symbol` and `SearchMatch::File` where they are built (`search_symbols` `:978-1008`, `search_files` `:1186`; files: `in_project = !entry.is_ignored && worktree.is_visible()`). Render pills in the row end slot.
  5. Footer per kind.
- Tests:
  - `test_go_to_class_opens_single_kind`: dispatch `GoToClass` → modal `single_kind == true`, no `zenith-se-tab-*` selectors drawn, label "Enter class name" present (`debug_selector` `zenith-goto-label`).
  - `test_go_to_same_key_ticks_non_project`: dispatch `GoToFile` twice → `include_non_project == true`, modal open.
  - `test_tab_leaves_single_kind`: in single-kind, dispatch `zenith_search::NextTab` (`zenith_search.rs:100`, handled by `cycle_tab` `:449`) → `single_kind == false`.
  - `test_modified_tag_for_git_modified_file`: `FakeFs` repo with `a.php` committed then changed (`fs.set_status_for_repo`, pattern in `crates/project/src/git_store` tests) → tag "modified" computed by the pure fn `tags_for(in_project, status, path) == ["modified"]`.
  - `test_core_tag_for_wp_includes`: `tags_for(false, None, "wp-includes/plugin.php") == ["library", "core"]`.
- Commit: `feat(zenith_search): single-kind Go to popups with non-project toggle and tags`
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 19.2 — Structure rows (T2: header scanner)

- Plan-first: per the workflow, an Opus reviewer reads this chunk's test table before code; R1 on the full diff.
- Files: NEW `crates/zenith_navbar/src/structure.rs`; EDIT `crates/zenith_navbar/src/zenith_navbar.rs` (`pub mod structure;` + `init` sets the global), `crates/zenith_navbar/Cargo.toml` (`outline_panel.workspace = true`, `zenith_ui.workspace = true`), `crates/outline_panel/src/outline_panel.rs` (2 lines + appended block), umbrella `zenith.rs` (call `zenith_navbar::structure::init(cx)` inside the existing navbar cfg).
- Steps:
  1. Upstream, `outline_panel.rs:2545`: `let label_element = outline::render_item(` → `let label_element = zenith_structure_label(outline, string_match, cx).unwrap_or_else(|| outline::render_item(` and `:2552` `.into_any_element();` → `.into_any_element()); // Zenith`.
  2. Append at the end of `outline_panel.rs`:
     ```rust
     /// Zenith: lets `zenith_navbar` draw Structure rows (visibility, types).
     pub struct ZenithStructureLabel(
         pub fn(&OutlineItem<language::Anchor>, Option<&StringMatch>, &App) -> Option<AnyElement>,
     );
     impl gpui::Global for ZenithStructureLabel {}

     fn zenith_structure_label(
         outline: &OutlineItem<language::Anchor>,
         string_match: Option<&StringMatch>,
         cx: &App,
     ) -> Option<AnyElement> {
         let hook = cx.try_global::<ZenithStructureLabel>()?.0;
         hook(outline, string_match, cx)
     }
     ```
     (`Outline` alias is private, `outline_panel.rs:110`; the hook names `OutlineItem<language::Anchor>`.)
  3. `structure.rs`: `pub struct Header { visibility: Option<Visibility>, is_static: bool, params: Option<String>, ty: Option<String>, value: Option<String> }`; `pub fn scan(header: &str) -> Header` (D5). `label(outline, string_match, cx)`: the scanner input is `outline.text` (the tree-sitter outline text; the hook has no buffer or project handle). Returns `None` when `scan` finds nothing, so upstream's label is drawn.
  4. Kind badge letter from the first keyword in `outline.text` (`class|interface|trait|enum` → C/I/T/E, `function` → m when depth > 0 else f, `const` → c, `$` → f (field)).
- Tests (`structure.rs`, literal values):
  - `scan("public function applyCoupon(string $code, Cart $cart): Cart")` → visibility Public, params `"(string, Cart)"`, ty `"Cart"`.
  - `scan("private readonly CouponRepository $coupons")` → Private, ty `"CouponRepository"`.
  - `scan("public const MAX_COUPONS = 3")` → Public, ty None, value `"3"`; right text renders `= 3`.
  - `scan("protected function resolveRate(Coupon $c): float")` → Protected, `"(Coupon)"`, `"float"`.
  - `scan("function f(")` (unclosed) → params None, no panic.
  - `scan(&"(".repeat(100_000))` returns within the 512-char cap (assert `params.is_none()`); test runs in < 50 ms (linear-time rule, masking lessons).
  - Outline-panel fallback: `cargo nextest run -p outline_panel` stays green with no global set.
- Before 19.2, run this probe and paste its output into the report: open a PHP file in the running app's Structure panel and copy one row's text (or log `outline.text` in a test with the PHP grammar). If the PHP outline text does not include parameter lists, STOP: the scanner then has no input and the owner decides (§10 Q1).
- Commit: `feat(zenith_navbar): Structure rows with visibility, parameter and return types`
- Reviewers: `code-reviewer` (Opus), `security-engineer` not needed (no trust boundary), `performance-engineer` (runs per visible row per frame: scan is O(512)).

### Chunk 19.3 — Structure speed-search no-match message

- Files: EDIT `crates/outline_panel/src/outline_panel.rs` (upstream, same hook family): extend the appended block with `pub struct ZenithStructureEmpty(pub fn(&str, &App) -> Option<AnyElement>)` and one line in `render_main_contents` (`:5254`) where the panel draws its "no matches" state. This adds a 3rd changed upstream line (budget 3/5).
- Steps: the empty branch is `if self.cached_entries.is_empty()` at `outline_panel.rs:5262`, header "No matches for query" at `:5264` when `query.is_some()`; replace that branch's element with `zenith_structure_empty(query, cx).unwrap_or_else(|| <upstream element>)`. `zenith_navbar::structure::empty(query)` = `InlineMessage::new(Tone::Error, "No members match. Press esc to clear.")`.
- Tests: `outline_panel` suite green; `structure::empty("zzz")` returns Some.
- Commit: `feat(zenith_navbar): Structure no-match message`
- Reviewers: `code-reviewer`.

## 6. Upstream hooks

| File | Line | Change | Lines |
|---|---|---|---|
| `crates/outline_panel/src/outline_panel.rs` | 2545, 2552 | label via `zenith_structure_label` | 2 (changed) |
| same | `render_main_contents` empty branch | `zenith_structure_empty` | 1 (19.3) |
| same | end of file | appended block (2 globals, 2 fns) | about 25, appended |

Total 3 of 5 lines, plus one appended block.

## 7. Visual acceptance

Against `57-navigation.png`, screenshots of the running app:
- [ ] ⌘O: label "Enter class name", 32 px field with checkbox + ⌘O keycap, no tab strip; ⌘O again ticks the box.
- [ ] ⇧⌘O and ⌥⌘O likewise; footer shows Open / Open in split (files) / Close.
- [ ] Tags "library", "modified" (amber), "core" on the right rows.
- [ ] Tab from a Go to popup shows the full strip.
- [ ] ⌘7 Structure on a PHP class: badges, + / - / # glyphs, parameter types, right-aligned types and `= 3`, static italic.
- [ ] Structure filter "zzz": red message "No members match. Press esc to clear."
- [ ] ⌥⌘F7 usages popup uses the tokenised frame (via UI-14 14.1).

## 8. Risks and pitfalls

- The PHP outline text may not carry parameters or return types (depends on the PHP grammar's `outline.scm` in the PHP extension). 19.2 starts with a probe and stops if so.
- `render_outline` runs for every visible row each frame: the hook must not allocate more than the label strings; `scan` caps input at 512 chars.
- `in_project` on `SearchMatch` changes a shared enum: update every constructor (`rg -n "SearchMatch::File \{|SearchMatch::Symbol \{"`).
- Git status read per visible row: `project_path_git_status` is a map lookup; fine.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch `develop` with UI-14 chunks 14.1-14.3 merged; create `ui/19-navigation`.
Follow UI-19-navigation.md, chunk 19.1 only, then stop and report. Then 19.2 (T2: plan review first, run its probe first), then 19.3.
Fork rules:
- Code in crates/zenith_search and crates/zenith_navbar. Upstream edits only the lines and appended block in crates/outline_panel/src/outline_panel.rs that §6 lists.
- README.md must start with the `> [!IMPORTANT]` review line; add it if missing, never remove it.
- Nothing user-visible says "Zed". Colours from cx.theme() or zenith_ui::tokens; no hex literals.
- Tests: `let store = SettingsStore::test(cx); cx.set_global(store);`; `.id(..)` before group/hover/click; key-press tests send a KeyUpEvent after simulate_keystrokes.
- Never push, never delete or weaken a test, never run cargo clean. A test that contradicts the plan: stop and report.
Gates (unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_search   (19.2/19.3: -p zenith_navbar -p outline_panel)
  cargo clippy -p zenith_search --tests -- -D warnings   (19.2/19.3: -p zenith_navbar -p outline_panel)
If an API in the plan does not compile, STOP and report; do not guess.
Report: files changed, gate commands with exit codes, tests added, screenshots for the owner (§7).
```

## 10. Open questions for the owner

1. **Structure types need the outline text to carry signatures.** If the PHP grammar's outline gives only names, types need the buffer text (a project handle in the hook, a 4th upstream line) or LSP document symbols (Intelephense `detail`). Recommendation: decide after the 19.2 probe.
2. **Structure toolbar** (sort by visibility / alphabetical, show fields / inherited / non-public): upstream panel has none; each is a new filter in an upstream crate. Recommendation: OUT of v1; sort alphabetically first if wanted.
3. **No-match message** costs a 3rd hook line (19.3). OK, or skip?
4. **Type hierarchy** (not on the board): OUT; call hierarchy already exists upstream.
5. **"Open in new tab" ⌘↵** on the board footer is a placeholder (NOTES §57). Not planned.
