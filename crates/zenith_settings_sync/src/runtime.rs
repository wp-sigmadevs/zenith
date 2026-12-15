//! The sync session (plan UI-56 56.5b-1): what this machine has stored, whether GitHub accepts
//! the token, and the one `Status` that says so.
//!
//! The load runs in a fixed order: the state file, the token, `GET /user`, the key. The key is
//! read only after GitHub accepted the token, and only when the state names a gist and a sync id.
//! The state file and every Keychain call stay off the main thread. Nothing here retries on a
//! timer: a failure waits for [`SettingsSync::retry`] (or the next trigger of a later chunk).
//!
//! No sync run, no watcher and no UI yet; `zenith::init` does not call this (decision D13).
//! `SyncSettings` must be registered before [`init_with`].
use std::{path::PathBuf, sync::Arc};

use chrono::NaiveDateTime;
use gpui::{App, AppContext as _, AsyncApp, Context, Entity, Global, Subscription, Task};
use http_client::HttpClient;
use settings::{Settings as _, SettingsStore};
use zeroize::Zeroizing;

use crate::{
    KEY_LEN, SyncSettings,
    backup::{FsError, PrivateFs},
    github::{GithubClient, GithubError, Transport},
    keychain::{
        Keychain, KeychainError, SystemKeychain, delete_github_token, load_github_token,
        load_sync_key,
    },
    private_fs::DiskPrivateFs,
    state::{StateError, SyncState},
    status::{Failure, NeedsYou, Status, rate_limit_time},
};

#[cfg(test)]
mod tests;

/// The local wall-clock time, behind a trait so tests can fix it.
pub trait WallClock: Send + Sync + 'static {
    fn now(&self) -> NaiveDateTime;
}

pub struct SystemWallClock;

impl WallClock for SystemWallClock {
    fn now(&self) -> NaiveDateTime {
        chrono::Local::now().naive_local()
    }
}

/// Everything the session touches outside memory.
#[derive(Clone)]
pub struct Deps {
    pub http: Arc<dyn HttpClient>,
    pub keychain: Arc<dyn Keychain>,
    pub state_fs: Arc<dyn PrivateFs + Send + Sync>,
    pub state_dir: PathBuf,
    pub clock: Arc<dyn WallClock>,
}

impl Deps {
    /// The real app: its HTTP client, the macOS Keychain, `data_dir()/settings_sync`.
    pub fn system(cx: &App) -> Result<Self, FsError> {
        let state_dir = paths::data_dir().join("settings_sync");
        Ok(Self {
            http: cx.http_client(),
            keychain: Arc::new(SystemKeychain),
            state_fs: Arc::new(DiskPrivateFs::new(state_dir.clone())?),
            state_dir,
            clock: Arc::new(SystemWallClock),
        })
    }
}

/// What a load found. Dropped on disable, so the key leaves memory (it zeroes itself).
#[derive(Default)]
struct Session {
    state: Option<SyncState>,
    client: Option<GithubClient>,
    key: Option<Zeroizing<[u8; KEY_LEN]>>,
}

pub struct SettingsSync {
    deps: Deps,
    /// One for the life of the entity: its rate gate must outlive every load.
    transport: Arc<Transport>,
    enabled: bool,
    status: Status,
    session: Session,
    /// The load in flight, or the last finished one; dropping it cancels the load.
    load: Option<Task<()>>,
    loading: bool,
    _settings_watch: Subscription,
}

impl SettingsSync {
    fn new(deps: Deps, cx: &mut Context<Self>) -> Self {
        let transport = Arc::new(Transport::new(
            deps.http.clone(),
            cx.background_executor().clone(),
        ));
        let mut this = Self {
            deps,
            transport,
            enabled: SyncSettings::get_global(cx).enabled,
            status: Status::Off,
            session: Session::default(),
            load: None,
            loading: false,
            _settings_watch: cx.observe_global::<SettingsStore>(|this, cx| {
                this.settings_changed(cx);
            }),
        };
        if this.enabled {
            this.start_load(cx);
        }
        this
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    pub fn tooltip(&self) -> Option<String> {
        self.status.tooltip()
    }

    /// The GitHub login of the connected session.
    pub fn login(&self) -> Option<&str> {
        self.session.client.as_ref().map(GithubClient::login)
    }

    /// Runs the whole load again, state file included. Does nothing while sync is off or a load
    /// is running.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        if self.enabled && !self.loading {
            self.start_load(cx);
        }
    }

    #[cfg(test)]
    pub(crate) fn key(&self) -> Option<[u8; KEY_LEN]> {
        self.session.key.as_deref().copied()
    }

    #[cfg(test)]
    pub(crate) fn has_client(&self) -> bool {
        self.session.client.is_some()
    }

    fn settings_changed(&mut self, cx: &mut Context<Self>) {
        let enabled = SyncSettings::get_global(cx).enabled;
        if enabled == self.enabled {
            return;
        }
        self.enabled = enabled;
        if enabled {
            self.start_load(cx);
        } else {
            self.load = None;
            self.loading = false;
            self.session = Session::default();
            self.set_status(Status::Off, cx);
        }
    }

    fn start_load(&mut self, cx: &mut Context<Self>) {
        self.session = Session::default();
        self.loading = true;
        self.set_status(Status::Syncing, cx);
        let deps = self.deps.clone();
        let transport = self.transport.clone();
        self.load = Some(cx.spawn(async move |this, cx| {
            let mut session = Session::default();
            let status = load(&deps, transport, &mut session, cx).await;
            this.update(cx, |this, cx| {
                this.loading = false;
                this.session = session;
                this.set_status(status, cx);
            })
            .ok();
        }));
    }

    fn set_status(&mut self, status: Status, cx: &mut Context<Self>) {
        self.status = status;
        cx.notify();
    }
}

