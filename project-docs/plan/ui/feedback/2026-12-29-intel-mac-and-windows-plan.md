<!-- Written by the lead-engineer agent (Opus), 2026-12-29, from reading only. Owner decisions: 2026-12-27-board-batch-decisions.md -->

# PLAN A: Intel Mac DMG (build-ready)

**DECISION**
- Build both DMGs in one workflow, one matrix job per processor, both on `macos-15` (arm). The Intel one is cross-compiled.
- The updater picks the file for the Mac's processor.
- A committed one-word file decides whether the Intel file goes on the release page.
- Not built: a universal app, a separate Intel workflow, automatic retries.

**BUCKETS:** updater → fork crate `zenith_about` (it exists; no language server or extension can do this). The rest is CI and scripts.

**UPSTREAM OVERLAP:** `script/bundle-mac` already handles x86_64 (`:105`, `:232`, `:310`) → reuse, no edit.

**UPSTREAM TOUCHES:** none in Rust → 0/5.

**Cross-compile on arm, not an Intel runner**
- Upstream ships its Intel build this way: one Mac bundler runner for both (`tooling/xtask/src/tasks/workflows/run_bundling.rs:24,96`), plus an x86_64 clippy job (`run_tests.rs:66-70`).
- Our Xcode 26 step and pinned tools are already proven on `macos-15`.
- `macos-15-intel` exists (4 CPU, 14 GB). It has its own queue, but its Xcode 26 and Metal tools are unverified.
- Way out if arm Macs stay scarce: change `runs-on` for the Intel leg only.

**`bundle-mac` for x86_64, checked**

| Item | State |
|---|---|
| git | x64 archive with its own checksum (`:188`, `:233`) |
| phpantom_lsp | copied from `ZENITH_PHPANTOM_BIN`; the workflow must build it for the target. Its x86_64 build is unverified |
| Icons, signing | same for both; ad-hoc |
| Minimum macOS | 12.0 for both (`:77`, `crates/zed/Cargo.toml:317`) |

**If one processor fails or waits**

| Case | Result |
|---|---|
| One leg gets no Mac or fails | The other leg finishes (`fail-fast: false`) |
| Intel fails, switch `no` | The draft release still goes out with the arm file |
| Intel fails, switch `beta` or `yes` | No draft. Use "Re-run failed jobs" (allowed for 30 days, re-runs dependents) |
| Arm fails | Never a release |
| Intel only waiting | The release job waits until both legs end |

That earlier artifacts survive a re-run is unverified. The docs promise it only for outputs.

**Time, disk, cache**
- Arm: 115 min cold, 78 min on a later run (`fork-findings.md:413,635`). Intel should be similar (unverified).
- Each leg has its own machine, so disk per leg stays as today. Keep the 240 min limit.
- The cache key must contain the processor, so expect one cold arm build.
- Two release caches may push each other out of GitHub's cache limit (unverified).

## Steps
Order: A1, A2, A3, A4, A5. **Hard gate:** no Intel DMG reaches anyone before A1 is in it. Without A1 the Intel app would install the arm app over itself.

### A1. Updater (T2; code-reviewer on Opus + security-auditor)
Files: `feed.rs`, `fallback.rs`, `check.rs`, `install.rs`, `window.rs` in `crates/zenith_about/src`, plus `crates/zenith_about/Cargo.toml` and `Cargo.lock`.

- **`feed.rs`**
  - Add `pub enum Arch { Aarch64, X86_64 }` with `name()` → `"aarch64"` / `"x86_64"`.
  - Add `arch: Arch` to `Release`. `dmg_name()` = `Zenith-{version}-{arch}.dmg`.
  - `pick(body, beta, arch)` and `parse_cached(json, beta, arch)`.
  - `Cached` gains `arch: String`. A missing value means aarch64 (every version released so far) and aarch64 is not written; a different value returns `None`, which also drops the ETag (`check.rs:387`). Without this, a Mac that moves from Intel to arm reuses the wrong file size.
- **Which Mac**
  - Pure function `native(built_for_arm, translated)`: arm if either is true.
  - `translated` = `libc::sysctlbyname("sysctl.proc_translated")` returns 0 with value 1. Any error means false.
  - `libc.workspace = true`, macOS only. Add `"libc",` after `"gpui_http_client",` in the `zenith_about` entry of `Cargo.lock` by hand (CI uses `--locked`).
