# UI-09 — Trust dialog and Restricted Mode

| | |
|---|---|
| Boards | v3 `g1-shell/14-trust-and-restricted.html` + `.png` |
| Feature plan | project-docs/plan/44-phpstorm-parity-round1.md R11 (redesign merged as an upstream edit, not seen in the app); project-docs/docs/guides/security-audit-2026-11-30.md |
| Depends on | UI-00 (0.1, 0.2), UI-01 (1.1 focus, 1.2 `ZButton`, 1.3 `Badge`, 1.4 `ZCheckbox`, 1.5 `InlineMessage`). UI-02 owns where the title-bar badge sits; this plan supplies the badge. |
| Tier | **T2** (UI of a security gate: what the dialog says and which folders a click trusts). Opus plan = this file; gates; Opus review R1 full diff + `security-engineer` + `accessibility-engineer`; R2 fix diff only; cap 3. |
| Size | M, 4 chunks (+1 optional), about 10 builder-hours |
| Upstream lines | 9 sites with 9.3b and 9.4b (9.3b: `trusted_worktrees.rs` appended block; 9.4b: `tasks.rs` 1 line, `debugger_panel.rs` 3 lines, `running.rs` 3-line hook + appended block); 9.1-9.4 without those: 5 sites: `security_modal.rs` 1 hook line + 1 appended block, `title_bar.rs` 1 line, root `Cargo.toml` 2 lines (new crate) |
| Crates | NEW `zenith_trust`; `zenith_title_bar` (existing); `zenith` umbrella (feature `trust`); upstream `workspace`, `title_bar` hooked |

Verified against `~/GithubRepos/zenith`, branch `ui/00-design-tokens` (first pass `e18075c028`; re-verified 2026-12-02, see below). `c.` = `cx.theme().colors()`, `s.` = `cx.theme().status()`, `T::` = `zenith_ui::tokens::`.

## 0. Verification (2026-12-03, Opus, chunks 9.2-9.4)

Checked against `ui/00-design-tokens` HEAD `2d389a0e05` (working tree had a builder's uncommitted edits; line numbers below are HEAD's). 9.1 is built (see the 9.1 status section at the end); 9.2-9.4 not started.

Resolved / wrong:

- RIGHT: `trusted_worktrees.rs` `try_get_global` :152, `has_restricted_worktrees` :157, event :232-235 (`Trusted`/`Restricted(WeakEntity<WorktreeStore>, HashSet<PathTrust>)`), parent trust in `can_trust` :603-614, saved parents join a new store :773-775; `title_bar.rs:349` anchor and `:732-770`; `run.rs` 351-359, 371, 517, 611; `popover_menu.rs:12-14,182`; `window.rs:739`; `app.rs:1451`; `page_data.rs:333`; `OpenSettingsAt` `zed_actions/src/lib.rs:149`; kit `ZButton::{ghost,primary,secondary,danger,icon_only}`, `Badge::new(label, Tone)`, `FocusRingExt::focus_ring`; `menu` still only a dev-dependency of `zenith_title_bar`.
- WRONG, fixed: `show_worktree_trust_security_modal` is `workspace.rs:9502` (not 9500). 9.2/9.3 coloured warning text with `T::rgb(T::WARN_SOFT_2)`, a dark-only constant (unreadable on One Light); now `T::warn_soft(cx)` (`tokens.rs:133`, `#6b4500` on light). 9.2 dismiss hid the banner only in the clicked pane; now every pane observes `DismissedBanners`. 9.4 named two actions; `RerunLast` also goes through `launch`, and its `Rerun`/`Spawn` fallbacks must be behind the gate too. 9.4 tooltip needs a `run_button` override (it always used `action_tooltip`). 9.1's test setup loads `JustBase` (no One Light, no Zenith Dark): the matrix needs `LoadThemes::All(assets)`.
- NEW (owner option A, 2026-12-03): "Trusted via <parent>" + Revoke. There is no upstream API to read which folder covers a project or to revoke one folder (only clear-all + restart), and saving runs only on `Trusted`. 9.3 is split: 9.3a as before; 9.3b adds 1 upstream site (`trusted_worktrees.rs` appended block) and grows the `security_modal.rs` block; Revoke saves, then restarts. §10 Q8.
- Every chunk now has fail-first literal test tables and a 2-theme × 3-size matrix (see "Theme and size matrix" under §5). Tiers: 9.2, 9.3a, 9.3b, 9.4 all T2 (plan tier; 9.3b and 9.4 change what runs or what is trusted).

## Verification 2026-12-02 (Opus)

Status: built = the trust logic, the modal, Enter = trust, ⌃⌘S = stay, the upstream badge (`title_bar.rs:732`). R11 is merged (`60cd0d790a`, `29310dc5d1`). 9.1 to 9.4b are built (audit 2026-12-14: 4/5; 9.4b gate `5493c80423`, `1852364e6c`); not app-checked. 9.5 waits on Q1 (open).

Fixes made to the body:

- Stale line numbers (workspace.rs, title_bar.rs, run.rs, setup.rs, zenith.rs init order, `menu` dependency of `zenith_title_bar`).
- MUST 1 (security, live bug): the hidden `trust_path_input` is filled only in `new` (`security_modal.rs:359-368`); `refresh_restricted_paths` does not refill it. 9.1 now refills it in `zenith_set_trust_parents`, with a regression test.
- MUST 2 (Q4): the dialog lists only true claims; Composer scripts, run configurations, `.claude` hooks and Prettier are removed.
- MUST 3: D10 was wrong. 9.4 gates Zenith's `launch` to open the trust modal.
- SHOULD: keep upstream's scrolling path list; 9.5 keeps `settings_review_text` and `vertically_centered`; D7 documents that Esc saves `keep_worktrees_restricted`.

Owner answers 2026-12-02: Q4 true claims only; Q5 start focus on the dialog root; Q6 keep upstream's badge position. Q1 (9.5) is still open. The badge is anchored at `title_bar.rs:349`, so removing the title-bar logo mark needs no change here.

## 1. Target (what the board shows)

**Trust modal** (first open of an unrecognised folder), over a dimmed window (`T::SCRIM`), width 560 (`T::W_DIALOG`), radius 12 (`T::R_MODAL`), bg `c.background`:
- Header, padding 22 24 6, gap 14: 40×40 icon tile (radius 10 `T::R_ISLAND`, bg `s.warning_background`, shield icon `T::WARN_SOFT_2`); title "Trust this project?" (`FS_TITLE` 16 semibold); under it a path chip 24 high, radius 5 (`T::R_BADGE`), bg `T::BG_FIELD`, folder icon + `~/Downloads/larkspur-shop-main` (mono `FS_SMALL`, `c.text_muted`), margin-top 6.
- Body, padding 10 24 4, `FS_BASE` `c.text_muted`: "Zenith can run code that comes with a project. Only trust it if you know where it came from. In Restricted Mode you can still read and edit files."
- Three bullets, padding 8 24 6, gap 10. Each: 22×22 tile (radius 6, bg `T::BG_FIELD`, icon `T::WARN_SOFT_2`) + title `FS_BASE` `c.text` + sub `FS_SMALL` `c.text_muted`:
  1. play icon: "Tasks and debug sessions do not start" (no sub-label; 9.4b, was "Tasks and debug configurations in .zenith/ do not load")
  2. gear icon: "Project language servers stay off" (no sub-label)
  3. lock icon: "Project settings, agent skills and MCP servers are ignored" / ".zenith/settings.json"
  Owner Q4 (2026-12-02): only claims backed by code. Dropped from the board: Composer scripts, run configurations, `.claude` hooks, Prettier, formatters (none is trust-gated: `json.rs:103-123` tasks, `run.rs:351-358`, no reader of `.claude/settings.json`, `prettier_store.rs`).
- Checkbox row, margin 12 24 0, padding 10 12, radius 8, bg `c.border` (`--bg-ring`), gap 10: checkbox (off) + "Trust all projects in `~/Downloads`" (path mono `FS_SMALL`) + warn badge "⚠ Parent folder" at the right.
- Footer, padding 18 24 20, gap 10: "Learn more" link (left, `c.text_accent`, underlined); spacer; "Stay in Restricted Mode ⌃⌘S" (secondary, 32); "Trust and Continue ↵" (primary, 32, shown focused).
- Keyboard: focus starts on Trust and Continue; Esc = Stay in Restricted Mode; Tab order checkbox → Learn more → Stay → Trust.

**Restricted window:**
- Title-bar badge: 26 px, radius 5, 1 px `s.warning_border`, bg `s.warning_background`, text `T::WARN_SOFT_2` `FS_SMALL` semibold, shield icon + "Restricted Mode". Focus ring when focused; Enter opens a popover.
- Popover (width 340, padding 12 14, radius 10 `T::R_POPOVER`, `T::shadow_popup()`): "Restricted Mode" (semibold), "This project is not trusted. Disabled here:" (muted), three rows with × marks ("Tasks and debug configurations", "Project language servers", "Project settings, agent skills and MCP servers"), buttons "Trust Project…" (primary, focused) and "Manage trust" (secondary).
- Inline banner under the tabs: min 36, padding 6 12, bg `s.warning_background`, bottom border `s.warning_border`, `FS_BASE`: bold "Restricted Mode." (`T::WARN_SOFT_2`) + "Tasks, language servers and project settings are turned off until you trust this project."; right: links "Trust Project…", "Learn more" (muted), × "Dismiss banner (the badge stays)".
- Status bar left: "Restricted Mode" text; the states card shows it as a warn badge "Restricted".

**States card:** badge default / focused / "✓ Trusted" chip shown 4 s after trust then hidden; disabled Run / Debug with tooltip "Run is off in Restricted Mode. Trust Project… to enable"; PHPCS "not started 🔒" and "Phpactor: bundled server running" (owned by UI-30); modal save error "Could not save trust for ~/Sites: settings.json is read-only. Trust applies to this session only." with the checkbox ticked and focus on Stay.

Decoration: editor content, project tree, the "AS" project badge.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Trust logic (restricted worktrees, trust, persist, inherit) | BUILT (upstream) | `crates/project/src/trusted_worktrees.rs:57` (`init`), `:157` (`has_restricted_worktrees`), `:232-237` (`TrustedWorktreesEvent`), `:297` (`trust`); saved to the app DB on `Trusted` (`crates/workspace/src/workspace.rs:1799-1811`) | none, reuse |
| Modal open / toggle | BUILT (upstream) | `workspace.rs:9502` (`show_worktree_trust_security_modal`), `:9590-9642`; action `ToggleWorktreeSecurity` `workspace.rs:494`, key `ctrl-cmd-s` (`assets/keymaps/default-macos.json:44`) | none |
| Modal look | PARTIAL (fork edit of an upstream file) | `crates/workspace/src/security_modal.rs:98-323` (`AlertModal`, title "Trust and Open Project?", warning icon, path list, muted text, `ListBulletItem` × 3, checkbox + editable scope `InputField`, Subtle + Tinted buttons). Fork commits `60cd0d790a`, `29310dc5d1` changed 115 lines here | Board layout, bullets, wording, checkbox row with badge, Learn more, kit buttons |
| Enter = trust | BUILT | `security_modal.rs:126-128` | keep |
| ⌃⌘S = stay | BUILT | `security_modal.rs:129-131` | keep |
| Esc = stay | MISSING | `on_before_dismiss` returns `Dismiss(false)` when undecided (`security_modal.rs:92-93`), so Esc does nothing | handle `menu::Cancel` → stay |
| Tab order inside modal | MISSING | no tab cycling; base `tab` → `menu::SelectNext` | kit `ZenithDialog` context + `FocusNextControl` |
| Title-bar badge | PARTIAL (upstream) | `crates/title_bar/src/title_bar.rs:732-770` (`render_restricted_mode`: Tinted Warning button, tooltip, click opens the modal), placed at `:349` | Board badge style; click opens a popover, not the modal |
| Badge popover | MISSING | none | new `ManagedView` |
| Trusted chip (4 s) | MISSING | none | new |
| Inline banner | MISSING | pattern: `crates/zenith_external_libraries/src/banner.rs:18-90` (toolbar item on every pane) | new toolbar item |
| Status bar text | MISSING | pattern: `crates/zenith_agent_review/src/status.rs:27-34` (`add_left_item`) | new status item |
| Disabled Run / Debug + tooltip | MISSING | `crates/zenith_title_bar/src/run.rs:517` (`run_controls`), `:611` (`run_button`); upstream does not gate Run (`crates/workspace/src/tasks.rs:246-250` is `run_create_worktree_tasks`, not a run gate) | open the trust modal + tooltip when restricted (9.4) |
| Save error "settings.json is read-only" | OUT | Trust is not stored in settings.json; it goes to the app DB asynchronously and a failure is only logged (`workspace.rs:1811`) | §10 Q3 |
| PHPCS / Phpactor status rows | OUT (UI-30) | | |
| "Manage trust" target | BUILT (settings page) | `crates/settings_ui/src/page_data.rs:330-344` (json path `session.trust_all_projects`), action `zed_actions::OpenSettingsAt` `crates/zed_actions/src/lib.rs:149` | link only |

