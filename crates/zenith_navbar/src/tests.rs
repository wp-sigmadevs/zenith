use std::path::Path;

use editor::Editor;
use gpui::BorrowAppContext as _;
use gpui::{Entity, Focusable as _, TestAppContext, VisualTestContext, px};
use project::Project;
use serde_json::json;
use settings::{SettingsStore, ZenithNavbarSettingsContent, ZenithSettingsContent};
use util::rel_path::RelPath;
use workspace::{AppState, MultiWorkspace, Workspace};

use crate::{JumpToNavigationBar, NavBar, SelectNextSegment, SelectPreviousSegment, children};

pub(crate) async fn setup(
    cx: &mut TestAppContext,
) -> (Entity<Project>, Entity<Workspace>, &mut VisualTestContext) {
    setup_with(cx, true).await
}

pub(crate) async fn setup_with(
    cx: &mut TestAppContext,
    enabled: bool,
) -> (Entity<Project>, Entity<Workspace>, &mut VisualTestContext) {
    let app_state = cx.update(|cx| {
        let app_state = AppState::test(cx);
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content.zenith = Some(ZenithSettingsContent {
                    navbar: Some(ZenithNavbarSettingsContent {
                        enabled: Some(enabled),
                    }),
                    ..Default::default()
                });
            });
        });
        editor::init(cx);
        workspace::init(app_state.clone(), cx);
        crate::init(cx);
        app_state
    });
    app_state
        .fs
        .as_fake()
        .insert_tree(
            "/project",
            json!({
                ".github": { "workflows": { "unit-tests.yml": "on: push\n", "lint.yml": "" } },
                "src": { "b.txt": "", "Zeta": {}, "A.txt": "", "alpha": {} },
            }),
        )
        .await;
    let project = Project::test(app_state.fs.clone(), [Path::new("/project")], cx).await;
    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
    cx.run_until_parked();
    (project, workspace, cx)
}

fn bar(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<NavBar> {
    workspace
        .read_with(cx, |workspace, cx| {
            workspace.status_bar().read(cx).item_of_type::<NavBar>()
        })
        .expect("navigation bar is in the status bar")
}

fn labels(bar: &Entity<NavBar>, cx: &mut VisualTestContext) -> Vec<String> {
    bar.read_with(cx, |bar, cx| {
        bar.segments(cx)
            .into_iter()
            .map(|segment| segment.label)
            .collect()
    })
}

#[gpui::test]
async fn test_bar_follows_the_active_file_and_keyboard_moves_between_popups(
    cx: &mut TestAppContext,
) {
    let (_, workspace, cx) = setup(cx).await;
    let bar = bar(&workspace, cx);
    assert!(labels(&bar, cx).is_empty(), "hidden without an item");

    workspace
        .update_in(cx, |workspace, window, cx| {
            workspace.open_abs_path(
                "/project/.github/workflows/unit-tests.yml".into(),
                workspace::OpenOptions::default(),
                window,
                cx,
            )
        })
        .await
        .expect("file opens")
        .downcast::<Editor>()
        .expect("an editor");
    cx.run_until_parked();
    assert_eq!(
        labels(&bar, cx),
        ["project", ".github", "workflows", "unit-tests.yml"]
    );
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("zenith-navbar").is_some());

    cx.dispatch_action(JumpToNavigationBar);
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(bar.read_with(cx, |bar, _| bar.open_segment()), Some(3));

    cx.dispatch_action(SelectPreviousSegment);
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(bar.read_with(cx, |bar, _| bar.open_segment()), Some(2));

    for _ in 0..2 {
        cx.dispatch_action(SelectNextSegment);
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    assert_eq!(
        bar.read_with(cx, |bar, _| bar.open_segment()),
        Some(3),
        "stops at the last segment"
    );

    cx.dispatch_action(menu::Cancel);
    cx.run_until_parked();
    assert_eq!(bar.read_with(cx, |bar, _| bar.open_segment()), None);
}

/// Board 68: 12 px text, a 12 px icon on every part, 2/5 px padding and 6 px gaps.
#[gpui::test]
async fn test_bar_parts_match_board_68_sizes(cx: &mut TestAppContext) {
    let (_, workspace, cx) = setup(cx).await;
    cx.update(|window, cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| content.theme.ui_font_size = Some(16.0.into()))
        });
        window.refresh();
    });
    workspace
        .update_in(cx, |workspace, window, cx| {
            workspace.open_abs_path(
                "/project/.github/workflows/unit-tests.yml".into(),
                workspace::OpenOptions::default(),
                window,
                cx,
            )
        })
        .await
        .expect("file opens");
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let mut painted = |selector: &'static str| cx.debug_bounds(selector).unwrap_or_default();
    let segments = [
        painted("zenith-navbar-segment-0"),
        painted("zenith-navbar-segment-1"),
        painted("zenith-navbar-segment-2"),
        painted("zenith-navbar-segment-3"),
    ];
    let icons = [
        painted("zenith-navbar-icon-0"),
        painted("zenith-navbar-icon-1"),
        painted("zenith-navbar-icon-2"),
        painted("zenith-navbar-icon-3"),
    ];
    let label = painted("zenith-navbar-label-0");
    let separator = painted("zenith-navbar-sep-1");
    assert_eq!(
        icons.map(|icon| (icon.size.width, icon.size.height)),
        [(px(12.), px(12.)); 4],
        "an icon on every part"
    );
    let measured = [
        ("segment left padding", icons[0].left() - segments[0].left()),
        ("icon to label", label.left() - icons[0].right()),
        ("segment right padding", segments[0].right() - label.right()),
        // A 12 px line at 1.4 and 2 px above and below.
        ("segment height", segments[0].size.height),
        (
            "segment to separator",
            separator.left() - segments[0].right(),
        ),
        (
            "separator to segment",
            segments[1].left() - separator.right(),
        ),
    ];
    assert_eq!(
        measured,
        [
            ("segment left padding", px(5.)),
            ("icon to label", px(4.)),
            ("segment right padding", px(5.)),
            ("segment height", px(21.)),
            ("segment to separator", px(6.)),
            ("separator to segment", px(6.)),
        ]
    );
}

