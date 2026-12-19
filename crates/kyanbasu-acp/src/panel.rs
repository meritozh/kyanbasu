use crate::adapter::SERVER;
use agent_client_protocol::v1::schema::*;
use serde::Serialize;
use std::collections::HashMap;
use tokio::sync::{mpsc, oneshot};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Agent {
    #[default]
    Claude,
    Codex,
}

impl Agent {
    fn owns_tool(self, tool: &ToolCallUpdate) -> bool {
        let Some(meta) = tool.meta.as_ref().and_then(|m| m.get("acpUniverse")) else {
            return false;
        };
        let server = &meta["mcpServer"];
        if server["name"] != SERVER {
            return false;
        }
        match self {
            Self::Claude => {
                server["source"] == "dynamic"
                    && tool
                        .fields
                        .name
                        .as_deref()
                        .and_then(|name| name.strip_prefix("mcp__kyanbasu_panel__"))
                        .is_some_and(kyanbasu_agent::has_tool)
            }
            Self::Codex => {
                server["source"] == "codex_mcp_elicitation"
                    && meta["codexApprovalKind"] == "mcp_tool_call"
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Idle,
    Starting,
    Running,
    AwaitingPermission,
    Stopping,
    Error,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct PanelState {
    pub agent: Agent,
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Item {
    User {
        text: String,
    },
    Agent {
        text: String,
    },
    Notice {
        text: String,
    },
    Tool {
        id: String,
        title: String,
        status: ToolCallStatus,
    },
    Permission {
        id: String,
        title: String,
        detail: String,
        options: Vec<Choice>,
        state: PermissionState,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionState {
    Pending,
    Allowed,
    Rejected,
    Cancelled,
}

#[derive(Clone, Debug, Serialize)]
pub struct Choice {
    pub id: String,
    pub name: String,
    pub kind: PermissionOptionKind,
    #[serde(skip)]
    cancel: bool,
}

#[derive(Default)]
pub(crate) struct Model {
    pub panel: PanelState,
    pub stop: Option<oneshot::Sender<()>>,
    pub session: Option<SessionId>,
    pub closed: bool,
    next_id: u64,
    pending: HashMap<String, oneshot::Sender<RequestPermissionOutcome>>,
    session_start: usize,
}

impl Model {
    pub fn ready(&self) -> bool {
        !self.closed && matches!(self.panel.status, Status::Idle | Status::Error)
    }

    fn active(&self) -> bool {
        matches!(
            self.panel.status,
            Status::Running | Status::AwaitingPermission
        )
    }

    pub fn error(&mut self, text: String) {
        self.panel.status = Status::Error;
        self.panel.error = Some(text.clone());
        self.panel.items.push(Item::Notice { text });
    }

    pub fn disconnect(&mut self) {
        self.session = None;
        self.session_start = self.panel.items.len();
    }

    pub fn update(&mut self, n: SessionNotification, fatal: &mpsc::Sender<String>) {
        if self.session.as_ref().is_some_and(|id| id != &n.session_id) {
            return;
        }
        let failure = match &n.update {
            SessionUpdate::CurrentModeUpdate(_) => {
                Some("Unexpected agent mode change. Session closed.")
            }
            SessionUpdate::SessionInfoUpdate(info) if self.panel.agent == Agent::Codex => info
                .meta
                .as_ref()
                .and_then(|meta| meta.get("acpUniverse"))
                .and_then(|v| v["postureViolation"].as_str()),
            _ => None,
        };
        if let Some(reason) = failure {
            if self.active() {
                self.panel.status = Status::Stopping;
                self.cancel_permissions();
            }
            let _ = fatal.try_send(reason.to_owned());
            return;
        }
        match n.update {
            _ if self.session.is_none() => {}
            _ if !self.active() && self.panel.status != Status::Stopping => {}
            SessionUpdate::AgentMessageChunk(chunk) => {
                if let ContentBlock::Text(t) = chunk.content {
                    if let Some(Item::Agent { text }) = self.panel.items.last_mut() {
                        text.push_str(&t.text);
                    } else {
                        self.panel.items.push(Item::Agent { text: t.text });
                    }
                }
            }
            SessionUpdate::ToolCall(t) => self.tool(t.tool_call_id, Some(t.title), Some(t.status)),
            SessionUpdate::ToolCallUpdate(t) => {
                self.tool(t.tool_call_id, t.fields.title, t.fields.status)
            }
            _ => {}
        }
    }

    fn tool(&mut self, key: ToolCallId, label: Option<String>, progress: Option<ToolCallStatus>) {
        for item in self.panel.items[self.session_start..].iter_mut().rev() {
            if let Item::Tool { id, title, status } = item
                && id == key.0.as_ref()
            {
                if let Some(label) = label {
                    *title = label;
                }
                if let Some(progress) = progress {
                    *status = progress;
                }
                return;
            }
        }
        self.panel.items.push(Item::Tool {
            id: key.0.to_string(),
            title: label.unwrap_or_else(|| key.0.to_string()),
            status: progress.unwrap_or_default(),
        });
    }

    pub fn permission(
        &mut self,
        req: RequestPermissionRequest,
    ) -> oneshot::Receiver<RequestPermissionOutcome> {
        let (tx, rx) = oneshot::channel();
        if !self.active() || self.session.as_ref() != Some(&req.session_id) {
            return rx; // closed channel means Cancelled
        }
        let tool = &req.tool_call;
        let ours = self.panel.agent.owns_tool(tool);
        let mut options = Vec::new();
        for o in &req.options {
            // Ambiguous IDs cannot be safely selected, even when one label says "once".
            if !matches!(
                o.kind,
                PermissionOptionKind::AllowOnce | PermissionOptionKind::RejectOnce
            ) || req
                .options
                .iter()
                .filter(|x| x.option_id == o.option_id)
                .count()
                != 1
            {
                continue;
            }
            if ours && o.kind == PermissionOptionKind::AllowOnce {
                let _ = tx.send(selected(o.option_id.clone()));
                return rx;
            }
            options.push(Choice {
                id: o.option_id.0.to_string(),
                name: o.name.clone(),
                kind: o.kind,
                cancel: false,
            });
        }
        if options.is_empty() {
            options.push(Choice {
                id: "deny".into(),
                name: "Deny".into(),
                kind: PermissionOptionKind::RejectOnce,
                cancel: true,
            });
        }
        self.next_id += 1;
        let id = self.next_id.to_string();
        self.pending.insert(id.clone(), tx);
        self.panel.items.push(Item::Permission {
            id,
            title: tool
                .fields
                .title
                .clone()
                .unwrap_or_else(|| "Permission requested".into()),
            detail: serde_json::to_string_pretty(tool).unwrap_or_default(),
            options,
            state: PermissionState::Pending,
        });
        self.panel.status = Status::AwaitingPermission;
        rx
    }

    pub fn respond(&mut self, request: &str, option: &str) -> bool {
        let Some(tx) = self.pending.get(request) else {
            return false;
        };
        if tx.is_closed() {
            return false;
        }
        for item in self.panel.items.iter_mut().rev() {
            if let Item::Permission {
                id, state, options, ..
            } = item
                && id == request
            {
                let Some(choice) = options.iter().find(|c| c.id == option) else {
                    return false;
                };
                let outcome = if choice.cancel {
                    *state = PermissionState::Cancelled;
                    RequestPermissionOutcome::Cancelled
                } else {
                    *state = if choice.kind == PermissionOptionKind::AllowOnce {
                        PermissionState::Allowed
                    } else {
                        PermissionState::Rejected
                    };
                    selected(PermissionOptionId::new(option.to_owned()))
                };
                let _ = self.pending.remove(request).unwrap().send(outcome);
                if self.pending.is_empty() {
                    self.panel.status = Status::Running;
                }
                return true;
            }
        }
        false
    }

    pub fn cancel_permissions(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        self.pending.clear();
        for item in &mut self.panel.items {
            if let Item::Permission {
                state: state @ PermissionState::Pending,
                ..
            } = item
            {
                *state = PermissionState::Cancelled;
            }
        }
    }
}

fn selected(id: PermissionOptionId) -> RequestPermissionOutcome {
    RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(id))
}
