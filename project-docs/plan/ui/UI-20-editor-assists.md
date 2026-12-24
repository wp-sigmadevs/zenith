# UI-20 — Editor assists: completion, parameter info, quick docs, hook hover, quick fix, find and replace

| | |
|---|---|
| Boards | v3 `g10-editor-run/56-editor-assists.html` (+ `.png`); NOTES `g10-editor-run/NOTES.md` §56 |
| Feature plan | project-docs/plan/34 (looks), plan 44 (round 2 editor items), plan 19 (WordPress hooks) |
| Depends on | UI-00, UI-01 (`KeyCaps`, `Pill`, `Tone`) |
| Tier | T1 |
| Size | S/M, 2 chunks, about 6 builder-hours |
| Upstream lines | 4 changed lines: 2 in `crates/editor/src/code_context_menus.rs`, 2 in `crates/search/src/buffer_search.rs`; 2 appended blocks (about 20 lines each) |
| Crates | `zenith_look` (existing: new module `assists.rs`), `editor` and `search` (hooks) |

Verified against the fork `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. `c.` = `cx.theme().colors()`, `T::` = `zenith_ui::tokens::`.

## 1. Target (what the board shows)

- **Completion popup**: rows: lettered kind badge, label with matched letters bold (not only coloured), parameters, right: type (`?Coupon`) and source class (`CouponRepository`) columns; deprecated = strike-through + amber "deprecated" pill; selected row `--sel`. Docs panel on the right (signature, text, PARAMETERS, RETURNS, footer `⌃J full documentation`). Footer strip: `↵ Insert`, `⇥ Replace`, `⌃Space Show docs`, `esc Close`, right "1 of 8".
- **Completion states**: empty ("ⓘ No suggestions", `⌃Space again for all classes`); loading (spinner "Indexing 62%, results partial" under partial rows); error card ("ⓧ Language server not responding", "Intelephense stopped (exit code 1). Showing words from this file only.", buttons Restart server / Show log).
- **Parameter info ⌘P**: active parameter bold on `--sel`, description line of the active parameter, footer `⌘P show again`, `esc close`; overloads listed with `⌥↑ ⌥↓ switch overload 1 of 2`.
- **Quick documentation ⌃J**: signature, FQN, text, parameter table, RETURNS / THROWS / SINCE / EXAMPLE / SEE ALSO sections, footer `⌘B Source`, `F1 External docs`.
- **Hover card, WordPress hook** (hover 500 ms on a hook name string): name + kind pill + "3 callbacks", description with "Defined in CartService.php:28", `@param` line, callback rows (kind pill plugin/theme, callback, file:line, priority right), footer `⌘B Declaration`, `⌥F7 Usages`.
- **Quick-fix menu from the bulb ⌥↵**: items with icons (+ import/create, ✎ edits), separator, "Suppress for statement ›", "Edit inspection profile setting ›".
- **Find and replace in file ⌘F / ⌘R**: count "3 of 12", toggles Aa / .* / W (on = filled and outlined), prev/next, close; replace row with Replace ↵ and Replace all ⌥⌘↵. Regex error: red field, count "0", message under the field ("Unclosed group near index 12. …"). No results: red field, "No results" at the field end, message "Nothing matches in this file. Search in the project with ⇧⌘F, or turn off Match case."

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Completion list, kind letters, docs aside | BUILT (upstream) | `crates/editor/src/code_context_menus.rs`: `CompletionsMenu::render` :912-1235, kind letter :1666, `render_aside` :1236 | Footer strip, "N of M". |
| Deprecated items | PARTIAL | strike-through + muted colour `:1042-1058` | No "deprecated" label (board: never colour alone). |
| Matched letters bold | BUILT (upstream) | font weight reserved for fuzzy matches (`:1035-1037` comment) | none |
| Type / source columns | PARTIAL | detail label + `completion_detail_alignment` `:921,1088-1091` | Source class column needs LSP `labelDetails.description`; §10 Q2. |
| Completion empty / loading / error | MISSING | menu is not shown when empty | §10 Q3 (OUT of v1: needs completion-request state in the editor). |
| Parameter info, overloads | BUILT (upstream) | `crates/editor/src/signature_help.rs` (`current_signature` :281-288, multi-signature arrows :346) | Restyle only; footer text. §10 Q4. |
| Quick documentation / hover card | BUILT | hover card `crates/zenith_look/src/hover_card.rs` + adapter `crates/editor/src/hover_popover/zenith_card.rs` (one card: diagnostic + docs) | Footer `⌘B Source / F1 External docs`: §10 Q4. |
| WordPress hook hover card | PARTIAL (data only) | `WordPressIndex::hover` `crates/zenith_wordpress/src/zenith_wordpress.rs:473` → `HookHoverInfo` :60; `find_listeners` :410 | Not shown anywhere: a non-LSP hover source needs a new editor hover path. Plan 16/19 put it in the wp-hooks language server. OUT (§10 Q1). |
| Bulb + quick-fix menu | BUILT | `crates/zenith_look/src/bulb.rs` (Add to Agent Thread entry), suppress actions `crates/zenith_inspections/src/suppress.rs:129-130` | Item icons and "›" submenus: §10 Q5 (OUT). |
| Parameter hints, import folding, fold chip | BUILT | `zenith_look/src/hints.rs`, `crates/zenith_folds`, `zenith_fold_chip` `editor.rs:13491` | none |
| Find bar count | PARTIAL | `format!("{}/{}")` `crates/search/src/buffer_search.rs:202`, "0/0" `:208` | "3 of 12". |
| Regex error line | BUILT (upstream) | `query_error_line` `buffer_search.rs:437-443`, red border `:213-217` | none |
| No-results message | MISSING | count turns red (`:205`) only | Message line + "No results" text. |
| Toggle on-state "filled and outlined" | PARTIAL | upstream toggle buttons | §10 Q6. |

## 3. Decisions

- **D1. Only the cheap, board-visible gaps.** Completion footer + deprecated pill, find bar count wording + no-results line. Everything else on this board is built (hover card, hints, bulb, folds, signature help, regex error) or needs a new data path (hook hover, completion states, source column) and is listed in §10.
- **D2. Hooks are globals set by `zenith_look`**, same pattern as the hover card (`HoverCardRenderer`, `zenith_card.rs:71-74`): each upstream line calls a block fn that returns `None` when the global is unset, so stock behaviour stays.
- **D3. Footer contents** come from real bindings: `KeyCaps::for_action(&editor::actions::ConfirmCompletion::default(), window)` etc.; a hint whose action has no binding is not drawn. "N of M" = `selected_item + 1` of `entries.borrow().len()` (both `pub`, `code_context_menus.rs:259-260`).
- **D4. "3 of 12"** is a plain string change in upstream (`buffer_search.rs:202`): `format!("{} of {}", ..)` and `"0 of 0"` at `:208`. No hook; it is wording.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Completion footer | `h_flex().h(px(26.)).px(px(8.)).gap(px(12.)).border_t_1().border_color(c.border_variant)`; per hint `KeyCaps` + `Label(text).size(Custom(T::FS_SMALL)).color(Color::Muted)`; right `Label(format!("{} of {}", sel, total)).color(Color::Placeholder)` | `c.border_variant`, `c.text_muted` | 26 |
| Deprecated pill | `zenith_ui::Pill::new(("zenith-cmp-deprecated", ix), "deprecated").tone(Tone::Warning)` | `Tone::Warning` | 16 |
| No-results line | `Label::new("Nothing matches in this file. Search in the project with ⇧⌘F, or turn off Match case.").size(LabelSize::Small).color(Color::Error).mt_neg_1().ml_2()` (same look as `query_error_line`); the key in the sentence comes from `ui::text_for_action(&workspace::DeploySearch::default(), window, cx)` (`crates/ui/src/components/keybinding.rs:648`), sentence without the key clause when unbound | `Color::Error` | 12 |

## 5. Build chunks

Gate preamble (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_look
cargo clippy -p zenith_look --tests -- -D warnings
```
Fork rule: README.md must start with the `> [!IMPORTANT]` review line; add it if missing, never remove it. Test settings init (ERRATA 1): `let store = SettingsStore::test(cx); cx.set_global(store);`.

