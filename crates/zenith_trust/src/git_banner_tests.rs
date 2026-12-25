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
