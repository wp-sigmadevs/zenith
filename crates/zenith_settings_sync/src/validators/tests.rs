use super::*;
use settings::SettingsContent;

fn settings(text: &str) -> bool {
    validate_pulled(FileKind::Settings, text)
}

fn keymap(text: &str) -> bool {
    validate_pulled(FileKind::Keymap, text)
}

#[test]
fn settings_accept_empty_plain_and_commented_text() {
    assert!(settings(""));
    assert!(settings(r#"{"tab_size":4}"#));
    assert!(settings("// c\n{\"tab_size\":4,}"));
}

#[test]
fn settings_refuse_any_field_error_and_malformed_text() {
    assert!(!settings(r#"{"tab_size":"big"}"#));
    assert!(!settings(r#"{"macos":{"tab_size":"big"}}"#));
    assert!(!settings(r#"{"zenith":{"sync":{"debounce_seconds":"x"}}}"#));
    assert!(!settings("{"));
    assert!(!settings("[]"));
}

#[test]
fn settings_accept_an_unknown_key() {
    assert!(settings(r#"{"not_a_real_setting_xyz":1}"#));
}

#[test]
fn a_hard_settings_failure_leaves_the_next_strict_parse_strict() {
    assert!(!settings("{"));
    assert!(parse_json_with_comments::<SettingsContent>(r#"{"tab_size":"big"}"#).is_err());
}

#[test]
fn keymap_accepts_empty_and_valid_sections() {
    assert!(keymap(""));
    assert!(keymap(r#"[{"bindings":{"cmd-k":"editor::Copy"}}]"#));
    assert!(keymap(r#"[{"context":"Editor","bindings":{}}]"#));
}

#[test]
fn keymap_refuses_wrong_shapes() {
    assert!(!keymap(r#"[{"context":5,"bindings":{}}]"#));
    assert!(!keymap(r#"[{"context":null}]"#));
    assert!(!keymap(r#"{"bindings":{}}"#));
}

#[test]
fn snippets_and_themes_must_be_json_objects_and_templates_never_pass() {
    assert!(validate_pulled(
        FileKind::Snippet,
        r#"{"log":{"prefix":"l","body":"x"}}"#
    ));
    assert!(!validate_pulled(FileKind::Snippet, "[]"));
    assert!(validate_pulled(FileKind::Theme, "{}"));
    assert!(!validate_pulled(FileKind::Theme, "{"));
    assert!(!validate_pulled(FileKind::Template, "x"));
}

/// The app migrates a settings file before it parses it (`settings_store.rs`), so a pulled file
/// is valid when its migrated text is.
#[test]
fn settings_accept_a_file_that_only_loads_after_migration() {
    // V2: `gutter.git_gutter_width` moves out of the old shape.
    assert!(settings(r#"{"gutter":{"git_gutter_width":3}}"#));
}

#[test]
fn settings_guard_accept_the_old_assistant_key() {
    // V1: the old `assistant` key becomes `agent`.
    assert!(settings(
        r#"{"tab_size":4,"assistant":{"tool_permissions":{"default":"allow"}}}"#
    ));
}

#[test]
fn settings_refuse_a_file_the_migrator_fails_on() {
    // V3: `tool_permissions` of the wrong type makes the migration itself fail.
    let text = r#"{"assistant":{"always_allow_tool_actions":true,"tool_permissions":5}}"#;
    assert!(migrator::migrate_settings(text).is_err());
    assert!(!settings(text));
}

#[test]
fn settings_whitespace_only_text_is_not_an_empty_file() {
    // V4: only the truly empty string is `{}`; the app treats blank text as a parse error.
    assert!(settings(""));
    assert!(!settings("\n"));
    assert!(!settings("  "));
}
