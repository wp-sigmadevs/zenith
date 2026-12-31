# 40 — Next.js & React Tools (WebStorm Parity)

> **Status (2026-12-31):** 🟨 wired in fork `zenith` (2026-11-21, `crates/zenith_nextjs`). Route paths complete inside `href` and `router.push` strings (`dd589402c6`, merged in `zenith` via `integrate/batch-b` (not built into an app)). Framework panels part two (rounds 1 and 2 of [the plan](ui/feedback/2026-12-30-framework-panels-part-two-plan.md)): built, on-screen check against the boards still open.

## Goal

WebStorm-grade code intelligence, routing navigation, and architecture safety for React and Next.js (App Router & Pages Router).

## Parity Checklist

- [ ] Next.js project detection (`next` in `package.json`, `next.config.js` / `next.config.mjs` / `next.config.ts`) (must)
- [ ] App Router tree indexer:
  - Pages: `app/**/page.{tsx,jsx,js}`
  - Layouts: `app/**/layout.{tsx,jsx,js}`
  - Loading: `app/**/loading.{tsx,jsx,js}`
  - Errors: `app/**/error.{tsx,jsx,js}`
  - API Route Handlers: `app/**/route.{ts,js}` with HTTP method extraction (`GET`, `POST`, `PUT`, `DELETE`, etc.) (must)
- [ ] Route path calculation:
  - Route groups: `app/(marketing)/about/page.tsx` → `/about`
  - Dynamic segments: `app/blog/[slug]/page.tsx` → `/blog/:slug`
  - Catch-all segments: `app/shop/[...slug]/page.tsx` → `/shop/*`
  - Optional catch-all: `app/shop/[[...slug]]/page.tsx` → `/shop{/*}` (must)
- [ ] Route autocomplete in `<Link href="...">` and `router.push('...')` (must)
- [ ] React Server Component (RSC) vs Client Component analyzer:
  - Directive detection: `"use client"`, `"use server"`
  - Safety rule: flag client hook calls (`useState`, `useEffect`, `useRef`, `useContext`) in Server Components (without `"use client"`) (must)
- [ ] Server Actions indexer: functions marked with `"use server"` (must)

## Architecture

- Crate `zenith_nextjs` (GPL-3.0-or-later).
- Incremental route indexer and RSC scanner in pure Rust.

## Progress (crate `zenith_nextjs`)

| Step | State | Commit |
|---|---|---|
| M1 Next.js App Router Indexer & RSC Safety | ✅ Next.js project detector; App Router path calculator supporting route groups `(group)`, dynamic segments `[slug]`, catch-all `[...slug]`, optional catch-all `[[...slug]]`; page/layout/loading/error/route file categorization; API route HTTP method extraction (`GET`, `POST`, `PUT`, `DELETE`); route autocomplete (`route_completions`, not connected to completion at the 2026-11-22 audit; route paths complete since, `crates/zenith_nextjs/src/setup.rs:683`); React Server Component vs Client Component analyzer (`"use client"`, `"use server"`); client hook safety linter (`useState`, `useEffect`, etc.; `analyze_component_safety` is not yet shown in the app); clippy clean; sabotage tested. | `3954a0782a` |
| M2 Next.js App Router Panel UI | ✅ Dock panel (`NextJsPanel`) implementing `Panel`, `Focusable`, `EventEmitter`; All / Pages / APIs filter tabs; search filter; route badges (`PAGE`, `API`, `LAYOUT`, `ERROR`); URL paths with HTTP methods; file location jumping via `workspace.open_abs_path`; action `ToggleNextJsPanel`; tested with `gpui::test`. | `2acb39adf6` |
| Panel as on board 29 (UI-28 chunks 28.1 and 28.2) | ✅ Built and reviewed; seen on screen 2026-12-31 in build `93553af`, dark at 268 to 475 px, light in the bottom dock, empty and error states. Client-hook warnings, the quick fix and "Create app/page.tsx" are not built. | `9f23410422`, `1bd3443d9d`, `cbaa9236af` |

## Implemented in

`crates/zenith_nextjs` (`src/apps.rs`, `src/actions.rs`, `src/nextjs_panel.rs`). Settings:

```json
"zenith": { "nextjs": { "enabled": true, "dock": "right" } }
```

`dock` is `"left"`, `"bottom"` or `"right"`.

- Built: route tree with fold; All / Pages / APIs chips; kind, method and SERVER / CLIENT badges; App Router and Pages Router sections; server actions; layouts and boundaries; apps in subfolders; `next <version>` in the footer; loading, empty and "Could not read N route files" states.
- Deviations: catch-all shows as `/shop/*` and `/shop{/*}` on screen only, the index keeps `*{slug}`. The panel icon stays `Code`.
- Known gaps: client-hook warnings and the "Add "use client"" quick fix; "Create app/page.tsx"; "used in N files"; completion badge and detail.
