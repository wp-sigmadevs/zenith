# UI-10 — Project switcher and Open Project

| | |
|---|---|
| Boards | v3 `g1-shell/15-project-switcher-and-open.html` + `.png` |
| Feature plan | project-docs/plan/32-welcome-screen.md; project-docs/plan/44-phpstorm-parity-round1.md (B switcher, C open choice, R9) |
| Depends on | UI-00, UI-01 (all kit chunks), UI-08 chunk 8.2 (`zenith_ui::avatar`, `Framework::NextJs`), UI-55 chunks 55.1 (`AlertDialog`, `ZButton::track_focus`) and 55.6 (Open Project dialog on `AlertDialog`). UI-02 owns the title-bar button that opens the switcher. |
| Tier | T1 (UI; the in-app dialog reads directories the user types, through the existing `DirectoryLister`; no process, no write) |
| Size | L, 5 chunks (10.3 shrunk; 10.5 split into 10.5a/10.5b; +1 needing the owner), about 14 builder-hours |
| Upstream lines | 0 (chunk 10.6, if approved, changes one default in `assets/settings/default.json`) |
| Crates | `zenith_title_bar` (switcher), `zenith_welcome` (open choice, new `open_dialog`), `assets/keymaps/zenith.json` |

Verified against the repo, branch `ui/00-design-tokens` (first pass `e18075c028`; re-verified 2026-12-02 and 2026-12-03 @ `73e36ee49f`, see §0). `c.` = `cx.theme().colors()`, `s.` = `cx.theme().status()`, `T::` = `zenith_ui::tokens::`.

## 0. Verification (2026-12-03) @ 73e36ee49f

Planner re-check against code at `73e36ee49f` (branch `ui/00-design-tokens`). Corrections applied to the body below; where a body line still shows an older number, this section wins.

| # | Correction | Evidence |
|---|---|---|
| 1 | 10.3 shrinks: depends on UI-55 55.1 and 55.6. It only adds the `ChooseNewWindow` action, the ⌘↵ binding, the ⌘↵ key hint on New Window and the Attach note, on 55.6's `AlertDialog` frame (focus via `ZButton::track_focus` from 55.1). Its own container and checkbox steps are dropped. | UI-55 |
| 2 | Section headers are in `entries` at `switcher_rows.rs:58-64` (not `:125-150`). Row arm in `render_match` `project_switcher.rs:747-798`; `badge` fn `zenith_title_bar.rs:80`. | grep |
| 3 | Header renames change expected values in `test_entries_drop_open_projects_from_recent` (`switcher_rows.rs:146`, `:148`) and `test_entries_without_recent_or_open_have_no_empty_header` (`:159`, `:164`). `project_switcher.rs` tests also hold the old strings (`:1001`, `:1003`, `:1222`, `:1274`). | grep |
| 4 | `empty_editor::binding_glyphs` (`empty_editor.rs:49`) returns `Option<Vec<SharedString>>`; `ZButton::key_hint` (`button.rs:177`) takes `impl Into<SharedString>`. Footer code uses `.when_some(keys, \|b, k\| b.key_hint(k.iter().map(\|s\| s.as_ref()).collect::<String>()))`. The highest-precedence note is deleted: `window.highest_precedence_binding_for_action` is what `binding_glyphs` calls (`:50`). | `empty_editor.rs:49-52` |
| 5 | `ZButton` is not `Clickable`/`Toggleable` (no impl in `button.rs`, only `RenderOnce` `:212`), so the More trigger is `ui::IconButton`. | grep |
| 6 | `actions_seen` (`project_switcher.rs:951`) records Open, Clone, OpenRemote, OpenRecent but not `workspace::NewWindow`: add an `on_action` listener for it. | `:951-967` |
| 7 | Filter field bg is `T::bg_field(cx)` (`tokens.rs:107`; `bg_field_for(&Theme)` `:99`). Copy the use at `zenith_welcome/src/projects.rs:337` (*verify*: the planner cited `:316`; `:337` is the only `bg_field` use in that file at this sha). | grep |
| 8 | `detect` is `pub async fn detect(fs: &dyn Fs, root: &Path)` at `detect.rs:64`; `ProjectInfo.framework` `:60` (older text says `detect.rs:54`, `:49-52`). | grep |
| 9 | `TextField` has only `search()` (`field.rs:36`): add `TextField::icon(IconName)` in `zenith_ui` for the path-field folder icon. `ErasedEditor::subscribe` (`ui_input.rs:29`) callback is `FnMut(ErasedEditorEvent, &mut Window, &mut App)`: capture a `WeakEntity` of the dialog, not `&mut Context`. | `field.rs`, `ui_input.rs` |
| 10 | The Open dialog must fit 1000x420: list is `.flex_1().min_h(px(72.)).max_h(px(284.))`, the footer stays visible (not a fixed `h(px(284.))`). | design |
| 11 | Added tests: switcher width 640 and its right edge <= viewport width; rows 44 px; footer Open button inside the window at 1000x420; Open dialog 560 wide; every colour fn that takes `&Theme` returns different values in light and dark. | see §5 |
| 12 | Steps: Brief A = 10.1, 10.2, 10.3 (shrunk), after B13 and B18. Brief B = 10.4, 10.5a (view, states, `TextField::icon`), 10.5b (actions, keymap, install). 10.6 stays parked (owner Q3). | home queue B39 |

Test matrix, every chunk: sizes 1000x700, 1400x900, 1000x420, each in One Light and Zenith Dark, themes loaded with `theme::LoadThemes::All(Box::new(assets::Assets))` (see `zenith_ui/src/test_support.rs:69`). There is no Zenith Light theme yet. Fail-first (sabotage the fix, the test must fail).

## Verification 2026-12-02 (Opus)

Status: 10.1 to 10.6 are not built. Q4 is done (`d675cd5864`). The "Open in…" dialog exists (`c228008166`) but does not use the kit. Verdict: 10.1 and 10.3 to 10.5 ready; 10.2 ready (Q1 answered); 10.6 ready after the gate fix (Q3 answered: keep the system panel).

