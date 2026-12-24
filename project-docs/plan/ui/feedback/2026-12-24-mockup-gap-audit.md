<!-- Written by the lead-engineer agent (Opus), 2026-12-24; saved unchanged by the main session. -->
> Status 2026-12-24: audit only, nothing built. The owner agreed on 2026-12-24 to the recommendations for Q1, Q2, Q3, Q4, Q7, Q8 and Q9 in section 6. Q5, Q6 and Q10 to Q13 were not asked one by one; the owner was told the recommendations would be followed.
> Rows tagged `[p]` rest on plan tables from 2026-11-30: re-read the code before building one.

# Mockup gap audit: 102 boards against the code

HEAD `a1234b6cc0`, branch `ui/00-design-tokens`. Read-only: nothing was built, run or rendered.
**Paths:** every path below starts at `/Users/radiustheme/GithubRepos/zenith/`.
**Evidence tag per row:**
- `[c]` = I read both the board value and the code value.
- `[p]` = the gap comes from the "Today" table in that board's UI plan (dated 2026-11-30), cross-checked only against the December git log. Re-check it before building.
- `[s]` = needs a screenshot.

**Class rules**
- A board takes the class of its worst surface.
- Differences that every window shares (section 3) are not repeated per board.

## 1. Table

| # | Board | Class | Rendered by, or plan if D | Biggest gap: board → code |
|---|---|---|---|---|
| 1 | Editing (Main) | B | `crates/zenith_title_bar`, `crates/zenith_rails`, workspace | 28 px breadcrumb row → none; code 13.5/24 → 17/30.6 [c] |
| 2 | Debugging | C | upstream debugger + run widget (UI-48) | configurations dialog, waiting/timeout cards and status item missing [p] |
| 3 | Agent review | C | `crates/zenith_agent_review/src/panel.rs:750` | turn grouping, icons and project footer missing [p]; rows are 28 px in code (`:31`) [c] |
| 4 | Agent popover | D | UI-50 (plan 22) | chip exists, popover does not |
| 5 | Search Everywhere | C | `crates/zenith_search/src/zenith_search.rs:880` | Hooks tab (14.4) missing [p] |
| 6 | Inline agent edit | B | upstream hunk controls (UI-51) | upstream look [p][s] |
| 7 | Hook hover | D | UI-26 chunk 26.5 (T2) | hover function exists at `crates/zenith_wordpress/src/zenith_wordpress.rs:473` with no caller [c] |
| 8 | Run (tests) | D | UI-46 (plan 07) | no test runner crate |
| 9 | Tool windows sheet | B | `crates/zenith_ui/src/tool_window.rs`, `crates/project_panel/src/project_panel.rs:7659` | header 36 px and tab row 34/26 px match [c]; tree rows are upstream `ListItem`, not the 24 px `H_ROW` token; row tint differs [s] |
| 10 | Narrow | C | title bar, status bar (UI-06) | 6.4 not built: project name hides below 700 px [p] |
| 11 | Component sheet | A | `crates/zenith_ui/src/*` | sizes match except toggle and shadow (section 3) [c] |
| 12 | Empty editor | A | `crates/zenith_ui/src/empty_editor.rs:85` | row 32 px, gap 2, `--text` → 36 px, gap 4, muted. Owner feedback 9 (`fd08c53c3d`); keep the code [c] |
| 13 | Welcome | A | `crates/zenith_welcome/src/view.rs:774` | nav 232 px, padding 14/8 and plugin tile 32 match [c] |
| 14 | Trust and Restricted Mode | A | `crates/zenith_trust/src/{modal,banner,status}.rs`, `crates/zenith_title_bar/src/restricted.rs:518` | none found; 9.1-9.4b never seen in the app [s] |
| 15 | Project switcher and Open | C | `crates/zenith_title_bar/src/project_switcher.rs:106` | width 640 → 320 (`:170`) [c]; 44 px rows → 3-line rows, no framework badge, no in-app Open dialog (740 px) [p] |
| 16 | Settings (as a tab) | B | `crates/settings_ui` | superseded by 81-102; do not build from it |
| 17 | Find in Files | B | `crates/zenith_search/src/find_in_files.rs:2956` | footer 34 → 48; result row 24 → 26; splitter 12 → 5 (`style.rs:19,25,33`) [c] |
| 18 | Recent Files | A | `crates/zenith_search/src/se_view.rs:226,334` | header 52, row 32, footer 34, list 372 all match [c] |
| 19 | Bookmarks | D | UI-17 (plan 28) | only upstream gutter mark and picker |
| 20 | Notifications | D | UI-18 (plan 36) | no Timeline window or bell; toasts exist |
| 21 | Context menus | B | `crates/ui/src/components/context_menu.rs` | row 28 px, radius 10, padding 6 → upstream row, radius 8 (`crates/ui/src/traits/styled_ext.rs:8`); min width 260 matches (`:26`) [c] |
| 22 | PHP toolchain | C | `crates/zenith_php_tools/src/status_view.rs:461` | versions, Composer row, progress n/5 and failure/untrusted/no-PHP banners missing [p] |
| 23 | External libraries | C | `crates/zenith_php_tools/src/php_modal.rs:960`, `crates/zenith_external_libraries/src/banner.rs:76` | invalid-path state and unsaved summary missing; banner warn → info colour (`banner.rs:53`) [p] |
| 24 | New PHP Class | C | `crates/zenith_templates/src/php_class.rs:530` | template list, preview, directory field and per-field errors missing [p]; width in code 544 (`:578`) [c] |
| 25 | Live templates and postfix | C | `crates/zenith_postfix`, `crates/zenith_templates` | not offered in the completion popup; no tab-stop display [p] |
| 26 | Refactoring | C | `crates/zenith_refactor/src/preview_modal.rs:168`, `editor_actions.rs:427` | Refactor This 8 entries → 3; no rename preview, usage rows or extract method [p]; frame in code 800×560 [c] |
| 27 | WordPress | C | `crates/zenith_wordpress/src/wp_hooks_panel.rs:502` | row 24 → 26, width 470 → 340 [c]; filter, column header, footer, badges and 3 tabs missing [p] |
| 28 | Laravel | C | `crates/zenith_laravel/src/laravel_panel.rs:476` | row 24 → 26 [c]; Artisan, Keys, Tinker, filter and error states missing [p] |
| 29 | Next.js | C | `crates/zenith_nextjs/src/nextjs_panel.rs:371` | row 24 → 26 [c]; tree → flat list; server/client badges and Pages Router missing [p] |
| 30 | Composer and npm | D | UI-29 (plan 24) | no crate |
| 31 | Language server states | C | upstream `lsp_button`, `crates/zenith_look/src/hover_card.rs` | text status item and menu → icon; "N references" → "N usages" [p] |
| 32 | Problems | C | `crates/zenith_problems/src/zenith_problems.rs:680` | row 24 → 28 (`:45`) [c]; scope, severity, filter, run/stop and quick-fix missing [p] |
| 33 | TODO | C | `crates/zenith_todo/src/zenith_todo.rs:1329` | row 24 → 26 (`:384`) [c]; pattern switches, filter, author/age missing [p] |
| 34 | Scratches | C | `crates/zenith_scratches/src/zenith_scratches.rs:935` | language folders, runner tags and Run entry missing [p] |
| 35 | Local History | C | `crates/zenith_local_history/src/history_view.rs:887` | day headers, source chips, filter, retention footer and notices missing [p]; code list 320 px, rows 44 (`:42-43`) [c] |
| 36 | Terminal | C | `crates/terminal_view/src/terminal_view.rs:1508` | shell profiles menu missing; AI session states wait on plan 43 (on hold) [p]; background #1e1f22 → #282c34 [c] |
| 37 | Git panel and commit | C | `crates/git_ui/src/git_panel.rs:10214` (upstream) | Commit and Push, before-commit checks, bottom Git window missing [p] |
| 38 | Merge conflicts | D | UI-37 (plan 10) | not built |
| 39 | Interactive rebase | D | UI-38 (plan 10) | not built |
| 40 | Diff and compare | B | upstream diff (UI-39) | "Difference 3 of 9" and ignore-whitespace missing, upstream look [p][s] |
| 41 | Blame and history | C | upstream blame (UI-40) | Cherry-pick/Revert, card buttons and age bar missing [p] |
| 42 | Deployment dialog | C | `crates/zenith_deploy/src/dialog.rs:2649` | width 980 → 768 (`:2680`) [c]; type segmented → dropdown, mapping table → cards, exclude rows → text box [p] |
| 43 | Remote host | C | `crates/zenith_deploy/src/panel.rs:2158` | row 24 matches (`:66`) [c]; transfers, compare, differs badge and footer missing [p] |
| 44 | HTTP client | C | `crates/zenith_http/src/http_response_view.rs:49` | response pane → modal; sending/cancel, env chip and cURL dialog missing [p] |
| 45 | Database | D | UI-44 (plan 12) | not built |
| 46 | Interpreters | D | UI-45 (plan 11) | not built |
| 47 | Test runner | D | UI-46 (plan 07) | not built |
| 48 | Profiler and coverage | D | UI-47 (plan 30) | not built |
| 49 | Agent worktrees | D | UI-50 (plan 22) | owner excluded the panel |
| 50 | Accounts and MCP | D | UI-52 (plan 33) | Accounts blocked; the MCP half exists as a settings sub-page |
| 51 | PhpStorm migration | D | UI-53 (plan 31) | no crate |
| 52 | Controls and states | A | `crates/zenith_ui/src/{button,choice,field,badge}.rs` | toggle 30×18 → 32×20 (section 3) [c] |
| 53 | Feedback and overlays | C | `crates/zenith_ui/src/surface.rs`, `crates/zenith_look/src/{dialogs,toasts}.rs` | typed-phrase confirm missing; toast bottom-right → bottom-centre [p] |
| 54 | Focus and keyboard | C | `crates/zenith_ui/src/focus.rs` | F6 region cycle missing (no region code found) [c]; tab order [s] |
| 55 | Narrow, new surfaces | C | kit dialogs shrink to the window minus 32 px | narrow layouts of unbuilt panels missing [p][s] |
| 56 | Editor assists | C | upstream popups, `crates/zenith_look/src/{bulb,hints}.rs` | completion footer, "3 of 12" and no-results line missing [p] |
| 57 | Navigation | C | upstream outline panel, `crates/zenith_search/src/usages.rs:509` | single-kind popups and tags missing [p] |
| 58 | Run and debug | C | same as board 2 | same as board 2 [p] |
| 59 | Extensions | C | `crates/extensions_ui/src/extensions_ui.rs:1473` (upstream) | permissions, verified and checksum have no data source [p] |
| 60 | Keymap editor | C | `crates/keymap_editor/src/keymap_editor.rs:1982` (upstream) | presets, reset, changes count, source tags and inline capture missing (UI-12 0/3) [p] |
| 61 | About and updates | A | `crates/zenith_about/src/window.rs:350` | width 480 matches [c]; board's telemetry switches left out on purpose |
| 62 | IDE server | C | `crates/zenith_ide_server/src/{consent_modal,status}.rs` | settings page, connected agents and call log missing [p] |
| 63 | Agent review (states) | C | same as board 3 | same as board 3 [p] |
| 64 | Settings Sync | A | `crates/zenith_settings_sync/src/dialog/section.rs:69` | 420 px frame, tile, card and pill all match [c] |
| 65 | Settings Sync steps | A | `crates/zenith_settings_sync/src/dialog.rs:760` | code, choice, failed and Done steps 440 px; the handoff plans choice, failed and Done at 420 [c] |
| 66, 76-78 | Menu bar and menus | A, text only | `crates/zenith_menus/src/{app_menu,bar_items,tools}.rs` | sent through `cx.set_menus` (`crates/zed/src/main.rs:840`), so macOS draws them. Only text, order and shortcuts can match [c]; I did not diff the items |
| 67 | Popups | B | `usages.rs:509`, `crates/zenith_templates/src/zenith_templates.rs:382`, `crates/zenith_local_history/src/recover.rs:436` | New… 360 → 320 (`:413`); Recover 620 → 512 (`:393`); Usages 680 → 640; Usages header/row 40/28 → 44/26 [c] |
| 68 | Window pieces | B | `crates/zenith_splash/src/zenith_splash.rs:122`, `crates/zenith_navbar/src/zenith_navbar.rs:445` | splash matches; nav bar text 12 → 14 px (`:470,491`), icon on every part → file only (`:485`) [c] |
| 69 | Pickers | B | upstream pickers | Find Action 520 → 608 (`crates/command_palette/src/command_palette.rs:148`) [c]; other picker widths [s] |
| 70 | Agent terminal and panel | B | `crates/terminal_view/src/zenith_agent_tab.rs`, `crates/agent_ui/src/agent_panel.rs:6680` | "Running" tag → removed by owner (`99a80dfa86`); Agent panel is the upstream look [s] |
| 71 | Settings Sync in window | A | as 64 and 65 | as 65 |
| 72 | Finding, in window | B | as 67-69 | as 67-69 |
| 73 | Create, recover, remote | B | as 67; `crates/recent_projects/src/remote_servers.rs:3087` | New… 340 → 320, Recover 640 → 512 [c]; remote pages [s] |
| 74 | Markdown and prompts | A | `crates/zenith_markdown/src/{split_view,zenith_markdown}.rs`, `crates/zenith_look/src/dialogs.rs` | 440 px alert matches [c]; split view [s] |
| 75 | Agents, in window | B | as 70 | as 70 |
| 79 | Editor features | B | upstream editor, `crates/zenith_folds` | proposed look; values not compared [s] |
| 80 | Code and Git panels | B | `crates/outline_panel/src/outline_panel.rs:5721`, `crates/git_ui/src/git_picker.rs:415` | proposed look; values not compared [s] |
| 81-96 | Settings pages | B | `crates/settings_ui/src/{settings_ui,page_data,zenith_pages}.rs` | one shared restyle, listed in 3b [c]; every page exists. Row text not compared per page |
| 97 | Interface | D | UI-11 | page missing |
| 98 | Tools | D | UI-11 | page missing |
| 99 | Frameworks | D | UI-11 | page missing |
| 100 | AI connections | B | `crates/settings_ui/src/pages/{llm_providers_page,external_agents_page,mcp_servers_page,skills_setup}.rs` | page exists, upstream look; body [s] |
| 101 | AI tool permissions | B | `crates/settings_ui/src/pages/tool_permissions_setup.rs` | same as 100 |
| 102 | AI edit prediction | B | `crates/settings_ui/src/pages/edit_prediction_provider_setup.rs` | same as 100 |

