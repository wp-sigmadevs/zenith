use crate::{
    IdeServerSettings,
    lockfile::{
        LockContent, ide_dir_from, pid_alive, remove_lockfile, remove_private, sweep_stale,
        write_lockfile, write_private,
    },
    rpc::{self, Route},
    token::{ct_eq, new_token},
};
use gpui::TestAppContext;
use serde_json::json;
use settings::{Settings as _, SettingsStore};
use std::{ffi::OsStr, path::Path};

#[gpui::test]
fn settings_defaults(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let store = SettingsStore::test(cx);
        cx.set_global(store);
        crate::init(cx);
        assert_eq!(
            IdeServerSettings::get_global(cx),
            &IdeServerSettings {
                enabled: true,
                port: 0,
                claude_code_lockfile: true,
                mcp_http: false
            }
        );
    });
}

#[test]
fn token_is_32_lower_hex_and_unique() {
    let (a, b) = (new_token(), new_token());
    for t in [&a, &b] {
        assert_eq!(t.len(), 32);
        assert!(t.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')), "{t}");
    }
    assert_ne!(a, b);
}

#[test]
fn ct_eq_cases() {
    assert!(ct_eq(b"abc", b"abc"));
    assert!(!ct_eq(b"abc", b"abd"));
    assert!(!ct_eq(b"abc", b"abcd"));
    assert!(ct_eq(b"", b""));
}

#[test]
fn ide_dir_from_env() {
    let home = Path::new("/h");
    assert_eq!(ide_dir_from(None, home), Path::new("/h/.claude/ide"));
    assert_eq!(
        ide_dir_from(Some(OsStr::new("")), home),
        Path::new("/h/.claude/ide")
    );
    assert_eq!(
        ide_dir_from(Some(OsStr::new("/cfg")), home),
        Path::new("/cfg/ide")
    );
    assert_eq!(
        ide_dir_from(Some(OsStr::new("rel/cfg")), home),
        Path::new("/h/.claude/ide")
    );
}

#[test]
fn pid_alive_cases() {
    assert!(pid_alive(std::process::id()));
    assert!(!pid_alive(2147483647));
    assert!(!pid_alive(0));
    assert!(!pid_alive(4294967295));
}

fn reply(text: &str) -> serde_json::Value {
    match rpc::route(text) {
        Route::Reply(value) | Route::Hello { reply: value, .. } => value,
        other => panic!("expected a reply, got {other:?}"),
    }
}

#[test]
fn rpc_initialize() {
    let expected = |id: serde_json::Value| {
        json!({"jsonrpc":"2.0","id":id,"result":{
            "protocolVersion":"2025-03-26","capabilities":{"tools":{}},
            "serverInfo":{"name":"zenith","version":env!("CARGO_PKG_VERSION")}}})
    };
    let req = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#;
    assert_eq!(reply(req), expected(json!(1)));
    let req = r#"{"jsonrpc":"2.0","id":"abc","method":"initialize","params":{"protocolVersion":"1999-01-01"}}"#;
    assert_eq!(reply(req), expected(json!("abc")));
}

#[test]
fn rpc_hello_carries_client_name() {
    let initialize = |name: Option<&str>| {
        let params = name.map_or_else(|| json!({}), |n| json!({"clientInfo": {"name": n}}));
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":params}).to_string()
    };
    let long = "x".repeat(100);
    for (given, expected) in [
        (Some("claude-code"), "claude-code".to_string()),
        (None, "unknown client".to_string()),
        (Some("a\u{0}b\u{202E}c"), "abc".to_string()),
        (Some(long.as_str()), "x".repeat(64)),
        (Some("   "), "unknown client".to_string()),
        (Some("Claude\u{200B}Code"), "ClaudeCode".to_string()),
    ] {
        let text = initialize(given);
        match rpc::route(&text) {
            Route::Hello { reply, client } => {
                assert_eq!(&*client, expected, "{given:?}");
                assert_eq!(
                    reply,
                    json!({"jsonrpc":"2.0","id":1,"result":{
                        "protocolVersion":"2025-03-26","capabilities":{"tools":{}},
                        "serverInfo":{"name":"zenith","version":env!("CARGO_PKG_VERSION")}}}),
                    "{given:?}"
                );
            }
            other => panic!("expected hello, got {other:?}"),
        }
    }
}

#[test]
fn client_name_drops_format_chars() {
    let name = |raw: &str| rpc::client_name(Some(raw)).to_string();
    assert_eq!(name("a\u{00AD}b\u{2028}c\u{FE0F}"), "abc");
    assert_eq!(name("a\u{2029}b\u{034F}c\u{180E}d"), "abcd");
    assert_eq!(name("a\u{115F}b\u{1160}c\u{3164}d\u{FFA0}e"), "abcde");
    assert_eq!(name("a\u{E0041}b\u{E0000}c\u{FE00}"), "abc");
    assert_eq!(name("\u{2028}\u{00AD}"), "unknown client");
    assert_eq!(name("claude-code"), "claude-code");
}

#[test]
fn rpc_denied_shape() {
    assert_eq!(
        rpc::denied(json!(5)),
        json!({"jsonrpc":"2.0","id":5,"error":{"code":-32001,"message":"Denied by the user"}})
    );
}

#[test]
fn rpc_notifications_get_no_reply() {
    for text in [
        r#"{"jsonrpc":"2.0","method":"ide_connected","params":{"pid":1}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
    ] {
        assert_eq!(rpc::route(text), Route::Ready, "{text}");
    }
    for text in [
        r#"{"jsonrpc":"2.0","method":"nope"}"#,
        r#"{"jsonrpc":"2.0","id":9,"result":{}}"#,
        r#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"getOpenEditors"}}"#,
    ] {
        assert_eq!(rpc::route(text), Route::Silent, "{text}");
    }
}

#[test]
fn rpc_errors() {
    assert_eq!(
        reply(r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#),
        json!({"jsonrpc":"2.0","id":3,"result":{}})
    );
    assert_eq!(
        reply(r#"{"jsonrpc":"2.0","id":4,"method":"nope"}"#),
        json!({"jsonrpc":"2.0","id":4,"error":{"code":-32601,"message":"Method not found"}})
    );
    let parse = reply("not json{");
    assert_eq!(
        parse,
        json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}})
    );
    assert!(!parse.to_string().contains("not json"));
    for text in ["[]", "42", r#"{"jsonrpc":"2.0","id":5}"#] {
        assert_eq!(
            reply(text),
            json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"Invalid Request"}}),
            "{text}"
        );
    }
}

const SIX: [&str; 6] = [
    "getCurrentSelection",
    "getDiagnostics",
    "getLatestSelection",
    "getOpenEditors",
    "getWorkspaceFolders",
    "openFile",
];

#[test]
fn rpc_tools() {
    let list = reply(r#"{"jsonrpc":"2.0","id":6,"method":"tools/list"}"#);
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 6);
    for tool in tools {
        let expected = match tool["name"].as_str().unwrap() {
            "getDiagnostics" => json!({"type":"object","properties":{"uri":{"type":"string"}}}),
            "openFile" => json!({
                "type": "object",
                "properties": {
                    "filePath": {"type": "string"},
                    "preview": {"type": "boolean"},
                    "startText": {"type": "string"},
                    "endText": {"type": "string"},
                    "selectToEndOfLine": {"type": "boolean"},
                    "makeFrontmost": {"type": "boolean"},
                },
                "required": ["filePath"],
            }),
            _ => json!({"type":"object","properties":{}}),
        };
        assert_eq!(tool["inputSchema"], expected, "{}", tool["name"]);
    }
    assert_eq!(list["id"], 6);
    assert_eq!(
        reply(r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"nope"}}"#),
        json!({"jsonrpc":"2.0","id":7,"result":{
            "content":[{"type":"text","text":"unknown tool"}],"isError":true}})
    );
}

#[test]
fn tools_list_names() {
    let list = reply(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
    let mut names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, SIX);
}

#[test]
fn rpc_routes() {
    assert_eq!(
        rpc::route(
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"getOpenEditors"}}"#
        ),
        Route::Tool {
            id: json!(7),
            name: "getOpenEditors".into(),
            args: json!({})
        }
    );
    assert_eq!(
        rpc::route(
            r#"{"jsonrpc":"2.0","id":"s","method":"tools/call","params":{"name":"getOpenEditors","arguments":{"a":1}}}"#
        ),
        Route::Tool {
            id: json!("s"),
            name: "getOpenEditors".into(),
            args: json!({"a":1})
        }
    );
    assert_eq!(
        rpc::route(r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"nope"}}"#),
        Route::Reply(json!({"jsonrpc":"2.0","id":8,"result":{
            "content":[{"type":"text","text":"unknown tool"}],"isError":true}}))
    );
    assert_eq!(
        rpc::route(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#),
        Route::Reply(json!({"jsonrpc":"2.0","id":1,"result":{}}))
    );
    assert_eq!(
        rpc::route(r#"{"jsonrpc":"2.0","method":"ide_connected","params":{"pid":1}}"#),
        Route::Ready
    );
    assert_eq!(
        rpc::route(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
        Route::Ready
    );
}

#[test]
fn rpc_rejects_ids_that_are_not_string_or_integer() {
    for id in ["1.5", "true", "{}", "[1]"] {
        let text = format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"ping"}}"#);
        assert_eq!(
            reply(&text),
            json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"Invalid Request"}}),
            "{id}"
        );
    }
}

