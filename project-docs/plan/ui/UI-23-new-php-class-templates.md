# UI-23 — New PHP Class and file templates

| | |
|---|---|
| Boards | v3 `g3-php/24-new-php-class.html` + `.png`, shared CSS `g3-php/chrome.css` |
| Feature plan | project-docs/plan/20-file-templates.md (M1 built: engine, PSR-4, dialog; M2 user/project template folders built) |
| Depends on | UI-00, UI-01 (1.2 `ZButton`, 1.4 `ZCheckbox`/`Segmented`, 1.5 `TextField`, 1.6 `DialogFrame`), UI-41 chunk 41.1 (`DialogFrame::max_width`, `footer_start`; UI-22 22.1 builds it if UI-41 has not), UI-21 chunk 21.1 (`Badge::icon`) |
| Tier | T1. Chunk 23.5 handles a typed directory path (a trust boundary: must stay inside the worktree) → `security-engineer` reviews it. |
| Size | L, 6 chunks, about 18 builder-hours |
| Upstream lines | 0 |
| Crates | `zenith_ui` (one builder), `zenith_templates`; `assets/keymaps/zenith.json` |

Verified against `~/GithubRepos/zed`, branch `develop` @ `e18075c028`.

## 1. Target (what the board shows)

- **Dialog** (`.dg` grid): 1040×600, columns 200 | 1fr | 360, rows 44 | 1fr | auto. Radius `--r-modal` 12, ring border + `--shadow-pop`. Header 44: "New PHP Class" (14, 600; title follows the kind: "New PHP Interface", "New PHP Trait", "New PHP Enum"), close X. Footer (`.ft`, padding 10 16, top border `--bg-ring`): help "?" + "Tab moves through fields · ↑↓ picks a template" (12, `--text-3`), spacer, Cancel [Esc keycap], **Create** [↩ keycap] primary, 32 px buttons.
- **Left template list** (`.tp-l`: bg `--bg-ring`, padding 8 0, right border): group captions (`.tg`: 11 caps 600 `--text-3`, padding 10 14 6) "BUILT-IN", "USER TEMPLATES", "PROJECT TEMPLATES". Items (`.ti2`: h 28, padding 0 10 0 14, margin 0 6, radius 6, 13 px; selected `--sel`): icon + name; built-ins "PHP Class", "PHP Interface", "PHP Trait", "PHP Enum"; user "Eloquent Observer" + right tag "php"; project "Larkspur Service" + right tag "trusted" (11, `--text-3`).
- **Form** (`.fm`: padding 14 16, gap 12):
  - Name (label 12 500 `--text-2` above, field 28 high mono 13). Focus shows the caret.
  - Two columns (`.two`, gap 12): Directory field + folder button; Namespace field. Under them (`.srcp`, 12 `--text-3`, lock icon): `Namespace from composer.json autoload.psr-4: "App\\": "app/"`.
  - Kind segmented (`.seg`: 24 high, options Class | Interface | Trait | Enum; selected `--sel`).
  - Class: Extends field ("Controller") + Implements chips (`.chp`: 22 high, radius 5, bg `--bg-hint`, mono 12, "HasMiddleware ×"). Interface: Extends "Countable"; Implements shows "not used by interfaces" (dim). Enum: Backing type select "string" + Implements "optional". Trait: no extends/implements.
  - Options row: checkboxes "final", "abstract" (dim for interface/trait/enum), "strict_types" (checked).
  - Path pill (`.pth`: mono 12 `--text-2`, bg `--bg-ring`, radius 6, padding 6 10): file icon + "app/Http/Controllers/OrderController.php" + right "✓ new file" (ok, 11).
- **Preview** (`.pv`: bg `--bg-editor`, left border): header (`.pvh` h 34, padding 0 12, 12 `--text-2`, bottom `--indent-guide`): eye icon + "Preview" + mono path. Body (`.pvc`: mono 13 / 22, padding 8 0 8 12, wraps): syntax-coloured PHP with a caret at `${CURSOR}`.
- **States**:
  - A Interface: final/abstract dim. B Enum: backing type. C Trait. D Project template: form swaps kind/extends for a "Template prompts" box (border, pill "Project template", prompt "Domain folder (prompt)" field "Orders"), note "Defined in .zenith/templates/larkspur-service/manifest.json. Runs only in trusted folders."
  - E Folder not PSR-4 mapped: Directory field amber border, Namespace "none" amber; warning text "This folder is not covered by autoload.psr-4 or autoload-dev. The class will have no namespace and Composer will not autoload it." + link "Map folder in composer.json"; Create still enabled; preview comment "// No PSR-4 prefix for this folder: namespace left out".
  - F Invalid name "order controller": red field, error "Not a valid PHP class name. Use letters, digits and underscores, starting with a letter. Try OrderController."; path pill red; "Create disabled until the name is valid."; preview "// Fix the name to see the preview"; Create dim.
  - G File exists: red Name, "app/Http/Controllers/OrderController.php already exists. Pick another name; nothing is overwritten."; path pill red; Create dim.
  - H Focus ring on Create.
- Board assumptions (group NOTES.md): enum backing type field, read-only namespace, the two sample templates. Also implied: chips + automatic `use` lines for Implements.

## 2. Today (verified in code)

