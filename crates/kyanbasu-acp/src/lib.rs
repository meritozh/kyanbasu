//! Kyanbasu editor control and private MCP sessions for the shared ACP panel.
mod adapter;

use acp_core::schema::{Implementation, McpServer, RequestPermissionRequest};
pub use acp_panel::{AgentInfo, AgentSpec, Choice, Item, PanelState, PermissionState, Status};
use acp_panel::{McpSource, PanelHost};
use kyanbasu_agent::PrivateListener;
use kyanbasu_core::{AgentKind, AgentRef, Controller, Session};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

pub type Handle = acp_panel::Handle<KyanbasuHost>;

pub struct KyanbasuHost {
    editor: Arc<Session>,
}

impl KyanbasuHost {
    pub fn new(editor: Arc<Session>) -> Self {
        Self { editor }
    }
}

pub struct Lease {
    owner: AgentRef,
    _listener: PrivateListener,
}

impl PanelHost for KyanbasuHost {
    type Session = Lease;

    fn client_info(&self) -> Implementation {
        Implementation::new("kyanbasu", env!("CARGO_PKG_VERSION"))
    }

    fn cwd(&self, _agent: &AgentInfo) -> Result<PathBuf, String> {
        adapter::agent_dir().map_err(|e| e.to_string())
    }

    fn open_session(
        &self,
        agent: &AgentInfo,
        _cwd: &Path,
    ) -> Result<(Lease, Vec<McpServer>), String> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let owner = AgentRef {
            id: format!("acp-{}", NEXT.fetch_add(1, Ordering::Relaxed)),
            name: agent.label.clone(),
            kind: AgentKind::Acp,
        };
        let listener = kyanbasu_agent::serve_private(owner.clone()).map_err(|e| e.to_string())?;
        let server = adapter::panel_mcp_server(&listener)?;
        Ok((
            Lease {
                owner,
                _listener: listener,
            },
            vec![server],
        ))
    }

    fn begin_turn(&self, session: &Lease) -> Result<(), String> {
        self.editor
            .acquire(session.owner.clone())
            .map(|_| ())
            .map_err(|e| e.message)
    }

    fn end_turn(&self, session: &Lease) {
        let _ = self.editor.release(&session.owner.id);
    }

    fn on_stop(&self) {
        let _ = self.editor.revoke();
    }

    fn on_shutdown(&self) {
        if let Controller::Agent(a) = &self.editor.snapshot().state.control
            && a.kind == AgentKind::Acp
        {
            let _ = self.editor.release(&a.id);
        }
    }

    fn auto_allow(&self, agent: &AgentInfo, req: &RequestPermissionRequest) -> bool {
        acp_core::tool_subject_update(req)
            .and_then(acp_panel::mcp_tool)
            .is_some_and(|tool| {
                tool.server == adapter::SERVER
                    && kyanbasu_agent::has_tool(tool.tool)
                    && matches!(
                        (agent.id.as_str(), tool.source),
                        ("claude", McpSource::Dynamic) | ("codex", McpSource::CodexElicitation)
                    )
            })
    }
}

pub fn start(session: Arc<Session>) -> Result<&'static Handle, String> {
    static HANDLE: OnceLock<Result<Handle, String>> = OnceLock::new();
    HANDLE
        .get_or_init(|| {
            Handle::new(
                KyanbasuHost::new(session),
                vec![
                    acp_panel::claude("claude", "Claude", adapter::claude_config),
                    acp_panel::codex("codex", "Codex", adapter::codex_config),
                ],
            )
        })
        .as_ref()
        .map_err(Clone::clone)
}
