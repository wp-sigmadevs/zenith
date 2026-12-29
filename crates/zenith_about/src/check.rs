//! UI-13 chunk 13.3: the update check. One `Updater` per app owns the state the About window
//! draws, the cached pick, the schedule and the "toast once per version" memory. The only
//! network call is `GET FEED_URL`; every byte that comes back is untrusted (plan §6b). When
//! GitHub limits a check the user started, `fallback` asks the public release pages instead.

use std::{
    collections::HashSet,
    sync::Arc,
    time::{Duration, Instant},
};

use client::Client;
use db::kvp::KeyValueStore;
use futures::{AsyncReadExt as _, FutureExt as _, StreamExt as _, select_biased};
use gpui::{
    App, AppContext as _, BackgroundExecutor, Context, DismissEvent, Entity, Global, Subscription,
    Task,
};
use http_client::{
    AsyncBody, HttpClient, HttpRequestExt as _, Method, RedirectPolicy, Request, StatusCode,
    http::HeaderMap,
};
use settings::{RegisterSetting, Settings, SettingsStore};
use ui::{Color, IconName};
use util::ResultExt as _;
use workspace::notifications::{
    NotificationId, dismiss_app_notification, show_app_notification,
    simple_message_notification::MessageNotification,
};

use crate::fallback;
use crate::feed::{self, Arch, Release};
use crate::install::{self, Job, Reason, Runner, Step};
use crate::schedule;

const KEY_LAST_CHECK: &str = "zenith-updates-last-check";
const KEY_ETAG: &str = "zenith-updates-etag";
const KEY_LATEST: &str = "zenith-updates-latest";
/// The whole request, response body included.
const TIMEOUT: Duration = Duration::from_secs(15);
/// The longest single sleep of the schedule.
const MAX_SLEEP: Duration = Duration::from_secs(15 * 60);
/// An ETag longer than this is not stored or sent.
const MAX_ETAG: usize = 256;

/// `zenith.updates`.
#[derive(Clone, Copy, RegisterSetting)]
pub struct UpdateSettings {
    pub check_automatically: bool,
    /// The user's own value; `None` when unset (see `effective_beta`).
    pub beta: Option<bool>,
}

/// Unset means "offer betas" only while running a pre-release, so a beta build keeps seeing
/// newer betas; an explicit value always wins.
pub(crate) fn effective_beta(setting: Option<bool>, current: Option<&semver::Version>) -> bool {
    setting.unwrap_or_else(|| current.is_some_and(|version| !version.pre.is_empty()))
}

impl Settings for UpdateSettings {
    fn from_settings(content: &settings::SettingsContent) -> Self {
        let updates = content
            .zenith
            .as_ref()
            .and_then(|zenith| zenith.updates.as_ref());
        Self {
            check_automatically: updates
                .and_then(|updates| updates.check_automatically)
                .unwrap_or(true),
            beta: updates.and_then(|updates| updates.beta),
        }
    }
}

/// Why a check failed. The About card says which, in words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Failed {
    /// Connection error, timeout or a body that never finished.
    Offline,
    Limited,
    /// A 403 that carries nothing of GitHub's: something in between refused the request.
    Blocked,
    /// Any other status (redirects included), a bad body or a missing cache.
    Unexpected,
}

impl Failed {
    pub(crate) fn message(self) -> &'static str {
        match self {
            Failed::Offline => "You appear to be offline. Nothing was changed.",
            Failed::Limited => "GitHub is limiting requests. Try again later. Nothing was changed.",
            Failed::Blocked => {
                "The request was refused, probably by a proxy or firewall. Nothing was changed."
            }
            Failed::Unexpected => "GitHub answered with something unexpected. Nothing was changed.",
        }
    }
}

#[derive(Debug)]
pub(crate) enum Fetched {
    Body {
        body: Vec<u8>,
        etag: Option<String>,
    },
    NotModified,
    /// `reset` is the raw `x-ratelimit-reset` (unix seconds), `retry_after` the raw seconds of
    /// `retry-after`; neither is clamped yet.
    RateLimited {
        reset: Option<u64>,
        retry_after: Option<u64>,
    },
}

/// What a 403 or 429 means. GitHub marks its own answers with headers; a 403 with none of them
/// came from something in between. The headers are untrusted: a junk number counts as absent.
fn refusal(status: StatusCode, headers: &HeaderMap) -> Result<Fetched, Failed> {
    let number = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<u64>().ok())
    };
    let mut reset = number("x-ratelimit-reset");
    let retry_after = number("retry-after");
    // Requests left over: a secondary limit (403 or 429), and the reset belongs to another window.
    if number("x-ratelimit-remaining").is_some_and(|left| left > 0) {
        reset = None;
    }
    if status == StatusCode::FORBIDDEN {
        let limiter = [
            "x-ratelimit-limit",
            "x-ratelimit-remaining",
            "x-ratelimit-reset",
        ]
        .iter()
        .any(|name| headers.contains_key(*name));
        if !limiter {
            if !headers.contains_key("x-github-request-id") {
                return Err(Failed::Blocked);
            }
            if retry_after.is_none() {
                return Err(Failed::Unexpected);
            }
        }
    }
    Ok(Fetched::RateLimited { reset, retry_after })
}

/// `GET FEED_URL`. Redirects are not followed and any 3xx is an error; the body is capped at
/// `MAX_BODY + 1` bytes while it is read; `TIMEOUT` covers the body too.
pub(crate) async fn fetch(
    http: Arc<dyn HttpClient>,
    version: &str,
    etag: Option<&str>,
    executor: &BackgroundExecutor,
) -> Result<Fetched, Failed> {
    let request = Request::builder()
        .method(Method::GET)
        .uri(feed::FEED_URL)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", format!("Zenith/{version}"))
        .header("X-GitHub-Api-Version", "2022-11-28")
        .follow_redirects(RedirectPolicy::NoFollow)
        .when_some(etag.filter(|e| valid_etag(e)), |request, etag| {
            request.header("If-None-Match", etag)
        })
        .body(AsyncBody::empty())
        .map_err(|error| {
            log::warn!("update check: bad request: {error}");
            Failed::Unexpected
        })?;
    let exchange = async {
        let response = http.send(request).await.map_err(|error| {
            log::warn!("update check: request failed: {error:#}");
            Failed::Offline
        })?;
        let status = response.status();
        match status {
            StatusCode::NOT_MODIFIED => return Ok(Fetched::NotModified),
            StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS => {
                return refusal(status, response.headers()).inspect_err(|_| {
                    log::warn!("update check: GitHub answered {status}");
                });
            }
            StatusCode::OK => {}
            // Every 3xx lands here: redirects are never followed.
            _ => {
                log::warn!("update check: GitHub answered {status}");
                return Err(Failed::Unexpected);
            }
        }
        let etag = response
            .headers()
            .get("etag")
            .and_then(|value| value.to_str().ok())
            .filter(|etag| valid_etag(etag))
            .map(str::to_string);
        let mut body = Vec::new();
        response
            .into_body()
            .take(feed::MAX_BODY as u64 + 1)
            .read_to_end(&mut body)
            .await
            .map_err(|error| {
                log::warn!("update check: reading the answer failed: {error}");
                Failed::Offline
            })?;
        if body.len() > feed::MAX_BODY {
            log::warn!(
                "update check: the answer is larger than {} bytes",
                feed::MAX_BODY
            );
            return Err(Failed::Unexpected);
        }
        Ok(Fetched::Body { body, etag })
    };
    select_biased! {
        result = exchange.fuse() => result,
        _ = executor.timer(TIMEOUT).fuse() => {
            log::warn!("update check: timed out");
            Err(Failed::Offline)
        }
    }
}

