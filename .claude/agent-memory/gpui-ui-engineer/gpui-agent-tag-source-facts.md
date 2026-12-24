---
name: gpui-agent-tag-source-facts
description: Agent tag source (UI-16 16.3) - HashSet type mismatch, language::BufferId, zenith_agent_review tests need title_bar in -p list, zsh pipestatus (fork 9cf5841385)
metadata:
  type: project
---

- `collections::HashSet` is `FxHashSet` (`crates/collections/src/collections.rs:2`), NOT `std::collections::HashSet`: the delegate's `agent_buffers` is std, so `AgentBuffersSource` and `zenith_agent_review::pending_buffer_ids` both use std. The plan's `collections::HashSet` snippet would not type-check.
- `language::BufferId` re-exports `text::BufferId` (`crates/language/src/buffer.rs:66`): zenith_agent_review needs no new `text` dep.
- `cargo test -p zenith_agent_review` alone fails to compile (`recent_projects` non-exhaustive `RemoteConnectionOptions::Mock`; only zenith_title_bar's dev-deps enable recent_projects test-support). Run with `-p zenith_title_bar` in the same command (dev-dep features unify). Pre-existing, not fixed.
- The source is read in `SearchEverywhere::new` (`agent_files::agent_buffers(project.entity_id(), cx)`), not `open`: `new` already has the project and runs inside `toggle_modal`; reading AgentReview entities there is safe.
- Test source fn must be a plain `fn` pointer: pass state through a `static OnceLock<(EntityId, BufferId)>` (EntityId is Send+Sync).
- Recent Locations footer = `se_view::recent_footer(self.recent_hints(window), cx)` (34 px, hints, no path line); `recent_hints` drops the remove hint unless `tab == Recent`. Keymap in tests: `Picker > Editor` alt-enter/escape snippet + `zenith_keymap(cx)`.
- zsh: `${PIPESTATUS[0]}` is empty; use `${pipestatus[1]}` for exit codes.