## 3. Decisions

- **D1. Keep upstream's `SecurityModal` entity and logic; replace only its render, from a fork crate.** The workspace finds the modal by type (`active_modal::<SecurityModal>`, `workspace.rs:9509,9559,9606`), so swapping the type would need many hooks. Instead: one hook line at the top of `SecurityModal::render` calls a renderer stored in a global, and a block appended at the end of `security_modal.rs` adds `pub` accessors (same module, so they can read private fields and call private methods). The fork crate `zenith_trust` registers the renderer. Rejected: keep editing upstream's render (115 lines already, merge pain, plan 44 "move upstream lines into zenith crates"); rejected: a new modal type (5+ hooks in `workspace.rs`, hot code).
- **D2. New crate `zenith_trust`** (GPL-3.0-or-later) for the renderer, banner and status item. Not `zenith_local_settings_trust`: `project` depends on it (`crates/project/Cargo.toml`), so it cannot depend on `workspace` (cycle). Costs 2 root `Cargo.toml` lines.
- **D3. Badge + popover + chip live in `zenith_title_bar`** (new module `restricted.rs`), because upstream `title_bar` already depends on it (`title_bar.rs:356,377,869`). One-line hook at `title_bar.rs:349`. The popover calls `Workspace::show_worktree_trust_security_modal(true, ..)` (`workspace.rs:9502`) on its `WeakEntity<Workspace>`, like upstream's badge does (`title_bar.rs:752-758`).
- **D4. No editable scope field.** The board shows a static "Trust all projects in ~/Downloads". Upstream prefills its hidden `trust_path_input` with the parent folder (`security_modal.rs:359-368`, only in `new`) and validates it on trust (`:425-446`), so trusting with the checkbox ticked trusts exactly the parent, as the board says, but only if the input is refilled when the box is ticked (live bug: `refresh_restricted_paths`, `:511`, `:531-539`, does not refill it, so the box can trust a different parent than the label shows; chunk 9.1 fixes it). If validation ever fails (`zenith_scope_error`), the error shows as an `InlineMessage` under the checkbox row and the modal stays open.
- **D5. Bullet wording must be true.** Bullets 1-3 are the owner-approved text (Q4) with one rule: the builder may not add a claim. Bullet 3 sub-label adds ".zed/settings.json" when `has_legacy_settings` (keeps the fork's legacy notice, `security_modal.rs:786-792`). The security reviewer checks each bullet against code (tasks: `json.rs:103-123`, `run.rs:351-358`; LSP: `project/src/lsp_store.rs`; settings: `project/src/project_settings.rs`; agent: `agent/src/agent.rs`).
- **D6. Initial focus = the dialog root**, which already handles Enter → trust. The ring appears on Trust after the first Tab. Reason: `ZButton` has no external `FocusHandle`; the root has `Role::AlertDialog` and a label, which is the WAI-ARIA pattern. Rejected: a hidden extra focus handle (fragile). Q5 for the owner.
- **D7. Esc = Stay in Restricted Mode** (board), via `menu::Cancel` on the modal root before the workspace's cancel handler (`workspace.rs:9398`). Behaviour change from upstream (Esc did nothing). Security: staying restricted is the safe default, so this is fail-closed. Esc saves `keep_worktrees_restricted` (`security_modal.rs:84-85`), so the prompt does not return on the next open; document this in the release notes.
- **D8. Banner is a local strip, not `ZBanner`.** `ZBanner` is a rounded card (UI-01 §4); the board's banner is a full-width strip with a bottom border. One use: rendered inline in `zenith_trust`; extract on a second use.
- **D9. Learn more is hidden until a URL exists** (Q2). Never link to an upstream page with the other product's name.
- **D10. Run / Debug** (corrected 2026-12-02: upstream does NOT gate Run). Chunk 9.4 gates Zenith's own `launch` (`run.rs:371`): when the project is restricted it opens the trust modal instead of running. Fork code only. Not enough alone: upstream routes (`task::Spawn`, `Rerun`, runnables, `debugger::Start`) skip `launch`, so 9.4b adds a last-line gate at 3 upstream sites (see 9.4b section). The buttons show the tooltip "Run is off in Restricted Mode. Trust the project to enable it."

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Modal root | `v_flex().key_context("SecurityModal")` > `v_flex().key_context(zenith_ui::DIALOG_CONTEXT).tab_group()` | bg `c.background`, 1 px `c.border_variant`, `T::shadow_popup()` | `w(zenith_ui::surface::dialog_width(window.viewport_size().width, window.rem_size()))`, `rounded(T::R_MODAL)` |
| Icon tile | `div().size(px(40.))` + `Icon::new(IconName::Lock)` (no shield icon in `crates/icons/src/icons.rs`) | bg `s.warning_background`, icon `T::rgb(T::WARN_SOFT_2)` | radius `T::R_ISLAND` |
| Title | `Label` | `c.text` | `T::FS_TITLE` semibold |
| Path chip | `h_flex()` + `Icon::new(IconName::Folder)` + `Label` `.buffer_font(cx)` | bg `T::rgb(T::BG_FIELD)`, text `c.text_muted` | h `px(24.)`, `rounded(T::R_BADGE)`, px 8 |
| Bullet | `h_flex().items_start()` + 22 px tile + `v_flex` | tile `T::BG_FIELD`, icon `T::WARN_SOFT_2` | gap 10 |
| Bullet icons | `IconName::PlayOutlined`, `IconName::Settings`, `IconName::Lock` | | 14 |
| Checkbox row | `h_flex()` + `ZCheckbox` + `Label` + `Badge::new("Parent folder", Tone::Warn)` | bg `c.border` | `rounded(T::R_CARD)`, p 10 12 |
| Buttons | `ZButton::secondary("zenith-trust-stay", "Stay in Restricted Mode").large().key_hint("⌃⌘S")`, `ZButton::primary("zenith-trust-continue", "Trust and Continue").icon_path("icons/zenith_shield_check.svg").large().key_hint("↵")` (shield-check on the primary button, board 14; the svg is `assets/icons/zenith_shield_check.svg`, since `IconName` has no shield; `ZButton::icon_path` takes an embedded svg path; 2026-12-03) | kit | 32 |
| Scope error | `InlineMessage::new(Tone::Error, text)` | kit | kit |
| Badge (title bar) | `h_flex().id("zenith-restricted-badge")` in `PopoverMenu` trigger | bg `s.warning_background`, border `s.warning_border`, text `T::warn_soft(cx)` | h `px(26.)`, `rounded(T::R_BADGE)`, px 8, gap 6 |
| Popover | `RestrictedPopover` (`ManagedView`, `crates/gpui/src/window.rs:739`) | bg `c.background`, `T::shadow_popup()` | w `px(340.)`, p 12 14, `rounded(T::R_POPOVER)` |
| Trusted chip | `h_flex()` + `Icon::new(IconName::Check)` + `Label("Trusted")` | `s.success` | `FS_SMALL` |
| Banner | toolbar item, `h_flex()` | bg `s.warning_background`, bottom 1 px `s.warning_border`, bold `T::warn_soft(cx)` | `min_h(px(36.))`, py 6, px 12 |
| Status item | `Badge::new("Restricted", Tone::Warn)` | kit | kit |

## 5. Build chunks

Gate preamble (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zenith/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith
cargo nextest run -p zenith_trust -p workspace -E 'test(security) + test(zenith)'   # chunk 9.1; other chunks name their crates
cargo clippy -p zenith_trust --tests -- -D warnings
```
Fork rule: README.md must start with the `> [!IMPORTANT]` review line; add it if missing, never remove it. Test settings init everywhere: `let store = SettingsStore::test(cx); cx.set_global(store);` (ERRATA 1).

### Chunk 9.1 — Renderer hook, accessors, `zenith_trust` crate, board modal

- Goal: the trust modal looks like the board; Enter trusts, Esc and ⌃⌘S stay restricted, Tab cycles.
- Files: EDIT `crates/workspace/src/security_modal.rs` (1 line + appended block), root `Cargo.toml` (2 lines), `crates/zenith/Cargo.toml`, `crates/zenith/src/zenith.rs`; NEW via `script/new-crate zenith_trust` → `crates/zenith_trust/Cargo.toml`, `crates/zenith_trust/src/zenith_trust.rs`, `crates/zenith_trust/src/modal.rs`.
- Steps:
  1. Upstream hook. In `security_modal.rs`, anchor (unique):
     ```rust
             if self.restricted_paths.is_empty() {
                 self.dismiss(cx);
                 return v_flex().into_any_element();
             }
     ```
     Insert directly after it:
     ```rust
             if let Some(render) = cx.try_global::<SecurityModalRenderer>().map(|r| r.0) { return render(self, window, cx); } // Zenith UI-09
     ```
     (rustfmt may split it over several lines; it is still one statement: count it as 1.)
  2. Append at the very end of `security_modal.rs` (after the last `}` of `mod zenith_tests`):
     ```rust
     // ---- Zenith (UI-09): render hook and read/act API for the fork's trust dialog. ----

     /// Set by `zenith_trust::init`; when present it draws the modal instead of the code above.
     pub struct SecurityModalRenderer(
         pub fn(&mut SecurityModal, &mut Window, &mut Context<SecurityModal>) -> AnyElement,
     );
     impl gpui::Global for SecurityModalRenderer {}

     impl SecurityModal {
         /// One label per restricted folder: `~/path` (+ ` (host)` when remote).
         pub fn zenith_paths(&self, cx: &App) -> Vec<SharedString> {
             let path_style = self.path_style(cx);
             self.restricted_paths
                 .values()
                 .filter_map(|restricted_path| {
                     let abs_path = if restricted_path.is_file {
                         path_style.parent(&restricted_path.abs_path)
                     } else {
                         Some(restricted_path.abs_path.as_ref())
                     }?;
                     let path = self.shorten_path(abs_path, path_style);
                     Some(match &restricted_path.host {
                         Some(host) => format!("{} ({})", path.display(), remote_host_label(host)),
                         None => path.display().to_string(),
                     }.into())
                 })
                 .collect()
         }
         /// "~/Downloads" for one project, else upstream's sentence; `None` = no checkbox.
         pub fn zenith_scope_label(&self, cx: &App) -> Option<SharedString> {
             let path_style = self.path_style(cx);
             if let Some(project) = self.single_trustable_path() {
                 let parent = path_style.parent(&project).unwrap_or(&project);
                 return Some(self.shorten_path(parent, path_style).display().to_string().into());
             }
             self.build_trust_label(path_style).map(|label| label.into_owned().into())
         }
         pub fn zenith_is_single(&self) -> bool { self.single_trustable_path().is_some() }
         pub fn zenith_trust_parents(&self) -> bool { self.trust_parents }
         pub fn zenith_set_trust_parents(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
             self.trust_parents = on;
             // Refill the hidden scope input from the CURRENT single path (same code as `new`, :359-368), so the box trusts the parent the label shows.
             if on {
                 if let Some(project) = self.single_trustable_path() {
                     let parent = self.path_style(cx).parent(&project).unwrap_or(&project).to_path_buf();
                     self.trust_path_input.update(cx, |field, cx| field.set_text(&parent.to_string_lossy(), window, cx));
                 }
             }
             cx.notify();
         }
         pub fn zenith_has_legacy_settings(&self, cx: &App) -> bool { self.has_legacy_settings(cx) }
         /// The validation error trusting would hit now, if any.
         pub fn zenith_scope_error(&self, cx: &App) -> Option<SharedString> { self.edited_trust_scope(cx).err() }
         pub fn zenith_trust(&mut self, cx: &mut Context<Self>) { self.trust_and_dismiss(cx) }
         pub fn zenith_stay(&mut self, cx: &mut Context<Self>) { self.stay_restricted_and_dismiss(cx) }
     }
     ```
     All called items exist: `path_style` `:403`, `shorten_path` `:410`, `single_trustable_path` `:501`, `build_trust_label` `:375`, `edited_trust_scope` `:425`, `trust_and_dismiss` `:437`, `stay_restricted_and_dismiss` `:493`, `has_legacy_settings` `:765`, `remote_host_label` `:585`. Add `AnyElement` / `App` imports only if the compiler asks (`ui::prelude::*` at `:24` brings most).
  3. Root `Cargo.toml`: add `"crates/zenith_trust",` to `members` after `"crates/zenith_todo",` (alphabetical, line 279) and `zenith_trust = { path = "crates/zenith_trust" }` to `[workspace.dependencies]` after the `zenith_todo` line. `crates/zenith/Cargo.toml`: feature `trust = ["dep:zenith_trust"]`, add `"trust"` to `default`, dependency `zenith_trust = { workspace = true, optional = true }`. `crates/zenith/src/zenith.rs`: after `zenith_ui::init(cx);` (`zenith.rs:33`, not after the title-bar init) add
     ```rust
         #[cfg(feature = "trust")]
         zenith_trust::init(cx);
     ```
  4. `crates/zenith_trust/Cargo.toml` `[dependencies]`: `gpui`, `menu`, `project`, `settings`, `ui`, `util`, `workspace`, `zed_actions`, `zenith_ui` (all `.workspace = true`). `[dev-dependencies]`: `gpui = { workspace = true, features = ["test-support"] }`, `project = { workspace = true, features = ["test-support"] }`, `workspace = { workspace = true, features = ["test-support"] }`, `settings = { workspace = true, features = ["test-support"] }`, `fs = { workspace = true, features = ["test-support"] }`, `serde_json.workspace = true`, `theme_settings.workspace = true`, `editor = { workspace = true, features = ["test-support"] }`.
  5. `zenith_trust.rs`:
     ```rust
     mod modal;
     pub fn init(cx: &mut gpui::App) {
         cx.set_global(workspace::security_modal::SecurityModalRenderer(modal::render));
     }
     ```
     The module is public: `pub mod security_modal;` (`crates/workspace/src/workspace.rs:19`), so `workspace::security_modal::{SecurityModal, SecurityModalRenderer}` resolve without another upstream line.
  6. `modal.rs` `pub(crate) fn render(m: &mut SecurityModal, window: &mut Window, cx: &mut Context<SecurityModal>) -> AnyElement`. Structure (all values from §1 and §4):
     ```rust
     let colors = cx.theme().colors();
     let status = cx.theme().status();
     let paths = m.zenith_paths(cx);
     let single = paths.len() == 1;
     let title: SharedString = if single { "Trust this project?".into() } else { format!("Trust these {} projects?", paths.len()).into() };
     let focus = m.focus_handle(cx);
     v_flex()
         .key_context("SecurityModal")
         .track_focus(&focus)
         .role(gpui::Role::AlertDialog)
         .aria_label(title.clone())
         .on_action(cx.listener(|m, _: &menu::Confirm, _, cx| m.zenith_trust(cx)))
         .on_action(cx.listener(|m, _: &menu::Cancel, _, cx| m.zenith_stay(cx)))
         .on_action(cx.listener(|m, _: &workspace::ToggleWorktreeSecurity, _, cx| m.zenith_stay(cx)))
         .child(
             v_flex()
                 .id("zenith-trust-modal")
                 .key_context(zenith_ui::DIALOG_CONTEXT)
                 .tab_group()
                 .on_action({ let f = focus.clone(); move |_: &zenith_ui::FocusNextControl, window, cx| zenith_ui::move_focus(&f, true, window, cx) })
                 .on_action({ let f = focus.clone(); move |_: &zenith_ui::FocusPreviousControl, window, cx| zenith_ui::move_focus(&f, false, window, cx) })
                 .w(zenith_ui::surface::dialog_width(window.viewport_size().width, window.rem_size()))
                 .bg(colors.background).rounded(T::R_MODAL).border_1().border_color(colors.border_variant)
                 .shadow(T::shadow_popup())
                 .child(header(&title, &paths, cx))        // §1 header; keep upstream's scrolling path list (Enter trusts every path, so none may be hidden behind "+N more")
                 .child(body_text(cx))                      // §1 body sentence
                 .child(bullets(m.zenith_has_legacy_settings(cx), cx))
                 .when_some(m.zenith_scope_label(cx), |d, label| d.child(scope_row(m, label, cx)))
                 .when_some(m.zenith_trust_parents().then(|| m.zenith_scope_error(cx)).flatten(),
                     |d, err| d.child(div().px(px(24.)).pt(px(6.)).child(zenith_ui::InlineMessage::new(zenith_ui::Tone::Error, err))))
                 .child(footer(cx)),
         )
         .into_any_element()
     ```
     - `scope_row`: `ZCheckbox::new("zenith-trust-parents", ToggleState::from(m.zenith_trust_parents())).tab_index(1).on_click(cx.listener(|m, state: &ToggleState, window, cx| m.zenith_set_trust_parents(state.selected(), window, cx)))` (UI-01 `ZCheckbox::on_click(|new_state, w, cx|)`: if its closure signature differs, adapt the listener argument only), label "Trust all projects in " + mono `label` when `m.zenith_is_single()`, else `label` as plain text; `Badge::new("Parent folder", Tone::Warn)` at the right when single.
     - `footer`: `h_flex().pt(px(18.)).px(px(24.)).pb(px(20.)).mt(px(8.)).gap(px(10.))`, `div().flex_1()`, `ZButton::secondary("zenith-trust-stay", "Stay in Restricted Mode").large().key_hint("⌃⌘S").tab_index(3).on_click(cx.listener(|m, _, _, cx| { cx.stop_propagation(); m.zenith_stay(cx) }))`, `ZButton::primary("zenith-trust-continue", "Trust and Continue").large().key_hint("↵").tab_index(4).on_click(cx.listener(|m, _, _, cx| { cx.stop_propagation(); m.zenith_trust(cx) }))`. No Learn more (D9). `cx.listener` here is `Context<SecurityModal>::listener`; the kit button's `on_click` takes `Fn(&ClickEvent, &mut Window, &mut App)`, which `cx.listener` returns.
     - Bullet strings: exactly the three titles and the bullet 3 sub-label in §1; bullet 3 sub = `".zenith/settings.json, .zed/settings.json"` when legacy, else `".zenith/settings.json"`.
     Imports: `gpui::{AnyElement, Context, FontWeight, Window, prelude::*}` (FontWeight from gpui, ERRATA 5), `ui::{ToggleState, prelude::*}`, `workspace::security_modal::SecurityModal`, `zenith_ui::{tokens as T, Badge, InlineMessage, Tone, ZButton, ZCheckbox}`.
- Tests (`crates/zenith_trust/src/modal.rs` `#[cfg(test)]`), setup: `AppState::test`, `theme_settings::init(theme::LoadThemes::JustBase, cx)`, `editor::init(cx)`, `workspace::init(app_state.clone(), cx)`, `zenith_ui::init(cx)`, `crate::init(cx)`, `project::trusted_worktrees::init(Default::default(), cx)`, bind `enter`→`menu::Confirm`, `escape`→`menu::Cancel`, `tab`→`zenith_ui::FocusNextControl` in `ZenithDialog` (pattern `crates/zenith_wordpress/src/setup.rs:545-560`); project via `Project::test_with_worktree_trust(fs, [path!("/dl/shop")], cx)` (`setup.rs:642`), workspace via `MultiWorkspace::test_new`; open with `workspace.update_in(cx, |w, window, cx| w.show_worktree_trust_security_modal(true, window, cx))`.
  1. `test_zenith_renderer_draws_modal`: after open, `cx.run_until_parked(); cx.update(|w, cx| w.draw(cx).clear(cx));` → `cx.debug_bounds("zenith-trust-modal")` is `Some` (add `.debug_selector(|| "zenith-trust-modal".into())`).
  2. `test_enter_trusts`: `simulate_keystrokes("enter")` → `TrustedWorktrees::has_restricted_worktrees(&store, cx) == false` and no active `SecurityModal`.
  3. `test_escape_stays_restricted`: `simulate_keystrokes("escape")` → no active `SecurityModal` and `has_restricted_worktrees == true`. Fails without the `menu::Cancel` handler (modal stays open).
  4. `test_parent_checkbox_trusts_parent`: call `zenith_set_trust_parents(true, window, cx)` then `zenith_trust`; then add a second worktree `/dl/other` via `project.find_or_create_worktree` and assert it is not restricted.
  4b. `test_parent_checkbox_refills_after_path_change` (MUST, fails without the refill): open with `/a/x/p`, change the restricted set to `/a/x/y/q` (`refresh_restricted_paths`), tick the box, trust; `/a/x` must stay untrusted.
  5. `test_paths_are_tilde_shortened` is not possible with FakeFs home; instead `zenith_paths` returns `["/dl/shop"]` (literal).
  Also run the existing `workspace` tests `security_modal::zenith_tests` (they must stay green).
- Commit: `feat(zenith_trust): board 14 trust dialog through a SecurityModal render hook`
- Reviewers: Opus code review (T2), `security-engineer` (bullet truth, fail-closed Esc, trust scope), `accessibility-engineer`.
- Done when: opening an untrusted folder shows the board modal; Enter trusts; Esc leaves it restricted.

### Theme and size matrix (every chunk 9.2 to 9.4)

Each chunk adds one `#[gpui::test]` named `test_<chunk item>_theme_and_size_matrix` that loops over 2 themes × 3 window sizes and is written before the code (it must fail first). Setup as 9.1 but load the bundled themes: `theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx)` (9.1 uses `JustBase`, which has neither theme; pattern `crates/zenith_ui/src/theme_tests.rs:5-11,97-100`), activate with `theme::GlobalTheme::update_theme(cx, ThemeRegistry::global(cx).get(name).unwrap())`, resize with `cx.simulate_resize(size(px(w), px(h)))` then draw (pattern `crates/zenith_deploy/src/dialog.rs:3723-3730`).

- Themes: `"One Light"`, `"Zenith Dark"`. Sizes: 1000×700, 1400×900, 1000×420.
- Colours come from the active theme only: `s.warning_background`, `s.warning_border`, `s.success`, `T::warn_soft(cx)` (light-aware, `tokens.rs:133`), `T::bg_field(cx)`, `Tone::colors(theme)`. Never `T::rgb(T::WARN_SOFT_2)` or `T::rgb(T::BG_FIELD)` (dark-only constants; the One Light row below fails with them). Each chunk puts its colours in one small `fn …_colours(cx: &App)` that render uses and the test asserts.
- Literal expected colours (from `assets/themes/one/one.json`, `assets/themes/zenith/zenith.json`, `crates/zenith_ui/src/tokens.rs:47,107`):

| Value | One Light | Zenith Dark |
|---|---|---|
| `s.warning_background` (banner, badge bg) | `#faf2e6ff` | `#3d3420ff` |
| `s.warning_border` (banner bottom, badge border) | `#f4e7d1ff` | `#6b5a28ff` |
| `T::warn_soft(cx)` (bold "Restricted Mode.", badge text, lock icon) | `#6b4500ff` | `#ffb866ff` |
| `s.success` (Trusted chip icon) | `#669f59ff` | `#7cbf92ff` |
| `c.background` (popover bg) | `#dcdcddff` | `#2b2d30ff` |

### Chunk 9.2 — Inline banner and status item (T2: shows security state; a banner that says "trusted" when it is not is a security bug)

- Files: NEW `crates/zenith_trust/src/banner.rs`, `crates/zenith_trust/src/status.rs`; EDIT `zenith_trust.rs` (`mod banner; mod status;`, call `banner::init(cx); status::init(cx);` in `init`), `crates/zenith_trust/Cargo.toml` (`[dependencies]` add `collections`, `project`, `workspace` is already there; `[dev-dependencies]` `assets` is already there).
- Steps:
  1. `banner.rs`: copy the wiring of `crates/zenith_external_libraries/src/banner.rs:18-49` (`observe_new::<Workspace>`, attach to every pane and on `workspace::Event::PaneAdded`, `workspace.rs:1563`). Item:
     ```rust
     pub struct RestrictedBanner {
         workspace: WeakEntity<Workspace>,
         worktree_store: WeakEntity<project::worktree_store::WorktreeStore>,
         has_item: bool,
         _subscriptions: Vec<gpui::Subscription>,
     }
     /// Projects whose banner the user closed this session (the badge stays).
     #[derive(Default)]
     struct DismissedBanners(collections::HashSet<gpui::EntityId>);
     impl gpui::Global for DismissedBanners {}
     ```
     `new`: (a) when `TrustedWorktrees::try_get_global(cx)` (`trusted_worktrees.rs:152`) is `Some(store)`, `cx.subscribe(&store, |this, _, _: &TrustedWorktreesEvent, cx| cx.emit(ToolbarItemEvent::ChangeLocation(this.location(cx))))` (event enum `trusted_worktrees.rs:232-235`, both variants); (b) `cx.observe_global::<DismissedBanners>(|this, cx| cx.emit(ToolbarItemEvent::ChangeLocation(this.location(cx))))` so a dismiss in one pane hides the banner in every pane of that project (fix 2026-12-03: emitting only from the clicked banner left the other panes' banners up). `fn location(&self, cx: &App) -> ToolbarItemLocation` (`toolbar.rs:57`): `Secondary` when `has_item`, the store is restricted (`TrustedWorktrees::has_restricted_worktrees(&store, cx)`, `trusted_worktrees.rs:157`) and the store id is not in `DismissedBanners`; else `Hidden`. `set_active_pane_item` sets `has_item = active_pane_item.is_some()` and returns `self.location(cx)`.
  2. Render: `h_flex().id("zenith-restricted-banner").debug_selector(|| "zenith-restricted-banner".into()).role(Role::Status).aria_label("Restricted Mode. Tasks, language servers and project settings are turned off until you trust this project.").w_full().min_h(px(36.)).py(px(6.)).px(px(12.)).gap(px(10.)).bg(s.warning_background).border_b_1().border_color(s.warning_border)` with: `Icon::new(IconName::Lock).color(Color::Custom(T::warn_soft(cx)))`, `Label::new("Restricted Mode.").weight(FontWeight::SEMIBOLD).color(Color::Custom(T::warn_soft(cx)))`, `Label::new("Tasks, language servers and project settings are turned off until you trust this project.")` (wraps; never truncated at 1000 px), spacer, `ZButton::ghost("zenith-banner-trust", "Trust Project…")` → `workspace.update(cx, |w, cx| w.show_worktree_trust_security_modal(true, window, cx))` (`workspace.rs:9502`), `ZButton::icon_only("zenith-banner-dismiss", IconName::Close, "Dismiss banner (the badge stays)", ZButtonVariant::Ghost)` (`button.rs:131`) → `cx.update_default_global::<DismissedBanners, _>(|d, _| { d.0.insert(store_id); })`. The kit's `on_click` gives `&mut App`; to reach `self` use `cx.listener` from the render's `Context<Self>`. The Trust button only opens the modal; it never trusts (R1).
  3. `status.rs`: `observe_new::<Workspace>` + `workspace.status_bar().update(cx, |bar, cx| bar.add_left_item(item, window, cx))` (pattern `crates/zenith_agent_review/src/status.rs:27-34`). `RestrictedStatus { worktree_store, _subscription }` subscribes to the same event with `cx.notify()`. `StatusItemView::set_active_pane_item` does nothing. Render: when restricted, `div().id("zenith-restricted-status").debug_selector(..).role(Role::Status).aria_label("Restricted Mode: this project is not trusted").child(Badge::new("Restricted", Tone::Warn))` (`badge.rs:161`); else `div()`.
- Tests (each fails before the code; literal values):

| Test | Setup | Expected |
|---|---|---|
| `test_banner_hidden_after_trust` | restricted `/dl/shop`, an open item | location `Secondary`; after `zenith_trust` → `Hidden` |
| `test_banner_dismiss_keeps_restricted` | as above, click dismiss | location `Hidden`; `has_restricted_worktrees == true` |
| `test_banner_dismiss_hides_every_pane` | two panes, dismiss in pane 1 | pane 2 banner location `Hidden` |
| `test_banner_comes_back_in_a_new_project` | dismiss in project A, open restricted project B | B's banner `Secondary` |
| `test_status_shows_only_when_restricted` | restricted, draw | `debug_bounds("zenith-restricted-status")` `Some`; after trust + draw → `None` |
| `test_banner_colours` | each theme | `(bg, border, text)` = literal table rows 1-3 |
| `test_banner_theme_and_size_matrix` | 2 themes × 3 sizes, restricted | banner bounds `Some`, `height >= 36`, `right <= viewport.width`; status badge bounds `Some` and inside the viewport |

- Gate: `cargo nextest run -p zenith_trust`; clippy `-p zenith_trust`.
- Commit: `feat(zenith_trust): Restricted Mode banner and status item`
- Reviewers (T2): Opus R1 full diff, `accessibility-engineer`.

### Chunk 9.3 — Title-bar badge, popover, trusted chip, "Trusted via" with Revoke (T2: Revoke changes stored trust)

Owner decision 2026-12-03 (option A): when a project is trusted because a parent folder is trusted (parent trust covers children: `can_trust`, `trusted_worktrees.rs:603-614`; saved parent paths join every new store at `:773-775`), the badge slot shows "Trusted via <parent>" with a Revoke button. Split into 9.3a (badge, popover, chip; no upstream beyond `title_bar.rs`) and 9.3b (Trusted via + Revoke; 1 more upstream site). Build 9.3a first; 9.3b waits for the owner's word on §10 Q8.

#### 9.3a — badge, popover, 4 s Trusted chip

- Files: NEW `crates/zenith_title_bar/src/restricted.rs`; EDIT `crates/zenith_title_bar/src/zenith_title_bar.rs` (`mod restricted; pub use restricted::restricted_badge;` and `restricted::init(cx)` in `init`, `zenith_title_bar.rs:25`), `crates/zenith_title_bar/Cargo.toml` (`menu.workspace = true` into `[dependencies]`: today it is only in `[dev-dependencies]`; `zenith_ui`, `project`, `workspace`, `zed_actions` are already there), upstream `crates/title_bar/src/title_bar.rs` (1 line).
- Steps:
  1. Upstream hook, `title_bar.rs:349` anchor (unique): `                        .children(self.render_restricted_mode(cx))` → replace with
     ```rust
                             .children(zenith_title_bar::restricted_badge(&self.project, &self.workspace, cx).or_else(|| self.render_restricted_mode(cx)))
     ```
     (`self.project: Entity<Project>` `:220`, `self.workspace: WeakEntity<Workspace>` `:223`; upstream badge `:732-770`.)
  2. `restricted.rs`:
     ```rust
     pub fn restricted_badge(project: &Entity<Project>, workspace: &WeakEntity<Workspace>, cx: &mut App) -> Option<AnyElement>
     ```
     - `None` when `!ZenithTitleBarSettings::get_global(cx).enabled` (`zenith_title_bar.rs:32`; upstream badge then renders).
     - Restricted (`TrustedWorktrees::has_restricted_worktrees(&project.read(cx).worktree_store(), cx)`): `PopoverMenu::new("zenith-restricted-popover").trigger(RestrictedTrigger { .. }).menu(move |window, cx| Some(cx.new(|cx| RestrictedPopover::new(workspace.clone(), window, cx)))).anchor(gpui::Anchor::TopRight)`. `RestrictedTrigger` is a small `#[derive(IntoElement)]` struct implementing `Clickable` and `Toggleable` (`PopoverTrigger` = `IntoElement + Clickable + Toggleable + 'static`, `crates/ui/src/components/popover_menu.rs:12-14`, `trigger` `:182`), rendering the §4 badge (bg `s.warning_background`, border `s.warning_border`, text and lock icon `T::warn_soft(cx)`) with `.debug_selector(|| "zenith-restricted-badge".into())`, `Role::Button`, `aria_label("Restricted Mode")`, `aria_expanded(open)` (`div.rs:1447`), `tab_index(0)`, `.focus_ring(T::R_BADGE, cx)` (`zenith_ui::FocusRingExt`, `focus.rs:44-47`: import the trait), tooltip `Tooltip::text("This project is not trusted")`, and `on_action(menu::Confirm)` → click.
     - Else trusted less than 4 s ago (`RecentlyTrusted`, step 4): chip `h_flex().id("zenith-trusted-chip").role(Role::Status).aria_label("Project trusted")` + `Icon::new(IconName::Check).color(Color::Success)` + `Label::new("Trusted")`.
     - Else (9.3b) trusted via a parent: the via chip. Else `None`.
  3. `RestrictedPopover` (`ManagedView` = `Focusable + EventEmitter<DismissEvent> + Render`, `crates/gpui/src/window.rs:739`): width 340, bg `c.background`, `T::shadow_popup()`, `rounded(T::R_POPOVER)`, §1 content; × marks `Icon::new(IconName::Close).size(IconSize::XSmall).color(Color::Error)`; `ZButton::primary("zenith-restricted-trust", "Trust Project…")` → `workspace.update(cx, |w, cx| w.show_worktree_trust_security_modal(true, window, cx))` (`workspace.rs:9502`) then `cx.emit(DismissEvent)`; `ZButton::secondary("zenith-restricted-manage", "Manage trust")` → `window.dispatch_action(Box::new(zed_actions::OpenSettingsAt { path: "session.trust_all_projects".into(), target: None }), cx)` (`zed_actions/src/lib.rs:149`; json path `settings_ui/src/page_data.rs:333`). `on_action(menu::Cancel)` → `DismissEvent`. Root `key_context(zenith_ui::DIALOG_CONTEXT)` + `tab_group()` + the two focus actions (9.1 deviation: on the focused root). Focus the popover handle in `new` (`window.focus(&handle, cx)`). The popover never trusts (R1).
  4. `RecentlyTrusted(HashMap<EntityId, Instant>)` global keyed by the worktree store's entity id. `restricted::init(cx)`: `cx.observe_new(|_: &mut Workspace, _, cx| restricted::subscribe_once(cx)).detach();` where `subscribe_once` (guarded by a `Subscribed` marker global) does `cx.subscribe(&TrustedWorktrees::try_get_global(cx)?, |_, event, cx| if let TrustedWorktreesEvent::Trusted(store, _) = event { record(store.entity_id(), cx); cx.spawn(async move |cx| { cx.background_executor().timer(TRUSTED_CHIP).await; cx.update(|cx| cx.refresh_windows()).ok(); }).detach(); }).detach();` (`Trusted(WeakEntity<WorktreeStore>, HashSet<PathTrust>)` `trusted_worktrees.rs:233`; `App::refresh_windows` `crates/gpui/src/app.rs:1451`). `const TRUSTED_CHIP: Duration = Duration::from_secs(4);`.
- Tests (`zenith_title_bar`, literal values, each fails first):

| Test | Setup | Expected |
|---|---|---|
| `test_badge_some_when_restricted` | restricted `/dl/shop` | `restricted_badge(..)` `Some`; draw → `debug_bounds("zenith-restricted-badge")` `Some` |
| `test_badge_none_when_trusted` | trust, `advance_clock(5 s)` | `None` |
| `test_badge_none_when_title_bar_disabled` | `zenith.title_bar.enabled = false`, restricted | `None` (upstream badge renders) |
| `test_trusted_chip_window` | trust | chip `Some` at once; `None` after `advance_clock(5 s)` |
| `test_popover_trust_opens_modal` | click `zenith-restricted-trust` | active `SecurityModal`; `has_restricted_worktrees == true` (popover did not trust) |
| `test_popover_escape_closes` | open popover, `escape` | popover gone, still restricted |
| `test_restricted_colours` | each theme | badge `(bg, border, text)` and popover bg = literal table rows 1-3, 5; chip icon = row 4 |
| `test_badge_theme_and_size_matrix` | 2 themes × 3 sizes | badge bounds `Some`, `right <= viewport.width`; open popover: bounds width 340, `bottom <= viewport.height` (1000×420 included) |

- Gate: `cargo nextest run -p zenith_title_bar -p title_bar`; clippy `-p zenith_title_bar`.
- Commit: `feat(zenith_title_bar): Restricted Mode badge with popover and trusted chip`
- Reviewers (T2): Opus R1, `security-engineer` (no click path trusts), `accessibility-engineer`.

#### 9.3b — "Trusted via <parent>" chip and Revoke (owner option A)

Verified facts (2026-12-03): the trust store has no read or revoke API for one folder. `trusted_paths` and `db_trusted_paths` are private (`trusted_worktrees.rs:174-183`); the only removal is `clear_trusted_paths` (`:551`, everything, "requires restart") behind `ClearTrustedWorktrees` (`workspace.rs:8668-8681`, clears the DB then `reload`). Saving happens only on `Trusted` events (`workspace.rs:1795-1815`) through `schedule_serialization` (`trusted_worktrees.rs:707`), and `save_trusted_worktrees` replaces the whole table (`persistence.rs:2653`, `pub(crate)`). The serialized set is the union of every store's `trusted_paths` plus `db_trusted_paths` (`:716-750`), so a revoke must remove the folder from every store on that host AND from `db_trusted_paths`, or it comes back on the next save or restart (fail-open). Language servers and loaded settings do not stop when trust is removed (`restrict`, `:441`, only marks; upstream restarts for this), so Revoke restarts Zenith.

- Files: upstream `crates/project/src/trusted_worktrees.rs` (NEW appended block, 1 site), upstream `crates/workspace/src/security_modal.rs` (grow the existing appended block), `crates/zenith_title_bar/src/restricted.rs`.
- Steps:
  1. Built in (i), `trusted_worktrees.rs` appended block: `TrustedWorktreesStore::trusted_via(&self, &Entity<WorktreeStore>, WorktreeId, &App) -> Option<TrustSource>` (the broadest saved path strictly above a visible folder worktree; `None` under `trust_all_worktrees`) and `revoke(&mut self, &Entity<WorktreeStore>, &Path, cx, serialize) -> anyhow::Result<()>` (removes the path and everything under it from every local store and from `db_trusted_paths`, re-restricts, then `schedule_serialization`). `TrustSource::path()` is what `revoke` takes (a path deeper than the one that grants the trust is `Ok` but changes nothing; revoking only ever removes trust, so a wrong path is harmless). Paths compare by components (`/dl2/x` is not under `/dl`).
  2. In the `security_modal.rs` appended block (built in (ii)):
     ```rust
     pub fn zenith_revoke_trust(worktree_store: &Entity<WorktreeStore>, path: &Path, cx: &mut App) -> Task<anyhow::Result<()>>
     ```
     It calls `revoke` with a `serialize` closure that runs `WorkspaceDb::save_trusted_worktrees` (`pub(crate)`, which is why this is upstream) and signals a `oneshot` when the save finished; the task is `Ok` only after a successful save. A refused revoke, a failed save, or a save replaced by a newer one (the old task is dropped) is `Err`. It never trusts and never restarts: the fork caller (`trusted_via::revoke`, `zenith_title_bar/src/trusted_via.rs`) restarts on `Ok` with `workspace::reload(cx)` (`workspace.rs:12463`; the clear-all handler is at `:8674`) and, on `Err`, logs and shows a toast without restarting.
  3. `restricted.rs`: in `restricted_badge`, after the 4 s chip branch: `zenith_trusted_via` is `Some(folder)` → a neutral chip trigger (`.debug_selector(|| "zenith-trusted-via".into())`, `Role::Button`, `aria_label("Trusted via <folder>")`, text `Trusted via <folder>` in `c.text_muted`, check icon `s.success`, `focus_ring`) opening `TrustedViaPopover` (340 wide, same shell as step 3): "Trusted via <folder>" (semibold), "Projects in <folder> are trusted, so this one is too." (muted), `ZButton::danger("zenith-trust-revoke", "Revoke…")`, `ZButton::secondary("zenith-trust-manage", "Manage trust")`. Revoke → `window.prompt(PromptLevel::Warning, "Revoke trust for <folder>?", Some("Projects in this folder, including ones you trusted one by one, open in Restricted Mode. Zenith restarts to turn their project features off. If you cancel the restart, project features stay on until Zenith restarts."), &["Revoke and Restart", "Cancel"], cx)`; only "Revoke and Restart" calls `zenith_revoke_trust`. `<folder>`: local paths shorten the home prefix to `~`; remote paths stay absolute (R5).
- Tests (literal paths; each fails first):

| Test | Setup | Expected |
|---|---|---|
| `test_trusted_via_parent` | trust `/dl/shop` with the parent box ticked, add worktree `/dl/other` | `zenith_trusted_via == Some("/dl")`; chip label `"Trusted via /dl"` |
| `test_no_via_when_trusted_directly` | trust `/dl/shop`, box off | `zenith_trusted_via == None`; badge `None` after 5 s |
| `test_via_is_component_wise` | trusted parent `/dl`, worktree `/dl2/x` | `/dl2/x` restricted; `zenith_trusted_via == None` |
| `test_via_none_when_trust_all` | `session.trust_all_projects = true` | `None` |
| `test_revoke_restricts_and_saves` | trusted `/dl` + `/work/p`, revoke `/dl` | `has_restricted_worktrees == true`; `fetch_trusted_worktrees()` paths == `{"/work/p"}` |
| `test_revoke_removes_children_trusted_directly` | `/dl/shop` trusted directly and via `/dl`, revoke `/dl` | `/dl/shop` restricted; DB has no path under `/dl` |
| `test_revoke_all_stores_same_host` | two projects under `/dl`, revoke from one | both restricted; next `Trusted` save (trust `/x/y`) writes `{"/x/y"}` only |
| `test_revoke_cancel_changes_nothing` | prompt → "Cancel" | still trusted; DB unchanged |
| `test_trusted_via_theme_and_size_matrix` | 2 themes × 3 sizes | chip bounds `Some`, `right <= viewport.width`; popover `bottom <= viewport.height`; chip icon = literal row 4 |

  Revoke is local only (`trusted_via::source` is `None` for a remote project). Error toast: "Could not save the revoke for ~/X, so Zenith did not restart. Projects in it are restricted for now but may be trusted again after a restart." Copy never says "every" (a single-file worktree can stay trusted).
- (ii) tests, `zenith_title_bar/src/trusted_via_tests.rs`: `revoke_confirmed_saves_then_restarts` (saved `/dl` + trusted `/x/y`, confirm: DB `{/x/y}`, restricted, restart), `revoke_cancelled_prompt_changes_nothing`, `revoke_replaced_save_is_err_no_restart` (a trust event in the same turn replaces the save), `revoke_flow_replaced_save_shows_toast_no_restart` (whole flow: a subscriber trusts `/z/w` on the revoke's own `Restricted` event, the workspace's save replaces ours: `RevokeFailed` toast, no restart), `revoke_refused_shows_toast_no_restart` (trust-all on: `RevokeRefused` toast, "Trust is set to all projects, so nothing was revoked and Zenith did not restart."), `source_is_none_for_remote` (a collab project via `mark_as_collab_for_testing`: `source` is `None` although `/dl` covers it).
- Gate: `cargo nextest run -p project -E 'test(trusted)' -p workspace -E 'test(security) + test(zenith)' -p zenith_title_bar`; clippy `-p zenith_title_bar`; `cargo check -p zenith`.
- Commit: `feat(zenith_title_bar): Trusted via <folder> chip with Revoke`
- Reviewers (T2): Opus plan check of this sub-chunk, Opus R1 full diff, `security-engineer` (revoke completeness: no path under the folder survives in memory or DB on any store of the host; save before restart), `accessibility-engineer`.

### Chunk 9.4 — Run, Debug and Rerun open the trust modal when restricted (T2: gates running project code)

- Files: EDIT `crates/zenith_title_bar/src/run.rs`. Fork code only.
- Steps:
  1. At the top of `launch` (`run.rs:371`), before `RunModel::for_project`, `model.refresh` and the `Rerun`/`Spawn` fallbacks (`:393-396`): `if is_restricted(workspace.project(), cx) { workspace.show_worktree_trust_security_modal(true, window, cx); return; }`, where `is_restricted` is fail-closed: no `TrustedWorktrees` global (store unreadable) counts as restricted, otherwise `has_restricted_worktrees(&worktree_store, cx)` (`trusted_worktrees.rs:157`). All three actions go through `launch`: `RunSelected`, `DebugSelected`, `RerunLast` (`run.rs:351-359`). `StopRun` stays ungated.
  2. `run_controls(project, compact, cx)` (`run.rs:517`) computes `restricted` the same way. `run_button` (`:611`) gains a `restricted: Option<&'static str>` param (the sentence is both the tooltip, instead of `crate::action_tooltip(title, ..)`, and the aria label); the `.debug_selector(|| id.into())` sits on the `div` wrapping each button in `run_controls`; when restricted pass `"Run is off in Restricted Mode. Trust the project to enable it."` for `zenith-run` and `"Debug is off in Restricted Mode. Trust the project to enable it."` for `zenith-debug`. Buttons stay enabled (the click opens the modal).
- Tests (literal; each fails first):

| Test | Setup | Expected |
|---|---|---|
| `test_run_selected_opens_trust_modal_when_restricted` | restricted, dispatch `RunSelected` | active `SecurityModal`; `RunModel::is_running == false` |
| `test_debug_selected_opens_trust_modal_when_restricted` | restricted, `DebugSelected` | same |
| `test_rerun_last_opens_trust_modal_when_restricted` | restricted, `RerunLast` | same; no `Spawn` modal |
| `test_run_selected_runs_when_trusted` | trusted | no `SecurityModal` |
| `test_run_tooltip_when_restricted` | restricted / trusted | tooltip text literal above / `"Run"` |
| `test_run_gate_theme_and_size_matrix` | 2 themes × 3 sizes, restricted | `debug_bounds("zenith-run")` and `("zenith-debug")` `Some`, inside the viewport; click `zenith-run` → active `SecurityModal` |

- Gate: `cargo nextest run -p zenith_title_bar`; clippy `-p zenith_title_bar`.
- Commit: `feat(zenith_title_bar): Run and Debug open the trust prompt in Restricted Mode`
- Reviewers (T2): Opus R1, `security-engineer` (every launch path gated, fallback dispatches included).

### Chunk 9.5 (optional, owner Q1) — Shrink the upstream diff in `security_modal.rs`

- Restore lines 98-323 of `security_modal.rs` to the upstream body (`git show <last upstream merge base>:crates/workspace/src/security_modal.rs`), keeping the hook line and the appended block. Keep `settings_review_text` (:207) and `vertically_centered` when restoring. Only with the owner's "go" (Q1 still open): it changes what users see when `zenith_trust` is compiled out.

## 6. Upstream hooks

| File | Anchor | Inserted | Why not in a fork crate |
|---|---|---|---|
| `crates/workspace/src/security_modal.rs` | after the `restricted_paths.is_empty()` early return in `render` | 1 statement: call `SecurityModalRenderer` if set | The modal type is found by type in `workspace.rs`; its render is the only seam |
| `crates/workspace/src/security_modal.rs` | end of file | appended block: `SecurityModalRenderer` global + `zenith_*` accessors (104 lines as built) + 9.3b `zenith_revoke_trust` | Private fields and methods are only reachable from the same module |
| `crates/project/src/trusted_worktrees.rs` (9.3b) | end of file | appended `impl TrustedWorktreesStore { zenith_trusted_via, zenith_revoke }` | `trusted_paths` / `db_trusted_paths` are private; no per-folder read or revoke exists |
| `crates/title_bar/src/title_bar.rs` | `.children(self.render_restricted_mode(cx))` (line 349) | replaced by `zenith_title_bar::restricted_badge(..).or_else(..)` | Badge sits inside upstream's title-bar section |
| `Cargo.toml` (root) | `members`, after `"crates/zenith_todo",` | `"crates/zenith_trust",` | new crate |
| `Cargo.toml` (root) | `[workspace.dependencies]`, after `zenith_todo = …` | `zenith_trust = { path = "crates/zenith_trust" }` | new crate |
| `crates/workspace/src/tasks.rs` (9.4b, site 7) | after the save step in `schedule_resolved_task_internal` (~`:137`) | 1 line: `workspace.zenith_run_gate(window, cx)?;` | Every task route (Spawn, Rerun, runnables) ends here |
| `crates/debugger_ui/src/debugger_panel.rs` (9.4b, site 8) | top of `start_session` | 3 lines: `if workspace::security_modal::zenith_refuse(..) { return; }` (rustfmt split it) | Every debug start (F4, start modal, rerun) ends here |
| `crates/debugger_ui/src/session/running.rs` (9.4b, site 9) | `rerun_session`, before the scenario `take()` | 3-line hook + appended `zenith_refuses_rerun` block: `workspace::security_modal::zenith_refuse(..)` gate, only when the scenario has a build task | A refusal keeps the scenario, so a rerun after re-trust rebuilds. Plain restart of a running session stays ungated (Q2) |

Total: 5 sites (the appended block counts as one); 6 with 9.3b; 9 with 9.4b (the `ZenithRunGate` block is appended to `security_modal.rs`, an already counted site). Upstream-PR candidate (plan 16 A2): a generic `SecurityModal` render override.

## 7. Visual acceptance

Owner, app on Zenith Dark. Open a folder never opened before (e.g. copy a project to `~/Downloads/test-trust`). Compare with `14-trust-and-restricted.png`:
1. Window dims; modal 560 px, amber tile with lock icon, "Trust this project?", grey path chip with `~/Downloads/test-trust`.
2. Body sentence and three bullets with small amber icons and grey sub-lines; text matches §1 exactly.
3. Checkbox row on a darker card with "Parent folder" amber badge.
4. Footer: "Stay in Restricted Mode ⌃⌘S" (outline) and "Trust and Continue ↵" (solid blue). No Learn more.
5. Keys: Tab moves checkbox → Stay → Trust with a 2 px blue ring; Space ticks the checkbox; Esc closes and the project stays restricted; reopen with ⌃⌘S; Enter trusts.
6. Restricted: amber "Restricted Mode" badge in the title bar; Tab to it shows a ring; Enter opens the popover (340 px, three × rows, Trust Project… / Manage trust); Esc closes it.
7. Amber strip under the tabs with "Restricted Mode." in bold; × hides the strip, the badge stays.
8. Status bar left shows the amber "Restricted" badge.
9. Hover Run in the title bar: tooltip "Run is off in Restricted Mode…"; click opens the trust modal.
10. Trust: badge, strip and status badge go away; a green "✓ Trusted" chip shows for about 4 s, then hides.

## 8. Risks and pitfalls

- R1. **Fail-open by accident.** Any new click path must call `zenith_trust` or `zenith_stay`; never call `TrustedWorktrees::trust` directly from fork code. Esc must map to stay, never trust. Reviewer checks.
- R2. **Startup or render panic** if the renderer global is set but `zenith_ui::init` did not run (kit actions in `zenith.json`). `zenith::init` calls both; keep `zenith_ui::init` first (UI-01 D7).
- R3. **Re-entrancy**: the renderer runs inside `SecurityModal::render`; do not `update` the `SecurityModal` entity from inside render (use `cx.listener`). Do not read the `Workspace` entity in render (the workspace may be mid-update when the modal re-renders).
- R4. **Title-bar hook**: `restricted_badge` takes `&mut App`? `TitleBar` render has `&mut Context<TitleBar>`, which derefs to `App`; pass `cx` directly. Keep the `or_else` fallback so the upstream badge still shows when `zenith.title_bar.enabled` is false.
- R5. **Remote projects**: `zenith_paths` adds the host; do not shorten remote paths with the local home (upstream's `home_dir` already resolves the remote home, `workspace.rs:9626-9637`).
- R6. **Merge pain**: the 115 fork lines in `security_modal.rs` stay until 9.5. The hook line sits right after an upstream early return; if upstream moves it, re-place the hook after the new empty check.
- R7. `TrustedWorktrees` global may be missing in tests that do not call `trusted_worktrees::init`; every fork call uses `try_get_global` and treats "missing" as "not restricted" only for display (never for gating).

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer (gpui-ui-engineer) on Zenith, a Zed fork. Repo: /Users/radiustheme/GithubRepos/zenith.
Create branch ui/09-trust-restricted from ui/00-design-tokens (after UI-00 and UI-01 are merged).
Follow ONLY project-docs/plan/ui/UI-09-trust-restricted.md.
Do chunk 9.1 now; repeat this prompt for 9.2, 9.3, 9.4, one chunk per session. Chunk 9.5 only on the owner's word.
This is a T2 (security) change: do not change what gets trusted; every trust goes through SecurityModal::zenith_trust.
Fork rules:
- New code in crates/zenith_trust and crates/zenith_title_bar (GPL-3.0-or-later).
- Upstream files: ONLY the 5 sites in §6, exactly as written. Nothing else in crates/workspace or crates/title_bar.
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Never delete, skip or weaken a test. Never push. Commit with git commit --only <paths>.
- If an API in the plan does not compile, or a module is private where the plan says pub, stop and report the exact error; do not add more upstream lines.
Gates (run unpiped, report each exit code):
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zenith/target
df -h ~   (stop if < 30 GiB free)
cargo check -p zenith (after every commit) ; cargo nextest run <crates the chunk names> ; cargo clippy <same crates> --tests -- -D warnings
Report: first line DONE|PARTIAL|BLOCKED; files changed (mark upstream files); each gate command with exit code; tests added and which fail without the change;
screenshots the owner must take (§7 items for this chunk).
```

## 10. Open questions for the owner

1. **Restore upstream's modal body** (chunk 9.5) once the Zenith renderer ships? Recommendation: yes; it removes ~110 fork lines from a hot upstream file.
2. **Learn more URL.** No Zenith docs page exists. Recommendation: hide the link until a page in `project-docs` is published; then add a constant URL.
3. **Save error state** ("settings.json is read-only"): trust is stored in the app database, not settings.json, and a failed save is only logged. Recommendation: drop this state; if wanted later, surface DB save failures as a toast (UI-18).
4. **ANSWERED 2026-12-02 (see Verification).** **Bullet claims**: "Composer scripts" and "agent hooks (.claude/settings.json)" must really be blocked in Restricted Mode. Recommendation: the security-engineer verifies each before merge; any claim not backed by code is removed from the dialog, not added to the code here.
5. **ANSWERED: accept.** **Initial focus** on the dialog root (Enter trusts) instead of a ring on Trust and Continue (D6). Recommendation: accept.
6. **ANSWERED: keep upstream's position.** **Badge position**: upstream puts it at the left after the app menu; the board shows it at the right before Run. Recommendation: UI-02 decides the title-bar layout; this plan keeps upstream's position.
7. **Status text**: board windows show plain "Restricted Mode", the states card shows an amber "Restricted" badge. Recommendation: the badge (more visible, not colour alone because it has text).
8. **9.3b upstream cost** (owner option A, 2026-12-03): "Trusted via" + Revoke needs one more upstream site (appended block in `trusted_worktrees.rs`, ~50 lines) and a Revoke that restarts Zenith (language servers and loaded settings do not stop otherwise). Revoke also untrusts projects inside the folder that were trusted on their own (fail-closed). Recommendation: accept both; build 9.3a first.

## Chunk 9.1 status + deviations (2026-12-03)

Built on `ui/09-trust-restricted`: render hook + appended block in `security_modal.rs`, new crate `zenith_trust` (`modal.rs`), umbrella feature `trust`. MUST 1 fixed: `zenith_set_trust_parents` refills the scope input; `test_parent_checkbox_refills_after_path_change` fails without it (sabotage-proven, as are the Esc, Enter, toggle, Tab-order and draw tests). Owner visual check (§7 items 1-5) is still open. 9.2 to 9.4 not started.

Deviations from the chunk text:

- Key context and Tab: the focused node is the dialog root, so `ZenithDialog`, `tab_group()` and the two focus actions sit on the ROOT (`key_context` = `SecurityModal` + `ZenithDialog`), not on the inner container (the Tab binding would never match with focus on the root; the Tab-order tests failed that way first).
- Crate deps: `theme` and `menu` added; `project`, `settings`, `util`, `zed_actions` left out of `[dependencies]` (unused until 9.2+). `util` is a dev-dependency (`path!`).
- Upstream in `security_modal.rs`: a 3-line hook (one statement; rustfmt split it) + the appended block, 104 lines since R2b added `zenith_trust_scope_paths` (107 added lines in all). Root `Cargo.toml` 2 lines. Total sites unchanged: 5 planned, 4 touched in 9.1 (`title_bar.rs` is 9.3).
- Checkbox row: the box carries the accessible name ("Trust all projects in <path>, parent folder"); the text beside it is a clickable label that toggles it. Badge text is "Parent folder" (no warning glyph; the amber tone plus text is not colour alone).
- Path list keeps upstream's scrolling behaviour with `overflow_y_scroll` but no scrollbar (upstream's scroll handle is private). R2: with more than 3 folders it is a tab stop (first, before the checkbox) and Up/Down scroll one row.
- Bullet 3 sub-label names `.zed/settings.json` only when the project has a legacy `.zed/` folder (plan D5, the fork's existing legacy notice).
- Extra tests beyond the plan: `test_toggle_action_stays_restricted`, `test_tab_reaches_stay_before_trust`, `test_tab_reaches_trust_last`, `test_escape_on_trust_button_stays_restricted`. `test_paths_are_tilde_shortened` is covered by the literal `zenith_paths` assertion in `test_zenith_renderer_draws_modal`.
- Bullet text is exactly §1 / D5. Code backing seen while building: all non-editorconfig local settings kinds (settings, tasks, debug) wait for trust (`project_settings.rs:1471-1496`), LSP start is gated (`lsp_store.rs:540`), agent worktree checks use `can_trust` (`agent.rs:1254`, `:4319`). The security reviewer still owns the per-bullet check.

### Chunk 9.1 review round 1 (R2, 2026-12-03) — fix commit `fix(zenith_trust): 9.1 review round 1`

Only `crates/zenith_trust` changed; `security_modal.rs` untouched.

- Path list: `Role::List` "Folders to trust", rows `Role::ListItem` labelled with the path, rows wrap (`min_h` 24, never truncated); keyboard scroll as above (focus + `ScrollHandle` kept in `window.use_keyed_state`).
- Root `aria_description` = body + "Press Enter to trust, Escape to stay in Restricted Mode."; bullets are a labelled list, each item named "title. sub-line".
- Checkbox hidden (and no "Parent folder" badge) when the parent of any listed folder is the home folder (`~`, also the local home path before the modal has learned it), the filesystem or a drive root, or `/Volumes/<name>`. Unparseable counts as broad. Hiding is the safe side; with the box gone the first Tab lands on Stay.
- Wording (owner-approved): bullet 3 = "Project settings, Zed Agent skills and project MCP servers are ignored"; body gains "Formatting can still run a project's own Prettier." ("Zed Agent" is the one allowed use of the name.)
- `theme` moved to dev-dependencies.
- R2b (owner approved one upstream accessor): `SecurityModal::zenith_trust_scope_paths` (17 lines, inside the appended block) returns the parents `trust_and_dismiss` inserts for the ticked box (parent of every non-file restricted folder), deduplicated, sorted, `~`-shortened. With several projects the checkbox reads "Trust all projects in ~/Sites, ~/Downloads". The broad-folder hide (`~`, `/`, drive root, `/Volumes/<x>`, local home) now tests these scope folders for one or many projects. Note: the modal lists single-file worktrees only when no folder is restricted, so a file never mixes with folders; a files-only modal keeps the generic "Trust all single files" text and trusts no extra folder.
- Not done by decision: Enter debounce, light-theme colours, key-hint derivation.

### Chunk 9.1 review round 2 (R3, 2026-12-03) — fix commit `fix(zenith_trust): 9.1 review round 2, no whole-filesystem or all-users scope`

Only `crates/zenith_trust/src/modal.rs` changed; zero upstream edits.

- A project opened at `/` or `C:\` (no parent, empty scope-folder list, label falls back to the project) no longer gets a checkbox: `scope()` returns `None` for a single project with no scope folder, and also runs `folder_is_broad` on the single-project label.
- `folder_is_broad` also treats any ANCESTOR of the home folder as broad (`/Users`, `/home`, `C:\Users`: every account's home), compared component-wise with either separator (`/Users2` is not an ancestor of `/Users/me`). The check uses the local home folder (`std::env::home_dir`).
- Enter and the Trust button go through `trust()`: if the box is ticked but `scope()` is `None` (not on screen), it is unticked first, so a hidden scope is never trusted. Nothing mutates in render.
- Still open (owner decides; needs another upstream line): the modal's own home folder for REMOTE projects is private, so an ancestor of a remote home (`/home`) is not detected; the local home is only a fallback.

## Chunk 9.2 status + deviations (2026-12-11)

Built in `c6e08d5af2` (local): `zenith_trust/src/{banner.rs,status.rs,restricted_tests.rs}`, one fork-only line in `crates/zenith/src/status_order.rs` (badge first on the left). No upstream lines. Opus code review PASS (no MUST), security review ship (no findings). 13 new tests, all sabotage-proven. Owner visual check (§7) still open: never rendered.

Deviations from the chunk text (code wins):

- State: no stored `has_item` bool (the pane draws its toolbar only with an active item, `pane.rs:4623`); `location()` reads `has_restricted_worktrees` each time. `show_worktree_trust_security_modal` is `workspace.rs:9506`.
- The `WorktreeStore` subscription reacts to `WorktreeAdded/Removed/Released` only (the only events that change the answer; reviewer checked). Needed because removing the last restricted folder emits no trust event.
- Dismissal clears when a new restricted folder appears (Q9). Status badge is not hideable (`hide_setting` None) and not clickable (Q11).
- Banner role is `Group` (label "Restricted Mode"), the badge is `Role::Status`; Warning icon and a primary "Trust…" button replace the plan's Lock icon and ghost "Trust Project…" (wording is the builder's; owner to confirm copy).
- A project with no open tab shows only the badge (toolbar needs an active item). Collab guests see neither (upstream never tracks trust for guests); accepted by security review.
- Test matrix uses One Dark/One Light at 640x500 and 360x480, not Zenith Dark / 1000x420. Dev-dep `recent_projects` (test-support) is required for the gate to compile (E0004 otherwise); the reviewer called it unused, so do not remove it without running the gate.
- Open: no named action/keybinding for dismiss; banner text colour contrast checked in One Dark/One Light only, not Driftwood.

## Chunk 9.3a status + deviations (2026-12-11)

Built in `2d12306028` (crate) and `b48a025ff2` (the one upstream hook, `title_bar.rs:349`), R1 fixes in the commit after them (local, unpushed). Only `crates/zenith_title_bar/src/restricted.rs` plus one `assets/keymaps/zenith.json` block (Space on the badge). No `trusted_worktrees.rs` edit, no Revoke, no "Trusted via" (9.3b).

Deviations from the chunk text (code wins):

- `Anchor::TopLeft`, not `TopRight`: the badge sits at the left edge, so TopRight pushes the popover off or back to the window edge (a test with the badge 80 px in fails on TopRight).
- State is `RecentlyTrusted(HashMap<EntityId, Task<()>>)`, not `Instant`s: the `Task` is the 4 s timer (`background_executor().timer`, so tests use `advance_clock`); a second trust replaces the entry and cancels the old timer. No `Subscribed` marker global: each `Workspace` subscribes in `observe_new` and records only its OWN worktree store on `Trusted` (the subscription dies with the workspace).
- `restricted_badge(project, workspace, cx: &App)` (not `&mut App`); `slot()` is the single decision point and reads `zenith.title_bar.enabled` only after a branch matched.
- Tooltip is `Tooltip::with_meta("Restricted Mode", ToggleWorktreeSecurity, "This project is not trusted")` so it shows the binding, not `Tooltip::text`.
- Popover focus: `PopoverMenu` focuses the root, an `on_focus` listener forwards to the Trust button (`trust_focus`); the view takes no `window.focus` of its own. Width is `340/16 rem`, `max_h` is the viewport minus 64 px; only the intro-and-list area (`zenith-restricted-scroll`, `overflow_y_scroll`) scrolls, the button row (Trust Project…, Manage trust) stays outside it and always in view.
- Test-only `#[cfg(test)] OpenPopover` global: the test platform runs no frame request, so `PopoverMenu`'s two next-frame hops never focus the popover; tests focus it through this handle. Real-app focus-on-open is therefore only owner-checked.
- R1 (a11y): intro is a `Role::Label` div, the rows a `Role::List` of `Role::ListItem`; Space opens the badge (`ZenithRestrictedBadge` key context); Esc on a closed badge focuses the centre pane (`Workspace::focus_center_pane`); intro text is `readable_on(text_muted, background)`; contrast and size matrices cover One Dark, One Light, Zenith Dark and Driftwood (focus ring on `title_bar_background` is >= 3:1 in all four, no `focus_ring_on` variant needed). The test platform builds no accessibility tree, so roles are checked by row presence plus a source guard, not by reading the tree.

Known gaps and owner questions:

- The "Trusted" chip is `Role::Status` but is likely NOT announced: gpui has no live-region API. Needs a lead decision (a gpui hook, or a toast/announcement).
- The chip also shows after trust that did not come from the popover or dialog: a git worktree opened under a trusted folder, `auto_trust_all` (`session.trust_all_worktrees`) and remote trust events. Owner to confirm that is wanted.
- R2: the popover now has a fourth list row with a warning icon, "Not disabled: formatting can still run a project's own Prettier or other project-local tools" (the dialog's `BODY` says the Prettier part, `modal.rs:16`); the "or other project-local tools" wording is the builder's. The tasks row still names only `.zenith/` (fails safe: the dialog is one click away). Owner to confirm the copy ("Zed Agent skills" per the plan).
- Owner VoiceOver steps (a11y review): (1) Tab to the badge: it is read as a button, "Restricted Mode", collapsed. (2) Space and Enter both open it; focus lands on "Trust Project…"; the dialog reads "Restricted Mode", the intro line, then a list of four items (the fourth starts "Not disabled"). (3) Tab and Shift-Tab cycle Trust, Manage trust and wrap; Esc closes and returns to the badge. (4) With the popover closed, Esc on the badge moves to the editor. (5) After trusting, check whether "Trusted" is announced (expected: not). (6) Repeat in Zenith Dark, Driftwood and One Light, and in a short window (the list scrolls, the two buttons stay in view).
- Visual check (§7) still open: the badge, popover and chip were never rendered in the app.
- R2 (Opus review of R1): the badge's Esc handler (focus the centre pane) exists only while the popover is closed (`.when(!open, ..)`), so Esc with the popover open never also refocuses the editor; the buttons moved out of the scrolling area (see Popover focus above); the focus-ring test calls `zenith_ui::focus::ring_accent` (made `pub`, no behaviour change) instead of a copy of its formula.

## Chunk 9.3b (ii) status + deviations (2026-12-12)

Built: `zenith_revoke_trust` (security_modal.rs end block, upstream site unchanged at 6) and `zenith_title_bar/src/trusted_via.rs` (`source`, `via_label`, `revoke`). No chip or popover yet: (iii) calls `trusted_via::revoke` (the module is `allow(dead_code)` outside tests until then).

Deviations from the chunk text (code wins):

- Names are `trusted_via` / `revoke` + `TrustSource`, not `zenith_trusted_via` / `zenith_revoke`; `revoke` takes `&Path` and a `serialize` closure, and has no restart inside.
- `zenith_revoke_trust` returns `Ok` only once the save ran and succeeded; the restart happens in the fork flow, not upstream.
- Prompt is `window.prompt` (Warning, "Revoke and Restart" / "Cancel"); Esc cancels. The restart is `workspace::reload`, so `confirm_quit` or a dirty buffer can still let the user cancel the restart.
- Tests cannot seed the database directly (`save_trusted_worktrees` is `pub(crate)`): they trust `/x/y` through the store and advance the clock past the 200 ms throttle, which saves `{/dl, /x/y}`.
- The replaced-save case is tested on `zenith_revoke_trust` and through the whole flow (a `Restricted` subscriber trusts another path during the revoke, so the workspace's `Trusted` save replaces ours).
- Refused vs not saved: the flow reads `trust_all_worktrees` when the task is `Err`; on it the toast is `RevokeRefused` ("nothing was revoked"), otherwise `RevokeFailed` ("may be trusted again after a restart"). The store refuses only under trust-all for the local store and absolute path the flow always passes.
- Remote guard is tested with a collab project (`mark_as_collab_for_testing`); a real SSH remote project is unverified.
- Test save waits use `workspace::SERIALIZATION_THROTTLE_TIME` plus 50 ms.

Risks:

- `save_trusted_worktrees` clears the table, then inserts (not transactional): a failed or cancelled save can leave the table empty until the next save. That fails closed (everything restricted after a restart).
- A concurrent trust event replaces our pending save. We then report `Err` and skip the restart although the replacing save persists the revoke; the toast says "may be trusted again".
- Revoke does not stop running language servers or applied project settings; the restart does. If the user cancels the restart (`confirm_quit`, dirty buffers), the project shows Restricted but features stay on until a restart (the prompt says so).
- A single-file worktree under the folder can stay trusted while any other path is trusted (`can_trust`); the copy avoids "every".
- Low-confidence race (security review): `save_trusted_worktrees` clears then inserts, not in one transaction, so a just-dropped older save (cancelled but already running on the background executor) could re-insert `/dl` after our clear, in a window of about 200 ms. Upstream fix: one transaction. Not reproduced.
- The window can close between the save and `reload`: negligible (the revoke is already saved, the next start is restricted).
- Visual check still open (no UI in (ii)); the prompt rendering is the platform's.

## Chunk 9.3b (iii) status + deviations (2026-12-12)

Built: the "Trusted via ~/X" chip and its Revoke popover, in `zenith_title_bar/src/restricted.rs` only (no upstream edit, no keymap change, no new dependency). `trusted_via` is no longer `allow(dead_code)`. 9.3b is complete in code; visual check and the owner's VoiceOver pass are open.

Deviations from the chunk text (code wins):

- `Slot` gains `Via(TrustSource)` (no longer `Copy`). Order Badge, then 4 s Chip, then Via, so Via is hidden while anything is restricted and during the "Trusted" chip, and appears when the chip ends. `slot()` reads `trusted_via::source` live on every render (nothing cached); it is `None` for remote, trust-all, a path trusted directly and a single-file worktree.
- The chip reuses `RestrictedTrigger` (`Kind::Restricted | Kind::Via(folder)`): same Space/Enter, Esc-to-centre-pane when closed, tab stop and focus ring; only the look, aria label ("Trusted via ~/X") and tooltip ("Trusted because ~/X is trusted") differ. The look is an outline chip, no wash: text is `readable_on(text_muted, title_bar_background)`, the check icon is the success colour made 3:1 on the title bar (`via_colours`). Max width 16 rem, single line with an ellipsis; the full folder is in the tooltip and the label.
- The popover frame is shared: `popover_shell` (dialog role, `DIALOG_CONTEXT`, Tab group, Esc and click-outside close, 340 px, height capped), used by `RestrictedPopover` and the new `TrustedViaPopover`. Focus starts on "Revoke…" (tab 0), then "Manage trust" (tab 1). Popover id `zenith-trusted-via-popover`, anchor `TopLeft`.
- Revoke… emits `DismissEvent` first, then reads `trusted_via::source` again (live) and calls `trusted_via::revoke` (prompt "Revoke and Restart" / "Cancel"). Nothing is revoked, saved or restarted before the answer. If the covering folder vanished meanwhile, the click only closes.
- Copy is in `ViaCopy` (one place for chip, tooltip, title, body); it never says "every".
- Tests are in `restricted_tests.rs` (they need its host and keymap helpers) and `trusted_via_tests.rs` (`via_label_shortens_home`). The matrix covers One Dark, One Light, Zenith Dark and Driftwood at 1000x700, 640x500 and 1000x200 with a long folder with spaces (the label must stay one line inside the chip).
- The test platform builds no accessibility tree: roles are proven by selector presence plus a source guard (`via_roles_are_in_the_source`). Real-app focus-on-open (PopoverMenu's next-frame hops) is test-simulated through `OpenViaPopover`, as in 9.3a.
- The two-button tab order cannot be told apart from its reverse (a two-element cycle); the tests prove the stops exist, the wrap, Shift-Tab and the initial focus on Revoke….

Owner VoiceOver steps: (1) Tab to the chip: read as a button "Trusted via ~/X", collapsed. (2) Space or Enter opens it; focus lands on "Revoke…"; the dialog reads "Trusted via ~/X" and the body line. (3) Tab and Shift-Tab cycle Revoke… and Manage trust; Esc closes and returns to the chip. (4) Revoke… closes the popover and the system confirmation appears; Cancel changes nothing. (5) With the chip closed, Esc moves to the editor. (6) Repeat in Zenith Dark, Driftwood and One Light.

Visual check (§7) still open: chip and popover never rendered in the app. `cargo run`, open a project under a saved trusted folder (trust a parent with the box ticked, wait 4 s), screenshot the chip and the open popover.

### Chunk 9.3b (iii) review round 1 (2026-12-12)

- Revoke has a command: `zenith_title_bar::RevokeTrustedVia` (`trusted_via.rs`, no default keybinding, palette only). It is registered per workspace in `restricted::init`, reads the covering folder live and calls `trusted_via::revoke` (which prompts); with no covering folder it does nothing. The popover's "Revoke…" closes the popover and dispatches it.
- Stale title: the popover keeps the `TrustSource` it opened with. If the live source differs when "Revoke…" is pressed, nothing is asked and the popover closes (the chip names the new folder). A popover whose folder vanished altogether cannot be clicked: the chip, and so the popover, leaves the tree on the next frame, so that case is covered by the action's own "no source, no prompt" test.
- A single-file worktree under a trusted folder shows no chip (`single_file_under_trusted_folder_has_no_via_chip`; sabotaged with the upstream `is_single_file` guard in `trusted_via` removed).
- A failed or refused revoke now also focuses the centre pane after the toast, so focus is not left on a chip that flips to the badge.
- Both chips carry the tooltip text as `aria_description`; both use `min_h` (not a fixed height). The via popover body scrolls (`zenith-trusted-via-scroll`), the buttons stay below it (`via_long_body_scrolls_buttons_stay`). Not done: a `ui_font_size` row in the matrix (needs a font-size settings path per theme; left for the owner's visual pass).
- Keyboard: the chip is reached with F6 (region navigation into the title-bar toolbar) from the editor; Tab only steps between the title bar's controls. Esc on a closed chip focuses the editor.
- Multi-root: only the first covering folder is named. After Revoke and Restart another root can still be trusted (by its own saved path or another folder); the chip then names that one, or the badge shows if a root is restricted.

## Chunk 9.4 status + deviations (2026-12-12)

- Built in `3e015e3380`, `crates/zenith_title_bar/src/run.rs` only. `launch` (the one path of `RunSelected`, `DebugSelected`, `RerunLast`) calls `refuse_if_restricted` first, and again after the refresh and task contexts land (a worktree can turn restricted meanwhile). `StopRun` stays ungated.
- Fail-closed: `is_restricted` treats a missing trust store as restricted (it logs a warning and opens the modal), not as trusted; the plan text above said `has_restricted_worktrees` directly, which would have run everything without a store.
- Restricted buttons stay enabled; the click opens the modal. Tooltip is the plain sentence for `zenith-run`, `zenith-debug` and (R1) `zenith-rerun`; the same sentence is the button's aria label. `zenith-stop` is untouched.
- Review round 1 fixes: test that a restricted click stops at the first gate (a test-only counter where the refresh starts; fails with the first gate removed); hover tests that the tooltip text the button builds is the restricted sentence or "Run"/"Debug"/"Rerun" (the test platform has no accessibility tree and its tooltip glyphs are unreadable, so the tests check the text that the helpers `named`, `restricted_tip` and `action_tip` record and apply from one variable each: the aria label at the point it is applied, the tooltip text when hover shows it; neither proves the drawn pixels); the race test is renamed `test_a_worktree_restricted_between_the_click_and_the_refresh_is_gated` (it restricts the worktree after the click, it does not add one).
- Not seen in the running app: no bundle check yet. Owner step: open a project never trusted, click the run triangle, expect the trust modal and no task started; hover the triangle for the tooltip; Trust, click again, the task runs.

## Chunk 9.4b status + deviations (2026-12-12)

Built. Closes the hole the 9.4 security review found: upstream task and debug routes ran project code while restricted.

- Gate: a fn-pointer global `ZenithRunGate` in the appended block of `crates/workspace/src/security_modal.rs` (no new upstream site for it), registered by `zenith_trust::init` (`crates/zenith_trust/src/run_gate.rs`). No gate registered (upstream tests, `trust` feature off) = upstream behaviour.
- Sites 7 and 8: `tasks.rs` 1 line (`workspace.zenith_run_gate(window, cx)?;` after the save step; a refusal falls to the existing cancelled branch) and `debugger_panel.rs` `start_session` 3 lines. Upstream sites now 9 (see Owner decisions below).
- Fail-closed: no trust store counts as restricted. The modal is shown through `window.defer` so the workspace is not updated re-entrantly.
- Deviation: the helper is `zenith_refuse`, not `zenith_refuse_run` (the longer name made rustfmt split the line).
- Copy: banner "Restricted Mode: tasks, debugging and project language servers are off until you trust this project."; modal bullet 1 "Tasks and debug sessions do not start".
- Tests: 16 in `crates/zenith_trust/src/run_gate_tests.rs` (the 15 planned plus a trusted debug control).
- Owner Q1-Q4 accepted (2026-12-12): a scratch file outside the project is refused while restricted; restart of a running debug session and child sessions are not gated (started while trusted); `trust` feature off = ungated; collab guest and vim `:!` are not gated.
- Known risk: a refused task still enters task history (upstream records history before the gate); a rerun from history is gated.
- Open: popover copy in `crates/zenith_title_bar/src/restricted.rs` still says "Tasks and debug configurations"; owner confirm open. Not seen in the running app.

### Review round 1 (Opus code + security, 2026-12-12)

No MUST and no exploitable bypass found.

- Tests: 16. The open-dialog test was removed: a guard against toggle-closing the modal was a no-op because `SecurityModal::on_before_dismiss` returns `Dismiss(false)`, so the guard and its test were dropped. The save-step, invisible-worktree and rerun tests were strengthened and sabotage-proven (each fails with the fix removed). Round 2: the invisible-worktree test now uses a directory worktree (a single-file worktree is auto-trusted once any folder is trusted, which hid the check); the partial-trust test is renamed `a_partly_trusted_project_with_an_invisible_worktree_is_refused`. Round 2 review: no MUST.
- Gates after the last edit: nextest 671 pass; clippy and `cargo check -p zenith` exit 0.
- Owner decisions (2026-12-12):
  - (a) APPROVED and built: 9th upstream site, `crates/debugger_ui/src/session/running.rs` `rerun_session`, 3-line hook calling an appended `zenith_refuses_rerun` block. It gates before the scenario `take()` only when the scenario has a build task, via `workspace::security_modal::zenith_refuse`. A refusal now keeps the scenario, so after re-trust the rerun rebuilds. `rerun_session_with_a_build_task_is_refused` extended (refuse, trust, rerun again => a new session); sabotage (hook removed) fails it at runtime. Plain restart of a running session stays ungated (Q2). Gates after the last edit: nextest 671 pass, clippy and `cargo check -p zenith` exit 0.
  - (b) ACCEPTED, not built: no re-check after the PID picker/save step (~1217-1225), unlike `tasks.rs`. Not exploitable: it needs the user to revoke trust or add an untrusted folder during the wait.
- Lower confidence, unconfirmed upstream trust-model items (not verified against upstream by this review):
  - Single-file auto-trust (`trusted_worktrees.rs` ~599-616) lets a file dragged into a trusted window offer that folder's `package.json` scripts or cargo `build.rs`.
  - Task context building (`cargo metadata`, `rust.rs` ~1230) runs before the gate.
