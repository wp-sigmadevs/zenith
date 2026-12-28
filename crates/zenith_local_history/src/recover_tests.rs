use super::{
    RecoverDelegate, RecoverModal, Refusal, error_color, restore, row_detail, validate_rel,
    write_new,
};
use crate::{
    Revision, Store, capture,
    tests::{configure, history_dir},
};
use fs::{FakeFs, Fs as _};
use gpui::{BorrowAppContext as _, Entity, Focusable as _, TestAppContext, VisualTestContext, px};
use picker::PickerDelegate as _;
use project::Project;
use serde_json::json;
use settings::{KeymapFile, KeymapFileLoadResult, SettingsStore};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use theme::ActiveTheme as _;
use util::rel_path::RelPath;
use workspace::{AppState, MultiWorkspace, Workspace};
use zed_actions::zenith_local_history::RecoverDeletedFiles;

fn bind_keymap(json: &str, cx: &mut gpui::App) {
    let key_bindings = match KeymapFile::load(json, cx) {
        KeymapFileLoadResult::Success { key_bindings }
        | KeymapFileLoadResult::SomeFailedToLoad { key_bindings, .. } => key_bindings,
        KeymapFileLoadResult::JsonParseFailure { error } => panic!("{error:#}"),
    };
    cx.bind_keys(key_bindings);
}

struct Fixture {
    workspace: Entity<Workspace>,
    project: Entity<Project>,
    fs: Arc<FakeFs>,
    dir: tempfile::TempDir,
}

impl Fixture {
    fn store(&self) -> Store {
        Store::open_in(self.dir.path()).expect("store")
    }

    /// A revision of `rel_path` (text `text`, time `ts`) in the history database.
    fn seed(&self, rel_path: &str, text: &str, ts: i64) -> Revision {
        self.seed_in("/dir", rel_path, text, ts)
    }

    fn seed_in(&self, root: &str, rel_path: &str, text: &str, ts: i64) -> Revision {
        let store = self.store();
        store
            .record(root, rel_path, text.as_bytes(), None, "save", ts)
            .expect("record");
        store
            .revisions(root, rel_path)
            .expect("revisions")
            .remove(0)
    }

    fn exists(&self, path: &str) -> bool {
        self.fs.paths(false).contains(&PathBuf::from(path))
    }

    async fn text(&self, path: &str) -> String {
        self.fs.load(Path::new(path)).await.expect("load")
    }
}

/// A workspace over `/dir` holding `files`, recording into a temp database. With
/// `trust == false` the folder is untrusted.
async fn fixture(
    files: serde_json::Value,
    trust: bool,
    cx: &mut TestAppContext,
) -> (Fixture, &mut VisualTestContext) {
    fixture_with_folders(files, None, trust, cx).await
}

/// Like [`fixture`], with a second folder `/dir2` holding `second` when it is given.
async fn fixture_with_folders(
    files: serde_json::Value,
    second: Option<serde_json::Value>,
    trust: bool,
    cx: &mut TestAppContext,
) -> (Fixture, &mut VisualTestContext) {
    let dir = history_dir();
    let history_dir = dir.path().to_path_buf();
    let app_state = cx.update(|cx| {
        let app_state = AppState::test(cx);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        editor::init(cx);
        menu::init();
        workspace::init(app_state.clone(), cx);
        crate::recover::init(cx);
        if !trust {
            project::trusted_worktrees::init(Default::default(), cx);
        }
        capture::start(cx, move |create| {
            if create {
                Store::open_in(&history_dir).map(Some)
            } else {
                Store::open_existing_in(&history_dir)
            }
        });
        bind_keymap(
            include_str!("../../../assets/keymaps/default-macos.json"),
            cx,
        );
        app_state
    });
    let fs = app_state.fs.as_fake();
    fs.insert_tree("/dir", files).await;
    let mut roots = vec![Path::new("/dir")];
    if let Some(second) = second {
        fs.insert_tree("/dir2", second).await;
        roots.push(Path::new("/dir2"));
    }
    let project = Project::test(app_state.fs.clone(), roots, cx).await;
    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |multi, _| multi.workspace().clone());
    cx.run_until_parked();
    (
        Fixture {
            workspace,
            project,
            fs,
            dir,
        },
        cx,
    )
}

fn open_modal(fixture: &Fixture, cx: &mut VisualTestContext) -> Entity<RecoverModal> {
    cx.dispatch_action(RecoverDeletedFiles);
    cx.run_until_parked();
    fixture
        .workspace
        .read_with(cx, |workspace, cx| {
            workspace.active_modal::<RecoverModal>(cx)
        })
        .expect("the recover modal is open")
}