#[test]
fn tool_reply_and_notification_shapes() {
    assert_eq!(
        rpc::tool_reply(json!(9), &json!({"tabs":[]})),
        json!({"jsonrpc":"2.0","id":9,"result":{
            "content":[{"type":"text","text":"{\"tabs\":[]}"}],"isError":false}})
    );
    let note: serde_json::Value =
        serde_json::from_str(&rpc::notification("selection_changed", json!({"a":1}))).unwrap();
    assert_eq!(
        note,
        json!({"jsonrpc":"2.0","method":"selection_changed","params":{"a":1}})
    );
}

#[test]
fn tool_reply_plain_text() {
    assert_eq!(
        rpc::tool_reply(json!(1), &json!("Opened file: /x")),
        json!({"jsonrpc":"2.0","id":1,"result":{
            "content":[{"type":"text","text":"Opened file: /x"}],"isError":false}})
    );
}

#[test]
fn broadcast_drops_on_full_prunes_closed() {
    use futures::channel::mpsc::{self, TryRecvError};
    use std::sync::Arc;
    let note: Arc<str> = Arc::from("n");
    // `channel(0)` still holds one message per sender: the second send finds it full.
    let (full_tx, mut full_rx) = mpsc::channel::<Arc<str>>(0);
    let (closed_tx, closed_rx) = mpsc::channel::<Arc<str>>(0);
    drop(closed_rx);
    let mut clients = vec![full_tx, closed_tx];
    crate::server::broadcast(&mut clients, &note);
    assert_eq!(clients.len(), 1, "closed client pruned");
    crate::server::broadcast(&mut clients, &note);
    assert_eq!(clients.len(), 1, "full client kept, note dropped");
    assert_eq!(&*full_rx.try_recv().unwrap(), "n");
    assert_eq!(
        full_rx.try_recv(),
        Err(TryRecvError::Empty),
        "second note dropped"
    );
}

fn content(token: &str) -> LockContent<'_> {
    LockContent {
        pid: std::process::id(),
        workspace_folders: vec!["/dir".to_string()],
        ide_name: "Zenith",
        transport: "ws",
        auth_token: token,
    }
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn lockfile_is_0600_and_named_by_port() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("ide");
        let path =
            write_lockfile(&dir, 51724, &content("0123456789abcdef0123456789abcdef")).unwrap();
        assert_eq!(path, dir.join("51724.lock"));
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(&dir), 0o700);
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(json["ideName"], "Zenith");
        assert_eq!(json["transport"], "ws");
        assert_eq!(json["pid"], std::process::id());
        assert_eq!(json["workspaceFolders"], serde_json::json!(["/dir"]));
        assert_eq!(json["authToken"], "0123456789abcdef0123456789abcdef");
        // Only the lock file is left: the temp file was renamed.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[test]
    fn lockfile_tightens_an_existing_loose_dir() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("ide");
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        write_lockfile(&dir, 1, &content("t")).unwrap();
        assert_eq!(mode(&dir), 0o700);
    }

    #[test]
    fn lockfile_replaces_a_previous_lock_for_the_same_port() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("ide");
        write_lockfile(&dir, 2, &content("old")).unwrap();
        let path = write_lockfile(&dir, 2, &content("new")).unwrap();
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(json["authToken"], "new");
    }

    #[test]
    fn failed_write_leaves_no_temp_file() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("ide");
        std::fs::create_dir_all(dir.join("9.lock")).unwrap();
        assert!(write_lockfile(&dir, 9, &content("t")).is_err());
        let names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("9.lock")]);
    }

    #[test]
    fn lockfile_refuses_symlinked_dir() {
        let root = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let dir = root.path().join("ide");
        symlink(target.path(), &dir).unwrap();
        assert!(write_lockfile(&dir, 51724, &content("t")).is_err());
        assert_eq!(std::fs::read_dir(target.path()).unwrap().count(), 0);
    }

    #[test]
    fn lockfile_refuses_symlinked_target() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("ide");
        std::fs::create_dir(&dir).unwrap();
        let victim = root.path().join("victim");
        std::fs::write(&victim, "keep").unwrap();
        symlink(&victim, dir.join("7.lock")).unwrap();
        assert!(write_lockfile(&dir, 7, &content("t")).is_err());
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
    }

    #[test]
    fn remove_lockfile_removes_a_regular_file() {
        let root = tempfile::tempdir().unwrap();
        let path = write_lockfile(&root.path().join("ide"), 3, &content("t")).unwrap();
        remove_lockfile(&path, std::process::id(), "t");
        assert!(!path.exists());
    }

    #[test]
    fn remove_lockfile_ignores_symlink() {
        let root = tempfile::tempdir().unwrap();
        let real = root.path().join("real");
        std::fs::write(&real, "keep").unwrap();
        let link = root.path().join("1.lock");
        symlink(&real, &link).unwrap();
        remove_lockfile(&link, std::process::id(), "t");
        assert!(real.exists());
        assert!(
            link.symlink_metadata().is_ok(),
            "the link itself is not ours to delete either"
        );
    }

    #[test]
    fn remove_lockfile_checks_owner() {
        let root = tempfile::tempdir().unwrap();
        let t = "0123456789abcdef0123456789abcdef";
        let own = std::process::id();
        let path = write_lockfile(&root.path().join("ide"), 5, &content(t)).unwrap();
        remove_lockfile(&path, own, &"x".repeat(32));
        assert!(path.exists(), "wrong token");
        remove_lockfile(&path, own + 1, t);
        assert!(path.exists(), "wrong pid");
        remove_lockfile(&path, own, t);
        assert!(!path.exists());
        let junk = root.path().join("9.lock");
        std::fs::write(&junk, "not json").unwrap();
        remove_lockfile(&junk, own, t);
        assert!(junk.exists(), "non-JSON is not ours");
    }

    #[test]
    fn private_file_is_0600_in_a_0700_dir_and_replaced() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("ide_server");
        let path = write_private(&dir, "mcp_token", b"first").unwrap();
        assert_eq!(path, dir.join("mcp_token"));
        assert_eq!((mode(&path), mode(&dir)), (0o600, 0o700));
        write_private(&dir, "mcp_token", b"second").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
        // The temp file was renamed away.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[test]
    fn private_file_refuses_symlinks() {
        let root = tempfile::tempdir().unwrap();
        let victim = root.path().join("victim");
        std::fs::write(&victim, "keep").unwrap();
        let dir = root.path().join("d");
        std::fs::create_dir(&dir).unwrap();
        symlink(&victim, dir.join("mcp_token")).unwrap();
        assert!(write_private(&dir, "mcp_token", b"x").is_err());
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
        let linked = root.path().join("linked");
        symlink(&dir, &linked).unwrap();
        assert!(write_private(&linked, "other", b"x").is_err());
        assert!(!dir.join("other").exists());
    }

    #[test]
    fn remove_private_needs_a_regular_file_with_the_expected_content() {
        let root = tempfile::tempdir().unwrap();
        let path = write_private(&root.path().join("d"), "t", b"secret").unwrap();
        for wrong in [&b"secreT"[..], b"secre", b"secret!", b""] {
            remove_private(&path, wrong);
            assert!(path.exists(), "{wrong:?}");
        }
        remove_private(&path, b"secret");
        assert!(!path.exists());
        // A symlink is left alone, and so is what it points to. The file holds its own path, the
        // same bytes as the link's target, so the link's length and the content both match.
        let real = root.path().join("real");
        let path_bytes = real.to_str().unwrap().as_bytes().to_vec();
        std::fs::write(&real, &path_bytes).unwrap();
        let link = root.path().join("link");
        symlink(&real, &link).unwrap();
        remove_private(&link, &path_bytes);
        assert!(real.exists() && link.symlink_metadata().is_ok());
        // Gone already: nothing to do.
        remove_private(&root.path().join("missing"), b"secret");
    }

    #[test]
    fn sweep_cases() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("ide");
        std::fs::create_dir(&dir).unwrap();
        let zenith = |pid: u32| format!(r#"{{"ideName":"Zenith","pid":{pid},"authToken":"t"}}"#);
        let dead = 2147483647;
        std::fs::write(dir.join("a.lock"), zenith(dead)).unwrap();
        std::fs::write(dir.join("b.lock"), zenith(std::process::id())).unwrap();
        std::fs::write(
            dir.join("c.lock"),
            format!(r#"{{"ideName":"Visual Studio Code","pid":{dead}}}"#),
        )
        .unwrap();
        let outside = root.path().join("outside");
        std::fs::write(&outside, zenith(dead)).unwrap();
        symlink(&outside, dir.join("d.lock")).unwrap();
        std::fs::write(dir.join("e.lock"), zenith(0)).unwrap();
        std::fs::write(dir.join("f.lock"), "not json").unwrap();
        std::fs::write(dir.join("g.txt"), zenith(dead)).unwrap();
        let mut padded = zenith(dead);
        padded.push_str(&" ".repeat(70000 - padded.len()));
        std::fs::write(dir.join("h.lock"), padded).unwrap();

        sweep_stale(&dir);

        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(
            left,
            ["b.lock", "c.lock", "d.lock", "f.lock", "g.txt", "h.lock"]
        );
        assert!(outside.exists());
    }
}

