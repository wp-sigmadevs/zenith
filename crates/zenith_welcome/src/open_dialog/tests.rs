use std::{path::Path, sync::Arc, time::Duration};

use fs::{FakeFs, Fs, RealFs};
use futures::channel::oneshot;
use gpui::{
    Bounds, Entity, Focusable as _, KeyUpEvent, Keystroke, Modifiers, MouseButton, Pixels,
    TestAppContext, UpdateGlobal as _, VisualTestContext, px, size,
};
use project::{
    DirectoryLister, Project,
    trusted_worktrees::{self, PathTrust, TrustedWorktrees},
};
use serde_json::{Value, json};
use settings::{SettingsStore, ZenithOpenProjectWindow};
use workspace::{AppState, MultiWorkspace, OpenPathPromptMode, Workspace};

use super::model::{self, Answer, Failure};
use super::view::{OpenDialog, StatusKind};
use super::*;
use crate::open_choice::{self, OpenProjectDialog};

const LARKSPUR: &str = "/sites/larkspur-shop";

struct Fixture {
    multi: Entity<MultiWorkspace>,
    workspace: Entity<Workspace>,
    app_state: Arc<AppState>,
    fs: Arc<FakeFs>,
}

async fn setup(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    setup_with(cx, &[], false).await
}

/// `roots` are the open project's folders, under `/code`. With `trust`, the project asks the
/// trust store about its folders.
async fn setup_with<'a>(
    cx: &'a mut TestAppContext,
    roots: &[&str],
    trust: bool,
) -> (Fixture, &'a mut VisualTestContext) {
    let app_state = cx.update(|cx| {
        let app_state = AppState::test(cx);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        workspace::init(app_state.clone(), cx);
        editor::init(cx);
        <dyn Fs>::set_global(app_state.fs.clone(), cx);
        open_choice::init(cx);
        if trust {
            trusted_worktrees::init(Default::default(), cx);
        }
        SettingsStore::update_global(cx, |store, cx| {
            store.update_user_settings(cx, |content| {
                content.workspace.use_system_path_prompts = Some(false);
                content.theme.ui_font_size = Some(16.0.into());
            });
        });
        app_state
    });
    let fs = app_state.fs.as_fake();
    fs.insert_tree(
        "/sites",
        json!({
            "larkspur-shop": { "artisan": "", "composer.json": "{}", "app": {}, ".git": {} },
            "slow": { "old": {} },
            "notes.txt": "n",
        }),
    )
    .await;
    fs.insert_tree(
        "/code",
        json!({ "a": { "sub": {} }, "evil": {}, "other": {} }),
    )
    .await;
    let roots = roots.iter().map(Path::new);
    let project = if trust {
        Project::test_with_worktree_trust(app_state.fs.clone(), roots, cx).await
    } else {
        Project::test(app_state.fs.clone(), roots, cx).await
    };
    let (multi, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
    let workspace = multi.read_with(cx, |multi, _| multi.workspace().clone());
    cx.simulate_resize(size(px(1000.), px(700.)));
    cx.run_until_parked();
    (
        Fixture {
            multi,
            workspace,
            app_state,
            fs,
        },
        cx,
    )
}

fn open_options() -> gpui::PathPromptOptions {
    gpui::PathPromptOptions {
        files: true,
        directories: true,
        multiple: true,
        prompt: None,
    }
}

fn run_open_project(fixture: &Fixture, cx: &mut VisualTestContext) {
    let app_state = fixture.app_state.clone();
    fixture.workspace.update_in(cx, |workspace, window, cx| {
        open_project(
            workspace,
            app_state,
            open_options(),
            OpenPathPromptMode::CurrentWindow,
            window,
            cx,
        )
    });
    cx.run_until_parked();
}

fn modal(fixture: &Fixture, cx: &mut VisualTestContext) -> Option<Entity<OpenDialog>> {
    fixture
        .workspace
        .read_with(cx, |workspace, cx| workspace.active_modal::<OpenDialog>(cx))
}

fn open_dialog(fixture: &Fixture, cx: &mut VisualTestContext) -> Entity<OpenDialog> {
    run_open_project(fixture, cx);
    modal(fixture, cx).expect("the dialog is open")
}

fn type_path(dialog: &Entity<OpenDialog>, path: &str, cx: &mut VisualTestContext) {
    let path = path.to_string();
    dialog.update_in(cx, |dialog, window, cx| {
        dialog
            .editor
            .update(cx, |editor, cx| editor.set_text(path, window, cx))
    });
    cx.run_until_parked();
}

fn field(dialog: &Entity<OpenDialog>, cx: &mut VisualTestContext) -> String {
    dialog.read_with(cx, |dialog, cx| dialog.editor.read(cx).text(cx))
}

fn status(dialog: &Entity<OpenDialog>, cx: &mut VisualTestContext) -> (String, StatusKind) {
    dialog.read_with(cx, |dialog, _| {
        let status = dialog.status().expect("a status line");
        (status.text.to_string(), status.kind)
    })
}

fn can_open(dialog: &Entity<OpenDialog>, cx: &mut VisualTestContext) -> bool {
    dialog.read_with(cx, |dialog, _| dialog.can_open())
}

/// The accessibility tree of a fresh frame.
fn a11y_nodes(cx: &mut VisualTestContext) -> Vec<Value> {
    cx.simulate_accessibility_activation();
    let json = cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        window.debug_a11y_tree_json().expect("a tree")
    });
    let tree: Value = serde_json::from_str(&json).expect("json");
    tree["nodes"]
        .as_object()
        .expect("nodes")
        .values()
        .map(|node| node["aria"].clone())
        .collect()
}

