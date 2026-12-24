<!-- Written by the lead-engineer agent (Opus), 2026-12-24; saved unchanged by the main session. -->
> Status 2026-12-24: planned, not built. Owner, 2026-12-24: H1 fallback only for a check the user starts; H2 yes, a limited manual check may open the DMG link to read its size. The three live checks in section D were run on 2026-12-24 and matched.

# Beta.5 updater fixes: build plan

## A. Decisions

| # | Decision | Rejected |
|---|---|---|
| D1 | The release page button **already exists** on every failed check (`window.rs:532-536`, "Open release page", since `07960cd037`). Build nothing; add the missing test that it opens the right URL. | A second button or a new label: same target |
| D2 | `Failed::message()` stays unchanged and is the "no time known" wording. The card composes the timed wording from `rate_limited_until`. | Changing `message()` or the unit variant: breaks `test_rate_limited` and `test_huge_or_junk_reset…`, which must not be edited |
| D3 | Show the time only (macOS format, system zone), rounded **up** to the minute. The clamp is 24 h, so a time is unambiguous. | "Today at …" (`when()` has no "tomorrow"); a countdown (needs re-rendering) |
| D4 | New `Failed::Blocked` for a 403 without GitHub's headers. Signals are in section B. | Reading the 403 body: more untrusted input, only for wording |
| D5 | Fallback source: **`releases.atom`**, then probe the two asset URLs Zenith already builds. | Section C |
| D6 | `dmg_size` = `Content-Length` of a GET on the constant DMG URL, body dropped unread, required in `1..=MAX_DMG`. `Release`, the cache format and the installer's size rules do not change. | HEAD or `Range` (unproven on the CDN; the installer already does this GET); `Option<u64>` size with a 1 GiB cap (weakens the cap, touches cache, card and installer); size inside `.sha256` (old clients' `parse_sum` rejects it) |
| D7 | The fallback runs **only for a check the user started**, and only after `Fetched::RateLimited`. | Background fallback (Q1); fallback on Blocked, offline or 5xx (not asked) |
| D8 | The API is still asked first on every check. | Skipping it while limited: a bogus 24 h reset would lock it out, and `test_huge_or_junk_reset…` pins the second request |
| D9 | A fallback answer never touches `cached`, the ETag or `zenith-updates-latest`; those belong to the API answer. It sets `last_check` and keeps `rate_limited_until`. | Caching the pick: a later 304 would answer with a pick its ETag never described |
| D10 | Fallback fails → the Limited card (time and button). Details go to the log. | A separate message: nothing different for the user to do |
| D11 | Find `<id>` by literal prefix, then strict semver. | `quick-xml` (a workspace dep, but a new crate dep and more parser surface for one field) |

Upstream touches **0/5**. No new crates or dependencies.

## B. Which signals decide (status 403 or 429 only)

"GitHub's limiter" = any of `x-ratelimit-limit`, `x-ratelimit-remaining`, `x-ratelimit-reset` is present.

| Status and headers | Result | Time shown |
|---|---|---|
| 429, any headers | Limited | from the rule below, else none; the reset is ignored when `x-ratelimit-remaining` > 0 (review, 2026-12-24) |
| 403 + limiter header, `remaining` is 0 or absent | Limited | `x-ratelimit-reset` |
| 403 + limiter header, `remaining` > 0 | Limited (secondary limit) | `retry-after` only; the reset belongs to another window |
| 403 + `x-github-request-id` + `retry-after`, no limiter header | Limited | now + `retry-after` |
| 403 + `x-github-request-id`, neither of the above | Unexpected (existing text) | none |
| 403, none of these (even with `retry-after`) | **Blocked** | none |

- Time = the later of `reset` and `now + retry-after`, clamped to 24 h. It is dropped if not in the future. Non-integer values count as absent.
- GitHub's docs confirm 403/429, `remaining: 0`, `reset`, and `retry-after` for secondary limits.
- The Blocked case is reachable: the client uses `rustls-tls-native-roots`, so an intercepting company proxy can answer.
- A proxy that refuses CONNECT should surface as a send error, so it would still read "You appear to be offline" (from the code, not tested).

