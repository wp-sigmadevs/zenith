use super::dialog::EnterTarget;
use super::*;
use fs::{FakeFs, Fs as _};
use gpui::{
    DismissEvent, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, Modifiers,
    TestAppContext, UpdateGlobal as _, VisualTestContext,
};
use project::Project;
use serde_json::json;
use settings::SettingsStore;
use std::path::Path;
use workspace::{DismissDecision, ModalView, MultiWorkspace};

#[test]
fn decide_table() {
    use OpenPathPromptMode::{CurrentWindow, NewWindow};
    let cases = [
        // No project in this window: it opens there, without asking.
        (
            false,
            true,
            CurrentWindow,
            None,
            Decision::Do(Choice::ThisWindow),
        ),
        (true, true, CurrentWindow, None, Decision::Ask),
        // Only files: upstream's behaviour.
        (true, false, CurrentWindow, None, Decision::Upstream),
        (false, false, CurrentWindow, None, Decision::Upstream),
        // The caller already asked for a new window.
        (true, true, NewWindow, None, Decision::Do(Choice::NewWindow)),
        (
            true,
            true,
            CurrentWindow,
            Some(Choice::Attach),
            Decision::Do(Choice::Attach),
        ),
        (
            true,
            true,
            NewWindow,
            Some(Choice::Attach),
            Decision::Do(Choice::NewWindow),
        ),
        (
            false,
            true,
            CurrentWindow,
            Some(Choice::Attach),
            Decision::Do(Choice::ThisWindow),
        ),
    ];
    for (has_project, any_dir, mode, remembered, expected) in cases {
        assert_eq!(
            decide(has_project, any_dir, mode, remembered),
            expected,
            "has_project={has_project} any_dir={any_dir} remembered={remembered:?}"
        );
    }
}

struct Fixture {
    multi: Entity<MultiWorkspace>,
    workspace: Entity<Workspace>,
    fs: Arc<FakeFs>,
}

