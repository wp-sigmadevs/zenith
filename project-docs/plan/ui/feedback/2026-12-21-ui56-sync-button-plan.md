# UI-56 item 3 — Settings Sync title-bar button + status label (plan, 2026-12-21)

Planner: lead-engineer (Opus), read-only, anchors at `baebd17bb2`. Owner decisions: see the end.

## Decision

`zenith_title_bar` pulls the sync status at render time through a fn pointer the umbrella installs, copying `zenith_search::set_agent_buffers_source` (`crates/zenith_search/src/agent_files.rs:11-26`, wired at `crates/zenith/src/zenith.rs:76-77`).

- New `zenith_title_bar::set_sync_source(fn(&App) -> Option<zenith_ui::StatusIcon>)`, called in `zenith.rs` after :95 under `#[cfg(feature = "settings_sync")]` with `zenith_settings_sync::title_look`. `None` (no session) = no button.
- No observer needed: the source reads the `SettingsSync` entity during the title bar's render, gpui records the read (`crates/gpui/src/app/entity_map.rs:287-291`), and `set_status` calls `cx.notify()` (`crates/zenith_settings_sync/src/runtime.rs:1264-1273`).
- Click: `cx.build_action("zenith_settings_sync::Open")`, as the search button does (`zenith_title_bar.rs:129-131`). Unknown name ⇒ no button.

Rejected:
- title_bar depends on settings_sync: forbidden by the spec; drags an optional feature into the build.
- settings_sync depends on title_bar and pushes into a global (AgentChip pattern, `zenith_agent_review/src/status.rs:16`): unplanned feature→feature dep; the push needs its own repaint.
- Sync state in zenith_ui: feature state in the UI kit.
- Observer: needs the sync type.
- AnyElement render callback: settings_sync would draw chrome it does not own; breaks dispatch by name.
- Read `zenith.sync.enabled`: on/off only; status can be non-Off while the setting is off (`status_item/tests.rs:158-163`).

## Files

- **zenith_ui**: new `src/status_icon.rs`, `pub struct StatusIcon { path, color, spin, label }` (Debug, Clone, PartialEq) + `render(size)` via `Icon::from_path` (`ui/src/components/icon.rs:173`), `IconName::path()` (`icons.rs:328`), spin `with_rotate_animation(2)`. Export from `zenith_ui.rs:3-38`.
- **status_item.rs**: `Look.icon` `IconName` → `SharedString` path (:34); `look()` (:49-57) Synced/Ready use `icons/zenith_cloud_sync.svg`; new `text(&Status)`, `title_look_for(&Status) -> StatusIcon`, `pub fn title_look(cx)`. `render` (:90-127) adds a `Label` (Small, Muted, as `zenith_look/src/indent.rs:36`), selector `zenith-settings-sync-text`, only while `window.viewport_size().width >= TEXT_MIN_WIDTH = px(900.)`. Tooltip `Tooltip::with_meta(label, None, hint)` (ui `tooltip.rs:123`). Re-export at `zenith_settings_sync.rs:64`.
- Narrow widths: gpui gives a view no width of its own; window width is the honest signal, as title-bar compact mode uses (`zenith_title_bar.rs:117-120`); resize redraws the window (`window.rs:3455-3467`).
- **zenith_title_bar**: new `src/sync_button.rs` (`SyncSource`, `set_sync_source`, `pub const SYNC_OPEN_ACTION`, `sync_button(cx)` / `button_for(name, cx)`); ButtonLike, BUTTON_ICON icon, selector `zenith-title-sync`, `tab_index(0)`. Register at :3-11, :24-28; `.children(...)` between :181 and :182; wrap the gear (:183-191) in a div `zenith-settings-gear`.
- **Umbrella**: one `#[cfg]` line in `zenith.rs`.
- **Icon**: `assets/icons/zenith_cloud_sync.svg` (+ licence-list line if drawn from Lucide). House style 24×24 viewBox, `fill="none" stroke="#000" stroke-width="1.7"`, round caps/joins. Cloud outline open at the bottom, two opposing arcs (r≈4, centre 12,16) each with a two-stroke arrowhead; strokes ≥ 2 units apart.

## Status map

| Status | Icon | Text | Item click |
|---|---|---|---|
| Off | item hidden; title bar `person.svg`, "Sign in to Settings Sync" | — | — |
| Syncing | arrow_circle, spins, Accent | "Syncing…" | SyncNow |
| Ready | cloud_sync, Muted | "Sync on" | SyncNow |
| Synced(t) | cloud_sync, Muted | "Synced HH:MM" | SyncNow |
| NeedsYou SignIn / SignInAgain | warning | "Sync: sign in" | Open |
| other NeedsYou | warning | "Sync: needs you" | Open |
| RateLimited | warning | "Sync paused" | Open |
| Failed | x_circle, Error | "Sync failed" | Open |

