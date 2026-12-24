//! Test seams for the session (plan UI-56 56.5b-1): a Keychain, a state file system, an HTTP
//! client and a wall clock that all write to one event log, so a test can pin the order of
//! reads and requests.
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeDelta, Utc};
use extension_host::ExtensionOperation;
use fs::{FakeFs, Fs, PathEventKind};
use futures::AsyncReadExt as _;
use gpui::{
    App, AppContext as _, BackgroundExecutor, BorrowAppContext as _, Entity, Task, TestAppContext,
    VisualTestContext,
};
use http_client::{AsyncBody, FakeHttpClient, Method, Response};
use settings::{Settings as _, SettingsStore, ZenithSettingsContent, ZenithSyncSettingsContent};
use tempfile::TempDir;
use workspace::{AppState, MultiWorkspace, Workspace};

use crate::{
    Envelope, Header, KEY_LEN, Payload, SyncSettings, SyncState,
    backup::{FsError, PrivateFs},
    extensions::host::{ExtensionHost, HostIds, HostStatus, sort_ids},
    github::GIST_FILE,
    keychain::{GITHUB_ENTRY, Keychain, key_entry},
    open, parse_envelope, parse_payload,
    run::machine_tag,
    runtime::{Deps, GlobalSettingsSync, SettingsSync, WallClock, init_with},
    seal,
    status_item::SyncStatusItem,
};

pub const SYNC_ID: &str = "0b1c2d3e-4f50-4162-8394-a5b6c7d8e9f0";
pub const STATE: &str = r#"{"gist_id":"aa5a315d61ae9438b18d","sync_id":"0b1c2d3e-4f50-4162-8394-a5b6c7d8e9f0","login":"octo-cat","user_id":583231,"generation_seen":3}"#;
pub const TOKEN: &str = "gho_SECRET";
pub const LOGIN: &str = "octo-cat";
pub const USER_ID: u64 = 583231;
pub const KEY: [u8; KEY_LEN] = [7u8; KEY_LEN];
/// A 200 body for `GET /user`.
pub const USER: &str = r#"{"login":"octo-cat","id":583231}"#;

/// The events of the plan's rows: state read, token read, `GET /user`, key read, token delete.
pub const S: &str = "read state.json";
pub const T: &str = "read zenith-settings-sync:github";
pub const U: &str = "GET https://api.github.com/user";
pub const K: &str = "read zenith-settings-sync:key:0b1c2d3e-4f50-4162-8394-a5b6c7d8e9f0";
pub const D: &str = "delete zenith-settings-sync:github";
pub const X: &str = "delete zenith-settings-sync:key:0b1c2d3e-4f50-4162-8394-a5b6c7d8e9f0";
/// The gist requests of a run: fetch (and fresh check) and write.
pub const G: &str = "GET https://api.github.com/gists/aa5a315d61ae9438b18d";
pub const P: &str = "PATCH https://api.github.com/gists/aa5a315d61ae9438b18d";
/// The id of the one gist the fake serves; a `POST /gists` makes this gist too.
pub const GIST_ID: &str = "aa5a315d61ae9438b18d";

#[derive(Clone, Default)]
pub struct EventLog(Arc<Mutex<Vec<String>>>);

impl EventLog {
    fn push(&self, event: String) {
        self.0.lock().expect("lock").push(event);
    }

    pub fn entries(&self) -> Vec<String> {
        self.0.lock().expect("lock").clone()
    }
}

/// An in-memory Keychain: the entries of `keychain.rs`'s test fake, plus the event log and a
/// one-shot "the next read never answers".
pub struct FakeKeychain {
    log: EventLog,
    /// By (entry, account): the real Keychain keeps one item per server and account. `put` and
    /// `write` replace what the entry held (one item); only `write_new` adds a second account.
    entries: Arc<Mutex<BTreeMap<(String, String), Vec<u8>>>>,
    /// The next add-only write waits for `release_writes` (one-shot), then lands.
    hold: Mutex<Hold>,
    hang_next_read: Mutex<bool>,
    /// The next read of this entry never answers (one-shot, by entry name).
    hang_read_of: Mutex<Option<String>>,
    fail_next_read: Mutex<bool>,
    /// The next `write` or `write_new` fails (one-shot); the entry is left as it was.
    fail_next_write: Mutex<bool>,
    /// Another program adds this entry (key, account, secret) just before the next add-only write.
    plant_before_write: Mutex<Option<(String, String, Vec<u8>)>>,
}

/// The state of the one-shot "the next add-only write waits".
#[derive(Default)]
struct Hold {
    armed: bool,
    release: Option<futures::channel::oneshot::Sender<()>>,
}

