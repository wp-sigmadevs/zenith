# UI-08 — Welcome screen

| | |
|---|---|
| Boards | v3 `g1-shell/13-welcome.html` + `.png` |
| Feature plan | project-docs/plan/32-welcome-screen.md (🟨 merged in fork, function built, look is upstream default) |
| Depends on | UI-00 (chunks 0.1, 0.2: `zenith_ui::tokens`, Zenith Dark), UI-01 (chunks 1.1 to 1.6: `ZButton`, `KeyCap(s)`, `Badge`, `Tone`, `Progress`, `Select`, `EmptyState`, `FocusRingExt`). UI-02..UI-04 own the window chrome around this item. |
| Tier | T1 (UI restyle of a built feature; no new process, socket or parser) |
| Size | M, six chunks (8.1, 8.2a, 8.2b, 8.3, 8.4, 8.5), all T1, about 11 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_welcome` (existing), `zenith_ui` (new module `avatar`, moved from `zenith_title_bar`), `zenith_title_bar` (re-export only), `assets/keymaps/zenith.json` (fork file) |

Verified against `~/GithubRepos/zenith`, branch `ui/00-design-tokens` (first pass `e18075c028`; re-verified 2026-12-02, see below). All `path:line` are in that checkout. `c.` = `cx.theme().colors()`, `s.` = `cx.theme().status()`, `T::` = `zenith_ui::tokens::`.

## Verification 2026-12-02 (Opus)

Status (as of the 2026-12-02 verification; 8.1 and 8.2a were built and reviewed afterwards, see §12): none of chunks 8.1 to 8.5 was built. Kit deps are built, except `zenith_ui::avatar` (chunk 8.2 creates it). `zenith_ui`, `release_channel` and `ui_input` are not yet dependencies of `zenith_welcome`. Verdict: all of 8.1 to 8.5 are ready.

Fixes made to the body: repo, branch, target dir and plan path in the builder prompt; no hard-coded ⌘O hint (8.1); the avatar tests move to `avatar.rs` unchanged (8.2); ZButton fallbacks (8.3); `cx.bind_keys` test (8.5). Resolved verify-greps: `HighlightedLabel::buffer_font`, `IconButton::visible_on_hover`, `HistoryManager` exported (`workspace.rs:70`), `delete_history` (`history_manager.rs:93`). The brand row's logo is the welcome page's own and stays; the owner removed only the title-bar mark.

Owner answers 2026-12-02:

| Q | Answer |
|---|---|
| Q2 | ⌘1 to ⌘4, ⌘F, ⌘N bound only in the `ZenithWelcome` context; no key for Clone |
| Q3 | One global "Trust all projects" switch |
| Q4 | ⇧⌫ for remove |
| Q8 | Keep the title-bar badge rule |

## 1. Target (what the board shows)

The board draws the welcome screen as its own window titled "Welcome to Zenith". In Zenith it is the center item that replaces upstream's welcome page (§3 D1), so only the two islands inside matter here.

**Left nav island** (width 232 px, padding 14 8, gap 2):
- Brand row: logo 28 px, "Zenith" (`FS_TITLE` 16 bold). Padding 2 10 16. The board also draws "Version 0.1.0" under the name; not built until UI-13 chunk 13.4 adds `ZENITH_VERSION` (Q9).
- Four nav items, 34 px high, radius `R_CTL` 6, padding 0 10, gap 10, icon 14 + label `FS_BASE` 13 `c.text_muted` + keycap at the right: Projects ⌘1 (folder icon), Customize ⌘2 (palette), Plugins ⌘3 (puzzle), Learn ⌘4 (book).
- Selected item: bg `--sel` (`c.element_selected`), text `c.text` semibold, a 3 px accent bar on the left edge (top 7, bottom 7, radius 2, `c.icon_accent`).
- Bottom: "Settings ⌘," (gear icon), same item style.

**Main island** (padding 20 28):
- Header row: "Recent projects" (`FS_DISPLAY` 20 semibold, margin-bottom 14). Right: three buttons, 32 px (`.large()`): **New Project** primary with key hint ⌘N, **Open** secondary ⌘O, **Clone from VCS** secondary ⇧⌘O.
- Search field, full width, 28 px, `BG_FIELD`, placeholder "Search projects", magnifier icon, keycap ⌘F at the right. State on board: focused (accent border).
- Project rows, 56 px, radius `R_CARD` 8, padding 0 12, gap 12:
  - Avatar 32×32, radius `R_RAIL` 7, two initials bold `FS_SMALL`, text `ON_PRIMARY`, fill one of `AVATAR[0..3]` or `BADGE_BG`.
  - Name (`FS_HEAD` 14 semibold) over path (`FS_SMALL` mono, `c.text_muted`), e.g. `~/WPProjects/wp-content/themes/radius-theme`.
  - Right meta (gap 14, `FS_SMALL` `c.text_muted`): framework badge, branch icon + branch name, relative time ("2 hours ago", "yesterday", "3 days ago", "last week", "2 weeks ago", "last month", "2 months ago"), and a × remove button on the selected and hovered rows.
  - Badge tones: Laravel = ok (`s.success_background` / `s.success`), WordPress = accent (`c.tab_active_background` / `c.link_text_hover`), Next.js and Node = neutral (`s.hint_background` / `c.text_muted`).
  - States: selected row bg `c.element_selected`; hovered row bg `c.element_hover`.
- Footer hint (`FS_SMALL` `c.text_placeholder`, info icon): "Framework badges come from files in the project root (artisan, wp-content, next.config.js). ↑ ↓ choose, ↵ open, ⌫ remove from list."

**Customize page** (mini window 1): rows min 44 px, padding 6 0, bottom border `c.border`:
- Theme / "Zenith Dark" sub-label: dropdown "Zenith Dark".
- Base keymap: dropdown "Zenith (default)".
- Import settings / "VS Code or Cursor": secondary button "Import" with download icon.
- Vim mode: switch (off).
- Trust all projects in ~/Sites / "Skips the trust prompt for these folders": switch (off).
- Agents / "Claude Agent, Codex": ok badge "✓ Claude found".
- Footer right: "Skip" (ghost) and "Finish setup" (primary, key hint ↵, shown focused).

**Plugins page** (mini window 2): rows padding 10 0, bottom border `c.border`, 32 px icon tile (`BG_FIELD`, radius 7), name semibold + description `FS_SMALL` muted. Right side by state: Installed = ok badge "✓ Installed"; installing = 96 px 4 px progress bar at 62 % + "Installing, 62%"; not installed = secondary "Install" (shown with focus ring); failed = description in error text "Install failed: network unreachable" + secondary "Retry".

**First run, no recents** (mini window 3): centered empty state, folder icon, "No recent projects yet", "Start from a template, open a folder or clone a repository.", then stacked full-width buttons New Project (primary), Open, Clone from VCS.

Decoration only: the traffic lights and "Welcome to Zenith" title bar, the sample project names, branches and times, 62 %.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Item registration, override, first run, OpenOnboarding → Customize | BUILT | `crates/zenith_welcome/src/zenith_welcome.rs:46-121` (`init`, `welcome_override`, `show_page`, `show_onboarding_view`) | none |
| Page switching | BUILT | `view.rs:36-54` (`Page`), `view.rs:144-150` (`set_page`), `request_page` `view.rs:371` | no actions per page, no shortcuts |
| Nav column | PARTIAL | `view.rs:218-247` (`render_nav`): `rems(12.)` = 192 px, `ui::Button` with `toggle_state`, logo + "Zenith" headline | 232 px, 34 px items with icon + keycap + accent bar, Settings item missing (version line deferred, Q9) |
| Header + actions | PARTIAL | `view.rs:251-268`: three `ui::Button`s "New Project", "Open", "Clone Repository" above the picker; actions `NewProject` `view.rs:20-28`, `workspace::Open`, `git::Clone` | No title, wrong order (title left, buttons right), label "Clone Repository" → "Clone from VCS", no primary style, no key hints |
| Search field | PARTIAL | `Picker::list(..).embedded()` `view.rs:79-83`; placeholder "Search projects…" `projects.rs:102-104` | Upstream picker editor look; no ⌘F keycap, no field fill |
| Fuzzy filter, ↑↓, Enter opens via open-choice | BUILT | `projects.rs:118-174` | none |
| Project row | PARTIAL | `projects.rs:186-241` (`render_match`): `ListItem` with name, framework label in accent text, path, "branch · time" | No avatar, no badge chip, no branch icon, 56 px layout, no remove button |
| Relative time | PARTIAL | `projects.rs:83-93` (`relative_time`: "2h ago", "3d ago", ISO date after 30 days) | Board wording: "2 hours ago", "last week", "2 weeks ago", "last month", "2 months ago" |
| Remove from list | MISSING | upstream does it in `recent_projects.rs:2221-2262` with `WorkspaceDb::delete_recent_workspace_group` (`workspace/src/persistence.rs:2170`) | new action + button |
| Next.js badge | MISSING | `detect.rs:32-46` (`Framework`: Laravel, WordPress, Node), `detect.rs:60-71` | add `NextJs` (`next.config.js/.mjs/.ts`, same files as `zenith_nextjs/src/zenith_nextjs.rs:108-110`) |
| Framework detection off main thread, cached | BUILT | `view.rs:324-369` (`show_projects`, `DetectCache`) | none |
| Footer hint | MISSING | none | new label |
| Empty (first run) | PARTIAL | `projects.rs:178-184` (`no_matches_text` "Recently opened projects will show up here") | Board `EmptyState` with three buttons |
| Customize content | PARTIAL | `customize.rs:19-29`: upstream `render_theme_section` (theme tiles), keymap `ToggleButtonGroup` with 8 buttons (`customize.rs:72-117`), agents grid, import, vim, trust switches (`onboarding/src/basics_page.rs:46,397,435,504`) | Board: one 44 px row per setting with dropdowns, import button, switches, agents badge |
| Skip / Finish setup | PARTIAL | `view.rs:274-290` ("Skip", "Finish Setup" Filled) | Kit buttons, label "Finish setup", key hint ↵ |
| Plugins list | PARTIAL | `plugins.rs:12-20` (`RECOMMENDED`, 7 ids), `plugins.rs:46-126` (states Install / Busy / Installed / Update) | Row look, progress bar, failed + Retry (store has no failed status, `extension_host.rs:198`) |
| Plugin progress percent | UPSTREAM-HEAVY | `ExtensionStatus::Installing` carries no percent (`extension_host/src/extension_host.rs:198-205`) | Show an indeterminate bar (§3 D6) |
| Learn page | BUILT (not on board) | `learn.rs:50` | none |
| Separate "Welcome to Zenith" window | OUT for now | upstream welcome is a pane item (`workspace/src/welcome.rs`) | §10 Q1 |

## 3. Decisions

- **D1. Stay a center item, no separate window.** The override hook already replaces upstream's welcome item with 0 new upstream lines. A real second window needs new window plumbing in `zed` and `workspace` (UPSTREAM-HEAVY). Rejected: own window. Owner can revisit (Q1).
- **D2. Keep `Picker` for the project list** and restyle through the delegate: `render_editor` (`crates/picker/src/picker.rs:361`, returns `Option<Div>`) draws the search field, and `type ListItem: IntoElement` (`picker.rs:166`) lets `render_match` return our own `Stateful<Div>` row. Keyboard, scrolling and filtering stay upstream. Rejected: a hand-made list (re-does ↑↓, scroll, focus).
- **D3. Customize is rebuilt as rows**, but every write calls the same settings code as upstream onboarding: theme via `theme_settings::set_theme` (`crates/theme_settings/src/settings.rs:262`), keymap via `update_settings_file(.. base_keymap ..)` (copy of `customize.rs:96-98`), vim and trust via the same `update_settings_file` lines as `basics_page.rs:418-420` and `:461-463`, import via dispatching upstream's `ImportVsCodeSettings` / `ImportCursorSettings` (`basics_page.rs:509,514`). Rejected: keep upstream tiles (do not match the board and cannot be restyled).
- **D4. Agents row shows install state only** (badge "Claude found" when `claude-acp` is in `AllAgentServersSettings`, else secondary button "Set up" that opens upstream's agent settings via `zed_actions::agent::OpenSettings`, `zed_actions/src/lib.rs:582`). The full agent grid (`customize.rs:31-68`) moves behind that button. Rejected: keep the grid on the page (board has one row).
- **D5. Remove = upstream's DB call.** New action `zenith_welcome::RemoveRecentProject`, bound to `shift-backspace` like upstream `recent_projects::RemoveSelected` (`assets/keymaps/default-macos.json:1350-1356`). Plain ⌫ deletes query text in the search field, so the board's "⌫" hint becomes "⇧⌫" (Q4).
- **D6. Plugin progress is indeterminate** (`Progress::indeterminate`) with the label "Installing…". Failed is derived locally: the view remembers ids it asked to install; when such an id goes from `Installing` back to `NotInstalled` without an `Event::ExtensionInstalled` (`extension_host.rs:207-213`), the row shows "Install failed" + Retry. Rejected: a percent (store has none; upstream edit).
- **D7. Relative time wording follows the board** ("2 hours ago", "yesterday", "3 days ago", "last week", "2 weeks ago", "last month", "2 months ago", then the date after 365 days). Update `relative_time` and its test in place; this is the only caller (`projects.rs:200`).
- **D8. Shortcuts**: actions are created now (palette reachable); bindings are a separate last chunk waiting on Q2, because ⌘N, ⌘O, ⇧⌘O and ⌘1..⌘4 are board assumptions (g1 NOTES).
- **D9. One project badge everywhere.** The title bar and the project switcher already draw a project badge: `zenith_title_bar/src/switcher_rows.rs:49` (`initials`: first letter of the first and last word, camelCase aware), `:69-86` (`badge_index` FNV-1a, `badge_color` from an 8-colour `PALETTE` checked for 4.5:1 white-text contrast, `badge_for`). The welcome rows are its second user, and `zenith_welcome` cannot depend on `zenith_title_bar` (title bar depends on welcome: cycle). So chunk 8.2 moves these pure functions into a new `zenith_ui::avatar` module (no new deps: only `gpui::Hsla`), and `switcher_rows.rs` re-exports them so its callers and tests do not change. The board's `--av-1..3` fills are NOT used: the same project must look the same in the title bar and on the welcome screen (Q8). Rejected: new `initials` / `avatar_fill` in the welcome crate (two badges for one project).

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Nav column | `v_flex()` in `render_nav` | bg inherits; right border `c.border_variant` | `w(px(232.))`, `py(px(14.)) px(px(8.))`, gap `px(2.)` |
| Brand | `zenith_ui::LogoMark::new(28.)` (`crates/zenith_ui/src/logo.rs:14`; replaces the bare `Vector` at `view.rs:231`) + `Label` | `c.text` | name `LabelSize::Custom(T::FS_TITLE)` bold |
| Nav item | outer `div().id(..).role(Role::Tab).tab_index(..).focus_ring(..)` (focus ring sets its own padding/margin), inside it the 34 px `h_flex()` + `Icon` + `Label` + `KeyCap` | off `c.text_muted`; on bg `c.element_selected`, text `c.text`, bar `c.icon_accent`; hover `c.element_hover` | h `px(34.)`, `rounded(T::R_CTL)`, px 10, gap 10, bar `w(px(3.))` |
| Nav keycap | `KeyCaps::for_action(&ShowProjects, window)` (UI-01 `keycaps`) | kit | kit 18 |
| Title | `Label::new("Recent projects")` | `c.text` | `T::FS_DISPLAY`, `FontWeight::SEMIBOLD` |
| Header buttons | `ZButton::primary(..).large().icon(IconName::Plus).key_hint("⌘N")`, `ZButton::secondary(..).large().icon(IconName::Folder)`, `.icon(IconName::GitBranch)` | kit | `T::H_BTN_LG` 32 |
| Search field | delegate `render_editor`: `h_flex()` wrapping `editor.render(window, cx)` (`ui_input/src/ui_input.rs:35`) | bg `T::rgb(T::BG_FIELD)`, border `c.border_variant`, focused border `c.border_focused` | h `px(28.)`, `rounded(T::R_SEARCH)` 7, px 10 |
| Row | `h_flex().id(("zenith-welcome-project", ix))` | sel `c.element_selected`; hover `c.element_hover` | h `px(56.)`, `rounded(T::R_CARD)`, px 12, gap 12 |
| Avatar | `div()` 32×32 + `Label` initials from `zenith_ui::avatar::badge_for(&[name])` | fill = returned `Hsla`, text `T::rgb(T::ON_PRIMARY)` | `rounded(T::R_RAIL)` |
| Path | `HighlightedLabel` (keep, `projects.rs:229`) `.buffer_font(cx)` | `c.text_muted` | `T::FS_SMALL` |
| Framework badge | `Badge::new(label, tone)` | Laravel `Tone::Ok`, WordPress `Tone::Info`, Next.js / Node `Tone::Neutral` | kit |
| Branch | `Icon::new(IconName::GitBranch).size(IconSize::XSmall)` + `Label` | `c.text_muted` | `T::FS_SMALL` |
| Remove | `IconButton::new(("zenith-welcome-remove", ix), IconName::Close).icon_size(IconSize::Small).tooltip(Tooltip::text("Remove from list"))` | upstream | 16 |
| Footer hint | `h_flex` + `Icon::new(IconName::Info)` + `Label` | `c.text_placeholder` | `T::FS_SMALL` |
| Customize row | `h_flex()` | bottom border `c.border` | `min_h(px(44.))`, `py(px(6.))`, gap 12 |
| Dropdown | `PopoverMenu::new(..).trigger(Select::new(..)).menu(ContextMenu::build(..))` | kit | `T::H_INPUT` 26 (board 28: kit wins) |
| Switch | `ui::Switch::new(id, state).color(SwitchColor::Custom(T::rgb(T::PRIMARY))).tab_index(..)` | upstream | upstream 32×20 |
| Agent badge | `Badge::new("Claude found", Tone::Ok)` | kit | kit |
| Plugin tile | `div()` 32×32 + `Icon::new(IconName::Blocks)` | bg `T::rgb(T::BG_FIELD)`, icon `c.text_muted` | `rounded(T::R_RAIL)` |
| Plugin progress | `Progress::indeterminate(id, "Installing")` in `div().w(px(96.))` | kit | 4 |
| Plugin failed text | `Label` `Color::Custom(s.error)` | `s.error` | `T::FS_SMALL` |
| Empty state | `EmptyState::new(IconName::Folder, "No recent projects yet").description(..).action(..)×3` | kit | kit |

`IconName` values used, all verified present in `crates/icons/src/icons.rs` @ `e18075c028`: `Folder`, `Plus`, `GitBranch`, `Close`, `Info`, `Blocks`, `Settings`, `Book`, `Sparkle` (Customize; there is no palette icon), `Download`, `MagnifyingGlass`, `RotateCw`. Any other name is not in the set: do not invent one.

## 5. Build chunks

Gate preamble for every chunk (exact):
```
export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/Users/srafiz/GithubProjects/zenith/target   # home Mac: DEVELOPER_DIR unset
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_welcome
cargo clippy -p zenith_welcome --tests -- -D warnings
```
Fork rule: README.md must start with the `> [!IMPORTANT]` review line; add it if missing, never remove it.

Dependencies, by chunk, in `[dependencies]` of `crates/zenith_welcome/Cargo.toml`: 8.1 adds `zenith_ui.workspace = true` and `ui_input.workspace = true`; 8.3 adds `vim_mode_setting.workspace = true` and moves `theme` and `theme_settings` from `[dev-dependencies]` to `[dependencies]`. No `release_channel` (Q9). `zenith_ui::init` is not needed in `init_test`.

### Chunk 8.1 — Nav column, header, search field, page actions

- Goal: left nav and header look like the board; every page and header button is an action.
- Files: EDIT `crates/zenith_welcome/src/view.rs`, `crates/zenith_welcome/src/projects.rs`, `crates/zenith_welcome/Cargo.toml`.
- Steps:
  1. In `view.rs`, replace the `actions!` block at `view.rs:20-28` (anchor: `actions!(\n    zenith_welcome,`) with:
     ```rust
     actions!(
         zenith_welcome,
         [
             /// Asks for a name and location, creates that folder and opens it as a project.
             NewProject,
             /// Leaves the setup page for the projects list.
             FinishSetup,
             /// Shows the Projects page of the welcome screen.
             ShowProjects,
             /// Shows the Customize page of the welcome screen.
             ShowCustomize,
             /// Shows the Plugins page of the welcome screen.
             ShowPlugins,
             /// Shows the Learn page of the welcome screen.
             ShowLearn,
             /// Moves focus to the project search field.
             FocusProjectSearch,
             /// Removes the selected project from the recent list (the folder stays on disk).
             RemoveRecentProject,
         ]
     );
     ```
     Export them: in `zenith_welcome.rs` change `pub use view::{DetectCache, FinishSetup, NewProject, Page, ZenithWelcome};` to also list `FocusProjectSearch, RemoveRecentProject, ShowCustomize, ShowLearn, ShowPlugins, ShowProjects`.
  2. Add to `impl Page` (after `fn label`):
     ```rust
     fn icon(self) -> IconName {
         match self {
             Page::Projects => IconName::Folder,
             Page::Customize => IconName::Sparkle, // no palette icon in icons.rs
             Page::Plugins => IconName::Blocks,
             Page::Learn => IconName::Book,
         }
     }
     fn action(self) -> Box<dyn gpui::Action> {
         match self {
             Page::Projects => Box::new(ShowProjects),
             Page::Customize => Box::new(ShowCustomize),
             Page::Plugins => Box::new(ShowPlugins),
             Page::Learn => Box::new(ShowLearn),
         }
     }
     ```
  3. Add a method on `ZenithWelcome`:
     ```rust
     fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
         self.set_page(page, cx);
         if page == Page::Projects {
             self.projects.focus_handle(cx).focus(window, cx);
         } else {
             self.focus_handle.focus(window, cx);
         }
     }
     ```
     and in `Render::render` (anchor `.on_action(cx.listener(Self::finish_setup))`) add after it:
     ```rust
     .on_action(cx.listener(|this, _: &ShowProjects, window, cx| this.go(Page::Projects, window, cx)))
     .on_action(cx.listener(|this, _: &ShowCustomize, window, cx| this.go(Page::Customize, window, cx)))
     .on_action(cx.listener(|this, _: &ShowPlugins, window, cx| this.go(Page::Plugins, window, cx)))
     .on_action(cx.listener(|this, _: &ShowLearn, window, cx| this.go(Page::Learn, window, cx)))
     .on_action(cx.listener(|this, _: &FocusProjectSearch, window, cx| this.go(Page::Projects, window, cx)))
     ```
     Change `.bg(cx.theme().colors().editor_background)` to `.bg(cx.theme().colors().background)` (board islands are `--bg-window`).
  4. Replace the body of `render_nav` (keep the signature; it now also needs `window`: change to `fn render_nav(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement` and pass `window` from `render`, renaming `_window` to `window` there):
     ```rust
     let colors = cx.theme().colors();
     let item = |id: &'static str, icon: IconName, label: &'static str, selected: bool,
                 action: Box<dyn gpui::Action>, tab_index: isize, window: &mut Window, cx: &App| {
         let keys = zenith_ui::KeyCaps::for_action(action.as_ref(), window);
         // `focus_ring` sets its own padding and margin (focus.rs:44-60): id, role,
         // tab_index and focus_ring go on this outer element; the 34 px row is its child.
         div()
             .id(id)
             .role(gpui::Role::Tab)
             .aria_label(label)
             .aria_selected(selected)
             .tab_index(tab_index)
             .focus_ring(zenith_ui::tokens::R_CTL, cx)
             .cursor_pointer()
             .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
             .child(
                 h_flex()
                     .relative()
                     .h(px(34.))
                     .px(px(10.))
                     .gap(px(10.))
                     .rounded(zenith_ui::tokens::R_CTL)
                     .when(selected, |d| d.bg(colors.element_selected))
                     .when(!selected, |d| d.hover(|s| s.bg(colors.element_hover)))
                     .when(selected, |d| d.child(
                         div().absolute().left_0().top(px(7.)).bottom(px(7.)).w(px(3.))
                             .rounded(zenith_ui::tokens::R_HAIR).bg(colors.icon_accent)))
                     .child(Icon::new(icon).size(IconSize::Small)
                         .color(if selected { Color::Default } else { Color::Muted }))
                     .child(Label::new(label).size(LabelSize::Custom(zenith_ui::tokens::FS_BASE))
                         .weight(if selected { gpui::FontWeight::SEMIBOLD } else { gpui::FontWeight::NORMAL })
                         .color(if selected { Color::Default } else { Color::Muted }))
                     .child(div().ml_auto().children(keys)),
             )
     };
     ```
     `KeyCaps::for_action` returns `Option<KeyCaps>` per UI-01 chunk 1.1; if the kit returns `KeyCaps` (not `Option`), use `.child(keys)` instead. Then the column:
     ```rust
     v_flex()
         .w(px(232.)).h_full().py(px(14.)).px(px(8.)).gap(px(2.))
         .border_r_1().border_color(colors.border_variant)
         .child(h_flex().gap(px(10.)).pt(px(2.)).px(px(10.)).pb(px(16.))
             .child(zenith_ui::LogoMark::new(28.)) // crates/zenith_ui/src/logo.rs:14
             .child(Label::new("Zenith").size(LabelSize::Custom(zenith_ui::tokens::FS_TITLE)).weight(gpui::FontWeight::BOLD)))
         .children(Page::ALL.into_iter().enumerate().map(|(i, page)| {
             item(page.label(), page.icon(), page.label(), self.page == page, page.action(), i as isize + 1, window, cx)
         }))
         .child(div().flex_1())
         .child(item("Settings", IconName::Settings, "Settings", false,
             Box::new(zed_actions::OpenSettings), 5, window, cx))
     ```
     Wrap the four page items in `v_flex().role(gpui::Role::TabList).aria_label("Welcome pages")`. No version line (Q9): `AppVersion::global` is Zed's 1.32.0, not Zenith's. It comes back only after UI-13 chunk 13.4 adds `ZENITH_VERSION`.
  5. Replace the `Page::Projects` arm of `render_page` (`view.rs:251-268`) with:
     ```rust
     Page::Projects => v_flex()
         .size_full()
         .child(h_flex().mb(px(14.)).gap(px(10.))
             .child(Label::new("Recent projects").size(LabelSize::Custom(zenith_ui::tokens::FS_DISPLAY)).weight(gpui::FontWeight::SEMIBOLD))
             .child(div().flex_1())
             .child(zenith_ui::ZButton::primary("new-project", "New Project").large().icon(IconName::Plus)
                 .key_hint("⌘N").on_click(|_, window, cx| window.dispatch_action(NewProject.boxed_clone(), cx)))
             .child(zenith_ui::ZButton::secondary("open", "Open").large().icon(IconName::Folder)
                 .on_click(|_, window, cx| window.dispatch_action(Open::DEFAULT.boxed_clone(), cx)))
             .child(zenith_ui::ZButton::secondary("clone", "Clone from VCS").large().icon(IconName::GitBranch)
                 .on_click(|_, window, cx| window.dispatch_action(git::Clone.boxed_clone(), cx))))
         .child(self.projects.clone())
         .child(h_flex().pt(px(12.)).gap(px(6.))
             .child(Icon::new(IconName::Info).size(IconSize::XSmall).color(Color::Placeholder))
             .child(Label::new("Framework badges come from files in the project root (artisan, wp-content, next.config.js). ↑ ↓ choose, ↵ open, ⇧⌫ remove from list.")
                 .size(LabelSize::Custom(zenith_ui::tokens::FS_SMALL)).color(Color::Placeholder)))
         .into_any_element(),
     ```
     The Open button has no hard-coded `.key_hint`: in the fork's JetBrains keymap ⌘O is Go to Class (`assets/keymaps/macos/jetbrains.json:6`, `:143`; `assets/keymaps/zenith.json:11`), not `workspace::Open`. If a hint is wanted, take it from `zenith_ui::empty_editor::binding_glyphs(&Open::DEFAULT, window)`; otherwise none. The New Project hint ⌘N is valid because 8.5 binds it in `ZenithWelcome` (Q2 answered). In the main page container (`view.rs:311-317`) change `.p_8().gap_4()` to `.py(px(20.)).px(px(28.))`.
  6. Search field: in `projects.rs` add to `impl PickerDelegate for ProjectsDelegate`:
     ```rust
     fn render_editor(
         &self,
         editor: &Arc<dyn ui_input::ErasedEditor>,
         window: &mut Window,
         cx: &mut Context<Picker<Self>>,
     ) -> Option<Div> {
         let colors = cx.theme().colors();
         let focused = editor.focus_handle(cx).is_focused(window);
         Some(
             div().pb(px(12.)).child(
                 h_flex()
                     .h(px(28.)).px(px(10.)).gap(px(8.))
                     .rounded(zenith_ui::tokens::R_SEARCH)
                     .bg(zenith_ui::tokens::rgb(zenith_ui::tokens::BG_FIELD))
                     .border_1()
                     .border_color(if focused { colors.border_focused } else { colors.border_variant })
                     .child(Icon::new(IconName::MagnifyingGlass).size(IconSize::Small).color(Color::Muted))
                     .child(div().flex_1().child(editor.render(window, cx))),
             ),
         )
     }
     ```
     Add `ui_input.workspace = true` to `[dependencies]` (it is the crate that defines `ErasedEditor`, `crates/ui_input/src/ui_input.rs:16-36`). Change `placeholder_text` to return `"Search projects".into()`.
- Tests (add to the `tests` module of `zenith_welcome.rs`):
  - `nav_actions_switch_pages`: `workspace(cx)`, `cx.dispatch_action(OpenOnboarding)`, `run_until_parked`, `cx.dispatch_action(ShowPlugins)` → `last_welcome(cx).read_with(cx, |v, _| v.page()) == Page::Plugins`; `ShowProjects` → `Page::Projects`. Fails without step 3.
  - `focus_search_focuses_picker`: on Customize, dispatch `FocusProjectSearch` → page is Projects and `picker.focus_handle(cx).contains_focused(window, cx)` is `true`.
  - Update `every_page_renders` only if it breaks on a renamed label (it does not assert labels today).
- Commit: `feat(zenith_welcome): board 13 nav column, header and search field`
- Done when: the welcome tab shows the 232 px nav (no version line), Settings at the bottom, the title row with three kit buttons, and the filled search field.

### Chunk 8.2a — Avatar badge to the kit, Next.js detection, wording

- Goal: shared badge in `zenith_ui::avatar`, `NextJs` detected, board time wording. Steps 1 to 3 and their tests (`detects_frameworks`, avatar tests, `welcome_badge_matches_title_bar`, `relative_time_buckets`). Commit: `feat(zenith_welcome): shared project badge, Next.js detection and board time wording`.
- Chunk 8.2b below covers steps 4 to 7 (rows, remove, empty state) and the remaining tests.
- Files: EDIT `crates/zenith_welcome/src/projects.rs`, `crates/zenith_welcome/src/detect.rs`, `crates/zenith_welcome/src/view.rs`, `crates/zenith_title_bar/src/switcher_rows.rs`, `crates/zenith_title_bar/Cargo.toml`, `crates/zenith_ui/src/zenith_ui.rs`; NEW `crates/zenith_ui/src/avatar.rs`. Gate: `cargo nextest run -p zenith_welcome -p zenith_title_bar -p zenith_ui`; clippy on the same three.
- Steps:
  1. `detect.rs`: add `NextJs` to `Framework` (anchor `    Node,\n}`), label `"Next.js"`. In `framework()` insert before the `package.json` check:
     ```rust
     for name in ["next.config.js", "next.config.mjs", "next.config.ts"] {
         if fs.is_file(&root.join(name)).await {
             return Some(Framework::NextJs);
         }
     }
     ```
     Add `Framework::tone(self) -> zenith_ui::Tone`: Laravel → `Tone::Ok`, WordPress → `Tone::Info`, NextJs and Node → `Tone::Neutral`.
  2. Move the project badge into the kit (D9). NEW `crates/zenith_ui/src/avatar.rs`: cut `PALETTE`, `words`, `first_letter`, `initials`, `badge_index`, `badge_color`, `badge_for` from `crates/zenith_title_bar/src/switcher_rows.rs:11-86` and paste them unchanged (they use only `gpui::Hsla` and `gpui::rgb`); make `words`/`first_letter`/`badge_index` private as they are now. Add `pub mod avatar;` to `crates/zenith_ui/src/zenith_ui.rs`. In `switcher_rows.rs` put back `pub use zenith_ui::avatar::{badge_color, badge_for, initials};` at the top and add `zenith_ui.workspace = true` to `crates/zenith_title_bar/Cargo.toml` if missing. Move any `#[cfg(test)]` tests in `switcher_rows.rs` that test only these functions (grep `fn .*initials\|badge_` in its tests module) into `avatar.rs` unchanged. `switcher_rows.rs:189` uses `PALETTE[index]` inside its test module only, so no `palette_color` helper is needed (the welcome fallback uses `badge_color`, see 8.2b step 4). Gate for this step also runs `cargo nextest run -p zenith_title_bar -p zenith_ui`.
  3. Replace `relative_time` (D7):
     ```rust
     pub fn relative_time(then: DateTime<Utc>, now: DateTime<Utc>) -> String {
         let minutes = now.signed_duration_since(then).num_minutes();
         let days = minutes / (60 * 24);
         match minutes {
             m if m < 1 => "just now".into(),
             1 => "1 minute ago".into(), // not "1 minutes ago"
         m if m < 60 => format!("{m} minutes ago"),
             m if m < 120 => "1 hour ago".into(),
             m if m < 60 * 24 => format!("{} hours ago", m / 60),
             m if m < 60 * 48 => "yesterday".into(),
             _ if days < 7 => format!("{days} days ago"),
             _ if days < 14 => "last week".into(),
             _ if days < 30 => format!("{} weeks ago", days / 7),
             _ if days < 60 => "last month".into(),
             _ if days < 365 => format!("{} months ago", days / 30),
             _ => then.format("%Y-%m-%d").to_string(),
         }
     }
     ```
     Update test `relative_time_buckets` (`projects.rs:250`) to these literal values: 1 min → `"1 minute ago"`, 5 min → `"5 minutes ago"`, 2 h → `"2 hours ago"`, 30 h → `"yesterday"`, 3 d → `"3 days ago"`, 8 d → `"last week"`, 20 d → `"2 weeks ago"`, 40 d → `"last month"`, 90 d → `"3 months ago"`, 400 d → the date. (This changes an existing test because the wording is the requested change; it is not weakened: it gains 5 asserts.)
