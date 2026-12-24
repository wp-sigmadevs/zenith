//! The sync session (plan UI-56 56.5b-1): what this machine has stored, whether GitHub accepts
//! the token, and the one `Status` that says so.
//!
//! The load runs in a fixed order: the state file, the token, `GET /user`, the key. The key is
//! read only after GitHub accepted the token, and only when the state names a gist and a sync id.
//! The state file and every Keychain call stay off the main thread. Nothing here retries on a
//! timer: a failure waits for [`SettingsSync::retry`] (or the next trigger of a later chunk).
//!
//! Account (56.5b-2): the account is the numeric GitHub user id in `state.json`, not the login
//! (a rename keeps the link; a different id stops before the key). A rejected token is deleted only
//! if the Keychain still holds that token, and never takes the sync key with it. [`SettingsSync::
//! sign_out`] deletes the token, then the key. One task slot runs one of load, sign-out or
//! rejection at a time.
//!
//! One sync run (56.5c-2, `run.rs`) starts with `SettingsSync::start_run`. The run holds the task
//! slot like a load does, and the client travels into it and back.
//!
//! Triggers (56.5d, `triggers.rs`): a load that ends Ready arms one watcher on the settings folder
//! and starts a run. A change event waits out the debounce, then runs; our own writes come back as
//! events and are dropped by the echo check before any request. A trigger that arrives during a
//! load, a run or a rekey takes the one `queued` slot (the higher rank wins); a run that wrote a local file
//! is followed by one rerun, and a rerun by none. [`SettingsSync::sync_now`] is the manual trigger.
//! Without `Deps::watch` nothing starts on its own. `zenith::init` calls [`crate::init`] (56.5e-1,
//! decision D13). `SyncSettings` must be registered before [`init_with`].
//!
//! Extensions (56.7b, `runtime/extensions.rs`): the extension store sits behind `ExtensionHost`. A run
//! starts with a snapshot of its ids; an uninstall seen here is remembered until a run took it off
//! the list, and an install or uninstall asks for a run (`Trigger::Extensions`).
//!
//! Cancel (56.5e-2): every run gets a fresh flag; disabling sync and signing out set it while a run
//! may be in flight, and the run's blocking pass checks it before its first write. A new load and a
//! rejected token also pass through `stop_triggers`, but only when no run is in flight, so for
//! them the flag belongs to a run that already ended and nothing reads it.
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use chrono::{DateTime, NaiveDateTime, Timelike as _, Utc};
use fs::{Fs, PathEvent, PathEventKind};
use futures::StreamExt as _;
use gpui::{
    App, AppContext as _, AsyncApp, Context, Entity, EventEmitter, Global, Subscription, Task,
};
use http_client::HttpClient;
use settings::{Settings as _, SettingsStore};
use zeroize::Zeroizing;

use crate::{
    KEY_LEN, SALT_LEN, SyncSettings,
    backup::{FsError, PrivateFs},
    check_new_passphrase,
    engine::Rollback,
    extensions::host::{self, ExtensionHost},
    gist::Found,
    github::{GithubClient, GithubError, TokenFingerprint, Transport},
    keychain::{
        Keychain, KeychainError, SIGNED_OUT_TEXT, SystemKeychain, delete_github_token,
        delete_github_token_if, delete_sync_key, load_github_token, load_sync_key,
    },
    local_files::config_root,
    private_fs::DiskPrivateFs,
    run::{CopyId, RunAnswers, RunDone, RunError, RunReport, machine_tag, run},
    setup::{
        Created, JoinEnd, Setup, SetupError, SignInEnd, StepStop, create_steps, join_steps,
        sign_in_steps, unlink_steps,
    },
    state::{StateError, SyncState},
    status::{ClockTime, Failure, NeedsYou, Status, rate_limit_time},
    triggers::{Seen, Trigger, WATCH_LATENCY, echo_unchanged, synced_path},
};

mod answers;
mod extensions;
mod rekey;
#[cfg(test)]
mod tests;

pub use answers::PendingConflict;
use extensions::ExtMemory;

/// The local wall-clock time, behind a trait so tests can fix it.
pub trait WallClock: Send + Sync + 'static {
    fn now(&self) -> NaiveDateTime;
    /// The same instant in UTC: the time of backups and of the payload's `written_at`.
    fn utc(&self) -> DateTime<Utc>;
}

pub struct SystemWallClock;

impl WallClock for SystemWallClock {
    fn now(&self) -> NaiveDateTime {
        chrono::Local::now().naive_local()
    }

    fn utc(&self) -> DateTime<Utc> {
        Utc::now()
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
    /// The settings folder (`config_dir()`); a run canonicalises it once.
    pub config_dir: PathBuf,
    /// First 8 hex of SHA-256 of the host name (`machine_tag`).
    pub machine: String,
    /// Watches the settings folder. `None` turns off every automatic run (a startup run, the
    /// watcher, the rerun); `sync_now` still works while a load or a run is not in the way.
    pub watch: Option<Arc<dyn Fs>>,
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
            config_dir: paths::config_dir().clone(),
            machine: machine_tag(&sysinfo::System::host_name().unwrap_or_default()),
            watch: Some(<dyn Fs>::global(cx)),
        })
    }
}

/// What the one task slot is doing. Disable drops a `Load`, a `Run`, a `SignIn`, a `Setup`, a
/// `Rekey` or an `Unlink`; `cancel_setup` drops only a `SignIn`, a `Setup` or a `Rekey` that has
/// not begun to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Load,
    Run,
    SignOut,
    Rejected,
    /// The device flow of 56.5f-1.
    SignIn,
    /// A step after sign-in: finding gists, creating one (56.5f-2), joining (56.5f-3).
    Setup,
    /// "Set up again" (56.5f-3): the session is already gone, so a step cancel must not stop it.
    Unlink,
    /// Changing the passphrase (56.6e-6a): the session itself is kept until it ends.
    Rekey,
}

/// What a load found. Dropped on disable, so the key leaves memory (it zeroes itself).
#[derive(Default)]
pub(crate) struct Session {
    pub(crate) state: Option<SyncState>,
    pub(crate) client: Option<GithubClient>,
    pub(crate) key: Option<Zeroizing<[u8; KEY_LEN]>>,
}

