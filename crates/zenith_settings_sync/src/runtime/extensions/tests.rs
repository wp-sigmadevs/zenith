//! Rows R1-R19 of 56.7b: the extensions inside the session. The store is `FakeHost`; no test
//! creates a real one. A run that pushes makes the requests `G, G, P` (fetch, the fresh check
//! and the write), one that does not makes `G`.
use std::{cell::Cell, collections::BTreeSet, rc::Rc, time::Duration};

use extension_host::ExtensionOperation;
use gpui::{Entity, TestAppContext};

use super::*;
use crate::{
    extensions::ExtSkip,
    state::SyncState,
    test_support::{
        Answer, FakeHost, G, P, STATE, World, configure, configure_with, remote_with_extensions,
        start,
    },
};

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|id| (*id).to_string()).collect()
}

fn set(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|id| (*id).to_string()).collect()
}

/// `STATE` with these extension lists.
fn state_with(base: &[&str], ignored: &[&str]) -> String {
    let mut state = SyncState::from_bytes(STATE.as_bytes()).unwrap();
    state.extensions_base = ids(base);
    state.extensions_ignored = ids(ignored);
    String::from_utf8(state.to_bytes().unwrap()).unwrap()
}

/// A store whose index holds these ids.
fn host_with(index: &[&str]) -> Rc<FakeHost> {
    let host = Rc::new(FakeHost::default());
    for id in index {
        host.set_installed(id, false);
    }
    host
}

/// Stores the session, starts it and (before the load runs) gives it the store. A watched world
/// makes its startup run here too.
fn ready(
    cx: &mut TestAppContext,
    world: &World,
    state: &str,
    host: Option<&Rc<FakeHost>>,
) -> Entity<SettingsSync> {
    world.store_state(state);
    world.store_token();
    world.store_key();
    let sync = start(cx, world, true);
    if let Some(host) = host {
        use_host(cx, &sync, host);
    }
    cx.run_until_parked();
    sync
}

fn use_host(cx: &mut TestAppContext, sync: &Entity<SettingsSync>, host: &Rc<FakeHost>) {
    let host = host.clone();
    sync.update(cx, |sync, _| sync.set_extension_host(host));
}

fn go(cx: &mut TestAppContext, sync: &Entity<SettingsSync>) {
    sync.update(cx, |sync, cx| sync.start_run(Trigger::Now, cx));
    cx.run_until_parked();
}

/// Moves the executor clock and lets everything that became due run.
fn advance(cx: &mut TestAppContext, millis: u64) {
    cx.executor().advance_clock(Duration::from_millis(millis));
    cx.run_until_parked();
}

/// The requests after the load (state, token, user, key).
fn after_ready(world: &World) -> Vec<String> {
    world.events()[4..].to_vec()
}

fn event(cx: &mut TestAppContext, sync: &Entity<SettingsSync>, event: ExtEvent) {
    sync.update(cx, |sync, cx| sync.extension_event(event, cx));
}

fn uninstalled(cx: &mut TestAppContext, sync: &Entity<SettingsSync>, id: &str) {
    event(cx, sync, ExtEvent::Uninstalled(id.to_string()));
}

fn ignore(cx: &mut TestAppContext, sync: &Entity<SettingsSync>, list: &[&str]) {
    let list = ids(list);
    sync.update(cx, |sync, cx| sync.ignore_extensions(&list, cx));
}

fn snooze(cx: &mut TestAppContext, sync: &Entity<SettingsSync>, list: &[&str]) {
    let list = ids(list);
    sync.update(cx, |sync, cx| sync.snooze_extensions(&list, cx));
}

fn install(
    cx: &mut TestAppContext,
    sync: &Entity<SettingsSync>,
    shown: &[&str],
    chosen: &[&str],
) -> usize {
    let (shown, chosen) = (ids(shown), ids(chosen));
    sync.update(cx, |sync, cx| sync.install_extensions(&shown, &chosen, cx))
}