Fixes made to the body: repo, branch, target dir and plan path in the builder prompt; Q4 and row 51 (recent rows already use `open_with_choice`); `initial_width(rems(40.))`; `empty_editor::binding_glyphs` instead of the missing `keycaps::keystroke_text_for`; §7 item 4 no longer promises ⌘O; 10.6 gate runs crates separately; line drift (`actions_seen` `:951`, row arm in `render_match` `~:744`, `set_prompt_for_open_path` `:3528`, `PromptForOpenPath` `:1635`); `ZButton` has no `track_focus`, so 10.3 uses a wrapper div.

Do not add the board's 22 px title-bar logo mark: it is decoration and the owner removed it on 2026-12-02. Acceptance items 2, 5 and 6 mean "window or tab" (window tabs default on).

Owner answers 2026-12-02:

| Q | Answer |
|---|---|
| Q1 | Approve the replaced tests (equal or stronger) |
| Q2 | Keep ⌘⌥⇧K for the switcher, ⇧⌘N for scratch files, ⌘↵ for a new window |
| Q3 | Keep the system file panel until the owner tries 10.5 with `use_system_path_prompts` false |
| Q5 | 560 px |

## 1. Target (what the board shows)

**Project switcher** (popover under the title-bar project button, width 640, radius 10 `T::R_POPOVER`, `T::shadow_popup()`, padding-top 6):
- Filter field 30 px (`.fld.foc`), margin 6 10, placeholder "Filter projects", keycap ⌃⌘P at the right.
- Section header (padding 8 14 4, `FS_PILL` 11 semibold caps, `c.text_muted`): "WINDOWS", "RECENT PROJECTS". GPUI has no letter-spacing (`T::TRACK_CAPS_EM` unused); upper-case the string.
- Row 44 px, margin 0 4, padding 0 14, gap 10, radius 6. Avatar 24×24 radius 6, letters `FS_PILL` bold, `ON_PRIMARY`. Name `FS_BASE` semibold; recent rows add path below (mono `FS_SMALL`, `c.text_muted`). Right meta (gap 8, `FS_SMALL` muted): window rows: "✓ This window" ok badge or "Switch to window ⌘`"; recent rows: framework badge (neutral) + branch. Selected row bg `c.element_selected`.
- Footer (padding 8 14, top border `c.border_variant`, margin-top 6, gap 10): buttons 32 px "Open… ⌘O", "New Window ⇧⌘N", "Clone…"; hint at the right "↑↓ ↵ ⌥↵" (`FS_SMALL` `c.text_placeholder`).

**Open Project dialog** (width 740, radius 12, `T::shadow_popup()`):
- Title "Open Project" (padding 16 20 10, `FS_TITLE` semibold).
- Path field 32 px, margin 0 20 10, folder icon, mono path, keycap ⌘↑ (go to parent). States: focused (accent border), invalid (error border `s.error_border`).
- Folder list, margin 0 20, radius 8, bg `c.editor_background`, height 284, padding 4 0. Rows 24 (`H_ROW`), padding 0 12, gap 8, chevron + folder icon + name. First row is the folder itself with an ok badge "Laravel project" + marker file "composer.json". Selected row bg `c.element_selected`.
- Status line: "✓ Folder found: ~/Sites/larkspur-shop" (ok) or "⚠ ~/Sites/larkspur-shpo does not exist" (error text `s.error`).
- Footer: checkbox "Show hidden folders ⇧⌘." at the left; "Cancel Esc" (secondary), "Open ↵" (primary, disabled when invalid).
- Empty (invalid path): folder icon, "No folder at this path", "Check the spelling or pick a folder from the list."

**States:**
- "Open in…" prompt (after Open when this window already has a project): 'Open "wordpress" (~/WPProjects/wordpress) in:' and buttons This Window ↵ (primary, focused), New Window ⌘↵, Attach, Cancel; checkbox "Don't ask again"; note "Attach adds the folder to this window's project tree."
- Loading folder (slow disk or network mount): path field, five skeleton rows (folder icon + 10 px bar, radius 5, `s.hint_background`), "Reading folder… Esc cancels" with a clock icon.
- Not allowed: path field with error border, lock icon, "Cannot read this folder", "macOS denied access. Grant Full Disk Access or pick another folder.", note "Open stays disabled until a readable folder is chosen."

Decoration: the background editor, sample names, branches.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Switcher popover from the title bar + keyboard toggle | BUILT | `crates/zenith_title_bar/src/project_switcher.rs:121-151` (`project_switcher`, replaces `RecentProjects::popover`), `:44-76` (`ToggleProjectSwitcher` as a modal), binding `secondary-alt-shift-k` (`assets/keymaps/zenith.json:38`) | Board key ⌃⌘P (Q2) |
| Switcher list, filter, open/recent sections, activate, cmd-enter new window, remote rows | BUILT | `project_switcher.rs:292-801`; sections from `switcher_rows.rs:58-64` (`entries`: Open, Clone, "Open Projects", "Recent Projects") | Labels "Windows" / "Recent projects"; Open / Clone move to the footer |
| Switcher width | PARTIAL | `project_switcher.rs:170` `initial_width(rems(20.))` (320 px) | 640 px |
| Filter field | PARTIAL | upstream picker editor; placeholder "Search projects…" `:599-601` | "Filter projects", field fill, keycap |
| Row look | PARTIAL | `:747-798` (row arm in `render_match`) (`ListItem`, 20 px badge `zenith_title_bar.rs:80`, 3 lines: name, path, branch) | 44 px two-line row, 24 px avatar, badge + branch at the right; window rows: "This window" / "Switch to window" |
| Framework badge in rows | MISSING | `ProjectInfo.framework` is already loaded (`project_switcher.rs:301`, `detect.rs:60`) but not drawn | add |
| Footer buttons | MISSING (rows instead) | rows `Entry::Open`, `Entry::Clone` (`:727-728`), `Entry::OpenRemote`, `Entry::More` (`:729-730`) | footer via `PickerDelegate::render_footer` (`crates/picker/src/picker.rs:409`) |
| "Open in…" choice prompt | PARTIAL | `crates/zenith_welcome/src/open_choice/dialog.rs:16-223` (This Window default focus, New Window, Attach, Cancel, Don't ask again, Tab cycling; Tab is `AlertDialog`'s `ZenithDialog` context) | `ChooseNewWindow` + ⌘↵ binding + key hint + Attach note on UI-55 55.6's `AlertDialog` frame (10.3) |
| Open → choice routing | BUILT | `open_choice.rs:117-215` (`prompt_for_open_path_and_open`, `decide`, `route`) | none |
| Recent row → choice | BUILT (`d675cd5864`) | Enter on a recent row goes through `open_with_choice` (`open_choice.rs:157`); an empty window opens without asking; ⌘↵ opens a new window. Tests `:1144`, `:1158`, `:1173`, `:1199` | none (Q4 done) |
| In-app Open Project dialog | MISSING | macOS uses the system panel (`use_system_path_prompts: true`, `assets/settings/default.json:307`); the in-app prompt is upstream's picker `crates/open_path_prompt/src/open_path_prompt.rs:333-361`, installed per workspace with `Workspace::set_prompt_for_open_path` (`crates/workspace/src/workspace.rs:3528`), called by `prompt_for_open_path` when the lister is remote or the setting is off (`:3558-3575`) | new dialog, installed the same way (0 upstream lines) |
| Directory listing | BUILT (upstream API) | `project::DirectoryLister::list_directory` (`crates/project/src/project.rs:1146`, local and remote), `DirectoryItem { path, is_dir }` (`:1025`), `path_style` (`:1173`), `resolve_tilde` (`:1101`), `default_query` (`:1109`) | reuse |
| Project detection | BUILT | `zenith_welcome::detect::detect(fs, root)` (`pub async fn`, `detect.rs:64`) | reuse for the first row (local only) |