### Chunk 8.2b — Project rows, remove, empty state

- Goal: rows match the board; × and ⇧⌫ remove a row; first run shows the empty state.
- Files: EDIT `crates/zenith_welcome/src/projects.rs`, `crates/zenith_welcome/src/view.rs`. Gate: `cargo nextest run -p zenith_welcome`.
- Steps (numbering continues from 8.2a):
  4. Rewrite `render_match` to return a `Stateful<Div>` (`type ListItem = gpui::Stateful<Div>;`). Avatar input is the per-root names, as `project_switcher.rs:452-460` does (not the joined name); `name` below is the display name only:
     ```rust
     let colors = cx.theme().colors();
     let name = project_name(project);
     let framework = info.and_then(|i| i.framework);
     let branch = info.and_then(|i| i.branch.clone());
     let time = relative_time(project.timestamp, Utc::now());
     let root_names = /* per-root names, built exactly as project_switcher.rs:452-460 */;
     let (letters, fill) = zenith_ui::avatar::badge_for(&root_names)
         .unwrap_or_else(|| ("?".into(), zenith_ui::avatar::badge_color("?")));
     Some(
         h_flex()
             .id(("zenith-welcome-project", ix))
             .group("zenith-welcome-row")
             .h(px(56.)).px(px(12.)).gap(px(12.))
             .rounded(zenith_ui::tokens::R_CARD)
             .when(selected, |d| d.bg(colors.element_selected))
             .when(!selected, |d| d.hover(|s| s.bg(colors.element_hover)))
             .child(div().size(px(32.)).flex_none().rounded(zenith_ui::tokens::R_RAIL)
                 .bg(fill)
                 .flex().items_center().justify_center()
                 .child(Label::new(letters).size(LabelSize::Custom(zenith_ui::tokens::FS_SMALL))
                     .weight(gpui::FontWeight::BOLD)
                     .color(Color::Custom(zenith_ui::tokens::rgb(zenith_ui::tokens::ON_PRIMARY)))))
             .child(v_flex().min_w_0().flex_1()
                 .child(Label::new(name.clone()).size(LabelSize::Custom(zenith_ui::tokens::FS_HEAD)).weight(gpui::FontWeight::SEMIBOLD))
                 .child(HighlightedLabel::new(hit.string.clone(), hit.positions.clone())
                     .size(LabelSize::Custom(zenith_ui::tokens::FS_SMALL)).color(Color::Muted).buffer_font(cx).truncate()))
             .child(h_flex().gap(px(14.)).flex_none()
                 .children(framework.map(|f| zenith_ui::Badge::new(f.label(), f.tone())))
                 .children(branch.map(|b| h_flex().gap(px(4.))
                     .child(Icon::new(IconName::GitBranch).size(IconSize::XSmall).color(Color::Muted))
                     .child(Label::new(b).size(LabelSize::Custom(zenith_ui::tokens::FS_SMALL)).color(Color::Muted))))
                 .child(Label::new(time).size(LabelSize::Custom(zenith_ui::tokens::FS_SMALL)).color(Color::Muted))
                 .child(div().w(px(16.)).child(
                     IconButton::new(("zenith-welcome-remove", ix), IconName::Close)
                         .icon_size(IconSize::Small)
                         .tooltip(Tooltip::text("Remove from list"))
                         .aria_label(format!("Remove {name} from list"))
                         .when(!selected, |b| b.visible_on_hover("zenith-welcome-row")) // always visible when selected
                         .on_click(cx.listener(move |picker, _, window, cx| {
                             cx.stop_propagation();
                             picker.delegate.remove(ix, window, cx);
                         }))))),
     )
     ```
     Keep the remote suffix: when `project.location` is `Remote(options)`, prefix `time` with `"{display_name} · "` exactly as today (`projects.rs:204-206`). Verify `HighlightedLabel::buffer_font` exists (`grep -n "fn buffer_font" crates/ui/src/components/label/*.rs`); if not, drop that call. Verify `visible_on_hover` on `IconButton` (`grep -n "fn visible_on_hover" crates/ui/src/`); if it is absent, show the button only when `selected` (`.when(selected, ..)`) and list it in the report.
  5. Add to `impl ProjectsDelegate`:
     ```rust
     /// Same DB call as upstream recent_projects (recent_projects.rs:2221-2262).
     pub(crate) fn remove(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Picker<Self>>) {
         let Some(project) = self.matches.get(ix).and_then(|m| self.projects.get(m.candidate_id)).cloned() else { return };
         let Some(fs) = self.workspace.upgrade().map(|ws| ws.read(cx).app_state().fs.clone()) else { return };
         // Drop the row's group from the delegate at once (no reload); DB work runs in the background.
         self.remove_group_from_list(&project);
         cx.notify();
         let db = WorkspaceDb::global(cx);
         cx.spawn_in(window, async move |picker, cx| {
             let deleted = db.delete_recent_workspace_group(&project, fs.as_ref()).await.log_err().unwrap_or_default();
             picker.update_in(cx, |_, _, cx| {
                 if let Some(history) = workspace::HistoryManager::global(cx) {
                     history.update(cx, |h, cx| for id in &deleted { h.delete_history(*id, cx); });
                 }
             }).log_err();
         }).detach();
     }
     ```
     `remove_group_from_list` (new, on the delegate) removes every entry of the same project group from `projects`/`matches` and clamps the selected index. No DB reload: the test cannot seed the DB (`save_workspace` is `pub(crate)`, `persistence.rs:1560`), and the list is already correct.
     Verify `HistoryManager` is exported from `workspace` (`grep -n "pub use history_manager\|HistoryManager" crates/workspace/src/workspace.rs`) and the exact name `delete_history` (`crates/workspace/src/history_manager.rs`). If either is private, drop the history block and list it (the DB delete is what matters; the dock menu refreshes on next launch).
  6. `view.rs`: handle the action on the root: `.on_action(cx.listener(|this, _: &RemoveRecentProject, window, cx| this.projects.update(cx, |p, cx| { let ix = p.delegate.selected_index(); p.delegate.remove(ix, window, cx) })))`.
  7. Empty state: in `view.rs` `Page::Projects` arm, when `self.projects.read(cx).delegate.is_empty()` (add `pub fn is_empty(&self) -> bool { self.projects.is_empty() }` to the delegate) and the DB load has finished (add `loaded: bool` to the delegate, set `true` in `set_projects`), render instead of the header + picker:
     ```rust
     zenith_ui::EmptyState::new(IconName::Folder, "No recent projects yet")
         .description("Start from a template, open a folder or clone a repository.")
         .action(zenith_ui::ZButton::primary("empty-new", "New Project").large().icon(IconName::Plus).on_click(|_, w, cx| w.dispatch_action(NewProject.boxed_clone(), cx)))
         .action(zenith_ui::ZButton::secondary("empty-open", "Open").large().icon(IconName::Folder).on_click(|_, w, cx| w.dispatch_action(Open::DEFAULT.boxed_clone(), cx)))
         .action(zenith_ui::ZButton::secondary("empty-clone", "Clone from VCS").large().icon(IconName::GitBranch).on_click(|_, w, cx| w.dispatch_action(git::Clone.boxed_clone(), cx)))
     ```
     centered with `v_flex().size_full().items_center().justify_center()`. While `!loaded`, render the header + picker as before (no flash of the empty state).
