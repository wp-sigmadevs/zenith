//! Changing the passphrase from this Mac (plan UI-56, rekey). The gist is opened with the old key
//! and its same plaintext is sealed again under a key derived from the new passphrase with a fresh
//! salt, so every other Mac must enter the new passphrase once.
//!
//! Order: derive the new key, fetch, re-seal, PATCH once, replace the Keychain key, save the
//! state. The PATCH comes first, so a failure before it leaves the old key and the old gist
//! working. A failure after it leaves a gist the old key no longer opens, and
//! `RekeyEnd::KeyNotSaved` reports it; so does an unclear outcome (network error or 5xx on the
//! PATCH or the GET just before it, and the confirming GET failed or did not show the new copy),
//! because the PATCH may have landed. The new passphrase MAY be the one in effect.
//! Nothing here retries `RemoteChanged` or reads the old passphrase from the user. No
//! logging: nothing in this module may see a secret.
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

use gpui::{AppContext as _, AsyncApp};
use zeroize::Zeroizing;

use crate::{
    KEY_LEN, MIN_ITERATIONS, SALT_LEN, SyncState,
    engine::Generations,
    envelope::{Envelope, SyncError, derive_key, open, random_salt, seal},
    github::{GithubClient, GithubError},
    keychain::replace_sync_key,
    run::{RunError, is_unclear, update_or_confirm},
    runtime::{Deps, keychain_status},
    setup::StepStop,
    status::{Failure, Status},
};

#[cfg(test)]
mod tests;

/// How a rekey ended.
pub(crate) enum RekeyEnd {
    /// Gist, Keychain and state all carry the new key: the state to keep in memory and the key to
    /// swap in. The status is set only when `state.json` could not be saved, which is harmless: a
    /// remote above `generation_seen` is not a rollback.
    Done(SyncState, Zeroizing<[u8; KEY_LEN]>, Option<Status>),
    /// The gist changed (or is older than this Mac has seen): nothing was written.
    Refused,
    /// The gist may hold the new key's copy, but the new key is not saved: either the Keychain
    /// write failed or timed out (it deletes first, so a failed write leaves NO key there, not
    /// the old one; a timed-out write may still land later), or the PATCH outcome is unclear
    /// (then the Keychain still holds the old key and was not touched). The status is that of the
    /// failure. The caller drops the in-memory key and leaves the Keychain alone: the next run
    /// opens the gist with whichever key is there, or asks for the passphrase.
    KeyNotSaved(Status),
    /// The step failed before anything was written (an unclear outcome is `KeyNotSaved`), or the
    /// PATCH was refused for good.
    Stopped(StepStop),
}

/// Why a copy could not be re-sealed.
pub(crate) enum Reseal {
    /// The copy is older than the highest generation this Mac saw.
    Older,
    Open(SyncError),
    Seal(SyncError),
}

/// A fresh salt and the key `pass` derives from it. It runs the 600 000-round KDF, so it belongs
/// on a background thread. `None` only if the system random source fails.
fn new_key(pass: &str) -> Option<([u8; SALT_LEN], Zeroizing<[u8; KEY_LEN]>)> {
    let salt = random_salt().ok()?;
    let key = derive_key(pass, &salt, MIN_ITERATIONS).ok()?;
    Some((salt, key))
}

/// `remote` opened with `old_key` and sealed again, byte for byte the same plaintext, under
/// `new_key` with `salt`, at generation `max(seen, remote) + 1`. The sync id stays.
pub(crate) fn reseal(
    old_key: &[u8; KEY_LEN],
    remote: &Envelope,
    seen: u64,
    salt: &[u8; SALT_LEN],
    new_key: &[u8; KEY_LEN],
) -> Result<Envelope, Reseal> {
    let plain = Zeroizing::new(open(old_key, remote).map_err(Reseal::Open)?);
    if remote.generation < seen {
        return Err(Reseal::Older);
    }
    let mut header = remote.header().map_err(Reseal::Open)?;
    header.salt = *salt;
    header.iterations = MIN_ITERATIONS;
    header.generation = Generations {
        seen,
        remote: remote.generation,
        accept_rollback: false,
    }
    .next();
    seal(new_key, &header, &plain).map_err(Reseal::Seal)
}

