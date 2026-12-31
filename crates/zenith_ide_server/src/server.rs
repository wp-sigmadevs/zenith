//! Per-workspace server lifecycle: starts the WebSocket listener and the lock file while the
//! settings ask for it, and removes both when the setting turns off, the workspace is released
//! or the app quits.

use crate::{
    ApproveConnection, ForgetConnectionApprovals, IdeServerSettings, SendToClaudeCode,
    consent::{self, Consent, MAX_PENDING},
    consent_modal, http,
    lockfile::{
        self, LockContent, remove_lockfile, remove_private, sweep_stale, write_lockfile,
        write_private,
    },
    mention::mention,
    open_diff, rpc,
    selection::{is_terminal, selection, withdrawal},
    status::{IdeStatus, StatusKind},
    token,
    tools::{self, Caller},
    waits::{self, Held, MAX_WAITS, Outcome, Refused},
    ws::{self, Call, Conns},
};
use editor::{Editor, EditorEvent};
use futures::{
    StreamExt as _,
    channel::{mpsc, oneshot},
    select_biased,
    stream::FuturesUnordered,
};
use gpui::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, EntityId, Global, SharedString,
    Subscription, Task, WeakEntity,
};
use project::{DisableAiSettings, Project};
use serde_json::Value;
use settings::{Settings as _, SettingsStore};
use smol::net::TcpListener;
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};
use workspace::{Toast, Workspace, notifications::NotificationId};

/// What `SendToClaudeCode` tells the user when it sends nothing, or when it sends with a caveat.
pub(crate) const MENTION_OFF: &str = "The IDE server is off (zenith.ide_server.enabled).";
pub(crate) const MENTION_PENDING: &str = "Approve Claude Code first: run 'zenith ide server: approve connection' from the command palette, or click 'Agents: approve' in the status bar.";
pub(crate) const MENTION_NO_CLIENT: &str =
    "Claude Code is not connected to this window. Run claude in a Zenith terminal, then type /ide.";
pub(crate) const MENTION_NO_EDITOR: &str = "Open a file in the editor first.";
pub(crate) const MENTION_UNSAVED: &str =
    "Sent, but there are unsaved changes: Claude Code reads the file on disk.";
/// Shown when a mention was sent (one toast; `MENTION_UNSAVED` replaces it when it applies).
pub(crate) const MENTION_SENT: &str = "Sent selection to Claude Code.";
pub(crate) const MENTION_SENT_FILE: &str = "Sent file reference to Claude Code.";
/// Shown instead of sending when the AI features are turned off (`disable_ai`).
pub(crate) const MENTION_AI_OFF: &str = "AI features are turned off.";

/// Whether a toast for `text` goes away on its own. The default is 5 s, too short to read and act
/// on the messages that say what to do next, so those stay until dismissed.
pub(crate) fn mention_autohide(text: &str) -> bool {
    ![MENTION_NO_CLIENT, MENTION_PENDING, MENTION_OFF].contains(&text)
}

/// The id a toast for `text` is shown under. A notice that stays has its own id, because the
/// 5 s timer of an earlier short toast dismisses by id and would otherwise cut it short.
pub(crate) fn mention_toast_id(text: &str) -> NotificationId {
    if mention_autohide(text) {
        NotificationId::unique::<SendToClaudeCode>()
    } else {
        NotificationId::composite::<SendToClaudeCode>("stays")
    }
}

/// How long a selection must hold still before it is pushed.
const SELECTION_DEBOUNCE: Duration = Duration::from_millis(100);

/// Most calls the log keeps; the oldest go first.
pub const LOG_CAP: usize = 200;
/// Longest error text the log keeps.
const LOG_TEXT: usize = 64;

/// How a logged call ended. Never holds a response body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallOutcome {
    Ok(Duration),
    Error(SharedString),
}

/// One tool call. Holds names and a project-relative path only: never selection text, file
/// contents or the token (plan 06 S9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallLogEntry {
    pub at: SystemTime,
    pub client: SharedString,
    pub tool: SharedString,
    pub arg: Option<SharedString>,
    pub outcome: CallOutcome,
}

/// `text` without control characters, cut to `LOG_TEXT` characters.
pub(crate) fn bounded(text: &str) -> SharedString {
    text.chars()
        .filter(|c| !c.is_control())
        .take(LOG_TEXT)
        .collect::<String>()
        .into()
}

/// Overrides the Claude `ide` directory. Tests only; read on every start.
#[doc(hidden)]
pub struct LockDirOverride(pub PathBuf);

impl Global for LockDirOverride {}

/// Overrides the directory of the HTTP token file. Tests only; read when the token is made.
#[cfg(test)]
pub(crate) struct TokenDirOverride(pub PathBuf);

#[cfg(test)]
impl Global for TokenDirOverride {}

/// The bearer token of the MCP-over-HTTP listener: one per app run, shared by every window, never
/// the token of a WebSocket server. Its file (0600) is how a user's MCP client config learns it.
struct HttpToken {
    token: Arc<str>,
    file: PathBuf,
    // How many HTTP listeners (one per window at most) hold the token.
    users: Arc<AtomicUsize>,
}

/// One HTTP listener's claim on the token; the token goes when the last claim does.
struct TokenUse(Arc<AtomicUsize>);