## 2. Counts

| Class | Count | Boards |
|---|---|---|
| A | 15 | 11-14, 18, 52, 61, 64-66, 71, 74, 76-78 |
| B | 35 | 1, 6, 9, 16, 17, 21, 40, 67-70, 72, 73, 75, 79-96, 100-102 |
| C | 34 | 2, 3, 5, 10, 15, 22-29, 31-37, 41-44, 53-60, 62, 63 |
| D | 18 | 4, 7, 8, 19, 20, 30, 38, 39, 45-51, 97-99 |

Total 102.

## 3. Shared differences to fix once

### 3a. Whole app

| Item | Board | Code |
|---|---|---|
| Default theme | the values of "Zenith Dark" (`assets/themes/zenith/zenith.json:7`) | Driftwood (`assets/settings/default.json:16-19`, owner choice `db42f3419a`) |
| Popup surface | #2b2d30 | #393b40 |
| Muted / disabled text | #9a9da4 / #6b6e75 | #8c8f96 / #4c4f56 |
| Accent text | #8fb6ff | #71a1fe |
| Info | #8fb6ff | #e5c07b, a yellow |
| Error text / border | #ff7b72 / #f44747 | #f44747 / #80383e |
| Success | #7cbf92 | #6db083 |
| Terminal background | #1e1f22 | #282c34 |
| Search match | rgba(83,138,249,.30) | #42557b |
| Editor type | 13.5 px / 24 px (g13: 13/22) | 17 px / 1.8 = 30.6 px (`default.json:69,82-84`) |
| Warning | #ff8c00 (boards 12-63), #e2b13c (g12 on) | #e2b13c |
| Popup shadow | 0 12px 36px .5 | two tight shadows (`crates/zenith_ui/src/tokens.rs`, `shadow_popup()`) |
| Popup and menu radius | 10 | 8, `rounded_lg` (`crates/ui/src/traits/styled_ext.rs:8`) |
| Toggle | 34×20, 30×18 or 32×18 depending on board | 32×20 (`crates/ui/src/components/toggle.rs:518-519`) |
| Breadcrumb row | 28 px, on every window board | off (`default.json:617-618`); path is in the bottom nav bar |
| List rows | 24 px (`H_ROW`) | 26 or 28 in six panels: WordPress, Laravel, Next.js, TODO, Problems, Agent review |
| Search popup metrics | header 40-44, row 24-28, footer 34 | 44 / 26 / 48 (`crates/zenith_search/src/style.rs:18-25`) |

