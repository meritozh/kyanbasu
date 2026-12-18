use base64::prelude::*;
use kyanbasu_core::{Command, Origin, Session};
use rmcp::{
    Peer, RoleClient, ServiceExt,
    model::{CallToolRequestParams, CallToolResult},
};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::Cursor,
    os::unix::{fs::MetadataExt, net::UnixListener},
    path::{Path, PathBuf},
    process,
    sync::Arc,
    time::Duration,
};
use tokio::{io::duplex, net::UnixStream, time::timeout};

#[test]
fn agent_e2e() {
    // Run the server and client together with a private process environment.
    // Changing the environment of a multithreaded Rust test harness is unsafe.
    if env::var_os("KYANBASU_E2E_CHILD").is_none() {
        let dir = tempfile::tempdir_in("/tmp").unwrap();
        let path = dir.path().join("agent.sock");
        drop(UnixListener::bind(&path).unwrap()); // stale listener
        let status = process::Command::new(env::current_exe().unwrap())
            .args(["--exact", "agent_e2e", "--nocapture"])
            .env("KYANBASU_E2E_CHILD", "1")
            .env("KYANBASU_AGENT_SOCKET", path)
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let path = PathBuf::from(env::var_os("KYANBASU_AGENT_SOCKET").unwrap());
    let session = Arc::new(Session::new());
    kyanbasu_agent::start(session.clone()).unwrap();
    kyanbasu_agent::start(session.clone()).unwrap();
    assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o600);
    assert_eq!(
        path.parent().unwrap().metadata().unwrap().mode() & 0o777,
        0o700
    );
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            timeout(Duration::from_secs(30), exercise(&path, &session))
                .await
                .unwrap();
        });
}

async fn call(client: &Peer<RoleClient>, tool: &'static str, args: Value) -> CallToolResult {
    client
        .call_tool(
            CallToolRequestParams::new(tool).with_arguments(serde_json::from_value(args).unwrap()),
        )
        .await
        .unwrap()
}

async fn ok(client: &Peer<RoleClient>, tool: &'static str, args: Value) -> Value {
    let result = call(client, tool, args).await;
    assert_ne!(result.is_error, Some(true), "{tool}: {result:?}");
    result.structured_content.unwrap()
}

fn card() -> Value {
    json!({"expected_rev":0, "label":"Create card", "commands":[
        {"type":"create_node","id":"card","node":{"kind":"frame","x":12,"y":16,"width":220,"height":140,"fills":[]}},
        {"type":"create_node","id":"panel","parent":"card","node":{
            "kind":"rectangle","x":10,"y":10,"width":200,"height":120,"corner_radius":[12,12,12,12],
            "fills":[{"type":"linear_gradient","from":[0,0],"to":[1,0],"stops":[
                {"offset":0,"color":"#ff0000ff"},{"offset":1,"color":"#0000ffff"}]}],
            "shadow":{"color":"#00000099","x":0,"y":4,"blur":4,"spread":0}
        }},
        {"type":"create_node","id":"dot","parent":"card","node":{
            "kind":"ellipse","x":30,"y":30,"width":30,"height":30,"fills":[{"type":"solid","color":"#00ff00ff"}]
        }},
        {"type":"create_node","id":"title","parent":"card","node":{
            "kind":"text","x":30,"y":80,"width":160,"height":30,"content":"こんにちは","font_size":18,
            "fills":[{"type":"solid","color":"#ffffffff"}]
        }}
    ]})
}