async fn setup<'a>(
    cx: &'a mut TestAppContext,
    open: &[&str],
) -> (Fixture, &'a mut VisualTestContext) {
    let app_state = cx.update(|cx| {
        let app_state = workspace::AppState::test(cx);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        workspace::init(app_state.clone(), cx);
        editor::init(cx);
        <dyn fs::Fs>::set_global(app_state.fs.clone(), cx);
        init(cx);
        app_state
    });
    let fs = app_state.fs.as_fake();
    fs.insert_tree(
        "/root",
        json!({ "a": { "one.txt": "1" }, "b": { "two.txt": "2" }, "notes.txt": "n" }),
    )
    .await;
    let roots: Vec<&Path> = open.iter().map(Path::new).collect();
    let project = Project::test(app_state.fs.clone(), roots, cx).await;
    let (multi, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
    let workspace = multi.read_with(cx, |multi, _| multi.workspace().clone());
    cx.run_until_parked();
    (
        Fixture {
            multi,
            workspace,
            fs,
        },
        cx,
    )
}

fn open_paths_choice(fixture: &Fixture, paths: &[&str], cx: &mut VisualTestContext) {
    let paths = paths.iter().map(PathBuf::from).collect();
    fixture.workspace.update_in(cx, |workspace, window, cx| {
        open_with_choice(paths, workspace, window, cx)
    });
    cx.run_until_parked();
}

fn modal(fixture: &Fixture, cx: &mut VisualTestContext) -> Option<Entity<OpenProjectDialog>> {
    fixture.workspace.read_with(cx, |workspace, cx| {
        workspace.active_modal::<OpenProjectDialog>(cx)
    })
}

fn click(cx: &mut VisualTestContext, id: &'static str) {
    let bounds = cx
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("{id} is not shown"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked();
}

/// The folders of the active project of `multi`.
fn active_roots(multi: &Entity<MultiWorkspace>, cx: &mut VisualTestContext) -> Vec<String> {
    multi.read_with(cx, |multi, cx| {
        multi
            .workspace()
            .read(cx)
            .project()
            .read(cx)
            .visible_worktrees(cx)
            .map(|tree| tree.read(cx).abs_path().to_string_lossy().into_owned())
            .collect()
    })
}

fn window_count(cx: &mut VisualTestContext) -> usize {
    cx.cx.update(|cx| {
        cx.windows()
            .into_iter()
            .filter(|window| window.downcast::<MultiWorkspace>().is_some())
            .count()
    })
}

fn settings_text(fixture: &Fixture, cx: &mut VisualTestContext) -> String {
    cx.run_until_parked();
    futures::executor::block_on(fixture.fs.load(paths::settings_file())).unwrap_or_default()
}

fn remember(cx: &mut VisualTestContext, window: ZenithOpenProjectWindow) {
    cx.update(|_, cx| {
        SettingsStore::update_global(cx, |store, cx| {
            store.update_user_settings(cx, |content| {
                content
                    .zenith
                    .get_or_insert_default()
                    .open_project
                    .get_or_insert_default()
                    .window = Some(window);
            });
        })
    });
}

#[gpui::test]
async fn attach_adds_the_folder_to_this_project(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    open_paths_choice(&fixture, &["/root/b"], cx);
    assert!(modal(&fixture, cx).is_some(), "a project is open: asks");
    click(cx, "zenith-open-attach");
    assert!(modal(&fixture, cx).is_none());
    assert_eq!(window_count(cx), 1);
    assert_eq!(active_roots(&fixture.multi, cx), ["/root/a", "/root/b"]);
}

#[gpui::test]
async fn new_window_leaves_this_project_alone(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    open_paths_choice(&fixture, &["/root/b"], cx);
    click(cx, "zenith-open-new");
    assert_eq!(window_count(cx), 2);
    assert_eq!(active_roots(&fixture.multi, cx), ["/root/a"]);
}

#[gpui::test]
async fn this_window_switches_to_the_folder(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    open_paths_choice(&fixture, &["/root/b"], cx);
    click(cx, "zenith-open-this");
    assert_eq!(window_count(cx), 1);
    assert_eq!(active_roots(&fixture.multi, cx), ["/root/b"]);
}

#[gpui::test]
async fn a_remembered_choice_skips_the_dialog(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    remember(cx, ZenithOpenProjectWindow::Attach);
    open_paths_choice(&fixture, &["/root/b"], cx);
    assert!(modal(&fixture, cx).is_none());
    assert_eq!(active_roots(&fixture.multi, cx), ["/root/a", "/root/b"]);
}

#[gpui::test]
async fn an_empty_window_opens_the_folder_without_asking(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &[]).await;
    open_paths_choice(&fixture, &["/root/b"], cx);
    assert!(modal(&fixture, cx).is_none());
    assert_eq!(active_roots(&fixture.multi, cx), ["/root/b"]);
}

#[gpui::test]
async fn files_only_never_ask(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    open_paths_choice(&fixture, &["/root/notes.txt"], cx);
    assert!(modal(&fixture, cx).is_none());
    assert_eq!(window_count(cx), 1);
    assert_eq!(active_roots(&fixture.multi, cx), ["/root/a"]);
}

#[gpui::test]
async fn ticking_the_box_saves_the_choice(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    open_paths_choice(&fixture, &["/root/b"], cx);
    click(cx, "zenith-open-remember");
    click(cx, "zenith-open-attach");
    assert!(
        settings_text(&fixture, cx).contains("\"window\": \"attach\""),
        "settings: {}",
        settings_text(&fixture, cx)
    );
}

#[gpui::test]
async fn cancel_saves_nothing_and_opens_nothing(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    open_paths_choice(&fixture, &["/root/b"], cx);
    click(cx, "zenith-open-remember");
    click(cx, "zenith-open-cancel");
    assert!(modal(&fixture, cx).is_none());
    assert_eq!(settings_text(&fixture, cx), "");
    assert_eq!(active_roots(&fixture.multi, cx), ["/root/a"]);
}

#[gpui::test]
async fn escape_cancels(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    open_paths_choice(&fixture, &["/root/b"], cx);
    cx.dispatch_action(menu::Cancel);
    cx.run_until_parked();
    assert!(modal(&fixture, cx).is_none());
    assert_eq!(active_roots(&fixture.multi, cx), ["/root/a"]);
}

#[gpui::test]
async fn confirm_window_forgets_the_choice(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    fixture
        .fs
        .create_dir(paths::settings_file().parent().unwrap())
        .await
        .unwrap();
    let saved = r#"{ "zenith": { "open_project": { "window": "attach" } } }"#;
    fixture
        .fs
        .insert_file(paths::settings_file(), saved.as_bytes().to_vec())
        .await;
    cx.update(|_, cx| {
        SettingsStore::update_global(cx, |store, cx| {
            store.set_user_settings(saved, cx).result().unwrap();
        })
    });
    assert_eq!(
        cx.update(|_, cx| ZenithOpenProjectSettings::get_global(cx).window),
        Some(Choice::Attach)
    );
    cx.dispatch_action(ConfirmWindow);
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| ZenithOpenProjectSettings::get_global(cx).window),
        None
    );
    open_paths_choice(&fixture, &["/root/b"], cx);
    assert!(modal(&fixture, cx).is_some(), "asks again");
}