| Element | Status | Where | Gap |
|---|---|---|---|
| Spec model, name/namespace/extends/implements validation, golden renders | BUILT | `crates/zenith_templates/src/php_class.rs:28-303`, tests `:606-761` | Errors are not tied to a field. |
| PSR-4 namespace from nearest `composer.json` | BUILT | `crates/zenith_templates/src/psr4.rs:96` `resolve` | Returns only the namespace, not the mapping text for the hint, nor "not mapped". |
| Safe target path (no escape, no overwrite) | BUILT | `resolve` `crates/zenith_templates/src/zenith_templates.rs:229-285`; disk check `create_file` `:312-366` | none |
| Template layers built-in / user / project (trusted only) | BUILT | `template::builtin` `template.rs:140`, `load_dir` `:159`, `load_all` `:212`, `project_templates_dir` `zenith_templates.rs:200-224` | The dialog does not list them; user/project templates run through the "New" picker (`NewPopup` `zenith_templates.rs:368`). |
| Prompts | BUILT (picker) | `template::Prompt` `template.rs:22`; prompt flow in `NewDelegate` (test `test_user_and_project_templates_with_a_prompt` `zenith_templates.rs:1238`) | Not in the dialog. |
| Dialog | PARTIAL | `NewPhpClassDialog` `php_class.rs:305`, render `:530-602`: one column 34 rem, kind buttons, four `Editor` rows, checkboxes, status line | No frame, no list, no preview, no directory field, no per-field errors, no source hint. |
| Directory | PARTIAL | fixed from the selection, `selected_target_dir` `zenith_templates.rs:191` | Board: editable + picker. |
| Namespace | BUILT (editable) | `php_class.rs:365`, prefill `:389-404` | Board assumes read-only (Q1). |
| Tab between fields | BUILT, own actions | `NextField`/`PreviousField` `php_class.rs:18-26`, `:490-508`; keymap `assets/keymaps/zenith.json` block `"ZenithNewPhpClass > Editor"` | Moves over editors only; checkboxes and buttons are not reached. Replace with `DialogFrame` cycling. |
| Enum backing type | MISSING | — | Board assumption (Q2). |
| Implements chips + `use` lines | MISSING | comma list `php_class.rs:208` | Board implies; needs class lookup (Q3). |
| strict_types default on | PARTIAL | default `false` `php_class.rs:409`; test `test_new_php_class_uses_psr4_and_places_the_cursor` pins output without `declare` (`zenith_templates.rs:1191`) | Q4. |
| Map folder in composer.json link | MISSING | — | Opens `composer.json`; editing it is out of scope. |

## 3. Decisions

- **D1. Keep `NewPhpClassDialog`, rebuild its render.** Logic (`spec`, `target`, `confirm`, prefill) stays; fields move to `zenith_ui::TextField` (UI-01 1.5) so they are tab stops inside `DialogFrame`'s cycling. Text changes reach the dialog through `TextField::editor().subscribe(..)` (`ErasedEditor::subscribe` `crates/ui_input/src/ui_input.rs:29`, event `ErasedEditorEvent::BufferEdited` `:40-43`).
- **D2. Frame = `DialogFrame` + a "flush body" option** (23.1). The three columns need edge-to-edge body; UI-01's body has padding 6/18/16. Add `DialogFrame::flush_body()`. Width 1040 via `max_width(px(1040.))` (UI-41 41.1).
- **D3. Focus.** The dialog keeps returning the Name field's focus handle from `Focusable` (`php_class.rs:323-327`), so the modal layer focuses Name on open. `DialogFrame` needs a handle for its root: add a separate `frame_focus: FocusHandle` (never focused directly; `contains_focused` is true while any field has focus). `NextField`/`PreviousField` and their handlers go away, with the `zenith.json` block, in the same commit (an action in `zenith.json` that is not registered panics at startup, UI-01 D7).
- **D4. ↑/↓ pick a template.** Bind `up`/`down` in context `"ZenithNewPhpClass > Editor"` to `menu::SelectPrevious`/`menu::SelectNext` (replacing the Tab lines of that block). That context is deeper than `Editor`, so it wins over cursor moves (existing comment in that block). The dialog root handles both actions.
- **D5. List contents.** Built-ins: the four PHP kinds (ids `PHP_KINDS` `zenith_templates.rs:107`). User and project: templates from `load_dir(user_dir())` and `load_dir(project_dir)` whose `extension == "php"` and whose id is not one of the four kinds (a same-id user template still replaces the built-in body, as today via `merge`). Loading the layers separately gives each its source label.
- **D6. Preview = read-only `Editor` on a local `Buffer` with the PHP language** (`language::Buffer::local` `crates/language/src/buffer.rs:977`, `LanguageRegistry::language_for_name` `crates/language/src/language_registry.rs:636`, `Buffer::set_language` `buffer.rs:1494`, `Editor::for_buffer` `crates/editor/src/editor.rs:1881`, `set_read_only` `:3451`, `set_show_gutter` `crates/editor/src/config.rs:102`). Highlight comes from the theme. If the PHP language is not loaded, the text shows plain. No caret drawing (the board caret is decoration).
- **D7. Directory is an editable relative path + folder picker** (23.5). A typed or picked directory must resolve inside the same worktree, contain no `.`/`..` part, and exist as a directory in the worktree snapshot; else a field error and Create disabled.
- **D8. Field-level errors.** `PhpClassSpec::check()` returns `Err((Field, String))`; `validate()` keeps its signature (tests at `php_class.rs:739` call it). Name errors use the board text plus a suggestion.
- **D9. Not built here (owner first):** read-only namespace (Q1), enum backing type (Q2), Implements chips and `use` lines (Q3), strict_types default (Q4).

## 4. Design → code mapping

