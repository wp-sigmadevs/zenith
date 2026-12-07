//! `openDiff`, `close_tab` and `closeAllDiffTabs` (plan 06.7b). A client proposes new contents for
//! a file; the user answers Accept or Reject in a diff view. Zenith never writes the file: on
//! Accept it answers `FILE_SAVED` and the final text, and the client writes (as with the IDE
//! plugins this protocol came from). Before showing anything, and again on Accept, the path and
//! the file on disk are checked, so a proposal never applies to anything but what the user saw.
//!
//! The view itself is not here: it arrives through [`DiffUi`] (06.7c fills it; tests fake it).

use crate::{
    paths_guard::{self, PathError},
    rpc,
    server::IdeServer,
    tools::{Answer, Caller, DEADLINE},
    waits::{Apply, MAX_WAITS_PER_CONN, Outcome, Refused, Wait},
};
use futures::{
    FutureExt as _,
    channel::oneshot,
    future::{Either, select},
    select_biased,
};
use gpui::{App, AsyncApp, Context, Entity, Global, WeakEntity};
use project::{MTime, Project, ProjectPath};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    pin::pin,
    rc::Rc,
    sync::Arc,
};

/// Largest proposed contents, in bytes.
const MAX_CONTENTS: usize = 1 << 20;

/// What the diff view shows.
#[allow(dead_code)] // read by the view (06.7c)
pub(crate) struct Proposal {
    pub client: Arc<str>,
    pub path: ProjectPath,
    /// `path` relative to its worktree, for display.
    pub name: String,
    pub tab_name: String,
    /// `None` for a file that does not exist yet.
    pub old: Option<String>,
    pub new: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))] // sent by the view (06.7c)
pub(crate) enum Choice {
    Accept,
    Reject,
}

/// A diff view that is on screen.
pub(crate) struct Shown {
    /// The user's answer; dropping the sender (closing the tab) counts as Reject.
    pub choice: oneshot::Receiver<Choice>,
    /// Closes the view; called once, on the foreground.
    pub close: Box<dyn FnOnce(&mut App)>,
}

/// Opens the diff view for a proposal, on the foreground. The error is the reason shown to the
/// client. Without this global `openDiff` is refused.
pub(crate) struct DiffUi(pub Rc<dyn Fn(&Proposal, &mut App) -> Result<Shown, &'static str>>);

impl Global for DiffUi {}

/// A proposal on screen. Lives in `IdeServer::diffs`.
pub(crate) struct OpenDiff {
    id: u64,
    conn: u64,
    tab_name: String,
    close: Box<dyn FnOnce(&mut App)>,
    /// Sent when a close tool ends this diff: the call is answered as rejected.
    end: oneshot::Sender<()>,
}

/// A failed call: an MCP error result, so the client sees `message` as an error.
fn refuse(message: &str, arg: Option<String>) -> Outcome {
    Outcome::Done((rpc::mcp_result(&[message], true), arg))
}

impl IdeServer {
    /// Ends the diff `id` (if it is still open) and closes its view; its call is not told.
    pub(crate) fn end_diff(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(at) = self.diffs.iter().position(|diff| diff.id == id) {
            (self.diffs.remove(at).close)(cx);
        }
    }

    /// Ends every diff and closes the views.
    pub(crate) fn end_diffs(&mut self, cx: &mut Context<Self>) {
        for diff in std::mem::take(&mut self.diffs) {
            (diff.close)(cx);
        }
    }

    /// Rejects the diffs of connection `conn` (only that one's), all or those named `name`: their
    /// views close and their calls answer `DIFF_REJECTED`. Returns how many.
    pub(crate) fn reject_diffs(
        &mut self,
        conn: u64,
        name: Option<&str>,
        cx: &mut Context<Self>,
    ) -> usize {
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.diffs)
            .into_iter()
            .partition(|diff| diff.conn == conn && name.is_none_or(|name| diff.tab_name == name));
        self.diffs = kept;
        let count = gone.len();
        for diff in gone {
            (diff.close)(cx);
            diff.end.send(()).ok();
        }
        count
    }

    #[cfg(test)]
    pub(crate) fn diffs_open(&self) -> usize {
        self.diffs.len()
    }
}