pub struct SettingsSync {
    deps: Deps,
    /// One for the life of the entity: its rate gate must outlive every load.
    transport: Arc<Transport>,
    enabled: bool,
    status: Status,
    session: Session,
    /// The open setup step, for the UI; never holds a secret.
    setup: Setup,
    /// Set by the `create`, `join` or rekey task right before its first write (the gist POST or
    /// PATCH, the Keychain key); `cancel_setup` then leaves the task running to its end. `None`
    /// while no such task runs.
    setup_writing: Option<Arc<AtomicBool>>,
    /// The last passphrase change ended unclear or without the new key saved: the new passphrase
    /// MAY be in effect. Cleared when the session is reset (sign-out, set up again) or a status
    /// that needs nothing is reached.
    rekey_unclear: bool,
    /// The salt of the copy an unclear change may have written (public: it is in the envelope
    /// header, no key or passphrase is kept). A run that sees the gist compares it. `None` when
    /// no change is unclear.
    rekey_salt: Option<[u8; SALT_LEN]>,
    /// What the last finished run did, for the status item and the resolve dialog.
    last_run: Option<RunReport>,
    /// What the user answered since; handed to every run, dropped by `stop_triggers`.
    answers: RunAnswers,
    /// The rollback the last run refused, until a run ends otherwise.
    rollback: Option<(Rollback, CopyId, Option<String>, Vec<String>)>,
    /// The operation in flight, or the last finished one; dropping it cancels it.
    task: Option<Task<()>>,
    busy: Option<Op>,
    /// The watcher task; it holds the file watcher, so dropping it stops the watch.
    watcher: Option<Task<()>>,
    /// The timer that ends the quiet time after the last event.
    debounce: Option<Task<()>>,
    /// What the events seen so far ask for, until the debounce fires.
    pending: Option<Trigger>,
    /// One more run, started when the load or run in flight ends.
    queued: Option<Trigger>,
    /// Synced paths whose events wait in the debounce.
    dirty: BTreeSet<String>,
    /// What the settings files held after the last good run; `None` after a failed one.
    seen: Option<Seen>,
    /// Shared with the run in flight: set when sync is switched off or the user signs out, so a
    /// pass already on its background thread writes nothing. Fresh for every run.
    cancel: Arc<AtomicBool>,
    /// The last sign-out stopped at a Keychain failure: `retry` repeats it.
    sign_out_failed: bool,
    notice: Option<&'static str>,
    /// A sign-out finished and no session has been connected since: this Mac synced before, even
    /// though the state of that run is gone (`had_account`).
    signed_out: bool,
    _settings_watch: Subscription,
    /// The extension store, if the app has one (56.7b).
    ext_host: Option<Rc<dyn ExtensionHost>>,
    /// Uninstalls seen here and the user's answers about extensions; see `extensions.rs`.
    ext: ExtMemory,
    _ext_watch: Vec<Subscription>,
}