/// Opens the workflow file and draws the bar; the editor has focus.
async fn open_workflow(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) -> Entity<Editor> {
    let editor = workspace
        .update_in(cx, |workspace, window, cx| {
            workspace.open_abs_path(
                "/project/.github/workflows/unit-tests.yml".into(),
                workspace::OpenOptions::default(),
                window,
                cx,
            )
        })
        .await
        .expect("file opens")
        .downcast::<Editor>()
        .expect("an editor");
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    editor
}

fn click_part(selector: &'static str, cx: &mut VisualTestContext) {
    let part = cx.debug_bounds(selector).expect("a part of the bar");
    cx.simulate_click(part.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui::test]
async fn test_escape_after_opening_a_part_returns_focus_to_the_editor(cx: &mut TestAppContext) {
    let (_, workspace, cx) = setup(cx).await;
    let bar = bar(&workspace, cx);
    let editor = open_workflow(&workspace, cx).await;
    let focused = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| editor.focus_handle(cx).is_focused(window))
    };
    assert!(focused(cx));

    click_part("zenith-navbar-segment-1", cx);
    assert_eq!(bar.read_with(cx, |bar, _| bar.open_segment()), Some(1));
    cx.dispatch_action(menu::Cancel);
    cx.run_until_parked();
    assert_eq!(bar.read_with(cx, |bar, _| bar.open_segment()), None);
    assert!(focused(cx), "after a click");

    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.dispatch_action(JumpToNavigationBar);
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.dispatch_action(menu::Cancel);
    cx.run_until_parked();
    assert!(focused(cx), "after Jump to Navigation Bar");
}

/// The label and pressed state of every part, as a screen reader gets them.
fn pressed_parts(cx: &mut VisualTestContext) -> Vec<(String, String)> {
    cx.simulate_accessibility_activation();
    let json = cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        window.debug_a11y_tree_json().expect("a tree")
    });
    let tree: serde_json::Value = serde_json::from_str(&json).expect("json");
    let nodes = tree["nodes"].as_object().expect("nodes");
    ["project", ".github", "workflows", "unit-tests.yml"]
        .iter()
        .flat_map(|label| {
            nodes
                .values()
                .map(|node| &node["aria"])
                .filter(|aria| aria["role"] == "Button" && aria["label"] == *label)
                .map(|aria| {
                    let toggled = aria["toggled"].as_str().unwrap_or("none");
                    (label.to_string(), toggled.to_string())
                })
        })
        .collect()
}

#[gpui::test]
async fn test_the_open_part_is_pressed_for_screen_readers(cx: &mut TestAppContext) {
    let (_, workspace, cx) = setup(cx).await;
    open_workflow(&workspace, cx).await;
    let states = |pressed: [&str; 4]| {
        ["project", ".github", "workflows", "unit-tests.yml"]
            .into_iter()
            .zip(pressed)
            .map(|(label, state)| (label.to_string(), state.to_string()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        pressed_parts(cx),
        states(["False", "False", "False", "False"])
    );
    click_part("zenith-navbar-segment-1", cx);
    assert_eq!(
        pressed_parts(cx),
        states(["False", "True", "False", "False"])
    );
}

#[gpui::test]
async fn test_folder_popup_lists_folders_first_then_files(cx: &mut TestAppContext) {
    let (project, _, cx) = setup(cx).await;
    let worktree_id = project.read_with(cx, |project, cx| {
        project
            .worktrees(cx)
            .next()
            .expect("a worktree")
            .read(cx)
            .id()
    });
    let names = |files_only: bool, cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            children(
                &project,
                worktree_id,
                RelPath::from_unix_str("src").unwrap(),
                files_only,
                cx,
            )
            .into_iter()
            .map(|(path, _)| path.file_name().unwrap().to_string())
            .collect::<Vec<_>>()
        })
    };
    assert_eq!(names(false, cx), ["alpha", "Zeta", "A.txt", "b.txt"]);
    assert_eq!(names(true, cx), ["A.txt", "b.txt"]);
}

fn has_bar(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
    workspace.read_with(cx, |workspace, cx| {
        workspace
            .status_bar()
            .read(cx)
            .item_of_type::<NavBar>()
            .is_some()
    })
}

#[gpui::test]
async fn test_navbar_enabled_adds_the_bar(cx: &mut TestAppContext) {
    let (_, workspace, cx) = setup_with(cx, true).await;
    assert!(has_bar(&workspace, cx));
}

#[gpui::test]
async fn test_navbar_disabled_omits_the_bar(cx: &mut TestAppContext) {
    let (_, workspace, cx) = setup_with(cx, false).await;
    assert!(!has_bar(&workspace, cx));
}