/// A started diff: what the wait needs.
struct Started {
    id: u64,
    slot: oneshot::Receiver<()>,
    choice: oneshot::Receiver<Choice>,
    end: oneshot::Receiver<()>,
}

/// In one foreground turn: opens the wait, shows the view, replaces the same-named diff of the
/// same connection and lists the new one.
fn start(
    server: &mut IdeServer,
    caller: &Caller,
    proposal: &Proposal,
    cx: &mut Context<IdeServer>,
) -> Result<Started, &'static str> {
    let others = server
        .diffs
        .iter()
        .filter(|diff| diff.conn == caller.conn && diff.tab_name != proposal.tab_name)
        .count();
    if others >= MAX_WAITS_PER_CONN {
        return Err("too many diffs open");
    }
    let slot = server
        .begin_wait(caller.generation)
        .map_err(|refused| match refused {
            Refused::TooMany => "too many diffs open",
            Refused::Revoked => "Denied by the user",
            Refused::Stopped => "the server has stopped",
        })?;
    let show = cx
        .try_global::<DiffUi>()
        .map(|ui| ui.0.clone())
        .ok_or("diff view is not available")?;
    let shown = show(proposal, cx)?;
    server.reject_diffs(caller.conn, Some(&proposal.tab_name), cx);
    let id = server.next_diff;
    server.next_diff += 1;
    let (end_tx, end) = oneshot::channel();
    server.diffs.push(OpenDiff {
        id,
        conn: caller.conn,
        tab_name: proposal.tab_name.clone(),
        close: shown.close,
        end: end_tx,
    });
    Ok(Started {
        id,
        slot,
        choice: shown.choice,
        end,
    })
}

struct Args {
    old: String,
    new_path: String,
    contents: String,
    tab_name: String,
}

impl Args {
    fn parse(args: &Value) -> Option<Self> {
        let text = |name: &str| args.get(name)?.as_str().map(str::to_owned);
        Some(Self {
            old: text("old_file_path")?,
            new_path: text("new_file_path")?,
            contents: text("new_file_contents")?,
            tab_name: text("tab_name")?,
        })
    }
}

/// What the file looked like when the proposal was shown.
struct Snapshot {
    /// The path as the client gave it; resolved again on Accept.
    raw: String,
    path: ProjectPath,
    /// `None`: the file did not exist.
    old: Option<String>,
    disk: Option<(u64, MTime, u64)>,
}

/// Hard links of the file at `path`; `None` when unknown (the caller fails closed).
pub(crate) fn nlink_of(path: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        std::fs::symlink_metadata(path)
            .ok()
            .map(|meta| meta.nlink())
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

/// Test hook: the link count every file has. `FakeFs` has none.
#[cfg(test)]
pub(crate) struct LinkCount(pub std::rc::Rc<std::cell::Cell<u64>>);

#[cfg(test)]
impl Global for LinkCount {}

/// Test hook: while set, every show phase waits at a gate (opened by a test) after its checks and
/// before it asks for a wait.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct ShowGates(pub Vec<oneshot::Sender<()>>);

#[cfg(test)]
impl Global for ShowGates {}

async fn links(path: &Path, cx: &mut AsyncApp) -> Option<u64> {
    #[cfg(test)]
    if let Some(count) = cx.update(|cx| cx.try_global::<LinkCount>().map(|count| count.0.get())) {
        return Some(count);
    }
    let path = path.to_owned();
    cx.background_executor()
        .spawn(async move { nlink_of(&path) })
        .await
}

/// Checks the file a proposal names, and reads it. A file that does not exist yet is allowed when
/// its nearest existing ancestor is inside the project.
async fn snapshot(
    project: &Entity<Project>,
    raw: &str,
    cx: &mut AsyncApp,
) -> Result<(Snapshot, PathBuf), &'static str> {
    let (path, abs, exists) = match paths_guard::resolve_existing(project.clone(), raw, cx).await {
        Ok((path, abs)) => (path, abs, true),
        // Missing files fail to canonicalize: that is the only error that can mean "new file".
        Err(PathError::OutsideProject) => {
            let (path, abs) = paths_guard::resolve_new(project.clone(), raw, cx)
                .await
                .map_err(|err| err.message())?;
            (path, abs, false)
        }
        Err(err) => return Err(err.message()),
    };
    let snapshot = |old, disk| Snapshot {
        raw: raw.to_owned(),
        path: path.clone(),
        old,
        disk,
    };
    if !exists {
        return Ok((snapshot(None, None), abs));
    }
    paths_guard::check_file(project, &path, cx).await?;
    match links(&abs, cx).await {
        Some(1) => {}
        Some(_) => return Err("file has more than one link"),
        None => return Err("could not open file"),
    }
    let fs = cx.update(|cx| project.read(cx).fs().clone());
    let meta = match fs.metadata(&abs).await {
        // Only a swap between the canonicalize and this call can make the canonical path a link.
        Ok(Some(meta)) if !meta.is_symlink => meta,
        _ => return Err("could not open file"),
    };
    let bytes = fs
        .load_bytes(&abs)
        .await
        .map_err(|_| "could not open file")?;
    let old = String::from_utf8(bytes).map_err(|_| "file is not text")?;
    let disk = Some((meta.inode, meta.mtime, meta.len));
    Ok((snapshot(Some(old), disk), abs))
}