- Tests:
  - `detect.rs` `detects_frameworks`: add cases `(json!({"next.config.js": "", "package.json": "{}"}), Some(NextJs))`, `(json!({"next.config.ts": ""}), Some(NextJs))`, `(json!({"artisan": "", "next.config.js": ""}), Some(Laravel))`.
  - `zenith_ui/src/avatar.rs`: the moved tests pass unchanged.
  - `zenith_welcome.rs`: `welcome_badge_matches_title_bar`: `zenith_ui::avatar::badge_for(&["radius-theme"]).unwrap().0 == "RT"` (same function the title bar uses, so this pins the shared rule).
  - `zenith_welcome.rs`: `remove_drops_row`: seed two projects (helper `recent`), select index 1, dispatch `RemoveRecentProject`, `run_until_parked`; assert exactly one row remains and `matched_paths()` no longer contains `/sites/radius-theme`. It passes because the delegate drops the group immediately, not because of the DB; it fails without `remove_group_from_list`.
  - `empty_state_after_load`: `workspace(cx)` with no recents, `run_until_parked`, draw; `cx.debug_bounds("zenith-welcome-empty")` is `Some` (add `.debug_selector(|| "zenith-welcome-empty".into())` to the empty-state container).
- Commit: `feat(zenith_welcome): board 13 project rows, remove from list and first-run empty state`
- Done when: rows are 56 px with avatar, badge, branch, time; × and ⇧⌫ remove; a fresh profile shows the empty state.