/// The base keymap binds a context-less `tab` to `menu::SelectNext`; the fork's own keymap file
/// takes it over inside a dialog. Both are the files of this checkout.
fn bind_keymaps(cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        for json in [
            include_str!("../../../../assets/keymaps/default-macos.json"),
            include_str!("../../../../assets/keymaps/zenith.json"),
        ] {
            let bindings = match settings::KeymapFile::load(json, cx) {
                settings::KeymapFileLoadResult::Success { key_bindings }
                | settings::KeymapFileLoadResult::SomeFailedToLoad { key_bindings, .. } => {
                    key_bindings
                }
                settings::KeymapFileLoadResult::JsonParseFailure { error } => {
                    panic!("{error:#}")
                }
            };
            cx.bind_keys(bindings);
        }
    });
}

/// Enter is pressed on key down and released after: a focused button acts on the release.
fn press_enter(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    cx.run_until_parked();
}

#[gpui::test]
async fn enter_picks_the_default_button_and_tab_stays_inside(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    bind_keymaps(cx);
    open_paths_choice(&fixture, &["/root/b"], cx);
    let dialog = modal(&fixture, cx).expect("asks");
    let handle = dialog.read_with(cx, |dialog, _| dialog.focus_handle.clone());
    let default_focus = dialog.read_with(cx, |dialog, _| dialog.default_focus.clone());
    cx.update(|window, _| assert!(default_focus.is_focused(window), "This Window is focused"));
    for key in ["tab"; 5].into_iter().chain(["shift-tab"; 5]) {
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert!(handle.contains_focused(window, cx), "{key} left the dialog");
        });
    }
    // Five Tabs and five Shift-Tabs lead back to the default button.
    cx.update(|window, _| assert!(default_focus.is_focused(window)));
    // A focused button is pressed on the release of Enter (the test keystroke is the press).
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    cx.run_until_parked();
    assert!(modal(&fixture, cx).is_none());
    assert_eq!(active_roots(&fixture.multi, cx), ["/root/b"]);
}

#[gpui::test]
async fn dialog_is_an_alert_dialog_with_a_hint_on_this_window(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    open_paths_choice(&fixture, &["/root/b"], cx);
    assert!(cx.debug_bounds("zenith-alert-dialog").is_some());
    assert!(cx.debug_bounds("zenith-open-this-hint").is_some());
}

#[gpui::test]
async fn dialog_fits_real_windows(cx: &mut TestAppContext) {
    use gpui::{Bounds, point, px, size};
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    for (w, h) in [(1000., 700.), (1400., 900.), (1000., 420.)] {
        cx.simulate_resize(size(px(w), px(h)));
        open_paths_choice(&fixture, &["/root/b"], cx);
        let window = Bounds::from_corners(point(px(0.), px(0.)), point(px(w), px(h)));
        let dialog = cx.debug_bounds("zenith-alert-dialog").expect("dialog");
        // 560 px at the standard 16 px rem; the test window's rem size is its own.
        let expected = cx.update(|window, _| {
            zenith_ui::surface::dialog_width(window.viewport_size().width, window.rem_size())
        });
        assert_eq!(dialog.size.width, expected, "{w}x{h}");
        assert!(
            expected > zenith_ui::surface::alert_width(px(w), px(14.)),
            "wide, not alert width"
        );
        assert!(window.contains(&dialog.origin), "{w}x{h}");
        let (cancel, this) = (
            cx.debug_bounds("zenith-open-cancel").unwrap(),
            cx.debug_bounds("zenith-open-this").unwrap(),
        );
        assert!(this.left() > cancel.right(), "This Window is rightmost");
        for id in [
            "zenith-open-cancel",
            "zenith-open-attach",
            "zenith-open-new",
            "zenith-open-this",
        ] {
            let b = cx.debug_bounds(id).expect(id);
            let medium =
                cx.update(|window, _| zenith_ui::tokens::H_BTN_MD.to_pixels(window.rem_size()));
            assert_eq!(b.size.height, medium, "{id} {w}x{h}");
            assert!(
                window.contains(&b.origin) && window.contains(&b.bottom_right()),
                "{id} {w}x{h}: {b:?}"
            );
        }
        cx.dispatch_action(menu::Cancel);
        cx.run_until_parked();
    }
}