### Chunk 20.1 — Completion footer and deprecated pill

- Files: EDIT `crates/editor/src/code_context_menus.rs` (2 lines + appended block), NEW `crates/zenith_look/src/assists.rs`, EDIT `crates/zenith_look/src/zenith_look.rs` (`mod assists;` and `assists::init(cx)` in `init`), `crates/zenith_look/Cargo.toml` (`zenith_ui.workspace = true`).
- Steps:
  1. Append to `code_context_menus.rs`:
     ```rust
     /// Zenith: extra pieces of the completion menu, drawn by `zenith_look`.
     pub struct ZenithCompletionLook {
         pub footer: fn(&CompletionsMenu, &mut Window, &mut App) -> Option<AnyElement>,
         pub deprecated_tag: fn(usize, &mut App) -> Option<AnyElement>,
     }
     impl gpui::Global for ZenithCompletionLook {}
     fn zenith_footer(menu: &CompletionsMenu, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
         let look = cx.try_global::<ZenithCompletionLook>()?.footer;
         look(menu, window, cx)
     }
     fn zenith_deprecated_tag(ix: usize, deprecated: bool, cx: &mut App) -> Option<AnyElement> {
         if !deprecated { return None; }
         let look = cx.try_global::<ZenithCompletionLook>()?.deprecated_tag;
         look(ix, cx)
     }
     ```
  2. `CompletionsMenu::render` `:1222`: `Popover::new().child(..)` gains `.children(zenith_footer(self, window, cx)) // Zenith` after the list child (1 line).
  3. Row: the deprecated test at `:1040-1050` is inside a highlight closure. Hoist it: in the row builder, before the label, compute nothing new; instead add one line where the row's end children are built (`:1194-1204`, `.when_some(documentation_label, ..)`): `.children(zenith_deprecated_tag(item_ix, completion.source.lsp_completion(false).is_some_and(|c| c.deprecated == Some(true) || c.tags.as_ref().is_some_and(|t| t.contains(&CompletionItemTag::DEPRECATED))), cx)) // Zenith` (1 line).
  4. `assists.rs`: `footer(menu, window, cx)` per §4 with hints `editor::ConfirmCompletion` "Insert", `editor::ConfirmCompletionReplace` "Replace", `editor::ShowCompletions` "Show docs", `menu::Cancel` "Close" (skip unbound); `deprecated_tag(ix, cx)` per §4. `init` sets the global.