impl SettingsSync {
    fn new(deps: Deps, cx: &mut Context<Self>) -> Self {
        let (ext_host, _ext_watch) = match host::connect(cx) {
            Some((store, watch)) => (Some(store), watch),
            None => (None, Vec::new()),
        };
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
            setup: Setup::None,
            setup_writing: None,
            rekey_unclear: false,
            rekey_salt: None,
            last_run: None,
            answers: RunAnswers::default(),
            rollback: None,
            task: None,
            busy: None,
            watcher: None,
            debounce: None,
            pending: None,
            queued: None,
            dirty: BTreeSet::new(),
            seen: None,
            cancel: Arc::default(),
            sign_out_failed: false,
            notice: None,
            signed_out: false,
            _settings_watch: cx.observe_global::<SettingsStore>(|this, cx| {
                this.settings_changed(cx);
            }),
            ext_host,
            ext: ExtMemory::default(),
            _ext_watch,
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

    /// Repeats a failed sign-out; otherwise runs the whole load again, state file included. Does
    /// nothing while another operation runs, and nothing for a load while sync is off.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        if self.sign_out_failed {
            self.sign_out(cx);
        } else if self.enabled {
            self.start_load(cx);
        }
    }

    /// What the last finished run found and did; `None` before the first run.
    pub fn last_run(&self) -> Option<&RunReport> {
        self.last_run.as_ref()
    }

    /// Starts one sync run. Does nothing unless sync is on, nothing else is running, and the
    /// session holds the state, the key and the client (a finished load). The client travels into
    /// the task and back; `Unauthorized` hands it to `token_rejected`. A `Change` whose paths all
    /// still hold what the last run saw ends here without a request (the echo check).
    pub(crate) fn start_run(&mut self, mut trigger: Trigger, cx: &mut Context<Self>) {
        if !self.enabled || self.busy.is_some() {
            return;
        }
        if self.session.state.is_none()
            || self.session.key.is_none()
            || self.session.client.is_none()
        {
            return;
        }
        let Some(client) = self.session.client.take() else {
            return;
        };
        // A new flag, not the old one reset: the run that ended (or was dropped) may still hold it.
        self.cancel = Arc::default();
        let cancel = self.cancel.clone();
        // Events still waiting in the debounce are answered by this run: their trigger is folded
        // into it (a waiting Rescan makes a `Change` skip the echo check). The debounce is
        // dropped only when something waited, so the task that is calling here is never dropped.
        if let Some(waiting) = self.pending.take() {
            self.debounce = None;
            trigger = trigger.higher(waiting);
        }
        // The user's own triggers are how a settings folder that came back is noticed.
        if matches!(trigger, Trigger::Startup | Trigger::Now) {
            self.arm_watcher(cx);
        }
        self.queued = None;
        let dirty = std::mem::take(&mut self.dirty);
        let echo = match (trigger, &self.seen) {
            (Trigger::Change, Some(seen)) => Some(seen.clone()),
            _ => None,
        };
        self.busy = Some(Op::Run);
        // The echo path must not copy the state or the key: they are cloned only once the check
        // says a file changed.
        let start = echo.is_none().then(|| {
            self.set_status(Status::Syncing, cx);
            (
                self.session.state.clone(),
                self.session.key.clone(),
                self.extension_snapshot(cx),
            )
        });
        let deps = self.deps.clone();
        let settings = *SyncSettings::get_global(cx);
        let fingerprint = client.token.fingerprint();
        let answers = self.answers.clone();
        let opened = Arc::<AtomicBool>::default();
        let seen_salt = Arc::<Mutex<Option<[u8; SALT_LEN]>>>::default();
        self.task = Some(cx.spawn(async move |this, cx| {
            let start = match (start, echo) {
                (Some(start), _) => start,
                (None, Some(seen)) => {
                    let config_dir = deps.config_dir.clone();
                    let same = cx
                        .background_spawn(async move { echo_unchanged(&config_dir, &dirty, &seen) })
                        .await;
                    if same {
                        this.update(cx, |this, cx| {
                            this.busy = None;
                            this.session.client = Some(client);
                            this.start_queued(cx);
                        })
                        .ok();
                        return;
                    }
                    let Ok(start) = this.update(cx, |this, cx| {
                        this.set_status(Status::Syncing, cx);
                        (
                            this.session.state.clone(),
                            this.session.key.clone(),
                            this.extension_snapshot(cx),
                        )
                    }) else {
                        return;
                    };
                    start
                }
                (None, None) => return,
            };
            let (Some(state), Some(key), extensions) = start else {
                return;
            };
            // The ignore answers this run carries; settled when it saved them.
            let sent_ignore = extensions
                .as_ref()
                .map(|local| local.ignore.clone())
                .unwrap_or_default();
            let result = run(
                &deps,
                &client,
                state,
                key,
                settings,
                cancel,
                answers.clone(),
                opened.clone(),
                seen_salt.clone(),
                extensions,
                cx,
            )
            .await;
            this.update(cx, |this, cx| {
                this.busy = None;
                this.session.client = Some(client);
                // The gist opened with this Mac's key: whatever a change of passphrase left
                // unclear is settled, whatever else the run ended with.
                let seen = seen_salt.lock().ok().and_then(|slot| *slot);
                this.rekey_gist_seen(seen, opened.load(Ordering::SeqCst), cx);
                this.run_finished(result, &answers, &sent_ignore, fingerprint, trigger, cx);
            })
            .ok();
        }));
    }

    fn run_finished(
        &mut self,
        result: Result<RunDone, RunError>,
        sent: &RunAnswers,
        sent_ignore: &[String],
        fingerprint: TokenFingerprint,
        trigger: Trigger,
        cx: &mut Context<Self>,
    ) {
        self.rollback = None;
        let status = match result {
            Ok(done) => {
                self.answers.settle(sent, &done.report.plans);
                if done.ext_applied {
                    self.ext.settle(sent_ignore, &done.ext_removed);
                }
                let status = done.status(self.deps.clock.now());
                // A pull wrote local files: one rerun settles them (the merge is pushed, and the
                // writes' echoes are known). A rerun is not followed by another, and without a
                // watcher handle nothing starts on its own.
                if self.deps.watch.is_some()
                    && !done.report.applied.done.is_empty()
                    && trigger != Trigger::AfterWrites
                {
                    Trigger::AfterWrites.raise(&mut self.queued);
                }
                self.seen = Some(done.seen);
                self.session.state = Some(done.state);
                self.last_run = Some(done.report);
                status
            }
            Err(RunError::Github(GithubError::Unauthorized)) => {
                self.token_rejected(fingerprint, cx);
                return;
            }
            Err(error) => {
                self.seen = None;
                if let RunError::Rollback(rollback, copy, saved_at, blocked) = &error {
                    self.rollback =
                        Some((*rollback, copy.clone(), saved_at.clone(), blocked.clone()));
                    self.answers.settle_rollback(sent);
                }
                error.status(self.deps.clock.as_ref())
            }
        };
        self.follow_up_when_ready(cx);
        self.finish(status, cx);
        self.start_queued(cx);
    }

    /// Starts the run that waited for the one that just ended.
    fn start_queued(&mut self, cx: &mut Context<Self>) {
        if let Some(trigger) = self.queued.take() {
            self.start_run(trigger, cx);
        }
    }

    /// Runs now, whatever changed: not through the echo check, not after the debounce. During a
    /// load, a run or a rekey it queues one more run. Does nothing while sync is off, while a sign-out or a
    /// token rejection is running, or until the session is ready (a state, a key and a client).
    /// Re-arms the watcher when its run starts (at once, or after the run it waited for), which is
    /// how a settings folder that came back is noticed.
    pub fn sync_now(&mut self, cx: &mut Context<Self>) {
        if !self.enabled {
            return;
        }
        match self.busy {
            Some(Op::Load | Op::Run | Op::Rekey) => Trigger::Now.raise(&mut self.queued),
            Some(Op::SignOut | Op::Rejected | Op::SignIn | Op::Setup | Op::Unlink) => {}
            None => {
                if self.is_ready() {
                    self.start_run(Trigger::Now, cx);
                }
            }
        }
    }

    /// The load finished: the session holds a state, a key and a client.
    fn is_ready(&self) -> bool {
        self.session.state.is_some() && self.session.key.is_some() && self.session.client.is_some()
    }

    /// What the status icon sends (`SyncNow`): `sync_now` when the session is ready or a load, run
    /// or rekey is under way (it queues one run); otherwise `retry`, which reloads the session or
    /// repeats a failed sign-out. While sync is off only that failed sign-out is repeated;
    /// nothing else happens.
    pub fn sync_now_or_retry(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_none() && !self.is_ready() {
            self.retry(cx);
        } else {
            self.sync_now(cx);
        }
    }

    /// Watches the settings folder, replacing any watcher. The folder is resolved and the watch
    /// registered on a background thread, which also holds the watcher and so drops it there. When
    /// the folder cannot be resolved the task ends and the next run's own status says why.
    /// (`FsWatcher::add` would wait for a missing folder to appear; that is not used: a folder that
    /// came back is picked up by `Sync now`.)
    fn arm_watcher(&mut self, cx: &mut Context<Self>) {
        let Some(fs) = self.deps.watch.clone() else {
            return;
        };
        let config_dir = self.deps.config_dir.clone();
        self.watcher = Some(cx.spawn(async move |this, cx| {
            let (tx, mut batches) = futures::channel::mpsc::unbounded();
            let _watching = cx.background_spawn(async move {
                let Ok(root) = config_root(&config_dir) else {
                    return;
                };
                let (mut events, _watcher) = fs.watch(&root, WATCH_LATENCY).await;
                while let Some(batch) = events.next().await {
                    if tx.unbounded_send((root.clone(), batch)).is_err() {
                        return;
                    }
                }
            });
            while let Some((root, batch)) = batches.next().await {
                if this
                    .update(cx, |this, cx| this.on_events(&batch, &root, cx))
                    .is_err()
                {
                    return;
                }
            }
        }));
    }

    /// Cheap and on the main thread: a path filter, no file is read. Anything that matters
    /// restarts the debounce.
    fn on_events(&mut self, events: &[PathEvent], root: &Path, cx: &mut Context<Self>) {
        let settings = *SyncSettings::get_global(cx);
        let config_dir = self.deps.config_dir.clone();
        let roots = [root, config_dir.as_path()];
        let mut matched = false;
        for event in events {
            if event.kind == Some(PathEventKind::Rescan)
                || event.path == root
                || event.path == config_dir
            {
                Trigger::Rescan.raise(&mut self.pending);
                matched = true;
            }
            if let Some(path) = synced_path(&event.path, &roots, &settings) {
                self.dirty.insert(path);
                Trigger::Change.raise(&mut self.pending);
                matched = true;
            }
        }
        if matched {
            self.start_debounce(cx);
        }
    }

    /// (Re)starts the quiet time after which the trigger in `pending` runs.
    fn start_debounce(&mut self, cx: &mut Context<Self>) {
        let quiet = SyncSettings::get_global(cx).debounce;
        self.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(quiet).await;
            this.update(cx, |this, cx| this.debounce_fired(cx)).ok();
        }));
    }

    fn debounce_fired(&mut self, cx: &mut Context<Self>) {
        let Some(trigger) = self.pending.take() else {
            return;
        };
        match self.busy {
            Some(Op::Load | Op::Run | Op::Rekey) => trigger.raise(&mut self.queued),
            Some(Op::SignOut | Op::Rejected | Op::SignIn | Op::Setup | Op::Unlink) => {}
            None => self.start_run(trigger, cx),
        }
    }

    /// Drops the watcher, the debounce and everything waiting for them, and tells the run in
    /// flight (if any) to write nothing more.
    fn stop_triggers(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        self.watcher = None;
        self.debounce = None;
        self.pending = None;
        self.queued = None;
        self.dirty.clear();
        self.seen = None;
        self.answers = RunAnswers::default();
        self.rollback = None;
        // The report names conflicts and changes of a session that has ended.
        self.last_run = None;
    }

    /// The text of the last successful sign-out, for the UI to show once.
    pub fn notice(&self) -> Option<&'static str> {
        self.notice
    }

    /// Hands the notice to the one dialog that shows it: the next call finds none. Does not tell
    /// observers (the caller is one of them).
    pub fn take_notice(&mut self) -> Option<&'static str> {
        self.notice.take()
    }

    /// Signs out whether sync is on or off. At once: drops a running load, the client and the key.
    /// Then deletes the token (no check: the user asked), reads the state file and deletes the
    /// sync key. A failing step stops the rest and shows its Keychain status; `retry` repeats the
    /// sign-out. The status does not change while it runs.
    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        // A setup that is writing ends first: dropping it would leave a key or a state file
        // behind a signed-out account.
        if self.busy == Some(Op::SignOut) || self.setup_finishing() {
            return;
        }
        self.session = Session::default();
        self.rekey_unclear = false;
        self.rekey_salt = None;
        crate::dialog::dismiss_rekey_notes(cx);
        self.clear_setup(cx);
        self.stop_triggers();
        self.ext = ExtMemory::default();
        self.notice = None;
        self.sign_out_failed = false;
        self.busy = Some(Op::SignOut);
        let deps = self.deps.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let end = sign_out_steps(&deps, cx).await;
            this.update(cx, |this, cx| {
                this.busy = None;
                let status = match end {
                    SignOutEnd::Done => {
                        this.signed_out = true;
                        this.notice = Some(SIGNED_OUT_TEXT);
                        Some(Status::NeedsYou(NeedsYou::SignIn))
                    }
                    SignOutEnd::Stopped(status) => {
                        this.set_status(status, cx);
                        None
                    }
                    SignOutEnd::Failed(status) => {
                        // The token is still stored: the failure stays visible even while sync
                        // is off, and nothing reloads it until a retry has finished the sign-out.
                        this.sign_out_failed = true;
                        this.set_status(status, cx);
                        None
                    }
                };
                if let Some(status) = status {
                    this.finish(status, cx);
                }
            })
            .ok();
        }));
    }

    /// GitHub rejected the token `fingerprint` names. Does nothing unless it is the session's own
    /// token. Drops the client and the key from memory at once, then deletes the token entry if it
    /// still holds that token. The sync key entry and the state file are never touched.
    pub(crate) fn token_rejected(&mut self, fingerprint: TokenFingerprint, cx: &mut Context<Self>) {
        let ours = self
            .session
            .client
            .as_ref()
            .is_some_and(|client| client.token.fingerprint() == fingerprint);
        if self.busy.is_some() || !ours {
            return;
        }
        self.session.client = None;
        self.session.key = None;
        // A step opened on this session (a Join form) must not outlive its token.
        self.clear_setup(cx);
        self.stop_triggers();
        self.busy = Some(Op::Rejected);
        let deps = self.deps.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let status = sign_in_again(&deps, fingerprint, cx).await;
            this.update(cx, |this, cx| {
                this.busy = None;
                this.finish(status, cx);
            })
            .ok();
        }));
    }

    #[cfg(test)]
    pub(crate) fn cancel_flag(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }

    #[cfg(test)]
    pub(crate) fn linked_login(&self) -> Option<&str> {
        self.session
            .state
            .as_ref()
            .and_then(|state| state.login.as_deref())
    }

    #[cfg(test)]
    pub(crate) fn session_fingerprint(&self) -> Option<TokenFingerprint> {
        self.session
            .client
            .as_ref()
            .map(|client| client.token.fingerprint())
    }

    #[cfg(test)]
    pub(crate) fn key(&self) -> Option<[u8; KEY_LEN]> {
        self.session.key.as_deref().copied()
    }

    #[cfg(test)]
    pub(crate) fn has_client(&self) -> bool {
        self.session.client.is_some()
    }

    /// A `create`, `join` or rekey task has begun to write (the gist POST or PATCH, the Keychain key).
    /// It must not be dropped by anything but its own end: a sign-out waits for it and a switch-off
    /// lets it finish.
    pub(crate) fn setup_finishing(&self) -> bool {
        matches!(self.busy, Some(Op::Setup | Op::Rekey))
            && self
                .setup_writing
                .as_ref()
                .is_some_and(|writing| writing.load(Ordering::SeqCst))
    }

    /// A setup task is running: finding gists, creating one, joining one or changing the
    /// passphrase. The dialog still closes on Esc and Cancel: `cancel_setup` drops the task before
    /// it writes, else it lets it end.
    pub(crate) fn setup_running(&self) -> bool {
        matches!(self.busy, Some(Op::Setup | Op::Rekey))
    }

    /// A sign-in is running (its code step, or the wait before it).
    pub(crate) fn signing_in(&self) -> bool {
        matches!(self.busy, Some(Op::SignIn))
    }

    #[cfg(test)]
    pub(crate) fn is_busy(&self) -> bool {
        self.busy.is_some()
    }

    fn settings_changed(&mut self, cx: &mut Context<Self>) {
        let enabled = SyncSettings::get_global(cx).enabled;
        if enabled == self.enabled {
            return;
        }
        self.enabled = enabled;
        if enabled {
            // A sign-out or a rejection in flight sets the end status itself, and a sign-out that
            // failed must be repeated (`retry`) before anything loads the token it left behind.
            if self.busy.is_none() && !self.sign_out_failed {
                self.start_load(cx);
            }
        } else {
            // A setup that is writing finishes by itself (see `reload_after_reset`).
            if !self.setup_finishing()
                && matches!(
                    self.busy,
                    Some(Op::Load | Op::Run | Op::SignIn | Op::Setup | Op::Rekey | Op::Unlink)
                )
            {
                self.task = None;
                self.busy = None;
            }
            self.clear_setup(cx);
            self.session = Session::default();
            self.stop_triggers();
            self.ext = ExtMemory::default();
            if !self.sign_out_failed {
                self.set_status(Status::Off, cx);
            }
        }
    }

    fn start_load(&mut self, cx: &mut Context<Self>) {
        self.session = Session::default();
        self.stop_triggers();
        // A step opened on the old session (Create, Choose, Join) must not outlive the reload.
        self.clear_setup(cx);
        self.notice = None;
        crate::dialog::dismiss_signed_out_note(cx);
        self.busy = Some(Op::Load);
        self.set_status(Status::Syncing, cx);
        let deps = self.deps.clone();
        let transport = self.transport.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let mut session = Session::default();
            let status = load(&deps, transport, &mut session, cx).await;
            this.update(cx, |this, cx| this.load_finished(session, status, cx))
                .ok();
        }));
    }

    /// A load, or a sign-in that reached the link check, ended with this session.
    fn load_finished(&mut self, session: Session, status: Status, cx: &mut Context<Self>) {
        self.busy = None;
        self.session = session;
        if self.session.client.is_some() {
            self.signed_out = false;
        }
        self.set_status(status, cx);
        // Only an end that is Ready starts anything; a trigger that came during any other end is
        // dropped.
        let queued = self.queued.take();
        if status == Status::Ready && (self.deps.watch.is_some() || queued.is_some()) {
            let trigger = queued.map_or(Trigger::Startup, |queued| Trigger::Startup.higher(queued));
            self.start_run(trigger, cx);
        }
    }

    /// The open setup step; `Setup::None` when there is none.
    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    pub(crate) fn show_setup(&mut self, setup: Setup, cx: &mut Context<Self>) {
        self.setup = setup;
        cx.notify();
    }

    /// Signs in with GitHub's device flow (56.5f-1): shows the code (`Setup::Code`), waits for the
    /// user, saves the token, then ends at the link check a load uses (status `FinishSetup`,
    /// `OtherAccount`, `Passphrase` or `Ready`). Does nothing unless sync is on and nothing else is
    /// running. The status does not change while it runs; a denied or expired code ends as
    /// `Setup::SignInFailed`, any other failure as a status.
    pub fn sign_in(&mut self, cx: &mut Context<Self>) {
        // A failed sign-out left the old token stored: `retry` finishes it before anything signs in.
        if !self.enabled || self.busy.is_some() || self.sign_out_failed {
            return;
        }
        self.busy = Some(Op::SignIn);
        // What the UI shows (a closed step, the sign-out notice) goes now, not when the code comes.
        self.clear_setup(cx);
        if self.notice.take().is_some() {
            cx.notify();
        }
        crate::dialog::dismiss_signed_out_note(cx);
        // The open dialog holds the notice it took: it drops it when it sees the sign-in run.
        cx.notify();
        let deps = self.deps.clone();
        let transport = self.transport.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let end = sign_in_steps(&deps, transport, &this, cx).await;
            this.update(cx, |this, cx| this.sign_in_finished(end, cx))
                .ok();
        }));
    }

    fn sign_in_finished(&mut self, end: SignInEnd, cx: &mut Context<Self>) {
        self.busy = None;
        match end {
            SignInEnd::Failed(failure) => self.show_setup(Setup::SignInFailed(failure), cx),
            SignInEnd::Stopped(status) => {
                self.setup = Setup::None;
                self.finish(status, cx);
            }
            SignInEnd::Linked(session, status) => {
                self.setup = Setup::None;
                // The old session (if any) is replaced: its watcher and queued runs go with it.
                self.stop_triggers();
                self.load_finished(session, status, cx);
            }
        }
    }

    /// Closes the open setup step. A sign-in or setup step in flight has its task dropped (the
    /// request, the timer and the polling go with it), except a `create`, `join` or rekey that has
    /// begun to write (`setup_writing`): that task keeps its slot and finishes on the existing
    /// timeouts (30 s per request, 120 s per Keychain call), so a gist, a key and the state file
    /// never end half done; only the step is cleared, and the end of the task never reopens it. A
    /// rekey dropped before it wrote starts the run that queued behind it. A load, run,
    /// sign-out or rejection keeps its slot: a step that is open then is a finished one
    /// (`SignInFailed`, a passphrase form), and closing it is how the UI dismisses it.
    pub fn cancel_setup(&mut self, cx: &mut Context<Self>) {
        let dropped_rekey = self.busy == Some(Op::Rekey) && !self.setup_finishing();
        if matches!(self.busy, Some(Op::SignIn | Op::Setup | Op::Rekey)) && !self.setup_finishing()
        {
            self.task = None;
            self.busy = None;
        }
        self.setup = Setup::None;
        cx.notify();
        if dropped_rekey {
            self.start_queued(cx);
        }
    }

    /// A setup method may start: sync is on, nothing else runs, and no sign-out is waiting for its
    /// `retry`.
    fn setup_allowed(&self) -> bool {
        self.enabled && self.busy.is_none() && !self.sign_out_failed
    }

    /// The gist this Mac is linked to, when the state names both the gist and its sync id.
    fn linked_gist(&self) -> Option<String> {
        let state = self.session.state.as_ref()?;
        state.sync_id.as_ref()?;
        state.gist_id.clone()
    }

    /// Finds what to set up (56.5f-2). Valid from `FinishSetup` and `Passphrase`. A linked state
    /// opens `Join` with the stored gist and sends no request; otherwise the user's gists are
    /// listed (one request, off the main thread): none opens `Create`, one opens `Join`, several
    /// open `Choose`. The status does not change while it runs; a failure is a status and leaves
    /// no step.
    pub fn finish_setup(&mut self, cx: &mut Context<Self>) {
        let waiting = matches!(
            self.status,
            Status::NeedsYou(NeedsYou::FinishSetup | NeedsYou::Passphrase)
        );
        if !self.setup_allowed() || !waiting {
            return;
        }
        let Some(client) = self.session.client.as_ref() else {
            return;
        };
        let login = client.login().to_owned();
        if let Some(gist_id) = self.linked_gist() {
            self.show_setup(
                Setup::Join {
                    login,
                    gist_id,
                    error: None,
                },
                cx,
            );
            return;
        }
        let client = client.duplicate();
        let fingerprint = client.token.fingerprint();
        self.busy = Some(Op::Setup);
        self.setup_writing = None;
        self.clear_setup(cx);
        self.task = Some(cx.spawn(async move |this, cx| {
            let found = client.find_gists().await;
            this.update(cx, |this, cx| {
                this.find_finished(found, login, fingerprint, cx);
            })
            .ok();
        }));
    }

    fn find_finished(
        &mut self,
        found: Result<Found, GithubError>,
        login: String,
        fingerprint: TokenFingerprint,
        cx: &mut Context<Self>,
    ) {
        self.busy = None;
        let step = match found {
            Ok(Found::NeedsCreate) => Setup::Create { login, error: None },
            Ok(Found::One(gist_id)) => Setup::Join {
                login,
                gist_id,
                error: None,
            },
            Ok(Found::Choose(gists)) => Setup::Choose { login, gists },
            Err(GithubError::Unauthorized) => {
                self.clear_setup(cx);
                self.token_rejected(fingerprint, cx);
                return;
            }
            Err(error) => {
                self.clear_setup(cx);
                let status = github_status(&error, self.deps.clock.as_ref());
                self.finish(status, cx);
                return;
            }
        };
        self.show_setup(step, cx);
    }

    /// Picks one of the gists `Choose` lists (56.5f-2) and opens `Join` for it. An id that is not
    /// in the list changes nothing: the UI never types an id. No request.
    pub fn choose(&mut self, gist_id: &str, cx: &mut Context<Self>) {
        if !self.setup_allowed() {
            return;
        }
        let Setup::Choose { login, gists } = &self.setup else {
            return;
        };
        if gists.iter().all(|gist| gist.id != gist_id) {
            return;
        }
        let step = Setup::Join {
            login: login.clone(),
            gist_id: gist_id.to_owned(),
            error: None,
        };
        self.show_setup(step, cx);
    }

    /// Creates the gist and links it (56.5f-2). Only from the `Create` step. A passphrase under 12
    /// characters is refused at once (`Create { error: TooShort }`, no request). Otherwise the
    /// key is derived and the empty payload sealed on a background thread, the gist is made, the
    /// key is saved (delete, then add-only) and the state file is written last. It ends like a
    /// load: `Ready`, and the first run pushes the local files. The passphrase is never stored.
    pub fn create(&mut self, passphrase: Zeroizing<String>, cx: &mut Context<Self>) {
        if !self.setup_allowed() {
            return;
        }
        let Setup::Create { login, .. } = &self.setup else {
            return;
        };
        let login = login.clone();
        let Some(client) = self.session.client.as_ref().map(GithubClient::duplicate) else {
            return;
        };
        if check_new_passphrase(&passphrase).is_err() {
            let error = Some(SetupError::TooShort);
            self.show_setup(Setup::Create { login, error }, cx);
            return;
        }
        self.show_setup(Setup::Create { login, error: None }, cx);
        self.busy = Some(Op::Setup);
        let writing = Arc::new(AtomicBool::new(false));
        self.setup_writing = Some(writing.clone());
        let deps = self.deps.clone();
        let fingerprint = client.token.fingerprint();
        self.task = Some(cx.spawn(async move |this, cx| {
            let end = create_steps(&deps, &client, passphrase, &writing, cx).await;
            this.update(cx, |this, cx| this.create_finished(end, fingerprint, cx))
                .ok();
        }));
    }

    /// A create, join or rekey that was writing when sync was switched off ended: the session it started
    /// from is gone, so nothing starts from its result. Off stays off; on again (the setting came
    /// back meanwhile) loads what the task stored.
    fn reload_after_reset(&mut self, cx: &mut Context<Self>) {
        if self.enabled {
            self.start_load(cx);
        } else {
            self.set_status(Status::Off, cx);
        }
    }

    fn create_finished(
        &mut self,
        end: Result<Created, StepStop>,
        fingerprint: TokenFingerprint,
        cx: &mut Context<Self>,
    ) {
        self.busy = None;
        self.clear_setup(cx);
        crate::dialog::dismiss_setup_continues(cx);
        match end {
            Ok((state, key)) => {
                let Some(client) = self.session.client.take() else {
                    self.reload_after_reset(cx);
                    return;
                };
                let session = Session {
                    state: Some(state),
                    client: Some(client),
                    key: Some(key),
                };
                self.stop_triggers();
                self.load_finished(session, Status::Ready, cx);
            }
            // The session was reset while the task wrote (sync off, then on): there is no client
            // for `token_rejected` to match, so load again.
            Err(StepStop::Rejected) if self.session.client.is_none() => self.reload_after_reset(cx),
            Err(StepStop::Rejected) => self.token_rejected(fingerprint, cx),
            Err(StepStop::Status(status)) => self.finish(status, cx),
        }
    }

    /// Joins the gist the `Join` step names (56.5f-3) with the passphrase the user typed. A new
    /// link adopts the gist (any envelope of ours); a linked state fetches it against the stored
    /// sync id and leaves `state.json` alone. A wrong passphrase reopens the step with
    /// `WrongPassphrase` and writes nothing (no attempt limit; one GET per try). A right one saves
    /// the key (delete, then add-only), then the state if this is a new link (`generation_seen` =
    /// the joined generation), and ends like a load. The passphrase is never stored.
    pub fn join(&mut self, passphrase: Zeroizing<String>, cx: &mut Context<Self>) {
        if !self.setup_allowed() {
            return;
        }
        let Setup::Join { login, gist_id, .. } = &self.setup else {
            return;
        };
        let (login, gist_id) = (login.clone(), gist_id.clone());
        let Some(client) = self.session.client.as_ref().map(GithubClient::duplicate) else {
            return;
        };
        let linked_sync_id = self
            .linked_gist()
            .and_then(|_| self.session.state.as_ref()?.sync_id.clone());
        let step = Setup::Join {
            login,
            gist_id: gist_id.clone(),
            error: None,
        };
        self.show_setup(step.clone(), cx);
        self.busy = Some(Op::Setup);
        let writing = Arc::new(AtomicBool::new(false));
        self.setup_writing = Some(writing.clone());
        let deps = self.deps.clone();
        let fingerprint = client.token.fingerprint();
        self.task = Some(cx.spawn(async move |this, cx| {
            let end = join_steps(
                &deps,
                &client,
                &gist_id,
                linked_sync_id.as_deref(),
                passphrase,
                &writing,
                cx,
            )
            .await;
            this.update(cx, |this, cx| {
                this.join_finished(end, step, fingerprint, cx)
            })
            .ok();
        }));
    }

    fn join_finished(
        &mut self,
        end: JoinEnd,
        step: Setup,
        fingerprint: TokenFingerprint,
        cx: &mut Context<Self>,
    ) {
        self.busy = None;
        crate::dialog::dismiss_setup_continues(cx);
        match end {
            JoinEnd::WrongPassphrase => {
                let Setup::Join { login, gist_id, .. } = step else {
                    return;
                };
                let error = Some(SetupError::WrongPassphrase);
                self.show_setup(
                    Setup::Join {
                        login,
                        gist_id,
                        error,
                    },
                    cx,
                );
            }
            JoinEnd::Joined(state, key) => {
                // The passphrase opened the gist: whatever a change left unclear is settled.
                self.clear_rekey_unclear(cx);
                self.clear_setup(cx);
                let Some(client) = self.session.client.take() else {
                    self.reload_after_reset(cx);
                    return;
                };
                let session = Session {
                    state: state.or_else(|| self.session.state.take()),
                    client: Some(client),
                    key: Some(key),
                };
                self.stop_triggers();
                self.load_finished(session, Status::Ready, cx);
            }
            JoinEnd::Stopped(StepStop::Rejected) if self.session.client.is_none() => {
                self.clear_setup(cx);
                self.reload_after_reset(cx);
            }
            JoinEnd::Stopped(StepStop::Rejected) => {
                self.clear_setup(cx);
                self.token_rejected(fingerprint, cx);
            }
            JoinEnd::Stopped(StepStop::Status(status)) => {
                self.clear_setup(cx);
                self.finish(status, cx);
            }
        }
    }

    /// "Set up again" (56.5f-3, O5): deletes this Mac's sync key and `state.json`, keeps the GitHub
    /// token, never asks the gist, then loads again (the status ends at `FinishSetup`). Valid from
    /// any status while sync is on and nothing else runs.
    pub fn unlink(&mut self, cx: &mut Context<Self>) {
        if !self.setup_allowed() {
            return;
        }
        self.session = Session::default();
        self.rekey_unclear = false;
        self.rekey_salt = None;
        crate::dialog::dismiss_rekey_notes(cx);
        self.clear_setup(cx);
        self.stop_triggers();
        self.ext = ExtMemory::default();
        self.busy = Some(Op::Unlink);
        let deps = self.deps.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let end = unlink_steps(&deps, cx).await;
            this.update(cx, |this, cx| {
                this.busy = None;
                match end {
                    Ok(()) => this.start_load(cx),
                    Err(status) => this.finish(status, cx),
                }
            })
            .ok();
        }));
    }

    /// Closes the open setup step and tells the UI, if there was one.
    fn clear_setup(&mut self, cx: &mut Context<Self>) {
        if self.setup != Setup::None {
            self.setup = Setup::None;
            cx.notify();
        }
    }

    /// The status an operation ends with; sync that was switched off meanwhile stays off.
    fn finish(&mut self, status: Status, cx: &mut Context<Self>) {
        let status = if self.enabled { status } else { Status::Off };
        self.set_status(status, cx);
    }

    /// A run saw the gist. If an unclear change is waiting, the salt of the copy it found says
    /// what became of it: the change's own salt means it landed (this Mac's old key cannot open
    /// that copy: the status asks for the new passphrase), another salt that the old key opened
    /// means it never reached GitHub. A copy that neither matches nor opens says nothing.
    /// Opening the gist settles the question either way.
    fn rekey_gist_seen(
        &mut self,
        seen: Option<[u8; SALT_LEN]>,
        opened: bool,
        cx: &mut Context<Self>,
    ) {
        if let (Some(mine), Some(seen)) = (self.rekey_salt, seen) {
            if mine == seen {
                self.rekey_salt = None;
                if opened {
                    crate::dialog::rekey_note(crate::dialog::RekeyNote::Changed, cx);
                } else {
                    // Still the old key here: the earlier "unclear" notice is answered now, the
                    // flag stays for the form's hint.
                    crate::dialog::dismiss_unclear_note(cx);
                    crate::dialog::rekey_note(crate::dialog::RekeyNote::ChangedHere, cx);
                }
            } else if opened {
                self.rekey_salt = None;
                crate::dialog::rekey_note(crate::dialog::RekeyNote::NotLanded, cx);
            }
        }
        if opened {
            self.clear_rekey_unclear(cx);
        }
    }

    /// The last passphrase change is settled (a sync opened the gist, a join or a change worked).
    pub(crate) fn clear_rekey_unclear(&mut self, cx: &mut Context<Self>) {
        self.rekey_salt = None;
        if self.rekey_unclear {
            self.rekey_unclear = false;
            crate::dialog::dismiss_unclear_note(cx);
        }
    }

    fn set_status(&mut self, status: Status, cx: &mut Context<Self>) {
        // Only a status that proves the key works clears it: Ready is reached before the gist is
        // opened with whichever key the Keychain holds, and being off proves nothing.
        if matches!(status, Status::Synced(_)) {
            self.clear_rekey_unclear(cx);
        }
        if status == Status::Off {
            // Off ends what a sign-out told: its toast goes. (The held text stays: a sign-out that
            // ends while sync is off still hands it to the dialog.)
            crate::dialog::dismiss_signed_out_note(cx);
        }
        self.status = status;
        cx.emit(StatusChanged(status));
        cx.notify();
    }
}

