use super::{session, test_host};
use kyanbasu_acp::{Agent, Handle};
use kyanbasu_core::{
    AgentKind, AgentRef, Command, Controller, DispatchError, ErrorKind, ImportImage, Origin,
    RenderSnapshot,
};
use nsh_core::{
    JsonValue,
    file_dialog::{FileFilter, OpenDialog, SaveDialog},
    prelude::*,
};
use std::sync::Arc;

fn panel() -> Result<&'static Handle, String> {
    kyanbasu_acp::start(session().clone())
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct Control {
    pub owner: String,
    pub agent_id: Option<String>,
    pub agent_name: Option<String>,
    pub kind: Option<String>,
}

fn control(owner: &Controller) -> Control {
    match owner {
        Controller::User => Control {
            owner: "user".into(),
            ..Default::default()
        },
        Controller::Agent(a) => Control {
            owner: "agent".into(),
            agent_id: Some(a.id.clone()),
            agent_name: Some(a.name.clone()),
            kind: Some(
                match a.kind {
                    AgentKind::Acp => "acp",
                    AgentKind::External => "external",
                }
                .into(),
            ),
        },
    }
}

#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct PageInfo {
    pub id: String,
    pub name: String,
    pub background: Option<String>,
    pub modes: JsonValue,
}

#[derive(Default, Clone, Debug, PartialEq, JsObject)]
pub struct Variables {
    pub store: JsonValue,
}

#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct MainComponent {
    pub default_variant: Option<String>,
    pub parent: Option<String>,
    pub definition: JsonValue,
    pub page: String,
    pub id: String,
    pub name: String,
}

fn set_def(kind: &kyanbasu_core::NodeKind) -> Option<&kyanbasu_core::ComponentSetDef> {
    if let kyanbasu_core::NodeKind::Frame { component_set, .. } = kind {
        return component_set.as_ref();
    }
    None
}

fn is_main(kind: &kyanbasu_core::NodeKind) -> bool {
    matches!(kind, kyanbasu_core::NodeKind::Frame { component: Some(_), .. })
}

