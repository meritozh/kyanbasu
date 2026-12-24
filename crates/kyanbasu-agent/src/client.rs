use crate::{check_peer, socket_path};
use rmcp::{
    Peer, RoleClient, ServiceError, ServiceExt,
    model::{CallToolRequestParams, CallToolResult},
    transport::async_rw::AsyncRwTransport,
};
use serde_json::{Value, json};
use std::{
    env, io,
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, AsyncWriteExt},
    net::UnixStream,
    runtime::Builder,
    time::{sleep, timeout},
};

async fn connect(path: &Path) -> io::Result<UnixStream> {
    let mut launched = false;
    loop {
        match UnixStream::connect(path).await {
            Ok(socket) => {
                check_peer(&socket)?;
                return Ok(socket);
            }
            Err(e) if env::var_os("KYANBASU_NO_LAUNCH").as_deref() == Some("1".as_ref()) => {
                return Err(e);
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                ) => {}
            Err(e) => return Err(e),
        }
        if !launched {
            let status = Command::new("/usr/bin/open")
                .args(["-b", "dev.kyanbasu.app"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .status()?;
            if !status.success() {
                return Err(io::Error::other(format!(
                    "open -b dev.kyanbasu.app failed ({status})"
                )));
            }
            launched = true;
        }
        sleep(Duration::from_millis(100)).await;
    }
}

/// Forward protocol bytes unchanged. Socket EOF must also release an idle stdin reader.
pub async fn bridge(
    mut input: impl AsyncRead + Unpin,
    mut output: impl AsyncWrite + Unpin,
    mut socket: UnixStream,
) -> io::Result<()> {
    let (mut read, mut write) = socket.split();
    let upstream = async {
        tokio::io::copy(&mut input, &mut write).await?;
        write.shutdown().await
    };
    let downstream = tokio::io::copy(&mut read, &mut output);
    tokio::pin!(downstream);
    tokio::select! {
        sent = upstream => { sent?; downstream.await?; }
        received = &mut downstream => { received?; }
    }
    Ok(())
}

type Error = Box<dyn std::error::Error>;

// One-shot CLI clients cannot carry control over from a separate invocation.
async fn cli_call(
    client: &Peer<RoleClient>,
    request: CallToolRequestParams,
) -> Result<CallToolResult, ServiceError> {
    let result = client.call_tool(request.clone()).await?;
    if result.is_error == Some(true)
        && let Some(text) = result.content.first().and_then(|block| block.as_text())
        && let Ok(envelope) = serde_json::from_str::<Value>(&text.text)
        && envelope["error"]["kind"] == "not_in_control"
    {
        let begin = client
            .call_tool(CallToolRequestParams::new("begin_work"))
            .await?;
        if begin.is_error == Some(true) {
            return Ok(begin);
        }
        return client.call_tool(request).await;
    }
    Ok(result)
}

async fn run(mode: &str, args: &[String]) -> Result<i32, Error> {
    let request = match (mode, args) {
        ("--mcp", []) => None,
        ("--cli", [cmd, tool, params]) if cmd == "call" => Some(
            CallToolRequestParams::new(tool.clone()).with_arguments(serde_json::from_str(params)?),
        ),
        ("--cli", [cmd, path]) if cmd == "snapshot" => {
            let path = std::path::absolute(path)?;
            Some(
                CallToolRequestParams::new("export_png").with_arguments(serde_json::from_value(
                    json!({
                        "region":{"type":"viewport"}, "scale":1, "path":path
                    }),
                )?),
            )
        }
        _ => {
            return Err(
                "usage: Kyanbasu --mcp | --cli call <tool> '<json>' | --cli snapshot <out.png>"
                    .into(),
            );
        }
    };
    let path = socket_path()?;
    let socket = timeout(Duration::from_secs(15), connect(&path))
        .await
        .map_err(|_| format!("timed out waiting for Kyanbasu at {}", path.display()))??;
    let Some(request) = request else {
        let (stdin, stdout) = rmcp::transport::stdio();
        bridge(stdin, stdout, socket).await?;
        return Ok(0);
    };
    let (read, write) = socket.into_split();
    // Even an incompressible 4096² RGBA export fits after base64 encoding.
    let transport = AsyncRwTransport::new(read, write).with_max_line_length(96 * 1024 * 1024);
    let client = ().serve(transport).await?;
    let result = cli_call(&client, request).await?;
    if result.is_error == Some(true) {
        let text = result
            .content
            .first()
            .and_then(|block| block.as_text())
            .ok_or("missing tool error text")?;
        eprintln!("{}", text.text);
        return Ok(1);
    }
    if args[0] == "snapshot" {
        println!("{}", serde_json::to_string(&result.structured_content)?);
    } else {
        println!("{}", serde_json::to_string(&result)?);
    }
    Ok(0)
}

/// Called before registering any native components or allocating a Session.
pub fn run_from_env() -> Option<i32> {
    let mut args = env::args().skip(1);
    let mode = args.next()?;
    if !matches!(mode.as_str(), "--mcp" | "--cli") {
        return None;
    }
    let result = Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(Error::from)
        .and_then(|rt| {
            let result = rt.block_on(run(&mode, &args.collect::<Vec<_>>()));
            rt.shutdown_background();
            result
        });
    match result {
        Ok(code) => Some(code),
        Err(err) => {
            eprintln!("Kyanbasu {mode}: {err}");
            Some(1)
        }
    }
}

#[tokio::test]
async fn cli_acquires_only_for_writes_and_never_retries_stop() {
    use kyanbasu_core::{Controller, Session, Tool};
    use kyanbasu_render::Offscreen;
    use std::sync::Arc;
    use tokio::sync::Mutex;

    let session = Arc::new(Session::new());
    let agent = crate::tools::Agent::new(
        session.clone(),
        Arc::new(Mutex::new(Offscreen::new(session.fonts()))),
        "mcp-cli".into(),
        kyanbasu_core::AgentKind::External,
    );
    let (a, b) = tokio::io::duplex(8192);
    let (server, client) = tokio::join!(agent.serve(a), ().serve(b));
    let _server = server.unwrap();
    let client = client.unwrap();
    let read = cli_call(&client, CallToolRequestParams::new("get_editor_state"))
        .await
        .unwrap();
    assert_eq!(read.structured_content.unwrap()["control"]["type"], "user");
    let pages = cli_call(&client, CallToolRequestParams::new("list_pages"))
        .await
        .unwrap();
    assert_eq!(pages.structured_content.unwrap()["active_page"], "p1");
    assert_eq!(session.editor_state().control, Controller::User);
    let image = CallToolRequestParams::new("import_image").with_arguments(
        serde_json::from_value(json!({"path":concat!(env!("CARGO_MANIFEST_DIR"), "/../kyanbasu-core/tests/fixtures/red.jpg")})).unwrap(),
    );
    let imported = cli_call(&client, image).await.unwrap();
    assert_eq!(imported.structured_content.unwrap()["width"], 2);
    let request = CallToolRequestParams::new("dispatch").with_arguments(
        serde_json::from_value(json!({"commands":[{"type":"create_page","id":"cli"},{"type":"set_active_page","id":"cli"},{"type":"set_tool","tool":"rectangle"}]}))
            .unwrap(),
    );
    let write = cli_call(&client, request.clone()).await.unwrap();
    assert_ne!(write.is_error, Some(true));
    assert_eq!(session.editor_state().tool, Tool::Rectangle);
    assert_eq!(session.editor_state().active_page, "cli");
    assert_eq!(session.revoke().unwrap().id, "mcp-cli");
    let stopped = cli_call(&client, request).await.unwrap();
    assert_eq!(stopped.is_error, Some(true));
    assert!(
        stopped.content[0]
            .as_text()
            .unwrap()
            .text
            .contains("stopped_by_user")
    );
    assert_eq!(session.editor_state().control, Controller::User);
}