- Tests (`zenith_look/src/tests.rs`, existing editor test harness there):
  - `test_completion_footer_counts`: build an editor with a fake LSP returning 3 completions (pattern: `crates/editor/src/editor_tests.rs` `handle_completion_request`), open completions, select next → `assists::count_label(menu) == "2 of 3"` (pure helper used by `footer`).
  - `test_deprecated_tag_only_for_deprecated`: `zenith_deprecated_tag(0, false, cx)` is None; with true and the global set, Some.
  - Upstream suite: `cargo nextest run -p editor completion` stays green.
- Gate: add `cargo nextest run -p editor completion` and `cargo clippy -p editor --tests -- -D warnings`.
- Commit: `feat(zenith_look): completion footer and deprecated label`
- Reviewers: `code-reviewer`, `accessibility-engineer` (deprecated now has text, not only colour).

### Chunk 20.2 — Find bar wording and no-results line

- Files: EDIT `crates/search/src/buffer_search.rs` (2 lines + appended block), `crates/zenith_look/src/assists.rs`, `crates/zenith_look/Cargo.toml` (`search.workspace = true`).
- Steps:
  1. `:202` `format!("{}/{}", ..)` → `format!("{} of {}", ..)`; `:208` `"0/0"` → `"0 of 0"` (D4; 2 changed lines, wording).
  2. Appended block: `pub struct ZenithSearchHint(pub fn(&Window, &App) -> Option<AnyElement>); impl gpui::Global for ZenithSearchHint {}` and `fn zenith_no_results(window: &Window, cx: &App) -> Option<AnyElement>`.
  3. In `render`, `:522` `.children(query_error_line)` → `.children(query_error_line).children(self.query_error.is_none().then(|| self.active_match_index.is_none() && !self.query(cx).is_empty()).filter(|no| *no).and_then(|_| zenith_no_results(window, cx))) // Zenith` (the same changed line; total stays 3 changed lines in this file, 5 across the plan: see §6).
  4. `assists::no_results(window, cx)` per §4; the sentence is built by `pub(crate) fn no_results_text(key: Option<&str>) -> String`.
