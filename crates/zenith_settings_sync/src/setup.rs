//! Setting up sync (plan UI-56 56.5f): what the setup shows and the sign-in steps.
//!
//! [`Setup`] is what 56.6 draws; it never holds the device code, the token, a passphrase or a key.
//! The session sets it (`SettingsSync::setup`) and the UI listens with `cx.notify`. The status does
//! not change while a step runs. Sign-in (56.5f-1) asks GitHub for a code, shows its user code,
//! polls until the user answers, saves the token (delete, then write) and ends at the link check
//! that a load also uses. It never lists gists: 56.6 calls `finish_setup` (56.5f-2) when the
//! status says `FinishSetup`; that lists the user's gists and opens `Create`, `Join` or `Choose`.
//! `create` seals an empty payload at generation 1 under a key derived from the new passphrase,
//! makes the gist, saves the key (delete, then add-only) and writes the state file last. The
//! passphrase is only ever a `Zeroizing` moved into the background task that derives the key.
//! `join` (56.5f-3) fetches the gist, derives the key and saves it only after it opened the
//! envelope; `unlink` deletes the key and `state.json` and leaves the token and the gist alone.
//! No logging here: nothing in this module may see a secret.
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use chrono::{DateTime, Utc};
use gpui::{AppContext as _, AsyncApp, WeakEntity};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::{
    Envelope, Header, KEY_LEN, MIN_ITERATIONS, Payload, STATE_FILE, StateError, SyncError,
    SyncState, derive_key,
    device_flow::{poll_for_token, request_code},
    gist::GistSummary,
    github::{GithubClient, GithubError, Transport},
    keychain::{delete_sync_key, replace_github_token, replace_sync_key},
    open, random_salt,
    runtime::{
        Deps, Session, SettingsSync, github_status, keychain_status, link_and_key, read_state,
    },
    seal,
    status::{Failure, NeedsYou, Status},
    written_at,
};

#[cfg(test)]
mod tests;

/// Which step of setup is open, and what it needs from the user.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Setup {
    #[default]
    None,
    /// The code to type at GitHub. `expires_at` is on the executor's clock.
    Code {
        user_code: String,
        expires_at: Instant,
    },
    Create {
        login: String,
        error: Option<SetupError>,
    },
    Choose {
        login: String,
        gists: Vec<GistSummary>,
    },
    Join {
        login: String,
        gist_id: String,
        error: Option<SetupError>,
    },
    SignInFailed(SignInFailure),
    /// Change the passphrase (56.6e-6a): the new one is typed twice.
    Rekey {
        login: String,
        error: Option<SetupError>,
    },
    /// The passphrase was changed.
    Rekeyed,
}

/// Why a passphrase was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupError {
    TooShort,
    WrongPassphrase,
    /// A rekey found the synced copy changed (or older than this Mac has seen): nothing was written.
    Changed,
}

impl SetupError {
    /// The fixed text 56.6 shows under the field.
    pub fn text(self) -> &'static str {
        match self {
            Self::TooShort => "Use at least 12 characters",
            Self::WrongPassphrase => "Wrong passphrase",
            Self::Changed => {
                "The synced copy changed. Close this, choose Sync now, then try again."
            }
        }
    }
}

/// How a sign-in ended without a token; the status stays as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInFailure {
    Denied,
    Expired,
}

/// How the sign-in task ended.
pub(crate) enum SignInEnd {
    /// The token is saved; the session holds what the link check found.
    Linked(Session, Status),
    Failed(SignInFailure),
    /// Anything else: this status is shown and no session is kept. The token is stored only if the
    /// failure came after the save (the state file could not be read, or a Keychain step failed
    /// later); a failure before the save stores nothing.
    Stopped(Status),
}

/// The device flow, then the token, then the link check. A `GithubError` other than a denied or
/// expired code is a status (an `Unauthorized` answer to a token we were just given is
/// `Unexpected`: nothing was saved yet).
pub(crate) async fn sign_in_steps(
    deps: &Deps,
    transport: Arc<Transport>,
    this: &WeakEntity<SettingsSync>,
    cx: &mut AsyncApp,
) -> SignInEnd {
    let stopped =
        |error: &GithubError| SignInEnd::Stopped(github_status(error, deps.clock.as_ref()));
    let code = match request_code(&transport).await {
        Ok(code) => code,
        Err(error) => return stopped(&error),
    };
    let shown = Setup::Code {
        user_code: code.user_code().to_owned(),
        expires_at: code.expires_at(),
    };
    this.update(cx, |this, cx| this.show_setup(shown, cx)).ok();
    let token = match poll_for_token(&transport, &code).await {
        Ok(token) => token,
        Err(GithubError::Denied) => return SignInEnd::Failed(SignInFailure::Denied),
        Err(GithubError::Expired) => return SignInEnd::Failed(SignInFailure::Expired),
        Err(error) => return stopped(&error),
    };
    drop(code);
    let client = match GithubClient::connect(transport, token).await {
        Ok(client) => client,
        Err(error) => return stopped(&error),
    };
    if let Err(error) = cx
        .update(|cx| replace_github_token(&deps.keychain, &client, cx))
        .await
    {
        return SignInEnd::Stopped(keychain_status(error));
    }
    let state = match read_state(deps, cx).await {
        Ok(state) => state,
        Err(status) => return SignInEnd::Stopped(status),
    };
    let mut session = Session {
        state,
        client: Some(client),
        key: None,
    };
    let status = link_and_key(deps, &mut session, cx).await;
    SignInEnd::Linked(session, status)
}

