//! Per-workspace server lifecycle: starts the WebSocket listener and the lock file while the
//! settings ask for it, and removes both when the setting turns off, the workspace is released
//! or the app quits.

use crate::{
    IdeServerSettings,
    lockfile::{self, LockContent, remove_lockfile, sweep_stale, write_lockfile},
    rpc,
    selection::selection,
    token, tools,
    ws::{self, Call},
};
use editor::{Editor, EditorEvent};
use futures::{StreamExt as _, channel::mpsc};
use gpui::{App, AppContext as _, Context, Entity, Global, Subscription, Task, WeakEntity};
use project::Project;
use settings::{Settings as _, SettingsStore};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use workspace::Workspace;

/// How long a selection must hold still before it is pushed.
const SELECTION_DEBOUNCE: Duration = Duration::from_millis(100);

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
        if window.is_none() || !workspace.project().read(cx).is_local() {
            return;
        }
        let project = workspace.project().clone();
        let this = cx.entity();
        let server = cx.new(|cx| IdeServer::new(project, &this, cx));
        #[cfg(test)]
        if cx.has_global::<ServerTap>() {
            cx.global_mut::<ServerTap>().0.push(server.downgrade());
        }
        // The server lives exactly as long as the workspace.
        cx.on_release(move |_, _| drop(server)).detach();
    })
    .detach();
}

struct Running {
    port: u16,
    token: String,
    lock: PathBuf,
    // Outbox of every client that has said `initialized`; dropping them closes the connections.
    clients: Vec<mpsc::Sender<Arc<str>>>,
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
    /// The editor whose selection changed last; it may no longer be the active item.
    pub(crate) last_editor: Option<WeakEntity<Editor>>,
    running: Option<Running>,
    // Follows the active editor's selection changes; rebound when the active item changes.
    _editor_sub: Option<Subscription>,
    // The pending push; replacing it cancels the previous one.
    debounce: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl IdeServer {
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
            cx.on_app_quit(|this, _| {
                this.running = None;
                async {}
            }),
        ];
        let mut this = Self {
            project,
            workspace: workspace.downgrade(),
            last_editor: None,
            running: None,
            _editor_sub: None,
            debounce: None,
            _subscriptions: subscriptions,
        };
        this.sync(cx);
        this
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let settings = IdeServerSettings::get_global(cx);
        let want = settings.enabled && settings.claude_code_lockfile;
        if want == self.running.is_some() {
            return;
        }
        if !want {
            self.running = None;
            return;
        }
        match self.start(cx) {
            Ok(running) => self.running = Some(running),
            Err(err) => log::error!("ide server: could not start: {err:#}"),
        }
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
                ws::serve(
                    accepts,
                    port,
                    serve_token,
                    move || executor.timer(ws::HANDSHAKE_TIMEOUT),
                    move || backoff.timer(ws::ACCEPT_BACKOFF),
                    ws::MAX_CONNECTIONS,
                    calls_tx,
                )
                .await;
            }
            listener
        });
        // If the accept loop ever ends, drop `Running` (and with it the lock file), then the
        // listener.
        let serve = cx.spawn(async move |this, cx| {
            let listener = serve.await;
            this.update(cx, |this, _| this.running = None).ok();
            drop(listener);
        });
        let pump = cx.spawn(async move |this, cx| {
            while let Some(call) = calls_rx.next().await {
                if let Call::Tool { name, reply, .. } = call {
                    let payload = tools::call(this.clone(), &name, cx).await;
                    // The connection may be gone; nothing to tell it then.
                    reply.send(payload).ok();
                    continue;
                }
                let alive = this.update(cx, |this, cx| match call {
                    Call::Ready(outbox) => {
                        let Some(running) = &mut this.running else {
                            return;
                        };
                        running.clients.retain(|client| !client.is_closed());
                        running.clients.push(outbox.clone());
                        this.push_current(outbox, cx);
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
            this.update(cx, |this, _| {
                if let Some(running) = &mut this.running {
                    broadcast(&mut running.clients, &note);
                }
            })
            .ok();
        }));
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

    fn write_lock(&self, dir: &Path, port: u16, token: &str, cx: &App) -> anyhow::Result<PathBuf> {
        let mut folders: Vec<String> = self
            .project
            .read(cx)
            .visible_worktrees(cx)
            .map(|worktree| worktree.read(cx).abs_path().to_string_lossy().into_owned())
            .collect();
        folders.sort();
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