fn pending(cx: &TestAppContext, sync: &Entity<SettingsSync>) -> Vec<String> {
    sync.read_with(cx, |sync, cx| sync.pending_extensions(cx))
}

fn offers(cx: &TestAppContext, sync: &Entity<SettingsSync>) -> Vec<String> {
    sync.read_with(cx, |sync, _| {
        sync.last_run().map(|run| run.extension_offers.clone())
    })
    .unwrap_or_default()
}

fn skip(cx: &TestAppContext, sync: &Entity<SettingsSync>) -> Option<ExtSkip> {
    sync.read_with(cx, |sync, _| {
        sync.last_run().and_then(|run| run.extension_skip)
    })
}

fn memory_uninstalled(cx: &TestAppContext, sync: &Entity<SettingsSync>) -> BTreeSet<String> {
    sync.read_with(cx, |sync, _| sync.extension_memory().uninstalled.clone())
}

fn memory_ignore(cx: &TestAppContext, sync: &Entity<SettingsSync>) -> Vec<String> {
    sync.read_with(cx, |sync, _| sync.extension_memory().ignore.clone())
}

fn saved_base(world: &World) -> Vec<String> {
    world.saved_state().unwrap().extensions_base
}

fn saved_ignored(world: &World) -> Vec<String> {
    world.saved_state().unwrap().extensions_ignored
}

/// The extensions list in the gist.
fn listed(world: &World) -> Vec<String> {
    world.stored_payload().extensions().to_vec()
}

fn world_with(cx: &TestAppContext, list: &[&str]) -> World {
    let world = World::new(cx);
    world.set_remote(&remote_with_extensions(&[], list, 3));
    world
}

fn many(count: usize) -> Rc<FakeHost> {
    let host = Rc::new(FakeHost::default());
    for n in 0..count {
        host.set_installed(&format!("e{n:03}"), false);
    }
    host
}

#[gpui::test]
async fn no_store_passes_none(cx: &mut TestAppContext) {
    let world = world_with(cx, &["a"]);
    let sync = ready(cx, &world, &state_with(&[], &[]), None);
    go(cx, &sync);

    assert_eq!(after_ready(&world), [G]);
    assert_eq!(offers(cx, &sync), Vec::<String>::new());
    assert_eq!(saved_base(&world), Vec::<String>::new());
}

#[gpui::test]
async fn a_loading_store_passes_none_then_updated_runs_once(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    world.set_remote(&remote_with_extensions(&[], &[], 3));
    let host = host_with(&[]);
    host.set_reloading(true);
    let sync = ready(cx, &world, &state_with(&["php"], &[]), Some(&host));
    assert_eq!(after_ready(&world), [G]);
    assert_eq!(saved_base(&world), ids(&["php"]));

    host.set_reloading(false);
    event(cx, &sync, ExtEvent::Updated);
    event(cx, &sync, ExtEvent::Updated);
    advance(cx, 6_000);
    assert_eq!(after_ready(&world), [G, G]);

    // The store is ready now: another `Updated` asks for nothing.
    event(cx, &sync, ExtEvent::Updated);
    advance(cx, 6_000);
    assert_eq!(after_ready(&world), [G, G]);
}

#[gpui::test]
async fn a_dev_extension_is_never_pushed(cx: &mut TestAppContext) {
    let world = world_with(cx, &[]);
    let host = host_with(&["php"]);
    host.set_installed("devx", true);
    let sync = ready(cx, &world, &state_with(&[], &[]), Some(&host));
    go(cx, &sync);

    assert_eq!(after_ready(&world), [G, G, P]);
    assert_eq!(listed(&world), ids(&["php"]));
    assert_eq!(saved_base(&world), ids(&["php"]));
}

#[gpui::test]
async fn installing_is_not_offered_and_upgrading_is_kept(cx: &mut TestAppContext) {
    let world = world_with(cx, &["a"]);
    let host = host_with(&["php"]);
    host.set_operation("a", ExtensionOperation::Install);
    host.set_operation("php", ExtensionOperation::Upgrade);
    let sync = ready(cx, &world, &state_with(&["php"], &[]), Some(&host));
    go(cx, &sync);

    assert_eq!(after_ready(&world), [G]);
    assert_eq!(offers(cx, &sync), Vec::<String>::new());
    assert_eq!(saved_base(&world), ids(&["php"]));
}

