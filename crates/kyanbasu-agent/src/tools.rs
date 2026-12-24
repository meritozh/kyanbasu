use crate::batch::{Batch as ExportBatch, BatchResult};
use kyanbasu_core::svg::{ImportSvg, ImportedSvg, ExportedSvg, export_svg as write_svg_xml};
use base64::prelude::*;
use kyanbasu_core::{
    AgentKind, AgentRef, Changes, Command, Controller, DispatchError, DispatchOk, DocMeta,
    EditorState, ErrorKind, History, Hit, InputEvent, NodeFilter, NodeInfo, Origin, Point, Session,
    Handle, ImportImage, ImportedImage, RulerGuide, SnapResult, Space, NodeKind, Paint, TextSpan, TextSpanStyle, VariableStore,
};
use kyanbasu_render::{Offscreen, Region};
use rmcp::{
    Json, RoleServer, ServerHandler,
    handler::server::{
        tool::{ToolCallContext, schema_for_output},
        wrapper::Parameters,
    },
    model::{CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock},
    service::RequestContext,
    tool, tool_handler, tool_router,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::Mutex;

#[derive(Deserialize, JsonSchema)]
struct DocumentRequest {
    page: Option<String>,
    depth: Option<usize>,
}

// document_tree returns JSON with nested children instead of the flat node store.
#[derive(JsonSchema)]
#[allow(dead_code)]
struct PageList {
    active_page: String,
    pages: Vec<PageSummary>,
}
#[derive(JsonSchema)]
#[allow(dead_code)]
struct PageSummary {
    id: String,
    name: String,
    background: Option<String>,
    guides: Vec<RulerGuide>,
    mode_overrides: std::collections::BTreeMap<String, String>,
    root_count: usize,
    node_count: usize,
}
#[derive(JsonSchema)]
#[allow(dead_code)]
struct DocumentTree {
    active_page: String,
    pages: Vec<PageSummary>,
    id: String,
    name: String,
    version: u32,
    rev: u64,
    children: Vec<serde_json::Map<String, Value>>,
}

#[derive(Deserialize, JsonSchema)]
struct SnapRequest {
    page: Option<String>,
    ids: Vec<String>,
    delta: Point,
    handle: Option<Handle>,
    zoom: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
struct CopyRequest {
    ids: Vec<String>,
}

#[derive(Serialize, JsonSchema)]
struct Copied {
    fragment: String,
}

#[derive(Deserialize, JsonSchema)]
struct NodeRequest {
    id: String,
}

#[derive(Serialize, JsonSchema)]
struct TextRuns {
    id: String,
    rev: u64,
    content: String,
    runs: Vec<TextSpan>,
}

#[derive(Serialize, JsonSchema)]
struct Nodes {
    nodes: Vec<NodeInfo>,
}

#[derive(Deserialize, JsonSchema)]
struct Batch {
    commands: Vec<Command>,
    expected_rev: Option<u64>,
    label: Option<String>,
}

#[derive(Serialize, JsonSchema)]
struct Editor {
    rev: u64,
    seq: u64,
    #[serde(flatten)]
    state: EditorState,
    history: History,
    meta: DocMeta,
}

#[derive(Deserialize, JsonSchema)]
struct Since {
    since_seq: u64,
}

#[derive(Deserialize, JsonSchema)]
struct HitRequest {
    x: f64,
    y: f64,
    space: Space,
    #[serde(default)]
    deep: bool,
}

#[derive(Serialize, JsonSchema)]
struct HitResult {
    hit: Option<Hit>,
}

#[derive(Deserialize, JsonSchema)]
struct Input {
    events: Vec<InputEvent>,
}

#[derive(Deserialize, JsonSchema)]
struct Export {
    page: Option<String>,
    region: Region,
    /// Pixels per point.
    scale: f64,
    /// RGBA bytes. Defaults to the workspace colour for viewport, transparent for crops.
    background: Option<[u8; 4]>,
    path: Option<PathBuf>,
}

#[derive(Deserialize, JsonSchema)]
struct SvgExport {
    page: Option<String>,
    region: Option<Region>,
    #[serde(default)]
    outline_text: bool,
    path: Option<PathBuf>,
}

#[derive(Serialize, JsonSchema)]
struct ImageInfo {
    width: u32,
    height: u32,
    rev: u64,
}

#[derive(Deserialize, JsonSchema)]
struct Save {
    path: Option<PathBuf>,
}

#[derive(Deserialize, JsonSchema)]
struct Open {
    path: PathBuf,
}

struct Connection {
    session: Arc<Session>,
    client: String,
    kind: AgentKind,
}

impl Drop for Connection {
    fn drop(&mut self) {
        if self.kind == AgentKind::External {
            self.session.forget(&self.client);
        }
    }
}

#[derive(Clone)]
pub(super) struct Agent {
    connection: Arc<Connection>,
    exporter: Arc<Mutex<Offscreen>>,
}

impl Agent {
    pub(super) fn new(
        session: Arc<Session>,
        exporter: Arc<Mutex<Offscreen>>,
        client: String,
        kind: AgentKind,
    ) -> Self {
        Self {
            connection: Arc::new(Connection {
                session,
                client,
                kind,
            }),
            exporter,
        }
    }

    async fn apply(
        &self,
        commands: Vec<Command>,
        rev: Option<u64>,
        label: Option<String>,
    ) -> CallToolResult {
        if self.connection.kind == AgentKind::Acp
            && let Some(index) = commands.iter().position(|cmd| {
                matches!(
                    cmd,
                    Command::Save { .. } | Command::Open { .. } | Command::NewDocument
                )
            })
        {
            return user_only(index);
        }
        self.run(move |c| {
            c.session.dispatch_labeled(
                Origin::Agent {
                    client: c.client.clone(),
                },
                commands,
                rev,
                label,
            )
        })
        .await
    }

    async fn run<T: Serialize>(
        &self,
        op: impl FnOnce(&Connection) -> Result<T, DispatchError> + Send + 'static,
    ) -> CallToolResult {
        let connection = self.connection.clone();
        // Open/save and text layout may block. Keep the socket reactor free.
        tokio::task::spawn_blocking(move || match op(&connection) {
            Ok(ok) => CallToolResult::structured(json!(ok)),
            Err(err) => tool_error(json!(err)),
        })
        .await
        .unwrap_or_else(|err| failure("internal", err))
    }
}

// Clients validate any structuredContent against the success schema, even on errors.
fn tool_error(error: Value) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(
        json!({"error": error}).to_string(),
    )])
}