fn with_delegate<R>(
    modal: &Entity<RecoverModal>,
    cx: &mut VisualTestContext,
    read: impl FnOnce(&RecoverDelegate) -> R,
) -> R {
    modal.read_with(cx, |modal, cx| read(&modal.picker.read(cx).delegate))
}

fn listed_paths(modal: &Entity<RecoverModal>, cx: &mut VisualTestContext) -> Vec<String> {
    with_delegate(modal, cx, |delegate| {
        delegate
            .matches
            .iter()
            .map(|found| {
                delegate.entries[found.candidate_id]
                    .revision
                    .rel_path
                    .clone()
            })
            .collect()
    })
}

fn status(modal: &Entity<RecoverModal>, cx: &mut VisualTestContext) -> String {
    with_delegate(modal, cx, |delegate| delegate.footer_text().to_string())
}

async fn try_restore(
    fixture: &Fixture,
    revision: &Revision,
    cx: &mut VisualTestContext,
) -> Result<(), Refusal> {
    let task = cx.update(|_, cx| {
        let project = fixture.project.clone();
        let worktree_id = project
            .read(cx)
            .worktrees(cx)
            .next()
            .expect("worktree")
            .read(cx)
            .id();
        restore(&project, worktree_id, revision, cx)
    });
    task.await
}

fn with_path(revision: &Revision, rel_path: &str) -> Revision {
    Revision {
        rel_path: rel_path.to_string(),
        ..revision.clone()
    }
}

#[gpui::test]
async fn test_recover_lists_deleted_files_and_restores_the_selected_one(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(
        json!({ "keep.txt": "kept", "sub": { "gone.txt": "now" } }),
        true,
        cx,
    )
    .await;
    fixture.seed("keep.txt", "kept", 100);
    fixture.seed("sub/gone.txt", "the old text", 300);
    fixture.seed("renamed-away.txt", "other", 200);
    fixture
        .fs
        .remove_file(Path::new("/dir/sub/gone.txt"), Default::default())
        .await
        .expect("delete");
    cx.run_until_parked();

    let modal = open_modal(&fixture, cx);
    // Newest first; `keep.txt` still exists, so it is not offered.
    assert_eq!(
        listed_paths(&modal, cx),
        ["sub/gone.txt", "renamed-away.txt"]
    );

    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(fixture.text("/dir/sub/gone.txt").await, "the old text");
    assert_eq!(status(&modal, cx), "Restored sub/gone.txt.");
    assert_eq!(listed_paths(&modal, cx), ["renamed-away.txt"]);
    // Nothing else was touched.
    assert!(!fixture.exists("/dir/renamed-away.txt"));
    assert_eq!(fixture.text("/dir/keep.txt").await, "kept");

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(
        fixture.workspace.read_with(cx, |workspace, cx| workspace
            .active_modal::<RecoverModal>(cx)
            .is_none()),
        "Escape closes the modal"
    );
}

#[gpui::test]
async fn test_recover_filters_the_list_as_you_type(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({}), true, cx).await;
    fixture.seed("src/alpha.php", "a", 2);
    fixture.seed("src/beta.php", "b", 1);
    let modal = open_modal(&fixture, cx);
    assert_eq!(listed_paths(&modal, cx), ["src/alpha.php", "src/beta.php"]);
    cx.simulate_input("bet");
    cx.run_until_parked();
    assert_eq!(listed_paths(&modal, cx), ["src/beta.php"]);
}

#[gpui::test]
async fn test_recover_says_so_when_there_is_nothing_to_recover(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({ "a.txt": "a" }), true, cx).await;
    let modal = open_modal(&fixture, cx);
    assert!(listed_paths(&modal, cx).is_empty());
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(status(&modal, cx), "There is no file to restore.");
}

#[gpui::test]
async fn test_restore_creates_missing_parent_folders_inside_the_folder(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({ "a.txt": "a" }), true, cx).await;
    let revision = fixture.seed("deep/er/c.txt", "content", 1);
    assert_eq!(try_restore(&fixture, &revision, cx).await, Ok(()));
    assert_eq!(fixture.text("/dir/deep/er/c.txt").await, "content");
}

