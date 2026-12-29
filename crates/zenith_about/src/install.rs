//! UI-13 chunk 13.5: download, verify and install an update over the running app. Everything
//! here runs off the main thread, after the user's click. The only network is the two asset
//! URLs `Release` builds; every byte that comes back is untrusted until the checks pass.
//!
//! Order, and why it matters (plan section 6b, 6 to 12):
//! 1. the downgrade guard and the app-name check, before any request;
//! 2. the `.sha256` (capped at `MAX_SUM + 1`), then the DMG (stopped at `dmg_size + 1` bytes);
//! 3. the size equals `dmg_size`, then the SHA-256 matches: only then is anything mounted;
//! 4. the file is mounted ONCE, read-only, and `<mount>/Zenith.app` must be signed and carry the
//!    announced version (and, with a Team ID baked in, be signed by it and accepted by Gatekeeper);
//! 5. the guard again, then `rsync` copies from that same mount: what was checked is what is
//!    copied, with no second mount for the image to change under;
//! 6. the mount is detached on every path, by a guard if the task is dropped.
//!
//! Every process runs under a timeout. The temp dir is created 0700 by us, not by default.

use std::{
    ffi::{OsStr, OsString},
    io::{Read as _, Write as _},
    path::{Path, PathBuf},
    process::Output,
    sync::Arc,
    time::Duration,
};

use anyhow::Context as _;
use futures::{
    AsyncReadExt as _, FutureExt as _, channel::mpsc::UnboundedSender, future::BoxFuture,
    select_biased,
};
use gpui::BackgroundExecutor;
use http_client::{
    AsyncBody, HttpClient, HttpRequestExt as _, Method, RedirectPolicy, Request, Response,
    StatusCode,
    http::{
        Uri,
        header::{CONTENT_LENGTH, LOCATION},
    },
};
use sha2::{Digest as _, Sha256};

use crate::feed::{self, Arch, Release};

/// Set by CI together with signing (D9). While `None`, the signature must be valid but need not
/// belong to Zenith's developer, and the card says so.
pub const TEAM_ID: Option<&str> = option_env!("ZENITH_TEAM_ID");

/// The only app name the installer will replace; the checks and the copy both use it.
const APP_NAME: &str = "Zenith.app";
/// The main program inside the app.
const PROGRAM: &str = "Contents/MacOS/zed";
/// The first 8 bytes of a 64-bit Mach-O file for one processor. A universal file starts
/// differently and is not accepted.
const ARM64_HEADER: [u8; 8] = [0xcf, 0xfa, 0xed, 0xfe, 0x0c, 0x00, 0x00, 0x01];
const X86_64_HEADER: [u8; 8] = [0xcf, 0xfa, 0xed, 0xfe, 0x07, 0x00, 0x00, 0x01];
/// The `.sha256` request, body included.
const SUM_TIMEOUT: Duration = Duration::from_secs(15);
/// The DMG may take as long as the network needs, but not stand still.
const STALL: Duration = Duration::from_secs(30);
/// Mounting, detaching and copying.
const LONG: Duration = Duration::from_secs(5 * 60);
/// `codesign`, `spctl`, `PlistBuddy`.
const SHORT: Duration = Duration::from_secs(2 * 60);
/// The two hosts GitHub serves release assets from (exact match, https only).
const CDN_HOSTS: [&str; 2] = [
    "release-assets.githubusercontent.com",
    "objects.githubusercontent.com",
];
const CHUNK: usize = 64 * 1024;
const HDIUTIL: &str = "/usr/bin/hdiutil";
const CODESIGN: &str = "/usr/bin/codesign";
const SPCTL: &str = "/usr/sbin/spctl";
const RSYNC: &str = "/usr/bin/rsync";
const PLIST_BUDDY: &str = "/usr/libexec/PlistBuddy";

/// Where an install is. Only whole percents are reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Downloading(u8),
    Verifying,
    Installing,
}

/// Why an install stopped. The card says which, in words; the raw error goes to the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reason {
    NotNewer,
    NotZenithApp,
    /// The app sits where the copy cannot write: a read-only disk image, a translocated copy,
    /// a folder the user does not own.
    ReadOnlyApp,
    Offline,
    /// A status, redirect or host that is not the asset hop GitHub is known to use.
    Unexpected,
    BadSum,
    TooLarge,
    SizeMismatch,
    ChecksumMismatch,
    Mount,
    Signature,
    Team,
    Gatekeeper,
    Version,
    /// The main program is not a single-processor file for the release's processor.
    Arch,
    Disk,
    /// A check or mount step did not finish in time.
    TimedOut,
    /// The copy failed or timed out: the running app may be half copied.
    CopyFailed,
}

impl Reason {
    /// The card's reason line. Everything before the copy is undone, and says so.
    pub(crate) fn message(self) -> String {
        let (sentence, untouched) = match self {
            Reason::NotNewer => ("This update is not newer than the installed version.", true),
            Reason::NotZenithApp => (
                "Zenith is not installed as Zenith.app, so it cannot update itself.",
                true,
            ),
            Reason::ReadOnlyApp => (
                "Zenith cannot write to where it is installed. Move it to your Applications folder, or update it as the user who installed it.",
                true,
            ),
            Reason::Offline => ("You appear to be offline.", true),
            Reason::Unexpected => ("GitHub answered with something unexpected.", true),
            Reason::BadSum => ("The checksum file for this update is not valid.", true),
            Reason::TooLarge => ("The download is larger than announced.", true),
            Reason::SizeMismatch => ("The download is not the size announced.", true),
            Reason::ChecksumMismatch => ("The download did not match its checksum.", true),
            Reason::Mount => ("The update could not be opened.", true),
            Reason::Signature => ("The update's code signature is not valid.", true),
            Reason::Team => (
                "The update's signature is not the Zenith developer's.",
                true,
            ),
            Reason::Gatekeeper => ("macOS does not accept the update.", true),
            Reason::Version => ("The update is not the version announced.", true),
            Reason::Arch => ("The update is not made for this Mac's processor.", true),
            Reason::Disk => ("The update could not be saved to disk.", true),
            Reason::TimedOut => ("Checking the update took too long.", true),
            Reason::CopyFailed => (
                "The update could not be copied into Zenith.app. Reinstall from the release page.",
                false,
            ),
        };
        if untouched {
            format!("{sentence} Nothing was changed.")
        } else {
            sentence.to_string()
        }
    }
}

/// A process that did not finish within its limit.
#[derive(Debug)]
struct TimedOut;

impl std::fmt::Display for TimedOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("timed out")
    }
}

impl std::error::Error for TimedOut {}

/// The system's processes and temp dir, behind one seam so tests fake them.
pub(crate) trait Runner: Send + Sync {
    /// The running `.app`.
    fn app_path(&self) -> anyhow::Result<PathBuf>;
    /// A temp dir only the user can read (0700), removed when dropped.
    fn new_dir(&self) -> BoxFuture<'_, anyhow::Result<tempfile::TempDir>>;
    /// Runs `program` with argv only, no shell, and waits for it. Dropping the future kills it.
    fn run<'a>(
        &'a self,
        program: &'a str,
        args: &'a [OsString],
    ) -> BoxFuture<'a, anyhow::Result<Output>>;
    /// Whether the copy can write into the running app.
    fn app_writable(&self, app: &Path) -> bool;
    /// `hdiutil detach -force <mount>`, best effort, for a destructor: returns at once and
    /// never takes longer than `SHORT` in the background. Once the image is gone, `dir` (the
    /// install's temp dir, which holds the mount) is removed.
    fn detach_now(&self, mount: &Path, dir: &Path);
}

struct SystemRunner {
    app: Option<PathBuf>,
}

pub(crate) fn system_runner(app: Option<PathBuf>) -> Arc<dyn Runner> {
    Arc::new(SystemRunner { app })
}

/// The install's temp dir. The default permissions of `tempfile` are not private.
pub(crate) fn private_dir() -> std::io::Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix("zenith-update-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    builder.tempdir()
}

impl Runner for SystemRunner {
    fn app_path(&self) -> anyhow::Result<PathBuf> {
        self.app.clone().context("not running from an app bundle")
    }

