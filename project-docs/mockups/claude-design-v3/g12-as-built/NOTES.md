# g12 · As built

Boards for surfaces that had no mockup. Drawn from code, not from a new design.

| Board | Covers | Source |
|---|---|---|
| 64 | Settings Sync views, title-bar and status items, toasts | `crates/zenith_settings_sync/src` |
| 65 | Settings Sync steps: code, gist, passphrase, conflict, approval, roll-back | `crates/zenith_settings_sync/src/dialog` |
| 66 | Menu bar and main submenus | `crates/zenith_menus/src`, `plan/ui/UI-07b-menu-bar-phpstorm.md` |
| 67 | Recent Locations, Show Usages, New…, Recover Deleted Files | feature crates |
| 68 | Splash, navigation bar, inspection widget, Markdown views, prompts, indent item | feature crates, `../../zenith-splash.html` |
| 69 | Find Action, theme, icon theme, language, line, structure, remote | upstream pickers |
| 70 | Agent terminal tab, Agent panel | `crates/terminal_view/src/zenith_agent_tab`, upstream panel |

- Warning colour is the app's amber (`#e2b13c`), set in `g12.css`. Boards 12–63 still use the older `#ff8c00`.
- Menu shortcuts were compared with `assets/keymaps/macos/jetbrains.json` and `zenith.json`; a row without a key has none that we found.
- Boards 69 and the Agent panel on 70 are a proposed Zenith dress for upstream UI. Check wording in the running app before building from them.
- Convert after an edit: `python3 ../to-canvas.py 64` (no number = all boards and `canvas.json`).