## C. Sources compared (WebFetch, 2026-12-24)

| Source | Betas and stable | Drafts | Size and format | Outside the API limit |
|---|---|---|---|---|
| **`releases.atom`** | Observed: all five `zenith-v` tags | **Lists bare tags**: `docs-final` is in the feed but absent from the API and has no notes on `/tags`. A pushed tag would therefore show while CI builds and the release is a draft → the 404 probe | No assets, sizes or flags. Notes are HTML-escaped (`&lt;`, `&quot;`), no CDATA. 10 entries on zed's feed (about 150 KB), roughly newest first, not strictly | Host is github.com, not api.github.com; it answered. Its own limit is unpublished |
| `releases/latest` | No: one release. Observed: lands on beta.4, so a stable-only user gets a beta | No | Tiny redirect | Same host |
| `/releases` HTML, `expanded_assets/<tag>` | Yes / one tag | Not checked | HTML. Size is rounded ("121 MB"; the API says 126568846) | Same host |
| `raw.githubusercontent.com` manifest | If maintained | No | Ours | **No**: GitHub's 2025-05-08 changelog limits it |
| `.git` refs | Tags only | Leaks tags | Includes upstream's tags | **No**: same changelog |
| Manifest asset or Pages | If CI writes it | No | Ours | Needs a CI change; later option |

Also observed:
- The beta.4 `.sha256` URL gives a 302 to `release-assets.githubusercontent.com` (already in `CDN_HOSTS`).
- The same URL for the non-existent beta.5 gives 404.

**No new trust root:** github.com already serves the DMG and checksum for every update.

**"Up to date" must be proven.** Say it only if every newer listed version was probed and missing, **and** the feed lists a version ≤ the running one. Otherwise show the Limited card. This covers login pages, an empty feed, and ten betas hiding an older stable.

## D. Chunks

Order: land the uncommitted chunk → **B5-1** → **B5-2** (may run beside B5-1) → **B5-3** (needs both).

Gates for each, unpiped, with rc:
```
df -g ~        # stop under 30 GiB
export CARGO_INCREMENTAL=0
cargo check -p zenith; echo rc=$?
cargo test -p zenith_about; echo rc=$?
./script/clippy -p zenith_about; echo rc=$?
```

**Before B5-2 and B5-3, the main session runs this (I could not see raw bytes or headers). If anything differs, stop and report:**
```
curl -s https://github.com/wp-sigmadevs/zenith/releases.atom | grep -o '<id>[^<]*</id>'
#  expect lines like <id>tag:github.com,2008:Repository/1458554794/zenith-v0.2.0-beta.4</id>
curl -sL --max-filesize 1 -D - -o /dev/null https://github.com/wp-sigmadevs/zenith/releases/download/zenith-v0.2.0-beta.4/Zenith-0.2.0-beta.4-aarch64.dmg
#  expect 302, then 200 with content-length: 126568846 (curl then exits 63 on purpose)
curl -s -D - -o /dev/null 'https://api.github.com/repos/wp-sigmadevs/zenith/releases?per_page=1'
#  expect x-ratelimit-limit, -remaining, -reset and x-github-request-id
```

### B5-1: say when, and name a proxy's 403 (T1, one Sonnet review)

The B5-3 Opus review re-reads `refusal()`, because it decides when the fallback runs.

- `schedule.rs`, add:
  ```rust
  pub fn limited_until(now: u64, reset: Option<u64>, retry_after: Option<u64>) -> Option<u64> {
      let retry = retry_after.map(|secs| now.saturating_add(secs));
      retry.max(reset).map(|at| clamp_reset(now, at)).filter(|at| *at > now)
  }
  ```
- `check.rs`:
  - Add `Failed::Blocked` and its message.
  - `Fetched::RateLimited { reset, retry_after }`.
  - New `fn refusal(status, headers) -> Result<Fetched, Failed>` implementing section B; the 403/429 arm (`:136-143`) returns it.
  - `finish` (`:453-456`) uses `limited_until`.
  - `rate_limited_until` becomes `pub(crate)`.
