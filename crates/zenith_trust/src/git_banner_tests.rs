//! The read-only repository strip. The project is a fake one at the path of a real folder,
//! because approval looks at the real disk.

use std::{fs, path::PathBuf};

use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext, px, size};
use tempfile::TempDir;
use workspace::Workspace;
use zenith_local_settings_trust::containment;

use crate::{
    git_banner::{ApproveRepository, DismissReadOnlyBanner},
    restricted_tests::{click, draw, init_app, open_project},
};

struct Fixture {
    _temp: TempDir,
    root: PathBuf,
    workspace: Entity<Workspace>,
}

/// Opens a repository in a folder that the agent could write to before the repository was known.
async fn open(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    cx.executor().allow_parking();
    let temp = TempDir::new().unwrap();
    let root = temp.path().canonicalize().unwrap().join("shop");
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::write(root.join(".git/config"), "").unwrap();
    let app_state = init_app(cx);
    cx.update(|cx| {
        cx.set_global(db::AppDatabase::test_new());
        containment::record_command(vec![root.clone()], Vec::new(), cx)
    })
    .await
    .unwrap();
    app_state
        .fs
        .as_fake()
        .insert_tree(&root, serde_json::json!({ ".git": {} }))
        .await;
    let (_, workspace, cx) = open_project(&app_state, &[root.to_str().unwrap()], cx).await;
    let fixture = Fixture {
        _temp: temp,
        root,
        workspace,
    };
    (fixture, cx)
}

fn shown(cx: &mut VisualTestContext) -> bool {
    draw(cx);
    cx.debug_bounds("zenith-read-only-banner").is_some()
}

/// The save goes through a real thread, so give it time.
fn wait_until_hidden(cx: &mut VisualTestContext) -> bool {
    (0..200).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(10));
        !shown(cx)
    })
}

fn is_contained(fixture: &Fixture) -> bool {
    git::zenith_containment::is_contained(&fixture.root.join(".git"), &fixture.root)
}

#[gpui::test]
async fn approve_makes_the_repository_writable_and_hides_the_strip(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx).await;
    assert!(shown(cx));
    assert!(is_contained(&fixture));

    click("zenith-approve-repository", cx);
    assert!(wait_until_hidden(cx));
    assert!(!is_contained(&fixture));
}

#[gpui::test]
async fn a_refused_approval_says_why_and_keeps_the_strip(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx).await;
    fs::hard_link(fixture.root.join(".git/config"), fixture.root.join("alias")).unwrap();

    click("zenith-approve-repository", cx);
    let told = (0..200).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(10));
        cx.run_until_parked();
        fixture
            .workspace
            .read_with(cx, |workspace, _| !workspace.notification_ids().is_empty())
    });
    assert!(told);
    assert!(shown(cx));
    assert!(is_contained(&fixture));
}

#[gpui::test]
async fn dismiss_hides_the_strip_only_and_the_command_still_approves(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx).await;
    click("zenith-read-only-banner-dismiss", cx);
    assert!(!shown(cx));
    assert!(is_contained(&fixture));

    cx.dispatch_action(ApproveRepository);
    let approved = (0..200).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(10));
        cx.run_until_parked();
        !is_contained(&fixture)
    });
    assert!(approved);
}

#[gpui::test]
async fn an_ordinary_repository_has_no_strip(cx: &mut TestAppContext) {
    let app_state = init_app(cx);
    let root = "/git-banner/ordinary";
    app_state
        .fs
        .as_fake()
        .insert_tree(root, serde_json::json!({ ".git": {} }))
        .await;
    let (_, _, cx) = open_project(&app_state, &[root], cx).await;
    assert!(!shown(cx));
}