#[derive(Clone, Debug, PartialEq, JsObject)]
pub struct Layer {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub depth: usize,
    pub expanded: bool,
    pub visible: bool,
    pub locked: bool,
    pub parent: Option<String>,
    pub index: usize,
    pub count: usize,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct History {
    pub can_undo: bool,
    pub can_redo: bool,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct InlineInput {
    pub rev: u64,
    pub composing: bool,
    pub anchor: f64,
    pub caret: f64,
    pub id: String,
    pub value: String,
    pub start: f64,
    pub end: f64,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct ToolCamera {
    pub snapping: bool,
    pub smart_guides: bool,
    pub snap_grids: bool,
    pub show_rulers: bool,
    pub show_layout_grids: bool,

    pub tool: String,
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, Default, PartialEq, JsObject)]
pub struct DocMeta {
    pub name: String,
    pub path: Option<String>,
    pub dirty: bool,
    pub generation: u64,
}

fn publish<T: Default + PartialEq + 'static>(next: T) {
    let signal = global::<T>();
    if signal.with_untracked(|old| old != &next) {
        signal.set(next);
    }
}

// Selection has its own signal. Geometry and paint edits must not allocate a
// fresh tree (or even serialize rows) for each pointer move.
fn tree_changed(old: &RenderSnapshot, new: &RenderSnapshot) -> bool {
    if old.state.active_page != new.state.active_page || old.state.expanded != new.state.expanded {
        return true;
    }
    let (a, b) = (&old.document, &new.document);
    !Arc::ptr_eq(a, b)
        && (a.pages != b.pages
            || a.nodes.len() != b.nodes.len()
            || b.nodes.iter().any(|(id, n)| {
                a.nodes.get(id).is_none_or(|o| {
                    !Arc::ptr_eq(o, n)
                        && (o.name != n.name
                            || o.visible != n.visible
                            || o.locked != n.locked
                            || is_main(&o.kind) != is_main(&n.kind)
                            || (is_main(&n.kind) && o.kind != n.kind)
                            || set_def(&o.kind) != set_def(&n.kind)
                            || o.kind.tag() != n.kind.tag()
                            || o.kind.children() != n.kind.children())
                })
            }))
}

fn layers(s: &RenderSnapshot) -> Vec<Layer> {
    // layer_rows traverses each sibling list in reverse paint order.
    let mut remaining = vec![s.active_page().roots.len()];
    s.layer_rows()
        .into_iter()
        .map(|r| {
            let n = &s.document.nodes[&r.id];
            let count = n.parent.as_ref().map_or(s.active_page().roots.len(), |p| {
                s.document.nodes[p].kind.children().len()
            });
            remaining.truncate(r.depth + 1);
            remaining[r.depth] -= 1;
            let index = remaining[r.depth];
            remaining.push(n.kind.children().len());
            Layer {
                id: r.id,
                name: r.name,
                kind: if set_def(&n.kind).is_some() {
                    "componentSet".into()
                } else if is_main(&n.kind) {
                    "component".into()
                } else {
                    format!("{:?}", r.kind).to_lowercase()
                },
                depth: r.depth,
                expanded: r.expanded,
                visible: r.visible,
                locked: r.locked,
                parent: n.parent.clone(),
                index,
                count,
            }
        })
        .collect()
}

fn refresh(old: Option<&RenderSnapshot>, s: &RenderSnapshot) {
    if old.is_none_or(|o| o.state.control != s.state.control) {
        publish(control(&s.state.control));
    }
    let switched = old.is_none_or(|o| o.state.active_page != s.state.active_page);
    if old.is_none_or(|o| !Arc::ptr_eq(&o.document.variables, &s.document.variables)) {
        publish(Variables { store: serde_json::json!(&*s.document.variables) });
    }
    if switched {
        publish(s.state.active_page.clone());
    }
    if old.is_none_or(|o| !Arc::ptr_eq(&o.document, &s.document) && o.document.pages != s.document.pages) {
        publish(s.document.pages.iter().map(|p| PageInfo {
            id: p.id.clone(),
            name: p.name.clone(),
            background: p.background.clone(),
            modes: serde_json::json!(p.mode_overrides),
        }).collect::<Vec<_>>());
    }
    if old.is_none_or(|o| tree_changed(o, s)) {
        publish(layers(s));
        // Include definitions under collapsed ancestors too.
        let mut mains: Vec<_> = s.document.nodes.values()
            .filter(|n| is_main(&n.kind) || set_def(&n.kind).is_some())
            .map(|n| MainComponent {
                parent: n.parent.clone(),
                default_variant: set_def(&n.kind).map(|set| set.default_variant.clone()),
                definition: match &n.kind {
                    kyanbasu_core::NodeKind::Frame { component: Some(main), .. } => serde_json::json!(main),
                    _ => serde_json::json!(set_def(&n.kind)),
                },
                id: n.id.clone(),
                name: n.name.clone(),
                page: s.document.node_page(&n.id).expect("attached main").into(),
            })
            .collect();
        mains.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
        publish(mains);
    }
    publish(s.state.selection.clone());
    if switched || old.is_none_or(|o| o.rev != s.rev || o.state.selection != s.state.selection) {
        publish(
            s.inspector()
                .into_iter()
                .map(|n| serde_json::json!(n))
                .collect::<Vec<_>>(),
        );
    }
    let mut input = InlineInput::default();
    if let (Controller::User, Some(edit), Some(g)) =
        (&s.state.control, &s.state.text_edit, &s.overlay.text_edit)
        && let kyanbasu_core::NodeKind::Text { content, .. } = &s.document.nodes[&edit.node].kind
    {
        let p = s.camera.world_to_view(g.transform.apply(kyanbasu_core::Point {
            x: g.caret.x,
            y: g.caret.y,
        }));
        let offset = |i| content.chars().take(i).map(char::len_utf16).sum::<usize>() as f64;
        input = InlineInput {
            rev: s.rev,
            composing: edit.composition.is_some(),
            anchor: edit.anchor as f64,
            caret: edit.caret as f64,
            id: edit.node.clone(),
            value: content.clone(),
            start: offset(edit.anchor),
            end: offset(edit.caret),
            x: p.x,
            y: p.y,
        };
    }
    publish(input);
    publish(History {
        can_undo: s.history.can_undo,
        can_redo: s.history.can_redo,
    });
    publish(ToolCamera {
        snapping: s.state.view_options.snapping,
        smart_guides: s.state.view_options.smart_guides,
        snap_grids: s.state.view_options.snap_grids,
        show_rulers: s.state.view_options.show_rulers,
        show_layout_grids: s.state.view_options.show_layout_grids,

        tool: format!("{:?}", s.state.tool).to_lowercase(),
        x: s.camera.x,
        y: s.camera.y,
        zoom: s.camera.zoom,
        width: s.state.viewport.width,
        height: s.state.viewport.height,
    });
    publish(DocMeta {
        name: s.meta.name.clone(),
        path: s
            .meta
            .path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned()),
        dirty: s.meta.dirty,
        generation: s.meta.generation,
    });
}

