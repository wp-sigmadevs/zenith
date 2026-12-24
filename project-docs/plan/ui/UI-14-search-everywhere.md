# UI-14 — Search Everywhere (delta vs built)

| | |
|---|---|
| Boards | orig `claude-design/SearchEverywhere.dc.html` (main popup + "Filtered" card); v3 `g10-editor-run/57-navigation.html` cards "Search Everywhere" (top), "Hooks tab", "Recent (empty query)", "No results", "Loading and error" |
| Feature plan | project-docs/plan/34-claude-design.md step 4 (4a-4f ✅, 4e Hooks ⬜), plan 19 (WordPress hooks) |
| Depends on | UI-00 (chunk 0.1 `zenith_ui::tokens`, chunk 0.2 Zenith Dark keys), UI-01 (chunks 1.1 `KeyCaps`, 1.3 `Pill`/`Spinner`/`Skeleton`, 1.6 `EmptyState`, `ZBanner`). UI-19 shares the popup frame changes of chunk 14.1. |
| Tier | T1 (fork UI). Chunk 14.4 reads files from the index of a project: T1, no new parsing. |
| Size | M, 4 chunks, about 10 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_search` (existing), `zenith_wordpress` (existing, +1 pub fn), `zenith` umbrella (+wiring), `zenith_ui` (consumer only) |

Verified against `/Users/radiustheme/GithubRepos/zenith` @ `1aa79cedb4` (re-checked 2026-12-09). `c.` = `cx.theme().colors()`, `s.` = `cx.theme().status()`, `T::` = `zenith_ui::tokens::` (UI-00-01-NAMES.md).

## 1. Target (what the board shows)

Popup over a dimmed window, centred, top 80 px below the window top (orig) / under the title bar (57).

- **Card.** Width 640 (`T::W_MODAL`), radius 12 (`T::R_MODAL`), bg `--bg-window` (`c.background`), 1 px ring `--border` (`c.border_variant`), board shadow `0 30px 80px`, built with the one shadow `T::shadow_popup()`. Window behind dimmed (orig rgba(0,0,0,.45); v3 `--scrim`).
- **Tab row.** Padding 10 12 6, gap 2. Tabs `All · Classes · Files · Symbols · Hooks · Actions`: 24 px high (`T::H_BTN`), padding 0 10, radius 6 (`T::R_CTL`), 12 px text (`T::FS_SMALL` is 12 px, `tokens.rs:246`). Selected: bg `--sel` (`c.element_selected`), text `--text`. Others: text `--text-2` (`c.text_muted`). Right end: orig = 24 px funnel icon button "Filter results"; v3 57 = checkbox "Include non-project items" (see §10 Q2).
- **Search row.** 44 px, padding 0 14, gap 10, 1 px lines top and bottom `--border` (`c.border_variant`), 6 px gap below. 16 px magnifier `--text-3`; text 14 px; placeholder "Classes, files, symbols, WordPress hooks, actions". Right end: `esc` keycap 18 px (orig, empty query) or a × clear button (57, query typed).
- **Rows.** 30 px (orig) high, margin 0 6, radius 6, padding 0 12, gap 10. Kind badge 16 px round (C class `#649fc4`, m method `#4fb3be`, H hook) or file icon; name 13 px semibold `--text`; detail 12.5 px `--text-3` (namespace, folder, `file:line`, "filter · 1 listener", shortcut `⌥⇧H`); right end: group kind in caps 10.5 px `--text-3`, letter-spaced, on the first row of a group only ("CLASS", "FILE", "SYMBOL", "HOOK", "ACTION"). Hook names in the mono font 12.5 px. Selected row bg `--sel`.
- **Group headers (57 only).** Caps row "CLASSES … 3 of 3", "SYMBOLS … 2 of 6, press ⇥ for all", "HOOKS … 2 of 2". Matched characters in `--accent-text` (`c.text_accent`) bold.
- **Footer (57).** Key hints: `⇥ Next tab` `↑↓ Navigate` `↵ Open` `⌥↵ Open in split` `⌘↵ Open in new tab`. Hooks tab: `⇥ Next tab` `↵ Open declaration` `⌥F7 Usages`.
- **Hooks tab (57).** Rows: `H` badge, mono name with match in accent, kind pill `filter` (warn tint) / `action` (info tint), path muted, "3 callbacks" right. Below, a SYMBOLS group with `CartTotals::calculate()`.
- **Recent (empty query, 57).** Caps header "RECENT FILES" + "⌘E for all" right; file rows; hint line "Type to search classes, files, symbols, WordPress hooks and actions."
- **No results (57).** Empty state: magnifier, "Nothing found for "cartservise"", "Check the spelling, turn on Include non-project items, or search the file contents.", buttons "Include non-project items" (secondary) and "Find in Files ⇧⌘F" (primary with keycaps).
- **Loading and error (57).** Warn banner with spinner "Indexing 38%, results may be incomplete." + "11,402 files" right; skeleton rows; "INDEX ERROR" caps + error banner "Could not read the index for vendor/." + "Rebuild" link.
- **Filtered (orig).** Query "hook" narrows All to the two hook rows.

