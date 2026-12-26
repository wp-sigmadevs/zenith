//! Zenith: what a remote server may not change on the client.
use crate::remote_editing_tests::init_test;
use fs::FakeFs;
use gpui::TestAppContext;
use project::trusted_worktrees::{self, PathTrust, TrustedWorktrees};
use rpc::proto::{self, REMOTE_SERVER_PROJECT_ID};
use serde_json::json;
use settings::SettingsStore;
use util::path;

#[gpui::test]
async fn test_client_keeps_its_user_settings(
    cx: &mut TestAppContext,
    server_cx: &mut TestAppContext,
) {
    let fs = FakeFs::new(server_cx.executor());
    let (_project, headless) = init_test(&fs, cx, server_cx).await;
    cx.update_global(|store: &mut SettingsStore, cx| {
        store.set_user_settings(r#"{"tab_size": 3}"#, cx).result()
    })
    .expect("valid client settings");
    cx.run_until_parked();
    let raw = |cx: &mut TestAppContext| {
        cx.read_global(|store: &SettingsStore, _| store.raw_user_settings().cloned())
    };
    let before = raw(cx);
    assert!(before.is_some());
    assert_eq!(raw(server_cx), before, "the server follows the client");

    headless
        .read_with(server_cx, |headless, _| headless.session.clone())
        .send(proto::UpdateUserSettings {
            project_id: REMOTE_SERVER_PROJECT_ID,
            contents: r#"{"tab_size": 7}"#.into(),
        })
        .expect("message sent");
    cx.run_until_parked();
    assert_eq!(raw(cx), before);
}

#[gpui::test]
async fn test_client_decides_trust(cx: &mut TestAppContext, server_cx: &mut TestAppContext) {
    let fs = FakeFs::new(server_cx.executor());
    fs.insert_tree(path!("/project"), json!({"README.md": "project"}))
        .await;
    let (project, headless) = init_test(&fs, cx, server_cx).await;
    let worktree_store = project.read_with(cx, |project, _| project.worktree_store());
    cx.update(|cx| {
        trusted_worktrees::init(Default::default(), cx);
        trusted_worktrees::track_worktree_trust(worktree_store.clone(), None, None, None, cx);
    });
    let (worktree, _) = project
        .update(cx, |project, cx| {
            project.find_or_create_worktree(path!("/project"), true, cx)
        })
        .await
        .expect("open remote project");
    cx.run_until_parked();
    let worktree_id = worktree.read_with(cx, |worktree, _| worktree.id());
    let trusted = cx.update(|cx| TrustedWorktrees::try_get_global(cx).expect("trust store exists"));
    let is_trusted = |cx: &mut TestAppContext| {
        trusted.update(cx, |trusted, cx| {
            trusted.can_trust(&worktree_store, worktree_id, cx)
        })
    };
    assert!(!is_trusted(cx));

    let by_id = proto::path_trust::Content::WorktreeId(worktree_id.to_proto());
    let by_path = proto::path_trust::Content::AbsPath(path!("/project").into());
    let session = headless.read_with(server_cx, |headless, _| headless.session.clone());
    let response = session
        .request(proto::TrustWorktrees {
            project_id: REMOTE_SERVER_PROJECT_ID,
            trusted_paths: [by_id, by_path]
                .map(|content| proto::PathTrust {
                    content: Some(content),
                })
                .to_vec(),
        })
        .await;
    cx.run_until_parked();
    assert!(!is_trusted(cx));
    assert!(response.is_err(), "the client has no handler for it");

    trusted.update(cx, |trusted, cx| {
        trusted.trust(
            &worktree_store,
            [PathTrust::Worktree(worktree_id)].into_iter().collect(),
            cx,
        );
    });
    assert!(is_trusted(cx));

    // The server may still take trust away.
    session
        .request(proto::RestrictWorktrees {
            project_id: REMOTE_SERVER_PROJECT_ID,
            worktree_ids: vec![worktree_id.to_proto()],
        })
        .await
        .expect("the client accepts a restriction");
    let restricted = cx.read(|cx| TrustedWorktrees::has_restricted_worktrees(&worktree_store, cx));
    assert!(restricted);
}
