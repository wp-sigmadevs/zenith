use super::*;
use gpui::{BorrowAppContext, TestAppContext};
use settings::{SettingsStore, ZenithSettingsContent, ZenithSyncSettingsContent};

use crate::strip::{Dropped, FieldClass, strip_settings};

fn load(text: &str) -> SyncSettings {
    let content = settings::parse_json_with_comments::<SettingsContent>(text).unwrap();
    SyncSettings::from_settings(&content)
}

fn debounce(seconds: u64) -> Duration {
    load(&format!(
        r#"{{"zenith":{{"sync":{{"debounce_seconds":{seconds}}}}}}}"#
    ))
    .debounce
}

#[test]
fn defaults_are_off_with_the_five_kinds_on() {
    let defaults = load("{}");
    assert!(!defaults.enabled);
    assert!(defaults.settings && defaults.keymap && defaults.snippets);
    assert!(defaults.themes && defaults.extensions);
    assert_eq!(defaults.debounce, Duration::from_secs(5));
}

#[test]
fn user_values_override_the_defaults() {
    let user = load(r#"{"zenith":{"sync":{"enabled":true,"keymap":false,"debounce_seconds":30}}}"#);
    assert!(user.enabled);
    assert!(!user.keymap);
    assert!(user.settings && user.snippets && user.themes && user.extensions);
    assert_eq!(user.debounce, Duration::from_secs(30));
}

#[test]
fn debounce_is_clamped_to_two_and_three_hundred_seconds() {
    assert_eq!(debounce(0), Duration::from_secs(2));
    assert_eq!(debounce(1), Duration::from_secs(2));
    assert_eq!(debounce(301), Duration::from_secs(300));
    assert_eq!(debounce(u64::MAX), Duration::from_secs(300));
}

#[test]
fn syncs_follows_the_flags_and_templates_never_sync() {
    assert!(load("{}").syncs(FileKind::Keymap));
    assert!(!load(r#"{"zenith":{"sync":{"keymap":false}}}"#).syncs(FileKind::Keymap));
    assert!(!load(r#"{"zenith":{"sync":{"templates":true}}}"#).syncs(FileKind::Template));
    assert!(!load("{}").syncs(FileKind::Template));
}

#[gpui::test]
fn the_registered_setting_follows_the_user_settings(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let store = SettingsStore::test(cx);
        cx.set_global(store);
        SyncSettings::register(cx);
        assert!(!SyncSettings::get_global(cx).enabled);
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content.zenith = Some(ZenithSettingsContent {
                    sync: Some(ZenithSyncSettingsContent {
                        enabled: Some(true),
                        ..Default::default()
                    }),
                    ..Default::default()
                });
            });
        });
        assert!(SyncSettings::get_global(cx).enabled);
    });
}

#[test]
fn the_sync_setting_is_stripped_under_its_serde_key() {
    let zenith = ZenithSettingsContent {
        sync: Some(ZenithSyncSettingsContent {
            enabled: Some(true),
            debounce_seconds: Some(9),
            ..Default::default()
        }),
        ..Default::default()
    };
    let text = serde_json::json!({ "zenith": serde_json::to_value(zenith).unwrap() }).to_string();
    let stripped = strip_settings(&text).unwrap();
    assert_eq!(
        stripped.dropped,
        vec![Dropped {
            path: "zenith.sync".to_string(),
            class: FieldClass::MachineLocal
        }]
    );
    assert!(
        !stripped.text.contains("debounce_seconds"),
        "{}",
        stripped.text
    );
}