/// The sorted labels of the nodes with `role`.
fn labels(cx: &mut VisualTestContext, role: &str) -> Vec<String> {
    let mut labels: Vec<String> = a11y_nodes(cx)
        .iter()
        .filter(|node| node["role"] == role)
        .filter_map(|node| node["label"].as_str().map(str::to_string))
        .collect();
    labels.sort();
    labels
}

/// The button names, without the one the workspace behind the dialog draws.
fn dialog_buttons(cx: &mut VisualTestContext) -> Vec<String> {
    let mut buttons = labels(cx, "Button");
    buttons.retain(|label| label != "Open threads sidebar");
    buttons
}

fn bounds(id: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds(id)
        .unwrap_or_else(|| panic!("{id} is not shown"))
}

fn click(id: &'static str, cx: &mut VisualTestContext) {
    let center = bounds(id, cx).center();
    cx.simulate_click(center, Modifiers::none());
    cx.run_until_parked();
}

fn double_click(id: &'static str, cx: &mut VisualTestContext) {
    let position = bounds(id, cx).center();
    for click_count in [1, 2] {
        cx.simulate_event(gpui::MouseDownEvent {
            position,
            button: MouseButton::Left,
            modifiers: Modifiers::none(),
            click_count,
            first_mouse: false,
        });
        cx.simulate_event(gpui::MouseUpEvent {
            position,
            button: MouseButton::Left,
            modifiers: Modifiers::none(),
            click_count,
        });
    }
    cx.run_until_parked();
}

/// The shipped keymaps of this checkout.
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

/// A key is pressed down and released: a focused button also acts on the release.
fn press(key: &'static str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse(key).unwrap(),
    });
    cx.run_until_parked();
}

