//! Rows of 56.7a: the extensions list inside a run. The planner's own rows are in
//! `extensions/tests.rs`.
use std::{collections::BTreeSet, fs, sync::Arc};

use gpui::TestAppContext;
use zeroize::Zeroizing;

use super::*;
use crate::{
    SyncSettings,
    github::{GithubClient, GithubToken, Transport},
    open,
    test_support::{
        G, KEY, P, STATE, TOKEN, U, World, all_kinds, bases, remote, remote_raw,
        remote_with_extensions,
    },
};

const OLD: &str = r#"{"theme":"A"}"#;
const NEW: &str = r#"{"theme":"B"}"#;

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|id| (*id).to_string()).collect()
}

fn set(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|id| (*id).to_string()).collect()
}

fn here(installed: &[&str]) -> LocalExtensions {
    LocalExtensions {
        installed: set(installed),
        ..LocalExtensions::default()
    }
}

/// `files_state` (the state text with its file bases) with these extension lists.
fn state_with(files_state: &str, base: &[&str], ignored: &[&str]) -> String {
    let mut state = SyncState::from_bytes(files_state.as_bytes()).unwrap();
    state.extensions_base = ids(base);
    state.extensions_ignored = ids(ignored);
    String::from_utf8(state.to_bytes().unwrap()).unwrap()
}

fn no_extensions() -> SyncSettings {
    SyncSettings {
        extensions: false,
        ..all_kinds()
    }
}

/// One whole run, as `SettingsSync::start_run` makes it, but with the extensions of this Mac given
/// by the test. Returns the result and the requests the run made (the sign-in `GET /user` left
/// out).
async fn drive(
    cx: &mut TestAppContext,
    world: &World,
    state: &str,
    extensions: Option<LocalExtensions>,
) -> (Result<RunDone, RunError>, Vec<String>) {
    let transport = Arc::new(Transport::new(world.deps.http.clone(), cx.executor()));
    let client = GithubClient::connect(transport, GithubToken::parse(TOKEN).unwrap())
        .await
        .unwrap();
    assert_eq!(world.events().last().map(String::as_str), Some(U));
    let from = world.events().len();
    let state = SyncState::from_bytes(state.as_bytes()).unwrap();
    let mut async_cx = cx.to_async();
    let result = run(
        &world.deps,
        &client,
        state,
        Zeroizing::new(KEY),
        all_kinds(),
        Arc::default(),
        RunAnswers::default(),
        Arc::default(),
        Arc::default(),
        extensions,
        &mut async_cx,
    )
    .await;
    (result, world.events()[from..].to_vec())
}

fn pass_job(
    world: &World,
    state: &str,
    remote: Envelope,
    settings: SyncSettings,
    extensions: Option<LocalExtensions>,
) -> PassJob {
    PassJob {
        config_dir: world.config.clone(),
        backups_fs: world.deps.state_fs.clone(),
        backups_root: world.deps.state_dir.join("backups"),
        now: world.deps.clock.utc(),
        machine: world.deps.machine.clone(),
        settings,
        key: Zeroizing::new(KEY),
        state: SyncState::from_bytes(state.as_bytes()).unwrap(),
        remote,
        cancel: Arc::default(),
        answers: RunAnswers::default(),
        extensions,
        opened: Arc::default(),
    }
}

fn sent_extensions(next: &Envelope) -> Vec<String> {
    let plain = open(&KEY, next).unwrap();
    parse_payload(&plain).unwrap().extensions().to_vec()
}

#[gpui::test]
async fn an_id_installed_here_is_sent_and_saved_after_the_patch(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote_with_extensions(&[], &["php"], 3));
    let state = state_with(STATE, &["php"], &[]);
    let (result, events) = drive(cx, &world, &state, Some(here(&["blade", "php"]))).await;
    let done = result.unwrap();

    assert_eq!(events, [G, G, P]);
    assert!(done.report.pushed);
    assert_eq!(
        world.stored_payload().extensions(),
        ["blade".to_string(), "php".to_string()]
    );
    assert_eq!(world.stored_envelope().generation, 4);
    let saved = world.saved_state().unwrap();
    assert_eq!(saved.extensions_base, ids(&["blade", "php"]));
    assert_eq!(saved.generation_seen, 4);
    assert_eq!(done.state.extensions_base, ids(&["blade", "php"]));
}