    fn new_dir(&self) -> BoxFuture<'_, anyhow::Result<tempfile::TempDir>> {
        async { Ok(private_dir()?) }.boxed()
    }

    fn run<'a>(
        &'a self,
        program: &'a str,
        args: &'a [OsString],
    ) -> BoxFuture<'a, anyhow::Result<Output>> {
        async move {
            let mut command = util::command::new_command(program);
            command.args(args).kill_on_drop(true);
            Ok(command.output().await?)
        }
        .boxed()
    }

    fn app_writable(&self, app: &Path) -> bool {
        writable(app)
    }

    fn detach_now(&self, mount: &Path, dir: &Path) {
        let mut command = util::command::new_std_command(HDIUTIL);
        command.args(["detach", "-force"]).arg(mount);
        detach_in_background(command, SHORT, Some(dir.to_path_buf()));
    }
}

/// Runs the detach on its own thread, so a destructor (on any thread, the UI's included) never
/// waits for `hdiutil`. A child that outlives `limit` is killed; one that fails has its error
/// output logged. After a good detach `then_remove` (the temp dir) is removed, since the guard
/// may have beaten the dir's own cleanup to it; after a failed one it stays, mount and all.
#[allow(
    clippy::disallowed_methods,
    reason = "a thread of its own: nothing else waits for it"
)]
fn detach_in_background(
    mut command: std::process::Command,
    limit: Duration,
    then_remove: Option<PathBuf>,
) {
    use std::process::Stdio;
    command.stdout(Stdio::null()).stderr(Stdio::piped());
    let spawned = std::thread::Builder::new()
        .name("zenith-detach".into())
        .spawn(move || {
            let mut child = match command.spawn() {
                Ok(child) => child,
                Err(error) => return log::warn!("update install: detach did not start: {error}"),
            };
            let deadline = std::time::Instant::now() + limit;
            loop {
                match child.try_wait() {
                    Ok(Some(status)) if status.success() => break,
                    Ok(Some(status)) => {
                        let mut stderr = String::new();
                        if let Some(mut pipe) = child.stderr.take() {
                            pipe.read_to_string(&mut stderr).ok();
                        }
                        return log::warn!("update install: detach failed: {status}: {stderr}");
                    }
                    Ok(None) if std::time::Instant::now() >= deadline => {
                        log::warn!("update install: detach timed out");
                        child.kill().ok();
                        child.wait().ok();
                        return;
                    }
                    Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                    Err(error) => return log::warn!("update install: detach: {error}"),
                }
            }
            if let Some(dir) = then_remove {
                std::fs::remove_dir_all(dir).ok();
            }
        });
    if let Err(error) = spawned {
        log::warn!("update install: no thread for the detach: {error}");
    }
}

/// Can the copy write into this app? Not from a translocated copy (Gatekeeper runs an app
/// that was never moved from a read-only randomised path), not from a read-only volume, not
/// where this user has no write permission.
pub(crate) fn writable(app: &Path) -> bool {
    use rustix::fs::{Access, StatVfsMountFlags, access, statvfs};
    if app
        .components()
        .any(|c| c.as_os_str() == "AppTranslocation")
    {
        return false;
    }
    access(app, Access::WRITE_OK).is_ok()
        && statvfs(app).is_ok_and(|vfs| !vfs.f_flag.contains(StatVfsMountFlags::RDONLY))
}

/// The attached image. If the install future is dropped while this is armed (a cancel, the app
/// quitting) the destructor detaches it.
struct Mounted {
    runner: Arc<dyn Runner>,
    mount: Option<PathBuf>,
    /// The install's temp dir, which holds the mount.
    dir: PathBuf,
}

impl Mounted {
    fn disarm(&mut self) {
        self.mount = None;
    }
}

impl Drop for Mounted {
    fn drop(&mut self) {
        if let Some(mount) = self.mount.take() {
            self.runner.detach_now(&mount, &self.dir);
        }
    }
}

/// The downgrade guard. It runs before the first request and again right before the copy,
/// on the same `Release` that built the URLs.
fn guard(release: &Release, current: &semver::Version) -> Result<(), Reason> {
    if release.version > *current {
        Ok(())
    } else {
        Err(Reason::NotNewer)
    }
}

fn disk(error: impl std::fmt::Display) -> Reason {
    log::warn!("update install: disk: {error}");
    Reason::Disk
}

fn os(args: &[&OsStr]) -> Vec<OsString> {
    args.iter().map(|arg| (*arg).to_owned()).collect()
}

/// One install, owned by the task that runs it. Dropping the future cancels it: the request is
/// dropped, `kill_on_drop` stops a child, the mount is detached and the temp dir goes away.
pub(crate) struct Job {
    pub(crate) runner: Arc<dyn Runner>,
    pub(crate) http: Arc<dyn HttpClient>,
    pub(crate) release: Release,
    pub(crate) current: semver::Version,
    /// The running version, for the `User-Agent`.
    pub(crate) version: &'static str,
    pub(crate) team_id: Option<&'static str>,
    pub(crate) executor: BackgroundExecutor,
    pub(crate) progress: UnboundedSender<Step>,
}

impl Job {
    pub(crate) async fn run(self) -> Result<(), Reason> {
        guard(&self.release, &self.current)?;
        // Embedded in a requirement later: only what a Team ID can look like.
        if let Some(team) = self.team_id
            && (team.len() != 10 || !team.bytes().all(|b| b.is_ascii_alphanumeric()))
        {
            log::warn!("update install: the baked-in Team ID is not valid");
            return Err(Reason::Team);
        }
        let app = self.runner.app_path().map_err(|error| {
            log::warn!("update install: no app path: {error:#}");
            Reason::NotZenithApp
        })?;
        if app.file_name() != Some(OsStr::new(APP_NAME)) {
            return Err(Reason::NotZenithApp);
        }
        // Before any request: a download that cannot be installed is wasted, and a copy into a
        // read-only place fails half way.
        if !self.runner.app_writable(&app) {
            return Err(Reason::ReadOnlyApp);
        }
        // Declared before `mounted`. On the normal path the mount is detached before the dir
        // goes. On drop the guard only starts the detach thread, which removes the dir after.
        let dir = self.runner.new_dir().await.map_err(disk)?;
        let dmg = dir.path().join("Zenith.dmg");

        let expected = self.fetch_sum().await?;
        self.download(&dmg).await?;

        self.report(Step::Verifying);
        let len = std::fs::metadata(&dmg).map_err(disk)?.len();
        if len != self.release.dmg_size {
            return Err(Reason::SizeMismatch);
        }
        if sha256(&dmg).map_err(disk)? != expected {
            return Err(Reason::ChecksumMismatch);
        }

        // Only now is anything mounted, and only once: the same mount is checked and copied.
        let mount = dir.path().join("verify");
        std::fs::create_dir(&mount).map_err(disk)?;
        let mut mounted = Mounted {
            runner: self.runner.clone(),
            mount: Some(mount.clone()),
            dir: dir.path().to_path_buf(),
        };
        self.attach(&dmg, &mount, &mut mounted).await?;

        let result = async {
            let source = mount.join(APP_NAME);
            self.check_app(&source).await?;
            guard(&self.release, &self.current)?;
            self.report(Step::Installing);
            self.copy(&source, &app).await
        }
        .await;

        // Always, so the temp dir can be deleted. A detach that fails here leaves the guard
        // armed: it tries again when it is dropped.
        let detached = self
            .ok(
                HDIUTIL,
                &["detach".as_ref(), "-force".as_ref(), mount.as_os_str()],
                LONG,
                Reason::Mount,
            )
            .await;
        if detached.is_ok() {
            mounted.disarm();
        }
        result
    }

    fn report(&self, step: Step) {
        // The receiver is gone when the install was cancelled; the task is about to be dropped.
        self.progress.unbounded_send(step).ok();
    }

    async fn get(&self, url: &str) -> Result<Response<AsyncBody>, Reason> {
        Ok(get_asset(&self.http, url, self.version).await?)
    }

    /// The `.sha256`, in its own request, capped at `MAX_SUM + 1` bytes, 15 s in all.
    async fn fetch_sum(&self) -> Result<[u8; 32], Reason> {
        let exchange = async {
            let response = self.get(&self.release.sum_url()).await?;
            let mut body = Vec::new();
            response
                .into_body()
                .take(feed::MAX_SUM as u64 + 1)
                .read_to_end(&mut body)
                .await
                .map_err(|error| {
                    log::warn!("update install: reading the checksum failed: {error}");
                    Reason::Offline
                })?;
            // The DMG's name, not the `.sha256`'s: that is what `shasum` wrote.
            feed::parse_sum(&body, &self.release.dmg_name()).map_err(|error| {
                log::warn!("update install: bad checksum file: {error:#}");
                Reason::BadSum
            })
        };
        select_biased! {
            result = exchange.fuse() => result,
            _ = self.executor.timer(SUM_TIMEOUT).fuse() => {
                log::warn!("update install: the checksum request timed out");
                Err(Reason::Offline)
            }
        }
    }