| Board element | GPUI building block | Theme key / token | Size |
|---|---|---|---|
| Frame | `DialogFrame::new("zenith-new-php-class", title, &self.frame_focus).max_width(px(1040.)).flush_body()` | UI-01 1.6 | header 44; body height `px(512.)` (600 − 44 − footer 44) |
| Columns | `h_flex().h(px(512.))` | | left `w(px(200.))`, form `flex_1`, preview `w(px(360.))` |
| List column | `v_flex().py(px(8.)).bg(c.border).border_r_1().border_color(c.border)` | `c.border` (= `--bg-ring`) | 200 |
| Group caption | `Label` uppercase text, `LabelSize::Custom(T::FS_CAPS)`, `FontWeight::SEMIBOLD` | `Color::Placeholder` | padding 10 14 6 |
| List item | `h_flex().id(..).h(px(28.)).mx(px(6.)).pl(px(14.)).pr(px(10.)).gap(px(8.)).rounded(T::R_CTL)` | selected bg `c.element_selected`; hover `c.element_hover`; tag `Color::Placeholder` `T::FS_PILL` | 28 |
| Form column | `v_flex().px(px(16.)).py(px(14.)).gap(px(12.))` | | flex |
| Field | `zenith_ui::field(label, text_field)` (UI-01 1.5) | UI-01 | `T::H_INPUT` 26 (board 28: accept kit height) |
| Source hint | `h_flex` `Icon Lock XSmall` + `Label` | `Color::Placeholder`, `T::FS_SMALL` | mt 4 |
| Kind | `zenith_ui::Segmented::new("zenith-php-kind", "Kind", ["Class","Interface","Trait","Enum"], ix)` | UI-01 | 24 |
| Options | `ZCheckbox::new(id, state).label(..)` ×3 | UI-01 | 24 row |
| Path pill | `h_flex().px(px(10.)).py(px(6.)).gap(px(8.)).rounded(T::R_CTL).bg(c.border)` | text `c.text_muted` buffer font `T::FS_SMALL`; error border `s.error_border`; "new file" `Color::Success` | |
| Preview column | `v_flex().bg(c.editor_background).border_l_1().border_color(c.border)` | header bottom `c.editor_indent_guide` | header 34 |
| Footer left | `DialogFrame::footer_start(..)` (UI-41 41.1) | `Color::Placeholder` `T::FS_SMALL` | |
| Buttons | `ZButton::secondary("zenith-php-class-cancel", "Cancel").large().key_hint("Esc")`, `ZButton::primary("zenith-php-class-create", "Create").large().key_hint("↩")` | UI-01 | 32 |

## 5. Build chunks

Gate preamble for every chunk:
```
export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
df -h ~          # stop if less than 30 GiB free
```

### Chunk 23.1 — `DialogFrame::flush_body`

- Goal: a frame body with no padding (three columns). File: EDIT `crates/zenith_ui/src/surface.rs`.
- Steps: add `flush: bool` (default `false`) and `pub fn flush_body(mut self) -> Self { self.flush = true; self }`. In `render`, the body `div` gets UI-01's `pt 6, px 18, pb 16, gap 12` only when `!self.flush`; when flush it is `div().flex_1().min_h_0()`.
- Tests: `test_flush_body_has_no_padding`: probe frame with `.flush_body()` and a child `div().debug_selector(|| "body-child".into()).size_full()`; assert the child's left equals the frame's left (`cx.debug_bounds("body-child").unwrap().left() == frame_bounds.left()`), frame bounds from a `debug_selector` wrapper. Test settings init per ERRATA 1: `let store = settings::SettingsStore::test(cx); cx.set_global(store);`.
- Gate: `cargo check -p zenith` ; `cargo nextest run -p zenith_ui` ; `cargo clippy -p zenith_ui --tests -- -D warnings`
- Commit: `feat(zenith_ui): dialog frame flush body`
- Reviewers: `code-reviewer`.

### Chunk 23.2 — Model: field errors, name suggestion, PSR-4 source, PHP template catalog