- Already equal: every other size, radius and UI type token in `crates/zenith_ui/src/tokens.rs` matches `tokens.css`.
- 15 crates never use `zenith_ui`, so they keep the old look: external_libraries, folds, http, inspections, laravel, local_history, markdown, menus, navbar, nextjs, postfix, problems, todo, wordpress, splash.

### 3b. Settings window (81-102)

| Item | Board | Code (`crates/settings_ui/src/`) |
|---|---|---|
| Nav | 250 px, #1e1f22 | 226 px (`settings_ui.rs:76`), #2b2d30 |
| Nav child rows | 24 px, 12 px text, no guide line | 28 px with guide line (`crates/ui/src/components/tree_view_item.rs:134`) |
| Nav search | 26 px, field fill | 28 px, editor fill (`settings_ui.rs:3031`) |
| Nav footer | none | 32 px key-hint row |
| User / project | segmented control | two tinted buttons + "+N" (`settings_ui.rs:2847`) |
| Page title | 16 px, 600 | 16 px, normal (`settings_ui.rs:3596`) |
| Section header | 14 px, 600, Inter, 1 px rule | 12 px, muted, mono (`components/section_items.rs:35-60`) |
| Setting row | padding 11, title regular, no key | min 56 px, padding 16, semibold title, mono JSON key, left accent bar (`zenith_pages.rs`, `item_layout`) |
| Dropdown | 170×26, field fill | 28 px outlined (`components/dropdown.rs`) |
| Content side padding | 40 px | 32 px |

