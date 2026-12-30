# 21 — Project-wide Inspections & Problems Panel (F3)

## Goal

JetBrains "Inspect Code": run analyzers over the whole project (not just open files), browse/filter results, apply quick fixes, baseline support.

## Parity checklist

- [ ] Run on: project / directory / changed files (git) / current file (must)
- [ ] Analyzers: PHPStan, Psalm (opt), PHPCS (WPCS, PSR-12), PHP-CS-Fixer (dry-run), ESLint, TypeScript `tsc --noEmit`, Stylelint (opt), Rector (dry-run as "suggestions") (must)
- [ ] Problems panel: group by severity / analyzer / file / rule; filter; counts in status bar (must)
- [ ] Click → jump; inline diagnostics in open editors stay in sync (must)
- [ ] Quick fixes: PHPCBF/fixer for file/rule, ESLint `--fix`, Rector apply (preview via 09) (must)
- [ ] Suppress: add `@phpstan-ignore`, `// phpcs:ignore`, `eslint-disable-next-line` (must)
- [ ] Baseline awareness (phpstan-baseline.neon) + "only new problems since branch base" (must; critical for legacy WP code)
- [ ] Run before commit (pre-commit check in git panel) (later)
- [ ] Agent tool: `inspections_run` / `inspections_list` via MCP (06) so agents self-verify (must)

## UX

- Bottom panel "Problems" with toolbar: Scope ▾, Analyzers ▾, Run, Stop, Fix All (scope), Group by ▾.
- Status bar: ✗ errors ⚠ warnings (click → panel).
- Progress per analyzer.

## Architecture

- Crate `zenith_inspections`.
- `Analyzer` trait: `detect(project) -> bool`, `command(scope) -> Command`, `parse(output) -> Vec<Problem>`, `fix(problem|file) -> Option<Command>`.
- Machine formats: PHPStan `--error-format=json`, Psalm `--output-format=json`, PHPCS `--report=json`, ESLint `-f json`, `tsc --pretty false` (regex), Rector `--output-format=json`.
- Runs through `util::command` (`zenith_core::process` superseded: not built) (Docker prefix from 11, path mapping).
- Results stored per run (own store in the crate; `zenith_core::store` superseded: not built), diffable between runs ("new since last run").
- Publish into Zed diagnostics for open buffers (as a diagnostics source); *verify* how to push non-LSP diagnostics; fallback: virtual LSP server inside Zenith.
- "Changed files" scope: `git diff --name-only <merge-base>`.

## Settings

```json
"zenith": {
  "inspections": {
    "analyzers": { "phpstan": true, "phpcs": { "standard": "WordPress" }, "eslint": true, "tsc": true, "rector": false },
    "run_on_save": "changed_file",
    "max_parallel": 2
  }
}
```

## Milestones

1. Analyzer trait + PHPStan + PHPCS + panel.
2. ESLint + tsc; diagnostics sync.
3. Quick fixes + suppressions.
4. Changed-files / new-since-base scopes.
5. MCP tools; pre-commit hook.

## Tests

Parser fixtures per analyzer (real outputs); suppression insertion golden tests.

## Risks

Large projects: PHPStan full run slow → default scope "changed files", full run on demand; respect analyzer caches.

## As built: new since branch (B0–B2)

Implemented in fork `crates/zenith_inspections` (`since_branch.rs`, `new_since_branch.rs`), branch `feat/inspections-baseline`, commits `ca13b98370`, `1323a2968a`, `cd9a962fda` (local, not pushed; not yet seen in a running app).

How to use:

- Command palette: `zenith inspections: toggle new since branch` (action `ToggleNewSinceBranch`; no keybinding found in the fork). Default **off**.
- On: PHPCS and PHPStan findings on lines unchanged since the merge base with the default branch are hidden; "inspect changed files" also lists files changed on the branch. Off: all findings. A toast says which, and the shown findings are re-inspected.
- The switch is per project folder and survives restart (key-value store, namespace `zenith_inspections`, key = folder path, value `on`/`off`). Toggling applies to every visible folder; the base lookup uses the first folder.
- Untrusted folder: no git runs, all findings show, the toast says "The project is not trusted."
- Fallback to all findings (with a note once per session): not trusted, no git repository, no default branch, git failure. An untracked file counts as all lines new.

Baselines:

- PHPStan `ignore.unmatched` messages ("Ignored error pattern ... was not matched", a stale baseline entry) are dropped in `phpstan_files`; they are housekeeping, not code problems. Top-level `errors` entries of the same kind are only logged when real findings exist.
- Fixtures: `fixtures/phpstan-baseline-single-file.json`, `fixtures/phpstan-baseline-whole-project.json`.

Security:

- `worktree_trusted` is checked in `base_branch` before any git call; every since-branch git call starts there.
- `GIT_HARDENING` (`core.fsmonitor=false`, `protocol.ext.allow=never`, `core.hooksPath=/dev/null`, `--no-optional-locks`, `--no-pager`, `--literal-pathspecs`) is defence in depth. It does not stop `filter.<name>.clean` / `process`, which git runs when it reads a changed file. The trust gate is the only guard for those.

Known limits:

- PHPStan errors a change causes on untouched lines (callers of a renamed method) are hidden. Upgrade path: analyse the base in a temporary worktree and compare findings.
- A file in a nested repo is not tracked by the folder's repo: all findings show. Multi-repo folders: base is looked up for the first folder only (code reading; not tested).
- The set of files with hidden findings is in memory only; after a restart the switch is remembered but only files with findings now showing are re-run on toggle.
- First `is_on` per folder does a synchronous key-value (SQLite) read on the main thread.
- A finding without a line (PHPStan) is mapped to line 1, so it is hidden unless line 1 changed.
- Test `test_clean_filter_marker_is_created_by_plain_git` relies on git's clean-filter behaviour (run here on git 2.54.0); a different git may fail it.

## As built: runs per scope, Fix All, undo, quick fixes (2026-12-30)

Built, not merged; tests on GitHub. `crates/zenith_inspections` (`run_state.rs`, `fix.rs`) and `crates/zenith_problems` (`inspect.rs`, `quick_fix.rs`). Plan and deviations: [P-B plan](ui/feedback/2026-12-30-problems-part-two-plan.md).

| Feature | What it does |
|---|---|
| Scopes | Problems panel: Current File, Project, Since branch, Changed files (git), then Run. Since branch turns the "new since branch" switch on; Changed files turns it off. |
| Run control | One run per project, with progress and Stop. Palette inspections go through it and are refused while another runs. |
| Fix All (this scope) | Files of the current list with a finding PHPCBF can fix. PHPCBF fixes a copy; Zenith applies the difference to the buffer and saves. Files with unsaved edits, mixed line endings, a link, or changes during the run are left alone and counted in the notice. A file that is not UTF-8 is reported as not fixed. |
| Undo | "Undo" in the notice, `zenith inspections: undo last fix`, or undo in the editor. |
| Quick fixes | `alt-enter` or right-click on a problem row: Fix this file with PHPCBF, Add `// phpcs:ignore` / `@phpstan-ignore` (left unsaved), Jump to source. |
| Single-file fix | `fix file with phpcbf` and "PHPCBF: fix the whole file" use the same path as Fix All. |

Not built: ESLint, tsc, Psalm, Rector, "Fix all <sniff> in project", "Preview changes…", "Add to phpstan-baseline.neon".

## Progress