#[gpui::test]
async fn test_restore_never_overwrites_a_file_that_came_back(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({}), true, cx).await;
    fixture.seed("a.txt", "history", 1);
    let modal = open_modal(&fixture, cx);
    assert_eq!(listed_paths(&modal, cx), ["a.txt"]);
    // Recreated after the list was made.
    fixture
        .fs
        .write(Path::new("/dir/a.txt"), b"new work")
        .await
        .expect("write");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(fixture.text("/dir/a.txt").await, "new work");
    assert_eq!(
        status(&modal, cx),
        format!("a.txt was not restored. {}", Refusal::Exists)
    );
}

#[gpui::test]
async fn test_restore_refuses_unsafe_recorded_paths(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({ "a.txt": "a" }), true, cx).await;
    let base = fixture.seed("ok.txt", "payload", 1);
    let before = fixture.fs.paths(true);
    for bad in [
        "",
        "../outside.txt",
        "a/../../outside.txt",
        "a/../b.txt",
        "/etc/outside.txt",
        "./b.txt",
        "a//b.txt",
        "dir/",
        "a\\b.txt",
        "nul\0.txt",
        ".git/hooks/pre-commit",
        "sub/.GIT/config",
    ] {
        assert_eq!(
            try_restore(&fixture, &with_path(&base, bad), cx).await,
            Err(Refusal::BadPath),
            "{bad:?}"
        );
    }
    assert_eq!(fixture.fs.paths(true), before, "nothing was created");
    assert!(!fixture.exists("/outside.txt"));
}

#[test]
fn test_validate_rel_accepts_plain_relative_paths_only() {
    for good in ["a.txt", "a/b/c.php", "dir/.hidden", "a b/c d.txt"] {
        assert!(validate_rel(good).is_ok(), "{good:?}");
    }
    for bad in ["", "..", ".", "/a", "a/..", "a/./b", "a/", ".git", "x\\y"] {
        assert_eq!(validate_rel(bad), Err(Refusal::BadPath), "{bad:?}");
    }
}

#[gpui::test]
async fn test_restore_refuses_secret_named_files(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({}), true, cx).await;
    let base = fixture.seed("ok.txt", "SECRET=1", 1);
    // The store never records these, so a row for one means the database was edited.
    for secret in [
        ".env",
        ".env.local",
        "sub/.ENV",
        "wp-config.php",
        "x/WP-Config.php",
    ] {
        assert_eq!(
            try_restore(&fixture, &with_path(&base, secret), cx).await,
            Err(Refusal::Protected),
            "{secret}"
        );
        assert!(!fixture.exists(&format!("/dir/{secret}")));
    }
}

#[gpui::test]
async fn test_restore_refuses_a_path_that_is_private_or_excluded_now(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({ "a.txt": "a" }), true, cx).await;
    let private = fixture.seed("keys/server.pem", "k", 1);
    let excluded = fixture.seed("build/out.js", "o", 2);
    let fine = fixture.seed("fine.txt", "f", 3);
    cx.update(|_, cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content.project.worktree.private_files = Some(vec!["**/*.pem".to_string()].into());
                content.project.worktree.file_scan_exclusions =
                    Some(vec!["**/build".to_string()].into());
            });
        });
    });
    cx.run_until_parked();
    assert_eq!(
        try_restore(&fixture, &private, cx).await,
        Err(Refusal::Protected)
    );
    assert_eq!(
        try_restore(&fixture, &excluded, cx).await,
        Err(Refusal::Protected)
    );
    assert!(!fixture.exists("/dir/keys/server.pem"));
    assert!(!fixture.exists("/dir/build/out.js"));
    // And the list does not offer them.
    let modal = open_modal(&fixture, cx);
    assert_eq!(listed_paths(&modal, cx), ["fine.txt"]);
    // The control: an ordinary path still restores.
    assert_eq!(try_restore(&fixture, &fine, cx).await, Ok(()));
}

#[gpui::test]
async fn test_restore_refuses_a_path_that_is_gitignored_now(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(
        json!({ ".gitignore": "out/\n", "out": { "keep.txt": "k" } }),
        true,
        cx,
    )
    .await;
    let revision = fixture.seed("out/gone.txt", "g", 1);
    cx.run_until_parked();
    assert_eq!(
        try_restore(&fixture, &revision, cx).await,
        Err(Refusal::Protected)
    );
    assert!(!fixture.exists("/dir/out/gone.txt"));
    let modal = open_modal(&fixture, cx);
    assert!(listed_paths(&modal, cx).is_empty());
}