/// Accept time: the path still resolves to the same file, which is still the file the user saw.
async fn unchanged(
    project: &Entity<Project>,
    snap: &Snapshot,
    cx: &mut AsyncApp,
) -> Result<(), &'static str> {
    const CHANGED: &str = "file changed on disk";
    let Some(old) = &snap.old else {
        // A new file: it must still be absent, in the same place.
        let (path, _) = paths_guard::resolve_new(project.clone(), &snap.raw, cx)
            .await
            .map_err(|_| CHANGED)?;
        return if path == snap.path {
            Ok(())
        } else {
            Err(CHANGED)
        };
    };
    let (path, abs) = paths_guard::resolve_existing(project.clone(), &snap.raw, cx)
        .await
        .map_err(|_| CHANGED)?;
    if path != snap.path {
        return Err(CHANGED);
    }
    let fs = cx.update(|cx| project.read(cx).fs().clone());
    let meta = match fs.metadata(&abs).await {
        Ok(Some(meta)) => meta,
        _ => return Err(CHANGED),
    };
    // Only a swap between the canonicalize and this call can make the canonical path a link.
    if meta.is_symlink {
        return Err("file is a link");
    }
    if links(&abs, cx).await != Some(1) {
        return Err("file has more than one link");
    }
    if snap.disk != Some((meta.inode, meta.mtime, meta.len)) {
        return Err(CHANGED);
    }
    match fs.load_bytes(&abs).await {
        Ok(bytes) if bytes == old.as_bytes() => Ok(()),
        _ => Err(CHANGED),
    }
}

/// The answer for a proposal that is not applied. `reason` is for the call log only.
fn rejected(tab_name: &str, reason: Option<&str>) -> Value {
    let mut answer = rpc::mcp_result(&["DIFF_REJECTED", tab_name], false);
    if let Some(reason) = reason {
        answer["zenithError"] = json!(reason);
    }
    answer
}

/// Waits for the user, then (on Accept) for the disk checks, and yields the final step.
async fn answer(
    project: Entity<Project>,
    snap: Snapshot,
    contents: String,
    tab_name: String,
    started: (oneshot::Receiver<Choice>, oneshot::Receiver<()>),
    mut cx: AsyncApp,
) -> Apply {
    let (choice, mut end) = started;
    let choice = {
        let user = async { choice.await.unwrap_or(Choice::Reject) };
        // A dropped sender is the server letting go of the wait, which the pump sees by itself.
        let ended = async {
            if (&mut end).await.is_err() {
                std::future::pending::<()>().await;
            }
        };
        select_biased! {
            choice = user.fuse() => choice,
            () = ended.fuse() => Choice::Reject,
        }
    };
    let verdict = match choice {
        Choice::Reject => Err(None),
        Choice::Accept => unchanged(&project, &snap, &mut cx).await.map_err(Some),
    };
    // A close tool may have ended the diff during the checks.
    let closed = matches!(end.try_recv(), Ok(Some(())));
    Box::new(move |_: &mut AsyncApp| {
        let value = match verdict {
            Ok(()) if !closed => rpc::mcp_result(&["FILE_SAVED", &contents], false),
            Ok(()) => rejected(&tab_name, None),
            Err(reason) => rejected(&tab_name, reason),
        };
        (value, None)
    })
}