/// A setup step that ended before it finished.
pub(crate) enum StepStop {
    /// GitHub rejected the token: `token_rejected` takes over.
    Rejected,
    /// This status is shown; nothing is kept.
    Status(Status),
}

/// What a finished `create` leaves: the saved state and the key it was saved with.
pub(crate) type Created = (SyncState, Zeroizing<[u8; KEY_LEN]>);

fn stop(deps: &Deps, error: &GithubError) -> StepStop {
    match error {
        GithubError::Unauthorized => StepStop::Rejected,
        error => StepStop::Status(github_status(error, deps.clock.as_ref())),
    }
}

/// The first envelope of a new gist (O8): an empty payload at generation 1 under the key the
/// passphrase derives with a fresh salt, and a fresh v4 sync id. It runs the 600 000-round KDF,
/// so it belongs on a background thread. `None` only if the system random source fails.
fn first_envelope(
    passphrase: &str,
    now: DateTime<Utc>,
    machine: &str,
) -> Option<(Envelope, Zeroizing<[u8; KEY_LEN]>)> {
    let salt = random_salt().ok()?;
    let key = derive_key(passphrase, &salt, MIN_ITERATIONS).ok()?;
    let payload = Payload::build(&written_at(now), machine, BTreeMap::new(), Vec::new()).ok()?;
    let header = Header {
        iterations: MIN_ITERATIONS,
        salt,
        sync_id: Uuid::new_v4().to_string(),
        generation: 1,
    };
    let envelope = seal(&key, &header, &payload.to_bytes().ok()?).ok()?;
    Some((envelope, key))
}

/// Seals the first envelope, makes the gist, saves the key, then saves the state, last: a failure
/// before the state leaves nothing linked (at worst an empty gist that the next setup finds). The
/// passphrase is moved into the background task and zeroed there. `writing` is set right before the
/// POST, the first write: from then on `cancel_setup` lets this run to its end.
pub(crate) async fn create_steps(
    deps: &Deps,
    client: &GithubClient,
    passphrase: Zeroizing<String>,
    writing: &AtomicBool,
    cx: &mut AsyncApp,
) -> Result<Created, StepStop> {
    let now = deps.clock.utc();
    let machine = deps.machine.clone();
    let sealed = cx
        .background_spawn(async move { first_envelope(&passphrase, now, &machine) })
        .await;
    let Some((envelope, key)) = sealed else {
        return Err(StepStop::Status(Status::Failed(Failure::Unexpected)));
    };
    writing.store(true, Ordering::SeqCst);
    let gist = client
        .create_gist(&envelope)
        .await
        .map_err(|error| stop(deps, &error))?;
    cx.update(|cx| replace_sync_key(&deps.keychain, &envelope.sync_id, &key, cx))
        .await
        .map_err(|error| StepStop::Status(keychain_status(error)))?;
    let state = SyncState {
        gist_id: Some(gist.id().to_owned()),
        sync_id: Some(envelope.sync_id),
        login: Some(client.login().to_owned()),
        user_id: Some(client.user_id()),
        generation_seen: envelope.generation,
        ..SyncState::default()
    };
    let fs = deps.state_fs.clone();
    let dir = deps.state_dir.clone();
    let (state, saved) = cx
        .background_spawn(async move {
            let saved = state.save(fs.as_ref(), &dir);
            (state, saved)
        })
        .await;
    saved.map_err(|_| StepStop::Status(Status::Failed(Failure::StateWrite)))?;
    Ok((state, key))
}

/// How a join ended.
pub(crate) enum JoinEnd {
    /// The key is saved. The state is `Some` only for a new link: a linked state file is not
    /// touched, so the session keeps its own.
    Joined(Option<SyncState>, Zeroizing<[u8; KEY_LEN]>),
    /// The passphrase does not open the gist; nothing was written.
    WrongPassphrase,
    Stopped(StepStop),
}

/// The key `passphrase` derives with the envelope's own salt and cost, if it opens the envelope.
/// It runs the 600 000-round KDF, so it belongs on a background thread.
fn key_that_opens(
    passphrase: &str,
    envelope: &Envelope,
) -> Result<Zeroizing<[u8; KEY_LEN]>, SyncError> {
    let header = envelope.header()?;
    let key = derive_key(passphrase, &header.salt, header.iterations)?;
    drop(open(&key, envelope)?);
    Ok(key)
}