#[gpui::test]
async fn test_restore_refuses_to_write_through_a_symlink(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({ "real": { "x.txt": "x" } }), true, cx).await;
    fixture
        .fs
        .insert_tree("/outside", json!({ "keep.txt": "k" }))
        .await;
    fixture
        .fs
        .create_symlink(Path::new("/dir/escape"), PathBuf::from("/outside"))
        .await
        .expect("symlink");
    fixture
        .fs
        .create_symlink(Path::new("/dir/inner"), PathBuf::from("/dir/real"))
        .await
        .expect("symlink");
    cx.run_until_parked();
    let base = fixture.seed("ok.txt", "payload", 1);
    for rel in ["escape/new.txt", "escape/deep/new.txt", "inner/new.txt"] {
        assert_eq!(
            try_restore(&fixture, &with_path(&base, rel), cx).await,
            Err(Refusal::Symlink),
            "{rel}"
        );
    }
    assert!(!fixture.exists("/outside/new.txt"));
    assert!(!fixture.exists("/outside/deep"));
    assert!(!fixture.exists("/dir/real/new.txt"));
}

#[gpui::test]
async fn test_write_new_never_replaces_anything_at_the_target(cx: &mut TestAppContext) {
    let (fixture, _cx) = fixture(json!({ "file.txt": "mine", "folder": {} }), true, cx).await;
    fixture
        .fs
        .create_symlink(Path::new("/dir/link.txt"), PathBuf::from("/dir/file.txt"))
        .await
        .expect("symlink");
    for (rel, expected) in [
        ("file.txt", Refusal::Exists),
        ("folder", Refusal::Exists),
        ("link.txt", Refusal::Symlink),
    ] {
        let rel: Arc<RelPath> = RelPath::from_unix_str(rel).expect("rel").into();
        let result = write_new(
            fixture.fs.as_ref(),
            PathBuf::from("/dir"),
            rel,
            b"history".to_vec(),
        )
        .await;
        assert_eq!(result, Err(expected));
    }
    assert_eq!(fixture.text("/dir/file.txt").await, "mine");
    // A file in the way of a folder stops the walk before anything is created.
    let nested: Arc<RelPath> = RelPath::from_unix_str("file.txt/inner.txt")
        .expect("rel")
        .into();
    let result = write_new(
        fixture.fs.as_ref(),
        PathBuf::from("/dir"),
        nested,
        b"history".to_vec(),
    )
    .await;
    assert!(matches!(result, Err(Refusal::Io(_))), "{result:?}");
    assert_eq!(fixture.text("/dir/file.txt").await, "mine");
}

#[gpui::test]
async fn test_restore_refuses_content_over_the_size_limit_or_already_pruned(
    cx: &mut TestAppContext,
) {
    let (fixture, cx) = fixture(json!({}), true, cx).await;
    let big = fixture.seed("big.txt", &"x".repeat(2048), 1);
    let pruned = Revision {
        blob_hash: "0".repeat(64),
        ..fixture.seed("pruned.txt", "p", 2)
    };
    configure(cx, |history| history.max_file_size_kb = Some(1));
    assert_eq!(
        try_restore(&fixture, &big, cx).await,
        Err(Refusal::TooLarge)
    );
    assert_eq!(
        try_restore(&fixture, &pruned, cx).await,
        Err(Refusal::Pruned)
    );
    assert!(!fixture.exists("/dir/big.txt"));
    assert!(!fixture.exists("/dir/pruned.txt"));
}

#[gpui::test]
async fn test_restore_refuses_an_untrusted_folder(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({ "a.txt": "a" }), false, cx).await;
    let revision = fixture.seed("gone.txt", "g", 1);
    assert_eq!(
        try_restore(&fixture, &revision, cx).await,
        Err(Refusal::Untrusted)
    );
    assert!(!fixture.exists("/dir/gone.txt"));
    // The modal lists nothing and says why; Enter keeps saying it.
    let modal = open_modal(&fixture, cx);
    assert!(listed_paths(&modal, cx).is_empty());
    assert_eq!(status(&modal, cx), Refusal::Untrusted.to_string());
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(status(&modal, cx), Refusal::Untrusted.to_string());
    assert!(!fixture.exists("/dir/gone.txt"));
}

#[gpui::test]
async fn test_restore_refuses_a_revision_of_another_folder(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({}), true, cx).await;
    let revision = Revision {
        worktree_root: "/elsewhere".to_string(),
        ..fixture.seed("a.txt", "a", 1)
    };
    assert_eq!(
        try_restore(&fixture, &revision, cx).await,
        Err(Refusal::BadPath)
    );
    assert!(!fixture.exists("/dir/a.txt"));
}

fn picker_has_focus(modal: &Entity<RecoverModal>, cx: &mut VisualTestContext) -> bool {
    let handle = modal.read_with(cx, |modal, cx| modal.focus_handle(cx));
    cx.update(|window, cx| handle.contains_focused(window, cx))
}

