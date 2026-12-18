use crate::{check_peer, socket_path};
use rmcp::{ServiceExt, model::CallToolRequestParams, transport::async_rw::AsyncRwTransport};
use serde_json::json;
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
    let result = client.call_tool(request).await?;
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