mod ws_tests {
    use crate::consent::Consent;
    use crate::ws::{self, Gate};
    use crate::{rpc, ws::Call};
    use async_tungstenite::{
        client_async,
        tungstenite::{self, Message, client::IntoClientRequest as _, http},
    };
    use futures::{
        StreamExt as _,
        channel::{mpsc, oneshot},
    };
    use serde_json::json;
    use smol::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use std::{
        future::Future,
        sync::{
            Arc, Mutex,
            atomic::{AtomicUsize, Ordering},
        },
        time::Duration,
    };

    const P: u16 = 51724;
    const T: &str = "0123456789abcdef0123456789abcdef";
    const AUTH: &str = "x-claude-code-ide-authorization";

    fn check(headers: &[(&str, &str)]) -> Gate {
        let mut request = http::Request::builder().uri("/");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        ws::check(&request.body(()).unwrap(), P, T)
    }

    #[test]
    fn ws_gate() {
        let host = ("host", "127.0.0.1:51724");
        let wrong = "f".repeat(32);
        assert_eq!(check(&[host]), Gate::Unauthorized);
        assert_eq!(check(&[host, (AUTH, &wrong)]), Gate::Unauthorized);
        assert_eq!(check(&[host, (AUTH, T), (AUTH, T)]), Gate::Unauthorized);
        assert_eq!(
            check(&[host, (AUTH, T), ("origin", "http://evil.com")]),
            Gate::Forbidden
        );
        assert_eq!(check(&[host, (AUTH, T), ("origin", "")]), Gate::Forbidden);
        assert_eq!(
            check(&[host, (AUTH, &wrong), ("origin", "http://evil.com")]),
            Gate::Forbidden
        );
        assert_eq!(
            check(&[("host", "evil.com:51724"), (AUTH, T)]),
            Gate::Forbidden
        );
        assert_eq!(check(&[(AUTH, T)]), Gate::Forbidden);
        assert_eq!(
            check(&[("host", "127.0.0.1:51725"), (AUTH, T)]),
            Gate::Forbidden
        );
        assert_eq!(check(&[("host", "127.0.0.1"), (AUTH, T)]), Gate::Forbidden);
        assert_eq!(check(&[host, host, (AUTH, T)]), Gate::Forbidden);
        for ok_host in ["127.0.0.1:51724", "localhost:51724", "LOCALHOST:51724"] {
            assert_eq!(
                check(&[("host", ok_host), (AUTH, T)]),
                Gate::Ok,
                "{ok_host}"
            );
        }
        assert_eq!(
            check(&[host, ("X-Claude-Code-Ide-Authorization", T)]),
            Gate::Ok
        );
    }

    #[test]
    fn bind_is_loopback() {
        let listener = ws::bind().unwrap();
        let addr = listener.local_addr().unwrap();
        assert_eq!(addr.ip(), std::net::Ipv4Addr::LOCALHOST);
        assert!(addr.port() >= 1024);
    }

    #[allow(clippy::disallowed_methods)] // real sockets need real time
    async fn sleep(duration: Duration) {
        smol::Timer::after(duration).await;
    }

    /// Runs `body` against a live server, panicking "hung" after 5 s. `failed_accepts` accept
    /// errors (EMFILE) are injected ahead of the real listener.
    fn with_server_cfg<F: Future<Output = ()>>(
        handshake_timeout: Duration,
        max_connections: usize,
        failed_accepts: usize,
        body: impl FnOnce(u16) -> F,
    ) {
        with_pump_server(
            handshake_timeout,
            max_connections,
            failed_accepts,
            |calls| async move {
                let _calls = calls;
                futures::future::pending::<()>().await;
            },
            body,
        );
    }

    fn with_pump_server<F: Future<Output = ()>, P: Future<Output = ()>>(
        handshake_timeout: Duration,
        max_connections: usize,
        failed_accepts: usize,
        pump: impl FnOnce(mpsc::Receiver<Call>) -> P,
        body: impl FnOnce(u16) -> F,
    ) {
        smol::block_on(async {
            let (calls_tx, calls_rx) = mpsc::channel(ws::CALL_QUEUE);
            let listener = ws::bind().unwrap();
            let port = listener.local_addr().unwrap().port();
            let accepts = futures::stream::iter(
                (0..failed_accepts).map(|_| Err(std::io::Error::from_raw_os_error(libc::EMFILE))),
            )
            .chain(listener.incoming());
            let serve = ws::serve(
                accepts,
                port,
                Arc::from(T),
                move || sleep(handshake_timeout),
                || sleep(Duration::from_millis(10)),
                max_connections,
                calls_tx,
            );
            let serve = async {
                serve.await;
                panic!("server exited");
            };
            let deadline = async {
                sleep(Duration::from_secs(5)).await;
                panic!("hung");
            };
            smol::future::or(
                smol::future::or(smol::future::or(serve, body(port)), pump(calls_rx)),
                deadline,
            )
            .await;
        });
    }

    fn with_server<F: Future<Output = ()>>(
        handshake_timeout: Duration,
        body: impl FnOnce(u16) -> F,
    ) {
        with_server_cfg(handshake_timeout, ws::MAX_CONNECTIONS, 0, body);
    }

    async fn connect(
        port: u16,
        headers: &[(&str, &str)],
    ) -> Result<async_tungstenite::WebSocketStream<smol::net::TcpStream>, tungstenite::Error> {
        let stream = smol::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let mut request = format!("ws://127.0.0.1:{port}/")
            .into_client_request()
            .unwrap();
        for (name, value) in headers {
            request.headers_mut().insert(
                http::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                value.parse().unwrap(),
            );
        }
        client_async(request, stream)
            .await
            .map(|(socket, _)| socket)
    }

    async fn initialize(socket: &mut async_tungstenite::WebSocketStream<smol::net::TcpStream>) {
        socket
            .send(Message::text(
                r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#,
            ))
            .await
            .unwrap();
        let Some(Ok(Message::Text(text))) = socket.next().await else {
            panic!("no reply");
        };
        let json: serde_json::Value = serde_json::from_str(text.as_str()).unwrap();
        assert_eq!(json["result"]["serverInfo"]["name"], "zenith");
        assert_eq!(json["id"], 1);
    }

    fn status(result: Result<impl Sized, tungstenite::Error>) -> u16 {
        match result {
            Err(tungstenite::Error::Http(response)) => response.status().as_u16(),
            Err(other) => panic!("{other}"),
            Ok(_) => panic!("handshake succeeded"),
        }
    }

    #[test]
    fn ws_end_to_end() {
        with_server(ws::HANDSHAKE_TIMEOUT, |port| async move {
            assert_eq!(status(connect(port, &[(AUTH, &"f".repeat(32))]).await), 401);
            assert_eq!(
                status(connect(port, &[(AUTH, T), ("origin", "http://evil.com")]).await),
                403
            );
            let mut socket = connect(port, &[(AUTH, T)]).await.unwrap();
            initialize(&mut socket).await;
        });
    }

    /// Raw handshake: sends `extra` header lines and returns the response head, lowercased.
    async fn raw_head(port: u16, extra: &str) -> String {
        let mut stream = smol::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        stream
            .write_all(
                format!(
                    "GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n{extra}\r\n"
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).await.unwrap();
            head.push(byte[0]);
        }
        String::from_utf8(head).unwrap().to_lowercase()
    }

