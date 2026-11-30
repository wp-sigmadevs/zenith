# UI-44 — Database

| | |
|---|---|
| Boards | v3 `g7-deploy-data/45-database.html` + `.png` (NOTES.md §45) |
| Feature plan | project-docs/plan/12-database-tool.md (NOT STARTED; "Reconciled 2026-11-19": v1 = SQLite + MySQL + PostgreSQL, read-only; edit grid, DDL, completion, export, SSH tunnel not in the first slice) |
| Depends on | UI-00, UI-01 (all chunks), UI-03 (dock panel header). Live use needs the sqlx drivers of plan 12 E1, which are NOT in this plan (§3 D2, §10 Q1). |
| Tier | **T2.** Stores credentials (Keychain), opens database connections, reads `.env` / `wp-config.php` from a cloned project (untrusted input), parses SQL typed by the user to decide read vs write (a safety gate). Opus plan, gates, Opus R1 full diff, R2 fix diff, cap 3. `security-engineer` on 44.1, 44.2, 44.4, 44.5; `performance-engineer` on 44.6 (grid); `accessibility-engineer` on 44.3-44.6. |
| Size | L, 6 chunks, about 26 builder-hours (UI and safety layer; drivers excluded) |
| Upstream lines | 2 (root `Cargo.toml`: workspace member + workspace dependency) |
| Crates | `zenith_db` (NEW, GPL-3.0-or-later), `zenith` umbrella (feature `database`), `settings_content/src/zenith.rs` (fork file) |

Verified against `~/GithubRepos/zed`, branch `develop` @ `e18075c028`. No database code exists in the fork today (`grep -rl "sqlx" crates/zenith_*` is empty; only `crates/collab` uses `sqlx`, `Cargo.toml:985`).

## 1. Target (what the board shows)

Main frame:
- **Console tab** "console [larkspur_shop]" (icon terminal-ish). Tab row right end: chip "⛁ larkspur_shop@127.0.0.1 ⌄", chip "📁 schema: larkspur_shop ⌄", primary "▶ Run ⌘↩". SQL editor with green ▶ in the gutter on each statement, the statement at the cursor tinted with a 2 px `--ok` left bar.
- **Results island** below: tabs "Result 1", "Result 2" (`--h-tab`); toolbar 36 px: filter field 260 px ("filter post_status = 'publish'"), "Export ⌄", "Columns", right "✎ 2 pending changes" pill, "Submit ⌘↩", "↺ Revert". Grid: header row (column name + mono type in `--fs-pill` `--text-2`, sort arrow), row-number column 40 px (`--linenum`), rows 26 px, cells pad 0 10, 1 px `--bg-ring` separators, numbers right-aligned mono; selected row `--sel`; edited cell boxed with an amber "draft ✎" value. Footer 30 px: "✓ 500 rows" (green), "38 ms", "fetched 11:42:07", link "Fetch next 500".
- **Right dock "Database" panel**: toolbar + ⟳ console link, filter icon right. Tree: connection row with status dot (green connected / hollow disconnected) and engine right ("MySQL 8.0", "SQLite", "PostgreSQL 16"), "read-only" pill with lock; database → "tables 14" / "views 0" → table rows with row count right ("1.2k", "3,207") → column rows (key icon on PK) with mono type right. Footer 30 px "3 connections · 1 read-only".
- **Status bar**: left "Database: larkspur_shop connected"; right pill "⛁ larkspur_shop@127.0.0.1 · larkspur_shop ⌄", "SQL".

States strip:
- **Schema view (ASSUMED tab layout)**: tabs Columns / Indexes / Foreign keys / DDL; columns table (Column, Type, Null, Key, Default); index and FK summary text.
- **Edit row (ASSUMED)**: per-column fields, PK locked, "modified" badge, NULL placeholder; info "Saves as UPDATE wp_posts SET post_status = ? WHERE ID = ? in one transaction. Edits are not in the first slice (v1 is read-only)."; Revert / Submit.
- **Connection dialog "Data Source · New"**: left list MySQL / MariaDB (selected), PostgreSQL, SQLite; greyed "later": SQL Server, Redis, MongoDB. Info banner "**Found database settings in this project.** .env has DB_HOST, DB_PORT, DB_DATABASE, DB_USERNAME. Read as text; nothing is run. (wp-config.php works the same way)" + "Use .env". Fields: Name, Host / Port (port 80 px), User, Password, ☑ "Save password in the Keychain" 🔒, Database, ☑ "Read-only connection" + pill "default", ☑ "Confirm writes (UPDATE or DELETE without WHERE, DDL)", ☐ "Use SSH tunnel". Footer: Test Connection + ok banner "**Connected.** MySQL 8.0.36 · session set to READ ONLY · 12 ms"; Cancel esc, OK ⌘↩. Alternate: error banner "**Test failed (alternate state).** Access denied for user 'larkspur'@'172.18.0.1' (using password: YES). Error 1045."
- **Write confirmation**: "⚠ Run UPDATE without WHERE?", the statement, "This statement has no WHERE clause and will change every row in **wp_posts** (about 3,207). It runs on **larkspur_shop@127.0.0.1**.", Cancel esc / danger "⚠ Run anyway". **Read-only block** banner: "🔒 **Blocked: connection prod-replica is read-only.** Only SELECT, SHOW and EXPLAIN statements run on it."
- **Result states**: "0 rows" + statement · 9 ms; "Running… 1.8 s elapsed · pool 1 of 5" + Cancel; "Error 1064: syntax error … at line 2 · column 8 underlined in the console" + "Go to error".

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Crate, drivers, introspection, query | MISSING | none | plan 12 E1 (drivers) not built |
| Connection store, Keychain, `.env` detection | MISSING | Keychain pattern to copy: `crates/zenith_deploy/src/secrets.rs:14-122` | plan 12 E2 |
| Database panel (tree) | MISSING | panel pattern `crates/zenith_deploy/src/panel.rs:2347-2398`, registration `:79-112` | this plan |
| Connection dialog | MISSING | dialog pattern `crates/zenith_deploy/src/dialog.rs` (+ UI-41 look) | this plan |
| Console (SQL buffer + run at cursor + gutter ▶) | MISSING | gutter crease pattern `crates/zenith_http/src/gutter.rs:65-129`; tab-row chips `crates/zenith_rails/src/tab_bar_end.rs:57-65` | this plan |
| Results grid | MISSING | `gpui::uniform_list` (used `panel.rs:2175`) | this plan |
| Write confirmation, read-only block | MISSING | prompt pattern `dialog.rs:857-858` (`window.prompt`) | this plan |
| Status bar items | MISSING | pattern `crates/zenith_agent_review/src/status.rs:27-33` | this plan |
| Schema view tabs, Edit row, pending edits, Submit/Revert, Export, Columns, filter | OUT | plan 12 Reconciled: not in the first slice | §10 Q3 |
| SSH tunnel | OUT (checkbox shown disabled "later") | plan 12 Reconciled | §10 Q3 |
| SQL completion | OUT | plan 12: language server | n/a |
| "pool 1 of 5" | OUT | needs the driver pool | shows elapsed only |