/// Never prints the token, the key or the state's contents.
impl std::fmt::Debug for SettingsSync {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SettingsSync")
            .field("enabled", &self.enabled)
            .field("status", &self.status)
            .field("busy", &self.busy)
            .field("setup", &self.setup)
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
    session.state = match read_state(deps, cx).await {
        Ok(state) => state,
        Err(status) => return status,
    };

    let token = match cx
        .update(|cx| load_github_token(deps.keychain.as_ref(), cx))
        .await
    {
        // The Keychain's account label is display only: identity is the user id GitHub reports.
        Ok(Some((_login, token))) => token,
        Ok(None) | Err(KeychainError::BadEntry) => return Status::NeedsYou(NeedsYou::SignIn),
        Err(error) => return keychain_status(error),
    };

    let fingerprint = token.fingerprint();
    let client = match GithubClient::connect(transport, token).await {
        Ok(client) => client,
        Err(GithubError::Unauthorized) => return sign_in_again(deps, fingerprint, cx).await,
        Err(error) => return github_status(&error, deps.clock.as_ref()),
    };
    session.client = Some(client);
    link_and_key(deps, session, cx).await
}

/// The state file, read off the main thread. A damaged or unreadable file is the status it ends a
/// load, a sign-in or a setup step with.
pub(crate) async fn read_state(
    deps: &Deps,
    cx: &mut AsyncApp,
) -> Result<Option<SyncState>, Status> {
    let fs = deps.state_fs.clone();
    let dir = deps.state_dir.clone();
    let state = cx
        .background_executor()
        .spawn(async move { SyncState::load(fs.as_ref(), &dir) })
        .await;
    match state {
        Ok(state) => Ok(state),
        Err(StateError::Invalid | StateError::TooLarge) => {
            Err(Status::NeedsYou(NeedsYou::StateDamaged))
        }
        Err(StateError::Fs(_)) => Err(Status::Failed(Failure::StateUnreadable)),
    }
}