- **`check.rs`**
  - `Updater` gets `pub(crate) arch`, set before `load()`.
  - Add `init_for(version, http, epoch, arch, cx)`; `init` calls it. The test helper `start` passes `Aarch64`; add `start_on(arch, …)`.
- **`fallback.rs`:** pass `arch` through `find`, `search`, `published`.
- **`install.rs`, end of `check_app`**
  - `Contents/MacOS/zed` must be a regular file (`symlink_metadata`, so a pipe cannot hang it).
  - Its first 8 bytes must equal `cf fa ed fe 0c 00 00 01` (arm64) or `cf fa ed fe 07 00 00 01` (x86_64), matching `release.arch`.
  - Otherwise return the new `Reason::Arch`: "The update is not made for this Mac's processor. Nothing was changed."
  - Do not call `lipo`: it needs Apple's developer tools (unverified, but the check avoids the question).
- **`window.rs:204`:** on Intel the up-to-date detail starts "Newest version for Intel Macs. ". This stays true when a newer arm-only release exists.

Behaviour: a release without an Intel file is skipped, never an error. An Intel build under Rosetta gets the arm file. Released versions match only the exact aarch64 name (`feed.rs:118`), so a second file does not disturb them.

| # | Input | Expected | Goes red if |
|---|---|---|---|
| U1 | `native(true,false)`, `(false,true)`, `(false,false)` | Aarch64, Aarch64, X86_64 | Rosetta is ignored |
| U2 | 0.3.0 for each processor | `Zenith-0.3.0-aarch64.dmg`, `Zenith-0.3.0-x86_64.dmg` | a name changes |
| U3 | 0.3.0 with both pairs (arm 48123456, Intel 50000000) | each gets its own size and URL | first match is taken |
| U4 | 0.3.0 arm only, running 0.2.0 | Intel UpToDate; arm Available | Intel falls back to the arm file |
| U5 | 0.4.0 arm only, 0.3.0 both, Intel on 0.2.0 | Available 0.3.0 | search stops at the newest |
| U6 | Intel DMG without its `.sha256` | UpToDate | the pair is not required |
| U7 | cache `{"version":"0.1.1","dmg_size":5,"beta":false}` | None on Intel, Some with size 5 on arm | an old cache is trusted on Intel, or dropped on arm |
| U8 | arm cache read on Intel, stored ETag `"e1"` | None; first request has no `If-None-Match` | processor not stored |
| U9 | Intel, API limited, page lists 0.3.0, `…-x86_64.dmg.sha256` → 404 | UpToDate; no aarch64 URL requested | fallback not passed `arch` |
| I1 | arm release, arm header | Ok; calls as today | the check breaks good installs |
| I2 | arm release, Intel header | `Err(Arch)`, no `rsync`, last call `detach` | check removed |
| I3 | Intel release, arm header | same | compares with the build, not the release |
| I4 | `ca fe ba be 00 00 00 02` | `Err(Arch)` | universal files accepted |
| I5 | file missing, 7 bytes, or a link | `Err(Arch)` | fails open |
| I6 | Intel release, checksum names the aarch64 file | `BadSum` | name not checked |
| W1 | up to date on Intel, then on arm | text above; arm text unchanged; card not clipped | wrong branch |

The fake runner's `attach` must now write `Contents/MacOS/zed` with a header, arm by default. This freezes two things for good: the path `Contents/MacOS/zed` and single-processor files. A2 guards both.

### A2. Scripts, switch and notes (T2)
Files: new `.github/publish-intel`, `.github/release-notes-template.md`, `script/zenith-release-notes`, `script/verify-zenith-dmg`, and their two tests.

- **Switch file:** one word.
  - `no`: built, kept only as a run artifact.
  - `beta`: on the page, marked beta.
  - `yes`: on the page, no mark.
  - Start with `no`. Anything else stops the build.
- **`zenith-release-notes`:** read the switch relative to the script; an optional 5th argument overrides it for tests.
  - Keep or drop template lines starting `@INTEL@ `, `@BETA@ `, `@NOINTEL@ ` **before** the changelog is inserted.
  - All existing call lines stay the same.