Decoration only: the scene switcher at the board top, the numbers, the fake caret.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Modal, tabs All/Classes/Files/Symbols/Actions, sources | BUILT | `crates/zenith_search/src/zenith_search.rs:217` (`Tab`), `:1553` (`update_matches`), `:1379` (`merge_all_tab`) | none |
| Tab keys, Go to … keys, Switcher | BUILT | `zenith_search.rs:130-188`; `assets/keymaps/zenith.json:7-18,214-225` | none |
| Popup frame (drag, resize, session size) | BUILT | `crates/zenith_search/src/popup.rs:287` `Frame::render`: `R_MODAL`, `border_variant`, `shadow_popup` (`:366-369`); default width 640 px, test `test_search_card_default_width_is_640` (`:382`); commit `61c44721d8` | none |
| Band colours | BUILT | `crates/zenith_search/src/style.rs:8,13` theme fns `popup_band`, `popup_surface` replace the hex constants (`61c44721d8`) | none |
| Dimmed window | MISSING | `zenith_search.rs:399` `impl ModalView for SearchEverywhere {}` (default `fade_out_background` false, `crates/workspace/src/modal_layer.rs:58`) | Board dims. §10 Q1. |
| Tab row look | PARTIAL | `zenith_search.rs:537` (`render`): `Button` + `ButtonStyle::Tinted(TintColor::Accent)`, `LabelSize::Small` | Board: `--sel` fill, radius 6, 24 px, no tint. Hooks tab hidden (`.filter(is_ready)` `:552`). No `Role::Tab`. |
| Filter funnel on All | BUILT | `zenith_search.rs:683` (`render_filter_menu`) | Hooks group missing from its menu. |
| Search row | PARTIAL | upstream picker row `crates/picker/src/render.rs:107-128` (`h_9` = 36 px, Zenith magnifier + `esc` at `:462-488`) | 44 px, px 14, lines top+bottom, × clear when typed. Delegate can override with `PickerDelegate::render_editor` (`crates/picker/src/picker.rs:361`). |
| Row look | PARTIAL | `zenith_search.rs:1764` `render_match` → `ui::ListItem` Sparse | Row height comes from `py_1` padding, not 30 px; name weight MEDIUM not SEMIBOLD; matched chars not accent; kind label `LabelSize::XSmall` ok. |
| Kind badges | PARTIAL | `zenith_search.rs:1957` `symbol_badge` (16 px round, 25 % tint of `text_accent`/`success`/`warning`) | Board: solid fill, dark letter. Keep tints (§3 D5). |
| Group headers with "N of M" | MISSING | rows only carry the kind label (`:1704-1710`) | New header rows. |
| Footer key hints | PARTIAL | `zenith_search.rs:1718` (`render_footer`) shows path + "Open In Right Split ⇧↵" for files only | Board: hint strip for every tab. |
| Hooks tab and HOOK rows | MISSING | `Tab::is_ready` `:266` returns false for Hooks; `update_matches` returns nothing `:1483-1486` | Index exists: `zenith_wordpress::WordPressIndex` `crates/zenith_wordpress/src/zenith_wordpress.rs:249`, `hook_summaries` `:377`, `find_definitions` `:403`, `find_listeners` `:410`; held by `WpHooksPanel.index` `wp_hooks_panel.rs:65` (pub(crate)). |
| Recent on empty query | BUILT (rows) / PARTIAL (header, hint) | `search_files` `:1151-1171` returns recent files | No "RECENT FILES" header, no hint line. |
| No results empty state | PARTIAL | picker default "No matches" (`crates/picker/src/render.rs:261-272`) | Board empty state with two buttons. |
| Indexing banner | MISSING | `LocalWorktree::scan_complete` `crates/worktree/src/worktree.rs:1642` (future), `Worktree::as_local` `:792` | No percent exists: banner says "Indexing…" without a number (§3 D7). |
| Index error + Rebuild | OUT | no Zenith index exists for files; language-server index errors belong to UI-30 | §10 Q4. |
| Include non-project items | PARTIAL | files: `FileFinderSettings.include_ignored` `:1149,1186`; symbols: in-project first `:978-1008` | No per-popup toggle. |

## 3. Decisions

- **D1. Restyle in place; keep the PhpStorm behaviours already built.** All sources, keys, drag/resize, Switcher stay. Rejected: a new popup crate (would duplicate 5 501 lines).
- **D2. One shared frame style.** `Frame::render` (`popup.rs:287`) styles Search Everywhere, Recent Files, Find in Files and Usages. Change its card style once (chunk 14.1): UI-15, UI-16 and UI-19 inherit it.
- **D3. `zenith_search` depends on `zenith_ui`.** Needed for tokens and kit. Same chunk deletes UI-01's test stub `mod zenith_ui { gpui::actions!(zenith_ui, [FocusNextControl, FocusPreviousControl]); }` in the `zenith_search` test module (UI-01 R7: two definitions collide).
- **D4. Variable-height list for group headers.** Switch `Picker::uniform_list` (`zenith_search.rs:505`) to `Picker::list` (`crates/picker/src/picker.rs:576`, used by `tab_switcher.rs:189`) and add `SearchMatch::Header`, made unselectable by `PickerDelegate::can_select` (`picker.rs:202`; the picker skips it on arrows, `picker.rs:823,865,888`). Rejected: keep uniform list and draw headers as 30 px rows (does not match 24 px caps headers). Headers show on All only; other tabs keep the plain list.
- **D5. Badge colours stay theme tints.** Board solid `#649fc4`/`#4fb3be` have no token; the built 25 % tint + coloured letter reads the same and follows the theme. Rejected: new hex constants.
- **D6. Hooks come from the WordPress index through the umbrella crate.** `zenith_search` gets a hook-source global (fn pointer); `zenith_wordpress` gets one pub fn returning its index; `crates/zenith/src/zenith.rs` wires the two under `#[cfg(all(feature = "search", feature = "wordpress"))]`. No feature crate depends on another (plan 02). The hook list is built on a background thread (the index can hold up to `MAX_INDEXED_HOOKS` 500 000, `zenith_wordpress.rs:530`). No WordPress folder ⇒ no `WpHooksPanel` ⇒ source returns `None` ⇒ Hooks tab disabled with tooltip "No WordPress code in this project".
- **D7. Indexing banner without a percent.** Worktrees only expose "scan done" (`scan_complete`). Banner text: "Indexing files, results may be incomplete." Shown while any visible local worktree is scanning. Rejected: inventing a percent.
- **D8. Footer hints from the keymap.** Each hint is `KeyCaps::for_action_in(&action, &focus, window)` (`crates/zenith_ui/src/keycaps.rs:130`; plain `for_action` sees only bindings without a context, `:122`) for `zenith_search::NextTab`, `menu::SelectNext`, `menu::Confirm`, `menu::SecondaryConfirm`. The board's `⌥↵`/`⌘↵` are placeholders (57 NOTES); the real binding wins. "Open in new tab" is not drawn: there is no such action today.
- **D9. Include non-project items = one popup flag.** `SearchDelegate.include_non_project: bool` (default false). On: files use `include_ignored = true`; symbols keep out-of-project ones instead of only sorting them last. Lives for the popup's life. Rejected: writing `file_finder.include_ignored` (would change the file finder too).

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Card | `Frame::render` `popup.rs:345-365`: replace `.elevation_3(cx)` | bg `c.background`, `border_1()` `c.border_variant`, `.rounded(T::R_MODAL)`, `.shadow(T::shadow_popup())` | width `T::W_MODAL` 640 (Search kind default) |
| Dim | `ModalView::fade_out_background` → true | upstream layer colour | n/a |
| Tab | `div().id(..).role(Role::Tab).aria_selected(on)` (`gpui/src/elements/div.rs:1357,1441`) + `Label` | on: bg `c.element_selected`, text `c.text`; off: `c.text_muted`; hover `c.element_hover`; focus `focus_ring_inset(cx)` | h `T::H_BTN` 24, px 10, `T::R_CTL`, `LabelSize::Custom(T::FS_SMALL)` |
| Tab row | `h_flex().role(Role::TabList)` | none | pt 10 px, px 12, pb 6, gap 2 |
| Search row | `PickerDelegate::render_editor` → `Div` | lines `c.border_variant`; icon `c.text_placeholder` | h 44, px 14, gap 10, mb 6; text 14 px (upstream editor font, unchanged) |
| esc / clear | `KeyCap::new("esc")` when empty; `IconButton::new(.., IconName::Close)` when typed | kit | 18 px / 24 px |
| Row | `h_flex().h(px(30.)).mx(px(6.)).px(px(12.)).gap(px(10.)).rounded(T::R_CTL)` returned as `AnyElement` | selected `c.ghost_element_selected`; hover `c.ghost_element_hover` (what `ListItem` paints, `list_item.rs:323`) | 30 |
| Name | `HighlightedLabel::new(name, positions).weight(FontWeight::SEMIBOLD)` (match colour is `c.text_accent` built in) | `c.text`, match `c.text_accent` | `T::FS_BASE` 13 |
| Detail | `Label` `.color(Color::Muted)` | `c.text_muted` | `T::FS_SMALL` 12 |
| Kind caps | `Label::new("CLASS").size(LabelSize::Custom(T::FS_CAPS))` | `c.text_placeholder` | 11 |
| Group header | `h_flex().h(px(24.)).px(px(18.))` caps label + right count | `c.text_placeholder` | 24 |
| Hook kind pill | `zenith_ui::Badge::new("filter", Tone::Warn)` / `("action", Tone::Info)` | kit | 18 |
| Footer hints | `h_flex().h(px(30.)).px(px(12.)).gap(px(14.))` + `KeyCaps::for_action_in` + `Label` | bg `c.background`, top line `c.border_variant`, text `c.text_muted` | 30 |
| Empty state | `zenith_ui::EmptyState::new(IconName::MagnifyingGlass, ..).description(..).action(ZButton::secondary(..)).action(ZButton::primary(..).key_hint(..))` | kit | kit |
| Indexing | `zenith_ui::ZBanner::new(Tone::Warn, ..)` with `zenith_ui::Spinner` + 4 `zenith_ui::Skeleton` rows | kit | kit |