fn decode(commands: JsonValue) -> Result<Vec<Command>, DispatchError> {
    let invalid = |index, message| DispatchError {
        index,
        kind: ErrorKind::Validation {
            path: format!("commands[{index}]"),
        },
        message,
    };
    let JsonValue::Array(batch) = commands else {
        return Err(invalid(0, "Expected an array of commands".into()));
    };
    batch
        .into_iter()
        .enumerate()
        .map(|(i, value)| serde_json::from_value(value).map_err(|e| invalid(i, e.to_string())))
        .collect()
}

/// The editor's native interface.
#[module]
pub struct Kyanbasu;

#[module]
impl Kyanbasu {
    /// Apply one atomic command batch and return DispatchOk or DispatchError.
    pub fn dispatch(commands: JsonValue) -> Result<JsonValue, String> {
        match decode(commands).and_then(|batch| session().dispatch(Origin::Ui, batch, None)) {
            Ok(ok) => serde_json::to_value(ok),
            Err(err) => serde_json::to_value(err),
        }
        .map_err(|e| e.to_string())
    }

    /// Subscribe before reading the initial snapshot. Stop when this mount ends.
    pub fn start(_cx: &mut ModuleCx) -> Stop {
        let mut rx = session().subscribe();
        let mut current = session().snapshot();
        refresh(None, &current);
        let task = spawn(async move {
            while let Some(change) = rx.recv().await {
                if change.seq <= current.seq {
                    continue;
                }
                let next = session().snapshot();
                refresh(Some(&current), &next);
                current = next;
            }
        });
        let panel_task = spawn(async {
            if let Ok(handle) = panel() {
                let mut rx = handle.subscribe();
                rx.mark_changed();
                while rx.changed().await.is_ok() {
                    let snapshot = serde_json::json!(&*rx.borrow_and_update());
                    publish(snapshot);
                }
            }
        });
        Stop::new(move || {
            task.cancel();
            panel_task.cancel();
        })
    }

    /// Current controller and, during agent work, its identity.
    pub fn control(_cx: &mut ModuleCx) -> Signal<Control> {
        publish(control(&session().snapshot().state.control));
        global()
    }

    /// Rust-owned ACP conversation and turn status.
    pub fn agent_panel(_cx: &mut ModuleCx) -> Signal<JsonValue> {
        if let Ok(handle) = panel() {
            handle.remount();
            let snapshot = serde_json::json!(&*handle.subscribe().borrow());
            publish(snapshot);
        }
        global()
    }

    /// Reserve an idle turn. False leaves the draft in the composer.
    pub fn agent_send(text: String) -> Result<bool, String> {
        if test_host() {
            return Err("Agent server unavailable in tests".into());
        }
        Ok(matches!(session().snapshot().state.control, Controller::User) && panel()?.send(text))
    }

    /// Return control immediately and cancel any active ACP turn.
    pub fn stop() {
        // Handle::stop calls Session::revoke synchronously under the acquire lock.
        match panel() {
            Ok(handle) => handle.stop(),
            Err(_) => {
                session().revoke();
            }
        }
    }

    /// Answer a pending request with one of its offered option IDs.
    pub fn agent_respond(id: String, option_id: String) -> Result<bool, String> {
        Ok(panel()?.respond(&id, &option_id))
    }

    /// Switch agents while idle, clearing the previous conversation.
    pub fn agent_select(agent: String) -> Result<bool, String> {
        Ok(panel()?.select(match agent.as_str() {
            "claude" => Agent::Claude,
            "codex" => Agent::Codex,
            _ => return Err("Unknown agent".into()),
        }))
    }

    /// Tear down ACP when the application quits.
    pub fn agent_shutdown() {
        if let Ok(handle) = panel() {
            handle.shutdown();
        }
    }