### Chunk 8.3 — Customize rows

- Goal: Customize is the board's list of 44 px rows; same settings writes as today.
- Files: EDIT `crates/zenith_welcome/src/customize.rs`, `crates/zenith_welcome/src/view.rs`, `crates/zenith_welcome/Cargo.toml`: move `theme` and `theme_settings` from `[dev-dependencies]` to `[dependencies]` and add `vim_mode_setting.workspace = true`.
- Steps:
  1. Helper in `customize.rs`:
     ```rust
     fn row(title: &'static str, sub: Option<SharedString>, control: impl IntoElement, cx: &App) -> impl IntoElement {
         h_flex().min_h(px(44.)).py(px(6.)).gap(px(12.))
             .border_b_1().border_color(cx.theme().colors().border)
             .child(v_flex().flex_1()
                 .child(Label::new(title).size(LabelSize::Custom(zenith_ui::tokens::FS_BASE)).weight(gpui::FontWeight::SEMIBOLD))
                 .children(sub.map(|s| Label::new(s).size(LabelSize::Custom(zenith_ui::tokens::FS_SMALL)).color(Color::Muted))))
             .child(control)
     }
     ```
  2. Theme row: current name `theme::GlobalTheme::theme(cx).name.clone()` (verify with `grep -n "pub fn theme(cx" crates/theme/src/*.rs`; if it differs use `cx.theme().name.clone()`). Control:
     ```rust
     PopoverMenu::new("zenith-welcome-theme")
         .trigger(zenith_ui::Select::new("zenith-welcome-theme-t", "Theme", current.clone()))
         .menu(move |window, cx| {
             let names = theme::ThemeRegistry::global(cx).list_names(); // theme/src/registry.rs:84,195
             let current = current.clone();
             Some(ContextMenu::build(window, cx, move |mut menu, _, _| {
                 for name in names {
                     let selected = name == current;
                     let n = name.clone();
                     menu = menu.toggleable_entry(name, selected, IconPosition::Start, None, move |_, cx| {
                         let n = n.clone();
                         // Appearance type is `theme::Appearance` (theme.rs:83), taken from the
                         // chosen theme itself via `ThemeRegistry::get` (registry.rs:215).
                         let appearance = theme::ThemeRegistry::global(cx).get(&n).map(|t| t.appearance)
                             .unwrap_or(theme::Appearance::Dark);
                         settings::update_settings_file(<dyn Fs>::global(cx), cx, move |s, cx| {
                             theme_settings::set_theme(s, n.to_string(), appearance, *theme::SystemAppearance::global(cx));
                         });
                     });
                 }
                 menu
             }))
         })
     ```
     Sub-label = current theme name. Verify `SystemAppearance::global` path with `grep -rn "pub struct SystemAppearance" crates/theme*/src`; use the crate it is in.
  3. Base keymap row: same `PopoverMenu` + `Select`, entries from the existing `KEYMAPS` const (`customize.rs:72-89`), click writes `setting.base_keymap = Some(keymap.into())` exactly as `customize.rs:96-98`. Value label = the matching `KEYMAPS` label. Keep the const and its two tests unchanged.
  4. Import row: title "Import settings", sub "VS Code or Cursor", control `PopoverMenu` with trigger `ZButton::secondary("zenith-welcome-import", "Import").icon(IconName::Download)` and two entries "VS Code" / "Cursor" that `window.dispatch_action(Box::new(ImportVsCodeSettings { skip_prompt: false }), cx)` / `ImportCursorSettings { skip_prompt: false }` (same values as `basics_page.rs:509,514`; import the types from where `basics_page.rs:25` imports them). Decision: `ZButton` has no `Clickable`/`Toggleable`, so it cannot trigger a `PopoverMenu` (`popover_menu.rs:12-14`). Use two secondary buttons "VS Code" and "Cursor" side by side (each with the `Download` icon or none), no menu.
  5. Vim row: `ui::Switch::new("zenith-welcome-vim", state).color(SwitchColor::Custom(zenith_ui::tokens::rgb(zenith_ui::tokens::PRIMARY))).tab_index(..).on_click(..)` writing `setting.vim_mode = Some(on)` (as `basics_page.rs:418-420`). State from `vim_mode_setting::VimModeSetting::get_global(cx).0` (as `basics_page.rs:398`; add the crate dep `vim_mode_setting.workspace = true`, verify its name in root `Cargo.toml`).
  6. Trust row: title "Trust all projects", sub "Skips the trust prompt for every folder; projects can then run language servers, tasks and MCP servers" (owner text, 2026-12-03; one line from a window of about 1000 px, wraps below that, the row has `min_h`), switch writing `setting.session.get_or_insert_default().trust_all_worktrees = Some(on)` (as `basics_page.rs:461-463`), state from `project::project_settings::ProjectSettings::get_global(cx).session.trust_all_worktrees` (`basics_page.rs:436`). The board's "in ~/Sites" per-folder scope does not exist (Q3).
  7. Agents row: title "Agents", sub "Claude Agent, Codex"; control: if `AllAgentServersSettings` contains `"claude-acp"` → `zenith_ui::Badge::new("Claude found", zenith_ui::Tone::Ok)`, else `ZButton::secondary("zenith-welcome-agents", "Set up").on_click(|_, w, cx| w.dispatch_action(Box::new(zed_actions::agent::OpenSettings), cx))`. Delete `render_agents` (D4) but keep `PRIMARY_AGENTS` and its test only if still used; if unused, delete the const and the test `claude_and_codex_lead_the_agent_list` together and say so in the report (it pins a removed layout, not behaviour).
  8. `render_customize` returns `v_flex().max_w(px(560.))` with the six rows. In `view.rs` replace the footer buttons (`view.rs:274-290`) with `ZButton::ghost("customize-skip", "Skip")` and `ZButton::primary("customize-finish", "Finish setup").key_hint("↵")`, both dispatching `FinishSetup`; footer `h_flex().justify_end().gap(px(10.)).pt(px(12.))`, placed at the bottom of the page (`v_flex().size_full()` with a `div().flex_1()` spacer).
