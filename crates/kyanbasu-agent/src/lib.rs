//! Same-binary MCP transport for the process-wide editor session.
pub mod batch;
mod client;
mod tools;

pub use client::{bridge, run_from_env};
use kyanbasu_core::{AgentKind, AgentRef, Session};
use kyanbasu_render::Offscreen;
use rmcp::ServiceExt;
use std::{
    env, fs, io,
    io::Read,
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt},
        net::{UnixListener as Listener, UnixStream as Stream},
    },
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    thread,
    time::Duration,
};
use tokio::{
    net::{UnixListener, UnixStream},
    runtime::{Builder, Handle},
    sync::Mutex,
    task::{JoinHandle, JoinSet},
    time::timeout,
};
pub use tools::has_tool;

fn socket_path() -> io::Result<PathBuf> {
    if let Some(path) = env::var_os("KYANBASU_AGENT_SOCKET") {
        return Ok(path.into());
    }
    let home = env::home_dir().ok_or_else(|| io::Error::other("missing home directory"))?;
    Ok(home.join("Library/Application Support/dev.kyanbasu.app/agent.sock"))
}

fn uid() -> u32 {
    // SAFETY: geteuid takes no arguments and has no preconditions.
    unsafe { libc::geteuid() }
}

fn check_peer(stream: &UnixStream) -> io::Result<()> {
    if stream.peer_cred()?.uid() != uid() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "agent peer UID mismatch",
        ));
    }
    Ok(())
}

fn bind(path: &Path) -> io::Result<Listener> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("missing socket directory"))?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let meta = dir.symlink_metadata()?;
    if !meta.is_dir() || meta.uid() != uid() {
        return Err(io::Error::other(
            "agent socket requires a user-owned directory",
        ));
    }
    if meta.mode() & 0o777 != 0o700 {
        // Never chmod a shared location like /tmp supplied via the override.
        if env::var_os("KYANBASU_AGENT_SOCKET").is_some()
            && dir
                .read_dir()?
                .any(|entry| !entry.is_ok_and(|e| e.path() == path))
        {
            return Err(io::Error::other(
                "use a private 0700 directory for KYANBASU_AGENT_SOCKET",
            ));
        }
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }

    // Serialize the probe/unlink/bind sequence across simultaneous launches.
    let lock = fs::File::options()
        .create(true)
        .append(true)
        .open(dir.join(".agent.lock"))?;
    lock.try_lock()?;
    match path.symlink_metadata() {
        Ok(meta) if meta.file_type().is_socket() && meta.uid() == uid() => {
            match Stream::connect(path) {
                Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => fs::remove_file(path)?,
                Err(e) => return Err(e),
                Ok(_) => return Err(io::ErrorKind::AddrInUse.into()),
            }
        }
        Ok(_) => return Err(io::ErrorKind::AlreadyExists.into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let listener = Listener::bind(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

struct Server {
    session: Arc<Session>,
    exporter: Arc<Mutex<Offscreen>>,
    runtime: Handle,
    path: PathBuf,
}

static STARTED: OnceLock<Result<Arc<Server>, String>> = OnceLock::new();

/// Start once even if the native module is registered again during hot reload.
pub fn start(session: Arc<Session>) -> Result<(), String> {
    STARTED
        .get_or_init(|| start_thread(session).map_err(|e| e.to_string()))
        .as_ref()
        .map(|_| ())
        .map_err(Clone::clone)
}

fn start_thread(session: Arc<Session>) -> io::Result<Arc<Server>> {
    let path = socket_path()?;
    let listener = bind(&path)?;
    let rt = Builder::new_current_thread().enable_all().build()?;
    let server = Arc::new(Server {
        exporter: Arc::new(Mutex::new(Offscreen::new(session.fonts()))),
        session,
        runtime: rt.handle().clone(),
        path,
    });
    let main = server.clone();
    let listener = {
        let _guard = rt.enter();
        UnixListener::from_std(listener)?
    };
    thread::Builder::new()
        .name("kyanbasu-agent".into())
        .spawn(move || rt.block_on(serve(listener, main, None)))?;
    Ok(server)
}

/// The ACP session owns control across MCP reconnects and releases it on teardown.
pub struct PrivateListener {
    path: PathBuf,
    task: JoinHandle<()>,
    session: Arc<Session>,
    id: String,
}

impl PrivateListener {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for PrivateListener {
    fn drop(&mut self) {
        self.task.abort();
        let _ = fs::remove_file(&self.path);
        self.session.forget(&self.id);
    }
}

pub fn serve_private(agent: AgentRef) -> io::Result<PrivateListener> {
    let server = STARTED
        .get()
        .ok_or_else(|| io::Error::other("agent server not started"))?
        .as_ref()
        .map_err(|e| io::Error::other(e.clone()))?;
    if agent.kind != AgentKind::Acp || !agent.id.starts_with("acp-") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected an ACP session",
        ));
    }
    // Keep the filename short for sockaddr_un on macOS.
    let mut random = [0; 8];
    fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
    let path = server
        .path
        .with_file_name(format!("acp-{:016x}.sock", u64::from_ne_bytes(random)));
    let listener = bind(&path)?;
    let _guard = server.runtime.enter();
    let listener = UnixListener::from_std(listener).inspect_err(|_| {
        let _ = fs::remove_file(&path);
    })?;
    let task = server
        .runtime
        .spawn(serve(listener, server.clone(), Some(agent.id.clone())));
    Ok(PrivateListener {
        path,
        task,
        session: server.session.clone(),
        id: agent.id,
    })
}

async fn serve(listener: UnixListener, server: Arc<Server>, acp_id: Option<String>) {
    // Dropping the accept loop aborts all its handshakes and running MCP services.
    let mut connections = JoinSet::new();
    let mut next = 0u64;
    loop {
        let accepted = tokio::select! {
            accepted = listener.accept() => accepted,
            _ = connections.join_next(), if !connections.is_empty() => continue,
        };
        let (socket, _) = match accepted {
            Ok(pair) => pair,
            Err(error) => {
                eprintln!("Kyanbasu agent accept: {error}");
                tokio::time::sleep(Duration::from_millis(250)).await;
                continue;
            }
        };
        if let Err(error) = check_peer(&socket) {
            eprintln!("Kyanbasu agent rejected connection: {error}");
            continue;
        }
        let (id, kind) = match &acp_id {
            Some(id) => (id.clone(), AgentKind::Acp),
            None => {
                next += 1;
                (format!("mcp-{next}"), AgentKind::External)
            }
        };
        let agent = tools::Agent::new(server.session.clone(), server.exporter.clone(), id, kind);
        connections.spawn(async move {
            // Room for a 32 MiB image encoded as base64 plus the JSON envelope.
            let (read, write) = socket.into_split();
            let transport = rmcp::transport::async_rw::AsyncRwTransport::new(read, write)
                .with_max_line_length(44 * 1024 * 1024);
            if let Ok(Ok(service)) = timeout(Duration::from_secs(30), agent.serve(transport)).await
            {
                let _ = service.waiting().await;
            }
        });
    }
}

#[test]
fn bind_preserves_live_listener_and_non_socket_files() {
    let root = tempfile::tempdir_in("/tmp").unwrap();
    let path = root.path().join("private/agent.sock");
    let original = bind(&path).unwrap();
    assert_eq!(bind(&path).unwrap_err().kind(), io::ErrorKind::AddrInUse);
    assert!(Stream::connect(&path).is_ok());
    drop(original);
    fs::remove_file(&path).unwrap();
    fs::write(&path, b"keep").unwrap();
    assert_eq!(
        bind(&path).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(&path).unwrap(), b"keep");
}
