//! `TrustedWorktreesStore::trusted_via` and `revoke` (Zenith block at the end of `trusted_worktrees.rs`).

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use collections::HashSet;
use gpui::{App, AppContext as _, BorrowAppContext as _, Entity, Task, TestAppContext};
use parking_lot::Mutex;
use project::{
    trusted_worktrees::*,
    worktree_store::{WorktreeIdCounter, WorktreeStore},
};
use remote::RemoteConnectionIdentity;
use serde_json::json;
use settings::{SettingsStore, WorktreeId};
use util::path;

use crate::{FakeFs, Project};

type FakeDb = Arc<Mutex<Option<DbTrustedPaths>>>;

fn init_test(cx: &mut TestAppContext) {
    cx.update(|cx| {
        if cx.try_global::<SettingsStore>().is_none() {
            let settings_store = SettingsStore::test(cx);
            cx.set_global(settings_store);
        }
        if cx.try_global::<TrustedWorktrees>().is_some() {
            cx.remove_global::<TrustedWorktrees>();
        }
    });
}

fn init_trust(
    db_trusted_paths: DbTrustedPaths,
    cx: &mut TestAppContext,
) -> Entity<TrustedWorktreesStore> {
    cx.update(|cx| {
        init(db_trusted_paths, cx);
        TrustedWorktrees::try_get_global(cx).expect("global should be set")
    })
}

fn track(
    project: &Entity<Project>,
    host: Option<RemoteConnectionIdentity<'static>>,
    cx: &mut TestAppContext,
) -> Entity<WorktreeStore> {
    let worktree_store = project.read_with(cx, |project, _| project.worktree_store());
    cx.update(|cx| track_worktree_trust(worktree_store.clone(), host, None, None, cx));
    worktree_store
}

fn first_worktree_id(store: &Entity<WorktreeStore>, cx: &mut TestAppContext) -> WorktreeId {
    store.read_with(cx, |store, cx| {
        store.worktrees().next().unwrap().read(cx).id()
    })
}

/// Same shape as the workspace's save: wait out the throttle, then write the whole map.
fn save_into(db: &FakeDb) -> impl FnOnce(DbTrustedPaths, &App) -> Task<()> + 'static {
    let db = db.clone();
    move |paths, cx| {
        let timeout = cx.background_executor().timer(Duration::from_millis(200));
        cx.background_spawn(async move {
            timeout.await;
            *db.lock() = Some(paths);
        })
    }
}

fn paths(paths: &[&str]) -> HashSet<PathBuf> {
    paths.iter().map(PathBuf::from).collect()
}

fn trust_abs(
    trusted: &Entity<TrustedWorktreesStore>,
    store: &Entity<WorktreeStore>,
    abs: &str,
    cx: &mut TestAppContext,
) {
    trusted.update(cx, |trusted, cx| {
        trusted.trust(
            store,
            HashSet::from_iter([PathTrust::AbsPath(PathBuf::from(abs))]),
            cx,
        )
    });
}

fn trusted_via(
    trusted: &Entity<TrustedWorktreesStore>,
    store: &Entity<WorktreeStore>,
    id: WorktreeId,
    cx: &mut TestAppContext,
) -> Option<TrustSource> {
    trusted.read_with(cx, |trusted, cx| trusted.trusted_via(store, id, cx))
}

fn can_trust(
    trusted: &Entity<TrustedWorktreesStore>,
    store: &Entity<WorktreeStore>,
    id: WorktreeId,
    cx: &mut TestAppContext,
) -> bool {
    trusted.update(cx, |trusted, cx| trusted.can_trust(store, id, cx))
}

#[derive(Debug, PartialEq)]
enum Seen {
    Trusted,
    Restricted(HashSet<PathTrust>),
}