/// An ETag we are willing to store and send back: short, visible ASCII.
fn valid_etag(etag: &str) -> bool {
    !etag.is_empty()
        && etag.len() <= MAX_ETAG
        && etag.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum UpdateState {
    Idle {
        last: Option<u64>,
    },
    /// No release version is stamped in: nothing to compare against.
    DevBuild,
    Checking,
    UpToDate {
        at: u64,
    },
    Available(Release),
    Failed(Failed),
    /// 13.5: the download, the checks and the copy into the running app.
    Installing {
        release: Release,
        step: Step,
    },
    /// Installed; the running app is still the old one until the restart.
    Ready(semver::Version),
    InstallFailed {
        release: Release,
        reason: Reason,
    },
}

impl UpdateState {
    /// An install is running or done: nothing else may replace this state.
    fn is_install(&self) -> bool {
        matches!(self, Self::Installing { .. } | Self::Ready(_))
    }
}

pub struct Updater {
    pub(crate) version: &'static str,
    /// The processor of this Mac: which file of a release is for it.
    pub(crate) arch: Arch,
    /// `None` for a development build.
    current: Option<semver::Version>,
    /// Tests inject one; otherwise the app's client is used.
    http: Option<Arc<dyn HttpClient>>,
    pub(crate) state: UpdateState,
    /// The last pick, already through the same rules as `feed::pick`.
    cached: Option<Release>,
    etag: Option<String>,
    last_check: Option<u64>,
    last_attempt: Option<u64>,
    /// Absolute unix seconds, already clamped.
    pub(crate) rate_limited_until: Option<u64>,
    toasted: HashSet<semver::Version>,
    beta: bool,
    auto: bool,
    /// `Some` only in tests: a fake unix time at `started` that moves with the executor's clock.
    /// Otherwise the wall clock, which keeps counting while the Mac sleeps (the executor's does
    /// not).
    epoch: Option<u64>,
    started: Instant,
    executor: BackgroundExecutor,
    /// The check in flight; dropping it cancels the request.
    pub(crate) task: Option<Task<()>>,
    /// The install in flight; dropping it cancels the download and removes the temp dir.
    pub(crate) install: Option<Task<()>>,
    /// Tests inject one; otherwise the system's `hdiutil`, `codesign` and upstream's installer.
    runner: Option<Arc<dyn Runner>>,
    pub(crate) team_id: Option<&'static str>,
    schedule: Option<Task<()>>,
    #[cfg(test)]
    pub(crate) ticks: usize,
    _settings: Subscription,
}

/// Id of the "update available" toast, one per version.
pub(crate) struct UpdateAvailable;

struct GlobalUpdater(Entity<Updater>);

impl Global for GlobalUpdater {}

impl Updater {
    pub(crate) fn try_global(cx: &App) -> Option<Entity<Self>> {
        cx.try_global::<GlobalUpdater>().map(|g| g.0.clone())
    }

    /// The app's updater, made on first use with the real clock and the app's HTTP client.
    pub(crate) fn global_or_init(version: &'static str, cx: &mut App) -> Entity<Self> {
        match Self::try_global(cx) {
            Some(updater) => updater,
            None => Self::init(version, None, None, cx),
        }
    }

    /// `epoch`: tests pass a fake unix time that moves with the executor clock; `None` is the
    /// wall clock. `http`: `None` uses the app's client.
    pub(crate) fn init(
        version: &'static str,
        http: Option<Arc<dyn HttpClient>>,
        epoch: Option<u64>,
        cx: &mut App,
    ) -> Entity<Self> {
        Self::init_for(version, http, epoch, Arch::of_this_mac(), cx)
    }

    /// `init` for a given processor.
    pub(crate) fn init_for(
        version: &'static str,
        http: Option<Arc<dyn HttpClient>>,
        epoch: Option<u64>,
        arch: Arch,
        cx: &mut App,
    ) -> Entity<Self> {
        let updater = cx.new(|cx| Self::new(version, http, epoch, arch, cx));
        cx.set_global(GlobalUpdater(updater.clone()));
        updater
    }

    fn new(
        version: &'static str,
        http: Option<Arc<dyn HttpClient>>,
        epoch: Option<u64>,
        arch: Arch,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = UpdateSettings::get_global(cx);
        let current = crate::release_version(version);
        let mut this = Self {
            version,
            arch,
            http,
            state: UpdateState::DevBuild,
            cached: None,
            etag: None,
            last_check: None,
            last_attempt: None,
            rate_limited_until: None,
            toasted: HashSet::new(),
            beta: effective_beta(settings.beta, current.as_ref()),
            auto: settings.check_automatically,
            current,
            epoch,
            started: cx.background_executor().now(),
            executor: cx.background_executor().clone(),
            task: None,
            install: None,
            runner: None,
            team_id: install::TEAM_ID,
            schedule: None,
            #[cfg(test)]
            ticks: 0,
            _settings: cx.observe_global::<SettingsStore>(Self::settings_changed),
        };
        this.load(cx);
        this.start_schedule(cx);
        this
    }

    /// Reads the three keys. The cached pick goes through the rules of `pick` again; without a
    /// valid pick the ETag is dropped too, or a 304 would have nothing to answer with.
    fn load(&mut self, cx: &App) {
        self.state = if self.current.is_some() {
            UpdateState::Idle { last: None }
        } else {
            UpdateState::DevBuild
        };
        let db = KeyValueStore::global(cx);
        let read = |key| db.read_kvp(key).log_err().flatten();
        self.last_check = read(KEY_LAST_CHECK).and_then(|value| value.parse().ok());
        self.last_attempt = self.last_check;
        self.cached =
            read(KEY_LATEST).and_then(|json| feed::parse_cached(&json, self.beta, self.arch));
        self.etag = read(KEY_ETAG).filter(|etag| valid_etag(etag) && self.cached.is_some());
        if let UpdateState::Idle { last } = &mut self.state {
            *last = self.last_check;
        }
    }

    fn persist(&self, key: &'static str, value: Option<String>, cx: &App) {
        let db = KeyValueStore::global(cx);
        db::write_and_log(cx, move || async move {
            match value {
                Some(value) => db.write_kvp(key.to_string(), value).await,
                None => db.delete_kvp(key.to_string()).await,
            }
        });
    }

    /// The pick and its ETag, in an order a crash cannot turn into a new ETag over an old pick:
    /// the ETag goes first when it is removed and last when it is written.
    fn persist_pick(&self, latest: Option<String>, etag: Option<String>, cx: &App) {
        let db = KeyValueStore::global(cx);
        db::write_and_log(cx, move || async move {
            if etag.is_none() {
                db.delete_kvp(KEY_ETAG.to_string()).await?;
            }
            match latest {
                Some(latest) => db.write_kvp(KEY_LATEST.to_string(), latest).await?,
                None => db.delete_kvp(KEY_LATEST.to_string()).await?,
            }
            if let Some(etag) = etag {
                db.write_kvp(KEY_ETAG.to_string(), etag).await?;
            }
            Ok(())
        });
    }

    pub(crate) fn now(&self) -> u64 {
        match self.epoch {
            Some(epoch) => {
                epoch.saturating_add(self.executor.now().duration_since(self.started).as_secs())
            }
            None => unix_now(),
        }
    }

    /// The Check button, the palette action and the toast's link: always allowed.
    pub(crate) fn check_manual(&mut self, cx: &mut Context<Self>) {
        self.start_check(true, cx);
    }

    fn start_check(&mut self, manual: bool, cx: &mut Context<Self>) {
        // An install in progress, or one waiting for its restart, keeps the card.
        if self.state.is_install() {
            return;
        }
        let Some(current) = self.current.clone() else {
            if manual {
                self.state = UpdateState::DevBuild;
                cx.notify();
            }
            return;
        };
        if manual {
            if self.state == UpdateState::Checking {
                return;
            }
            self.state = UpdateState::Checking;
        } else if self.task.is_some() {
            return;
        }
        let http = self
            .http
            .clone()
            .unwrap_or_else(|| Client::global(cx).http_client());
        let (version, etag, executor) = (self.version, self.etag.clone(), self.executor.clone());
        // A changed beta setting drops this task, so the value cannot go stale.
        let (beta, arch) = (self.beta, self.arch);
        self.last_attempt = Some(self.now());
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = fetch(http.clone(), version, etag.as_deref(), &executor).await;
            let found = match &result {
                Ok(Fetched::RateLimited { reset, retry_after }) if manual => {
                    // Before the search, so that a cancelled one keeps the limit.
                    this.update(cx, |this, cx| this.limited(*reset, *retry_after, cx))
                        .ok();
                    fallback::find(&http, version, beta, arch, &current, &executor).await
                }
                _ => None,
            };
            this.update(cx, |this, cx| this.finish(manual, result, found, cx))
                .ok();
        }));
        cx.notify();
    }

    /// `found`: what the release pages said, when the API is limited and they were asked.
    fn finish(
        &mut self,
        manual: bool,
        result: Result<Fetched, Failed>,
        found: Option<feed::Outcome>,
        cx: &mut Context<Self>,
    ) {
        self.task = None;
        let now = self.now();
        match result {
            Ok(Fetched::Body { body, etag }) => match feed::pick(&body, self.beta, self.arch) {
                Ok(best) => {
                    // An ETag only helps while there is a pick to answer a 304 with.
                    self.etag = etag.filter(|_| best.is_some());
                    self.cached = best;
                    let latest = self.cached.as_ref().map(|r| feed::cache_json(r, self.beta));
                    self.persist_pick(latest, self.etag.clone(), cx);
                    self.succeeded(manual, now, cx);
                }
                Err(error) => {
                    log::warn!("update check: unusable answer: {error:#}");
                    self.failed(manual, Failed::Unexpected, cx);
                }
            },
            Ok(Fetched::NotModified) if self.cached.is_some() => self.succeeded(manual, now, cx),
            Ok(Fetched::NotModified) => {
                // Nothing to reuse: forget the ETag so the next check gets a full answer.
                self.etag = None;
                self.persist_pick(None, None, cx);
                self.failed(manual, Failed::Unexpected, cx);
            }
            Ok(Fetched::RateLimited { reset, retry_after }) => {
                // A manual check stored it before it searched.
                if !manual {
                    self.limited(reset, retry_after, cx);
                }
                match found {
                    // Not cached: the stored pick and ETag belong to the API's own answers.
                    Some(outcome) => self.show(manual, now, outcome, cx),
                    None => self.failed(manual, Failed::Limited, cx),
                }
            }
            Err(failed) => self.failed(manual, failed, cx),
        }
    }

    /// GitHub's limit, as soon as it answers. An open Limited card shows the time, whoever asked.
    fn limited(&mut self, reset: Option<u64>, retry_after: Option<u64>, cx: &mut Context<Self>) {
        self.rate_limited_until = schedule::limited_until(self.now(), reset, retry_after);
        cx.notify();
    }

    fn succeeded(&mut self, manual: bool, now: u64, cx: &mut Context<Self>) {
        self.rate_limited_until = None;
        // Always through `outcome`: a pick says nothing about the running version.
        let Some(current) = &self.current else {
            return;
        };
        let outcome = feed::outcome(self.cached.clone(), current);
        self.show(manual, now, outcome, cx);
    }

    /// A check got its answer: remembers when, and puts it on the card.
    fn show(&mut self, manual: bool, now: u64, outcome: feed::Outcome, cx: &mut Context<Self>) {
        self.last_check = Some(now);
        self.persist(KEY_LAST_CHECK, Some(now.to_string()), cx);
        if self.state.is_install() {
            return;
        }
        self.state = match outcome {
            feed::Outcome::UpToDate => UpdateState::UpToDate { at: now },
            feed::Outcome::Available(release) => {
                // Only a background check toasts: a manual one is watched in About.
                if self.toasted.insert(release.version.clone()) && !manual {
                    show_toast(&release, cx);
                }
                UpdateState::Available(release)
            }
        };
        cx.notify();
    }

    /// A background failure is only logged (`fetch` did); a manual one fills the Failed card.
    fn failed(&mut self, manual: bool, failed: Failed, cx: &mut Context<Self>) {
        log::warn!("update check failed: {failed:?} (manual: {manual})");
        if manual && !self.state.is_install() {
            self.state = UpdateState::Failed(failed);
            cx.notify();
        }
    }

    /// Cancel while checking: drops the request.
    pub(crate) fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.state == UpdateState::Checking {
            self.task = None;
            self.state = UpdateState::Idle {
                last: self.last_check,
            };
            cx.notify();
        }
    }

    /// Later: the card goes back to idle.
    pub(crate) fn dismiss(&mut self, cx: &mut Context<Self>) {
        if matches!(self.state, UpdateState::Available(_)) {
            self.state = UpdateState::Idle {
                last: self.last_check,
            };
            cx.notify();
        }
    }

    #[cfg(test)]
    pub(crate) fn use_runner(&mut self, runner: Arc<dyn Runner>, team_id: Option<&'static str>) {
        self.runner = Some(runner);
        self.team_id = team_id;
    }

    /// Install and Restart, from the card's button, the `InstallUpdate` action and the toast:
    /// installs what is on offer (also after a failed attempt). Nothing else starts one.
    pub(crate) fn install_available(&mut self, cx: &mut Context<Self>) {
        let release = match &self.state {
            UpdateState::Available(release) | UpdateState::InstallFailed { release, .. } => {
                release.clone()
            }
            _ => return,
        };
        self.start_install(release, cx);
    }

    /// Install and Restart: only ever from a click (the card or the toast). A second click while
    /// one install runs, or after it finished, does nothing.
    pub(crate) fn start_install(&mut self, release: Release, cx: &mut Context<Self>) {
        let Some(current) = self.current.clone() else {
            return;
        };
        if self.install.is_some() || self.state.is_install() {
            return;
        }
        // A check in flight would only fight over the card.
        self.task = None;
        let (progress, steps) = futures::channel::mpsc::unbounded();
        let job = Job {
            runner: self
                .runner
                .clone()
                .unwrap_or_else(|| install::system_runner(cx.app_path().ok())),
            http: self
                .http
                .clone()
                .unwrap_or_else(|| Client::global(cx).http_client()),
            release: release.clone(),
            current,
            version: self.version,
            team_id: self.team_id,
            executor: self.executor.clone(),
            progress,
        };
        dismiss_app_notification(
            &NotificationId::composite::<UpdateAvailable>(release.version.to_string()),
            cx,
        );
        self.state = UpdateState::Installing {
            release: release.clone(),
            step: Step::Downloading(0),
        };
        self.install = Some(cx.spawn(async move |this, cx| {
            let mut work = cx.background_spawn(job.run()).fuse();
            let mut steps = steps.fuse();
            let result = loop {
                select_biased! {
                    step = steps.select_next_some() => {
                        this.update(cx, |this, cx| this.set_step(step, cx)).ok();
                    }
                    result = work => break result,
                }
            };
            this.update(cx, |this, cx| this.finish_install(release, result, cx))
                .ok();
        }));
        cx.notify();
    }

    pub(crate) fn set_step(&mut self, new: Step, cx: &mut Context<Self>) {
        if let UpdateState::Installing { step, .. } = &mut self.state
            && *step != new
        {
            *step = new;
            cx.notify();
        }
    }

    pub(crate) fn finish_install(
        &mut self,
        release: Release,
        result: Result<(), Reason>,
        cx: &mut Context<Self>,
    ) {
        self.install = None;
        match result {
            Ok(()) => {
                show_installed_toast(&release.version, cx);
                self.state = UpdateState::Ready(release.version);
            }
            Err(reason) => {
                log::warn!("update install failed: {reason:?}");
                self.state = UpdateState::InstallFailed { release, reason };
            }
        }
        cx.notify();
    }

    /// Cancel is offered only while downloading: nothing has been touched yet.
    pub(crate) fn cancel_install(&mut self, cx: &mut Context<Self>) {
        if let UpdateState::Installing {
            release,
            step: Step::Downloading(_),
        } = &self.state
        {
            self.state = UpdateState::Available(release.clone());
            // Dropping the task drops the download and with it the temp dir.
            self.install = None;
            cx.notify();
        }
    }

    /// First check 60 s after launch (later if the last one is recent), then every 4 h. No
    /// task at all while the setting is off or this is a development build.
    fn start_schedule(&mut self, cx: &mut Context<Self>) {
        self.schedule = None;
        if !self.auto || self.current.is_none() {
            return;
        }
        let first = schedule::INITIAL_DELAY.max(schedule::due(
            self.now(),
            self.last_attempt,
            self.rate_limited_until,
        ));
        self.schedule = Some(cx.spawn(async move |this, cx| {
            let mut wait = first;
            loop {
                // Short sleeps only: the executor's timer stops while the Mac sleeps, so a long
                // one would miss the wall-clock time `tick` checks against.
                cx.background_executor().timer(wait.min(MAX_SLEEP)).await;
                let Ok(next) = this.update(cx, |this, cx| this.tick(cx)) else {
                    return;
                };
                wait = next;
            }
        }));
    }

    /// Runs the background check when one is due; returns how long to sleep next.
    fn tick(&mut self, cx: &mut Context<Self>) -> Duration {
        #[cfg(test)]
        {
            self.ticks += 1;
        }
        let now = self.now();
        let wait = schedule::due(now, self.last_attempt, self.rate_limited_until);
        if !wait.is_zero() {
            return wait;
        }
        self.start_check(false, cx);
        // A check already in flight made `start_check` skip; it still counts as this slot's.
        self.last_attempt = Some(now);
        schedule::due(now, Some(now), self.rate_limited_until)
    }

    fn settings_changed(&mut self, cx: &mut Context<Self>) {
        let settings = *UpdateSettings::get_global(cx);
        let beta = effective_beta(settings.beta, self.current.as_ref());
        if beta != self.beta {
            // The cached pick and its ETag belong to the old setting: a 304 would re-offer a
            // beta the user turned off (or hide one just turned on). The toast offers it too.
            self.beta = beta;
            for version in &self.toasted {
                dismiss_app_notification(
                    &NotificationId::composite::<UpdateAvailable>(version.to_string()),
                    cx,
                );
            }
            self.etag = None;
            self.cached = None;
            self.task = None;
            self.persist_pick(None, None, cx);
            if self.current.is_some() && !self.state.is_install() {
                self.state = UpdateState::Idle {
                    last: self.last_check,
                };
            }
            cx.notify();
        }
        if settings.check_automatically != self.auto {
            self.auto = settings.check_automatically;
            self.start_schedule(cx);
        }
    }
}

