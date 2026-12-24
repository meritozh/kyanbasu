use crate::{
    history::{Entry, Version, changed},
    *,
};
use arc_swap::ArcSwap;
use parking_lot::Mutex;
use schemars::JsonSchema;
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

const LOG_SIZE: usize = 4096;
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Change {
    pub seq: u64,
    pub rev: u64,
    pub origin: Origin,
    pub label: String,
    pub changed_ids: Vec<NodeId>,
}
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Changes {
    pub seq: u64,
    pub resync_required: bool,
    pub changes: Vec<Change>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Document,
    Editor,
    History,
    Meta,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Changed {
    pub seq: u64,
    pub kinds: Vec<ChangeKind>,
}

fn no_active_gesture(index: usize) -> DispatchError {
    DispatchError::new(
        ErrorKind::NoActiveGesture,
        "no active gesture for this origin",
    )
    .at(index)
}

type Waker = dyn Fn() + Send + Sync;
pub struct Session {
    editor: Mutex<Editor>,
    published: ArcSwap<RenderSnapshot>,
    wakers: Mutex<HashMap<u64, Arc<Waker>>>,
    text: Mutex<Option<TextService>>,
    fonts: Arc<FontRegistry>,
    images: Arc<ImageStore>,
}
pub struct ImageTicket {
    origin: Origin,
    input: ImportImage,
    replace: Option<(Vec<NodeId>, usize)>,
    expected_page: PageId,
    expected_generation: u64,
    control_epoch: u64,
    expected_rev: u64,
}

impl ImageTicket {
    pub fn prepare(&mut self) -> ResultOf<PreparedImage> {
        use std::io::Read;
        // Bound the read even if the file grows. Dispatch rechecks control after decoding.
        let bytes = match (self.input.data.take(), self.input.path.take()) {
            (Some(text), None) => image_bytes(&text)?,
            (None, Some(path)) => {
                let mut bytes = Vec::new();
                std::fs::File::open(path)
                    .and_then(|file| {
                        file.take(MAX_IMAGE_BYTES as u64 + 1)
                            .read_to_end(&mut bytes)
                    })
                    .map_err(|e| DispatchError::new(ErrorKind::Io, e.to_string()))?;
                bytes
            }
            _ => {
                return Err(DispatchError::invalid(
                    "image",
                    "supply exactly one of data or path",
                ));
            }
        };
        ImageStore::prepare(bytes)
    }
}

enum PreparedFile {
    Clipboard(VecDeque<clipboard::Prepared>, Vec<PreparedImage>),
    Images(Vec<PreparedImage>),
    Open {
        doc: Document,
        path: std::path::PathBuf,
    },
    Save {
        path: std::path::PathBuf,
        document: Arc<Document>,
    },
}
struct Editor {
    control_epoch: u64,
    current: Draft,
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    log: VecDeque<Change>,
    evicted_through: u64,
    stopped: HashMap<String, bool>, // revoked id -> notified
    subscribers: Vec<UnboundedSender<Changed>>,
}

fn agent_working(agent: &AgentRef) -> DispatchError {
    DispatchError::new(
        ErrorKind::AgentWorking {
            agent: agent.clone(),
        },
        format!("{} is working", agent.name),
    )
}

fn stopped_by_user() -> DispatchError {
    DispatchError::new(
        ErrorKind::StoppedByUser,
        "The user stopped you. Stop working and wait for the user's instruction; call begin_work only after they tell you to continue.",
    )
}

fn busy(g: &GestureInfo) -> DispatchError {
    DispatchError::new(
        ErrorKind::Busy {
            gesture_label: g.label.clone(),
        },
        "gesture in progress",
    )
}

impl Editor {
    fn check_agent(&mut self, id: &str) -> ResultOf<()> {
        if let Some(notified) = self.stopped.get_mut(id) {
            *notified = true;
            return Err(stopped_by_user());
        }
        match &self.current.state.control {
            Controller::User => Err(DispatchError::new(
                ErrorKind::NotInControl,
                "call begin_work first",
            )),
            Controller::Agent(a) if a.id == id => Ok(()),
            Controller::Agent(a) => Err(agent_working(a)),
        }
    }

    fn commit_history(
        &mut self,
        reset: bool,
        history_op: Option<bool>,
        entries: Vec<Entry>,
        idle: bool,
    ) -> History {
        if !entries.is_empty() {
            self.redo.clear();
            self.undo.extend(entries);
        }
        if reset {
            self.undo.clear();
            self.redo.clear();
        }
        if let Some(redo) = history_op {
            if redo {
                let entry = self.redo.pop().unwrap();
                self.undo.push(entry);
            } else {
                let entry = self.undo.pop().unwrap();
                self.redo.push(entry);
            }
        }
        History {
            can_undo: idle && !self.undo.is_empty(),
            can_redo: idle && !self.redo.is_empty(),
            undo_origin: self.undo.last().map(|e| e.origin.clone()),
            redo_origin: self.redo.last().map(|e| e.origin.clone()),
            undo_label: self.undo.last().map(|e| e.label.clone()),
            redo_label: self.redo.last().map(|e| e.label.clone()),
        }
    }
}

// History stacks and the ring stay outside the draft. Only successful transactions
// splice new entries into the stacks, and standalone undo/redo cannot partially fail.
#[derive(Clone)]
struct Draft {
    version: Version,
    gesture_start: Option<Version>,
    state: EditorState,
    meta: DocMeta,
    saved: u64,
    next_token: u64,
    last_paste: Option<clipboard::Placement>,
}
impl Draft {
    fn new(doc: Document, generation: u64) -> Self {
        let active_page = doc.pages[0].id.clone();
        let meta = DocMeta {
            id: doc.id.clone(),
            name: doc.name.clone(),
            generation,
            path: None,
            dirty: false,
        };
        Self {
            version: Version {
                doc: Arc::new(doc),
                token: 0,
            },
            gesture_start: None,
            state: EditorState {
                active_page,
                ..Default::default()
            },
            meta,
            saved: 0,
            next_token: 1,
            last_paste: None,
        }
    }
    fn save_document(&self, origin: &Origin) -> Arc<Document> {
        if let Some(edit) = &self.state.text_edit
            && (!matches!(self.state.control, Controller::Agent(_))
                || matches!(origin, Origin::Agent { .. }))
            && edit.composition.is_none()
            && edit.empty(&self.version.doc)
        {
            return edit.base.doc.clone();
        }
        self.version.doc.clone()
    }

    fn prune(&mut self) {
        let doc = &self.version.doc;
        let here = |id: &NodeId| doc.node_page(id) == Some(self.state.active_page.as_str());
        self.state.selection.retain(here);
        self.state.expanded.retain(here);
        if self
            .state
            .hover
            .as_ref()
            .is_some_and(|id| !here(id))
        {
            self.state.hover = None;
        }
    }
    fn edit_view(&mut self, c: Command, session: &Session) -> ResultOf<()> {
        let doc = &self.version.doc;
        let state = &mut self.state;
        match c {
            Command::SetActivePage { id } => {
                doc.page(&id)?;
                state.switch_page(doc, &id);
            }
            Command::SetSelection { ids, mode } => {
                doc.check_ids(&ids)?;
                require(
                    ids.iter()
                        .all(|id| doc.node_page(id) == Some(&state.active_page)),
                    "page",
                )?;
                let mut selected: HashSet<_> = state.selection.iter().cloned().collect();
                if mode == SelectionMode::Replace {
                    state.selection = ids;
                } else {
                    let mut add = vec![];
                    for id in ids {
                        if selected.insert(id.clone()) {
                            add.push(id);
                        } else if mode == SelectionMode::Toggle {
                            selected.remove(&id);
                        }
                    }
                    state.selection.retain(|id| selected.contains(id));
                    state.selection.extend(add);
                }
            }
            Command::SetHover { id } => {
                if let Some(id) = &id {
                    doc.get(id)?;
                }
                require(
                    id.as_ref()
                        .is_none_or(|key| doc.node_page(key) == Some(&state.active_page)),
                    "page",
                )?;
                state.hover = id;
            }
            Command::SetTool { tool } => {
                state.input.end_path();
                state.tool = tool;
            }
            Command::SetViewOptions { snapping, smart_guides, snap_grids, show_rulers, show_layout_grids } => {
                if let Some(value) = snapping { state.view_options.snapping = value; }
                if let Some(value) = smart_guides { state.view_options.smart_guides = value; }
                if let Some(value) = snap_grids { state.view_options.snap_grids = value; }
                if let Some(value) = show_rulers { state.view_options.show_rulers = value; }
                if let Some(value) = show_layout_grids { state.view_options.show_layout_grids = value; }
            }
            Command::SetCamera { x, y, zoom } => {
                require([x, y, zoom].into_iter().all(f64::is_finite), "camera")?;
                state.camera = Camera::new(x, y, zoom);
            }
            Command::SetViewportSize { width, height } => {
                require(
                    [width, height]
                        .into_iter()
                        .all(|v| v.is_finite() && v >= 0.),
                    "viewport",
                )?;
                state.viewport = Viewport { width, height };
            }
            Command::ZoomToFit { ids } => {
                if let Some(ids) = &ids {
                    doc.check_ids(ids)?;
                }
                if let Some(r) = session
                    .scene(doc, &state.active_page)
                    .bounds(ids.as_deref())
                {
                    require(
                        state.viewport.width > 0. && state.viewport.height > 0.,
                        "viewport",
                    )?;
                    let inset = if state.view_options.show_rulers { 20. } else { 0. };
                    state.camera = Camera::zoom_to_fit(r, Viewport {
                        width: (state.viewport.width - inset).max(0.),
                        height: (state.viewport.height - inset).max(0.),
                    });
                    state.camera.x += inset;
                    state.camera.y += inset;
                }
            }
            Command::SetLayerExpanded { ids, expanded } => {
                for id in ids {
                    require(
                        !doc.get(&id)?.kind.children().is_empty()
                            || matches!(
                                doc.get(&id)?.kind,
                                NodeKind::Instance { .. } | NodeKind::Frame { .. } | NodeKind::Group { .. }
                            ),
                        "frame",
                    )?;
                    require(doc.node_page(&id) == Some(&state.active_page), "page")?;
                    if expanded {
                        state.expanded.insert(id);
                    } else {
                        state.expanded.remove(&id);
                    }
                }
            }
            _ => unreachable!("not an editor command"),
        }
        Ok(())
    }
}
impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Measure for Session {
    fn text_size(&mut self, node: &Node) -> Option<(f64, f64)> {
        let mut text = self.text.lock();
        text.get_or_insert_with(TextService::new).text_size(node)
    }
}

impl Session {
    pub fn new() -> Self {
        let draft = Draft::new(Document::default(), 0);
        let snapshot = Scene::default().snapshot(
            0,
            0,
            draft.version.doc.clone(),
            draft.state.clone(),
            draft.meta.clone(),
            History::default(),
        );
        Self {
            editor: Mutex::new(Editor {
                current: draft,
                control_epoch: 0,
                undo: vec![],
                redo: vec![],
                log: VecDeque::new(),
                evicted_through: 0,
                stopped: HashMap::new(),
                subscribers: vec![],
            }),
            published: ArcSwap::from_pointee(snapshot),
            wakers: Mutex::default(),
            text: Mutex::new(None),
            fonts: Arc::default(),
            images: Arc::default(),
        }
    }

    /// Build a session from the normal command path, then mark that initial
    /// document as the saved baseline with an empty undo stack.
    pub fn with_initial_commands(commands: Vec<Command>) -> ResultOf<Self> {
        let session = Self::new();
        session.dispatch(Origin::Ui, commands, None)?;
        let mut editor = session.editor.lock();
        editor.undo.clear();
        editor.redo.clear();
        editor.current.saved = editor.current.version.token;
        editor.current.meta.dirty = false;
        let previous = session.published.load();
        let history = History::default();
        let snapshot = session.scene(&editor.current.version.doc, &editor.current.state.active_page).snapshot(
            previous.rev,
            previous.seq,
            editor.current.version.doc.clone(),
            editor.current.state.clone(),
            editor.current.meta.clone(),
            history,
        );
        session.published.store(Arc::new(snapshot));
        drop(editor);
        Ok(session)
    }
    pub fn snapshot(&self) -> Arc<RenderSnapshot> {
        self.published.load_full()
    }
    pub fn images(&self) -> Arc<ImageStore> {
        self.images.clone()
    }
    pub fn fonts(&self) -> Arc<FontRegistry> {
        self.fonts.clone()
    }
    pub fn register_waker(&self, key: u64, wake: Box<Waker>) {
        self.wakers.lock().insert(key, Arc::from(wake));
    }
    pub fn unregister(&self, key: u64) {
        self.wakers.lock().remove(&key);
    }
    pub fn subscribe(&self) -> UnboundedReceiver<Changed> {
        let (tx, rx) = mpsc::unbounded_channel();
        self.editor.lock().subscribers.push(tx);
        rx
    }
    pub fn changes_since(&self, seq: u64) -> Changes {
        let e = self.editor.lock();
        // Hover-only publications leave intentional gaps in the log.
        let latest = self.published.load().seq;
        let resync_required = seq > latest || seq < e.evicted_through;
        Changes {
            seq: latest,
            resync_required,
            changes: if resync_required {
                vec![]
            } else {
                e.log.iter().filter(|c| c.seq > seq).cloned().collect()
            },
        }
    }
    fn scene(&self, doc: &Arc<Document>, page: &str) -> Scene {
        let previous = self.published.load();
        if Arc::ptr_eq(&previous.document, doc) && previous.state.active_page == page {
            previous.scene()
        } else {
            let images = if Arc::ptr_eq(&previous.document, doc) {
                previous.images.clone()
            } else {
                doc.pin_images(&self.images)
            };
            Scene::build(
                doc,
                &doc.pages[doc.page_index(page).unwrap()],
                &mut self.text.lock(),
                &self.fonts,
                images,
            )
        }
    }
    pub fn image_ticket(
        &self,
        origin: Origin,
        input: ImportImage,
        replace: Option<(Vec<NodeId>, usize)>,
    ) -> ResultOf<ImageTicket> {
        let mut editor = self.editor.lock();
        if let Origin::Agent { client } = &origin {
            editor.check_agent(client)?;
            if input.path.is_some()
                && let Controller::Agent(agent) = &editor.current.state.control
                && agent.kind == AgentKind::Acp
            {
                return Err(DispatchError::new(
                    ErrorKind::UserOnly,
                    "Panel imports require data",
                ));
            }
        } else if let Controller::Agent(agent) = &editor.current.state.control {
            return Err(agent_working(agent));
        }
        let current = &editor.current;
        if let Some((ids, _)) = &replace {
            require(
                !ids.is_empty() && *ids == current.state.selection,
                "selection",
            )?;
        }
        Ok(ImageTicket {
            origin,
            input,
            replace,
            expected_page: current.state.active_page.clone(),
            expected_generation: current.meta.generation,
            control_epoch: editor.control_epoch,
            expected_rev: self.published.load().rev,
        })
    }

    pub fn import_image(&self, origin: Origin, input: ImportImage) -> ResultOf<ImportedImage> {
        let mut ticket = self.image_ticket(origin, input, None)?;
        let prepared = ticket.prepare()?;
        self.commit_prepared_image(ticket, prepared)
    }

    /// Desktop drops prepare on a worker, then publish all surviving files together.
    pub fn drop_images(&self, mut ticket: ImageTicket, paths: Vec<std::path::PathBuf>, at: Point) -> ResultOf<()> {
        require(matches!(ticket.origin, Origin::Ui) && ticket.replace.is_none(), "drop")?;
        let mut images = Vec::new();
        let mut commands = Vec::new();
        let mut ids = Vec::new();
        let mut queue = VecDeque::new();
        for path in paths {
            if !path.is_absolute() || !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
                continue;
            }
            let id = uuid::Uuid::new_v4().to_string();
            let offset = ids.len() as f64 * 24.;
            if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("svg")) {
                let mut input = svg::ImportSvg { path: Some(path), ..Default::default() };
                let Ok(mut prepared) = input.prepare() else { continue };
                prepared.tree.drop_root = Some(id.clone());
                queue.push_back(prepared.tree);
                commands.push(Command::PasteNodes {
                    fragment: String::new(), page: None, parent: None, offset: None,
                    at: Some(Point { x: at.x + offset, y: at.y + offset }),
                });
                ids.push(id);
                continue;
            }
            ticket.input.path = Some(path);
            let Ok(image) = ticket.prepare() else { continue };
            commands.push(Command::CreateNode {
                page: None, id: Some(id.clone()), parent: None, index: None,
                node: NodeInit {
                    x: at.x + offset, y: at.y + offset,
                    width: image.data.width.into(), height: image.data.height.into(),
                    fills: vec![Paint::Image {
                        image: image.hash.clone(), scale_mode: ImageScaleMode::Fill,
                        transform: None, opacity: 1.,
                    }],
                    ..Default::default()
                },
            });
            ids.push(id);
            images.push(image);
        }
        if ids.is_empty() { return Ok(()); }
        commands.push(Command::SetSelection { ids, mode: Default::default() });
        let epoch = (ticket.control_epoch, ticket.expected_generation, ticket.expected_page);
        self.dispatch_prepared_paste(ticket.origin, commands, None, Some("Drop files".into()),
            epoch, queue, images).map(|_| ())
    }

    pub fn commit_prepared_image(
        &self,
        ticket: ImageTicket,
        prepared: PreparedImage,
    ) -> ResultOf<ImportedImage> {
        let ImageTicket {
            origin,
            input,
            replace,
            expected_page,
            expected_generation,
            control_epoch,
            expected_rev,
        } = ticket;
        let image = prepared.hash.clone();
        let (width, height) = (prepared.data.width, prepared.data.height);
        let paint = Paint::Image {
            image: image.clone(),
            scale_mode: ImageScaleMode::Fill,
            transform: None,
            opacity: 1.,
        };
        self.with_editor(|editor| {
            // Preserve Stop notification semantics even if the epoch also changed.
            if let Origin::Agent { client } = &origin {
                editor.check_agent(client)?;
            }
            let stale = || DispatchError::new(ErrorKind::StaleRevision, "image target changed");
            if editor.current.state.active_page != expected_page
                || editor.current.meta.generation != expected_generation
                || editor.control_epoch != control_epoch
            {
                return Err(stale());
            }
            let mut cmds = Vec::new();
            let target = if let Some((ids, index)) = replace {
                if ids != editor.current.state.selection
                    || self.published.load().rev != expected_rev
                {
                    return Err(stale());
                }
                for id in &ids {
                    let mut fills = editor
                        .current
                        .version
                        .doc
                        .nodes
                        .get(id)
                        .ok_or_else(stale)?
                        .fills
                        .clone();
                    let len = fills.len();
                    match fills.get_mut(index) {
                        Some(Paint::Image { image: hash, .. }) => *hash = image.clone(),
                        Some(fill) => *fill = paint.clone(),
                        None if index == len => fills.push(paint.clone()),
                        None => return Err(stale()),
                    }
                    cmds.push(Command::UpdateNode { ignore_constraints: false,
                        id: id.clone(),
                        patch: NodePatch {
                            fills: Some(fills),
                            ..Default::default()
                        },
                    });
                }
                Some(ids[0].clone())
            } else {
                let target_page = input.page.as_deref().or_else(|| {
                    editor.current.version.doc.node_page(input.parent.as_deref()?)
                });
                let select = matches!(origin, Origin::Ui)
                    && target_page.is_none_or(|page| page == expected_page);
                let id = select.then(|| uuid::Uuid::new_v4().to_string());
                cmds.push(Command::CreateNode {
                    page: input.page,
                    id: id.clone(),
                    parent: input.parent,
                    index: None,
                    node: NodeInit {
                        name: input.name.unwrap_or_default(),
                        x: input.x.unwrap_or_default(),
                        y: input.y.unwrap_or_default(),
                        width: width.into(),
                        height: height.into(),
                        fills: vec![paint],
                        ..Default::default()
                    },
                });
                if let Some(id) = id {
                    cmds.push(Command::SetSelection {
                        ids: vec![id],
                        mode: Default::default(),
                    });
                }
                None
            };
            self.check_gate(editor, &origin, &cmds)?;
            let result = self.apply_locked_prepared(
                editor,
                origin,
                cmds,
                None,
                None,
                Some(PreparedFile::Images(vec![prepared])),
            )?;
            Ok(ImportedImage {
                image,
                width,
                height,
                node_id: target.unwrap_or_else(|| result.created_ids[0].clone()),
            })
        })
    }

    /// Applies an atomic batch. The optional revision checks the published
    /// revision for every batch, including editor-only changes.
    /// Only observable changes advance seq, including view-only changes.
    /// Recheck the exact selection under the dispatch mutex after an OS clipboard write.
    pub fn finish_cut(&self, ids: Vec<NodeId>, rev: u64) -> ResultOf<()> {
        self.with_editor(|editor| {
            let commands = vec![Command::DeleteNodes { ids: ids.clone() }];
            self.check_gate(editor, &Origin::Ui, &commands)?;
            if editor.current.state.selection != ids {
                return Err(DispatchError::new(ErrorKind::StaleRevision, "cut selection changed"));
            }
            self.apply_locked(editor, Origin::Ui, commands, Some(rev), Some("Cut".into()))?;
            Ok(())
        })
    }

    pub fn dispatch(
        &self,
        origin: Origin,
        cmds: Vec<Command>,
        expected_rev: Option<u64>,
    ) -> ResultOf<DispatchOk> {
        self.dispatch_labeled(origin, cmds, expected_rev, None)
    }
    pub fn dispatch_labeled(
        &self,
        origin: Origin,
        cmds: Vec<Command>,
        expected_rev: Option<u64>,
        label: Option<String>,
    ) -> ResultOf<DispatchOk> {
        if cmds.iter().any(|c| matches!(c, Command::PasteNodes { .. })) {
            let epoch = {
                let mut editor = self.editor.lock();
                self.check_gate(&mut editor, &origin, &cmds)?;
                (editor.control_epoch, editor.current.meta.generation, editor.current.state.active_page.clone())
            };
            let mut queue = VecDeque::new();
            let mut images = vec![];
            for (i, cmd) in cmds.iter().enumerate() {
                if let Command::PasteNodes { fragment, .. } = cmd {
                    queue.push_back(clipboard::prepare(fragment, &mut images).map_err(|e| e.at(i))?);
                }
            }
            return self.dispatch_prepared_paste(origin, cmds, expected_rev, label, epoch, queue, images);
        }
        // File bytes are read or written before taking the editor mutex. The
        // final transaction rechecks control and the document identity.
        if cmds.len() == 1 {
            match cmds[0].clone() {
                Command::Open { path } => {
                    self.check_gate(&mut self.editor.lock(), &origin, &cmds)?;
                    let (doc, images) = Document::open(&path)?;
                    return self.with_editor(|editor| {
                        self.check_gate(editor, &origin, &cmds)?;
                        self.images.merge(images);
                        self.apply_locked_prepared(
                            editor,
                            origin,
                            cmds,
                            expected_rev,
                            label,
                            Some(PreparedFile::Open {
                                doc,
                                path: path.clone(),
                            }),
                        )
                    });
                }
                Command::Save { path } => {
                    let (path, document) = {
                        let mut editor = self.editor.lock();
                        self.check_gate(&mut editor, &origin, &cmds)?;
                        let path = path
                            .or_else(|| editor.current.meta.path.clone())
                            .ok_or_else(|| DispatchError::invalid("path", "save needs a path"))?;
                        (path, editor.current.save_document(&origin))
                    };
                    document.save(&path, &self.images)?;
                    return self.with_editor(|editor| {
                        self.check_gate(editor, &origin, &cmds)?;
                        if !Arc::ptr_eq(&editor.current.save_document(&origin), &document) {
                            return Err(DispatchError::new(
                                ErrorKind::StaleRevision,
                                "document changed while saving",
                            ));
                        }
                        // A viewer save must not evict an agent's pending import.
                        let viewer = !matches!(origin, Origin::Agent { .. })
                            && matches!(editor.current.state.control, Controller::Agent(_));
                        let result = self.apply_locked_prepared(
                            editor,
                            origin,
                            cmds,
                            expected_rev,
                            label,
                            Some(PreparedFile::Save { path, document }),
                        )?;
                        if !viewer {
                            let draft = &editor.current;
                            let live = std::iter::once(&draft.version)
                                .chain(&draft.gesture_start)
                                .chain(draft.state.text_edit.iter().map(|edit| &edit.base))
                                .flat_map(|v| v.doc.nodes.values())
                                .flat_map(|node| node.image_refs())
                                .chain(editor.undo.iter().chain(&editor.redo).flat_map(Entry::image_refs))
                                .collect();
                            self.images.prune(&live);
                        }
                        Ok(result)
                    });
                }
                _ => {}
            }
        }
        self.with_editor(|editor| {
            self.check_gate(editor, &origin, &cmds)?;
            self.apply_locked(editor, origin, cmds, expected_rev, label)
        })
    }

    pub fn acquire(&self, agent: AgentRef) -> ResultOf<Controller> {
        self.with_editor(|editor| {
            let state = &editor.current.state;
            if let Controller::Agent(owner) = &state.control {
                return if owner.id == agent.id {
                    Ok(state.control.clone())
                } else {
                    Err(agent_working(owner))
                };
            }
            if let Some(g) = &state.gesture {
                return Err(busy(g));
            }
            if state
                .text_edit
                .as_ref()
                .is_some_and(|e| e.composition.is_some())
            {
                return Err(text_busy());
            }
            if agent.kind == AgentKind::External
                && let Some(notified @ false) = editor.stopped.get_mut(&agent.id)
            {
                *notified = true;
                return Err(stopped_by_user());
            }
            editor.stopped.remove(&agent.id);
            let origin = Origin::Agent {
                client: agent.id.clone(),
            };
            let label = format!("{} took control", agent.name);
            let control = Controller::Agent(agent);
            self.apply_locked(
                editor,
                origin,
                vec![Command::SetControl(control.clone())],
                None,
                Some(label),
            )?;
            Ok(control)
        })
    }

    pub fn release(&self, id: &str) -> ResultOf<Controller> {
        self.with_editor(|editor| {
            self.return_control(editor, Some(id));
            Ok(editor.current.state.control.clone())
        })
    }

    pub fn revoke(&self) -> Option<AgentRef> {
        self.with_editor(|editor| self.return_control(editor, None))
    }

    pub fn forget(&self, id: &str) {
        self.with_editor(|editor| {
            self.return_control(editor, Some(id));
            editor.stopped.remove(id);
        });
    }

    // Only Stop (no releasing id) may take control from another origin.
    fn return_control(&self, editor: &mut Editor, releasing: Option<&str>) -> Option<AgentRef> {
        let Controller::Agent(agent) = &editor.current.state.control else {
            return None;
        };
        let agent = agent.clone();
        let (origin, label) = match releasing {
            Some(id) if id != agent.id => return None,
            Some(_) => (
                Origin::Agent {
                    client: agent.id.clone(),
                },
                "Control returned",
            ),
            None => {
                editor.stopped.insert(agent.id.clone(), false);
                (Origin::Ui, "Stopped by user")
            }
        };
        let mut cmds = vec![];
        if editor.current.state.gesture.is_some() {
            cmds.push(Command::CancelGesture);
        }
        cmds.push(Command::SetControl(Controller::User));
        self.apply_locked(editor, origin, cmds, None, Some(label.into()))
            .expect("cancelling an owned gesture restores a validated document");
        Some(agent)
    }

    pub fn check_agent(&self, id: &str) -> ResultOf<()> {
        self.editor.lock().check_agent(id)
    }

    /// Rendering runs outside the writer lock. Recheck ownership at the file write.
    pub fn write_export(&self, id: &str, path: &std::path::Path, bytes: &[u8]) -> ResultOf<()> {
        let mut editor = self.editor.lock();
        editor.check_agent(id)?;
        std::fs::write(path, bytes).map_err(|e| DispatchError::new(ErrorKind::Io, e.to_string()))
    }

    fn with_editor<T>(&self, update: impl FnOnce(&mut Editor) -> T) -> T {
        // Serialize writes through publication. Wakers may re-enter dispatch.
        let mut editor = self.editor.lock();
        let seq = self.published.load().seq;
        let result = update(&mut editor);
        let published = self.published.load().seq != seq;
        drop(editor);
        if published {
            let wakes: Vec<_> = self.wakers.lock().values().cloned().collect();
            for wake in wakes {
                wake();
            }
        }
        result
    }

    fn check_gate(&self, editor: &mut Editor, origin: &Origin, cmds: &[Command]) -> ResultOf<()> {
        if let Origin::Agent { client } = origin {
            editor.check_agent(client)?;
        }
        for (i, cmd) in cmds.iter().enumerate() {
            if matches!(cmd, Command::SetControl(_)) {
                return Err(DispatchError::invalid("commands", "private command").at(i));
            }
            if !matches!(origin, Origin::Agent { .. })
                && let Controller::Agent(a) = &editor.current.state.control
                && !cmd.view_only()
                && !matches!(cmd, Command::Input { .. })
            {
                return Err(agent_working(a).at(i));
            }
        }
        Ok(())
    }

    fn apply_locked(
        &self,
        editor: &mut Editor,
        origin: Origin,
        cmds: Vec<Command>,
        expected_rev: Option<u64>,
        label: Option<String>,
    ) -> ResultOf<DispatchOk> {
        self.apply_locked_prepared(editor, origin, cmds, expected_rev, label, None)
    }

    fn apply_locked_prepared(
        &self,
        editor: &mut Editor,
        origin: Origin,
        cmds: Vec<Command>,
        expected_rev: Option<u64>,
        label: Option<String>,
        mut prepared: Option<PreparedFile>,
    ) -> ResultOf<DispatchOk> {
        let previous = self.snapshot();
        if expected_rev.is_some_and(|r| r != previous.rev) {
            return Err(DispatchError::new(
                ErrorKind::StaleRevision,
                format!("current revision is {}", previous.rev),
            ));
        }
        require(!cmds.is_empty(), "commands")?;
        if cmds.len() > 1
            && let Some(i) = cmds.iter().position(Command::standalone)
        {
            return Err(DispatchError::invalid(
                "commands",
                "history and file commands must be standalone",
            )
            .at(i));
        }
        let mut label = label.unwrap_or_else(|| match &cmds[0] {
            Command::BeginGesture { label } => label.clone(),
            Command::Undo => "Undo".into(),
            Command::Redo => "Redo".into(),
            Command::Open { .. } => "Open".into(),
            Command::Save { .. } => "Save".into(),
            Command::NewDocument => "New document".into(),
            c if c.editor_only() => "Editor".into(),
            _ => previous
                .state
                .gesture
                .as_ref()
                .map_or_else(|| "Edit".into(), |g| g.label.clone()),
        });
        let mut draft = editor.current.clone();
        // Consecutive edits form one undo record. Gesture boundaries close a
        // segment, and an unfinished gesture retains its own original version.
        let mut base = draft.version.clone();
        let mut entries = vec![];
        let mut absorb_creation = false;
        let mut creation = None;
        let mut hint_page = None;
        let mut pen_entry = None;
        let mut detached_count = 0;
        let mut created = vec![];
        let mut warnings = vec![];
        let mut rebuild = false;
        let mut reset = false;
        let mut history_op = None;
        let count = cmds.len();
        let viewer = !matches!(origin, Origin::Agent { .. })
            && matches!(draft.state.control, Controller::Agent(_));
        let hover_only = cmds.iter().all(|cmd| match cmd {
            Command::SetHover { .. }
            | Command::Input {
                event: InputEvent::Hover { .. },
            } => true,
            Command::Input {
                event: InputEvent::PointerMove { .. },
            } => viewer || (!draft.state.input.dragging() && !draft.state.text_edit.as_ref().is_some_and(|e| e.selecting)),
            _ => false,
        });
        // Lower against the current draft (including earlier commands in this
        // batch), then apply through the same validation and history path.
        let mut pending: VecDeque<_> = cmds.into_iter().enumerate().collect();
        let normalize = |draft: &mut Draft| {
            let mut text = self.text.lock();
            let service = text.get_or_insert_with(TextService::new);
            let changed =
                Arc::make_mut(&mut draft.version.doc).normalize_checked(service)?;
            if changed {
                draft.version.token = draft.next_token;
                draft.next_token += 1;
            }
            Ok::<_, DispatchError>(changed)
        };
        let mut needs_fit = false;
        while let Some((i, mut cmd)) = pending.pop_front() {
            if let Some(g) = &draft.state.gesture {
                let owner = g.origin == origin;
                match &cmd {
                    Command::SetActivePage { .. } => return Err(busy(g).at(i)),
                    Command::Input { .. } if viewer => {}
                    // Retry a lost pointer-up against the restored scene.
                    Command::Input {
                        event: InputEvent::PointerDown { .. },
                    } if owner && draft.state.input.dragging() => {
                        pending.push_front((i, cmd));
                        cmd = Command::CancelGesture;
                    }
                    // The public gate excludes cancellation by a viewer.
                    Command::CancelGesture => {}
                    Command::Input {
                        event:
                            InputEvent::Hover { .. }
                            | InputEvent::Wheel { .. }
                            | InputEvent::Pinch { .. },
                    } => {}
                    Command::Input { .. } if !draft.state.input.dragging() => {}
                    _ if cmd.editor_only() => {}
                    _ if owner
                        && !cmd.standalone()
                        && !matches!(cmd, Command::BeginGesture { .. }) => {}
                    _ => return Err(busy(g).at(i)),
                }
            }
            if let Some(edit) = &draft.state.text_edit {
                let same = matches!(&cmd, Command::FormatText { id, .. } | Command::EditText { id, .. } if id == &edit.node);
                let returning = matches!(cmd, Command::SetControl(Controller::User));
                let composing = edit.composition.is_some();
                if composing && matches!(cmd, Command::FormatText { .. }) {
                    return Err(text_busy().at(i));
                }
                if origin == Origin::Ui
                    && matches!(&cmd, Command::UpdateNode { patch, .. } if patch.content.is_some())
                {
                    return Err(text_busy().at(i));
                }
                // Input is lowered first. Viewer navigation cannot end an agent edit.
                let finish = !same
                    && (!cmd.editor_only() || matches!(cmd, Command::SetActivePage { .. }))
                    && !matches!(cmd, Command::Input { .. })
                    && !(matches!(cmd, Command::Save { .. }) && (composing || viewer));
                if finish {
                    let explicit = matches!(cmd, Command::EndTextEdit { .. });
                    if composing && !explicit && !returning {
                        return Err(text_busy().at(i));
                    }
                    let edit = draft.state.text_edit.take().unwrap();
                    let cancel = matches!(cmd, Command::EndTextEdit { commit: false })
                        || (returning && matches!(origin, Origin::Ui));
                    if cancel || edit.empty(&draft.version.doc) {
                        rebuild |= draft.version.token != edit.base.token;
                        draft.version = edit.base;
                    } else {
                        if needs_fit {
                            rebuild |= normalize(&mut draft)?;
                        }
                        entries.extend(Entry::between(
                            &edit.base,
                            &draft.version,
                            "Edit text".into(),
                            edit.origin,
                        ));
                    }
                    needs_fit = false;
                    base = draft.version.clone();
                    if explicit {
                        continue;
                    }
                }
            }
            match cmd {
                Command::BeginTextEdit { id, created_empty } => {
                    if let Some(g) = &draft.state.gesture {
                        return Err(busy(g).at(i));
                    }
                    if needs_fit {
                        rebuild |= normalize(&mut draft)?;
                        needs_fit = false;
                    }
                    let doc = &draft.version.doc;
                    doc.ancestry(Some(&id)).map_err(|e| e.at(i))?;
                    require(doc.node_page(&id) == Some(&draft.state.active_page), "page")?;
                    let caret = doc.content(&id).map_err(|e| e.at(i))?.chars().count();
                    let mut start = draft.version.clone();
                    if created_empty {
                        require(caret == 0, "created_empty")?;
                        if creation.as_ref() == Some(&id) {
                            // Preserve allocator progress and retire the published ID on cancel.
                            Entry::between(&base, &start, "Create text".into(), origin.clone())
                                .ok_or_else(|| {
                                    DispatchError::invalid("created_empty", "missing creation")
                                })?
                                .restore(&mut start, false);
                        } else {
                            // Only absorb a proven, unsaved, standalone creation.
                            let last = editor
                                .undo
                                .last()
                                .filter(|e| {
                                    !absorb_creation
                                        && !rebuild
                                        && e.origin == origin
                                        && e.creation.as_ref() == Some(&id)
                                        && draft.saved != start.token
                                })
                                .ok_or_else(|| {
                                    DispatchError::invalid("created_empty", "expected fresh text")
                                })?;
                            last.restore(&mut start, false);
                            absorb_creation = true;
                        }
                    } else {
                        entries.extend(Entry::between(
                            &base,
                            &start,
                            label.clone(),
                            origin.clone(),
                        ));
                    }
                    creation = None;
                    draft.state.text_edit = Some(TextEdit {
                        node: id,
                        base: start,
                        origin: origin.clone(),
                        anchor: caret,
                        caret,
                        composition: None,
                        selecting: false,
                        pending: None,
                        created_empty,
                    });
                }
                Command::FormatText { id, start, end, style } if start == end => {
                    let edit = draft.state.text_edit.as_mut()
                        .filter(|e| e.node == id && e.anchor == start && e.caret == start)
                        .ok_or_else(|| DispatchError::invalid("range", "expected active caret").at(i))?;
                    style.validate().map_err(|e| e.at(i))?;
                    edit.pending.get_or_insert_with(Default::default).overlay(&style);
                }
                Command::EndTextEdit { .. } => {
                    return Err(DispatchError::invalid("text_edit", "no active edit").at(i));
                }
                Command::SetComposition { .. } | Command::SetTextSelection { .. } => {
                    draft
                        .state
                        .text_edit
                        .as_mut()
                        .ok_or_else(|| DispatchError::invalid("text_edit", "no active edit").at(i))?
                        .update(&draft.version.doc, &cmd)
                        .map_err(|e| e.at(i))?;
                }
                Command::SetControl(control) => {
                    // The previous controller's key-up may never reach this controller.
                    draft.state.input = Default::default();
                    draft.state.control = control;
                }
                Command::Input { event } => {
                    draft.prune();
                    let doc = &draft.version.doc;
                    let scene = self.scene(doc, &draft.state.active_page);
                    let placing = !viewer
                        && draft.state.input.placing()
                        && matches!(event, InputEvent::PointerUp { .. });
                    let commands = if viewer {
                        draft.state.lower_view(event, &scene)
                    } else {
                        draft.state.lower(event, doc, &scene, self.text.lock().get_or_insert_with(TextService::new))
                    }
                    .map_err(|e| e.at(i))?;
                    if placing && !commands.is_empty() {
                        label = "Add point".into();
                        pen_entry = Some(previous.state.input.pen.clone());
                    }
                    for command in commands.into_iter().rev() {
                        pending.push_front((i, command));
                    }
                }
                Command::BeginGesture {
                    label: gesture_label,
                } => {
                    if needs_fit {
                        rebuild |= normalize(&mut draft)?;
                        needs_fit = false;
                    }
                    entries.extend(Entry::between(
                        &base,
                        &draft.version,
                        label.clone(),
                        origin.clone(),
                    ));
                    creation = None;
                    draft.gesture_start = Some(draft.version.clone());
                    draft.state.gesture = Some(GestureInfo {
                        origin: origin.clone(),
                        label: gesture_label,
                    });
                }
                Command::CommitGesture | Command::CancelGesture => {
                    creation = None;
                    let g = draft
                        .state
                        .gesture
                        .take()
                        .ok_or_else(|| no_active_gesture(i))?;
                    let start = draft.gesture_start.take().unwrap();
                    let cancel = matches!(cmd, Command::CancelGesture);
                    draft.state.finish_gesture(cancel);
                    if !cancel && draft.version.token != start.token {
                        rebuild |= normalize(&mut draft)?;
                    }
                    needs_fit = false;
                    let entry = Entry::between(&start, &draft.version, g.label, g.origin);
                    if cancel {
                        if let Some(entry) = entry {
                            entry.restore(&mut draft.version, false);
                            rebuild = true;
                        }
                        if draft.version.doc.page(&draft.state.active_page).is_err() {
                            let doc = &draft.version.doc;
                            draft.state.switch_page(doc, &doc.pages[0].id);
                        }
                        draft.version.token = start.token;
                    } else {
                        entries.extend(entry);
                    }
                    base = draft.version.clone();
                }
                Command::Undo | Command::Redo => {
                    let redo = matches!(cmd, Command::Redo);
                    // A just-committed session is the newest undo target and invalidates redo.
                    if redo && !entries.is_empty() {
                        continue;
                    }
                    // Closing a provisional empty node already restored its base.
                    if rebuild && entries.is_empty() && !redo {
                        continue;
                    }
                    let target = if redo {
                        editor.redo.last()
                    } else {
                        entries.last().or_else(|| editor.undo.last())
                    };
                    if target.is_none() && previous.state.text_edit.is_some() {
                        continue;
                    }
                    let entry =
                        target.ok_or_else(|| DispatchError::invalid("history", "empty history"))?;
                    let old_index = draft.version.doc.page_index(&draft.state.active_page)?;
                    entry.restore(&mut draft.version, redo);
                    let doc = &draft.version.doc;
                    if let Some(id) = entry.hint_page.as_ref().filter(|id| doc.page(id).is_ok()) {
                        if id != &draft.state.active_page {
                            draft.state.switch_page(doc, id);
                        }
                    } else if doc.page(&draft.state.active_page).is_err() {
                        draft
                            .state
                            .switch_page(doc, &doc.pages[old_index.min(doc.pages.len() - 1)].id);
                    }
                    draft.state.input.end_path();
                    if let Some(pen) = &entry.pen
                        && draft.state.tool == Tool::Pen
                        && !viewer
                    {
                        draft.state.input.pen = pen[usize::from(redo)].clone();
                        draft.state.selection = draft
                            .state
                            .input
                            .pen
                            .iter()
                            .filter(|p| p.count > 1)
                            .map(|p| p.id.clone())
                            .collect();
                    }
                    history_op = Some(redo);
                    rebuild = !entry.draft_only();
                }
                Command::Open { .. } | Command::NewDocument => {
                    let requested = match &cmd {
                        Command::Open { path } => Some(path.clone()),
                        Command::NewDocument => None,
                        _ => unreachable!(),
                    };
                    let (doc, path) = match (requested, prepared.take()) {
                        (Some(path), Some(PreparedFile::Open { doc, path: loaded })) => {
                            require(path == loaded, "path")?;
                            (doc, Some(path))
                        }
                        (None, _) => (Document::default(), None),
                        _ => {
                            return Err(DispatchError::new(ErrorKind::Io, "missing prepared open"));
                        }
                    };
                    let viewport = draft.state.viewport;
                    let control = draft.state.control;
                    draft = Draft::new(doc, draft.meta.generation + 1);
                    let mut text = self.text.lock();
                    let service = text.get_or_insert_with(TextService::new);
                    Arc::make_mut(&mut draft.version.doc).normalize_checked(service)?;
                    draft.saved = draft.version.token;
                    draft.state.viewport = viewport;
                    draft.state.control = control;
                    draft.meta.path = path;
                    reset = true;
                    rebuild = true;
                }
                Command::Save { .. } => {
                    let (path, document) = match prepared.take() {
                        Some(PreparedFile::Save { path, document }) => (path, document),
                        _ => {
                            return Err(DispatchError::new(ErrorKind::Io, "missing prepared save"));
                        }
                    };
                    require(Arc::ptr_eq(&draft.version.doc, &document), "document")?;
                    draft.meta.path = Some(path);
                    draft.saved = draft.version.token;
                }
                Command::SetDocumentName { name } if name == draft.version.doc.name => {}
                c if c.editor_only() => draft.edit_view(c, self).map_err(|e| e.at(i))?,
                mut c => {
                    // A detach freezes the result of earlier edits in this batch.
                    if needs_fit && draft.state.gesture.is_none() && matches!(c,
                        Command::DetachInstance { .. } | Command::UnbindVariable { .. }
                        | Command::DeleteVariable { .. } | Command::DeleteVariableCollection { .. }) {
                        normalize(&mut draft).map_err(|e| e.at(i))?;
                    }
                    let fresh = matches!(&c, Command::CreateNode { node, .. } if matches!(&node.kind, NodeKind::Text { content, .. } if content.is_empty()))
                        && draft.version.token == base.token;
                    let doc = &draft.version.doc;
                    let mut deleting = None;
                    hint_page = match &mut c {
                        Command::PasteNodes { page, parent, .. }
                        | Command::CreateNode { page, parent, .. }
                        | Command::CreateInstance { page, parent, .. }
                        | Command::MoveNodes { page, parent, .. } => {
                            if page.is_none() && parent.is_none() {
                                *page = Some(draft.state.active_page.clone());
                            }
                            page.clone()
                                .or_else(|| doc.node_page(parent.as_deref()?).map(str::to_owned))
                        }
                        Command::DeletePage { id } => {
                            if *id == draft.state.active_page {
                                deleting = Some(doc.page_index(id)?);
                            }
                            Some(id.clone())
                        }
                        Command::RenamePage { id, .. }
                        | Command::ReorderPage { id, .. }
                        | Command::SetPageGuides { id, .. }
                        | Command::SetPageBackground { id, .. } => Some(id.clone()),
                        Command::UpdateNode { id, .. }
                        | Command::FormatText { id, .. }
                        | Command::EditText { id, .. }
                        | Command::SetLayoutGrids { id, .. }
                        | Command::SetExportPresets { id, .. }
                        | Command::SetEffects { id, .. }
                        | Command::EditPaint { id, .. }
                        | Command::EditPath { id, .. } => doc.node_page(id).map(str::to_owned),
                        Command::SetModeOverride { target: ModeTarget::Page(id), .. } => Some(id.clone()),
                        Command::SetModeOverride { target: ModeTarget::Node(id), .. } => doc.node_page(id).map(str::to_owned),
                        Command::BindVariable { ids, .. }
                        | Command::UnbindVariable { ids, .. }
                        | Command::DeleteNodes { ids }
                        | Command::FlipNodes { ids, .. }
                        | Command::SetConstraints { ids, .. }
                        | Command::RotateNodes { ids, .. }
                        | Command::AlignNodes { ids, .. }
                        | Command::DistributeNodes { ids, .. }
                        | Command::BooleanNodes { ids, .. }
                        | Command::FlattenNodes { ids }
                        | Command::ResetOverrides { ids, .. }
                        | Command::DetachInstance { ids }
                        | Command::BringToFront { ids }
                        | Command::BringForward { ids }
                        | Command::SendBackward { ids }
                        | Command::SendToBack { ids }
                        | Command::DuplicateNodes { ids }
                        | Command::GroupNodes { ids, .. }
                        | Command::UngroupNodes { ids }
                        | Command::CreateComponent { ids, .. } => ids
                            .first()
                            .and_then(|id| doc.node_page(id))
                            .map(str::to_owned),
                        _ => None,
                    };
                    let first_created = created.len();
                    let creates_page = matches!(
                        c,
                        Command::CreatePage { .. } | Command::DuplicatePage { .. }
                    );
                    let doc = Arc::make_mut(&mut draft.version.doc);
                    if let Command::PasteNodes { .. } = &c {
                        let Some(PreparedFile::Clipboard(queue, _)) = &mut prepared else {
                            return Err(DispatchError::invalid("fragment", "missing preparation").at(i));
                        };
                        detached_count += queue.pop_front().unwrap()
                            .insert(doc, &c, &mut draft.state, &mut draft.last_paste, previous.rev + 1, &mut created)
                            .map_err(|e| e.at(i))?;
                    } else {
                        draft.last_paste = None;
                        let edit = draft.state.text_edit.as_mut().filter(|_| matches!(c, Command::EditText { .. }));
                        let update = edit.as_ref().map(|_| c.clone());
                        doc.apply_with_baseline(c, previous.rev + 1, &mut created, &mut warnings,
                            draft.gesture_start.as_ref().map(|start| start.doc.as_ref()),
                            edit.as_ref().and_then(|e| e.pending.as_ref())).map_err(|e| e.at(i))?;
                        if let (Some(edit), Some(update)) = (edit, update) {
                            edit.update(doc, &update).map_err(|e| e.at(i))?;
                        }
                    }
                    if creates_page {
                        hint_page = created.get(first_created).cloned();
                    }
                    if let Some(i) = deleting {
                        let doc = &draft.version.doc;
                        draft
                            .state
                            .switch_page(doc, &doc.pages[i.min(doc.pages.len() - 1)].id);
                    }
                    creation = if fresh { created.last().cloned() } else { None };
                    draft.version.token = draft.next_token;
                    draft.next_token += 1;
                    needs_fit = true;
                    rebuild = true;
                }
            }
        }
        if needs_fit && draft.state.gesture.is_none() {
            rebuild |= normalize(&mut draft).map_err(|e| e.at(count - 1))?;
        }
        if rebuild {
            draft.version.doc.validate().map_err(|e| e.at(count - 1))?;
            // Validate against the staged blob. Install only after all fallible
            // dispatch checks, before scene construction and publication.
            let images = match prepared {
                Some(PreparedFile::Images(images)) => images,
                Some(PreparedFile::Clipboard(_, images)) => images,
                _ => vec![],
            };
            let hashes = images.iter().map(|image| &image.hash).collect();
            self.images.validate(&draft.version.doc, &hashes).map_err(|e| e.at(count - 1))?;
            for image in images {
                self.images.install(image);
            }
            draft.prune();
        }
        draft
            .state
            .input
            .prune_path(&draft.state.selection, &draft.version.doc);
        if (rebuild || pen_entry.is_some())
            && !reset
            && history_op.is_none()
            && draft.gesture_start.is_none()
            && draft.state.text_edit.is_none()
        {
            if let Some(mut entry) = Entry::with_pen(
                &base,
                &draft.version,
                label.clone(),
                origin.clone(),
                pen_entry.map(|before| Box::new([before, draft.state.input.pen.clone()])),
            ) {
                entry.creation = creation;
                entry.hint_page = hint_page.or(entry.hint_page);
                entries.push(entry);
            }
        }
        let ids = if rebuild {
            changed(&previous.document, &draft.version.doc)
        } else {
            vec![]
        };
        // A batch can edit and cancel within one dispatch. Keep the old
        // version if even the ID allocator and tombstones are unchanged.
        if rebuild
            && !reset
            && history_op.is_none()
            && entries.is_empty()
            && ids.is_empty()
            && draft.version.doc == previous.document
        {
            draft.version = editor.current.version.clone();
            rebuild = false;
        }
        let doc = &draft.version.doc;
        draft.meta.name.clone_from(&doc.name);
        draft.meta.dirty = draft.version.token != draft.saved;
        let rev = previous.rev + u64::from(rebuild);
        let seq = previous.seq + 1;
        draft.state.cursor = draft.state.cursor_kind();
        if !rebuild
            && entries.is_empty()
            && history_op.is_none()
            && draft.state == previous.state
            && draft.meta == previous.meta
        {
            return Ok(DispatchOk {
                seq: previous.seq,
                rev: previous.rev,
                detached_count,
                warnings, created_ids: created,
                changed_ids: ids,
            });
        }
        if draft.state.control != previous.state.control {
            editor.control_epoch += 1;
        }
        if absorb_creation {
            editor.undo.pop();
        }
        let history =
            editor.commit_history(reset, history_op, entries, draft.state.gesture.is_none());
        let mut snapshot = self.scene(doc, &draft.state.active_page).snapshot(
            rev,
            seq,
            doc.clone(),
            draft.state.clone(),
            draft.meta.clone(),
            history,
        );
        if let Some(edit) = &draft.state.text_edit
            && let Some(item) = snapshot.display_list.iter().find(|i| i.node.id == edit.node)
        {
            snapshot.overlay.text_edit = self
                .text
                .lock()
                .get_or_insert_with(TextService::new)
                .edit_geometry(item, edit, &self.fonts);
        }
        let mut kinds = vec![];
        if rebuild {
            kinds.push(ChangeKind::Document);
        }
        if previous.state != snapshot.state {
            kinds.push(ChangeKind::Editor);
        }
        if previous.history != snapshot.history {
            kinds.push(ChangeKind::History);
        }
        if previous.meta != snapshot.meta {
            kinds.push(ChangeKind::Meta);
        }
        editor.current = draft;
        if !hover_only {
            if editor.log.len() == LOG_SIZE {
                editor.evicted_through = editor.log.pop_front().unwrap().seq;
            }
            editor.log.push_back(Change {
                seq,
                rev,
                origin,
                label,
                changed_ids: ids.clone(),
            });
        }
        self.published.store(Arc::new(snapshot));
        let event = Changed { seq, kinds };
        editor.subscribers.retain(|s| s.send(event.clone()).is_ok());
        Ok(DispatchOk {
            seq,
            rev,
            detached_count,
            warnings, created_ids: created,
            changed_ids: ids,
        })
    }

    pub fn document_tree(&self, depth: Option<usize>) -> serde_json::Value {
        self.published.load().document_tree(depth)
    }
    pub fn query_nodes(&self, filter: NodeFilter) -> Vec<NodeInfo> {
        self.query_pages(filter).unwrap_or_default()
    }
    pub fn query_pages(&self, filter: NodeFilter) -> ResultOf<Vec<NodeInfo>> {
        let snapshot = self.snapshot();
        if filter.page.as_deref() != Some("*") {
            return Ok(self
                .project(&snapshot, filter.page.as_deref())?
                .query_nodes(filter));
        }
        let mut nodes = vec![];
        let mut filter = filter;
        for page in &snapshot.document.pages {
            if filter.limit == Some(0) {
                break;
            }
            let found = self
                .project(&snapshot, Some(&page.id))?
                .query_nodes(filter.clone());
            if let Some(limit) = &mut filter.limit {
                *limit -= found.len();
            }
            nodes.extend(found);
        }
        Ok(nodes)
    }
    pub fn page_snapshot(&self, page: Option<&str>) -> ResultOf<Arc<RenderSnapshot>> {
        self.project(&self.snapshot(), page)
    }
    pub fn project(
        &self,
        snapshot: &Arc<RenderSnapshot>,
        page: Option<&str>,
    ) -> ResultOf<Arc<RenderSnapshot>> {
        let Some(id) = page.filter(|id| *id != snapshot.state.active_page) else {
            return Ok(snapshot.clone());
        };
        let doc = &snapshot.document;
        let page = &doc.pages[doc.page_index(id)?];
        let mut state = snapshot.state.clone();
        state.switch_page(doc, id);
        state.text_edit = None;
        state.gesture = None;
        let scene = Scene::build(
            doc,
            page,
            &mut self.text.lock(),
            &self.fonts,
            snapshot.images.clone(),
        );
        Ok(Arc::new(scene.snapshot(
            snapshot.rev,
            snapshot.seq,
            doc.clone(),
            state,
            snapshot.meta.clone(),
            snapshot.history.clone(),
        )))
    }
    pub fn node(&self, id: &str) -> Option<NodeInfo> {
        let snapshot = self.snapshot();
        self.project(&snapshot, Some(snapshot.document.node_page(id)?))
            .ok()?
            .node(id)
    }
    pub fn editor_state(&self) -> EditorState {
        self.published.load().state.clone()
    }
    pub fn hit_test(&self, point: Point, space: Space) -> Option<Hit> {
        self.published.load().hit_test(point, space)
    }
    pub fn hit_test_with_deep(&self, point: Point, space: Space, deep: bool) -> Option<Hit> {
        self.published.load().hit_test_with_deep(point, space, deep)
    }
    pub fn layer_rows(&self) -> Vec<LayerRow> {
        self.published.load().layer_rows()
    }
    pub fn inspector(&self) -> Vec<NodeInfo> {
        self.published.load().inspector()
    }
    pub fn history(&self) -> History {
        self.published.load().history.clone()
    }
    pub fn tool_camera(&self) -> ToolCamera {
        self.published.load().tool_camera()
    }
    pub fn doc_meta(&self) -> DocMeta {
        self.published.load().meta.clone()
    }
}