    /// Simulate an external controller in the nsh test host only.
    pub fn test_acquire(name: String) -> bool {
        test_host()
            && session()
                .acquire(AgentRef {
                    id: format!("test-{name}"),
                    name,
                    kind: AgentKind::External,
                })
                .is_ok()
    }

    /// Ordered page metadata without the layer trees.
    pub fn pages(_cx: &mut ModuleCx) -> Signal<Vec<PageInfo>> {
        global()
    }
    /// Page currently shown on the canvas.
    pub fn active_page(_cx: &mut ModuleCx) -> Signal<String> {
        global()
    }
    /// Visible tree in front-to-back order.
    pub fn layers(_cx: &mut ModuleCx) -> Signal<Vec<Layer>> {
        global()
    }
    /// Collections, modes and typed variable values.
    pub fn variables(_cx: &mut ModuleCx) -> Signal<Variables> {
        global()
    }
    /// All main components, independent of layer expansion.
    pub fn components(_cx: &mut ModuleCx) -> Signal<Vec<MainComponent>> {
        global()
    }
    /// Selected node IDs.
    pub fn selection(_cx: &mut ModuleCx) -> Signal<Vec<String>> {
        global()
    }
    /// Selected nodes with their geometry and paint properties.
    pub fn inspector(_cx: &mut ModuleCx) -> Signal<Vec<JsonValue>> {
        global()
    }
    /// Available history operations.
    pub fn history(_cx: &mut ModuleCx) -> Signal<History> {
        global()
    }
    /// Active user text sink and view-space caret.
    pub fn inline_input(_cx: &mut ModuleCx) -> Signal<InlineInput> {
        global()
    }

    /// Ignore late focus/selection callbacks after teardown or a control transfer.
    pub fn text_input(id: String, event: JsonValue) -> bool {
        let s = session().snapshot();
        let Some(edit) = &s.state.text_edit else { return false };
        if edit.node != id || s.state.control != Controller::User { return false; }
        let kyanbasu_core::NodeKind::Text { content, .. } = &s.document.nodes[&id].kind else { return false };
        let command = if let Some(value) = event["value"].as_str() {
            // Keep the caret beside an insertion even before the host reports its selection.
            let start = content.chars().zip(value.chars())
                .take(edit.anchor.min(edit.caret)).take_while(|(a, b)| a == b).count();
            let old_len = content.chars().count();
            let new_len = value.chars().count();
            let suffix = content.chars().rev().zip(value.chars().rev())
                .take((old_len - edit.anchor.max(edit.caret)).min(new_len - start))
                .take_while(|(a, b)| a == b).count();
            Command::EditText {
                id, start, end: old_len - suffix,
                text: value.chars().skip(start).take(new_len - start - suffix).collect(),
            }
        } else if let Some(text) = event["text"].as_str() {
            Command::SetComposition {
                composition: (!text.is_empty()).then(|| kyanbasu_core::Composition {
                    text: text.into(), cursor: text.chars().count(),
                }),
            }
        } else if let (Some(a), Some(b)) = (event["start"].as_f64(), event["end"].as_f64()) {
            // Marked-text offsets cannot index the committed string.
            if edit.composition.is_some() { return false; }
            let scalar = |offset: f64| char::decode_utf16(content.encode_utf16().take(offset as usize)).count();
            Command::SetTextSelection { anchor: scalar(a), caret: scalar(b) }
        } else if let Some(commit) = event["commit"].as_bool() {
            Command::EndTextEdit { commit }
        } else {
            return false;
        };
        session().dispatch(Origin::Input, vec![command], Some(s.rev)).is_ok()
    }

    /// Active tool and camera in view points.
    pub fn tool_camera(_cx: &mut ModuleCx) -> Signal<ToolCamera> {
        global()
    }
    /// Current document and save status.
    pub fn doc_meta(_cx: &mut ModuleCx) -> Signal<DocMeta> {
        global()
    }

    /// Inspect a node at the latest committed session snapshot.
    pub fn node(id: String) -> Result<JsonValue, String> {
        serde_json::to_value(session().node(&id)).map_err(|e| e.to_string())
    }