fn user_only(index: usize) -> CallToolResult {
    tool_error(json!(DispatchError {
        index,
        kind: ErrorKind::UserOnly,
        message: "File and document lifecycle actions are the user's. Ask the user.".into(),
    }))
}

fn failure(kind: &str, message: impl std::fmt::Display) -> CallToolResult {
    tool_error(json!({"kind": kind, "message": message.to_string()}))
}

#[tool_handler(name = "kyanbasu")]
impl ServerHandler for Agent {
    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, rmcp::ErrorData> {
        // Reject panel filesystem requests even if the rest of the arguments cannot decode.
        if self.connection.kind == AgentKind::Acp
            && (request.name == "export_batch"
                || (matches!(request.name.as_ref(), "import_svg" | "export_svg")
                    && request.arguments.as_ref().is_some_and(|args| args.get("path").is_some_and(|v| !v.is_null()))))
        {
            return Ok(user_only(0).into());
        }
        let call = ToolCallContext::new(self, request, context);
        let response = Self::tool_router().call(call).await?;
        // rmcp 3.16 turns Parameters decoding failures into plain text before the handler runs.
        if let CallToolResponse::Complete(result) = &response
            && result.is_error == Some(true)
            && let Some(text) = result.content.first().and_then(|block| block.as_text())
            && text.text.starts_with("failed to deserialize parameters:")
        {
            return Ok(failure("invalid_arguments", &text.text).into());
        }
        Ok(response)
    }
}