- Tests:
  - `customize_vim_switch_writes_setting`: render Customize, click the switch by dispatching its handler (call the same write fn you extract, `fn set_vim(on: bool, cx: &mut App)`), `run_until_parked`, `VimModeSetting::get_global(cx).0 == true`.
  - `customize_trust_switch_writes_setting`: same with `fn set_trust_all(on, cx)` → `ProjectSettings::get_global(cx).session.trust_all_worktrees == true`.
  - `every_page_renders` keeps passing.
- Commit: `feat(zenith_welcome): board 13 Customize rows`
- Done when: Customize shows six rows and Skip / Finish setup; changing theme in the dropdown switches the theme.

### Chunk 8.4 — Plugins rows, progress and failed state

- Goal: board Plugins rows; Installed badge, indeterminate bar, Install, failed + Retry.
- Files: EDIT `crates/zenith_welcome/src/plugins.rs`, `crates/zenith_welcome/src/view.rs`, `crates/zenith_ui/src/button.rs` (add `ZButton::aria_label`).
- Steps:
  0. `ZButton` has no `aria_label` (it uses its label as the accessible name, `button.rs:273`), so seven "Install" buttons would be indistinguishable to screen readers. Add `pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self` to `ZButton` in `zenith_ui`, applied to the rendered element in place of the label; add a test that the override is used.
  1. Add `Failed` to `PluginAction`. Change `plugin_action` to take `failed: bool`: `NotInstalled` + `failed` → `PluginAction::Failed`. Update the one caller and the existing test (add one assert: `plugin_action(&ExtensionStatus::NotInstalled, None, true) == PluginAction::Failed`).
  2. In `ZenithWelcome` add `pending_installs: HashSet<Arc<str>>` and `failed_installs: HashSet<Arc<str>>`. No subscription is needed (`ExtensionInstalled` fires before the operation clears its status). In the existing `cx.observe(&store, ..)` closure (`view.rs:95-97`) call `reconcile_installs`: for each id in `pending_installs`, status `Installed` ⇒ drop it from `pending_installs`; status `NotInstalled` ⇒ move it to `failed_installs`; status `Installing` ⇒ keep. Install and Retry buttons call a new `fn install(&mut self, id: Arc<str>, cx)` that inserts into `pending_installs`, removes from `failed_installs` and calls `store.install_latest_extension(id, cx)` (`extension_host.rs:975`). Because the buttons now need `self`, `render_plugins` takes `&ZenithWelcome` state via parameters `(updates, &pending, &failed, cx)` and returns closures built with `cx.listener` in `view.rs`; keep `plugin_action` pure.
  3. Row layout: `h_flex().gap(px(12.)).py(px(10.)).border_b_1().border_color(c.border)`, tile `div().size(px(32.)).rounded(T::R_RAIL).bg(T::rgb(T::BG_FIELD))` with `Icon::new(IconName::Blocks).color(Color::Muted)`, text column (name `FS_BASE` semibold; description `FS_SMALL` muted, or "Install failed" in `s.error` when `Failed`; "Installing…" when `Busy`), right control:
     - `Installed` → `Badge::new("Installed", Tone::Ok)`
     - `Busy(label)` → `div().w(px(96.)).child(Progress::indeterminate(("plugin-progress", ix), label))`
     - `Install` → `ZButton::secondary(("plugin-action", ix), "Install").icon(IconName::Download)`, `.aria_label(format!("Install {name}"))` (uses the new `ZButton::aria_label`, step 0)
     - `Failed` → `ZButton::secondary(("plugin-action", ix), "Retry").icon(IconName::RotateCw)` (verify name in icons.rs; else `IconName::ArrowCircle`)
     - `Update(v)` → `ZButton::secondary(.., "Update")` as today.
     Keep the row click that opens the Extensions page (`plugins.rs:73-79`). Title "Plugins" (`FS_DISPLAY` semibold) above the list like Projects.