impl FakeKeychain {
    /// The next add-only write (`write_new`) does not answer until `release_writes`; it lands then.
    /// Never released, it never answers (the caller's own timeout ends it).
    pub fn hold_next_write(&self) {
        self.hold.lock().expect("lock").armed = true;
    }

    /// Lets the held write land and answer.
    pub fn release_writes(&self) {
        if let Some(release) = self.hold.lock().expect("lock").release.take() {
            release.send(()).ok();
        }
    }

    pub fn put(&self, key: &str, account: &str, secret: &[u8]) {
        let mut entries = self.entries.lock().expect("lock");
        entries.retain(|(entry, _), _| entry != key);
        entries.insert((key.into(), account.into()), secret.to_vec());
    }

    /// The first item of the entry (by account), as a read returns one of them.
    pub fn get(&self, key: &str) -> Option<(String, Vec<u8>)> {
        self.entries
            .lock()
            .expect("lock")
            .iter()
            .find(|((entry, _), _)| entry == key)
            .map(|((_, account), secret)| (account.clone(), secret.clone()))
    }

    /// Every item of the entry, by account.
    pub fn items(&self, key: &str) -> Vec<(String, Vec<u8>)> {
        self.entries
            .lock()
            .expect("lock")
            .iter()
            .filter(|((entry, _), _)| entry == key)
            .map(|((_, account), secret)| (account.clone(), secret.clone()))
            .collect()
    }

    pub fn hang_next_read(&self) {
        *self.hang_next_read.lock().expect("lock") = true;
    }

    /// The next read of `entry` (and only that entry) never answers.
    pub fn hang_read_of(&self, entry: &str) {
        *self.hang_read_of.lock().expect("lock") = Some(entry.to_owned());
    }

    /// The next read fails with an OS-looking text that must never surface.
    pub fn fail_next_read(&self) {
        *self.fail_next_read.lock().expect("lock") = true;
    }

    /// The next write fails with an OS-looking text that must never surface.
    pub fn fail_next_write(&self) {
        *self.fail_next_write.lock().expect("lock") = true;
    }

    /// `entry` appears (under `account`) right before the next add-only write, as if another
    /// program wrote it between the delete and the write.
    pub fn plant_before_write(&self, entry: &str, account: &str, secret: &[u8]) {
        *self.plant_before_write.lock().expect("lock") =
            Some((entry.to_owned(), account.to_owned(), secret.to_vec()));
    }
}

impl FakeKeychain {
    fn write_fails(&self) -> bool {
        std::mem::take(&mut *self.fail_next_write.lock().expect("lock"))
    }
}

impl Keychain for FakeKeychain {
    fn read(&self, key: &str, cx: &App) -> Task<gpui::Result<Option<(String, Vec<u8>)>>> {
        self.log.push(format!("read {key}"));
        let hang = std::mem::take(&mut *self.hang_next_read.lock().expect("lock"));
        let hang_this = {
            let mut target = self.hang_read_of.lock().expect("lock");
            if target.as_deref() == Some(key) {
                target.take();
                true
            } else {
                false
            }
        };
        if hang || hang_this {
            return cx.background_spawn(futures::future::pending());
        }
        if std::mem::take(&mut *self.fail_next_read.lock().expect("lock")) {
            return Task::ready(Err(
                std::io::Error::other("OSStatus -25308 for gho_SECRET").into()
            ));
        }
        Task::ready(Ok(self.get(key)))
    }

    fn write(&self, key: &str, account: &str, secret: &[u8], _: &App) -> Task<gpui::Result<()>> {
        self.log.push(format!("write {key}"));
        if self.write_fails() {
            return Task::ready(Err(std::io::Error::other("OSStatus -25293").into()));
        }
        self.put(key, account, secret);
        Task::ready(Ok(()))
    }

    fn write_new(
        &self,
        key: &str,
        account: &str,
        secret: &[u8],
        cx: &App,
    ) -> Task<gpui::Result<bool>> {
        self.log.push(format!("write {key}"));
        {
            let mut hold = self.hold.lock().expect("lock");
            if std::mem::take(&mut hold.armed) {
                let (release, released) = futures::channel::oneshot::channel();
                hold.release = Some(release);
                let entries = self.entries.clone();
                let slot = (key.to_owned(), account.to_owned());
                let secret = secret.to_vec();
                return cx.background_spawn(async move {
                    released.await.ok();
                    entries.lock().expect("lock").insert(slot, secret);
                    Ok(true)
                });
            }
        }
        if self.write_fails() {
            return Task::ready(Err(std::io::Error::other("OSStatus -25293").into()));
        }
        let planted = self.plant_before_write.lock().expect("lock").take();
        let mut entries = self.entries.lock().expect("lock");
        if let Some((entry, account, secret)) = planted {
            entries.insert((entry, account), secret);
        }
        // The clash is the same entry under the same account; another account is added next to it.
        let slot = (key.to_owned(), account.to_owned());
        if entries.contains_key(&slot) {
            return Task::ready(Ok(false));
        }
        entries.insert(slot, secret.to_vec());
        Task::ready(Ok(true))
    }