#[gpui::test]
async fn tab_runs_left_to_right_through_the_footer(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    bind_keymaps(cx);
    open_paths_choice(&fixture, &["/root/b"], cx);
    let dialog = modal(&fixture, cx).expect("asks");
    let (this, new, attach, cancel) = dialog.read_with(cx, |d, _| {
        (
            d.default_focus.clone(),
            d.new_focus.clone(),
            d.attach_focus.clone(),
            d.cancel_focus.clone(),
        )
    });
    cx.update(|window, _| assert!(this.is_focused(window)));
    // Shift-Tab from the rightmost button walks left over the footer.
    for (key, handle, name) in [
        ("shift-tab", &new, "New Window"),
        ("shift-tab", &attach, "Attach"),
        ("shift-tab", &cancel, "Cancel"),
    ] {
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        cx.update(|window, _| assert!(handle.is_focused(window), "{name} has focus"));
    }
    // Tab walks back right, to the default button.
    for handle in [&attach, &new, &this] {
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
        cx.update(|window, _| assert!(handle.is_focused(window)));
    }
}

#[gpui::test]
async fn enter_on_cancel_cancels_and_never_picks_this_window(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    bind_keymaps(cx);
    open_paths_choice(&fixture, &["/root/b"], cx);
    click(cx, "zenith-open-remember");
    // Tab from This Window wraps to the box, the next Tab reaches Cancel.
    cx.simulate_keystrokes("tab tab");
    cx.run_until_parked();
    press_enter(cx);
    assert!(modal(&fixture, cx).is_none());
    assert_eq!(active_roots(&fixture.multi, cx), ["/root/a"]);
    assert_eq!(window_count(cx), 1);
    assert_eq!(settings_text(&fixture, cx), "", "a cancel saves nothing");
}

/// Space toggles the box and chooses nothing.
#[gpui::test]
async fn space_on_the_box_toggles_it_and_chooses_nothing(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    bind_keymaps(cx);
    open_paths_choice(&fixture, &["/root/b"], cx);
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    cx.simulate_keystrokes("space");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    cx.run_until_parked();
    let dialog = modal(&fixture, cx).expect("still open");
    assert!(dialog.read_with(cx, |d, _| d.remember));
    assert_eq!(active_roots(&fixture.multi, cx), ["/root/a"]);
    assert_eq!(settings_text(&fixture, cx), "");
}

/// The hint on This Window while the box has focus is true: Enter chooses This Window there.
#[gpui::test]
async fn enter_on_the_box_chooses_this_window(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    bind_keymaps(cx);
    open_paths_choice(&fixture, &["/root/b"], cx);
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    press_enter(cx);
    assert!(modal(&fixture, cx).is_none());
    assert_eq!(active_roots(&fixture.multi, cx), ["/root/b"]);
}

const HINTED: [(&str, EnterTarget); 4] = [
    ("zenith-open-cancel", EnterTarget::Cancel),
    ("zenith-open-attach", EnterTarget::Attach),
    ("zenith-open-new", EnterTarget::NewWindow),
    ("zenith-open-this", EnterTarget::ThisWindow),
];
const HINT_BOXES: [&str; 4] = [
    "zenith-open-cancel-hint",
    "zenith-open-attach-hint",
    "zenith-open-new-hint",
    "zenith-open-this-hint",
];

/// The target whose hint is drawn; every button reserves one, so exactly one may be visible.
fn drawn_hint(cx: &mut VisualTestContext) -> Vec<EnterTarget> {
    cx.run_until_parked();
    cx.update(|_, app| {
        let opacity = &app.global::<zenith_ui::button::HintOpacity>().0;
        HINTED
            .iter()
            .filter(|(id, _)| {
                *opacity
                    .get(*id)
                    .unwrap_or_else(|| panic!("{id} has a hint"))
                    > 0.
            })
            .map(|(_, target)| *target)
            .collect()
    })
}

#[gpui::test]
async fn the_enter_hint_follows_focus_and_is_never_lost(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    bind_keymaps(cx);
    open_paths_choice(&fixture, &["/root/b"], cx);
    let dialog = modal(&fixture, cx).expect("asks");
    assert_eq!(drawn_hint(cx), [EnterTarget::ThisWindow], "on open");
    // Shift-Tab walks This Window, New Window, Attach, Cancel, then the box.
    for want in [
        EnterTarget::NewWindow,
        EnterTarget::Attach,
        EnterTarget::Cancel,
        EnterTarget::ThisWindow,
    ] {
        cx.simulate_keystrokes("shift-tab");
        cx.run_until_parked();
        assert_eq!(drawn_hint(cx), [want]);
        cx.update(|window, cx| {
            assert_eq!(dialog.read(cx).enter_target(window), want);
        });
    }
}