/// Never prints the token, the key or the state's contents.
impl std::fmt::Debug for SettingsSync {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsSync")
            .field("enabled", &self.enabled)
            .field("status", &self.status)
            .field("loading", &self.loading)
            .field("login", &self.login())
            .field("has_state", &self.session.state.is_some())
            .field("has_client", &self.session.client.is_some())
            .field("has_key", &self.session.key.is_some())
            .finish()
    }
}

async fn load(
    deps: &Deps,
    transport: Arc<Transport>,
    session: &mut Session,
    cx: &mut AsyncApp,
) -> Status {
    let fs = deps.state_fs.clone();
    let dir = deps.state_dir.clone();
    let state = cx
        .background_executor()
        .spawn(async move { SyncState::load(fs.as_ref(), &dir) })
        .await;
    session.state = match state {
        Ok(state) => state,
        Err(StateError::Invalid | StateError::TooLarge) => {
            return Status::NeedsYou(NeedsYou::StateDamaged);
        }
        Err(StateError::Fs(_)) => return Status::Failed(Failure::StateUnreadable),
    };

    let token = match cx
        .update(|cx| load_github_token(deps.keychain.as_ref(), cx))
        .await
    {
        Ok(Some((_login, token))) => token,
        Ok(None) | Err(KeychainError::BadEntry) => return Status::NeedsYou(NeedsYou::SignIn),
        Err(error) => return keychain_status(error),
    };

    let client = match GithubClient::connect(transport, token).await {
        Ok(client) => client,
        Err(GithubError::Unauthorized) => return sign_in_again(deps, cx).await,
        Err(GithubError::Network) => return Status::Failed(Failure::Network),
        Err(GithubError::RateLimited { retry_after }) => {
            return Status::RateLimited(rate_limit_time(deps.clock.now().time(), retry_after));
        }
        Err(_) => return Status::Failed(Failure::Unexpected),
    };
    session.client = Some(client);

    let sync_id = session
        .state
        .as_ref()
        .filter(|state| state.gist_id.is_some())
        .and_then(|state| state.sync_id.clone());
    let Some(sync_id) = sync_id else {
        return Status::NeedsYou(NeedsYou::FinishSetup);
    };
    match cx
        .update(|cx| load_sync_key(deps.keychain.as_ref(), &sync_id, cx))
        .await
    {
        Ok(Some(key)) => {
            session.key = Some(key);
            Status::Ready
        }
        Ok(None) | Err(KeychainError::BadEntry) => Status::NeedsYou(NeedsYou::Passphrase),
        Err(error) => keychain_status(error),
    }
}

/// GitHub no longer accepts the token: remove it and keep the sync key, which belongs to the
/// gist, not to the sign-in.
async fn sign_in_again(deps: &Deps, cx: &mut AsyncApp) -> Status {
    match cx
        .update(|cx| delete_github_token(&deps.keychain, cx))
        .await
    {
        Ok(()) => Status::NeedsYou(NeedsYou::SignInAgain),
        Err(error) => keychain_status(error),
    }
}

fn keychain_status(error: KeychainError) -> Status {
    match error {
        KeychainError::Timeout => Status::NeedsYou(NeedsYou::KeychainNoAnswer),
        _ => Status::Failed(Failure::Keychain),
    }
}

pub struct GlobalSettingsSync(pub Entity<SettingsSync>);

impl Global for GlobalSettingsSync {}

/// Creates the session once; a second call does nothing.
pub fn init_with(deps: Deps, cx: &mut App) {
    if cx.has_global::<GlobalSettingsSync>() {
        return;
    }
    let session = cx.new(|cx| SettingsSync::new(deps, cx));
    cx.set_global(GlobalSettingsSync(session));
}