#[gpui::test]
async fn an_uninstall_records_d_and_runs(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    world.set_remote(&remote_with_extensions(&[], &["php"], 3));
    let host = host_with(&[]);
    let sync = ready(cx, &world, &state_with(&["php"], &[]), Some(&host));
    assert_eq!(after_ready(&world), [G]);

    uninstalled(cx, &sync, "php");
    assert_eq!(memory_uninstalled(cx, &sync), set(&["php"]));
    advance(cx, 6_000);
    assert_eq!(after_ready(&world), [G, G, G, P]);
    assert_eq!(listed(&world), Vec::<String>::new());
    assert_eq!(memory_uninstalled(cx, &sync), BTreeSet::new());
}

#[gpui::test]
async fn off_kind_off_or_bad_id_records_nothing(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    world.set_remote(&remote_with_extensions(&[], &["php"], 3));
    let host = host_with(&[]);
    let sync = ready(cx, &world, &state_with(&["php"], &[]), Some(&host));
    assert_eq!(after_ready(&world), [G]);

    // A bad id.
    uninstalled(cx, &sync, "../x");
    advance(cx, 6_000);
    assert_eq!(memory_uninstalled(cx, &sync), BTreeSet::new());
    assert_eq!(after_ready(&world), [G]);

    // The extensions kind is off.
    configure_with(cx, |sync| sync.extensions = Some(false));
    uninstalled(cx, &sync, "php");
    advance(cx, 6_000);
    assert_eq!(memory_uninstalled(cx, &sync), BTreeSet::new());
    assert_eq!(after_ready(&world), [G]);

    // Sync is off.
    configure(cx, Some(false), None);
    uninstalled(cx, &sync, "php");
    advance(cx, 6_000);
    assert_eq!(memory_uninstalled(cx, &sync), BTreeSet::new());
    assert_eq!(after_ready(&world), [G]);
}

#[gpui::test]
async fn an_install_event_skips_the_echo_check(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    world.set_remote(&remote_with_extensions(&[], &["php"], 3));
    let host = host_with(&[]);
    let sync = ready(cx, &world, &state_with(&[], &[]), Some(&host));
    assert_eq!(after_ready(&world), [G]);

    host.set_installed("blade", false);
    event(cx, &sync, ExtEvent::Installed("blade".to_string()));
    advance(cx, 6_000);
    assert_eq!(after_ready(&world), [G, G, G, P]);
    assert_eq!(listed(&world), ids(&["blade", "php"]));
}

#[gpui::test]
async fn a_skipped_run_keeps_d(cx: &mut TestAppContext) {
    let world = world_with(cx, &["php"]);
    let sync = ready(cx, &world, &state_with(&["php"], &[]), Some(&many(201)));
    uninstalled(cx, &sync, "php");

    go(cx, &sync);
    assert_eq!(skip(cx, &sync), Some(ExtSkip::TooManyHere));
    assert_eq!(listed(&world), ids(&["php"]));
    assert_eq!(memory_uninstalled(cx, &sync), set(&["php"]));

    use_host(cx, &sync, &host_with(&[]));
    go(cx, &sync);
    assert_eq!(listed(&world), Vec::<String>::new());
    assert_eq!(memory_uninstalled(cx, &sync), BTreeSet::new());
}

