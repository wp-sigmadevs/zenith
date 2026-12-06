//! Status item and call log (06.4).

use crate::{
    selection_tests::{call, connect, open, select_all, setup},
    server::{
        CallLogEntry, CallOutcome, CallsTap, IdeServer, LOG_CAP, LockDirOverride, ServerTap,
        bounded,
    },
    status::{IdeStatus, StatusKind, Tone, status_text, tone_color},
    ws::Call,
};
use gpui::{
    AppContext as _, BorrowAppContext as _, Entity, TestAppContext, VisualTestContext, WeakEntity,
};
use serde_json::json;
use settings::SettingsStore;
use std::time::{Duration, SystemTime};
use theme::{ActiveTheme as _, ThemeRegistry};

#[test]
fn status_text_cases() {
    assert_eq!(status_text(&StatusKind::Off), None);
    assert_eq!(
        status_text(&StatusKind::Listening { port: 52814 }),
        Some(("IDE :52814 listening".into(), Tone::Muted))
    );
    assert_eq!(
        status_text(&StatusKind::Pending),
        Some(("IDE: approve Claude Code".into(), Tone::Warning))
    );
    assert_eq!(
        status_text(&StatusKind::Connected),
        Some(("IDE: Claude Code".into(), Tone::Muted))
    );
    assert_eq!(
        status_text(&StatusKind::Error("port in use".into())),
        Some(("IDE server error".into(), Tone::Error))
    );
}

fn activate(cx: &mut gpui::App, name: &str) {
    let theme = ThemeRegistry::global(cx).get(name).expect("theme bundled");
    theme::GlobalTheme::update_theme(cx, theme);
}

#[gpui::test]
fn status_item_renders_light_and_dark(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let store = SettingsStore::test(cx);
        cx.set_global(store);
        theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
    });
    let (view, cx) = cx.add_window_view(|_, _| IdeStatus::with_kind(StatusKind::Off));
    for name in ["One Light", "Zenith Dark"] {
        cx.update(|_, cx| activate(cx, name));
        for kind in [
            StatusKind::Off,
            StatusKind::Listening { port: 52814 },
            StatusKind::Pending,
            StatusKind::Connected,
            StatusKind::Error("x".into()),
        ] {
            let shown = kind != StatusKind::Off;
            view.update(cx, |view, cx| {
                view.kind = kind.clone();
                cx.notify();
            });
            cx.update(|window, cx| window.draw(cx).clear(cx));
            assert_eq!(
                cx.debug_bounds("zenith-ide-status").is_some(),
                shown,
                "{name} {kind:?}"
            );
        }
        cx.update(|_, cx| {
            assert_eq!(
                tone_color(Tone::Warning, cx),
                cx.theme().status().warning,
                "{name}"
            );
            assert_eq!(
                tone_color(Tone::Error, cx),
                cx.theme().status().error,
                "{name}"
            );
            assert_eq!(
                tone_color(Tone::Muted, cx),
                cx.theme().colors().text_muted,
                "{name}"
            );
            assert_ne!(
                tone_color(Tone::Warning, cx),
                tone_color(Tone::Error, cx),
                "{name}"
            );
        });
    }
}

fn server(cx: &mut VisualTestContext) -> Entity<IdeServer> {
    let weak: WeakEntity<IdeServer> = cx.update(|_, cx| cx.global::<ServerTap>().0[0].clone());
    weak.upgrade().expect("server is alive")
}

fn kind(server: &Entity<IdeServer>, cx: &mut VisualTestContext) -> StatusKind {
    server.read_with(cx, |server, _| server.status_kind())
}

fn enable(cx: &mut VisualTestContext, enabled: bool) {
    cx.update(|_, cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content
                    .zenith
                    .get_or_insert_default()
                    .ide_server
                    .get_or_insert_default()
                    .enabled = Some(enabled);
            });
        });
    });
    cx.run_until_parked();
}

fn port(kind: StatusKind) -> u16 {
    match kind {
        StatusKind::Listening { port } => port,
        other => panic!("not listening: {other:?}"),
    }
}