- `window.rs`:
  - Lift the `stamp` closure out of `when` into a fn.
  - Add `fn clock(at: u64) -> String` = `time_format::format_time` of `at.div_ceil(60).saturating_mul(60)` in `local_offset()`.
  - Add `fn limited_text(time: Option<&str>) -> String` (`None` → `Failed::Limited.message()`).
  - `card_detail` gets a `Failed(Failed::Limited)` arm before the general one.
- Commit: `feat(zenith_about): say when GitHub's limit ends and name a blocked request`

| # | Input | Expected | Goes red when you remove |
|---|---|---|---|
| 1 | `limited_until(1800000000, Some(1800000600), None)` | `Some(1800000600)` | `.max(reset)` |
| 2 | `(N, None, Some(90))`; `(N, Some(N+60), Some(90))`; `(N, Some(N+600), Some(90))` | `Some(N+90)`; `Some(N+90)`; `Some(N+600)` | the `retry` term (first two) |
| 3 | `(N, Some(N-5), None)`; `(N, Some(N), None)`; `(N, None, None)` | `None` each | `.filter(at > now)` (first two) |
| 4 | `(N, None, Some(u64::MAX))` | `Some(N+86400)`, no panic | `clamp_reset` or `saturating_add` |
| 5 | 403, remaining `0`, reset T0+600 | Limited, until `T0+600` | the limiter-header test |
| 6 | 403, remaining `37`, reset T0+600 | Limited, until `None` | the `remaining == 0` filter on reset |
| 7 | 403, `x-github-request-id: A:1`, `retry-after: 90` | Limited, until `T0+90` | the `retry-after` + request-id case |
| 8 | 403, `x-github-request-id: A:1` | Unexpected | the request-id branch (→ Blocked) |
| 9 | 403, no headers | Blocked | the Blocked branch |
| 10 | 403, `retry-after: 90` only | Blocked | the request-id condition beside `retry-after` |
| 11 | 429, no headers | Limited, until `None` | the `429` case (→ Blocked) |
| 12 | `limited_text(Some("2:32 PM"))` | `GitHub is limiting requests. Try again after 2:32 PM. Nothing was changed.` | the `Some` arm |
| 13 | `clock(1800000601) == clock(1800000660)`, `!= clock(1800000600)`; `clock(u64::MAX)` does not panic | true | `div_ceil` |
| 14 | About, case 5, Enter | detail = `limited_text(Some(&clock(T0+600)))`, does not contain "later" | the new `card_detail` arm |
| 15 | About, case 9, Enter | `Could not check for updates` / the Blocked string in section F | the Blocked message |
| 16 | About, 403, `enter`, `tab`, `enter` | `opened_url()` = `https://github.com/wp-sigmadevs/zenith/releases` | `window.rs:535` `on_click` |
| 17 | `assert_fits_in_both_themes`: Limited with a time; Blocked | fits | guard only: goes red with a four-line text |

### B5-2: read versions from the feed (T2, pure, no network; one Opus security review)

- `feed.rs`, add (`size_ok` becomes `pub(crate)`):
  ```rust
  pub const ATOM_URL: &str = "https://github.com/wp-sigmadevs/zenith/releases.atom";
  const ATOM_ID: &str = "<id>tag:github.com,2008:Repository/1458554794/zenith-v";
  const MAX_VERSION: usize = 64;
  pub fn atom_versions(body: &[u8]) -> Result<Vec<semver::Version>>;  // cap MAX_BODY, strict UTF-8,
      // split(ATOM_ID).skip(1), split_once("</id>")?, len <= MAX_VERSION, semver parse; bad ones skipped
  pub fn newer(listed: &[Version], current: &Version, beta: bool) -> Vec<Version>; // > current, eligible(), highest first, dedup
  pub fn reaches(listed: &[Version], current: &Version) -> bool;                    // any listed <= current
  ```
