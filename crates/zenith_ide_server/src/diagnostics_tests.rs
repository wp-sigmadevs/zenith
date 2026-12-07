//! getDiagnostics (06.6a). Diagnostics are published before any buffer opens, as a language server
//! does; the tool must find them without opening a tab.

use crate::{
    selection_tests::{Fixture, call_args, setup},
    server::{CallOutcome, ServerTap},
    tools::with_deadline,
};
use gpui::{TestAppContext, VisualTestContext};
use language::{DiagnosticSourceKind, LanguageServerId};
use serde_json::{Value, json};
use std::{future, time::Duration};

type Range4 = (u32, u32, u32, u32);

fn diag(severity: lsp::DiagnosticSeverity, message: &str, range: Range4) -> lsp::Diagnostic {
    lsp::Diagnostic {
        range: lsp::Range::new(
            lsp::Position::new(range.0, range.1),
            lsp::Position::new(range.2, range.3),
        ),
        severity: Some(severity),
        source: Some("fake".into()),
        message: lsp::DiagnosticMessage::from(message),
        ..lsp::Diagnostic::default()
    }
}

fn error(message: &str, range: Range4) -> lsp::Diagnostic {
    diag(lsp::DiagnosticSeverity::ERROR, message, range)
}

fn publish(f: &Fixture, cx: &mut VisualTestContext, path: &str, diagnostics: Vec<lsp::Diagnostic>) {
    let params = lsp::PublishDiagnosticsParams {
        uri: lsp::Uri::from_file_path(path).unwrap(),
        version: None,
        diagnostics,
    };
    f.project
        .update(cx, |project, cx| {
            project.lsp_store().update(cx, |store, cx| {
                store.update_diagnostics(
                    LanguageServerId(0),
                    params,
                    None,
                    DiagnosticSourceKind::Pushed,
                    &[],
                    cx,
                )
            })
        })
        .unwrap();
    cx.run_until_parked();
}

fn tabs(f: &Fixture, cx: &mut VisualTestContext) -> usize {
    f.workspace
        .read_with(cx, |workspace, cx| workspace.items(cx).count())
}

fn uri_call(f: &mut Fixture, cx: &mut VisualTestContext, uri: &str) -> Value {
    call_args(f, cx, "getDiagnostics", json!({ "uri": uri }))
}

fn refused(message: &str) -> Value {
    json!({"success": false, "message": message})
}

fn point(line: u32, character: u32) -> Value {
    json!({"line": line, "character": character})
}

#[gpui::test]
async fn diagnostics_for_uri(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    publish(&f, cx, "/dir/a.php", vec![error("m", (0, 0, 0, 5))]);
    let before = tabs(&f, cx);
    let reply = uri_call(&mut f, cx, "file:///dir/a.php");
    assert_eq!(
        reply,
        json!([{"uri": "file:///dir/a.php", "diagnostics": [{
            "message": "m",
            "severity": "Error",
            "range": {"start": point(0, 0), "end": point(0, 5)},
            "source": "fake",
        }]}])
    );
    assert_eq!(tabs(&f, cx), before);
}

#[gpui::test]
async fn diagnostics_severity_names(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    publish(
        &f,
        cx,
        "/dir/a.php",
        vec![
            diag(lsp::DiagnosticSeverity::ERROR, "e", (0, 0, 0, 1)),
            diag(lsp::DiagnosticSeverity::WARNING, "w", (0, 1, 0, 2)),
            diag(lsp::DiagnosticSeverity::INFORMATION, "i", (0, 2, 0, 3)),
            diag(lsp::DiagnosticSeverity::HINT, "h", (0, 3, 0, 4)),
        ],
    );
    let reply = uri_call(&mut f, cx, "file:///dir/a.php");
    let names: Vec<&str> = reply[0]["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["severity"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Error", "Warning", "Information", "Hint"]);
}

#[gpui::test]
async fn diagnostics_utf16_range(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    // `a😀b`: the emoji is two UTF-16 units, so `b` is at 3..4.
    publish(&f, cx, "/dir/u.php", vec![error("m", (0, 3, 0, 4))]);
    let reply = uri_call(&mut f, cx, "file:///dir/u.php");
    assert_eq!(
        reply[0]["diagnostics"][0]["range"],
        json!({"start": point(0, 3), "end": point(0, 4)})
    );
}

