use std::path::Path;

use super::*;
use crate::backup::tests::MemFs;

fn state() -> SyncState {
    let mut state = SyncState {
        gist_id: Some("abc123".into()),
        sync_id: Some("123e4567-e89b-42d3-a456-426614174000".into()),
        login: Some("me".into()),
        user_id: Some(583231),
        generation_seen: 7,
        extensions_base: vec!["php".into()],
        extensions_ignored: vec!["toml".into()],
        ..SyncState::default()
    };
    state
        .files
        .insert("settings.json".into(), FileBase::new("{\"a\":1}"));
    state
}

#[test]
fn state_round_trips() {
    let state = state();
    assert_eq!(SyncState::from_bytes(&state.to_bytes().unwrap()), Ok(state));
    assert_eq!(SyncState::from_bytes(b"{}"), Ok(SyncState::default()));
}

#[test]
fn a_base_hash_is_the_sha256_of_its_text() {
    assert_eq!(
        sha256_hex("abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(FileBase::new("abc").base_sha256, sha256_hex("abc"));
}

#[test]
fn state_is_saved_with_mode_0600_and_holds_no_token_or_key() {
    let fs = MemFs::default();
    state().save(&fs, Path::new("/data/settings_sync")).unwrap();
    let (bytes, mode) = fs.file("/data/settings_sync/state.json").unwrap();
    assert_eq!(mode, 0o600);
    assert_eq!(fs.dir_mode("/data/settings_sync"), Some(0o700));
    let text = String::from_utf8(bytes).unwrap();
    for needle in ["ghu_", "gho_", "token", "key"] {
        assert!(!text.contains(needle), "{needle}: {text}");
    }
    // A token or key field cannot be smuggled in either.
    for extra in ["token", "key", "passphrase"] {
        let bytes = format!("{{\"{extra}\":\"x\"}}");
        assert_eq!(
            SyncState::from_bytes(bytes.as_bytes()),
            Err(StateError::Invalid)
        );
    }
}

#[test]
fn a_tampered_state_file_is_refused_not_trusted() {
    for bad in [
        r#"{"files":{"../evil":{"base_sha256":"a","base_text":"b"}}}"#,
        r#"{"files":{"/etc/passwd":{"base_sha256":"a","base_text":"b"}}}"#,
        r#"{"files":{"tasks.json":{"base_sha256":"a","base_text":"b"}}}"#,
        r#"{"extensions_base":["../x"]}"#,
        r#"{"generation_seen":-1}"#,
        r#"{"gist_id":"../../x"}"#,
        r#"{"gist_id":""}"#,
        r#"{"sync_id":"not-a-uuid"}"#,
        r#"{"login":"me/../x"}"#,
        r#"{"login":""}"#,
        // A base whose hash is not the hash of its text.
        r#"{"files":{"settings.json":{"base_sha256":"00","base_text":"{}"}}}"#,
        "not json",
        "",
    ] {
        assert_eq!(
            SyncState::from_bytes(bad.as_bytes()),
            Err(StateError::Invalid),
            "{bad}"
        );
    }
    let huge = vec![b' '; MAX_STATE_BYTES + 1];
    assert_eq!(SyncState::from_bytes(&huge), Err(StateError::TooLarge));
}

#[test]
fn load_reads_back_what_save_wrote_and_none_when_absent() {
    let fs = MemFs::default();
    let dir = Path::new("/data/settings_sync");
    assert_eq!(SyncState::load(&fs, dir), Ok(None));
    fs.write_private(&dir.join(STATE_FILE), b"x").unwrap();
    assert_eq!(SyncState::load(&fs, dir), Err(StateError::Invalid));
    let state = state();
    state.save(&fs, dir).unwrap();
    assert_eq!(SyncState::load(&fs, dir), Ok(Some(state)));
}

#[test]
fn login_rule_is_one() {
    let long = "a".repeat(39);
    let too_long = "a".repeat(40);
    let accepted = ["octo-cat", "a", long.as_str(), "-a"];
    let refused = [
        "",
        too_long.as_str(),
        "octo_cat",
        "mona-cat_octo",
        "a b",
        "a/b",
        "é",
        "octo-cat\n",
    ];
    for login in accepted {
        let json = serde_json::json!({ "login": login }).to_string();
        assert!(crate::github::valid_login(login), "valid_login {login:?}");
        assert!(
            SyncState::from_bytes(json.as_bytes()).is_ok(),
            "from_bytes {login:?}"
        );
    }
    for login in refused {
        let json = serde_json::json!({ "login": login }).to_string();
        assert!(!crate::github::valid_login(login), "valid_login {login:?}");
        assert_eq!(
            SyncState::from_bytes(json.as_bytes()),
            Err(StateError::Invalid),
            "from_bytes {login:?}"
        );
    }
}

#[test]
fn full_link_needs_an_owner_id() {
    let linked = r#"{"gist_id":"aa5a315d61ae9438b18d","sync_id":"0b1c2d3e-4f50-4162-8394-a5b6c7d8e9f0","login":"octo-cat","generation_seen":3}"#;
    assert_eq!(
        SyncState::from_bytes(linked.as_bytes()),
        Err(StateError::Invalid)
    );
    assert_eq!(
        SyncState::from_bytes(br#"{"user_id":-1}"#),
        Err(StateError::Invalid)
    );
    assert!(SyncState::from_bytes(br#"{"gist_id":"aa5a315d61ae9438b18d"}"#).is_ok());
    let with_id = linked.replace(
        r#""login":"octo-cat","#,
        r#""login":"octo-cat","user_id":583231,"#,
    );
    let state = SyncState::from_bytes(with_id.as_bytes()).expect("a full link with an owner id");
    assert_eq!(state.user_id, Some(583231));
}

#[test]
fn the_extension_base_holds_400_ids_and_the_ignore_list_200() {
    let ids = |count: usize| -> Vec<String> { (0..count).map(|n| format!("e{n:03}")).collect() };
    let with = |base: usize, ignored: usize| SyncState {
        extensions_base: ids(base),
        extensions_ignored: ids(ignored),
        ..SyncState::default()
    };
    for (base, ignored, ok) in [
        (400, 200, true),
        (401, 0, false),
        (0, 201, false),
        (200, 200, true),
    ] {
        let bytes = with(base, ignored).to_bytes().unwrap();
        assert_eq!(
            SyncState::from_bytes(&bytes).is_ok(),
            ok,
            "base {base}, ignored {ignored}"
        );
    }
}