## 3. Decisions

- **D1. New crate `zenith_db`** (feature `database` of the umbrella). One crate for model, safety rules, store and UI; plan 12's `zenith_grid` split waits for a second user (plan 15 rule: extract on second use).
- **D2. Drivers stay out; the UI talks to a `DbDriver` trait.** This plan builds the trait, a `FakeDriver` (tests and owner demo) and the UI. Plan 12 E1 adds `sqlx` drivers behind the same trait. Until then the umbrella feature `database` is NOT in `default` (a build with it on shows "No database drivers in this build" on Connect). Rejected: building drivers here (rust-core work, SQLite link risk §10 Q1).
- **D3. Read-only is enforced twice.** The driver sets the session read-only (plan 12: MySQL `SET SESSION TRANSACTION READ ONLY`, PostgreSQL `default_transaction_read_only`, SQLite `mode=ro`). The UI also refuses any statement `classify` does not call `Read` on a read-only connection. `classify` fails closed: anything it cannot prove is a plain read counts as a write.
- **D4. Connections file `.zenith/databases.json` in the project** (plan 12 Reconciled), no passwords. Because a cloned repo controls that file, the Keychain account is bound to the exact target (`kind|host|port|user|database`, length-prefixed), the pattern of `secrets.rs:47-66`: a repo that edits the host never receives the stored password. Connecting is always a user action; nothing connects on project open.
- **D5. `.env` / `wp-config.php` detection is a line parser, no regex, never runs PHP**, capped at 64 KiB per file and the first 2 000 lines. The detected password is shown as dots and used only after "Use .env".
- **D6. Console = an `Item` that owns a SQL `Editor` and the results area** (one tab like the board). Rejected: a plain `.sql` buffer plus a separate results item (two tabs to manage; the board shows one).
- **D7. Statement at cursor = split on `;` outside quotes and comments** (`'..'`, `".."`, `` `..` ``, `--` line, `/* */` block, `$$` PG dollar quotes). Linear scan, capped at 1 MiB console text. Rejected: `sqlparser` crate (new dependency; stop condition).
- **D8. Grid is read-only and virtualised** (`uniform_list`), fixed column widths from the first 50 rows (min 60 px, max 480 px), horizontal scroll. Page size 500 ("Fetch next 500").
- **D9. Write confirmation uses `window.prompt`** like the deploy dialog (`dialog.rs:857-858`): native, testable with `simulate_prompt_answer`. Rejected: custom modal.

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Panel tree rows | `ListItem::new(..).height(px(24.)).indent_level(depth).indent_step_size(px(14.))` (as `panel.rs:1546-1565`) | selected `c.element_selected` | 24 px |
| Status dot | `zenith_ui::StatusDot::new(id, Tone::Ok)` / `Tone::Neutral` hollow (disconnected) | `s.success` | 8 px |
| Engine / count meta | `ListItem::end_slot(Label small muted)` | `c.text_muted` | n/a |
| read-only pill | `Badge::new("read-only", Tone::Neutral)` + `IconName::Lock` | `s.hint_background` | 18 px |
| PK icon | `IconName::Hash` (there is no key icon in `IconName`) | `c.icon_muted` | 12 px |
| Panel footer | `h_flex().h(px(30.)).border_t_1().px(px(12.))` small muted | `c.border` | 30 px |
| Dialog | `DialogFrame::new("db-connection", "Data Source · New", &focus).max_width(px(900.))` (UI-41 41.1 adds `max_width`) | per UI-01 | 900 px |
| Kind list | `v_flex().role(Role::ListBox)` rows 30 px; "later" rows `opacity(0.5)`, no tab index | `c.border` bg | 30 px |
| Detect banner | `ZBanner::new(Tone::Info, ..).title("Found database settings in this project.").action(ZButton::secondary("db-use-env", "Use .env"))` | per UI-01 | n/a |
| Fields | `zenith_ui::TextField` + `field(..)` (new dialog: use the kit, unlike UI-41 D1) | per UI-01 | 26 px |
| Checkboxes | `ZCheckbox` | per UI-01 | 16 px |
| Console chips | `zenith_ui::Select` in `ui::PopoverMenu`, via `zenith_rails::tab_bar_end` | per UI-01 | 20 px |
| Run button | `ZButton::primary("db-run", "Run").icon(IconName::PlayFilled).key_hint(KeyCaps::for_action(&RunStatement, window))` | `T::PRIMARY` | 24 px |
| Current statement tint | OUT (needs a new upstream `HighlightKey` variant); gutter ▶ crease only | `s.success` | n/a |
| Result tabs | `ZTab` row | per UI-01 | 36 px |
| Grid header | `h_flex().h(px(28.))` cells `px(10.)`, name semibold + type `Label` `LabelSize::Custom(T::FS_PILL)` mono muted | `c.border` separators | 28 px |
| Grid rows | `uniform_list`, row `h(px(26.))`, number column `w(px(40.))` | `c.editor_line_number`, selected `c.element_selected` | 26 px |
| Results footer | `h_flex().h(px(30.))`, "N rows" `Color::Success`, ms, fetched time; "Fetch next 500" `ZButton::ghost` | `c.text_muted` | 30 px |
| Result states | `ZBanner` Info (0 rows) / `Spinner` + Cancel (running) / Error + "Go to error" | per UI-01 | n/a |
| Read-only block | `ZBanner::new(Tone::Error, ..).title("Blocked: connection {name} is read-only.")` | per UI-01 | n/a |