#[gpui::test]
async fn diagnostics_private_uri(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    for uri in ["file:///dir/.env", "file:///dir/config.txt"] {
        assert_eq!(
            uri_call(&mut f, cx, uri),
            refused("path is private"),
            "{uri}"
        );
    }
}

#[gpui::test]
async fn diagnostics_excluded_path_is_private(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    f.project
        .read_with(cx, |project, _| project.fs().clone())
        .as_fake()
        .insert_tree("/dir/.git", json!({ "config": "x\n" }))
        .await;
    publish(&f, cx, "/dir/a.php", vec![error("a", (0, 0, 0, 1))]);
    publish(
        &f,
        cx,
        "/dir/.git/config",
        vec![error("gitsecret", (0, 0, 0, 1))],
    );
    assert_eq!(
        uri_call(&mut f, cx, "file:///dir/.git/config"),
        refused("path is private")
    );
    let reply = call_args(&mut f, cx, "getDiagnostics", json!({}));
    assert_eq!(reply.as_array().unwrap().len(), 1);
    assert!(!reply.to_string().contains("gitsecret"));
}

#[gpui::test]
async fn diagnostics_parent_dir_uri(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    for uri in [
        "file:///dir/../etc/passwd",
        "file:///dir/%2e%2e/etc/hosts",
        "file:///dir/%2E%2E/etc/hosts",
        "file:///dir%2F..%2Fetc/hosts",
    ] {
        assert_eq!(
            uri_call(&mut f, cx, uri),
            refused("path must not contain .."),
            "{uri}"
        );
    }
}

#[gpui::test]
async fn diagnostics_outside_uri(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    for uri in [
        "file:///etc/hosts",
        "file:///dir/notes.md",
        "http://x/dir/a.php",
        "file://evil/dir/a.php",
        "file://localhost/dir/a.php",
        "untitled:Untitled-1",
        "/dir/a.php",
        "file:///dir/%FF.php",
        "file:///dir/%252e%252e/etc/hosts",
    ] {
        assert_eq!(
            uri_call(&mut f, cx, uri),
            refused("path is outside the project"),
            "{uri}"
        );
    }
}

#[gpui::test]
async fn diagnostics_percent_encoded_ok(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let fs = f.project.read_with(cx, |project, _| project.fs().clone());
    fs.as_fake()
        .insert_file("/dir/my file.php", b"x\n".to_vec())
        .await;
    cx.run_until_parked();
    publish(&f, cx, "/dir/my file.php", vec![error("m", (0, 0, 0, 1))]);
    let reply = uri_call(&mut f, cx, "file:///dir/my%20file.php");
    let entries = reply.as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["uri"], "file:///dir/my%20file.php");
    assert_eq!(entries[0]["diagnostics"].as_array().unwrap().len(), 1);
}

#[gpui::test]
async fn diagnostics_all_files(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    publish(&f, cx, "/dir/a.php", vec![error("a", (0, 0, 0, 1))]);
    publish(&f, cx, "/dir/.env", vec![error("secret", (0, 0, 0, 1))]);
    // Innocent link names whose targets are private (.env) or outside the project (/etc/hosts).
    publish(
        &f,
        cx,
        "/dir/config.txt",
        vec![error("cfgsecret", (0, 0, 0, 1))],
    );
    publish(
        &f,
        cx,
        "/dir/notes.md",
        vec![error("hostsecret", (0, 0, 0, 1))],
    );
    publish(
        &f,
        cx,
        "/dir/b.php",
        vec![diag(lsp::DiagnosticSeverity::WARNING, "b", (0, 0, 0, 1))],
    );
    let before = tabs(&f, cx);
    let reply = call_args(&mut f, cx, "getDiagnostics", json!({}));
    let uris: Vec<&str> = reply
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["uri"].as_str().unwrap())
        .collect();
    assert_eq!(uris, ["file:///dir/a.php", "file:///dir/b.php"]);
    let text = reply.to_string();
    for hidden in ["secret", "cfgsecret", "hostsecret"] {
        assert!(!text.contains(hidden), "{hidden} leaked");
    }
    assert_eq!(tabs(&f, cx), before);
}