#[gpui::test]
async fn test_recover_moves_with_the_arrow_keys_and_restores_the_second_file(
    cx: &mut TestAppContext,
) {
    let (fixture, cx) = fixture(json!({}), true, cx).await;
    fixture.seed("first.txt", "one", 2);
    fixture.seed("second.txt", "two", 1);
    let modal = open_modal(&fixture, cx);
    assert_eq!(listed_paths(&modal, cx), ["first.txt", "second.txt"]);
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert_eq!(with_delegate(&modal, cx, |delegate| delegate.selected), 1);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(fixture.text("/dir/second.txt").await, "two");
    assert!(!fixture.exists("/dir/first.txt"));
    // Up and Enter again restores the other one.
    cx.simulate_keystrokes("up enter");
    cx.run_until_parked();
    assert_eq!(fixture.text("/dir/first.txt").await, "one");
}

#[gpui::test]
async fn test_recover_takes_focus_and_gives_it_back(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({}), true, cx).await;
    fixture.seed("a.txt", "a", 1);
    let before = cx.update(|window, cx| {
        fixture
            .workspace
            .read(cx)
            .focus_handle(cx)
            .contains_focused(window, cx)
    });
    let modal = open_modal(&fixture, cx);
    assert!(
        picker_has_focus(&modal, cx),
        "the picker has focus when it opens"
    );
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!picker_has_focus(&modal, cx));
    let after = cx.update(|window, cx| {
        fixture
            .workspace
            .read(cx)
            .focus_handle(cx)
            .contains_focused(window, cx)
    });
    assert_eq!(before, after, "focus returns to where it was");
}

#[gpui::test]
async fn test_confirm_while_restoring_says_to_wait(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({}), true, cx).await;
    fixture.seed("a.txt", "a", 1);
    let modal = open_modal(&fixture, cx);
    modal.update(cx, |modal, cx| {
        modal
            .picker
            .update(cx, |picker, _| picker.delegate.busy = true)
    });
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(
        status(&modal, cx),
        "Still restoring. Wait for it to finish."
    );
    assert!(
        !fixture.exists("/dir/a.txt"),
        "nothing was written while busy"
    );
}

#[gpui::test]
async fn test_the_footer_says_what_the_list_is_doing(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({}), true, cx).await;
    let modal = open_modal(&fixture, cx);
    assert_eq!(status(&modal, cx), "No deleted files to restore.");
    // While the list is still being read.
    modal.update(cx, |modal, cx| {
        modal
            .picker
            .update(cx, |picker, _| picker.delegate.loading = true)
    });
    assert_eq!(status(&modal, cx), "Looking for deleted files…");
    cx.simulate_keystrokes("escape");
    fixture.seed("a.txt", "a", 1);
    let modal = open_modal(&fixture, cx);
    assert_eq!(
        status(&modal, cx),
        "Enter restores the selected file. Escape closes."
    );
}

/// The board sizes are at a 16 px rem; the test font is 14.
fn ui_font_16(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| content.theme.ui_font_size = Some(16.0.into()))
        });
        window.refresh();
    });
    cx.run_until_parked();
}

/// Where `selector` was painted; all zero when it was not.
fn painted(cx: &mut VisualTestContext, selector: &'static str) -> gpui::Bounds<gpui::Pixels> {
    cx.debug_bounds(selector).unwrap_or_default()
}