- Goal: pure, tested data for every state. Files: EDIT `crates/zenith_templates/src/php_class.rs`, `psr4.rs`, `template.rs`.
- Steps:
  1. In `php_class.rs`, after `PhpClassSpec` (`:76`):
     ```rust
     #[derive(Clone, Copy, Debug, PartialEq, Eq)]
     pub enum Field { Name, Namespace, Extends, Implements }
     ```
     Rename the body of `validate` (`:221-253`) into `pub fn check(&self) -> Result<(), (Field, String)>`, tagging each `Err` with its field, and make `validate` `self.check().map_err(|(_, m)| m)`. Change the invalid-name message (`:227-230`) to:
     ```rust
     format!("Not a valid PHP {} name. Use letters, digits and underscores, starting with a letter.{}", self.kind.label().to_lowercase(), suggest_class_name(name).map(|s| format!(" Try {s}.")).unwrap_or_default())
     ```
     and add
     ```rust
     /// "order controller" → "OrderController"; `None` when nothing valid is left or the input is already valid.
     pub fn suggest_class_name(input: &str) -> Option<String> {
         let words = input.split(|c: char| !(c == '_' || c.is_alphanumeric())).filter(|w| !w.is_empty());
         let joined: String = words.map(|w| { let mut c = w.chars(); c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default() }).collect();
         let joined = joined.trim_start_matches(|c: char| c.is_ascii_digit()).to_string();
         (joined != input && is_class_name(&joined)).then_some(joined)
     }
     ```
  2. `PhpKind::label` (`:40`) becomes `pub fn label`; add `pub fn title(self) -> &'static str` → "New PHP Class" / "New PHP Interface" / "New PHP Trait" / "New PHP Enum", and `pub const ALL` (`:38`) becomes public.
  3. In `psr4.rs`, add next to `resolve` (`:96`), sharing its loop:
     ```rust
     /// Where a namespace came from, for the dialog's hint.
     #[derive(Clone, Debug, PartialEq)]
     pub struct Source { pub namespace: String, pub section: &'static str /* "autoload" | "autoload-dev" */, pub prefix: String, pub dir: String }
     pub async fn resolve_with_source(fs: &dyn Fs, root: &Path, dir: &Path) -> Option<Source>
     ```
     For the section, extend `Mapping` (`:15`) with `pub section: &'static str` filled in `parse` (`:22-48`, the `for section in [...]` loop already has the name), and add `pub fn mapping_for(mappings: &[Mapping], dir: &str) -> Option<(&Mapping, String)>` used by both `namespace_for` (unchanged result) and `resolve_with_source`. `resolve` becomes `resolve_with_source(..).await.map(|s| s.namespace)`.
     Hint text helper: `impl Source { pub fn hint(&self) -> String { format!("Namespace from composer.json {}.psr-4: \"{}\\\\\": \"{}/\"", self.section, self.prefix, self.dir) } }` (an empty `dir` prints `""`).
  4. In `template.rs`, add:
     ```rust
     #[derive(Clone, Copy, Debug, PartialEq, Eq)]
     pub enum Origin { BuiltIn, User, Project }
     /// PHP templates for the New PHP Class list: built-in kinds first, then user, then project ones
     /// (php extension, not one of `kinds`). A user or project template with a kind's id replaces its body.
     pub fn php_catalog(builtin: Vec<Template>, user: Vec<Template>, project: Vec<Template>, kinds: &[&str]) -> Vec<(Origin, Template)>
     ```
     Order: for each `kinds` id, the last layer that has it (built-in < user < project) with `Origin::BuiltIn` (it is still the kind row); then user `php` templates not in `kinds`, sorted by name; then project ones the same way.
- Tests (plain `#[test]` and the existing `#[gpui::test]` style):
  - `test_suggest_class_name`: `"order controller"` → `Some("OrderController")`; `"2fa-check"` → `Some("FaCheck")`; `"OrderController"` → `None`; `"class"` → `None`; `"!!"` → `None`.
  - `test_check_tags_the_field`: bad name → `Field::Name`; `namespace = "App\\\\Http"` → `Field::Namespace`; `extends = "A, B"` → `Field::Extends`; `implements = "A; B"` → `Field::Implements`. Existing `test_spec_validation` and `test_name_validation` pass unchanged.
  - `test_resolve_with_source` (FakeFs, `composer.json` = `{"autoload":{"psr-4":{"App\\":"app/"}},"autoload-dev":{"psr-4":{"Tests\\":"tests/"}}}`): `app/Http` → `Source { namespace: "App\\Http", section: "autoload", prefix: "App", dir: "app" }`; `tests/Unit` → section `"autoload-dev"`; `database/seeders` → `None`. `hint()` of the first == `Namespace from composer.json autoload.psr-4: "App\\": "app/"`.
  - `test_php_catalog_orders_and_tags`: built-ins with 4 kinds + `json`; user `[php-class (body X), eloquent-observer (php), notes (md)]`; project `[larkspur-service (php)]` → ids `["php-class","php-interface","php-trait","php-enum","eloquent-observer","larkspur-service"]`, origins `[BuiltIn ×4, User, Project]`, and the `php-class` body is X.
  - Existing psr4 tests (`psr4.rs:142-230`) pass unchanged.
- Gate: `cargo check -p zenith` ; `cargo nextest run -p zenith_templates` ; `cargo clippy -p zenith_templates --tests -- -D warnings`
- Commit: `feat(zenith_templates): field errors, name suggestion, PSR-4 source and PHP template catalog`
- Reviewers: `code-reviewer`.

### Chunk 23.3 — Dialog layout: frame, list, form, footer, keyboard