## 5. Build chunks

Gate preamble (exact):
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~        # stop if less than 30 GiB free
cargo check -p zenith --features database
cargo nextest run -p zenith_db
cargo clippy -p zenith_db --tests -- -D warnings
```
Every chunk: README.md keeps its `> [!IMPORTANT]` line. Test settings init: `let store = SettingsStore::test(cx); cx.set_global(store);`. `FontWeight` comes from `gpui` (no prelude has it). Key tests: `simulate_keystrokes` is key-down only; for Space on a button add `cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse("space").unwrap() })`.

### Chunk 44.1 — Crate, model, driver trait, safety rules

- Goal: `zenith_db` exists behind feature `database`; model types, `DbDriver` trait, `FakeDriver`, `classify`, statement splitter; all pure and tested.
- Files: run `script/new-crate zenith_db` (GPL-3.0-or-later; it creates `crates/zenith_db/{Cargo.toml,src/zenith_db.rs,LICENSE-GPL}` and edits root `Cargo.toml`; check `git diff Cargo.toml` shows exactly the 2 lines of §6, fix by hand if not). NEW `src/model.rs`, `src/driver.rs`, `src/sql.rs`. EDIT `crates/zenith/Cargo.toml` (`database = ["dep:zenith_db"]` under `[features]`, NOT added to `default`; `zenith_db = { workspace = true, optional = true }`), `crates/zenith/src/zenith.rs` (`#[cfg(feature = "database")] zenith_db::init(cx);` after the `deploy` line `zenith.rs:75-76`; and `"zenith_db" => cfg!(feature = "database"),` in `linked` after `"zenith_deploy"` `zenith.rs:139`).
- `Cargo.toml` deps of `zenith_db`: `anyhow`, `async-trait`, `collections`, `editor`, `futures`, `gpui`, `language`, `log`, `menu`, `project`, `serde`, `serde_json`, `settings`, `smol`, `ui`, `util`, `uuid` (v4), `workspace`, `zenith_rails`, `zenith_ui` (all `.workspace = true`, all already used by `zenith_deploy`/`zenith_http`/`zenith_markdown`). Dev: `gpui`/`editor`/`project`/`settings`/`workspace` with `test-support`, `fs` test-support.
- `model.rs`:
  ```rust
  #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)] #[serde(rename_all = "lowercase")]
  pub enum DbKind { Mysql, Postgres, Sqlite }
  #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
  pub struct ConnectionConfig { pub id: String, pub name: String, pub kind: DbKind, pub host: String, pub port: u16, pub user: String, pub database: String, /* SQLite: file path relative to the project */ pub file: Option<String>, #[serde(default = "yes")] pub read_only: bool, #[serde(default = "yes")] pub confirm_writes: bool, #[serde(default)] pub save_password: bool }
  pub struct ServerInfo { pub version: String, pub read_only_session: bool }
  pub struct TableInfo { pub name: String, pub is_view: bool, pub rows_estimate: Option<u64> }
  pub struct ColumnInfo { pub name: String, pub data_type: String, pub nullable: bool, pub primary_key: bool }
  pub struct QueryResult { pub columns: Vec<(String, String)> /* name, type */, pub rows: Vec<Vec<Option<String>>> /* None = NULL */, pub affected: Option<u64>, pub elapsed: Duration, pub more: bool }
  /// < 1 000 → "412"; < 1 000 000 → one decimal + "k" ("1.2k", "48.9k"); else one decimal + "M". (The board mixes "3,207" and "1.2k"; one rule wins.)
  pub fn format_count(n: u64) -> String
  ```
  `fn yes() -> bool { true }` (new connections default read-only, plan 12).