/// Check the registered MCP routes before approving a panel tool by name.
pub fn has_tool(name: &str) -> bool {
    Agent::tool_router().has_route(name)
}

#[tool_router]
impl Agent {
    /// Call begin_work before any write. Reads never need control. After stopped_by_user,
    /// stop and wait for the user's instruction before calling begin_work again.
    /// In the panel, this only checks control granted by the user's message.
    #[tool(output_schema = schema_for_output::<Controller>())]
    async fn begin_work(&self, context: RequestContext<RoleServer>) -> CallToolResult {
        if self.connection.kind == AgentKind::Acp {
            let snapshot = self.connection.session.snapshot();
            let control = &snapshot.state.control;
            return if matches!(control, Controller::Agent(a) if a.id == self.connection.client) {
                CallToolResult::structured(json!(control))
            } else {
                failure(
                    "not_in_control",
                    "Control is granted when the user sends a message in the Kyanbasu panel.",
                )
            };
        }
        let Some(peer) = context.peer.peer_info() else {
            return failure("internal", "missing MCP client information");
        };
        self.run(move |c| {
            c.session.acquire(AgentRef {
                id: c.client.clone(),
                name: peer.client_info.name.clone(),
                kind: AgentKind::External,
            })
        })
        .await
    }

    /// External clients return control and cancel any unfinished gesture. In the panel
    /// the turn ends control automatically and this call has no effect. After
    /// stopped_by_user, stop and wait for the user's instruction.
    #[tool(output_schema = schema_for_output::<Controller>())]
    async fn end_work(&self) -> CallToolResult {
        if self.connection.kind == AgentKind::Acp {
            return CallToolResult::structured(json!(
                self.connection.session.snapshot().state.control
            ));
        }
        self.run(|c| c.session.release(&c.client)).await
    }

    /// List pages in document order without switching the editor.
    #[tool(output_schema = schema_for_output::<PageList>())]
    fn list_pages(&self) -> CallToolResult {
        CallToolResult::structured(self.connection.session.snapshot().list_pages())
    }

    /// Read a component set's axes, default main ID and exposed properties.
    #[tool(output_schema = schema_for_output::<kyanbasu_core::ComponentSetDef>())]
    fn get_component_set(&self, Parameters(p): Parameters<NodeRequest>) -> CallToolResult {
        let snapshot = self.connection.session.snapshot();
        let Some(node) = snapshot.document.nodes.get(&p.id) else {
            return failure("not_found", format!("Node not found: {}", p.id));
        };
        match &node.kind {
            NodeKind::Frame { component_set: Some(set), .. } => CallToolResult::structured(json!(set)),
            _ => tool_error(json!({
                "kind": ErrorKind::Validation { path: "component_set".into() },
                "message": "expected a component set"
            })),
        }
    }

    /// Read all variable collections, modes and authored values without taking control.
    #[tool(output_schema = schema_for_output::<VariableStore>())]
    fn get_variables(&self) -> CallToolResult {
        CallToolResult::structured(json!(self.connection.session.snapshot().document.variables))
    }

    /// Read the document tree and current revision. Depth 1 returns root nodes.
    #[tool(output_schema = schema_for_output::<DocumentTree>())]
    fn get_document(&self, Parameters(p): Parameters<DocumentRequest>) -> CallToolResult {
        let snapshot = self.connection.session.snapshot();
        match snapshot.page_tree(p.page.as_deref(), p.depth) {
            Ok(tree) => CallToolResult::structured(tree),
            Err(err) => tool_error(json!(err)),
        }
    }

    /// Search in document order with world-space bounds and text metrics.
    #[tool(output_schema = schema_for_output::<Nodes>())]
    fn query_nodes(&self, Parameters(filter): Parameters<NodeFilter>) -> CallToolResult {
        match self.connection.session.query_pages(filter) {
            Ok(nodes) => CallToolResult::structured(json!(Nodes { nodes })),
            Err(err) => tool_error(json!(err)),
        }
    }