- Goal: board section 1 without preview and without directory editing. Files: EDIT `crates/zenith_templates/src/php_class.rs`, `crates/zenith_templates/Cargo.toml` (add `zenith_ui.workspace = true`, `language.workspace = true`), `assets/keymaps/zenith.json`.
- Steps:
  1. Imports: `use gpui::{FontWeight, Role};` (ERRATA 5), `use zenith_ui::{DialogFrame, Segmented, TextField, ZButton, ZCheckbox, field, tokens as T};`, `use ui::ToggleState;`.
  2. Struct (`php_class.rs:305`): replace the four `Entity<Editor>` fields by `Entity<TextField>` (`name`, `namespace`, `extends`, `implements`); add `frame_focus: FocusHandle`, `catalog: Vec<(template::Origin, template::Template)>`, `selected: usize` (index into `catalog`), `psr4: Option<psr4::Source>`, `_subscriptions: Vec<gpui::Subscription>`, `_load_catalog: Task<()>`.
  3. `new` (`:349`): build fields with `cx.new(|cx| TextField::new(window, cx, "OrderController").label("Name"))`, and the same for the other three fields (placeholders: "Namespace (empty for global)", "Parent", "Interfaces, comma-separated"). Subscribe each: `field.read(cx).editor().subscribe(Box::new(move |event, _, cx| if event == ui_input::ErasedEditorEvent::BufferEdited { this.update(cx, |_, cx| cx.notify()).ok(); }), window, cx)` with `this = cx.weak_entity()`, kept in `_subscriptions` (add `ui_input.workspace = true` to Cargo.toml). The prefill task (`:389-404`) calls `psr4::resolve_with_source` and stores both the namespace text (only if the field is empty, as today) and `this.psr4`. Start `_load_catalog`: `cx.spawn(async move |this, cx| { let builtin = template::builtin(); let user = template::load_dir(fs.as_ref(), &template::user_dir()).await; let project = match project_dir { Some(d) => template::load_dir(fs.as_ref(), &d).await, None => Vec::new() }; let catalog = template::php_catalog(builtin, user, project, &crate::PHP_KINDS); this.update(cx, |this, cx| { this.catalog = catalog; cx.notify(); }).ok(); })`. Until it lands, `catalog` = the four built-ins (`template::php_catalog(template::builtin(), vec![], vec![], &PHP_KINDS)`), `selected = 0`. Make `PHP_KINDS` (`zenith_templates.rs:107`) `pub(crate)`.
  4. `spec` (`:422`) reads `self.name.read(cx).text(cx)` (TextField `text`). `kind` derives from the selected catalog row when it is a built-in (index 0..4 → `PhpKind::ALL[ix]`).
  5. Actions on the root: keep `menu::Confirm` → `confirm`, `menu::Cancel` → `cancel`; add `menu::SelectNext` / `menu::SelectPrevious` → `self.selected = (self.selected ± 1).clamp(0, catalog.len() - 1); cx.notify()`. Remove `next_field`, `previous_field`, `move_focus`, `fields` (`:478-508`) and the `NextField`/`PreviousField` actions (`:18-26`).
  6. `assets/keymaps/zenith.json`: in the block whose comment starts "// New PHP Class dialog: Tab and Shift-Tab move between its fields" replace the comment with `// New PHP Class dialog: Up and Down pick a template from the list (this context is deeper than "Editor", so it wins over cursor moves). Tab is the ZenithDialog binding.` and its two bindings with `"up": "menu::SelectPrevious",` and `"down": "menu::SelectNext",`.
  7. Render (`:530-602`): root `v_flex().id("zenith-new-php-class-root").key_context("ZenithNewPhpClass")` + the four `on_action`s; child `DialogFrame::new("zenith-new-php-class", self.kind.title(), &self.frame_focus).max_width(px(1040.)).flush_body().on_close(..)` (emit `DismissEvent` through `cx.weak_entity()`), body = `h_flex().h(px(512.))` with three children:
     - `render_list`: per §4; captions "BUILT-IN" / "USER TEMPLATES" / "PROJECT TEMPLATES" (skip a caption whose group is empty); row icon: Class `IconName::FileCode`, Interface `IconName::ListTree`, Trait `IconName::Replace`, Enum `IconName::Sparkle`, user/project `IconName::Code`; tags "php" (User), "trusted" (Project). Row `role(Role::ListItem)`, `aria_selected(selected)`, `on_click` sets `selected` and focuses the Name field. Debug selectors `zenith-php-template-{id}`. The list itself is not a tab stop (↑↓ from any field drive it).
     - `render_form` (built-in selected): `field("Name", self.name.clone())`; `h_flex().gap(px(12.))` with Directory (read-only display in this chunk: `Label` of `self.dir.path` in a 26 px field-looking `div` with `bg(T::rgb(T::BG_FIELD))`, `rounded(T::R_CTL)`, `border_1().border_color(c.border_variant)`) and `field("Namespace", self.namespace.clone())`; the source hint when `psr4` is `Some` (`source.hint()`); `Segmented::new("zenith-php-kind", "Kind", PhpKind::ALL.map(PhpKind::label), kind_ix).on_select(..)` which sets `selected = ix`; Extends / Implements fields when the kind has them (`has_extends` `:58`, `has_implements` `:62`; make both `pub(crate)`), side by side `h_flex().gap(px(12.))`; options row `ZCheckbox::new("zenith-php-final", (modifier == Final).into()).label("final").disabled(!is_class)`, same for "abstract", and `ZCheckbox::new("zenith-php-strict-types", strict_types.into()).label("strict_types")` (keep the old `Checkbox` ids); path pill (23.5 adds error colours; here: file icon + target path text or the status message, `debug_selector("zenith-php-class-path")`).
     - preview column placeholder: `div().w(px(360.)).bg(c.editor_background).border_l_1().border_color(c.border)` (filled in 23.4).
     Footer: `.footer_start(h_flex().gap(px(6.)).child(Icon::new(IconName::CircleHelp).size(IconSize::Small).color(Color::Placeholder)).child(Label::new("Tab moves through fields · ↑↓ picks a template").size(LabelSize::Custom(T::FS_SMALL)).color(Color::Placeholder)))`, `.footer(ZButton::secondary("zenith-php-class-cancel", "Cancel").large().key_hint("Esc").on_click(..))`, `.footer(ZButton::primary("zenith-php-class-create", "Create").large().key_hint("↩").disabled(self.target(&spec, cx).is_err()).on_click(..))`. Create's click dispatches `menu::Confirm` to the dialog via `this.update_in`-free path: capture `cx.weak_entity()` and call `this.update(cx, |this, cx| this.confirm_now(window, cx))` where `confirm_now` is the body of `confirm` without the action argument (`confirm` calls it).
  8. `impl ModalView for NewPhpClassDialog` (`:320`): add `fn fade_out_background(&self) -> bool { true }`.