## 3. Decisions

- **D1. Restyle the existing switcher; do not rebuild it.** Keep `SwitcherDelegate` logic (filter, activation, remote, cmd-enter). Change: width, `render_editor`, `render_match`, section titles, footer.
- **D2. Open / Clone / New Window move to a footer** (`render_footer`), and `Entry::Open`, `Entry::Clone` leave `entries()`. `Entry::OpenRemote` and `Entry::More` also leave the list and become a "More" icon button in the footer with a `ContextMenu` ("Open Remote…", "All Recent Projects…"), so upstream's remote and full-recent flows stay reachable. Keyboard: the footer buttons get `tab_index`; the switcher root takes the kit `ZenithDialog` context so Tab moves from the filter to the buttons (UI-01 D6). Existing tests that assert the old rows are rewritten to assert the same behaviour through the footer (Q1: needs the owner's OK because it changes tests).
- **D3. "This window" / "Switch to window" for open rows.** Open rows whose `OpenTarget.window` is the current window show `Badge::new("This window", Tone::Ok)`; others show "Switch to window". The ⌘` hint is shown as text only (upstream binds `cmd-\`` to window cycling; we do not add a binding).
- **D4. In-app Open Project dialog = a new `ModalView` in `zenith_welcome::open_dialog`**, installed with `Workspace::set_prompt_for_open_path` from `observe_new::<Workspace>` (runs after `file_finder::init`'s `OpenPathPrompt::register`, `crates/file_finder/src/file_finder.rs:76`, because `zenith::init` runs later in `crates/zed/src/main.rs:746,788`; the later observer wins). It lists folders through the given `DirectoryLister` (works for local and remote) and returns `OpenPathPromptResult` through the oneshot, so `open_choice::route` handles the result unchanged. Rejected: restyling upstream's picker prompt (upstream file).
- **D5. Flat folder list, not a tree.** Rows list the child folders of the typed path; → or Enter on a row with an empty path suffix navigates into it, ⌘↑ goes to the parent. The board's chevrons are kept as a "go into" affordance. Rejected: an expandable tree (much more code, same task).
- **D6. Whether the in-app dialog replaces the macOS panel is the owner's call** (Q3). Until then it is used where upstream already uses its in-app prompt: remote projects and `use_system_path_prompts: false`. Chunk 10.6 flips the default only on "go".
- **D7. Loading and permission states come from the listing task.** The dialog shows skeleton rows while `list_directory` runs longer than 150 ms; a `std::io::ErrorKind::PermissionDenied` in the error chain (`err.downcast_ref::<std::io::Error>()`) shows "Cannot read this folder"; any other error or a missing folder shows "does not exist". Esc while loading drops the task (a dropped `Task` cancels).
- **D8. Hidden folders off by default**, toggled by the checkbox and by `cmd-shift-.` in the dialog context (macOS Finder's key; board shows it).

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Switcher container | `Picker::list(..).initial_width(rems(40.))` (`picker.rs` `initial_width` as used at `project_switcher.rs:170`) | picker surface | 640 |
| Filter field | `render_editor` returning `div().p(px(6.)).px(px(10.)).child(h_flex()...)` with `editor.render(window, cx)` (`crates/ui_input/src/ui_input.rs:35`) + `KeyCap` | bg `T::BG_FIELD`, border `c.border_focused` when focused | h 30, `rounded(T::R_CTL)` |
| Section header | `div().px(px(14.)).pt(px(8.)).pb(px(4.))` + `Label(title.to_uppercase())` | `c.text_muted` | `T::FS_PILL` semibold |
| Row | `h_flex().id(row_id).h(px(44.)).mx(px(4.)).px(px(14.)).gap(px(10.)).rounded(T::R_CTL)` | sel `c.element_selected`, hover `c.element_hover` | 44 |
| Avatar | `div().size(px(24.)).rounded(T::R_CTL)` + letters from `zenith_ui::avatar::badge_for` | fill from `badge_for`, text `T::ON_PRIMARY` | 24 |
| Framework badge | `Badge::new(f.label(), Tone::Neutral)` | kit | kit |
| Footer | `render_footer` → `h_flex().px(px(14.)).py(px(8.)).gap(px(10.)).border_t_1().border_color(c.border_variant)` | | |
| Footer buttons | `ZButton::secondary(..).large().key_hint(..)`, `ZButton::icon_only("zenith-switcher-more", IconName::Ellipsis, "More", ZButtonVariant::Ghost)` in `PopoverMenu` | kit | 32 |
| Open dialog frame | UI-55 55.6's `AlertDialog` frame; before it lands `DialogFrame::new("zenith-open-dialog", title, &focus)` (UI-01 1.6) with `.w(px(740.))` override not available: use `DialogFrame` as is (width rule min(560, viewport−32)) | kit | see Q5 |
| Path field | `TextField` (UI-01 1.5) with `IconName::Folder` (new `TextField::icon`, 10.5a), `.set_error(..)` | kit | `T::H_INPUT` 26 (board 32; kit wins) |
| Folder list | `uniform_list("zenith-open-dialog-list", count, ..)` in `div().flex_1().min_h(px(72.)).max_h(px(284.)).rounded(T::R_CARD).bg(c.editor_background)` (shrinks at short heights) | rows `c.element_selected` | row `T::H_ROW` 24 |
| Skeleton rows | `Skeleton::new(("zenith-open-skel", i), px(widths[i]), px(10.))` | kit | widths 120, 170, 90, 150, 130 |
| Status line | `InlineMessage::new(Tone::Ok \| Tone::Error, text)` | kit | kit |
| Empty / not allowed | `EmptyState::new(IconName::Folder \| IconName::Lock, title).description(..)` | kit | kit |
| Hidden toggle | `ZCheckbox::new("zenith-open-hidden", state).label("Show hidden folders")` + `KeyCaps` ⇧⌘. | kit | |
| Choice prompt buttons | `ZButton::primary("zenith-open-this", "This Window").key_hint("↵")`, `ZButton::secondary("zenith-open-new", "New Window").key_hint("⌘↵")`, `ZButton::secondary(.., "Attach")`, `ZButton::ghost(.., "Cancel")` | kit | 24 (board footer buttons) |

## 5. Build chunks

Gate preamble (exact):
```
# home machine: no DEVELOPER_DIR
export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/Users/srafiz/GithubProjects/zenith/target
# work machine: keep the old values (DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer, the work clone's own target dir)
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p <crates named in the chunk>
cargo clippy -p <same crates> --tests -- -D warnings
```
Branch every chunk from `ui/00-design-tokens`. Plan path: `project-docs/plan/ui/UI-10-project-switcher-open.md`. Tests run the matrix of §0 (3 sizes x One Light and Zenith Dark). Fork rule: README.md must start with the `> [!IMPORTANT]` review line; never remove it. Test settings init: `let store = SettingsStore::test(cx); cx.set_global(store);` (ERRATA 1). Key-press tests that expect a click send a key-up too (ERRATA 3).

### Chunk 10.1 — Switcher rows, sections, filter field, width

- Crates: `zenith_title_bar`. Files: `crates/zenith_title_bar/src/project_switcher.rs`, `crates/zenith_title_bar/src/switcher_rows.rs`.
- Steps:
  1. `switcher_rows.rs` `entries` (`:58-64`): rename headers `"Open Projects"` → `"Windows"` and `"Recent Projects"` → `"Recent projects"`. Do not touch Open/Clone here (10.2).
  2. `project_switcher.rs:170` `initial_width(rems(20.))` → `initial_width(rems(40.))` (`initial_width` takes `Rems`; `initial_width(px(640.))` does not compile, `crates/picker/src/shape.rs:41`).
  3. `placeholder_text` (`:599-601`) → `"Filter projects".into()`. Add `render_editor` to `impl PickerDelegate for SwitcherDelegate` exactly like UI-08 chunk 8.1 step 6 but `h(px(30.))`, field bg `T::bg_field(cx)` (copy `zenith_welcome/src/projects.rs:337`), outer padding `py(px(6.)).px(px(10.))`, and a trailing `div().ml_auto().children(zenith_ui::KeyCaps::for_action(&ToggleProjectSwitcher, window))`. Add `ui_input.workspace = true`.
  4. Add to `Row` (`:309-317`) `framework: Option<zenith_welcome::detect::Framework>` and `this_window: Option<bool>` (`Some(true)` for an open row in the current window, `Some(false)` for another window, `None` for recent). Fill `framework` in `row()` from `self.info` like `branch` (`:470-473`). `this_window`: add `current: Option<AnyWindowHandle>` to `SwitcherDelegate` set in `new` from `window.window_handle()` (pass it from `zenith()`); for `Entry::OpenProject(_, target)` compare `target.window.into() == current`.
  5. Rewrite the `Entry::OpenProject(..) | Entry::Recent(_)` arm of `render_match` (`:747-798`, row arm in `render_match`) as the §4 row: avatar 24, `v_flex` with name (`LabelSize::Custom(T::FS_BASE)`, `FontWeight::SEMIBOLD` from gpui) and, for `Entry::Recent`, the path (mono via `.buffer_font(cx)`, `T::FS_SMALL`, muted, truncate); right meta `h_flex().ml_auto().gap(px(8.))`: `this_window == Some(true)` → `zenith_ui::Badge::new("This window", zenith_ui::Tone::Ok)`; `Some(false)` → `Label("Switch to window")` muted; recent → framework `Badge` (Neutral) + branch label. Keep `.aria_label(row.label)`, `Role::ListItem` and the `aria_active_descendant` call (move them onto the `h_flex().id(row_id)`); return `.into_any_element()`. Header arm: §4 section header, keep `Role::Heading`.
- Tests (in `project_switcher.rs` tests): also update the expected values in `switcher_rows.rs` `test_entries_drop_open_projects_from_recent` (`:146`, `:148`) and `test_entries_without_recent_or_open_have_no_empty_header` (`:159`, `:164`). Update `rows()` helper expectations for the renamed headers (`"# Open Projects"` → `"# Windows"`, `"# Recent Projects"` → `"# Recent projects"`, literal strings) in every test that lists them (`test_arrows_skip_headers`, `test_group_row_keeps_the_last_active_workspace`, others found by `grep -n "Open Projects\|Recent Projects" crates/zenith_title_bar/src`). Add layout tests per §0 item 11 (switcher width 640 and right edge <= viewport width, rows 44 px) in the 3x2 matrix. New: `test_current_window_row_is_marked` (open the switcher in a window with one project: the row's `this_window == Some(true)`; expose `fn row_meta(&self, ix) -> Option<bool>` under `#[cfg(test)]`).
- Commit: `feat(zenith_title_bar): board 15 switcher rows, sections and filter field`

### Chunk 10.2 — Switcher footer (Open, New Window, Clone, More)

- Crates: `zenith_title_bar`; file `assets/keymaps/zenith.json`.
- Steps:
  1. `entries()`: drop `Entry::Open` and `Entry::Clone` from the start (`vec![Entry::Open, Entry::Clone]` → `Vec::new()`); in `rebuild` (`project_switcher.rs:358-360`) drop the two `push`es of `OpenRemote` / `More`. Keep the enum variants (used by the footer handlers) or delete them if no longer referenced; clippy decides.
  2. `separators_after_indices` (`:621-634`): return `Vec::new()`.
  3. Add to the delegate:
     ```rust
     fn render_footer(&self, window: &mut Window, cx: &mut Context<Picker<Self>>) -> Option<AnyElement> {
         let colors = cx.theme().colors();
         let button = |id: &'static str, label: &'static str, action: Box<dyn gpui::Action>, tab: isize, cx: &mut Context<Picker<Self>>| {
             let keys = zenith_ui::empty_editor::binding_glyphs(action.as_ref(), window); // returns Option<Vec<SharedString>>, `empty_editor.rs:49`
             zenith_ui::ZButton::secondary(id, label).large().tab_index(tab)
                 .when_some(keys, |b, k| b.key_hint(k.iter().map(|s| s.as_ref()).collect::<String>()))
                 .on_click(cx.listener(move |picker, _, window, cx| picker.delegate.dispatch(action.boxed_clone(), window, cx)))
         };
         Some(h_flex().px(px(14.)).py(px(8.)).gap(px(10.)).mt(px(6.))
             .border_t_1().border_color(colors.border_variant)
             .child(button("zenith-switcher-open", "Open…", workspace::Open { create_new_window: None }.boxed_clone(), 1, cx))
             .child(button("zenith-switcher-new-window", "New Window", workspace::NewWindow.boxed_clone(), 2, cx))
             .child(button("zenith-switcher-clone", "Clone…", git::Clone.boxed_clone(), 3, cx))
             .child(more_menu(4, cx))
             .child(div().ml_auto().child(Label::new("↑↓ ↵ ⌘↵").size(LabelSize::Custom(zenith_ui::tokens::FS_SMALL)).color(Color::Placeholder)))
             .into_any_element())
     }
     ```
     Note: `ZButton::key_hint` takes `impl Into<SharedString>`; `binding_glyphs` returns `Option<Vec<SharedString>>`, so the glyphs are concatenated as above. The hint text is "⌘↵" (the code's secondary confirm), not the board's "⌥↵" (Q2).
     `more_menu`: `ZButton` is not `Clickable + Toggleable` (needed by `PopoverMenu::trigger`), so the trigger is `PopoverMenu::new("zenith-switcher-more").trigger(ui::IconButton::new("zenith-switcher-more-t", IconName::Ellipsis).tooltip(Tooltip::text("More")))` — `.menu(|window, cx| Some(ContextMenu::build(window, cx, |m, _, _| m.action("Open Remote…", zed_actions::OpenRemote::default().boxed_clone()).action("All Recent Projects…", zed_actions::OpenRecent::default().boxed_clone()))))` (`ContextMenu::action` exists in `crates/ui/src/components/context_menu.rs`; grep `pub fn action(` to confirm the argument order).
  4. Keyboard: in `ProjectSwitcher::render` (`:106-118`) add `.key_context(zenith_ui::DIALOG_CONTEXT).tab_group()` and the two kit focus actions (`zenith_ui::move_focus(&picker_focus, ..)`) on the Zenith body `div`.
- Tests: replace `test_first_two_rows_dispatch_open_and_clone` with `test_footer_buttons_dispatch_open_new_window_and_clone` (same `actions_seen` helper, `:951`; add an `on_action` listener there for `workspace::NewWindow` recording `"workspace::NewWindow"`, it is missing today): call the footer handlers via `picker.delegate.dispatch(..)` for each of the three actions and assert the recorded list `["workspace::Open", "workspace::NewWindow", "git::Clone"]` (literal; match the helper's recorded names). Replace `test_footer_rows_dispatch_remote_and_recent` with `test_more_menu_dispatches_remote_and_recent` the same way. Update `test_arrows_skip_headers` and `test_search_drops_action_rows_and_empty_sections` expectations: rows no longer contain "Open…"/"Clone" (literal new lists). Add the footer layout test: at 1000x420 the Open button's bounds lie inside the window (3x2 matrix). Add `test_tab_from_filter_reaches_open_button`: open switcher, `simulate_keystrokes("tab")`, the focused element is the Open button (give it `.debug_selector(|| "zenith-switcher-open".into())` and assert via `window.focused(cx)` belonging to it; if gpui cannot tell, assert `picker.focus_handle(cx).is_focused(window) == false` after Tab). Q1 answered: replacing these tests is approved (equal or stronger). The rewrites keep the Enter / ⌘↵ tests at `:1144`, `:1158`, `:1173` and `:1199`. These replacements keep or raise the number of asserts; list each replaced test in the report (Q1).
- Commit: `feat(zenith_title_bar): switcher footer with Open, New Window, Clone and More`

### Chunk 10.3 — "Open in…" choice prompt: ⌘↵ and hints (shrunk; needs UI-55 55.1 and 55.6)

- Crates: `zenith_welcome`; files `crates/zenith_welcome/src/open_choice.rs`, `open_choice/dialog.rs`, `assets/keymaps/zenith.json`.
- Steps:
  1. Add action `ChooseNewWindow` to the `actions!(zenith_open_project, [...])` block (`open_choice.rs:21-31`) with doc `/// Opens the folder in a new window (⌘↵ in the Open Project prompt).`. Handle it on the dialog root: `.on_action(cx.listener(|this, _: &ChooseNewWindow, window, cx| this.choose(Choice::NewWindow, window, cx)))`.
  2. `zenith.json`: the `ZenithOpenProject` context was removed; add `"cmd-enter": "zenith_open_project::ChooseNewWindow"` in its own context: give the wrapper div (`dialog.rs:218`) `.key_context("ZenithOpenProject")` and bind it there (not in `ZenithDialog`, which every Zenith dialog shares).
  3. Render (`dialog.rs`), on 55.6's `AlertDialog` frame (UI-55): add the `⌘↵` key hint to New Window (`ZButton::secondary("zenith-open-new", "New Window").key_hint("⌘↵")`), keep the This Window focus through `ZButton::track_focus` (UI-55 55.1; the wrapper div only carries the Cancel handler), and add the note `Label::new("Attach adds the folder to this window's project tree.").size(LabelSize::Custom(T::FS_SMALL)).color(Color::Muted)`. Keep all tooltips, `tab_index` values and `debug_selector`s (tests use them, `open_choice/tests.rs`). The container, `ZCheckbox` and button-kit steps that were here are dropped: 55.6 owns the frame and the checkbox.
- Tests (`open_choice/tests.rs`): all existing tests must pass unchanged; add the 3x2 matrix of §0 for the dialog (buttons and note inside the window at 1000x420); add `test_cmd_enter_chooses_new_window` (open the dialog with a project already open, `simulate_keystrokes("cmd-enter")` with the binding added through `cx.bind_keys` in the test, assert a second window exists: copy the window-count helper used in that file).
- Commit: `feat(zenith_welcome): Open Project choice prompt with ⌘↵ for New Window and key hints`

### Chunk 10.4 — In-app Open Project dialog: model

- Crates: `zenith_welcome`. NEW `crates/zenith_welcome/src/open_dialog.rs`, `crates/zenith_welcome/src/open_dialog/model.rs`; EDIT `zenith_welcome.rs` (`pub mod open_dialog;`).
- Pure, testable logic, no UI:
  ```rust
  #[derive(Clone, Debug, PartialEq, Eq)]
  pub enum Listing {
      Loading,
      Ready { folders: Vec<String>, is_dir: bool },   // `is_dir`: the typed path itself is a folder
      Missing,                                          // no such path
      Denied,                                           // PermissionDenied anywhere in the error chain
  }

  /// Splits "~/Sites/lark" into ("~/Sites/", "lark") with the lister's path style.
  pub fn split_query(query: &str, style: util::paths::PathStyle) -> (String, String);
  /// Child folder names that start with `prefix` (case-insensitive), hidden ones only when `show_hidden`, sorted.
  pub fn filter_folders(items: &[project::DirectoryItem], prefix: &str, show_hidden: bool) -> Vec<String>;
  /// The parent of `query` ("~/Sites/larkspur-shop" → "~/Sites/"), for ⌘↑.
  pub fn parent_query(query: &str, style: util::paths::PathStyle) -> String;
  pub fn classify(result: &anyhow::Result<Vec<project::DirectoryItem>>) -> Option<Listing>; // Err → Missing | Denied
  ```
  Base `split_query` on upstream's `get_dir_and_suffix` behaviour (`crates/open_path_prompt/src/open_path_prompt.rs`, tests at `:1517-1572`); copy its logic (it is private upstream) and its test cases. `PathStyle::separator` / `PathStyle::local()`: grep `impl PathStyle` in `crates/util/src/paths.rs` for exact names.
  `classify`: `err.chain().find_map(|e| e.downcast_ref::<std::io::Error>()).map(|io| io.kind())`: `PermissionDenied` → `Denied`, else `Missing`.
- Tests: `split_query` cases (copied upstream cases + `("~/Sites/", ("~/Sites/", ""))`); `filter_folders` (hidden `.git` excluded unless `show_hidden`; files excluded; `"la"` matches `"laravel-crm"` and `"Lark"`); `parent_query("~/Sites/larkspur-shop", Unix) == "~/Sites/"`, `parent_query("/", Unix) == "/"`; `classify` with `anyhow::Error::from(std::io::Error::from(std::io::ErrorKind::PermissionDenied))` → `Some(Denied)`, with `NotFound` → `Some(Missing)`.
- Commit: `feat(zenith_welcome): path model for the in-app Open Project dialog`

### Chunk 10.5 — In-app Open Project dialog: view and install (split: 10.5a view, states and `TextField::icon`; 10.5b actions, keymap and install)

Built on UI-55 55.6's `AlertDialog` frame. 10.5a = steps 1-4 (+ `TextField::icon(IconName)` in `zenith_ui`: `field.rs:36` has only `search()`); 10.5b = steps 5-7 and tests 1-6. `editor().subscribe` callbacks get `&mut App` (`ui_input.rs:29`): capture a `WeakEntity` of the dialog and update it from the callback. The list box is `.flex_1().min_h(px(72.)).max_h(px(284.))` so the footer stays visible at 1000x420. Extra tests in the 3x2 matrix of §0: dialog 560 wide, footer Open button inside the window at 1000x420, colour fns that take `&Theme` differ light vs dark.

- Files: NEW `crates/zenith_welcome/src/open_dialog/view.rs`; EDIT `open_dialog.rs`, `zenith_welcome.rs` (`init`), `assets/keymaps/zenith.json`.
- Steps:
  1. `pub struct OpenProjectPathDialog { lister: DirectoryLister, mode: OpenPathPromptMode, tx: Option<oneshot::Sender<Option<OpenPathPromptResult>>>, field: Entity<zenith_ui::TextField>, listing: Listing, folders_selected: usize, show_hidden: bool, info: Option<detect::ProjectInfo>, list_task: Option<Task<()>>, focus: FocusHandle }`. `ModalView` (`fade_out_background` → `true`), `EventEmitter<DismissEvent>`, `Focusable` (→ the field's focus). On drop or dismiss without a choice send `None` (`impl Drop`: `if let Some(tx) = self.tx.take() { tx.send(None).ok(); }`).
  2. `new`: field text = `lister.default_query(cx)` (`project.rs:1109`); subscribe to the field's editor edits (the kit `TextField::editor()` returns the `ErasedEditor`; use its `subscribe` method, `ui_input.rs:29`) → `refresh(cx)`.
  3. `refresh`: `let (dir, prefix) = split_query(..)`; `self.listing = Listing::Loading` only after 150 ms (start a `cx.background_executor().timer(Duration::from_millis(150))` race; simplest: set a `loading_since: Option<Instant>` and render skeletons when `Instant::now() - since > 150ms`, with a `cx.spawn` that notifies after 150 ms); `let task = self.lister.list_directory(lister.resolve_tilde(&dir, cx).into_owned(), cx)`; store `self.list_task = Some(cx.spawn(async move |this, cx| { let r = task.await; this.update(cx, |this, cx| { this.listing = classify(&r).unwrap_or_else(|| Listing::Ready { folders: filter_folders(r.as_ref().unwrap(), &prefix, this.show_hidden), is_dir: prefix.is_empty() }); cx.notify(); }).ok(); }))`. When the typed path is a folder and the lister is `DirectoryLister::Local(_, fs)`, run `detect::detect(fs.as_ref(), &path)` on `cx.background_spawn` and store `info` (first-row badge "Laravel project" etc. = `format!("{} project", framework.label())`, marker file: Laravel "artisan", WordPress "wp-config.php", Next.js "next.config.js", Node "package.json").
  4. Render with `DialogFrame::new("zenith-open-dialog", if mode == SelectPath { "Select Folder" } else { "Open Project" }, &self.focus)`: the field (with `KeyCaps` ⌘↑), the list box (§4) or `EmptyState` (Missing → `IconName::Folder` "No folder at this path" / "Check the spelling or pick a folder from the list."; Denied → `IconName::Lock` "Cannot read this folder" / "macOS denied access. Grant Full Disk Access or pick another folder."), skeleton rows while loading + `Label("Reading folder… Esc cancels")`, the status `InlineMessage` (Ready + is_dir → Ok "Folder found: {path}"; Missing → Error "{path} does not exist"), footer: `ZCheckbox` "Show hidden folders" + `ZButton::ghost("zenith-open-cancel", "Cancel").key_hint("Esc")` + `ZButton::primary("zenith-open-confirm", "Open").key_hint("↵").disabled(!can_open)`, where `can_open = matches!(self.listing, Listing::Ready { is_dir: true, .. })`.
  5. Actions `actions!(zenith_open_dialog, [GoToParent, ToggleHidden, EnterFolder])`; root `key_context("ZenithOpenPathDialog")`; handlers: `menu::Confirm` → if a list row is selected and its name differs from the typed suffix: `EnterFolder` (set field to `dir + name + separator`), else confirm (send `Some(OpenPathPromptResult { paths: vec![PathBuf::from(resolved)], open_in_new_window: mode == OpenPathPromptMode::NewWindow })`, dismiss); `menu::Cancel` → drop `list_task`, send `None`, dismiss; `menu::SelectNext` / `SelectPrevious` → move `folders_selected`; `GoToParent` → `parent_query`; `ToggleHidden` → flip + refresh.
  6. `zenith.json` new block: `{"context": "ZenithOpenPathDialog", "bindings": {"cmd-up": "zenith_open_dialog::GoToParent", "cmd-shift-.": "zenith_open_dialog::ToggleHidden", "right": "zenith_open_dialog::EnterFolder"}}` and `{"context": "ZenithOpenPathDialog > Editor", "bindings": {"up": "menu::SelectPrevious", "down": "menu::SelectNext", "cmd-up": "zenith_open_dialog::GoToParent"}}`.
  7. Install in `zenith_welcome::init`: 
     ```rust
     cx.observe_new(|workspace: &mut Workspace, _, _| {
         workspace.set_prompt_for_open_path(Box::new(|workspace, lister, mode, window, cx| {
             let (tx, rx) = futures::channel::oneshot::channel();
             workspace.toggle_modal(window, cx, |window, cx| OpenProjectPathDialog::new(lister, mode, tx, window, cx));
             rx
         }));
     }).detach();
     ```
     (`set_prompt_for_open_path` `workspace.rs:3528`; closure type `PromptForOpenPath` `workspace.rs:1635-1643`; the receiver type is `futures::channel::oneshot::Receiver`, same as upstream `open_path_prompt.rs:339`.)
- Tests (`#[gpui::test]`, FakeFs tree `/sites/{larkspur-shop/{artisan, app/, .git/}, other/}`, workspace with `use_system_path_prompts: false` set in the test settings):
  1. `test_dialog_lists_child_folders`: dispatch `workspace::Open`, set the field to `/sites/larkspur-shop/`, `run_until_parked` → folders `["app"]` (no `.git`).
  2. `test_hidden_toggle_shows_dot_folders`: dispatch `ToggleHidden` → `[".git", "app"]`.
  3. `test_missing_path_disables_open`: field `/sites/nope` → `Listing::Missing`, `can_open == false`.
  4. `test_enter_returns_path`: field `/sites/larkspur-shop`, Enter → the folder is opened (assert with the `project_open` helper style from `zenith_welcome.rs` tests).
  5. `test_escape_returns_none`: Esc → no modal, no new project.
  6. `test_detects_laravel`: info framework `Some(Laravel)`.
- Commit: `feat(zenith_welcome): in-app Open Project dialog (board 15)`
- Reviewers: `code-reviewer`, `accessibility-engineer`, `performance-engineer` (listing never on the main thread: `list_directory` already uses `background_spawn`, `project.rs:1153`).

### Chunk 10.6 — Use the in-app dialog on macOS (only on the owner's "go", Q3)

- `assets/settings/default.json:307` `"use_system_path_prompts": true` → `false`. Then run the tests of the crates that read it as separate invocations (a combined `-p workspace … -p zenith_title_bar` run breaks `recent_projects`): `cargo nextest run -p workspace`, `-p open_path_prompt`, `-p zed`, `-p zenith_welcome`, `-p zenith_title_bar`, one command each. Note: this setting also switches the Save As prompt to upstream's in-app new-path prompt (`set_prompt_for_new_path`); say so in the report.
- Commit: `feat(settings): open folders with Zenith's in-app dialog by default`

## 6. Upstream hooks

None (0/5). All edits are in fork crates, `assets/keymaps/zenith.json`, and (10.6 only, with approval) one default value in `assets/settings/default.json`.

## 7. Visual acceptance

Owner, app on Zenith Dark, next to `15-project-switcher-and-open.png`:
1. Click the project name in the title bar: popover 640 px wide; "Filter projects" field with the keycap; "WINDOWS" and "RECENT PROJECTS" headers in small caps.
2. Current window's row has a green "This window" badge; another window's row says "Switch to window".
3. Recent rows 44 px: 24 px coloured avatar, bold name, mono path, framework badge and branch at the right.
4. Footer: "Open…" (with the key it is really bound to, from `binding_glyphs`, or no key: ⌘O is Go to Class in this keymap), "New Window", "Clone…", "⋯" menu (Open Remote…, All Recent Projects…), hint at the right.
5. Keyboard: type to filter; ↑↓ skip headers; Enter switches; ⌘↵ opens in a new window; Tab from the filter reaches Open…; Esc closes and focus returns to the editor.
6. File > Open with a project open: the "Open “x” (path) in:" prompt with This Window (blue, focused), New Window ⌘↵, Attach, Cancel, "Don't ask again", the Attach note. ⌘↵ opens a new window.
7. (After 10.5; on macOS only after 10.6 or with `"use_system_path_prompts": false`) File > Open shows the in-app dialog: path field, folder list, "Laravel project · artisan" on the first row of a Laravel folder, "Folder found" line; a typo shows the empty state, a red status line and a disabled Open; ⇧⌘. shows dot folders; ⌘↑ goes up; `/var/root` shows "Cannot read this folder".

## 8. Risks and pitfalls

- R1. Changing `entries()` breaks several switcher tests by design. Rewrite each to assert the same behaviour through the new place (footer, More menu); never delete one without a replacement (Q1).
- R2. `render_footer` buttons inside a picker: clicks must not also confirm the selected row; use `cx.listener` + `cx.stop_propagation()` where the click bubbles to a row.
- R3. The oneshot sender must be sent exactly once: on confirm, on Esc, and on drop. A dropped sender without send makes `prompt_for_open_path_and_open` silently do nothing (acceptable) but a double send panics? It returns `Err`; use `.ok()`.
- R4. `observe_new` order: if a future upstream change registers `OpenPathPrompt` after `zenith::init`, upstream's prompt wins silently. Test 10.5-1 catches it (it fails if upstream's picker opens instead).
- R5. Never list directories on the main thread; never call `std::fs` directly; only `DirectoryLister` and `detect` on `background_spawn`.
- R6. `DialogFrame` width is min(560, viewport − 32) (kit rule); the board's 740 px is not reachable without a kit change (Q5).
- R7. Remote projects: `detect` needs a local `Fs`; skip detection for `DirectoryLister::Project` when the project is remote.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer (gpui-ui-engineer) on Zenith, a Zed fork. Repo: the clone you are in (home: /Users/srafiz/GithubProjects/zenith).
Create branch ui/10-project-switcher-open from ui/00-design-tokens (after UI-00, UI-01, UI-08 chunk 8.2 and UI-55 55.1 and 55.6 are merged).
Follow ONLY project-docs/plan/ui/UI-10-project-switcher-open.md (read its §0 first).
Do chunk 10.1 now; repeat this prompt per chunk. Brief A = 10.1, 10.2, 10.3 (after B13 and B18); Brief B = 10.4, 10.5a, 10.5b. Q1 is answered (10.2 may rewrite the tests); 10.6 follows the Q3 answer (system panel kept until the owner tries 10.5).
Fork rules:
- Code only in crates/zenith_title_bar, crates/zenith_welcome and assets/keymaps/zenith.json (GPL-3.0-or-later crates).
- No upstream file edits (picker, workspace, open_path_prompt, project, default keymaps). assets/settings/default.json only in chunk 10.6.
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Never delete or weaken a test; a test the plan rewrites gets the plan's literal values and at least as many asserts. Never push.
- If an API in the plan does not compile or a grep in the plan finds nothing, stop and report the exact error; do not guess.
Gates (run unpiped, report each exit code):
export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/Users/srafiz/GithubProjects/zenith/target   (home; no DEVELOPER_DIR. Work machine: keep its DEVELOPER_DIR and target dir)
df -h ~   (stop if < 30 GiB free)
Tests: 1000x700, 1400x900, 1000x420 x {One Light, Zenith Dark}, LoadThemes::All(Box::new(assets::Assets)); no Zenith Light yet.
cargo check -p zenith (after every commit) ; cargo nextest run -p <chunk crates> ; cargo clippy -p <chunk crates> --tests -- -D warnings
Commit with the chunk's exact message (git commit --only <paths>).
Report: first line DONE|PARTIAL|BLOCKED; files changed; each gate with exit code; tests added, replaced (old name → new name) and which fail without the change;
screenshots the owner must take (§7 items for this chunk).
```

## 10. Open questions for the owner

1. **Footer instead of rows** (D2) rewrites 4 existing switcher tests (`test_first_two_rows_dispatch_open_and_clone`, `test_footer_rows_dispatch_remote_and_recent`, `test_arrows_skip_headers`, `test_search_drops_action_rows_and_empty_sections`). Recommendation: approve; each gets an equal-or-stronger replacement. ANSWERED: approved.
2. **Shortcuts on the board**: ⌃⌘P for the switcher (today ⌘⌥⇧K, `zenith.json:38`); ⇧⌘N New Window (Zenith binds it to New Scratch File, `zenith.json:34-35`); ⌥↵ open in new window (code uses ⌘↵, the picker's secondary confirm). Recommendation: ⌃⌘P yes if free in the JetBrains keymap (check `assets/keymaps/macos/jetbrains.json` for `ctrl-cmd-p` before binding); keep ⇧⌘N for scratches; keep ⌘↵ and show it in the hint. ANSWERED: keep ⌘⌥⇧K for the switcher, ⇧⌘N for scratch files, ⌘↵ for a new window.
3. **Replace the macOS Open panel** with the in-app dialog by default (chunk 10.6, also changes Save As to the in-app prompt). Recommendation: build 10.5 first, try it with `"use_system_path_prompts": false`, then decide. ANSWERED: keep the system file panel until the owner tries 10.5 with `use_system_path_prompts` false.
4. **DONE 2026-12-02 (`d675cd5864`).** Recent rows and the choice prompt: Enter on a recent row goes through `open_with_choice`, an empty window opens without asking, ⌘↵ opens a new window. 10.2 must keep the tests at `:1144`, `:1158`, `:1173`, `:1199`.
5. **Dialog width**: board 740 px; kit `DialogFrame` caps at 560. Recommendation: accept 560 (the list is folder names; long paths truncate). ANSWERED: 560 px.
6. **Who owns the Open-in frame.** UI-55 55.6 builds the Open Project dialog on `AlertDialog`; 10.3 only adds the ⌘↵ action/binding, the key hint and the Attach note. Recommendation: Yes.
7. **Folder list height.** The board's 284 px list shrinks to 72-284 px at short windows (1000x420) so the footer stays visible. Recommendation: Yes.
8. **`TextField::icon(IconName)`** added to the kit (`field.rs:36` has only `search()`) for the path field's folder icon. Recommendation: Yes.