impl Drop for TokenUse {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Global for HttpToken {}

const TOKEN_FILE: &str = "mcp_token";

fn token_dir(cx: &App) -> PathBuf {
    #[cfg(test)]
    if let Some(dir) = cx.try_global::<TokenDirOverride>() {
        return dir.0.clone();
    }
    let _ = cx;
    paths::data_dir().join("ide_server")
}

/// The HTTP token, made and written to its file when no listener holds one, with a claim on it.
/// A token that no listener holds any more is kept only for a listener that takes over the old
/// socket (`keep`); otherwise there is a new token once no listener holds the old one.
fn http_token(cx: &mut App, keep: bool) -> anyhow::Result<(Arc<str>, TokenUse)> {
    if !keep {
        release_token(cx);
    }
    if let Some(found) = cx.try_global::<HttpToken>() {
        let (token, users, file) = (found.token.clone(), found.users.clone(), found.file.clone());
        // Someone may have deleted the file: the token is still good, so it is written again.
        if std::fs::symlink_metadata(&file).is_err() {
            write_private(&token_dir(cx), TOKEN_FILE, token.as_bytes())?;
        }
        users.fetch_add(1, Ordering::SeqCst);
        return Ok((token, TokenUse(users)));
    }
    let token = token::new_token();
    let file = write_private(&token_dir(cx), TOKEN_FILE, token.as_bytes())?;
    let token: Arc<str> = Arc::from(token);
    let users = Arc::new(AtomicUsize::new(1));
    cx.set_global(HttpToken {
        token: token.clone(),
        file,
        users: users.clone(),
    });
    Ok((token, TokenUse(users)))
}

/// Once no HTTP listener holds the token, removes its file and forgets it: the next listener
/// gets a new one, so a token a client kept stops working when HTTP is switched off.
fn release_token(cx: &mut App) {
    let Some(found) = cx.try_global::<HttpToken>() else {
        return;
    };
    if found.users.load(Ordering::SeqCst) > 0 {
        return;
    }
    remove_private(&found.file, found.token.as_bytes());
    cx.remove_global::<HttpToken>();
}

/// What an HTTP listener needs to run: the bound socket, its port, and the token.
type HttpSetup = (TcpListener, u16, Arc<str>, TokenUse);

/// Takes over `reuse` (the listener of the run being replaced) or binds `port` (0: any free
/// one), and gets the token. Errors are the reason the tooltip gives for "Agents: MCP off".
fn http_listener(
    port: u16,
    reuse: Option<TcpListener>,
    cx: &mut App,
) -> Result<HttpSetup, SharedString> {
    let keep = reuse.is_some();
    let listener = match reuse {
        Some(listener) => listener,
        None => ws::bind_on(port).map_err(|err| {
            log::warn!("ide server: http bind failed ({:?})", err.kind());
            if err.kind() == std::io::ErrorKind::AddrInUse {
                SharedString::from(format!("port {port} in use"))
            } else {
                "could not listen".into()
            }
        })?,
    };
    let bound = listener
        .local_addr()
        .map_err(|_| SharedString::from("could not listen"))?
        .port();
    let (token, claim) = http_token(cx, keep).map_err(|err| {
        log::warn!("ide server: could not write the token file: {err:#}");
        SharedString::from("could not write token")
    })?;
    Ok((listener, bound, token, claim))
}

/// Removes the token file if it still holds this run's token.
fn remove_token_file(cx: &App) {
    if let Some(found) = cx.try_global::<HttpToken>() {
        remove_private(&found.file, found.token.as_bytes());
    }
}

/// Makes the accept loop end at once. Tests only; read on every start.
#[doc(hidden)]
pub struct ServeEndsImmediately;

impl Global for ServeEndsImmediately {}

/// Collects the call senders of every server started. Tests only; read on every start.
#[doc(hidden)]
pub struct CallsTap(pub Vec<mpsc::Sender<Call>>);

impl Global for CallsTap {}

/// Collects every server started. Tests only; read on every start.
#[cfg(test)]
pub(crate) struct ServerTap(pub Vec<gpui::WeakEntity<IdeServer>>);

#[cfg(test)]
impl Global for ServerTap {}

/// How a finished tool call is logged: a failure keeps only a short fixed message, never the
/// payload.
pub(crate) fn outcome_of(payload: &serde_json::Value, started: Instant) -> CallOutcome {
    // An MCP result (see `rpc::mcp_result`) says why it failed in `zenithError`, or by its first
    // text when it is an error.
    let reason = payload
        .get("zenithError")
        .and_then(|reason| reason.as_str());
    let is_error = payload.get("isError").and_then(|flag| flag.as_bool()) == Some(true);
    if reason.is_some() || is_error {
        let text = payload
            .pointer("/content/0/text")
            .and_then(|text| text.as_str());
        return CallOutcome::Error(bounded(reason.or(text).unwrap_or("failed")));
    }
    match payload.get("success").and_then(|ok| ok.as_bool()) {
        Some(false) => CallOutcome::Error(bounded(
            payload
                .get("message")
                .and_then(|message| message.as_str())
                .unwrap_or("failed"),
        )),
        _ => CallOutcome::Ok(started.elapsed()),
    }
}

pub(crate) fn call_entry(
    client: &str,
    tool: String,
    arg: Option<&str>,
    outcome: CallOutcome,
) -> CallLogEntry {
    CallLogEntry {
        at: SystemTime::now(),
        client: bounded(client),
        tool: tool.into(),
        arg: arg.map(bounded),
        outcome,
    }
}

/// Pushes `note` to every client without waiting: a client with a full outbox misses this note
/// and stays; one whose connection has ended is removed.
pub fn broadcast(clients: &mut Vec<mpsc::Sender<Arc<str>>>, note: &Arc<str>) {
    clients.retain_mut(|client| match client.try_send(note.clone()) {
        Ok(()) => true,
        Err(err) => err.is_full(),
    });
}

fn lock_dir(cx: &App) -> PathBuf {
    cx.try_global::<LockDirOverride>()
        .map_or_else(lockfile::claude_ide_dir, |dir| dir.0.clone())
}

pub(crate) fn init(cx: &mut App) {
    cx.observe_new(|workspace: &mut Workspace, window, cx| {
        let Some(window) = window else { return };
        if !workspace.project().read(cx).is_local() {
            return;
        }
        let project = workspace.project().clone();
        let this = cx.entity();
        let window_handle = window.window_handle();
        let server = cx.new(|cx| IdeServer::new(project, &this, window_handle, cx));
        let item = cx.new(|cx| IdeStatus::new(&server, cx));
        workspace
            .status_bar()
            .update(cx, |bar, cx| bar.add_left_item(item, window, cx));
        #[cfg(test)]
        if cx.has_global::<ServerTap>() {
            cx.global_mut::<ServerTap>().0.push(server.downgrade());
        }
        let approve = server.downgrade();
        workspace.register_action(move |workspace, _: &ApproveConnection, window, cx| {
            // This handler holds the workspace, so it opens the modal directly.
            let Some(server) = approve.upgrade() else {
                return;
            };
            if let Some(front) = server.read(cx).pending_front() {
                consent_modal::open(workspace, &server, front, window, cx);
            }
        });
        let forget = server.downgrade();
        workspace.register_action(move |_, _: &ForgetConnectionApprovals, _, cx| {
            if let Some(server) = forget.upgrade() {
                server.update(cx, |server, cx| server.forget_approvals(cx));
            }
        });
        let mention = server.downgrade();
        workspace.register_action(move |workspace, _: &SendToClaudeCode, _, cx| {
            let Some(server) = mention.upgrade() else {
                return;
            };
            // The workspace is leased here, so the editor is read from it and handed over.
            let last = server.read(cx).last_editor.clone();
            let editor = crate::mention::mention_editor(workspace, last, cx);
            let notice = server.update(cx, |server, cx| server.send_mention(editor, cx));
            cx.spawn(async move |workspace, cx| {
                let Some(text) = notice.await else { return };
                workspace
                    .update(cx, |workspace, cx| {
                        for other in [
                            NotificationId::unique::<SendToClaudeCode>(),
                            NotificationId::composite::<SendToClaudeCode>("stays"),
                        ] {
                            workspace.dismiss_toast(&other, cx);
                        }
                        let toast = Toast::new(mention_toast_id(&text), text.clone());
                        let toast = if mention_autohide(&text) {
                            toast.autohide()
                        } else {
                            toast
                        };
                        workspace.show_toast(toast, cx);
                    })
                    .ok();
            })
            .detach();
        });
        // The server lives exactly as long as the workspace.
        cx.on_release(move |_, _| drop(server)).detach();
    })
    .detach();
}

/// A client that has said hello and waits for the user's answer.
struct PendingClient {
    id: u64,
    key: String,
    name: SharedString,
    // False when the project has no folder: "always" is then not stored.
    persist: bool,
    decision: oneshot::Sender<Consent>,
}

/// The WebSocket listener and its lock file (Claude Code).
struct WsPart {
    port: u16,
    token: String,
    lock: PathBuf,
    // Foreground watcher around the serve task; dropping it cancels both.
    _serve: Task<()>,
}

/// The MCP-over-HTTP listener.
struct HttpPart {
    port: u16,
    // A second handle on the bound socket: the old run's socket is only closed when its serve
    // task has been dropped, which happens later, so a restart on the same port takes this one
    // over instead of binding again.
    listener: TcpListener,
    _claim: TokenUse,
    _serve: Task<()>,
}

/// What `IdeServer::start` made, and why a transport it was asked for is missing.
struct Started {
    running: Option<Running>,
    ws_error: Option<SharedString>,
    http_error: Option<SharedString>,
}

/// The scratch selection clients were pushed and have not been told to forget.
struct PushedScratch {
    editor: EntityId,
    /// The notification that takes it back.
    empty: Arc<str>,
    to: Vec<mpsc::Sender<Arc<str>>>,
}

struct Running {
    // At least one of the two transports exists.
    ws: Option<WsPart>,
    http: Option<HttpPart>,
    // The connection numbers, one counter for both transports (each listener has its own cap).
    _conns: Conns,
    // Outbox of every client that has said `initialized`; dropping them closes the connections.
    clients: Vec<mpsc::Sender<Arc<str>>>,
    // Holds clones of those outboxes, so it is cleared with them: a forgotten connection closes.
    scratch: Option<PushedScratch>,
    // The answers given so far, by `consent::key`; they end with this server run.
    session: HashMap<String, Consent>,
    // Clients waiting for an answer, oldest first.
    pending: VecDeque<PendingClient>,
    // Whether the pending-queue cap was already logged this run.
    cap_logged: bool,
    // Moves on every `forget_approvals`; every connection compares it with the value it saw when
    // the user allowed it, and one that differs is closed (shared with `ws::serve_revocable`).
    revoked: Arc<AtomicU64>,
    // Answers the connections' calls on the foreground.
    _pump: Task<()>,
}

impl Running {
    fn connected(&self) -> usize {
        self.clients
            .iter()
            .filter(|client| !client.is_closed())
            .count()
    }
}

impl Drop for Running {
    // Runs before the fields drop, so the lock file goes before the listener closes.
    fn drop(&mut self) {
        if let Some(ws) = &self.ws {
            remove_lockfile(&ws.lock, std::process::id(), &ws.token);
        }
    }
}

pub(crate) struct IdeServer {
    pub(crate) project: Entity<Project>,
    pub(crate) workspace: WeakEntity<Workspace>,
    pub(crate) window: AnyWindowHandle,
    /// The editor whose selection changed last; it may no longer be the active item.
    pub(crate) last_editor: Option<WeakEntity<Editor>>,
    /// The editor of the last item that was active, terminals aside: the only one a scratch may
    /// still be reported from.
    pub(crate) held_editor: Option<EntityId>,
    // That item: a closed tab is left, though something else may keep its editor alive.
    held_item: Option<EntityId>,
    running: Option<Running>,
    // One sender per open wait (a tool call waiting for the user). Clearing the list cancels every
    // wait; it lives here, not in `Running`, so turning the server off and `forget_approvals`
    // reach it.
    waits: Vec<oneshot::Sender<()>>,
    // The diff proposals on screen (plan 06.7b); here, like `waits`, so that turning the server
    // off and `forget_approvals` close them.
    pub(crate) diffs: Vec<open_diff::OpenDiff>,
    // Diff ids; never reset.
    pub(crate) next_diff: u64,
    // Decision ids; never reset, so an id from an earlier run never names a later client.
    next_id: u64,
    // Why the last start failed; cleared by the next successful start or by disabling.
    start_error: Option<SharedString>,
    // Why the HTTP listener is missing although it was asked for (the WebSocket one, if wanted,
    // runs). Cleared like `start_error`; no automatic retry.
    http_error: Option<SharedString>,
    // The highest connection number any earlier run handed out; a diff or wait is keyed by its
    // connection's number, so a new run must never reuse one. Never reset.
    conn_floor: u64,
    // The (lock file, HTTP, HTTP port) the transports were last started for; a change restarts
    // them, and an equal one leaves a failed HTTP start alone.
    applied: Option<(bool, bool, u16)>,
    // Newest first, at most `LOG_CAP`.
    log: VecDeque<CallLogEntry>,
    // Follows the active editor's selection changes; rebound when the active item changes.
    _editor_sub: Option<Subscription>,
    // The pending push; replacing it cancels the previous one.
    debounce: Option<Task<()>>,
    // While the delete of the stored answers has not committed, stored "allow" answers are
    // ignored (for good if it failed): the read is synchronous and the delete is not.
    stored_ignored: bool,
    // Waits for that delete.
    forgetting: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl IdeServer {
    /// How many approved agents are connected. A client whose connection has ended does not count.
    pub fn connected(&self) -> usize {
        self.running.as_ref().map_or(0, Running::connected)
    }

    /// What the status item shows. A client whose connection has ended does not count.
    pub fn status_kind(&self) -> StatusKind {
        let connected = |running: &Running| running.connected();
        match (&self.running, &self.start_error, &self.http_error) {
            (Some(running), start_error, http_error) => {
                if let Some(waiting) = running.pending.front() {
                    StatusKind::Pending(waiting.name.clone())
                } else if let Some(error) = start_error {
                    StatusKind::Error(error.clone())
                } else if let Some(why) = http_error {
                    StatusKind::HttpError(why.clone())
                } else if connected(running) > 0 {
                    StatusKind::Connected(connected(running))
                } else {
                    // The HTTP port is the one a user types into a client's config.
                    let port = running.http.as_ref().map(|http| http.port);
                    let port = port.or(running.ws.as_ref().map(|ws| ws.port));
                    StatusKind::Listening {
                        port: port.unwrap_or_default(),
                    }
                }
            }
            (None, Some(error), _) => StatusKind::Error(error.clone()),
            (None, None, Some(why)) => StatusKind::HttpError(why.clone()),
            (None, None, None) => StatusKind::Off,
        }
    }

    /// The call log, newest first. The IDE Server page reads it from 06.8; tests until then.
    #[cfg(test)]
    pub(crate) fn log(&self) -> &VecDeque<CallLogEntry> {
        &self.log
    }

    pub(crate) fn record(&mut self, entry: CallLogEntry, cx: &mut Context<Self>) {
        self.log.push_front(entry);
        self.log.truncate(LOG_CAP);
        cx.notify();
    }

    /// A new client asks for consent. An answer already given this run, or stored as "always"
    /// for this project, is reused; otherwise the client waits in the queue for `decide` and the
    /// consent modal is shown.
    pub(crate) fn on_hello(
        &mut self,
        client: Arc<str>,
        decision: oneshot::Sender<Consent>,
        cx: &mut Context<Self>,
    ) {
        let roots = self.roots(cx);
        let key = consent::key(&roots, &client);
        let persist = !roots.is_empty();
        let stored_ignored = self.stored_ignored;
        // Stopped meanwhile: dropping `decision` makes the connection treat it as a refusal.
        let Some(running) = &mut self.running else {
            return;
        };
        if let Some(known) = running.session.get(&key) {
            decision.send(*known).ok();
            return;
        }
        if persist && !stored_ignored && consent::stored_allow(&key, cx) {
            running.session.insert(key, Consent::AllowedAlways);
            decision.send(Consent::AllowedAlways).ok();
            return;
        }
        if running.pending.len() >= MAX_PENDING {
            // Fail closed, and do not remember it: the user never saw this client.
            if !std::mem::replace(&mut running.cap_logged, true) {
                log::warn!("ide server: too many clients waiting for approval; refusing more");
            }
            decision.send(Consent::Denied).ok();
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        running.pending.push_back(PendingClient {
            id,
            key,
            name: client.as_ref().into(),
            persist,
            decision,
        });
        cx.notify();
        self.show_consent(cx);
    }

    /// The waiting client the modal asks about: its decision id and name.
    pub(crate) fn pending_front(&self) -> Option<(u64, SharedString)> {
        let waiting = self.running.as_ref()?.pending.front()?;
        Some((waiting.id, waiting.name.clone()))
    }

    /// Opens the consent modal in this server's window. Does nothing when one is open or when
    /// another modal refuses to close; `ApproveConnection` is the way back then.
    fn show_consent(&self, cx: &mut Context<Self>) {
        let (Some(front), Some(workspace)) = (self.pending_front(), self.workspace.upgrade())
        else {
            return;
        };
        let server = cx.entity();
        self.window
            .update(cx, |_, window, cx| {
                workspace.update(cx, |workspace, cx| {
                    consent_modal::open(workspace, &server, front, window, cx)
                })
            })
            .ok();
    }

    /// Revokes every approval: forgets the stored "always" answers and this run's answers, and
    /// closes every connection that was allowed: those that said `initialized` as their outboxes
    /// drop, the others at their next call (the revocation counter moved), so each client is
    /// asked again when it reconnects. A client that was waiting across the Forget has its
    /// connection closed when it is answered (the generation moved), and reconnects to be answered
    /// from the session.
    pub(crate) fn forget_approvals(&mut self, cx: &mut Context<Self>) {
        let delete = consent::forget_stored(cx);
        self.stored_ignored = true;
        self.waits.clear();
        self.end_diffs(cx);
        self.forgetting = Some(cx.spawn(async move |this, cx| {
            // A failed delete leaves the stored answers in place: keep ignoring them this run.
            if delete.await {
                this.update(cx, |this, _| this.stored_ignored = false).ok();
            }
        }));
        if let Some(running) = &mut self.running {
            running.session.clear();
            running.clients.clear();
            running.scratch = None;
            running.revoked.fetch_add(1, Ordering::SeqCst);
        }
        cx.notify();
    }

    /// Records the user's answer for the waiting client `id` and for every other one waiting
    /// under the same key. An unknown `id` (a stale click) does nothing.
    pub(crate) fn decide(&mut self, id: u64, consent: Consent, cx: &mut Context<Self>) {
        let Some(running) = &mut self.running else {
            return;
        };
        let Some(at) = running.pending.iter().position(|waiting| waiting.id == id) else {
            return;
        };
        if consent == Consent::Pending {
            return;
        }
        let key = running.pending[at].key.clone();
        let persist = running.pending[at].persist;
        running.session.insert(key.clone(), consent);
        let (same, rest): (VecDeque<_>, VecDeque<_>) = std::mem::take(&mut running.pending)
            .into_iter()
            .partition(|waiting| waiting.key == key);
        running.pending = rest;
        for waiting in same {
            // The client may have left meanwhile; nothing to tell it then.
            waiting.decision.send(consent).ok();
        }
        if consent == Consent::AllowedAlways && persist {
            consent::store_allow(key, cx);
        }
        cx.notify();
    }

    /// Opens a wait for a call allowed under `generation`: the receiver ends (cancelled) when the
    /// server drops the wait. Refused when the client has been revoked since (nothing may be
    /// shown to the user for it), when the server is off, or at `MAX_WAITS` open ones.
    pub(crate) fn begin_wait(&mut self, generation: u64) -> Result<oneshot::Receiver<()>, Refused> {
        let running = self.running.as_ref().ok_or(Refused::Stopped)?;
        if running.revoked.load(Ordering::SeqCst) != generation {
            return Err(Refused::Revoked);
        }
        // A wait whose future has ended no longer counts.
        self.waits.retain(|wait| !wait.is_canceled());
        if self.waits.len() >= MAX_WAITS {
            return Err(Refused::TooMany);
        }
        let (tx, rx) = oneshot::channel();
        self.waits.push(tx);
        Ok(rx)
    }

    #[cfg(test)]
    pub(crate) fn generation(&self) -> u64 {
        self.running
            .as_ref()
            .map_or(0, |running| running.revoked.load(Ordering::SeqCst))
    }

    #[cfg(test)]
    pub(crate) fn waits_open(&self) -> usize {
        self.waits.iter().filter(|wait| !wait.is_canceled()).count()
    }

    #[cfg(test)]
    pub(crate) fn waits_listed(&self) -> usize {
        self.waits.len()
    }

    #[cfg(test)]
    pub(crate) fn pending_front_id(&self) -> Option<u64> {
        self.running
            .as_ref()?
            .pending
            .front()
            .map(|waiting| waiting.id)
    }

    #[cfg(test)]
    pub(crate) fn pending_len(&self) -> usize {
        self.running
            .as_ref()
            .map_or(0, |running| running.pending.len())
    }

    #[cfg(test)]
    pub(crate) fn token(&self) -> Option<&str> {
        let ws = self.running.as_ref()?.ws.as_ref()?;
        Some(ws.token.as_str())
    }

    #[cfg(test)]
    pub(crate) fn conns(&self) -> Option<Conns> {
        self.running.as_ref().map(|running| running._conns.clone())
    }

    /// The port of the HTTP listener, while it runs.
    pub fn http_port(&self) -> Option<u16> {
        self.running.as_ref()?.http.as_ref().map(|http| http.port)
    }

    #[cfg(test)]
    pub(crate) fn ws_port(&self) -> Option<u16> {
        self.running.as_ref()?.ws.as_ref().map(|ws| ws.port)
    }

    #[cfg(test)]
    pub(crate) fn client_count(&self) -> usize {
        self.running
            .as_ref()
            .map_or(0, |running| running.clients.len())
    }

    // The workspace is still being built: this only subscribes to it and never reads it.
    fn new(
        project: Entity<Project>,
        workspace: &Entity<Workspace>,
        window: AnyWindowHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.subscribe(workspace, |this, workspace, event, cx| {
                if matches!(event, workspace::Event::ActiveItemChanged) {
                    this.follow_active_editor(&workspace, cx);
                }
            }),
            cx.observe_global::<SettingsStore>(|this, cx| this.sync(cx)),
            cx.subscribe(&project, |this, _, event, cx| {
                if matches!(
                    event,
                    project::Event::WorktreeAdded(_) | project::Event::WorktreeRemoved(_)
                ) {
                    this.rewrite_lock(cx);
                }
            }),
            cx.on_release(|this, cx| {
                this.take_run();
                release_token(cx);
            }),
            cx.on_app_quit(|this, cx| {
                this.take_run();
                this.waits.clear();
                this.end_diffs(cx);
                remove_token_file(cx);
                async {}
            }),
        ];
        let mut this = Self {
            project,
            workspace: workspace.downgrade(),
            window,
            last_editor: None,
            held_editor: None,
            held_item: None,
            running: None,
            waits: Vec::new(),
            diffs: Vec::new(),
            next_diff: 0,
            next_id: 0,
            start_error: None,
            http_error: None,
            applied: None,
            conn_floor: 0,
            log: VecDeque::new(),
            _editor_sub: None,
            debounce: None,
            stored_ignored: false,
            forgetting: None,
            _subscriptions: subscriptions,
        };
        this.sync(cx);
        this
    }

    /// Brings the transports in line with the settings: the lock file's WebSocket listener while
    /// `claude_code_lockfile`, the HTTP listener while `mcp_http`, both gone when disabled. A
    /// change of either switch or of the HTTP port restarts them as one run.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let settings = *IdeServerSettings::get_global(cx);
        let want = settings.enabled && (settings.claude_code_lockfile || settings.mcp_http);
        if !want {
            let mut changed = self.start_error.take().is_some();
            changed |= self.http_error.take().is_some();
            self.applied = None;
            if self.take_run() {
                self.stop_work(cx);
                changed = true;
            }
            release_token(cx);
            if changed {
                cx.notify();
            }
            return;
        }
        // The port only matters to the HTTP listener.
        let key = (
            settings.claude_code_lockfile,
            settings.mcp_http,
            if settings.mcp_http { settings.port } else { 0 },
        );
        if self.applied == Some(key) {
            return;
        }
        self.applied = Some(key);
        self.start_error = None;
        self.http_error = None;
        // A fixed HTTP port that stays the same keeps its socket across the restart.
        let reuse = self
            .running
            .as_ref()
            .and_then(|running| running.http.as_ref())
            .filter(|http| settings.mcp_http && settings.port != 0 && http.port == settings.port)
            .map(|http| http.listener.clone());
        // A restart ends everything the old run held, so no connection number outlives it.
        if self.take_run() {
            self.stop_work(cx);
        }
        let started = self.start(settings, reuse, cx);
        self.running = started.running;
        // A failure next to a transport that runs is not retried before the settings that start
        // the transports change again: a restart ends every session and approval. With nothing
        // running there is nothing to lose, so the next change tries again.
        if self.running.is_none() {
            self.applied = None;
        }
        self.start_error = started.ws_error;
        self.http_error = started.http_error;
        // After the start, so a token that the new run keeps is not dropped in between.
        release_token(cx);
        cx.notify();
    }