fn record_events(
    trusted: &Entity<TrustedWorktreesStore>,
    cx: &mut TestAppContext,
) -> Rc<RefCell<Vec<Seen>>> {
    let seen: Rc<RefCell<Vec<Seen>>> = Rc::default();
    cx.update(|cx| {
        let seen = seen.clone();
        cx.subscribe(trusted, move |_, event, _| {
            seen.borrow_mut().push(match event {
                TrustedWorktreesEvent::Trusted(..) => Seen::Trusted,
                TrustedWorktreesEvent::Restricted(_, paths) => Seen::Restricted(paths.clone()),
            })
        })
    })
    .detach();
    seen
}

#[gpui::test]
async fn trusted_via_returns_covering_parent(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        path!("/"),
        json!({ "dl": { "a": { "sub": { "main.rs": "" } }, "loose.txt": "" } }),
    )
    .await;
    let project = Project::test(fs, [path!("/dl/a/sub").as_ref()], cx).await;
    let store = track_project(&project, cx);
    let (trusted, id) = store;
    let store = project.read_with(cx, |project, _| project.worktree_store());

    assert_eq!(
        trusted_via(&trusted, &store, id, cx),
        None,
        "not trusted yet"
    );

    trust_abs(&trusted, &store, path!("/dl"), cx);
    assert_eq!(
        trusted_via(&trusted, &store, id, cx),
        Some(TrustSource::Covering(PathBuf::from(path!("/dl")))),
        "the trusted parent is named"
    );
    assert!(can_trust(&trusted, &store, id, cx));

    // A single file under the trusted parent is trusted too, but is not "via" a folder.
    let single = project
        .update(cx, |project, cx| {
            project.find_or_create_worktree(path!("/dl/loose.txt"), true, cx)
        })
        .await
        .unwrap()
        .0;
    let single_id = single.read_with(cx, |worktree, _| worktree.id());
    assert!(single.read_with(cx, |worktree, _| worktree.is_single_file()));
    assert!(can_trust(&trusted, &store, single_id, cx));
    assert_eq!(
        trusted_via(&trusted, &store, single_id, cx),
        None,
        "single-file worktrees have no via"
    );

    // The broadest covering path is named.
    trust_abs(&trusted, &store, path!("/dl/a"), cx);
    assert_eq!(
        trusted_via(&trusted, &store, id, cx),
        Some(TrustSource::Covering(PathBuf::from(path!("/dl")))),
        "/dl/a and /dl both cover /dl/a/sub"
    );
}

#[gpui::test]
async fn trusted_via_none_when_trusted_itself(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/dl"), json!({ "a": { "main.rs": "" } }))
        .await;
    let project = Project::test(fs, [path!("/dl/a").as_ref()], cx).await;
    let (trusted, id) = track_project(&project, cx);
    let store = project.read_with(cx, |project, _| project.worktree_store());
    trust_abs(&trusted, &store, path!("/dl/a"), cx);
    assert!(can_trust(&trusted, &store, id, cx));
    assert_eq!(
        trusted_via(&trusted, &store, id, cx),
        None,
        "only a path strictly above the worktree is a via"
    );
}

/// Trust global, plus the first worktree's id.
fn track_project(
    project: &Entity<Project>,
    cx: &mut TestAppContext,
) -> (Entity<TrustedWorktreesStore>, WorktreeId) {
    let trusted = init_trust(DbTrustedPaths::default(), cx);
    let store = track(project, None, cx);
    (trusted, first_worktree_id(&store, cx))
}

#[gpui::test]
async fn trusted_via_none_when_trust_all(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/dl"), json!({ "a": { "main.rs": "" } }))
        .await;
    let project = Project::test(fs, [path!("/dl/a").as_ref()], cx).await;
    let (trusted, id) = track_project(&project, cx);
    let store = project.read_with(cx, |project, _| project.worktree_store());
    trust_abs(&trusted, &store, path!("/dl"), cx);
    assert!(trusted_via(&trusted, &store, id, cx).is_some());

    cx.update(|cx| {
        cx.update_global::<SettingsStore, _>(|settings, cx| {
            settings.update_user_settings(cx, |content| {
                content.session.get_or_insert_default().trust_all_worktrees = Some(true)
            })
        })
    });
    assert_eq!(
        trusted_via(&trusted, &store, id, cx),
        None,
        "trust-all has no saved path to name"
    );
}

