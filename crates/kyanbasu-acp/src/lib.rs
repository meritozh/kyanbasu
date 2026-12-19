//! Process-wide ACP panel. Only the worker owns adapter connections and private listeners.
mod adapter;
mod connection;
mod panel;

pub use adapter::AgentSpec;
use connection::{Connection, Turn};
use kyanbasu_core::Session;
use panel::Model;
pub use panel::{Agent, Choice, Item, PanelState, PermissionState, Status};
use std::{
    sync::{Arc, Mutex, OnceLock},
    thread,
    time::Duration,
};
use tokio::{
    runtime::Builder,
    sync::{Notify, mpsc, oneshot, watch},
    time::{sleep, timeout},
};

pub fn start(session: Arc<Session>) -> Result<&'static Handle, String> {
    static HANDLE: OnceLock<Result<Handle, String>> = OnceLock::new();
    HANDLE
        .get_or_init(|| {
            Handle::with_specs(
                session,
                [AgentSpec::new(Agent::Claude), AgentSpec::new(Agent::Codex)],
            )
        })
        .as_ref()
        .map_err(Clone::clone)
}

struct Shared {
    editor: Arc<Session>,
    model: Mutex<Model>,
    dirty: Notify,
    snapshots: watch::Sender<PanelState>,
}

impl Shared {
    fn edit<T>(&self, f: impl FnOnce(&mut Model) -> T) -> T {
        let result = f(&mut self.model.lock().unwrap());
        self.dirty.notify_one();
        result
    }

    async fn publish(&self) {
        loop {
            self.dirty.notified().await;
            let snapshot = self.model.lock().unwrap().panel.clone();
            self.snapshots.send_replace(snapshot);
            sleep(Duration::from_millis(50)).await;
        }
    }
}

enum Command {
    Send(String, Agent, oneshot::Receiver<()>),
    Switch,
    Quit,
}

pub struct Handle {
    shared: Arc<Shared>,
    specs: [AgentSpec; 2],
    worker: Mutex<Option<Worker>>,
}

struct Worker {
    tx: mpsc::UnboundedSender<Command>,
    quit: Arc<Notify>,
    thread: thread::JoinHandle<()>,
}

impl Handle {
    pub fn with_specs(editor: Arc<Session>, specs: [AgentSpec; 2]) -> Result<Self, String> {
        if specs[0].name == specs[1].name {
            return Err("expected Claude and Codex".into());
        }
        let shared = Arc::new(Shared {
            editor,
            model: Mutex::default(),
            dirty: Notify::new(),
            snapshots: watch::channel(PanelState::default()).0,
        });
        Ok(Self {
            shared,
            specs,
            worker: Mutex::default(),
        })
    }

    fn spawn_worker(&self) -> Result<Worker, String> {
        let (tx, rx) = mpsc::unbounded_channel();
        let rt = Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let state = self.shared.clone();
        let specs = self.specs.clone();
        let quit = Arc::new(Notify::new());
        let closing = quit.clone();
        let worker = thread::Builder::new()
            .name("kyanbasu-acp".into())
            .spawn(move || {
                rt.block_on(async {
                    tokio::select! {
                        _ = state.publish() => unreachable!(),
                        _ = run(&state, specs, rx) => {}
                        // Give pending Cancelled replies a chance to flush, even if the
                        // adapter ignores session/cancel. Never wait ten seconds on quit.
                        _ = async {
                            closing.notified().await;
                            sleep(Duration::from_millis(250)).await;
                        } => {}
                    }
                });
            })
            .map_err(|e| e.to_string())?;
        Ok(Worker {
            tx,
            quit,
            thread: worker,
        })
    }

    /// nsh can mount a new engine after the previous engine quit in the same
    /// process. Keep its transcript, but never reuse a torn-down connection.
    pub fn remount(&self) {
        let mut m = self.shared.model.lock().unwrap();
        if m.closed {
            m.closed = false;
            if m.session.is_some() {
                m.disconnect();
                lost(&mut m);
            }
            m.panel.status = Status::Idle;
            m.panel.error = None;
            self.shared.snapshots.send_replace(m.panel.clone());
        }
    }

    pub fn subscribe(&self) -> watch::Receiver<PanelState> {
        self.shared.snapshots.subscribe()
    }

