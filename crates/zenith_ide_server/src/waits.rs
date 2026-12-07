//! Tool calls that wait for the user (plan 06.7a). The pump keeps the wait futures in a
//! `FuturesUnordered` and serves other calls meanwhile. There is no deadline while the user
//! decides; a wait ends when its client leaves, the approvals are forgotten, the server is turned
//! off or the workspace closes, and nothing is applied after any of those.

use crate::{
    server::{CallOutcome, IdeServer, call_entry, outcome_of},
    tools::{Answer, failure},
};
use futures::{FutureExt as _, channel::oneshot, future::LocalBoxFuture, select_biased};
use gpui::{AsyncApp, WeakEntity};
use serde_json::Value;
use std::{
    future::poll_fn,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

/// Waits (user questions) open at once across the server; one more is refused.
pub(crate) const MAX_WAITS: usize = 16;

/// Waits one connection may have open, so a single client cannot take every slot.
pub(crate) const MAX_WAITS_PER_CONN: usize = 4;

/// Why [`IdeServer::begin_wait`] gave no wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    /// `MAX_WAITS` are open.
    TooMany,
    /// The client was revoked since it sent the call.
    Revoked,
    /// The server is off.
    Stopped,
}

/// The last step of a wait: runs on the foreground, with no await before it, once the pump has
/// checked that the client is still there and still approved.
pub(crate) type Apply = Box<dyn FnOnce(&mut AsyncApp) -> Answer>;

/// A tool call that has shown its question and now waits for the user.
pub(crate) struct Wait {
    /// From `IdeServer::begin_wait`; resolves (as cancelled) when the server drops the wait.
    pub slot: oneshot::Receiver<()>,
    /// Project-relative path for the call log.
    pub arg: Option<String>,
    /// The open diff to end when this wait ends, however it ends.
    pub diff: Option<u64>,
    /// Does every await; yields the final step.
    pub done: LocalBoxFuture<'static, Apply>,
}

/// What running a tool gave: an answer now, or a wait.
pub(crate) enum Outcome {
    Done(Answer),
    Wait(Wait),
}

/// What the pump knows about the call behind a wait.
pub(crate) struct Held {
    pub client: Arc<str>,
    pub name: String,
    pub generation: u64,
    pub revoked: Arc<AtomicU64>,
    pub started: Instant,
    pub reply: oneshot::Sender<Value>,
}

/// Runs one wait to its end and answers the client, or applies nothing.
pub(crate) async fn run(wait: Wait, held: Held, server: WeakEntity<IdeServer>, mut cx: AsyncApp) {
    let Wait {
        mut slot,
        arg,
        diff,
        done,
    } = wait;
    let Held {
        client,
        name,
        generation,
        revoked,
        started,
        mut reply,
    } = held;
    // `done` first: when it is ready together with a cancellation, the re-check below decides.
    let applied = {
        let gone = poll_fn(|task| reply.poll_canceled(task));
        select_biased! {
            apply = done.fuse() => Some(apply),
            _ = (&mut slot).fuse() => None,
            () = gone.fuse() => None,
        }
    };
    // No await from here on: the checks and the apply happen in one foreground turn.
    let ended = match applied {
        _ if reply.is_canceled() => Err("cancelled"),
        _ if slot.try_recv().is_err() => Err("cancelled"),
        _ if revoked.load(Ordering::SeqCst) != generation => Err("revoked"),
        None => Err("cancelled"),
        Some(apply) => Ok(apply(&mut cx)),
    };
    if let Some(id) = diff {
        server
            .update(&mut cx, |server, cx| server.end_diff(id, cx))
            .ok();
    }
    let (payload, outcome) = match ended {
        Ok((payload, _)) => {
            let outcome = outcome_of(&payload, started);
            (Some(payload), outcome)
        }
        Err(reason) => (None, CallOutcome::Error(reason.into())),
    };
    let entry = call_entry(&client, name, arg.as_deref(), outcome);
    server
        .update(&mut cx, |server, cx| server.record(entry, cx))
        .ok();
    match payload {
        Some(payload) => {
            // The connection may be gone; nothing to tell it then.
            reply.send(payload).ok();
        }
        None if !reply.is_canceled() => {
            reply.send(failure("Denied by the user")).ok();
        }
        None => {}
    }
}

/// Test tool `zenithTestWait`: starts a wait that ends when a test sends on its sender.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct TestWaits {
    pub release: Vec<oneshot::Sender<()>>,
    /// Gates of the started `TEST_GATED` calls.
    pub gates: Vec<oneshot::Sender<()>>,
    /// Waits whose final step ran.
    pub applied: std::rc::Rc<std::cell::Cell<usize>>,
    /// Wait futures alive now.
    pub live: std::rc::Rc<std::cell::Cell<usize>>,
}

#[cfg(test)]
impl gpui::Global for TestWaits {}

#[cfg(test)]
struct LiveGuard(std::rc::Rc<std::cell::Cell<usize>>);

#[cfg(test)]
impl Drop for LiveGuard {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

#[cfg(test)]
pub(crate) const TEST_WAIT: &str = "zenithTestWait";

/// Like [`TEST_WAIT`], but first waits for a test to open its gate, and then begins the wait under
/// the server's current generation (not the call's): the wait's own re-check is then the only
/// thing that stops a call that was revoked while it waited at the gate.
#[cfg(test)]
pub(crate) const TEST_GATED: &str = "zenithTestGated";

#[cfg(test)]
pub(crate) async fn test_wait(
    server: WeakEntity<IdeServer>,
    mut generation: u64,
    gated: bool,
    cx: &mut AsyncApp,
) -> Outcome {
    if gated {
        let (gate, open) = oneshot::channel::<()>();
        cx.update(|cx| cx.global_mut::<TestWaits>().gates.push(gate));
        if open.await.is_err() {
            std::future::pending::<()>().await;
        }
        generation = server
            .update(cx, |server, _| server.generation())
            .unwrap_or_default();
    }
    let begun = server.update(cx, |server, _| server.begin_wait(generation));
    let slot = match begun {
        Ok(Ok(slot)) => slot,
        Ok(Err(Refused::Revoked)) => return Outcome::Done((failure("Denied by the user"), None)),
        _ => return Outcome::Done((failure("too many diffs open"), None)),
    };
    let (tx, rx) = oneshot::channel::<()>();
    let (applied, live) = cx.update(|cx| {
        let waits = cx.global_mut::<TestWaits>();
        waits.release.push(tx);
        (waits.applied.clone(), waits.live.clone())
    });
    live.set(live.get() + 1);
    let guard = LiveGuard(live);
    Outcome::Wait(Wait {
        slot,
        arg: None,
        diff: None,
        done: Box::pin(async move {
            let _guard = guard;
            if rx.await.is_err() {
                std::future::pending::<()>().await;
            }
            Box::new(move |_: &mut AsyncApp| {
                applied.set(applied.get() + 1);
                (serde_json::json!({"success": true}), None)
            }) as Apply
        }),
    })
}
