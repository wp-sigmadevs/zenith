<!-- Written by the lead-engineer agent (Opus), 2026-12-30, from reading only. Replaces T-B of 2026-12-27-problems-todo-plan.md. -->

# TODO panel, part two (T-B)

Built with the recommendations of section 7 until the owner says otherwise. Lines are commit `422eced97b`. `TODO` = `crates/zenith_todo/src/zenith_todo.rs`. Board = `project-docs/mockups/claude-design-v3/g5-panels/33-todo.html`.

## 1. Decisions

**Scope**
- Only `TODO` changes. No upstream lines (0/5), no `Cargo.toml` or `Cargo.lock` edit, no new file. Tier T2.
- **Buckets:** all fork crate. It is panel UI and task control over existing project search and git, so no language server or extension can do it.
- **Upstream overlap:** nothing found in the code I read. zed.dev was not checked.
- **"Saving during a full scan brings old rows back" belongs in T-B.** Streaming swaps rows per file, so the fix is one set of saved files. `rescan_buffer` → `finish` (:1033, :1052) also ends the "scanning" state while the scan still runs. Same fix.

**Scan**
- **Rows swap per file.** Old rows stay until their file is reported; files never reported leave at the end. This keeps selection, focus and authors. On a scope change, rows outside the new scope leave at once.
- **N** = sum of `visible_file_count()` over `visible_worktrees` (`crates/worktree/src/worktree.rs:2847`). Read once at the start and once more on `SearchResult::Searching`, so the spoken text changes at most twice. Format with `ui::utils::format_number_with_commas`. No percentage.
- **Current File scope shows no scan UI.** It rescans on every tab change and would flicker.
- **Rows are built in the background**, in batches of at most 200 files or 2,000 matches. The first batch shows at once, later ones at most every 100 ms.

**Blame**
- It starts when the scan ends or is stopped, not per batch: restarting it per batch would kill and restart git each time.
- **Cap = the first 200 distinct files in list order.** Files over 1,000,000 bytes and files outside a repository count towards the 200 and get no author. Files past the cap lose any cached author, so the notice is literally true.

**"You"**
- Your own lines become `You` when they are stored, so the row, avatar, menu, filter and spoken label all follow, as on the board. A match is global git name OR email.
- The menu entry shows whenever the identity is known, and is absent when `get_git_committer` returns nothing (`crates/git/src/repository.rs:1359`; always empty in tests).

**Banner**
- **When it recomputes:** panel shown, Refresh, save, `RepositoryEvent::HeadChanged`, active repository changed. HeadChanged is my addition: without it the banner still says "This commit adds…" after you commit.
- 500 ms debounce. `Repository::diff` (`crates/project/src/git_store.rs:10084`) goes into the serial git queue and cannot be cancelled, so "save all" must not queue 50 diffs.
- Never while the panel is hidden, and never in an untrusted project.
- `staged` = `status_summary().index` has any added, modified or deleted, or `conflict > 0`. That is close to `has_staged_changes` (`crates/git_ui/src/git_panel.rs:6691`).
- Diff text over 5,000,000 bytes → no banner. The commit prompt still checks it.
- `hold_commit` (:2298) and `new_todo_lines` (:2257) stay as they are.

**No existing test changes.** Keep these as they are, because tests use them:
- Signatures: `finish(items, bool, Option, cx)`, `rescan_buffer(buffer, cx)`, `refresh(cx)`, `set_scope(scope, cx)`, `apply_blame(cx)`, `line_blame(&entries, row, now)`, the five arguments of `summary_text`.
- Fields: `items`, `blame`, `blaming`, `limit_reached`, and `FileBlame`'s three fields.

## 2. State and task lifecycle