## 4. Build chunks (A, B, C), in order

Check for every chunk: `cargo test -p <crate>`, `cargo check -p zenith`, then a screenshot of the real app beside the board. "Hooks" = lines in upstream files.

| ID | Work | Boards | Files | Tier | Hooks | Size | Needs |
|---|---|---|---|---|---|---|---|
| S0 | Owner decisions (section 6) | all | none | – | 0 | – | – |
| S1 | Theme values as `theme_overrides` | all | `assets/settings/default.json`, `zenith_ui` colour tests | T1 | settings block | S | Q1 |
| S2 | Editor font and line height, if wanted | all code boards | `default.json` | T1 | 0 | S | Q2 |
| S3 | Radius 10, toggle size, shadow | 11, 21, 52, 67-70 | `styled_ext.rs`, `toggle.rs`, `tokens.rs` | T1 | ≤3 | S | Q5, Q6 |
| S4 | Breadcrumb row (UI-04 4.4) | 1 and every window board | toolbar call site, `zenith_ui` | T1 | 1 | S | Q4 |
| S5 | Pixel-check pass | A boards | none; file fixes as found | T0 | 0 | M | S1-S4 |
| ST1 | Settings nav, search, segmented file switch | 81-102 | `settings_ui.rs` call sites, block in `zenith_pages.rs` | T1 | about 4 | M | S1, and the uncommitted settings edits landed |
| ST2 | Settings title, section header, row, dropdown | 81-102 | `section_items.rs`, `dropdown.rs`, `zenith_pages.rs` | T1 | about 4 | M | ST1, Q9 |
| ST3 | AI sub-pages | 100-102 | `crates/settings_ui/src/pages/*` | T2 (keys, tool permissions) | count first | M | ST2, Q7 |
| ST4 | Keymap editor (UI-12, 3 chunks) | 60, 83 | `crates/keymap_editor`, new code outside it | T1 | count first | L | ST2 |
| P1 | Search popup metrics | 17, 67, 72 | `zenith_search/src/{style,usages,find_in_files}.rs` | T1 | 0 | S | S3 |
| P2 | New… and Recover widths and rows | 67, 73 | `zenith_templates.rs`, `recover.rs` | T1 | 0 | S | S3 |
| P3 | Nav bar text size and icons | 68 | `zenith_navbar.rs` | T1 | 0 | S | Q4 |
| P4 | Project switcher and Open dialog (UI-10, several chunks) | 15 | `project_switcher.rs` | T1 | plan | L | S1 |
| P5 | 24 px rows and kit header in six panels | 3, 27-29, 32, 33 | row constants, kit parts | T1 | 0 | M | S1 |
| N1 | Problems (UI-31) | 32 | `zenith_problems` | T1 | 0 | L | P5 |
| N2 | TODO (UI-32) | 33 | `zenith_todo` | T1 | 0 | M | P5 |
| N3 | WordPress panel (UI-26 without 26.5) | 27 | `zenith_wordpress` | T1 | 0 | L | P5 |
| N4 | Laravel (UI-27; 3 chunks are T2) | 28 | `zenith_laravel` | T1/T2 | 0 | L | P5 |
| N5 | Next.js (UI-28) | 29 | `zenith_nextjs` | T1 | 0 | M | P5 |
| N6 | Local History (UI-34) | 35 | `history_view.rs` | T1 | 0 | L | S1 |
| N7 | Scratches (UI-33) | 34 | `zenith_scratches` | T1 | 0 | M | S1 |
| N8 | Agent review (UI-51) | 3, 6, 63 | `zenith_agent_review` | T1 | count first | L | P5 |
| N9 | Remote host (UI-42) | 43 | `zenith_deploy/src/panel.rs` | T2 | 0 | L | S1 |
| N10 | HTTP client (UI-43) | 44 | `zenith_http` | T2 | 0 | L | S1 |
| D1 | Deployment dialog (UI-41) | 42 | `zenith_deploy/src/dialog.rs` | T2 | 0 | L | S3 |
| D2 | New PHP Class (UI-23) | 24 | `php_class.rs` | T1 | 0 | M | S3 |
| D3 | Refactoring (UI-25; 25.1 and 25.5 T2) | 26 | `zenith_refactor` | T1/T2 | plan | L | S3 |
| D4 | Libraries (UI-22; 22.2 T2) | 23 | `php_modal.rs`, `banner.rs` | T1/T2 | 0 | M | S3 |
| D5 | PHP toolchain (UI-21; 21.2 T2) | 22 | `status_view.rs` | T1/T2 | 0 | M | S3 |
| E1 | LS states, templates, assists, navigation (UI-30, 24, 20, 19: one chunk each) | 25, 31, 56, 57 | per plan | T1 (30.3 T2) | plan | L | S3 |
| E2 | Hooks tab, narrow title bar, F6 regions, typed confirm (one chunk each) | 5, 10, 53-55 | UI-14 14.4, UI-06 6.4, `zenith_ui` | T1 | ≤1 each | M | S4 |
| U1 | Pickers and context menu rows | 21, 69, 72, 73 | upstream picker and menu | T1 | count first | M | S3, Q7 |
| U2 | Git, diff, blame (UI-36, 39, 40) | 37, 40, 41, 80 | `git_ui` | T1 (UI-36 T2) | count first | L | Q7 |
| U3 | Agent panel, terminal, debugger, extensions, editor extras (one chunk each) | 2, 36, 58, 59, 70, 75, 79 | upstream crates | T1 | count first | L | Q7 |
| U4 | IDE server settings page (UI-54) | 62 | settings page, `zenith_ide_server` | T2 | 1 | M | ST2 |

