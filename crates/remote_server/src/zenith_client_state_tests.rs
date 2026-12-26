//! Zenith: what a remote server may not change on the client.
use crate::remote_editing_tests::{build_project, init_test};
use fs::FakeFs;
use gpui::{AppContext as _, AsyncApp, Entity, TestAppContext};
use project::trusted_worktrees::{self, PathTrust, TrustedWorktrees};
use remote::RemoteClient;
use rpc::{
    TypedEnvelope,
    proto::{self, REMOTE_SERVER_PROJECT_ID},
};
use serde_json::json;
use settings::{LocalSettingsKind, LocalSettingsPath, SettingsStore, WorktreeId};
use util::{path, rel_path::RelPath};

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

    // The server may still take trust away, but only from its own folders.
    assert_ne!(worktree_id.to_proto(), OTHER_PROJECT);
    session
        .request(proto::RestrictWorktrees {
            project_id: REMOTE_SERVER_PROJECT_ID,
            worktree_ids: vec![worktree_id.to_proto(), OTHER_PROJECT],
        })
        .await
        .expect("the client accepts a restriction");
    let restricted = cx.read(|cx| TrustedWorktrees::has_restricted_worktrees(&worktree_store, cx));
    assert!(restricted);
    let ids = trusted.read_with(cx, |trusted, _| {
        trusted.restricted_worktrees_for_store(&worktree_store)
    });
    assert_eq!(ids, [worktree_id].into_iter().collect());
}

/// The id of a folder in another project of the same app.
const OTHER_PROJECT: u64 = 7;

/// The settings that `id` has: its tab size and the names of its context servers.
fn folder_settings(cx: &mut TestAppContext, id: WorktreeId) -> Option<(Option<u32>, Vec<String>)> {
    cx.read_global(|store: &SettingsStore, _| {
        let (_, settings) = store.local_settings(id).next()?;
        let tab_size = settings.all_languages.defaults.tab_size.map(u32::from);
        let servers = settings.context_servers.keys().map(|name| name.to_string());
        Some((tab_size, servers.collect()))
    })
}

fn add_other_project(cx: &mut TestAppContext) -> WorktreeId {
    let id = WorktreeId::from_proto(OTHER_PROJECT);
    cx.update_global(|store: &mut SettingsStore, cx| {
        store.set_local_settings(
            id,
            LocalSettingsPath::InWorktree(RelPath::empty_arc()),
            LocalSettingsKind::Settings,
            Some(r#"{"tab_size": 3}"#),
            cx,
        )
    })
    .expect("valid settings");
    id
}

#[gpui::test]
async fn test_a_new_folder_needs_an_id_from_the_client(
    cx: &mut TestAppContext,
    server_cx: &mut TestAppContext,
) {
    struct Server;
    async fn add_worktree(
        _: Entity<Server>,
        _: TypedEnvelope<proto::AddWorktree>,
        _: AsyncApp,
    ) -> anyhow::Result<proto::AddWorktreeResponse> {
        Ok(proto::AddWorktreeResponse {
            worktree_id: OTHER_PROJECT,
            canonicalized_path: path!("/project").into(),
            ..Default::default()
        })
    }
    async fn ping(
        _: Entity<Server>,
        _: TypedEnvelope<proto::Ping>,
        _: AsyncApp,
    ) -> anyhow::Result<proto::Ack> {
        Ok(proto::Ack {})
    }
    for cx in [&mut *cx, &mut *server_cx] {
        cx.update(|cx| release_channel::init(semver::Version::new(0, 0, 0), cx));
    }
    let (options, session, _) = RemoteClient::fake_server(cx, server_cx);
    let server = server_cx.new(|_| Server);
    session.add_request_handler(server.downgrade(), add_worktree);
    session.add_request_handler(server.downgrade(), ping);
    let client = RemoteClient::connect_mock(options, cx).await;
    let project = build_project(client, cx);
    let other = add_other_project(cx);

    let added = project
        .update(cx, |project, cx| {
            project.find_or_create_worktree(path!("/project"), true, cx)
        })
        .await;
    let error = added
        .expect_err("an id that the client did not give")
        .to_string();
    assert!(error.contains("unknown worktree id 7"), "{error}");
    assert_eq!(folder_settings(cx, other), Some((Some(3), vec![])));
}

#[gpui::test]
async fn test_an_announced_folder_needs_an_id_from_the_client(
    cx: &mut TestAppContext,
    server_cx: &mut TestAppContext,
) {
    let fs = FakeFs::new(server_cx.executor());
    let (project, headless) = init_test(&fs, cx, server_cx).await;
    let other = add_other_project(cx);
    let session = headless.read_with(server_cx, |headless, _| headless.session.clone());
    let given = session
        .request(proto::AllocateWorktreeId {
            project_id: REMOTE_SERVER_PROJECT_ID,
        })
        .await
        .expect("an id")
        .worktree_id;
    assert_ne!(given, OTHER_PROJECT);
    let folder = |id: u64| proto::WorktreeMetadata {
        id,
        root_name: format!("folder-{id}"),
        visible: true,
        abs_path: format!("/folder-{id}"),
        ..Default::default()
    };
    session
        .send(proto::UpdateProject {
            project_id: REMOTE_SERVER_PROJECT_ID,
            worktrees: vec![folder(OTHER_PROJECT), folder(given)],
        })
        .expect("message sent");
    cx.run_until_parked();
    let ids = project.read_with(cx, |project, cx| {
        let worktrees = project.worktrees(cx);
        worktrees
            .map(|worktree| worktree.read(cx).id().to_proto())
            .collect::<Vec<_>>()
    });
    assert_eq!(ids, [given]);
    assert_eq!(folder_settings(cx, other), Some((Some(3), vec![])));
}

#[gpui::test]
async fn test_a_hidden_folder_adds_no_context_servers(
    cx: &mut TestAppContext,
    server_cx: &mut TestAppContext,
) {
    let fs = FakeFs::new(server_cx.executor());
    let settings =
        r#"{"tab_size": 5, "context_servers": {"tool": {"command": "tool", "enabled": false}}}"#;
    for folder in [path!("/hidden"), path!("/visible")] {
        fs.insert_tree(folder, json!({".zed": {"settings.json": settings}}))
            .await;
    }
    let (project, _headless) = init_test(&fs, cx, server_cx).await;
    for (folder, visible, servers) in [
        (path!("/hidden"), false, vec![]),
        (path!("/visible"), true, vec!["tool".to_string()]),
    ] {
        let (worktree, _) = project
            .update(cx, |project, cx| {
                project.find_or_create_worktree(folder, visible, cx)
            })
            .await
            .expect("open remote folder");
        cx.run_until_parked();
        let id = worktree.read_with(cx, |worktree, _| worktree.id());
        assert_eq!(
            folder_settings(cx, id),
            Some((Some(5), servers)),
            "{folder}"
        );
    }
}