- Commit: `feat(zenith_about): read release versions from the public feed`

`E(v)` = `<entry><id>tag:github.com,2008:Repository/1458554794/zenith-v{v}</id></entry>`

| # | Input | Expected | Goes red when you remove or change |
|---|---|---|---|
| 1 | Feed-level id, E for beta.4, beta.3, beta.2, beta.1 (0.2.0) and `0.1.0-alpha.1`, then `…/1458554794/docs-final`; notes contain `&lt;id&gt;…zenith-v9.9.9&lt;/id&gt;` | those five versions, in order | `ATOM_ID` cut to end at `1458554794/` |
| 2 | Repository `340547520/zenith-v9.9.9` | `[]` | `ATOM_ID` cut to `/zenith-v` |
| 3 | E of `../x`, `0.1.1/../x`, `9.9.9%2Fx`, ` 0.1.1`, `0.1.1 `, `v1`, empty | `[]` | semver parse replaced by a lenient one |
| 4 | `ATOM_ID` + `9.9.9`, no closing tag | `[]` | the `</id>` requirement |
| 5 | E of `1.0.0-` + 58 × `a` (64 chars); with 59 × `a` | 1 entry; `[]` | the `MAX_VERSION` filter |
| 6 | `MAX_BODY` spaces; `MAX_BODY + 1` | `Ok([])`; `Err` | the size check |
| 7 | bytes `[0xff, 0xfe]` | `Err` | strict `from_utf8` |
| 8 | `<html>login</html>`; empty; `{"message":"API rate limit exceeded"}` | `Ok([])` each | guard |
| 9 | 2 MiB of repeated `ATOM_ID` | `Ok([])`, finishes (a hang is a fail) | guard, linear time |
| 10 | `newer([β4, β3, 0.1.0, β5, β5], β3, true)` (β = `0.2.0-beta.`) | `[β5, β4]` | sort, dedup, or `> current` |
| 11 | `newer([0.3.0-beta.1, 0.2.0, 0.1.0], 0.1.0, false)` | `[0.2.0]` | `eligible` |
| 12 | `newer([0.2.0+x], 0.1.0, true)` | `[]` | `eligible` |
| 13 | `reaches([0.3.0-beta.2, 0.3.0-beta.1], 0.2.0)`; add `0.2.0`; instead add `0.1.0`; `[]` | false; true; true; false | `<=` changed to `<` (second case) |

### B5-3: ask the release pages when the API is limited (T2; Opus R1 on the full diff plus security-engineer, R2 on the fix diff, cap 3)

- `install.rs`: move the body of `Job::get` (`:458-510`) unchanged into a free function; `Job::get` calls it. Existing redirect tests stay untouched and must pass.
  ```rust
  pub(crate) enum AssetError { Offline, Refused, Status(StatusCode) }  // From<AssetError> for Reason: Offline→Offline, rest→Unexpected
  pub(crate) async fn get_asset(http: &Arc<dyn HttpClient>, url: &str, version: &str) -> Result<Response<AsyncBody>, AssetError>
  ```
- NEW `fallback.rs`: `TIMEOUT` 15 s around the whole fallback, `MAX_PROBES = 3`.
  `find(http, version, beta, current, executor) -> Option<feed::Outcome>`; `None` = could not tell.
  1. GET `ATOM_URL`: Zenith User-Agent, `NoFollow`, 200 only, `take(MAX_BODY + 1)`. Then `atom_versions` and `newer`.
  2. Probe the top three in turn: `sum_url()` must be 200, then `dmg_url()` must be 200 with a valid `Content-Length`. Never read either body.
     - 404 → next version.
     - Anything else → `None`.
     - Good → `feed::outcome(Some(release), current)`.
  3. None published → `UpToDate` only if at most three were newer and `reaches()`; else `None`.
