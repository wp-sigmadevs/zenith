//! What a client may do, decided per connection: the state machine lives in `ws.rs` and the
//! answers in `server.rs`. This file holds the data and the store of "always" answers.

use db::kvp::KeyValueStore;
use gpui::{App, AppContext as _, Task};
use util::ResultExt as _;

/// How far the user has trusted one client. Every connection starts `Pending`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consent {
    Pending,
    AllowedOnce,
    AllowedAlways,
    Denied,
}

impl Consent {
    pub fn allows(self) -> bool {
        matches!(self, Self::AllowedOnce | Self::AllowedAlways)
    }
}

/// Tool calls one connection may hold while it waits for an answer.
pub const MAX_HELD: usize = 16;

/// Namespace of the "always" answers in the key-value store.
pub const NAMESPACE: &str = "zenith_ide_server_consent";
const ALLOW: &str = "allow";

/// Clients that may wait for an answer at once; further ones are refused without asking.
pub const MAX_PENDING: usize = 8;

/// What an answer is remembered under: the project's roots plus the client's name.
pub fn key(roots: &[String], name: &str) -> String {
    format!("{}\0{name}", roots.join("\0"))
}

/// Whether the user said "always allow" for `key` in an earlier run. A read error counts as no.
pub fn stored_allow(key: &str, cx: &App) -> bool {
    KeyValueStore::global(cx)
        .scoped(NAMESPACE)
        .read(key)
        .log_err()
        .flatten()
        .as_deref()
        == Some(ALLOW)
}

pub fn store_allow(key: String, cx: &App) {
    let store = KeyValueStore::global(cx);
    db::write_and_log(cx, move || async move {
        store.scoped(NAMESPACE).write(key, ALLOW.into()).await
    });
}

/// Removes every stored "always" answer; the task ends once the removal has committed, with
/// whether it did. Dropping it may cancel the removal.
pub fn forget_stored(cx: &App) -> Task<bool> {
    let store = KeyValueStore::global(cx);
    cx.background_spawn(async move {
        store
            .scoped(NAMESPACE)
            .delete_all()
            .await
            .log_err()
            .is_some()
    })
}
