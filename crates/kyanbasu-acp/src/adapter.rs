use crate::Agent;
use agent_client_protocol::{AcpAgent, AcpAgentConfig, v1::schema::*};
use kyanbasu_agent::PrivateListener;
use serde_json::json;
use std::{
    env, fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};
use tokio::{process::Command, sync::OnceCell};

pub const SERVER: &str = "kyanbasu_panel";

#[derive(Clone)]
pub struct AgentSpec {
    pub name: Agent,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

impl AgentSpec {
    pub fn new(name: Agent) -> Self {
        let args: &[&str] = match name {
            Agent::Claude => &["-y", "@agentclientprotocol/claude-agent-acp@0.118.1"],
            Agent::Codex => &[
                "-y",
                "@zed-industries/codex-acp@0.16.0",
                "-c",
                "features.shell_tool=false",
                "-c",
                "web_search=\"disabled\"",
            ],
        };
        Self {
            name,
            program: "npx".into(),
            args: args.iter().map(|s| s.to_string()).collect(),
            env: Vec::new(),
        }
    }

    pub(crate) async fn launch(&self) -> Result<AcpAgent, String> {
        let mut config = AcpAgentConfig::new(&self.program);
        if self.program == Path::new("npx") {
            static NPX: OnceCell<Option<AcpAgentConfig>> = OnceCell::const_new();
            config = NPX
                .get_or_init(resolve_npx)
                .await
                .clone()
                .ok_or("npx not found")?;
        }
        Ok(AcpAgent::new(
            config.args(&self.args).envs(self.env.clone()),
        ))
    }
}

async fn resolve_npx() -> Option<AcpAgentConfig> {
    let executable = |path: &PathBuf| {
        path.is_absolute()
            && path
                .metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    let inherited = env::var_os("PATH").unwrap_or_default();
    if let Some(path) = env::split_paths(&inherited)
        .map(|dir| dir.join("npx"))
        .find(executable)
    {
        return Some(AcpAgentConfig::new(path));
    }
    let output = Command::new(env::var_os("SHELL")?)
        .args(["-lic", "command -v npx"])
        .kill_on_drop(true)
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let path = PathBuf::from(
        std::str::from_utf8(&output.stdout)
            .ok()?
            .lines()
            .last()?
            .trim(),
    );
    if !executable(&path) {
        return None;
    }
    let dirs = std::iter::once(path.parent()?.to_owned()).chain(env::split_paths(&inherited));
    let child_path = env::join_paths(dirs).ok()?;
    Some(AcpAgentConfig::new(path).env("PATH", child_path.to_str()?))
}

pub fn new_session(agent: Agent, listener: &PrivateListener) -> io::Result<NewSessionRequest> {
    let cwd = env::home_dir()
        .ok_or_else(|| io::Error::other("missing home directory"))?
        .join("Library/Application Support/dev.kyanbasu.app/agent");
    fs::create_dir_all(&cwd)?;
    let command = env::current_exe()?;
    #[cfg(debug_assertions)]
    let command = env::var_os("KYANBASU_MCP_COMMAND")
        .map(PathBuf::from)
        .unwrap_or(command);
    let mcp = McpServerStdio::new(SERVER, command)
        .args(vec!["--mcp".into()])
        .env(vec![
            EnvVariable::new("KYANBASU_AGENT_SOCKET", listener.path().to_string_lossy()),
            EnvVariable::new("KYANBASU_NO_LAUNCH", "1"),
        ]);
    let mut req = NewSessionRequest::new(cwd).mcp_servers(vec![McpServer::Stdio(mcp)]);
    if agent == Agent::Claude {
        req.meta = Some(serde_json::Map::from_iter([(
            "claudeCode".into(),
            json!({"options": {
                "tools": [], "strictMcpConfig": true, "settingSources": ["user"],
                "allowDangerouslySkipPermissions": false
            }}),
        )]));
    }
    Ok(req)
}

pub fn safe_config(agent: Agent, options: &[SessionConfigOption]) -> bool {
    let mut modes = options.iter().filter(|o| o.id.0.as_ref() == "mode");
    matches!(modes.next().map(|o| &o.kind), Some(SessionConfigKind::Select(s))
        if s.current_value.0.as_ref() == agent.mode() && modes.next().is_none())
}