- `check.rs`:
  - The `start_check` task calls `fallback::find` when `manual` and the result is `Ok(RateLimited)`, using the `beta` and `current` captured at the start. It passes `found: Option<Outcome>` to `finish`.
  - Split `succeeded`: the last-check stamp, install guard and state change move to `show(manual, now, outcome, cx)`; clearing `rate_limited_until` stays in `succeeded`.
  - The RateLimited arm sets `rate_limited_until`, then calls `show` or `failed(Limited)`.
  - Tests module: add `Reply::Sized { length: String, asked: Arc<AtomicUsize> }`.
- `zenith_about.rs`: `mod fallback;`
- Commit: `feat(zenith_about): find updates without the GitHub API when it is limited`

Replies by index: 0 = API 403 (remaining 0, reset T0+600), 1 = feed, then assets. Manual check unless stated.

| # | Setup | Expected | Goes red when you remove |
|---|---|---|---|
| 1 | current β3, beta on; feed β4, β3; 302 CDN, 200, 302 CDN, 200 with length 126568846 | `Available(β4, 126568846)`; 6 requests; URIs = `FEED_URL`, `ATOM_URL`, β4 `sum_url`, CDN, β4 `dmg_url`, CDN; all `NoFollow`, UA `Zenith/0.2.0-beta.3` | the `find` call |
| 2 | current 0.1.0, beta off; feed β4, 0.1.0 | `UpToDate{T0}`, 2 requests | passing `beta` (hard-code true) |
| 3 | current β3; feed β5, β4, β3; β5 sum 404; β4 good | `Available(β4)`, 5 requests | the 404 → next arm |
| 4 | current β4; feed β5, β4; 404 | `UpToDate{T0}`, 3 requests | the 404 arm |
| 5 | current β3; feed β4, β3; sum 200, DMG 404 | `UpToDate{T0}`, 4 requests | the DMG 404 arm |
| 6 | DMG length absent, `0`, `1073741825`, `-5`, `abc`; then `1073741824` | Failed(Limited) each; last: Available with that size | the `size_ok` filter |
| 7 | DMG = `Reply::Sized` | Available, `asked == 0` | dropping the body unread |
| 8 | current 0.2.0, beta off; feed 0.3.0-beta.2, 0.3.0-beta.1; also `<html>login</html>` | Failed(Limited), 2 requests | the `reaches` condition |
| 9 | feed 301 to `https://evil.example/`, 404, 429, 500 | Failed(Limited), 2 requests each | the 200-only check |
| 10 | feed `EndlessBody` | Failed(Limited), ends | `take(MAX_BODY + 1)` |
| 11 | five newer versions plus current, all 404 | Failed(Limited), **5** requests | the `MAX_PROBES` truncate or the "at most three" check |
| 12 | asset 302 to `https://evil.example/a` | Failed(Limited), 3 requests | the host check in `get_asset` |
| 13 | feed `Pending` | Checking at 14 s, Failed(Limited) at 16 s | the timer arm |
| 14 | feed `Pending`, then Cancel; again, with Beta toggled | `Idle{None}`, task `None`, 2 requests | guard (dropping the task) |
| 15 | auto on, API limited, +61 s | 1 request, state `Idle` | the `manual` condition (existing `test_background_checks_wait_for_the_rate_limit_reset` also goes red) |
| 16 | auto on; manual check, feed 500 (2 requests); +4 h 1 min | 3 requests in total | the `manual` condition |
| 17 | stored ETag `"abc"` and pick 0.1.1; current 0.1.0, beta off; feed 0.1.2, 0.1.1, 0.1.0; assets good; then a second check answered 304 | first `Available(0.1.2)`; ETag and latest keys unchanged; last-check = T0; `rate_limited_until` = T0+600; the second sends `if-none-match: "abc"` and gives `Available(0.1.1)` | D9: writing `cached`/ETag, or calling `succeeded` |
| 18 | API 403 with no headers | Failed(Blocked), 1 request | matching only `RateLimited` |
| 19 | fallback says length 6; install body has 7 bytes | `InstallFailed{TooLarge}` | using `MAX_DMG` as the size |

## E. Threats for fix 2

