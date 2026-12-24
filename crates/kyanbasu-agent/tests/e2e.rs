use base64::prelude::*;
use kyanbasu_core::{AgentKind, AgentRef, Command, Controller, Origin, Session};
use rmcp::{
    Peer, RoleClient, ServiceExt,
    model::{CallToolRequestParams, CallToolResult},
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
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
            timeout(Duration::from_secs(30), Box::pin(exercise(&path, &session)))
                .await
                .unwrap();
        });
}

struct Client<'a> {
    peer: &'a Peer<RoleClient>,
    schemas: &'a HashMap<String, jsonschema::Validator>,
}

async fn call(client: &Client<'_>, tool: &'static str, args: Value) -> CallToolResult {
    let result = client
        .peer
        .call_tool(
            CallToolRequestParams::new(tool).with_arguments(serde_json::from_value(args).unwrap()),
        )
        .await
        .unwrap();
    if result.is_error == Some(true) {
        assert!(result.structured_content.is_none(), "{tool}: {result:?}");
    } else {
        let value = result
            .structured_content
            .as_ref()
            .expect("missing success payload");
        client.schemas[tool]
            .validate(value)
            .unwrap_or_else(|err| panic!("{tool}: {err}"));
    }
    result
}

async fn ok(client: &Client<'_>, tool: &'static str, args: Value) -> Value {
    let result = call(client, tool, args).await;
    assert_ne!(result.is_error, Some(true), "{tool}: {result:?}");
    result.structured_content.unwrap()
}

async fn error(client: &Client<'_>, tool: &'static str, args: Value) -> Value {
    let result = call(client, tool, args).await;
    assert_eq!(result.is_error, Some(true), "{tool}: {result:?}");
    assert_eq!(result.content.len(), 1);
    let text = &result.content[0].as_text().unwrap().text;
    let envelope: Value = serde_json::from_str(text).unwrap();
    let error = &envelope["error"];
    assert!(error["message"].as_str().is_some_and(|s| !s.is_empty()));
    assert!(!error["kind"].is_null());
    error.clone()
}