#[gpui::test]
async fn d_clears_only_what_the_run_removed(cx: &mut TestAppContext) {
    let world = world_with(cx, &["blade", "php", "zz"]);
    let sync = ready(
        cx,
        &world,
        &state_with(&["blade", "php"], &[]),
        Some(&host_with(&[])),
    );
    uninstalled(cx, &sync, "php");
    uninstalled(cx, &sync, "zz");

    world.slow_next_get(Duration::from_secs(10));
    sync.update(cx, |sync, cx| sync.start_run(Trigger::Now, cx));
    cx.run_until_parked();
    uninstalled(cx, &sync, "blade");
    advance(cx, 11_000);
    assert_eq!(listed(&world), ids(&["blade", "zz"]));
    assert_eq!(memory_uninstalled(cx, &sync), set(&["blade", "zz"]));

    go(cx, &sync);
    assert_eq!(listed(&world), ids(&["zz"]));
    assert_eq!(memory_uninstalled(cx, &sync), set(&["zz"]));
    assert_eq!(offers(cx, &sync), Vec::<String>::new());
}

#[gpui::test]
async fn d_survives_a_reload(cx: &mut TestAppContext) {
    let world = world_with(cx, &["php"]);
    let sync = ready(
        cx,
        &world,
        &state_with(&["php"], &[]),
        Some(&host_with(&[])),
    );
    uninstalled(cx, &sync, "php");

    sync.update(cx, |sync, cx| sync.retry(cx));
    cx.run_until_parked();
    go(cx, &sync);
    assert_eq!(listed(&world), Vec::<String>::new());
}

#[gpui::test]
async fn a_switch_off_drops_every_answer(cx: &mut TestAppContext) {
    let world = world_with(cx, &["php"]);
    let sync = ready(
        cx,
        &world,
        &state_with(&["php"], &[]),
        Some(&host_with(&[])),
    );
    uninstalled(cx, &sync, "php");
    snooze(cx, &sync, &["a"]);
    ignore(cx, &sync, &["b"]);
    assert_eq!(memory_uninstalled(cx, &sync), set(&["php"]));
    assert_eq!(memory_ignore(cx, &sync), ids(&["b"]));

    configure(cx, Some(false), None);
    configure(cx, Some(true), None);
    cx.run_until_parked();
    sync.read_with(cx, |sync, _| {
        let memory = sync.extension_memory();
        assert_eq!(memory.uninstalled, BTreeSet::new());
        assert_eq!(memory.snoozed, BTreeSet::new());
        assert_eq!(memory.ignore, Vec::<String>::new());
    });
    go(cx, &sync);
    assert_eq!(listed(&world), ids(&["php"]));
}

#[gpui::test]
async fn skipped_or_none_runs_keep_pending_ignores(cx: &mut TestAppContext) {
    let world = world_with(cx, &["a"]);
    let host = host_with(&[]);
    let sync = ready(cx, &world, &state_with(&[], &[]), Some(&host));
    go(cx, &sync);
    assert_eq!(offers(cx, &sync), ids(&["a"]));
    ignore(cx, &sync, &["a"]);

    // 201 ids here: the list is left alone.
    use_host(cx, &sync, &many(201));
    go(cx, &sync);
    assert_eq!(saved_ignored(&world), Vec::<String>::new());
    assert_eq!(memory_ignore(cx, &sync), ids(&["a"]));

    // The store is loading.
    let loading = host_with(&[]);
    loading.set_reloading(true);
    use_host(cx, &sync, &loading);
    go(cx, &sync);
    assert_eq!(saved_ignored(&world), Vec::<String>::new());
    assert_eq!(memory_ignore(cx, &sync), ids(&["a"]));

    // The extensions kind is off.
    use_host(cx, &sync, &host);
    configure_with(cx, |sync| sync.extensions = Some(false));
    go(cx, &sync);
    assert_eq!(saved_ignored(&world), Vec::<String>::new());
    assert_eq!(memory_ignore(cx, &sync), ids(&["a"]));

    configure_with(cx, |_| {});
    go(cx, &sync);
    assert_eq!(saved_ignored(&world), ids(&["a"]));
    assert_eq!(memory_ignore(cx, &sync), Vec::<String>::new());
}