- Tests: `plugin_action_follows_store_status` gains the Failed assert; new gpui test `failed_install_is_reported`: insert `"twig"` into `pending_installs`, call `fn reconcile_installs(&mut self, store: &ExtensionStore)`; with no store entry the status is `NotInstalled` → `failed_installs.contains("twig")`, and a second case with status `Installed` → dropped from `pending_installs`, not in `failed_installs`.
- Commit: `feat(zenith_welcome): board 13 Plugins rows with progress and retry`
- Done when: clicking Install with the network off shows "Install failed" and Retry.

### Chunk 8.5 — Shortcuts (Q2 answered 2026-12-02)

- Files: EDIT `assets/keymaps/zenith.json`.
- Add, at the end of the array (anchor: the last `}` before the closing `]`):
  ```json
  {
    // Welcome screen pages and search (board 13).
    "context": "ZenithWelcome",
    "bindings": {
      "cmd-1": "zenith_welcome::ShowProjects",
      "cmd-2": "zenith_welcome::ShowCustomize",
      "cmd-3": "zenith_welcome::ShowPlugins",
      "cmd-4": "zenith_welcome::ShowLearn",
      "cmd-f": "zenith_welcome::FocusProjectSearch",
      "cmd-n": "zenith_welcome::NewProject"
    }
  },
  {
    "context": "ZenithWelcome > Picker > Editor",
    "bindings": {
      "shift-backspace": "zenith_welcome::RemoveRecentProject"
    }
  }
  ```
  Q2 answer: ⌘1 to ⌘4, ⌘F and ⌘N, bound only in the `ZenithWelcome` context; no key for Clone. They shadow JetBrains ⌘1/⌘N only while the welcome tab has focus. ⌘O is not touched (Go to Class in this keymap).
- Test: in `zenith_welcome.rs` tests bind the keys with `cx.bind_keys` (there is no `zenith.json` loader in the `zenith_menus` tests) in the test (pattern UI-01 §5 test init), `simulate_keystrokes("cmd-3")`, and assert the page becomes Plugins (`ShowPlugins`).
- Gate adds: launch the app once (an unknown action name in `zenith.json` panics at startup, `crates/zed/src/zed.rs:2393-2401`).
- Commit: `feat(zenith_welcome): welcome screen shortcuts`

## 6. Upstream hooks

None. Files touched: `crates/zenith_welcome/**`, `crates/zenith_ui/src/avatar.rs`, `crates/zenith_title_bar/{Cargo.toml,src/switcher_rows.rs}`, `assets/keymaps/zenith.json` (all fork files). Total 0/5.

## 7. Visual acceptance

Owner, app on Zenith Dark, no project open (File > Close Window until the welcome shows, or a fresh profile), next to `13-welcome.png`:
1. Nav 232 px; logo + "Zenith" (no version line, Q9); four items 34 px with icons and ⌘1..⌘4 keycaps (keycaps only after 8.5); selected item blue fill with a 3 px accent bar on the left; Settings at the bottom opens Settings.
2. Title "Recent projects" 20 px; New Project solid blue at the right, then Open, Clone from VCS; all 32 px.
3. Search field 28 px, grey fill, blue border when focused.
4. Rows 56 px: coloured avatar with two initials, name 14 px bold, mono path, badge (Laravel green, WordPress blue, Next.js/Node grey), branch with icon, "2 hours ago" style time.
5. Hover a row: lighter fill and × visible; selected row blue; click × removes the row; ⇧⌫ removes the selected row.
6. A Next.js project shows "Next.js".
7. Fresh profile: folder icon, "No recent projects yet", three stacked buttons.
8. Customize: six rows, 44 px, thin separators; theme dropdown lists themes and switches; Vim switch toggles; Skip and Finish setup at the bottom right.
9. Plugins: tiles, "Installed" green badge, indeterminate bar while installing, Retry after a failure (Wi-Fi off).
10. Keyboard walk: Tab from the nav goes Projects → Customize → Plugins → Learn → Settings → header buttons → search; each shows the 2 px accent ring; ↑↓ move rows; Enter opens; ⌘3 shows Plugins (after 8.5).

