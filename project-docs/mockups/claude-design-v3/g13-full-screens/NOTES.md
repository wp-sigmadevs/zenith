# g13 and g14 · Full screens and Settings pages

- **71–80:** every surface from boards 64–70 inside the full IDE window, plus editor and Git surfaces no board had.
- **81–96:** Settings pages. Titles, descriptions and defaults were read from `crates/settings_ui/src/page_data.rs` and `assets/settings/default.json`. A row with no known default shows "Not set". Window drawn tall to show every row.
- **97–99:** the three Zenith pages planned in UI-11 D2. Not built; row text is shortened from the plan. They also appear in the left list of the other Settings boards.
- **100–102:** AI sub-pages. Labels come from `crates/settings_ui/src/pages/`; the sample servers, agents and skills are made up.
- **Proposed look, not checked against the running app:** 75 (Agent panel), 79, 80, 100–102.
- Shared window styles: `../g12-as-built/full.css`. Convert after an edit: `python3 ../to-canvas.py`.
