# Zenith UI Redesign — Session Handoff (Wave 1 Complete)

## 1. Current Goal & Scope

- **Objective**: Implement the Zenith UI redesign plans in `project-docs/plan/ui/` on branch `ui/00-design-tokens` (branched off `develop`), pushing verified commits to `origin/ui/00-design-tokens` without merging into `develop`.
- **Completed Milestone**: **Wave 1 (`UI-00` through `UI-07`)** is complete except for **UI-07 Chunk 7.2** (blocked by an upstream test assertion).
- **Resolved Owner Decisions**:
  - Keep **Driftwood** as the default dark theme (`UI-00` Chunk 0.3 skipped; `Zenith Dark` and `Zenith Dark High Contrast` are bundled).
  - Follow all plan `§10` recommendations (status-bar navbar kept, hide edit-prediction/search/active-language status buttons by default, 40 px title bar, per-project badge colours, `⇧⎋` closes active dock inside `Dock` context, hide project name `< 700 px`, monochrome menu icons, `Replace in Files…` in folder menu, `"Close Others"` → `"Close Other Tabs"`).
  - Never delete, skip, or weaken existing upstream tests; stop and report if an upstream test fails on a changed constant.

## 2. Completed Actions

All 31 commits on `ui/00-design-tokens` ahead of `origin/develop` are pushed (`ddf7dae787` at HEAD):

- **UI-00 (Design Tokens & Theme)**: `81ca9e5181`, `d7d9db0357` — `crates/zenith_ui` tokens/theme tests; bundled `Zenith Dark` and `Zenith Dark High Contrast`.
- **UI-01 (Component Kit)**: `023936fe6c`..`080ee3215c` (6 commits) — `focus`, `motion`, `keycaps`, `test_support`, `ZButton`, `Tone`/`Pill`/`Badge`/`Count`/`StatusDot`, `Progress`/`Spinner`/`Skeleton`, `ZCheckbox`/`ZRadio`/`Segmented`/`ZTab`, `TextField`/`Select`/`field`/`InlineMessage`, `DialogFrame`/`ZBanner`/`ToastCard`/`EmptyState`.
- **UI-02 (Title Bar)**: `4c25f86aee`..`e9fc6eef6f` (4 commits) — `LogoMark`, 22 px mark & `show_worktree_name: false`, window-centred Search Everywhere `>= 1100 px`, idle run widget & Tab order, 11 px badge initials.
- **UI-03 (Rails, Headers, Islands)**: `dcfbc1670f`..`0cdbe15df8` (5 commits) — 40 px rails / 30 px buttons, `ToolWindowHeader` & `ToolWindowTabs`, `TestErasedEditor` stub, `⋯` rail overflow menu, removed project tree row tint.
- **UI-04 (Editor Chrome)**: `a742415a1f`..`28506868a0` (3 commits) — 36 px tabs, `#538af9` active tab line, `EmptyEditor` wired into `pane.rs`.
- **UI-05 (Status Bar)**: `c2bd578b21`, `37d2c09126`, `4359b1b0f2` — `ZenithStatusOrder` hook & 26 px padding in `crates/workspace/src/status_bar.rs`, `crates/zenith/src/status_order.rs`, and default status button visibility in `assets/settings/default.json`.
- **UI-06 (Narrow Layouts)**: `d311cbbb06`, `c7f95f4af9`, `df045ca908`, `fb8449e618` — floating side docks `< 900 px` & rail-to-rail fill `< 600 px` in `crates/workspace/src/workspace.rs`, `Dock` `shift-escape` binding in `assets/keymaps/zenith.json`, compact title bar `< 700 px` in `crates/zenith_title_bar/src/zenith_title_bar.rs` & `crates/zenith_title_bar/src/run.rs`, and hiding project name `< 700 px` in `crates/title_bar/src/title_bar.rs`.
- **UI-07 (Menus)**: `1c361181d1`, `5a1f91a390`, `7b274f547f` — `brand::rebrand_menus` in `crates/zenith/src/brand.rs` & `crates/zenith/src/zenith.rs`, monochrome icons in `crates/ui/src/components/context_menu.rs` & `crates/zenith_menus/src/editor_menu.rs`, `Replace in Files…` in `crates/project_panel/src/project_panel.rs`, `"Close Other Tabs"` in `crates/zenith_menus/src/tab_menu.rs`.
- **Housekeeping**: `ddf7dae787` (`chore: update Cargo.lock`); cleaned `target/debug/incremental` and `target/debug/build/*` (preserving `target/debug/build/webrtc-sys`).