#[gpui::test]
async fn the_strip_fits_narrow_windows(cx: &mut TestAppContext) {
    let (_fixture, cx) = open(cx).await;
    for width in [1000., 640., 360.] {
        cx.simulate_resize(size(px(width), px(500.)));
        assert!(shown(cx));
        let strip = cx.debug_bounds("zenith-read-only-banner").unwrap();
        assert!(strip.right() <= px(width), "{width}: {strip:?}");
        for part in [
            "zenith-approve-repository",
            "zenith-read-only-banner-dismiss",
        ] {
            let part_bounds = cx.debug_bounds(part).unwrap();
            assert!(
                part_bounds.left() >= strip.left() && part_bounds.right() <= strip.right(),
                "{width}: {part} {part_bounds:?} in {strip:?}"
            );
        }
    }
}

#[gpui::test]
async fn an_unreadable_database_offers_no_approval(cx: &mut TestAppContext) {
    let app_state = init_app(cx);
    let root = "/git-banner/unreadable";
    let database = db::AppDatabase::test_new();
    cx.update(|cx| cx.set_global(database));
    let store = cx.update(|cx| db::kvp::KeyValueStore::global(cx));
    store
        .write_kvp("zenith_agent_containment".into(), "not json".into())
        .await
        .unwrap();
    app_state
        .fs
        .as_fake()
        .insert_tree(root, serde_json::json!({ ".git": {} }))
        .await;
    let (_, _, cx) = open_project(&app_state, &[root], cx).await;
    assert!(shown(cx));
    assert!(cx.debug_bounds("zenith-read-only-banner-dismiss").is_some());
    assert!(cx.debug_bounds("zenith-approve-repository").is_none());
}

#[gpui::test]
async fn the_command_palette_can_dismiss_the_strip(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx).await;
    assert!(shown(cx));
    cx.dispatch_action(DismissReadOnlyBanner);
    assert!(!shown(cx));
    assert!(is_contained(&fixture));
}

/// Clicks a button of the only message, which sits in the bottom right corner of the window, and
/// closes it. The buttons are drawn by `workspace` and have no name here.
fn click_message_button(leftmost: bool, workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    cx.simulate_resize(size(px(900.), px(600.)));
    let mut columns: Vec<_> = (0..50).map(|step| 480. + 8. * step as f32).collect();
    if !leftmost {
        columns.reverse();
    }
    for y in (0..15).map(|step| 590. - 10. * step as f32) {
        for x in &columns {
            draw(cx);
            cx.simulate_click(gpui::point(px(*x), px(y)), gpui::Modifiers::none());
            cx.run_until_parked();
            if workspace.read_with(cx, |workspace, _| workspace.notification_ids().is_empty()) {
                return;
            }
        }
    }
    panic!("no button was found");
}

/// Another read-only repository next to the active one, with the message that git failed there.
fn fail_elsewhere(
    fixture: &Fixture,
    logged: &std::rc::Rc<std::cell::Cell<bool>>,
    cx: &mut VisualTestContext,
) {
    let project = fixture
        .workspace
        .read_with(cx, |workspace, _| workspace.project().clone());
    let nested = fixture.root.join("nested");
    let (active, failed) = cx.update(|_, cx| {
        let project = project.read(cx);
        let repositories = project.repositories(cx);
        let failed = repositories
            .values()
            .find(|repository| *repository.read(cx).work_directory_abs_path == *nested)
            .unwrap()
            .clone();
        (project.active_repository(cx).unwrap(), failed)
    });
    assert_ne!(active, failed);
    let logged = logged.clone();
    cx.update(|_, cx| {
        assert!(crate::needs_approval(&project, &failed, cx));
        crate::show_git_error(
            fixture.workspace.clone(),
            &failed,
            "commit",
            move |_, _, _| logged.set(true),
            cx,
        );
    });
    cx.run_until_parked();
}

async fn open_with_nested(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    let (fixture, cx) = open(cx).await;
    let nested = fixture.root.join("nested");
    fs::create_dir_all(nested.join(".git")).unwrap();
    fs::write(nested.join(".git/config"), "").unwrap();
    let fs = fixture.workspace.read_with(cx, |workspace, cx| {
        workspace.project().read(cx).fs().clone()
    });
    fs.as_fake()
        .insert_tree(&nested, serde_json::json!({ ".git": {} }))
        .await;
    cx.run_until_parked();
    (fixture, cx)
}