    /// Reserve the turn before returning so even two Sends in the same UI frame cannot queue.
    pub fn send(&self, text: impl Into<String>) -> bool {
        let text = text.into();
        self.shared.edit(|m| {
            if text.trim().is_empty() || !m.ready() {
                return false;
            }
            let mut worker = self.worker.lock().unwrap();
            let worker = match worker.as_ref() {
                Some(w) => w,
                None => match self.spawn_worker() {
                    Ok(w) => worker.insert(w),
                    Err(error) => {
                        m.error(error);
                        self.shared.snapshots.send_replace(m.panel.clone());
                        return false;
                    }
                },
            };
            let (stop, rx) = oneshot::channel();
            if worker
                .tx
                .send(Command::Send(text.clone(), m.panel.agent, rx))
                .is_err()
            {
                return false;
            }
            m.stop = Some(stop);
            m.panel.status = Status::Starting;
            m.panel.error = None;
            m.panel.items.push(Item::User { text });
            true
        })
    }

    pub fn select(&self, agent: Agent) -> bool {
        self.shared.edit(|m| {
            if !m.ready() {
                return false;
            }
            if agent != m.panel.agent {
                let worker = self.worker.lock().unwrap();
                if let Some(w) = worker.as_ref()
                    && w.tx.send(Command::Switch).is_err()
                {
                    return false;
                }
                m.panel = PanelState {
                    agent,
                    ..Default::default()
                };
                m.disconnect();
                if worker.is_none() {
                    self.shared.snapshots.send_replace(m.panel.clone());
                }
            }
            true
        })
    }

    pub fn respond(&self, request_id: &str, option_id: &str) -> bool {
        self.shared.edit(|m| m.respond(request_id, option_id))
    }

    pub fn stop(&self) {
        // Serialized with acquire. Stop while starting must also prevent a later acquire.
        self.shared.edit(|m| {
            self.shared.editor.revoke();
            cancel(m);
        });
    }

    pub fn shutdown(&self) {
        self.shared.edit(|m| {
            if !m.closed {
                m.closed = true;
                if m.stop.is_some() {
                    if let kyanbasu_core::Controller::Agent(a) =
                        &self.shared.editor.snapshot().state.control
                        && a.kind == kyanbasu_core::AgentKind::Acp
                    {
                        let _ = self.shared.editor.release(&a.id);
                    }
                    cancel(m);
                }
                if let Some(w) = self.worker.lock().unwrap().as_ref() {
                    let _ = w.tx.send(Command::Quit);
                    w.quit.notify_one();
                }
            }
        });
        if let Some(worker) = self.worker.lock().unwrap().take() {
            let _ = worker.thread.join();
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn cancel(m: &mut Model) {
    if let Some(stop) = m.stop.take() {
        m.panel.status = Status::Stopping;
        m.cancel_permissions();
        let _ = stop.send(());
    }
}

async fn run(
    shared: &Arc<Shared>,
    specs: [AgentSpec; 2],
    mut rx: mpsc::UnboundedReceiver<Command>,
) {
    let mut live: Option<Connection> = None;
    loop {
        let cmd = if let Some(conn) = &mut live {
            tokio::select! {
                biased;
                cmd = rx.recv() => cmd,
                error = &mut conn.driver => {
                    live = None;
                    shared.edit(|m| {
                        if m.session.is_some() {
                            m.disconnect();
                            if m.ready() { m.error(error); }
                            lost(m);
                        }
                    });
                    continue;
                }
            }
        } else {
            rx.recv().await
        };
        let (text, agent, mut stop) = match cmd {
            Some(Command::Send(text, agent, stop)) => (text, agent, stop),
            Some(Command::Switch) => {
                live = None;
                continue;
            }
            Some(Command::Quit) | None => break,
        };
        let spec = specs.iter().find(|s| s.name == agent).unwrap();
        let result = async {
            if live.is_none() {
                let setup = timeout(Duration::from_secs(60), Connection::open(shared, spec));
                live = tokio::select! {
                    biased;
                    _ = &mut stop => return Ok(Turn::Finished),
                    result = setup => Some(result.map_err(|_| "Agent startup timed out")??),
                };
            }
            live.as_mut().unwrap().prompt(shared, text, stop).await
        }
        .await;
        let had_session = live.is_some();
        if result.is_err() {
            live = None;
        }
        shared.edit(|m| {
            m.stop = None;
            m.cancel_permissions();
            m.panel.status = Status::Idle;
            match result {
                Ok(Turn::Notice(text)) => m.panel.items.push(Item::Notice { text }),
                Ok(Turn::Busy(message)) => m.error(message),
                Ok(Turn::Finished) => {
                    if live.is_none() {
                        m.disconnect();
                    }
                }
                Err(error) => {
                    m.disconnect();
                    m.error(error);
                    if had_session {
                        lost(m);
                    }
                }
            }
        });
    }
}

fn lost(m: &mut Model) {
    m.panel.items.push(Item::Notice {
        text: "The previous conversation context was lost.".into(),
    });
}