    fn delete(&self, key: &str, _: &App) -> Task<gpui::Result<()>> {
        self.log.push(format!("delete {key}"));
        let mut entries = self.entries.lock().expect("lock");
        let before = entries.len();
        entries.retain(|(entry, _), _| entry != key);
        Task::ready(if entries.len() < before {
            Ok(())
        } else {
            Err(std::io::Error::other("item not found").into())
        })
    }
}

/// `PrivateFs` over a `Mutex`: `MemFs` uses a `RefCell` and cannot cross threads.
pub struct MemStateFs {
    log: EventLog,
    files: Mutex<HashMap<PathBuf, Vec<u8>>>,
    fail_next_read: Mutex<bool>,
}

impl MemStateFs {
    pub fn put(&self, path: &Path, bytes: &[u8]) {
        self.files
            .lock()
            .expect("lock")
            .insert(path.to_path_buf(), bytes.to_vec());
    }

    pub fn get(&self, path: &Path) -> Option<Vec<u8>> {
        self.files.lock().expect("lock").get(path).cloned()
    }

    /// Every stored path below `prefix`, sorted.
    pub fn paths_under(&self, prefix: &Path) -> Vec<PathBuf> {
        let mut paths: Vec<PathBuf> = self
            .files
            .lock()
            .expect("lock")
            .keys()
            .filter(|path| path.starts_with(prefix))
            .cloned()
            .collect();
        paths.sort();
        paths
    }

    /// The next read fails with a permission error.
    pub fn fail_next_read(&self) {
        *self.fail_next_read.lock().expect("lock") = true;
    }
}

impl PrivateFs for MemStateFs {
    fn create_dir_private(&self, _: &Path) -> Result<(), FsError> {
        Ok(())
    }

    fn write_private(&self, path: &Path, bytes: &[u8]) -> Result<(), FsError> {
        self.put(path, bytes);
        Ok(())
    }

    fn list_dir(&self, _: &Path) -> Result<Vec<String>, FsError> {
        Ok(Vec::new())
    }

    /// Removes the path and everything below it (a missing path is fine, like the disk one).
    fn remove_dir_all(&self, path: &Path) -> Result<(), FsError> {
        self.files
            .lock()
            .expect("lock")
            .retain(|stored, _| !stored.starts_with(path));
        Ok(())
    }

    fn read_private(&self, path: &Path, max: usize) -> Result<Option<Vec<u8>>, FsError> {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("?");
        self.log.push(format!("read {name}"));
        if std::mem::take(&mut *self.fail_next_read.lock().expect("lock")) {
            return Err(FsError(std::io::ErrorKind::PermissionDenied));
        }
        Ok(self.get(path).map(|mut bytes| {
            bytes.truncate(max.saturating_add(1));
            bytes
        }))
    }
}

#[derive(Clone)]
pub enum Answer {
    Respond {
        status: u16,
        headers: Vec<(&'static str, &'static str)>,
        body: &'static str,
    },
    /// A 200 with a body built at run time.
    Json(String),
    /// The transport fails; the text must never reach a status.
    Down,
}

impl Answer {
    pub fn status(status: u16) -> Self {
        Self::Respond {
            status,
            headers: Vec::new(),
            body: "",
        }
    }

    /// A 200 with this body.
    pub fn json(body: String) -> Self {
        Self::Json(body)
    }

    /// A 200 with this `GET /user` body.
    pub fn user(body: &'static str) -> Self {
        Self::Respond {
            status: 200,
            headers: Vec::new(),
            body,
        }
    }
}

/// Counts the requests a fake HTTP client served and queues its answers; once the queue is
/// empty every `GET /user` answers 200 with the fixture login.
#[derive(Clone)]
pub struct HttpTap {
    count: Arc<AtomicUsize>,
    queue: Arc<Mutex<VecDeque<Answer>>>,
}

impl HttpTap {
    pub fn count(&self) -> usize {
        self.count.load(Ordering::SeqCst)
    }

    pub fn queue(&self, answer: Answer) {
        self.queue.lock().expect("lock").push_back(answer);
    }
}

/// The gist the fake GitHub serves when no answer is queued: one secret file holding an envelope.
#[derive(Clone)]
pub struct FakeGist(Arc<Mutex<GistState>>);