```rust
struct Scan { seen: HashSet<EntityId>, saved: HashSet<EntityId>, first: bool, files: usize }
struct Me { name: Option<String>, mail: Option<String> }
struct Banner { lines: Vec<(String, String)>, title: SharedString, message: SharedString, detail: SharedString }
// TodoPanel: `scanning: bool` becomes `scan: Option<Scan>`. New fields:
stopped: bool, active: bool, blamed_files: HashSet<EntityId>, blame_capped: bool,
authors: BTreeSet<SharedString>, me: Option<Me> /* None = not asked yet */,
banner: Option<Banner>, closed_banner: Vec<(String, String)>, banner_task: Task<()>
```

| Task | Does | Dropped by | Dropping it ends |
|---|---|---|---|
| `scan_task` | receive → batch → background build → `add_files` → `end_scan` | rescan, scope change, Stop. Not by hiding | the search (its `task_handle` lives inside) |
| `buffer_tasks[id]` | search of one saved file | rescan, next save of that file | that search |
| `blame_task` | identity once, then one file at a time | rescan, scope change, hide, every `finish` | `git blame` (`kill_on_drop`, `crates/git/src/blame.rs:111`) |
| `banner_task` | 500 ms wait → diff → background parse | next trigger, hide | the wait and parse, not a queued diff |

| Race | Prevented by |
|---|---|
| Scan reports a file from before a save | `rescan_buffer` puts the id in `scan.saved` first; `add_files` skips those ids |
| A save finishes during a scan | if `scan.is_some()`: swap that file's rows and rebuild, never `finish` |
| Scan end removes the saved file | `end_scan` keeps `seen ∪ saved` |
| Old scan reports into a new scope, or after "No file is open." (:944-949 leaves the old task running today) | rescan drops `scan_task` and clears `scan` before any early return; `add_files` and `end_scan` do nothing when `scan` is None |
| Marker text deleted since the search | an empty match gives no row |
| Blame for older text | `apply_blame` compares versions, as today |
| Authors arrive before the identity | the blame task reads the identity first |
| Selection waits for authors that never come (past the cap) | `awaits_authors` (:1263) also requires `blamed_files.contains(id)` |
| Hidden panel starts blame on a save | `refresh_blame` does its bookkeeping, then returns if `!active` or `scan.is_some()` |
| Older diff lands after a newer save | `banner_task` is replaced |

**Main thread (4 ms)**
- The indeterminate bar redraws the panel every frame, so remove two full-list walks per frame: cache `authors` (:1749), and look up `file_path` (:1881) with `partition_point`, since items are sorted by path.
- `line_blame` (:680) becomes a binary search; sort the entries in the background first.

## 3. Steps (one commit each, in order; one builder, since it is all one file)

**S1 `refactor(zenith_todo): build rows in the background`**
- `search` (:900) returns `Result<SearchResults<SearchResult>, SharedString>`. A small async `collect` serves `rescan_buffer`.
- Split `todo_items` (:1542) into `Found::read(buffer, ranges, cx) -> Option<Found>` (snapshot and paths, main thread) and `Found::items(self) -> Vec<TodoItem>` (background). Add the empty-match guard.

**S2 `fix(zenith_todo): stream the scan and keep saved files`**
- `rescan` (:939) order: drop scan, blame and buffer tasks; `scan = None`; `stopped = false`; remove rows outside the scope and rebuild; the early returns; then `scan = Some(Scan { first: items.is_empty(), .. })`.
- The loop needs no new dependency (`gpui::FutureExt::with_timeout`):

```rust
loop {
    let full = pending.len() >= BATCH_FILES || matches >= BATCH_MATCHES;
    let next = if pending.is_empty() {
        Ok(rx.recv().await)
    } else if full {
        Err(())
    } else {
        let now = cx.background_executor().now();
        let wait = shown.map_or(Duration::ZERO, |at| SHOW_EVERY.saturating_sub(now - at));
        rx.recv().with_timeout(wait, cx.background_executor()).await.map_err(|_| ())
    };
    match next {
        Ok(Ok(result)) => { /* Buffer → pending; LimitReached → flag; Searching → recount files */ }
        Ok(Err(_)) => break,            // channel closed
        Err(()) => { /* flush; shown = Some(now) */ }
    }
}
// flush the rest, then end_scan(limit_reached)
```

