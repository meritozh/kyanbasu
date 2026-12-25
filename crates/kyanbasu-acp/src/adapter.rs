use acp_claude::ClaudeConfig;
use acp_codex::CodexConfig;
use acp_core::{
    HarnessConfig, PermissionMode,
    schema::{EnvVariable, McpServer, McpServerStdio},
};
use kyanbasu_agent::PrivateListener;
use std::{env, fs, io, path::PathBuf};

pub const SERVER: &str = "kyanbasu_panel";

pub fn claude_config(bin: PathBuf, cwd: PathBuf) -> ClaudeConfig {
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

pub fn codex_config(bin: PathBuf, cwd: PathBuf) -> CodexConfig {
    let base = HarnessConfig::new()
        .with_binary(bin)
        .with_cwd(cwd)
        .with_permission_mode(PermissionMode::Plan);
    // Strict mode owns the complete, verified direct-tool configuration.
    CodexConfig {
        base,
        strict_mcp_config: true,
        ..Default::default()
    }
}

pub fn agent_dir() -> io::Result<PathBuf> {
    let cwd = env::home_dir()
        .ok_or_else(|| io::Error::other("missing home directory"))?
        .join("Library/Application Support/dev.kyanbasu.app/agent");
    fs::create_dir_all(&cwd)?;
    Ok(cwd)
}

pub fn panel_mcp_server(listener: &PrivateListener) -> Result<McpServer, String> {
    let mcp = McpServerStdio::new(SERVER, env::current_exe().map_err(|e| e.to_string())?)
        .args(vec!["--mcp".into()])
        .env(vec![
            EnvVariable::new("KYANBASU_AGENT_SOCKET", listener.path().to_string_lossy()),
            EnvVariable::new("KYANBASU_NO_LAUNCH", "1"),
        ]);
    Ok(McpServer::Stdio(mcp))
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
        assert!(cfg.base.extra_args.is_empty());
    }
}
