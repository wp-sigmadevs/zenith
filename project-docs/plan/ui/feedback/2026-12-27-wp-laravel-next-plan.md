<!-- Written by the lead-engineer agent (Opus), 2026-12-27. Owner decisions: 2026-12-27-board-batch-decisions.md -->
# Build plan: WordPress (27), Laravel (28) and Next.js (29) panels

Based on HEAD `ca8ef09b72` plus the uncommitted row and header work, treated as landed. I only read files: no cargo run, nothing compiled, nothing rendered.

## DECISION
- **S0 comes first:** one small kit chunk (T1). Then **W1, L1 and N1 run in parallel** (T1, one Sonnet builder each, separate crates).
- **Why S0:** all three panels need the same column header, footer, tab count and filter field. They also all need `zenith.json` edits, which would conflict three ways.
- **Later chunks (all T2):** W2, W3, L2, L3, L4, L5, N2, N3, N4.
- **Dropped, no possible data source:** WordPress "exited with code 101" (the indexer runs in-process) and Next.js "not valid TSX" (we do not parse TSX).
- **Buckets:** panels and gutter = fork crates. Next.js client-hook diagnostics and route completion = existing in-crate providers. No extension fits.
- **Upstream overlap:** none found in the code I read; zed.dev was not checked.
- **Upstream lines: 0 of 5** in every chunk. `assets/keymaps/zenith.json` is our file.

## Already done or outdated in UI-26/27/28
- **Done:** titles, 36 px header with hide button, 24 px rows, `zenith_ui` dependencies, row click and keyboard selection.
- **Outdated:**
  - `ListItem`/`ROW_HEIGHT` steps, and all line numbers.
  - "ErasedEditor has no typed subscribe": it has one, `crates/ui_input/src/ui_input.rs:29-43`.
- **Wrong:**
  - `Count` for uses: it is the red error counter.
  - `H_STATUS` for the footer: the board shows 30 px.
  - UI-27's "Closure" default: `action` is also `None` for invokable controllers.
  - UI-28's depth rule: it contradicts its own test and the board.
  - UI-26 step 5: it misses the `set_hooks` path.

## Rules for W1, L1 and N1
1. **Filter field:**
   - Create the `TextField` lazily in `render`, so `new(..)` keeps its signature and existing tests still compile.
   - Set its text from the current query **before** subscribing. The WordPress fixture calls `set_search_query("zz_")` with no window.
2. **Focus:**
   - Corrected 2026-12-29: `focus_handle` stays on the root, because the workspace asks it whether the panel has focus and the filter must count. A second handle, `list_focus`, is the tab stop on an always-rendered list container that holds the list or the empty state. The root handle forwards to it, and `Panel::activation_focus_handle` returns it.
   - Keep `key_context` and the action handlers on the root.
   - Existing `focus_handle(cx).is_focused(window)` tests check `list_focus` instead.
3. **Tab:** handlers call `window.focus_next(cx)` / `window.focus_prev(cx)`. A panel is not modal, so Tab leaves at its ends (precedent `crates/zenith_deploy/src/panel.rs:2206-2208`). Do not use `move_focus`.
4. **Tab order:** section tabs, filter, re-index, chips, list.
5. **Keys in the filter:**
   - Down, Up and Enter act on the list. Single-line editors pass Down on (`crates/editor/src/navigation.rs:272`), and Enter is only bound to Newline in full editors.
   - Esc clears the text; if already empty, it focuses the list. Esc in the list goes to the editor, as today.
6. **Screen reader:**
   - The selected row gets `.aria_active_descendant()`. None of the three panels has it, so moving the selection is probably silent today.
   - Every badge's meaning is in the row label. Decorative icons are silent.
7. **Fixed values:**