/// "Zenith 0.1.1 is available", with Install and Restart, Release notes and the close button as
/// Later. Install and Restart opens About, where the progress shows, and starts the install.
fn show_toast(release: &Release, cx: &mut App) {
    let release = release.clone();
    let version = release.version.to_string();
    let notes = release.notes_url();
    show_app_notification(
        NotificationId::composite::<UpdateAvailable>(version.clone()),
        cx,
        move |cx| {
            let (version, notes, release) = (version.clone(), notes.clone(), release.clone());
            cx.new(|cx| {
                MessageNotification::zenith(
                    format!("Zenith {version} is available"),
                    None,
                    IconName::Download,
                    Color::Accent,
                    cx,
                )
                .primary_message("Install and Restart")
                .primary_on_click({
                    let release = release.clone();
                    move |_, cx| {
                        install_from_toast(&release, cx);
                        cx.emit(DismissEvent);
                    }
                })
                .secondary_message("Release notes")
                .secondary_on_click(move |_, cx| {
                    cx.open_url(&notes);
                    cx.emit(DismissEvent);
                })
                .show_suppress_button(false)
            })
        },
    );
}

/// Restart Now, from the card, the `RestartToUpdate` action and the toast: only once an update
/// is installed. `workspace::reload` asks about unsaved work; if the user declines, the state
/// stays Ready.
pub(crate) fn restart_now(cx: &mut App) {
    let ready = Updater::try_global(cx)
        .is_some_and(|updater| matches!(updater.read(cx).state, UpdateState::Ready(_)));
    if ready {
        workspace::reload(cx);
    }
}