struct GistState {
    /// The stored envelope text.
    content: String,
    /// The login that owns the gist.
    owner: String,
    /// One is stored after each normal GET (another machine writing).
    others: VecDeque<String>,
    patch_fault: Option<(Answer, bool)>,
    get_fault: Option<Answer>,
    patch_faulted: bool,
    /// The next PATCH answers this long after it was sent (on the executor clock).
    patch_delay: Option<Duration>,
    /// The next GET of the gist answers this long after it was sent.
    get_delay: Option<Duration>,
    /// GETs that go by before `get_delay` applies.
    get_skip: usize,
    /// The next `POST /gists` answers this long after it was sent, whatever answers it.
    post_delay: Option<Duration>,
    /// The body of every `POST /gists` served, in order.
    posted: Vec<Vec<u8>>,
}

impl FakeGist {
    fn doc(owner: &str, content: &str) -> String {
        serde_json::json!({
            "id": GIST_ID,
            "owner": { "login": owner },
            "public": false,
            "files": { GIST_FILE: { "content": content } },
        })
        .to_string()
    }

    fn store(state: &mut GistState, request_body: &[u8]) {
        let content = serde_json::from_slice::<serde_json::Value>(request_body)
            .ok()
            .and_then(|body| {
                body.pointer(&format!("/files/{GIST_FILE}/content"))
                    .and_then(|content| content.as_str().map(str::to_owned))
            });
        if let Some(content) = content {
            state.content = content;
        }
    }

    /// The delay of this request, if it is the one that was slowed.
    fn take_delay(&self, method: &Method) -> Option<Duration> {
        let mut state = self.0.lock().expect("lock");
        if method.as_str() == "PATCH" {
            state.patch_delay.take()
        } else if state.get_skip > 0 {
            state.get_skip -= 1;
            None
        } else {
            state.get_delay.take()
        }
    }

    fn handle(&self, method: &Method, request_body: &[u8]) -> Answer {
        let mut state = self.0.lock().expect("lock");
        if method.as_str() == "POST" {
            // `POST /gists`: the gist is created holding the sent file, owned by the login.
            state.posted.push(request_body.to_vec());
            Self::store(&mut state, request_body);
            return Answer::json(Self::doc(&state.owner, &state.content));
        }
        if method.as_str() == "PATCH" {
            if let Some((answer, stored)) = state.patch_fault.take() {
                if stored {
                    Self::store(&mut state, request_body);
                }
                state.patch_faulted = true;
                return answer;
            }
            Self::store(&mut state, request_body);
            return Answer::json(Self::doc(&state.owner, &state.content));
        }
        if state.patch_faulted
            && let Some(answer) = state.get_fault.take()
        {
            return answer;
        }
        let served = Self::doc(&state.owner, &state.content);
        if let Some(next) = state.others.pop_front() {
            state.content = next;
        }
        Answer::json(served)
    }
}

/// The wall clock starts at 2026-12-15 12:29:00 and moves with the executor's clock.
pub struct FakeWallClock {
    start: NaiveDateTime,
    origin: Instant,
    executor: BackgroundExecutor,
}

impl WallClock for FakeWallClock {
    fn now(&self) -> NaiveDateTime {
        let elapsed = self.executor.now().saturating_duration_since(self.origin);
        self.start + TimeDelta::from_std(elapsed).unwrap_or_default()
    }

    fn utc(&self) -> DateTime<Utc> {
        self.now().and_utc()
    }
}

/// Every fake wired into one `Deps`.
pub struct World {
    pub log: EventLog,
    pub keychain: Arc<FakeKeychain>,
    pub fs: Arc<MemStateFs>,
    pub http: HttpTap,
    pub gist: FakeGist,
    /// The fake that produces watcher events (`World::watched`); files stay on the real disk.
    pub watch_fs: Option<Arc<FakeFs>>,
    /// The settings folder of a run: `dir/config`.
    pub dir: TempDir,
    pub config: PathBuf,
    pub deps: Deps,
}