/// Boards 67 and 73 (Recover Deleted Files): 640 wide, a 40 px search row, one 28 px line
/// per file with its last revision at the right, and a 34 px footer.
#[gpui::test]
async fn test_recover_popup_matches_board_67_sizes(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({}), true, cx).await;
    ui_font_16(cx);
    fixture.seed("app/Services/LegacyTotals.php", "a", 2);
    fixture.seed("old.txt", "b", 1);
    open_modal(&fixture, cx);
    let popup = painted(cx, "zenith-recover-popup");
    let search = painted(cx, "zenith-recover-search");
    let magnifier = painted(cx, "zenith-recover-magnifier");
    let first = painted(cx, "zenith-recover-row-0");
    let second = painted(cx, "zenith-recover-row-1");
    let icon = painted(cx, "zenith-recover-icon-0");
    let path = painted(cx, "zenith-recover-path-0");
    let detail = painted(cx, "zenith-recover-detail-0");
    let footer = painted(cx, "zenith-recover-status");
    let text = painted(cx, "zenith-recover-status-text");
    let measured = [
        ("popup width", popup.size.width),
        ("search row height", search.size.height),
        ("magnifier", magnifier.size.width),
        ("row height", first.size.height),
        ("rows touch", second.top() - first.bottom()),
        ("row left padding", icon.left() - first.left()),
        ("row icon", icon.size.width),
        ("icon to path", path.left() - icon.right()),
        ("detail right padding", first.right() - detail.right()),
        (
            "detail on the path's line",
            detail.center().y - path.center().y,
        ),
        ("footer height", footer.size.height),
        ("footer left padding", text.left() - footer.left()),
    ];
    assert_eq!(
        measured,
        [
            ("popup width", px(640.)),
            ("search row height", px(40.)),
            ("magnifier", px(16.)),
            ("row height", px(28.)),
            ("rows touch", px(0.)),
            ("row left padding", px(12.)),
            ("row icon", px(16.)),
            ("icon to path", px(8.)),
            ("detail right padding", px(12.)),
            ("detail on the path's line", px(0.)),
            // 8 above and below a 12 px line at 1.4, and the 1 px rule.
            ("footer height", px(34.)),
            ("footer left padding", px(12.)),
        ]
    );
}

/// Board 67, "Looking", "Empty", "Restoring" and "Path taken".
#[gpui::test]
async fn test_recover_states_match_board_67(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({}), true, cx).await;
    ui_font_16(cx);
    let modal = open_modal(&fixture, cx);
    let empty = painted(cx, "zenith-recover-empty");
    let text = painted(cx, "zenith-recover-empty-text");
    assert_eq!(empty.size.height, px(100.), "empty area");
    assert_eq!(text.top() - empty.top(), px(34.), "empty text");
    // Still read out, not drawn a second time.
    assert_eq!(painted(cx, "zenith-recover-status").size.height, px(0.));
    let set = |cx: &mut VisualTestContext, loading: bool| {
        modal.update(cx, |modal, cx| {
            modal.picker.update(cx, |picker, cx| {
                picker.delegate.loading = loading;
                cx.notify();
            })
        });
        cx.run_until_parked();
    };
    set(cx, true);
    let looking = painted(cx, "zenith-recover-looking");
    assert_eq!(looking.size.height, px(28.), "looking row");
    assert_eq!(painted(cx, "zenith-recover-spinner").size.width, px(14.));
    assert_eq!(painted(cx, "zenith-recover-status").size.height, px(0.));

    cx.simulate_keystrokes("escape");
    fixture.seed("a.txt", "a", 1);
    let modal = open_modal(&fixture, cx);
    start_restore(&modal, cx);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(painted(cx, "zenith-recover-spinner").size.width, px(14.));
    assert_eq!(painted(cx, "zenith-recover-status").size.height, px(0.));
    cx.run_until_parked();

    // The file came back since the list was made.
    cx.simulate_keystrokes("escape");
    fixture.seed("c.txt", "c", 1);
    open_modal(&fixture, cx);
    fixture
        .fs
        .write(Path::new("/dir/c.txt"), b"new work")
        .await
        .expect("write");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let footer = painted(cx, "zenith-recover-status");
    let mark = painted(cx, "zenith-recover-error-icon");
    assert_eq!(mark.size.width, px(14.), "error icon");
    assert_eq!(mark.left() - footer.left(), px(12.), "error padding");
}

#[gpui::test]
async fn test_recover_popup_shrinks_with_a_narrow_window(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({}), true, cx).await;
    ui_font_16(cx);
    fixture.seed("app/Services/LegacyTotals.php", "a", 1);
    cx.simulate_resize(gpui::size(px(440.), px(700.)));
    open_modal(&fixture, cx);
    let popup = painted(cx, "zenith-recover-popup");
    assert!(popup.size.width <= px(440.), "{popup:?}");
    assert!(popup.size.width > px(300.), "{popup:?}");
    let row = painted(cx, "zenith-recover-row-0");
    assert!(row.right() <= popup.right(), "{row:?} {popup:?}");
}

/// Enter on the picked row, without letting the write run.
fn start_restore(modal: &Entity<RecoverModal>, cx: &mut VisualTestContext) {
    modal.update_in(cx, |modal, window, cx| {
        modal
            .picker
            .update(cx, |picker, cx| picker.delegate.confirm(false, window, cx))
    });
}