    /// Synchronous because slider events can arrive before signal delivery.
    pub fn scrubbing() -> bool {
        session()
            .snapshot()
            .state
            .gesture
            .as_ref()
            .is_some_and(|g| g.origin == Origin::Ui && g.label == "Opacity")
    }

    /// The JS picker returns bytes, whereas Session::open needs an absolute path.
    pub async fn pick_open_path() -> Result<Option<String>, String> {
        pick_path(FileFilter::new("Kyanbasu", ["kyan"])).await
    }

    /// Choose editable SVG artwork.
    pub async fn pick_svg_path() -> Result<Option<String>, String> {
        pick_path(FileFilter::new("SVG", ["svg"])).await
    }

    /// Prepare XML off-thread, then dispatch against the original page and control epoch.
    pub async fn import_svg(input: JsonValue) -> Result<(), String> {
        let input = serde_json::from_value(input).map_err(|e| e.to_string())?;
        let mut ticket = session().svg_ticket(Origin::Ui, input).map_err(|e| e.message)?;
        blocking(move || {
            let prepared = ticket.prepare()?;
            session().commit_prepared_svg(ticket, prepared)
        }).await.map_err(|e| e.to_string())?.map(|_| ()).map_err(|e| e.message)
    }

    /// Save the active page as semantic SVG, even during agent control.
    pub async fn export_svg() -> Result<(), String> {
        let snapshot = session().snapshot();
        let Some(path) = pick_save_path(SaveDialog::new().file_name("Page.svg")
            .filter(FileFilter::new("SVG", ["svg"]))).await? else { return Ok(()) };
        blocking(move || {
            let mut outlines = kyanbasu_render::SvgOutlines::new(session().fonts());
            let svg = kyanbasu_core::svg::export_svg(&snapshot, None, None, false, &mut outlines)?;
            session().write_files(None, [Ok((path, svg.svg))])
        }).await.map_err(|e| e.to_string())?.map_err(|e| e.message)
    }

    /// Export presets for the inspected node into a user-chosen folder.
    pub async fn export_batch(id: String) -> Result<(), String> {
        use kyanbasu_agent::batch::{Batch, Job, export_batch};
        let before = session().snapshot();
        let Some(directory) = pick_paths(OpenDialog::folders()).await?.and_then(|p| p.into_iter().next())
            else { return Ok(()) };
        blocking(move || {
            if before.meta.generation != session().snapshot().meta.generation {
                return Err("Document changed".to_string());
            }
            let job = Job { page: Some(before.state.active_page.clone()), id, preset_ids: None };
            let mut renderer = kyanbasu_render::Offscreen::new(session().fonts());
            export_batch(session(), &before, None, Batch { jobs: vec![job], directory }, &mut renderer)
                .map(|_| ()).map_err(|e| e.message)
        }).await.map_err(|e| e.to_string())?
    }

