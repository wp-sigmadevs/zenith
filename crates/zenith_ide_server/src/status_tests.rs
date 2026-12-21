//! Status item and call log (06.4).

use crate::{
    consent::Consent,
    selection_tests::{Fixture, call, call_as, connect, open, select_all, setup},
    server::{
        CallLogEntry, CallOutcome, CallsTap, IdeServer, LOG_CAP, LockDirOverride, ServerTap,
        bounded,
    },
    status::{
        IdeStatus, StatusKind, Tone, status_description, status_hint, status_text, status_tooltip,
        tone_color,
    },
    ws::Call,
};
use futures::channel::oneshot;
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
        Some(("Agents: ready".into(), Tone::Muted))
    );
    assert_eq!(
        status_text(&StatusKind::Pending("Claude Code".into())),
        Some(("Agents: approve Claude Code".into(), Tone::Warning))
    );
    assert_eq!(
        status_text(&StatusKind::Connected(1)),
        Some(("Agents: 1 connected".into(), Tone::Muted))
    );
    assert_eq!(
        status_text(&StatusKind::Connected(3)),
        Some(("Agents: 3 connected".into(), Tone::Muted))
    );
    assert_eq!(
        status_text(&StatusKind::HttpError("port 52814 in use".into())),
        Some(("Agents: MCP off".into(), Tone::Warning))
    );
    assert_eq!(
        status_text(&StatusKind::Error("port in use".into())),
        Some(("Agents: server error".into(), Tone::Error))
    );
}

#[test]
fn status_tooltip_cases() {
    assert_eq!(status_tooltip(&StatusKind::Off), None);
    assert_eq!(
        status_tooltip(&StatusKind::Listening { port: 52814 }),
        Some(
            "IDE server on 127.0.0.1:52814. Run `claude` in the terminal and type /ide to connect."
                .into()
        )
    );
    assert_eq!(
        status_tooltip(&StatusKind::Pending("Claude Code".into())),
        Some("Claude Code wants to connect to the IDE server. Click to review the request.".into())
    );
    assert_eq!(
        status_tooltip(&StatusKind::HttpError("port 52814 in use".into())),
        Some(
            "MCP over HTTP could not start: port 52814 in use. Agents that connect another way still work."
                .into()
        )
    );
    assert_eq!(
        status_tooltip(&StatusKind::Connected(1)),
        Some("1 agent is connected to the IDE server.".into())
    );
    assert_eq!(
        status_tooltip(&StatusKind::Connected(3)),
        Some("3 agents are connected to the IDE server.".into())
    );
    assert_eq!(
        status_tooltip(&StatusKind::Error("could not start".into())),
        Some("The IDE server failed: could not start. Agents cannot connect.".into())
    );
}

/// The visible label never carries a port, and no label says "Zed".
#[test]
fn labels_carry_no_ports_or_ids() {
    for kind in [
        StatusKind::Listening { port: 52814 },
        StatusKind::HttpError("port 52814 in use".into()),
        StatusKind::Connected(2),
        StatusKind::Error("port 52814 in use".into()),
    ] {
        let (text, _) = status_text(&kind).unwrap();
        assert!(text.starts_with("Agents: "), "{text}");
        assert!(!text.contains("52814"), "{text}");
        assert!(!text.contains("Zed"), "{text}");
    }
}

#[test]
fn status_hint_joins_tooltip_and_description() {
    let error = StatusKind::Error("could not start".into());
    assert_eq!(
        status_hint(&error, 2, Some(52814)),
        Some(
            "The IDE server failed: could not start. Agents cannot connect. MCP over HTTP is listening on port 52814, 2 connected"
                .into()
        )
    );
    assert_eq!(
        status_hint(&StatusKind::Connected(2), 2, None),
        Some("2 agents are connected to the IDE server.".into())
    );
    assert_eq!(status_hint(&StatusKind::Off, 0, None), None);
}