pub struct SvgTicket {
    origin: Origin,
    input: svg::ImportSvg,
    epoch: (u64, u64, PageId),
}

impl SvgTicket {
    pub fn prepare(&mut self) -> ResultOf<svg::PreparedSvg> {
        self.input.prepare()
    }
}

impl Session {
    pub fn svg_ticket(&self, origin: Origin, input: svg::ImportSvg) -> ResultOf<SvgTicket> {
        let mut editor = self.editor.lock();
        if let Origin::Agent { client } = &origin {
            editor.check_agent(client)?;
            if input.path.is_some() && matches!(&editor.current.state.control,
                Controller::Agent(a) if a.kind == AgentKind::Acp)
            {
                return Err(DispatchError::new(ErrorKind::UserOnly, "Panel imports require data"));
            }
        } else if let Controller::Agent(a) = &editor.current.state.control {
            return Err(agent_working(a));
        }
        let epoch = (editor.control_epoch, editor.current.meta.generation, editor.current.state.active_page.clone());
        Ok(SvgTicket { origin, input, epoch })
    }

    pub fn import_svg(&self, origin: Origin, input: svg::ImportSvg) -> ResultOf<svg::ImportedSvg> {
        let mut ticket = self.svg_ticket(origin, input)?;
        let prepared = ticket.prepare()?;
        self.commit_prepared_svg(ticket, prepared)
    }

