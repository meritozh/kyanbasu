//! Same-binary MCP transport for the process-wide editor session.
mod client;
mod tools;

pub use client::{bridge, run_from_env};
use kyanbasu_core::Session;
use kyanbasu_render::Offscreen;
use rmcp::ServiceExt;
use std::{
    env, fs, io,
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
    runtime::Builder,
    sync::Mutex,
    time::timeout,
};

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

/// Start once even if the native module is registered again during hot reload.
pub fn start(session: Arc<Session>) -> Result<(), String> {
    static STARTED: OnceLock<Result<(), String>> = OnceLock::new();
    STARTED
        .get_or_init(|| start_thread(session).map_err(|e| e.to_string()))
        .clone()
}

fn start_thread(session: Arc<Session>) -> io::Result<()> {
    let listener = bind(&socket_path()?)?;
    let rt = Builder::new_current_thread().enable_all().build()?;
    thread::Builder::new()
        .name("kyanbasu-agent".into())
        .spawn(move || {
            if let Err(error) = rt.block_on(serve(listener, session)) {
                eprintln!("Kyanbasu agent stopped: {error}");
            }
        })?;
    Ok(())
}

async fn serve(listener: Listener, session: Arc<Session>) -> io::Result<()> {
    let listener = UnixListener::from_std(listener)?;
    let exporter = Arc::new(Mutex::new(Offscreen::new(session.fonts())));
    let mut next = 0u64;
    loop {
        let (socket, _) = match listener.accept().await {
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
        next += 1;
        let agent = tools::Agent::new(session.clone(), exporter.clone(), format!("mcp-{next}"));
        tokio::spawn(async move {
            if let Ok(Ok(service)) = timeout(Duration::from_secs(30), agent.serve(socket)).await {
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