/// The toast's Install and Restart: About opens so the progress shows, and the install starts.
pub(crate) fn install_from_toast(release: &Release, cx: &mut App) {
    crate::window::open(cx);
    if let Some(updater) = Updater::try_global(cx) {
        updater.update(cx, |updater, cx| updater.start_install(release.clone(), cx));
    }
}

/// Id of the "installed, restart now?" toast, one per version.
pub(crate) struct UpdateInstalled;

/// "Zenith 0.1.1 is installed. Restart now?" with Restart Now and Later. Restart Now goes
/// through `workspace::reload`, which asks about unsaved work; if the user declines, About keeps
/// offering Restart Now.
fn show_installed_toast(version: &semver::Version, cx: &mut App) {
    let version = version.to_string();
    show_app_notification(
        NotificationId::composite::<UpdateInstalled>(version.clone()),
        cx,
        move |cx| {
            let version = version.clone();
            cx.new(|cx| {
                MessageNotification::zenith(
                    installed_text(&version),
                    None,
                    IconName::Check,
                    Color::Success,
                    cx,
                )
                .primary_message("Restart Now")
                .primary_on_click(|_, cx| {
                    cx.emit(DismissEvent);
                    restart_now(cx);
                })
                .secondary_message("Later")
                .secondary_on_click(|_, cx| cx.emit(DismissEvent))
                .show_suppress_button(false)
            })
        },
    );
}

pub(crate) fn installed_text(version: &str) -> String {
    format!("Zenith {version} is installed. Restart now?")
}