## 3. In-Flight / Pending Work

- **Blocked — UI-07 Chunk 7.2 (`CONTEXT_MENU_MIN_WIDTH = px(260.)`)**:
  - Reverted to `px(200.)` in `crates/ui/src/components/context_menu.rs:25` because `px(260.)` broke `components::context_menu::tests::wide_submenu_opens_on_the_side_it_fits` (`crates/ui/src/components/context_menu.rs:3321-3324`) — at `900 px` window width with `left: 400 px`, `space_on_right` (239 px) is `< 260 px`. Needs owner decision: adjust the test's window/left offset, or keep `px(200.)`.
- **Wave 2+**: `UI-08` onward (`UI-08-welcome.md` through the remaining UI plans in `project-docs/plan/ui/`) not yet started.

## 4. Key Decisions & Findings

- **Sandbox `cargo` env**: Always prefix sandboxed `cargo` commands with `RUSTC_WRAPPER="" CARGO_INCREMENTAL=0` (`sccache` fails with `EPERM` inside sandbox). Run `git commit` / `git push` with `BypassSandbox: true` (GPG signing & network).
- **Workspace feature-unification quirk**: Running `cargo nextest run` with `-p zenith` alongside `-p workspace` or `-p zenith_menus`, or `-p zenith_agent_review` (`--tests`), enables `remote/test-support` while compiling `recent_projects`, causing 4 `E0004` errors on `RemoteConnectionOptions::Mock(_)`. Run `-p zenith`, `-p zenith_menus`, and `-p workspace` in separate `cargo nextest run` invocations.
- **Offline `webrtc-sys` cache**: `target/debug/build/webrtc-sys` (`1.9G`) holds `webrtc-mac-arm64-release.zip` needed for offline builds of `title_bar` / `zenith_title_bar`. Never run blind `cargo clean` without preserving `target/debug/build/webrtc-sys`. `cargo-sweep` does not clean Cargo's `build-dir` layout (`target/debug/build/<crate>`).
- **`zenith_ui` dev-dep cycle**: Keep `editor` out of `crates/zenith_ui/Cargo.toml` `[dev-dependencies]` (`editor` → `workspace` → `zenith_ui` compiles `zenith_ui` twice and panics on duplicate `FocusPreviousControl` registration).
- **`zed` crate tests**: `cargo nextest run -p zed` fails in `gpui_apple` (`cannot execute tool 'metal' due to missing Metal Toolchain`). Keymap validity is covered by `cargo nextest run -p settings`.

## 5. Next Concrete Steps

1. **Resolve UI-07 Chunk 7.2**: Ask the owner whether to update `wide_submenu_opens_on_the_side_it_fits` (e.g. wider window / smaller `left` offset) to land `CONTEXT_MENU_MIN_WIDTH = px(260.)`, or keep `px(200.)`.
2. **Start Wave 2 (`UI-08` onward)**: Read `project-docs/plan/ui/UI-08-welcome.md` (and check Wave 2 plan groupings/dependencies in `project-docs/plan/ui/README.md`), confirm any `§10` open questions if needed, and execute chunk by chunk with gates.
3. **Manual Visual Acceptance**: Run the `zenith` app to spot-check Wave 1 visual checklists (`§7` of `UI-05`–`UI-07`, especially narrow window floating dock `⇧⎋` / click-outside behavior, compact title bar `< 700 px`, and `Replace in Files…` in the project tree menu).