- `driver.rs`:
  ```rust
  #[async_trait::async_trait]
  pub trait DbDriver: Send + Sync {
      async fn info(&self) -> anyhow::Result<ServerInfo>;
      async fn databases(&self) -> anyhow::Result<Vec<String>>;
      async fn tables(&self, database: &str) -> anyhow::Result<Vec<TableInfo>>;
      async fn columns(&self, database: &str, table: &str) -> anyhow::Result<Vec<ColumnInfo>>;
      async fn query(&self, database: &str, sql: &str, limit: usize, offset: usize) -> anyhow::Result<QueryResult>;
  }
  pub type Connect = Arc<dyn Fn(ConnectionConfig, Option<String>) -> futures::future::BoxFuture<'static, anyhow::Result<Arc<dyn DbDriver>>> + Send + Sync>;
  /// The installed drivers. Plan 12 E1 replaces the default; tests install FakeDriver.
  pub struct Drivers(pub Connect);
  impl gpui::Global for Drivers {}
  pub fn no_drivers() -> Connect { Arc::new(|_, _| Box::pin(async { Err(anyhow::anyhow!("No database drivers in this build.")) })) }
  ```
  `FakeDriver` (`#[cfg(any(test, feature = "test-support"))]`, add `[features] test-support = []`): in-memory map database → tables → columns → rows; `query` handles `SELECT * FROM <table>` only, else returns a scripted error; a `gate: Option<oneshot::Receiver<()>>` makes `query` wait (for Running/Cancel tests).
  `async-trait` usage pattern: `crates/zenith_deploy/src/transport.rs` (`Transport` trait).
- `sql.rs`:
  ```rust
  #[derive(Debug, PartialEq, Eq)] pub enum StatementKind { Read, Write { has_where: bool }, Ddl, Unknown }
  /// Fails closed: Unknown is treated as a write.
  pub fn classify(statement: &str) -> StatementKind;
  /// Byte ranges of the statements in `text` (split on `;` outside quotes, comments, $$ blocks).
  pub fn statement_ranges(text: &str) -> Vec<std::ops::Range<usize>>;
  pub fn statement_at(text: &str, offset: usize) -> Option<std::ops::Range<usize>>;
  ```
  `classify`: strip leading whitespace and comments; first keyword (ASCII case-insensitive): `SELECT`, `SHOW`, `EXPLAIN`, `DESCRIBE`, `DESC`, `PRAGMA` (SQLite, only when followed by an identifier and no `=`), `WITH` (Read only if no `INSERT|UPDATE|DELETE|MERGE` keyword appears anywhere outside quotes) → `Read`; `INSERT`, `REPLACE` → `Write { has_where: true }`; `UPDATE`, `DELETE` → `Write { has_where: <a WHERE keyword outside quotes/comments> }`; `CREATE`, `ALTER`, `DROP`, `TRUNCATE`, `RENAME`, `GRANT`, `REVOKE` → `Ddl`; anything else (including `SELECT ... INTO`, `SELECT ... FOR UPDATE`, a second statement after `;`, `CALL`, `SET`, `LOCK`) → `Unknown`. `SELECT` containing ` INTO ` or ` FOR UPDATE` or `FOR SHARE` outside quotes → `Unknown`.
  Scanner: one pass over `char_indices`, states Normal / Single / Double / Backtick / LineComment / BlockComment / Dollar(tag); input capped at 1 MiB (longer → `statement_ranges` returns one range covering all, `classify` returns `Unknown`).
- Security steps: `classify` fails closed (Unknown = write); the scanner is linear (no backtracking, no regex); a test feeds 1 MiB of `'` and must finish (time it under 1 s on the test machine).
- Tests (`sql.rs`): `classify("select 1") == Read`; `classify("  -- c\nSHOW TABLES") == Read`; `classify("UPDATE t SET a=1") == Write{has_where:false}`; `classify("update t set a='where' ") == Write{has_where:false}` (WHERE inside quotes ignored); `classify("DELETE FROM t WHERE id=1") == Write{has_where:true}`; `classify("WITH x AS (DELETE FROM t RETURNING *) SELECT * FROM x") == Unknown`... (rule: WITH containing DELETE → Unknown); `classify("SELECT * INTO OUTFILE '/tmp/x' FROM t") == Unknown`; `classify("SELECT 1; DROP TABLE t") == Unknown`; `classify("DROP TABLE t") == Ddl`; `classify("CALL p()") == Unknown`. `statement_ranges("a;b")` == `[0..1, 2..3]`; `statement_ranges("select ';';x")` has 2 ranges; `statement_ranges("$$a;b$$;c")` has 2; `statement_ranges("-- a;b\nc")` has 1; `format_count(412) == "412"`, `format_count(1_200) == "1.2k"`, `format_count(48_900) == "48.9k"`.
- Commit: `feat(zenith_db): crate, model, driver trait and SQL safety rules`

### Chunk 44.2 — Connection store, Keychain, project detection