| Threat | Mitigation |
|---|---|
| Feed injects a URL, host or path | Only a semver version is taken; URLs come from constants; CDN hosts match exactly, https on each hop |
| Release notes or another repo fake an entry | The anchor needs a raw `<id>` (text must escape `<`) and our repository number. A fake would still need real published assets |
| Tag of an unpublished draft is offered | Both assets must answer 200; 404 skips it |
| Downgrade | `newer()`, `outcome()`, and the installer's two existing guards |
| Beta offered to a stable-only user | `eligible()` on the tag; a beta-setting change drops the task |
| False "up to date" | The proof rule in section C. A feed stale by minutes can still say it, like a stale API |
| Huge or endless body, parser abuse | 2 MiB cap while reading, 64-char versions, linear scan, 15 s in total |
| Lying `Content-Length` | Range check; the installer still stops at size + 1, then checks exact size, SHA-256, signature and version |
| Attacker forces the fallback with a 429 | Gains nothing new: github.com already serves the files. A compromised repo stays open until signing exists (existing R2) |
| Request loop or hammering | No retries. At most 14 requests per click (1 + 1 + 3 × 4), normally 6. No second check while one runs. None in the background |
| Poisoned cache | Nothing from the fallback is stored except the last-check time |
| Privacy | A limited manual check now contacts github.com and its CDN before the user agrees to install; state it in the notes |

## F. User-visible strings

- `GitHub is limiting requests. Try again after 2:32 PM. Nothing was changed.` (new)
- `GitHub is limiting requests. Try again later. Nothing was changed.` (unchanged, no time known)
- `The request was refused, probably by a proxy or firewall. Nothing was changed.` (new)
- `Open release page` and all "available" / "up to date" texts: unchanged.

## G. Docs and acceptance

- UI-13:
  - D3: second source.
  - D6: wording, `retry-after`, and that manual checks fall back.
  - §6b: add the threat rules. §8 R4: shared IPs. §7: the check below.
  - Follow-up 1: the button already existed.
- HANDOFF §2 and the beta.5 release notes.
- Owner check, on a build stamped with an older version (this uses up your network's hourly limit):
  ```
  for i in $(seq 1 61); do curl -s -o /dev/null -w '%{http_code}\n' 'https://api.github.com/repos/wp-sigmadevs/zenith/releases?per_page=1'; done
  ```
  Then Check for Updates should offer beta.4 at "127 MB". With github.com also blocked, the card should show a time.

## H. Owner questions

1. **Should background checks use the fallback too?** Recommend **no** for beta.5: people behind a limited address get no automatic notice, but Check for Updates works. If yes: drop the `manual` condition and approve editing an existing test (`test_background_checks_wait_for_the_rate_limit_reset`, counts 1 → 2 and 2 → 4).
2. **Is it fine that a limited manual check briefly opens the DMG link to learn its size?** It probably adds one to GitHub's download counter and may transfer a little data before it is dropped. Recommend **yes**. If no: the card shows no size and the installer needs a different cap, which is a larger T2 change.

## Issues

- UNKNOWN: raw feed bytes and all response headers. WebFetch returns a summary, not bytes. Fix: the three curl checks in section D.
- UNKNOWN: that a real **draft's** asset URL gives 404 (I saw 404 only for a tag that does not exist). Fix: request it while beta.5 is a draft.
- UNKNOWN: github.com's own limit for the feed; the 10-entry cap (seen on zed's feed only); whether a dropped GET counts as a download.
- RISK: the repository number `1458554794` is fixed in code. If the repo is recreated, the fallback stops working and shows the Limited card. Fix: not done, accepted.
- RISK: B5-1 parses one more untrusted header under T1. Your rules allow raising it to T2.
- RISK: while I was reading, `crates/settings_ui/src/zenith_pages.rs` briefly held `None.and(value)` and `{let _ = version; false}`, which look like another agent's sabotage run. Both were gone when I rechecked. Fix: look at that diff before committing.
- NOT DONE: a proxy that refuses the connection outright probably still reads "You appear to be offline". Outside this request.