#[gpui::test]
async fn revoke_restricts_and_emits(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/dl"), json!({ "a": { "main.rs": "" } }))
        .await;
    let project = Project::test(fs, [path!("/dl/a").as_ref()], cx).await;
    let (trusted, id) = track_project(&project, cx);
    let store = project.read_with(cx, |project, _| project.worktree_store());
    trust_abs(&trusted, &store, path!("/dl"), cx);
    assert!(can_trust(&trusted, &store, id, cx));

    let seen = record_events(&trusted, cx);
    let db = FakeDb::default();
    trusted.update(cx, |trusted, cx| {
        trusted
            .revoke(&store, Path::new(path!("/dl")), cx, save_into(&db))
            .unwrap()
    });

    assert_eq!(
        *seen.borrow(),
        vec![Seen::Restricted(HashSet::from_iter([PathTrust::Worktree(
            id
        )]))],
        "exactly one Restricted event, naming the worktree"
    );
    assert!(!can_trust(&trusted, &store, id, cx), "no longer trusted");
    assert_eq!(trusted_via(&trusted, &store, id, cx), None);
    assert!(trusted.read_with(cx, |trusted, cx| {
        trusted.has_restricted_worktrees(&store, cx)
    }));
    assert!(trusted.read_with(cx, |trusted, cx| {
        trusted
            .restricted_worktrees(&store, cx)
            .iter()
            .any(|(restricted, _)| *restricted == id)
    }));
}