    #[test]
    fn ws_selects_mcp_subprotocol() {
        with_server(ws::HANDSHAKE_TIMEOUT, |port| async move {
            let auth = format!("{AUTH}: {T}\r\n");
            for (offer, selected) in [
                ("mcp", true),
                ("foo, mcp", true),
                ("foo,mcp,bar", true),
                ("MCP", false),
                ("mcpx", false),
                ("foo", false),
            ] {
                let head =
                    raw_head(port, &format!("{auth}Sec-WebSocket-Protocol: {offer}\r\n")).await;
                assert!(head.starts_with("http/1.1 101"), "{offer}: {head}");
                assert_eq!(
                    head.contains("sec-websocket-protocol: mcp\r\n"),
                    selected,
                    "{offer}: {head}"
                );
                assert!(
                    selected || !head.contains("sec-websocket-protocol"),
                    "{offer}: {head}"
                );
            }
            // Offered on two header lines.
            let head = raw_head(
                port,
                &format!("{auth}Sec-WebSocket-Protocol: foo\r\nSec-WebSocket-Protocol: mcp\r\n"),
            )
            .await;
            assert!(head.contains("sec-websocket-protocol: mcp\r\n"), "{head}");
            // Nothing offered, nothing selected.
            let head = raw_head(port, &auth).await;
            assert!(head.starts_with("http/1.1 101"), "{head}");
            assert!(!head.contains("sec-websocket-protocol"), "{head}");
        });
    }

    #[test]
    fn ws_refused_handshake_never_selects_a_subprotocol() {
        with_server(ws::HANDSHAKE_TIMEOUT, |port| async move {
            let wrong = "f".repeat(32);
            let proto = "Sec-WebSocket-Protocol: mcp\r\n";
            for (extra, status) in [
                (format!("{AUTH}: {wrong}\r\n{proto}"), "401"),
                (proto.to_string(), "401"),
                (
                    format!("{AUTH}: {T}\r\nOrigin: http://evil.com\r\n{proto}"),
                    "403",
                ),
                (
                    format!("{AUTH}: {wrong}\r\nOrigin: http://evil.com\r\n{proto}"),
                    "403",
                ),
            ] {
                let head = raw_head(port, &extra).await;
                assert!(head.starts_with(&format!("http/1.1 {status}")), "{head}");
                assert!(!head.contains("sec-websocket-protocol"), "{head}");
            }
        });
    }

    #[test]
    fn ws_real_client_offering_mcp_connects() {
        with_server(ws::HANDSHAKE_TIMEOUT, |port| async move {
            let mut socket = connect(port, &[(AUTH, T), ("sec-websocket-protocol", "mcp")])
                .await
                .unwrap();
            initialize(&mut socket).await;
        });
    }

    #[test]
    fn ws_oversize_frame_closes() {
        with_server(ws::HANDSHAKE_TIMEOUT, |port| async move {
            let mut socket = connect(port, &[(AUTH, T)]).await.unwrap();
            let _ = socket.send(Message::text("a".repeat((1 << 20) + 1))).await;
            loop {
                match socket.next().await {
                    None | Some(Err(_) | Ok(Message::Close(_))) => break,
                    Some(Ok(_)) => {}
                }
            }
            let mut again = connect(port, &[(AUTH, T)]).await.unwrap();
            initialize(&mut again).await;
        });
    }

    #[test]
    fn ws_stalled_client_does_not_block() {
        assert_eq!(ws::HANDSHAKE_TIMEOUT, Duration::from_secs(5));
        with_server(Duration::from_millis(300), |port| async move {
            let mut stalled = smol::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            let mut good = smol::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            let request = format!(
                "GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n{AUTH}: {T}\r\n\r\n"
            );
            good.write_all(request.as_bytes()).await.unwrap();
            let mut buf = [0u8; 12];
            good.read_exact(&mut buf).await.unwrap();
            assert_eq!(&buf, b"HTTP/1.1 101");

            let mut byte = [0u8; 1];
            let early = smol::future::or(async { Some(stalled.read(&mut byte).await) }, async {
                sleep(Duration::from_millis(100)).await;
                None
            })
            .await;
            assert!(early.is_none(), "stalled client dropped before the timeout");
            assert_eq!(stalled.read(&mut byte).await.unwrap(), 0);
        });
    }

    #[test]
    fn ws_survives_accept_errors() {
        with_server_cfg(
            ws::HANDSHAKE_TIMEOUT,
            ws::MAX_CONNECTIONS,
            3,
            |port| async move {
                let mut socket = connect(port, &[(AUTH, T)]).await.unwrap();
                initialize(&mut socket).await;
            },
        );
    }

    async fn fake_pump(mut calls: mpsc::Receiver<Call>, ready: Arc<AtomicUsize>) {
        let mut clients = Vec::new();
        while let Some(call) = calls.next().await {
            match call {
                Call::Hello { decision, .. } => {
                    decision.send(Consent::AllowedOnce).ok();
                }
                Call::Ready(mut tx) => {
                    ready.fetch_add(1, Ordering::SeqCst);
                    for n in 1..=2 {
                        tx.try_send(rpc::notification("note", json!({"n": n})))
                            .unwrap();
                    }
                    clients.push(tx);
                }
                Call::Tool {
                    name, args, reply, ..
                } => {
                    assert_eq!(name, "getOpenEditors");
                    assert_eq!(args, json!({}));
                    reply.send(json!({"tabs": []})).unwrap();
                }
                Call::Gone => {}
            }
        }
    }

