use crate::{Agent, AgentSpec, Shared, Status, adapter};
use agent_client_protocol::{
    self as acp,
    schema::ProtocolVersion,
    v1::{ConnectionTo, schema::*},
};
use kyanbasu_agent::{PrivateListener, serve_private};
use kyanbasu_core::{AgentKind, AgentRef};
use std::{
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{sync::oneshot, time::timeout};

type Client = ConnectionTo<acp::Agent>;

pub(crate) enum Turn {
    Finished,
    Notice(String),
    Busy(String),
}

pub(crate) struct Connection {
    // Dropping this future kills the adapter process group, including any npx wrapper.
    pub driver: Pin<Box<dyn Future<Output = String>>>,
    cx: Client,
    id: SessionId,
    owner: AgentRef,
    _listener: PrivateListener,
}

fn rpc(e: acp::Error) -> String {
    let mut message = format!("ACP {}: {}", e.code.value(), e.message);
    // Codex reports provider failures as "Internal error" with the reason in data.message.
    if let Some(detail) = e.data.as_ref().and_then(|data| data["message"].as_str())
        && !detail.is_empty()
        && detail != e.message
    {
        message.push('\n');
        message.push_str(detail);
    }
    message
}

impl Connection {
    pub async fn open(shared: &Arc<Shared>, spec: &AgentSpec) -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let owner = AgentRef {
            id: format!("acp-{}", NEXT.fetch_add(1, Ordering::Relaxed)),
            name: format!("{:?}", spec.name),
            kind: AgentKind::Acp,
        };
        let agent = spec.launch().await?;
        let updates = shared.clone();
        let permissions = shared.clone();
        let (tx, rx) = oneshot::channel();
        let transport = acp::Client
            .v1()
            .on_receive_notification(
                async move |n: SessionNotification, _cx| {
                    updates.edit(|m| m.update(n));
                    Ok(())
                },
                acp::on_receive_notification!(),
            )
            .on_receive_request(
                async move |r: RequestPermissionRequest, responder, cx| {
                    let answer = permissions.edit(|m| m.permission(r));
                    cx.spawn(async move {
                        let outcome = answer.await.unwrap_or(RequestPermissionOutcome::Cancelled);
                        responder.respond(RequestPermissionResponse::new(outcome))
                    })
                },
                acp::on_receive_request!(),
            )
            .connect_with(agent, move |cx: Client| async move {
                let _ = tx.send(cx.clone());
                cx.incoming_closed().await;
                Ok(())
            });
        let mut driver = Box::pin(async move {
            match transport.await {
                Ok(()) => "Agent disconnected".into(),
                Err(e) => rpc(e),
            }
        });
        let setup = async {
            let cx = rx.await.map_err(|_| "Agent failed to start")?;
            let init = cx
                .send_request(InitializeRequest::new(ProtocolVersion::V1))
                .block_task()
                .await
                .map_err(rpc)?;
            if init.protocol_version != ProtocolVersion::V1 {
                return Err("Expected ACP v1".to_owned());
            }
            let listener = serve_private(owner.clone()).map_err(|e| e.to_string())?;
            let req = adapter::new_session(spec.name, &listener).map_err(|e| e.to_string())?;
            let response = cx.send_request(req).block_task().await.map_err(rpc)?;
            let id = response.session_id;
            shared.edit(|m| m.session = Some(id.clone()));
            let safe = match spec.name {
                Agent::Claude => {
                    let config = cx
                        .send_request(SetSessionConfigOptionRequest::new(
                            id.clone(),
                            "mode",
                            "default",
                        ))
                        .block_task()
                        .await
                        .map_err(rpc)?;
                    adapter::safe_config(spec.name, &config.config_options)
                }
                Agent::Codex => {
                    let mode = response.modes.map(|m| m.current_mode_id);
                    let config = response.config_options;
                    (mode.is_some() || config.is_some())
                        && mode.is_none_or(|v| v.0.as_ref() == spec.name.mode())
                        && config.is_none_or(|v| adapter::safe_config(spec.name, &v))
                }
            };
            if !safe {
                return Err(format!(
                    "Cannot confirm {} mode. Prompt refused.",
                    spec.name.mode()
                ));
            }
            shared.edit(|m| {
                m.safe_mode.get_or_insert(true);
            });
            Ok((cx, id, listener))
        };
        let (cx, id, listener) = tokio::select! {
            error = &mut driver => return Err(error),
            ready = setup => ready?,
        };
        Ok(Self {
            driver,
            cx,
            id,
            owner,
            _listener: listener,
        })
    }

    pub async fn prompt(
        &mut self,
        shared: &Shared,
        text: String,
        stop: oneshot::Receiver<()>,
    ) -> Result<Turn, String> {
        let request = PromptRequest::new(
            self.id.clone(),
            vec![ContentBlock::Text(TextContent::new(text))],
        );
        let prompt = {
            let mut m = shared.model.lock().unwrap();
            if m.stop.is_none() {
                return Ok(Turn::Finished);
            }
            if m.safe_mode != Some(true) {
                return Err(format!(
                    "Cannot confirm {} mode. Prompt refused.",
                    m.panel.agent.mode()
                ));
            }
            if let Err(error) = shared.editor.acquire(self.owner.clone()) {
                return Ok(Turn::Busy(error.message));
            }
            m.panel.status = Status::Running;
            shared.dirty.notify_one();
            self.cx.send_request(request).block_task()
        };
        let drain = async {
            tokio::pin!(prompt);
            let response = tokio::select! {
                biased;
                _ = stop => {
                    self.cx.send_notification(CancelNotification::new(self.id.clone())).map_err(rpc)?;
                    let reply = timeout(Duration::from_secs(10), prompt).await.map_err(|_| "Agent cancellation timed out")?.map_err(rpc)?;
                    if reply.stop_reason != StopReason::Cancelled {
                        return Err("Agent did not confirm cancellation".into());
                    }
                    reply
                }
                reply = &mut prompt => reply.map_err(rpc)?,
            };
            Ok(match response.stop_reason {
                StopReason::EndTurn => Turn::Finished,
                reason => Turn::Notice(format!("Agent stopped: {reason:?}")),
            })
        };
        let result = tokio::select! {
            error = &mut self.driver => Err(error),
            result = drain => result,
        };
        let _ = shared.editor.release(&self.owner.id);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rpc_preserves_provider_message_without_dumping_other_data() {
        let detail = r#"{"status":400,"error":{"code":"model_not_found"}}"#;
        let error = acp::Error::new(-32603, "Internal error").data(serde_json::json!({
            "message": detail,
            "codex_error_info": "other"
        }));
        assert_eq!(rpc(error), format!("ACP -32603: Internal error\n{detail}"));
    }
}