#[gpui::test]
async fn a_failed_patch_keeps_pending_ignores(cx: &mut TestAppContext) {
    let world = world_with(cx, &["a"]);
    let host = host_with(&[]);
    let sync = ready(cx, &world, &state_with(&[], &[]), Some(&host));
    go(cx, &sync);
    ignore(cx, &sync, &["a"]);

    host.set_installed("blade", false);
    world.fault_next_patch(Answer::status(500), false);
    go(cx, &sync);
    assert_eq!(memory_ignore(cx, &sync), ids(&["a"]));
    assert_eq!(saved_ignored(&world), Vec::<String>::new());

    go(cx, &sync);
    assert_eq!(saved_ignored(&world), ids(&["a"]));
    assert_eq!(memory_ignore(cx, &sync), Vec::<String>::new());
}

#[gpui::test]
async fn an_ignore_answered_mid_run_stays_pending(cx: &mut TestAppContext) {
    let world = world_with(cx, &["a", "b"]);
    let sync = ready(cx, &world, &state_with(&[], &[]), Some(&host_with(&[])));
    go(cx, &sync);
    assert_eq!(offers(cx, &sync), ids(&["a", "b"]));
    ignore(cx, &sync, &["a"]);

    world.slow_next_get(Duration::from_secs(10));
    sync.update(cx, |sync, cx| sync.start_run(Trigger::Now, cx));
    cx.run_until_parked();
    ignore(cx, &sync, &["b"]);
    advance(cx, 11_000);
    assert_eq!(saved_ignored(&world), ids(&["a"]));
    assert_eq!(memory_ignore(cx, &sync), ids(&["b"]));
}

#[gpui::test]
async fn pending_is_offers_minus_answers_and_live_store(cx: &mut TestAppContext) {
    let world = world_with(cx, &["a", "b", "c", "d", "e"]);
    let host = host_with(&[]);
    let sync = ready(cx, &world, &state_with(&[], &[]), Some(&host));
    go(cx, &sync);
    assert_eq!(pending(cx, &sync), ids(&["a", "b", "c", "d", "e"]));

    host.set_installed("b", false);
    host.set_operation("c", ExtensionOperation::Install);
    snooze(cx, &sync, &["d"]);
    ignore(cx, &sync, &["e"]);
    assert_eq!(pending(cx, &sync), ids(&["a"]));
}

#[gpui::test]
async fn a_batch_starts_at_once_and_one_failure_is_alone(cx: &mut TestAppContext) {
    let world = world_with(cx, &["a", "b", "c"]);
    let host = host_with(&[]);
    let sync = ready(cx, &world, &state_with(&[], &[]), Some(&host));
    go(cx, &sync);
    assert_eq!(pending(cx, &sync), ids(&["a", "b", "c"]));

    assert_eq!(install(cx, &sync, &["a", "b", "c"], &["a", "b", "c"]), 3);
    assert_eq!(host.calls(), ids(&["a", "b", "c"]));
    assert_eq!(
        sync.read_with(cx, |sync, _| sync.extensions_installing()),
        ids(&["a", "b", "c"])
    );

    host.finish("a", true);
    host.finish("b", false);
    host.finish("c", true);
    sync.update(cx, |sync, cx| sync.extensions_changed(cx));
    assert_eq!(
        sync.read_with(cx, |sync, _| sync.extensions_installing()),
        Vec::<String>::new()
    );
    assert_eq!(
        sync.read_with(cx, |sync, _| sync.extension_install_failures()),
        ids(&["b"])
    );
    assert_eq!(pending(cx, &sync), ids(&["b"]));
}

#[gpui::test]
async fn a_url_that_cannot_be_built_fails_at_once(cx: &mut TestAppContext) {
    let world = world_with(cx, &["a", "b"]);
    let host = host_with(&[]);
    host.refuse_url("b");
    let sync = ready(cx, &world, &state_with(&[], &[]), Some(&host));
    go(cx, &sync);

    assert_eq!(install(cx, &sync, &["a", "b"], &["a", "b"]), 1);
    assert_eq!(
        sync.read_with(cx, |sync, _| sync.extension_install_failures()),
        ids(&["b"])
    );
    assert_eq!(
        sync.read_with(cx, |sync, _| sync.extensions_installing()),
        ids(&["a"])
    );
}