    /// Streams the DMG to `path` and stops as soon as more than `dmg_size` bytes arrive: it
    /// never asks the body for more than one byte past the announced size.
    async fn download(&self, path: &Path) -> Result<(), Reason> {
        let total = self.release.dmg_size;
        let response = self.get(&self.release.dmg_url()).await?;
        let announced = response
            .headers()
            .get(CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<u64>().ok());
        if announced.is_some_and(|announced| announced > total) {
            return Err(Reason::TooLarge);
        }
        let mut body = response.into_body();
        // ponytail: blocking writes on the executor thread; the install task is a background one.
        let mut file = std::fs::File::create(path).map_err(disk)?;
        let mut buffer = vec![0u8; CHUNK];
        let (mut got, mut last) = (0u64, 0u8);
        loop {
            let room = usize::try_from(total - got).unwrap_or(usize::MAX);
            let want = buffer.len().min(room.saturating_add(1));
            let read = select_biased! {
                read = body.read(&mut buffer[..want]).fuse() => read.map_err(|error| {
                    log::warn!("update install: download failed: {error}");
                    Reason::Offline
                })?,
                _ = self.executor.timer(STALL).fuse() => {
                    log::warn!("update install: the download stalled");
                    return Err(Reason::Offline);
                }
            };
            if read == 0 {
                break;
            }
            got += read as u64;
            if got > total {
                return Err(Reason::TooLarge);
            }
            file.write_all(&buffer[..read]).map_err(disk)?;
            let percent = u8::try_from(got.saturating_mul(100) / total.max(1)).unwrap_or(100);
            if percent != last {
                last = percent;
                self.report(Step::Downloading(percent));
            }
        }
        file.flush().map_err(disk)
    }

    /// Mounts the verified file read-only at `mount`. The guard is armed before the call: a
    /// timeout may leave the image attached. A failed `hdiutil` has attached nothing.
    async fn attach(&self, dmg: &Path, mount: &Path, mounted: &mut Mounted) -> Result<(), Reason> {
        let args = os(&[
            "attach".as_ref(),
            "-nobrowse".as_ref(),
            "-readonly".as_ref(),
            "-noautoopen".as_ref(),
            "-mountpoint".as_ref(),
            mount.as_os_str(),
            dmg.as_os_str(),
        ]);
        match self.exec(HDIUTIL, &args, LONG).await {
            Ok(output) if output.status.success() => Ok(()),
            Err(error) if error.is::<TimedOut>() => Err(Reason::TimedOut),
            _ => {
                mounted.disarm();
                Err(Reason::Mount)
            }
        }
    }

    /// D9, on the mounted `<mount>/Zenith.app`. Always: a real directory (not a link) that
    /// `codesign --verify --deep --strict` accepts. With a Team ID baked in, `codesign` also
    /// requires the signature to be Apple-anchored with that Team ID and Gatekeeper accepts the
    /// app. Always: the app's version is the announced one, and its program is for the release's
    /// processor.
    async fn check_app(&self, app: &Path) -> Result<(), Reason> {
        // Not a link: `codesign` would follow it out of the image.
        let is_dir = std::fs::symlink_metadata(app).is_ok_and(|meta| meta.file_type().is_dir());
        if !is_dir {
            log::warn!("update install: the image has no {app:?}");
            return Err(Reason::Signature);
        }
        let mut args = os(&["--verify".as_ref(), "--deep".as_ref(), "--strict".as_ref()]);
        let mut failure = Reason::Signature;
        if let Some(team) = self.team_id {
            args.push(
                format!("-R=anchor apple generic and certificate leaf[subject.OU] = \"{team}\"")
                    .into(),
            );
            failure = Reason::Team;
        }
        args.push(app.as_os_str().to_owned());
        self.ok_args(CODESIGN, &args, SHORT, failure).await?;
        if self.team_id.is_some() {
            self.ok(
                SPCTL,
                &[
                    "--assess".as_ref(),
                    "--type".as_ref(),
                    "execute".as_ref(),
                    app.as_os_str(),
                ],
                SHORT,
                Reason::Gatekeeper,
            )
            .await?;
        }
        // `script/bundle-mac` stamps the release version into Info.plist; see UI-13 plan section
        // 6b, item 11. A genuine older DMG uploaded under a newer tag passes the signature
        // checks too, so compare the version, with or without a Team ID.
        let plist = app.join("Contents/Info.plist");
        let version = self
            .ok(
                PLIST_BUDDY,
                &[
                    "-c".as_ref(),
                    "Print :CFBundleShortVersionString".as_ref(),
                    plist.as_os_str(),
                ],
                SHORT,
                Reason::Version,
            )
            .await?;
        if String::from_utf8_lossy(&version.stdout).trim() != self.release.version.to_string() {
            return Err(Reason::Version);
        }
        if made_for(app, self.release.arch) {
            Ok(())
        } else {
            log::warn!(
                "update install: the program is not for {:?}",
                self.release.arch
            );
            Err(Reason::Arch)
        }
    }

    /// The copy upstream's installer makes, from the mount that was just checked:
    /// `rsync -av --delete --exclude Icon? <mount>/Zenith.app/ <running app>`. A failure or a
    /// timeout may leave the app half copied.
    async fn copy(&self, source: &Path, app: &Path) -> Result<(), Reason> {
        let mut source = source.as_os_str().to_owned();
        source.push("/");
        let args = os(&[
            "-av".as_ref(),
            "--delete".as_ref(),
            "--exclude".as_ref(),
            "Icon?".as_ref(),
            &source,
            app.as_os_str(),
        ]);
        self.ok_args(RSYNC, &args, LONG, Reason::CopyFailed)
            .await
            .map(drop)
            .map_err(|_| Reason::CopyFailed)
    }

    /// One process under a time limit; a timeout is a `TimedOut` error. Dropping the future
    /// kills the child.
    async fn exec(
        &self,
        program: &str,
        args: &[OsString],
        limit: Duration,
    ) -> anyhow::Result<Output> {
        select_biased! {
            result = self.runner.run(program, args).fuse() => result.inspect_err(|error| {
                log::warn!("update install: {program} did not run: {error:#}");
            }),
            _ = self.executor.timer(limit).fuse() => {
                log::warn!("update install: {program} timed out");
                Err(TimedOut.into())
            }
        }
    }

    /// `exec`, then success is required: a non-zero exit or a spawn error is `otherwise`, a
    /// timeout is `TimedOut`.
    async fn ok_args(
        &self,
        program: &str,
        args: &[OsString],
        limit: Duration,
        otherwise: Reason,
    ) -> Result<Output, Reason> {
        match self.exec(program, args, limit).await {
            Ok(output) if output.status.success() => Ok(output),
            Ok(_) => Err(otherwise),
            Err(error) if error.is::<TimedOut>() => Err(Reason::TimedOut),
            Err(_) => Err(otherwise),
        }
    }

    async fn ok(
        &self,
        program: &str,
        args: &[&OsStr],
        limit: Duration,
        otherwise: Reason,
    ) -> Result<Output, Reason> {
        self.ok_args(program, &os(args), limit, otherwise).await
    }
}

/// Whether the app's main program is a regular file for `arch`. Nothing on the way to it may be
/// a link, and it is looked at before it is opened: opening a pipe would hang. Anything that
/// cannot be read is `false`.
fn made_for(app: &Path, arch: Arch) -> bool {
    let is_dir = |path: &str| {
        std::fs::symlink_metadata(app.join(path)).is_ok_and(|meta| meta.file_type().is_dir())
    };
    let program = app.join(PROGRAM);
    if !is_dir("Contents")
        || !is_dir("Contents/MacOS")
        || !std::fs::symlink_metadata(&program).is_ok_and(|meta| meta.file_type().is_file())
    {
        return false;
    }
    let mut header = [0u8; 8];
    let read = std::fs::File::open(&program).and_then(|mut file| file.read_exact(&mut header));
    let expected = match arch {
        Arch::Aarch64 => ARM64_HEADER,
        Arch::X86_64 => X86_64_HEADER,
    };
    read.is_ok() && header == expected
}

/// SHA-256 of a file, read in chunks.
fn sha256(path: &Path) -> std::io::Result<[u8; 32]> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; CHUNK];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok(hasher.finalize().into());
        }
        hasher.update(&buffer[..read]);
    }
}

