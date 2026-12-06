//! Session token and constant-time comparison.

use rand::{Rng as _, SeedableRng as _, rngs::StdRng};

/// 32 lowercase hex chars (128 bits) from a CSPRNG seeded by the OS.
pub fn new_token() -> String {
    hex::encode(StdRng::from_os_rng().random::<[u8; 16]>())
}

/// Constant-time equality for secrets of any length (the length itself is not secret).
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}