async fn exercise(path: &Path, session: &Session) {
    let client = ().serve(UnixStream::connect(path).await.unwrap()).await.unwrap();
    let tools = client.list_all_tools().await.unwrap();
    assert_eq!(tools.len(), 13);
    assert!(tools.iter().all(|t| t.output_schema.is_some()));
    let dispatch = tools.iter().find(|t| t.name == "dispatch").unwrap();
    assert!(
        serde_json::to_string(&dispatch.input_schema)
            .unwrap()
            .contains("create_node")
    );

    let edit = ok(&client, "dispatch", card()).await;
    assert_eq!(
        edit["created_ids"],
        json!(["card", "panel", "dot", "title"])
    );
    let nodes = ok(
        &client,
        "query_nodes",
        json!({"parent":"card","text_contains":"にち"}),
    )
    .await;
    assert_eq!(nodes["nodes"][0]["bounds"]["x"], 42.);
    assert!(nodes["nodes"][0]["text_metrics"]["width"].as_f64().unwrap() > 0.);
    let dot = ok(&client, "get_node", json!({"id":"dot"})).await;
    assert_eq!(
        dot["bounds"],
        json!({"x":42.,"y":46.,"width":30.,"height":30.})
    );
    assert_eq!(
        ok(&client, "hit_test", json!({"space":"view","x":57,"y":61})).await["hit"]["id"],
        "dot"
    );

    let before = ok(&client, "get_document", json!({})).await;
    let failed = call(
        &client,
        "dispatch",
        json!({"commands":[
            {"type":"update_node","id":"dot","patch":{"x":123}},
            {"type":"delete_nodes","ids":["missing"]}
        ]}),
    )
    .await;
    assert_eq!(failed.is_error, Some(true));
    assert_eq!(failed.structured_content.unwrap()["index"], 1);
    assert_eq!(ok(&client, "get_document", json!({})).await, before);
    let stale = call(&client, "dispatch", card()).await;
    assert_eq!(stale.structured_content.unwrap()["kind"], "stale_revision");

    session
        .dispatch(
            Origin::Ui,
            vec![Command::BeginGesture {
                label: "Inspector".into(),
            }],
            None,
        )
        .unwrap();
    let busy = call(
        &client,
        "dispatch",
        json!({"commands":[{"type":"delete_nodes","ids":["dot"]}]}),
    )
    .await;
    assert_eq!(busy.is_error, Some(true));
    assert_eq!(
        busy.structured_content.unwrap()["kind"]["busy"]["gesture_label"],
        "Inspector"
    );
    session
        .dispatch(Origin::Ui, vec![Command::CancelGesture], None)
        .unwrap();
    ok(&client, "undo", json!({})).await;
    assert_eq!(
        ok(&client, "get_document", json!({})).await["children"],
        json!([])
    );
    ok(&client, "redo", json!({})).await;
    let moved = ok(
        &client,
        "simulate_input",
        json!({"events":[
            {"type":"pointer_down","x":57,"y":61,"clicks":1},
            {"type":"pointer_move","x":97,"y":71},
            {"type":"pointer_up","x":97,"y":71}
        ]}),
    )
    .await;
    assert_eq!(
        ok(&client, "get_node", json!({"id":"dot"})).await["bounds"]["x"],
        82.
    );
    let changes = ok(&client, "get_changes", json!({"since_seq":0})).await;
    let entries = changes["changes"].as_array().unwrap();
    assert_eq!(entries[0]["origin"]["type"], "agent");
    assert_eq!(entries[0]["label"], "Create card");
    assert_eq!(entries[1]["origin"]["type"], "ui");
    assert_eq!(entries.last().unwrap()["seq"], moved["seq"]);
    for (i, entry) in entries.iter().enumerate() {
        assert_eq!(entry["seq"], i + 1);
    }
    let png = path.with_extension("png");
    let export = call(
        &client,
        "export_png",
        json!({"region":{"type":"node","id":"card"},"scale":1,"path":png}),
    )
    .await;
    assert_eq!(
        export.structured_content,
        Some(json!({"width":220,"height":140,"rev":moved["rev"]}))
    );
    let image = export.content.iter().find_map(|c| c.as_image()).unwrap();
    assert_eq!(image.mime_type, "image/png");
    let bytes = BASE64_STANDARD.decode(&image.data).unwrap();
    assert_eq!(fs::read(&png).unwrap(), bytes);
    probe(bytes);

    // Cold launch can accept an MCP request before the first native layout.
    assert_eq!(session.snapshot().viewport.width, 0.);
    let viewport = ok(
        &client,
        "export_png",
        json!({"region":{"type":"viewport"},"scale":1}),
    );
    tokio::pin!(viewport);
    assert!(
        timeout(Duration::from_millis(50), &mut viewport)
            .await
            .is_err()
    );
    session
        .dispatch(
            Origin::Input,
            vec![Command::SetViewportSize {
                width: 320.,
                height: 240.,
            }],
            None,
        )
        .unwrap();
    assert_eq!(
        viewport.await,
        json!({"width":320,"height":240,"rev":moved["rev"]})
    );

    let file = path.with_extension("kyan");
    ok(&client, "save", json!({"path":file})).await;
    ok(&client, "undo", json!({})).await;
    ok(&client, "open", json!({"path":file})).await;
    let state = ok(&client, "get_editor_state", json!({})).await;
    assert_eq!(state["meta"]["path"], json!(file));
    assert_eq!(state["history"]["can_undo"], false);

    let (stdin, input) = duplex(256);
    let (output, stdout) = duplex(256);
    let socket = UnixStream::connect(path).await.unwrap();
    let pipe = tokio::spawn(kyanbasu_agent::bridge(input, output, socket));
    let mut other = ().serve((stdout, stdin)).await.unwrap();
    assert_eq!(
        ok(&other, "get_node", json!({"id":"dot"})).await["bounds"]["x"],
        82.
    );
    ok(
        &other,
        "dispatch",
        json!({"commands":[{"type":"begin_gesture","label":"Remote"}]}),
    )
    .await;
    let busy = call(&client, "undo", json!({})).await;
    assert_eq!(
        busy.structured_content.unwrap()["kind"]["busy"]["gesture_label"],
        "Remote"
    );
    other.close().await.unwrap();
    drop(other);
    pipe.await.unwrap().unwrap();
    while session.editor_state().gesture.is_some() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn probe(bytes: Vec<u8>) {
    let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
    let mut rgba = vec![0; reader.output_buffer_size().unwrap()];
    let frame = reader.next_frame(&mut rgba).unwrap();
    assert_eq!((frame.width, frame.height), (220, 140));
    let pixel = |x: usize, y: usize| &rgba[(y * 220 + x) * 4..][..4];
    assert_eq!(pixel(85, 55), [0, 255, 0, 255]);
    assert!(pixel(20, 50)[0] > 225);
    assert!(pixel(200, 50)[2] > 225);
    assert!(pixel(0, 0)[3] < 5);
    assert!(
        (80..110).any(|y| (30..190).any(|x| pixel(x, y)[1] > 150)),
        "no Japanese text ink"
    );
}