/// The show phase: checks, snapshot, view. Runs under the deadline; the wait that follows has none.
async fn show(
    server: WeakEntity<IdeServer>,
    caller: &Caller,
    args: &Value,
    cx: &mut AsyncApp,
) -> Outcome {
    let Some(args) = Args::parse(args) else {
        return refuse("invalid arguments", None);
    };
    if args.old != args.new_path {
        return refuse("old_file_path and new_file_path differ", None);
    }
    if args.contents.len() > MAX_CONTENTS {
        return refuse("contents too large", None);
    }
    #[cfg(test)]
    crate::tools::stalled(cx).await;
    let Ok(project) = server.update(cx, |server, _| server.project.clone()) else {
        return refuse("the server has stopped", None);
    };
    let (snap, _) = match snapshot(&project, &args.new_path, cx).await {
        Ok(found) => found,
        Err(message) => return refuse(message, None),
    };
    let name = snap.path.path.as_unix_str().to_owned();
    #[cfg(test)]
    if cx.has_global::<ShowGates>() {
        let (gate, open) = oneshot::channel::<()>();
        cx.update(|cx| cx.global_mut::<ShowGates>().0.push(gate));
        if open.await.is_err() {
            std::future::pending::<()>().await;
        }
    }
    let proposal = Proposal {
        client: caller.client.clone(),
        path: snap.path.clone(),
        name: name.clone(),
        tab_name: args.tab_name.clone(),
        old: snap.old.clone(),
        new: args.contents.clone(),
    };
    // No await from the wait to the list: a revoked client shows nothing.
    let started = match server.update(cx, |server, cx| start(server, caller, &proposal, cx)) {
        Ok(Ok(started)) => started,
        Ok(Err(message)) => return refuse(message, Some(name)),
        Err(_) => return refuse("the server has stopped", None),
    };
    let Started {
        id,
        slot,
        choice,
        end,
    } = started;
    let done = answer(
        project,
        snap,
        args.contents,
        args.tab_name,
        (choice, end),
        cx.clone(),
    );
    Outcome::Wait(Wait {
        slot,
        arg: Some(name),
        diff: Some(id),
        done: Box::pin(done),
    })
}

/// `openDiff`: the show phase is bounded by [`DEADLINE`]; the user's answer is not.
pub(crate) async fn open(
    server: WeakEntity<IdeServer>,
    caller: &Caller,
    args: &Value,
    cx: &mut AsyncApp,
) -> Outcome {
    let executor = cx.background_executor().clone();
    match select(
        pin!(show(server, caller, args, cx)),
        executor.timer(DEADLINE),
    )
    .await
    {
        Either::Left((outcome, _)) => outcome,
        Either::Right(_) => refuse("timed out", None),
    }
}

/// `close_tab`: rejects the caller's diff of that name. Always `TAB_CLOSED` for a well-formed call,
/// so a connection cannot learn what other connections have open.
pub(crate) fn close_tab(
    server: WeakEntity<IdeServer>,
    caller: &Caller,
    args: &Value,
    cx: &mut AsyncApp,
) -> Answer {
    let Some(name) = args.get("tab_name").and_then(Value::as_str) else {
        return (rpc::mcp_result(&["invalid arguments"], true), None);
    };
    match server.update(cx, |server, cx| {
        server.reject_diffs(caller.conn, Some(name), cx)
    }) {
        Ok(_) => (json!("TAB_CLOSED"), None),
        Err(_) => (rpc::mcp_result(&["the server has stopped"], true), None),
    }
}

/// `closeAllDiffTabs`: rejects every diff of the caller's connection.
pub(crate) fn close_all(
    server: WeakEntity<IdeServer>,
    caller: &Caller,
    cx: &mut AsyncApp,
) -> Answer {
    match server.update(cx, |server, cx| server.reject_diffs(caller.conn, None, cx)) {
        Ok(count) => (json!(format!("CLOSED_{count}_DIFF_TABS")), None),
        Err(_) => (rpc::mcp_result(&["the server has stopped"], true), None),
    }
}