#[gpui::test]
async fn install_takes_only_shown_pending_ticked_ids(cx: &mut TestAppContext) {
    let world = world_with(cx, &["a", "b"]);
    let host = host_with(&[]);
    let sync = ready(cx, &world, &state_with(&[], &[]), Some(&host));
    go(cx, &sync);

    assert_eq!(
        install(cx, &sync, &["a", "b", "../x"], &["a", "a", "../x", "zz"]),
        1
    );
    assert_eq!(host.calls(), ids(&["a"]));
    assert_eq!(pending(cx, &sync), Vec::<String>::new());
}

#[gpui::test]
async fn ignore_hides_at_once_and_the_next_run_saves_it(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    world.set_remote(&remote_with_extensions(&[], &["a"], 3));
    let host = host_with(&[]);
    let sync = ready(cx, &world, &state_with(&[], &[]), Some(&host));
    assert_eq!(after_ready(&world), [G]);
    assert_eq!(pending(cx, &sync), ids(&["a"]));

    ignore(cx, &sync, &["a"]);
    assert_eq!(pending(cx, &sync), Vec::<String>::new());
    advance(cx, 6_000);
    assert_eq!(after_ready(&world), [G, G]);
    assert_eq!(saved_ignored(&world), ids(&["a"]));
}

#[gpui::test]
async fn answers_need_a_store_and_sync_on(cx: &mut TestAppContext) {
    // No store.
    let world = world_with(cx, &["a"]);
    let sync = ready(cx, &world, &state_with(&[], &[]), None);
    go(cx, &sync);
    assert_eq!(offers(cx, &sync), Vec::<String>::new());
    assert_eq!(pending(cx, &sync), Vec::<String>::new());
    assert_eq!(install(cx, &sync, &["a"], &["a"]), 0);

    // A store, with the extensions kind and then sync switched off.
    let host = host_with(&[]);
    use_host(cx, &sync, &host);
    go(cx, &sync);
    assert_eq!(pending(cx, &sync), ids(&["a"]));
    configure_with(cx, |sync| sync.extensions = Some(false));
    assert_eq!(pending(cx, &sync), Vec::<String>::new());
    assert_eq!(install(cx, &sync, &["a"], &["a"]), 0);
    configure(cx, Some(false), None);
    assert_eq!(pending(cx, &sync), Vec::<String>::new());
    assert_eq!(install(cx, &sync, &["a"], &["a"]), 0);
    assert_eq!(host.calls(), Vec::<String>::new());
}

#[gpui::test]
async fn updated_while_reloading_asks_for_nothing_and_ready_asks_once(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    world.set_remote(&remote_with_extensions(&[], &[], 3));
    let host = host_with(&[]);
    host.set_reloading(true);
    let sync = ready(cx, &world, &state_with(&["php"], &[]), Some(&host));
    assert_eq!(after_ready(&world), [G]);

    // The store sends `Updated` before its reload ends: still loading, so no run.
    event(cx, &sync, ExtEvent::Updated);
    advance(cx, 6_000);
    assert_eq!(after_ready(&world), [G]);

    // The reload ends: `Ready` asks for exactly one more run.
    host.set_reloading(false);
    event(cx, &sync, ExtEvent::Ready);
    advance(cx, 6_000);
    assert_eq!(after_ready(&world), [G, G]);

    // Ready now: neither event asks for anything.
    event(cx, &sync, ExtEvent::Ready);
    event(cx, &sync, ExtEvent::Updated);
    advance(cx, 6_000);
    assert_eq!(after_ready(&world), [G, G]);
}

#[gpui::test]
async fn snoozing_tells_observers_once(cx: &mut TestAppContext) {
    let world = world_with(cx, &["a"]);
    let sync = ready(cx, &world, &state_with(&[], &[]), None);
    let count = Rc::new(Cell::new(0));
    let _watch = cx.update(|cx| {
        let count = count.clone();
        cx.observe(&sync, move |_, _| count.set(count.get() + 1))
    });

    snooze(cx, &sync, &["a"]);
    assert_eq!(count.get(), 1);
    snooze(cx, &sync, &["a"]);
    assert_eq!(count.get(), 1);
}

