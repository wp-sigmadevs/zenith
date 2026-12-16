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
//! No logging here: nothing in this module may see a secret.
use std::{collections::BTreeMap, sync::Arc, time::Instant};

use chrono::{DateTime, Utc};
use gpui::{AppContext as _, AsyncApp, WeakEntity};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::{
    Envelope, Header, KEY_LEN, MIN_ITERATIONS, Payload, SyncState, derive_key,
    device_flow::{poll_for_token, request_code},
    gist::GistSummary,
    github::{GithubClient, GithubError, Transport},
    keychain::{replace_github_token, replace_sync_key},
    random_salt,
    runtime::{
        Deps, Session, SettingsSync, github_status, keychain_status, link_and_key, read_state,
    },
    seal,
    status::{Failure, Status},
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
}

/// Why a passphrase was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupError {
    TooShort,
    WrongPassphrase,
}

impl SetupError {
    /// The fixed text 56.6 shows under the field.
    pub fn text(self) -> &'static str {
        match self {
            Self::TooShort => "Use at least 12 characters",
            Self::WrongPassphrase => "Wrong passphrase",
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
/// passphrase is moved into the background task and zeroed there.
pub(crate) async fn create_steps(
    deps: &Deps,
    client: &GithubClient,
    passphrase: Zeroizing<String>,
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
