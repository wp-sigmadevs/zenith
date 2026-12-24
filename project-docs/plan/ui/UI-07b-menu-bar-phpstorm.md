# UI-07b: Menu bar in PhpStorm shape (nested submenus)

| | |
|---|---|
| Boards | none (native macOS menu bar). Reference: PhpStorm 2025.x macOS main menu, from memory; *verify* marks unsure items |
| Feature plan | plan 44 item 14 (bar order + Tools menu, BUILT); UI-07 (branding, context menus) |
| Owner request | 2026-12-03 "organize the full top menu with nested submenus like PhpStorm" |
| Depends on | none. B5 touches `bar_items.rs` `run()`, which UI-48 (run configurations) also changes |
| Tier | T1 |
| Size | M: 6 chunks + 1 gated (B6 fallback) |
| Upstream lines | 0 new (hooks exist: `crates/zed/src/main.rs:861`, `crates/zed/src/zed.rs:2351`). Gated: B6 fallback only: 1 changed in `crates/gpui_macos/src/platform.rs:351` |
| Crates | `zenith_menus` (all chunks), `zenith` (tests) |

Code @ `437949be43` (re-checked 2026-12-12). Paths are relative to the repo root. Written by lead-engineer (Opus), 2026-12-03; open questions in §10 are answered in §12.

## 1. Today (verified in code)

