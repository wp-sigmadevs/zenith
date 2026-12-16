//! Setting up sync (plan UI-56 56.5f): what the setup shows and the sign-in steps.
//!
//! [`Setup`] is what 56.6 draws; it never holds the device code, the token, a passphrase or a key.
//! The session sets it (`SettingsSync::setup`) and the UI listens with `cx.notify`. The status does
//! not change while a step runs. Sign-in (56.5f-1) asks GitHub for a code, shows its user code,
//! polls until the user answers, saves the token (delete, then write) and ends at the link check
//! that a load also uses. It never lists gists: 56.6 calls `finish_setup` (56.5f-2) when the
//! status says `FinishSetup`. No logging here: nothing in this module may see a secret.
use std::{sync::Arc, time::Instant};

use gpui::{AsyncApp, WeakEntity};

use crate::{
    device_flow::{poll_for_token, request_code},
    gist::GistSummary,
    github::{GithubClient, GithubError, Transport},
    keychain::replace_github_token,
    runtime::{
        Deps, Session, SettingsSync, github_status, keychain_status, link_and_key, read_state,
    },
    status::Status,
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