#[gpui::test]
async fn status_kind_follows_setting_and_clients(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let server = server(cx);
    enable(cx, false);
    assert_eq!(kind(&server, cx), StatusKind::Off);
    enable(cx, true);
    let listening = kind(&server, cx);
    assert!(port(listening.clone()) >= 1024);
    // The status bar's own item follows the same server.
    let item = cx.update(|_, cx| cx.new(|cx| IdeStatus::new(&server, cx)));
    assert_eq!(item.read_with(cx, |item, _| item.kind.clone()), listening);

    // `setup` handed out the sender of the first start; the restart made a new one.
    let mut calls = cx.update(|_, cx| cx.global::<CallsTap>().0.last().unwrap().clone());
    f.calls = calls.clone();
    let outbox = connect(&mut f, cx);
    assert_eq!(kind(&server, cx), StatusKind::Connected);
    assert_eq!(
        item.read_with(cx, |item, _| item.kind.clone()),
        StatusKind::Connected
    );

    drop(outbox);
    // A closed outbox no longer counts, even before the server has been told.
    assert_eq!(kind(&server, cx), listening);
    calls.try_send(Call::Gone).unwrap();
    cx.run_until_parked();
    assert_eq!(server.read_with(cx, |server, _| server.client_count()), 0);
    assert_eq!(kind(&server, cx), listening);
    assert_eq!(item.read_with(cx, |item, _| item.kind.clone()), listening);

    enable(cx, false);
    assert_eq!(kind(&server, cx), StatusKind::Off);
    assert_eq!(
        item.read_with(cx, |item, _| item.kind.clone()),
        StatusKind::Off
    );
}

#[gpui::test]
async fn disabling_clears_a_start_error(cx: &mut TestAppContext) {
    let (_f, cx) = setup(cx).await;
    let server = server(cx);
    enable(cx, false);
    // A lock dir that is a regular file makes the start fail.
    let not_a_dir = tempfile::NamedTempFile::new().unwrap();
    cx.update(|_, cx| cx.set_global(LockDirOverride(not_a_dir.path().to_path_buf())));
    enable(cx, true);
    assert!(matches!(kind(&server, cx), StatusKind::Error(_)));
    enable(cx, false);
    assert_eq!(kind(&server, cx), StatusKind::Off);
}

fn entry(tool: String) -> CallLogEntry {
    CallLogEntry {
        at: SystemTime::UNIX_EPOCH,
        client: "client".into(),
        tool: tool.into(),
        arg: None,
        outcome: CallOutcome::Ok(Duration::ZERO),
    }
}

#[gpui::test]
async fn log_is_capped_at_200(cx: &mut TestAppContext) {
    let (_f, cx) = setup(cx).await;
    let server = server(cx);
    for n in 0..205 {
        server.update(cx, |server, cx| server.record(entry(n.to_string()), cx));
    }
    let tools: Vec<String> = server.read_with(cx, |server, _| {
        server.log().iter().map(|e| e.tool.to_string()).collect()
    });
    assert_eq!(LOG_CAP, 200);
    assert_eq!(tools.len(), 200);
    assert_eq!(tools.first().map(String::as_str), Some("204"));
    assert_eq!(tools.last().map(String::as_str), Some("5"));
}

#[gpui::test]
async fn log_never_holds_token_or_text(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let a = open(&f, "a.php", cx).await;
    a.update_in(cx, |editor, window, cx| {
        editor.set_text("SECRET", window, cx)
    });
    select_all(&a, cx);
    let server = server(cx);
    let token = server.read_with(cx, |server, _| server.token().unwrap().to_string());

    let ok = call(&mut f, cx, "getCurrentSelection");
    assert_eq!(ok["success"], json!(true));
    assert_eq!(ok["text"], json!("SECRET"), "the tool did return the text");
    // An error outcome is logged too, from a file the guard refuses.
    let env = open(&f, ".env", cx).await;
    select_all(&env, cx);
    let refused = call(&mut f, cx, "getCurrentSelection");
    assert_eq!(refused["success"], json!(false));

    let log: Vec<CallLogEntry> =
        server.read_with(cx, |server, _| server.log().iter().cloned().collect());
    assert_eq!(log.len(), 2);
    assert_eq!(&*log[0].tool, "getCurrentSelection");
    assert_eq!(log[0].outcome, CallOutcome::Error("path is private".into()));
    assert!(matches!(log[1].outcome, CallOutcome::Ok(_)));
    assert!(
        log.iter()
            .all(|e| e.arg.is_none() && &*e.client == "client")
    );
    for entry in &log {
        let text = format!("{entry:?}");
        for secret in ["SECRET", token.as_str(), "t0k"] {
            assert!(!text.contains(secret), "{secret} leaked into {text}");
        }
    }
}

#[test]
fn log_text_is_bounded_and_clean() {
    let text = bounded(&format!("a\u{7}\n{}", "b".repeat(100)));
    assert_eq!(text.len(), 64);
    assert!(text.starts_with("ab") && !text.chars().any(char::is_control));
}
