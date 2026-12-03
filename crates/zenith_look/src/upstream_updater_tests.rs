//! Zenith never takes an update from upstream's servers (plan UI-13, chunk 13.3, "upstream updater
//! neutralised"): no upstream `auto_update` action, setting or title-bar button may reach the
//! network, download or install anything, and the palette lists none of them.

use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use auto_update::{
    AutoUpdateStatus, AutoUpdater, Check, DismissMessage, UpdateCheckType, ViewReleaseNotes,
};
use client::Client;
use clock::FakeSystemClock;
use command_palette_hooks::CommandPaletteFilter;
use gpui::{BorrowAppContext as _, Entity, TestAppContext, VisualTestContext};
use http_client::{FakeHttpClient, Response};
use project::Project;
use release_channel::ReleaseChannel;
use settings::SettingsStore;
use workspace::Workspace;

fn set_auto_update(enabled: bool, cx: &mut gpui::App) {
    cx.update_global::<SettingsStore, _>(|store, cx| {
        store.update_user_settings(cx, |content| content.auto_update = Some(enabled));
    });
}

/// A stable release build whose HTTP client counts every request, with `"auto_update": true`.
async fn setup(
    requests: Arc<AtomicUsize>,
    cx: &mut TestAppContext,
) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.update(|cx| {
        let store = SettingsStore::test(cx);
        cx.set_global(store);
        set_auto_update(true, cx);
        cx.set_global(db::AppDatabase::test_new());
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        command_palette_hooks::init(cx);
        release_channel::init_test(semver::Version::new(0, 100, 0), ReleaseChannel::Stable, cx);
        let http = FakeHttpClient::create(move |_| {
            requests.fetch_add(1, Ordering::SeqCst);
            async { Ok(Response::builder().status(404).body("".into()).unwrap()) }
        });
        let client = Client::new(Arc::new(FakeSystemClock::new()), http, cx);
        auto_update::init(client, cx);
        crate::palette::init(cx);
    });
    let project = Project::test(fs::FakeFs::new(cx.executor()), [], cx).await;
    let (workspace, cx) = cx.add_window_view(|window, cx| Workspace::test_new(project, window, cx));
    cx.run_until_parked();
    (workspace, cx)
}

fn updater(cx: &mut VisualTestContext) -> Entity<AutoUpdater> {
    cx.update(|_, cx| AutoUpdater::get(cx).expect("auto updater exists"))
}

#[gpui::test]
async fn test_every_upstream_auto_update_action_makes_no_request(cx: &mut TestAppContext) {
    let requests = Arc::new(AtomicUsize::new(0));
    let (workspace, cx) = setup(requests.clone(), cx).await;
    let updater = updater(cx);
    // Workspace actions only reach the handlers with focus inside the workspace.
    workspace.update_in(cx, |workspace, window, cx| {
        gpui::Focusable::focus_handle(workspace, cx).focus(window, cx)
    });
    // The dispatch tree is built by a draw.
    cx.update(|window, cx| window.draw(cx).clear(cx));

    // Upstream's own entry point, as the title bar's "update" button calls it: it explains
    // instead of checking.
    cx.update(|window, cx| auto_update::check(&Check, window, cx));
    let (_, detail) = cx
        .pending_prompt()
        .expect("check explains where updates come from");
    assert!(detail.contains("GitHub Releases"), "{detail}");
    cx.simulate_prompt_answer("OK");
    // The same through the action dispatch path (palette, menu, keymap). In this test window the
    // workspace's action handlers are not reached (no prompt appears), so this only proves that
    // dispatching adds no request; the guard itself is proved by the direct calls.
    cx.dispatch_action(Check);
    if cx.has_pending_prompt() {
        cx.simulate_prompt_answer("OK");
    }
    cx.dispatch_action(DismissMessage);
    cx.dispatch_action(ViewReleaseNotes);
    updater.update(cx, |updater, cx| updater.poll(UpdateCheckType::Manual, cx));
    updater.update(cx, |updater, cx| {
        updater.poll(UpdateCheckType::Automatic, cx)
    });
    // Past every poll interval and timeout upstream has.
    cx.executor()
        .advance_clock(Duration::from_secs(25 * 60 * 60));
    cx.run_until_parked();

    assert_eq!(requests.load(Ordering::SeqCst), 0, "no HTTP request");
    assert_eq!(
        updater.read_with(cx, |u, _| u.status()),
        AutoUpdateStatus::Idle
    );
    // The release-notes action has no upstream URL to open either.
    assert!(
        cx.update(|_, cx| auto_update::release_notes_url(cx))
            .is_none()
    );
}

#[gpui::test]
async fn test_the_auto_update_setting_cannot_turn_the_updater_on(cx: &mut TestAppContext) {
    let requests = Arc::new(AtomicUsize::new(0));
    let (_workspace, cx) = setup(requests.clone(), cx).await;
    let updater = updater(cx);

    for enabled in [false, true, false, true] {
        cx.update(|_, cx| set_auto_update(enabled, cx));
        cx.executor()
            .advance_clock(Duration::from_secs(2 * 60 * 60));
        cx.run_until_parked();
    }

    assert_eq!(requests.load(Ordering::SeqCst), 0, "no HTTP request");
    assert_eq!(
        updater.read_with(cx, |u, _| u.status()),
        AutoUpdateStatus::Idle
    );
}

#[gpui::test]
async fn test_the_palette_lists_no_upstream_update_command(cx: &mut TestAppContext) {
    let (_workspace, cx) = setup(Arc::new(AtomicUsize::new(0)), cx).await;
    cx.update(|_, cx| {
        let filter = CommandPaletteFilter::try_global(cx).expect("palette filter");
        let names: Vec<&str> = cx
            .all_action_names()
            .iter()
            .copied()
            .filter(|name| name.starts_with("auto_update::"))
            .collect();
        assert!(names.contains(&"auto_update::Check"), "{names:?}");
        for name in names {
            let action = cx.build_action(name, None).expect(name);
            assert!(
                filter.is_hidden(action.as_ref()),
                "{name} is in the palette"
            );
        }
    });
}