    /// Preview a world-space move or resize with snapping. Leaves the editor unchanged.
    #[tool(output_schema = schema_for_output::<SnapResult>())]
    async fn query_snap(&self, Parameters(p): Parameters<SnapRequest>) -> CallToolResult {
        self.run(move |c| {
            let snapshot = c.session.page_snapshot(p.page.as_deref())?;
            snapshot.query_snap(&p.ids, p.delta, p.handle, p.zoom)
        })
        .await
    }

    /// Copy a selection to a portable KYAN/1 fragment without touching the system clipboard.
    #[tool(output_schema = schema_for_output::<Copied>())]
    fn copy_nodes(&self, Parameters(p): Parameters<CopyRequest>) -> CallToolResult {
        match self.connection.session.copy_nodes(&p.ids) {
            Ok(fragment) => CallToolResult::structured(json!(Copied { fragment })),
            Err(err) => tool_error(json!(err)),
        }
    }

    /// Inspect a node by stable ID, including world bounds and text metrics.
    #[tool(output_schema = schema_for_output::<NodeInfo>())]
    fn get_node(&self, Parameters(p): Parameters<NodeRequest>) -> CallToolResult {
        match self.connection.session.node(&p.id) {
            Some(node) => CallToolResult::structured(json!(node)),
            None => failure("not_found", format!("Node not found: {}", p.id)),
        }
    }

    /// Read resolved text styles over half-open Unicode scalar ranges, including
    /// unformatted gaps. Color is inherited from the node's fills when absent.
    #[tool(output_schema = schema_for_output::<TextRuns>())]
    fn get_text_runs(&self, Parameters(p): Parameters<NodeRequest>) -> CallToolResult {
        let snapshot = self.connection.session.snapshot();
        let Some(node) = snapshot.document.nodes.get(&p.id) else {
            return failure("not_found", format!("Node not found: {}", p.id));
        };
        let NodeKind::Text {
            content, font_family, font_size, font_weight, letter_spacing, line_height,
            italic, underline, strikethrough, spans, ..
        } = &node.kind else {
            return tool_error(json!(DispatchError {
                index: 0,
                kind: ErrorKind::Validation { path: "id".into() },
                message: "Expected a text node".into(),
            }));
        };
        let base = TextSpanStyle {
            font_family: Some(font_family.clone()),
            font_size: Some(*font_size),
            font_weight: Some(*font_weight),
            letter_spacing: Some(*letter_spacing),
            line_height: *line_height,
            italic: Some(*italic),
            underline: Some(*underline),
            strikethrough: Some(*strikethrough),
            color: match node.fills.last() {
                Some(Paint::Solid { color }) => Some(color.clone()),
                _ => None,
            },
        };
        let mut runs = Vec::new();
        let mut start = 0;
        for span in spans {
            if start < span.start {
                runs.push(TextSpan { start, end: span.start, style: base.clone() });
            }
            let mut style = base.clone();
            style.overlay(&span.style);
            runs.push(TextSpan { start: span.start, end: span.end, style });
            start = span.end;
        }
        let end = content.chars().count();
        if start < end {
            runs.push(TextSpan { start, end, style: base });
        }
        CallToolResult::structured(json!(TextRuns {
            id: p.id, rev: snapshot.rev, content: content.clone(), runs,
        }))
    }

    /// Call begin_work first. Apply an atomic command batch. Use expected_rev to reject stale writes.
    #[tool(output_schema = schema_for_output::<DispatchOk>())]
    async fn dispatch(&self, Parameters(p): Parameters<Batch>) -> CallToolResult {
        self.apply(p.commands, p.expected_rev, p.label).await
    }