| Part | Value |
|---|---|
| Filter row | padding 8 10 6, gap 6 |
| Field | 26 px (token wins over the board's 28) |
| Re-index | `ZButton::icon_only`, 24 px, `RotateCw` |
| Chips row | padding 2 10 8, gap 6, kit `Pill` 20 px |
| List | padding 4 0 |

8. **Counts:** tab and chip counts are totals, not filtered. Delete the temporary "N hooks/routes" header label.
9. **Re-index:** the panel emits an event and `Wiring` subscribes in `ensure_panel`. It clears that project's scan entries and calls the existing `refresh(cx)`. No new task or timer.
10. **Speed:** no lock, file read or sort in `render`; build rows only on index, filter or fold changes. Keep `uniform_list`, every item 24 px.

---

## S0: kit parts (T1, first)
**Files:** new `crates/zenith_ui/src/tool_list.rs`; `zenith_ui.rs`, `field.rs`, `choice.rs`, `focus.rs`; `assets/keymaps/zenith.json`.

**Build:**
- `tool_row(id, selected, cx)` and the tree chevron, moved from the three local copies (`wp_hooks_panel.rs:450,467`, `laravel_panel.rs:376`, `nextjs_panel.rs:298`). Leave the todo, problems and agent_review copies alone.
- `ToolColumns`: 24 px, padding 0 16 0 14, gap 8, 11 px 600 uppercase, tracking .06em, muted, 1 px bottom border.
- `ToolFooter`: 30 px, padding 0 12, 12 px muted, 1 px top border. Left: 13 px ok-circle + text. Right: key caps + word.
- `ZTab::count(..)`: 11 px muted; spoken "Routes, 42".
- `TextField`:
  - `.aria_label(..)` without a visible label (today `.label()` always draws one, `field.rs:135` and the `field(label, ..)` branch).
  - `.key_hint(action)` as a trailing cap.
  - `.on_change(..) -> Subscription`, so the panels need no new dependency and `Cargo.lock` stays put.
- Action `zenith_ui::FocusFilter`, plus its no-op in `zenith_ui::init` (that init keeps the actions linked).
- Keymap:
  - `WpHooksPanel`, `LaravelPanel`, `NextJsPanel`: add `tab`, `shift-tab`, `secondary-f`.
  - Three new `<Panel> > Editor` blocks: `tab`, `shift-tab` only.
  - Keep the existing left/right lines; two tests check their exact context string.

**Tests:**
- Row 24 px, columns 24 px, footer 30 px.
- Field with only an aria name is 26 px high in total.
- Tab with count 42 is spoken "Routes, 42".
- `on_change` fires once with `"ab"` after typing "ab" in one input.

**Check:** `cargo check -p zenith`, `cargo nextest run -p zenith_ui -p zenith_search -p zenith_wordpress -p zenith_laravel -p zenith_nextjs -p zed`, `./script/clippy -p zenith_ui`.

**Risks:**
- `field.rs`, `badge.rs` and `button.rs` have another agent's uncommitted edits. Start after they are committed.
- Between S0 and the panel chunks, Tab does nothing in these panels. Do not ship S0 alone.

---

## W1: WordPress hooks (T1)
**Files:** `crates/zenith_wordpress/src/{wp_hooks_panel,zenith_wordpress,setup}.rs`.

| Board | Now | Build |
|---|---|---|
| Field "Filter hooks" ⌘F, button "Re-index" | `set_search_query` :324, no field | field + button |
| Chips All / Actions / Filters + counts | Buttons :613-632 | `Pill` with totals |
| Columns Hook, flex, Source, Uses (30 px, right) | none | `ToolColumns` |
| Row: 12 px chevron, `A` ok / `F` accent badge, mono 13 px name, source 11 px muted, uses pill 18 px | `"{}L / {}D"` :383 | replace |
| Children indent 44: `do_action` + `file.php:2012`; callback + `p10` + location | `[def]` :400, `[{priority}]` :430 | replace |
| Footer "214 hooks · 38 files", "↑↓ ⏎ jump" | none | `ToolFooter` |

**Behaviour and data:**
- `A`/`F` tooltips are "Action"/"Filter". A filter's definition child says `apply_filters`.
- **Uses** = listener count, spoken "9 listeners". Small local helper, not `Count`.
- **Source:** new `HookSummary.source`, set in `hook_summaries` (built only at `zenith_wordpress.rs:394`). In order:
  1. `core`, if in `CORE_HOOKS` or defined under `wp-includes`/`wp-admin`.
  2. The plugin or theme folder under `wp-content`.
  3. The project folder name.
  4. "–", spoken "source unknown". Never guess "plugin".
- **Listener icon:** bolt; code icon for closures. Closure text is `{closure}`. Show "N args" only when it is not 1.
- **Files:** new O(1) `file_count()` over `indexed_files`. Update it in the path that both `set_hooks` :112 and `reload_hooks` :119 use.
- While filtering, the footer says "12 of 214 hooks · 38 files".
- **Empty:** `hooks` is never empty, because 18 core names are always added. Show "No hooks indexed yet" with a Re-index button when `file_count() == 0`. No filter match: "No hooks match "xyz"".
- **Left out, no data:** "core 6.8", the "pattern" badge, progress counts, "Set WordPress core path…", and the REST/Blocks/Enqueue tabs. No tab row until a second section exists.

**Tests:**
- Fixture `/p/p.php`: with "zz_", the footer starts "2 of " and ends "1 file" (singular).
- `/p/wp-content/plugins/acme/a.php` gives source `acme`; `init` gives `core`; a listener-only unknown hook gives "–".
- `zz_alpha` shows uses 1; its children read `apply_filters` and `p10`.
- With the real default and Zenith keymaps: Tab from the filter reaches the re-index button; ⌘F from the list focuses the filter; "down enter" from the filter expands row 0.
- Esc with "zz" clears the text and keeps focus; a second Esc focuses the list.
- Re-index after a file change shows the new hook.

**Existing tests that must change:** none expected. If one does, stop and report.

**Performance:** the filter lowercases every name on each keystroke (`build_rows` :143), up to 500,000 hooks. Use an ASCII case-insensitive compare without allocating.

---

## L1: Laravel routes (T1)
**Files:** `crates/zenith_laravel/src/{laravel_panel,setup}.rs`.

| Board | Now | Build |
|---|---|---|
| 36 px tabs with counts | Buttons :554-571 | `ZTab` "Routes N", "Views N" in a `TabList` |
| Field "Filter routes by URI, name or action" ⌘F | `set_search_query` :108, no field | field; "Filter views" on Views |
| Columns Method 56, URI flex, Name 128, Action 190 | none | `ToolColumns`; Views: View, File |
| Badge 56 px centred: GET ok, POST accent, PUT/PATCH warn, DELETE error | coloured text :336-346 | `Badge` |
| URI mono 13; name mono 12 muted; action mono 12 method colour | one line + `file:line` :351 | columns |
| Footer "42 routes · route:list 0.9 s", "⏎ open action" | none | "N named routes · routes/*.php", "⏎ open route" |

**Behaviour and data:**
- **Narrow panel:** the default is 360 px, the board is about 620. Header and rows share the same flex widths: Method fixed 56, URI basis 160 and growing, Name 128 and Action 190 shrinking. All use `min_w_0` and truncate, so columns stay aligned.
- **Action:** `[OrderController::class, 'index']` shows as `OrderController@index`; `None` shows as "–". Use plain string splitting, not a regex.
- Add a leading `/` for display only. Do not invent an `/api` prefix.
- **Honest limit:** the index holds only routes with `->name(`. The empty text says so: "No named routes found", with "Open routes/web.php" if that file exists, and "Refresh".
- Move file and line to the tooltip and `aria_description`. Leave `row_label` unchanged, so `test_row_labels_say_which_row_is_selected` still holds.
- Left/right keep switching Routes and Views.

**Tests:**
- The action formatter: the array form above; `Ctrl@m` unchanged; `None` gives "–".
- `PATCH` uses the warning tone, `DELETE` the error tone.
- Query "ordercontroller@index" finds the route written in array form (match raw and displayed action).
- Header and row Name columns share the same x at 360 px and 620 px.
- Tabs are spoken "Routes, 2" and "Views, 1".
- Tab, ⌘F and Esc as in W1.

**Existing tests that must change:** none expected.

---

## N1: Next.js route tree (T1)
**Files:** `crates/zenith_nextjs/src/{nextjs_panel,setup}.rs`; two lines in `zenith.json` if question 1 is yes.

| Board | Now | Build |
|---|---|---|
| Field "Filter routes, files or methods" ⌘F, button "Re-scan" | none | field + button |
| Chips All / Pages / APIs + counts | Buttons :456-480 | `Pill` |
| Columns Route, flex, Kind | none | `ToolColumns`; no "Runs on" until N2 |
| Section heads 24 px, padding 0 10 0 12, 11 px 600 caps | none | "app/ · App Router", "Layouts and boundaries · N" |
| Tree rows: left 8 + 16×depth, chevron or 12 px gap, mono URL, group in 11 px muted | flat rows :248 | tree |
| Badges: LOADING, ERROR (icon), LAYOUT, then PAGE or methods + API (accent) | text | `Badge` |
| Footer "next 15.1 · 31 routes", "⏎ open file" | none | "31 routes", "⏎ open file" |

**Behaviour and data (existing `AppRoute` only):**
- **One node = one directory** holding a page or route handler. Layout, loading and error files in it become badges. This keeps `app/about` and `src/app/about` as two rows, which an existing test requires.
- Every layout, loading, error, not-found and template file is also listed in "Layouts and boundaries" by relative path (`app/layout.tsx`), in the All view only.
- **Depth** = number of existing ancestor nodes: `/api/orders` under `/` is 1, `/blog/:slug` is 2.
- Sort by path segments, so `/blog/:slug` comes before `/blog-x`.
- All = pages + APIs. The board's 31 = 19 + 8 + 4 server actions fits this.
- `rows` holds only selectable rows; a separate `items` list adds the section heads. Selection skips heads, and scrolling maps a row to its item.
- While filtering, keep ancestor rows of a match and ignore folding.
- **Empty:** "No app/ folder found". Do not mention `pages/` until N2 reads it. Leave out "Create app/page.tsx": creating files is not existing data.

**Tests:**
- The depth and sort examples above.
- `(marketing)/pricing/page.tsx` shows `/pricing` with group `(marketing)`.
- `/` with page and layout is one row with badges LAYOUT, PAGE.
- Left on a parent hides its children; right shows them.
- Query "post" keeps `/api/hook` (method match).
- Tab, ⌘F and Esc as in W1.

**Existing tests that must change (needs your OK: the board replaces the flat list):**

| Test | New literals |
|---|---|
| `test_row_labels_say_kind_methods_file_and_selection` | 0 "Page /, page.tsx, selected"; 1 "Page /about, page.tsx"; 2 the API label; 3 "Layout /, layout.tsx" |
| `test_selection_follows_its_file_across_rebuilds` | start 1; after insert 2; Pages (3, 2); All (5, 2); after removal (4, 2) |
| `keyboard_selects_filters_opens_and_hands_back` | "down enter" opens `app/about/page.tsx`; the left/right part changes only with question 1 |

By my reading the other panel tests keep their numbers (All 4, Pages 2, APIs 1).

**Check for W1, L1 and N1:** `cargo check -p zenith`, `cargo nextest run -p <crate>`, `./script/clippy -p <crate>`; N1 also `-p zed -p zenith_search` if it edits the keymap. Break each new behaviour once to prove its test fails. Then one Sonnet review, accessibility review, and ux-reviewer on real-app screenshots at default and board width. Performance review for W1 and N1.

---

## Later chunks (T2: Opus plan, Opus review)

| Chunk | Content and data source | Main limits |
|---|---|---|
| **W2** | Index progress ("1,204 / 3,980 files", 4 px bar, skeletons), pattern badge, gutter bolt on hook lines | Worker counters are shared state. Copy the crease pattern in `crates/zenith_http/src/gutter.rs:65`, but scan off the main thread. |
| **W3** | REST, Blocks and Enqueue indexers + tab row; core version from `wp-includes/version.php` | New untrusted-input parsers; reuse the 2 MiB, 4 KiB-line and 10,000-per-file caps. |
| **L2** | `php artisan route:list --json`: all routes, time, loading, error and stale states; Enter opens the controller method | **Runs project code.** Trusted projects only, no shell, 30 s timeout, 8 MiB cap, one run at a time, kill on drop, keep the last good list. `util::command::new_command`. Security review. |
| **L3** | Artisan tab, running cards, Tinker | Terminal task via `schedule_resolved_task` (`crates/workspace/src/tasks.rs:70`); arguments never joined into a shell string; confirm destructive commands. After L2. |
| **L4** | Keys tab: Config, Lang, Env | `setup.rs:5-7` deliberately skips `.env` today. Store key names only; never keep, log, copy or speak values. Security review. |
| **L5** | Route completion badge and detail in `zenith_php_tools` | Changes the shared `StringCompletionSource` (`string_completions.rs:27`). |
| **N2** | SERVER/CLIENT and "Runs on", Pages Router, server actions, Next version, scan progress | Must read page files; only handlers are read now. `detect_component_boundary` misjudges `"use client"` followed by a comment or placed after imports: fix first. Keep the 1 MiB cap. |
| **N3** | Client-hook warnings + "use client" quick fix | `analyze_component_safety` has no caller yet. `merge_lsp_diagnostics` (`crates/project/src/lsp_store.rs:13829`), `add_code_action_provider` (`crates/editor/src/code_actions.rs:579`). After N2. |
| **N4** | Route completion detail | After L5. |

## OWNER QUESTIONS

| # | Question | Recommendation | Blocks |
|---|---|---|---|
| 1 | Next.js left/right: fold the tree instead of cycling the filter? The filter stays on the chips and in the command palette. | Yes; otherwise the tree has no keyboard fold | **N1 keys** |
| 2 | Keep the Laravel Views tab, which the board does not show? | Yes, it works today | no |
| 3 | WordPress source: plugin/theme folder, then project folder, else "–"? | Yes | no |
| 4 | Widen the defaults (340/360/360) towards the boards (460/620/480)? | Yes for new users; keep saved widths | no |
| 5 | Run `php artisan` when the panel opens in a trusted project? | Yes, trusted only | **L2, L3** |
| 6 | Laravel Enter opens the controller, ⌥Enter the route line? | Yes | L2 |
| 7 | May the Keys tab read `.env`, showing names only? | Yes, never keeping values | **L4** |
| 8 | Build REST, Blocks and Enqueue now? | After W1 and W2 | **W3** |

## BUILD ORDER
1. The other agents' kit and row work is committed.
2. S0.
3. W1, L1 and N1 in parallel. Cargo runs queue on the shared target directory; keep at least 30 GiB free.
4. L2 and N2 (largest visible gaps), then W2.
5. L3, L4, N3, W3, L5, N4.

## PLAN DOC FIXES (docs-editor)
- `/Users/radiustheme/GithubRepos/zenith/project-docs/plan/ui/UI-26-wordpress-tools.md`, `UI-27-laravel-tools.md`, `UI-28-nextjs-tools.md`: apply "Already done or outdated", replace the old `/GithubRepos/zed` paths, and point to these chunks.
- Audit `/Users/radiustheme/GithubRepos/zenith/project-docs/plan/ui/feedback/2026-12-24-mockup-gap-audit.md`, N3-N5: mark what W1, L1 and N1 close and what waits for T2.

## Issues
- **RISK:** S0 touches `field.rs`, which has another agent's uncommitted edits. Fix: start S0 after that commit.
- **RISK:** N1 changes three existing tests. Fix: get approval before the builder starts.
- **RISK:** Laravel lists only named routes until L2, so its count will be lower than `route:list`. Fix: the footer and empty text say "named".
- **UNKNOWN:** Nothing was compiled or rendered. New test literals and "existing tests hold" come from reading the code. Fix: the chunk gates.
- **UNKNOWN:** Whether Esc in an empty single-line editor reaches the panel; I read only the start of `Editor::cancel`. Fix: the Esc test in each chunk.
- **UNKNOWN:** The `route:list --json` field names and how they differ by Laravel version. Fix: check in the L2 plan.
- **UNKNOWN:** How the WordPress scanner stores dynamic hook names, so the pattern badge waits for W2.
- **UNKNOWN:** VoiceOver behaviour; the accessibility tree is not built in tests. Fix: a manual pass after W1, L1 and N1.
- **NOT DONE:** The T2 chunks are scoped, not build-ready. Each needs its own Opus plan.
- **NOTE:** The Supercharger safety hook timed out on several broad searches and blocked them. I sent narrower searches through the same hook and it allowed them; nothing was bypassed.