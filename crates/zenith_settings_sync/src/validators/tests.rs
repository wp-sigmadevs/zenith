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