/// `rekey_run` without the salt hand-over (what the end-to-end tests of this module use).
#[cfg(test)]
pub(crate) async fn rekey_steps(
    deps: &Deps,
    client: &GithubClient,
    state: &SyncState,
    old_key: &Zeroizing<[u8; KEY_LEN]>,
    passphrase: Zeroizing<String>,
    writing: &AtomicBool,
    cx: &mut AsyncApp,
) -> RekeyEnd {
    let salt = Mutex::new(None);
    rekey_run(deps, client, state, old_key, passphrase, writing, &salt, cx).await
}

/// Runs a rekey. `writing` is set right before the PATCH, the first write: from then on a cancel
/// lets this run to its end. The passphrase is moved into the background task and zeroed there.
/// `new_salt` gets the new copy's salt (public, it sits in the envelope header) before the PATCH,
/// so an unclear end can later be compared with what the gist holds.
pub(crate) async fn rekey_run(
    deps: &Deps,
    client: &GithubClient,
    state: &SyncState,
    old_key: &Zeroizing<[u8; KEY_LEN]>,
    passphrase: Zeroizing<String>,
    writing: &AtomicBool,
    new_salt: &Mutex<Option<[u8; SALT_LEN]>>,
    cx: &mut AsyncApp,
) -> RekeyEnd {
    let clock = deps.clock.as_ref();
    let stopped = |error: RunError| RekeyEnd::Stopped(StepStop::Status(error.status(clock)));
    let github = |error: GithubError| match error {
        GithubError::Unauthorized => RekeyEnd::Stopped(StepStop::Rejected),
        error => stopped(RunError::Github(error)),
    };
    let (Some(gist_id), Some(sync_id)) = (state.gist_id.as_deref(), state.sync_id.as_deref())
    else {
        return stopped(RunError::NotLinked);
    };
    let derived = cx
        .background_spawn(async move { new_key(&passphrase) })
        .await;
    let Some((salt, new_key)) = derived else {
        return RekeyEnd::Stopped(StepStop::Status(Status::Failed(Failure::Unexpected)));
    };
    let gist = match client.fetch_gist(gist_id, sync_id).await {
        Ok(gist) => gist,
        Err(error) => return github(error),
    };
    let remote = gist.envelope().clone();
    if let Ok(mut slot) = new_salt.lock() {
        *slot = Some(salt);
    }
    let (old, new, seen) = (old_key.clone(), new_key.clone(), state.generation_seen);
    let next = cx
        .background_spawn(async move { reseal(&old, &remote, seen, &salt, &new) })
        .await;
    let next = match next {
        Ok(next) => next,
        Err(Reseal::Older) => return RekeyEnd::Refused,
        Err(Reseal::Open(error)) => return stopped(RunError::Open(error)),
        Err(Reseal::Seal(error)) => return stopped(RunError::Seal(error)),
    };
    writing.store(true, Ordering::SeqCst);
    match update_or_confirm(client, gist, &next, gist_id, sync_id).await {
        Ok(()) => {}
        Err(GithubError::RemoteChanged) => return RekeyEnd::Refused,
        // The PATCH may have landed: the old key may no longer open the gist.
        Err(error) if is_unclear(&error) => {
            return RekeyEnd::KeyNotSaved(RunError::Github(error).status(clock));
        }
        Err(error) => return github(error),
    }
    if let Err(error) = cx
        .update(|cx| replace_sync_key(&deps.keychain, sync_id, &new_key, cx))
        .await
    {
        return RekeyEnd::KeyNotSaved(keychain_status(error));
    }
    let mut saved = state.clone();
    saved.generation_seen = next.generation;
    let fs = deps.state_fs.clone();
    let dir = deps.state_dir.clone();
    let (saved, result) = cx
        .background_spawn(async move {
            let result = saved.save(fs.as_ref(), &dir);
            (saved, result)
        })
        .await;
    let failed = result
        .is_err()
        .then_some(Status::Failed(Failure::StateWrite));
    RekeyEnd::Done(saved, new_key, failed)
}