    pub fn commit_prepared_svg(&self, ticket: SvgTicket, prepared: svg::PreparedSvg) -> ResultOf<svg::ImportedSvg> {
        let SvgTicket { origin, input, epoch } = ticket;
        let cmds = vec![Command::PasteNodes {
            fragment: String::new(), parent: input.parent, page: input.page,
            at: Some(Point { x: input.x.unwrap_or_default(), y: input.y.unwrap_or_default() }),
            offset: None,
        }];
        let result = self.dispatch_prepared_paste(origin, cmds, None, Some("Import SVG".into()),
            epoch, VecDeque::from([prepared.tree]), vec![])?;
        Ok(svg::ImportedSvg {
            node_id: result.created_ids[0].clone(), rev: result.rev, warnings: prepared.warnings,
        })
    }

    fn dispatch_prepared_paste(&self, origin: Origin, cmds: Vec<Command>, expected_rev: Option<u64>,
        label: Option<String>, epoch: (u64, u64, PageId),
        queue: VecDeque<clipboard::Prepared>, images: Vec<PreparedImage>) -> ResultOf<DispatchOk> {
        self.with_editor(|editor| {
            self.check_gate(editor, &origin, &cmds)?;
            if epoch != (editor.control_epoch, editor.current.meta.generation, editor.current.state.active_page.clone()) {
                return Err(DispatchError::new(ErrorKind::StaleRevision, "paste target changed"));
            }
            self.apply_locked_prepared(editor, origin, cmds, expected_rev, label,
                Some(PreparedFile::Clipboard(queue, images)))
        })
    }

