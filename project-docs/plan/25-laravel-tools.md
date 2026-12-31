# 25 — Laravel Tools (F7)

> **Status (2026-12-31):** 🟨 wired in fork `zenith` (2026-11-21, `crates/zenith_laravel`). Route names complete inside `route()` strings (`eed27708e2`, merged in `zenith` via `integrate/batch-b` (not built into an app)). Framework panels part two (rounds 1 and 2 of [the plan](ui/feedback/2026-12-30-framework-panels-part-two-plan.md)): built, on-screen check against the boards still open.

## Goal

Laravel Idea–level navigation and tooling.

## Parity checklist

- [ ] Artisan panel: all commands (`php artisan list --format=json`), run with args form (must)
- [ ] Routes panel: `php artisan route:list --json` → method, URI, name, action; click → controller method (must)
- [ ] Go-to: `route('name')` → route def; `view('a.b')` → Blade file; `config('x.y')` → config key; `trans('…')`/`__()` → lang key; `env('X')` → `.env` (must)
- [ ] Completion for route names, view names, config keys, translation keys, env keys (must)
- [ ] Blade: `<x-component>` → component class/view; `@include('…')` go-to (must)
- [ ] Eloquent: model attributes/relations completion → via `barryvdh/laravel-ide-helper` generated stubs (03) (must)
- [ ] Migrations panel: status, run/rollback (confirm) (later)
- [ ] Tinker console (REPL in terminal) (must, trivial)
- [ ] Log viewer for `storage/logs/laravel.log` with level filter (later)
- [ ] Sail/Herd/Valet detection → interpreter (11) (must)

## Architecture (extension-first, 16)

- **Use the existing `laravel-official` Zed extension (Official Laravel LSP)** before building anything; `laravel-ls` only for gaps (check first for an existing maintained Laravel LS compatible with Zed; reuse if good):
  - Index: routes (from `route:list --json`, refreshed on routes file save), views (`resources/views/**`), config (parse `config/*.php` arrays via tree-sitter), lang files, `.env`.
  - LSP: definition, completion, hover inside the relevant string literals.
- **`zenith_laravel`** crate: Artisan + Routes (+ Migrations, Logs) panels; commands via `util::command` (`zenith_core::process` superseded: not built).
- IDE helper: action "Generate IDE helpers" runs `php artisan ide-helper:generate && ide-helper:models -N && ide-helper:meta`.

## Progress (crate `zenith_laravel`)

| Step | State | Commit |
|---|---|---|
| M1 Navigation & Code Intelligence Indexer | ✅ Laravel project detection (`artisan`, `bootstrap/app.php`, `composer.json`); view dot-name mapping (`resources/views/**/*.blade.php`), view completion; Blade `<x-component>` tag mapping; route parsing (`routes/web.php`, `routes/api.php`) with method, URI, action, name completions (index functions only; not connected to completion at the 2026-11-22 audit; route names complete since, `crates/zenith_laravel/src/setup.rs:499`); nested config key parsing (`config/*.php`) for `config('app.name')`; `.env` variable parsing and completion; clippy clean; sabotage tested. | `993be8275c` |
| M2 Artisan & Routes Panels | ✅ Dock panel (`LaravelPanel`) implementing `Panel`, `Focusable`, `EventEmitter`; Routes & Views tabs; search filter; method badges (`GET`, `POST`, `DELETE`); route name, URI, and controller action; file location jumping via `workspace.open_abs_path`; action `ToggleLaravelPanel`; tested with `gpui::test`. | `4649576782` |
| Panel as on board 28, Routes and Views tabs (UI-27 chunk 27.1) | ✅ Built and reviewed; seen on screen 2026-12-31 in build `93553af`, dark and light, 268 to 612 px, bottom dock, empty state. Views tab not looked at. `artisan route:list`, Artisan and Keys tabs and opening the controller are not built. | `917f338bef`, `79f475ba19`, `1bd3443d9d`, `cbaa9236af` |

## Implemented in

`crates/zenith_laravel` (route scanner `src/route_scan.rs`, panel `src/laravel_panel.rs`). Settings:

```json
"zenith": { "laravel": { "enabled": true, "dock": "right" } }
```

`dock` is `"left"`, `"bottom"` or `"right"`.

- Built: Routes and Views tabs; All / Web / API chips; method, URI, name and action columns; unnamed routes; groups, `resource` and `apiResource`; the `api` prefix read from `bootstrap/app.php`; files by path, routes in the order written; loading and empty states; options menu; route icon.
- Deviations: routes come from reading `routes/web.php` and `routes/api.php`, not `route:list`. A route whose address cannot be read is left out. Enter opens the line in the route file.
- Known gaps: `route:list`, Artisan tab, Keys tab, completion detail, the artisan error state.

## Milestones

1. Survey existing Laravel LS options.
2. Artisan + Routes panels.
3. LS: views/routes/config go-to + completion.
4. Blade components; translations; env.
5. Migrations + log viewer.

## Effort

2–3 weeks.