#[gpui::test]
async fn buttons_keep_their_size_when_the_hint_moves(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    bind_keymaps(cx);
    open_paths_choice(&fixture, &["/root/b"], cx);
    let layout = |cx: &mut VisualTestContext| {
        std::array::from_fn::<_, 4, _>(|i| {
            (
                cx.debug_bounds(HINTED[i].0).expect(HINTED[i].0),
                cx.debug_bounds(HINT_BOXES[i]).expect(HINT_BOXES[i]),
            )
        })
    };
    let before = layout(cx);
    for _ in 0..5 {
        cx.simulate_keystrokes("shift-tab");
        cx.run_until_parked();
        assert_eq!(layout(cx), before, "a button or hint moved or resized");
    }
}

/// A button with no hint centres its label exactly (owner, alpha.11: the labels sat left of
/// centre, leaving the hint's room empty); the button with the hint keeps label and hint centred
/// as a group; nobody changes size while focus moves.
#[gpui::test]
async fn labels_are_centred_in_buttons_without_the_hint(cx: &mut TestAppContext) {
    const LABELS: [&str; 4] = [
        "zenith-open-cancel-label",
        "zenith-open-attach-label",
        "zenith-open-new-label",
        "zenith-open-this-label",
    ];
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    bind_keymaps(cx);
    open_paths_choice(&fixture, &["/root/b"], cx);
    let sizes = |cx: &mut VisualTestContext| {
        std::array::from_fn::<_, 4, _>(|i| cx.debug_bounds(HINTED[i].0).unwrap().size)
    };
    let at_open = sizes(cx);
    for step in 0..5 {
        cx.run_until_parked();
        let drawn = drawn_hint(cx);
        assert_eq!(sizes(cx), at_open, "step {step}");
        for i in 0..4 {
            let (button, label) = (
                cx.debug_bounds(HINTED[i].0).unwrap(),
                cx.debug_bounds(LABELS[i]).unwrap(),
            );
            let offset = (label.center().x - button.center().x).abs();
            if drawn.contains(&HINTED[i].1) {
                let hint = cx.debug_bounds(HINT_BOXES[i]).unwrap();
                let group = (label.left() + hint.right()) / 2.;
                assert!(
                    (group - button.center().x).abs() <= gpui::px(1.),
                    "{} group",
                    HINTED[i].0
                );
            } else {
                assert!(
                    offset <= gpui::px(1.),
                    "{} label is {offset:?} off centre",
                    HINTED[i].0
                );
            }
        }
        cx.simulate_keystrokes("shift-tab");
    }
}

/// A modal that cannot be closed, as the trust question is until it is answered.
struct Stubborn {
    focus_handle: FocusHandle,
}

impl EventEmitter<DismissEvent> for Stubborn {}

impl Focusable for Stubborn {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl gpui::Render for Stubborn {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        gpui::div().track_focus(&self.focus_handle)
    }
}

impl ModalView for Stubborn {
    fn on_before_dismiss(&mut self, _: &mut Window, _: &mut Context<Self>) -> DismissDecision {
        DismissDecision::Dismiss(false)
    }
}

#[gpui::test]
async fn a_modal_that_will_not_close_sends_the_folder_to_a_new_window(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    fixture.workspace.update_in(cx, |workspace, window, cx| {
        workspace.toggle_modal(window, cx, |_, cx| Stubborn {
            focus_handle: cx.focus_handle(),
        });
    });
    cx.run_until_parked();
    open_paths_choice(&fixture, &["/root/b"], cx);
    assert_eq!(window_count(cx), 2);
    assert_eq!(active_roots(&fixture.multi, cx), ["/root/a"]);
    let stayed = fixture.workspace.read_with(cx, |workspace, cx| {
        workspace.active_modal::<Stubborn>(cx).is_some()
    });
    assert!(stayed);
}

#[gpui::test]
async fn a_second_pick_replaces_the_open_question(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx, &["/root/a"]).await;
    fixture.fs.insert_tree("/root/c", json!({})).await;
    open_paths_choice(&fixture, &["/root/b"], cx);
    open_paths_choice(&fixture, &["/root/c"], cx);
    assert!(modal(&fixture, cx).is_some());
    click(cx, "zenith-open-this");
    assert_eq!(active_roots(&fixture.multi, cx), ["/root/c"]);
}