    /// Ends the run, if there is one. Its last connection number is remembered, so that no later
    /// run hands one out again.
    fn take_run(&mut self) -> bool {
        let Some(run) = self.running.take() else {
            return false;
        };
        self.conn_floor = self.conn_floor.max(run._conns.last());
        true
    }

    /// What the server owes when its run ends: open waits and diff proposals go.
    fn stop_work(&mut self, cx: &mut Context<Self>) {
        self.waits.clear();
        self.end_diffs(cx);
    }

    /// Starts the transports `settings` ask for. Each one fails on its own: the other runs, and
    /// the failure is reported next to it.
    fn start(
        &self,
        settings: IdeServerSettings,
        reuse: Option<TcpListener>,
        cx: &mut Context<Self>,
    ) -> Started {
        let mut ws_error = None;
        let ws_listener = settings
            .claude_code_lockfile
            .then(|| {
                let listener = ws::bind()?;
                let port = listener.local_addr()?.port();
                let token = token::new_token();
                let dir = lock_dir(cx);
                let lock = self.write_lock(&dir, port, &token, cx)?;
                anyhow::Ok((listener, port, token, lock, dir))
            })
            .and_then(|made| {
                made.inspect_err(|err| {
                    log::error!("ide server: could not start: {err:#}");
                    ws_error = Some(SharedString::from("could not start"));
                })
                .ok()
            });
        let mut http_error = None;
        let http_listener = settings
            .mcp_http
            .then(|| http_listener(settings.port, reuse, cx))
            .and_then(|made| {
                made.inspect_err(|why| {
                    log::warn!("ide server: http listener not started: {why}");
                    http_error = Some(why.clone());
                })
                .ok()
            });
        if ws_listener.is_none() && http_listener.is_none() {
            return Started {
                running: None,
                ws_error,
                http_error,
            };
        }
        let executor = cx.background_executor().clone();
        let ends = cx.has_global::<ServeEndsImmediately>();
        let conns = Conns::after(ws::MAX_CONNECTIONS, self.conn_floor);
        let revoked = Arc::new(AtomicU64::new(0));
        let (calls_tx, calls_rx) = mpsc::channel(ws::CALL_QUEUE);
        if cx.has_global::<CallsTap>() {
            cx.global_mut::<CallsTap>().0.push(calls_tx.clone());
        }
        let ws = ws_listener.map(|(listener, port, token, lock, dir)| {
            let serve_token: Arc<str> = Arc::from(token.as_str());
            let (executor, backoff) = (executor.clone(), executor.clone());
            let (serve_revoked, serve_calls, serve_conns) =
                (revoked.clone(), calls_tx.clone(), conns.split());
            // Returns the listener once serving ends, so it stays bound until the watcher below
            // has removed the lock file: a client never finds a lock for a dead port.
            let serve = cx.background_spawn(async move {
                {
                    let accepts = if ends {
                        futures::stream::empty().boxed()
                    } else {
                        listener.incoming().boxed()
                    };
                    ws::serve_revocable(
                        accepts,
                        port,
                        serve_token,
                        move || executor.timer(ws::HANDSHAKE_TIMEOUT),
                        move || backoff.timer(ws::ACCEPT_BACKOFF),
                        serve_conns,
                        serve_calls,
                        serve_revoked,
                    )
                    .await;
                }
                listener
            });
            cx.background_spawn(async move { sweep_stale(&dir) })
                .detach();
            WsPart {
                port,
                token,
                lock,
                _serve: Self::watch(serve, cx),
            }
        });
        let http = http_listener.map(|(listener, port, token, claim)| {
            let (executor, backoff) = (executor.clone(), executor.clone());
            let (serve_revoked, serve_calls, serve_conns) =
                (revoked.clone(), calls_tx.clone(), conns.split());
            let kept = listener.clone();
            let serve = cx.background_spawn(async move {
                {
                    let accepts = if ends {
                        futures::stream::empty().boxed()
                    } else {
                        listener.incoming().boxed()
                    };
                    http::serve(
                        accepts,
                        port,
                        token,
                        move |duration| executor.timer(duration),
                        move || backoff.timer(ws::ACCEPT_BACKOFF),
                        serve_conns,
                        serve_calls,
                        serve_revoked,
                    )
                    .await;
                }
                listener
            });
            HttpPart {
                port,
                listener: kept,
                _claim: claim,
                _serve: Self::watch(serve, cx),
            }
        });
        let pump = Self::pump(calls_rx, revoked.clone(), cx);
        Started {
            running: Some(Running {
                ws,
                http,
                _conns: conns,
                clients: Vec::new(),
                scratch: None,
                session: HashMap::new(),
                pending: VecDeque::new(),
                cap_logged: false,
                revoked,
                _pump: pump,
            }),
            ws_error,
            http_error,
        }
    }

