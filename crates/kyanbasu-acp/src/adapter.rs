use crate::Agent;
use acp_claude::{ClaudeAgent, ClaudeConfig};
use acp_codex::{CodexAgent, CodexConfig};
use acp_core::{HarnessConfig, PermissionMode};
use agent_client_protocol::{Client, DynConnectTo, v1::schema::*};
use kyanbasu_agent::PrivateListener;
use std::{
    env, fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::{process::Command, sync::OnceCell};

pub const SERVER: &str = "kyanbasu_panel";

#[derive(Clone)]
pub struct AgentSpec {
    pub name: Agent,
    launch: Launch,
}

#[derive(Clone)]
enum Launch {
    Universe,
    Custom(Arc<dyn Fn() -> DynConnectTo<Client> + Send + Sync>),
}

impl AgentSpec {
    pub fn new(name: Agent) -> Self {
        Self {
            name,
            launch: Launch::Universe,
        }
    }

    pub fn custom(
        name: Agent,
        launch: impl Fn() -> DynConnectTo<Client> + Send + Sync + 'static,
    ) -> Self {
        Self {
            name,
            launch: Launch::Custom(Arc::new(launch)),
        }
    }

    pub(crate) async fn launch(&self, cwd: PathBuf) -> Result<DynConnectTo<Client>, String> {
        if let Launch::Custom(make) = &self.launch {
            return Ok(make());
        }
        let bin = resolve(self.name).await?;
        Ok(match self.name {
            Agent::Claude => DynConnectTo::new(ClaudeAgent::new(claude_config(bin, cwd))),
            Agent::Codex => DynConnectTo::new(CodexAgent::new(codex_config(bin, cwd))),
        })
    }
}

fn claude_config(bin: PathBuf, cwd: PathBuf) -> ClaudeConfig {
    HarnessConfig::new()
        .with_binary(bin)
        .with_cwd(cwd)
        .with_permission_mode(PermissionMode::Ask)
        .with_arg("--tools")
        .with_arg("")
        .with_arg("--strict-mcp-config")
        .with_arg("--setting-sources")
        .with_arg("user")
        .into()
}

fn codex_config(bin: PathBuf, cwd: PathBuf) -> CodexConfig {
    let base = HarnessConfig::new()
        .with_binary(bin)
        .with_cwd(cwd)
        .with_permission_mode(PermissionMode::Plan)
        .with_arg("-c")
        .with_arg("features.shell_tool=false")
        .with_arg("-c")
        .with_arg("features.unified_exec=false")
        .with_arg("-c")
        .with_arg(r#"web_search="disabled""#);
    CodexConfig {
        base,
        strict_mcp_config: true,
        ..Default::default()
    }
}

async fn resolve(agent: Agent) -> Result<PathBuf, String> {
    static CLAUDE: OnceCell<PathBuf> = OnceCell::const_new();
    static CODEX: OnceCell<PathBuf> = OnceCell::const_new();
    let (name, cache) = match agent {
        Agent::Claude => ("claude", &CLAUDE),
        Agent::Codex => ("codex", &CODEX),
    };
    cache
        .get_or_try_init(|| async {
            find_cli(name)
                .await
                .ok_or_else(|| format!("{name} CLI not found"))
        })
        .await
        .cloned()
}

fn executable(path: &Path) -> bool {
    path.is_absolute()
        && path
            .metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

async fn find_cli(name: &str) -> Option<PathBuf> {
    let inherited = env::var_os("PATH").unwrap_or_default();
    if let Some(path) = env::split_paths(&inherited)
        .map(|dir| dir.join(name))
        .find(|path| executable(path))
    {
        return Some(path);
    }
    let output = Command::new(env::var_os("SHELL")?)
        .args(["-lic", &format!("command -v {name}")])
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
    executable(&path).then_some(path)
}

pub fn agent_dir() -> io::Result<PathBuf> {
    let cwd = env::home_dir()
        .ok_or_else(|| io::Error::other("missing home directory"))?
        .join("Library/Application Support/dev.kyanbasu.app/agent");
    fs::create_dir_all(&cwd)?;
    Ok(cwd)
}

pub fn new_session(cwd: PathBuf, listener: &PrivateListener) -> io::Result<NewSessionRequest> {
    let mcp = McpServerStdio::new(SERVER, env::current_exe()?)
        .args(vec!["--mcp".into()])
        .env(vec![
            EnvVariable::new("KYANBASU_AGENT_SOCKET", listener.path().to_string_lossy()),
            EnvVariable::new("KYANBASU_NO_LAUNCH", "1"),
        ]);
    Ok(NewSessionRequest::new(cwd).mcp_servers(vec![McpServer::Stdio(mcp)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_routes_manual_approvals_to_stdio_and_disables_builtin_tools() {
        let cfg = claude_config("/bin/claude".into(), "/agent".into());
        assert_eq!(cfg.base.permission_mode, PermissionMode::Ask);
        assert!(!cfg.bare && !cfg.ultracode && cfg.mcp_config_json.is_none());
        assert!(cfg.base.model.is_none() && cfg.base.effort.is_none());
        let args = acp_claude::protocol::build_claude_args(
            &cfg.base,
            None,
            None,
            None,
            cfg.bare,
            cfg.forward_subagent_text,
        );
        assert!(args.windows(6).any(|a| a
            == [
                "--permission-mode",
                "manual",
                "--permission-prompts",
                "host",
                "--permission-prompt-tool",
                "stdio",
            ]));
        assert!(args.windows(5).any(|a| a
            == [
                "--tools",
                "",
                "--strict-mcp-config",
                "--setting-sources",
                "user"
            ]));
        assert!(
            !args
                .iter()
                .any(|a| a == "--dangerously-skip-permissions" || a == "bypassPermissions")
        );
    }

    #[test]
    fn codex_uses_read_only_app_server_with_user_approval() {
        let cfg = codex_config("/bin/codex".into(), "/agent".into());
        assert!(cfg.strict_mcp_config);
        assert!(!cfg.use_daemon && cfg.enable_features.is_empty());
        assert!(cfg.base.model.is_none() && cfg.base.effort.is_none());
        assert_eq!(
            acp_codex::protocol::permission_mode_to_codex(cfg.base.permission_mode),
            ("on-request", "read-only")
        );
        assert_eq!(
            cfg.base.extra_args,
            [
                "-c",
                "features.shell_tool=false",
                "-c",
                "features.unified_exec=false",
                "-c",
                r#"web_search="disabled""#
            ]
        );
    }
}