/// Why an asset request gave no answer to read.
#[derive(Debug)]
pub(crate) enum AssetError {
    Offline,
    /// An address, host or answer that is not accepted.
    Refused,
    /// GitHub itself answered with this status. One from the CDN is `Refused`: GitHub's redirect
    /// already said that the asset exists.
    Status(StatusCode),
}

impl From<AssetError> for Reason {
    fn from(error: AssetError) -> Self {
        match error {
            AssetError::Offline => Reason::Offline,
            AssetError::Refused | AssetError::Status(_) => Reason::Unexpected,
        }
    }
}

/// `GET url`: https on every hop and no automatic redirects. GitHub answers an asset with
/// one redirect to its CDN; that hop is followed here, by hand, to an https
/// `CDN_HOSTS` host only.
pub(crate) async fn get_asset(
    http: &Arc<dyn HttpClient>,
    url: &str,
    version: &str,
) -> Result<Response<AsyncBody>, AssetError> {
    let mut url = url.to_string();
    for hop in 0..2 {
        let uri: Uri = url.parse().map_err(|error| {
            log::warn!("update install: bad address: {error}");
            AssetError::Refused
        })?;
        let host_ok = hop == 0 || uri.host().is_some_and(|host| CDN_HOSTS.contains(&host));
        if uri.scheme_str() != Some("https") || !host_ok {
            log::warn!("update install: refusing {uri}");
            return Err(AssetError::Refused);
        }
        let request = Request::builder()
            .method(Method::GET)
            .uri(uri)
            .header("User-Agent", format!("Zenith/{version}"))
            .header("Accept", "application/octet-stream")
            .follow_redirects(RedirectPolicy::NoFollow)
            .body(AsyncBody::empty())
            .map_err(|error| {
                log::warn!("update install: bad request: {error}");
                AssetError::Refused
            })?;
        let response = http.send(request).await.map_err(|error| {
            log::warn!("update install: request failed: {error:#}");
            AssetError::Offline
        })?;
        let status = response.status();
        if status == StatusCode::OK {
            return Ok(response);
        }
        let location = response
            .headers()
            .get(LOCATION)
            .and_then(|value| value.to_str().ok());
        match location {
            Some(location) if hop == 0 && status.is_redirection() => {
                url = location.to_string();
            }
            _ => {
                log::warn!("update install: GitHub answered {status}");
                return Err(if hop == 0 {
                    AssetError::Status(status)
                } else {
                    AssetError::Refused
                });
            }
        }
    }
    Err(AssetError::Refused)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::{
        os::unix::process::ExitStatusExt as _,
        sync::atomic::{AtomicUsize, Ordering},
    };

    use futures::channel::mpsc::UnboundedReceiver;
    use gpui::TestAppContext;
    use parking_lot::Mutex;

    use super::*;
    use crate::check::tests::{Net, Reply, client, ok, status};

    const DMG: &[u8] = b"zenith";
    /// The first bytes of an arm64 and of an Intel program, written out: the constants are
    /// under test.
    const ARM: &[u8] = &[0xcf, 0xfa, 0xed, 0xfe, 0x0c, 0x00, 0x00, 0x01];
    const INTEL: &[u8] = &[0xcf, 0xfa, 0xed, 0xfe, 0x07, 0x00, 0x00, 0x01];
    const TEAM: &str = "ABCDE12345";

    pub(crate) fn release(version: &str, size: u64) -> Release {
        Release {
            version: semver::Version::parse(version).unwrap(),
            dmg_size: size,
            arch: Arch::Aarch64,
        }
    }

    pub(crate) fn sum_for(bytes: &[u8], version: &str) -> Vec<u8> {
        format!(
            "{:x}  Zenith-{version}-aarch64.dmg\n",
            Sha256::digest(bytes)
        )
        .into_bytes()
    }

    /// `Contents/MacOS/zed` in the fake image.
    #[derive(Clone, Copy, Debug)]
    pub(crate) enum Program {
        /// A file with these bytes.
        File(&'static [u8]),
        Missing,
        /// A link to a good arm64 file.
        Link,
        /// `Contents/MacOS` is a link to a folder with a good arm64 file.
        LinkedFolder,
    }

    impl Program {
        fn write(self, mount: &Path, app: &Path) -> std::io::Result<()> {
            use std::os::unix::fs::symlink;
            let folder = app.join("Contents/MacOS");
            let program = folder.join("zed");
            let elsewhere = mount.join("elsewhere");
            std::fs::create_dir_all(&elsewhere)?;
            std::fs::write(elsewhere.join("zed"), ARM)?;
            std::fs::create_dir_all(app.join("Contents"))?;
            if matches!(self, Program::LinkedFolder) {
                return symlink(&elsewhere, &folder);
            }
            std::fs::create_dir(&folder)?;
            match self {
                Program::File(bytes) => std::fs::write(&program, bytes),
                Program::Link => symlink(elsewhere.join("zed"), &program),
                Program::Missing | Program::LinkedFolder => Ok(()),
            }
        }
    }

    /// What the fake system does; the default is a healthy, signed image.
    #[derive(Clone)]
    pub(crate) struct Setup {
        pub(crate) app: &'static str,
        pub(crate) attach: i32,
        pub(crate) app_in_image: bool,
        pub(crate) program: Program,
        pub(crate) codesign: i32,
        pub(crate) team: &'static str,
        pub(crate) spctl: i32,
        pub(crate) plist_version: &'static str,
        pub(crate) install_ok: bool,
        /// The call (by tag) that never returns.
        pub(crate) hang: Option<&'static str>,
        /// Whether the running app can be written to.
        pub(crate) writable: bool,
    }

    impl Default for Setup {
        fn default() -> Self {
            Self {
                app: "/Applications/Zenith.app",
                attach: 0,
                app_in_image: true,
                program: Program::File(ARM),
                codesign: 0,
                team: TEAM,
                spctl: 0,
                plist_version: "0.1.1",
                install_ok: true,
                hang: None,
                writable: true,
            }
        }
    }

    #[derive(Default)]
    pub(crate) struct Fake {
        pub(crate) setup: Setup,
        /// One short tag per call, in order: attach, codesign-verify, spctl, version, rsync,
        /// detach, and detach-drop for the destructor's blocking detach.
        pub(crate) calls: Mutex<Vec<&'static str>>,
        /// The full argv of every `hdiutil attach`.
        pub(crate) attach_args: Mutex<Vec<Vec<String>>>,
        /// The full argv of `codesign --verify`.
        pub(crate) codesign_args: Mutex<Vec<String>>,
        /// The full argv of the `PlistBuddy` version read.
        pub(crate) plist_args: Mutex<Vec<String>>,
        /// The full argv of every `rsync`.
        pub(crate) rsync_args: Mutex<Vec<Vec<String>>>,
        pub(crate) dir: Mutex<Option<PathBuf>>,
        /// The temp dir the guard was told to clean up after the detach.
        pub(crate) detach_dir: Mutex<Option<PathBuf>>,
    }

    impl Fake {
        pub(crate) fn with(setup: Setup) -> Arc<Self> {
            Arc::new(Self {
                setup,
                ..Default::default()
            })
        }

        pub(crate) fn calls(&self) -> Vec<&'static str> {
            self.calls.lock().clone()
        }

        pub(crate) fn rsyncs(&self) -> usize {
            self.rsync_args.lock().len()
        }

        fn exit(code: i32, stdout: &str, stderr: &str) -> Output {
            Output {
                status: std::process::ExitStatus::from_raw(code << 8),
                stdout: stdout.as_bytes().to_vec(),
                stderr: stderr.as_bytes().to_vec(),
            }
        }
    }

    impl Runner for Fake {
        fn app_path(&self) -> anyhow::Result<PathBuf> {
            Ok(PathBuf::from(self.setup.app))
        }

        fn new_dir(&self) -> BoxFuture<'_, anyhow::Result<tempfile::TempDir>> {
            async move {
                let dir = private_dir()?;
                *self.dir.lock() = Some(dir.path().to_path_buf());
                Ok(dir)
            }
            .boxed()
        }

        fn app_writable(&self, _app: &Path) -> bool {
            self.setup.writable
        }

        fn detach_now(&self, mount: &Path, dir: &Path) {
            self.calls.lock().push("detach-drop");
            *self.detach_dir.lock() = Some(dir.to_path_buf());
            std::fs::remove_dir_all(mount).ok();
        }

        fn run<'a>(
            &'a self,
            program: &'a str,
            args: &'a [OsString],
        ) -> BoxFuture<'a, anyhow::Result<Output>> {
            async move {
                let args: Vec<String> = args
                    .iter()
                    .map(|arg| arg.to_string_lossy().into_owned())
                    .collect();
                let first = args.first().map(String::as_str);
                let last = args.last().map(String::as_str).unwrap_or_default();
                let (tag, output) = match (Path::new(program).file_name(), first) {
                    (Some(name), Some("attach")) if name == "hdiutil" => {
                        self.attach_args.lock().push(args.clone());
                        if self.setup.attach == 0 {
                            let mount = args
                                .iter()
                                .position(|arg| arg == "-mountpoint")
                                .and_then(|at| args.get(at + 1))
                                .expect("-mountpoint");
                            if self.setup.app_in_image {
                                let app = Path::new(mount).join("Zenith.app");
                                std::fs::create_dir_all(&app)?;
                                self.setup.program.write(Path::new(mount), &app)?;
                            }
                        }
                        ("attach", Self::exit(self.setup.attach, "", ""))
                    }
                    (Some(name), Some("detach")) if name == "hdiutil" => {
                        std::fs::remove_dir_all(last).ok();
                        ("detach", Self::exit(0, "", ""))
                    }
                    (Some(name), Some("--verify")) if name == "codesign" => {
                        *self.codesign_args.lock() = args.clone();
                        // With a requirement, the fake image is "signed" by `setup.team` only.
                        let signed_by_other = args
                            .iter()
                            .find_map(|arg| arg.strip_prefix("-R="))
                            .is_some_and(|req| !req.ends_with(&format!("\"{}\"", self.setup.team)));
                        let code = if signed_by_other {
                            3
                        } else {
                            self.setup.codesign
                        };
                        ("codesign-verify", Self::exit(code, "", ""))
                    }
                    (Some(name), _) if name == "spctl" => {
                        ("spctl", Self::exit(self.setup.spctl, "", ""))
                    }
                    (Some(name), _) if name == "PlistBuddy" => {
                        *self.plist_args.lock() = args.clone();
                        (
                            "version",
                            Self::exit(0, &format!("{}\n", self.setup.plist_version), ""),
                        )
                    }
                    (Some(name), _) if name == "rsync" => {
                        self.rsync_args.lock().push(args.clone());
                        (
                            "rsync",
                            Self::exit(i32::from(!self.setup.install_ok), "", ""),
                        )
                    }
                    _ => panic!("unexpected command {program} {args:?}"),
                };
                self.calls.lock().push(tag);
                if self.setup.hang == Some(tag) {
                    futures::future::pending::<()>().await;
                }
                Ok(output)
            }
            .boxed()
        }
    }

    struct Ran {
        result: Result<(), Reason>,
        net: Net,
        fake: Arc<Fake>,
        steps: UnboundedReceiver<Step>,
    }

    async fn run_with(
        cx: &mut TestAppContext,
        release: Release,
        current: &str,
        team: Option<&'static str>,
        fake: Arc<Fake>,
        replies: impl Fn(usize) -> Reply + Send + Sync + 'static,
    ) -> Ran {
        let (http, net) = client(replies);
        let (progress, steps) = futures::channel::mpsc::unbounded();
        let job = Job {
            runner: fake.clone(),
            http,
            release,
            current: semver::Version::parse(current).unwrap(),
            version: "0.1.0",
            team_id: team,
            executor: cx.executor(),
            progress,
        };
        let result = cx.executor().spawn(job.run()).await;
        Ran {
            result,
            net,
            fake,
            steps,
        }
    }

    /// The healthy site: the checksum of `DMG`, then `DMG` itself.
    fn site(n: usize) -> Reply {
        match n {
            0 => ok(sum_for(DMG, "0.1.1")),
            _ => ok(DMG.to_vec()),
        }
    }

    fn healthy() -> Arc<Fake> {
        Fake::with(Setup::default())
    }

    #[gpui::test]
    async fn test_install_happy_path_unsigned_gate(cx: &mut TestAppContext) {
        let mut ran = run_with(cx, release("0.1.1", 6), "0.1.0", None, healthy(), site).await;
        assert_eq!(ran.result, Ok(()));
        // One mount, checked and copied from, then detached; spctl never (no Team ID).
        assert_eq!(
            ran.fake.calls(),
            ["attach", "codesign-verify", "version", "rsync", "detach"]
        );
        let dir = ran.fake.dir.lock().clone().unwrap();
        let attaches = ran.fake.attach_args.lock().clone();
        assert_eq!(attaches.len(), 1, "exactly one attach per install");
        let attach = &attaches[0];
        assert_eq!(
            attach[..3],
            ["attach", "-nobrowse", "-readonly"],
            "{attach:?}"
        );
        // The image is the very file that was hashed, mounted at a point inside the private dir.
        let at = attach.iter().position(|a| a == "-mountpoint").unwrap();
        let mount = attach[at + 1].clone();
        assert_eq!(mount, dir.join("verify").to_string_lossy());
        assert_eq!(
            attach.last().map(String::as_str),
            Some(&*dir.join("Zenith.dmg").to_string_lossy())
        );
        // The copy reads from that same mount (what was checked) and writes the running app,
        // with the flags upstream's installer uses.
        let rsyncs = ran.fake.rsync_args.lock().clone();
        assert_eq!(
            rsyncs,
            [vec![
                "-av".to_string(),
                "--delete".into(),
                "--exclude".into(),
                "Icon?".into(),
                format!("{mount}/Zenith.app/"),
                "/Applications/Zenith.app".into(),
            ]]
        );
        // The codesign check ran on the same mount.
        assert_eq!(
            ran.fake.codesign_args.lock().last().map(String::as_str),
            Some(&*format!("{mount}/Zenith.app"))
        );
        // And so did the version read: the plist of the app that rsync copies.
        assert_eq!(
            *ran.fake.plist_args.lock(),
            [
                "-c".to_string(),
                "Print :CFBundleShortVersionString".into(),
                format!("{mount}/Zenith.app/Contents/Info.plist"),
            ]
        );
        // Only the two URLs Zenith builds, each with Zenith's own User-Agent, redirects off.
        assert_eq!(ran.net.requests(), 2);
        for (n, url) in [
            (0, release("0.1.1", 6).sum_url()),
            (1, release("0.1.1", 6).dmg_url()),
        ] {
            ran.net.nth(n, |r| {
                assert_eq!(r.uri, url);
                assert_eq!(r.header("user-agent"), Some("Zenith/0.1.0"));
                assert_eq!(r.redirect, Some(RedirectPolicy::NoFollow));
            });
        }
        let mut seen = Vec::new();
        while let Ok(step) = ran.steps.try_recv() {
            seen.push(step);
        }
        assert_eq!(
            seen,
            [Step::Downloading(100), Step::Verifying, Step::Installing]
        );
    }

    async fn run_default(
        cx: &mut TestAppContext,
        fake: Arc<Fake>,
        team: Option<&'static str>,
        replies: impl Fn(usize) -> Reply + Send + Sync + 'static,
    ) -> Ran {
        run_with(cx, release("0.1.1", 6), "0.1.0", team, fake, replies).await
    }

    #[gpui::test]
    async fn test_checksum_mismatch(cx: &mut TestAppContext) {
        let replies = |n| match n {
            0 => ok(sum_for(b"other", "0.1.1")),
            _ => ok(DMG.to_vec()),
        };
        let ran = run_default(cx, healthy(), None, replies).await;
        assert_eq!(ran.result, Err(Reason::ChecksumMismatch));
        assert_eq!(
            Reason::ChecksumMismatch.message(),
            "The download did not match its checksum. Nothing was changed."
        );
        // Nothing was mounted and nothing copied.
        assert_eq!(ran.fake.calls(), Vec::<&str>::new());
    }

    #[gpui::test]
    async fn test_size_mismatch_comes_before_the_checksum(cx: &mut TestAppContext) {
        // The announced size is 7, the body 6 bytes. The checksum is wrong too, and the size
        // error wins: the size is checked first.
        let replies = |n| match n {
            0 => ok(sum_for(b"other", "0.1.1")),
            _ => ok(DMG.to_vec()),
        };
        let ran = run_with(cx, release("0.1.1", 7), "0.1.0", None, healthy(), replies).await;
        assert_eq!(ran.result, Err(Reason::SizeMismatch));
        assert_eq!(ran.fake.calls(), Vec::<&str>::new());
    }

    #[gpui::test]
    async fn test_downgrade_refused_before_any_request(cx: &mut TestAppContext) {
        let ran = run_with(cx, release("0.1.1", 6), "0.2.0", None, healthy(), |_| {
            panic!("no request")
        })
        .await;
        assert_eq!(ran.result, Err(Reason::NotNewer));
        assert_eq!(
            Reason::NotNewer.message(),
            "This update is not newer than the installed version. Nothing was changed."
        );
        assert_eq!(ran.net.requests(), 0);
        assert!(ran.fake.dir.lock().is_none(), "not even a temp dir");
        // An equal version is not newer either.
        let ran = run_with(cx, release("0.1.1", 6), "0.1.1", None, healthy(), |_| {
            panic!("no request")
        })
        .await;
        assert_eq!(ran.result, Err(Reason::NotNewer));
    }

    #[gpui::test]
    async fn test_codesign_fails(cx: &mut TestAppContext) {
        let fake = Fake::with(Setup {
            codesign: 1,
            ..Setup::default()
        });
        let ran = run_default(cx, fake, None, site).await;
        assert_eq!(ran.result, Err(Reason::Signature));
        assert_eq!(ran.fake.calls(), ["attach", "codesign-verify", "detach"]);
    }

    #[gpui::test]
    async fn test_team_id_gate(cx: &mut TestAppContext) {
        // Signed by someone else: the requirement fails, and that is all that is asked of
        // `codesign` (no `TeamIdentifier=` is read out of its text).
        let wrong = Fake::with(Setup {
            team: "ZZZZZ99999",
            ..Setup::default()
        });
        let ran = run_default(cx, wrong, Some(TEAM), site).await;
        assert_eq!(ran.result, Err(Reason::Team));
        assert_eq!(ran.fake.calls(), ["attach", "codesign-verify", "detach"]);

        let ran = run_default(cx, healthy(), Some(TEAM), site).await;
        assert_eq!(ran.result, Ok(()));
        assert_eq!(
            ran.fake.calls(),
            [
                "attach",
                "codesign-verify",
                "spctl",
                "version",
                "rsync",
                "detach"
            ]
        );
        let args = ran.fake.codesign_args.lock().clone();
        assert_eq!(
            args[..4],
            [
                "--verify",
                "--deep",
                "--strict",
                "-R=anchor apple generic and certificate leaf[subject.OU] = \"ABCDE12345\""
            ],
            "{args:?}"
        );
    }

    #[gpui::test]
    async fn test_a_read_only_app_is_refused_before_any_request(cx: &mut TestAppContext) {
        let fake = Fake::with(Setup {
            writable: false,
            ..Setup::default()
        });
        let ran = run_default(cx, fake, None, |_| panic!("no request")).await;
        assert_eq!(ran.result, Err(Reason::ReadOnlyApp));
        assert_eq!(ran.net.requests(), 0);
        assert!(ran.fake.dir.lock().is_none());
        assert_eq!(ran.fake.calls(), Vec::<&str>::new());
        let text = Reason::ReadOnlyApp.message();
        assert!(text.ends_with(" Nothing was changed."), "{text}");
        assert!(
            text.contains("Move it to your Applications folder"),
            "{text}"
        );
    }

    #[test]
    fn test_where_an_app_can_be_updated() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = private_dir().unwrap();
        // A translocated copy, by path alone: the directory is there and writable.
        let moved = dir.path().join("AppTranslocation/ABC/d/Zenith.app");
        std::fs::create_dir_all(&moved).unwrap();
        assert!(!writable(&moved));
        // A directory the user can write to, and one they cannot.
        let app = dir.path().join("Zenith.app");
        std::fs::create_dir(&app).unwrap();
        assert!(writable(&app));
        std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o500)).unwrap();
        assert!(!writable(&app));
        std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(!writable(&dir.path().join("missing.app")));
    }

    #[test]
    fn test_a_detach_never_waits_and_is_killed_when_it_hangs() {
        use std::time::Instant;
        let dir = private_dir().unwrap();
        let sh = |script: &str| {
            let mut command = util::command::new_std_command("/bin/sh");
            command.arg("-c").arg(script);
            command
        };
        // Returns at once even though the command takes a second.
        let (slow, killed) = (dir.path().join("slow"), dir.path().join("killed"));
        let started = Instant::now();
        detach_in_background(
            sh(&format!("sleep 1; touch '{}'", killed.display())),
            Duration::from_millis(150),
            None,
        );
        assert!(
            started.elapsed() < Duration::from_millis(100),
            "{:?}",
            started.elapsed()
        );
        // A good one finishes its work and then removes the dir it is told to.
        let gone = dir.path().join("gone");
        std::fs::create_dir(&gone).unwrap();
        detach_in_background(
            sh(&format!("touch '{}'", slow.display())),
            Duration::from_secs(10),
            Some(gone.clone()),
        );
        std::thread::sleep(Duration::from_millis(1500));
        assert!(slow.exists(), "a detach that ends in time ran");
        assert!(!gone.exists(), "and the dir is removed after it");
        // The hung one was killed at its limit, before it could finish.
        assert!(!killed.exists(), "killed after the limit");
    }

    #[test]
    fn test_a_failed_detach_keeps_the_dir_because_the_image_may_still_be_mounted() {
        let dir = private_dir().unwrap();
        let keep = dir.path().join("keep");
        std::fs::create_dir(&keep).unwrap();
        let mut command = util::command::new_std_command("/bin/sh");
        command.arg("-c").arg("echo busy >&2; exit 1");
        detach_in_background(command, Duration::from_secs(10), Some(keep.clone()));
        std::thread::sleep(Duration::from_millis(500));
        assert!(
            keep.exists(),
            "removing it would try to delete into the mount"
        );
    }

    #[gpui::test]
    async fn test_a_team_id_that_is_not_a_team_id_is_not_put_in_a_requirement(
        cx: &mut TestAppContext,
    ) {
        for team in ["", "ABC", "ABCDE1234\"", "ABCDE12345 or anchor apple"] {
            let ran = run_default(cx, healthy(), Some(team), site).await;
            assert_eq!(ran.result, Err(Reason::Team), "{team:?}");
            // Refused up front: no request, no temp dir, no process.
            assert_eq!(ran.net.requests(), 0, "{team:?}");
            assert!(ran.fake.dir.lock().is_none(), "{team:?}");
            assert_eq!(ran.fake.calls(), Vec::<&str>::new(), "{team:?}");
        }
    }

    #[gpui::test]
    async fn test_spctl_rejects(cx: &mut TestAppContext) {
        let fake = Fake::with(Setup {
            spctl: 3,
            ..Setup::default()
        });
        let ran = run_default(cx, fake, Some(TEAM), site).await;
        assert_eq!(ran.result, Err(Reason::Gatekeeper));
        assert!(!ran.fake.calls().contains(&"rsync"));
    }

    #[gpui::test]
    async fn test_old_ad_hoc_dmg_under_a_new_tag_is_refused(cx: &mut TestAppContext) {
        let fake = Fake::with(Setup {
            plist_version: "0.1.0",
            ..Setup::default()
        });
        let ran = run_default(cx, fake, None, site).await;
        assert_eq!(ran.result, Err(Reason::Version));
        assert!(!ran.fake.calls().contains(&"rsync"));
        assert_eq!(ran.fake.calls().last(), Some(&"detach"));
    }

    #[gpui::test]
    async fn test_old_dmg_under_a_new_tag_is_refused(cx: &mut TestAppContext) {
        let fake = Fake::with(Setup {
            plist_version: "0.1.0",
            ..Setup::default()
        });
        let ran = run_default(cx, fake, Some(TEAM), site).await;
        assert_eq!(ran.result, Err(Reason::Version));
        assert_eq!(ran.fake.calls().last(), Some(&"detach"));
    }

    #[gpui::test]
    async fn test_bad_sum_file(cx: &mut TestAppContext) {
        let replies = |n| match n {
            0 => ok(b"zz  Zenith-0.1.1-aarch64.dmg\n".to_vec()),
            _ => ok(DMG.to_vec()),
        };
        let ran = run_default(cx, healthy(), None, replies).await;
        assert_eq!(ran.result, Err(Reason::BadSum));
        assert_eq!(ran.net.requests(), 1, "the DMG is never requested");
    }

    #[gpui::test]
    async fn test_checksum_for_another_file_name_is_refused(cx: &mut TestAppContext) {
        // The `.sha256` names the DMG; one that names itself is not what `shasum` wrote.
        let line = format!(
            "{:x}  Zenith-0.1.1-aarch64.dmg.sha256\n",
            Sha256::digest(DMG)
        );
        let ran = run_default(cx, healthy(), None, move |_| ok(line.clone().into_bytes())).await;
        assert_eq!(ran.result, Err(Reason::BadSum));
    }

    #[gpui::test]
    async fn test_the_checksum_read_is_capped(cx: &mut TestAppContext) {
        let asked = Arc::new(AtomicUsize::new(0));
        let counter = asked.clone();
        let ran = run_default(cx, healthy(), None, move |_| {
            Reply::Counting(counter.clone())
        })
        .await;
        assert_eq!(ran.result, Err(Reason::BadSum));
        assert!(asked.load(Ordering::SeqCst) <= feed::MAX_SUM + 1);
        assert_eq!(ran.net.requests(), 1);
    }

    #[gpui::test]
    async fn test_oversized_download_stops_early(cx: &mut TestAppContext) {
        let asked = Arc::new(AtomicUsize::new(0));
        let counter = asked.clone();
        let ran = run_default(cx, healthy(), None, move |n| match n {
            0 => ok(sum_for(DMG, "0.1.1")),
            _ => Reply::Counting(counter.clone()),
        })
        .await;
        assert_eq!(ran.result, Err(Reason::TooLarge));
        // The announced size is 6: at most one byte more is ever asked of the body.
        assert!(
            asked.load(Ordering::SeqCst) <= 7,
            "{}",
            asked.load(Ordering::SeqCst)
        );
        assert_eq!(ran.fake.calls(), Vec::<&str>::new());
    }

    #[gpui::test]
    async fn test_a_content_length_over_the_size_is_refused_unread(cx: &mut TestAppContext) {
        let ran = run_default(cx, healthy(), None, |n| match n {
            0 => ok(sum_for(DMG, "0.1.1")),
            _ => Reply::Status {
                status: 200,
                headers: vec![("content-length", "1000".into())],
                body: DMG.to_vec(),
            },
        })
        .await;
        assert_eq!(ran.result, Err(Reason::TooLarge));
    }

    #[gpui::test]
    async fn test_app_not_named_zenith_is_refused(cx: &mut TestAppContext) {
        for app in [
            "/Applications/Zenith Beta.app",
            "/Applications/Zed.app",
            "/",
        ] {
            let fake = Fake::with(Setup {
                app,
                ..Setup::default()
            });
            let ran = run_default(cx, fake, None, |_| panic!("no request")).await;
            assert_eq!(ran.result, Err(Reason::NotZenithApp), "{app}");
            assert_eq!(ran.net.requests(), 0);
            assert_eq!(ran.fake.calls(), Vec::<&str>::new());
            assert!(ran.fake.dir.lock().is_none(), "{app}: no temp dir either");
        }
    }

    #[gpui::test]
    async fn test_detach_runs_on_every_failure_after_the_mount(cx: &mut TestAppContext) {
        let cases = [
            (
                "codesign",
                Setup {
                    codesign: 1,
                    ..Setup::default()
                },
                None,
            ),
            (
                "team",
                Setup {
                    team: "ZZZZZ99999",
                    ..Setup::default()
                },
                Some(TEAM),
            ),
            (
                "spctl",
                Setup {
                    spctl: 3,
                    ..Setup::default()
                },
                Some(TEAM),
            ),
            (
                "version",
                Setup {
                    plist_version: "9.9.9",
                    ..Setup::default()
                },
                Some(TEAM),
            ),
            (
                "no app",
                Setup {
                    app_in_image: false,
                    ..Setup::default()
                },
                None,
            ),
        ];
        for (name, setup, team) in cases {
            let ran = run_default(cx, Fake::with(setup), team, site).await;
            assert!(ran.result.is_err(), "{name}");
            let calls = ran.fake.calls();
            assert_eq!(calls.first(), Some(&"attach"), "{name}: {calls:?}");
            assert_eq!(calls.last(), Some(&"detach"), "{name}: {calls:?}");
            assert!(!calls.contains(&"rsync"), "{name}");
        }
    }

    #[gpui::test]
    async fn test_a_failed_mount_has_nothing_to_detach(cx: &mut TestAppContext) {
        let fake = Fake::with(Setup {
            attach: 1,
            ..Setup::default()
        });
        let ran = run_default(cx, fake, None, site).await;
        assert_eq!(ran.result, Err(Reason::Mount));
        // A failed `hdiutil` attached nothing: no detach, not even from the guard.
        assert_eq!(ran.fake.calls(), ["attach"]);
    }

    #[gpui::test]
    async fn test_a_failed_copy_says_reinstall(cx: &mut TestAppContext) {
        let fake = Fake::with(Setup {
            install_ok: false,
            ..Setup::default()
        });
        let ran = run_default(cx, fake, None, site).await;
        assert_eq!(ran.result, Err(Reason::CopyFailed));
        // The mount is released after a failed copy, too.
        assert_eq!(
            ran.fake.calls(),
            ["attach", "codesign-verify", "version", "rsync", "detach"]
        );
        assert_eq!(
            Reason::CopyFailed.message(),
            "The update could not be copied into Zenith.app. Reinstall from the release page."
        );
    }

    #[gpui::test]
    async fn test_the_temp_dir_is_gone_after_a_failure_and_after_success(cx: &mut TestAppContext) {
        let bad = |n| match n {
            0 => ok(sum_for(b"other", "0.1.1")),
            _ => ok(DMG.to_vec()),
        };
        let ran = run_default(cx, healthy(), None, bad).await;
        let dir = ran.fake.dir.lock().clone().unwrap();
        assert!(!dir.exists(), "removed after a failed install");
        let ran = run_default(cx, healthy(), None, site).await;
        let dir = ran.fake.dir.lock().clone().unwrap();
        assert!(!dir.exists(), "removed after a good one");
    }

    #[test]
    fn test_the_temp_dir_is_private() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = private_dir().unwrap();
        let mode = std::fs::metadata(dir.path()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "{mode:o}");
    }

    /// Runs the job in the background so the test can move the clock or drop it.
    async fn spawn_job(
        cx: &mut TestAppContext,
        team: Option<&'static str>,
        fake: Arc<Fake>,
    ) -> gpui::Task<Result<(), Reason>> {
        let (http, _) = client(site);
        let (progress, _steps) = futures::channel::mpsc::unbounded();
        let job = Job {
            runner: fake,
            http,
            release: release("0.1.1", 6),
            current: semver::Version::parse("0.1.0").unwrap(),
            version: "0.1.0",
            team_id: team,
            executor: cx.executor(),
            progress,
        };
        let task = cx.executor().spawn(job.run());
        cx.run_until_parked();
        task
    }

    #[gpui::test]
    async fn test_a_process_that_never_returns_times_out_and_still_detaches(
        cx: &mut TestAppContext,
    ) {
        let cases = [
            ("codesign-verify", None, 120, Reason::TimedOut),
            ("spctl", Some(TEAM), 120, Reason::TimedOut),
            ("version", Some(TEAM), 120, Reason::TimedOut),
            // The copy may be half done: the reinstall message, not "Nothing was changed".
            ("rsync", None, 300, Reason::CopyFailed),
        ];
        for (hang, team, secs, reason) in cases {
            let fake = Fake::with(Setup {
                hang: Some(hang),
                ..Setup::default()
            });
            let task = spawn_job(cx, team, fake.clone()).await;
            assert_eq!(fake.calls().last(), Some(&hang), "{hang}: waiting there");
            cx.executor().advance_clock(Duration::from_secs(secs - 1));
            cx.run_until_parked();
            assert_eq!(fake.calls().last(), Some(&hang), "{hang}: not yet");
            cx.executor().advance_clock(Duration::from_secs(2));
            assert_eq!(task.await, Err(reason), "{hang}");
            assert_eq!(fake.calls().last(), Some(&"detach"), "{hang}");
        }
    }

    #[gpui::test]
    async fn test_a_mount_that_never_returns_times_out_and_the_guard_detaches(
        cx: &mut TestAppContext,
    ) {
        let fake = Fake::with(Setup {
            hang: Some("attach"),
            ..Setup::default()
        });
        let task = spawn_job(cx, None, fake.clone()).await;
        cx.executor().advance_clock(Duration::from_secs(301));
        assert_eq!(task.await, Err(Reason::TimedOut));
        // `hdiutil attach` may have attached by then: the guard's blocking detach ran.
        assert_eq!(fake.calls(), ["attach", "detach-drop"]);
    }

    #[gpui::test]
    async fn test_dropping_the_job_while_mounted_detaches(cx: &mut TestAppContext) {
        let fake = Fake::with(Setup {
            hang: Some("codesign-verify"),
            ..Setup::default()
        });
        let task = spawn_job(cx, None, fake.clone()).await;
        let mount = fake.dir.lock().clone().unwrap().join("verify");
        assert!(mount.exists());
        let dir = fake.dir.lock().clone().unwrap();
        // Cancel, or the app quitting.
        drop(task);
        cx.run_until_parked();
        assert_eq!(fake.calls(), ["attach", "codesign-verify", "detach-drop"]);
        assert!(!mount.exists());
        // The guard hands over the temp dir itself; nothing is derived from the mount path.
        assert_eq!(fake.detach_dir.lock().clone(), Some(dir));
        // A normal install never needs the guard.
        let ran = run_default(cx, healthy(), None, site).await;
        assert!(!ran.fake.calls().contains(&"detach-drop"));
    }

    fn redirect(to: &str) -> Reply {
        Reply::Status {
            status: 302,
            headers: vec![("location", to.into())],
            body: vec![],
        }
    }

    const CDN: &str = "https://release-assets.githubusercontent.com/github-production/a";
    const CDN_OLD: &str = "https://objects.githubusercontent.com/github-production/a";

    #[gpui::test]
    async fn test_the_asset_hop_follows_one_https_redirect_by_hand(cx: &mut TestAppContext) {
        let ran = run_default(cx, healthy(), None, |n| match n {
            0 => redirect(CDN),
            1 => ok(sum_for(DMG, "0.1.1")),
            2 => redirect(CDN_OLD),
            _ => ok(DMG.to_vec()),
        })
        .await;
        assert_eq!(ran.result, Ok(()));
        assert_eq!(ran.net.requests(), 4);
        for (n, uri) in [(1, CDN), (3, CDN_OLD)] {
            ran.net.nth(n, |r| {
                assert_eq!(r.uri, uri);
                assert_eq!(r.header("user-agent"), Some("Zenith/0.1.0"));
                assert_eq!(r.redirect, Some(RedirectPolicy::NoFollow));
            });
        }
    }

    #[gpui::test]
    async fn test_bad_redirects_are_refused(cx: &mut TestAppContext) {
        for to in [
            "http://release-assets.githubusercontent.com/a",
            "https://evil.example/a",
            "https://githubusercontent.com/a",
            "https://evilgithubusercontent.com/a",
            // Only the two hosts GitHub serves release assets from.
            "https://api.githubusercontent.com/a",
            "https://raw.githubusercontent.com/a",
            "https://evil.objects.githubusercontent.com/a",
            "https://release-assets.githubusercontent.com.evil.example/a",
            "https://objects.githubusercontent.com@evil.example/a",
            "/relative",
            "file:///etc/passwd",
        ] {
            let ran = run_default(cx, healthy(), None, move |_| redirect(to)).await;
            assert_eq!(ran.result, Err(Reason::Unexpected), "{to}");
            assert_eq!(ran.net.requests(), 1, "{to}: the hop is not requested");
        }
        // A second redirect is not followed either.
        let ran = run_default(cx, healthy(), None, |_| redirect(CDN)).await;
        assert_eq!(ran.result, Err(Reason::Unexpected));
        assert_eq!(ran.net.requests(), 2);
    }

    #[gpui::test]
    async fn test_a_non_200_answer_is_refused(cx: &mut TestAppContext) {
        let ran = run_default(cx, healthy(), None, |_| status(404, vec![])).await;
        assert_eq!(ran.result, Err(Reason::Unexpected));
        let ran = run_default(cx, healthy(), None, |_| Reply::Error("connection refused")).await;
        assert_eq!(ran.result, Err(Reason::Offline));
    }

    #[test]
    fn test_every_failure_says_nothing_was_changed_but_the_copy() {
        use Reason::*;
        for reason in [
            NotNewer,
            NotZenithApp,
            Offline,
            Unexpected,
            BadSum,
            TooLarge,
            SizeMismatch,
            ChecksumMismatch,
            Mount,
            Signature,
            Team,
            Gatekeeper,
            Version,
            Arch,
            Disk,
        ] {
            let text = reason.message();
            assert!(text.ends_with(" Nothing was changed."), "{reason:?}");
            assert!(!text.contains("Zed"), "{reason:?}");
        }
        assert!(!CopyFailed.message().contains("Nothing was changed"));
    }

    // ---- The program's processor (plan A1) ----

    fn intel_release() -> Release {
        Release {
            arch: feed::Arch::X86_64,
            ..release("0.1.1", 6)
        }
    }

    /// The checksum of `DMG` under this file name, then `DMG`.
    fn named_site(name: &'static str) -> impl Fn(usize) -> Reply + Send + Sync + 'static {
        move |n| match n {
            0 => ok(format!("{:x}  {name}\n", Sha256::digest(DMG)).into_bytes()),
            _ => ok(DMG.to_vec()),
        }
    }

    async fn run_program(cx: &mut TestAppContext, release: Release, program: Program) -> Ran {
        let name = match release.arch {
            feed::Arch::Aarch64 => "Zenith-0.1.1-aarch64.dmg",
            feed::Arch::X86_64 => "Zenith-0.1.1-x86_64.dmg",
        };
        let fake = Fake::with(Setup {
            program,
            ..Setup::default()
        });
        run_with(cx, release, "0.1.0", None, fake, named_site(name)).await
    }

    fn assert_refused(ran: &Ran, case: &str) {
        assert_eq!(ran.result, Err(Reason::Arch), "{case}");
        assert_eq!(ran.fake.rsyncs(), 0, "{case}");
        assert_eq!(ran.fake.calls().last(), Some(&"detach"), "{case}");
    }

    #[gpui::test]
    async fn test_i1_a_program_for_the_release_s_processor_installs(cx: &mut TestAppContext) {
        for (release, program) in [
            (release("0.1.1", 6), Program::File(ARM)),
            (intel_release(), Program::File(INTEL)),
        ] {
            let ran = run_program(cx, release, program).await;
            assert_eq!(ran.result, Ok(()), "{program:?}");
            assert_eq!(
                ran.fake.calls(),
                ["attach", "codesign-verify", "version", "rsync", "detach"]
            );
        }
    }

    #[gpui::test]
    async fn test_i2_an_intel_program_in_an_arm_release_is_refused(cx: &mut TestAppContext) {
        let ran = run_program(cx, release("0.1.1", 6), Program::File(INTEL)).await;
        assert_refused(&ran, "Intel program");
        assert_eq!(
            Reason::Arch.message(),
            "The update is not made for this Mac's processor. Nothing was changed."
        );
    }

    #[gpui::test]
    async fn test_i3_an_arm_program_in_an_intel_release_is_refused(cx: &mut TestAppContext) {
        let ran = run_program(cx, intel_release(), Program::File(ARM)).await;
        assert_refused(&ran, "arm program");
    }

    #[gpui::test]
    async fn test_i4_a_universal_program_is_refused(cx: &mut TestAppContext) {
        const UNIVERSAL: &[u8] = &[0xca, 0xfe, 0xba, 0xbe, 0x00, 0x00, 0x00, 0x02];
        for release in [release("0.1.1", 6), intel_release()] {
            let ran = run_program(cx, release, Program::File(UNIVERSAL)).await;
            assert_refused(&ran, "universal");
        }
    }

    #[gpui::test]
    async fn test_i5_a_missing_short_or_linked_program_is_refused(cx: &mut TestAppContext) {
        const SHORT_FILE: &[u8] = &[0xcf, 0xfa, 0xed, 0xfe, 0x0c, 0x00, 0x00];
        for program in [
            Program::Missing,
            Program::File(SHORT_FILE),
            Program::Link,
            Program::LinkedFolder,
        ] {
            let ran = run_program(cx, release("0.1.1", 6), program).await;
            assert_refused(&ran, &format!("{program:?}"));
        }
    }

    #[gpui::test]
    async fn test_i6_an_intel_release_wants_the_intel_file_in_the_checksum(
        cx: &mut TestAppContext,
    ) {
        let fake = Fake::with(Setup {
            program: Program::File(INTEL),
            ..Setup::default()
        });
        let replies = named_site("Zenith-0.1.1-aarch64.dmg");
        let ran = run_with(cx, intel_release(), "0.1.0", None, fake, replies).await;
        assert_eq!(ran.result, Err(Reason::BadSum));
    }
}
