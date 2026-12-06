# Plan 06 security review (Opus, 2026-12-06, code at 2fa0ef34d7)

Verdict: **ship after the MUST edits**. Apply these to `project-docs/plan/06-ide-mcp-server.md` and UI-54 before building 06.1 (queue B29).

## MUST
- **M1 Symlink escape in the path guard (CWE-59).** `find_project_path` strips the prefix textually (`crates/project/src/project.rs:5582`); `absolute_path` = `absolutize(rel)` so the plan's `starts_with` check is always true; `is_path_private` checks only the link name (`worktree_settings.rs:26-28`); save writes through symlinks (`fs.rs:1154` via `worktree.rs:1891`). Attack: repo ships `docs/notes.md -> ~/.zshrc`, agent `openDiff`s it, Accept overwrites `~/.zshrc`. Edit S6/54.2: after `find_project_path`, `fs.canonicalize(abs)` must start with `fs.canonicalize(worktree.abs_path())` else `OutsideProject`; run `is_path_private` on link path AND target's project-relative path; delete the `starts_with` sentence. Rows: `resolve_rejects_symlink_escape` (`/dir/notes.md -> /etc/hosts` ⇒ `Err(OutsideProject)`), `resolve_rejects_symlink_to_private` (`/dir/config.txt -> /dir/.env` ⇒ `Err(Private)`).
- **M2 Selection privacy undefined for multi-buffer and untitled editors (CWE-200).** Edit §0.3/06.3: check S6 on the buffer holding the newest selection; selection across >1 buffer, no file, or outside visible worktrees ⇒ no notification and `getCurrentSelection` error. Rows: `notify_multibuffer_private_excerpt` ⇒ 0 notifications + `{"success":false,"message":"path is private"}`; `notify_untitled` ⇒ 0 + `{"success":false,"message":"path is outside the project"}`.

## SHOULD
- **S1 Stale lock files (CWE-459).** Remove in `cx.on_app_quit` (pattern `lsp_store.rs:5003`); on start sweep `*.lock` with `ideName=="Zenith"` and dead pid (ESRCH); on stop remove lock before closing listener; temp name `<port>.lock.<16 hex>.tmp`. Rows: `lifecycle_app_quit_removes_lockfile`, `stale_zenith_lock_swept` (pid 999999) and a VS Code lock kept.
- **S2 Stalled handshake blocks accept loop (CWE-400).** Spawn per connection; 5 s handshake timeout. Row `ws_stalled_client_does_not_block`.
- **S3 Consent must gate pushed selections.** Broadcast only to AllowedOnce/AllowedAlways; consent Pending from WebSocket accept. Rows `denied_client_gets_no_selection`, `tools_call_before_initialize_is_held`.
- **S4 `getOpenEditors` lists files outside the project** (hidden worktrees, `workspace.rs:4483-4491`). Same filter as S6. Row: `/other/x.txt` open ⇒ not in `tabs`.

## CONSIDER
- C1 existing `$CLAUDE_CONFIG_DIR/ide` owner/mode not checked (0o777 or other owner ⇒ Err; relative config dir ⇒ Err).
- C2 `max_frame_size = Some(1<<20)`.
- C3 `struct Token(String)` with redacted Debug.
- C4 06.2 manual gate: record the Host header Claude Code sends (`localhost` ⇒ `::1` risk).
- C5 06.8: separate WebSocket and HTTP tokens.
- C6 rows: `Origin: ""` ⇒ 403; `Host: LOCALHOST:<port>` ⇒ Ok.

## Checked sound
Host allowlist + Origin 403 + 128-bit token vs DNS rebinding; bind literal 127.0.0.1; CSPRNG token + `ct_eq`; lock 0600 in 0700 dir via `create_new` + rename; symlinked ide dir refused; `-32700` without echo; no server for remote projects; 06.9 env carries port only.

## Unknown
Claude Code pid/cwd filtering and dialled host (§0.1 rows 19, 21): add to the 06.2 manual gate. 06.6-06.9 tools not reviewed beyond the path guard.