- Flush: `Found::read` on the main thread (skip files outside `changed_paths`), build in the background, then `add_files(Vec<(EntityId, Vec<TodoItem>)>, cx)`. A file with zero items must still be passed, so its old rows go.
- `add_files`: skip `saved`, add to `seen`, remove those files' rows, extend, sort, apply blame to those files only, rebuild.
- `end_scan(limit_reached, cx)`: keep `seen ∪ saved`, then `finish(items, limit_reached, None, cx)`.
- `stop_scan(window, cx)`: drop the task, `scan = None`, `stopped = true`, `refresh_blame`, rebuild, focus `list_focus`.
- `rescan_buffer` (:999): mark `saved` at the top, before the scope check; finish as in the race table.
- `authors` cache (filled in `rebuild_rows` :1228 and per blamed file) and the `file_path` lookup.

**S3 `feat(zenith_todo): scanning state with Stop`**
- `status_text` (:1216) order: scanning and not Current File → `scanning_text(files)`; stopped → `Scan stopped`; limit reached; updated.
- While `first` applies, the block says the scan text and the toolbar status is empty, so it is announced once.
- `render` (:2249-2251) becomes toolbar, patterns, banner, body, cap notice. The body wraps `render_list` (:2164) while `first` applies. In that state an empty list draws nothing, not "Scanning…". The list container and its focus handle are always drawn.
- `render_filtered_empty` (:2099): `reading` is also true while a scan runs.

**S4 `perf(zenith_todo): bound blame to 200 files`**
- `set_active` (:2442): ignore a repeated value. True → `refresh_blame` if already scanned. False → drop the blame and banner tasks.
- `refresh_blame` (:1080): stop after 200 distinct files and set `blame_capped`; retain only those files; always replace the old task.
- `finish` (:1058-1059): call `refresh_blame` before `apply_blame`.
- After each file: update only its items. With no author or age filter, only `cx.notify()`. With one, rebuild if 100 ms have passed since the last rebuild, and once at the end. Add a `#[cfg(test)] rebuilds: usize` counter.

**S5 `feat(zenith_todo): name your own lines You`**
- `const YOU: &str = "You"` and `fn is_me(entry: &BlameEntry, me: &Me) -> bool`. Mail keeps its `<…>`: trim it and compare without case.
- Rewrite `entry.author` in the background step.
- `render_author_filter` (:1754): Anyone, You, names, Not committed yet.
- `avatar` (:1622): `YOU` picks fill 0 (blue on the board).

**S6 `feat(zenith_todo): banner for the TODOs a commit adds`**
- Pure `fn banner(diff: &str, regex: &Regex) -> Option<Banner>`: uses `new_todo_lines`, one label per line (its first comment marker), counts sorted high to low and then by name, files = distinct paths.
- Trust gate: `can_trust` for every visible worktree, as in `crates/zenith_php_tools/src/zenith_php_tools.rs:1126-1134`. Copy the call; do not add the dependency.
- Subscribe to `git_store` in `new` (:767).
- × stores `closed_banner = lines`; the banner returns when the set changes.