- L rows follow the chunks already in their UI plan: one builder and one review per plan chunk, not per row.
- N, D and E rows can run in any order after S and P. Keep `settings_ui.rs` work strictly serial.
- No work item for 66 and 76-78 beyond an item-by-item text diff inside S5. Board 16 is closed by ST1 and ST2, board 9 by S1 and S5.

## 5. D boards by the plan they wait for

| Plan | Boards | Note |
|---|---|---|
| UI-11 / plan 29 | 97, 98, 99 | plan exists (11.3 built); cheapest D work, do right after ST2 |
| UI-26 26.5 / plan 19 | 7 | T2; the function already exists |
| UI-50 / plan 22 | 4, 49 | 4 only; 49 excluded by owner |
| UI-46 / plan 07 | 8, 47 | |
| UI-17 / plan 28 | 19 | |
| UI-18 / plan 36 | 20 | T2 |
| UI-29 / plan 24 | 30 | T2, runs processes |
| UI-37, UI-38 / plan 10 | 38, 39 | T2 |
| UI-44 / plan 12 | 45 | T2 |
| UI-45 / plan 11 | 46 | T2 |
| UI-47 / plan 30 | 48 | T2 |
| UI-52 / plan 33 | 50 | blocked |
| UI-53 / plan 31 | 51 | T2, parses foreign files |