#[gpui::test]
async fn the_error_message_approves_the_repository_that_failed(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with_nested(cx).await;
    let logged = Default::default();
    fail_elsewhere(&fixture, &logged, cx);

    click_message_button(true, &fixture.workspace, cx);
    let nested = fixture.root.join("nested");
    let approved = (0..200).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(10));
        cx.run_until_parked();
        !git::zenith_containment::is_contained(&nested.join(".git"), &nested)
    });
    assert!(approved);
    assert!(is_contained(&fixture), "the active repository was approved");
    assert!(!logged.get());
}

#[gpui::test]
async fn a_renamed_repository_is_not_approved_in_place_of_the_named_one(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with_nested(cx).await;
    let logged = Default::default();
    fail_elsewhere(&fixture, &logged, cx);

    // The agent moves the repository away and puts a harmless one in its place.
    let nested = fixture.root.join("nested");
    let moved = fixture.root.join("moved");
    fs::rename(&nested, &moved).unwrap();
    fs::create_dir_all(nested.join(".git")).unwrap();
    let project = fixture
        .workspace
        .read_with(cx, |workspace, _| workspace.project().clone());
    let fs = project.read_with(cx, |project, _| project.fs().clone());
    fs.rename(&nested, &moved, Default::default())
        .await
        .unwrap();
    cx.run_until_parked();
    let followed = project.read_with(cx, |project, cx| {
        project
            .repositories(cx)
            .values()
            .any(|repository| *repository.read(cx).work_directory_abs_path == *moved)
    });
    assert!(followed, "the open repository follows its folder");
    let is_contained =
        |path: &PathBuf| git::zenith_containment::is_contained(&path.join(".git"), path);
    assert!(is_contained(&moved));

    click_message_button(true, &fixture.workspace, cx);
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        cx.run_until_parked();
    }
    assert!(is_contained(&moved));
}

#[gpui::test]
async fn the_error_message_still_opens_the_log(cx: &mut TestAppContext) {
    let (fixture, cx) = open_with_nested(cx).await;
    let logged = Default::default();
    fail_elsewhere(&fixture, &logged, cx);

    click_message_button(false, &fixture.workspace, cx);
    assert!(logged.get());
    let nested = fixture.root.join("nested");
    assert!(git::zenith_containment::is_contained(
        &nested.join(".git"),
        &nested
    ));
}

/// A row like the search bar.
struct OtherRow(&'static str);

impl gpui::EventEmitter<workspace::ToolbarItemEvent> for OtherRow {}

impl workspace::ToolbarItemView for OtherRow {
    fn set_active_pane_item(
        &mut self,
        _: Option<&dyn workspace::ItemHandle>,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> workspace::ToolbarItemLocation {
        workspace::ToolbarItemLocation::Secondary
    }
}

impl gpui::Render for OtherRow {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        use gpui::{InteractiveElement as _, Styled as _};
        let name = self.0;
        gpui::div()
            .h(px(30.))
            .w_full()
            .debug_selector(move || name.into())
    }
}

#[gpui::test]
async fn the_strip_covers_no_other_row(cx: &mut TestAppContext) {
    let (fixture, cx) = open(cx).await;
    assert!(shown(cx));
    fixture.workspace.update_in(cx, |workspace, window, cx| {
        let toolbar = workspace.active_pane().read(cx).toolbar().clone();
        toolbar.update(cx, |toolbar, cx| {
            let row = cx.new(|_| OtherRow("other-row"));
            toolbar.add_item(row, window, cx);
        });
    });
    draw(cx);
    let strip = cx.debug_bounds("zenith-read-only-banner").unwrap();
    let other = cx.debug_bounds("other-row").unwrap();
    assert!(
        strip.bottom() <= other.top() || other.bottom() <= strip.top(),
        "{strip:?} {other:?}"
    );
}