## 8. Risks and pitfalls

- R1. `render_match` must return a row with a unique `id` per `ix`, or hover state leaks between rows. Use `("zenith-welcome-project", ix)`.
- R2. The × button sits inside the picker's clickable row: without `cx.stop_propagation()` a click also opens the project.
- R3. `remove` runs DB I/O: keep it inside `cx.spawn_in` (never `block_on`); `delete_recent_workspace_group` deletes every workspace of that project group, same as upstream.
- R4. Startup panic if `zenith.json` names an action that is not registered: chunk 8.5 only after 8.1 is merged; launch the app once.
- R5. `KeyCaps::for_action` shows nothing until 8.5 binds the keys; that is expected, not a bug.
- R6. Removed: the dropdown passes the chosen theme's own `theme::Appearance` (`ThemeRegistry::get`), so no wrong-slot write.
- R7. Keep `detect` in `zenith_welcome` (`zenith_core` is not built and will not be, owner 2026-12-05).
- R8. Weak models tend to put the new actions in a second `actions!` block: keep one block in `view.rs`.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer (gpui-ui-engineer) on Zenith, a Zed fork. Repo: /Users/srafiz/GithubProjects/zenith.
Branch ui/08-welcome (off develop).
Follow ONLY project-docs/plan/ui/UI-08-welcome.md.
Do chunk 8.1 now; repeat this prompt for 8.2a, 8.2b, 8.3, 8.4 (and 8.5 only when the owner has answered Q2), one chunk per session.
Fork rules:
- Code only in crates/zenith_welcome, assets/keymaps/zenith.json, and (chunks 8.2a and 8.4) crates/zenith_ui (avatar.rs, ZButton::aria_label) + the re-export in crates/zenith_title_bar/src/switcher_rows.rs.
- No upstream file edits (crates/ui, picker, workspace, onboarding, default keymaps).
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Never delete, skip or weaken a test; a test whose wording the plan changes gets the plan's literal values. Never push.
- If an API in the plan does not compile or a verify-grep in the plan finds nothing, stop and report the exact error; do not guess another API.
Gates (run unpiped, report each exit code):
export CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=/Users/srafiz/GithubProjects/zenith/target   (DEVELOPER_DIR unset on the home Mac)
df -h ~   (stop if < 30 GiB free)
cargo check -p zenith ; cargo nextest run -p zenith_welcome ; cargo clippy -p zenith_welcome --tests -- -D warnings
Commit with the chunk's exact message (git commit --only <paths>), then run `cargo check -p zenith` again after each commit.
Report: first line DONE|PARTIAL|BLOCKED; files changed; each gate command with exit code; tests added;
screenshots the owner must take (the §7 items this chunk covers).
```

## 10. Open questions for the owner

1. **Separate welcome window** (board draws "Welcome to Zenith" as its own window). Recommendation: keep the center item (0 upstream lines); revisit after 0.1.
2. **Shortcuts** (board assumptions): ⌘1..⌘4 for pages, ⌘N New Project, ⌘F search, ⇧⌘O Clone. ⇧⌘O is Go to File in the JetBrains keymap (`assets/keymaps/macos/jetbrains.json:85`), the fork default. Recommendation: approve ⌘1..⌘4, ⌘N, ⌘F inside the welcome only; no key for Clone.
3. **"Trust all projects in ~/Sites"** is per folder on the board; upstream has only all-or-nothing `session.trust_all_worktrees`. Recommendation: ship the global switch labelled "Trust all projects"; a per-folder list belongs to UI-09 Q.
4. **Remove key**: board says ⌫, which would delete query text. Recommendation: ⇧⌫ (upstream's key for the same action).
5. **Default keymap label**: board shows "Zenith (default)"; code labels JetBrains as default and calls upstream's own keymap "Zenith" (`customize.rs:72-78`). Recommendation: keep the code (JetBrains is the real default); the board wording is a sample.
6. **Plugin list**: board shows PHP, Laravel Blade, WordPress Hooks LS, Twig, Tailwind CSS; code mirrors zed-kit (`plugins.rs:12-20`). Recommendation: keep the zed-kit list; add WordPress Hooks LS when plan 19 ships it as an extension.
7. **Install percent**: not available from the extension store. Recommendation: indeterminate bar (D6).
8. **Avatar colours**: board uses `--av-1..3` + `--badge-bg`; the title bar already uses an 8-colour contrast-checked palette and "first + last word" initials (`easy-demo-importer` → "EI", board shows "ED"). Recommendation: keep the existing rule so a project looks the same everywhere (D9).
9. **Version line** under the brand: `AppVersion::global` is Zed's 1.32.0, not Zenith's. Recommendation: hide it; show it only after UI-13 chunk 13.4 adds `ZENITH_VERSION`.

## 11. Review 2026-12-02

Lead-engineer review of this plan against current source. Applied above:

1. Version line dropped, no `release_channel` dependency; shown only after UI-13 chunk 13.4 adds `ZENITH_VERSION` (new Q9, recommendation: hide).
2. Brand uses `zenith_ui::LogoMark::new(28.)` (`crates/zenith_ui/src/logo.rs:14`), not a bare `Vector`.
3. Nav focus ring: `focus_ring` sets its own padding and margin (`focus.rs:44-60`), so id, tab_index and focus_ring sit on an outer element with the 34 px row inside.
4. Theme dropdown: type is `theme::Appearance` (`theme.rs:83`); the chosen theme's own appearance comes from `ThemeRegistry::get` (`registry.rs:215`). Risk R6 removed.
5. Import: `ZButton` has no `Clickable`/`Toggleable`, so no `PopoverMenu`; two buttons "VS Code" and "Cursor" (decision).
6. Install button: `ZButton` has no `aria_label` (label used, `button.rs:273`); chunk 8.4 adds `ZButton::aria_label` to `zenith_ui`.
7. `palette_color` not needed (`switcher_rows.rs:189` is in the test module); fallback uses `badge_color`.
8. Avatar input is the per-root names as `project_switcher.rs:452-460` does.
9. Remove test cannot seed the DB (`save_workspace` is `pub(crate)`, `persistence.rs:1560`): the delegate drops the row's group at once, DB delete and history update run in `spawn_in`, no reload; the test asserts exactly one row remains.
10. Failed installs: no subscription; `reconcile_installs` in the existing observe (Installed ⇒ drop from pending; NotInstalled ⇒ failed).
11. `relative_time` special-cases 1 minute; its test is at `projects.rs:250`; hover-only × uses `.when(!selected, visible_on_hover(..))`; `zenith_ui::init` not needed in `init_test`.
12. Dependencies: `ui_input` (8.1); `theme` and `theme_settings` moved to deps and `vim_mode_setting` added (8.3).
13. Gate and env paths are for the home Mac: `DEVELOPER_DIR` unset, `CARGO_TARGET_DIR=/Users/srafiz/GithubProjects/zenith/target`, plan path `project-docs/plan/ui/UI-08-welcome.md`.
14. 8.5 keymap test reuses the `zenith.json` loader at `crates/zenith_welcome/src/open_choice/tests.rs:290-305`.

Six chunks, all T1, 0 upstream lines:

| Chunk | Scope |
|---|---|
| 8.1 | nav, header, search, page actions |
| 8.2a | badge to `zenith_ui::avatar`, Next.js detection, wording |
| 8.2b | rows, remove, empty state |
| 8.3 | customize rows |
| 8.4 | plugin rows, failed, Retry, `ZButton::aria_label` |
| 8.5 | shortcuts (after Q2) |

Owner recommendations: Q1 no separate window; Q2 ⌘1 to ⌘4, ⌘F, ⌘N only in the `ZenithWelcome` context; Q3 one global "Trust all projects" switch; Q4 remove key ⇧⌫; Q5 keep "JetBrains (default)"; Q6 keep the zed-kit plugin list; Q8 title-bar avatar rule (one-word names give one letter); Q9 hide the version line.

Open risks:
- `zenith.json` loads when the welcome feature is off; an unregistered action panics at startup. Launch the app once in 8.5.
- `EmptyState` may lay its actions in a row. Wrap them in one `v_flex`.
- `IconButton::aria_label` is unchecked. Use `.tooltip` if it is absent.

## 12. Chunk 8.1 status (2026-12-02)

Built on `ui/08-welcome` in two review rounds (code-reviewer + accessibility, Opus). Tab/Shift-Tab, arrow keys in the nav, Enter on nav items and Learn entries are keyboard-driven and tested against the real keymaps. Carried forward:
- 8.3: the agent install tiles on Customize (`AgentSetupButton`, upstream `basics_page.rs:574`) are not tab stops and have no role; wrap each in an id'd div with `tab_index`, `Role::Button`, `aria_label("Install <name>")`, `focus_ring`, `menu::Confirm`.
- 8.4: Plugins rows' own click (open the extension) has no keyboard route; wrap as for Learn, rows take two tab indexes each (row 6 + 2*ix, button 7 + 2*ix, Browse 6 + 2*RECOMMENDED.len()).
- 8.2b: `RemoveRecentProject` is declared, exported and handled on the root in `view.rs`; only its `⇧⌫` key binding is left for 8.5.
- Open: `zenith_ui::move_focus` fails `tab_leaves_the_search_field` here (cause not isolated; likely its root handle is not a tab stop). The welcome view keeps its own wrap code. The same helper is used by `DialogFrame` and the deploy dialog; check it in a real window.
- Open: Learn entries with an in-app target could take `Role::Button` instead of `Role::Link`; Up/Down on the Learn list; a Space keystroke assertion in `learn_entry_opens_from_the_keyboard`.


## 13. Chunk 8.2a / 8.2b status (2026-12-02)

Code wins over the plan text in these places:
- 8.2a step 2: `switcher_rows.rs` re-exports `badge_for` only, not `badge_color` / `initials` (nothing in the title bar uses them there). `welcome_badge_matches_title_bar` now checks the welcome's own row helper `projects::project_badge` against `badge_for` (one root, two roots, the "?" fallback), not just `badge_for`.
- Footer text: "(artisan, wp-content, next.config.js). ↑ ↓ choose, ↵ open." The board's "⌫ remove from list" is left out: the ⇧⌫ binding lands in chunk 8.5 (Q4), and a hint for a key that does nothing is wrong. Add "⇧⌫ remove from list" in 8.5.
- 8.2b step 5: removal is `projects::remove_project(picker, ix, ..)`, a function on the picker, not `ProjectsDelegate::remove`. The picker is a `Picker::list`, whose `ListState` must be reset when a row goes, and only `Picker::refresh` does that. The delegate half is `take_group` (drops the whole project group by `project_group_key`, as upstream's DB delete groups).
- 8.2b step 7: the empty state keeps the "Recent projects" title (the board's third mini window shows it); no header buttons, no footer. The three actions are one stacked `v_flex` (220 px) passed as a single `EmptyState::action`, because `EmptyState` lays its actions in a row. `ZButton` content is left-aligned: centring would need a `zenith_ui` change.
- With no recent project the search field is not drawn, so keys go to the welcome root (`focus_projects`); the two tests that focus the search (`focus_search_focuses_picker`, `tab_leaves_the_search_field`) now seed one project first, with the same assertions.
- T1 review fix: project rows have a fixed 84 px right-aligned time cell and a 24 px centred, `flex_none` × cell, so badge, branch, time and × columns line up row to row (the × was 16 px and the button overflowed it). `project_row_time_and_remove_cells_have_fixed_widths` measures both cells and the button with `debug_bounds` (selectors `zenith-welcome-time-{ix}`, `zenith-welcome-remove-{ix}`, `zenith-welcome-remove-button-{ix}`); it fails with the fixed widths removed (time cell 51 px, not 84).
- The view observes the picker (`cx.observe_in`) so the page swaps between list and empty state, and moves focus off a search field that is no longer drawn.
- Unproven in the test harness: the focus hand-off to the root when the search field is not drawn (`focus_projects`, the observer in `ZenithWelcome::new`). Removing it does not fail any test (gpui keeps keys reachable in tests). Owner check in the app: on the empty state press Tab, and remove the last project with the mouse; Tab and the page shortcuts must still work.

## 14. Chunk 8.3 status (2026-12-02)

Code wins over the plan text in these places:
- `Select` fixes its own `tab_index(0)` (`zenith_ui/src/field.rs`), which sorts before the nav (1 to 5). Each dropdown sits in a `div().tab_group().tab_index(n).tab_stop(false)` (theme 6, keymap 7) so it keeps its place in the page order; the import buttons are 8 and 9, Vim 10, Trust 11, Agents 12, Skip and Finish 100 and 101. `customize_dropdowns_come_after_the_nav_in_tab_order` fails without the group. Cleaner fix, outside this chunk: a `Select::tab_index`.
- The Customize page has the board's "Customize" title (`FS_DISPLAY`, semibold) above the rows; the plan step 8 does not list it, the board's mini window 1 shows it.
- `PRIMARY_AGENTS` and its test stay: the Agents row reads `FEATURED_AGENT_IDS[..PRIMARY_AGENTS][0]` for "Claude found", so the test still pins a real dependency (no test deleted).
- Theme row sub-label is the current theme name, as the board; the appearance slot comes from the chosen theme (`ThemeRegistry::get`), system appearance is `SystemAppearance::global(cx).0` (it returns the value, not a reference as the plan snippet had).
- The write functions are `pub(crate) fn set_theme / set_base_keymap / set_vim / set_trust_all(.., cx: &App)` in `customize.rs`; `customize_switches_are_wired_to_settings` clicks the real switches (`debug_selector` `zenith-welcome-vim`, `zenith-welcome-trust`).
- The agent install tiles from the 8.1 carry-forward are gone (D4), so that item is moot.
- The popup menus cannot be keyboard-driven in the test harness (PopoverMenu focuses the menu on a platform frame), so the dropdown choice is tested through the write functions, not by clicking menu entries. Owner check in the app: open the theme dropdown, pick a theme, the whole UI switches.
- `Cargo.lock` gains one line (`vim_mode_setting` under `zenith_welcome`), unavoidable for the new dependency.

## 15. Chunk 8.4 status (2026-12-03)

Code wins over the plan text in these places:
- `ZButton::aria_label` follows `ZCheckbox`: a private `accessible_name()` (override, else the label) feeds the rendered element; `aria_label_overrides_the_visible_label` pins it.
- `reconcile_installs(&mut self, store: &ExtensionStore)` is a thin wrapper over `reconcile_installs_with(status: impl Fn(&str) -> ExtensionStatus)`. An `ExtensionStore` cannot be built in the welcome tests (it needs the HTTP client, the builder and the extension dir), so `failed_install_is_reported` drives the closure form with `NotInstalled`, `Installing` and `Installed`.
- `render_plugins(updates, failed, cx: &mut Context<ZenithWelcome>)`: no `pending` parameter, the row state comes from the store status and `failed`; the buttons use `cx.listener` directly. Install, Retry and Update call `cx.stop_propagation()` so the row's own click (open the Extensions page) does not also fire.
- `install` returns early without a store. It reconciles right after `install_latest_extension`, because that call returns without a status change (no event) when the download URL cannot be built; that case shows Retry at once instead of staying Install forever.
- Keyboard (8.1 carry-forward): each row is a tab stop (`6 + 2 * ix`, `Role::Link`, Enter opens the extension), its button is `7 + 2 * ix`, Browse is `6 + 2 * RECOMMENDED.len()`.
- Failed text is "Install failed" in `Color::Error` as in the spec (the board adds the reason, which the extension store does not give us). Retry's `aria_label` is "Retry installing <name>".
- The page has the board's "Plugins" title (`FS_DISPLAY`, semibold); the old "Recommended for PHP and web projects" line is gone, as are the `ListItem` rows.
- New selectors `zenith-welcome-plugin-{installed|progress|install|retry|update}-{ix}` on the control; `plugin_rows_show_install_and_retry` uses them. The Busy/progress and Installed rows are not drawn in a test (no `ExtensionStore` there): owner check in the app.
- Owner check (Wi-Fi off): click Install on a plugin, the row shows the bar, then "Install failed" and Retry; Retry installs once Wi-Fi is back.

## 16. Chunk 8.5 status (2026-12-03)

Code wins over the plan text in these places:
- `assets/keymaps/zenith.json` gets the two blocks from the spec (comments in the file's own style, trailing commas). The action namespace is `zenith_welcome` (checked against `actions!(zenith_welcome, ..)` in `view.rs`).
- The tests load the real `default-macos.json` + `zenith.json` through the existing `bind_real_keymaps` (not `cx.bind_keys` with hand-written keys): a hand-bound key would pass with the keymap file untouched. Each of the four key tests fails with its binding removed from the file.
- `zenith_keymap_welcome_actions_resolve` parses `zenith.json` (`KeymapFile::parse`, JSONC) and runs `cx.build_action` on every binding whose context mentions `ZenithWelcome`, and pins the seven expected bindings. It cannot assert the whole file loads: other fork crates' actions (`zenith_search::..`, `zenith_http::..`) are not registered in this crate's tests. The whole-file check is the dev-build launch.
- Footer is back to "(artisan, wp-content, next.config.js). ↑ ↓ choose, ↵ open, ⇧⌫ remove from list." (see §13). The New Project header button shows the ⌘N hint (`ZButton::key_hint`). Nav keycaps ⌘1..⌘4 do NOT appear by themselves: corrected 2026-12-03, see the next bullet.
- Keycaps need `KeyCaps::for_action_in` (2026-12-03 fix). `KeyCaps::for_action` reads the window's context stack, which is empty while a view renders, so it finds only context-less bindings; the ⌘1..⌘4/⌘F bindings live under `ZenithWelcome` and it returned `None` (no nav keycaps were drawn). `for_action_in(action, &focus_handle, window)` takes the context from a focus handle inside the welcome view: the nav items use their own handle, the search field uses the editor's. The ⌘F keycap sits at the right edge of the search field (board 13); tests `nav_items_show_their_cmd_number_keycaps` and `search_field_shows_the_cmd_f_keycap` fail without it. The line in R5 (`for_action` shows nothing until 8.5) is superseded by this.
- Footer hint is pinned to the page bottom (`mt_auto`, gap 8, icon 14, board 13). The remote project's "{host} · time" label is one line, truncated with an ellipsis, in its fixed 84 px cell.
- The search field needs no ⌘1..4, ⌘F or ⌘N of its own: it is under `ZenithWelcome`, so the first block covers it (review of 7e14ace7f1). The second block holds only ⇧⌫; with text in the query the handler sends `editor::Backspace` instead of removing a project (test `shift_backspace_with_a_query_edits_the_query`).