#[gpui::test]
async fn the_pass_keeps_the_new_base_out_of_work_until_the_patch(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let state = state_with(STATE, &["php"], &[]);
    let pass = pass_job(
        &world,
        &state,
        remote_with_extensions(&[], &["php"], 3),
        all_kinds(),
        Some(here(&["blade", "php"])),
    )
    .run()
    .unwrap();

    assert_eq!(pass.work.extensions_base, ids(&["php"]));
    assert_eq!(pass.ext_plan.base, ids(&["blade", "php"]));
    assert_eq!(
        sent_extensions(&pass.next.expect("the list changed, so a payload is sent")),
        ids(&["blade", "php"])
    );
}

#[gpui::test]
async fn a_lost_race_keeps_this_macs_new_ids(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote_with_extensions(&[], &["php"], 3));
    world.queue_other_writes(vec![remote_with_extensions(&[], &["php", "toml"], 4)]);
    let state = state_with(STATE, &["php"], &[]);
    let (result, events) = drive(cx, &world, &state, Some(here(&["blade", "php"]))).await;
    let done = result.unwrap();

    assert_eq!(events.iter().filter(|event| *event == P).count(), 1);
    assert_eq!(
        world.stored_payload().extensions(),
        ["blade".to_string(), "php".to_string(), "toml".to_string()]
    );
    assert_eq!(world.stored_envelope().generation, 5);
    assert_eq!(done.report.extension_offers, ids(&["toml"]));
    let saved = world.saved_state().unwrap();
    assert_eq!(saved.extensions_base, ids(&["blade", "php"]));
    assert_eq!(saved.generation_seen, 5);
}

#[gpui::test]
async fn nothing_to_send_is_one_get_and_no_patch(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote_with_extensions(&[], &["php"], 3));
    let state = state_with(STATE, &["php"], &[]);
    let (result, events) = drive(cx, &world, &state, Some(here(&["php"]))).await;
    let done = result.unwrap();

    assert_eq!(events, [G]);
    assert!(!done.report.pushed);
    assert_eq!(done.report.extension_offers, Vec::<String>::new());
    assert_eq!(world.saved_state().unwrap().extensions_base, ids(&["php"]));
}

#[gpui::test]
async fn a_join_saves_the_base_and_the_ignores_without_a_patch(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote_with_extensions(&[], &["php", "toml"], 3));
    let mut local = here(&["php"]);
    local.ignore = ids(&["toml"]);
    let (result, events) = drive(cx, &world, STATE, Some(local)).await;
    let done = result.unwrap();

    assert_eq!(events, [G]);
    assert_eq!(done.report.extension_offers, Vec::<String>::new());
    let saved = world.saved_state().unwrap();
    assert_eq!(saved.extensions_base, ids(&["php"]));
    assert_eq!(saved.extensions_ignored, ids(&["toml"]));
}

#[gpui::test]
async fn offers_and_a_skip_reach_the_report(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote_with_extensions(&[], &["blade", "php", "toml"], 3));
    let (result, _) = drive(cx, &world, STATE, Some(here(&["php"]))).await;
    let done = result.unwrap();
    assert_eq!(done.report.extension_offers, ids(&["blade", "toml"]));
    assert_eq!(done.report.extension_skip, None);
    // Offers never change the status: nothing here is a conflict or a prompt.
    assert!(!done.report.pushed);

    let world = World::new(cx);
    world.set_remote(&remote_with_extensions(&[], &["blade"], 3));
    let many: BTreeSet<String> = (0..201).map(|n| format!("e{n:03}")).collect();
    let local = LocalExtensions {
        installed: many,
        ..LocalExtensions::default()
    };
    let (result, events) = drive(cx, &world, STATE, Some(local)).await;
    let done = result.unwrap();
    assert_eq!(events, [G]);
    assert_eq!(done.report.extension_skip, Some(ExtSkip::TooManyHere));
    assert_eq!(done.report.extension_offers, Vec::<String>::new());
    assert_eq!(done.state.extensions_base, Vec::<String>::new());
}