    #[test]
    fn ws_relays_calls_and_notes() {
        let ready = Arc::new(AtomicUsize::new(0));
        let seen = ready.clone();
        with_pump_server(
            ws::HANDSHAKE_TIMEOUT,
            ws::MAX_CONNECTIONS,
            0,
            move |calls| fake_pump(calls, ready),
            |port| async move {
                let mut socket = connect(port, &[(AUTH, T)]).await.unwrap();
                initialize(&mut socket).await;
                sleep(Duration::from_millis(100)).await;
                assert_eq!(seen.load(Ordering::SeqCst), 0, "ready before initialized");
                socket
                    .send(Message::text(
                        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
                    ))
                    .await
                    .unwrap();
                for n in 1..=2 {
                    let Some(Ok(Message::Text(text))) = socket.next().await else {
                        panic!("no note {n}");
                    };
                    let note: serde_json::Value = serde_json::from_str(text.as_str()).unwrap();
                    assert_eq!(
                        note,
                        json!({"jsonrpc":"2.0","method":"note","params":{"n":n}})
                    );
                }
                socket
                    .send(Message::text(
                        r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"getOpenEditors"}}"#,
                    ))
                    .await
                    .unwrap();
                let Some(Ok(Message::Text(text))) = socket.next().await else {
                    panic!("no tool reply");
                };
                let reply: serde_json::Value = serde_json::from_str(text.as_str()).unwrap();
                assert_eq!(
                    reply,
                    json!({"jsonrpc":"2.0","id":9,"result":{
                        "content":[{"type":"text","text":"{\"tabs\":[]}"}],"isError":false}})
                );
            },
        );
    }

    #[test]
    fn ws_tells_the_pump_when_a_ready_client_leaves() {
        let gone = Arc::new(AtomicUsize::new(0));
        let seen = gone.clone();
        with_pump_server(
            ws::HANDSHAKE_TIMEOUT,
            ws::MAX_CONNECTIONS,
            0,
            move |mut calls| async move {
                // Keeping every outbox open: a dropped one would end its connection.
                let mut outboxes = Vec::new();
                while let Some(call) = calls.next().await {
                    match call {
                        Call::Hello { decision, .. } => {
                            decision.send(Consent::AllowedOnce).ok();
                        }
                        Call::Ready(outbox) => outboxes.push(outbox),
                        Call::Gone => {
                            gone.fetch_add(1, Ordering::SeqCst);
                        }
                        Call::Tool { .. } => {}
                    }
                }
            },
            |port| async move {
                // Said hello only: the pump knows it from `Hello`, so it is told it left.
                let mut quiet = connect(port, &[(AUTH, T)]).await.unwrap();
                initialize(&mut quiet).await;
                drop(quiet);
                sleep(Duration::from_millis(100)).await;
                assert_eq!(seen.load(Ordering::SeqCst), 1);
                // Hello, allowed, then `initialized`: ready.
                let mut socket = connect(port, &[(AUTH, T)]).await.unwrap();
                initialize(&mut socket).await;
                socket
                    .send(Message::text(
                        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
                    ))
                    .await
                    .unwrap();
                sleep(Duration::from_millis(100)).await;
                assert_eq!(seen.load(Ordering::SeqCst), 1, "still connected");
                drop(socket);
                sleep(Duration::from_millis(200)).await;
                assert_eq!(seen.load(Ordering::SeqCst), 2);
            },
        );
    }

    const INITIALIZED: &str = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    const CALL_EDITORS: &str =
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"getOpenEditors"}}"#;

    #[test]
    fn ws_ping_answered_while_tool_waits() {
        let (release, released) = futures::channel::oneshot::channel::<()>();
        with_pump_server(
            ws::HANDSHAKE_TIMEOUT,
            ws::MAX_CONNECTIONS,
            0,
            move |mut calls| async move {
                let mut outboxes = Vec::new();
                let mut released = Some(released);
                while let Some(call) = calls.next().await {
                    match call {
                        Call::Hello { decision, .. } => {
                            decision.send(Consent::AllowedOnce).ok();
                        }
                        Call::Ready(outbox) => outboxes.push(outbox),
                        Call::Tool { reply, .. } => {
                            released.take().unwrap().await.unwrap();
                            reply.send(json!({"tabs": []})).unwrap();
                        }
                        Call::Gone => {}
                    }
                }
            },
            |port| async move {
                let mut socket = connect(port, &[(AUTH, T)]).await.unwrap();
                initialize(&mut socket).await;
                socket.send(Message::text(INITIALIZED)).await.unwrap();
                socket.send(Message::text(CALL_EDITORS)).await.unwrap();
                socket
                    .send(Message::text(r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#))
                    .await
                    .unwrap();
                socket
                    .send(Message::Ping(Default::default()))
                    .await
                    .unwrap();
                let Some(Ok(Message::Text(text))) = socket.next().await else {
                    panic!("no ping reply");
                };
                let reply: serde_json::Value = serde_json::from_str(text.as_str()).unwrap();
                assert_eq!(reply, json!({"jsonrpc":"2.0","id":2,"result":{}}));
                let Some(Ok(Message::Pong(_))) = socket.next().await else {
                    panic!("no pong");
                };
                release.send(()).unwrap();
                let Some(Ok(Message::Text(text))) = socket.next().await else {
                    panic!("no tool reply");
                };
                let reply: serde_json::Value = serde_json::from_str(text.as_str()).unwrap();
                assert_eq!(
                    reply,
                    json!({"jsonrpc":"2.0","id":1,"result":{
                        "content":[{"type":"text","text":"{\"tabs\":[]}"}],"isError":false}})
                );
            },
        );
    }

    #[test]
    fn ws_close_while_tool_waits() {
        let canceled = Arc::new(AtomicUsize::new(0));
        let seen = canceled.clone();
        with_pump_server(
            ws::HANDSHAKE_TIMEOUT,
            ws::MAX_CONNECTIONS,
            0,
            move |mut calls| async move {
                let mut outboxes = Vec::new();
                while let Some(call) = calls.next().await {
                    match call {
                        Call::Hello { decision, .. } => {
                            decision.send(Consent::AllowedOnce).ok();
                        }
                        Call::Ready(outbox) => outboxes.push(outbox),
                        Call::Tool { reply, .. } => {
                            // Held unanswered: the connection dropping must cancel it.
                            for _ in 0..20 {
                                if reply.is_canceled() {
                                    canceled.fetch_add(1, Ordering::SeqCst);
                                    break;
                                }
                                sleep(Duration::from_millis(50)).await;
                            }
                        }
                        Call::Gone => {}
                    }
                }
            },
            |port| async move {
                let mut socket = connect(port, &[(AUTH, T)]).await.unwrap();
                initialize(&mut socket).await;
                socket.send(Message::text(INITIALIZED)).await.unwrap();
                socket.send(Message::text(CALL_EDITORS)).await.unwrap();
                sleep(Duration::from_millis(100)).await;
                socket.send(Message::Close(None)).await.ok();
                for _ in 0..30 {
                    if seen.load(Ordering::SeqCst) == 1 {
                        return;
                    }
                    sleep(Duration::from_millis(50)).await;
                }
                panic!("the pump never saw the call canceled");
            },
        );
    }

    #[test]
    fn ws_in_flight_calls_are_capped() {
        let total = ws::CALL_QUEUE + ws::MAX_IN_FLIGHT + 2;
        let gone = Arc::new(AtomicUsize::new(0));
        let seen = gone.clone();
        let (release, released) = futures::channel::oneshot::channel::<()>();
        with_pump_server(
            ws::HANDSHAKE_TIMEOUT,
            ws::MAX_CONNECTIONS,
            0,
            move |mut calls| async move {
                let mut outboxes = Vec::new();
                let mut released = Some(released);
                while let Some(call) = calls.next().await {
                    match call {
                        Call::Hello { decision, .. } => {
                            decision.send(Consent::AllowedOnce).ok();
                        }
                        Call::Ready(outbox) => outboxes.push(outbox),
                        Call::Tool { reply, .. } => {
                            // The first call parks the pump: nothing further is read until released.
                            if let Some(released) = released.take() {
                                released.await.unwrap();
                            }
                            reply.send(json!({"tabs": []})).ok();
                        }
                        Call::Gone => {
                            gone.fetch_add(1, Ordering::SeqCst);
                        }
                    }
                }
            },
            |port| async move {
                let mut socket = connect(port, &[(AUTH, T)]).await.unwrap();
                initialize(&mut socket).await;
                socket.send(Message::text(INITIALIZED)).await.unwrap();
                for id in 1..=total {
                    let call = format!(
                        r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"getOpenEditors"}}}}"#
                    );
                    socket.send(Message::text(call)).await.unwrap();
                }
                socket
                    .send(Message::Ping(Default::default()))
                    .await
                    .unwrap();
                // The calls over the cap are refused at once, ids echoed, then the pong.
                for id in ws::MAX_IN_FLIGHT + 1..=total {
                    let Some(Ok(Message::Text(text))) = socket.next().await else {
                        panic!("no busy reply for {id}");
                    };
                    let reply: serde_json::Value = serde_json::from_str(text.as_str()).unwrap();
                    assert_eq!(
                        reply,
                        json!({"jsonrpc":"2.0","id":id,
                            "error":{"code":-32000,"message":"Too many calls in flight"}})
                    );
                }
                let Some(Ok(Message::Pong(_))) = socket.next().await else {
                    panic!("no pong");
                };
                // The held call and the ones queued behind it still complete.
                release.send(()).unwrap();
                for _ in 0..ws::MAX_IN_FLIGHT {
                    let Some(Ok(Message::Text(text))) = socket.next().await else {
                        panic!("no tool reply");
                    };
                    let reply: serde_json::Value = serde_json::from_str(text.as_str()).unwrap();
                    assert_eq!(reply["result"]["isError"], false);
                }
                socket.send(Message::Close(None)).await.ok();
                sleep(Duration::from_millis(200)).await;
                assert_eq!(seen.load(Ordering::SeqCst), 1, "Gone exactly once");
            },
        );
    }

    #[test]
    fn ws_close_cancels_calls_before_gone_parks() {
        let gone = Arc::new(AtomicUsize::new(0));
        let seen = gone.clone();
        with_pump_server(
            ws::HANDSHAKE_TIMEOUT,
            ws::MAX_CONNECTIONS,
            0,
            move |mut calls| async move {
                let mut outboxes = Vec::new();
                let mut first = true;
                let mut held = Vec::new();
                while let Some(call) = calls.next().await {
                    match call {
                        Call::Hello { decision, .. } => {
                            decision.send(Consent::AllowedOnce).ok();
                        }
                        Call::Ready(outbox) => outboxes.push(outbox),
                        Call::Tool { mut reply, .. } => {
                            // Serial pump: it moves on only once the client's call is canceled.
                            if std::mem::take(&mut first) {
                                reply.cancellation().await;
                            } else {
                                // Unanswered but alive: a dropped reply ends its connection.
                                held.push(reply);
                            }
                        }
                        Call::Gone => {
                            gone.fetch_add(1, Ordering::SeqCst);
                        }
                    }
                }
            },
            |port| async move {
                let mut a = connect(port, &[(AUTH, T)]).await.unwrap();
                initialize(&mut a).await;
                a.send(Message::text(INITIALIZED)).await.unwrap();
                // The others are allowed while the pump is still free: it answers `Hello` serially.
                let mut others = Vec::new();
                for _ in 0..3 {
                    let mut socket = connect(port, &[(AUTH, T)]).await.unwrap();
                    initialize(&mut socket).await;
                    socket.send(Message::text(INITIALIZED)).await.unwrap();
                    others.push(socket);
                }
                sleep(Duration::from_millis(100)).await;
                a.send(Message::text(CALL_EDITORS)).await.unwrap();
                sleep(Duration::from_millis(100)).await;
                // Others fill the shared queue behind the parked pump.
                for socket in &mut others {
                    for _ in 0..ws::MAX_IN_FLIGHT {
                        socket.send(Message::text(CALL_EDITORS)).await.unwrap();
                    }
                }
                sleep(Duration::from_millis(200)).await;
                // A's next call goes in over capacity, which parks A's sender.
                a.send(Message::text(CALL_EDITORS)).await.unwrap();
                sleep(Duration::from_millis(100)).await;
                a.send(Message::Close(None)).await.ok();
                for _ in 0..30 {
                    if seen.load(Ordering::SeqCst) == 1 {
                        return;
                    }
                    sleep(Duration::from_millis(50)).await;
                }
                panic!(
                    "Gone never reached the pump: {}",
                    seen.load(Ordering::SeqCst)
                );
            },
        );
    }

    #[test]
    fn ws_drops_connections_over_the_cap() {
        with_server_cfg(Duration::from_secs(30), 3, 0, |port| async move {
            let _stalled_1 = smol::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            let mut good = connect(port, &[(AUTH, T)]).await.unwrap();
            let _stalled_2 = smol::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            let mut fourth = smol::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            let mut byte = [0u8; 1];
            assert!(
                !matches!(fourth.read(&mut byte).await, Ok(n) if n > 0),
                "the connection over the cap was served"
            );
            initialize(&mut good).await;
        });
    }

    // ---- consent (06.5b) ----

    type Sock = async_tungstenite::WebSocketStream<smol::net::TcpStream>;

    #[derive(Clone, Debug, PartialEq)]
    enum Seen {
        Hello(String),
        Ready,
        Tool(String, String, String),
        Gone,
    }

    /// What the test pump does with a `Hello`.
    #[derive(Clone, Copy)]
    enum Policy {
        /// Answer at once, by client name.
        By(fn(&str) -> Consent),
        /// Keep the sender for the test body to answer.
        Hold,
        /// Drop the sender.
        Drop,
    }

    #[derive(Default)]
    struct Probe {
        seen: Mutex<Vec<Seen>>,
        held: Mutex<Vec<Option<oneshot::Sender<Consent>>>>,
        outboxes: Mutex<Vec<mpsc::Sender<Arc<str>>>>,
    }

    impl Probe {
        fn seen(&self) -> Vec<Seen> {
            self.seen.lock().unwrap().clone()
        }

        fn count(&self, wanted: &Seen) -> usize {
            self.seen().iter().filter(|seen| *seen == wanted).count()
        }

        fn tools(&self) -> usize {
            self.seen()
                .iter()
                .filter(|seen| matches!(seen, Seen::Tool(..)))
                .count()
        }

        /// Answers the `n`th held `Hello`, waiting for it to arrive (the 5 s deadline bounds that).
        async fn decide(&self, n: usize, consent: Consent) {
            loop {
                if let Some(Some(_)) = self.held.lock().unwrap().get(n) {
                    break;
                }
                sleep(Duration::from_millis(10)).await;
            }
            let tx = self.held.lock().unwrap()[n].take().unwrap();
            tx.send(consent).unwrap();
        }
    }

    async fn probe_pump(mut calls: mpsc::Receiver<Call>, probe: Arc<Probe>, policy: Policy) {
        while let Some(call) = calls.next().await {
            let seen = match call {
                Call::Hello { client, decision } => {
                    match policy {
                        Policy::By(by) => {
                            decision.send(by(&client)).ok();
                        }
                        Policy::Hold => probe.held.lock().unwrap().push(Some(decision)),
                        Policy::Drop => {}
                    }
                    Seen::Hello(client.to_string())
                }
                Call::Ready(mut outbox) => {
                    outbox
                        .try_send(rpc::notification("selection_changed", json!({})))
                        .ok();
                    probe.outboxes.lock().unwrap().push(outbox);
                    Seen::Ready
                }
                Call::Tool {
                    client,
                    name,
                    args,
                    reply,
                    ..
                } => {
                    reply.send(json!({"tabs": []})).ok();
                    Seen::Tool(client.to_string(), name, args.to_string())
                }
                Call::Gone => Seen::Gone,
            };
            probe.seen.lock().unwrap().push(seen);
        }
    }

    fn with_probe<F: Future<Output = ()>>(policy: Policy, body: impl FnOnce(u16, Arc<Probe>) -> F) {
        let probe = Arc::new(Probe::default());
        let pump = probe.clone();
        with_pump_server(
            ws::HANDSHAKE_TIMEOUT,
            ws::MAX_CONNECTIONS,
            0,
            move |calls| probe_pump(calls, pump, policy),
            move |port| body(port, probe),
        );
    }

    async fn send(socket: &mut Sock, text: String) {
        socket.send(Message::text(text)).await.unwrap();
    }

    async fn recv(socket: &mut Sock) -> serde_json::Value {
        let Some(Ok(Message::Text(text))) = socket.next().await else {
            panic!("no frame");
        };
        serde_json::from_str(text.as_str()).unwrap()
    }

    /// True when no frame arrives within `ms`.
    async fn quiet(socket: &mut Sock, ms: u64) -> bool {
        let frame = async {
            socket.next().await;
            false
        };
        let wait = async {
            sleep(Duration::from_millis(ms)).await;
            true
        };
        smol::future::or(frame, wait).await
    }

    fn hello(id: u64, name: &str) -> String {
        json!({"jsonrpc":"2.0","id":id,"method":"initialize",
            "params":{"clientInfo":{"name":name}}})
        .to_string()
    }

    fn call_tool(id: u64) -> String {
        json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
            "params":{"name":"getOpenEditors","arguments":{"n":id}}})
        .to_string()
    }

    fn denied(id: u64) -> serde_json::Value {
        json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"Denied by the user"}})
    }

    #[test]
    fn tools_call_before_initialize_is_held() {
        with_probe(Policy::Hold, |port, probe| async move {
            let mut socket = connect(port, &[(AUTH, T)]).await.unwrap();
            send(&mut socket, call_tool(1)).await;
            assert!(quiet(&mut socket, 200).await, "answered before consent");
            send(&mut socket, hello(2, "claude-code")).await;
            send(
                &mut socket,
                r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#.into(),
            )
            .await;
            assert_eq!(recv(&mut socket).await["id"], 2);
            assert_eq!(recv(&mut socket).await["id"], 3);
            assert!(quiet(&mut socket, 200).await, "held call answered early");
            probe.decide(0, Consent::Denied).await;
            assert_eq!(recv(&mut socket).await, denied(1));
            assert_eq!(probe.tools(), 0);
        });
    }

    #[test]
    fn open_file_held_until_consent() {
        with_probe(Policy::Hold, |port, probe| async move {
            let mut socket = connect(port, &[(AUTH, T)]).await.unwrap();
            send(&mut socket, hello(2, "claude-code")).await;
            assert_eq!(recv(&mut socket).await["id"], 2);
            let open_file = json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
                "params":{"name":"openFile","arguments":{"filePath":"/dir/a.php"}}});
            send(&mut socket, open_file.to_string()).await;
            assert!(quiet(&mut socket, 200).await, "answered before consent");
            assert_eq!(probe.tools(), 0);
            probe.decide(0, Consent::Denied).await;
            assert_eq!(recv(&mut socket).await, denied(1));
            assert_eq!(probe.tools(), 0);
        });
    }

    #[test]
    fn pending_client_calls_wait_and_allow() {
        with_probe(Policy::Hold, |port, probe| async move {
            let mut socket = connect(port, &[(AUTH, T)]).await.unwrap();
            send(&mut socket, hello(2, "claude-code")).await;
            assert_eq!(recv(&mut socket).await["id"], 2);
            send(&mut socket, call_tool(1)).await;
            assert!(quiet(&mut socket, 200).await);
            assert_eq!(probe.tools(), 0);
            probe.decide(0, Consent::AllowedOnce).await;
            let reply = recv(&mut socket).await;
            assert_eq!(
                reply,
                json!({"jsonrpc":"2.0","id":1,"result":{
                    "content":[{"type":"text","text":"{\"tabs\":[]}"}],"isError":false}})
            );
            assert_eq!(
                probe.seen(),
                vec![
                    Seen::Hello("claude-code".into()),
                    Seen::Tool(
                        "claude-code".into(),
                        "getOpenEditors".into(),
                        r#"{"n":1}"#.into()
                    ),
                ]
            );
        });
    }

    #[test]
    fn denied_client_gets_no_selection() {
        let by: fn(&str) -> Consent = |name| {
            if name == "a" {
                Consent::Denied
            } else {
                Consent::AllowedOnce
            }
        };
        with_probe(Policy::By(by), |port, probe| async move {
            let mut a = connect(port, &[(AUTH, T)]).await.unwrap();
            let mut b = connect(port, &[(AUTH, T)]).await.unwrap();
            for (socket, name) in [(&mut a, "a"), (&mut b, "b")] {
                send(socket, hello(1, name)).await;
                send(socket, INITIALIZED.into()).await;
            }
            assert_eq!(recv(&mut b).await["id"], 1);
            let note = recv(&mut b).await;
            assert_eq!(note["method"], "selection_changed");
            assert_eq!(recv(&mut a).await["id"], 1);
            assert!(quiet(&mut a, 300).await, "the denied client got a frame");
            assert_eq!(probe.count(&Seen::Ready), 1);
            send(&mut a, call_tool(7)).await;
            assert_eq!(recv(&mut a).await, denied(7));
            assert_eq!(probe.tools(), 0);
        });
    }

    #[test]
    fn ready_before_held_calls() {
        with_probe(Policy::Hold, |port, probe| async move {
            let mut socket = connect(port, &[(AUTH, T)]).await.unwrap();
            send(&mut socket, hello(1, "claude-code")).await;
            send(&mut socket, INITIALIZED.into()).await;
            assert_eq!(recv(&mut socket).await["id"], 1);
            for id in 2..5 {
                send(&mut socket, call_tool(id)).await;
            }
            assert!(quiet(&mut socket, 200).await, "held calls answered early");
            probe.decide(0, Consent::AllowedOnce).await;
            let mut ids = Vec::new();
            while ids.len() < 3 {
                let frame = recv(&mut socket).await;
                if frame["method"] != "selection_changed" {
                    ids.push(frame["id"].as_u64().unwrap());
                }
            }
            assert_eq!(ids, [2, 3, 4], "held calls keep their order");
            let tool = |n: u64| {
                Seen::Tool(
                    "claude-code".into(),
                    "getOpenEditors".into(),
                    format!(r#"{{"n":{n}}}"#),
                )
            };
            assert_eq!(
                probe.seen(),
                vec![
                    Seen::Hello("claude-code".into()),
                    Seen::Ready,
                    tool(2),
                    tool(3),
                    tool(4)
                ]
            );
        });
    }

    #[test]
    fn ready_waits_for_consent() {
        with_probe(Policy::Hold, |port, probe| async move {
            let mut socket = connect(port, &[(AUTH, T)]).await.unwrap();
            send(&mut socket, hello(1, "claude-code")).await;
            send(&mut socket, INITIALIZED.into()).await;
            assert_eq!(recv(&mut socket).await["id"], 1);
            sleep(Duration::from_millis(100)).await;
            assert_eq!(probe.count(&Seen::Ready), 0);
            sleep(Duration::from_millis(100)).await;
            probe.decide(0, Consent::AllowedOnce).await;
            assert_eq!(recv(&mut socket).await["method"], "selection_changed");
            assert_eq!(probe.count(&Seen::Ready), 1);
        });
    }

    #[test]
    fn held_calls_capped() {
        with_probe(Policy::Hold, |port, probe| async move {
            let mut socket = connect(port, &[(AUTH, T)]).await.unwrap();
            send(&mut socket, hello(100, "claude-code")).await;
            assert_eq!(recv(&mut socket).await["id"], 100);
            for id in 1..=17 {
                send(&mut socket, call_tool(id)).await;
            }
            assert_eq!(
                recv(&mut socket).await,
                json!({"jsonrpc":"2.0","id":17,
                    "error":{"code":-32000,"message":"Too many calls waiting for approval"}})
            );
            assert_eq!(probe.tools(), 0);
            probe.decide(0, Consent::AllowedOnce).await;
            let mut ids = Vec::new();
            for _ in 0..16 {
                ids.push(recv(&mut socket).await["id"].as_u64().unwrap());
            }
            ids.sort_unstable();
            assert_eq!(ids, (1..=16).collect::<Vec<_>>());
            let order: Vec<String> = probe
                .seen()
                .into_iter()
                .filter_map(|seen| match seen {
                    Seen::Tool(_, _, args) => Some(args),
                    _ => None,
                })
                .collect();
            let expected: Vec<String> = (1..=16).map(|n| format!(r#"{{"n":{n}}}"#)).collect();
            assert_eq!(order, expected, "dispatched in arrival order");
        });
    }

    #[test]
    fn canceled_decision_denies() {
        with_probe(Policy::Drop, |port, _| async move {
            let mut socket = connect(port, &[(AUTH, T)]).await.unwrap();
            send(&mut socket, hello(2, "claude-code")).await;
            send(&mut socket, call_tool(1)).await;
            let mut frames = [recv(&mut socket).await, recv(&mut socket).await];
            frames.sort_by_key(|frame| frame["id"].as_u64());
            assert_eq!(frames[0], denied(1));
            assert_eq!(frames[1]["id"], 2);
        });
    }

    #[test]
    fn second_initialize_keeps_first_name() {
        with_probe(
            Policy::By(|_| Consent::AllowedOnce),
            |port, probe| async move {
                let mut socket = connect(port, &[(AUTH, T)]).await.unwrap();
                send(&mut socket, hello(1, "a")).await;
                send(&mut socket, hello(2, "b")).await;
                assert_eq!(recv(&mut socket).await["id"], 1);
                assert_eq!(recv(&mut socket).await["id"], 2);
                send(&mut socket, call_tool(3)).await;
                assert_eq!(recv(&mut socket).await["id"], 3);
                assert_eq!(
                    probe.seen(),
                    vec![
                        Seen::Hello("a".into()),
                        Seen::Tool("a".into(), "getOpenEditors".into(), r#"{"n":3}"#.into()),
                    ]
                );
            },
        );
    }

    #[test]
    fn gone_after_hello() {
        with_probe(Policy::Hold, |port, probe| async move {
            let mut socket = connect(port, &[(AUTH, T)]).await.unwrap();
            send(&mut socket, hello(1, "claude-code")).await;
            assert_eq!(recv(&mut socket).await["id"], 1);
            drop(socket);
            for _ in 0..40 {
                if probe.count(&Seen::Gone) == 1 {
                    assert_eq!(
                        probe.seen(),
                        vec![Seen::Hello("claude-code".into()), Seen::Gone]
                    );
                    return;
                }
                sleep(Duration::from_millis(50)).await;
            }
            panic!("Gone never reached the pump: {:?}", probe.seen());
        });
    }
}

mod lifecycle {
    use crate::{
        server::{CallsTap, LockDirOverride, ServeEndsImmediately},
        ws::Call,
    };
    use futures::channel::{
        mpsc::{self, TryRecvError},
        oneshot,
    };
    use gpui::{BorrowAppContext as _, TestAppContext, VisualContext as _};
    use project::Project;
    use settings::SettingsStore;
    use std::{
        net::{Ipv4Addr, TcpStream},
        path::{Path, PathBuf},
        sync::Arc,
    };
    use workspace::{AppState, MultiWorkspace, Workspace};

    struct Env {
        app_state: Arc<AppState>,
        ide_dir: PathBuf,
        _root: tempfile::TempDir,
    }

    async fn env(cx: &mut TestAppContext) -> Env {
        let root = tempfile::tempdir().unwrap();
        let ide_dir = root.path().join("ide");
        let app_state = cx.update(|cx| {
            let app_state = AppState::test(cx);
            theme_settings::init(theme::LoadThemes::JustBase, cx);
            workspace::init(app_state.clone(), cx);
            crate::init(cx);
            cx.set_global(LockDirOverride(ide_dir.clone()));
            app_state
        });
        let fs = app_state.fs.as_fake();
        fs.insert_tree("/dir", serde_json::json!({ "a.txt": "" }))
            .await;
        fs.insert_tree("/dir2", serde_json::json!({ "b.txt": "" }))
            .await;
        Env {
            app_state,
            ide_dir,
            _root: root,
        }
    }

    fn configure(cx: &mut TestAppContext, enabled: bool, lockfile: Option<bool>) {
        cx.update(|cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    let server = content
                        .zenith
                        .get_or_insert_default()
                        .ide_server
                        .get_or_insert_default();
                    server.enabled = Some(enabled);
                    server.claude_code_lockfile = lockfile;
                });
            });
        });
    }

    fn locks(dir: &Path) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut found: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "lock"))
            .collect();
        found.sort();
        found
    }

    fn lock_json(path: &Path) -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    fn port_of(path: &Path) -> u16 {
        path.file_stem().unwrap().to_str().unwrap().parse().unwrap()
    }

    async fn open(
        env: &Env,
        paths: &[&str],
        cx: &mut TestAppContext,
    ) -> gpui::Entity<MultiWorkspace> {
        let paths: Vec<&Path> = paths.iter().map(|path| Path::new(*path)).collect();
        let project = Project::test(env.app_state.fs.clone(), paths, cx).await;
        let (multi, _) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        multi
    }

    #[gpui::test]
    async fn lifecycle_follows_setting(cx: &mut TestAppContext) {
        let env = env(cx).await;
        // A real connection wakes the accept task from the reactor thread.
        cx.executor().allow_parking();
        configure(cx, false, None);
        let _window = open(&env, &["/dir"], cx).await;
        cx.run_until_parked();
        assert!(locks(&env.ide_dir).is_empty(), "off when disabled");

        configure(cx, true, None);
        cx.run_until_parked();
        let found = locks(&env.ide_dir);
        assert_eq!(found.len(), 1, "{found:?}");
        let port = port_of(&found[0]);
        assert!(port >= 1024);
        let json = lock_json(&found[0]);
        assert_eq!(json["workspaceFolders"], serde_json::json!(["/dir"]));
        assert_eq!(json["pid"], std::process::id());
        assert_eq!(json["ideName"], "Zenith");
        TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("listening");

        configure(cx, false, None);
        cx.run_until_parked();
        assert!(locks(&env.ide_dir).is_empty());
        assert!(
            TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err(),
            "listener closed"
        );
    }

    #[gpui::test]
    async fn lifecycle_lockfile_setting_off(cx: &mut TestAppContext) {
        let env = env(cx).await;
        let _window = open(&env, &["/dir"], cx).await;
        configure(cx, true, Some(false));
        cx.run_until_parked();
        assert!(locks(&env.ide_dir).is_empty());
    }

    #[gpui::test]
    async fn lifecycle_two_windows(cx: &mut TestAppContext) {
        let env = env(cx).await;
        let _one = open(&env, &["/dir"], cx).await;
        let _two = open(&env, &["/dir2"], cx).await;
        configure(cx, true, None);
        cx.run_until_parked();
        let found = locks(&env.ide_dir);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_ne!(port_of(&found[0]), port_of(&found[1]));
        let mut folders: Vec<_> = found
            .iter()
            .map(|path| lock_json(path)["workspaceFolders"].to_string())
            .collect();
        folders.sort();
        assert_eq!(folders, [r#"["/dir"]"#, r#"["/dir2"]"#]);
    }

    #[gpui::test]
    async fn lifecycle_remote_project_has_no_server(cx: &mut TestAppContext) {
        let env = env(cx).await;
        let project = Project::test(env.app_state.fs.clone(), [Path::new("/dir")], cx).await;
        project.update(cx, |project, _| project.mark_as_collab_for_testing());
        let (_multi, _) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        configure(cx, true, None);
        cx.run_until_parked();
        assert!(locks(&env.ide_dir).is_empty());
    }

    #[gpui::test]
    async fn lifecycle_release_removes_lockfile(cx: &mut TestAppContext) {
        let env = env(cx).await;
        let project = Project::test(env.app_state.fs.clone(), [Path::new("/dir")], cx).await;
        let mut window = cx.add_empty_window().clone();
        let workspace =
            window.new_window_entity(|window, cx| Workspace::test_new(project, window, cx));
        configure(cx, true, None);
        cx.run_until_parked();
        assert_eq!(locks(&env.ide_dir).len(), 1);
        drop(workspace);
        window.update(|window, _| window.remove_window());
        cx.run_until_parked();
        assert!(locks(&env.ide_dir).is_empty());
    }

    #[gpui::test]
    async fn closed_while_pending(cx: &mut TestAppContext) {
        let env = env(cx).await;
        cx.update(|cx| cx.set_global(CallsTap(Vec::new())));
        let project = Project::test(env.app_state.fs.clone(), [Path::new("/dir")], cx).await;
        let mut window = cx.add_empty_window().clone();
        let workspace =
            window.new_window_entity(|window, cx| Workspace::test_new(project, window, cx));
        configure(cx, true, None);
        cx.run_until_parked();
        let mut calls = cx.update(|cx| cx.global::<CallsTap>().0[0].clone());
        let (decision, mut rx) = oneshot::channel();
        calls
            .try_send(Call::Hello {
                client: "x".into(),
                decision,
            })
            .unwrap();
        cx.run_until_parked();
        assert_eq!(rx.try_recv(), Ok(None), "waiting for the user");
        assert_eq!(locks(&env.ide_dir).len(), 1);
        drop(workspace);
        window.update(|window, _| window.remove_window());
        cx.run_until_parked();
        assert_eq!(rx.try_recv(), Err(oneshot::Canceled));
        assert!(locks(&env.ide_dir).is_empty());
    }

    #[gpui::test]
    async fn lifecycle_app_quit_removes_lockfile(cx: &mut TestAppContext) {
        let env = env(cx).await;
        let _window = open(&env, &["/dir"], cx).await;
        configure(cx, true, None);
        cx.run_until_parked();
        assert_eq!(locks(&env.ide_dir).len(), 1);
        cx.update(|cx| cx.shutdown());
        assert!(locks(&env.ide_dir).is_empty());
    }

    #[gpui::test]
    async fn lifecycle_lock_follows_worktrees(cx: &mut TestAppContext) {
        let env = env(cx).await;
        let multi = open(&env, &["/dir"], cx).await;
        configure(cx, true, None);
        cx.run_until_parked();
        let before = locks(&env.ide_dir);
        assert_eq!(before.len(), 1);
        let project = multi.read_with(cx, |multi, cx| multi.workspace().read(cx).project().clone());
        project
            .update(cx, |project, cx| {
                project.find_or_create_worktree("/dir2", true, cx)
            })
            .await
            .unwrap();
        cx.run_until_parked();
        assert_eq!(locks(&env.ide_dir), before);
        assert_eq!(
            lock_json(&before[0])["workspaceFolders"],
            serde_json::json!(["/dir", "/dir2"])
        );
    }

    #[gpui::test]
    async fn stale_zenith_lock_swept(cx: &mut TestAppContext) {
        let env = env(cx).await;
        configure(cx, false, None);
        let _window = open(&env, &["/dir"], cx).await;
        std::fs::create_dir_all(&env.ide_dir).unwrap();
        let lock = |name: &str, ide: &str| {
            std::fs::write(
                env.ide_dir.join(name),
                format!(r#"{{"ideName":"{ide}","pid":2147483647,"authToken":"t"}}"#),
            )
            .unwrap();
        };
        lock("1.lock", "Zenith");
        lock("2.lock", "Visual Studio Code");
        configure(cx, true, None);
        cx.run_until_parked();
        let names: Vec<String> = locks(&env.ide_dir)
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert!(!names.contains(&"1.lock".to_string()), "{names:?}");
        assert!(names.contains(&"2.lock".to_string()), "{names:?}");
        assert_eq!(names.len(), 2, "ours plus 2.lock: {names:?}");
    }

    #[gpui::test]
    async fn workspace_folders(cx: &mut TestAppContext) {
        let env = env(cx).await;
        cx.update(|cx| cx.set_global(CallsTap(Vec::new())));
        let _window = open(&env, &["/dir"], cx).await;
        configure(cx, true, None);
        cx.run_until_parked();
        let mut calls = cx.update(|cx| cx.global::<CallsTap>().0[0].clone());
        let (reply, mut rx) = oneshot::channel();
        calls
            .try_send(Call::Tool {
                client: "client".into(),
                conn: 0,
                generation: 0,
                name: "getWorkspaceFolders".into(),
                args: serde_json::json!({}),
                reply,
            })
            .unwrap();
        cx.run_until_parked();
        assert_eq!(
            rx.try_recv().unwrap().unwrap(),
            serde_json::json!({
                "success": true,
                "folders": [{"name": "dir", "uri": "file:///dir", "path": "/dir"}],
                "rootPath": "/dir",
            })
        );
    }

    #[gpui::test]
    async fn disable_closes_outboxes(cx: &mut TestAppContext) {
        let env = env(cx).await;
        cx.update(|cx| cx.set_global(CallsTap(Vec::new())));
        let _window = open(&env, &["/dir"], cx).await;
        configure(cx, true, None);
        cx.run_until_parked();
        let mut calls = cx.update(|cx| cx.global::<CallsTap>().0[0].clone());
        let (tx, mut outbox) = mpsc::channel(crate::ws::OUTBOX);
        calls.try_send(Call::Ready(tx)).unwrap();
        cx.run_until_parked();
        assert_eq!(
            outbox.try_recv(),
            Err(TryRecvError::Empty),
            "open while enabled"
        );
        configure(cx, false, None);
        cx.run_until_parked();
        assert_eq!(
            outbox.try_recv(),
            Err(TryRecvError::Closed),
            "closed when disabled"
        );
    }

    #[gpui::test]
    async fn serve_end_removes_lock_before_port_frees(cx: &mut TestAppContext) {
        let env = env(cx).await;
        cx.update(|cx| cx.set_global(ServeEndsImmediately));
        let _window = open(&env, &["/dir"], cx).await;
        configure(cx, true, None);
        let found = locks(&env.ide_dir);
        assert_eq!(found.len(), 1, "{found:?}");
        let port = port_of(&found[0]);
        let mut freed = false;
        // One task at a time: the port must not be bindable while the lock still exists.
        while cx.executor().tick() {
            if std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok() {
                freed = true;
                assert!(
                    locks(&env.ide_dir).is_empty(),
                    "port freed before lock removed"
                );
                break;
            }
        }
        cx.run_until_parked();
        assert!(locks(&env.ide_dir).is_empty());
        assert!(freed || std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok());
    }

    #[gpui::test]
    async fn lifecycle_serve_end_removes_lockfile(cx: &mut TestAppContext) {
        let env = env(cx).await;
        cx.update(|cx| cx.set_global(ServeEndsImmediately));
        let _window = open(&env, &["/dir"], cx).await;
        configure(cx, true, None);
        cx.run_until_parked();
        assert!(locks(&env.ide_dir).is_empty());
    }
}