- Tests:
  - `search` crate: no test asserts the `N/M` label today (`rg -n '"[0-9]+/[0-9]+"' crates/search/src` finds only the two `0/0` code literals); if `cargo nextest run -p search` fails on the wording, STOP and report (never edit the test).
  - `zenith_look`: `test_no_results_hint_text`: `no_results_text(Some("⇧⌘F"))` == `"Nothing matches in this file. Search in the project with ⇧⌘F, or turn off Match case."`; `no_results_text(None)` == `"Nothing matches in this file. Turn off Match case or search the project."`.
- Gate: add `cargo nextest run -p search` and `cargo clippy -p search --tests -- -D warnings`.
- Commit: `feat(zenith_look): find bar "N of M" and a no-results hint`
- Reviewers: `code-reviewer`.

## 6. Upstream hooks

| File | Line | Change | Lines |
|---|---|---|---|
| `crates/editor/src/code_context_menus.rs` | 1222 | footer child | 1 |
| same | 1194-1204 | deprecated tag child | 1 |
| same | end of file | appended block | about 18, appended |
| `crates/search/src/buffer_search.rs` | 202, 208 | wording `N of M` | 2 (changed) |
| same | 522 | no-results hint | 1 (changed) |
| same | end of file | appended block | about 8, appended |

Total 5 of 5 lines. If the owner rejects the wording change (§10 Q7), the plan drops to 3.

## 7. Visual acceptance

Against `56-editor-assists.png`, screenshots of the running app (PHP file, Intelephense):
- [ ] Completion popup: footer with Insert / Replace / Show docs / Close keys and "1 of N"; deprecated item struck through with an amber "deprecated" pill.
- [ ] Docs aside, matched letters bold, kind letters: unchanged from upstream.
- [ ] ⌘F: "3 of 12"; bad regex shows the red field and the error line (upstream); a query with no hits shows the red "No results" count and the hint line.
- [ ] Hover card, parameter hints, bulb menu, import folding: unchanged (built).

## 8. Risks and pitfalls

- `code_context_menus.rs` and `buffer_search.rs` change often upstream; four lines to re-check per sync.
- The footer adds 26 px to the completion popover; `max_height_in_lines` is computed for the list only. Check the popover does not overflow the window bottom (it flips above the cursor when there is no room; verify on a screenshot near the window bottom).
- `KeyCaps::for_action` per footer render: four lookups per frame while the menu is open; fine.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch `develop` with UI-00 and UI-01 merged; create `ui/20-editor-assists`.
Follow UI-20-editor-assists.md, chunk 20.1 only, then stop and report. Then 20.2.
Fork rules:
- New code in crates/zenith_look. Upstream edits are exactly the lines and appended blocks §6 lists, each marked `// Zenith`.
- README.md must start with the `> [!IMPORTANT]` review line; add it if missing, never remove it.
- Nothing user-visible says "Zed". Colours from cx.theme() or zenith_ui::tokens; no hex literals.
- Tests: `let store = SettingsStore::test(cx); cx.set_global(store);`.
- Never push, never delete or weaken a test, never run cargo clean. A test that contradicts the plan: stop and report.
Gates (unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_look   (20.1 adds: -p editor completion; 20.2 adds: -p search)
  cargo clippy -p zenith_look --tests -- -D warnings   (plus -p editor / -p search for the chunk)
If an API in the plan does not compile, STOP and report; do not guess.
Report: files changed, gate commands with exit codes, tests added, screenshots for the owner (§7).
```

## 10. Open questions for the owner

1. **WordPress hook hover card**: data exists (`WordPressIndex::hover`, `find_listeners`) but no hover path shows it; the clean route is the wp-hooks language server (plan 19) returning hover markdown, which the built hover card already renders. Recommendation: plan 19, not a fork hover source.
2. **Source column** (`CouponRepository`): needs LSP `labelDetails.description` rendering in upstream's row. Recommendation: later; Intelephense support unchecked.
3. **Completion empty / loading / error states**: need the editor to keep "request finished with 0 items / failed" state. Recommendation: OUT of v1.
4. **Parameter info and quick-doc footers** (`⌘P show again`, `⌘B Source`, `F1 External docs`): small, but each is another upstream line. Recommendation: skip; budget is full.
5. **Quick-fix menu icons and "›" submenus**: upstream code-action menu has neither. Recommendation: OUT.
6. **Find toggles "filled and outlined"**: upstream toggle style. Recommendation: leave (UI-00 theme colours already change the look).
7. **"3 of 12" wording**: a direct upstream string change (2 lines). OK?