#[gpui::test]
async fn a_bad_remote_list_refuses_the_whole_payload(cx: &mut TestAppContext) {
    let too_many: Vec<String> = (0..201).map(|n| format!("e{n:03}")).collect();
    let lists = [
        serde_json::json!(["../evil"]),
        serde_json::json!(["PHP"]),
        serde_json::json!(["php", "php"]),
        serde_json::json!(["é"]),
        serde_json::json!(["php\u{200b}"]),
        serde_json::json!(["ｐｈｐ"]),
        serde_json::json!(["p\u{202e}hp"]),
        serde_json::json!(too_many),
        serde_json::json!([{"id": "php"}]),
    ];
    for list in lists {
        let world = World::new(cx);
        let raw = serde_json::json!({
            "written_at": "2026-12-15T10:00:00Z",
            "machine": "00000000",
            "files": {},
            "extensions": list,
        });
        world.set_remote(&remote_raw(raw.to_string().as_bytes(), 3));
        world.store_state(STATE);
        let before = world.fs.get(&world.state_path());
        let (result, events) = drive(cx, &world, STATE, Some(here(&["php", "x"]))).await;

        let Err(error) = result else {
            panic!("{list} was accepted");
        };
        assert!(matches!(error, RunError::RemoteInvalid), "{list}");
        assert!(matches!(
            error.status(world.deps.clock.as_ref()),
            Status::Failed(Failure::RemoteInvalid)
        ));
        assert_eq!(events, [G], "{list}");
        assert_eq!(world.fs.get(&world.state_path()), before, "{list}");
        assert_eq!(fs::read_dir(&world.config).unwrap().count(), 0, "{list}");
    }
}

#[gpui::test]
async fn a_refused_rollback_leaves_the_list_alone(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote_with_extensions(&[], &["evil"], 2));
    world.store_state(STATE);
    let before = world.fs.get(&world.state_path());
    let (result, events) = drive(cx, &world, STATE, Some(here(&["php"]))).await;

    assert!(matches!(result, Err(RunError::Rollback(..))));
    assert_eq!(events, [G]);
    assert_eq!(world.fs.get(&world.state_path()), before);
}

#[gpui::test]
async fn kind_off_copies_the_remote_list_unchanged(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.write_config("settings.json", NEW);
    let state = state_with(&bases(&[("settings.json", OLD)]), &["b"], &["c"]);
    let envelope = remote_with_extensions(&[("settings.json", OLD)], &["php", "blade"], 3);
    let pass = pass_job(
        &world,
        &state,
        envelope,
        no_extensions(),
        Some(here(&["php", "x"])),
    )
    .run()
    .unwrap();

    assert_eq!(
        sent_extensions(&pass.next.expect("settings.json is pushed")),
        ids(&["php", "blade"])
    );
    assert_eq!(pass.ext_plan.base, ids(&["b"]));
    assert_eq!(pass.ext_plan.ignored, ids(&["c"]));
    assert_eq!(pass.report.extension_offers, Vec::<String>::new());
    assert_eq!(pass.report.extension_skip, None);
}

#[gpui::test]
async fn an_id_this_mac_keeps_to_itself_is_never_sent(cx: &mut TestAppContext) {
    let world = World::new(cx);
    world.set_remote(&remote(&[("settings.json", OLD)], 3));
    world.write_config("settings.json", NEW);
    let state = state_with(&bases(&[("settings.json", OLD)]), &["php"], &[]);
    let mut local = here(&["php"]);
    local.other = set(&["my-dev"]);
    let (result, events) = drive(cx, &world, &state, Some(local)).await;
    result.unwrap();

    assert_eq!(events, [G, G, P]);
    let payload = world.stored_payload();
    assert_eq!(payload.extensions(), ["php".to_string()]);
    assert!(!serde_json::to_string(&payload).unwrap().contains("my-dev"));
    let saved = world.saved_state().unwrap();
    assert_eq!(saved.extensions_base, ids(&["php"]));
}
