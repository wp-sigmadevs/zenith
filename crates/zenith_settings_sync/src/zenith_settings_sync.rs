//! Settings sync through an encrypted GitHub gist (plan UI-56).
//!
//! 56.1 is the pure core: the passphrase key, the AEAD envelope and its parser. 56.2 decides
//! what may leave the machine (strip, secret scan, path rules) and which pulled values need a
//! confirm prompt. 56.4 adds `github`, the only module that touches the network; the rest touches
//! neither the network, the disk nor the UI.

mod backup;
mod classify;
pub mod device_flow;
mod engine;
mod envelope;
mod files;
pub mod gist;
pub mod github;
mod jsonc;
pub mod keychain;
mod merge;
mod payload;
mod private_fs;
mod runtime;
mod secret_name;
mod state;
mod status;
mod strip;
mod sync_settings;
#[cfg(test)]
mod test_support;
mod validators;
mod value_scan;

pub use backup::*;
pub use classify::*;
pub use engine::*;
pub use envelope::*;
pub use files::*;
pub use merge::Side;
pub use payload::*;
pub use private_fs::*;
pub use runtime::*;
pub use secret_name::is_secret_name;
pub use state::*;
pub use status::*;
pub use strip::*;
pub use sync_settings::*;
pub use validators::*;
pub use value_scan::*;