impl World {
    pub fn new(cx: &TestAppContext) -> Self {
        let log = EventLog::default();
        let keychain = Arc::new(FakeKeychain {
            log: log.clone(),
            entries: Arc::default(),
            hold: Mutex::default(),
            hang_next_read: Mutex::default(),
            hang_read_of: Mutex::default(),
            fail_next_read: Mutex::default(),
            fail_next_write: Mutex::default(),
            plant_before_write: Mutex::default(),
        });
        let fs = Arc::new(MemStateFs {
            log: log.clone(),
            files: Mutex::default(),
            fail_next_read: Mutex::default(),
        });
        let http = HttpTap {
            count: Arc::default(),
            queue: Arc::default(),
        };
        let gist = FakeGist(Arc::new(Mutex::new(GistState {
            content: remote(&[], 3)
                .to_bytes()
                .ok()
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .unwrap_or_default(),
            owner: LOGIN.to_owned(),
            others: VecDeque::new(),
            patch_fault: None,
            get_fault: None,
            patch_faulted: false,
            patch_delay: None,
            get_delay: None,
            get_skip: 0,
            post_delay: None,
            posted: Vec::new(),
        })));
        let tap = http.clone();
        let tap_log = log.clone();
        let served = gist.clone();
        let executor = cx.executor();
        let delay_executor = executor.clone();
        let client = FakeHttpClient::create(move |request| {
            tap_log.push(format!("{} {}", request.method(), request.uri()));
            tap.count.fetch_add(1, Ordering::SeqCst);
            let answer = tap.queue.lock().expect("lock").pop_front();
            let method = request.method().clone();
            let on_create = method.as_str() == "POST" && request.uri().path() == "/gists";
            let on_gist = on_create || request.uri().path() == format!("/gists/{GIST_ID}");
            let mut request_body = request.into_body();
            let served = served.clone();
            let post_delay = if on_create {
                served.0.lock().expect("lock").post_delay.take()
            } else {
                None
            };
            let delay = if post_delay.is_some() {
                post_delay
            } else if on_gist && answer.is_none() {
                served.take_delay(&method)
            } else {
                None
            };
            let executor = delay_executor.clone();
            async move {
                if let Some(delay) = delay {
                    executor.timer(delay).await;
                }
                let answer = match answer {
                    None if on_gist => {
                        let mut bytes = Vec::new();
                        request_body.read_to_end(&mut bytes).await.ok();
                        Some(served.handle(&method, &bytes))
                    }
                    answer => answer,
                };
                match answer {
                    Some(Answer::Down) => Err(std::io::Error::other("down").into()),
                    Some(Answer::Json(body)) => Ok(Response::builder()
                        .status(200)
                        .body(AsyncBody::from(body))?),
                    Some(Answer::Respond {
                        status,
                        headers,
                        body,
                    }) => {
                        let mut builder = Response::builder().status(status);
                        for (name, value) in headers {
                            builder = builder.header(name, value);
                        }
                        Ok(builder.body(AsyncBody::from(body.to_owned()))?)
                    }
                    None => Ok(Response::builder()
                        .status(200)
                        .body(AsyncBody::from(format!(
                            r#"{{"login":"{LOGIN}","id":{USER_ID}}}"#
                        )))?),
                }
            }
        });
        let start = NaiveDate::from_ymd_opt(2026, 12, 15)
            .and_then(|date| date.and_hms_opt(12, 29, 0))
            .expect("a valid date");
        let clock = Arc::new(FakeWallClock {
            start,
            origin: executor.now(),
            executor: executor,
        });
        let dir = TempDir::new().expect("temp dir");
        let config = dir.path().join("config");
        std::fs::create_dir(&config).expect("config dir");
        let config = std::fs::canonicalize(config).expect("canonical config dir");
        let deps = Deps {
            http: client,
            keychain: keychain.clone(),
            state_fs: fs.clone(),
            state_dir: PathBuf::from("/settings_sync"),
            clock,
            config_dir: config.clone(),
            machine: machine_tag("abc"),
            watch: None,
        };
        Self {
            log,
            keychain,
            fs,
            http,
            gist,
            watch_fs: None,
            dir,
            config,
            deps,
        }
    }

    /// A world whose `deps.watch` is a `FakeFs` that holds the settings folder. It only produces
    /// events (`emit`); the files themselves stay on the real disk.
    pub async fn watched(cx: &TestAppContext) -> Self {
        let mut world = Self::new(cx);
        let fs = FakeFs::new(cx.executor());
        fs.insert_tree(&world.config, serde_json::json!({})).await;
        world.deps.watch = Some(fs.clone() as Arc<dyn Fs>);
        world.watch_fs = Some(fs);
        world
    }

    /// A watcher event for `rel` below the settings folder.
    pub fn emit(&self, rel: &str, kind: PathEventKind) {
        self.emit_path(&self.config.join(rel), kind);
    }

    /// A watcher event for any path.
    pub fn emit_path(&self, path: &Path, kind: PathEventKind) {
        let fs = self.watch_fs.as_ref().expect("a watched world");
        fs.emit_fs_event(path, Some(kind));
    }

    /// The folders with a live watcher.
    pub fn watched_paths(&self) -> Vec<PathBuf> {
        self.watch_fs
            .as_ref()
            .map(|fs| fs.watched_paths())
            .unwrap_or_default()
    }

    /// The next gist GET (or `POST /gists`) answers `delay` later on the executor clock.
    pub fn slow_next_get(&self, delay: Duration) {
        self.gist.0.lock().expect("lock").get_delay = Some(delay);
    }