- Tests (`zenith_templates.rs` tests, existing `setup`, `select`, `confirm`, `read`, `cursor`, `dialog_open` helpers):
  - All existing New PHP Class tests pass unchanged (`:1182`, `:1203`, `:1228`).
  - `test_down_picks_the_next_template`: open the dialog, `cx.simulate_keystrokes("down")` → title is "New PHP Interface" (read `dialog.kind` through `active_modal`), `cx.simulate_input("Repo")`, confirm → `/root/src/Repo.php` contains `"interface Repo"`.
  - `test_tab_reaches_create_and_wraps`: from Name, press tab until the focused element lies inside `cx.debug_bounds("zenith-php-class-create")` (at most 12 presses, each `simulate_keystrokes` + `KeyUpEvent`, ERRATA 3); one more tab → Name focused again.
  - `test_user_php_template_is_listed`: write `~/.config/zenith/templates/eloquent-observer/{manifest.json,template.php}` in the FakeFs path `template::user_dir()` (as `test_user_and_project_templates_with_a_prompt` `:1238` does) → `cx.debug_bounds("zenith-php-template-eloquent-observer").is_some()`.
- Gate: `cargo check -p zenith` ; `cargo nextest run -p zenith_templates` ; `cargo clippy -p zenith_templates --tests -- -D warnings`
- Commit: `feat(zenith_templates): New PHP Class dialog with template list and Zenith frame`
- Done when: §7 layout items tick (left and middle columns).
- Reviewers: `code-reviewer`, `accessibility-engineer`.

### Chunk 23.4 — Live preview

- Goal: the right column. File: EDIT `crates/zenith_templates/src/php_class.rs`.
- Steps:
  1. Fields: `preview: Entity<Editor>`, `preview_buffer: Entity<language::Buffer>`, `_language: Task<()>`.
  2. In `new`: `let preview_buffer = cx.new(|cx| language::Buffer::local("", cx));` `let preview = cx.new(|cx| { let mut e = Editor::for_buffer(preview_buffer.clone(), None, window, cx); e.set_read_only(true); e.set_show_gutter(false, cx); e });` Load the language: `let lang = project.read(cx).languages().language_for_name("PHP");` (`crates/project/src/project.rs:2335`) and `self._language = cx.spawn(async move |this, cx| { if let Ok(lang) = lang.await { this.update(cx, |this, cx| this.preview_buffer.update(cx, |b, cx| b.set_language(Some(lang), cx))).ok(); } })`.
  3. `fn preview_text(&self, cx: &App) -> String`: when `check()` fails on `Field::Name` → `"// Fix the name to see the preview"`; when the target path is taken → same text; else render the selected template with `spec.variables()` (plus prompt values, 23.6) through `template::render` and return `.text`; when `psr4` is `None` and the namespace field is empty, prefix nothing (the template already drops the namespace) but append nothing either; the board's "No PSR-4 prefix" comment is a hint, shown in the form (23.5), not injected into code.
  4. Refresh: in every `BufferEdited` callback and on kind/template/checkbox changes, call `fn refresh_preview(&mut self, window: &mut Window, cx: &mut Context<Self>)` which compares `preview_text` with the last one (field `last_preview: String`) and, only if different, `self.preview_buffer.update(cx, |b, cx| b.set_text(text, cx))`. Comparing first keeps typing cheap.
  5. Render the column: header `h_flex().h(px(34.)).px(px(12.)).gap(px(8.)).border_b_1().border_color(c.editor_indent_guide)` with `Icon Eye Small Muted`, `Label "Preview"` (`T::FS_SMALL`, Muted), `Label` target path (buffer font, `T::FS_SMALL`, `.truncate()`); body `div().flex_1().pl(px(12.)).py(px(8.)).child(self.preview.clone())` with `debug_selector("zenith-php-class-preview")`.
- Tests:
  - `test_preview_follows_the_name`: open, type "User" → `preview_buffer.read(cx).text()` contains `"class User"`; type more ("s") → contains `"class Users"`.
  - `test_preview_hint_for_bad_name`: type "order controller" → text == `"// Fix the name to see the preview"`.
  - `test_preview_is_not_focusable_by_tab`: tab cycle from 23.3 test never focuses the preview editor (`preview.focus_handle(cx).is_focused(window)` stays false). In 23.4 step 2 also call `e.set_input_enabled(false)` (`crates/editor/src/input.rs:6`) on the preview editor. If the test still fails, stop and report: do not add a focus workaround.
- Gate: as 23.2.
- Commit: `feat(zenith_templates): live PHP preview in the New PHP Class dialog`
- Reviewers: `code-reviewer`, `performance-engineer` (preview rebuild on each keystroke).

### Chunk 23.5 — Directory field, PSR-4 warning, file-exists and invalid-name states (path boundary)