    pub fn write_svg(&self, id: &str, path: &std::path::Path, svg: &str) -> ResultOf<()> {
        self.write_files(Some(id), [Ok((path.to_owned(), svg.as_bytes()))])
    }

    /// Stage every output before publishing any. Only the rename phase holds the editor lock.
    pub fn write_files<B: AsRef<[u8]>>(&self, client: Option<&str>,
        files: impl IntoIterator<Item = ResultOf<(std::path::PathBuf, B)>>) -> ResultOf<()> {
        use std::io::Write;
        let epoch = if let Some(id) = client {
            let mut editor = self.editor.lock();
            editor.check_agent(id)?;
            if matches!(&editor.current.state.control, Controller::Agent(a) if a.kind == AgentKind::Acp) {
                return Err(DispatchError::new(ErrorKind::UserOnly, "Panel exports must be inline"));
            }
            Some(editor.control_epoch)
        } else { None };
        let io = |e: std::io::Error| DispatchError::new(ErrorKind::Io, e.to_string());
        let mut staged = Vec::new();
        for file in files {
            let (path, bytes) = file?;
            let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(std::path::Path::new("."));
            let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(io)?;
            temp.write_all(bytes.as_ref()).map_err(io)?;
            temp.as_file().sync_all().map_err(io)?;
            staged.push((temp.into_temp_path(), path));
        }
        let mut editor = self.editor.lock();
        if let Some(id) = client {
            editor.check_agent(id)?;
            if epoch != Some(editor.control_epoch) {
                return Err(DispatchError::new(ErrorKind::StaleRevision, "export control changed"));
            }
        }
        for (temp, path) in staged {
            temp.persist(path).map_err(|e| io(e.error))?;
        }
        Ok(())
    }
}