    /// The GET after the next `skip` GETs answers `delay` later (a rekey's fresh GET inside the
    /// PATCH step comes after its first one).
    pub fn slow_get_after(&self, skip: usize, delay: Duration) {
        let mut state = self.gist.0.lock().expect("lock");
        state.get_skip = skip;
        state.get_delay = Some(delay);
    }

    /// The next `POST /gists` answers `delay` later, also when an answer is queued for it.
    pub fn slow_next_post(&self, delay: Duration) {
        self.gist.0.lock().expect("lock").post_delay = Some(delay);
    }

    /// The next PATCH answers `delay` later on the executor clock, then is stored.
    pub fn slow_next_patch(&self, delay: Duration) {
        self.gist.0.lock().expect("lock").patch_delay = Some(delay);
    }

    /// Replaces what the gist holds.
    pub fn set_remote(&self, envelope: &Envelope) {
        let bytes = envelope.to_bytes().expect("envelope bytes");
        self.gist.0.lock().expect("lock").content = String::from_utf8(bytes).expect("utf-8");
    }

    /// The gist now belongs to this login (the account was renamed).
    pub fn set_gist_owner(&self, login: &str) {
        self.gist.0.lock().expect("lock").owner = login.to_owned();
    }

    /// Replaces what the gist holds with this text, valid or not.
    pub fn set_remote_text(&self, text: &str) {
        self.gist.0.lock().expect("lock").content = text.to_owned();
    }

    /// After each normal GET of the gist, the next of these is stored.
    pub fn queue_other_writes(&self, envelopes: Vec<Envelope>) {
        self.gist.0.lock().expect("lock").others = envelopes
            .iter()
            .map(|envelope| {
                String::from_utf8(envelope.to_bytes().expect("envelope bytes")).expect("utf-8")
            })
            .collect();
    }

    /// The next PATCH is answered with `answer`; it lands in the gist only if `stored`.
    pub fn fault_next_patch(&self, answer: Answer, stored: bool) {
        self.gist.0.lock().expect("lock").patch_fault = Some((answer, stored));
    }

    /// The first GET after a faulted PATCH gets this answer.
    pub fn fault_get_after_patch(&self, answer: Answer) {
        self.gist.0.lock().expect("lock").get_fault = Some(answer);
    }

    /// The body of every `POST /gists` the fake served, in order.
    pub fn posted_bodies(&self) -> Vec<Vec<u8>> {
        self.gist.0.lock().expect("lock").posted.clone()
    }

    pub fn stored_envelope(&self) -> Envelope {
        let content = self.gist.0.lock().expect("lock").content.clone();
        parse_envelope(content.as_bytes()).expect("stored envelope")
    }

    /// The stored gist, decrypted with `KEY`.
    pub fn stored_payload(&self) -> Payload {
        let plain = open(&KEY, &self.stored_envelope()).expect("opens with KEY");
        parse_payload(&plain).expect("stored payload")
    }

    pub fn config_path(&self, rel: &str) -> PathBuf {
        self.config.join(rel)
    }

    /// Writes a settings file, making its folder.
    pub fn write_config(&self, rel: &str, text: &str) {
        let path = self.config_path(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("folder");
        }
        std::fs::write(path, text).expect("write");
    }

    pub fn read_config(&self, rel: &str) -> Option<String> {
        std::fs::read_to_string(self.config_path(rel)).ok()
    }

    /// The stored `state.json`, parsed.
    pub fn saved_state(&self) -> Option<SyncState> {
        SyncState::from_bytes(&self.fs.get(&self.state_path())?).ok()
    }

    pub fn state_path(&self) -> PathBuf {
        self.deps.state_dir.join("state.json")
    }

    pub fn store_state(&self, text: &str) {
        self.fs.put(&self.state_path(), text.as_bytes());
    }

    pub fn store_token(&self) {
        self.keychain.put(GITHUB_ENTRY, LOGIN, TOKEN.as_bytes());
    }

    pub fn store_key(&self) {
        let entry = key_entry(SYNC_ID).expect("entry");
        self.keychain.put(&entry, SYNC_ID, &KEY);
    }

    /// State, token and key all stored: a machine that finished setup.
    pub fn store_everything(&self) {
        self.store_state(STATE);
        self.store_token();
        self.store_key();
    }

    pub fn events(&self) -> Vec<String> {
        self.log.entries()
    }

