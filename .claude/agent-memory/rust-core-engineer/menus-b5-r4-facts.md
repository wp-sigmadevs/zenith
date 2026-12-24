---
name: menus-b5-r4-facts
description: zenith_menus B5 R4 app menu facts — real names (zed:: namespace), leading-separator drop, theme rows emptied by View claim
metadata:
  type: project
---

- Real names @ cadc905aca: `zed::OpenSettings/OpenSettingsFile/OpenProjectSettings/OpenKeymap/OpenKeymapFile/OpenDefaultKeymap/Extensions` (zed_actions), `zed::OpenProjectSettingsFile/OpenDefaultSettings/Hide/HideOthers/ShowAll` (crates/zed binary: BINARY_ONLY + UNLINKED exact), `cli::InstallCliBinary` (install_cli; `cli` already unlinked in zenith linked()).
- `app()` spec leads with Check for Updates then Separator; when the Check row is unresolved, entries() drops the leading separator, so the fallback shape has no "-" after About (pinned).
- Upstream Settings › empties because View already claims theme_selector/icon_theme_selector; no extra code needed.
- Sabotage script: scratchpad sab.py (python -I, list of (name,file,old,new), backups + finally-restore, cmp after).