## 6. Owner decisions

| Q | Decision | Recommendation |
|---|---|---|
| 1 | Driftwood with board values as overrides, or Zenith Dark as default | Overrides for UI and status colours; leave Driftwood's syntax colours. Keeps your 2026-12-09 choice |
| 2 | Code size 17/1.8 or the boards' 13.5/24 | Keep 17. It is a reading preference; treat board code size as illustrative |
| 3 | Warning colour | Keep #e2b13c. Newer boards already use it, and orange means "an agent did this" |
| 4 | Breadcrumb row above the editor, the bottom nav bar, or both | Row on, nav bar kept. Boards 68 and 72 show the nav bar and every window board shows the row |
| 5 | Popup shadow | Keep the tight one (your 2026-12-05 decision) |
| 6 | Which board wins when boards disagree (toggle, island gap 5 or 6, New… 340 or 360) | `tokens.css` first, then the newest group. Toggle 32×18 |
| 7 | How far to restyle upstream screens (pickers, Agent panel, Git, debugger, extensions, AI pages) | Theme and shared parts only for now. An exact match exceeds the 5-line hook rule and makes every upstream merge harder |
| 8 | More than 5 upstream lines for the settings restyle (ST1 + ST2, about 8) | Approve. One restyle covers 19 existing boards and the 3 missing pages |
| 9 | JSON key under each setting (board 16 yes, 81 on no) | Hide it, and show it on hover or in the row menu |
| 10 | Zenith mark in the title bar (boards show it; you removed it in `77a361e0df`) | Keep it removed |
| 11 | Native macOS menus cannot match 66 and 76-78 in pixels | Accept; match text and order only |
| 12 | Boards to skip | 16, 49, Accounts in 50, AI sessions in 36, the no-data parts of 59 |
| 13 | Toasts: bottom-right (board) or bottom-centre (app) | Bottom-right, once UI-18 is planned |

