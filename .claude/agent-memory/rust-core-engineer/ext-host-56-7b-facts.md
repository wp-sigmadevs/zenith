---
name: ext-host-56-7b-facts
description: 56.7b design as written (uncompiled, disk stop): host.rs trait seam, runtime/extensions.rs, FakeHost, real push run events are G,G,P not G,P
metadata:
  type: project
---

Written 2026-12-20 on ui/00-design-tokens @bf85a101fa, NOT compiled (df 23.7 GiB < 30): `extensions/host.rs` (ExtensionHost trait, StoreHost, sort_ids/map_status/map_event/installable, connect), `runtime/extensions.rs` (ExtMemory, snapshot, events, answers), RunDone.ext_applied/ext_removed, ExtPlan.applied/removed, Trigger::Extensions rank 1, test_support::FakeHost.

- Plan row events "[G,P]" are really `[G, G, P]` (fetch, fresh check, PATCH); a no-push run is `[G]`.
- `mod host` must be `pub(crate)` (runtime and test_support use it); plan said private.
- "pending" in rows R11-R13 means ExtMemory.ignore; in R14-R19 it means pending_extensions().
- rustfmt works without disk: `rustfmt --edition 2024 --check <file>` (follows child mods).
- Verified upstream: extension_host.rs ExtensionOperation Copy no PartialEq, Event Clone only, reload_complete_senders pub Vec<oneshot::Sender>, try_global(&App).
