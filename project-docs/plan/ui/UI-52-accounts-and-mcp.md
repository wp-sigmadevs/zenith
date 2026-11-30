# UI-52 — Accounts and MCP

| | |
|---|---|
| Boards | v3 `g8-run-agents/50-accounts-and-mcp.html` (+ `.png`): part A Accounts, part B IDE / MCP server, strip 1-3 |
| Feature plan | project-docs/plan/33-zenith-accounts.md (brief only, no service exists), project-docs/plan/06-ide-mcp-server.md |
| Depends on | Part A: plan 33 designed by `lead-engineer` and its service live (none today). Part B: UI-54 |
| Tier | Part A: T2 when built (OAuth hand-off on a loopback port, credentials, account deletion). Part B: T2 (see UI-54) |
| Size | Part A: BLOCKED, 0 chunks now (outline of 4 chunks for later). Part B: 0 chunks here, all in UI-54 |
| Upstream lines | 0 now |
| Crates | none now. Later: `zenith_account` (new) |

Fork checked at `e18075c028` (branch `develop`).

**Status: BLOCKED.** Nothing in part A can be built until plan 33 has a server (auth, sync storage, licences, plugin registry). Part B is planned in UI-54. This file records the target, the gap, the decisions that keep the two boards consistent, and the chunk outline for when plan 33 lands.

## 1. Target (what the board shows)

### Part A, Settings > ZENITH > Accounts (signed in)
- Header "Accounts" 16 px semibold, "Your Zenith account is separate from any other editor account." muted.
- Profile card (radius `T::R_CARD` 8, `c.background` raised, border `c.border_variant`): 40 px avatar initials "DE", name "Dev Example" 13 px / 600, "deploy@example.com · @dev-example" muted; `✓ Signed in with GitHub` ok tag; `Manage on web` (external link icon) and `Sign out` (secondary, focus ring on the board).
- "Settings sync": switch "Sync settings across machines" on; "Last synced 12:04 · 3 devices"; `Sync now`; checkboxes `settings.json` ✓, `keymap.json` ✓, `Live templates and snippets` ✓, `Themes` ☐ "· synced themes stay local when off"; "When two machines changed the same file:" select `Newest version wins`; link `Version history`.
- "Licence": `Free` tag, "All editor features. Cloud sync is included during the preview. Checked online; works offline for 7 days.", `See plans`.
- "Plugin store": rows `wp-hooks-ls 0.4.1 · Installed`, `laravel-ls 0.2.0 · Update available`; `Browse plugin store`.
- "Privacy and data": switch "Share anonymous usage data" off with `Off by default` tag; "Stored in the cloud: the files you chose to sync and your GitHub id. Nothing else."; `Download my data`, `Delete account and cloud data…` (danger).
- Status bar left "dev-example · synced 12:04".
- Strip 1 signed out: person icon, "Sign in to Zenith", body, `Continue with GitHub` primary, "Opens your browser. No data is sent until you sign in."
- Strip 2 browser hand-off: spinner, "Waiting for the browser…", "Finish signing in with GitHub in the window that just opened. Zenith is listening on 127.0.0.1:53218 for the return.", `Open browser again`, `Cancel esc` (focus), "Times out in 4:32".

