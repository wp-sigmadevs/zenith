//! Per-workspace server lifecycle: starts the WebSocket listener and the lock file while the
//! settings ask for it, and removes both when the setting turns off, the workspace is released
//! or the app quits.

use crate::{
    ApproveConnection, ForgetConnectionApprovals, IdeServerSettings, SendToClaudeCode,
    consent::{self, Consent, MAX_PENDING},
    consent_modal,
    lockfile::{self, LockContent, remove_lockfile, sweep_stale, write_lockfile},
    mention::mention,
    open_diff, rpc,
    selection::selection,
    status::{IdeStatus, StatusKind},
    token,
    tools::{self, Caller},
    waits::{self, Held, MAX_WAITS, Outcome, Refused},
    ws::{self, Call},
};
use editor::{Editor, EditorEvent};
use futures::{
    StreamExt as _,
    channel::{mpsc, oneshot},
    select_biased,
    stream::FuturesUnordered,
};
use gpui::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, Global, SharedString, Subscription,
    Task, WeakEntity,
};
use project::{DisableAiSettings, Project};
use settings::{Settings as _, SettingsStore};
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};
use workspace::{Toast, Workspace, notifications::NotificationId};

/// What `SendToClaudeCode` tells the user when it sends nothing, or when it sends with a caveat.
pub(crate) const MENTION_OFF: &str = "The IDE server is off (zenith.ide_server.enabled).";
pub(crate) const MENTION_PENDING: &str = "Approve Claude Code first: run 'zenith ide server: approve connection' from the command palette, or click 'IDE: approve' in the status bar.";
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

struct Running {
    port: u16,
    token: String,
    lock: PathBuf,
    // Outbox of every client that has said `initialized`; dropping them closes the connections.
    clients: Vec<mpsc::Sender<Arc<str>>>,
    // The answers given so far, by `consent::key`; they end with this server run.
    session: HashMap<String, Consent>,
    // Clients waiting for an answer, oldest first.
    pending: VecDeque<PendingClient>,
    // Whether the pending-queue cap was already logged this run.
    cap_logged: bool,
    // Moves on every `forget_approvals`; every connection compares it with the value it saw when
    // the user allowed it, and one that differs is closed (shared with `ws::serve_revocable`).
    revoked: Arc<AtomicU64>,
    // Foreground watcher around the serve task; dropping `Running` cancels both.
    _serve: Task<()>,
    // Answers the connections' calls on the foreground.
    _pump: Task<()>,
}

impl Drop for Running {
    // Runs before the fields drop, so the lock file goes before the listener closes.
    fn drop(&mut self) {
        remove_lockfile(&self.lock, std::process::id(), &self.token);
    }
}