- Goal: load/save `.zenith/databases.json` (no passwords), passwords in the Keychain bound to the target, detect `.env` / `wp-config.php` settings.
- Files: NEW `src/store.rs`, `src/secrets.rs`, `src/detect.rs`; EDIT `settings_content/src/zenith.rs` (add `pub database: Option<ZenithDatabaseSettingsContent>` in `ZenithSettingsContent` and the struct with `enabled: Option<bool>` (default true) and `dock: Option<crate::DockPosition>` (default right), copy `ZenithDeploySettingsContent` `zenith.rs:127-138`), `src/zenith_db.rs` (`DatabaseSettings` + `impl Settings`, copy `zenith_deploy.rs:38-56`).
- Steps:
  1. `secrets.rs`: copy `zenith_deploy/src/secrets.rs:1-122` (trait `Keychain`, `SystemKeychain`, `Lookup`, `load_password`, `save_password`, `delete_password`, timeout) with `keychain_key = format!("zenith-db:{id}")` and `target_account(c)` = length-prefixed `kind|user|host|port|database|file` (same style as `secrets.rs:53-66`). Comment at top: `// shortcut: second copy of zenith_deploy::secrets; extract to zenith_core when plan 15 lands.`
  2. `store.rs`: `ConnectionStore` entity (Global like `ServerStore::global`, `zenith_deploy.rs:58-70`): `load(project_root)` reads `<root>/.zenith/databases.json` through the project `Fs` on a background task (≤ 256 KiB, else error "databases.json is larger than 256 KB"); `save` writes it (create `.zenith/` if missing). Schema `{ "connections": [ConnectionConfig] }`. Unknown fields ignored. Validation on load: `name` ≤ 200 chars, `host` has no whitespace/control chars and does not start with `-`, `port` 1-65535, SQLite `file` relative, no `..` component, resolved inside the project root (reject otherwise; the connection shows as invalid in the panel).
  3. `detect.rs`: `pub struct Detected { pub source: &'static str /* ".env" | "wp-config.php" */, pub kind: DbKind, pub host: String, pub port: Option<u16>, pub database: String, pub user: String, pub password: Option<String>, pub keys: Vec<&'static str> }`; `pub fn from_env(text: &str) -> Option<Detected>` (keys `DB_CONNECTION` mysql|pgsql|sqlite, `DB_HOST`, `DB_PORT`, `DB_DATABASE`, `DB_USERNAME`, `DB_PASSWORD`; values unquoted from `"…"` or `'…'`; `#` comments; `export ` prefix allowed); `pub fn from_wp_config(text: &str) -> Option<Detected>` (lines matching `define(` + quoted name `DB_NAME|DB_USER|DB_PASSWORD|DB_HOST` + `,` + quoted value + `)`; host `"localhost:3307"` splits the port). Both: cap 64 KiB and 2 000 lines; never evaluate PHP or env expansion (`${X}` kept literally and the field marked "not resolved").
- Security steps: no password in `databases.json` (test asserts the serialized JSON has no `"password"` key); Keychain account bound to the target; `.env` password never logged (`log::` calls get only key names); path checks for SQLite `file`.
- Tests: `from_env` with the board's keys → kind Mysql, host `127.0.0.1`, port 3306, keys `["DB_HOST","DB_PORT","DB_DATABASE","DB_USERNAME"]`; quoted and `export` variants; `from_wp_config` of `define( 'DB_HOST', 'localhost:3307' );` → port 3307; `${DB}` stays literal; 70 000-char input returns `None`. Store: round trip with a FakeFs; host `"-oProxyCommand=x"` rejected; SQLite file `"../x.db"` rejected. Secrets: account changes when host changes (copy the deploy test idea `secrets.rs:166-215`).
- Commit: `feat(zenith_db): connection store, keychain and project detection`

### Chunk 44.3 — Database panel (tree)

- Goal: right-dock panel with connection tree, counts, read-only pill, footer, toolbar.
- Files: NEW `src/panel.rs`; EDIT `src/zenith_db.rs` (`panel::init(cx)`), `assets/keymaps/zenith.json` (context `DatabasePanel`: `"secondary-r": "zenith_db::Refresh"`).
- Steps:
  1. Actions `actions!(zenith_db, [ToggleFocus, NewConnection, Refresh, OpenConsole, Disconnect])` with doc comments.
  2. Panel impl: copy `zenith_deploy/src/panel.rs:2347-2398` with `persistent_name` "Database Panel", `panel_key` "DatabasePanel", icon `IconName::Server`… use `IconName::Table` (exists), tooltip "Database", priority 14, position from `DatabaseSettings.dock`.
  3. Tree model: `enum Node { Connection(id), Database(id, db), Group(id, db, Tables|Views), Table(id, db, name), Column(id, db, table, idx) }`; `expanded: HashSet<NodeKey>`; children loaded lazily through the connection's `Arc<dyn DbDriver>` on `cx.background_spawn` style tasks stored in `operations: HashMap<String, Task<()>>` (pattern `panel.rs:177-178`, `:594-667`). Connect happens on first expand of a connection row (user action). Password: `secrets::load_password`; when `Missing` and `save_password` is false, open the connection dialog on that connection with focus on Password.
  4. Rows per §4: connection row = `StatusDot` + name + `read-only` pill when `read_only` + engine/version end slot (from `info()`, else kind label). Table rows: `IconName::Table` + name + `format_count(rows_estimate)` end slot. Column rows: PK `IconName::Hash` else spacer, name, mono type end slot. Group rows "tables"/"views" with child count.
  5. Toolbar: `IconButton`s `db-new` (Plus, `NewConnection`), `db-refresh` (RotateCw, `Refresh`), `db-console` (Terminal, `OpenConsole` on the selected connection), `db-disconnect` (Disconnected icon, `Disconnect`). Each through a `pressed` wrapper (copy `panel.rs:1606-1621`) so Enter does not reach the tree.
  6. Footer `"{n} connections · {m} read-only"`. Empty: `EmptyState::new(IconName::Table, "No connections").description("Add one with + or from this project's .env.").action(ZButton::primary("db-empty-new", "New connection"))`.
  7. Keyboard: `menu::SelectNext/SelectPrevious/Confirm` (Confirm expands/collapses; on a table opens a console with `SELECT * FROM <quoted table> LIMIT 500`), `Left`/`Right` collapse/expand bound in `zenith.json` context `DatabasePanel`: `"left": "zenith_db::Collapse"`, `"right": "zenith_db::Expand"` (add both actions).
  8. Identifier quoting helper in `sql.rs`: `pub fn quote_ident(kind: DbKind, name: &str) -> String` (MySQL backticks, doubled inside; Postgres/SQLite double quotes, doubled inside). Tested.
