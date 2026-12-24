//! The Settings Sync title-bar button (plan UI-56 item 3). `Open` below stands in for
//! `zenith_settings_sync::Open`: this crate must not depend on that crate, and the button finds
//! its action by name.
use std::{
    cell::Cell,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
};

use gpui::{
    Action as _, BorrowAppContext as _, KeyUpEvent, Keystroke, Modifiers, TestAppContext,
    VisualTestContext, actions,
};
use settings::{Settings as _, SettingsStore};
use ui::Color;
use zenith_ui::StatusIcon;

use crate::{SYNC_OPEN_ACTION, set_sync_source, sync_button};

actions!(
    zenith_settings_sync,
    [
        /// Stand-in for the real action of the same name.
        Open
    ]
);

fn person(_: &gpui::App) -> Option<StatusIcon> {
    Some(StatusIcon {
        path: "icons/person.svg".into(),
        color: Color::Default,
        spin: false,
        label: "Sign in to Settings Sync".into(),
    })
}

fn none(_: &gpui::App) -> Option<StatusIcon> {
    None
}

static SHOW: AtomicBool = AtomicBool::new(false);

fn flips(cx: &gpui::App) -> Option<StatusIcon> {
    SHOW.load(Ordering::SeqCst).then(|| person(cx)).flatten()
}

struct Probe(gpui::Entity<project::Project>);

impl gpui::Render for Probe {
    fn render(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        crate::middle(&self.0, window, cx)
    }
}

async fn probe(root: &str, cx: &mut TestAppContext) -> VisualTestContext {
    let app_state = cx.update(|cx| {
        let app_state = workspace::AppState::test(cx);
        workspace::init(app_state.clone(), cx);
        crate::init(cx);
        app_state
    });
    app_state
        .fs
        .as_fake()
        .insert_tree(root, serde_json::json!({ "index.php": "" }))
        .await;
    let project =
        project::Project::test(app_state.fs.clone(), [std::path::Path::new(root)], cx).await;
    let window = cx.add_window(|_, _| Probe(project.clone()));
    let cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_resize(gpui::size(gpui::px(1400.), gpui::px(900.)));
    cx.run_until_parked();
    cx
}

fn opens(cx: &mut VisualTestContext) -> Rc<Cell<usize>> {
    let count = Rc::new(Cell::new(0));
    let counted = count.clone();
    cx.update(|_, cx| {
        cx.on_action(move |_: &Open, _| counted.set(counted.get() + 1));
    });
    count
}

fn key_up(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse(key).expect("a key"),
    });
}

#[gpui::test]
async fn no_source_no_button(cx: &mut TestAppContext) {
    let mut cx = probe("/sync-none", cx).await;
    assert!(cx.debug_bounds("zenith-title-sync").is_none());
    assert!(cx.debug_bounds("zenith-settings-gear").is_some());
    cx.update(|_, cx| set_sync_source(none, cx));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(cx.debug_bounds("zenith-title-sync").is_none());
}

#[gpui::test]
async fn button_is_24px_and_left_of_the_gear(cx: &mut TestAppContext) {
    let mut cx = probe("/sync-draw", cx).await;
    cx.update(|_, cx| set_sync_source(person, cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let button = cx.debug_bounds("zenith-title-sync").expect("button drawn");
    let gear = cx.debug_bounds("zenith-settings-gear").expect("gear drawn");
    assert_eq!(button.size.width, gpui::px(24.));
    assert!(button.right() <= gear.left(), "{button:?} vs {gear:?}");
}

#[gpui::test]
async fn click_and_enter_send_open(cx: &mut TestAppContext) {
    let mut cx = probe("/sync-click", cx).await;
    cx.update(|_, cx| set_sync_source(person, cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let count = opens(&mut cx);
    let button = cx.debug_bounds("zenith-title-sync").expect("button drawn");
    cx.simulate_click(button.center(), Modifiers::none());
    assert_eq!(count.get(), 1);

    // Tab to the button and press Enter. The button comes before the gear in the tab order, so
    // the first Enter that opens is on a Tab stop earlier than the gear's.
    let mut stops = 0;
    while count.get() < 2 {
        stops += 1;
        assert!(stops < 12, "Tab never reached the sync button");
        cx.update(|window, cx| window.focus_next(cx));
        key_up(&mut cx, "enter");
    }
    assert_eq!(count.get(), 2);
    // One Tab further is the gear, which does not open Settings Sync.
    cx.update(|window, cx| window.focus_next(cx));
    key_up(&mut cx, "enter");
    assert_eq!(count.get(), 2);
}

#[gpui::test]
async fn unknown_action_name_draws_nothing(cx: &mut TestAppContext) {
    cx.update(|cx| {
        workspace::AppState::test(cx);
        set_sync_source(person, cx);
        assert!(sync_button::button_for("zenith_settings_sync::Missing", cx).is_none());
        assert!(sync_button::button_for(SYNC_OPEN_ACTION, cx).is_some());
    });
}

#[gpui::test]
async fn title_bar_setting_off_draws_nothing(cx: &mut TestAppContext) {
    cx.update(|cx| {
        workspace::AppState::test(cx);
        set_sync_source(person, cx);
        assert!(sync_button::sync_button(cx).is_some());
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content.zenith = Some(settings::ZenithSettingsContent {
                    title_bar: Some(settings::ZenithTitleBarSettingsContent {
                        enabled: Some(false),
                    }),
                    ..Default::default()
                });
            });
        });
        assert!(!crate::ZenithTitleBarSettings::get_global(cx).enabled);
        assert!(sync_button::sync_button(cx).is_none());
    });
}

#[gpui::test]
async fn button_appears_when_the_source_starts_answering(cx: &mut TestAppContext) {
    let mut cx = probe("/sync-appears", cx).await;
    SHOW.store(false, Ordering::SeqCst);
    cx.update(|_, cx| set_sync_source(flips, cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(cx.debug_bounds("zenith-title-sync").is_none());
    SHOW.store(true, Ordering::SeqCst);
    // No observer: only a repaint is needed.
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(cx.debug_bounds("zenith-title-sync").is_some());
}

#[gpui::test]
fn the_stand_in_action_has_the_real_name(cx: &mut TestAppContext) {
    assert_eq!(Open.name(), SYNC_OPEN_ACTION);
    cx.update(|cx| assert!(cx.build_action(SYNC_OPEN_ACTION, None).is_ok()));
}

#[test]
fn the_cloud_sync_icon_is_bundled() {
    use gpui::AssetSource as _;
    let svg = assets::Assets
        .load("icons/zenith_cloud_sync.svg")
        .expect("loads")
        .expect("bundled");
    let svg = String::from_utf8(svg.into_owned()).expect("utf-8");
    assert!(svg.contains(r#"viewBox="0 0 24 24""#), "{svg}");
    assert!(svg.contains(r#"stroke-width="1.7""#), "{svg}");
}