#[gpui::test]
async fn an_install_event_takes_the_id_out_of_d(cx: &mut TestAppContext) {
    let world = world_with(cx, &["x"]);
    let sync = ready(cx, &world, &state_with(&["x"], &[]), Some(&host_with(&[])));
    uninstalled(cx, &sync, "x");
    assert_eq!(memory_uninstalled(cx, &sync), set(&["x"]));

    event(cx, &sync, ExtEvent::Installed("x".to_string()));
    assert_eq!(memory_uninstalled(cx, &sync), BTreeSet::new());

    // The extension goes again without an event (the store is a new, empty one here).
    use_host(cx, &sync, &host_with(&[]));
    go(cx, &sync);
    assert_eq!(listed(&world), ids(&["x"]));
}

/// A watched startup run whose first GET takes 10 s. `ready` has started it and it has taken
/// its snapshot of the store (`reloading`); the test then moves the store and ends the run.
async fn slow_start(
    cx: &mut TestAppContext,
    reloading: bool,
) -> (World, Rc<FakeHost>, Entity<SettingsSync>) {
    let world = World::watched(cx).await;
    world.set_remote(&remote_with_extensions(&[], &[], 3));
    world.slow_next_get(Duration::from_secs(10));
    let host = host_with(&[]);
    host.set_reloading(reloading);
    let sync = ready(cx, &world, &state_with(&["php"], &[]), Some(&host));
    (world, host, sync)
}

#[gpui::test]
async fn a_reload_that_ended_without_an_event_is_followed_up(cx: &mut TestAppContext) {
    let (world, host, _sync) = slow_start(cx, true).await;
    // The reload ends while the run is still waiting: no event comes.
    host.set_reloading(false);
    advance(cx, 11_000);
    assert_eq!(after_ready(&world), [G]);
    advance(cx, 6_000);
    assert_eq!(after_ready(&world), [G, G]);
    advance(cx, 6_000);
    assert_eq!(after_ready(&world), [G, G]);
}

#[gpui::test]
async fn no_follow_up_while_the_store_still_loads(cx: &mut TestAppContext) {
    let (world, _host, _sync) = slow_start(cx, true).await;
    advance(cx, 11_000);
    advance(cx, 6_000);
    assert_eq!(after_ready(&world), [G]);
}

#[gpui::test]
async fn no_follow_up_when_the_run_saw_the_store(cx: &mut TestAppContext) {
    let (world, _host, _sync) = slow_start(cx, false).await;
    advance(cx, 11_000);
    advance(cx, 6_000);
    assert_eq!(after_ready(&world), [G]);
}

#[gpui::test]
async fn no_follow_up_while_the_extensions_kind_is_off(cx: &mut TestAppContext) {
    let world = World::watched(cx).await;
    world.set_remote(&remote_with_extensions(&[], &[], 3));
    world.slow_next_get(Duration::from_secs(10));
    let host = host_with(&[]);
    host.set_reloading(true);
    world.store_state(&state_with(&["php"], &[]));
    world.store_token();
    world.store_key();
    let sync = start(cx, &world, true);
    use_host(cx, &sync, &host);
    // Parks the load, so the startup run starts with the kind off and waits on its GET.
    configure_with(cx, |sync| sync.extensions = Some(false));
    host.set_reloading(false);
    advance(cx, 11_000);
    advance(cx, 6_000);
    assert_eq!(after_ready(&world), [G]);
}

#[gpui::test]
async fn no_follow_up_when_the_kind_goes_off_during_the_run(cx: &mut TestAppContext) {
    let (world, host, _sync) = slow_start(cx, true).await;
    // The run took its snapshot with the kind on and the store loading; the kind goes off now.
    configure_with(cx, |sync| sync.extensions = Some(false));
    host.set_reloading(false);
    advance(cx, 11_000);
    advance(cx, 6_000);
    assert_eq!(after_ready(&world), [G]);
}