Title-bar click always dispatches Open.

## Tests (literal)

1. `look_follows_status` (existing): only icon values change, e.g. Synced(12:04) ⇒ `"icons/zenith_cloud_sync.svg"`, Muted, `"Settings synced 12:04"`, `"Press to sync now"`. Other rows unchanged. **Changes an existing test (owner OK needed).**
2. `text_follows_status`, every variant: Off None; "Syncing…"; "Sync on"; "Synced 12:04"; SignIn/SignInAgain "Sync: sign in"; other 11 NeedsYou "Sync: needs you"; "Sync paused"; "Sync failed".
3. `title_look_off`: `{"icons/person.svg", Color::Default, false, "Sign in to Settings Sync"}`; Synced `{cloud, Muted, false, "Settings synced 12:04"}`; Syncing `spin == true`.
4. `title_look_none_without_session`: no global ⇒ None.
5. `text_drops_below_900`: 1200×800 text selector drawn; 850×600 None, icon still drawn.
6. `item_shows_only_while_sync_is_on` stays green; new `off_draws_no_text`.
7. Title bar (stand-in `actions!(zenith_settings_sync, [Open])`): no source ⇒ no button; person source ⇒ drawn, 24 px wide, right ≤ gear left; click and Tab+Enter key-up ⇒ Open handler 1 then 2; `button_for("zenith_settings_sync::Missing")` ⇒ None; title-bar setting off ⇒ None; source None→Some ⇒ button appears, no observer.
8. Umbrella: `Open.name() == SYNC_OPEN_ACTION == "zenith_settings_sync::Open"`.
9. Icon: `Assets.load("icons/zenith_cloud_sync.svg")` Some, contains `viewBox="0 0 24 24"`.
10. Every text/label/hint/title label lowercased has no "zed".

## Accessibility

Title-bar button aria-label "Sign in to Settings Sync" or the status label; aria-description "Press to open Settings Sync" (`button_like.rs:602/620`). Tab order agent chip → sync → gear; Enter/Space. Status item keeps full label as aria-label, visible words inside it (WCAG 2.5.3). Muted text ≥ 4.5:1, check on screenshots.

## Screenshots (real app)

`df -k ~` ≥ 30 GiB → `CARGO_INCREMENTAL=0 cargo build -p zed` → `target/debug/zed`. States: Off; enabled without sign-in ("Sync: sign in", unverified); Synced (owner signs in); Failed (Wi-Fi off + Sync now); Syncing (else UNKNOWN); 850 px window; both tooltips; focus ring; One Dark + One Light. `screencapture -x -l <CGWindowID>` or `-R x,y,w,h`; needs Screen Recording permission, else the owner captures.

## Tier, steps

T1 by path; no regex/loop/timeout/exemption; fn-pointer global set once on the main thread. Upstream touches: 0. One chunk, gpui-ui-engineer (Sonnet). Gates: `cargo test -p zenith_settings_sync status`, `-p zenith_title_bar`, `-p zenith_ui`, `-p zenith`; `cargo check -p zenith`; clippy on all four. Review: code-reviewer, accessibility-engineer, ux-reviewer.

Open (planner): Lucide cloud-sync icon unverified; pre-existing gear button has no aria_label (out of scope).

## Owner decisions (2026-12-21)

- Test 1 (`look_follows_status`): yes, change the Synced/Ready expected icon path only.
- Ready = "Sync on", RateLimited = "Sync paused": yes.
- Text hides below 900 px window width: yes.
- Icon: Lucide's cloud-sync shape if Lucide has one (ISC, one licence-list line), else draw our own.

## Owner decisions after the UX review (2026-12-21)

- Title-bar button keeps one shape: `person.svg` for Off, Ready and Synced (Color::Default for Off; tooltip/label unchanged); state glyphs only for Syncing, NeedsYou, RateLimited and Failed. Test 3's Synced row changes to the person icon.
- Status item stays on the RIGHT (departure from board 50, which puts it left; the left side holds panel toggles and "Agents: ready").
- Below 900 px only "Synced HH:MM", "Sync on" and "Syncing…" hide; "Sync: sign in", "Sync: needs you", "Sync paused" and "Sync failed" stay at every width (One Light warning/error glyphs are 2.5:1 / 2.7:1 alone).