- Goal: board E, F, G and the editable directory. File: EDIT `crates/zenith_templates/src/php_class.rs`.
- Steps:
  1. Replace the read-only directory display with `directory: Entity<TextField>` prefilled with `self.dir.path` as a `/` string (`RelPath` display with `PathStyle::Posix`), plus `IconButton::new("zenith-php-class-browse", IconName::Folder).aria_label("Choose folder").tooltip(Tooltip::text("Choose folder…"))` that calls `cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Choose folder".into()) })` (same struct as `php_modal.rs:368-373`) and converts the result.
  2. Add the boundary function (pure, tested):
     ```rust
     /// The worktree-relative directory for what was typed (`app/Http`) or picked (absolute).
     /// Refuses empty parts, ".", "..", a path outside the worktree, and anything that is not
     /// an existing directory of the worktree snapshot.
     pub(crate) fn parse_directory(worktree: &project::Worktree, input: &str) -> Result<Arc<RelPath>, &'static str>
     ```
     Rules in order: trim; absolute input → `strip_prefix(worktree.abs_path())` or `Err("Pick a folder inside the project")`; split on `/`; any part `""`/`.`/`..` (except an empty whole input = root) → `Err("The folder can't contain empty, '.' or '..' parts")`; `RelPath::new(.., PathStyle::Posix)` → `Err("That isn't a valid folder")`; `worktree.entry_for_path(&rel)` must exist and `is_dir()` else `Err("Folder does not exist")`.
     On every directory edit: parse; on `Ok` set `self.dir.path` and re-run the PSR-4 lookup (cancel the previous via replacing `_prefill_namespace`; overwrite the namespace field only when its text equals the previous PSR-4 result, so a typed namespace survives).
  3. States (all from `check()`, `parse_directory`, `target()`):
     - Name error (`Field::Name`): `self.name.update(cx, |f, cx| f.set_error(Some(msg.into()), cx))`; path pill border `s.error_border` and, under it, `InlineMessage::new(Tone::Error, "Create disabled until the name is valid.")`.
     - Existing file (`target()` returns the resolve error "A file or folder with that name already exists", `zenith_templates.rs:271-273`): Name error text `format!("{path} already exists. Pick another name; nothing is overwritten.")`; pill red.
     - Directory error: `self.directory` `set_error(Some(..))`; Create disabled.
     - Not PSR-4 mapped (`psr4 == None` after the lookup finished, directory valid): `InlineMessage::new(Tone::Warn, "This folder is not covered by autoload.psr-4 or autoload-dev. The class will have no namespace and Composer will not autoload it.")` plus `ZButton::ghost("zenith-php-class-map", "Map folder in composer.json")` that opens the nearest `composer.json` with `workspace.open_abs_path(..)` (as `show_install_log` does, `crates/zenith_php_tools/src/zenith_php_tools.rs:1438-1440`) and closes the dialog. Create stays enabled.
     - Valid: pill shows `Label "✓ new file"` `Color::Success` `T::FS_PILL` at the right.
     Clear errors with `set_error(None, cx)` as soon as the cause is gone. Field errors are read from `check()` on every refresh, never stored as truth.
- Tests:
  - `test_parse_directory` (`#[gpui::test]`, FakeFs worktree `/root` with `app/Http/`): `"app/Http"` → ok; `"/root/app/Http"` → ok; `"../etc"` → Err; `"app//Http"` → Err; `"/etc"` → Err "Pick a folder inside the project"; `"app/Missing"` → Err "Folder does not exist"; `"composer.json"` (a file) → Err.
  - `test_typed_directory_moves_the_target_and_namespace`: type `src/Models` in Directory, name "User" → path pill shows `src/Models/User.php` and namespace field `App\Models`; confirm creates `/root/src/Models/User.php`.
  - `test_unmapped_folder_warns_but_creates`: directory `database/seeders`, name "Seed" → warning visible (`debug_selector("zenith-php-class-psr4-warning")`), Create enabled, confirm creates the file without a `namespace` line.
  - Existing `test_new_php_class_refuses_bad_and_existing_names` passes.
- Gate: as 23.2.
- Commit: `feat(zenith_templates): directory field and validation states in New PHP Class`
- Reviewers: `code-reviewer`, `security-engineer` (directory boundary), `accessibility-engineer` (error announcements).

### Chunk 23.6 — User and project templates with prompts in the dialog