fn card() -> Value {
    json!({"expected_rev":0, "label":"Create card", "commands":[
        {"type":"create_node","id":"card","node":{"kind":"frame","x":12,"y":16,"width":220,"height":140,"fills":[]}},
        {"type":"create_node","id":"panel","parent":"card","node":{
            "kind":"rectangle","x":10,"y":10,"width":200,"height":120,"corner_radius":[12,12,12,12],
            "fills":[{"type":"linear_gradient","from":[0,0],"to":[1,0],"stops":[
                {"offset":0,"color":"#ff0000ff"},{"offset":1,"color":"#0000ffff"}]}],
            "effects":[{"kind":"drop_shadow","id":"s","visible":true,"shadow":{"color":"#00000099","x":0,"y":4,"blur":4,"spread":0}}]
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

async fn component_set(client: &Client<'_>, other: &Client<'_>) {
    ok(client, "dispatch", json!({"commands":[
        {"type":"create_node","id":"off","node":{"kind":"frame","name":"State=Off"}},
        {"type":"create_node","id":"on","node":{"kind":"frame","name":"State=On"}},
        {"type":"create_component","ids":["off"]},
        {"type":"create_component","ids":["on"]},
        {"type":"create_component_set","id":"toggle","ids":["off","on"]},
        {"type":"define_component_property","component":"toggle","id":"show","prop":{"type":"boolean","name":"Show","default":true}},
        {"type":"create_instance","id":"control","component":"off","x":0,"y":0},
        {"type":"set_instance_variant","id":"control","values":{"State":"On"}}
    ]})).await;
    let invalid = error(other, "get_component_set", json!({"id":"off"})).await;
    assert_eq!(invalid["kind"]["validation"]["path"], "component_set");
    let set = ok(other, "get_component_set", json!({"id":"toggle"})).await;
    assert_eq!(set["default_variant"], "off");
    assert_eq!(set["properties"]["show"]["default"], true);
    assert_eq!(ok(other, "get_node", json!({"id":"control"})).await["component"], "on");
}

async fn exercise(path: &Path, session: &Session) {
    let service = ().serve(UnixStream::connect(path).await.unwrap()).await.unwrap();
    let tools = service.list_all_tools().await.unwrap();
    assert_eq!(tools.len(), 25);
    let import = tools.iter().find(|t| t.name == "import_image").unwrap();
    for key in ["data", "path", "name", "parent", "page", "x", "y"] {
        assert!(import.input_schema["properties"][key].is_object());
    }
    let schemas = tools
        .iter()
        .map(|tool| {
            let schema = Value::Object(tool.output_schema.as_deref().unwrap().clone());
            (
                tool.name.to_string(),
                jsonschema::validator_for(&schema).unwrap(),
            )
        })
        .collect();
    let client = Client {
        peer: &service,
        schemas: &schemas,
    };
    assert_eq!(
        error(&client, "import_image", json!({"path":"missing"})).await["kind"],
        "not_in_control"
    );
    for tool in ["import_svg", "export_svg"] {
        assert_eq!(error(&client, tool, json!({"path":"missing.svg"})).await["kind"], "not_in_control");
    }
    ok(&client, "export_svg", json!({})).await;
    let dispatch = tools.iter().find(|t| t.name == "dispatch").unwrap();
    let schema = serde_json::to_string(&dispatch.input_schema).unwrap();
    for command in [
        "create_variable_collection", "update_variable_collection", "delete_variable_collection",
        "upsert_variable", "delete_variable", "set_mode_override", "bind_variable", "unbind_variable",
        "set_export_presets", "set_layout_grids", "set_page_guides", "set_view_options",
        "bring_to_front", "bring_forward", "send_backward", "send_to_back",
        "create_component", "create_instance", "detach_instance", "reset_overrides",
        "create_node", "rotate_nodes", "flip_nodes", "set_constraints", "ignore_constraints", "group_nodes", "ungroup_nodes", "align_nodes",
        "distribute_nodes", "edit_path", "boolean_nodes", "flatten_nodes",
        "edit_text", "format_text", "begin_text_edit", "set_composition", "end_text_edit",
    ] {
        assert!(schema.contains(&format!("\"{command}\"")), "{command}");
    }
    assert!(!schema.contains("set_control"));
    assert_eq!(
        error(&client, "dispatch", card()).await["kind"],
        "not_in_control"
    );
    let name = rmcp::ClientHandler::get_info(&()).client_info.name;
    let owner = ok(&client, "begin_work", json!({})).await;
    assert_eq!(
        owner,
        json!({"type":"agent","id":"mcp-1","name":name,"kind":"external"})
    );
    assert_eq!(ok(&client, "begin_work", json!({})).await, owner);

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
    assert_eq!(dot["world_rotation"], 0.);
    assert_eq!(dot["world_transform"], json!([1., 0., 0., 1., 42., 46.]));
    assert_eq!(dot["corners"], json!([
        {"x":42.,"y":46.}, {"x":72.,"y":46.},
        {"x":72.,"y":76.}, {"x":42.,"y":76.}
    ]));
    assert_eq!(
        ok(&client, "hit_test", json!({"space":"view","x":57,"y":61})).await["hit"]["id"],
        "dot"
    );

    let before = ok(&client, "get_document", json!({})).await;
    let failed = error(
        &client,
        "dispatch",
        json!({"commands":[
            {"type":"update_node","id":"dot","patch":{"x":123}},
            {"type":"delete_nodes","ids":["missing"]}
        ]}),
    )
    .await;
    assert_eq!(failed["index"], 1);
    assert_eq!(failed["kind"], "not_found");
    assert_eq!(ok(&client, "get_document", json!({})).await, before);
    let stale = error(&client, "dispatch", card()).await;
    assert_eq!(stale["kind"], "stale_revision");

    assert_eq!(
        ok(&client, "end_work", json!({})).await,
        json!({"type":"user"})
    );
    session
        .dispatch(
            Origin::Ui,
            vec![Command::BeginGesture {
                label: "Inspector".into(),
            }],
            None,
        )
        .unwrap();
    let busy = error(&client, "begin_work", json!({})).await;
    assert_eq!(busy["kind"]["busy"]["gesture_label"], "Inspector");
    let blocked = error(
        &client,
        "simulate_input",
        json!({"events":[
            {"type":"pointer_down","x":57,"y":61,"clicks":1}
        ]}),
    )
    .await;
    assert_eq!(blocked["kind"], "not_in_control");
    session
        .dispatch(Origin::Ui, vec![Command::CancelGesture], None)
        .unwrap();
    assert_eq!(ok(&client, "begin_work", json!({})).await, owner);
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
    assert_eq!(entries[0]["label"], format!("{name} took control"));
    assert_eq!(entries[1]["label"], "Create card");
    assert_eq!(entries[2]["label"], "Control returned");
    assert_eq!(entries[3]["origin"]["type"], "ui");
    assert_eq!(entries[5]["label"], entries[0]["label"]);
    assert_eq!(entries.last().unwrap()["seq"], moved["seq"]);
    for (i, entry) in entries.iter().enumerate() {
        assert_eq!(entry["seq"], i + 1);
    }
    let missing = error(&client, "get_node", json!({"id":"missing"})).await;
    assert_eq!(missing["kind"], "not_found");
    for tool in ["hit_test", "get_changes"] {
        assert_eq!(
            error(&client, tool, json!({})).await["kind"],
            "invalid_arguments"
        );
    }
    let invalid = error(
        &client,
        "export_png",
        json!({"region":{"type":"node","id":"card"},"scale":0}),
    )
    .await;
    assert_eq!(invalid["kind"], "export");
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
    assert_eq!(
        error(&client, "save", json!({})).await["kind"]["validation"]["path"],
        "path"
    );
    assert_eq!(
        error(&client, "open", json!({"path":file})).await["kind"],
        "io"
    );
    ok(&client, "save", json!({"path":file})).await;
    ok(&client, "undo", json!({})).await;
    ok(&client, "open", json!({"path":file})).await;
    let state = ok(&client, "get_editor_state", json!({})).await;
    assert_eq!(state["meta"]["path"], json!(file));
    assert_eq!(state["control"], owner);
    assert_eq!(state["history"]["can_undo"], false);

    let invalid = error(
        &client,
        "dispatch",
        json!({"commands":[{"type":"create_node","node":{"kind":"group"}}]}),
    )
    .await;
    assert_eq!(invalid["kind"]["validation"]["path"], "children");
    ok(
        &client,
        "dispatch",
        json!({"commands":[
            {"type":"create_node","id":"board","node":{"kind":"frame","width":400,"height":300}},
            {"type":"create_node","id":"card-a","parent":"board","node":{"kind":"frame","x":50,"width":100,"height":60}},
            {"type":"create_node","id":"card-b","parent":"board","node":{"kind":"frame","x":200,"width":100,"height":60}},
            {"type":"flip_nodes","ids":["card-a"],"axis":"horizontal"},
            {"type":"set_constraints","ids":["card-b"],"horizontal":"center","vertical":"end"},
            {"type":"update_node","id":"board","patch":{"width":420},"ignore_constraints":true},
            {"type":"rotate_nodes","ids":["card-a"],"by":45},
            {"type":"group_nodes","ids":["card-a","card-b"],"id":"cards"},
            {"type":"align_nodes","ids":["cards"],"align":"middle","to":"parent"}
        ]}),
    )
    .await;
    assert_eq!(ok(&client, "get_node", json!({"id":"card-a"})).await["flip_x"], true);
    assert_eq!(ok(&client, "get_node", json!({"id":"card-b"})).await["constraints"]["vertical"], "end");
    let group = ok(&client, "get_node", json!({"id":"cards"})).await;
    assert_eq!(group["kind"], "group");
    assert_eq!(group["children"], json!(["card-a", "card-b"]));
    let groups = ok(&client, "query_nodes", json!({"kind":"group"})).await;
    assert_eq!(groups["nodes"], json!([group]));

    let stroke = json!({"paint":{"type":"solid","color":"#222233ff"},"width":2,"align":"center",
        "dash":[4,3],"dash_offset":1,"cap":"round","join":"bevel","miter_limit":5});
    ok(&client, "dispatch", json!({"commands":[
        {"type":"create_node","id":"tri","node":{"kind":"path","x":800,"path":"m0 0h40v40z","stroke":stroke,
            "effects":[{"kind":"drop_shadow","id":"s","visible":true,"shadow":{"color":"#000000ff","x":1,"y":2,"blur":3,"spread":0}}]}},
        {"type":"edit_path","id":"tri","ops":[{"op":"move","subpath":0,"index":1,"point":{"x":50,"y":0}}]},
        {"type":"create_node","id":"disc","node":{"kind":"ellipse","x":800}},
        {"type":"flatten_nodes","ids":["disc"]}
    ]})).await;
    let tri = ok(&client, "get_node", json!({"id":"tri"})).await;
    assert_eq!(tri["fill_rule"], "nonzero");
    assert_eq!(tri["width"], 50.);
    assert_eq!(tri["effects"][0]["shadow"]["blur"], 3.);
    assert!(tri["path"].as_str().unwrap().starts_with('M'));
    assert_eq!(tri["stroke"]["cap"], "round");
    assert_eq!(tri["stroke"]["join"], "bevel");
    assert_eq!(tri["stroke"]["dash"], json!([4.,3.]));
    assert_eq!(tri["stroke"]["dash_offset"], 1.);
    assert_eq!(tri["stroke"]["miter_limit"], 5.);
    let paths = ok(&client, "query_nodes", json!({"kind":"path"})).await;
    assert_eq!(paths["nodes"][0], tri);
    assert_eq!(paths["nodes"][1]["id"], "disc");
    ok(&client, "dispatch", json!({"commands":[
        {"type":"boolean_nodes","ids":["tri","disc"],"op":"union","id":"combined"}
    ]})).await;
    let paths = ok(&client, "query_nodes", json!({"kind":"path"})).await;
    assert_eq!(paths["nodes"].as_array().unwrap().len(), 1);
    assert_eq!(paths["nodes"][0]["id"], "combined");
    assert_eq!(paths["nodes"][0]["fill_rule"], "evenodd");

    ok(&client, "dispatch", json!({"commands":[
        {"type":"create_node","id":"ime","node":{"kind":"text","content":"🙂a","x":1100}},
        {"type":"edit_text","id":"ime","start":1,"end":2,"text":"日"}
    ]})).await;
    ok(&client, "dispatch", json!({"commands":[
        {"type":"begin_text_edit","id":"ime"},
        {"type":"set_composition","composition":{"text":"ほん","cursor":2}}
    ]})).await;
    assert_eq!(ok(&client,"get_node",json!({"id":"ime"})).await["content"], "🙂日");
    ok(&client, "dispatch", json!({"commands":[
        {"type":"edit_text","id":"ime","start":2,"end":2,"text":"本"},
        {"type":"end_text_edit","commit":true}
    ]})).await;
    assert_eq!(ok(&client,"get_node",json!({"id":"ime"})).await["content"], "🙂日本");

    ok(&client, "dispatch", json!({"commands":[
        {"type":"format_text","id":"ime","start":1,"end":2,"style":{"italic":true,"color":"#abcdef80"}}
    ]})).await;
    assert_eq!(error(&client, "get_text_runs", json!({"id":"missing"})).await["kind"], "not_found");
    assert_eq!(error(&client, "get_text_runs", json!({"id":"dot"})).await["kind"]["validation"]["path"], "id");

    // Both cards started at y=0. The aligned group centres them at y=150.
    let rotated = ok(&client, "get_node", json!({"id":"card-a"})).await;
    let unit = std::f64::consts::FRAC_1_SQRT_2;
    // Horizontal reflection swaps left/right corners before the 45° rotation.
    for (i, (x, y)) in [(80., 20.), (-20., -80.), (-80., -20.), (20., 80.)]
        .into_iter()
        .enumerate()
    {
        let corner = &rotated["corners"][i];
        assert!((corner["x"].as_f64().unwrap() - (100. + x * unit)).abs() < 1e-6);
        assert!((corner["y"].as_f64().unwrap() - (150. + y * unit)).abs() < 1e-6);
    }
    let export = ok(
        &client,
        "export_png",
        json!({"region":{"type":"node","id":"card-a"},"scale":1}),
    )
    .await;
    for axis in ["width", "height"] {
        let extent = rotated["bounds"][axis].as_f64().unwrap();
        assert!((extent - 160. * unit).abs() < 1e-6);
        assert_eq!(export[axis], extent.ceil() as u64);
    }
    // Lower the entire drag in one MCP dispatch. Fitting the group belongs to that same undo.
    let before_drag = session.snapshot();
    ok(
        &client,
        "simulate_input",
        json!({"events":[
            {"type":"pointer_down","x":250,"y":150,"clicks":1,"modifiers":{"meta":true}},
            {"type":"pointer_move","x":280,"y":150},
            {"type":"pointer_up","x":280,"y":150}
        ]}),
    )
    .await;
    assert_eq!(session.node("card-b").unwrap().bounds.x, 230.);
    assert!((session.node("cards").unwrap().bounds.width
        - before_drag.node("cards").unwrap().bounds.width - 30.).abs() < 1e-6);
    ok(&client, "undo", json!({})).await;
    for id in ["cards", "card-a", "card-b"] {
        assert!(std::sync::Arc::ptr_eq(
            &before_drag.document.nodes[id],
            &session.snapshot().document.nodes[id],
        ));
    }
    ok(&client, "undo", json!({})).await;

    let unformatted = ok(&client, "get_text_runs", json!({"id":"ime"})).await;
    assert_eq!(unformatted["runs"].as_array().unwrap().len(), 1);
    ok(&client, "redo", json!({})).await;

    let photo = ok(
        &client,
        "import_image",
        json!({
            "data":image.data,"parent":"card","name":"Photo","x":7,"y":9
        }),
    )
    .await;
    assert_eq!(
        (photo["width"].as_u64(), photo["height"].as_u64()),
        (Some(220), Some(140))
    );
    assert!(photo["image"].as_str().unwrap().starts_with("sha256:"));
    let id = &photo["node_id"];
    let node = ok(&client, "get_node", json!({"id":id})).await;
    assert_eq!(node["name"], "Photo");
    assert_eq!(node["parent"], "card");
    assert_eq!(node["x"], 7.);
    assert_eq!(node["y"], 9.);
    assert_eq!(
        node["fills"],
        json!([{"type":"image","image":photo["image"],"scale_mode":"fill","opacity":1.0}])
    );
    ok(&client, "undo", json!({})).await;
    assert_eq!(
        error(&client, "get_node", json!({"id":id})).await["kind"],
        "not_found"
    );
    ok(&client, "redo", json!({})).await;
    let copy = ok(&client, "import_image", json!({"path":png})).await;
    assert_eq!(copy["image"], photo["image"]);
    ok(&client, "dispatch", json!({"commands":[
        {"type":"set_effects","id":id,"effects":[
            {"id":"l","kind":"layer_blur","visible":true,"blur":{"radius":4}},
            {"id":"b","kind":"background_blur","visible":true,"blur":{"radius":2}},
            {"id":"inset","kind":"inner_shadow","shadow":{"color":"#33112288","x":2,"y":3,"blur":8,"spread":1}}
        ]},
        {"type":"update_node","id":id,"patch":{"blend_mode":"soft_light"}},
        {"type":"update_node","id":"title","patch":{"effects":[{"kind":"drop_shadow","id":"s","visible":true,"shadow":{"color":"#000000ff","x":1,"y":2,"blur":3,"spread":0}}]}}
    ]})).await;
    let query = ok(&client, "query_nodes", json!({"ids":[id]})).await;
    let row = &query["nodes"][0];
    assert_eq!(row["blend_mode"], "soft_light");
    assert_eq!(row["effects"][2]["id"], "inset");
    assert_eq!(row["effects"][2]["kind"], "inner_shadow");
    assert_eq!(row["effects"][0]["blur"]["radius"], 4.);
    assert_eq!(row["effects"][1]["blur"]["radius"], 2.);
    assert_eq!(row["fills"], node["fills"]);
    assert_eq!(
        ok(&client, "get_node", json!({"id":"title"})).await["effects"][0]["shadow"]["blur"],
        3.
    );
    let bad = error(&client, "import_image", json!({"data":"R0lGODlh"})).await;
    assert_eq!(bad["kind"]["validation"]["path"], "image.format");

    ok(&client, "dispatch", json!({"commands":[
        {"type":"create_node","id":"tile","node":{"kind":"rectangle"}},
        {"type":"create_component","id":"master","ids":["tile"],"description":"Tile"},
        {"type":"create_instance","component":"master","id":"copy","x":10,"y":30}
    ]})).await;
    for command in ["bring_to_front", "send_backward", "send_to_back", "bring_forward"] {
        ok(&client, "dispatch", json!({"commands":[{"type":command,"ids":["copy"]}]})).await;
    }
    let copied = ok(&client, "copy_nodes", json!({"ids":["tile"]})).await;
    assert!(copied["fragment"].as_str().unwrap().starts_with("KYAN/1 "));
    let pasted = ok(&client, "dispatch", json!({"commands":[
        {"type":"paste_nodes","fragment":copied["fragment"],"at":{"x":40,"y":42}}
    ]})).await;
    let pasted_id = &pasted["created_ids"][0];
    assert_eq!(ok(&client,"get_node",json!({"id":pasted_id})).await["x"],40.);
    ok(&client,"dispatch",json!({"commands":[{"type":"delete_nodes","ids":[pasted_id]}]})).await;
    let copies = ok(&client, "query_nodes", json!({"kind":"instance"})).await;
    let copy = &copies["nodes"][0];
    assert_eq!(copy["component"], "master");
    let child = &copy["children"][0];
    assert_eq!(ok(&client,"get_node",json!({"id":child})).await["source"], "tile");
    ok(&client,"dispatch",json!({"commands":[{"type":"update_node","id":child,"patch":{"width":17}}]})).await;
    assert_eq!(ok(&client,"get_node",json!({"id":"copy"})).await["overrides"]["tile"],json!(["width"]));
    ok(&client,"dispatch",json!({"commands":[
        {"type":"reset_overrides","ids":["copy"]},
        {"type":"detach_instance","ids":["copy"]},
        {"type":"delete_nodes","ids":["copy","master"]}
    ]})).await;

    let active = ok(&client, "list_pages", json!({})).await["active_page"].clone();
    ok(&client,"dispatch",json!({"commands":[
        {"type":"create_page","id":"other"},
        {"type":"create_node","page":"other","id":"remote","node":{"kind":"rectangle","width":21,"height":17}}
    ]})).await;
    assert_eq!(
        ok(&client, "get_node", json!({"id":"remote"})).await["page_id"],
        "other"
    );
    assert_eq!(
        ok(&client, "get_document", json!({"page":"other"})).await["children"][0]["id"],
        "remote"
    );
    assert_eq!(
        ok(&client, "list_pages", json!({})).await["pages"][1]["node_count"],
        1
    );
    for (page, count) in [(Value::Null, 0), (json!("*"), 1), (json!("other"), 1)] {
        let found = ok(
            &client,
            "query_nodes",
            json!({"page":page,"ids":["remote"]}),
        )
        .await;
        assert_eq!(found["nodes"].as_array().unwrap().len(), count);
    }
    let result = ok(
        &client,
        "export_png",
        json!({"page":"other","region":{"type":"node","id":"remote"},"scale":1}),
    )
    .await;
    assert_eq!(result["width"], 21);
    assert_eq!(
        ok(&client, "get_editor_state", json!({})).await["active_page"],
        active
    );
    let grids = json!([{"kind":"uniform","id":"grid","size":8,"offset":0,"color":"#ff00001a","visible":true}]);
    let guides = json!([{"id":"guide","axis":"vertical","position":100.0}]);
    ok(&client, "dispatch", json!({"commands":[
        {"type":"set_layout_grids","id":"card","grids":grids},
        {"type":"set_page_guides","id":"other","guides":guides},
        {"type":"set_view_options","show_rulers":true,"snapping":true,"smart_guides":true}
    ]})).await;
    assert_eq!(ok(&client, "get_node", json!({"id":"card"})).await["layout_grids"][0]["id"], "grid");
    assert_eq!(ok(&client, "list_pages", json!({})).await["pages"][1]["guides"], guides);
    image_roundtrip(&client, path.with_extension("images.kyan")).await;

    let (stdin, input) = duplex(256);
    let (output, stdout) = duplex(256);
    let socket = UnixStream::connect(path).await.unwrap();
    let pipe = tokio::spawn(kyanbasu_agent::bridge(input, output, socket));
    let mut bridged = ().serve((stdout, stdin)).await.unwrap();
    let other = Client {
        peer: &bridged,
        schemas: &schemas,
    };
    assert_eq!(
        ok(&other, "get_node", json!({"id":"dot"})).await["bounds"]["x"],
        82.
    );
    assert_eq!(ok(&other, "get_variables", json!({})).await, json!({"collections":[],"variables":{}}));
    let collection = json!({"id":"theme","name":"Theme","modes":[
        {"id":"light","name":"Light"},{"id":"dark","name":"Dark"}
    ],"default_mode":"light"});
    let variable = json!({"id":"alpha","name":"Opacity","collection":"theme","kind":"number",
        "values":{"light":{"number":1.0},"dark":{"number":0.5}}});
    ok(&client, "dispatch", json!({"commands":[
        {"type":"create_variable_collection","collection":collection},
        {"type":"upsert_variable","variable":variable},
        {"type":"set_mode_override","target":{"page":"other"},"collection":"theme","mode":"dark"},
        {"type":"bind_variable","ids":["remote"],"target":"opacity","variable":"alpha"}
    ]})).await;
    assert_eq!(ok(&other, "get_variables", json!({})).await,
        json!({"collections":[collection],"variables":{"alpha":variable}}));
    assert_eq!(ok(&other, "list_pages", json!({})).await["pages"][1]["mode_overrides"]["theme"], "dark");
    let remote = ok(&other, "get_node", json!({"id":"remote"})).await;
    assert_eq!(remote["opacity"], 0.5);
    assert_eq!(remote["bindings"]["opacity"], "alpha");
    Box::pin(component_set(&client, &other)).await;
    // A second client can preview an inactive page without taking control.
    let before = ok(&other, "get_editor_state", json!({})).await;
    assert_eq!(before["view_options"]["show_rulers"], true);
    let text = ok(&other, "get_text_runs", json!({"id":"ime"})).await;
    assert_eq!(text["rev"], before["rev"]);
    assert_eq!(text["content"], "🙂日本");
    let runs = text["runs"].as_array().unwrap();
    assert_eq!(runs.len(), 3);
    for (i, run) in runs.iter().enumerate() {
        assert_eq!(run["start"], i);
        assert_eq!(run["end"], i + 1);
        assert_eq!(run["style"]["italic"], i == 1);
        assert_eq!(run["style"]["font_size"], runs[0]["style"]["font_size"]);
    }
    assert_eq!(runs[1]["style"]["color"], "#abcdef80");
    let proposal = ok(&other, "query_snap", json!({
        "page":"other","ids":["remote"],"delta":{"x":76,"y":0},"zoom":1
    })).await;
    assert_eq!(proposal["delta"]["x"], 79.);
    assert!(!proposal["guides"].as_array().unwrap().is_empty());
    assert_eq!(proposal["spacing"], json!([]));
    let precise = ok(&other, "query_snap", json!({
        "page":"other","ids":["remote"],"delta":{"x":76,"y":0},"handle":"right","zoom":2
    })).await;
    assert_eq!(precise["delta"]["x"], 76.);
    assert_eq!(precise["guides"], json!([]));
    error(&other, "query_snap", json!({
        "page":"missing","ids":["remote"],"delta":{"x":0,"y":0}
    })).await;
    for command in [
        json!({"type":"delete_variable","id":"alpha"}),
        json!({"type":"format_text","id":"ime","start":0,"end":1,"style":{"underline":true}}),
        json!({"type":"set_layout_grids","id":"card","grids":[]}),
        json!({"type":"set_page_guides","id":"other","guides":[]}),
    ] {
        let denied = error(&other, "dispatch", json!({"commands":[command]})).await;
        assert_eq!(denied["kind"]["agent_working"]["agent"]["id"], owner["id"]);
    }
    assert_eq!(ok(&other, "get_editor_state", json!({})).await, before);
    let folder = path.with_extension("outputs");
    fs::create_dir(&folder).unwrap();
    let job = json!({"directory":folder,"jobs":[{"id":"asset"}]});
    let change = ok(&client, "dispatch", json!({"commands":[
        {"type":"create_node","id":"asset","node":{"kind":"rectangle","name":"../Logo","width":40,"height":20}},
        {"type":"set_export_presets","id":"asset","presets":[
            {"id":"small","format":"png","scale":0.5,"suffix":"-a"},
            {"id":"large","format":"png","scale":2,"suffix":"-B"},
            {"id":"vector","format":"svg","scale":2,"suffix":""},
            {"id":"collision","format":"png","scale":1,"suffix":"-b"}
        ]}
    ]})).await;
    assert!(error(&other,"export_batch",job.clone()).await["kind"]["agent_working"].is_object());
    assert_eq!(error(&client,"export_batch",job).await["kind"]["validation"]["path"], "jobs.filename");
    let mut safe = json!({"directory":folder.join(".."),"jobs":[{"id":"asset","preset_ids":["small","large","vector"]}]});
    assert_eq!(error(&client,"export_batch",safe.clone()).await["kind"]["validation"]["path"], "directory");
    assert_eq!(fs::read_dir(&folder).unwrap().count(),0);
    safe["directory"] = json!(folder);
    let batch = ok(&client,"export_batch",safe.clone()).await;
    assert_eq!(error(&client,"export_batch",safe).await["kind"]["validation"]["path"], "jobs.filename");
    assert_eq!(batch["rev"],change["rev"]);
    assert_eq!(batch["files"].as_array().unwrap().len(),3);
    for (i, width) in [20,80,80].into_iter().enumerate() {
        let file = &batch["files"][i];
        let output = Path::new(file["path"].as_str().unwrap());
        assert_eq!(output.parent(),Some(folder.as_path()));
        assert_eq!(file["width"].as_f64(),Some(width as f64));
        if i == 2 {
            assert!(fs::read_to_string(output).unwrap().contains(r#"width="80" height="40" viewBox="#));
        } else {
            let info = png::Decoder::new(Cursor::new(fs::read(output).unwrap())).read_info().unwrap();
            assert_eq!((info.info().width,info.info().height),(width,width/2));
        }
    }
    assert_eq!(fs::read_dir(&folder).unwrap().count(),3);
    ok(&client,"undo",json!({})).await;
    let svg_file = path.with_extension("export.svg");
    let svg = ok(&client, "export_svg", json!({"path":svg_file,"region":{"type":"node","id":"card"}})).await;
    assert_eq!(std::fs::read_to_string(&svg_file).unwrap(), svg["svg"].as_str().unwrap());
    assert!(svg["svg"].as_str().unwrap().contains("data:image/"));
    ok(&client, "import_svg", json!({"path":svg_file})).await;
    ok(&client, "undo", json!({})).await;
    let blocked = error(&other, "begin_work", json!({})).await;
    assert_eq!(blocked["kind"]["agent_working"]["agent"]["id"], owner["id"]);
    let region = json!({"type":"node","id":"card"});
    ok(&other, "export_png", json!({"region":region,"scale":1})).await;
    let denied = path.with_extension("denied.png");
    let blocked = error(
        &other,
        "export_png",
        json!({"region":region,"scale":1,"path":denied}),
    )
    .await;
    assert_eq!(blocked["kind"]["agent_working"]["agent"]["id"], owner["id"]);
    assert!(!denied.exists());
    ok(&client, "end_work", json!({})).await;
    let remote = ok(&other, "begin_work", json!({})).await;
    assert_ne!(remote["id"], owner["id"]);
    ok(
        &other,
        "dispatch",
        json!({"commands":[{"type":"begin_gesture","label":"Remote"}]}),
    )
    .await;
    let blocked = error(&client, "undo", json!({})).await;
    assert_eq!(
        blocked["kind"]["agent_working"]["agent"]["id"],
        remote["id"]
    );
    assert_eq!(session.revoke().unwrap().id, remote["id"]);
    assert!(session.editor_state().gesture.is_none());
    let cancelled = error(
        &other,
        "dispatch",
        json!({"commands":[{"type":"commit_gesture"}]}),
    )
    .await;
    assert_eq!(cancelled["kind"], "stopped_by_user");
    assert!(
        cancelled["message"]
            .as_str()
            .unwrap()
            .contains("wait for the user's instruction")
    );
    assert_eq!(cancelled["index"], 0);
    assert_eq!(ok(&other, "begin_work", json!({})).await, remote);

    session.revoke().unwrap();
    assert_eq!(
        error(&other, "begin_work", json!({})).await["kind"],
        "stopped_by_user"
    );
    assert_eq!(session.editor_state().control, Controller::User);
    assert_eq!(ok(&other, "begin_work", json!({})).await, remote);

    ok(
        &other,
        "dispatch",
        json!({"commands":[{"type":"begin_gesture","label":"Disconnect"}]}),
    )
    .await;
    bridged.close().await.unwrap();
    drop(bridged);
    pipe.await.unwrap().unwrap();
    while session.editor_state().gesture.is_some() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(session.editor_state().control, Controller::User);
    Box::pin(private_listener(path, session, &client)).await;
}

async fn private_listener(main: &Path, session: &Session, external: &Client<'_>) {
    let agent = AgentRef {
        id: "acp-1".into(),
        name: "Claude".into(),
        kind: AgentKind::Acp,
    };
    let listener = kyanbasu_agent::serve_private(agent.clone()).unwrap();
    let path = listener.path().to_owned();
    assert_ne!(path, main);
    assert_eq!(path.parent(), main.parent());
    assert_eq!(path.metadata().unwrap().mode() & 0o777, 0o600);
    let service = ().serve(UnixStream::connect(&path).await.unwrap()).await.unwrap();
    let client = Client {
        peer: &service,
        schemas: external.schemas,
    };
    let denied = error(&client, "begin_work", json!({})).await;
    assert_eq!(denied["kind"], "not_in_control");
    assert!(
        denied["message"]
            .as_str()
            .unwrap()
            .contains("Kyanbasu panel")
    );
    let owner = json!(session.acquire(agent.clone()).unwrap());
    assert_eq!(ok(&client, "begin_work", json!({})).await, owner);
    assert_eq!(ok(&client, "end_work", json!({})).await, owner);
    assert_eq!(
        error(external, "begin_work", json!({})).await["kind"]["agent_working"]["agent"]["id"],
        agent.id
    );

    let file = main.with_extension("private.kyan");
    let region = json!({"type":"node","id":"card"});
    for (tool, args) in [
        ("import_svg", json!({"path":file,"data":"!"})),
        ("export_svg", json!({"path":file})),
        ("export_batch", json!({"directory":file,"jobs":[]})),
        ("export_batch", json!({})),
        ("import_svg", json!({"path":file,"policy":"bogus"})),
        ("export_svg", json!({"path":file,"region":"bad"})),
        ("import_image", json!({"path":file})),
        ("import_image", json!({"path":file,"data":"!"})),
        ("save", json!({})),
        ("save", json!({"path":file})),
        ("open", json!({"path":file})),
        ("export_png", json!({"region":region,"scale":1,"path":file})),
    ] {
        assert_eq!(error(&client, tool, args).await["kind"], "user_only");
    }
    for cmd in [
        json!({"type":"save"}),
        json!({"type":"open","path":file}),
        json!({"type":"new_document"}),
    ] {
        let denied = error(
            &client,
            "dispatch",
            json!({"commands":[
                {"type":"delete_nodes","ids":["card"]}, cmd
            ]}),
        )
        .await;
        assert_eq!(denied["kind"], "user_only");
        assert_eq!(denied["index"], 1);
    }
    assert!(!file.exists());
    let inline = call(&client, "export_png", json!({"region":region,"scale":1})).await;
    assert!(inline.content.iter().any(|c| c.as_image().is_some()));

    let jpg = BASE64_STANDARD.encode(include_bytes!("../../kyanbasu-core/tests/fixtures/red.jpg"));
    let imported = ok(&client, "import_image", json!({"data":jpg})).await;
    assert_eq!(imported["width"], 2);
    assert_eq!(imported["height"], 1);

    let svg = r#"<svg width="180" height="80"><rect rx="4" width="80" height="60"/><text y="40" font-size="28">A<tspan font-weight="700">😀</tspan></text></svg>"#;
    let imported = ok(&client, "import_svg", json!({"data":svg})).await;
    let id = imported["node_id"].as_str().unwrap();
    let region = json!({"type":"node","id":id});
    let semantic = ok(&client, "export_svg", json!({"region":region})).await;
    let xml = semantic["svg"].as_str().unwrap();
    assert!(xml.contains("<tspan") && xml.contains("😀"));
    let outline = ok(&client, "export_svg", json!({"region":region,"outline_text":true})).await;
    let xml = outline["svg"].as_str().unwrap();
    assert!(xml.contains("<path") && !xml.contains("<text"));
    #[cfg(target_os = "macos")]
    assert!(xml.contains("data:image/png;base64,"));
    ok(&client, "undo", json!({})).await;
    assert!(session.node(id).is_none());
    ok(&client, "redo", json!({})).await;
    assert!(session.node(id).is_some());
    ok(&client, "import_svg", json!({"data":semantic["svg"]})).await;
    let bad = error(&client, "import_svg", json!({"data":"<svg><script/></svg>","policy":"skip_unsupported"})).await;
    assert_eq!(bad["kind"]["validation"]["path"], "svg.security");

    let mut second = ().serve(UnixStream::connect(&path).await.unwrap()).await.unwrap();
    let other = Client {
        peer: &second,
        schemas: external.schemas,
    };
    ok(
        &other,
        "dispatch",
        json!({"commands":[{"type":"begin_gesture","label":"Panel"}]}),
    )
    .await;
    second.close().await.unwrap();
    let state = ok(&client, "get_editor_state", json!({})).await;
    assert_eq!(state["control"], owner);
    assert_eq!(state["gesture"]["origin"]["client"], agent.id);
    assert_eq!(session.revoke(), Some(agent.clone()));
    assert_eq!(
        error(&client, "begin_work", json!({})).await["kind"],
        "not_in_control"
    );
    assert_eq!(
        error(&client, "undo", json!({})).await["kind"],
        "stopped_by_user"
    );
    let mut handshake = UnixStream::connect(&path).await.unwrap();
    session.acquire(agent).unwrap();
    ok(
        &client,
        "dispatch",
        json!({"commands":[{"type":"begin_gesture","label":"Teardown"}]}),
    )
    .await;
    drop(listener);
    assert!(!path.exists());
    assert_eq!(session.editor_state().control, Controller::User);
    assert!(session.editor_state().gesture.is_none());
    service.waiting().await.unwrap();
    use tokio::io::AsyncReadExt;
    assert_eq!(handshake.read(&mut [0]).await.unwrap(), 0);
    assert_eq!(
        ok(external, "get_editor_state", json!({})).await["control"]["type"],
        "user"
    );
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

async fn image_roundtrip(client: &Client<'_>, file: PathBuf) {
    use kyanbasu_render::{Offscreen, Region};
    let mut exports = Vec::new();
    for bytes in [
        include_bytes!("../../kyanbasu-core/tests/fixtures/quadrants.png").as_slice(),
        include_bytes!("../../kyanbasu-core/tests/fixtures/quadrants.jpeg").as_slice(),
    ] {
        let photo = ok(
            client,
            "import_image",
            json!({"data":BASE64_STANDARD.encode(bytes)}),
        )
        .await;
        let id = photo["node_id"].as_str().unwrap().to_owned();
        let result = call(
            client,
            "export_png",
            json!({"region":{"type":"node","id":id},"scale":1}),
        )
        .await;
        let image = result.content.iter().find_map(|c| c.as_image()).unwrap();
        let png = BASE64_STANDARD.decode(&image.data).unwrap();
        let mut reader = png::Decoder::new(Cursor::new(&png)).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        assert_eq!((info.width, info.height), (64, 32));
        let red = &pixels[(8 * 64 + 8) * 4..][..4];
        assert!(red[0] > 245 && red[1] < 10 && red[2] < 10 && red[3] == 255);
        exports.push((id, png));
    }
    ok(client, "save", json!({"path":file})).await;
    let fresh = Session::new();
    fresh
        .dispatch(Origin::Ui, vec![Command::Open { path: file }], None)
        .unwrap();
    let snapshot = fresh.snapshot();
    assert_eq!(snapshot.document.version, 9);
    assert_eq!(snapshot.list_pages()["pages"][1]["guides"][0]["position"], 100.);
    assert_eq!(snapshot.document.nodes["card"].layout_grids.len(), 1);
    let mut exporter = Offscreen::new(fresh.fonts());
    for (id, original) in exports {
        let reopened = exporter
            .render_png(&snapshot, Region::Node { id, padding: 0. }, 1., None)
            .unwrap();
        assert_eq!(original, reopened.bytes);
    }
}