## 5. Build chunks

Gate preamble for every chunk (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zenith/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_search
cargo clippy -p zenith_search --tests -- -D warnings
```
Fork rule: README.md must start with the `> [!IMPORTANT]` review line; add it if missing, never remove it.

### Chunk 14.1 — Frame and bands on tokens, dim, `zenith_ui` dependency

- Status 2026-12-14: BUILT. Step 6 (dim) shipped in 14.2a `2da2e7242a`. Earlier note (2026-12-09, PARTIAL): steps 1-5 are built in `61c44721d8` (card `R_MODAL`, `border_variant`, `shadow_popup`, 640 px, `test_search_card_default_width_is_640`, `zenith_ui` dependency, theme fns `popup_band`/`popup_surface` in `style.rs`). Only step 6 (dim) is left; the owner approved it 2026-12-09 inside chunk 14.2a (tabs, search row, dim), which is being built. `fade_out_background` is not in `zenith_search.rs` yet (`grep`, HEAD `1aa79cedb4`).

- Goal: the shared popup card looks like the board; no hard-coded hex left in `zenith_search`.
- Files: EDIT `crates/zenith_search/Cargo.toml`, `crates/zenith_search/src/popup.rs`, `crates/zenith_search/src/style.rs`, `crates/zenith_search/src/zenith_search.rs`, `crates/zenith_search/src/find_in_files.rs`, `crates/zenith_search/src/usages.rs`.
- Steps:
  1. `Cargo.toml` `[dependencies]`: after `workspace.workspace = true` add `zenith_ui.workspace = true` (keep alphabetical: it goes after `zed_actions`).
  2. `zenith_search.rs` test module: delete the stub block `mod zenith_ui { gpui::actions!(zenith_ui, [FocusNextControl, FocusPreviousControl]); }` that UI-01 chunk 1.1 step 8 added (anchor: `mod zenith_ui {`). The real actions are now linked because step 4 uses the crate.
  3. `style.rs`: delete `POPUP_BAND` and `POPUP_FOOTER` (lines 7-9). The board has no coloured header band and no darker footer: every user switches to `bg(cx.theme().colors().background)`. Users to edit (`rg -n "POPUP_BAND|POPUP_FOOTER" crates/zenith_search`): `zenith_search.rs:684,1653`, `find_in_files.rs:1220,1708`, and the header/footer in `usages.rs`. Remove the imports.
  4. `popup.rs` `Frame::render` (anchor `.elevation_3(cx)` at `:361`): replace that one line with
     ```rust
     .bg(cx.theme().colors().background)
     .rounded(zenith_ui::tokens::R_MODAL)
     .border_1()
     .border_color(cx.theme().colors().border_variant)
     .shadow(zenith_ui::tokens::shadow_popup())
     ```
     `Styled::shadow(Vec<BoxShadow>)` is gpui's (`crates/gpui/src/styled.rs`, used by `ui/src/traits/styled_ext.rs:6-17`).
  5. `popup.rs` `PopupKind::default_width` `:35`: `Self::Search => rems(40.)` (40 × 16 = 640 px = `T::W_MODAL`).
  6. `zenith_search.rs:399`: replace `impl ModalView for SearchEverywhere {}` with
     ```rust
     impl ModalView for SearchEverywhere {
         // The board dims the window behind the popup (§10 Q1).
         fn fade_out_background(&self) -> bool {
             true
         }
     }
     ```
- Tests (add to `popup.rs` tests):
  - `test_search_card_default_width_is_640`: `rems(40.).to_pixels(px(16.)) == px(640.)` via `PopupKind::Search.default_width()`.
  - In `zenith_search.rs` tests: `test_search_everywhere_dims_the_window`: open on `Tab::All`, `workspace.active_modal::<SearchEverywhere>(cx).unwrap().read(cx).fade_out_background()` is `true`.
- Commit: `feat(zenith_search): popup card and bands on Zenith tokens`
- Done when: ⇧⇧ shows a 640 px card with 12 px corners and a dim behind; Find in Files and Recent Files cards have the same corners; `rg -n "0x393b40|0x303236" crates/zenith_search` is empty.

### Chunk 14.2 — Tab row, search row, rows, footer hints

- Goal: the popup's inside matches the orig board.
- Files: EDIT `crates/zenith_search/src/zenith_search.rs`; NEW `crates/zenith_search/src/se_view.rs` (row, tab, header, footer render helpers; keeps the 5 501-line file from growing).
- Steps:
  1. `mod se_view;` next to `mod style;` (`zenith_search.rs:39`).
  2. `se_view.rs`:
     ```rust
     // FontWeight is in no prelude: import it from gpui (ERRATA 5).
     use gpui::{AnyElement, App, Div, FontWeight, Role, SharedString, Stateful, px};
     use ui::{HighlightedLabel, prelude::*};
     use zenith_ui::{KeyCaps, tokens as T, FocusRingExt as _};

     /// A tab of the strip: board 24 px, radius 6, selected = --sel fill.
     pub(crate) fn tab(id: &'static str, label: &'static str, selected: bool, enabled: bool, cx: &App) -> Stateful<Div> {
         let c = cx.theme().colors();
         div()
             .id(id)
             .role(Role::Tab)
             .aria_label(label)
             .aria_selected(selected)
             .h(T::H_BTN)
             .px(px(10.))
             .flex()
             .items_center()
             .rounded(T::R_CTL)
             .when(selected, |this| this.bg(c.ghost_element_selected))
             .when(!selected && enabled, |this| this.hover(|s| s.bg(c.ghost_element_hover)))
             .when(!enabled, |this| this.opacity(0.4))
             .focus_ring_inset(cx)
             .child(
                 Label::new(label)
                     .size(LabelSize::Custom(T::FS_SMALL))
                     .color(if selected { Color::Default } else { Color::Muted }),
             )
     }

     /// One result row: `height` px (30 here; UI-16 needs 32, UI-19 needs 26), inset 6, radius 6.
     /// A11y: role `ListBoxOption`, `aria_label(name)`, `aria_selected(selected)`, and `aria_active_descendant()` on the selected row.
     pub(crate) fn row(ix: usize, height: Pixels, selected: bool, icon: Option<AnyElement>, name: SharedString, positions: Vec<usize>, mono: bool, detail: Option<SharedString>, end: Option<AnyElement>, cx: &App) -> AnyElement {
         let c = cx.theme().colors();
         h_flex()
             .id(("zenith-se-row", ix))
             .h(height)
             .role(Role::ListBoxOption)
             .aria_label(name.clone())
             .aria_selected(selected)
             .when(selected, |this| this.aria_active_descendant())
             .mx(px(6.))
             .px(px(12.))
             .gap(px(10.))
             .rounded(T::R_CTL)
             .when(selected, |this| this.bg(c.ghost_element_selected))
             .when(!selected, |this| this.hover(|s| s.bg(c.ghost_element_hover)))
             .children(icon)
             .child(
                 HighlightedLabel::new(name, positions)
                     .weight(FontWeight::SEMIBOLD)
                     .size(LabelSize::Custom(T::FS_BASE))
                     .when(mono, |l| l.buffer_font(cx))
                     .truncate(),
             )
             .children(detail.map(|d| Label::new(d).size(LabelSize::Custom(T::FS_SMALL)).color(Color::Muted).truncate()))
             .child(div().flex_1())
             .children(end)
             .into_any_element()
     }

     /// The caps kind on a group's first row ("CLASS").
     pub(crate) fn kind_caps(kind: &str) -> AnyElement {
         Label::new(kind.to_uppercase()).size(LabelSize::Custom(T::FS_CAPS)).weight(FontWeight::SEMIBOLD).color(Color::Placeholder).into_any_element()
     }

     /// Footer: one keycap group + label per hint.
     pub(crate) fn footer(hints: Vec<(KeyCaps, &'static str)>, cx: &App) -> AnyElement {
         let c = cx.theme().colors();
         h_flex()
             .h(px(30.)).px(px(12.)).gap(px(14.))
             .bg(c.background).border_t_1().border_color(c.border_variant)
             .children(hints.into_iter().map(|(keys, label)| {
                 h_flex().gap(px(6.)).child(keys).child(Label::new(label).size(LabelSize::Custom(T::FS_SMALL)).color(Color::Muted))
             }))
             .into_any_element()
     }
     ```
     `HighlightedLabel` already paints matched characters in `c.text_accent` (`crates/ui/src/components/label/highlighted_label.rs:220`); `.size`, `.weight`, `.buffer_font`, `.truncate` come from `LabelCommon` (`highlighted_label.rs:120-170`).
  3. Tab strip (anchor: the `_ => h_flex()` arm at `zenith_search.rs:470-498`): replace the `Button::new(tab.label(), ..)` children with `se_view::tab(..)` plus `.on_click(cx.listener(move |this, _, window, cx| this.switch_tab(tab, window, cx)))` when enabled; wrap the strip in `h_flex().role(Role::TabList).pt(px(10.)).px(px(12.)).pb(px(6.)).gap(px(2.))`; drop `.border_b_1()` (the search row draws the line). Show ALL six tabs; Hooks stays disabled until chunk 14.4 (`enabled = tab.is_ready()`), with `.tooltip(Tooltip::text("No WordPress code in this project"))` when disabled.
  4. Search row: implement `PickerDelegate::render_editor` on `SearchDelegate`:
     ```rust
     fn render_editor(&self, editor: &Arc<dyn ui_input::ErasedEditor>, window: &mut Window, cx: &mut Context<Picker<Self>>) -> Option<Div> {
         let c = cx.theme().colors();
         let empty = editor.text(cx).is_empty();
         let clear = editor.clone();
         Some(h_flex().h(px(44.)).px(px(14.)).gap(px(10.)).mb(px(6.))
             .border_t_1().border_b_1().border_color(c.border_variant)
             .child(Icon::new(IconName::MagnifyingGlass).size(IconSize::Small).color(Color::Placeholder))
             .child(div().flex_1().child(editor.render(window, cx)))
             .when(empty, |r| r.child(zenith_ui::KeyCap::new("esc")))
             .when(!empty, |r| r.child(IconButton::new("zenith-se-clear", IconName::Close).icon_size(IconSize::XSmall).tooltip(Tooltip::text("Clear")).on_click(move |_, window, cx| clear.clear(window, cx)))))
     }
     ```
     Keep the root element's `debug_selector` `zenith-search-field` (tests at `zenith_search.rs:2498,2535` use it) and keep `zenith-row-title`, `zenith-file-icon-chip`, `zenith-location-snippet`, `zenith-popup-footer` in the new row and footer code.
     `ErasedEditor::text`/`clear`/`render`: `crates/ui_input/src/ui_input.rs:17,19,35`. Add `ui_input.workspace = true` to `[dependencies]` only if `cargo check` says the trait is not reachable through `picker` (picker's own signature uses `ui_input::ErasedEditor`, `picker.rs:363`).
  5. Rows: set `type ListItem = AnyElement;` (`zenith_search.rs:1451`; upstream precedent `settings_ui/src/components/theme_picker.rs:55`). In `render_match` keep the match on `search_match` that builds `(icon, name, positions, detail)` (`:1729-1788`) and replace the `ListItem` build with `se_view::row(ix, px(30.), selected, icon, name, positions, mono, detail, end, cx)`, where `end` = `se_view::kind_caps(kind)` when `self.tab == Tab::All && group_starts`, else the existing split icon for a selected file (`:1711-1718`; change its colour to `Color::Accent`). For Recent Locations keep the two-line content: pass it through a second helper `se_view::row_two_line(..)` with the snippet below the title, row height 44 px. Every existing test that reads `ListItem` must still compile: grep `ListItem` in the test module and adapt only type annotations, never assertions.
  6. Footer: replace `render_footer` (`:1718`). Keep the file path line for Files/Recent (first line, as today, but `bg(c.background)`), then append `se_view::footer(hints, cx)` where hints are, for the strip tabs: `(KeyCaps::for_action_in(&NextTab, &focus, window), "Next tab")`, `(KeyCaps::new(vec!["↑".into(), "↓".into()]), "Navigate")` (`KeyCaps::new` takes `Vec<SharedString>`, `keycaps.rs:109`), `(KeyCaps::for_action_in(&menu::Confirm, &focus, window), "Open")`, `(KeyCaps::for_action_in(&menu::SecondaryConfirm, &focus, window), "Open in split")`. Skip a hint whose `for_action_in` returns no keys. Recent/Locations: no `Next tab`.
- Tests (`zenith_search.rs` tests, using `init_test`, `open_on`, `open_picker` at `:1987-2025`):
  - `test_tab_strip_lists_six_tabs_hooks_disabled`: open on All; `cx.debug_bounds("zenith-se-tab-hooks")` is `Some` (add `.debug_selector(|| format!("zenith-se-tab-{}", label.to_lowercase()))` in `se_view::tab`); dispatch `NextTab` five times from All and assert the tab sequence `Classes, Files, Symbols, Actions, All` (Hooks skipped).
  - `test_clear_button_empties_the_query`: type "abc"; click `zenith-se-clear` (`cx.simulate_click(bounds.center(), Modifiers::none())`); picker query is "".
  - `test_footer_shows_open_hint`: open on Files; `cx.debug_bounds("zenith-se-footer")` is `Some`.
- Commit: `feat(zenith_search): Search Everywhere tabs, field, rows and footer as the board`
- Reviewers: `code-reviewer`, `accessibility-engineer` (tab roles, ring).
- Done when: screenshot of ⇧⇧ with query "Assets" matches the orig board's row geometry (30 px rows, caps kind on first row, `--sel` selected row).

### Chunk 14.3 — Group headers, recent header, empty state, indexing banner, include non-project

- Goal: 57's state cards.
- Files: EDIT `zenith_search.rs`, `se_view.rs`.
- Steps:
  1. `SearchMatch` (`:784`): add variant `Header { kind: &'static str, shown: usize, total: usize }`. `kind_label` returns `"Header"` for it. `confirm` on a header: `return` (not reachable, belt and braces).
  2. `can_select` override on `SearchDelegate`: `!matches!(self.matches.get(ix), Some(SearchMatch::Header { .. }))`.
  3. `merge_all_tab` (`:1305`): before each non-empty group push `SearchMatch::Header { kind, shown: group.len().min(ALL_TAB_GROUP_LIMIT), total: group.len() }` with kinds `"Classes"`, `"Files"`, `"Symbols"`, `"Hooks"` (14.4), `"Actions"`. Remove the caps kind on the first row (headers replace it). Update the 5 existing tests that index into All-tab matches: grep `merge_all_tab\|Tab::All` in tests and shift expected indices by the headers; never delete an assertion.
  4. Empty query on All/Files: prepend `SearchMatch::Header { kind: "Recent files", shown: n, total: n }` to the recent list in `search_files` (`:1151-1171`).
  5. Switch the picker: `Picker::uniform_list(delegate, window, cx)` → `Picker::list(delegate, window, cx)` at `:431`. Keep `.embedded()`.
  6. `render_match` for `Header`: `h_flex().h(px(24.)).px(px(18.)).justify_between()` with `se_view::kind_caps(kind)` and, right, `Label::new(format!("{shown} of {total}"))` + `", press ⇥ for all"` when `shown < total` (`T::FS_SMALL`, `Color::Placeholder`). `Role::Heading` (gpui accesskit role; check `accesskit::Role::Heading` is re-exported as `gpui::Role::Heading`).
  7. Recent hint: when the query is empty and the tab is All, `render_footer` shows above the hint strip `Label::new("Type to search classes, files, symbols, WordPress hooks and actions.")` `T::FS_SMALL` muted, px 18, h 28.
  8. No results: override `no_matches_text` to return `None` for All/Classes/Files/Symbols/Hooks/Actions, and render the empty state in `render_footer` when `self.matches.is_empty() && !self.latest_query.is_empty()`:
     ```rust
     zenith_ui::EmptyState::new(IconName::MagnifyingGlass, format!("Nothing found for \u{201c}{}\u{201d}", self.latest_query))
         .description("Check the spelling, turn on Include non-project items, or search the file contents.")
         .action(zenith_ui::ZButton::secondary("zenith-se-include", "Include non-project items").on_click(..toggle include_non_project, picker.refresh..))
         .action(zenith_ui::ZButton::primary("zenith-se-find", "Find in Files").key_hint(<glyph text of the FindInFiles binding>).on_click(|_, window, cx| window.dispatch_action(Box::new(FindInFiles), cx)))
     ```
     The Find in Files button first dismisses (`cx.emit(DismissEvent)` on the modal), then dispatches `FindInFiles` with the query seeded: call `find_in_files::FindInFilesModal::open` then `set_query(&query, ..)` (`find_in_files.rs:902`) via `workspace.update_in`. `ZButton::key_hint` takes `impl Into<SharedString>` (`button.rs:250`), not `KeyCaps`; `KeyCaps` has no accessor for its glyphs, so build the string with `keycaps::keystroke_glyphs` (`keycaps.rs:7`) or add one. UNVERIFIED which.
  9. Include non-project items: field `include_non_project: bool` on `SearchDelegate` (default false). In `search_files` (`:1186`) use `include_ignored: self.include_non_project || include_ignored.unwrap_or_else(..)`. In `search_symbols` after computing `in_project` (`:978-991`), when `!include_non_project` drop matches whose `in_project` is false instead of only sorting them (`matches.retain(|m| in_project[m.candidate_id])`). Header right end (strip row): `zenith_ui::ZCheckbox::new("zenith-se-non-project", self.include_non_project.into()).label("Include non-project items")` with `.on_click(|state, window, cx| ..)` that flips the flag and refreshes. Keep the funnel too (§10 Q2).
  10. Indexing: field `indexing: bool` on `SearchEverywhere`. In `open` (`:337`), collect `workspace.project().read(cx).visible_worktrees(cx).filter_map(|w| Some(w.read(cx).as_local()?.scan_complete()))`; if any, set `indexing = true` and `cx.spawn(async move |this, cx| { futures::future::join_all(scans).await; this.update(cx, |this, cx| { this.indexing = false; cx.notify(); }) })` stored in a field `_scan: Task<()>` (a dropped task cancels). Render under the search row when `indexing`: `ZBanner::new(Tone::Warn, "Indexing files, results may be incomplete.")` with a leading `Spinner::new("Indexing")`.
- Tests:
  - `test_all_tab_groups_have_headers`: FakeFs with `a/CartService.php`, `a/cart.js`; query "cart" on All; `matches[0]` is `Header { kind: "Files", .. }`; arrow `menu::SelectNext` from ix 0 lands on 1 (header skipped: `picker.read(cx).delegate.selected_ix == 1`).
  - `test_empty_query_shows_recent_header`: open on All with one recent file; `matches[0]` is `Header { kind: "Recent files", shown: 1, total: 1 }`.
  - `test_include_non_project_finds_ignored_files`: FakeFs with `.gitignore` = `vendor/` and `vendor/lib/Foo.php`; query "Foo" on Files → 0 matches; set `include_non_project = true` + refresh → 1 match.
  - `test_no_results_offers_find_in_files`: query "zzzz" on Files; click `zenith-se-find`; `workspace.active_modal::<find_in_files::FindInFilesModal>(cx)` is `Some` and its `query_text(cx) == "zzzz"`.
- Commit: `feat(zenith_search): group headers, empty and indexing states, non-project toggle`
- Reviewers: `code-reviewer`, `accessibility-engineer`, `performance-engineer` (list switch, symbol filter).

### Chunk 14.4 — Hooks tab from the WordPress index

- Goal: Hooks tab and HOOK rows on All.
- Files: NEW `crates/zenith_search/src/hooks.rs`; EDIT `zenith_search.rs`, `crates/zenith_wordpress/src/zenith_wordpress.rs`, `crates/zenith_wordpress/src/wp_hooks_panel.rs` (one accessor), `crates/zenith/src/zenith.rs`.
- Steps:
  1. `hooks.rs` (zenith_search):
     ```rust
     use gpui::{App, Global, SharedString};
     use std::path::PathBuf;
     use workspace::Workspace;

     /// One WordPress hook for Search Everywhere.
     #[derive(Clone, Debug)]
     pub struct HookHit {
         pub name: SharedString,
         /// "action" or "filter".
         pub kind: &'static str,
         pub callbacks: usize,
         /// Where Enter goes: the first definition, else the first listener (1-based line).
         pub path: PathBuf,
         pub line: u32,
     }
     /// Builds the hook list; runs on a background thread.
     pub type HookJob = Box<dyn FnOnce() -> Vec<HookHit> + Send>;
     /// `None` = this workspace has no WordPress code.
     pub type HookSource = fn(&Workspace, &App) -> Option<HookJob>;

     struct HookSourceGlobal(HookSource);
     impl Global for HookSourceGlobal {}

     pub fn set_hook_source(source: HookSource, cx: &mut App) {
         cx.set_global(HookSourceGlobal(source));
     }
     pub(crate) fn hook_job(workspace: &Workspace, cx: &App) -> Option<HookJob> {
         (cx.try_global::<HookSourceGlobal>()?.0)(workspace, cx)
     }
     ```
     Re-export in `zenith_search.rs`: `mod hooks; pub use hooks::{HookHit, HookJob, HookSource, set_hook_source};`.
  2. `SearchDelegate`: fields `hooks: Arc<Vec<HookHit>>`, `hooks_available: bool`. In `SearchEverywhere::open` (`:337`) read `let hook_job = hooks::hook_job(workspace, cx);` beside `recent_files`; `hooks_available = hook_job.is_some()`. After the modal is built, if `Some(job)`: `cx.background_spawn(async move { job() })` then update `picker.delegate.hooks = Arc::new(list)` and `picker.refresh(window, cx)`; keep the task in a field `_hooks_load: Task<()>` on `SearchEverywhere`.
  3. `Tab::is_ready(self)` → `fn is_ready(self, hooks: bool) -> bool { self != Tab::Hooks || hooks }`; `cycle(self, step, hooks)` passes it through. Update the 3 callers (`:251`, `:457`, `:478`) with `delegate.hooks_available`.
  4. `SearchMatch::Hook(StringMatch)` (candidate_id = index into `hooks`). `search_hooks(&self, query, cx) -> Task<Vec<SearchMatch>>`: empty query → first 50 in name order; else `fuzzy_nucleo::match_strings_async` over `StringMatchCandidate::new(ix, &hit.name)` with `MaxResults::limit::<100>()` on the background executor (same as `search_locations` `:1043-1063`).
  5. `update_matches`: replace the `Tab::Hooks` early return (`:1483-1486`) with the hooks search; on All add hooks as a group between Symbols and Actions in `merge_all_tab` (new arg `hooks: Vec<SearchMatch>`; `AllFilter` gets `hooks: bool` default true and a "Hooks" entry in the funnel menu `:622-627`).
  6. `render_match` for `Hook`: icon = `se_view::letter_badge("H", Color::Accent)` (16 px round, same as `symbol_badge`); name mono (`buffer_font`); detail = file name of `path`; end = `zenith_ui::Badge::new(hit.kind, if hit.kind == "filter" { Tone::Warn } else { Tone::Info })` then `Label::new(format!("{} callback{}", n, if n == 1 { "" } else { "s" }))`. `kind_label` → `"Hook"`.
  7. `confirm` for `Hook`: `workspace.open_abs_path(hit.path.clone(), OpenOptions::default(), window, cx)` (`crates/workspace/src/workspace.rs:5218`), then in the spawned task downcast to `Editor` and `editor.go_to_singleton_buffer_point(Point::new(hit.line.saturating_sub(1), 0), window, cx)` (pattern: `crates/zenith_wordpress/src/wp_hooks_panel.rs:596-622`). Then `self.dismissed(..)`.
  8. Hooks footer hints: `(NextTab, "Next tab")`, `(menu::Confirm, "Open declaration")`; add `(ShowUsages, "Usages")` only if `KeyCaps::for_action_in(&ShowUsages, &focus, window)` has keys.
  9. `zenith_wordpress`: in `wp_hooks_panel.rs` add `pub fn index(&self) -> Arc<RwLock<WordPressIndex>> { self.index.clone() }` on `WpHooksPanel`. In `zenith_wordpress.rs` add:
     ```rust
     /// One hook for a search list: where Enter should land.
     pub struct SearchHook { pub name: String, pub kind: HookKind, pub callbacks: usize, pub path: PathBuf, pub line: usize }

     /// The workspace's hook index, when it has WordPress code.
     pub fn hook_index(workspace: &workspace::Workspace, cx: &gpui::App) -> Option<std::sync::Arc<std::sync::RwLock<WordPressIndex>>> {
         Some(workspace.panel::<WpHooksPanel>(cx)?.read(cx).index())
     }

     /// Every indexed hook with a place to open; core-only hooks with no place are left out.
     pub fn search_hooks(index: &std::sync::RwLock<WordPressIndex>) -> Vec<SearchHook> {
         let index = wp_hooks_panel::read_index(index);
         index.hook_summaries().into_iter().filter_map(|summary| {
             let (path, line) = index.find_definitions(&summary.name).first().map(|d| (d.file_path.clone(), d.line))
                 .or_else(|| index.find_listeners(&summary.name).first().map(|l| (l.file_path.clone(), l.line)))?;
             Some(SearchHook { callbacks: summary.listeners, kind: summary.kind, name: summary.name, path, line })
         }).collect()
     }
     ```
     `Workspace::panel` `crates/workspace/src/workspace.rs:5053`. `read_index` is `pub(crate)` (`wp_hooks_panel.rs:630`): reachable inside the crate. `zenith_wordpress` already depends on `workspace` and `gpui` (`Cargo.toml:19,30`).
  10. Umbrella `crates/zenith/src/zenith.rs` `init`, after `zenith_wordpress::init(cx);` (anchor line `zenith_wordpress::init(cx);`):
     ```rust
     #[cfg(all(feature = "search", feature = "wordpress"))]
     zenith_search::set_hook_source(wordpress_hooks, cx);
     ```
     and at file end:
     ```rust
     #[cfg(all(feature = "search", feature = "wordpress"))]
     fn wordpress_hooks(workspace: &workspace::Workspace, cx: &App) -> Option<zenith_search::HookJob> {
         let index = zenith_wordpress::hook_index(workspace, cx)?;
         Some(Box::new(move || {
             zenith_wordpress::search_hooks(&index).into_iter().map(|hook| zenith_search::HookHit {
                 name: hook.name.into(),
                 kind: match hook.kind { zenith_wordpress::HookKind::Action => "action", zenith_wordpress::HookKind::Filter => "filter" },
                 callbacks: hook.callbacks,
                 path: hook.path,
                 line: hook.line.try_into().unwrap_or(u32::MAX),
             }).collect()
         }))
     }
     ```
- Tests:
  - `zenith_wordpress`: `test_search_hooks_skip_core_only_and_point_at_definition`: `WordPressIndex::new()`, `index_source("/p/a.php", "<?php do_action('my_hook'); add_filter('my_hook', 'f');")`; `search_hooks(&RwLock::new(index))` contains one `my_hook` with `line == 1`, `callbacks == 1`; no entry named `init` (a core hook with no place).
  - `zenith_search`: `test_hooks_tab_lists_hooks_from_the_source`: in the test, `set_hook_source(|_, _| Some(Box::new(|| vec![HookHit { name: "lumen_gallery_columns".into(), kind: "filter", callbacks: 1, path: "/root/a.php".into(), line: 3 }])), cx)` before opening; open on Hooks; type "lumen"; `matches.len() == 1`; NextTab from Symbols lands on Hooks.
  - `test_hooks_tab_disabled_without_source`: no source set; NextTab from Symbols lands on Actions.
- Gate: add `-p zenith_wordpress -p zenith` to nextest and clippy.
- Commit: `feat(zenith_search): Hooks tab from the WordPress hook index`
- Reviewers: `code-reviewer`, `performance-engineer` (background build of the hook list).

## 6. Upstream hooks

None. Total 0/5. (`Picker::list`, `PickerDelegate::render_editor`, `can_select`, `ModalView::fade_out_background` are existing upstream APIs.)

## 7. Visual acceptance

Against `SearchEverywhere.dc.html` (render it: BOARD-GUIDE.md command) and `57-navigation.png`, on a screenshot of the running app:
- [ ] ⇧⇧: card 640 px wide, radius 12, 1 px `#393b40` ring, window behind dimmed.
- [ ] Tab row: six tabs, 24 px, selected All has `#2a4371` fill, others `#8c8f96`-ish muted text; Hooks greyed in a non-WordPress project, live in a WordPress one.
- [ ] Search row 44 px with lines above and below; `esc` keycap when empty; × when typed.
- [ ] Rows 30 px, 6 px inset, radius 6; selected `#2a4371`; matched letters accent blue.
- [ ] All tab with a query: caps headers "CLASSES 3 of 3" etc.; ⇥ cycles tabs.
- [ ] Empty query: "RECENT FILES" header, hint line.
- [ ] Nonsense query: empty state with two buttons; "Find in Files" opens Find in Files seeded with the query.
- [ ] Right after opening a big project: warn banner "Indexing files…" disappears when scanning ends.
- [ ] WordPress project, Hooks tab, query "enqueue": `wp_enqueue_scripts` row with `action` pill and callback count; Enter opens the definition line.
- [ ] Keyboard walk: ⇧⇧ → type → ↓/↑ skip headers → ⇥ next tab → ⇧⇥ previous → ↵ opens → Esc closes and focus returns to the editor. Tabs announce as tabs (VoiceOver).

## 8. Risks and pitfalls

- `type ListItem = AnyElement` changes `render_match`'s return type: existing tests that call `render_match` or check `ListItem` must be adapted in type only. Never delete assertions.
- `Picker::list` measures each row; a row whose height changes between frames (two-line Recent Locations) is fine, but do not mix list and uniform list.
- Header rows shift indices: `selected_ix` resets must land on a selectable row. After `set_matches` (`:1231`), if `matches[selected_ix]` is a header, move to `selected_ix + 1`.
- Hook source: never read the index on the main thread for the list; `search_hooks` holds the read lock for the whole walk, so it must run inside the background job only.
- `fade_out_background` also dims behind Recent Files and Switcher (same view). That is intended; if the owner says no (Q1), return `self.tab != Tab::Recent` instead.
- Do not remove UI-01's stub before adding the dependency, or `zenith_search` tests that load `zenith.json` fail with "no such action zenith_ui::FocusNextControl"; do not keep it after, or the action is defined twice.
- `zenith_search.rs` is 5 501 lines (`wc -l`, 2026-12-09): put new render code in `se_view.rs` and `hooks.rs`.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zenith. Start from branch `develop`; create `ui/14-search-everywhere`.
Follow the plan file UI-14-search-everywhere.md, chunk 14.1 only (then stop and report). Repeat later for 14.2, 14.3, 14.4, one chunk per session.
Fork rules:
- New code goes in zenith_* crates; this plan touches no upstream file. Do not edit any file the plan does not name.
- README.md must start with the `> [!IMPORTANT]` review line; add it if missing, never remove it.
- Nothing user-visible says "Zed".
- Keys go in assets/keymaps/zenith.json only; never edit upstream default keymaps.
- Colours come from cx.theme() or zenith_ui::tokens; never type a hex the plan lists as a token.
- Never push, never delete or weaken a test, never run cargo clean.
Gates (run unpiped, report each exit code):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zenith/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith
  cargo nextest run -p zenith_search   (plus the crates the chunk names)
  cargo clippy -p zenith_search --tests -- -D warnings
If an API named in the plan does not compile or does not exist, STOP and report the error text; do not guess a replacement.
Commit with the message the chunk gives (conventional commits; a hook rejects others).
Report: files changed, each gate command with its exit code, the test names added, and which screenshots the owner must take (from §7).
```

## 10. Open questions for the owner

1. **Dim the window?** DECIDED 2026-12-09 (owner): yes, in chunk 14.2a. The boards dim; PhpStorm's does not; one-line revert.
2. **Funnel or "Include non-project items" at the tab row's right end?** Orig board: funnel; 57: checkbox (PhpStorm has both: checkbox in the header, funnel beside it). Recommendation: both, checkbox left of the funnel.
3. **"Open in new tab" hint (⌘↵).** No such action exists; ⌘↵ today opens in the adjacent pane. Recommendation: drop the hint; keep "Open in split" on whatever key `menu::SecondaryConfirm` has.
4. **Index error + Rebuild (57).** Zenith has no file index that can fail; language-server index failures belong to UI-30. Recommendation: OUT for this plan.
5. **Indexing percent.** Not available from worktree scans. Recommendation: no number, as D7.

## 11. Owner decisions and unknowns (2026-12-09)

- Dim the window: yes (14.2a).
- Upstream one-liner `.role(Role::ListBox)` on the picker's `element-container` (`crates/picker/src/render.rs:228`): yes.
- Hooks tab is shown, disabled, with tooltip "No WordPress code in this project". The footer is always shown.
- `ZTab` (`crates/zenith_ui/src/choice.rs:386`) is an underline tab, so the board's pill tab is a custom `se_view::tab`.
- Chunk 14.2a (tabs, search row, dim) approved and being built.
- UNKNOWN: whether VoiceOver honours `aria_active_descendant` while focus stays in the sibling query editor (`crates/zenith_title_bar/src/project_switcher.rs:719` says it has no effect today).
- Resolved: `picker` re-exports `ErasedEditor` (`crates/picker/src/picker.rs:43`), so `ui_input` needs no direct dependency for the trait.