#[gpui::test]
async fn test_the_spinner_stays_on_the_file_being_restored(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({}), true, cx).await;
    ui_font_16(cx);
    fixture.seed("a.txt", "a", 2);
    fixture.seed("b.txt", "b", 1);
    let modal = open_modal(&fixture, cx);
    assert_eq!(listed_paths(&modal, cx), ["a.txt", "b.txt"]);
    start_restore(&modal, cx);
    // Down, while the write is still waiting.
    modal.update(cx, |modal, cx| {
        modal.picker.update(cx, |picker, cx| {
            picker.delegate.selected = 1;
            cx.notify();
        })
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let restoring = painted(cx, "zenith-recover-row-0");
    let spinner = painted(cx, "zenith-recover-spinner").center();
    assert!(restoring.contains(&spinner), "{spinner:?} in {restoring:?}");
    cx.run_until_parked();
    assert_eq!(fixture.text("/dir/a.txt").await, "a");
    assert!(!fixture.exists("/dir/b.txt"));
}

#[gpui::test]
async fn test_a_search_that_hides_the_restoring_file_keeps_its_progress(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({}), true, cx).await;
    ui_font_16(cx);
    fixture.seed("a.txt", "a", 2);
    fixture.seed("b.txt", "b", 1);
    let modal = open_modal(&fixture, cx);
    start_restore(&modal, cx);
    modal.update_in(cx, |modal, window, cx| {
        modal.picker.update(cx, |picker, cx| {
            drop(picker.delegate.update_matches("b".into(), window, cx));
            cx.notify();
        })
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(listed_paths(&modal, cx), ["b.txt"]);
    assert_eq!(status(&modal, cx), "Restoring a.txt…");
    assert_eq!(painted(cx, "zenith-recover-status").size.height, px(34.));
    assert!(cx.debug_bounds("zenith-recover-spinner").is_none());
    cx.run_until_parked();
    assert_eq!(status(&modal, cx), "Restored a.txt.");
}

/// Board 67: in a narrow window the folder is cut, not the file's name.
#[gpui::test]
async fn test_a_long_folder_is_cut_before_the_file_name(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({}), true, cx).await;
    ui_font_16(cx);
    fixture.seed(
        "app/Http/Controllers/Admin/Reports/Quarterly/Exports/Legacy/Totals.php",
        "a",
        1,
    );
    open_modal(&fixture, cx);
    let whole = painted(cx, "zenith-recover-name-0").size.width;
    let folder = painted(cx, "zenith-recover-folder-0").size.width;
    assert!(whole > px(0.), "the file name is drawn on its own");
    cx.simulate_keystrokes("escape");
    cx.simulate_resize(gpui::size(px(440.), px(700.)));
    open_modal(&fixture, cx);
    let name = painted(cx, "zenith-recover-name-0");
    let cut = painted(cx, "zenith-recover-folder-0");
    let detail = painted(cx, "zenith-recover-detail-0");
    let row = painted(cx, "zenith-recover-row-0");
    assert_eq!(name.size.width, whole, "{name:?}");
    assert!(cut.size.width < folder, "{cut:?}");
    assert_eq!(cut.right(), name.left());
    assert!(name.right() <= detail.left(), "{name:?} {detail:?}");
    assert!(detail.right() <= row.right(), "{detail:?} {row:?}");
}

/// The row being restored keeps the file's name too.
#[gpui::test]
async fn test_a_long_restoring_row_keeps_the_file_name(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({}), true, cx).await;
    ui_font_16(cx);
    fixture.seed(
        "app/Http/Controllers/Admin/Reports/Quarterly/Exports/Legacy/Totals.php",
        "a",
        1,
    );
    let restoring = |modal: &Entity<RecoverModal>, cx: &mut VisualTestContext| {
        modal.update(cx, |modal, cx| {
            modal.picker.update(cx, |picker, cx| {
                let file = &picker.delegate.entries[0];
                picker.delegate.restoring =
                    Some((file.worktree_id, file.revision.rel_path.clone()));
                cx.notify();
            })
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
    };
    let modal = open_modal(&fixture, cx);
    restoring(&modal, cx);
    let whole = painted(cx, "zenith-recover-name-0").size.width;
    assert!(whole > px(0.), "the file name is drawn on its own");
    cx.simulate_keystrokes("escape");
    cx.simulate_resize(gpui::size(px(440.), px(700.)));
    let modal = open_modal(&fixture, cx);
    restoring(&modal, cx);
    let name = painted(cx, "zenith-recover-name-0");
    let folder = painted(cx, "zenith-recover-folder-0");
    let row = painted(cx, "zenith-recover-row-0");
    assert!(row.contains(&painted(cx, "zenith-recover-spinner").center()));
    assert_eq!(name.size.width, whole, "{name:?}");
    assert_eq!(folder.right(), name.left());
    assert!(name.right() <= row.right(), "{name:?} {row:?}");
}

#[gpui::test]
fn test_error_text_is_readable_on_a_light_popup(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let store = SettingsStore::test(cx);
        cx.set_global(store);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        let mut light = (**cx.theme()).clone();
        light.appearance = theme::Appearance::Light;
        light.styles.colors.elevated_surface_background = gpui::hsla(0., 0., 0.98, 1.);
        light.styles.status.error = gpui::hsla(0., 0.7, 0.65, 1.);
        theme::GlobalTheme::update_theme(cx, Arc::new(light));
        let popup = cx.theme().colors().elevated_surface_background;
        let ratio = zenith_ui::tokens::contrast(error_color(cx).color(cx), popup);
        assert!(ratio >= 4.5, "{ratio}");
    });
}