### Part B, Settings > ZENITH > IDE Server (MCP)
- Server card: switch + `Running` tag + "one per window · lumen-gallery"; Address `🔒 127.0.0.1:51724 localhost only`; Port `0 auto` "0 picks a free port on every start"; Auth token masked + copy; Lockfile `~/.claude/ide/51724.lock · mode 0600`; right column `Copy MCP URL`, `Restart server`, `Open IDE Server log`.
- "Connected agents" table: AGENT, CONNECTION ("IDE lockfile · /ide", "MCP over HTTP"), WORKSPACE, LAST TOOL CALL, STATUS, action (`Disconnect` / `Copy command` primary for a not-connected agent).
- "Permissions" table, per tool, segmented `Allow | Ask | Off`: read tools Allow, `open_diff` Ask, `run_task` Off, `terminal command` Off. One row with a focus ring.
- "Recent calls" mono log.
- Strip 3 server error: "IDE server not running", "Port 51724 is already in use. Set the port to 0 to pick a free one.", agents listed "disconnected", `Use a free port` primary, `Retry`.
- Title-bar chip variant: "2 agents connected 2"; status bar "IDE server: 2 agents connected on :51724".

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Zenith account service (auth, sync, licence, plugin store) | MISSING | plan 33 "brief only"; no crate, no server | Everything in part A |
| Zed sign-in hidden | BUILT | `title_bar.show_sign_in` default false (plan 33, fork `fdb008e667`) | none |
| Zenith keeps its own zed.dev keychain entry | BUILT | fork-findings line 151 (`credentials_url = https://zed.dev/zenith`, `205d3c3827`) | Not the Zenith account |
| Loopback OAuth callback listener | BUILT upstream | `crates/oauth_callback_server/src/oauth_callback_server.rs:241 start_oauth_callback_server_with_config` (127.0.0.1, ephemeral port, timeout, cancel path) | Reusable for strip 2 when plan 33 exists |
| Credential storage | BUILT upstream | `cx.write_credentials` / `read_credentials` (`crates/gpui/src/app.rs:2061,2089`); fork rule: never the plaintext dev provider (fork-findings line 131) | Reusable |
| Usage data switch | BUILT upstream | `telemetry.metrics` in Settings (`crates/settings_ui/src/page_data.rs:458` "Send anonymized usage data…") | Part A's privacy switch should reuse this setting, not add one |
| Settings window Zenith section (ZENITH: Accounts, IDE Server, Privacy) | UPSTREAM-HEAVY | `settings_ui/src/page_data.rs` has no Zenith section | Owned by UI-11 |
| Part B: IDE server, settings page, connected agents, call log, port error | MISSING | none | Planned in UI-54 |
| Part B: per-tool Allow / Ask / Off | MISSING | none | Not in UI-54 v1 (Decision 3) |
| Part B: "CONNECTION" column | MISSING | none | Added to UI-54's table (Decision 4) |
| Part B: chip "2 agents connected" | MISSING | chip is built (`zenith_title_bar.rs:255`) but shows agent-thread counts | Not adopted (Decision 5) |

## 3. Decisions

1. **Part A is blocked on plan 33.** No UI for a service that does not exist; no placeholder page (it would promise sync that cannot work). When plan 33's `lead-engineer` design lands, this plan gets its build chunks (outline in §5).
2. **Part B is built once, in UI-54.** Board 62 (Settings > Agents > IDE server) and board 50 B show the same feature; UI-54 is the single build plan. This file only lists what board 50 adds.
3. **Per-tool Allow / Ask / Off (board 50) is not built in v1.** UI-54 follows board 62: one switch for run/terminal tools (and those tools are not in v1), `open_diff` always asks through its Accept/Reject tab, read tools are allowed after the first-connection consent. Reason: fewer states to secure and test; same safety. Owner question in UI-54 §10 Q3.
4. **"CONNECTION" column is adopted** into UI-54's agents table (cheap, useful): text "IDE lockfile · /ide" for the WebSocket client, "MCP over HTTP" for HTTP clients (from `ClientInfo.transport`). UI-54 chunk 54.9 adds it; see §5 note.
5. **The title-bar chip keeps showing agent threads** ("1 running · review 2", UI-50). IDE-server connections show in the status bar (UI-54 `status.rs`). Board 50's "2 agents connected" chip would make the chip mean two different things.
6. **Privacy switch reuses `telemetry.metrics`** when part A is built; no second usage-data setting.

## 4. Design → code mapping

Part A (for the later chunks; components exist after UI-01):