pub(crate) struct IdeServer {
    pub(crate) project: Entity<Project>,
    pub(crate) workspace: WeakEntity<Workspace>,
    pub(crate) window: AnyWindowHandle,
    /// The editor whose selection changed last; it may no longer be the active item.
    pub(crate) last_editor: Option<WeakEntity<Editor>>,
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
    /// What the status item shows. A client whose connection has ended does not count.
    pub fn status_kind(&self) -> StatusKind {
        match (&self.running, &self.start_error) {
            (Some(running), _) => {
                if let Some(waiting) = running.pending.front() {
                    StatusKind::Pending(waiting.name.clone())
                } else if running.clients.iter().any(|client| !client.is_closed()) {
                    StatusKind::Connected
                } else {
                    StatusKind::Listening { port: running.port }
                }
            }
            (None, Some(error)) => StatusKind::Error(error.clone()),
            (None, None) => StatusKind::Off,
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
        self.running.as_ref().map(|running| running.token.as_str())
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
            cx.on_app_quit(|this, cx| {
                this.running = None;
                this.waits.clear();
                this.end_diffs(cx);
                async {}
            }),
        ];
        let mut this = Self {
            project,
            workspace: workspace.downgrade(),
            window,
            last_editor: None,
            running: None,
            waits: Vec::new(),
            diffs: Vec::new(),
            next_diff: 0,
            next_id: 0,
            start_error: None,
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

    fn sync(&mut self, cx: &mut Context<Self>) {
        let settings = IdeServerSettings::get_global(cx);
        let want = settings.enabled && settings.claude_code_lockfile;
        if !want && self.start_error.take().is_some() {
            cx.notify();
        }
        if want == self.running.is_some() {
            return;
        }
        self.start_error = None;
        if !want {
            self.running = None;
            self.waits.clear();
            self.end_diffs(cx);
            cx.notify();
            return;
        }
        match self.start(cx) {
            Ok(running) => self.running = Some(running),
            Err(err) => {
                log::error!("ide server: could not start: {err:#}");
                self.start_error = Some("could not start".into());
            }
        }
        cx.notify();
    }

    fn start(&self, cx: &mut Context<Self>) -> anyhow::Result<Running> {
        let listener = ws::bind()?;
        let port = listener.local_addr()?.port();
        let token = token::new_token();
        let dir = lock_dir(cx);
        let lock = self.write_lock(&dir, port, &token, cx)?;
        let executor = cx.background_executor().clone();
        let serve_token: Arc<str> = Arc::from(token.as_str());
        let backoff = executor.clone();
        let ends = cx.has_global::<ServeEndsImmediately>();
        let revoked = Arc::new(AtomicU64::new(0));
        let serve_revoked = revoked.clone();
        let (calls_tx, mut calls_rx) = mpsc::channel(ws::CALL_QUEUE);
        if cx.has_global::<CallsTap>() {
            cx.global_mut::<CallsTap>().0.push(calls_tx.clone());
        }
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
                    ws::MAX_CONNECTIONS,
                    calls_tx,
                    serve_revoked,
                )
                .await;
            }
            listener
        });
        // If the accept loop ever ends, drop `Running` (and with it the lock file), then the
        // listener.
        let serve = cx.spawn(async move |this, cx| {
            let listener = serve.await;
            this.update(cx, |this, cx| {
                this.running = None;
                this.waits.clear();
                this.end_diffs(cx);
                cx.notify();
            })
            .ok();
            drop(listener);
        });
        let pump_revoked = revoked.clone();
        let pump = cx.spawn(async move |this, cx| {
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
        });
        cx.background_spawn(async move { sweep_stale(&dir) })
            .detach();
        Ok(Running {
            port,
            token,
            lock,
            clients: Vec::new(),
            session: HashMap::new(),
            pending: VecDeque::new(),
            cap_logged: false,
            revoked,
            _serve: serve,
            _pump: pump,
        })
    }

    pub(crate) fn active_editor(&self, cx: &App) -> Option<Entity<Editor>> {
        let item = self.workspace.upgrade()?.read(cx).active_item(cx)?;
        item.act_as::<Editor>(cx)
    }

    fn follow_active_editor(&mut self, workspace: &Entity<Workspace>, cx: &mut Context<Self>) {
        let editor = workspace
            .read(cx)
            .active_item(cx)
            .and_then(|item| item.act_as::<Editor>(cx));
        self._editor_sub = editor.as_ref().map(|editor| {
            cx.subscribe(editor, |this, editor, event, cx| {
                if matches!(event, EditorEvent::SelectionsChanged { .. }) {
                    this.last_editor = Some(editor.downgrade());
                    this.schedule(editor.downgrade(), cx);
                }
            })
        });
        if let Some(editor) = editor {
            self.schedule(editor.downgrade(), cx);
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
        self.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SELECTION_DEBOUNCE).await;
            let Ok(params) = selection(editor, project, cx).await else {
                return;
            };
            let note = rpc::notification("selection_changed", params);
            this.update(cx, |this, cx| {
                if let Some(running) = &mut this.running {
                    let before = running.clients.len();
                    broadcast(&mut running.clients, &note);
                    if running.clients.len() != before {
                        cx.notify();
                    }
                }
            })
            .ok();
        }));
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
            let found = match mention(editor, project, cx).await {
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
        cx.spawn(async move |_, cx| {
            if let Ok(params) = selection(editor, project, cx).await {
                outbox
                    .try_send(rpc::notification("selection_changed", params))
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
        let Some(running) = &self.running else {
            return;
        };
        let Some(dir) = running.lock.parent() else {
            return;
        };
        if let Err(err) = self.write_lock(dir, running.port, &running.token, cx) {
            log::error!("ide server: could not update the lock file: {err:#}");
        }
    }
}