pub(crate) fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use db::AppDatabase;
    use gpui::{BorrowAppContext as _, TestAppContext};
    use http_client::{AsyncBody, FakeHttpClient, Response};
    use parking_lot::Mutex;

    use super::*;

    /// Unix seconds at launch in every test.
    pub(crate) const T0: u64 = 1_800_000_000;
    pub(crate) const HOUR: Duration = Duration::from_secs(3600);

    fn a2(ver: &str) -> String {
        format!(
            r#"[{{"name":"Zenith-{ver}-aarch64.dmg","size":48123456}},{{"name":"Zenith-{ver}-aarch64.dmg.sha256","size":92}}]"#
        )
    }

    /// A feed with one release per version.
    pub(crate) fn feed_of(versions: &[&str]) -> Vec<u8> {
        let entries: Vec<String> = versions
            .iter()
            .map(|v| format!(r#"{{"tag_name":"zenith-v{v}","assets":{}}}"#, a2(v)))
            .collect();
        format!("[{}]", entries.join(",")).into_bytes()
    }

    pub(crate) enum Reply {
        Status {
            status: u16,
            headers: Vec<(&'static str, String)>,
            body: Vec<u8>,
        },
        /// Headers arrive, the body never ends.
        BodyNeverEnds,
        /// A body that never stops.
        EndlessBody,
        Error(&'static str),
        /// No answer at all.
        Pending,
        /// A body of `b'x'` that never stops, counting the bytes asked of it.
        Counting(Arc<AtomicUsize>),
        /// The same body behind this `content-length`.
        Sized {
            length: String,
            asked: Arc<AtomicUsize>,
        },
    }

    pub(crate) fn ok(body: Vec<u8>) -> Reply {
        Reply::Status {
            status: 200,
            headers: vec![],
            body,
        }
    }

    pub(crate) fn status(status: u16, headers: Vec<(&'static str, String)>) -> Reply {
        Reply::Status {
            status,
            headers,
            body: vec![],
        }
    }

    pub(crate) struct Seen {
        pub(crate) method: Method,
        pub(crate) uri: String,
        pub(crate) headers: Vec<(String, String)>,
        pub(crate) redirect: Option<RedirectPolicy>,
    }

    impl Seen {
        pub(crate) fn header(&self, name: &str) -> Option<&str> {
            self.headers
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.as_str())
        }
    }

    struct Pending;

    impl futures::AsyncRead for Pending {
        fn poll_read(
            self: std::pin::Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
            _: &mut [u8],
        ) -> std::task::Poll<std::io::Result<usize>> {
            std::task::Poll::Pending
        }
    }

    struct Counting(Arc<AtomicUsize>);

    impl futures::AsyncRead for Counting {
        fn poll_read(
            self: std::pin::Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
            buf: &mut [u8],
        ) -> std::task::Poll<std::io::Result<usize>> {
            self.0.fetch_add(buf.len(), Ordering::SeqCst);
            buf.fill(b'x');
            std::task::Poll::Ready(Ok(buf.len()))
        }
    }

    #[derive(Clone)]
    pub(crate) struct Net {
        seen: Arc<Mutex<Vec<Seen>>>,
        count: Arc<AtomicUsize>,
    }

    impl Net {
        pub(crate) fn requests(&self) -> usize {
            self.count.load(Ordering::SeqCst)
        }

        pub(crate) fn nth<R>(&self, n: usize, f: impl FnOnce(&Seen) -> R) -> R {
            f(&self.seen.lock()[n])
        }
    }

    pub(crate) fn client(
        replies: impl Fn(usize) -> Reply + Send + Sync + 'static,
    ) -> (Arc<dyn HttpClient>, Net) {
        let net = Net {
            seen: Arc::default(),
            count: Arc::default(),
        };
        let recorder = net.clone();
        let http = FakeHttpClient::create(move |req| {
            let n = recorder.count.fetch_add(1, Ordering::SeqCst);
            recorder.seen.lock().push(Seen {
                method: req.method().clone(),
                uri: req.uri().to_string(),
                headers: req
                    .headers()
                    .iter()
                    .map(|(n, v)| (n.to_string(), v.to_str().unwrap_or("?").to_string()))
                    .collect(),
                redirect: req.extensions().get::<RedirectPolicy>().cloned(),
            });
            let reply = replies(n);
            async move {
                match reply {
                    Reply::Error(message) => Err(anyhow::anyhow!(message)),
                    Reply::Pending => futures::future::pending().await,
                    Reply::BodyNeverEnds => Ok(Response::builder()
                        .status(200)
                        .body(AsyncBody::from_reader(Pending))
                        .unwrap()),
                    Reply::Counting(asked) => Ok(Response::builder()
                        .status(200)
                        .body(AsyncBody::from_reader(Counting(asked)))
                        .unwrap()),
                    Reply::Sized { length, asked } => Ok(Response::builder()
                        .status(200)
                        .header("content-length", length)
                        .body(AsyncBody::from_reader(Counting(asked)))
                        .unwrap()),
                    Reply::EndlessBody => Ok(Response::builder()
                        .status(200)
                        .body(AsyncBody::from_reader(futures::io::repeat(b' ')))
                        .unwrap()),
                    Reply::Status {
                        status,
                        headers,
                        body,
                    } => {
                        let mut response = Response::builder().status(status);
                        for (name, value) in headers {
                            response = response.header(name, value);
                        }
                        Ok(response.body(AsyncBody::from(body)).unwrap())
                    }
                }
            }
        });
        (http, net)
    }

    pub(crate) fn set_updates(cx: &mut TestAppContext, auto: bool, beta: bool) {
        set_updates_opt(cx, auto, Some(beta));
    }

    fn set_updates_opt(cx: &mut TestAppContext, auto: bool, beta: Option<bool>) {
        cx.update(|cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content.zenith = Some(settings::ZenithSettingsContent {
                        updates: Some(settings::ZenithUpdatesSettingsContent {
                            check_automatically: Some(auto),
                            beta,
                        }),
                        ..Default::default()
                    });
                });
            });
        });
    }

    /// A fresh store and database; `kvp` is written before the updater starts.
    pub(crate) fn app(cx: &mut TestAppContext, auto: bool, beta: bool, kvp: &[(&str, String)]) {
        cx.update(|cx| {
            let store = SettingsStore::test(cx);
            cx.set_global(store);
            cx.set_global(AppDatabase::test_new());
            let db = KeyValueStore::global(cx);
            for (key, value) in kvp {
                gpui::block_on(db.write_kvp(key.to_string(), value.clone())).unwrap();
            }
        });
        set_updates(cx, auto, beta);
    }

    pub(crate) fn start(
        cx: &mut TestAppContext,
        version: &'static str,
        replies: impl Fn(usize) -> Reply + Send + Sync + 'static,
    ) -> (Entity<Updater>, Net) {
        start_on(Arch::Aarch64, cx, version, replies)
    }

    /// `start` on a Mac with this processor.
    pub(crate) fn start_on(
        arch: Arch,
        cx: &mut TestAppContext,
        version: &'static str,
        replies: impl Fn(usize) -> Reply + Send + Sync + 'static,
    ) -> (Entity<Updater>, Net) {
        let (http, net) = client(replies);
        let updater = cx.update(|cx| Updater::init_for(version, Some(http), Some(T0), arch, cx));
        (updater, net)
    }

    pub(crate) fn manual(updater: &Entity<Updater>, cx: &mut TestAppContext) {
        updater.update(cx, |u, cx| u.check_manual(cx));
        cx.run_until_parked();
    }

    pub(crate) fn state(updater: &Entity<Updater>, cx: &TestAppContext) -> UpdateState {
        updater.read_with(cx, |u, _| u.state.clone())
    }

    fn release(version: &str) -> Release {
        Release {
            version: semver::Version::parse(version).unwrap(),
            dmg_size: 48123456,
            arch: Arch::Aarch64,
        }
    }

    pub(crate) fn read_kvp(cx: &mut TestAppContext, key: &str) -> Option<String> {
        cx.update(|cx| KeyValueStore::global(cx).read_kvp(key).unwrap())
    }

    #[gpui::test]
    fn test_request_shape(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        let (updater, net) = start(cx, "0.1.0", |_| ok(feed_of(&["0.1.1"])));
        manual(&updater, cx);
        assert_eq!(net.requests(), 1);
        net.nth(0, |r| {
            assert_eq!(r.method, Method::GET);
            assert_eq!(r.uri, feed::FEED_URL);
            assert_eq!(r.header("user-agent"), Some("Zenith/0.1.0"));
            assert_eq!(r.header("accept"), Some("application/vnd.github+json"));
            assert_eq!(r.header("x-github-api-version"), Some("2022-11-28"));
            assert_eq!(r.header("if-none-match"), None);
            assert_eq!(r.redirect, Some(RedirectPolicy::NoFollow));
        });
        assert_eq!(
            state(&updater, cx),
            UpdateState::Available(release("0.1.1"))
        );
    }

    #[gpui::test]
    fn test_etag_roundtrip(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        let (updater, net) = start(cx, "0.1.0", |n| match n {
            0 => Reply::Status {
                status: 200,
                headers: vec![("etag", r#"W/"abc""#.into())],
                body: feed_of(&["0.1.1"]),
            },
            _ => status(304, vec![]),
        });
        manual(&updater, cx);
        manual(&updater, cx);
        assert_eq!(net.requests(), 2);
        net.nth(1, |r| {
            assert_eq!(r.header("if-none-match"), Some(r#"W/"abc""#))
        });
        assert_eq!(
            state(&updater, cx),
            UpdateState::Available(release("0.1.1"))
        );
    }

    #[gpui::test]
    fn test_redirect_is_error(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        let (updater, net) = start(cx, "0.1.0", |_| {
            status(302, vec![("location", "https://evil.example/".into())])
        });
        manual(&updater, cx);
        assert_eq!(net.requests(), 1, "the redirect is not followed");
        assert_eq!(state(&updater, cx), UpdateState::Failed(Failed::Unexpected));
    }

    #[gpui::test]
    fn test_rate_limited(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        let (updater, _) = start(cx, "0.1.0", |_| {
            status(403, vec![("x-ratelimit-reset", (T0 + 600).to_string())])
        });
        manual(&updater, cx);
        let UpdateState::Failed(failed) = state(&updater, cx) else {
            panic!("expected Failed");
        };
        assert_eq!(
            failed.message(),
            "GitHub is limiting requests. Try again later. Nothing was changed."
        );
        updater.read_with(cx, |u, _| assert_eq!(u.rate_limited_until, Some(T0 + 600)));
    }

    /// One manual check answered with `status` and `headers`: the card's state and the time the
    /// limit ends.
    fn refused(
        code: u16,
        headers: &[(&'static str, &str)],
        cx: &mut TestAppContext,
    ) -> (UpdateState, Option<u64>) {
        app(cx, false, false, &[]);
        let headers: Vec<(&'static str, String)> = headers
            .iter()
            .map(|(name, value)| (*name, value.to_string()))
            .collect();
        let (updater, _) = start(cx, "0.1.0", move |_| status(code, headers.clone()));
        manual(&updater, cx);
        let until = updater.read_with(cx, |u, _| u.rate_limited_until);
        (state(&updater, cx), until)
    }

    #[gpui::test]
    fn test_a_403_with_no_requests_left_is_limited_until_the_reset(cx: &mut TestAppContext) {
        let reset = (T0 + 600).to_string();
        assert_eq!(
            refused(
                403,
                &[
                    ("x-ratelimit-remaining", "0"),
                    ("x-ratelimit-reset", &reset)
                ],
                cx
            ),
            (UpdateState::Failed(Failed::Limited), Some(T0 + 600))
        );
    }

    #[gpui::test]
    fn test_a_403_with_requests_left_takes_no_time_from_the_reset(cx: &mut TestAppContext) {
        let reset = (T0 + 600).to_string();
        assert_eq!(
            refused(
                403,
                &[
                    ("x-ratelimit-remaining", "37"),
                    ("x-ratelimit-reset", &reset)
                ],
                cx
            ),
            (UpdateState::Failed(Failed::Limited), None)
        );
    }

    #[gpui::test]
    fn test_a_github_403_with_retry_after_is_limited(cx: &mut TestAppContext) {
        assert_eq!(
            refused(
                403,
                &[("x-github-request-id", "A:1"), ("retry-after", "90")],
                cx
            ),
            (UpdateState::Failed(Failed::Limited), Some(T0 + 90))
        );
    }

    #[gpui::test]
    fn test_a_github_403_without_a_limit_is_unexpected(cx: &mut TestAppContext) {
        assert_eq!(
            refused(403, &[("x-github-request-id", "A:1")], cx),
            (UpdateState::Failed(Failed::Unexpected), None)
        );
    }

    #[gpui::test]
    fn test_a_403_without_headers_is_blocked(cx: &mut TestAppContext) {
        assert_eq!(
            refused(403, &[], cx),
            (UpdateState::Failed(Failed::Blocked), None)
        );
    }

    #[gpui::test]
    fn test_a_403_with_only_retry_after_is_blocked(cx: &mut TestAppContext) {
        assert_eq!(
            refused(403, &[("retry-after", "90")], cx),
            (UpdateState::Failed(Failed::Blocked), None)
        );
    }

    #[gpui::test]
    fn test_a_429_without_headers_is_limited(cx: &mut TestAppContext) {
        assert_eq!(
            refused(429, &[], cx),
            (UpdateState::Failed(Failed::Limited), None)
        );
    }

    #[gpui::test]
    fn test_a_429_with_requests_left_takes_no_time_from_the_reset(cx: &mut TestAppContext) {
        let reset = (T0 + 3000).to_string();
        assert_eq!(
            refused(
                429,
                &[
                    ("x-ratelimit-remaining", "37"),
                    ("x-ratelimit-reset", &reset),
                    ("retry-after", "60")
                ],
                cx
            ),
            (UpdateState::Failed(Failed::Limited), Some(T0 + 60))
        );
    }

    #[gpui::test]
    fn test_a_429_with_no_requests_left_is_limited_until_the_reset(cx: &mut TestAppContext) {
        let reset = (T0 + 600).to_string();
        assert_eq!(
            refused(
                429,
                &[
                    ("x-ratelimit-remaining", "0"),
                    ("x-ratelimit-reset", &reset)
                ],
                cx
            ),
            (UpdateState::Failed(Failed::Limited), Some(T0 + 600))
        );
    }

    /// A background answer moves the time an open Limited card shows, so it must repaint.
    #[gpui::test]
    fn test_a_background_limit_repaints(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        let (updater, _) = start(cx, "0.1.0", |_| status(429, vec![]));
        let repaints = std::rc::Rc::new(std::cell::Cell::new(0));
        let seen = repaints.clone();
        let _watch = cx.update(|cx| cx.observe(&updater, move |_, _| seen.set(seen.get() + 1)));
        updater.update(cx, |u, cx| {
            let limited = Fetched::RateLimited {
                reset: None,
                retry_after: Some(3600),
            };
            u.finish(false, Ok(limited), None, cx)
        });
        cx.run_until_parked();
        assert_eq!(repaints.get(), 1);
        updater.read_with(cx, |u, _| assert_eq!(u.rate_limited_until, Some(T0 + 3600)));
    }

    #[gpui::test]
    fn test_huge_or_junk_reset_is_clamped_without_panic(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        let (updater, _) = start(cx, "0.1.0", |n| {
            let reset = if n == 0 {
                u64::MAX.to_string()
            } else {
                "99999999999999999999999999".to_string()
            };
            status(429, vec![("x-ratelimit-reset", reset)])
        });
        manual(&updater, cx);
        updater.read_with(cx, |u, _| {
            assert_eq!(u.rate_limited_until, Some(T0 + 24 * 3600));
        });
        manual(&updater, cx);
        updater.read_with(cx, |u, _| assert_eq!(u.rate_limited_until, None));
        assert_eq!(state(&updater, cx), UpdateState::Failed(Failed::Limited));
    }

    #[gpui::test]
    fn test_background_checks_wait_for_the_rate_limit_reset(cx: &mut TestAppContext) {
        app(cx, true, false, &[]);
        let (_updater, net) = start(cx, "0.1.0", |_| {
            status(
                429,
                vec![("x-ratelimit-reset", (T0 + 10 * 3600).to_string())],
            )
        });
        // Launch + 61 s: the first check; it is limited until T0 + 10 h.
        cx.executor().advance_clock(Duration::from_secs(61));
        cx.run_until_parked();
        assert_eq!(net.requests(), 1);
        cx.executor()
            .advance_clock(HOUR * 9 + Duration::from_secs(50 * 60));
        cx.run_until_parked();
        assert_eq!(net.requests(), 1, "still inside the limit");
        cx.executor().advance_clock(Duration::from_secs(15 * 60));
        cx.run_until_parked();
        assert_eq!(net.requests(), 2);
    }

    #[gpui::test]
    fn test_offline_manual(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        let (updater, _) = start(cx, "0.1.0", |_| Reply::Error("connection refused"));
        manual(&updater, cx);
        let UpdateState::Failed(failed) = state(&updater, cx) else {
            panic!("expected Failed");
        };
        assert_eq!(
            failed.message(),
            "You appear to be offline. Nothing was changed."
        );
    }

    #[gpui::test]
    fn test_unexpected_status_manual(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        let (updater, _) = start(cx, "0.1.0", |_| status(500, vec![]));
        manual(&updater, cx);
        let UpdateState::Failed(failed) = state(&updater, cx) else {
            panic!("expected Failed");
        };
        assert_eq!(
            failed.message(),
            "GitHub answered with something unexpected. Nothing was changed."
        );
    }

    #[gpui::test]
    fn test_offline_background_silent(cx: &mut TestAppContext) {
        app(cx, true, false, &[]);
        let (updater, net) = start(cx, "0.1.0", |_| Reply::Error("connection refused"));
        cx.executor().advance_clock(Duration::from_secs(61));
        cx.run_until_parked();
        assert_eq!(net.requests(), 1);
        assert_eq!(state(&updater, cx), UpdateState::Idle { last: None });
        updater.read_with(cx, |u, _| assert!(u.task.is_none()));
    }

    #[gpui::test]
    fn test_first_background_check_is_60_seconds_after_launch(cx: &mut TestAppContext) {
        app(cx, true, false, &[]);
        let (_updater, net) = start(cx, "0.1.0", |_| ok(feed_of(&["0.1.0"])));
        cx.executor().advance_clock(Duration::from_secs(59));
        cx.run_until_parked();
        assert_eq!(net.requests(), 0);
        cx.executor().advance_clock(Duration::from_secs(2));
        cx.run_until_parked();
        assert_eq!(net.requests(), 1);
    }

    #[gpui::test]
    fn test_schedule_4h(cx: &mut TestAppContext) {
        // Checked an hour ago: the next background check is 4 h after that one.
        app(
            cx,
            true,
            false,
            &[(KEY_LAST_CHECK, (T0 - 3600).to_string())],
        );
        let (_updater, net) = start(cx, "0.1.0", |_| ok(feed_of(&["0.1.0"])));
        cx.executor()
            .advance_clock(HOUR * 2 + Duration::from_secs(59 * 60));
        cx.run_until_parked();
        assert_eq!(net.requests(), 0);
        cx.executor().advance_clock(Duration::from_secs(2 * 60));
        cx.run_until_parked();
        assert_eq!(net.requests(), 1);
        // Then every 4 h from that check (now at 3 h 01 min; the next is due at 7 h).
        cx.executor()
            .advance_clock(HOUR * 3 + Duration::from_secs(58 * 60));
        cx.run_until_parked();
        assert_eq!(net.requests(), 1);
        cx.executor().advance_clock(Duration::from_secs(2 * 60));
        cx.run_until_parked();
        assert_eq!(net.requests(), 2);
    }

    #[gpui::test]
    fn test_a_long_wait_is_split_so_a_sleeping_mac_catches_up(cx: &mut TestAppContext) {
        // Checked an hour ago: due in 3 h. The executor's timer stops while the Mac sleeps, so
        // the wait is cut into short ones, each re-reading the wall clock.
        app(
            cx,
            true,
            false,
            &[(KEY_LAST_CHECK, (T0 - 3600).to_string())],
        );
        let (updater, net) = start(cx, "0.1.0", |_| ok(feed_of(&["0.1.0"])));
        cx.executor()
            .advance_clock(Duration::from_secs(15 * 60 + 1));
        cx.run_until_parked();
        assert_eq!(net.requests(), 0, "not due yet");
        updater.read_with(cx, |u, _| assert_eq!(u.ticks, 1, "woke after 15 min"));
        cx.executor()
            .advance_clock(HOUR * 2 + Duration::from_secs(40 * 60));
        cx.run_until_parked();
        assert_eq!(net.requests(), 0, "still 5 min short");
        updater.read_with(cx, |u, _| assert!(u.ticks >= 10, "{}", u.ticks));
        cx.executor().advance_clock(Duration::from_secs(5 * 60));
        cx.run_until_parked();
        assert_eq!(net.requests(), 1, "the tick at due time sends it");
    }

    #[gpui::test]
    fn test_disabled_setting(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        let (updater, net) = start(cx, "0.1.0", |_| ok(feed_of(&["0.1.0"])));
        cx.executor().advance_clock(HOUR * 24);
        cx.run_until_parked();
        assert_eq!(net.requests(), 0);
        manual(&updater, cx);
        assert_eq!(net.requests(), 1);
    }

    #[gpui::test]
    fn test_turning_the_setting_on_starts_the_schedule(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        let (_updater, net) = start(cx, "0.1.0", |_| ok(feed_of(&["0.1.0"])));
        cx.executor().advance_clock(HOUR);
        cx.run_until_parked();
        assert_eq!(net.requests(), 0);
        set_updates(cx, true, false);
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_secs(61));
        cx.run_until_parked();
        assert_eq!(net.requests(), 1);
    }

    #[gpui::test]
    fn test_dev_build_no_request(cx: &mut TestAppContext) {
        for version in ["dev", "0.0.0-dev.7f63d1b", "garbage"] {
            app(cx, true, false, &[]);
            let (updater, net) = start(cx, version, |_| panic!("a dev build must not ask GitHub"));
            manual(&updater, cx);
            cx.executor().advance_clock(HOUR * 24);
            cx.run_until_parked();
            assert_eq!(state(&updater, cx), UpdateState::DevBuild, "{version}");
            assert_eq!(net.requests(), 0, "{version}");
        }
    }

    #[gpui::test]
    fn test_cancel_drops_request(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        let (updater, net) = start(cx, "0.1.0", |_| Reply::Pending);
        manual(&updater, cx);
        assert_eq!(state(&updater, cx), UpdateState::Checking);
        updater.read_with(cx, |u, _| assert!(u.task.is_some()));
        updater.update(cx, |u, cx| u.cancel(cx));
        cx.run_until_parked();
        assert_eq!(state(&updater, cx), UpdateState::Idle { last: None });
        updater.read_with(cx, |u, _| assert!(u.task.is_none()));
        assert_eq!(net.requests(), 1);
    }

    #[gpui::test]
    fn test_timeout_covers_the_body_read(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        let (updater, _) = start(cx, "0.1.0", |_| Reply::BodyNeverEnds);
        manual(&updater, cx);
        assert_eq!(state(&updater, cx), UpdateState::Checking);
        cx.executor().advance_clock(Duration::from_secs(14));
        cx.run_until_parked();
        assert_eq!(state(&updater, cx), UpdateState::Checking);
        cx.executor().advance_clock(Duration::from_secs(2));
        cx.run_until_parked();
        assert_eq!(state(&updater, cx), UpdateState::Failed(Failed::Offline));
    }

    #[gpui::test]
    fn test_the_body_is_capped_while_it_is_read(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        // An endless body must end in an error, not in memory or a hang.
        let (updater, _) = start(cx, "0.1.0", |_| Reply::EndlessBody);
        manual(&updater, cx);
        assert_eq!(state(&updater, cx), UpdateState::Failed(Failed::Unexpected));
    }

    #[gpui::test]
    fn test_a_pick_is_always_compared_with_the_running_version(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        // The feed's best is 0.1.1, older than what runs.
        let (updater, _) = start(cx, "0.3.0", |_| ok(feed_of(&["0.1.1"])));
        manual(&updater, cx);
        assert_eq!(state(&updater, cx), UpdateState::UpToDate { at: T0 });
    }

    #[gpui::test]
    fn test_success_is_persisted(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        cx.executor().allow_parking();
        let (updater, _) = start(cx, "0.1.0", |_| Reply::Status {
            status: 200,
            headers: vec![("etag", r#""abc""#.into())],
            body: feed_of(&["0.1.1"]),
        });
        manual(&updater, cx);
        assert_eq!(read_kvp(cx, KEY_LAST_CHECK), Some(T0.to_string()));
        assert_eq!(read_kvp(cx, KEY_ETAG), Some(r#""abc""#.into()));
        assert_eq!(
            read_kvp(cx, KEY_LATEST),
            Some(r#"{"version":"0.1.1","dmg_size":48123456,"beta":false}"#.into())
        );
    }

    #[gpui::test]
    fn test_a_stored_pick_and_etag_answer_a_304(cx: &mut TestAppContext) {
        app(
            cx,
            false,
            false,
            &[
                (KEY_ETAG, r#""abc""#.into()),
                (
                    KEY_LATEST,
                    r#"{"version":"0.1.1","dmg_size":48123456,"beta":false}"#.into(),
                ),
            ],
        );
        let (updater, net) = start(cx, "0.1.0", |_| status(304, vec![]));
        manual(&updater, cx);
        net.nth(0, |r| {
            assert_eq!(r.header("if-none-match"), Some(r#""abc""#))
        });
        assert_eq!(
            state(&updater, cx),
            UpdateState::Available(release("0.1.1"))
        );
    }

    #[gpui::test]
    fn test_a_stored_beta_pick_is_dropped_when_beta_is_off(cx: &mut TestAppContext) {
        app(
            cx,
            false,
            false,
            &[
                (KEY_ETAG, r#""abc""#.into()),
                (
                    KEY_LATEST,
                    r#"{"version":"0.2.0-beta.1","dmg_size":48123456,"beta":true}"#.into(),
                ),
            ],
        );
        // A server that wrongly says "not modified" must not bring the beta back.
        let (updater, net) = start(cx, "0.1.0", |_| status(304, vec![]));
        manual(&updater, cx);
        net.nth(0, |r| assert_eq!(r.header("if-none-match"), None));
        assert_eq!(state(&updater, cx), UpdateState::Failed(Failed::Unexpected));
    }

    #[gpui::test]
    fn test_a_stored_stable_pick_and_etag_are_dropped_when_beta_is_on(cx: &mut TestAppContext) {
        // Stored under beta=false, loaded with beta=true: the feed answer behind that ETag was
        // filtered for stable only, so it must not answer a 304 now (O3 across a restart).
        app(
            cx,
            false,
            true,
            &[
                (KEY_ETAG, r#""abc""#.into()),
                (
                    KEY_LATEST,
                    r#"{"version":"0.1.1","dmg_size":48123456,"beta":false}"#.into(),
                ),
            ],
        );
        let (updater, net) = start(cx, "0.1.0", |_| ok(feed_of(&["0.2.0-beta.1"])));
        manual(&updater, cx);
        net.nth(0, |r| assert_eq!(r.header("if-none-match"), None));
        assert_eq!(
            state(&updater, cx),
            UpdateState::Available(release("0.2.0-beta.1"))
        );
    }

    fn offered(
        version: &'static str,
        beta: Option<bool>,
        feed: &[&str],
        cx: &mut TestAppContext,
    ) -> UpdateState {
        app(cx, false, false, &[]);
        set_updates_opt(cx, false, beta);
        let body = feed_of(feed);
        let (updater, _) = start(cx, version, move |_| ok(body.clone()));
        manual(&updater, cx);
        state(&updater, cx)
    }

    #[test]
    fn test_effective_beta_table() {
        let v = |s: &str| semver::Version::parse(s).unwrap();
        let beta = v("0.2.0-beta.2");
        let stable = v("0.2.0");
        assert!(effective_beta(None, Some(&beta)));
        assert!(!effective_beta(Some(false), Some(&beta)));
        assert!(effective_beta(Some(true), Some(&beta)));
        assert!(!effective_beta(None, Some(&stable)));
        assert!(effective_beta(Some(true), Some(&stable)));
        assert!(!effective_beta(None, None));
    }

    #[gpui::test]
    fn test_a_beta_build_with_beta_unset_is_offered_the_next_beta(cx: &mut TestAppContext) {
        assert_eq!(
            offered("0.2.0-beta.2", None, &["0.2.0-beta.3"], cx),
            UpdateState::Available(release("0.2.0-beta.3"))
        );
    }

    #[gpui::test]
    fn test_a_beta_build_with_beta_false_is_not_offered_a_beta(cx: &mut TestAppContext) {
        assert_eq!(
            offered("0.2.0-beta.2", Some(false), &["0.2.0-beta.3"], cx),
            UpdateState::UpToDate { at: T0 }
        );
    }

    #[gpui::test]
    fn test_a_stable_build_with_beta_unset_is_not_offered_a_beta(cx: &mut TestAppContext) {
        assert_eq!(
            offered("0.2.0", None, &["0.3.0-beta.1"], cx),
            UpdateState::UpToDate { at: T0 }
        );
    }

    #[gpui::test]
    fn test_a_beta_build_with_beta_true_is_offered_the_next_beta(cx: &mut TestAppContext) {
        assert_eq!(
            offered("0.2.0-beta.2", Some(true), &["0.2.0-beta.3"], cx),
            UpdateState::Available(release("0.2.0-beta.3"))
        );
    }

    #[gpui::test]
    fn test_the_production_clock_is_the_wall_clock(cx: &mut TestAppContext) {
        // The executor's clock stops while the Mac sleeps; stamps must not follow it.
        app(cx, false, false, &[]);
        let (http, _) = client(|_| ok(feed_of(&["0.1.0"])));
        let updater = cx.update(|cx| Updater::init("0.1.0", Some(http), None, cx));
        let before = updater.read_with(cx, |u, _| u.now());
        assert!(before.abs_diff(unix_now()) < 5);
        cx.executor().advance_clock(HOUR * 24);
        cx.run_until_parked();
        let after = updater.read_with(cx, |u, _| u.now());
        assert!(after.abs_diff(before) < 60, "{before} -> {after}");
    }

    #[gpui::test]
    fn test_turning_beta_off_clears_the_etag_and_the_cached_pick(cx: &mut TestAppContext) {
        app(cx, false, true, &[]);
        cx.executor().allow_parking();
        let (updater, net) = start(cx, "0.1.0", |n| match n {
            0 => Reply::Status {
                status: 200,
                headers: vec![("etag", r#""beta""#.into())],
                body: feed_of(&["0.2.0-beta.1"]),
            },
            // A stale server: it would answer 304 to the old ETag.
            _ => status(304, vec![]),
        });
        manual(&updater, cx);
        assert_eq!(
            state(&updater, cx),
            UpdateState::Available(release("0.2.0-beta.1"))
        );
        assert!(read_kvp(cx, KEY_ETAG).is_some());

        set_updates(cx, false, false);
        cx.run_until_parked();
        assert_eq!(state(&updater, cx), UpdateState::Idle { last: Some(T0) });
        assert_eq!(read_kvp(cx, KEY_ETAG), None);
        assert_eq!(read_kvp(cx, KEY_LATEST), None);

        manual(&updater, cx);
        net.nth(1, |r| assert_eq!(r.header("if-none-match"), None));
        assert_eq!(state(&updater, cx), UpdateState::Failed(Failed::Unexpected));
    }

    #[gpui::test]
    fn test_turning_beta_on_while_checking_cancels_the_check(cx: &mut TestAppContext) {
        app(cx, false, false, &[]);
        let (updater, _) = start(cx, "0.1.0", |_| Reply::Pending);
        manual(&updater, cx);
        set_updates(cx, false, true);
        cx.run_until_parked();
        assert_eq!(state(&updater, cx), UpdateState::Idle { last: None });
        updater.read_with(cx, |u, _| assert!(u.task.is_none()));
    }

    #[gpui::test]
    async fn test_toast_once_per_version(cx: &mut TestAppContext) {
        use workspace::{AppState, MultiWorkspace, Workspace};
        // A version no other test uses: the app's notification list is process-wide.
        const NEW: &str = "7.7.7";
        let id = workspace::notifications::NotificationId::composite::<crate::check::UpdateAvailable>(
            NEW,
        );
        app(cx, true, false, &[]);
        let (updater, net) = start(cx, "0.1.0", |_| ok(feed_of(&[NEW])));
        let app_state = cx.update(AppState::test);
        cx.update(|cx| workspace::init(app_state.clone(), cx));
        let project = project::Project::test(app_state.fs.clone(), [], cx).await;
        let (multi, vcx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi.read_with(vcx, |multi, _| multi.workspace().clone());
        let has_toast = |cx: &mut gpui::VisualTestContext| {
            workspace.read_with(cx, |w: &Workspace, _| w.has_notification(&id))
        };

        vcx.executor().advance_clock(Duration::from_secs(61));
        vcx.run_until_parked();
        assert_eq!(net.requests(), 1);
        assert!(has_toast(vcx), "the first sighting toasts");

        // "Later": dismissed. The same version is not shown again this session.
        workspace.update(vcx, |w, cx| w.dismiss_notification(&id, cx));
        vcx.run_until_parked();
        assert!(!has_toast(vcx));
        vcx.executor()
            .advance_clock(HOUR * 4 + Duration::from_secs(5));
        vcx.run_until_parked();
        assert_eq!(net.requests(), 2);
        assert_eq!(
            updater.read_with(vcx, |u, _| u.state.clone()),
            UpdateState::Available(release(NEW))
        );
        assert!(!has_toast(vcx), "one toast per version per session");
    }

    #[gpui::test]
    async fn test_installed_toast_after_an_install(cx: &mut TestAppContext) {
        use workspace::{AppState, MultiWorkspace, Workspace};
        const NEW: &str = "7.7.8";
        let id = NotificationId::composite::<UpdateInstalled>(NEW);
        app(cx, false, false, &[]);
        let (updater, _) = start(cx, "0.1.0", |_| Reply::Pending);
        let app_state = cx.update(AppState::test);
        cx.update(|cx| workspace::init(app_state.clone(), cx));
        let project = project::Project::test(app_state.fs.clone(), [], cx).await;
        let (multi, vcx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi.read_with(vcx, |multi, _| multi.workspace().clone());
        let has_toast = |cx: &mut gpui::VisualTestContext| {
            workspace.read_with(cx, |w: &Workspace, _| w.has_notification(&id))
        };
        assert!(!has_toast(vcx));
        updater.update(vcx, |u, cx| {
            u.finish_install(release(NEW), Ok(()), cx);
        });
        vcx.run_until_parked();
        assert!(has_toast(vcx));
        assert_eq!(
            installed_text(NEW),
            "Zenith 7.7.8 is installed. Restart now?"
        );
        assert_eq!(
            state(&updater, cx),
            UpdateState::Ready(semver::Version::parse(NEW).unwrap())
        );
    }

    #[gpui::test]
    async fn test_turning_beta_off_takes_the_update_toast_away(cx: &mut TestAppContext) {
        use workspace::{AppState, MultiWorkspace, Workspace};
        const NEW: &str = "7.7.9";
        let id = NotificationId::composite::<UpdateAvailable>(NEW);
        app(cx, true, true, &[]);
        let (_updater, _) = start(cx, "0.1.0", |_| ok(feed_of(&[NEW])));
        let app_state = cx.update(AppState::test);
        cx.update(|cx| workspace::init(app_state.clone(), cx));
        let project = project::Project::test(app_state.fs.clone(), [], cx).await;
        let (multi, vcx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
        let workspace = multi.read_with(vcx, |multi, _| multi.workspace().clone());
        let has_toast = |cx: &mut gpui::VisualTestContext| {
            workspace.read_with(cx, |w: &Workspace, _| w.has_notification(&id))
        };
        vcx.executor().advance_clock(Duration::from_secs(61));
        vcx.run_until_parked();
        assert!(has_toast(vcx), "the beta is offered");

        // The offer was a beta: with beta off the toast's Install button must not stay.
        vcx.update(|_, cx| {
            cx.update_global::<SettingsStore, _>(|store, cx| {
                store.update_user_settings(cx, |content| {
                    content.zenith = Some(settings::ZenithSettingsContent {
                        updates: Some(settings::ZenithUpdatesSettingsContent {
                            check_automatically: Some(true),
                            beta: Some(false),
                        }),
                        ..Default::default()
                    });
                });
            });
        });
        vcx.run_until_parked();
        assert!(!has_toast(vcx));
    }

    #[gpui::test]
    fn test_u8_an_arm_cache_is_dropped_on_an_intel_mac(cx: &mut TestAppContext) {
        app(
            cx,
            false,
            false,
            &[
                (KEY_ETAG, r#""e1""#.into()),
                (
                    KEY_LATEST,
                    r#"{"version":"0.3.0","dmg_size":48123456,"beta":false,"arch":"aarch64"}"#
                        .into(),
                ),
            ],
        );
        let body = br#"[{"tag_name":"zenith-v0.3.0","assets":[{"name":"Zenith-0.3.0-aarch64.dmg","size":48123456},{"name":"Zenith-0.3.0-aarch64.dmg.sha256","size":92},{"name":"Zenith-0.3.0-x86_64.dmg","size":50000000},{"name":"Zenith-0.3.0-x86_64.dmg.sha256","size":92}]}]"#;
        let (updater, net) = start_on(Arch::X86_64, cx, "0.2.0", move |_| ok(body.to_vec()));
        updater.read_with(cx, |u, _| assert_eq!(u.cached, None));
        manual(&updater, cx);
        net.nth(0, |r| assert_eq!(r.header("if-none-match"), None));
        // The API's answer is read for this processor too.
        assert_eq!(
            state(&updater, cx),
            UpdateState::Available(Release {
                version: semver::Version::new(0, 3, 0),
                dmg_size: 50000000,
                arch: Arch::X86_64,
            })
        );
    }
}