#[test]
fn test_row_detail_names_the_folder_only_when_asked() {
    assert_eq!(row_detail("today", None), "Last revision today");
    assert_eq!(
        row_detail("today", Some("theme")),
        "Last revision today · theme"
    );
}

#[gpui::test]
async fn test_rows_name_their_folder_when_several_are_open(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture_with_folders(json!({}), Some(json!({})), true, cx).await;
    fixture.seed_in("/dir", "a.txt", "a", 2);
    fixture.seed_in("/dir2", "a.txt", "b", 1);
    let modal = open_modal(&fixture, cx);
    let rows = with_delegate(&modal, cx, |delegate| {
        (
            delegate.several_folders,
            delegate
                .entries
                .iter()
                .map(|entry| entry.folder.to_string())
                .collect::<Vec<_>>(),
        )
    });
    assert_eq!(rows, (true, vec!["dir".to_string(), "dir2".to_string()]));
    // The second folder's file is restored into the second folder.
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    assert_eq!(fixture.text("/dir2/a.txt").await, "b");
    assert!(!fixture.exists("/dir/a.txt"));
}

#[gpui::test]
async fn test_rows_do_not_name_the_folder_when_one_is_open(cx: &mut TestAppContext) {
    let (fixture, cx) = fixture(json!({}), true, cx).await;
    fixture.seed("a.txt", "a", 1);
    let modal = open_modal(&fixture, cx);
    assert!(!with_delegate(&modal, cx, |delegate| delegate.several_folders));
}

/// Real disk, because the exclusive create is what the real `Fs` does, not FakeFs.
#[cfg(unix)]
#[gpui::test]
async fn test_write_new_on_the_real_disk_never_replaces_and_writes_the_text(
    cx: &mut TestAppContext,
) {
    cx.executor().allow_parking();
    let fs = fs::RealFs::new(None, cx.executor());
    let dir = tempfile::tempdir().expect("temp dir");
    let root = dir.path().canonicalize().expect("canonical");
    std::fs::write(root.join("exists.txt"), "mine").expect("write");
    std::os::unix::fs::symlink(root.join("nowhere"), root.join("dangling.txt")).expect("symlink");
    let rel = |name: &str| -> Arc<RelPath> { RelPath::from_unix_str(name).expect("rel").into() };
    let text = || b"from history".to_vec();

    assert_eq!(
        write_new(fs.as_ref(), root.clone(), rel("exists.txt"), text()).await,
        Err(Refusal::Exists)
    );
    assert_eq!(
        write_new(fs.as_ref(), root.clone(), rel("dangling.txt"), text()).await,
        Err(Refusal::Symlink)
    );
    assert_eq!(
        std::fs::read_to_string(root.join("exists.txt")).expect("read"),
        "mine"
    );
    assert!(
        !root.join("nowhere").exists(),
        "nothing written through the link"
    );

    // The exclusive create itself, without the walk in front of it: this is the
    // second layer, and it must refuse both too.
    let exclusive = fs::CreateOptions {
        overwrite: false,
        ignore_if_exists: false,
    };
    assert!(
        fs.create_file(&root.join("exists.txt"), exclusive)
            .await
            .is_err()
    );
    assert!(
        fs.create_file(&root.join("dangling.txt"), exclusive)
            .await
            .is_err()
    );
    assert!(!root.join("nowhere").exists());

    // The control: a new file in a new folder is written with the text.
    write_new(fs.as_ref(), root.clone(), rel("new/dir/c.txt"), text())
        .await
        .expect("restored");
    assert_eq!(
        std::fs::read_to_string(root.join("new/dir/c.txt")).expect("read"),
        "from history"
    );
}
