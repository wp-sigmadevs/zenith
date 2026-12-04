//! Settings sync through an encrypted GitHub gist (plan UI-56).
//!
//! 56.1 is the pure core: the passphrase key, the AEAD envelope and its parser. 56.2 decides
//! what may leave the machine (strip, secret scan, path rules) and which pulled values need a
//! confirm prompt. Nothing here touches the network, the disk or the UI.

mod classify;
mod envelope;
mod files;
mod jsonc;
mod secret_name;
mod strip;
mod value_scan;

pub use classify::*;
pub use envelope::*;
pub use files::*;
pub use secret_name::is_secret_name;
pub use strip::*;
pub use value_scan::*;