#[gpui::test]
async fn diagnostics_none(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    assert_eq!(
        call_args(&mut f, cx, "getDiagnostics", json!({})),
        json!([])
    );
    assert_eq!(
        uri_call(&mut f, cx, "file:///dir/a.php"),
        json!([{"uri": "file:///dir/a.php", "diagnostics": []}])
    );
}

#[gpui::test]
async fn diagnostics_capped(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let long = "x".repeat(3000);
    let long_source = lsp::Diagnostic {
        source: Some("s".repeat(3000)),
        ..error(&long, (0, 0, 0, 1))
    };
    let mut all = vec![long_source];
    all.extend((1..600).map(|i| error("m", (1, i % 11, 1, i % 11 + 1))));
    publish(&f, cx, "/dir/a.php", all);
    let reply = uri_call(&mut f, cx, "file:///dir/a.php");
    let found = reply[0]["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 500);
    assert_eq!(found[0]["message"].as_str().unwrap().chars().count(), 1000);
    assert_eq!(found[0]["source"].as_str().unwrap().chars().count(), 1000);
    assert_eq!(found[1]["source"], "fake");
}

#[gpui::test]
async fn diagnostics_primary_only(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let uri = lsp::Uri::from_file_path("/dir/a.php").unwrap();
    let mut with_related = error("main", (0, 0, 0, 5));
    with_related.related_information = Some(vec![lsp::DiagnosticRelatedInformation {
        location: lsp::Location {
            uri,
            range: lsp::Range::new(lsp::Position::new(1, 0), lsp::Position::new(1, 6)),
        },
        message: "see here".into(),
    }]);
    publish(&f, cx, "/dir/a.php", vec![with_related]);
    let reply = uri_call(&mut f, cx, "file:///dir/a.php");
    let found = reply[0]["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["message"], "main");
}

#[gpui::test]
async fn diagnostics_invalid_args(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    for args in [json!({"uri": 5}), json!({"uri": null}), json!([1])] {
        let reply = call_args(&mut f, cx, "getDiagnostics", args.clone());
        // `null` is "no uri"; anything else that is not a string is refused.
        if args == json!({"uri": null}) {
            assert_eq!(reply, json!([]));
        } else {
            assert_eq!(reply, refused("invalid arguments"), "{args}");
        }
    }
}

#[gpui::test]
async fn diagnostics_log_arg(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let server = cx
        .update(|_, cx| cx.global::<ServerTap>().0[0].clone())
        .upgrade()
        .unwrap();
    uri_call(&mut f, cx, "file:///dir/a.php");
    call_args(&mut f, cx, "getDiagnostics", json!({}));
    uri_call(&mut f, cx, "file:///dir/../etc/zzSECRETzz");
    uri_call(&mut f, cx, "file:///dir/.env");
    let log: Vec<_> = server.read_with(cx, |server, _| server.log().iter().cloned().collect());
    let args: Vec<Option<String>> = log
        .iter()
        .map(|entry| entry.arg.as_ref().map(|arg| arg.to_string()))
        .collect();
    // Newest first.
    assert_eq!(args, [None, None, None, Some("a.php".into())]);
    assert_eq!(
        log[1].outcome,
        CallOutcome::Error("path must not contain ..".into())
    );
    for entry in &log {
        assert!(!format!("{entry:?}").contains("zzSECRETzz"));
    }
}

#[gpui::test]
async fn with_deadline_times_out(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (tx, mut rx) = futures::channel::oneshot::channel();
    cx.background_executor
        .spawn({
            let executor = executor.clone();
            async move {
                tx.send(with_deadline(&executor, future::pending()).await)
                    .ok();
            }
        })
        .detach();
    cx.run_until_parked();
    executor.advance_clock(Duration::from_millis(9_999));
    cx.run_until_parked();
    assert_eq!(rx.try_recv(), Ok(None), "still waiting before 10 s");
    executor.advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    assert_eq!(rx.try_recv(), Ok(Some((refused("timed out"), None))));
}