    /// A workspace in a window of its own, for toasts. Keeps the settings store that is there.
    pub async fn workspace_window(
        cx: &mut TestAppContext,
    ) -> (Entity<Workspace>, &mut VisualTestContext) {
        let app_state = cx.update(AppState::test);
        cx.update(|cx| workspace::init(app_state.clone(), cx));
        // App notifications live in a process-wide list: another test's must not show here.
        cx.update(crate::dialog::dismiss_setup_continues);
        cx.update(crate::dialog::dismiss_rekey_notes);
        cx.update(crate::dialog::dismiss_signed_out_note);
        let project = project::Project::test(app_state.fs.clone(), [], cx).await;
        let (multi, vcx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi.read_with(vcx, |multi, _| multi.workspace().clone());
        (workspace, vcx)
    }
}

/// An envelope the way another machine seals it: `KEY`, salt `[1; 16]`, 600 000 iterations,
/// payload written at 10:00 by machine `00000000`, extensions `["php"]`.
pub fn remote(files: &[(&str, &str)], generation: u64) -> Envelope {
    remote_with_extensions(files, &["php"], generation)
}

/// `remote` with this extensions list.
pub fn remote_with_extensions(
    files: &[(&str, &str)],
    extensions: &[&str],
    generation: u64,
) -> Envelope {
    let files = files
        .iter()
        .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
        .collect();
    let payload = Payload::build(
        "2026-12-15T10:00:00Z",
        "00000000",
        files,
        extensions.iter().map(|id| (*id).to_owned()).collect(),
    )
    .expect("payload");
    remote_raw(&payload.to_bytes().expect("bytes"), generation)
}

/// These payload bytes, valid or not, sealed the way `remote` does.
pub fn remote_raw(plaintext: &[u8], generation: u64) -> Envelope {
    let header = Header {
        iterations: crate::MIN_ITERATIONS,
        salt: [1u8; crate::SALT_LEN],
        sync_id: SYNC_ID.to_owned(),
        generation,
    };
    seal(&KEY, &header, plaintext).expect("seal")
}

/// An empty payload sealed the way another machine does it for a new gist: the key
/// `derive_key(pass, [1; 16], 600 000)`, this sync id and generation.
pub fn sealed_with(pass: &str, sync_id: &str, generation: u64) -> Envelope {
    sealed_with_salt(pass, [1u8; crate::SALT_LEN], sync_id, generation)
}

/// `sealed_with` under this salt (another Mac that changed the passphrase).
pub fn sealed_with_salt(
    pass: &str,
    salt: [u8; crate::SALT_LEN],
    sync_id: &str,
    generation: u64,
) -> Envelope {
    let key = crate::derive_key(pass, &salt, crate::MIN_ITERATIONS).expect("key");
    let payload = Payload::build(
        "2026-12-15T10:00:00Z",
        "00000000",
        BTreeMap::new(),
        Vec::new(),
    )
    .expect("payload");
    let header = Header {
        iterations: crate::MIN_ITERATIONS,
        salt,
        sync_id: sync_id.to_owned(),
        generation,
    };
    seal(&key, &header, &payload.to_bytes().expect("bytes")).expect("seal")
}

/// `STATE` with these merge bases.
pub fn bases(files: &[(&str, &str)]) -> String {
    let mut state = SyncState::from_bytes(STATE.as_bytes()).expect("state");
    for (path, text) in files {
        state
            .files
            .insert((*path).to_owned(), crate::FileBase::new(text));
    }
    String::from_utf8(state.to_bytes().expect("bytes")).expect("utf-8")
}

/// A settings store with `zenith.sync.enabled` set as given.
pub fn settings(cx: &mut TestAppContext, enabled: bool) {
    cx.update(|cx| {
        let store = SettingsStore::test(cx);
        cx.set_global(store);
        SyncSettings::register(cx);
    });
    configure(cx, Some(enabled), None);
}

/// Sets `zenith.sync.enabled` and `debounce_seconds` in the user settings.
pub fn configure(cx: &mut TestAppContext, enabled: Option<bool>, debounce: Option<u64>) {
    cx.update(|cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                content.zenith = Some(ZenithSettingsContent {
                    sync: Some(ZenithSyncSettingsContent {
                        enabled,
                        debounce_seconds: debounce,
                        ..Default::default()
                    }),
                    ..Default::default()
                });
            });
        });
    });
    cx.run_until_parked();
}

/// Sync on, with `change` applied to the `zenith.sync` settings (a kind switched off, say).
pub fn configure_with(
    cx: &mut TestAppContext,
    change: impl FnOnce(&mut ZenithSyncSettingsContent),
) {
    cx.update(|cx| {
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |content| {
                let mut sync = ZenithSyncSettingsContent {
                    enabled: Some(true),
                    ..Default::default()
                };
                change(&mut sync);
                content.zenith = Some(ZenithSettingsContent {
                    sync: Some(sync),
                    ..Default::default()
                });
            });
        });
    });
    cx.run_until_parked();
}

/// Settings plus `init_with`; returns the session entity.
pub fn start(cx: &mut TestAppContext, world: &World, enabled: bool) -> Entity<SettingsSync> {
    settings(cx, enabled);
    cx.update(|cx| init_with(world.deps.clone(), cx));
    session(cx)
}