- Goal: board D. File: EDIT `crates/zenith_templates/src/php_class.rs`.
- Steps:
  1. When the selected catalog row is `Origin::User` or `Origin::Project`: hide Kind, Extends, Implements and the three checkboxes; show a box `v_flex().p(px(10.)).gap(px(8.)).rounded(T::R_CARD).border_1().border_color(c.border_variant)` with header `Icon Pencil` + "Template prompts" + `Badge::new(if project { "Project template" } else { "User template" }, Tone::Info)`, then one `field(prompt.label(), TextField)` per `template.prompts` (create the `TextField`s when the row is selected; store in `prompt_fields: Vec<(String, Entity<TextField>)>`, prefilled with `prompt.default`), then the note `Label` (`T::FS_SMALL`, Placeholder): Project → `format!("Defined in .zenith/templates/{id}/manifest.json. Runs only in trusted folders.")`; User → `format!("Defined in {}/{id}/manifest.json.", template::user_dir().compact().display())`.
  2. `confirm_now` for these rows: name must pass `is_class_name` (plugin templates still name a class); variables = `template::standard_variables(name, namespace)` + each prompt value; render `template.body`; create with `resolve(.., &template.extension, ..)` and `create_file` (same as today's picker flow).
  3. Project rows only exist when `project_templates_dir` returned `Some` (trusted, local) at open: no extra trust check needed here, but add a test.
- Tests:
  - `test_project_template_prompt_is_used`: trusted FakeFs project with `.zenith/templates/larkspur-service/{manifest.json: {"name":"Larkspur Service","extension":"php","variables":[{"name":"DOMAIN","label":"Domain folder","default":"Orders"}]}, template.php: "<?php // ${DOMAIN}\nclass ${NAME} {}\n"}`; select it with ↓ ×5; type "RefundService"; confirm → file text == `"<?php // Orders\nclass RefundService {}\n"`.
  - `test_untrusted_project_templates_are_not_listed`: same files, project untrusted (use the trust setup of `test_user_and_project_templates_with_a_prompt`) → no `zenith-php-template-larkspur-service`.
- Gate: as 23.2.
- Commit: `feat(zenith_templates): user and project PHP templates with prompts in New PHP Class`
- Reviewers: `code-reviewer`, `security-engineer` (project templates are project-controlled content).

## 6. Upstream hooks

None. Files: `crates/zenith_ui/src/surface.rs`, `crates/zenith_templates/**`, `assets/keymaps/zenith.json` (fork file). Total 0/5.

## 7. Visual acceptance

`cargo run` on a Laravel app; select `app/Http/Controllers` in the project panel; run "zenith templates: new php class".

- [ ] Dialog 1040×600 (smaller window: width − 32), scrim behind, 44 px header "New PHP Class" + X.
- [ ] Left column darker (`--bg-ring`), captions in small caps grey, "PHP Class" row selected blue; user/project rows with grey tags.
- [ ] Name focused on open; Directory `app/Http/Controllers` + folder button; Namespace `App\Http\Controllers`; lock hint `Namespace from composer.json autoload.psr-4: "App\\": "app/"`.
- [ ] Kind segmented; Extends + Implements side by side; final / abstract / strict_types checkboxes; path pill with "✓ new file" in green.
- [ ] Preview column: editor background, "Preview" + path header, PHP coloured, updates while typing.
- [ ] ↓ switches to PHP Interface: title "New PHP Interface", abstract/final dim, Implements gone.
- [ ] Name "order controller": red field, message with "Try OrderController.", red pill, "Create disabled until the name is valid.", preview comment, Create dim.
- [ ] Existing name: "… already exists. Pick another name; nothing is overwritten."
- [ ] Directory `database/seeders`: amber warning + "Map folder in composer.json"; Create enabled.
- [ ] Project template row (trusted folder): prompts box with "Project template" pill and the note.
- [ ] Keyboard: Tab walks Name → Directory → folder button → Namespace → Kind → Extends → Implements → final → abstract → strict_types → Cancel → Create → X → Name; Create shows the 2 px ring (board H); Enter creates; Esc closes and focus returns to the project panel.

## 8. Risks and pitfalls

- **Unregistered action in `zenith.json`.** Removing `NextField`/`PreviousField` without changing the keymap block panics the app at startup (UI-01 D7). Change both in chunk 23.3, one commit.
- **Focus handle tracked twice.** `frame_focus` is a new handle; do not pass the Name field's handle to `DialogFrame`.
- **Typing cost.** Rendering a template is cheap, but `Buffer::set_text` re-highlights: only call it when the text changed (23.4 step 4).
- **Path boundary.** `parse_directory` and `resolve` are the only ways a path is built; never join raw input onto the worktree path.
- **Reading `self.name` inside its own update.** The `ErasedEditor` callback runs during the editor's update; only `notify` there, read texts in `render`/`refresh_preview` later (`cx.defer` if `refresh_preview` needs the field).
- **TextField height 26 vs board 28.** Accept the kit height; do not restyle per dialog.

## 9. Builder prompt (paste-ready)

```
You are a Rust/GPUI implementer on Zenith, a fork of the Zed editor.
Repo: /Users/radiustheme/GithubRepos/zed. Start from branch develop; create branch ui/23-new-php-class.
Follow UI-23-new-php-class-templates.md exactly, chunk 23.1 now (then 23.2 … 23.6, one commit each).
UI-00, UI-01 and UI-41 chunk 41.1 (or UI-22 chunk 22.1) must be merged; if DialogFrame::max_width is missing, stop and report.
Fork rules:
- New code only in crates/zenith_* and assets/keymaps/zenith.json. No upstream file edits.
- Nothing user-visible says "Zed".
- Every action named in zenith.json must stay registered (removing one without its binding panics at startup).
- Theme keys and zenith_ui::tokens only; no hex colours.
- A typed or picked path goes through parse_directory / resolve only.
- Tests are the contract: never delete, skip or weaken a test.
Before every gate:
  export CARGO_INCREMENTAL=0 DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer CARGO_TARGET_DIR=/Users/radiustheme/GithubRepos/zed/target
  df -h ~   (stop if under 30 GiB free)
Gate: cargo check -p zenith ; cargo nextest run -p <crates of the chunk> ; cargo clippy -p <crates> --tests -- -D warnings
If an API in the plan does not compile, stop and report the error and the plan line; do not invent another API.
Never push. Commit with the chunk's message using git commit --only <paths>.
Report: files changed, each gate command with its exit code, new test names, and the §7 items that need the owner's screenshot.
```

## 10. Open questions for the owner

1. **Namespace read-only?** Board assumes it; today it is editable (useful for unmapped folders). Recommend: keep editable.
2. **Enum backing type field** (string / int / none). Recommend: yes, small: add `backing: Option<&'static str>` to the spec and `${BACKING}` to the enum template; it changes the built-in `php-enum` template and its golden test, so it needs your yes.
3. **Implements as chips with automatic `use` lines.** Needs a class lookup (language server or an index). Recommend: not now; keep the comma field.
4. **strict_types on by default** (board shows it checked). A test pins today's off default. Recommend: on (most WordPress/Laravel code standards ask for it), with the golden test updated in the same commit after your yes.
5. **Sample templates** "Eloquent Observer" and "Larkspur Service" on the board are examples. Recommend: ship no extra built-ins in this plan; Laravel/WordPress template sets are plan 20 M3.