    /// Pick a PNG or JPEG file, or return null on cancellation.
    pub async fn pick_image_path() -> Result<Option<String>, String> {
        if test_host() {
            let fixture = concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../crates/kyanbasu-core/tests/fixtures/quadrants.png"
            );
            return Ok(Some(fixture.into()));
        }
        pick_path(FileFilter::new("Images", ["png", "jpg", "jpeg"])).await
    }

    /// Capture the canvas selection and revision before writing the clipboard.
    pub fn copy_nodes(ids: Vec<String>) -> Result<JsonValue, String> {
        let snapshot = session().snapshot();
        if snapshot.state.selection != ids {
            return Err("Selection changed".into());
        }
        let fragment = session().copy_nodes(&ids).map_err(|e| e.message)?;
        Ok(serde_json::json!({"fragment":fragment,"rev":snapshot.rev.to_string()}))
    }

    /// Delete only the selection whose clipboard write succeeded.
    pub fn finish_cut(ids: Vec<String>, rev: String) -> Result<(), String> {
        session().finish_cut(ids, rev.parse().map_err(|_| "Invalid revision")?)
            .map_err(|e| e.message)
    }

    /// Resolve both the promoted hit and the paste anchor against one snapshot.
    pub fn canvas_target(x: f64, y: f64) -> JsonValue {
        let s = session().snapshot();
        let point = kyanbasu_core::Point { x, y };
        let hit = s.hit_test(point, kyanbasu_core::Space::View).map(|h| h.id);
        serde_json::json!({"hit":hit,"at":s.camera.view_to_world(point)})
    }

    /// Drop local files together at a world-space point.
    pub async fn drop_images(paths: Vec<String>, x: f64, y: f64) -> Result<(), String> {
        let ticket = session().image_ticket(Origin::Ui, ImportImage::default(), None)
            .map_err(|e| e.message)?;
        blocking(move || session().drop_images(ticket, paths.into_iter().map(Into::into).collect(),
            kyanbasu_core::Point { x, y }))
            .await.map_err(|e| e.to_string())?.map_err(|e| e.message)
    }

    /// Prepare embedded images off the UI thread and dispatch one edit.
    pub async fn paste_nodes(fragment: String, position: JsonValue) -> Result<(), String> {
        let at = serde_json::from_value(position).map_err(|e| e.to_string())?;
        let rev = session().snapshot().rev;
        blocking(move || {
            session().dispatch(Origin::Ui, vec![Command::PasteNodes {
                fragment, page: None, parent: None, at, offset: None,
            }], Some(rev))
        }).await.map_err(|e| e.to_string())?.map(|_| ()).map_err(|e| e.message)
    }

    /// Import a new image rectangle and return its node ID.
    pub async fn import_image(path: String) -> Result<String, String> {
        desktop_image(path, None, None).await.map(|result| result.node_id)
    }

    /// Paste a clipboard image at a world-space point.
    pub async fn import_image_at(path: String, x: f64, y: f64) -> Result<String, String> {
        desktop_image(path, None, Some((x, y))).await.map(|result| result.node_id)
    }

    /// Replace the selected fill in the same transaction that installs the blob.
    pub async fn load_image(path: String, ids: Vec<String>, index: u32) -> Result<String, String> {
        desktop_image(path, Some((ids, index as usize)), None).await.map(|result| result.image)
    }
}

async fn desktop_image(
    path: String,
    replace: Option<(Vec<String>, usize)>,
    at: Option<(f64, f64)>,
) -> Result<kyanbasu_core::ImportedImage, String> {
    let input = ImportImage {
        x: at.map(|p| p.0), y: at.map(|p| p.1),
        data: path.strip_prefix("data:image/png;base64,")
            .or_else(|| path.strip_prefix("data:image/jpeg;base64,")).map(str::to_owned),
        path: (!path.starts_with("data:")).then(|| path.into()),
        ..Default::default()
    };
    let mut ticket = session().image_ticket(Origin::Ui, input, replace).map_err(|err| err.message)?;
    blocking(move || {
        let prepared = ticket.prepare()?;
        session().commit_prepared_image(ticket, prepared)
    })
    .await
    .map_err(|err| err.to_string())?
    .map_err(|err| err.message)
}

async fn pick_path(filter: FileFilter) -> Result<Option<String>, String> {
    let paths = pick_paths(OpenDialog::files().filter(filter)).await?;
    paths
        .and_then(|p| p.into_iter().next())
        .map(|p| {
            p.into_os_string()
                .into_string()
                .map_err(|_| "Invalid UTF-8 path".into())
        })
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kyanbasu_core::{NodePatch, Session};
    use serde_json::json;

    #[test]
    fn movement_preserves_tree_but_rename_invalidates_it() {
        let session = Session::new();
        session
            .dispatch(Origin::Ui, super::super::demo(), None)
            .unwrap();
        let before = session.snapshot();
        let patch = |patch| {
            session
                .dispatch(
                    Origin::Ui,
                    vec![Command::UpdateNode { ignore_constraints: false,
                        id: "dusk".into(),
                        patch,
                    }],
                    None,
                )
                .unwrap()
        };
        patch(NodePatch {
            x: Some(99.),
            ..Default::default()
        });
        let moved = session.snapshot();
        assert!(!tree_changed(&before, &moved));
        patch(NodePatch {
            name: Some("Twilight".into()),
            ..Default::default()
        });
        assert!(tree_changed(&moved, &session.snapshot()));
    }

    #[test]
    fn invalid_batch_identifies_bad_command_before_dispatch() {
        let result =
            Kyanbasu::dispatch(json!([{"type":"set_tool","tool":"text"},{"type":"unknown"}]))
                .unwrap();
        assert_eq!(result["index"], 1);
        assert_eq!(result["kind"]["validation"]["path"], "commands[1]");
    }
}
