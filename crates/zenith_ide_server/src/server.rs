//! Per-workspace server lifecycle: starts the WebSocket listener and the lock file while the
//! settings ask for it, and removes both when the setting turns off, the workspace is released
//! or the app quits.

use crate::{
    IdeServerSettings,
    lockfile::{self, LockContent, remove_lockfile, sweep_stale, write_lockfile},
    token, tools,
    ws::{self, Call},
};
use futures::{StreamExt as _, channel::mpsc};
use gpui::{App, AppContext as _, Context, Entity, Global, Subscription, Task};
use project::Project;
use settings::{Settings as _, SettingsStore};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use workspace::Workspace;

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
        let server = cx.new(|cx| IdeServer::new(workspace.project().clone(), cx));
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

struct IdeServer {
    project: Entity<Project>,
    running: Option<Running>,
    _subscriptions: Vec<Subscription>,
}

impl IdeServer {
    fn new(project: Entity<Project>, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![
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
            running: None,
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
                let alive = this.update(cx, |this, cx| match call {
                    Call::Ready(outbox) => {
                        if let Some(running) = &mut this.running {
                            running.clients.push(outbox);
                        }
                    }
                    Call::Tool {
                        name,
                        args: _,
                        reply,
                    } => {
                        let payload = tools::call(&name, this.project.read(cx), cx);
                        // The connection may be gone; nothing to tell it then.
                        reply.send(payload).ok();
                    }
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
