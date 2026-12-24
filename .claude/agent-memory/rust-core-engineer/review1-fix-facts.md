---
name: review1-fix-facts
description: Upstream-merge review round 1 - overflow tab-stop pattern, rail icon colour untestable cheaply, how to pin zenith_deploy close ordering, clippy/disk notes
metadata:
  type: reference
---

Verified @ sync/upstream-61d4003 d39ecf9ec6, gpui ae35287, 2026-12-24.

- "Tab stop only while overflowing": `ScrollHandle::max_offset()` in render is last frame's; `Div::on_children_prepainted` (call before `.id()`) runs after it is updated, so compare there and `window.defer(.. window.refresh())`. See `zenith_trust/src/modal.rs` `scrolling_body`.
- Painted icon colour is not observable in gpui tests: `Window::rendered_scene` needs gpui `bench-support`; `TestAppContext` has no asset source and `HeadlessAppContext` does not work with `Project::test`.
- zenith_deploy close ordering: an instant fake disconnect never exposes a detached close (iterations=20 passed on unfixed code); set `FakeRemote.disconnect_hang` and `advance_clock(CLOSE_TIMEOUT)`.
- `script/clippy` builds `--release --all-features`. An 8-crate nextest took free disk from 37 to 29 GiB.