    /// If the accept loop ever ends, drop `Running` (and with it the lock file), then the
    /// listener.
    fn watch(serve: Task<TcpListener>, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let listener = serve.await;
            this.update(cx, |this, cx| {
                this.take_run();
                this.applied = None;
                this.stop_work(cx);
                release_token(cx);
                cx.notify();
            })
            .ok();
            drop(listener);
        })
    }

    /// Answers the connections' calls on the foreground.
    fn pump(
        mut calls_rx: mpsc::Receiver<Call>,
        pump_revoked: Arc<AtomicU64>,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        cx.spawn(async move |this, cx| {
            // Calls waiting for the user; they are served here alongside new calls.
            let mut waiting = FuturesUnordered::new();
            loop {
                let call = select_biased! {
                    () = waiting.select_next_some() => continue,
                    call = calls_rx.next() => call,
                };
                let Some(call) = call else { break };
                if let Call::Tool {
                    client,
                    conn,
                    generation,
                    name,
                    args,
                    reply,
                } = call
                {
                    // The user revoked this client after the call was sent: run nothing.
                    if generation != pump_revoked.load(Ordering::SeqCst) {
                        let entry =
                            call_entry(&client, name, None, CallOutcome::Error("revoked".into()));
                        this.update(cx, |this, cx| this.record(entry, cx)).ok();
                        reply.send(tools::failure("Denied by the user")).ok();
                        continue;
                    }
                    // The client left while the call was queued: nothing to show or run for it.
                    if reply.is_canceled() {
                        let entry =
                            call_entry(&client, name, None, CallOutcome::Error("cancelled".into()));
                        this.update(cx, |this, cx| this.record(entry, cx)).ok();
                        continue;
                    }
                    let started = Instant::now();
                    let caller = Caller {
                        client,
                        conn,
                        generation,
                    };
                    match tools::run(this.clone(), &caller, &name, &args, cx).await {
                        Outcome::Done((payload, arg)) => {
                            let entry = call_entry(
                                &caller.client,
                                name,
                                arg.as_deref(),
                                outcome_of(&payload, started),
                            );
                            this.update(cx, |this, cx| this.record(entry, cx)).ok();
                            // The connection may be gone; nothing to tell it then.
                            reply.send(payload).ok();
                        }
                        Outcome::Wait(wait) => {
                            let held = Held {
                                client: caller.client,
                                name,
                                generation,
                                revoked: pump_revoked.clone(),
                                started,
                                reply,
                            };
                            waiting.push(waits::run(wait, held, this.clone(), cx.clone()));
                        }
                    }
                    continue;
                }
                let alive = this.update(cx, |this, cx| match call {
                    Call::Hello { client, decision } => this.on_hello(client, decision, cx),
                    Call::Ready(outbox) => {
                        let Some(running) = &mut this.running else {
                            return;
                        };
                        running.clients.retain(|client| !client.is_closed());
                        running.clients.push(outbox.clone());
                        this.push_current(outbox, cx);
                        cx.notify();
                    }
                    Call::Gone => {
                        if let Some(running) = &mut this.running {
                            running.clients.retain(|client| !client.is_closed());
                            // A client that left before it was answered need not be asked.
                            running
                                .pending
                                .retain(|waiting| !waiting.decision.is_canceled());
                        }
                        cx.notify();
                    }
                    Call::Tool { .. } => {}
                });
                if alive.is_err() {
                    break;
                }
            }
        })
    }

    pub(crate) fn active_editor(&self, cx: &App) -> Option<Entity<Editor>> {
        let item = self.workspace.upgrade()?.read(cx).active_item(cx)?;
        item.act_as::<Editor>(cx)
    }

    fn follow_active_editor(&mut self, workspace: &Entity<Workspace>, cx: &mut Context<Self>) {
        let item = workspace.read(cx).active_item(cx);
        let editor = item.as_ref().and_then(|item| item.act_as::<Editor>(cx));
        if item
            .as_ref()
            .is_some_and(|item| is_terminal(item.as_ref(), cx))
        {
            let workspace = workspace.read(cx);
            let open = self
                .held_item
                .is_some_and(|held| workspace.items(cx).any(|item| item.item_id() == held));
            if !open {
                self.held_editor = None;
            }
        } else {
            self.held_editor = editor.as_ref().map(|editor| editor.entity_id());
            self.held_item = item.map(|item| item.item_id());
        }
        self._editor_sub = editor.as_ref().map(|editor| {
            cx.subscribe(editor, |this, editor, event, cx| {
                if matches!(event, EditorEvent::SelectionsChanged { .. }) {
                    this.last_editor = Some(editor.downgrade());
                    this.schedule(editor.downgrade(), cx);
                }
            })
        });
        match editor {
            Some(editor) => self.schedule(editor.downgrade(), cx),
            // No push will follow.
            None => self.withdraw_left_scratch(),
        }
    }

    /// Pushes the editor's selection to every client once it has held still for the debounce.
    /// Nothing is sent for a selection the path guard refuses.
    fn schedule(&mut self, editor: WeakEntity<Editor>, cx: &mut Context<Self>) {
        if self
            .running
            .as_ref()
            .is_none_or(|running| running.clients.is_empty())
        {
            return;
        }
        let project = self.project.clone();
        let id = editor.entity_id();
        self.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SELECTION_DEBOUNCE).await;
            let found = selection(editor, project, this.clone(), cx).await;
            this.update(cx, |this, cx| match found {
                Ok((params, scratch)) => this.push_to_all(id, params, scratch, cx),
                Err(_) => this.withdraw_left_scratch(),
            })
            .ok();
        }));
    }

    /// Pushes a selection to every client, noting them as told when its file is a scratch.
    fn push_to_all(
        &mut self,
        editor: EntityId,
        params: Value,
        scratch: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(running) = &mut self.running else {
            return;
        };
        let empty = scratch.then(|| rpc::notification("selection_changed", withdrawal(&params)));
        let before = running.clients.len();
        broadcast(
            &mut running.clients,
            &rpc::notification("selection_changed", params),
        );
        running.scratch = empty.map(|empty| PushedScratch {
            editor,
            empty,
            to: running.clients.clone(),
        });
        if running.clients.len() != before {
            cx.notify();
        }
    }

    /// `client` alone was pushed the selection of the scratch in `editor`.
    fn note_told(&mut self, editor: EntityId, empty: Arc<str>, client: mpsc::Sender<Arc<str>>) {
        let Some(running) = &mut self.running else {
            return;
        };
        match &mut running.scratch {
            Some(pushed) if pushed.editor == editor => {
                if !pushed.to.iter().any(|told| told.same_receiver(&client)) {
                    pushed.to.push(client);
                }
            }
            other => {
                *other = Some(PushedScratch {
                    editor,
                    empty,
                    to: vec![client],
                })
            }
        }
    }

    /// Sends one empty selection to those told of a scratch the user has since left.
    fn withdraw_left_scratch(&mut self) {
        let held = self.held_editor;
        if let Some(running) = &mut self.running
            && let Some(mut pushed) = running
                .scratch
                .take_if(|pushed| Some(pushed.editor) != held)
        {
            broadcast(&mut pushed.to, &pushed.empty);
        }
    }

    /// Sends the editor's newest selection as `at_mentioned` to every connected, approved client,
    /// at once (no debounce, nothing is read from disk or saved). Resolves with the text to show
    /// the user: why nothing was sent, or that it was (with a caveat when there is one).
    pub(crate) fn send_mention(
        &mut self,
        editor: Option<WeakEntity<Editor>>,
        cx: &mut Context<Self>,
    ) -> Task<Option<String>> {
        let notice = |text: &str| Task::ready(Some(text.to_string()));
        // Checked first: with AI off nothing is sent, whatever else is true.
        if DisableAiSettings::get_global(cx).disable_ai {
            return notice(MENTION_AI_OFF);
        }
        let Some(running) = &mut self.running else {
            return notice(MENTION_OFF);
        };
        // Only clients that said `initialized` after being approved are in the list.
        running.clients.retain(|client| !client.is_closed());
        if running.clients.is_empty() {
            let waiting = !running.pending.is_empty();
            return notice(if waiting {
                MENTION_PENDING
            } else {
                MENTION_NO_CLIENT
            });
        }
        let Some(editor) = editor else {
            return notice(MENTION_NO_EDITOR);
        };
        let project = self.project.clone();
        cx.spawn(async move |this, cx| {
            let found = match mention(editor, project, this.clone(), cx).await {
                Ok(found) => found,
                Err(refusal) => return Some(refusal),
            };
            // A mention without a range is the whole file.
            let sent_lines = found.params.get("lineStart").is_some();
            let note = rpc::notification("at_mentioned", found.params);
            this.update(cx, |this, cx| {
                // The server may have stopped or lost its clients while the path was checked.
                let Some(running) = &mut this.running else {
                    return Some(MENTION_OFF.to_string());
                };
                running.clients.retain(|client| !client.is_closed());
                if running.clients.is_empty() {
                    return Some(MENTION_NO_CLIENT.to_string());
                }
                broadcast(&mut running.clients, &note);
                cx.notify();
                Some(
                    if found.unsaved {
                        MENTION_UNSAVED
                    } else if sent_lines {
                        MENTION_SENT
                    } else {
                        MENTION_SENT_FILE
                    }
                    .to_string(),
                )
            })
            .ok()
            .flatten()
        })
    }

    /// Tells one new client the current selection (else the latest one).
    fn push_current(&self, mut outbox: mpsc::Sender<Arc<str>>, cx: &mut Context<Self>) {
        let Some(editor) = self
            .active_editor(cx)
            .map(|editor| editor.downgrade())
            .or_else(|| self.last_editor.clone())
        else {
            return;
        };
        let project = self.project.clone();
        let id = editor.entity_id();
        cx.spawn(async move |this, cx| {
            let Ok((params, scratch)) = selection(editor, project, this.clone(), cx).await else {
                return;
            };
            let empty =
                scratch.then(|| rpc::notification("selection_changed", withdrawal(&params)));
            if outbox
                .try_send(rpc::notification("selection_changed", params))
                .is_ok()
                && let Some(empty) = empty
            {
                this.update(cx, |this, _| this.note_told(id, empty, outbox))
                    .ok();
            }
        })
        .detach();
    }

    /// The absolute paths of the project's visible folders, sorted.
    fn roots(&self, cx: &App) -> Vec<String> {
        let mut folders: Vec<String> = self
            .project
            .read(cx)
            .visible_worktrees(cx)
            .map(|worktree| worktree.read(cx).abs_path().to_string_lossy().into_owned())
            .collect();
        folders.sort();
        folders
    }

    fn write_lock(&self, dir: &Path, port: u16, token: &str, cx: &App) -> anyhow::Result<PathBuf> {
        let folders = self.roots(cx);
        write_lockfile(
            dir,
            port,
            &LockContent {
                pid: std::process::id(),
                workspace_folders: folders,
                ide_name: "Zenith",
                transport: "ws",
                auth_token: token,
            },
        )
    }

    /// Same file, port and token, new folder list.
    fn rewrite_lock(&mut self, cx: &mut Context<Self>) {
        let Some(ws) = self
            .running
            .as_ref()
            .and_then(|running| running.ws.as_ref())
        else {
            return;
        };
        let Some(dir) = ws.lock.parent() else {
            return;
        };
        if let Err(err) = self.write_lock(dir, ws.port, &ws.token, cx) {
            log::error!("ide server: could not update the lock file: {err:#}");
        }
    }
}