#[test]
fn status_description_cases() {
    let warning = StatusKind::HttpError("port 1 in use".into());
    assert_eq!(status_description(&warning, 0, None), None);
    assert_eq!(
        status_description(&warning, 2, None),
        Some("2 connected".into())
    );
    // An error of the lock file's listener hides that HTTP runs.
    let error = StatusKind::Error("could not start".into());
    assert_eq!(status_description(&error, 0, None), None);
    assert_eq!(
        status_description(&error, 0, Some(52814)),
        Some("MCP over HTTP is listening on port 52814".into())
    );
    assert_eq!(
        status_description(&error, 2, Some(52814)),
        Some("MCP over HTTP is listening on port 52814, 2 connected".into())
    );
    // The other texts already say what is going on.
    for kind in [
        StatusKind::Off,
        StatusKind::Connected(2),
        StatusKind::Listening { port: 1 },
    ] {
        assert_eq!(status_description(&kind, 2, Some(1)), None, "{kind:?}");
    }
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
            StatusKind::Pending("Claude Code".into()),
            StatusKind::Connected(2),
            StatusKind::HttpError("port 1 in use".into()),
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
    assert_eq!(kind(&server, cx), StatusKind::Connected(1));
    assert_eq!(
        item.read_with(cx, |item, _| item.kind.clone()),
        StatusKind::Connected(1)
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

fn hello(f: &mut Fixture, cx: &mut VisualTestContext, name: &str) -> oneshot::Receiver<Consent> {
    let (decision, rx) = oneshot::channel();
    f.calls
        .try_send(Call::Hello {
            client: name.into(),
            decision,
        })
        .unwrap();
    cx.run_until_parked();
    rx
}

fn decide_front(server: &Entity<IdeServer>, consent: Consent, cx: &mut VisualTestContext) {
    server.update(cx, |server, cx| {
        let id = server.pending_front_id().expect("a client is waiting");
        server.decide(id, consent, cx);
    });
    cx.run_until_parked();
}

fn pending_len(server: &Entity<IdeServer>, cx: &mut VisualTestContext) -> usize {
    server.read_with(cx, |server, _| server.pending_len())
}

/// Points `f` at the call queue of the newest start, as a restart makes a new one.
fn newest_calls(f: &mut Fixture, cx: &mut VisualTestContext) {
    f.calls = cx.update(|_, cx| cx.global::<CallsTap>().0.last().unwrap().clone());
}

#[gpui::test]
async fn status_pending_row(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let server = server(cx);
    let listening = kind(&server, cx);
    let mut rx = hello(&mut f, cx, "Claude Code");
    assert_eq!(kind(&server, cx), StatusKind::Pending("Claude Code".into()));
    assert_eq!(
        status_text(&kind(&server, cx)),
        Some(("Agents: approve Claude Code".into(), Tone::Warning))
    );
    assert_eq!(rx.try_recv(), Ok(None), "no answer before the user decides");
    decide_front(&server, Consent::AllowedOnce, cx);
    assert_eq!(rx.try_recv(), Ok(Some(Consent::AllowedOnce)));
    assert_eq!(kind(&server, cx), listening);
}

#[gpui::test]
async fn once_remembered_for_the_session(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let server = server(cx);
    let mut first = hello(&mut f, cx, "x");
    decide_front(&server, Consent::AllowedOnce, cx);
    assert_eq!(first.try_recv(), Ok(Some(Consent::AllowedOnce)));
    let mut second = hello(&mut f, cx, "x");
    assert_eq!(second.try_recv(), Ok(Some(Consent::AllowedOnce)));
    assert_eq!(pending_len(&server, cx), 0);
}

#[gpui::test]
async fn deny_remembered_until_restart(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let server = server(cx);
    let mut first = hello(&mut f, cx, "x");
    decide_front(&server, Consent::Denied, cx);
    assert_eq!(first.try_recv(), Ok(Some(Consent::Denied)));
    let mut second = hello(&mut f, cx, "x");
    assert_eq!(second.try_recv(), Ok(Some(Consent::Denied)));
    assert_eq!(pending_len(&server, cx), 0);
    enable(cx, false);
    enable(cx, true);
    newest_calls(&mut f, cx);
    let mut third = hello(&mut f, cx, "x");
    assert_eq!(third.try_recv(), Ok(None), "asked again after off and on");
    assert_eq!(pending_len(&server, cx), 1);
}

#[gpui::test]
async fn same_key_resolved_together(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let server = server(cx);
    let mut first = hello(&mut f, cx, "x");
    let mut second = hello(&mut f, cx, "x");
    assert_eq!(pending_len(&server, cx), 2);
    decide_front(&server, Consent::AllowedOnce, cx);
    assert_eq!(first.try_recv(), Ok(Some(Consent::AllowedOnce)));
    assert_eq!(second.try_recv(), Ok(Some(Consent::AllowedOnce)));
    assert_eq!(pending_len(&server, cx), 0);
}

#[gpui::test]
async fn different_names_are_asked_separately(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let server = server(cx);
    let mut x = hello(&mut f, cx, "x");
    let mut y = hello(&mut f, cx, "y");
    decide_front(&server, Consent::AllowedOnce, cx);
    assert_eq!(x.try_recv(), Ok(Some(Consent::AllowedOnce)));
    assert_eq!(y.try_recv(), Ok(None));
    assert_eq!(kind(&server, cx), StatusKind::Pending("y".into()));
}

#[gpui::test]
async fn stale_decision_is_ignored(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let server = server(cx);
    let mut rx = hello(&mut f, cx, "x");
    server.update(cx, |server, cx| {
        server.decide(9999, Consent::AllowedAlways, cx)
    });
    assert_eq!(rx.try_recv(), Ok(None));
    assert_eq!(pending_len(&server, cx), 1);
}

#[gpui::test]
async fn stale_decision_id_does_not_approve_a_new_client(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let server = server(cx);
    let _old = hello(&mut f, cx, "x");
    let stale = server.read_with(cx, |server, _| server.pending_front_id().unwrap());
    enable(cx, false);
    enable(cx, true);
    newest_calls(&mut f, cx);
    let mut new = hello(&mut f, cx, "y");
    assert_eq!(kind(&server, cx), StatusKind::Pending("y".into()));
    server.update(cx, |server, cx| {
        server.decide(stale, Consent::AllowedOnce, cx)
    });
    cx.run_until_parked();
    assert_eq!(kind(&server, cx), StatusKind::Pending("y".into()));
    assert_eq!(new.try_recv(), Ok(None), "the stale id must not answer y");
}

#[gpui::test]
async fn gone_prunes_pending(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let server = server(cx);
    let listening = kind(&server, cx);
    let rx = hello(&mut f, cx, "x");
    assert_eq!(pending_len(&server, cx), 1);
    drop(rx);
    f.calls.try_send(Call::Gone).unwrap();
    cx.run_until_parked();
    assert_eq!(pending_len(&server, cx), 0);
    assert_eq!(kind(&server, cx), listening);
}

#[gpui::test]
async fn log_names_the_client(cx: &mut TestAppContext) {
    let (mut f, cx) = setup(cx).await;
    let server = server(cx);
    call_as(&mut f, cx, "claude-code", "getOpenEditors");
    let client = server.read_with(cx, |server, _| server.log()[0].client.clone());
    assert_eq!(&*client, "claude-code");
}

#[gpui::test]
fn pending_status_item_is_keyboard_operable(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let store = SettingsStore::test(cx);
        cx.set_global(store);
        theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
    });
    let asked = std::rc::Rc::new(std::cell::Cell::new(0));
    let counter = asked.clone();
    cx.update(|cx| {
        cx.on_action(move |_: &crate::ApproveConnection, _| counter.set(counter.get() + 1));
    });
    let (_view, cx) =
        cx.add_window_view(|_, _| IdeStatus::with_kind(StatusKind::Pending("Claude Code".into())));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|window, cx| window.focus_next(cx));
    cx.update(|window, cx| assert!(window.focused(cx).is_some(), "the item is a tab stop"));
    // The key listeners are registered while painting the focused element.
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|window, cx| {
        use gpui::{InputEvent as _, KeyDownEvent, KeyUpEvent, Keystroke};
        let keystroke = Keystroke::parse("enter").unwrap();
        let down = KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        };
        window.dispatch_event(down.to_platform_input(), cx);
        window.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
    });
    assert_eq!(
        asked.get(),
        1,
        "Enter on the focused item asks the question"
    );
}

/// No accessibility tree is built in a test, so the wiring is checked in the source, as
/// `zenith_title_bar` does.
#[test]
fn the_item_gives_the_description_to_assistive_technology() {
    let source = include_str!("status.rs");
    assert!(source.contains("status_hint(&self.kind, self.connected, self.http_port)"));
    assert!(source.contains("status_description(kind, connected, http_port)"));
    // The details (port, reason) live in the tooltip, not in the visible label.
    assert!(source.contains("this.tooltip(ZTooltip::text(tip))"));
    assert!(source.contains("this.aria_description(hint)"));
}