/// The status icon in a window of its own. Needs `GlobalSettingsSync` (`start`). Sets up the theme
/// and registers `SyncNow`, as `init` does.
pub fn item_window(cx: &mut TestAppContext) -> (Entity<SyncStatusItem>, &mut VisualTestContext) {
    cx.update(|cx| {
        theme_settings::init(theme::LoadThemes::JustBase, cx);
        crate::status_item::init(cx);
    });
    cx.add_window_view(|_, cx| SyncStatusItem::new(cx))
}

pub fn session(cx: &TestAppContext) -> Entity<SettingsSync> {
    cx.read(|cx| cx.global::<GlobalSettingsSync>().0.clone())
}

pub fn tooltip(cx: &TestAppContext, entity: &Entity<SettingsSync>) -> Option<String> {
    entity.read_with(cx, |sync, _| sync.tooltip())
}

/// A FIFO at `path`. `mkfifo` has no safe std API, so a test-only child process makes it.
#[allow(clippy::disallowed_methods)]
pub(crate) fn make_fifo(path: &Path) {
    let made = std::process::Command::new("mkfifo")
        .arg(path)
        .status()
        .unwrap();
    assert!(made.success());
}

/// Every kind of file syncs.
pub(crate) fn all_kinds() -> SyncSettings {
    SyncSettings {
        enabled: true,
        settings: true,
        keymap: true,
        snippets: true,
        themes: true,
        extensions: true,
        debounce: std::time::Duration::from_secs(5),
    }
}

/// Held by every test that shows an app notification: they live in one global list, which a
/// workspace made by another test in the same process would show. A blocking lock, not an async
/// one: the test scheduler forbids parking on another test's guard.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// An extension store for the runtime's rows (56.7b): the index (id -> dev), the operations in
/// flight, and the calls to `install`. Its `install` does not check the id shape, so a row
/// tests the runtime's own filter; `StoreHost::install` does check it (`host/tests.rs`).
#[derive(Default)]
pub struct FakeHost(RefCell<HostState>);

#[derive(Default)]
struct HostState {
    installed: BTreeMap<String, bool>,
    operations: BTreeMap<String, ExtensionOperation>,
    reloading: bool,
    refuse_url: BTreeSet<String>,
    install_calls: Vec<String>,
}

impl FakeHost {
    /// This id is in the index (`dev`: a dev extension).
    pub fn set_installed(&self, id: &str, dev: bool) {
        self.0.borrow_mut().installed.insert(id.to_owned(), dev);
    }

    /// An operation on this id is in flight.
    pub fn set_operation(&self, id: &str, operation: ExtensionOperation) {
        self.0
            .borrow_mut()
            .operations
            .insert(id.to_owned(), operation);
    }

    /// While set, `local` answers `None`, like a store still loading its index.
    pub fn set_reloading(&self, reloading: bool) {
        self.0.borrow_mut().reloading = reloading;
    }

    /// `install` of this id starts nothing (its download address cannot be built).
    pub fn refuse_url(&self, id: &str) {
        self.0.borrow_mut().refuse_url.insert(id.to_owned());
    }

    /// The ids `install` was called with, in order.
    pub fn calls(&self) -> Vec<String> {
        self.0.borrow().install_calls.clone()
    }

    /// The install of this id ends: with `ok` it is in the index, else it is not.
    pub fn finish(&self, id: &str, ok: bool) {
        let mut state = self.0.borrow_mut();
        state.operations.remove(id);
        if ok {
            state.installed.insert(id.to_owned(), false);
        }
    }
}

impl ExtensionHost for FakeHost {
    fn local(&self, _cx: &App) -> Option<HostIds> {
        let state = self.0.borrow();
        if state.reloading {
            return None;
        }
        Some(sort_ids(
            state.installed.iter().map(|(id, dev)| (id.as_str(), *dev)),
            state
                .operations
                .iter()
                .map(|(id, operation)| (id.as_str(), *operation)),
        ))
    }

    fn status(&self, id: &str, _cx: &App) -> HostStatus {
        let state = self.0.borrow();
        if state.operations.contains_key(id) {
            HostStatus::Busy
        } else if state.installed.contains_key(id) {
            HostStatus::Installed
        } else {
            HostStatus::NotInstalled
        }
    }

    fn install(&self, id: &str, _cx: &mut App) -> bool {
        let mut state = self.0.borrow_mut();
        state.install_calls.push(id.to_owned());
        if state.refuse_url.contains(id) {
            return false;
        }
        state
            .operations
            .insert(id.to_owned(), ExtensionOperation::Install);
        true
    }
}