## 7. Not checked

- **Nothing was rendered.** Every "match" is a code value, not a pixel.
- **Boards 79 and 80:** I listed their surfaces only; their class is provisional.
- **Boards 100-102:** I confirmed the pages exist and the frame matches 81-96, but did not compare the page bodies.
- **Boards 81-96:** row text, order and options were not compared page by page. I read the CSS and parts of 81.
- **Boards 66 and 76-78:** menu items were not diffed against the code.
- **Boards 69, 70, 73, 75:** remote pages, the Agent panel and most picker widths were not compared.
- **`[p]` gaps** were not re-read in code.
- **Light theme and the PNG exports** were not looked at.
- **Upstream hook counts** marked "about" or "count first" are estimates or not counted.

**Stale docs found**
- `project-docs/plan/ui/UI-00-01-NAMES.md` and several UI plans say the default theme is Zenith Dark; it is Driftwood.
- `project-docs/plan/ui/README.md` build table still shows UI-55, UI-56 and UI-07b as unbuilt.
- The UI-07 icons row says coloured; they are monochrome since `5a1f91a390`.
- The handoff says "361 commits ahead of develop"; `develop..HEAD` is empty and PRs #33 and #34 are merged.
- `project-docs/HANDOFF.md` says 15 agents; the agents README says 16.
- `project-docs/mockups/claude-design-v3/CLEANUP.md` lists `--accent-text` #71a1fe and `--ok` #6db083 as kept; `tokens.css` now has #8fb6ff and #7cbf92.

## Issues

- **RISK** Seven files are modified and uncommitted (`Cargo.lock`, `crates/settings_ui/*`, `crates/zenith_about/*`). They are not mine; they add a "Software Update" section to General (board 81). `settings_ui.rs` line numbers above may be off by up to about 9. Fix: land them before ST1.
- **RISK** `[p]` rows rest on tables dated 2026-11-30. Fix: each builder re-reads the code before starting.
- **RISK** ST1 + ST2 and all U chunks exceed or may exceed the 5-line hook rule. Fix: Q7 and Q8 first.
- **RISK** S1 changes `default.json`, and upstream tests assume old defaults. Fix: run the touched crates' tests.
- **UNKNOWN** Real appearance of all 102 boards in the app. Fix: S5, screenshots.
- **UNKNOWN** Classes of 79 and 80. Fix: compare after screenshots.
- **NOT DONE** Menu item diff (66, 76-78) and per-page settings row diff (81-96). Fix: S5 and ST2.