    /// Call begin_work first. Create a rectangle from PNG or JPEG data or a local path.
    #[tool(output_schema = schema_for_output::<ImportedImage>())]
    async fn import_image(&self, Parameters(p): Parameters<ImportImage>) -> CallToolResult {
        if self.connection.kind == AgentKind::Acp && p.path.is_some() {
            return user_only(0);
        }
        self.run(move |c| {
            let mut ticket = c.session.image_ticket(
                Origin::Agent {
                    client: c.client.clone(),
                },
                p,
                None,
            )?;
            let prepared = ticket.prepare()?;
            c.session.commit_prepared_image(ticket, prepared)
        })
        .await
    }

    /// Import editable SVG XML in one transaction. Panel clients must supply data.
    #[tool(output_schema = schema_for_output::<ImportedSvg>())]
    async fn import_svg(&self, Parameters(p): Parameters<ImportSvg>) -> CallToolResult {
        if self.connection.kind == AgentKind::Acp && p.path.is_some() {
            return user_only(0);
        }
        self.run(move |c| c.session.import_svg(Origin::Agent { client: c.client.clone() }, p)).await
    }

    /// Export node presets at one revision. External controller only.
    #[tool(output_schema = schema_for_output::<BatchResult>())]
    async fn export_batch(&self, Parameters(p): Parameters<ExportBatch>) -> CallToolResult {
        let mut renderer = self.exporter.clone().lock_owned().await;
        self.run(move |c| crate::batch::export_batch(&c.session, &c.session.snapshot(), Some(&c.client), p, &mut renderer)).await
    }

    /// Export the page or a region to SVG. Only external controllers can write a path.
    #[tool(output_schema = schema_for_output::<ExportedSvg>())]
    async fn export_svg(&self, Parameters(p): Parameters<SvgExport>) -> CallToolResult {
        if self.connection.kind == AgentKind::Acp && p.path.is_some() {
            return user_only(0);
        }
        self.run(move |c| {
            use kyanbasu_core::Rect;
            if p.path.is_some() {
                c.session.check_agent(&c.client)?;
            }
            let s = c.session.page_snapshot(p.page.as_deref())?;
            let invalid = || DispatchError {
                index: 0, kind: ErrorKind::Validation { path: "svg.region".into() },
                message: "invalid node or padding".into(),
            };
            let (rect, node) = match p.region {
                None => (None, None),
                Some(Region::Node { id, padding }) => {
                    if padding < 0. || !padding.is_finite() { return Err(invalid()); }
                    let r = s.visual_bounds(&id).ok_or_else(invalid)?;
                    (Some(Rect { x: r.x-padding, y: r.y-padding, width: r.width+2.*padding,
                        height: r.height+2.*padding }), Some(id))
                }
                Some(Region::Rect { x, y, width, height }) => (Some(Rect { x, y, width, height }), None),
                Some(Region::Viewport) => {
                    let origin = s.camera.view_to_world(Point { x: 0., y: 0. });
                    (Some(Rect { x: origin.x, y: origin.y, width: s.viewport.width/s.camera.zoom,
                        height: s.viewport.height/s.camera.zoom }), None)
                }
            };
            let mut provider = kyanbasu_render::SvgOutlines::new(c.session.fonts());
            let result = write_svg_xml(&s, rect, node.as_deref(), p.outline_text, &mut provider)?;
            if let Some(path) = p.path {
                c.session.write_svg(&c.client, &path, &result.svg)?;
            }
            Ok(result)
        }).await
    }

    /// Call begin_work first. Undo the most recent document edit.
    #[tool(output_schema = schema_for_output::<DispatchOk>())]
    async fn undo(&self) -> CallToolResult {
        self.apply(vec![Command::Undo], None, None).await
    }

    /// Call begin_work first. Redo the last undone edit.
    #[tool(output_schema = schema_for_output::<DispatchOk>())]
    async fn redo(&self) -> CallToolResult {
        self.apply(vec![Command::Redo], None, None).await
    }

    /// Read control, selection, tool, camera, view options, gesture, history and file state at one revision.
    #[tool]
    fn get_editor_state(&self) -> Json<Editor> {
        let s = self.connection.session.snapshot();
        Json(Editor {
            rev: s.rev,
            seq: s.seq,
            state: s.state.clone(),
            history: s.history.clone(),
            meta: s.meta.clone(),
        })
    }