| Step | State | Notes |
|---|---|---|
| M1a: PHPCS + PHPStan on save | ✅ fork `1ade746a4a` | Crate `zenith_inspections`. Saved `.php` file in a trusted local worktree → tools from `zenith_php_tools::resolve` (project → managed → PATH), PHP scripts run through the found PHP. Results pushed with `LspStore::merge_lsp_diagnostics` (an LSP publish) under reserved server ids (`usize::MAX-1` phpcs, `-2` phpstan): no virtual LSP needed. (`update_diagnostic_entries` exists only in test builds; fixed in `9efcff7fff`.) Gutter, inline diagnostics and ⌘⇧M project diagnostics show them. PHPCS: project ruleset, else `WordPress` / `PSR12`. PHPStan: only with a project config. Parsers tested on real output (PHP deprecation notices precede the JSON on stdout). A newer save of a file wins over a slower older run; PHPCS tab-expanded columns are mapped back to character columns (checked against real `--tab-width=0` output). |
| M1b-1: changed files | ✅ fork `8d841e8633` | Command-palette action `zenith inspections: inspect changed files`: `git status --porcelain=v1 -z`, existing `.php` files (renames handled, deletes skipped), each run through the same path as on-save; works for unopened files. Status-bar error/warning counts come from the editor's own counter, since results are ordinary diagnostics (not yet seen). |
| M1b-2a: settings | ✅ fork `977fe949b5` | `zenith.inspections`: `phpcs`, `phpstan`, `run_on_save`, `max_parallel` (default true/true/true/2; 0 → 1). Added next to the existing `zenith.welcome` key in `settings_content/src/zenith.rs` and `default.json`; read by `InspectionSettings` in the crate. Tests cover defaults, overrides, `default.json` matching the built-in defaults, and that a switched-off tool or `run_on_save: false` shows nothing after a save. |
| M3a: fix file with PHPCBF | ✅ fork `820d3c5fd6` | Action `zenith inspections: fix file with phpcbf` on the active saved `.php` file (refuses unsaved/untrusted). Same tool lookup and standard as the check; exit 0/1/2 → nothing/fixed/fixed some; re-inspects after a fix. Not yet seen in the app. |
| Review fixes | ✅ fork `0de1f893e7`, `9efcff7fff`, `b362cc109d` | Local projects only; real-path matching; switched-off tools clear their findings; a new save cancels the older run and kills its processes; tool failures shown once until a run works; changed files from a repo subfolder and every folder; single-file opens; parent-folder PHPCS rulesets; UTF-16 columns; PHPStan findings kept beside top-level errors. 24 tests. |
| M1b-2b: directory scope | ✅ fork `9c2cf04a91` | Project panel right-click on a folder (local projects) → **Inspect PHP Files**: every non-ignored `.php` under it, same run path and `max_parallel` as changed files. Action `zed_actions::zenith_inspections::InspectFolder` (in `zed_actions` so `project_panel` can show it without depending on the crate); upstream `project_panel.rs` gets a 6-line menu entry. Not yet seen in the app. |
| M3b: suppress | ✅ fork `0d5c24f61c` | Code action (⌘.) on a PHPCS/PHPStan finding: "Suppress <rule> for this line" → `// phpcs:ignore <sniff>` / `// @phpstan-ignore <identifier>` (`-next-line` without one) on the line above, merged into an ignore comment already there (before a `-- reason` / `(reason)`); in templates before `?>` or at the end of a line that opens `<?php`. No action inside docblocks; heredoc lines not detected. Upstream: `Editor::add_code_action_provider` restored as an appended block in `editor/src/code_actions.rs` (dropped upstream in #56030). 30 tests. Not yet seen in the app. ESLint suppress waits for ESLint (M2). |
| M1b-2c: file and project scope | ✅ fork `517d7c8aeb` | Actions `zenith inspections: inspect current file` (saved PHP file, ignores `run_on_save`) and `zenith inspections: inspect project` (every PHP file in the trusted visible folders, git-ignored skipped). Same run path and `max_parallel` as changed files. All four PhpStorm scopes now exist (file, folder, changed, project). Not yet seen in the app. |
| M1c: phpcs underline covers the whole token | ✅ built, local `0b7841b115` (not pushed) | The PHPCS underline covers the whole token at the reported column, not one character. Not yet seen in the app. |
| M3c: Alt+Enter "PHPCBF: fix the whole file" | ✅ built, `ab2d796e33` | Code action `PHPCBF: fix the whole file` (`phpcbf_action.rs`); same tool lookup and standard as M3a. |

| B0/B1: since-branch helpers | done in fork `ca13b98370` (`feat/inspections-baseline`, local, not pushed) | Hunk-header line filter, PHPStan baseline fixtures, `GIT_HARDENING` flags for git calls. |
| B2: new since branch | done in fork `1323a2968a` (same branch; running-app check pending) | Action `ToggleNewSinceBranch`: PHPCS/PHPStan findings on lines unchanged since the merge base with the default branch are hidden; the project run also covers files changed on the branch. Switch is per folder, persisted in the key-value store. Git runs only in trusted folders (`worktree_trusted` via `base_branch`): `GIT_HARDENING` does not stop `filter.<name>.clean`/`process`, so the trust gate is the only guard. Fallback notes show once per session. Known limits: PHPStan errors a change causes on untouched lines (renamed method's callers) are hidden; a file in a nested repo is not tracked by the folder's repo, so all findings show; the set of files with hidden findings is in memory only, not persisted. |
| B3: docs | ✅ | "As built: new since branch" above; hardening note in `docs/guides/fork-findings.md` (Inspections). |

## Effort

1–2 weeks.
