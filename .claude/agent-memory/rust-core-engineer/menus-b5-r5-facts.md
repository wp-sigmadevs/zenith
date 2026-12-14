---
name: menus-b5-r5-facts
description: zenith_menus B5 R5 Help menu facts — real names, dev gate in resolve(cx), OpenLog pty caveat, Keymap/D6 outcome
metadata:
  type: project
---

- Real names @ 2538dee4ba: `command_palette::Toggle`, `zed::ShowWelcome` (workspace/welcome.rs; onboarding re-exports), `zed::OpenTelemetryLog`, `zed::OpenLicenses`, `dev::ToggleInspector` (zed_actions), `zed::OpenLog` (workspace.rs, handler in crates/zed/src/zed.rs only when stdout is not a pty). All resolve in zenith_menus tests; no UNLINKED/BINARY_ONLY needed.
- Upstream puts the GPUI Inspector in View (dev only), not Help. Dev gate lives in `bar_items::resolve(cx)` (`ReleaseChannel::try_global(cx) == Some(Dev)`); testable via `release_channel::init_test("0.0.0".parse()?, channel, cx)` + `crate::app_menus(fn, cx)`. Needed `release_channel.workspace = true` in zenith_menus.
- Spec Help leads its menu (extras lead), so put Find Action… in the spec: claim takes upstream's Go row; arrange's own COMMAND_PALETTE branch then only fires with no extras.
- Keyboard Shortcuts not added: zed::OpenKeymap is in app menu Settings Files › (D6).
- `Menu` is not Clone; take it out of the Vec with into_iter().find().