    /// Read changes after since_seq. Refresh the document on resync_required.
    #[tool]
    fn get_changes(&self, Parameters(p): Parameters<Since>) -> Json<Changes> {
        Json(self.connection.session.changes_since(p.since_seq))
    }

    /// Find the topmost editable node or resize handle at a view or world point.
    #[tool]
    fn hit_test(&self, Parameters(p): Parameters<HitRequest>) -> Json<HitResult> {
        Json(HitResult {
            hit: self
                .connection
                .session
                .hit_test_with_deep(Point { x: p.x, y: p.y }, p.space, p.deep),
        })
    }

    /// Call begin_work first. Send a sequence of editor input events in view points.
    #[tool(output_schema = schema_for_output::<DispatchOk>())]
    async fn simulate_input(&self, Parameters(p): Parameters<Input>) -> CallToolResult {
        self.apply(
            p.events
                .into_iter()
                .map(|event| Command::Input { event })
                .collect(),
            None,
            None,
        )
        .await
    }

    /// Render a viewport, node subtree or world rectangle without editor overlays.
    /// Only external clients can write to a path, after begin_work. Omit path in the panel.
    #[tool(output_schema = schema_for_output::<ImageInfo>())]
    async fn export_png(&self, Parameters(p): Parameters<Export>) -> CallToolResult {
        if p.path.is_some() && self.connection.kind == AgentKind::Acp {
            return user_only(0);
        }
        let session = self.connection.session.clone();
        let client = self.connection.client.clone();
        if p.path.is_some()
            && let Err(err) = session.check_agent(&client)
        {
            return tool_error(json!(err));
        }
        // The socket is available before AppKit publishes its first canvas layout.
        // Subscribe before rechecking so a layout during startup cannot be missed.
        let has_viewport = || {
            let size = session.snapshot().viewport;
            size.width > 0. && size.height > 0.
        };
        if matches!(p.region, Region::Viewport) && !has_viewport() {
            let mut changes = session.subscribe();
            let ready = async {
                while !has_viewport() {
                    changes.recv().await?;
                }
                Some(())
            };
            if !matches!(
                tokio::time::timeout(Duration::from_secs(5), ready).await,
                Ok(Some(()))
            ) {
                return failure("export", "timed out waiting for the first canvas layout");
            }
        }
        let mut exporter = self.exporter.clone().lock_owned().await;
        tokio::task::spawn_blocking(move || {
            let snapshot = match session.page_snapshot(p.page.as_deref()) {
                Ok(snapshot) => snapshot,
                Err(err) => return tool_error(json!(err)),
            };
            let image = match exporter.render_png(&snapshot, p.region, p.scale, p.background) {
                Ok(image) => image,
                Err(err) => return failure("export", err),
            };
            drop(exporter);
            if let Some(path) = p.path
                && let Err(err) = session.write_export(&client, &path, &image.bytes)
            {
                return tool_error(json!(err));
            }
            let mut result = CallToolResult::structured(json!(ImageInfo {
                width: image.width,
                height: image.height,
                rev: snapshot.rev,
            }));
            result.content.push(ContentBlock::image(
                BASE64_STANDARD.encode(image.bytes),
                "image/png",
            ));
            result
        })
        .await
        .unwrap_or_else(|err| failure("internal", err))
    }

    /// External clients only. Call begin_work first. Save the document to a .kyan file or its existing path.
    #[tool(output_schema = schema_for_output::<DispatchOk>())]
    async fn save(&self, Parameters(p): Parameters<Save>) -> CallToolResult {
        self.apply(vec![Command::Save { path: p.path }], None, None)
            .await
    }

    /// External clients only. Call begin_work first. Open a .kyan file, replacing the current document.
    #[tool(output_schema = schema_for_output::<DispatchOk>())]
    async fn open(&self, Parameters(p): Parameters<Open>) -> CallToolResult {
        self.apply(vec![Command::Open { path: p.path }], None, None)
            .await
    }
}
