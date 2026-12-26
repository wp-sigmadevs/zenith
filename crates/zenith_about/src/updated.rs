//! The notice on the first start after an update (board 61b).

use db::kvp::KeyValueStore;
use gpui::{App, AppContext as _};
use semver::Version;
use ui::{Color, IconName};
use util::ResultExt as _;
use workspace::notifications::{
    NotificationId, dismiss_app_notification, show_app_notification,
    simple_message_notification::MessageNotification,
};

/// The newest version whose notice was shown, or that was installed first.
const KEY_SEEN: &str = "zenith-whats-new-seen";

struct Updated;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Decision {
    Nothing,
    /// A first installation: nothing is new to this person.
    Remember,
    Show,
}

fn decide(current: Option<&Version>, seen: Option<&str>, ran_before: bool) -> Decision {
    let Some(current) = current else {
        return Decision::Nothing;
    };
    match seen.and_then(|seen| Version::parse(seen).ok()) {
        Some(seen) if seen < *current => Decision::Show,
        // After a downgrade the newer version stays, so going up again shows nothing.
        Some(_) => Decision::Nothing,
        None if ran_before => Decision::Show,
        None => Decision::Remember,
    }
}

/// Whether an earlier start stored a session. Every Zenith release stores one.
pub(crate) fn ran_before(cx: &App) -> bool {
    workspace::AppState::try_global(cx)
        .is_some_and(|state| state.session.read(cx).last_session_id().is_some())
}

pub(crate) fn init(version: &str, ran_before: bool, cx: &mut App) {
    let current = crate::release_version(version);
    // With an unreadable database the notice would come back at every start.
    let Some(seen) = KeyValueStore::global(cx).read_kvp(KEY_SEEN).log_err() else {
        return;
    };
    let version = version.to_string();
    match decide(current.as_ref(), seen.as_deref(), ran_before) {
        Decision::Nothing => {}
        Decision::Remember => remember(version, cx),
        Decision::Show => {
            show_app_notification(NotificationId::unique::<Updated>(), cx, move |cx| {
                // Here and not above: this runs once a window shows the notice.
                remember(version.clone(), cx);
                let title = format!("Updated to Zenith {version}");
                cx.new(|cx| {
                    MessageNotification::zenith(title, None, IconName::Sparkle, Color::Accent, cx)
                        .primary_message("What’s New")
                        // `show` closes the notice in every window.
                        .primary_on_click(|_, cx| crate::whats_new::show(cx))
                        .show_suppress_button(false)
                })
            });
        }
    }
}

pub(crate) fn dismiss(cx: &mut App) {
    dismiss_app_notification(&NotificationId::unique::<Updated>(), cx);
}

fn remember(version: String, cx: &mut App) {
    let db = KeyValueStore::global(cx);
    cx.background_spawn(async move {
        db.write_kvp(KEY_SEEN.to_string(), version).await.log_err();
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui::{TestAppContext, VisualTestContext, px};
    use session::Session;
    use workspace::{AppState, MultiWorkspace, Workspace};

    use super::*;
    use crate::check::tests::app;

    #[test]
    fn who_sees_the_notice() {
        use Decision::{Nothing, Remember, Show};
        for (current, seen, ran_before, expected) in [
            ("0.2.0-beta.5", None, true, Show),
            ("0.2.0-beta.5", None, false, Remember),
            ("0.2.0-beta.5", Some("0.2.0-beta.5"), true, Nothing),
            ("0.2.0-beta.10", Some("0.2.0-beta.9"), true, Show),
            ("0.2.0", Some("0.2.0-beta.9"), true, Show),
            ("0.2.0-beta.5", Some("0.2.0-beta.6"), true, Nothing),
            ("0.2.0-beta.5", Some("junk"), true, Show),
            ("dev", None, true, Nothing),
            ("0.0.0-dev.g0123456", None, true, Nothing),
        ] {
            let version = crate::release_version(current);
            assert_eq!(
                decide(version.as_ref(), seen, ran_before),
                expected,
                "{current} {seen:?} {ran_before}"
            );
        }
    }

    fn seen(cx: &mut TestAppContext) -> Option<String> {
        cx.run_until_parked();
        cx.update(|cx| KeyValueStore::global(cx).read_kvp(KEY_SEEN).unwrap())
    }

    async fn open_window(cx: &mut TestAppContext) -> (gpui::Entity<Workspace>, VisualTestContext) {
        let fs = project::FakeFs::new(cx.executor());
        let project = project::Project::test(fs, [], cx).await;
        let (multi, vcx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        vcx.run_until_parked();
        let workspace = multi.read_with(vcx, |multi, _| multi.workspace().clone());
        (workspace, vcx.clone())
    }

    fn has_notice(workspace: &gpui::Entity<Workspace>, cx: &TestAppContext) -> bool {
        workspace.read_with(cx, |workspace, _| {
            workspace.has_notification(&NotificationId::unique::<Updated>())
        })
    }

    #[gpui::test]
    async fn the_notice_shows_once_in_every_window(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        let state = cx.update(AppState::test);
        cx.update(|cx| workspace::init(state, cx));

        cx.update(|cx| init("7.8.1", true, cx));
        assert_eq!(seen(cx), None, "no window has shown it yet");
        let (first, mut window) = open_window(cx).await;
        assert!(has_notice(&first, cx));
        assert_eq!(seen(cx).as_deref(), Some("7.8.1"));
        let (second, _) = open_window(cx).await;
        assert!(has_notice(&second, cx));

        // It stays until it is closed, and opening the page closes it everywhere.
        cx.executor().advance_clock(Duration::from_secs(3600));
        cx.run_until_parked();
        assert!(has_notice(&first, cx));
        // Bottom up, so the button comes before the close button in the notice's top corner.
        let size = window.update(|window, _| window.viewport_size());
        'click: for y in (0..200).step_by(6) {
            for x in (0..400).rev().step_by(12) {
                let at = gpui::point(size.width - px(x as f32), size.height - px(y as f32));
                window.simulate_click(at, Default::default());
                if !has_notice(&first, cx) {
                    break 'click;
                }
            }
        }
        let pages = first.read_with(cx, |workspace, cx| {
            workspace
                .items_of_type::<crate::whats_new::WhatsNewPage>(cx)
                .count()
        });
        assert_eq!(pages, 1, "the button opens the page");
        assert!(!has_notice(&first, cx) && !has_notice(&second, cx));

        cx.update(|cx| init("7.8.1", true, cx));
        cx.run_until_parked();
        assert!(!has_notice(&first, cx), "the next start shows nothing");
        cx.update(|cx| init("7.8.0", true, cx));
        assert_eq!(seen(cx).as_deref(), Some("7.8.1"), "a downgrade");
    }

    #[gpui::test]
    fn an_earlier_session_means_an_update(cx: &mut TestAppContext) {
        assert!(!cx.update(|cx| ran_before(cx)));
        app(cx, false, false, &[]);
        let state = cx.update(AppState::test);
        cx.update(|cx| AppState::set_global(state.clone(), cx));
        assert!(!cx.update(|cx| ran_before(cx)));
        state.session.update(cx, |session, _| {
            session.replace_session_for_test(Session::test_with_old_session("old".into()));
        });
        assert!(cx.update(|cx| ran_before(cx)));
    }

    #[gpui::test]
    async fn a_first_installation_is_only_remembered(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        cx.update(|cx| init("7.9.0", false, cx));
        assert_eq!(seen(cx).as_deref(), Some("7.9.0"));
    }
}