| Board element | GPUI building block | Theme key | Size |
|---|---|---|---|
| Profile card | `v_flex().rounded(T::R_CARD).border_1().border_color(c.border_variant).p(px(14.))` | `c.background` | |
| Avatar initials | `div().size(px(40.)).rounded_full()` + `Label` | `T::AVATAR[0]` | 40 px |
| Signed-in tag | `Badge::new("Signed in with GitHub", Tone::Ok)` | | 18 px |
| Sign out | `ZButton::secondary("sign-out", "Sign out")` | | 24 px |
| Sync switch | `ui::Switch::new(..).color(SwitchColor::Custom(T::rgb(T::PRIMARY)))` | | |
| File checkboxes | `ZCheckbox::new(id, state).label(..)` | | |
| Conflict rule | `Select::new("sync-conflict", "When two machines changed the same file:", "Newest version wins")` + `ContextMenu` | | |
| Licence card | `Badge::new("Free", Tone::Info)` + text + `ZButton::secondary("see-plans", ..)` | | |
| Plugin rows | `h_flex().h(T::H_ROW)` rows with status text | | 24 px |
| Danger action | `ZButton::danger("delete-account", "Delete account and cloud data…")` | `s.error_border` | |
| Signed out / waiting | `EmptyState::new(IconName::Person, "Sign in to Zenith")`, `Spinner::new("Waiting for the browser")` | | |

Part B: see UI-54 §4. Board 50 additions: "CONNECTION" column = `Label::new(text).size(LabelSize::Small).color(Color::Muted)`.

## 5. Build chunks

No chunk is buildable now.

Note for UI-54 chunk 54.9 (owned there, recorded here so it is not lost): add the "CONNECTION" column between AGENT and STATUS; values `"IDE lockfile · /ide"` (`Transport::ClaudeCode`) and `"MCP over HTTP"` (`Transport::Http`); test `connection_label(Transport::Http) == "MCP over HTTP"`.

Outline for part A, to be expanded by `lead-engineer` after plan 33's design (each will be T2):
- A1. `zenith_account` crate: account state (signed out / waiting / signed in), token in Keychain via `cx.write_credentials` (never the plaintext dev provider), sign-in through `oauth_callback_server::start_oauth_callback_server_with_config` on 127.0.0.1 with a state parameter and PKCE, timeout 5 minutes (strip 2 "Times out in 4:32"), cancel. Security review.
- A2. Accounts settings section: profile card, sign out, signed-out and waiting states (strip 1, 2).
- A3. Settings sync UI (switch, file checkboxes, conflict rule, Sync now, last synced), behind plan 33's sync API. Never sync secrets; settings files only.
- A4. Licence, plugin store list, privacy and data (Download my data, Delete account with a typed confirmation).

## 6. Upstream hooks

None now. A1 will need 2 root `Cargo.toml` lines (members + workspace dependency).

## 7. Visual acceptance

Nothing to check now. Part B is checked under UI-54 §7, plus: the agents table has a "CONNECTION" column with "IDE lockfile · /ide" for Claude Code and "MCP over HTTP" for others.

## 8. Risks and pitfalls

- Building part A UI before plan 33 decides auth, conflict rule and licensing would hard-code board assumptions (NOTES: "licence tier Free, 7-day offline grace, newest wins, plugin store rows" are assumptions).
- Two places to configure the IDE server (board 50 and board 62) would drift: keep one `render_page` (UI-54) and embed it wherever Settings puts it.
- Account tokens must go to the Keychain; the fork's dev credentials provider writes plaintext JSON (fork-findings line 131).

## 9. Builder prompt (paste-ready)

```
No build task for UI-52 yet. Part A (Accounts) is blocked until project-docs/plan/33-zenith-accounts.md has a lead-engineer design and a live service. Part B (IDE server) is built from UI-54-ide-server.md; use that plan's builder prompt. Do not create any accounts UI or placeholder.
```

## 10. Open questions for the owner

1. Plan 33 open items decide part A: hosting, whether licensing exists, plugin store before or after sync. Recommendation: run `lead-engineer` on plan 33 before any accounts UI.
2. Board 50 shows the IDE server under "ZENITH" in Settings and board 62 under "Agents". Which? Recommendation: Settings > Agents > IDE server (board 62), next to upstream's agent settings.
3. Per-tool Allow / Ask / Off (board 50) or one switch (board 62)? Recommendation: one switch for v1 (UI-54 Q3).
4. Should the title-bar chip ever show IDE connections ("2 agents connected")? Recommendation: no; status bar only.