fn update_zenith() -> JoinEnd {
    JoinEnd::Stopped(StepStop::Status(Status::NeedsYou(NeedsYou::UpdateZenith)))
}

/// Joins a gist (56.5f-3): one GET (`adopt_gist` for a new link, `fetch_gist` against the stored
/// sync id for a linked one), then the key is derived and tried on a background thread. Only a key
/// that opens the envelope is saved (delete, then add-only), and only a new link writes the state
/// file, with `generation_seen` = the joined generation (O7). The passphrase is moved into the
/// background task and zeroed there. `writing` is set right before the Keychain write, the first
/// one: from then on `cancel_setup` lets this run to its end.
pub(crate) async fn join_steps(
    deps: &Deps,
    client: &GithubClient,
    gist_id: &str,
    linked_sync_id: Option<&str>,
    passphrase: Zeroizing<String>,
    writing: &AtomicBool,
    cx: &mut AsyncApp,
) -> JoinEnd {
    let fetched = match linked_sync_id {
        Some(sync_id) => client.fetch_gist(gist_id, sync_id).await,
        None => client.adopt_gist(gist_id).await,
    };
    let gist = match fetched {
        Ok(gist) => gist,
        Err(GithubError::Envelope(SyncError::UnsupportedFormat(_))) => return update_zenith(),
        // A linked gist that is gone is what a run shows too; an unlinked one was just listed.
        Err(GithubError::NotFound) if linked_sync_id.is_some() => {
            return JoinEnd::Stopped(StepStop::Status(Status::NeedsYou(NeedsYou::GistGone)));
        }
        Err(error) => return JoinEnd::Stopped(stop(deps, &error)),
    };
    let envelope = gist.envelope().clone();
    let sync_id = envelope.sync_id.clone();
    let generation = envelope.generation;
    let opened = cx
        .background_spawn(async move { key_that_opens(&passphrase, &envelope) })
        .await;
    let key = match opened {
        Ok(key) => key,
        Err(SyncError::Decrypt) => return JoinEnd::WrongPassphrase,
        Err(SyncError::UnsupportedFormat(_)) => return update_zenith(),
        Err(_) => {
            return JoinEnd::Stopped(StepStop::Status(Status::Failed(Failure::RemoteInvalid)));
        }
    };
    writing.store(true, Ordering::SeqCst);
    if let Err(error) = cx
        .update(|cx| replace_sync_key(&deps.keychain, &sync_id, &key, cx))
        .await
    {
        return JoinEnd::Stopped(StepStop::Status(keychain_status(error)));
    }
    if linked_sync_id.is_some() {
        return JoinEnd::Joined(None, key);
    }
    let state = SyncState {
        gist_id: Some(gist.id().to_owned()),
        sync_id: Some(sync_id),
        login: Some(client.login().to_owned()),
        user_id: Some(client.user_id()),
        generation_seen: generation,
        ..SyncState::default()
    };
    let fs = deps.state_fs.clone();
    let dir = deps.state_dir.clone();
    let (state, saved) = cx
        .background_spawn(async move {
            let saved = state.save(fs.as_ref(), &dir);
            (state, saved)
        })
        .await;
    match saved {
        Ok(()) => JoinEnd::Joined(Some(state), key),
        Err(_) => JoinEnd::Stopped(StepStop::Status(Status::Failed(Failure::StateWrite))),
    }
}

/// Unlinks this Mac (56.5f-3, "Set up again"; O5): deletes the sync key the state file names (a
/// damaged file names none: its key entry is orphaned), then removes `state.json`. The token stays
/// and the gist is never asked. An unreadable state file stops before anything is deleted.
pub(crate) async fn unlink_steps(deps: &Deps, cx: &mut AsyncApp) -> Result<(), Status> {
    let fs = deps.state_fs.clone();
    let dir = deps.state_dir.clone();
    let state = cx
        .background_spawn(async move { SyncState::load(fs.as_ref(), &dir) })
        .await;
    let sync_id = match state {
        Ok(state) => state.and_then(|state| state.sync_id),
        Err(StateError::Invalid | StateError::TooLarge) => None,
        Err(StateError::Fs(_)) => return Err(Status::Failed(Failure::StateUnreadable)),
    };
    if let Some(sync_id) = sync_id {
        cx.update(|cx| delete_sync_key(&deps.keychain, &sync_id, cx))
            .await
            .map_err(keychain_status)?;
    }
    let fs = deps.state_fs.clone();
    let path = deps.state_dir.join(STATE_FILE);
    cx.background_spawn(async move { fs.remove_dir_all(&path) })
        .await
        .map_err(|_| Status::Failed(Failure::StateWrite))
}
