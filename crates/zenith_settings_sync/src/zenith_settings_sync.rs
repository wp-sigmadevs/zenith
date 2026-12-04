//! Settings sync through an encrypted GitHub gist (plan UI-56).
//!
//! 56.1 is the pure core: the passphrase key, the AEAD envelope and its parser. Nothing here
//! touches the network, the disk or the UI.

mod envelope;

pub use envelope::*;