- **Template:** title "for macOS". `@NOINTEL@` carries today's Apple Silicon line without "There is no Intel build yet". `@INTEL@` names the second file. `@BETA@` says nobody has confirmed it on a real Intel Mac yet.
- **`verify-zenith-dmg <dmg> <version> <aarch64|x86_64>`:** the third argument is required.
  - The main program, `cli`, `git` and `phpantom_lsp` must each be exactly that processor.
  - The main program must be named `zed`, and `LSMinimumSystemVersion` must be `12.0`.
  - Add `--arch-check <app> <exe> <arch>` for tests.

| # | Input | Expected | Goes red if |
|---|---|---|---|
| S1 | all four files x86_64, want x86_64 | pass | value hard-coded |
| S2 | same, want aarch64 | fail | argument ignored |
| S3 | only `git` is the wrong processor | fail | only the main program is checked |
| S4 | `cli` missing; want `arm`; no third argument | fail each | fails open |
| S5 | switch `no` | "Apple Silicon (M1 and newer) only", no `x86_64` | Intel promised by mistake |
| S6 | `beta`, then `yes` | both name the x86_64 file; only `beta` has the mark | states merged |
| S7 | `maybe`, empty, missing | rc not 0, no output | fails open |
| S8 | changelog body with a line `@INTEL@ x` | comes out unchanged | body is filtered |

For S1 make the arm fixture with `clang -arch arm64`; `/usr/bin/true` is arm64e (unverified).

### A3. Workflow (T2)
Files: `build-mac-dmg.yml`, `script/check-release-workflow`, `script/test-check-release-workflow`.

```yaml
      # new workflow_dispatch input
      arch: { description: Which Mac, type: choice, options: [both, aarch64, x86_64], default: both }
  build-dmg:
    runs-on: macos-15
    strategy:
      fail-fast: false
      matrix:
        arch: ${{ fromJSON(inputs.arch == 'aarch64' && '["aarch64"]' || inputs.arch == 'x86_64' && '["x86_64"]' || '["aarch64","x86_64"]') }}
    env:   # added to the two lines there now
      ZENITH_ARCH: ${{ matrix.arch }}
      ZENITH_TARGET: ${{ matrix.arch }}-apple-darwin
```
- Use these in the toolchain `targets`, cache `key: ${{ matrix.arch }}-${{ env.ZENITH_CARGO_PROFILE }}`, phpantom `--target "$ZENITH_TARGET"`, `bundle-mac "$ZENITH_TARGET"`, the source and dist names, the verify call, and the artifact name `Zenith-${{ matrix.arch }}-dmg`.
- After verify, start the app once: `target/$ZENITH_TARGET/$ZENITH_CARGO_PROFILE/dmg/Zenith.app/Contents/MacOS/zed --system-specs`. It prints the processor and exits before any window (`crates/zed/src/main.rs:316`). For Intel, first test `arch -x86_64 /usr/bin/true`; without Rosetta print a warning, not a pass. Rosetta on the runner is unverified.

Release job:
```yaml
    if: ${{ !cancelled() && github.event_name == 'push' && startsWith(github.ref, 'refs/tags/zenith-v') }}
      # after checkout; the sparse list also gets .github/publish-intel
      - name: Refuse to change a published release
        env:
          GH_TOKEN: ${{ github.token }}
          REPO: ${{ github.repository }}
          TAG: ${{ github.ref_name }}
        run: |
          set -euo pipefail
          # This address knows published releases only; a draft answers 404.
          if out=$(gh api "repos/$REPO/releases/tags/$TAG" 2>&1); then echo "$TAG is already published" >&2; exit 1; fi
          [[ "$out" == *"HTTP 404"* ]] || { echo "$out" >&2; exit 1; }
      - name: Read the Intel switch
        id: files
        run: |
          set -euo pipefail
          intel=$(cat .github/publish-intel)
          case "$intel" in no|beta|yes) ;; *) echo "bad .github/publish-intel" >&2; exit 1 ;; esac
          echo "intel=$intel" >> "$GITHUB_OUTPUT"
```
- Always download `Zenith-aarch64-dmg`; a missing one fails the job. Download `Zenith-x86_64-dmg` only `if: steps.files.outputs.intel != 'no'`.
- The checksum step checks each expected file and fails on any extra file in `dist`.
- Upload patterns become `dist/Zenith-*.dmg` and `dist/Zenith-*.dmg.sha256`. The attestation pattern already covers both.
- Why the published check: on a re-run the pinned action deletes and replaces files of an existing release, published ones too (read in its source).

New checker rules, each with a negative case that must be rejected:

| Case | Change to the workflow |
|---|---|
| nofailfast | `fail-fast: true` |
| archlist | default list lacks either processor |
| keyarch | cache key without the processor |
| verifyarch | verify call without its third argument |
| nopubguard | published check removed |
| intelalways | `if:` removed from the Intel download |
| noswitch | `.github/publish-intel` missing from the sparse list |
| releasegate | `event_name == 'push' &&` removed (existing case; update rule 6 to the new `if:` line) |

`neg gitnolocked` contains the old `--target` text and must be updated, or it proves nothing.

### A4. Checks, on GitHub only
1. `test/intel-mac` branch, with `-p zenith_about -p settings_ui` in `CRATES`. Add a step to `zenith-tests.yml` running the four script tests; no workflow runs them today.
2. `test/intel-mac-red`: remove the header check and the cache processor. I2–I5, U7 and U8 must fail.
3. `gh workflow run build-mac-dmg.yml --ref <branch> -f arch=x86_64 -f profile=release-dmg-test`. That a new input works before it is on `main` is unverified.
4. The same with `-f arch=both -f profile=release`.
5. A tester on a real Intel Mac: open, terminal, a PHP file, then an update.

### A5. Docs (T0)
- With A3: `UI-13-about-updates.md` (D3, `:70`, `:155`), `fork-findings.md:696`, `HANDOFF.md`.
- When the switch leaves `no`: `README.md:24,100,142`.
- Nothing else in `crates/zenith*` or `assets` assumes aarch64. The About window shows no processor; the app's system specs do. I found no website source in this repo.

# PLAN B: Windows (scoped)

**DECISION:** one trial compile, then the owner decides. A first version would be x64 only, unsigned, without the Explorer right-click package.

## Trial compile: `.github/workflows/windows-trial.yml`
Push to a `trial/windows-1` branch; that name does not start the Mac test jobs. `windows-2022` matches upstream's Windows version. Its image lists Visual Studio 2022, the Spectre runtime libraries, SDK 26100 and Inno Setup 6.7.1.

