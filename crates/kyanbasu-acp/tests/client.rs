//! This binary is both the client test and its stdio ACP peer. No adapter installation required.
use kyanbasu_acp::{Agent, AgentSpec, Handle, Item, PanelState, PermissionState, Status};
use kyanbasu_core::{AgentKind, AgentRef, Controller, Session};
use serde_json::{Value, json};
use std::{
    env, fs, io,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use tokio::sync::watch;

fn main() {
    if let Some(code) = kyanbasu_agent::run_from_env() {
        process::exit(code);
    }
    if let Ok(agent) = env::var("FAKE_ACP") {
        fake(&agent);
        return;
    }
    if env::var_os("ACP_TEST_HOME").is_some() {
        exercise();
        return;
    }
    let dir = PathBuf::from(format!("/tmp/ky-acp-{}", process::id()));
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let result = process::Command::new(env::current_exe().unwrap())
        .env("ACP_TEST_HOME", &dir)
        .env("HOME", &dir)
        .env("KYANBASU_AGENT_SOCKET", dir.join("agent.sock"))
        .status()
        .unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(result.success());
}

fn file(name: &str) -> PathBuf {
    PathBuf::from(env::var_os("ACP_TEST_HOME").unwrap()).join(name)
}

fn read() -> Value {
    let mut line = String::new();
    io::stdin().read_line(&mut line).unwrap();
    serde_json::from_str(&line).unwrap()
}

fn reply(id: &Value, result: Value) {
    println!("{}", json!({"jsonrpc":"2.0","id":id,"result":result}));
}

fn update(update: Value) {
    println!(
        "{}",
        json!({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s","update":update}})
    );
}

fn ask(id: u32, own: bool, claude: bool, once: bool) {
    let mut tool =
        json!({"toolCallId":"tool","title":"Approve edit","rawInput":{"path":"outside.txt"}});
    if claude {
        let server = if own { "kyanbasu_panel" } else { "kyanbasu" };
        tool["_meta"] = json!({"claudeCode":{"mcpServer":{"name":server}}});
    } else {
        let kind = if own { "mcp_tool_call" } else { "apply_patch" };
        tool["rawInput"] = json!({"server_name":"kyanbasu_panel","request":{"_meta":{"codex_approval_kind":kind}}});
    }
    let mut options = vec![
        json!({"optionId":"persist","name":"Always","kind":"allow_always"}),
        json!({"optionId":"never","name":"Never","kind":"reject_always"}),
    ];
    if once {
        options.push(json!({"optionId":"yes","name":"Allow","kind":"allow_once"}));
        options.push(json!({"optionId":"deny","name":"Deny","kind":"reject_once"}));
    }
    println!(
        "{}",
        json!({"jsonrpc":"2.0","id":id,"method":"session/request_permission",
        "params":{"sessionId":"s","toolCall":tool,"options":options}})
    );
}

// Exercise the private MCP listener under the adapter's identity, including after Stop.
fn dispatch(socket: &str, commands: Value) -> process::Output {
    process::Command::new(env::current_exe().unwrap())
        .env("KYANBASU_AGENT_SOCKET", socket)
        .env("KYANBASU_NO_LAUNCH", "1")
        .args([
            "--cli",
            "call",
            "dispatch",
            &json!({"commands":commands}).to_string(),
        ])
        .output()
        .unwrap()
}

fn fake(agent: &str) {
    let claude = agent == "Claude";
    let init = read();
    assert_eq!(init["method"], "initialize");
    assert_eq!(init["params"]["protocolVersion"], 1);
    reply(
        &init["id"],
        json!({"protocolVersion":1,"agentCapabilities":{}}),
    );
    let new = read();
    assert_eq!(new["method"], "session/new");
    let p = &new["params"];
    assert_eq!(
        p["cwd"],
        json!(file("Library/Application Support/dev.kyanbasu.app/agent"))
    );
    let mcp = &p["mcpServers"][0];
    assert_eq!(mcp["command"], json!(env::current_exe().unwrap()));
    assert_eq!(mcp["args"], json!(["--mcp"]));
    assert_eq!(mcp["name"], "kyanbasu_panel");
    assert_eq!(
        mcp["env"][1],
        json!({"name":"KYANBASU_NO_LAUNCH","value":"1"})
    );
    assert_eq!(mcp["env"][0]["name"], "KYANBASU_AGENT_SOCKET");
    let socket = mcp["env"][0]["value"].as_str().unwrap();
    assert!(Path::new(socket).exists() && socket.contains("/acp-"));
    fs::write(file("socket"), socket).unwrap();
    fs::write(file("pid"), process::id().to_string()).unwrap();
    if file("stall").exists() {
        thread::sleep(Duration::from_secs(60));
    }
    let wrong = file("wrong").exists();
    if claude {
        assert_eq!(
            p["_meta"],
            json!({"claudeCode":{"options":{"tools":[],"strictMcpConfig":true,
            "settingSources":["user"],"allowDangerouslySkipPermissions":false}}})
        );
        reply(
            &new["id"],
            json!({"sessionId":"s","modes":{"currentModeId":"auto","availableModes":[]}}),
        );
        let config = read();
        assert_eq!(config["method"], "session/set_config_option");
        assert_eq!(
            config["params"],
            json!({"sessionId":"s","configId":"mode","value":"default"})
        );
        let mode = if wrong { "auto" } else { "default" };
        reply(
            &config["id"],
            json!({"configOptions":[{"id":"mode","type":"select","name":"Mode","currentValue":mode,"options":[]}]}),
        );
    } else {
        assert!(p["_meta"].is_null());
        let mode = if wrong { "full-access" } else { "read-only" };
        reply(
            &new["id"],
            json!({"sessionId":"s","modes":{"currentModeId":mode,"availableModes":[]}}),
        );
    }
    loop {
        let request = read();
        assert_eq!(request["method"], "session/prompt");
        assert_eq!(request["params"]["sessionId"], "s");
        let id = &request["id"];
        let text = request["params"]["prompt"][0]["text"].as_str().unwrap();
        let reason = match text {
            "stream" => {
                for text in ["Hello", " world"] {
                    update(
                        json!({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":text}}),
                    );
                }
                update(
                    json!({"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"hidden"}}),
                );
                update(json!({"sessionUpdate":"tool_call","toolCallId":"t","title":"Draw"}));
                update(
                    json!({"sessionUpdate":"tool_call_update","toolCallId":"t","status":"completed"}),
                );
                ask(10, true, claude, true);
                assert_eq!(
                    read()["result"]["outcome"],
                    json!({"outcome":"selected","optionId":"yes"})
                );
                ask(11, false, claude, true);
                assert_eq!(
                    read()["result"]["outcome"],
                    json!({"outcome":"selected","optionId":"deny"})
                );
                ask(12, false, claude, false);
                assert_eq!(read()["result"]["outcome"]["outcome"], "cancelled");
                "end_turn"
            }
            "stop" | "finish_during_stop" | "hang" => {
                if text == "stop" {
                    let preview = dispatch(
                        socket,
                        json!([
                            {"type":"begin_gesture","label":"draw"},
                            {"type":"create_node","id":agent,"node":{"kind":"rectangle"}}
                        ]),
                    );
                    assert!(preview.status.success(), "{preview:?}");
                }
                ask(21, false, claude, true);
                ask(22, false, claude, true);
                let mut ids = Vec::new();
                let mut cancelled = false;
                for _ in 0..3 {
                    let msg = read();
                    if msg["method"] == "session/cancel" {
                        assert_eq!(msg["params"]["sessionId"], "s");
                        cancelled = true;
                    } else {
                        assert_eq!(msg["result"]["outcome"]["outcome"], "cancelled");
                        ids.push(msg["id"].as_u64().unwrap());
                    }
                }
                ids.sort();
                assert!(cancelled && ids == [21, 22]);
                if text == "stop" {
                    let late = dispatch(socket, json!([{"type":"commit_gesture"}]));
                    assert!(!late.status.success());
                    let error: Value = serde_json::from_slice(&late.stderr).unwrap();
                    assert_eq!(error["error"]["kind"], "stopped_by_user");
                }
                if text == "hang" {
                    fs::write(file("cancelled"), "").unwrap();
                    thread::sleep(Duration::from_secs(60));
                }
                thread::sleep(Duration::from_millis(150));
                if text == "finish_during_stop" {
                    "end_turn"
                } else {
                    "cancelled"
                }
            }
            "drift" => {
                if claude {
                    update(json!({"sessionUpdate":"current_mode_update","currentModeId":"auto"}));
                } else {
                    update(json!({"sessionUpdate":"config_option_update","configOptions":[]}));
                }
                "end_turn"
            }
            "exit" => process::exit(1),
            "rpc" => {
                println!(
                    "{}",
                    json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,"message":"Sign in"}})
                );
                continue;
            }
            "bad" => "invalid_reason",
            "forbidden" => panic!("prompt in unsafe mode"),
            other => other,
        };
        reply(id, json!({"stopReason":reason}));
    }
}

fn wait(rx: &mut watch::Receiver<PanelState>, status: Status) -> PanelState {
    wait_until(rx, status, |_| true)
}

fn wait_until(
    rx: &mut watch::Receiver<PanelState>,
    status: Status,
    check: impl Fn(&PanelState) -> bool,
) -> PanelState {
    let start = Instant::now();
    loop {
        if rx.has_changed().unwrap() {
            let state = rx.borrow_and_update().clone();
            if state.status == status && check(&state) {
                return state;
            }
            assert_ne!(state.status, Status::Error, "{state:?}");
        }
        assert!(
            start.elapsed() < Duration::from_secs(14),
            "waiting for {status:?}: {:?}",
            rx.borrow()
        );
        thread::sleep(Duration::from_millis(5));
    }
}

fn two_permissions(rx: &mut watch::Receiver<PanelState>) {
    wait_until(rx, Status::AwaitingPermission, |s| {
        s.items
            .iter()
            .filter(|i| {
                matches!(
                    i,
                    Item::Permission {
                        state: PermissionState::Pending,
                        ..
                    }
                )
            })
            .count()
            == 2
    });
}

fn child() -> (String, PathBuf) {
    (
        fs::read_to_string(file("pid")).unwrap(),
        fs::read_to_string(file("socket")).unwrap().into(),
    )
}

fn gone((pid, socket): (String, PathBuf)) {
    let start = Instant::now();
    while socket.exists()
        || process::Command::new("/bin/kill")
            .args(["-0", &pid])
            .output()
            .unwrap()
            .status
            .success()
    {
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "leaked {pid} or {socket:?}"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

fn exercise() {
    let editor = Arc::new(Session::new());
    kyanbasu_agent::start(editor.clone()).unwrap();
    let specs = [Agent::Claude, Agent::Codex].map(|name| AgentSpec {
        name,
        program: env::current_exe().unwrap(),
        args: vec![],
        env: vec![("FAKE_ACP".into(), format!("{name:?}"))],
    });
    let h = Handle::with_specs(editor.clone(), specs).unwrap();
    let mut rx = h.subscribe();
    assert_eq!(rx.borrow().agent, Agent::Claude);
    assert!(h.select(Agent::Codex));
    assert_eq!(rx.borrow().agent, Agent::Codex);
    assert!(h.select(Agent::Claude));
    assert!(!file("pid").exists());
    let user = || assert_eq!(editor.snapshot().state.control, Controller::User);
    fs::write(file("stall"), "").unwrap();
    assert!(h.send("forbidden"));
    wait(&mut rx, Status::Starting);
    let start = Instant::now();
    while !file("pid").exists() {
        assert!(start.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(10));
    }
    user();
    h.stop();
    wait(&mut rx, Status::Idle);
    gone(child());
    fs::remove_file(file("stall")).unwrap();
    for agent in [Agent::Claude, Agent::Codex] {
        assert!(h.select(agent));
        if agent == Agent::Codex {
            assert!(wait(&mut rx, Status::Idle).items.is_empty());
        }
        fs::write(file("wrong"), "").unwrap();
        let seq = editor.snapshot().seq;
        assert!(h.send("forbidden"));
        assert!(wait(&mut rx, Status::Error).error.unwrap().contains("mode"));
        assert_eq!(editor.snapshot().seq, seq);
        gone(child());
        fs::remove_file(file("wrong")).unwrap();

        assert!(h.send("stream"));
        assert!(!h.send("queued"));
        let s = wait(&mut rx, Status::AwaitingPermission);
        assert_eq!(s.agent, agent);
        assert!(matches!(
            editor.snapshot().state.control,
            Controller::Agent(_)
        ));
        assert!(!h.select(Agent::Claude));
        assert!(
            s.items
                .iter()
                .any(|i| matches!(i, Item::Agent { text } if text == "Hello world"))
        );
        assert_eq!(
            s.items
                .iter()
                .filter(|i| matches!(i, Item::Tool { .. }))
                .count(),
            1
        );
        assert!(
            s.items
                .iter()
                .any(|i| matches!(i, Item::Tool { title, status, .. }
            if title == "Draw" && json!(status) == "completed"))
        );
        let Item::Permission {
            id,
            options,
            detail,
            ..
        } = s.items.last().unwrap()
        else {
            panic!()
        };
        assert_eq!(options.len(), 2);
        assert!(detail.contains(if agent == Agent::Claude {
            "outside.txt"
        } else {
            "apply_patch"
        }));
        assert!(!h.respond(id, "persist"));
        assert!(h.respond(id, "deny"));
        assert!(!h.respond(id, "yes"));
        let s = wait(&mut rx, Status::AwaitingPermission);
        let Item::Permission { id, options, .. } = s.items.last().unwrap() else {
            panic!()
        };
        assert_eq!(options.len(), 1);
        assert!(h.respond(id, &options[0].id));
        wait(&mut rx, Status::Idle);
        user();

        let current = child();
        assert!(h.send("stop"));
        two_permissions(&mut rx);
        let preview = format!("{agent:?}");
        assert!(editor.snapshot().state.gesture.is_some());
        assert!(editor.node(&preview).is_some());
        h.stop();
        user();
        assert!(editor.snapshot().state.gesture.is_none());
        assert!(editor.node(&preview).is_none());
        assert!(!h.send("too early"));
        wait(&mut rx, Status::Stopping);
        wait(&mut rx, Status::Idle);
        assert!(h.send("finish_during_stop"));
        two_permissions(&mut rx);
        h.stop();
        user();
        wait(&mut rx, Status::Idle);
        assert_eq!(child(), current);
        for reason in [
            "end_turn",
            "max_tokens",
            "max_turn_requests",
            "refusal",
            "cancelled",
        ] {
            assert!(h.send(reason));
            wait(&mut rx, Status::Idle);
            user();
        }
        assert_eq!(child(), current);
        assert!(h.send("drift"));
        wait(&mut rx, Status::Idle);
        let seq = editor.snapshot().seq;
        assert!(h.send("forbidden"));
        assert!(wait(&mut rx, Status::Error).error.unwrap().contains("mode"));
        assert_eq!(editor.snapshot().seq, seq);
        gone(current);
    }
    for text in ["rpc", "bad", "exit"] {
        assert!(h.send(text));
        let state = wait(&mut rx, Status::Error);
        if text == "rpc" {
            assert_eq!(state.error.unwrap(), "ACP -32000: Sign in");
        }
        user();
        gone(child());
    }
    assert!(h.send("hang"));
    two_permissions(&mut rx);
    let old = child();
    let start = Instant::now();
    h.stop();
    user();
    let s = wait(&mut rx, Status::Error);
    assert!(start.elapsed() >= Duration::from_secs(10));
    assert!(s.error.unwrap().contains("timed out"));
    assert!(
        matches!(s.items.last(), Some(Item::Notice { text }) if text.contains("previous conversation context was lost"))
    );
    gone(old.clone());
    fs::remove_file(file("cancelled")).unwrap();
    assert!(h.send("end_turn"));
    wait(&mut rx, Status::Idle);
    assert_ne!(old, child());
    let external = AgentRef {
        name: "MCP".into(),
        kind: AgentKind::External,
        id: "mcp-1".into(),
    };
    editor.acquire(external.clone()).unwrap();
    assert!(h.send("end_turn"));
    let s = wait(&mut rx, Status::Error);
    assert!(s.error.unwrap().contains("MCP"));
    assert_eq!(editor.snapshot().state.control, Controller::Agent(external));
    h.stop();
    user();
    let old = child();
    assert!(h.select(Agent::Claude));
    gone(old);
    assert!(h.send("hang"));
    two_permissions(&mut rx);
    h.shutdown();
    user();
    gone(child());
    assert!(!h.send("after quit"));
    h.remount();
    assert!(
        matches!(rx.borrow_and_update().items.last(), Some(Item::Notice { text }) if text.contains("context was lost"))
    );
    assert!(h.send("hang"));
    two_permissions(&mut rx);
    drop(h);
    user();
    assert!(file("cancelled").exists());
    gone(child());
}