#[gpui::test]
async fn revoke_removes_children_not_siblings(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        path!("/"),
        json!({ "dl": { "a": {}, "b": {} }, "dl2": { "c": {} } }),
    )
    .await;
    let project = Project::test(
        fs,
        [
            path!("/dl/a").as_ref(),
            path!("/dl/b").as_ref(),
            path!("/dl2/c").as_ref(),
        ],
        cx,
    )
    .await;
    let (trusted, _) = track_project(&project, cx);
    let store = project.read_with(cx, |project, _| project.worktree_store());
    let ids = store.read_with(cx, |store, cx| {
        store
            .worktrees()
            .map(|worktree| worktree.read(cx).id())
            .collect::<Vec<_>>()
    });
    let (a, b, c) = (ids[0], ids[1], ids[2]);
    for abs in [path!("/dl"), path!("/dl2")] {
        trust_abs(&trusted, &store, abs, cx);
    }
    // `trust()` drops a worktree entry that a trusted parent covers, so this leaves only the
    // parents in the set (a directly trusted child is `revoke_removes_children_trusted_directly`).
    trusted.update(cx, |trusted, cx| {
        trusted.trust(&store, HashSet::from_iter([PathTrust::Worktree(a)]), cx)
    });
    // A trusted child path that is not a worktree.
    trust_abs(&trusted, &store, path!("/dl/not_open"), cx);

    let db = FakeDb::default();
    trusted.update(cx, |trusted, cx| {
        trusted
            .revoke(&store, Path::new(path!("/dl")), cx, save_into(&db))
            .unwrap()
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert!(!can_trust(&trusted, &store, a, cx), "/dl/a is under /dl");
    assert!(!can_trust(&trusted, &store, b, cx), "/dl/b is under /dl");
    assert!(can_trust(&trusted, &store, c, cx), "/dl2 is not under /dl");
    assert_eq!(
        trusted_via(&trusted, &store, c, cx),
        Some(TrustSource::Covering(PathBuf::from(path!("/dl2"))))
    );
    assert_eq!(
        db.lock().clone().unwrap().get(&None),
        Some(&paths(&[path!("/dl2")])),
        "only /dl2 is saved"
    );
}

#[gpui::test]
async fn revoke_all_stores_on_host(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/dl"), json!({ "a": {}, "b": {} }))
        .await;
    let project_a = Project::test(fs.clone(), [path!("/dl/a").as_ref()], cx).await;
    let project_b = Project::test(fs, [path!("/dl/b").as_ref()], cx).await;
    let trusted = init_trust(DbTrustedPaths::default(), cx);
    let store_a = track(&project_a, None, cx);
    let store_b = track(&project_b, None, cx);
    let (a, b) = (
        first_worktree_id(&store_a, cx),
        first_worktree_id(&store_b, cx),
    );
    trust_abs(&trusted, &store_a, path!("/dl"), cx);
    trust_abs(&trusted, &store_b, path!("/dl"), cx);
    assert!(can_trust(&trusted, &store_a, a, cx) && can_trust(&trusted, &store_b, b, cx));

    let seen = record_events(&trusted, cx);
    let db = FakeDb::default();
    trusted.update(cx, |trusted, cx| {
        // Revoked through one store, applies to both.
        trusted
            .revoke(&store_a, Path::new(path!("/dl")), cx, save_into(&db))
            .unwrap()
    });
    assert!(!can_trust(&trusted, &store_a, a, cx));
    assert!(!can_trust(&trusted, &store_b, b, cx));
    assert_eq!(seen.borrow().len(), 2, "one Restricted event per store");
}

#[gpui::test]
async fn revoke_cancels_pending_save(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/"), json!({ "x": { "y": {} }, "dl": { "a": {} } }))
        .await;
    let project = Project::test(fs, [path!("/x/y").as_ref()], cx).await;
    // /dl was saved by an earlier session: `track` loads it into the store, and the DB map keeps it.
    let trusted = init_trust(
        DbTrustedPaths::from_iter([(None, paths(&[path!("/dl")]))]),
        cx,
    );
    let store = track(&project, None, cx);
    let id = first_worktree_id(&store, cx);

    // The workspace saves on every Trusted event: this save is pending, holding /dl and /x/y.
    let db = FakeDb::default();
    trusted.update(cx, |trusted, cx| {
        trusted.trust(&store, HashSet::from_iter([PathTrust::Worktree(id)]), cx);
        trusted.schedule_serialization(cx, save_into(&db));
    });
    // Revoked right away, before the 200 ms are up.
    trusted.update(cx, |trusted, cx| {
        trusted
            .revoke(&store, Path::new(path!("/dl")), cx, save_into(&db))
            .unwrap()
    });
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.run_until_parked();

    assert_eq!(
        db.lock().clone().expect("a save happened"),
        DbTrustedPaths::from_iter([(None, paths(&[path!("/x/y")]))]),
        "the DB holds exactly /x/y: /dl neither survives from the old pending save nor from db_trusted_paths"
    );
}

#[gpui::test]
async fn revoke_never_trusts(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/"), json!({ "dl": { "a": {} }, "x": { "y": {} } }))
        .await;
    let project = Project::test(fs, [path!("/dl/a").as_ref(), path!("/x/y").as_ref()], cx).await;
    let (trusted, _) = track_project(&project, cx);
    let store = project.read_with(cx, |project, _| project.worktree_store());
    let ids = store.read_with(cx, |store, cx| {
        store
            .worktrees()
            .map(|worktree| worktree.read(cx).id())
            .collect::<Vec<_>>()
    });
    for id in &ids {
        assert!(!can_trust(&trusted, &store, *id, cx));
    }

    let seen = record_events(&trusted, cx);
    let db = FakeDb::default();
    trusted.update(cx, |trusted, cx| {
        trusted
            .revoke(&store, Path::new(path!("/dl")), cx, save_into(&db))
            .unwrap();
        trusted
            .revoke(
                &store,
                Path::new(path!("/never_trusted")),
                cx,
                save_into(&db),
            )
            .unwrap();
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert!(!seen.borrow().contains(&Seen::Trusted), "no Trusted event");
    // (A restricted worktree answers `can_trust` before looking at the set, so the DB below is
    // what proves nothing got trusted.)
    assert!(
        db.lock()
            .clone()
            .unwrap()
            .values()
            .all(|saved| saved.is_empty()),
        "nothing is saved as trusted"
    );
}

#[gpui::test]
async fn revoke_remote_is_refused(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/dl"), json!({ "a": {}, "b": {} }))
        .await;
    let local = Project::test(fs.clone(), [path!("/dl/a").as_ref()], cx).await;
    let remote = Project::test(fs.clone(), [path!("/dl/b").as_ref()], cx).await;
    let untracked = Project::test(fs, [path!("/dl/a").as_ref()], cx).await;
    let trusted = init_trust(DbTrustedPaths::default(), cx);
    let local_store = track(&local, None, cx);
    let remote_store = track(&remote, Some(RemoteConnectionIdentity::Mock { id: 1 }), cx);
    let untracked_store = untracked.read_with(cx, |project, _| project.worktree_store());
    let (local_id, remote_id) = (
        first_worktree_id(&local_store, cx),
        first_worktree_id(&remote_store, cx),
    );
    trust_abs(&trusted, &local_store, path!("/dl"), cx);
    trust_abs(&trusted, &remote_store, path!("/dl"), cx);

    let seen = record_events(&trusted, cx);
    let db = FakeDb::default();
    for refused in [&remote_store, &untracked_store] {
        let result = trusted.update(cx, |trusted, cx| {
            trusted.revoke(refused, Path::new(path!("/dl")), cx, save_into(&db))
        });
        assert!(result.is_err(), "remote and untracked stores are refused");
    }
    // A relative path would match everything.
    let result = trusted.update(cx, |trusted, cx| {
        trusted.revoke(&local_store, Path::new(""), cx, save_into(&db))
    });
    assert!(result.is_err(), "relative paths are refused");
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert!(seen.borrow().is_empty(), "a refusal changes nothing");
    assert!(db.lock().is_none(), "a refusal saves nothing");
    assert!(can_trust(&trusted, &local_store, local_id, cx));
    assert!(can_trust(&trusted, &remote_store, remote_id, cx));

    // The remote host's trust is also left alone by a local revoke.
    trusted.update(cx, |trusted, cx| {
        trusted
            .revoke(&local_store, Path::new(path!("/dl")), cx, save_into(&db))
            .unwrap()
    });
    assert!(!can_trust(&trusted, &local_store, local_id, cx));
    assert!(
        can_trust(&trusted, &remote_store, remote_id, cx),
        "remote trust is not a local path"
    );
}

#[gpui::test]
async fn revoke_removes_children_trusted_directly(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/dl"), json!({ "a": { "main.rs": "" } }))
        .await;
    let project = Project::test(fs, [path!("/dl/a").as_ref()], cx).await;
    // Saved as /dl/a, `track` turns it into the open worktree's own `Worktree(id)` entry.
    let trusted = init_trust(
        DbTrustedPaths::from_iter([(None, paths(&[path!("/dl/a")]))]),
        cx,
    );
    let store = track(&project, None, cx);
    let id = first_worktree_id(&store, cx);
    assert!(can_trust(&trusted, &store, id, cx));
    assert_eq!(
        trusted_via(&trusted, &store, id, cx),
        None,
        "trusted by its own entry, no parent to name"
    );

    let db = FakeDb::default();
    trusted.update(cx, |trusted, cx| {
        trusted
            .revoke(&store, Path::new(path!("/dl")), cx, save_into(&db))
            .unwrap()
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert!(!can_trust(&trusted, &store, id, cx), "/dl/a is under /dl");
    assert!(
        db.lock()
            .clone()
            .unwrap()
            .values()
            .flatten()
            .all(|saved| !Path::new(saved).starts_with(path!("/dl"))),
        "nothing under /dl is saved"
    );
}

#[gpui::test]
async fn revoke_prunes_closed_stores(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/dl"), json!({ "a": {} })).await;
    let project = Project::test(fs.clone(), [path!("/dl/a").as_ref()], cx).await;
    let trusted = init_trust(
        DbTrustedPaths::from_iter([(None, paths(&[path!("/dl")]))]),
        cx,
    );
    // Both stores load /dl; the bare one joins last, so nothing prunes it when it is gone
    // (a project keeps its store alive through cycles, hence no project here).
    let store = track(&project, None, cx);
    let closed =
        cx.update(|cx| cx.new(|_| WorktreeStore::local(false, fs, WorktreeIdCounter::default())));
    cx.update(|cx| track_worktree_trust(closed.clone(), None, None, None, cx));
    let weak_closed = closed.downgrade();
    drop(closed);
    cx.run_until_parked();
    assert!(
        weak_closed.upgrade().is_none(),
        "the second store is closed"
    );

    let db = FakeDb::default();
    trusted.update(cx, |trusted, cx| {
        trusted
            .revoke(&store, Path::new(path!("/dl")), cx, save_into(&db))
            .unwrap()
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert!(
        db.lock()
            .clone()
            .unwrap()
            .get(&None)
            .is_none_or(|saved| saved.is_empty()),
        "the closed store's /dl is not saved back"
    );
}

#[gpui::test]
async fn revoke_refused_when_trust_all(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/dl"), json!({ "a": {} })).await;
    let project = Project::test(fs, [path!("/dl/a").as_ref()], cx).await;
    let (trusted, id) = track_project(&project, cx);
    let store = project.read_with(cx, |project, _| project.worktree_store());
    trust_abs(&trusted, &store, path!("/dl"), cx);
    cx.update(|cx| {
        cx.update_global::<SettingsStore, _>(|settings, cx| {
            settings.update_user_settings(cx, |content| {
                content.session.get_or_insert_default().trust_all_worktrees = Some(true)
            })
        })
    });

    let db = FakeDb::default();
    let result = trusted.update(cx, |trusted, cx| {
        trusted.revoke(&store, Path::new(path!("/dl")), cx, save_into(&db))
    });
    assert!(result.is_err(), "trust-all would hide the revoke");
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    assert!(db.lock().is_none(), "nothing saved");

    cx.update(|cx| {
        cx.update_global::<SettingsStore, _>(|settings, cx| {
            settings.update_user_settings(cx, |content| {
                content.session.get_or_insert_default().trust_all_worktrees = Some(false)
            })
        })
    });
    assert!(
        trusted_via(&trusted, &store, id, cx).is_some(),
        "the refused revoke removed nothing in memory"
    );
}

/// Upstream `can_trust` trusts a single file while any other path on the host is trusted, so
/// revoking the folder over it does not restrict it (and emits nothing for it).
#[gpui::test]
async fn revoke_keeps_single_files_while_other_path_trusted(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        path!("/"),
        json!({ "dl": { "a": {}, "loose.txt": "" }, "other": {} }),
    )
    .await;
    let project = Project::test(fs, [path!("/dl/a").as_ref()], cx).await;
    let (trusted, id) = track_project(&project, cx);
    let store = project.read_with(cx, |project, _| project.worktree_store());
    trust_abs(&trusted, &store, path!("/dl"), cx);
    trust_abs(&trusted, &store, path!("/other"), cx);
    let loose = project
        .update(cx, |project, cx| {
            project.find_or_create_worktree(path!("/dl/loose.txt"), true, cx)
        })
        .await
        .unwrap()
        .0;
    let loose_id = loose.read_with(cx, |worktree, _| worktree.id());
    assert!(loose.read_with(cx, |worktree, _| worktree.is_single_file()));
    assert!(can_trust(&trusted, &store, loose_id, cx));

    let db = FakeDb::default();
    trusted.update(cx, |trusted, cx| {
        trusted
            .revoke(&store, Path::new(path!("/dl")), cx, save_into(&db))
            .unwrap()
    });

    assert!(
        !can_trust(&trusted, &store, id, cx),
        "the folder is restricted"
    );
    assert!(
        can_trust(&trusted, &store, loose_id, cx),
        "the single file stays trusted: /other is still trusted on this host"
    );
}