/// The folders of the active project.
fn active_roots(fixture: &Fixture, cx: &mut VisualTestContext) -> Vec<String> {
    fixture.multi.read_with(cx, |multi, cx| {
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

#[gpui::test]
async fn the_system_panel_stays_the_default(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    cx.update(|_, cx| {
        SettingsStore::update_global(cx, |store, cx| {
            store.update_user_settings(cx, |content| {
                content.workspace.use_system_path_prompts = Some(true);
            });
        })
    });
    assert!(!cx.cx.did_prompt_for_paths());
    run_open_project(&fixture, cx);
    assert!(cx.cx.did_prompt_for_paths());
    assert!(modal(&fixture, cx).is_none());
}

#[gpui::test]
async fn open_file_keeps_its_own_prompt(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    let asked = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = asked.clone();
    fixture.workspace.update(cx, |workspace, _| {
        workspace.set_prompt_for_open_path(Box::new(move |_, _, _, _, _| {
            count.set(count.get() + 1);
            oneshot::channel().1
        }));
    });
    // The dialog does not go through the replaceable prompt.
    run_open_project(&fixture, cx);
    assert!(modal(&fixture, cx).is_some());
    assert_eq!(asked.get(), 0);
    press_dismiss(&fixture, cx);
    let app_state = fixture.app_state.clone();
    fixture.workspace.update_in(cx, |workspace, window, cx| {
        open_choice::prompt_for_open_path_and_open(
            workspace,
            app_state,
            open_options(),
            OpenPathPromptMode::CurrentWindow,
            window,
            cx,
        )
    });
    cx.run_until_parked();
    assert_eq!(asked.get(), 1);
    assert!(modal(&fixture, cx).is_none());
}

fn press_dismiss(fixture: &Fixture, cx: &mut VisualTestContext) {
    let dialog = modal(fixture, cx).expect("open");
    dialog.update(cx, |_, cx| cx.emit(gpui::DismissEvent));
    cx.run_until_parked();
}

#[gpui::test]
async fn the_frame_is_the_boards_size(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    let dialog = open_dialog(&fixture, cx);
    type_path(&dialog, LARKSPUR, cx);
    let frame = bounds("zenith-open-dialog", cx);
    assert_eq!(frame.size.width, px(740.));
    assert_eq!(frame.size.height, px(459.));
    let list = bounds("zenith-open-box", cx);
    assert_eq!(list.size.width, px(700.));
    assert_eq!(list.size.height, px(284.));
    assert_eq!(list.origin.x - frame.origin.x, px(20.));
    let path = bounds("zenith-open-path", cx);
    assert_eq!(path.size.height, px(32.));
    assert_eq!(path.origin.y - frame.origin.y, px(45.));
    assert_eq!(list.origin.y - frame.origin.y, px(87.));
    let row = bounds("zenith-open-row-0", cx);
    assert_eq!(row.size.height, px(24.));
    assert_eq!(row.origin.y - list.origin.y, px(4.));
}

#[gpui::test]
async fn a_short_window_shrinks_the_list(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    cx.simulate_resize(size(px(1000.), px(420.)));
    let dialog = open_dialog(&fixture, cx);
    type_path(&dialog, LARKSPUR, cx);
    let frame = bounds("zenith-open-dialog", cx);
    assert_eq!(frame.size.height, px(388.));
    assert_eq!(bounds("zenith-open-box", cx).size.height, px(213.));
    let open = bounds("zenith-open-dialog-open", cx);
    assert!(open.bottom() <= frame.bottom(), "{open:?} in {frame:?}");
    assert!(frame.bottom() <= px(420.), "{frame:?}");
}

#[gpui::test]
async fn a_folder_lists_itself_then_its_folders(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    let dialog = open_dialog(&fixture, cx);
    for typed in [LARKSPUR, "/sites/larkspur-shop/"] {
        type_path(&dialog, typed, cx);
        assert_eq!(
            labels(cx, "ListBoxOption"),
            ["app", "larkspur-shop, Laravel project"],
            "{typed}"
        );
        let first = bounds("zenith-open-row-0", cx);
        let second = bounds("zenith-open-row-1", cx);
        assert!(first.origin.y < second.origin.y);
        assert!(cx.debug_bounds("zenith-open-row-2").is_none());
        assert!(cx.debug_bounds("zenith-open-kind").is_some());
        assert_eq!(
            status(&dialog, cx),
            (
                "Folder found: /sites/larkspur-shop".to_string(),
                StatusKind::Found
            )
        );
        assert!(can_open(&dialog, cx));
    }
    click("zenith-open-hidden", cx);
    assert_eq!(
        labels(cx, "ListBoxOption"),
        [".git", "app", "larkspur-shop, Laravel project"]
    );
    click("zenith-open-hidden", cx);
    assert_eq!(
        labels(cx, "ListBoxOption"),
        ["app", "larkspur-shop, Laravel project"]
    );
}

#[gpui::test]
async fn every_part_has_a_role_and_a_name(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    let dialog = open_dialog(&fixture, cx);
    type_path(&dialog, LARKSPUR, cx);
    assert_eq!(labels(cx, "Dialog"), ["Open Project"]);
    assert_eq!(labels(cx, "TextInput"), ["Folder path"]);
    assert_eq!(labels(cx, "ListBox"), ["Folders"]);
    assert_eq!(labels(cx, "CheckBox"), ["Show hidden folders"]);
    assert_eq!(dialog_buttons(cx), ["Cancel", "Open"]);
    assert_eq!(labels(cx, "Status"), ["Folder found: /sites/larkspur-shop"]);
    type_path(&dialog, "/sites/nope", cx);
    assert_eq!(labels(cx, "Alert"), ["/sites/nope does not exist"]);
    assert_eq!(
        labels(cx, "Status"),
        ["No folder at this path. Check the spelling or pick a folder from the list."]
    );
    assert_eq!(dialog_buttons(cx), ["Cancel", "Open, unavailable"]);
}

#[gpui::test]
async fn a_missing_path_cannot_be_opened(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    bind_keymaps(cx);
    let dialog = open_dialog(&fixture, cx);
    type_path(&dialog, "/sites/nope", cx);
    assert_eq!(
        status(&dialog, cx),
        ("/sites/nope does not exist".to_string(), StatusKind::Error)
    );
    assert!(cx.debug_bounds("zenith-open-missing").is_some());
    assert!(cx.debug_bounds("zenith-open-row-0").is_none());
    assert!(!can_open(&dialog, cx));
    press("enter", cx);
    click("zenith-open-dialog-open", cx);
    assert!(modal(&fixture, cx).is_some());
    assert!(active_roots(&fixture, cx).is_empty());
}

#[gpui::test]
async fn half_a_name_lists_the_matching_folders(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    let dialog = open_dialog(&fixture, cx);
    type_path(&dialog, "/sites/LARK", cx);
    assert_eq!(labels(cx, "ListBoxOption"), ["larkspur-shop"]);
    assert!(cx.debug_bounds("zenith-open-missing").is_none());
    assert!(cx.debug_bounds("zenith-open-status").is_none());
    assert!(!can_open(&dialog, cx));
    double_click("zenith-open-row-0", cx);
    assert_eq!(field(&dialog, cx), "/sites/larkspur-shop");
    assert!(can_open(&dialog, cx));
}

#[gpui::test]
async fn a_file_is_not_a_folder(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    let dialog = open_dialog(&fixture, cx);
    type_path(&dialog, "/sites/notes.txt", cx);
    assert_eq!(
        status(&dialog, cx),
        (
            "/sites/notes.txt is a file, not a folder".to_string(),
            StatusKind::Error
        )
    );
    assert!(!can_open(&dialog, cx));
}

/// A folder nobody may read, removed on drop.
struct Locked(std::path::PathBuf);

impl Locked {
    fn new() -> Self {
        use std::os::unix::fs::PermissionsExt as _;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| time.as_nanos());
        let path = std::env::temp_dir().join(format!("zenith-open-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        Self(path)
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o700)).ok();
        std::fs::remove_dir_all(&self.0).ok();
    }
}

#[gpui::test]
async fn a_folder_that_cannot_be_read_says_so(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    cx.executor().allow_parking();
    let locked = Locked::new();
    let real: Arc<dyn Fs> = RealFs::new(None, cx.executor());
    let project = fixture
        .workspace
        .read_with(cx, |workspace, _| workspace.project().clone());
    let lister = DirectoryLister::Local(project, real.clone());
    let app_state = fixture.app_state.clone();
    fixture.workspace.update_in(cx, |workspace, window, cx| {
        let weak = cx.weak_entity();
        workspace.toggle_modal(window, cx, |window, cx| {
            OpenDialog::new(
                lister,
                real,
                app_state,
                weak,
                OpenPathPromptMode::CurrentWindow,
                window,
                cx,
            )
        });
    });
    cx.run_until_parked();
    let dialog = modal(&fixture, cx).expect("open");
    type_path(&dialog, locked.0.to_str().unwrap(), cx);
    assert_eq!(
        status(&dialog, cx),
        (
            "Open stays disabled until a readable folder is chosen.".to_string(),
            StatusKind::Note
        )
    );
    assert!(cx.debug_bounds("zenith-open-denied").is_some());
    assert!(cx.debug_bounds("zenith-open-missing").is_none());
    assert!(!can_open(&dialog, cx));
}

#[gpui::test]
async fn a_failed_listing_is_named_by_what_is_there(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    let project = fixture
        .workspace
        .read_with(cx, |workspace, _| workspace.project().clone());
    let fs: Arc<dyn Fs> = fixture.fs.clone();
    let lister = DirectoryLister::Local(project, fs.clone());
    for (typed, failure) in [
        ("/sites/notes.txt", Failure::IsFile),
        ("/sites/nope", Failure::Missing),
        ("/sites/nope/", Failure::Missing),
        ("sites", Failure::Missing),
    ] {
        let answer = model::read(lister.clone(), fs.clone(), typed.into(), cx.to_async()).await;
        assert_eq!(
            answer,
            Answer::Failed {
                failure,
                shown: typed.trim_end_matches('/').to_string()
            },
            "{typed}"
        );
    }
    let empty = model::read(lister, fs, String::new(), cx.to_async()).await;
    assert_eq!(empty, Answer::Empty);
}

/// Holds the next listing of `path` back until the sender is used.
fn hold_listing(fixture: &Fixture, path: &str) -> oneshot::Sender<()> {
    let (release, held) = oneshot::channel();
    fixture.fs.before_read_dir(
        path,
        Box::pin(async move {
            held.await.ok();
        }),
    );
    release
}

fn loading_rows(cx: &mut VisualTestContext) -> usize {
    [
        "zenith-open-loading-0",
        "zenith-open-loading-1",
        "zenith-open-loading-2",
        "zenith-open-loading-3",
        "zenith-open-loading-4",
    ]
    .into_iter()
    .filter(|id| cx.debug_bounds(id).is_some())
    .count()
}

#[gpui::test]
async fn loading_rows_wait_150_ms(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    let dialog = open_dialog(&fixture, cx);
    let release = hold_listing(&fixture, LARKSPUR);
    type_path(&dialog, LARKSPUR, cx);
    cx.executor().advance_clock(Duration::from_millis(149));
    cx.run_until_parked();
    assert_eq!(loading_rows(cx), 0);
    cx.executor().advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    assert_eq!(loading_rows(cx), 5);
    assert_eq!(
        status(&dialog, cx),
        (
            "Reading folder… Esc cancels".to_string(),
            StatusKind::Loading
        )
    );
    assert!(!can_open(&dialog, cx));
    release.send(()).ok();
    cx.run_until_parked();
    assert_eq!(loading_rows(cx), 0);
    assert!(can_open(&dialog, cx));
}

#[gpui::test]
async fn a_late_answer_never_replaces_a_newer_one(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    let dialog = open_dialog(&fixture, cx);
    let release = hold_listing(&fixture, "/sites/slow");
    type_path(&dialog, "/sites/slow", cx);
    type_path(&dialog, LARKSPUR, cx);
    release.send(()).ok();
    cx.run_until_parked();
    assert_eq!(
        labels(cx, "ListBoxOption"),
        ["app", "larkspur-shop, Laravel project"]
    );
    assert_eq!(status(&dialog, cx).0, "Folder found: /sites/larkspur-shop");
}

#[gpui::test]
async fn enter_opens_the_folder_in_the_field_not_the_selected_row(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    bind_keymaps(cx);
    let dialog = open_dialog(&fixture, cx);
    type_path(&dialog, LARKSPUR, cx);
    click("zenith-open-row-1", cx);
    assert!(
        a11y_nodes(cx)
            .iter()
            .any(|node| node["label"] == "app" && node["selected"] == true)
    );
    press("enter", cx);
    assert!(modal(&fixture, cx).is_none());
    assert_eq!(active_roots(&fixture, cx), [LARKSPUR]);
}

#[gpui::test]
async fn open_asks_where_when_a_project_is_open(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    let project = fixture
        .workspace
        .read_with(cx, |workspace, _| workspace.project().clone());
    project
        .update(cx, |project, cx| {
            project.find_or_create_worktree("/sites/slow", true, cx)
        })
        .await
        .unwrap();
    cx.run_until_parked();
    let dialog = open_dialog(&fixture, cx);
    assert_eq!(field(&dialog, cx), "/sites/slow");
    type_path(&dialog, LARKSPUR, cx);
    click("zenith-open-dialog-open", cx);
    assert!(modal(&fixture, cx).is_none());
    let asks = fixture.workspace.read_with(cx, |workspace, cx| {
        workspace.active_modal::<OpenProjectDialog>(cx).is_some()
    });
    assert!(asks);
}

#[gpui::test]
async fn escape_and_cancel_open_nothing(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    bind_keymaps(cx);
    let dialog = open_dialog(&fixture, cx);
    type_path(&dialog, LARKSPUR, cx);
    press("escape", cx);
    assert!(modal(&fixture, cx).is_none());
    assert!(active_roots(&fixture, cx).is_empty());

    let dialog = open_dialog(&fixture, cx);
    type_path(&dialog, LARKSPUR, cx);
    click("zenith-open-dialog-cancel", cx);
    assert!(modal(&fixture, cx).is_none());
    assert!(active_roots(&fixture, cx).is_empty());
}

#[derive(Debug, PartialEq)]
enum Stop {
    Field,
    Cancel,
    Open,
    /// The checkbox has no handle of ours.
    Other,
}

fn stop(dialog: &Entity<OpenDialog>, cx: &mut VisualTestContext) -> Stop {
    dialog.update_in(cx, |dialog, window, cx| {
        assert!(window.focused(cx).is_some(), "focus was lost");
        if dialog.editor.focus_handle(cx).is_focused(window) {
            Stop::Field
        } else if dialog.cancel_focus.is_focused(window) {
            Stop::Cancel
        } else if dialog.open_focus.is_focused(window) {
            Stop::Open
        } else {
            Stop::Other
        }
    })
}

#[gpui::test]
async fn tab_visits_every_control_and_returns_to_the_field(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    bind_keymaps(cx);
    let dialog = open_dialog(&fixture, cx);
    type_path(&dialog, LARKSPUR, cx);
    assert_eq!(stop(&dialog, cx), Stop::Field);
    for expected in [Stop::Other, Stop::Cancel, Stop::Open, Stop::Field] {
        press("tab", cx);
        assert_eq!(stop(&dialog, cx), expected);
    }
    for expected in [Stop::Open, Stop::Cancel, Stop::Other, Stop::Field] {
        press("shift-tab", cx);
        assert_eq!(stop(&dialog, cx), expected);
    }
    // The one stop without a handle is the checkbox: Space toggles it.
    press("tab", cx);
    press("space", cx);
    assert!(dialog.read_with(cx, |dialog, _| dialog.show_hidden));
    // Enter there presses Open, as in a native dialog.
    press("enter", cx);
    assert!(modal(&fixture, cx).is_none());
    assert_eq!(active_roots(&fixture, cx), [LARKSPUR]);
}

#[gpui::test]
async fn enter_on_cancel_cancels(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    bind_keymaps(cx);
    let dialog = open_dialog(&fixture, cx);
    type_path(&dialog, LARKSPUR, cx);
    press("tab", cx);
    press("tab", cx);
    assert_eq!(stop(&dialog, cx), Stop::Cancel);
    press("enter", cx);
    assert!(modal(&fixture, cx).is_none());
    assert!(active_roots(&fixture, cx).is_empty());
}

#[gpui::test]
async fn a_click_on_the_dialog_leaves_the_keys_in_the_field(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    let dialog = open_dialog(&fixture, cx);
    type_path(&dialog, LARKSPUR, cx);
    let title = bounds("zenith-open-dialog", cx).origin + gpui::point(px(30.), px(20.));
    cx.simulate_click(title, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(stop(&dialog, cx), Stop::Field);
    assert_eq!(Path::new(&field(&dialog, cx)), Path::new(LARKSPUR));
}

#[gpui::test]
async fn a_path_with_dots_opens_the_folder_it_leads_to(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    bind_keymaps(cx);
    let dialog = open_dialog(&fixture, cx);
    type_path(&dialog, "/sites/larkspur-shop/app/..", cx);
    assert_eq!(
        labels(cx, "ListBoxOption"),
        ["app", "larkspur-shop, Laravel project"]
    );
    press("enter", cx);
    assert_eq!(active_roots(&fixture, cx), [LARKSPUR]);
}

#[gpui::test]
async fn a_folder_that_cannot_be_resolved_is_not_offered(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    let project = fixture
        .workspace
        .read_with(cx, |workspace, _| workspace.project().clone());
    let lister = DirectoryLister::Local(project, fixture.fs.clone());
    // Lists the folder, but cannot resolve it: this file system does not have it.
    let without: Arc<dyn Fs> = FakeFs::new(cx.executor());
    let answer = model::read(lister, without, LARKSPUR.into(), cx.to_async()).await;
    assert_eq!(
        answer,
        Answer::Failed {
            failure: Failure::Missing,
            shown: LARKSPUR.to_string()
        }
    );
}

/// Attaches `typed` to the project of `open`, with `/code/a` trusted. Returns each folder of
/// the project and whether the trust store trusts it.
async fn attach_with_trust(
    cx: &mut TestAppContext,
    open: &str,
    typed: &str,
) -> Vec<(String, bool)> {
    let (fixture, cx) = setup_with(cx, &[open], true).await;
    cx.update(|_, cx| {
        SettingsStore::update_global(cx, |store, cx| {
            store.update_user_settings(cx, |content| {
                content
                    .zenith
                    .get_or_insert_default()
                    .open_project
                    .get_or_insert_default()
                    .window = Some(ZenithOpenProjectWindow::Attach);
            });
        })
    });
    let project = fixture
        .workspace
        .read_with(cx, |workspace, _| workspace.project().clone());
    let worktree_store = project.read_with(cx, |project, _| project.worktree_store());
    let trusted = cx
        .update(|_, cx| TrustedWorktrees::try_get_global(cx))
        .expect("the trust store");
    trusted.update(cx, |trusted, cx| {
        let paths = [PathTrust::AbsPath("/code/a".into())];
        trusted.trust(&worktree_store, paths.into_iter().collect(), cx)
    });
    let dialog = open_dialog(&fixture, cx);
    type_path(&dialog, typed, cx);
    click("zenith-open-dialog-open", cx);
    let folders: Vec<_> = project.read_with(cx, |project, cx| {
        project
            .visible_worktrees(cx)
            .map(|tree| (tree.read(cx).id(), tree.read(cx).abs_path()))
            .collect()
    });
    folders
        .into_iter()
        .map(|(id, path)| {
            let trusted =
                trusted.update(cx, |trusted, cx| trusted.can_trust(&worktree_store, id, cx));
            (path.to_string_lossy().into_owned(), trusted)
        })
        .collect()
}

#[gpui::test]
async fn an_attached_path_is_trusted_by_where_it_leads(cx: &mut TestAppContext) {
    assert_eq!(
        attach_with_trust(cx, "/code/a", "/code/a/../evil").await,
        [
            ("/code/a".to_string(), true),
            ("/code/evil".to_string(), false)
        ]
    );
}

#[gpui::test]
async fn an_attached_subfolder_of_a_trusted_folder_is_trusted(cx: &mut TestAppContext) {
    assert_eq!(
        attach_with_trust(cx, "/code/other", "/code/a/sub").await,
        [
            ("/code/other".to_string(), false),
            ("/code/a/sub".to_string(), true)
        ]
    );
}

#[gpui::test]
async fn typing_continues_at_the_end_of_the_path(cx: &mut TestAppContext) {
    let (fixture, cx) = setup_with(cx, &["/code/a"], false).await;
    let dialog = open_dialog(&fixture, cx);
    cx.simulate_input("/sub");
    cx.run_until_parked();
    assert_eq!(field(&dialog, cx), "/code/a/sub");

    type_path(&dialog, "/sites/LARK", cx);
    double_click("zenith-open-row-0", cx);
    cx.simulate_input("/app");
    cx.run_until_parked();
    assert_eq!(field(&dialog, cx), "/sites/larkspur-shop/app");
}

#[gpui::test]
async fn an_entered_row_leaves_the_cursor_at_the_end(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    bind_keymaps(cx);
    let dialog = open_dialog(&fixture, cx);
    type_path(&dialog, "sites/LARK", cx);
    cx.simulate_keystrokes("home");
    cx.simulate_input("/");
    cx.run_until_parked();
    assert_eq!(field(&dialog, cx), "/sites/LARK");
    cx.simulate_keystrokes("home");
    double_click("zenith-open-row-0", cx);
    cx.simulate_input("/app");
    cx.run_until_parked();
    assert_eq!(field(&dialog, cx), "/sites/larkspur-shop/app");
}

fn click_number(id: &'static str, click_count: usize, cx: &mut VisualTestContext) {
    let position = bounds(id, cx).center();
    cx.simulate_event(gpui::MouseDownEvent {
        position,
        button: MouseButton::Left,
        modifiers: Modifiers::none(),
        click_count,
        first_mouse: false,
    });
    cx.simulate_event(gpui::MouseUpEvent {
        position,
        button: MouseButton::Left,
        modifiers: Modifiers::none(),
        click_count,
    });
    cx.run_until_parked();
}

#[gpui::test]
async fn only_the_second_click_enters_a_folder(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    fixture
        .fs
        .insert_tree("/sites/deep", json!({ "a": { "b": { "c": {} } } }))
        .await;
    let dialog = open_dialog(&fixture, cx);
    type_path(&dialog, "/sites/deep", cx);
    for click_count in [1, 2, 3] {
        click_number("zenith-open-row-1", click_count, cx);
    }
    assert_eq!(field(&dialog, cx), "/sites/deep/a");
}

/// Types `/sites/slow` with its listing held back until the sender is used.
fn type_slow(
    fixture: &Fixture,
    dialog: &Entity<OpenDialog>,
    cx: &mut VisualTestContext,
) -> oneshot::Sender<()> {
    let release = hold_listing(fixture, "/sites/slow");
    type_path(dialog, "/sites/slow", cx);
    release
}

#[gpui::test]
async fn enter_during_a_read_opens_that_folder_once_it_is_read(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    bind_keymaps(cx);
    let dialog = open_dialog(&fixture, cx);
    type_path(&dialog, LARKSPUR, cx);
    let release = type_slow(&fixture, &dialog, cx);
    // Off from the first moment, before the loading rows.
    assert!(!can_open(&dialog, cx));
    press("enter", cx);
    cx.executor().advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
    press("enter", cx);
    assert!(modal(&fixture, cx).is_some());
    assert!(active_roots(&fixture, cx).is_empty());
    release.send(()).ok();
    cx.run_until_parked();
    assert!(modal(&fixture, cx).is_none());
    assert_eq!(active_roots(&fixture, cx), ["/sites/slow"]);
}

#[gpui::test]
async fn an_edit_drops_a_waiting_enter(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    bind_keymaps(cx);
    let dialog = open_dialog(&fixture, cx);
    let release = type_slow(&fixture, &dialog, cx);
    press("enter", cx);
    type_path(&dialog, LARKSPUR, cx);
    release.send(()).ok();
    cx.run_until_parked();
    assert!(modal(&fixture, cx).is_some());
    assert!(active_roots(&fixture, cx).is_empty());
}

#[gpui::test]
async fn escape_drops_a_waiting_enter(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    bind_keymaps(cx);
    let dialog = open_dialog(&fixture, cx);
    let release = type_slow(&fixture, &dialog, cx);
    press("enter", cx);
    press("escape", cx);
    // `dialog` still holds the view, so its read finishes.
    release.send(()).ok();
    cx.run_until_parked();
    assert!(modal(&fixture, cx).is_none());
    assert!(active_roots(&fixture, cx).is_empty());
    assert_eq!(field(&dialog, cx), "/sites/slow");
}

#[gpui::test]
async fn escape_during_a_read_closes_and_opens_nothing(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    bind_keymaps(cx);
    let dialog = open_dialog(&fixture, cx);
    let release = type_slow(&fixture, &dialog, cx);
    cx.executor().advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
    assert_eq!(status(&dialog, cx).1, StatusKind::Loading);
    press("escape", cx);
    assert!(modal(&fixture, cx).is_none());
    release.send(()).ok();
    cx.run_until_parked();
    assert!(modal(&fixture, cx).is_none());
    assert!(active_roots(&fixture, cx).is_empty());
}

#[gpui::test]
async fn hidden_characters_in_names_are_shown_escaped(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    fixture
        .fs
        .insert_tree("/sites/odd", json!({ "a\u{202e}b\u{7}": {} }))
        .await;
    let dialog = open_dialog(&fixture, cx);
    type_path(&dialog, "/sites/odd", cx);
    assert_eq!(labels(cx, "ListBoxOption"), [r"a\u{202e}b\u{7}", "odd"]);
    double_click("zenith-open-row-1", cx);
    assert_eq!(field(&dialog, cx), "/sites/odd/a\u{202e}b\u{7}");
    assert_eq!(labels(cx, "ListBoxOption"), [r"a\u{202e}b\u{7}"]);
    assert_eq!(
        status(&dialog, cx).0,
        r"Folder found: /sites/odd/a\u{202e}b\u{7}"
    );
    type_path(&dialog, "/sites/\u{202e}", cx);
    assert_eq!(status(&dialog, cx).0, r"/sites/\u{202e} does not exist");
}

#[gpui::test]
async fn typing_a_folder_reads_nothing_about_git(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    let dialog = open_dialog(&fixture, cx);
    let before = fixture.fs.metadata_call_count();
    type_path(&dialog, LARKSPUR, cx);
    assert!(cx.debug_bounds("zenith-open-kind").is_some());
    // One for each listed entry: `.git`, `app`, `artisan` and `composer.json`.
    assert_eq!(fixture.fs.metadata_call_count() - before, 4);
}

/// A folder with links that lead nowhere, removed on drop.
struct Links(std::path::PathBuf);

impl Links {
    fn new() -> Self {
        use std::os::unix::fs::symlink;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| time.as_nanos());
        let path =
            std::env::temp_dir().join(format!("zenith-links-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("file"), "f").unwrap();
        symlink(path.join("nowhere"), path.join("broken")).unwrap();
        symlink(path.join("loop"), path.join("loop")).unwrap();
        symlink(path.join("file"), path.join("to-file")).unwrap();
        Self(path)
    }
}

impl Drop for Links {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

#[gpui::test]
async fn a_link_that_leads_nowhere_is_not_called_a_file(cx: &mut TestAppContext) {
    let (fixture, cx) = setup(cx).await;
    cx.executor().allow_parking();
    let links = Links::new();
    let real: Arc<dyn Fs> = RealFs::new(None, cx.executor());
    let project = fixture
        .workspace
        .read_with(cx, |workspace, _| workspace.project().clone());
    let lister = DirectoryLister::Local(project, real.clone());
    for (name, failure) in [
        ("broken", Failure::Missing),
        ("loop", Failure::Missing),
        ("to-file", Failure::IsFile),
    ] {
        let typed = links.0.join(name).to_string_lossy().into_owned();
        let answer = model::read(lister.clone(), real.clone(), typed.clone(), cx.to_async()).await;
        assert_eq!(
            answer,
            Answer::Failed {
                failure,
                shown: typed
            },
            "{name}"
        );
    }
}