- Tests (FakeDriver installed via `cx.set_global(Drivers(..))`): `expanding_connection_lists_databases`; `table_row_shows_count` ("3,207" rows → "3.2k"); `footer_counts_read_only`; `quote_ident(Mysql, "a`b") == "`a``b`"`, `quote_ident(Postgres, "a\"b") == "\"a\"\"b\""`; `confirm_on_table_opens_console`.
- Commit: `feat(zenith_db): database panel with connection tree`

### Chunk 44.4 — Connection dialog

- Goal: "Data Source · New / Edit" dialog with kind list, detected-settings banner, fields, Keychain, read-only, confirm writes, SSH (disabled), Test Connection.
- Files: NEW `src/dialog.rs`; EDIT `assets/keymaps/zenith.json` (`"context": "ZenithDialog"` already binds Tab via UI-01; add `{ "context": "DbConnectionDialog", "bindings": { "cmd-enter": "menu::SecondaryConfirm" } }` and the same for `"DbConnectionDialog > Editor"`).
- Steps:
  1. `ConnectionDialog` `ModalView` (`fade_out_background` true) rendered in `DialogFrame` (UI-01) with `.max_width(px(900.))` (UI-41 41.1). Root `key_context("DbConnectionDialog")`.
  2. Left list: MySQL / MariaDB, PostgreSQL, SQLite (selectable `ZRadio`-like rows, `Role::RadioGroup`); SQL Server, Redis, MongoDB as disabled rows with "later". Selecting a kind sets the default port (3306 / 5432 / none) only if the port field still holds the previous default.
  3. Detect banner: on open, read `<root>/.env` then `<root>/wp-config.php` through the project `Fs` (background) → `detect::from_env` / `from_wp_config`; show `ZBanner(Tone::Info)` title "Found database settings in this project." + `format!("{} has {}. Read as text; nothing is run.", source, keys.join(", "))` + "Use .env" (or "Use wp-config.php") button that fills the fields (password stays in memory only until OK).
  4. Fields (`zenith_ui::TextField` + `field`): Name, Host + Port (port `w(px(80.))`), User, Password, Database. UI-01's `TextField` has no mask option, so Password is an `Editor::single_line` with `editor.set_masked(true, cx)` (`crates/editor/src/editor.rs:9103`) inside the same field styling; SQLite shows File + "Browse…" (`cx.prompt_for_paths` with `PathPromptOptions { files: true, directories: false, multiple: false, prompt: None }` like `zenith_deploy/src/dialog.rs` `browse_mapping`) instead of Host/Port/User/Password.
  5. `ZCheckbox`es: "Save password in the Keychain" (+ lock icon), "Read-only connection" (+ `Badge::new("default", Tone::Ok)`, default on), "Confirm writes (UPDATE or DELETE without WHERE, DDL)" (default on), "Use SSH tunnel" disabled with `Badge::new("later", Tone::Neutral)`.
  6. Footer start: `ZButton::secondary("db-test", "Test Connection").icon(IconName::Link)`; result `ZBanner` Ok: `format!("{} · session set to READ ONLY · {} ms", info.version, ms)` (the "session set to READ ONLY" part only when `info.read_only_session`), title "Connected."; Error: `ZBanner(Tone::Error).title("Test failed.")` + cleaned error (control chars removed, 300 chars). Footer end: Cancel (esc keycap), OK (⌘↩ keycap; disabled until Name and (Host or File) are set).
  7. OK: validate (same rules as store load), save config through `ConnectionStore`, then the password: `save_password` when the box is on, else keep it in a session map `HashMap<id, String>` on the store (memory only); delete a stored one when the box was turned off.
- Security steps: password never written to JSON or logs; detected password used only after the user presses "Use .env"; Test uses the typed password, never the stored one for a changed target (same rule as deploy dialog `dialog.rs:3699` message); error text cleaned.
- Tests: `use_env_fills_fields` (FakeFs `.env` with board keys → host field "127.0.0.1"); `ok_disabled_without_host`; `test_connection_reports_read_only_session` (FakeDriver info `read_only_session: true` → banner text contains "session set to READ ONLY"); `ssh_checkbox_is_disabled`; `json_has_no_password` after OK with Keychain off.
- Commit: `feat(zenith_db): data source dialog with detection and test connection`

### Chunk 44.5 — Console item, run at cursor, write safety

- Goal: a console tab bound to a connection; ▶ gutter per statement; ⌘↩ runs the statement at the cursor; read-only block and write confirmation.
- Files: NEW `src/console.rs`; EDIT `assets/keymaps/zenith.json` (context `DbConsole > Editor`: `"cmd-enter": "zenith_db::RunStatement"`, `"cmd-.": "zenith_db::CancelQuery"`).
- Steps:
  1. `DbConsole` = `Item` (pattern `crates/zenith_local_history/src/history_view.rs:800-830`) with `editor: Entity<Editor>` (`Editor::multi_line`, `editor.rs:1834`; language SQL via `languages.language_for_name("SQL")` if registered, `crates/language/src/language_registry.rs:636`, else plain), `connection_id`, `database`, `results: Vec<ResultTab>`, `active_result`, `_run: Option<Task<()>>`. Tab text `format!("console [{database}]")`, icon `IconName::Terminal`. Root `key_context("DbConsole")`.
  2. Chips: register per pane with `zenith_rails::tab_bar_end` (`tab_bar_end.rs:57-65`), visible when the active item is a `DbConsole`: connection chip (`Select`, menu of connections), schema chip (`Select`, menu of `databases()`), Run button. Copy the per-pane attach code of `crates/zenith_markdown/src/zenith_markdown.rs:39-87`.
  3. Gutter ▶: creases at each statement start (copy `zenith_http/src/gutter.rs:65-129`, rows from `sql::statement_ranges`), button aria label `"Run statement {n}"`; recompute on `EditorEvent::BufferEdited` (debounced 150 ms with a stored timer task).
  4. Run (`RunStatement`): range = selection if non-empty, else `sql::statement_at(text, cursor)`; trim; empty → nothing. Gate:
     - connection `read_only` and `classify != Read` → result tab shows the read-only block banner; nothing is sent.
     - `confirm_writes` and (`Write { has_where: false }` or `Ddl` or `Unknown`) → `window.prompt(PromptLevel::Warning, title, Some(detail), &[PromptButton::cancel("Cancel"), PromptButton::new("Run anyway")], cx)` (API as `zenith_deploy/src/dialog.rs:857-858`); title `"Run UPDATE without WHERE?"` / `"Run DDL statement?"` / `"Run this statement?"`; detail names the connection. Default answer Cancel.
     - else run: `driver.query(database, sql, 500, 0)` on a task stored in `_run`.
  5. Cancel (`CancelQuery`): drop `_run`; result tab state `Cancelled`.
  6. Current statement tint: NOT built. `Editor::highlight_background` (`crates/editor/src/editor.rs:9613`) takes a `HighlightKey` enum value (`crates/editor/src/display_map.rs:158-189`); a new variant is an upstream edit. The gutter ▶ marks statements instead (§10 Q7).
- Security steps (security-engineer): every statement goes through `classify` before any driver call; read-only connections never call `query` with a non-Read statement (test with a FakeDriver that panics on any call for that case); confirmation default = Cancel; the statement shown in the prompt is the exact text sent.
- Tests: `read_only_blocks_update` (read-only fake, run `UPDATE t SET a=1` → no driver call, banner drawn); `update_without_where_asks` (`cx.simulate_prompt_answer("Cancel")` → no call; `"Run anyway"` → one call); `select_runs_without_prompt`; `cmd_enter_runs_statement_at_cursor` (text `select 1;\nselect 2;`, cursor on line 2 → fake receives `"select 2"`); `cancel_drops_query` (gated fake).
- Commit: `feat(zenith_db): SQL console with run at cursor and write safety`

### Chunk 44.6 — Results grid and states

- Goal: result tabs, virtualised read-only grid, footer, Fetch next 500, empty/running/error states, status bar items.
- Files: NEW `src/grid.rs`, `src/status.rs`; EDIT `src/console.rs`.
- Steps:
  1. `ResultTab { sql: String, state: ResultState }`, `enum ResultState { Running { started: Instant }, Rows(QueryResult, fetched_at: SystemTime), Affected(u64, Duration), Empty(Duration), Failed(SharedString), Blocked(SharedString), Cancelled }`. One tab per run, max 10 (oldest dropped). Tabs `ZTab` "Result N".
  2. `grid.rs`: `pub fn column_widths(result: &QueryResult) -> Vec<Pixels>`: per column max of header and first 50 values, `chars * 7.5 + 20`, clamped 60..=480 (pure, tested). Render: header `h_flex` (name semibold + type small mono muted), body `uniform_list("db-grid", rows.len(), ..)` with row `h(px(26.))`, number cell `w(px(40.))` right-aligned `Color::Custom(c.editor_line_number)`, value cells `w(width).px(px(10.)).overflow_hidden()` with `Label::new(value).truncate()`; NULL as `Label::new("NULL").color(Color::Placeholder)`; numbers right-aligned when the column type starts with `int`, `bigint`, `decimal`, `numeric`, `float`, `double`, `real`. Whole grid inside `div().overflow_x_scroll()` with width = sum of widths. Row select by click and ↑/↓; `Cmd-C` copies the selected row tab-separated (`cx.write_to_clipboard`).
  3. Values are server data: cap each cell at 1 000 chars for display, replace control chars with `·`.
  4. Footer: `"{n} rows"` (`Color::Success`), `"{ms} ms"`, `"fetched {HH:MM:SS}"` (UTC from `SystemTime`, pure helper), right `ZButton::ghost("db-fetch-next", "Fetch next 500")` when `more` → `query(.., 500, offset + 500)` appended.
  5. States: `Running` → `Spinner` + `"Running…"` + `"{s:.1} s elapsed"` (100 ms redraw task like UI-43 43.2) + `ZButton::secondary("db-cancel","Cancel")`; `Empty` → `ZBanner(Tone::Info).title("0 rows")` with first 80 chars of the SQL · ms; `Failed` → `ZBanner(Tone::Error)` with cleaned message (+ "Go to error" only when the message contains `line N` and `column M` parsed by a small digit scanner: move the console cursor there); `Blocked` → read-only banner text from §1; `Affected` → `ZBanner(Tone::Ok).title(format!("{n} rows affected"))`.
  6. `status.rs`: left item `"Database: {database} connected"` while the active item is a connected `DbConsole` (pattern `zenith_agent_review/src/status.rs:27-33`).
- Tests: `column_widths` (header "id" with values "1".."9" → 60 px min; a 100-char value → 480 px max); `null_renders_placeholder`; `fetch_next_appends` (fake with 1 200 rows → after one Fetch next, 1 000 rows, `more` true); `error_with_position_moves_cursor` ("at line 2 column 8" → cursor (1,7)); `running_shows_cancel` (gated fake).
- Reviewers: performance-engineer (100 000-row fake: scroll must not allocate per frame beyond visible rows).
- Commit: `feat(zenith_db): results grid, states and status item`

## 6. Upstream hooks

| File | Anchor line | Inserted line | Why not in a zenith crate |
|---|---|---|---|
| `Cargo.toml` (root) | `"crates/zenith_deploy",` (members, line 256) | `    "crates/zenith_db",` | workspace members are listed explicitly |
| `Cargo.toml` (root) | `zenith_deploy = { path = "crates/zenith_deploy" }` (line 559) | `zenith_db = { path = "crates/zenith_db" }` | workspace dependency for the umbrella |

Total 2 upstream lines. `crates/settings_content/src/zenith.rs`, `crates/zenith/**` and `assets/keymaps/zenith.json` are fork files.

## 7. Visual acceptance

Only possible once plan 12 E1 drivers exist (before that, Connect reports "No database drivers in this build."). Owner, a build with the `database` feature on, Zenith Dark:
1. Database panel right: connection rows with green dot, engine at right, "read-only" pill with lock on the replica; tables with counts; columns with mono types; footer "3 connections · 1 read-only".
2. "+" opens "Data Source · New": kinds list with three greyed "later" rows; in a Laravel project the blue "Found database settings in this project." banner; "Use .env" fills fields with the password as dots.
3. Test Connection: green "Connected. MySQL 8.0.x · session set to READ ONLY · N ms" on a read-only connection.
4. Console tab "console [db]" with connection and schema chips and blue "Run ⌘↩" at the tab row end; ▶ on each statement; ⌘↩ runs the statement at the cursor.
5. Grid: 26 px rows, 40 px number column, NULL greyed, numbers right-aligned; footer "500 rows · N ms · fetched HH:MM:SS"; "Fetch next 500" appends.
6. `UPDATE wp_posts SET post_status='draft';` on a writable connection: native warning "Run UPDATE without WHERE?" with Cancel default. On the read-only one: red "Blocked: connection … is read-only." and nothing runs.
7. A long query: "Running… N s elapsed" + Cancel; ⌘. cancels. A syntax error: red banner, "Go to error" moves the cursor.
8. Keyboard: panel tree ↑↓←→ and Enter; dialog Tab order kinds → fields → checkboxes → Test → Cancel → OK; every icon button has a tooltip.

## 8. Risks and pitfalls

- **Classification is a safety gate**: never default an unknown statement to Read. Keep the tests literal; add one per new keyword.
- **Two SQLite libraries**: if plan 12 E1 uses `sqlx` with the `sqlite` feature, `libsqlite3-sys` may clash with upstream's SQLite (`sqlez`). Check before E1 (§10 Q1).
- **Main thread**: file reads (`.env`, `databases.json`) and all driver calls on background tasks; the grid computes widths once per result, not per frame.
- **Dropped Task cancels**: store every driver task (`operations`, `_run`); `detach()` makes Cancel a lie.
- **Secrets**: never log or display `.env` values except host/port/user/database; the password field is masked.
- **Feature off by default**: `cargo check -p zenith` alone does not compile `zenith_db`; always gate with `--features database` (preamble).
- **Re-entrancy**: prompts and dialogs open with `window.defer` from panel clicks (pattern `zenith_deploy/src/panel.rs:1462-1473`).

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith (a Zed fork). Repo: /Users/radiustheme/GithubRepos/zed. Branch: create ui/44-database from develop.
Follow /private/tmp/claude-501/-Users-radiustheme-GithubRepos-zenith/a39798fb-dce7-41b3-a77c-6b4f64884a39/scratchpad/ui-plans/UI-44-database.md, chunk 44.1 only. Repeat for chunk 44.N when told "go".
Prerequisite: crates/zenith_ui exists (UI-01) and DialogFrame::max_width exists (UI-41 chunk 41.1). If not, stop and report.
Fork rules:
- New code only in crates/zenith_db, crates/zenith (umbrella), crates/settings_content/src/zenith.rs and assets/keymaps/zenith.json. Upstream: only the 2 root Cargo.toml lines in §6.
- New crate licence GPL-3.0-or-later (script/new-crate default).
- Nothing user-visible says "Zed".
- README.md must start with the "> [!IMPORTANT]" review line; add it if missing, never remove it.
- Do not add any dependency that is not already in the root [workspace.dependencies]; do not add sqlx in this plan.
- Never delete, skip, loosen or rewrite a test. Never push.
Gates (run unpiped, report exit codes):
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
  cargo check -p zenith --features database
  cargo nextest run -p zenith_db
  cargo clippy -p zenith_db --tests -- -D warnings
Where the plan says "check with grep ... if absent stop and report", do exactly that. If an API does not compile, stop and report the error instead of guessing.
Report: files changed, gate commands with exit codes, tests added, screenshots the owner must take (§7).
```

## 10. Open questions for the owner

1. **Drivers (plan 12 E1)**: who plans them, and SQLite via `sqlx` (risk: second SQLite library next to upstream's) or via upstream `sqlez` read-only? Recommend: lead-engineer spike on the link question first; MySQL/PostgreSQL through `sqlx` with `gpui_tokio`.
2. **Ship the UI before drivers?** Recommend: build it behind the off-by-default `database` feature; turn the feature on in `default` with E1.
3. **Schema view tabs, Edit row, pending edits, Export, Columns, filter, SSH tunnel**: board marks them assumed/later; plan 12 v1 is read-only. Recommend: after v1 ships.
4. **Connections file in the project (`.zenith/databases.json`) vs the user data dir** (like deployment servers): the project file is shareable but a cloned repo controls it. Recommend: keep the project file (plan 12) with the target-bound Keychain rule, read-only default and user-initiated connect.
5. **Board's "about 3,207 rows" in the confirmation**: needs a count query before asking (one more round trip). Recommend: show the table's `rows_estimate` when the panel already loaded it, else omit.
6. **PK icon**: there is no key icon in `IconName`; `Hash` is used. Recommend: add a key SVG to Zenith's icon set later.
7. **Current-statement tint** in the console needs a new `HighlightKey` variant (one upstream line in `crates/editor/src/display_map.rs`). Recommend: skip; the gutter ▶ is enough.