**Check after each step, on GitHub** (push to a `test/**` branch, on the owner's word; `zenith-tests.yml` already has `-p zenith_todo`): `cargo test --locked -p zenith_todo --lib`, clippy `--all-targets -- -D warnings`, `cargo check --locked -p zenith`.

**Reviewers:** Opus code + performance on S1, S2, S4. Opus code + security on S5, S6. Accessibility and `ux-reviewer` screenshots on S3, S5, S6.

## 4. UI table

| Element | Size and look | Text |
|---|---|---|
| First-scan block | padding 16 top/bottom, 14 sides, gap 10; order: head, bar, note, rows, Stop | |
| Head | gap 8; `Spinner::new("Scanning").size(px(15.))`; 13 px/600; `Role::Status` | `Scanning 1,204 files` / `Scanning 1 file`; `Scanning…` when 0 |
| Bar | `Progress::indeterminate`, 4 px, full width | label = the head text |
| Note | 12 px muted; `file_scan_exclusions` in the buffer font (`StyledText::with_font_family_overrides`); `Role::Label` with a label | `Respects .gitignore and file_scan_exclusions. Results appear as files finish.` |
| Rows | the real tree (the board's card draws a short form) | |
| Stop | `ZButton::secondary` + `IconName::Stop`, 24 h | `Stop` |
| Banner | between pattern row and list; `ZBanner::new(Tone::Warn, message).title(..).detail(..).strip()` = py 8, px 12, gap 10, icon 16, bar 3 | title `This commit adds 2 TODO items`; message `(1 FIXME, 1 TODO) in 2 changed files.`; detail `Review them before committing. Existing items are not counted.` |
| One item | same | `This commit adds 1 TODO item` / `(1 TODO) in 1 changed file.` / `Review it before committing. Existing items are not counted.` |
| Review | `ZButton::secondary`, 24 h; sets Changed Files, focuses the list | `Review` |
| × | hand-built like `filter_chip` (:2060): 30 × 24, icon 12 muted, no visible border; focuses the list. The kit's icon button is 24 × 24 | spoken `Dismiss` |
| Author menu | w 196, as today | `Anyone`, `You`, names, `Not committed yet` |
| Avatar of You | 18 round, blue | `Y` |

**Not on the board (see questions):**

| Element | Recommendation |
|---|---|
| Scan with rows already shown | no block; toolbar status `Scanning 1,204 files`, then Stop, left of Refresh |
| After Stop | toolbar status `Scan stopped` |
| Past the cap | line under the list: 30 h, px 12, 12 px muted, top line, `Role::Status`: `Author and age are known for the first 200 files.` Not `ToolFooter`, which draws a green check |

**Tab order:** … Age → (Stop) → Refresh → switches → filter → (Review → ×) → list → (Stop of the block).

**Announcements:** scan start, scan end ("Updated …"), Stop, cap notice, banner change. Nothing per batch or per blamed file.

## 5. Tests

`fixture` = the existing `panel_fixture` (a.txt: TODO one, FIXME two; b.txt: TODO three). `files(n)` = new helper: `f000.txt`…, each `// TODO: x\n`, with `.git` and blame author `Nadia`. "Hold the scan" = after `rescan`, set `panel.scan_task = Task::ready(())` and leave `scan` set.

| # | Setup | Action | Expected literal | Goes red if |
|---|---|---|---|---|
| 1 | files(300), items cleared | `rescan`, then loop `executor().tick()` | some tick has `scan.is_some() && !items.is_empty()`; end: 300 items, `scan.is_none()` | rows are applied only at the end |
| 2 | fixture; stale = `Found::read(a, [3..7]).items()` | hold scan; replace a.txt with `// TODO: new\n`; `rescan_buffer(a)`; park; `add_files([(a, stale)])`; `end_scan` after adding b | `["a.txt 1 item","1 // TODO: new","b.txt 1 item","1 // TODO: three"]` | the `saved` check is removed |
| 3 | as 2 | after the save parks | `scan.is_some()` | a save calls `finish` |
| 4 | fixture, hold scan | `add_files` with a only; `end_scan(false)` | `["a.txt 2 items","1 // TODO: one","2 // FIXME: two"]` | unreported files stay |
| 5 | fixture, hold scan, `select(4)` | `add_files` a with 1 item | selected text `1 // TODO: three`; row count 4 | selection is kept by index |
| 6 | fixture | `rescan`; `stop_scan`; park | `scan.is_none()`, 5 rows, status `Scan stopped` | Stop does not drop the task |
| 7 | fixture, no file open | `rescan`; `set_scope(CurrentFile)`; park | rows `[]`, summary `No file is open.` | the old scan is neither dropped nor ignored (sabotage both) |
| 8 | fixture, a.txt open | `set_scope(CurrentFile)`, no park | `["a.txt 2 items","1 // TODO: one","2 // FIXME: two"]`; status starts `Updated ` | rows outside the scope stay |
| 9 | none | `scanning_text(0 / 1 / 1204)` | `Scanning…` / `Scanning 1 file` / `Scanning 1,204 files` | plural or comma is lost |
| 10 | fixture, items cleared, hold scan | draw | tree has `"Scanning 2 files"`; bar 4 px; Stop 24 px; list focus kept | block is missing or steals focus |
| 11 | fixture, hold scan with rows | Tab from `Filter by age` | `Stop`, then `Refresh`; no `zenith-todo-scan-head` | block shows on Refresh |
| 12 | as 11, `tab_to("Stop")` | Enter | focus `a.txt, 2 items`; tree has `"Scan stopped"` | focus is lost |
| 13 | as 11, `tab_to("Stop")` | `end_scan` after adding both files; draw; park | focus `a.txt, 2 items` | focus is lost when the scan ends by itself |
| 14 | files(201), then files(200) | park | 201: `blame.len() == 200`, `items[199].blame` Some, `items[200].blame` None, notice in tree. 200: no notice | the cap is off by one or missing |
| 15 | repo with `big.txt` = TODO line + 1,000,000 × `x`, and `s.txt` | park | big: `entries` None, no author; s: author `Nadia` | the size limit is removed |
| 16 | fixture, `items[2].blame = ("Sentinel", 0)` | deliver authors for a.txt through the production function | `items[2]` still `Sentinel` | all rows are updated |
| 17 | files(3), all `outdated` | `refresh_blame`; `set_active(false)`; park; `set_active(true)`; park | all outdated; then none | hiding does not drop, or showing does not resume |
| 18 | files(3), all `outdated` | `refresh_blame`; `rescan` held; park | all still outdated | rescan does not drop blame |
| 19 | files(200), filter `Nadia`, all outdated, `rebuilds = 0` | `refresh_blame`; park | `rebuilds == 2` | one rebuild per file |
| 20 | files(201), row of file 201 selected | `set_author_filter("Nadia")` | `awaits_authors == false` | the cap is not known to the selection |
| 21 | entries 1..2 First, 2..3 Second | `line_blame` rows 0, 1, 2, 3 | `Not committed yet`, `First`, `Second`, `Not committed yet` | the binary search is wrong |
| 22 | me = `Nadia Karim`, `nadia@x.test` | `is_me`: same name; other name with `<NADIA@x.test>`; other name and mail; empty `Me` | true, true, false, false | trimming, case or fallback is lost |
| 23 | `me` set, `set_blame` with a second author | open the author menu | order `Anyone`, `You`, `Nadia Karim`, `Not committed yet`; with empty `Me` no `You` | order or hiding is wrong |
| 24 | diff of `new_todos_in_a_diff` | `banner` | `This commit adds 3 TODO items`, `(1 @todo, 1 HACK, 1 TODO) in 2 changed files.` | counts or files are wrong |
| 25 | diffs: 1 TODO; 3 TODO + 1 HACK; FIXME + TODO; no marker | `banner` | `(1 TODO) in 1 changed file.`; `3 TODO, 1 HACK`; `1 FIXME, 1 TODO`; None | plural or order is wrong |
| 26 | diff of 5,000,001 bytes with a TODO | `banner` | None | the size cap is removed |
| 27 | `panel.banner` set by hand | click ×; set the same lines; set other lines | hidden and focus on the list; hidden; shown | it returns after every save |
| 28 | as 27 | Review | scope `ChangedFiles`, focus on the list | |
| 29 | repo; `#[cfg(test)] diffs` counter | 3 saves; `advance_clock(500ms)` | `diffs == 1`; hidden panel: 0 | no debounce or no hidden check |
| 30 | `trusted_worktrees::init` (as `crates/zenith_inspections/src/tests.rs:1338`), untrusted | save; advance the clock | `diffs == 0` | the trust gate is removed |

`FakeGitRepository::diff` returns `""` (`crates/fs/src/fake_git_repo.rs:1414`), so nothing tests diff → banner end to end. 24–26 test the text, 27–28 the UI, 29–30 the calls.

## 6. Review focus

- Every early return in `rescan`: are all three tasks and `scan` cleared first?
- Can any path call `finish` while a scan runs?
- `add_files` with zero-item files, and with ids in both `seen` and `saved`.
- `awaits_authors`: hidden panel, cap, `outdated`, and an edit after a save. The fixes `e46fd80480` and `b5d18121d1` must still hold.
- Is blame strictly one at a time, and is no process started while hidden?
- Can any route to `Repository::diff` skip the trust gate?
- Main thread: `add_files` and `rebuild_rows` at 10,000 items, and what runs per frame while the bar moves.
- Focus when Stop, Review or × disappears, by key, mouse and by itself.

## 7. Owner questions (none blocks)

1. The board draws scanning only for the first open. When rows are already there (Refresh, new scope), keep the rows and show "Scanning 1,204 files" with Stop beside Refresh? **Rec: yes**; the full block would push the list down on every Refresh.
2. The board has no words or place for two states. Use "Scan stopped" in the toolbar and the "first 200 files" line under the list? **Rec: yes.**
3. The board puts Stop under the rows. In the default 240 px dock that leaves about 2 rows visible during the first scan. **Rec: follow the board**, and judge it on the screenshot.

## Issues

- BROKEN: a scan still running when you switch to Current File with no file open brings project rows back (:944-949). Fix: S2, test 7.
- BROKEN: saving during a scan ends the scanning state and can restore old rows. Fix: S2, tests 2 and 3.
- RISK: after you stage or unstage, the banner count is wrong until the next save, Refresh or commit. Fix: not done; the commit prompt is always right.
- RISK: the kit speaks a warning strip as an alert; the board says `role="status"`. Fix: not done, needs a `zenith_ui` option.
- RISK: the Changed Files scope searches the whole project and filters afterwards, so the 10,000-match limit can hide changed files. Existing. Fix: not done.
- RISK: a repository with its own `user.name` or `user.email` is not matched as You. Fix: not done.
- RISK: the working tree now holds someone else's uncommitted edits (`Cargo.lock`, `recent_projects`, `zenith_menus`, `zenith_welcome`). Fix: commit T-B by path only.
- UNKNOWN: real times against 4 ms at 10,000 items. Fix: measure on the home Mac.
- UNKNOWN: whether focus returns to the list when Stop vanishes by itself. It relies on `crates/workspace/src/workspace.rs:2040`. Fix: test 13; if red, move the focus explicitly.
- UNKNOWN: whether `rebuilds == 2` holds in the test scheduler (I expect its clock to stand still). Fix: the builder reports the real number before changing the literal.
- UNKNOWN: the look, and VoiceOver. Fix: screenshots; the owner runs VoiceOver.
- NOT DONE: plan docs 02, 15, 16 and 27 and the fork's `AGENTS.md` were not read for this plan.
- NOT DONE: UI-32 still has old line numbers, `Pill`, and "banner on rescan". Fix: docs-editor, after the build.

## As built (2026-12-30): built, not merged; tests on GitHub

Where the code differs from the plan above:

- **New palette action:** `zenith todo: stop scan`.
- **A commit author literally named `You`** who is not you is shown as `You (commit author)`.
- **Matches on lines over 10,000 bytes are left out,** so `new_todo_lines` did not stay as it was.
- **Announcements:** the status nodes are there, but the pinned gpui has no live-region API, so whether VoiceOver speaks their changes is unverified.