/// The step a load and a sign-in share, once `session` holds the state and a connected client:
/// no gist link is `FinishSetup`; a link to another account stops before the key; otherwise the
/// key is read (found: `Ready` with the key in the session; missing: `Passphrase`).
pub(crate) async fn link_and_key(deps: &Deps, session: &mut Session, cx: &mut AsyncApp) -> Status {
    // The account check below needs the connected client; without one it must not be skipped.
    let Some(client) = session.client.as_ref() else {
        return Status::Failed(Failure::Unexpected);
    };
    let link = session
        .state
        .as_ref()
        .filter(|state| state.gist_id.is_some())
        .and_then(|state| Some((state.sync_id.clone()?, state.user_id)));
    let Some((sync_id, owner)) = link else {
        return Status::NeedsYou(NeedsYou::FinishSetup);
    };
    // A different id is a different account, whatever the login says; stop before the key.
    if owner != Some(client.user_id()) {
        return Status::NeedsYou(NeedsYou::OtherAccount);
    }
    // Same id, new login: a rename. Kept in memory; `state.json` changes at the next save.
    if let Some(state) = session.state.as_mut() {
        state.login = Some(client.login().to_owned());
    }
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

/// GitHub no longer accepts the token: remove it if the Keychain still holds that token (a newer
/// sign-in stays), and keep the sync key, which belongs to the gist, not to the sign-in.
async fn sign_in_again(deps: &Deps, fingerprint: TokenFingerprint, cx: &mut AsyncApp) -> Status {
    match cx
        .update(|cx| delete_github_token_if(&deps.keychain, fingerprint, cx))
        .await
    {
        Ok(_) => Status::NeedsYou(NeedsYou::SignInAgain),
        Err(error) => keychain_status(error),
    }
}

/// How a sign-out ended.
enum SignOutEnd {
    Done,
    /// The state file is damaged or unreadable: the token is gone, the key step was skipped.
    Stopped(Status),
    /// A Keychain step failed; `retry` repeats the sign-out.
    Failed(Status),
}

/// The token first, then the key: the token is what signs the user in, so the sign-out is
/// effective even if the key step fails.
async fn sign_out_steps(deps: &Deps, cx: &mut AsyncApp) -> SignOutEnd {
    if let Err(error) = cx
        .update(|cx| delete_github_token(&deps.keychain, cx))
        .await
    {
        return SignOutEnd::Failed(keychain_status(error));
    }
    let fs = deps.state_fs.clone();
    let dir = deps.state_dir.clone();
    let state = cx
        .background_executor()
        .spawn(async move { SyncState::load(fs.as_ref(), &dir) })
        .await;
    let sync_id = match state {
        Ok(state) => state.and_then(|state| state.sync_id),
        Err(StateError::Invalid | StateError::TooLarge) => {
            return SignOutEnd::Stopped(Status::NeedsYou(NeedsYou::StateDamaged));
        }
        Err(StateError::Fs(_)) => {
            return SignOutEnd::Stopped(Status::Failed(Failure::StateUnreadable));
        }
    };
    if let Some(sync_id) = sync_id
        && let Err(error) = cx
            .update(|cx| delete_sync_key(&deps.keychain, &sync_id, cx))
            .await
    {
        return SignOutEnd::Failed(keychain_status(error));
    }
    SignOutEnd::Done
}

/// What a GitHub error shows. `Unauthorized` is handled by the callers (it deletes the token).
pub(crate) fn github_status(error: &GithubError, clock: &dyn WallClock) -> Status {
    match error {
        GithubError::Network => Status::Failed(Failure::Network),
        GithubError::RateLimited { retry_after } => {
            Status::RateLimited(rate_limit_time(clock.now().time(), *retry_after))
        }
        _ => Status::Failed(Failure::Unexpected),
    }
}

/// The local time of day as the status shows it.
pub(crate) fn clock_time(now: NaiveDateTime) -> ClockTime {
    ClockTime::new(now.hour() as u8, now.minute() as u8)
}

pub(crate) fn keychain_status(error: KeychainError) -> Status {
    match error {
        KeychainError::Timeout => Status::NeedsYou(NeedsYou::KeychainNoAnswer),
        _ => Status::Failed(Failure::Keychain),
    }
}

/// Sent for every status the session takes, one event each. `notify` merges: a run that ends and
/// starts the next one in the same update shows observers only the second status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusChanged(pub Status);

impl EventEmitter<StatusChanged> for SettingsSync {}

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