```yaml
# Trial compile on Windows: how much of our code fails? Nothing is run, uploaded or released.
#
# Trigger: a push to a `trial/windows**` branch (a snapshot for this run, never a base for work or a merge).
# `app` checks the code that ships. `tests` checks test code, which turns on `test-support` and so hides app errors.
# The summary has three groups: fails, not reached (something it needs fails), passes.
#
# Safety: read-only token, no secrets, no artifacts; actions pinned to the same commits as zenith-tests.yml.
name: Windows trial compile

on:
  push:
    branches:
      - "trial/windows**"

permissions:
  contents: read

concurrency:
  group: windows-trial-${{ github.ref }}
  cancel-in-progress: true

env:
  CARGO_INCREMENTAL: "0"
  CARGO_PROFILE_DEV_DEBUG: "0"
  CARGO_TERM_COLOR: never
  PYTHONUTF8: "1"

jobs:
  check:
    name: ${{ matrix.part }}
    runs-on: windows-2022
    timeout-minutes: 180
    strategy:
      fail-fast: false
      matrix:
        part: [app, tests]
    steps:
      - name: Allow long paths
        run: git config --global core.longpaths true

      - uses: actions/checkout@11d5960a326750d5838078e36cf38b85af677262 # v4.4.0
        with:
          persist-credentials: false

      - name: Read the Rust channel
        id: rust
        shell: bash
        run: |
          set -euo pipefail
          channel=$(sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml)
          [[ -n "$channel" ]] || { echo "no channel in rust-toolchain.toml" >&2; exit 1; }
          echo "channel=$channel" >> "$GITHUB_OUTPUT"

      - name: Install Rust toolchain
        uses: dtolnay/rust-toolchain@39008827e6b4319a349e9a42dfc90579dd25f1ca # pinned commit on the stable branch
        with:
          toolchain: ${{ steps.rust.outputs.channel }}

      - name: Cache Cargo build
        uses: Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # pinned commit on master, no tag
        with:
          cache-bin: false
          cache-on-failure: true
          key: windows-trial-${{ matrix.part }}

      - name: Check the app
        if: matrix.part == 'app'
        run: |
          cargo check --locked --keep-going --message-format=json -p zed -p cli -p 'zenith*' > check.json
          "CHECK_RC=$LASTEXITCODE" >> $env:GITHUB_ENV
          exit 0

      - name: Check the test code
        if: matrix.part == 'tests'
        run: |
          cargo check --locked --keep-going --all-targets --message-format=json -p terminal -p terminal_view -p workspace -p settings_ui -p 'zenith*' > check.json
          "CHECK_RC=$LASTEXITCODE" >> $env:GITHUB_ENV
          exit 0

      - name: Report
        shell: python
        env:
          PART: ${{ matrix.part }}
        run: |
          import json, os, subprocess, sys
          part, rc = os.environ["PART"], os.environ["CHECK_RC"]
          ours = {"settings_ui", "terminal", "terminal_view", "workspace"}
          if part == "app":
              ours |= {"zed", "cli"}
          meta = json.loads(subprocess.check_output(
              ["cargo", "metadata", "--no-deps", "--format-version", "1"], encoding="utf-8"))
          names = {p["id"]: p["name"] for p in meta["packages"]}
          wanted = {n for n in names.values() if n.startswith("zenith") or n in ours}
          errors, built = {}, set()
          with open("check.json", encoding="utf-8", errors="replace") as lines:
              for line in lines:
                  try:
                      m = json.loads(line)
                  except ValueError:
                      continue
                  package = names.get(m.get("package_id"), m.get("package_id"))
                  if m.get("reason") == "compiler-message":
                      d = m["message"]
                      if d["level"].startswith("error") and not d["message"].startswith("aborting due to"):
                          errors.setdefault(package, {})[d["rendered"]] = None
                  elif m.get("reason") == "compiler-artifact" and "custom-build" not in m["target"]["kind"]:
                      built.add(package)
          blocked = sorted(wanted - built - set(errors))
          passed = sorted((wanted & built) - set(errors))
          for package, found in sorted(errors.items()):
              print(f"\n===== {package}: {len(found)} errors =====")
              print("\n".join(found))
          out = [f"## Windows, {part}: {len(errors)} crates fail, {len(blocked)} not reached, {len(passed)} pass (cargo rc {rc})", ""]
          out += [f"- FAILS {p}: {len(e)} errors" for p, e in sorted(errors.items())]
          out += [f"- NOT REACHED {p}" for p in blocked] + [f"- passes {p}" for p in passed]
          if rc != "0" and not errors:
              out.append("- cargo stopped without a compile error: read the check step's log")
          print("\n".join(out))
          with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as summary:
              summary.write("\n".join(out) + "\n")
          sys.exit(0 if rc == "0" and not errors and not blocked else 1)
```
One run cannot show errors in crates that need a failing one, so they are listed as "not reached". Fix the first failures on `trial/windows-2` and repeat until that list is empty. Disk (14 GB listed) and run time are unverified.

## What reading already shows

| Area | Finding |
|---|---|
| Certain app failure | `zenith_about/src/install.rs:288` uses `rustix::fs`, which does not exist on Windows (rustix 1.1.x `lib.rs`). It blocks `settings_ui`, `zenith` and `zed`. The only sure failure I found |
| Likely test failures | Unix calls I saw no guard for: `zenith_about/install.rs`, `zenith_inspections/tests.rs:644`, `zenith_welcome` (`detect.rs:190`, `open_dialog/tests.rs:465,478,1038`), `zenith_search.rs:3136`, `terminal_view/zenith_restore.rs:1685` |
| PHP tools | Looks for `php` and `composer`, never `php.exe` or `.bat`, in Mac folders (`zenith_php_tools.rs:287`, `:1083`). With `HOME` unset the tools folder becomes relative to the working folder (`:1274`): a planting risk |
| Safety off macOS | PHP tools run **without** the sandbox (`sandboxed.rs:76`, `zenith_inspections/tool_process.rs:119`); agent containment is off (`containment.rs:68`) |
| Bundled tools | Looks for `phpantom_lsp`, not `.exe` (`phpantom.rs:53`); `bundle-windows.ps1` does not ship it |
| Terminal | Upstream supports Windows. The built-in prompt is macOS only (`zenith_prompt.rs`). Agent tabs, close questions and restore need real testing |
| IDE server | A dead session's lock file is never cleaned (`lockfile.rs:183` always says alive); no private file rights are set |
| Settings Sync | Refuses to run off Unix (`private_fs.rs:44`) |
| Updater | Built on macOS tools; the button is disabled off macOS. After Plan A, Windows must not be offered the Intel **Mac** file |
| Paths | Already `%LOCALAPPDATA%\Zenith` and `%APPDATA%\Zenith` |
| Keymap | `secondary-` becomes Ctrl. 12 lines use Ctrl+Alt, which is AltGr on many keyboards. The welcome screen's `cmd-1` to `cmd-4`, `cmd-f`, `cmd-n` land on the Windows key |
| Wording | Copy Version Info always says "macOS" (`zenith_about.rs:70`); Settings Sync says "this Mac's Keychain" |