- Bar pipeline: `zenith::app_menus` (`crates/zenith/src/zenith.rs:96-104`, `brand::rebrand_menus` on both feature branches) → `zenith_menus::app_menus` (`crates/zenith_menus/src/zenith_menus.rs:106-121`) → `app_menu::arrange` (`app_menu.rs:39-135`). Steps: upstream menus are moved into `BAR` order (`:7`); `DROP` (`:15`); Zenith bar items claim matching upstream items (`claim`, `app_menu.rs:119-165`; B1 built, replaces the old `CODE` move); Zenith extras lead their menus (`bar_items::build` `:288-314`, inserted at `app_menu.rs:109-117`); Tools is replaced (`tools_menu`, `tools.rs:402`, swapped in at `app_menu.rs:118-120`); then `flatten::for_platform` (`flatten.rs:12`).
- Submenus today: Zenith › Settings, View › Editor Layout (upstream); Code › Code Completion, Folding, Inspect Code; Refactor › Extract / Introduce; Git › Branches, Uncommitted Changes, Current File; Tools › one per feature + IDE Features. File › New, Local History (B3 R1); Edit › Copy Path/Reference, Find, Multiple Carets (B3 R2). Flat: View, Navigate (upstream Go), Run, Window, Help (after B4, View and Navigate are no longer flat).
- Specs: `editor_menu.rs:21-75` `Spec::{Item, Menu, Separator}`, resolved by action name. An unresolved item is skipped and an empty submenu is dropped. Submenus hold items only (no separators). Depth ≤ 1 is enforced by `tests.rs:1041`.
- Name test: `crates/zenith/src/zenith.rs:176` `every_menu_action_name_resolves` over `bar_action_names()` + tools + editor menu, with `linked()` (`:139`) per feature.
- macOS: submenus nest recursively (`crates/gpui_macos/src/platform.rs:442-457`). The shortcut glyph is the earliest binding for the action whose context matches Workspace>Pane>Editor (`:349-370`, earlier bindings win on purpose, zed#23621). Only single-keystroke bindings get a glyph (`:385-430`). `bindings_for_action` compares the action value (`crates/gpui/src/keymap.rs:95-109`), so an item built with other args than the keymap shows no glyph. Items with no handler in focus are greyed (`crates/gpui/src/platform/app_menu.rs:341`).
- Keymaps: `base_keymap` "JetBrains" (`assets/settings/default.json:44`) + `assets/keymaps/zenith.json`; the default keymap loads first.
- Off macOS: `flatten.rs` turns each submenu into "Sub: item" rows.

## 2. Target menus and mapping

Status: **have** = already in the bar there; **move** = in the bar elsewhere or upstream-flat, goes here; **add** = action exists, not in the bar yet. "Missing" rows are left out (§4). Labels follow PhpStorm. Shortcut glyphs come from the keymap; the ones shown are PhpStorm's.

### Zenith (app menu)
| PhpStorm | Zenith action | Status |
|---|---|---|
| About Zenith | `zed_actions::About` | have |
| Check for Updates… | `zenith_about::CheckForUpdates` | have (`b6cab2bdec`) |
| Settings… ⌘, | `zed_actions::OpenSettings` | move (out of Settings ›) |
| Settings Files › (Settings File, Project Settings, Project Settings File, Default Settings, Keymap, Keymap File, Default Key Bindings) | upstream Settings › items | have, renamed (Q2) |
| Extensions… | `zed_actions::Extensions` | have |
| Install CLI | `cli::InstallCliBinary` | have (`abebc80d66`; Tools has the launcher) |
| Services ›, Hide, Hide Others, Show All, Quit | upstream | have |

### File
| PhpStorm | Zenith action | Status |
|---|---|---|
| New › Project… | `zenith_welcome::NewProject` | deferred: its handler exists only on the welcome view (`zenith_welcome/src/view.rs:370, bound at :790`); follow-up: workspace-level handler |
| New › File | `workspace::NewFile` | move |
| New › Scratch File ⇧⌘N | `zenith_scratches::NewScratchFile` | add |
| New › PHP Class… | `zenith_templates::NewPhpClass` | add |
| New › From Template… (PhpStorm New… ⌘N) | `zenith_templates::NewFromTemplate` | add |
| New › Window | `workspace::NewWindow` | move |
| Open… | `workspace::Open` | have |
| Open Recent › | live list (B7, built 2026-12-14); "Manage Projects…" `projects::OpenRecent` is its last row | have/gated |
| Add Folder to Project… | `workspace::AddFolderToProject` | have |
| Close Project | `workspace::CloseProject` | have |
| (separator) Remote Development… | `projects::OpenRemote` | have, relabel |
| (separator) Local History › Show History, Recover Deleted Files… | `zenith_local_history::ShowFileHistory`, `RecoverDeletedFiles` | add (Tools group stays, Q3) |
| (separator) Save All ⌘S; Save; Save As… | `workspace::SaveAll`, `Save`, `SaveAs` (upstream items, args kept) | have |

### Edit
| PhpStorm | Zenith action | Status |
|---|---|---|
| Undo, Redo, Cut, Copy, Paste | upstream os_action items | have |
| Copy Path/Reference › Absolute Path, File Name, Path From Content Root | `workspace::CopyPath`, `workspace::CopyRelativePath` (`zed_actions` lib.rs:286-292), `editor::CopyFileName` | add/move. Permalink to Line dropped (Git › Current File has `editor::CopyPermalinkToLine`, D6) |
| Copy and Trim | `editor::CopyAndTrim` | have |
| Find › Find… ⌘F | `buffer_search::Deploy` (upstream item, args kept) | move |
| Find › Replace… ⌘R | `buffer_search::DeployReplace` | add |
| Find › Find Next / Find Previous | `search::SelectNextMatch` / `SelectPreviousMatch` | deferred: handler runs only with results (`buffer_search.rs:714-730`); `search` crate not linked in `zenith_menus` |
| Find › Select All Occurrences ⌃⌘G | `editor::SelectAllMatches` | move |
| Find › Add Selection for Next Occurrence ⌃G | `editor::SelectNext` (upstream, args kept) | move |
| Find › Add Selection for Previous Occurrence | `editor::SelectPrevious` | move (claimed) |
| Find › Unselect Occurrence ⌃⇧G | `editor::UndoSelection` (verified: upstream jetbrains keymap uses it) | add |
| Find › Find in Files… ⇧⌘F | `zenith_search::FindInFiles`, fallback upstream `pane::DeploySearch` | move (alternate) |
| Find › Replace in Files… ⇧⌘R | `zenith_search::ReplaceInFiles` | add |
| Find › Find Usages ⌥F7 | `editor::FindAllReferences` | move |
| Find › Show Usages ⌥⌘F7 | `zenith_search::ShowUsages` | add |
| Select All; Extend Selection ⌥↑; Shrink Selection ⌥↓ | `editor::SelectAll`, `SelectLargerSyntaxNode`, `SelectSmallerSyntaxNode` | move |
| Multiple Carets › (*verify*: PhpStorm keeps these in Find Action) Add Caret Above/Below, Add Carets to Line Ends, Select Next/Previous Sibling | `editor::AddSelectionAbove/Below` (upstream args), `editor::SplitSelectionIntoLines`, `SelectNextSyntaxNode`, `SelectPreviousSyntaxNode` | move/add |
| Join Lines ⌃⇧J | `editor::JoinLines` | add |
| Fill Paragraph | `editor::Rewrap` | add |
| Duplicate Line or Selection ⌘D | `editor::DuplicateLineDown` | move, relabel |
| Sort Lines; Reverse Lines | `editor::SortLinesCaseSensitive`, `editor::ReverseLines` | add |
| Toggle Case ⇧⌘U | `editor::ToggleCase` (verified: upstream jetbrains keymap uses it) | add |
| Emoji & Symbols | `editor::ShowCharacterPalette` | deferred: macOS may add its own; check in the bundle |

### View
Today View starts with Minimap and the sticky toggles (`43dd9249d3`, `d0518da9ba`).

| PhpStorm | Zenith action | Status |
|---|---|---|
| Tool Windows › Project ⌘1 | `project_panel::ToggleFocus` | move |
| Tool Windows › Debug ⌘5 | `debug_panel::ToggleFocus` | move |
| Tool Windows › Problems ⌘6 | `zenith_problems::ToggleFocus`, fallback `diagnostics::Deploy` | move (alternate) |
| Tool Windows › Structure ⌘7 | `outline_panel::ToggleFocus` | move |
| Tool Windows › Git ⌘9 | `git_panel::ToggleFocus` (Git › Git Tool Window removed) | move |
| Tool Windows › Terminal ⌥F12 | `terminal_panel::Toggle` | move |
| Tool Windows › TODO, Scratches, Remote Host, WordPress Hooks, Laravel, Next.js, Agent Review | `zenith_todo::ToggleFocus`, `zenith_scratches::ToggleFocus`, `zenith_deploy::ToggleFocus`, `zenith_wordpress::ToggleWpHooksPanel`, `zenith_laravel::ToggleLaravelPanel`, `zenith_nextjs::ToggleNextJsPanel`, `zenith_agent_review::ToggleFocus` | add |
| Tool Windows › Agent (AI on only) | `agent::ToggleFocus` (`zed_actions` lib.rs:663-669; `assistant::ToggleFocus` is a deprecated alias) | move |
| Appearance › Enter Full Screen ⌃⌘F | `zed::ToggleFullScreen` | deferred: it lives in the zed binary crate (`zed.rs:143`); AppKit may add its own |
| Appearance › Centered Layout (PhpStorm Distraction-Free; not equal) | `workspace::ToggleCenteredLayout` | add |
| Appearance › Zoom In / Zoom Out / Reset Zoom / Reset All Zoom | upstream zoom items (args kept) | move |
| Appearance › Navigation Bar (restart) ✓, Tool Window Bars (restart) ✓, Islands (restart) ✓ | `zenith_features::ToggleNavbar`, `ToggleToolWindowRails`, `ToggleIslands`, checked from `FeatureToggles` | add |
| Appearance › Minimap ✓, Sticky Lines ✓, Sticky Folders ✓ | `zenith_menus::ToggleMinimap`, `ToggleStickyLinesInEditor`, `ToggleStickyFoldersInProject` | move |
| Appearance › Quick Switch Theme…, Icon Theme… | `theme_selector::Toggle`, `icon_theme_selector::Toggle` (upstream items) | move |
| Quick Documentation F1 | `editor::Hover` | add |
| Parameter Info ⌘P | `editor::ShowSignatureHelp` (leaves Code › Code Completion) | move |
| Recent Files ⌘E; Recent Locations ⇧⌘E | `zenith_search::RecentFiles`, `RecentLocations` | add |
| Compare with Clipboard | `editor::DiffClipboardWithSelection` | add |
| Active Editor › Soft-Wrap, Show Line Numbers, Show Indent Guides, Show Inlay Hints (no check marks, D5) | `editor::ToggleSoftWrap`, `ToggleLineNumbers`, `ToggleIndentGuides`, `ToggleInlayHints` | add |

### Navigate
| PhpStorm | Zenith action | Status |
|---|---|---|
| Back ⌘[; Forward ⌘] | `pane::GoBack`, `GoForward` | have |
| Last Edit Location ⇧⌘⌫; Next Edit Location | `editor::GoToPreviousChange`, `GoToNextChange` (verified; current file only) | add |
| Bookmarks › Toggle Bookmark F3, Toggle Bookmark with Label… ⌥F3, Edit Bookmark…, Next Bookmark, Previous Bookmark, Show All Bookmarks ⌘F3 | `editor::ToggleBookmark`, `ToggleBookmarkWithLabel` (unit action), `EditBookmark`, `GoToNextBookmark`, `GoToPreviousBookmark`, `ViewBookmarks` (opens a tab; appears only here, D6) | add |
| Search Everywhere ⇧⇧ (*verify* PhpStorm location) | `zenith_search::Toggle` | add |
| Class… ⌘O | `zenith_search::GoToClass` | add |
| File… ⇧⌘O | `zenith_search::GoToFile`, fallback `file_finder::Toggle` | move (alternate) |
| Symbol… ⌥⌘O | `zenith_search::GoToSymbol`, fallback `project_symbols::Toggle` *verify* | add |
| Line/Column… ⌘L | `go_to_line::Toggle` (`editor/src/actions.rs:407-413`) | move |
| Declaration or Usages ⌘B; Declaration | `editor::GoToDefinition`, `GoToDeclaration` | move |
| Implementation(s) ⌥⌘B | `editor::GoToImplementation` | add |
| Type Declaration ⌃⇧B | `editor::GoToTypeDefinition` | move |
| File Structure ⌘F12 | `outline::Toggle` (`zed_actions` lib.rs:797-800) | move, relabel |
| Call Hierarchy › Incoming Calls, Outgoing Calls | `call_hierarchy::ShowIncomingCalls`, `ShowOutgoingCalls` | move |
| Next Highlighted Error F2; Previous ⇧F2 | `editor::GoToDiagnostic`, `GoToPreviousDiagnostic` | move |
| Select in Project View | `pane::RevealInProjectPanel` *verify ns/args* | add |
| Reveal in Finder | `editor::RevealInFileManager` (`zed_actions` lib.rs:239); label `ui::utils::reveal_in_file_manager_label(false)` | add |
| Jump to Navigation Bar ⌘↑ | `zenith::JumpToNavigationBar` (`zenith_navbar.rs:32-38`; navbar feature) | add |

### Code
Keep `bar_items.rs:29-78` as is, except Parameter Info moves to View (R3). Code › Code Completion keeps Basic and Word Completion.
Code gained a last row "Send to Claude Code" (after a separator; `zenith_ide_server::SendToClaudeCode`, `29259687cc`, plan 06 chunk 06.10); it is hidden with AI off. The glyph audit's KNOWN entry for ⌥⌘O was renamed to "File > Open Recent > Manage Projects…" (`ec704821a7`); the entry count is unchanged (81 per the orchestrator, not re-counted here).

### Refactor
Keep `bar_items.rs:80-96` as is.

### Run
| PhpStorm | Zenith action | Status |
|---|---|---|
| Run ⌃R; Debug ⌃D | `zenith_run::RunSelected`, `DebugSelected` | have |
| Run… ⌃⌥R | `zed_actions::Spawn::ViaModal` (upstream "Spawn Task", args kept) | move, relabel |
| Debug… ⌃⌥D | `debugger_ui::Start` (upstream "Start Debugger") | move, relabel |
| Rerun; Stop ⌘F2 | `zenith_run::RerunLast`, `StopRun` | have |
| Edit Configurations › tasks.json…, debug.json… | `zed_actions::OpenProjectTasks`, `OpenProjectDebugTasks` | move |
| Debugging Actions › Resume Program, Pause Program, Step Over F8, Step Into F7, Step Out ⇧F8, Run to Cursor ⌥F9, Evaluate Selection, Restart Debug Session, Stop Debug Session | upstream Continue/StepOver/StepInto/StepOut items; `debugger::Pause`, `Restart`, `Stop` *verify ns*; `editor::RunToCursor`; `editor::EvaluateSelectedText` | move/add |
| Breakpoints › Toggle Line Breakpoint ⌘F8, Toggle Breakpoint Enabled, Edit Breakpoint…, Remove All Breakpoints, View Breakpoints… ⇧⌘F8 | `editor::ToggleBreakpoint`, `ToggleEnableBreakpoint` *verify ns*, `EditLogBreakpoint`, `debugger::ClearAllBreakpoints`, `FocusBreakpointList` *verify ns* | move/add |
| Run Scratch File; Run HTTP Request; Run All HTTP Requests | have | have |

### Tools
Unchanged (plan 44 item 14, `tools.rs`).

### Git
Keep `bar_items.rs:101-148`, with two changes:
- New **GitHub ›** submenu: Create Pull Request (`git::CreatePullRequest`, moved out of Branches ›), Open on GitHub (`editor::OpenPermalinkToLine`), Copy Link (`editor::CopyPermalinkToLine`, moved out of Current File ›).
- Remove Git Tool Window (R1; it is now under View › Tool Windows).

### Window
| PhpStorm | Zenith action | Status |
|---|---|---|
| Minimize ⌘M; Zoom | upstream | have |
| Editor Tabs › Select Next Tab, Select Previous Tab | `pane::ActivateNextItem`, `ActivatePreviousItem` *verify* | add |
| Editor Tabs › Pin Tab | `pane::TogglePinTab` | add |
| Editor Tabs › Close Tab ⌘W | `pane::CloseActiveItem` (replaces upstream's "Close Editor"; built without its `close_pinned: true` since 2026-12-24, so it shows ⌘W and leaves a pinned tab open; `workspace::` is only a glob re-export) | move |
| Editor Tabs › Close Other Tabs, Close All Tabs, Close Unmodified Tabs | `pane::CloseOtherItems`, `CloseAllItems`, `CloseCleanItems` | add |
| Editor Tabs › Reopen Closed Tab ⇧⌘T | `pane::ReopenClosedItem` | add |
| Editor Tabs › Split Right/Down/Left/Up | upstream Editor Layout items | move |
| Editor Tabs › Unsplit All | `pane::JoinAll` | add |
| Editor Tabs › Maximize Editor | `workspace::ToggleEditorZoom` (not `ToggleZoom`: that zooms whichever pane has focus, a dock or terminal included) | add |
| Active Tool Window › Hide Active Tool Window, Hide All Tool Windows ⇧⌘F12, Left Dock, Right Dock, Bottom Dock | `workspace::CloseActiveDock`, `ToggleAllDocks`, `ToggleLeftDock`, `ToggleRightDock`, `ToggleBottomDock` | move/add |
| Next/Previous Project Window; Merge All Project Windows | have (`e82542dc0f`) | have |
| Close Window | `workspace::CloseWindow` | move from File |

### Help
| PhpStorm | Zenith action | Status |
|---|---|---|
| Find Action… ⇧⌘A | `command_palette::Toggle` | have |
| Welcome Screen | `zed::ShowWelcome` (registered name; `onboarding::` only re-exports it) | have |
| Keyboard Shortcuts | not added: `zed::OpenKeymap` already lives in the app menu's Settings Files › (D6, one place per action) | owner may move it |
| Diagnostic Tools › View Telemetry Log, Show Log, Toggle GPUI Inspector (dev builds) | `zed::OpenTelemetryLog`, `zed::OpenLog` (verified; handler only when stdout is not a pty), `dev::ToggleInspector` (row gated on release channel Dev, like upstream) | move/add |
| Licenses | `zed_actions::OpenLicenses` | have |

## 3. Decisions

- **D1.** Keep the spec architecture. File, Edit, View, Navigate, Help, the app menu and the Run/Window additions become `Spec` lists in `bar_items.rs`. No new crate. 0 new upstream lines.
- **D2. Claim pool.** A spec item whose action name equals an upstream item's takes that upstream item itself and relabels it, and the upstream copy is removed. Taking the item keeps its exact args, so the keymap glyph matches, and it covers actions `build_action(name, None)` cannot build the same way (`Spawn::ViaModal`, `Save { save_intent: None }`). This generalises `CODE` (`app_menu.rs:27,94-108`), which is then deleted. Upstream items no spec claims stay after the Zenith items in their menu, so an upstream sync never loses an item (`tests.rs:212`).
- **D3. Alternates.** One table `ALTERNATES: &[(&str, &str, fn(&App) -> bool)]` (Zenith action, upstream twin, is the feature on). If the Zenith action resolves and its feature is enabled (`live_action`; search: `zed_actions::zenith_search::Active` is set), the twin is dropped; otherwise the twin takes the slot. `zenith_problems` has no enabled switch or marker, so its pair is decided by `build_action` alone (open).
- **D4. Separators in submenus** via a `SEP` sentinel in `Spec::Menu` item lists; `tidy` also cleans submenus. Rejected: a recursive `Spec::Menu(Vec<Spec>)`, because it also changes the editor context menu. Depth stays 1 (`tests.rs:1041` unchanged).
- **D5. Check marks** only for settings-backed toggles the crate already reads (FeatureToggles, minimap, sticky). Per-editor toggles get none, because the bar is app-global and only rebuilds on settings change (`zenith_menus.rs:76-93`).
- **D6.** Tools stays as is. An action may appear in its Tools feature group and in its PhpStorm place (Q3). Every other action appears once.
- **D7.** No glyph code of our own; macOS draws glyphs from the keymap. Chords show none (platform limit). The B6 audit catches glyphs that the JetBrains/zenith keymaps shadow.
- **D8.** Linux/Windows keep `flatten.rs`; more submenus mean more "Find: …" rows there. Accepted.
- **D9. App-menu name.** macOS titles the app menu from the bundle (CFBundleName), not from `Menu.name`. Bundles say Zenith (`crates/zed/Cargo.toml:292-322`). `cargo run` starts the unbundled `zed` binary (`Cargo.toml:58-59`), so the menu says "zed". Options:
  - (a) Accept it as dev-only. Recommended.
  - (b) Dropped (Q4): embed a dev Info.plist in debug builds (CFBundleName "Zenith Dev", no CFBundleIdentifier) with one `cargo:rustc-link-arg-bin=zed=-Wl,-sectcreate,__TEXT,__info_plist,<file>` line in `crates/zed/build.rs`. *Unverified* that AppKit uses it for the menu title.
  - (c) Rename the binary. Rejected: the scripts, the CLI and the bundler expect `zed`.

## 4. Missing (left out of the menu, never shown as dead items)

- **File:** Reload All from Disk; Invalidate Caches…; Repair IDE; Manage IDE Settings ›; New Projects Setup ›; File Properties ›; Export ›; Print…; Power Save Mode.
- **Edit:** Paste from History…; Paste as Plain Text; Macros ›; Column Selection Mode; Complete Current Statement; Convert Indents ›; Search/Replace Structurally; Find Usages in File; Highlight Usages in File.
- **View:** Tool Windows › Find, Run, Services, Commit, Database (UI-44), Notifications, Composer/npm (UI-29); Toolbar; Status Bar; Status Bar Widgets ›; Presentation, Distraction-Free, Zen and Compact modes; Quick Definition; Quick Type Definition; Expression Type; Context Info; Recently Changed Files; Recent Changes; Compare With… (project-panel only).
- **Navigate:** Super Method; Test; Related Symbol; Type Hierarchy; Method Hierarchy; File Path; Next/Previous Method; Custom Folding.
- **Code:** Generate…; Override/Implement Methods; Unwrap/Remove…; Save as Live Template…; Type-Matching Completion; Rearrange Code; Move Statement Up/Down; Code Cleanup.
- **Refactor:** Inline…; Copy File…; Pull Members Up / Push Members Down; Extract Constant/Field/Parameter/Interface; Make Static.
- **Run:** Attach to Process…; Edit Configurations dialog (UI-48); Start Listening for PHP Debug Connections; Web Server Debug Validation; Profile/Coverage (UI-47).
- **Tools:** Tasks & Contexts; Start SSH Session…; Run Command…; IDE Scripting Console.
- **Git:** Merge…; Rebase… (UI-38); New Branch…; New Tag…; Reset HEAD…; Show Git Log (UI-40); Manage Remotes…; Shelve ›.
- **Window:** Store/Restore Layout; Layouts ›; Notifications ›; Background Tasks ›; tool-window view modes.
- **Help:** Help (docs); Learn IDE Features; Tip of the Day; What's New; Submit a Bug Report…/Feedback… (no Zenith URL action yet); memory/VM options.

## 5. Build chunks

Gates (run unpiped, check exit codes; target dir per HANDOFF machine setup; the `DEVELOPER_DIR` Xcode path is per machine, look it up, HANDOFF.md:58 is the work Mac only):
```
export CARGO_INCREMENTAL=0
df -h ~            # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_menus -p zenith
cargo clippy -p zenith_menus -p zenith --tests -- -D warnings
```

- **B1. Claim pool (D2). BUILT 2026-12-12 (committed `61012dec2b`); open: add a separator after Split Up in the upstream Editor Layout submenu of `claims_reach_submenus_and_drop_an_emptied_one` so the separators-only drop is tested (needs a build; disk was 21 GiB).** Fail-first test `spec_claims_upstream_item_with_its_args`: a test action carrying a value; after `arrange` it appears once, in the spec slot, with the spec label and its original value (`partial_eq`). Delete `CODE`; `bar_items.rs` is not needed. Deleting `CODE` breaks three tests; `tests.rs:959 upstream_items_the_bar_items_repeat_stay_single_and_keep_their_place` still passes and becomes the claim regression test. Approved test updates:
  - `arrange_bar_order` (`:234`): names → `[Zenith, File, Edit, View, Navigate, Run, Tools, Plugins, Window, Help]`; Edit shape → `[editor::Undo, -, editor::ToggleComments, -, editor::SelectAll, -, editor::MoveLineUp, editor::MoveLineDown, editor::DuplicateLineDown]`.
  - `arrange_moves_and_relabels` (`:265-272`): assert the menu names do not contain "Code".
  - `unresolved_bar_items_are_skipped` (`:1004-1020`), "none" case: same names list; assert Edit's shape instead of Code's.
  - Add `spec_claims_upstream_item_with_its_args` and `claims_reach_submenus_and_drop_an_emptied_one` (test-only action `Valued(&'static str, u32)`).
  - Claims reach upstream submenus (Settings ›, Editor Layout ›) and our own submenus; an upstream submenu left with no items is dropped (§1's empty-submenu rule covers only spec submenus).
  - Visible change: upstream View "Git Panel" (`crates/zed/src/zed/app_menus.rs:55`) is claimed by Git › "Git Tool Window" (`bar_items.rs:120`); View has no Git Panel until B4 adds Tool Windows ›.
  Files: `app_menu.rs`, `tests.rs`.
- **B2. Submenu separators + alternates (D3, D4). BUILT 2026-12-12 (committed `3ef2fbc79c`).** Tests: `submenu_separators_are_tidied`, `alternate_prefers_zenith_then_upstream`. Files: `editor_menu.rs` (`entries`), `bar_items.rs`, `app_menu.rs` (`tidy` into submenus).
- **B3 prerequisites (from B2 review round 2, latent until a spec uses an alternate):** (1) DONE in B2b (`live_action`, tests `a_disabled_feature_keeps_the_upstream_twin`, `an_enabled_feature_drops_the_upstream_twin`; problems pair still `build_action`-only). Was: D3 "resolves" must mean the Zenith feature is live, not just `build_action` ok: with `zenith.search.enabled` off the Zenith item has no handler yet upstream's twin is dropped. Decide liveness from the feature state (e.g. `cx.has_global::<zed_actions::zenith_search::Active>()`; problems equivalent) and reword D3. (2) DONE in B2b (`bar_action_names` lists every pair; `every_menu_action_name_resolves` covers `diagnostics::Deploy`). Was: check every `ALTERNATES` twin from `crates/zenith` (`diagnostics::Deploy` is only grep-verified; a typo passes every test until B4). (3) NOT NEEDED (B2b review): `linked_bar_item_actions_exist` builds through `bar_item_names` with `fake`, so twins never reach it and `zenith_problems::` is already in UNLINKED. (4) DONE in B2b (context menu falls back too; accepted). Open for B3/B4: `live_action` could return None for any `zenith_search::` name while `Active` is absent (context menu "Go To › Class..." is dead-but-enabled when search is off, pre-existing); B2b tests cover `live_action`, not the `resolve`/`deploy` call sites.
- **B3. File + Edit specs, 3 rounds** (one commit per round; T1 Opus code-reviewer each round; owner §7 check after R3). Extend `tests.rs:842 bar_items_follow_phpstorm_order` with literal label lists for both menus and their submenus. New actions from crates the tests do not link go in the UNLINKED list in `zenith_menus` tests; add `"zenith_search"` to `linked()` in `crates/zenith/src/zenith.rs:139` (other new prefixes too).
  - **R1 File. BUILT 1facf96c8a.** New actions: `NewScratchFile`, `NewPhpClass`, `NewFromTemplate`, `ShowFileHistory`, `RecoverDeletedFiles`. Claims 10.
  - **R2 Edit. BUILT 2026-12-12 (see its commit).** Claims + 8 new: `DeployReplace`, `UndoSelection`, `ReplaceInFiles`, `ShowUsages`, `CopyPath`, `CopyFileName`, `CopyRelativePath`, `SplitSelectionIntoLines`.
  - **R3 Edit. BUILT 2026-12-12 (see its commit).** 5 new: `JoinLines`, `Rewrap`, `SortLinesCaseSensitive`, `ReverseLines`, `ToggleCase`.
  - Accepted: with search/local_history off, Replace in Files, Show Usages and Local History grey (same as Tools); with scratches/templates off, New › Scratch File / PHP Class… / From Template… are dropped (their actions do not resolve).
  - Known gap: "Replace…" shows no glyph (⌘R is bound to `Deploy { replace_enabled: true }`, not `DeployReplace`); B6 will catch it.
- **B4. View + Navigate specs, 5 rounds** (one commit each; T1; Opus code-reviewer each round; accessibility review + owner §7 bundle check after R5). 0 upstream lines. Files: `crates/zenith_menus` `bar_items.rs` (`view()`, `navigate()`, `build()`, `bar_action_names()`, doc comments), `zenith_menus.rs` (`menu_bar`, check-mark pass in R2), `minimap.rs`/`sticky.rs` (delete `menu_item(s)` in R2), `tests.rs`; `crates/zenith/src/zenith.rs` `linked()` only.
  - Gates every round: `df -h ~` >= 30 GiB; `CARGO_INCREMENTAL=0 cargo check -p zenith`; `cargo nextest run -p zenith_menus`; `cargo clippy -p zenith_menus --tests -- -D warnings` (R1 and R4 add `-p zenith`); `cargo nextest run -p zenith every_menu_action_name_resolves`; `cargo fmt -p zenith_menus -p zenith -- --check`. Sabotage every new or extended assertion (cp backup + trap restore).
  - **R1 View › Tool Windows** (BUILT, see commit `feat(zenith_menus): View Tool Windows submenu`; review notes: panel rows for features switched off stay listed with no handler (owner call); the fake upstream View lacks Git/Outline/Debug/Agent/Diagnostics rows so those claims are covered only by the generic claim tests; Terminal uses `terminal_panel::Toggle` to match upstream.) (8 new, 6 claims, 1 move from Git).
    - `bar_items.rs`: `pub(crate) const AGENT_PANEL: &str = "agent::ToggleFocus"; const AI_ONLY: [&str;2] = [COMMIT_MESSAGE, AGENT_PANEL];`. `build` hides `AI_ONLY` names when AI is off. Remove `Item("Git Tool Window","git_panel::ToggleFocus")` from `git()`.
    - `view()`: `Menu("Tool Windows", [` ("Project","project_panel::ToggleFocus") claim; ("Debug","debug_panel::ToggleFocus") claim; ("Problems","zenith_problems::ToggleFocus") ALTERNATES→`diagnostics::Deploy` (always); ("Structure","outline_panel::ToggleFocus") claim; ("Git","git_panel::ToggleFocus") claim, moved; ("Terminal","terminal_panel::Toggle") claim; SEP; ("Agent",AGENT_PANEL) claim, AI only; ("Agent Review","zenith_agent_review::ToggleFocus"); ("Laravel","zenith_laravel::ToggleLaravelPanel"); ("Next.js","zenith_nextjs::ToggleNextJsPanel"); ("Remote Host","zenith_deploy::ToggleFocus"); ("Scratches","zenith_scratches::ToggleFocus"); ("TODO","zenith_todo::ToggleFocus"); ("WordPress Hooks","zenith_wordpress::ToggleWpHooksPanel") `])`.
    - Tests: `bar_items_follow_phpstorm_order` `shape(View)==["[Tool Windows]"]`; Tool Windows shape and labels exact as listed; Git expected shape loses `git_panel::ToggleFocus` (approved, item moved; `count_of(git_panel::ToggleFocus)==1`); new `agent_tool_window_is_hidden_without_ai` (count of `agent::ToggleFocus` 1 with AI on, 0 off).
    - UNLINKED additions: `"outline_panel::"`, `"terminal_panel::"`, `"zenith_todo::"`, `"zenith_deploy::"`, `"zenith_wordpress::"`, `"zenith_laravel::"`, `"zenith_nextjs::"`, `"zenith_agent_review::"`. `linked()`: `"outline_panel" => false` (linked by the zed binary only); `"terminal_panel" => cfg!(feature = "terminal_agent_tabs")`.
    - Interim: Minimap and Sticky still lead View until R2.
  - **R2 View › Appearance + check marks** (BUILT 2026-12-13, Opus review no MUST; open: no `count_of==1` rows for the 6 claimed names, rails/islands/sticky-folders marks untested, unrendered) (4 new, 6 claims, 3 moves).
    - `Menu("Appearance", [` ("Zoom In","zed::IncreaseBufferFontSize"); ("Zoom Out","zed::DecreaseBufferFontSize"); ("Reset Zoom","zed::ResetBufferFontSize"); ("Reset All Zoom","zed::ResetAllZoom"); SEP; ("Centered Layout","workspace::ToggleCenteredLayout"); SEP; ("Navigation Bar (restart)","zenith_features::ToggleNavbar"); ("Tool Window Bars (restart)","zenith_features::ToggleToolWindowRails"); ("Islands (restart)","zenith_features::ToggleIslands"); SEP; ("Minimap","zenith_menus::ToggleMinimap"); ("Sticky Lines in Editor","zenith_menus::ToggleStickyLinesInEditor"); ("Sticky Folders in Project","zenith_menus::ToggleStickyFoldersInProject"); SEP; ("Quick Switch Theme…","theme_selector::Toggle"); ("Icon Theme…","icon_theme_selector::Toggle") `])`. Zoom and theme items are claimed; `persist:false` kept.
    - Check marks: `bar_items::check(items:&mut [MenuItem], marks:&[(&str,bool)])` walks items and submenus, setting `checked` where `action.name()` matches. In `menu_bar`, call it on every extras entry with six marks, names taken from the actions (`ToggleNavbar.name()` etc.). Navbar, rails and islands read `toggles[feature(key) index]` (unset = on); the others read `minimap::is_shown`, `sticky::editor_on`, `sticky::project_on`. Delete the `extras.push(("View",view))` lines, `minimap::menu_item`, `sticky::menu_items`.
    - Tests: `shape(View)==["[Tool Windows]","[Appearance]"]`; Appearance shape and labels exact; `minimap_checked`/`view_checked` recurse into View submenus and match the label or `"…: {label}"` (Linux flattening), asserted values unchanged (approved); new `appearance_navbar_check_follows_the_setting` (gpui test via `crate::app_menus(fake_upstream)`: default true; after `set_feature(content,"navbar",false)` false).
  - **R3 rest of View** (8 new, 1 move out of Code).
    - Append to `view()`: Separator; Item("Quick Documentation","editor::Hover"); Item("Parameter Info","editor::ShowSignatureHelp"); Separator; Item("Recent Files","zenith_search::RecentFiles"); Item("Recent Locations","zenith_search::RecentLocations"); Separator; Item("Compare with Clipboard","editor::DiffClipboardWithSelection"); Separator; Menu("Active Editor", [("Soft-Wrap","editor::ToggleSoftWrap"), ("Show Line Numbers","editor::ToggleLineNumbers"), ("Show Indent Guides","editor::ToggleIndentGuides"), ("Show Inlay Hints","editor::ToggleInlayHints")]).
    - `code()`: remove ("Parameter Info","editor::ShowSignatureHelp") from Code Completion.
    - Tests: View shape `["[Tool Windows]","[Appearance]","-","editor::Hover","editor::ShowSignatureHelp","-","zenith_search::RecentFiles","zenith_search::RecentLocations","-","editor::DiffClipboardWithSelection","-","[Active Editor]"]`; labels `["Quick Documentation","Parameter Info","Recent Files","Recent Locations","Compare with Clipboard"]`; Active Editor shape and labels; `labels(submenu(code,"Code Completion"))==["Basic","Word Completion"]`; `count_of(editor::ShowSignatureHelp)==1`. UNLINKED: `"zenith_search::RecentLocations"`.
  - **R4 Navigate claims, search, reveal** (BUILT 2026-12-13, Opus review no MUST; open: unrendered, `linked()` navbar arm cannot be sabotaged with default features, Search Everywhere/Class/Jump to Navigation Bar show with no handler when their feature is off) (8 new, 12 claims incl. Find All References, which Edit › Find Usages takes first).
    - `navigate()` added to `build()` and `bar_action_names()`: Item("Back","pane::GoBack"); Item("Forward","pane::GoForward"); Separator; Item("Search Everywhere","zenith_search::Toggle"); Item("Class…","zenith_search::GoToClass"); Item("File…","zenith_search::GoToFile") ALTERNATES→`file_finder::Toggle` (claims upstream "Go to File..."); Item("Symbol…","zenith_search::GoToSymbol") ALTERNATES→`project_symbols::Toggle` (built); Item("Line/Column…","go_to_line::Toggle"); Separator; Item("Select in Project View","pane::RevealInProjectPanel"); Item(`ui::utils::reveal_in_file_manager_label(false)`,"editor::RevealInFileManager"); Item("Jump to Navigation Bar","zenith::JumpToNavigationBar"); Separator; Item("Declaration or Usages","editor::GoToDefinition"); Item("Declaration","editor::GoToDeclaration"); Item("Implementations","editor::GoToImplementation"); Item("Type Declaration","editor::GoToTypeDefinition"); Separator; Item("File Structure","outline::Toggle"); Menu("Call Hierarchy", [("Incoming Calls","call_hierarchy::ShowIncomingCalls"), ("Outgoing Calls","call_hierarchy::ShowOutgoingCalls")]); Separator; Item("Next Highlighted Error","editor::GoToDiagnostic"); Item("Previous Highlighted Error","editor::GoToPreviousDiagnostic"). Find All References stays out (D6, Edit › Find Usages).
    - Tests: Navigate shape and labels exactly in this order (`"-"` separators, `"[Call Hierarchy]"`); new `navigate_falls_back_to_upstream_finders_without_search` (`extras_where(|n| !n.starts_with("zenith_search::"), false)`: shape has `file_finder::Toggle` and `project_symbols::Toggle`; labels contain "File…" and "Symbol…", not "Go to File..."; `count_of(file_finder::Toggle)==1`).
    - UNLINKED: `"zenith_search::GoToClass"`, `"zenith_search::GoToSymbol"`, `"zenith::JumpToNavigationBar"`. `linked()`: exact name `"zenith::JumpToNavigationBar" => cfg!(feature = "navbar")` next to `git::DiffBranch`.
  - **R5 Navigate changes + Bookmarks** (BUILT 2026-12-13, Opus review no MUST; open: unrendered; no keymap binds `editor::ToggleBookmark`, `ToggleBookmarkWithLabel` or `ViewBookmarks`, so the §7 "Toggle Bookmark F3" glyph will not show until B6 adds bindings in `zenith.json`) (8 new).
    - After Forward insert: Item("Last Edit Location","editor::GoToPreviousChange"); Item("Next Edit Location","editor::GoToNextChange"); Separator; Menu("Bookmarks", [("Toggle Bookmark","editor::ToggleBookmark"), ("Toggle Bookmark with Label…","editor::ToggleBookmarkWithLabel"), ("Edit Bookmark…","editor::EditBookmark"), SEP, ("Next Bookmark","editor::GoToNextBookmark"), ("Previous Bookmark","editor::GoToPreviousBookmark"), SEP, ("Show All Bookmarks","editor::ViewBookmarks")]). The Separator before Search Everywhere stays.
    - Tests: Navigate shape and labels updated; Bookmarks shape and labels.
  - **R6 a11y fixes** (BUILT 2026-12-14, Opus review no MUST; from the B4 accessibility review). `bar_items::disable`/`gate` grey `zenith_search::*` rows when search is off and `zenith::JumpToNavigationBar` when the navbar was off at startup (`NavbarAtStartup`), so Linux/Windows rows with no handler look disabled (macOS greys natively); "(restart)" on Navigation Bar, Tool Window Bars, Islands; "Implementations". Open: unrendered; `claim()` runs after `gate()` so a gated action that later gets an upstream copy would lose its grey; no test pins `NavbarAtStartup` to the live toggle; VoiceOver steps from the review still owed.
  - Notes: AI off hides Agent like `COMMIT_MESSAGE`. Not built in B4: Enter Full Screen, Window/Run/Help/app menu (B5). Upstream leftovers stay in View until B5 (docks, Editor Layout ›, GPUI Inspector). `outline_panel::ToggleFocus` is grep-verified only (neither test crate can resolve it). Search-dependent rows grey when search is off (accepted as B3). Last/Next Edit Location is current-file only. Open: `editor_menu.rs` "assistant::InlineAssist" may be a deprecated alias.
- **B5. Run, Window, Help, app menu.** (R1 built `bea28ba491`. R2 Run built 2026-12-14, Opus review no MUST: 8 new, 11 claims, `BINARY_ONLY` in `crates/zenith/src/zenith.rs` + exact names in tests.rs `UNLINKED` for the 10 `debugger_ui` names (grep-verified, no test resolves them); Enable/Disable Breakpoint use `editor::` and stay live-looking on Linux/Windows with no editor focused, same as upstream's own rows; unrendered. R3 Window built 2026-12-14, Opus review no MUST: 12 claims, 10 new rows, 2 submenus; `zed::Minimize`/`zed::Zoom` in `BINARY_ONLY` (grep-verified); Maximize Editor = `workspace::ToggleEditorZoom`; off-macOS File tail ("-", `workspace::OpenFiles`) is not asserted exactly; unrendered. R4 app menu built 2026-12-14, Opus review no MUST: 10 claims, 1 submenu (Settings Files ›), About stays upstream (claiming `zed::About` drops the extras); real names are `zed::OpenSettings`/`zed::Extensions` (not `zed_actions::`); `zed::OpenProjectSettingsFile` and `zed::OpenDefaultSettings` in `BINARY_ONLY` (grep-verified); open: Install CLI row is live-looking with no handler on Windows (upstream cfg-gates it; Tools launcher has the same), without Check for Updates About is followed by Settings… with no separator (cosmetic, unreachable in the shipped app); unrendered. R5 Help built 2026-12-14, Opus review no MUST: 5 claims, 1 new row (Show Log), Diagnostic Tools ›, `view_keeps_no_upstream_leftovers`, new in-tree dependency `release_channel` in `zenith_menus` (owner: confirm the dependency rule covers in-tree crates); open: Show Log has no handler when stdout is a pty, Inspector row shows but errors in a release build on the Dev channel (same as upstream), Help has no bug-report/docs row (needs a Zenith URL action); unrendered. R6 not started.) New test `each_action_appears_once_outside_tools`: walk the tree and collect action names.
- **B5 R6 accessibility review (2026-12-14, Opus, code read only, no MUST).** Fixed: Run rows now "Run Selected Configuration"/"Debug Selected Configuration" (differed from "Run…"/"Debug…" only by the ellipsis), dock rows "Toggle Left/Right/Bottom Dock". Open, not fixed: static labels "Pin Tab", "Maximize Editor", "Hide All Tool Windows" keep one wording after the state flips (PhpStorm changes the label); "…" inconsistent (`tasks.json…`, `debug.json…`, `View Breakpoints…` open no prompt); Linux/Windows debugger rows look live with no session (needs a rebuild on session start/stop, later chunk); to B6: F9 under the JetBrains keymap may toggle a breakpoint instead of Resume (Editor-context binding vs Workspace-context binding, precedence unverified), and the four `zenith_run::*` rows have no keybinding. **Owner VoiceOver check (macOS DMG, project with a PHP file open):** (1) Cmd+F5 VoiceOver on. (2) Ctrl+Option+M, Right, Down: expect Zenith, About Zenith, Check for Updates…, Settings…, Settings Files submenu, no "Zed". (3) Enter Settings Files: 7 rows, "Keymap" and "Keymap File" sound different. (4) Right along the bar: Zenith, File, Edit, View, Navigate, Code, Refactor, Run, Tools, Git, Window, Help. (5) In Run: "Run Selected Configuration", "Debug Selected Configuration", "Run…", "Debug…" are all distinct. (6) No session: Debugging Actions rows read "dimmed"; Toggle Line Breakpoint is live with a shortcut. (7) Stopped at a breakpoint: Resume and the Step rows live, Pause dimmed. (8) Window: Minimize, Zoom, Editor Tabs, Active Tool Window submenus, Close Window last; dock rows start with "Toggle". (9) Editor Tabs > Pin Tab, Return: tab pins. (10) Help: Find Action…, Welcome Screen, Diagnostic Tools (View Telemetry Log, Show Log, no GPUI Inspector), Licenses. (11) View > Appearance > Navigation Bar (restart): spoken as checked when on. (12) Cmd+Shift+P "pin tab", Return: tab pins; Cmd+F5 off.
- **B6. Glyph audit** (`crates/zenith` test). Load the default macOS, JetBrains and zenith keymaps (loader *unverified*: check `settings::KeymapFile`). For each bar action, pick the binding the way `platform.rs:349-370` does; assert those keystrokes, in the Workspace>Pane>Editor context, dispatch to the same action (`Keymap::bindings_for_input` *verify*). Fix failures by building the item with the keymap's args; remaining failures go to Q5.
- **B7 (Q1 answered yes, not gated). Open Recent › live list. BUILT 2026-12-14 (Opus-planned; R1 `2bd9a7e7b1` model and splice, R2 `bf6d856690` live data, fix rounds `a6425cf37c` and `94bf5d2376`, wiring `4cde5cea94`; two Opus code reviews + one waived narrow review, no MUST left; not yet seen rendered).** ≤ 10 local recent projects + separator + "Manage Projects…" (claims `projects::OpenRecent`). Action `zenith_menus::OpenRecentProject { paths: Vec<PathBuf> }` (a project has several roots; the DB matches the full set). The list is in memory (`recents.rs`): seeded by a `background_spawn` read of `WorkspaceDb::recent_project_workspaces` (it runs a sync query, so never on the main thread), then moved to the front by `observe_new::<Workspace>` and by the handler itself; the bar rebuilds only when the shown list changes. Open goes through `MultiWorkspace::open_project` (asks to save first), `open_paths` for `new_window` or no window. A missing folder leaves the menu with a notice; the DB row is never deleted; a folder-check error keeps the entry. Single-file and non-local workspaces are skipped. Labels: folder names, path appended only for duplicates; they skip the brand pass. Every rebuild path applies the brand pass through the `Rebrand` global (`zenith::wire_menus`). Decisions (owner, 2026-12-14): local only, `util` becomes a dependency of `zenith_menus`, removals show at the next open (restart for this session's projects). Open: remote/WSL entries stay in Manage Projects; `new_window` does not reuse an empty window; the missing-folder notice may not show with no window open; whether `observe_new` fires for windows restored at startup and Linux/Windows refresh after `set_menus` are unchecked.
- **B8.** Dropped (Q4): dev `cargo run` keeps the "zed" app-menu name.

## 6. Upstream hooks

| File | Line | Why | Status |
|---|---|---|---|
| `crates/zed/src/main.rs` | `:861` `zenith::app_menus(app_menus, cx)` | bar swap | exists |
| `crates/zed/src/zed.rs` | `:2351` same | bar rebuild | exists |
| `crates/gpui_macos/src/platform.rs` | `:351` prefer the last matching binding | glyph fix (Q5) | gated, upstream-PR candidate |

New: 0/5 (B8 dropped); worst case 1/5 (B6 fallback hook only).

## 7. Visual acceptance (bundled Zenith Dev, macOS)

- [ ] Each menu matches §2 order; submenus open with →; no item reads "Zed" except "Zed Agent".
- [ ] With an editor focused, no item is permanently grey except debugger items while not debugging.
- [ ] Glyphs: Find in Files ⇧⌘F, Recent Files ⌘E, Go to Class ⌘O, Line/Column ⌘L, Toggle Bookmark F3; pressing each runs the same item.
- [ ] Appearance › Navigation Bar check mark follows Tools › IDE Features.
- [ ] VoiceOver reads each submenu name and item with its shortcut.

## 8. Risks

- Glyph shadowing (B6). Upstream moving an item to new args drops its glyph silently (B6 catches it).
- Linux/Windows rows get longer (D8).
- B7 rebuilds the menu on the main thread after each project open; keep the list read in `background_spawn`.

## 9. Builder prompt

```
You are a Rust/GPUI engineer on Zenith (Zed fork). Branch ui/00-design-tokens (main clone).
Plan: project-docs/plan/ui/UI-07b-menu-bar-phpstorm.md. Do chunk B<n> only.
Rules: code in crates/zenith_menus (tests also crates/zenith). No upstream file edits. Fail-first test per chunk. Every action name marked *verify* must resolve in every_menu_action_name_resolves; if it does not, drop the row and report it. Never delete, skip or weaken a test. Never push.
Gates: §5, unpiped, report exit codes.
```

## 10. Open questions for the owner

1. **Open Recent ›** as a live list (B7) or keep the "Open Recent…" dialog? Recommendation: B7.
2. **App menu:** one "Settings… ⌘," item + "Settings Files ›" for the JSON files? Recommendation: yes.
3. **Duplicates:** Local History, tool windows and HTTP both in their Tools feature group and in their PhpStorm place? Recommendation: yes.
4. **Dev `cargo run` app menu says "zed".** Recommendation: accept; do B8 only if you run unbundled builds daily.
5. **Glyphs B6 cannot fix with args:** one upstream line in `gpui_macos` (prefer the last binding, against upstream's choice in zed#23621), or list them? Recommendation: run B6 first, decide with the list.

## 11. Doc fixes found while planning (not applied yet)

- `UI-07-menus.md:31-32` (§2 and chunk 7.1): `brand::rebrand_menus` already wraps both branches (`crates/zenith/src/zenith.rs:96-104`), so 7.1 is BUILT (`zenith.rs:99,103`).
- `UI-07-menus.md:198`: the "Plan:" path points at a scratchpad; it should be `project-docs/plan/ui/UI-07-menus.md`.
- `02-fork-architecture.md:26` still says the app-menu swap is planned; it is built (`main.rs:861`, `zed.rs:2351`).
- `fork-findings.md:200`: `zed.rs:2343` should be `:2351`.
- `project-docs/plan/ui/README.md` build order: add UI-07b.
- B5 changes `run()` in `bar_items.rs`; UI-48 may conflict.

## 12. Owner answers (2026-12-03, "all go" on the recommendations)
Q1 B7 live Open Recent list · Q2 yes · Q3 yes · Q4 accept "zed" in dev builds (no B8) · Q5 run B6 first, decide with the list. **Closed 2026-12-24:** no glyph hook. GPUI is an external crate we do not patch, so `crates/gpui_macos/` no longer exists here; wrong glyphs stay listed in `KNOWN` (`crates/zed/src/zed/zenith_glyph_audit.rs`) until gpui fixes them.
