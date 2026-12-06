//! What a client may do, decided per connection. Pure data; the state machine lives in `ws.rs`
//! and the answers in `server.rs`.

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

/// What an answer is remembered under: the project's roots plus the client's name. The 06.5c
/// store of "always" answers uses it too.
pub fn key(roots: &[String], name: &str) -> String {
    format!("{}\0{name}", roots.join("\0"))
}