## Zed identity still in the Windows code

| Place | What |
|---|---|
| `script/bundle-windows.ps1:80-122` | Setup and program names, 4 app ids, 4 mutexes, registry names, `ZedIndustries.*` user ids, 3 Explorer class ids |
| same `:183-231`, `:281-302`, `:321-322`, `:481` | `Zed.exe`, `Zed.appx`, `bin\zed.exe`, `bin\zed`, archive names |
| same `:191`, `:248`, `:410` | Signer must be "Zed Industries Inc"; uploads symbols to Zed's Sentry; accepts only `zed-industries/zed` runs |
| `resources/windows/zed.iss:5-8`, `:46-47`, `:69-74` | Publisher and links; Zed's Terms of Service as licence page; file names |
| `zed.iss:292-295` | Registers `zed://`, which would take over a real Zed's links. We need `zenith://` |
| `AppxManifest.xml.in`, `zed.sh` | Publisher (twice), `Zed.exe`; launcher calls `zed.exe` |
| `resources/windows/app-icon*.ico` | `app-icon.ico` last changed upstream (`7257a97d6b`): still Zed's logo. Assume the other three too |
| `windows_resources.rs:117-118`, `update_dialog.rc:6,9` | Company, copyright, "Updating Zed..." |
| `explorer_command.rs:18-33,191` | Class ids, registry keys, `Zed.exe` |
| `auto_update_helper`: `appx.rs:32-53`, `dialog.rs:129`, `updater.rs:32-45,151,234` | Package names, id tied to Zed's certificate, dialog text, file names |
| `release_channel/src/lib.rs:47-50` | `Zed-Editor-*` names the single-instance lock and pipe (`windows_only_instance.rs:38,71,226`, `cli/main.rs:1141,1185`). With Zed open, Zenith would hand its files to Zed |
| `script/smoke-windows-installer.ps1` | Downloads Zed's installer for its upgrade test: do not reuse |

- Already ours: `WpSigmadevs.Zenith` (`release_channel`), display names, folders.
- `sign.ps1` has no Zed name, but it needs an Azure account.
- Window names inside the external `gpui` code are unverified.

All of this breaks the five-line hook limit. Prefer copies: our own `zenith.iss`, bundle script and resources, with upstream's left unused. `release_channel` and `windows_resources` need real edits, so the owner must approve the exception in B2.

## Phases

| Phase | Content | Size |
|---|---|---|
| B0 | Trial compile until nothing is "not reached" | small |
| B1 | App and tests compile; permanent Windows test job; no Mac file offered; `HOME` fixed | medium |
| B2 | New ids, names, icon, link scheme; a check that fails on any Zed id | medium |
| B3 | Unsigned x64 installer as a run artifact, no Explorer package | medium |
| B4 | PHP tools, bundled PHPantom, sandbox, IDE server, terminal, keys, wording, Settings Sync | large |
| B5 | Windows updater, with its own file name and checks | medium to large |
| B6 | Release page, docs, later signing | small, plus outside waiting |

- **Risks:** unsigned installers will probably trigger Windows warnings (unverified); running project PHP code without a sandbox; merge conflicts in `release_channel` and the installer; two more platforms to test per release.
- **Owner provides:** a Windows 10 or 11 tester, the publisher name, later a certificate.

# OWNER QUESTIONS
1. Who has an Intel Mac, on macOS 12 or newer? **Recommendation:** keep the switch at `no` until you name someone, then `beta`, then `yes` after their report.
2. If the Intel build fails while it is switched on, should the release wait? **Recommendation:** yes. The page promises both files, and a re-run is one click.
3. May Windows run a project's PHP tools without the sandbox? **Recommendation:** no. Keep those tools off there until a sandbox works.
4. Which publisher name should the Windows installer show? **Recommendation:** "WP SigmaDevs", which matches the id already in the code.
