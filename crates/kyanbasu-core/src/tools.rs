//! Input is staged in the same transaction as the commands it produces.
use crate::*;
use crate::layout::flow_parent;
mod pen;
pub(crate) use pen::Pen;
use pen::{PointEdit, PointTarget};
use schemars::JsonSchema;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CursorKind {
    #[default]
    Default,
    Move,
    Crosshair,
    Text,
    Rotate,
    Grab,
    Grabbing,
    Resize(Handle),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, JsonSchema)]
pub struct InputState {
    pub modifiers: Modifiers,
    pub space: bool,
    pub(crate) pen: Option<Pen>,
    pen_down: Option<Point>,
    pen_cursor: Option<Point>,
    points: Option<PointEdit>,
    handle: Option<Handle>,
    drag: Option<Drag>,
}

#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
struct Drag {
    start: Point,
    last: Point,
    camera: Camera,
    action: Action,
}

#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
enum Action {
    Point(PointTarget),
    Pan,
    Guide { page: PageId, guide: RulerGuide, remove: bool },
    Marquee {
        start_world: Point,
        current_world: Point,
        press_selection: Vec<NodeId>,
        base_selection: Vec<NodeId>,
        click: Option<NodeId>,
        active: bool,
    },
    Rotate {
        targets: Vec<RotateTarget>,
        pivot: Point,
        start_angle: f64,
        multi: bool,
    },
    Draw {
        #[serde(skip)]
        #[schemars(skip)]
        snap: SnapDrag,
        tool: Tool,
        parent: Option<NodeId>,
        preview: Option<Rect>,
    },
    Transform {
        #[serde(skip)]
        #[schemars(skip)]
        snap: SnapDrag,
        nodes: Vec<Target>,
        #[serde(skip)]
        #[schemars(skip)]
        box_transform: Affine,
        box_size: (f64, f64),
        handle: Option<Handle>,
        click: Option<NodeId>,
        moved: bool,
        #[serde(skip)]
        insertion_bar: Option<(Point, Point)>,
    },
}

// Freeze world bounds and local origins, even if the selection changes mid-drag.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
struct Target {
    id: NodeId,
    local: Point,
    #[serde(skip)]
    #[schemars(skip)]
    transform: Affine,
    #[serde(skip)]
    #[schemars(skip)]
    parent_inv: Affine,
    size: (f64, f64),
}
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
struct RotateTarget {
    id: NodeId,
    centre_world: Point,
    rotation: f64,
    #[serde(skip)]
    #[schemars(skip)]
    parent_inv: Affine,
    size: (f64, f64),
}

impl InputState {
    pub(crate) fn snap_preview(&self) -> SnapResult {
        match self.drag.as_ref().map(|d| &d.action) {
            Some(Action::Draw { snap, .. } | Action::Transform { snap, .. }) => snap.result.clone(),
            _ => SnapResult::default(),
        }
    }
    pub(crate) fn guide_preview(&self, page: &Page) -> Vec<RulerGuide> {
        let mut guides = page.guides.clone();
        if let Some(Action::Guide { guide, remove, .. }) = self.drag.as_ref().map(|d| &d.action) {
            update_guide(&mut guides, guide, *remove);
        }
        guides
    }
    pub(crate) fn insertion_bar(&self) -> Option<(Point, Point)> {
        match &self.drag.as_ref()?.action {
            Action::Transform { insertion_bar, .. } => *insertion_bar,
            _ => None,
        }
    }
    pub(crate) fn preview(&self) -> Option<Rect> {
        match &self.drag.as_ref()?.action {
            Action::Draw { preview, .. } => *preview,
            _ => None,
        }
    }
    pub(crate) fn dragging(&self) -> bool {
        self.drag.is_some()
    }
    pub(crate) fn marquee(&self) -> Option<Rect> {
        match self.drag.as_ref().map(|d| &d.action) {
            Some(Action::Marquee { start_world, current_world, .. }) => Some(Rect {
                x: start_world.x.min(current_world.x),
                y: start_world.y.min(current_world.y),
                width: (start_world.x - current_world.x).abs(),
                height: (start_world.y - current_world.y).abs(),
            }),
            _ => None,
        }
    }
}

impl EditorState {
    pub(crate) fn finish_gesture(&mut self, cancel: bool) {
        if let Some(drag) = self.input.drag.take()
            && cancel
        {
            match drag.action {
                Action::Pan => self.camera = drag.camera,
                Action::Marquee { press_selection, .. } => self.selection = press_selection,
                _ => {}
            }
        }
    }

    pub(crate) fn cursor_kind(&self) -> CursorKind {
        use CursorKind::*;
        if matches!(self.control, Controller::Agent(_)) {
            return Default;
        }
        match self.input.drag.as_ref().map(|d| &d.action) {
            Some(Action::Point(_) | Action::Guide { .. }) => Move,
            Some(Action::Pan) => Grabbing,
            Some(Action::Marquee { .. }) => Crosshair,
            Some(Action::Draw { .. }) => Crosshair,
            Some(Action::Rotate { .. }) => Grabbing,
            Some(Action::Transform { handle, box_transform, .. }) => handle.map_or(Move, |h| Resize(cursor_handle(h, *box_transform))),
            None if self.input.space || self.tool == Tool::Hand => Grab,
            None if self.tool == Tool::Text => Text,
            None if self.tool != Tool::Select => Crosshair,
            None if self.input.points.is_some() => Default,
            None if self.hover.is_some() => match self.input.handle {
                Some(Handle::Rotate) => Rotate,
                Some(handle) => Resize(handle),
                None => Move,
            },
            None => Default,
        }
    }

    // A viewer shares selection and camera, but never drives the controller's tool or drag.
    pub(crate) fn lower_view(
        &mut self,
        event: InputEvent,
        scene: &Scene,
    ) -> ResultOf<Vec<Command>> {
        use InputEvent::*;
        let hit = |x, y| -> ResultOf<Option<NodeId>> {
            let p = self.camera.view_to_world(point(x, y)?);
            Ok(scene.hit(self, p).map(|h| h.id))
        };
        let mut out = vec![];
        match event {
            PointerMove { x, y, .. } | Hover { x, y } => {
                out.push(Command::SetHover { id: hit(x, y)? });
            }
            PointerDown {
                x, y, modifiers, ..
            } => {
                out.push(Command::SetSelection {
                    ids: hit(x, y)?.into_iter().collect(),
                    mode: if modifiers.shift {
                        SelectionMode::Toggle
                    } else {
                        SelectionMode::Replace
                    },
                });
            }
            PointerCancel => {
                self.zoom_activity = None;
                out.push(Command::SetHover { id: None });
            }
            PointerUp { .. } | Key { .. } => {}
            Wheel {
                x,
                y,
                dx,
                dy,
                mode,
                modifiers,
            } => {
                let p = point(x, y)?;
                require(dx.is_finite() && dy.is_finite(), "wheel")?;
                let (sx, sy) = match mode {
                    WheelMode::Points => (1., 1.),
                    WheelMode::Lines => (16., 16.),
                    WheelMode::Pages => (self.viewport.width, self.viewport.height),
                };
                let mut c = self.camera;
                if modifiers.ctrl || modifiers.meta {
                    c = c.anchored_zoom(p, (-dy * sy * 0.005).exp_m1());
                    if c.zoom != self.camera.zoom {
                        use std::time::{Duration, Instant};
                        // Wheel events have no end phase.
                        self.zoom_activity = Some(ZoomActivity::WheelUntil(
                            Instant::now() + Duration::from_millis(120),
                        ));
                    }
                } else {
                    c.x -= dx * sx;
                    c.y -= dy * sy;
                }
                out.push(camera(c));
            }
            Pinch { x, y, delta, phase } => {
                require(delta.is_finite(), "pinch")?;
                self.zoom_activity =
                    matches!(phase, Phase::Start | Phase::Update).then_some(ZoomActivity::Pinch);
                if phase != Phase::Cancel {
                    out.push(camera(self.camera.anchored_zoom(point(x, y)?, delta)));
                }
            }
        }
        Ok(out)
    }

    pub(crate) fn lower(
        &mut self,
        event: InputEvent,
        doc: &Document,
        scene: &Scene,
        text: &mut TextService,
    ) -> ResultOf<Vec<Command>> {
        use InputEvent::*;
        let mut out = vec![];
        if let Some(edit) = &self.text_edit {
            match &event {
                Key { key, down: true, .. } if key.eq_ignore_ascii_case("escape") =>
                    return Ok(vec![Command::EndTextEdit { commit: false }]),
                Key { key, down: true, modifiers }
                    if modifiers.meta && !modifiers.shift && !modifiers.alt && !modifiers.ctrl
                        && edit.composition.is_none() && edit.anchor != edit.caret =>
                {
                    let NodeKind::Text { spans, font_weight, italic, underline, .. } =
                        &doc.nodes[&edit.node].kind else { return Ok(out) };
                    let start = edit.anchor.min(edit.caret);
                    let end = edit.anchor.max(edit.caret);
                    let key = key.to_ascii_lowercase();
                    let enabled = |s: &TextSpanStyle| match key.as_str() {
                        "b" => s.font_weight.unwrap_or(*font_weight) >= 700,
                        "i" => s.italic.unwrap_or(*italic),
                        "u" => s.underline.unwrap_or(*underline),
                        _ => false,
                    };
                    let mut covered = 0;
                    let all = spans.iter().filter(|s| s.start < end && start < s.end).all(|s| {
                        covered += end.min(s.end) - start.max(s.start);
                        enabled(&s.style)
                    }) && (covered == end - start || enabled(&TextSpanStyle::default()));
                    let mut style = TextSpanStyle::default();
                    match key.as_str() {
                        "b" => style.font_weight = Some(if all { 400 } else { 700 }),
                        "i" => style.italic = Some(!all),
                        "u" => style.underline = Some(!all),
                        _ => return Ok(out),
                    }
                    return Ok(vec![Command::FormatText { id: edit.node.clone(), start, end, style }]);
                }
                Key { .. } => return Ok(out),
                PointerDown { x, y, clicks, modifiers } => {
                    let p = self.camera.view_to_world(point(*x, *y)?);
                    if !scene.press_hit(self, p, true, false).is_some_and(|h| h.id == edit.node) {
                        return Ok(vec![Command::EndTextEdit { commit: true }, select(vec![])]);
                    }
                    if edit.composition.is_none() {
                        out.push(edit.select_at(doc, scene, text, p, *clicks, modifiers.shift)?);
                        self.text_edit.as_mut().unwrap().selecting = *clicks <= 1;
                    }
                    return Ok(out);
                }
                PointerMove { x, y, .. } | PointerUp { x, y } if edit.selecting => {
                    if edit.composition.is_none() {
                        let p = self.camera.view_to_world(point(*x, *y)?);
                        out.push(edit.select_at(doc, scene, text, p, 1, true)?);
                    }
                    if matches!(event, PointerUp { .. }) {
                        self.text_edit.as_mut().unwrap().selecting = false;
                    }
                    return Ok(out);
                }
                PointerCancel => self.text_edit.as_mut().unwrap().selecting = false,
                _ => {}
            }
        }
        match event {
            PointerDown {
                x, y, modifiers, clicks
            } => {
                debug_assert!(!self.input.dragging());
                self.input.modifiers = modifiers;
                self.input.handle = None;
                out.push(Command::SetHover { id: None });
                self.press(point(x, y)?, clicks, doc, scene, &mut out)?;
            }
            PointerMove { x, y, modifiers } => {
                self.input.modifiers = modifiers;
                let p = point(x, y)?;
                if let Some(drag) = &mut self.input.drag {
                    drag.update(p, modifiers, false, doc, scene, &mut out)?;
                } else {
                    self.hover_at(p, scene, &mut out);
                }
            }
            Hover { x, y } => self.hover_at(point(x, y)?, scene, &mut out),
            PointerUp { x, y } => {
                let p = point(x, y)?;
                if let Some(start) = self.input.pen_down.take() {
                    self.place_point(start, self.camera.view_to_world(p), doc, scene, &mut out)?;
                } else if let Some(mut drag) = self.input.drag.take() {
                    drag.update(p, self.input.modifiers, true, doc, scene, &mut out)?;
                    out.push(Command::CommitGesture);
                }
            }
            PointerCancel => {
                self.zoom_activity = None;
                self.cancel(&mut out);
                // Keep the drag until CancelGesture restores a pan's camera.
                self.input = InputState {
                    drag: self.input.drag.take(),
                    // Refocusing the canvas can cancel the pointer between clicks.
                    // Only the in-flight press is transient, not the placed anchors.
                    pen: self.input.pen.take(),
                    points: self.input.points.take(),
                    ..Default::default()
                };
                out.push(Command::SetHover { id: None });
            }
            Wheel { .. } | Pinch { .. } => return self.lower_view(event, scene),
            Key {
                key,
                down,
                modifiers,
            } => {
                self.input.modifiers = modifiers;
                let key = key.to_ascii_lowercase();
                if key == " " || key == "space" {
                    self.input.space = down;
                } else if down && key == "escape" {
                    if self.gesture.is_some() {
                        self.cancel(&mut out);
                    } else {
                        self.input.end_path();
                        if self.tool == Tool::Pen { out.push(Command::SetTool { tool: Tool::Select }); }
                    }
                } else if let Some(drag) = &mut self.input.drag {
                    if matches!(key.as_str(), "shift" | "meta" | "command") {
                        drag.update(drag.last, modifiers, false, doc, scene, &mut out)?;
                    }
                } else if down {
                    if self.tool == Tool::Pen && matches!(key.as_str(), "enter" | "return") {
                        out.push(Command::SetTool { tool: Tool::Select });
                    } else if self.input.points.is_some() && matches!(key.as_str(), "delete" | "backspace") {
                        self.delete_point(doc, &mut out)?;
                    } else {
                        self.shortcut(&key, doc, scene, &mut out)?;
                    }
                }
            }
        }
        Ok(out)
    }

    fn hover_at(&mut self, p: Point, scene: &Scene, out: &mut Vec<Command>) {
        if self.tool == Tool::Pen {
            self.input.pen_cursor = Some(self.camera.view_to_world(p));
            return;
        }
        let hit = scene.hit(self, self.camera.view_to_world(p));
        self.input.handle = hit.as_ref().and_then(|h| h.handle).map(|handle| {
            scene.selection_box(self).map_or(handle, |b| cursor_handle(handle, b.transform))
        });
        out.push(Command::SetHover {
            id: hit.map(|h| h.id),
        });
    }

    fn cancel(&self, out: &mut Vec<Command>) {
        if self.gesture.is_some() {
            out.push(Command::CancelGesture);
        }
    }

    fn shortcut(&self, key: &str, doc: &Document, scene: &Scene, out: &mut Vec<Command>) -> ResultOf<()> {
        let m = self.input.modifiers;
        if m.ctrl || (m.meta && (m.alt || m.shift || key != "a")) {
            return Ok(());
        }
        if m.meta {
            let parent = self.selection.first().and_then(|id| doc.get(id).ok()).and_then(|n| n.parent.clone());
            let ids = if let Some(parent) = parent {
                doc.get(&parent)?.kind.children().to_vec()
            } else {
                doc.page(&self.active_page)?.roots.clone()
            };
            let ids = ids.into_iter().filter(|id| selectable(doc, id)).collect();
            out.push(select(ids));
            return Ok(());
        }
        if m.alt {
            let ids: Vec<_> = self.selection.iter().filter(|id| !scene.locked(id)).cloned().collect();
            if ids.is_empty() { return Ok(()); }
            let ids = doc.top_level(&ids)?;
            if m.shift {
                if ids.len() < 3 || !matches!(key, "h" | "v") { return Ok(()); }
                out.push(Command::DistributeNodes { ids, axis: if key == "h" { DistributionAxis::Horizontal } else { DistributionAxis::Vertical }, spacing: None });
                return Ok(());
            }
            let align = match key { "a" => Some(Align::Left), "d" => Some(Align::Right), "w" => Some(Align::Top), "s" => Some(Align::Bottom), "h" => Some(Align::Center), "v" => Some(Align::Middle), _ => None };
            if let Some(align) = align
                && (ids.len() > 1 || doc.get(&ids[0])?.parent.is_some())
            {
                out.push(Command::AlignNodes { ids, align, to: None });
            }
            return Ok(());
        }
        if m.shift && matches!(key, "h" | "v") {
            let ids: Vec<_> = self.selection.iter().filter(|id| !scene.locked(id)).cloned().collect();
            if !ids.is_empty() {
                let axis = if key == "h" { Axis::Horizontal } else { Axis::Vertical };
                out.push(Command::FlipNodes { ids, axis });
            }
            return Ok(());
        }
        let tool = match key {
            "v" => Tool::Select,
            "f" => Tool::Frame,
            "r" if !m.shift => Tool::Rectangle,
            "o" => Tool::Ellipse,
            "t" => Tool::Text,
            "p" => Tool::Pen,
            "h" => Tool::Hand,
            _ if self.selection.is_empty() => return Ok(()),
            "delete" | "backspace" => {
                out.push(Command::DeleteNodes {
                    ids: self.selection.clone(),
                });
                return Ok(());
            }
            _ => {
                let step = if self.input.modifiers.shift { 10. } else { 1. };
                let (dx, dy) = match key {
                    "arrowleft" => (-step, 0.),
                    "arrowright" => (step, 0.),
                    "arrowup" => (0., -step),
                    "arrowdown" => (0., step),
                    _ => return Ok(()),
                };
                for id in doc.top_level(&self.selection)? {
                    let n = doc.get(&id)?;
                    let delta = parent_inverse(scene, doc, &id)?.linear_apply(Vec2 { x: dx, y: dy });
                    let patch = NodePatch {
                        x: Some(n.x + delta.x),
                        y: Some(n.y + delta.y),
                        ..Default::default()
                    };
                    out.push(Command::UpdateNode { ignore_constraints: false, id, patch });
                }
                return Ok(());
            }
        };
        out.push(Command::SetTool { tool });
        Ok(())
    }

    fn press(
        &mut self,
        start: Point,
        clicks: u32,
        doc: &Document,
        scene: &Scene,
        out: &mut Vec<Command>,
    ) -> ResultOf<()> {
        let p = self.camera.view_to_world(start);
        let tool = if self.input.space {
            Tool::Hand
        } else {
            self.tool
        };
        let page = doc.page(&self.active_page)?;
        if self.view_options.show_rulers {
            let guide = if start.y < 20. || start.x < 20. {
                Some(RulerGuide {
                    id: uuid::Uuid::new_v4().to_string(),
                    axis: if start.y < 20. { Axis::Horizontal } else { Axis::Vertical },
                    position: 0.,
                })
            } else if tool == Tool::Select {
                page.guides.iter().rev().find(|g| {
                    (guide_position(g.axis, p) - g.position).abs() * self.camera.zoom <= 3.
                }).cloned()
            } else { None };
            if let Some(guide) = guide {
                self.input.drag = Some(Drag {
                    start, last: start, camera: self.camera,
                    action: Action::Guide { page: page.id.clone(), guide, remove: start.y < 20. || start.x < 20. },
                });
                out.push(Command::BeginGesture { label: "Ruler Guide".into() });
                return Ok(());
            }
        }
        let (label, action) = match tool {
            Tool::Pen => {
                self.input.pen_down = Some(p);
                self.input.pen_cursor = Some(p);
                return Ok(());
            }
            Tool::Hand => ("Pan", Action::Pan),
            Tool::Text => {
                create(
                    tool,
                    Rect {
                        x: p.x,
                        y: p.y,
                        width: 100.,
                        height: 20.,
                    },
                    scene.frame_at(p),
                    scene,
                    out,
                )?;
                return Ok(());
            }
            Tool::Frame | Tool::Rectangle | Tool::Ellipse => (
                "Create",
                Action::Draw {
                    snap: SnapDrag::new(doc, page, scene, &[], scene.frame_at(p).as_deref(),
                        Rect { x:p.x, y:p.y, ..Default::default() }, Some(Handle::BottomRight), self.view_options, self.camera.zoom),
                    tool,
                    parent: scene.frame_at(p),
                    preview: None,
                },
            ),
            Tool::Select => {
                if self.press_point(start, p, clicks, doc, scene, out)? { return Ok(()); }
                let Some(Hit { id, handle }) = scene.press_hit(self, p, self.input.modifiers.meta, clicks == 2) else {
                    self.input.drag = Some(Drag { start, last: start, camera: self.camera, action: Action::Marquee {
                        start_world: p, current_world: p, press_selection: self.selection.clone(), base_selection: self.input.modifiers.shift.then(|| self.selection.clone()).unwrap_or_default(), click: None, active: false,
                    }});
                    out.push(Command::BeginGesture { label: "Select".into() });
                    return Ok(());
                };
                if clicks == 2 && matches!(doc.get(&id)?.kind, NodeKind::Text { .. }) {
                    out.push(select(vec![id.clone()]));
                    out.push(Command::BeginTextEdit { id, created_empty: false });
                    return Ok(());
                }
                if handle.is_none() && self.input.modifiers.shift {
                    out.push(Command::SetSelection {
                        ids: vec![id],
                        mode: SelectionMode::Toggle,
                    });
                    return Ok(());
                }
                let selected = self.selection.contains(&id);
                let body_marquee = handle.is_none()
                    && !selected
                    && doc.get(&id)?.parent.is_none()
                    && matches!(&doc.get(&id)?.kind, NodeKind::Frame { children, .. } if !children.is_empty());
                if body_marquee {
                    out.push(select(vec![id.clone()]));
                    self.input.drag = Some(Drag { start, last: start, camera: self.camera, action: Action::Marquee {
                        start_world: p, current_world: p, press_selection: self.selection.clone(), base_selection: vec![], click: Some(id), active: false,
                    }});
                    out.push(Command::BeginGesture { label: "Select".into() });
                    return Ok(());
                }
                let click =
                    (selected && self.selection.len() > 1 && handle.is_none()).then(|| id.clone());
                // The hit itself is unlocked. Layer selection can also include
                // locked siblings or descendants of locked frames.
                // A flow drag targets the pressed child, even in a mixed selection.
                let flow_drag = handle.is_none() && self.selection.len() > 1
                    && self.selection.iter().any(|key| flow_parent(doc, &doc.nodes[key]).is_some());
                let ids = if selected && !flow_drag {
                    self.selection
                        .iter()
                        .filter(|key| !scene.locked(key))
                        .cloned()
                        .collect()
                } else {
                    out.push(select(vec![id.clone()]));
                    vec![id.clone()]
                };
                let top_ids = doc.top_level(&ids)?;
                let mut transform_ids = vec![];
                for key in &top_ids {
                    if handle.is_some() && handle != Some(Handle::Rotate) {
                        resize_targets(doc, key, &mut transform_ids);
                    } else {
                        transform_ids.push(key.clone());
                    }
                }
                let mut nodes = vec![];
                for key in transform_ids {
                    if scene.locked(&key) { continue; }
                    let n = doc.get(&key)?;
                    nodes.push(Target {
                        local: Point { x: n.x, y: n.y },
                        id: key.clone(),
                        transform: scene.transform(&key)?,
                        parent_inv: parent_inverse(scene, doc, &key)?,
                        size: (n.width, n.height),
                    });
                }
                // Instance structure follows the main. Keep the selection above,
                // but never start a reorder that cannot commit.
                if handle.is_none() && let [target] = nodes.as_slice()
                {
                    let n = doc.get(&target.id)?;
                    if n.source.is_some() && flow_parent(doc, n).is_some() {
                        return Ok(());
                    }
                }
                let bounds = scene.bounds(Some(&top_ids)).unwrap();
                let box_bounds = scene.selection_box(self).unwrap_or(OrientedBox { transform: Affine::translate(bounds.x, bounds.y), size: (bounds.width, bounds.height) });
                if handle == Some(Handle::Rotate) {
                    let selected = self.selection.iter().filter(|id| ids.contains(id)).cloned().collect::<Vec<_>>();
                    let (pivot, multi) = if selected.len() > 1 {
                        let b = scene.selection_box(self).unwrap_or(OrientedBox { transform: Affine::translate(bounds.x, bounds.y), size: (bounds.width, bounds.height) });
                        (b.transform.apply(Point { x: b.size.0 / 2., y: b.size.1 / 2. }), true)
                    } else {
                        let t = scene.transform(&id)?;
                        let size = scene.size(&id)?;
                        (t.apply(Point { x: size.0 / 2., y: size.1 / 2. }), false)
                    };
                    let start_angle = (p.y - pivot.y).atan2(p.x - pivot.x);
                    let targets = nodes.iter().map(|t| {
                        let n = doc.get(&t.id).expect("target exists");
                        RotateTarget { id: t.id.clone(), centre_world: t.transform.apply(Point { x: n.width / 2., y: n.height / 2. }), rotation: n.rotation, parent_inv: t.parent_inv, size: (n.width, n.height) }
                    }).collect();
                    self.input.drag = Some(Drag { start, last: start, camera: self.camera, action: Action::Rotate { targets, pivot, start_angle, multi } });
                    out.push(Command::BeginGesture { label: "Rotate".into() });
                    return Ok(());
                }
                (
                    if handle.is_some() { "Resize" } else { "Move" },
                    Action::Transform {
                        snap: SnapDrag::new(doc, page, scene, &top_ids, None, bounds, handle, self.view_options, self.camera.zoom),
                        nodes,
                        box_transform: box_bounds.transform,
                        box_size: box_bounds.size,
                        handle,
                        click,
                        moved: false,
                        insertion_bar: None,
                    },
                )
            }
        };
        self.input.drag = Some(Drag {
            start,
            last: start,
            camera: self.camera,
            action,
        });
        out.push(Command::BeginGesture {
            label: label.into(),
        });
        Ok(())
    }
}

fn selectable(doc: &Document, id: &str) -> bool {
    let mut current = Some(id);
    while let Some(key) = current {
        let Ok(node) = doc.get(key) else { return false; };
        if node.locked || !node.visible { return false; }
        current = node.parent.as_deref();
    }
    true
}

// Groups fit at commit. Frames resize as units and keep child-local geometry.
fn resize_targets(doc: &Document, id: &NodeId, out: &mut Vec<NodeId>) {
    let n = &doc.nodes[id];
    if let NodeKind::Group { children } = &n.kind {
        if [n.layout_sizing.horizontal, n.layout_sizing.vertical].contains(&SizingMode::Fill) {
            out.push(id.clone());
        }
        for child in children {
            resize_targets(doc, child, out);
        }
    } else {
        out.push(id.clone());
    }
}

fn guide_position(axis: Axis, p: Point) -> f64 {
    if axis == Axis::Horizontal { p.y } else { p.x }
}
fn update_guide(guides: &mut Vec<RulerGuide>, guide: &RulerGuide, remove: bool) {
    if remove {
        guides.retain(|g| g.id != guide.id);
    } else if let Some(g) = guides.iter_mut().find(|g| g.id == guide.id) {
        *g = guide.clone();
    } else {
        guides.push(guide.clone());
    }
}

impl Drag {
    fn update(
        &mut self,
        p: Point,
        modifiers: Modifiers,
        end: bool,
        doc: &Document,
        scene: &Scene,
        out: &mut Vec<Command>,
    ) -> ResultOf<()> {
        let Modifiers { shift, alt, meta, .. } = modifiers;
        self.last = p;
        let dx = p.x - self.start.x;
        let dy = p.y - self.start.y;
        let (x, y) = (dx / self.camera.zoom, dy / self.camera.zoom);
        match &mut self.action {
            Action::Point(target) => {
                if dx != 0. || dy != 0. || target.moved {
                    target.update(self.camera.view_to_world(p), doc, scene, out)?;
                }
            }
            Action::Pan => out.push(camera(Camera::new(
                self.camera.x + dx,
                self.camera.y + dy,
                self.camera.zoom,
            ))),
            Action::Marquee { start_world, current_world, press_selection: _, base_selection, click, active } => {
                let world = self.camera.view_to_world(p);
                *current_world = world;
                if !*active && dx.hypot(dy) < 2. {
                    if end {
                        if let Some(id) = click.take() { out.push(select(vec![id])); }
                        else { out.push(select(base_selection.clone())); }
                    }
                    return Ok(());
                }
                *active = true;
                let marquee = Rect { x: start_world.x.min(world.x), y: start_world.y.min(world.y), width: (start_world.x-world.x).abs(), height: (start_world.y-world.y).abs() };
                let mut ids = base_selection.clone();
                for id in scene.marquee_hits(doc, marquee) {
                    if !ids.contains(&id) { ids.push(id); }
                }
                out.push(Command::SetSelection { ids, mode: SelectionMode::Replace });
            }
            Action::Rotate { targets, pivot, start_angle, multi } => {
                let world = self.camera.view_to_world(p);
                let angle = (world.y - pivot.y).atan2(world.x - pivot.x);
                let mut delta = (angle - *start_angle).to_degrees();
                while delta > 180. { delta -= 360.; }
                while delta <= -180. { delta += 360.; }
                let turn = if shift {
                    if *multi { (delta / 15.).round() * 15. } else {
                        let base = targets.first().map_or(0., |t| t.rotation * t.parent_inv.det().signum());
                        ((base + delta) / 15.).round() * 15. - base
                    }
                } else { delta };
                let (sin, cos) = turn.to_radians().sin_cos();
                for target in targets {
                    let d = Point { x: target.centre_world.x - pivot.x, y: target.centre_world.y - pivot.y };
                    let centre = Point { x: pivot.x + cos * d.x - sin * d.y, y: pivot.y + sin * d.x + cos * d.y };
                    let local = target.parent_inv.apply(centre);
                    let free = flow_parent(doc, doc.get(&target.id)?).is_none();
                    out.push(Command::UpdateNode { ignore_constraints: false, id: target.id.clone(), patch: NodePatch { x: free.then_some(local.x - target.size.0 / 2.), y: free.then_some(local.y - target.size.1 / 2.), rotation: Some(target.rotation + turn * target.parent_inv.det().signum()), ..Default::default() } });
                }
            }
            Action::Guide { page, guide, remove } => {
                if dx == 0. && dy == 0. && end { return Ok(()); }
                *remove = p.x < 20. || p.y < 20.;
                guide.position = guide_position(guide.axis, self.camera.view_to_world(p));
                if end {
                    let original = &doc.page(page)?.guides;
                    let mut guides = original.clone();
                    update_guide(&mut guides, guide, *remove);
                    if guides != *original {
                        out.push(Command::SetPageGuides { id: page.clone(), guides });
                    }
                }
            }
            Action::Draw {
                snap, tool,
                parent,
                preview,
            } => {
                let Point { x, y } = snap.update(x, y, meta);
                let a = self.camera.view_to_world(self.start);
                let rect = Rect {
                    x: a.x + x.min(0.),
                    y: a.y + y.min(0.),
                    width: x.abs(),
                    height: y.abs(),
                };
                *preview = (rect.width >= 0.01 && rect.height >= 0.01).then_some(rect);
                if end && preview.is_some() {
                    create(*tool, rect, parent.clone(), scene, out)?;
                }
            }
            Action::Transform {
                snap, nodes,
                box_transform,
                box_size,
                handle,
                click,
                moved,
                insertion_bar,
            } => {
                if !*moved && dx.hypot(dy) < 2. {
                    if end && let Some(id) = click.take() {
                        out.push(select(vec![id]));
                    }
                    return Ok(());
                }
                *moved = true;
                if handle.is_none() && let [target] = nodes.as_slice()
                    && let Some(frame) = flow_parent(doc, doc.get(&target.id)?)
                {
                    let local = target.parent_inv.apply(self.camera.view_to_world(p));
                    if local.x >= 0. && local.x <= frame.width && local.y >= 0. && local.y <= frame.height {
                        let Some((index, a, b)) = insertion(doc, frame, &target.id, local) else { return Ok(()) };
                        let world = scene.transform(&frame.id)?;
                        *insertion_bar = Some((world.apply(a), world.apply(b)));
                        if end && frame.kind.children()[index] != target.id {
                            out.push(Command::MoveNodes { page: None, ids: vec![target.id.clone()], parent: Some(frame.id.clone()), index: Some(index), preserve_world: true });
                        }
                    } else {
                        *insertion_bar = None;
                        if end {
                            let centre = target.transform.apply(Point { x: target.size.0 / 2., y: target.size.1 / 2. });
                            out.push(Command::MoveNodes { page: None, ids: vec![target.id.clone()], parent: None, index: None, preserve_world: true });
                            out.push(Command::UpdateNode { ignore_constraints: false, id: target.id.clone(), patch: NodePatch {
                                x: Some(centre.x + x - target.size.0 / 2.), y: Some(centre.y + y - target.size.1 / 2.), ..Default::default()
                            } });
                        }
                    }
                    return Ok(());
                }
                let Point { x, y } = snap.update(x, y, meta);
                if let Some(h) = *handle
                    && h != Handle::Rotate
                    && nodes.len() == 1 && nodes[0].transform == *box_transform && nodes[0].size == *box_size
                {
                    let target = &nodes[0];
                    let n = doc.get(&target.id)?;
                    let mut patch = rotated_resize_patch(target, n, h, x, y, shift, alt);
                    resize_axes(doc, n, target.size, &mut patch);
                    if patch.width.is_some() || patch.height.is_some() {
                        out.push(Command::UpdateNode { ignore_constraints: meta, id: target.id.clone(), patch });
                    }
                    return Ok(());
                }
                if let Some(h) = *handle {
                    let box_inv = box_transform.inverse().unwrap_or(Affine::IDENTITY);
                    let delta = box_inv.linear_apply(Vec2 { x, y });
                    let r = resized(Rect { x: 0., y: 0., width: box_size.0, height: box_size.1 }, h, delta.x, delta.y, shift);
                    let sx = r.width / box_size.0;
                    let sy = r.height / box_size.1;
                    for target in nodes.iter() {
                        let n = doc.get(&target.id)?;
                        let centre = target.transform.apply(Point { x: target.size.0 / 2., y: target.size.1 / 2. });
                        let q = box_inv.apply(centre);
                        let q2 = Point { x: r.x + (q.x * sx), y: r.y + (q.y * sy) };
                        let world_centre = box_transform.apply(q2);
                        let phi = (target.transform.rotation_deg() - box_transform.rotation_deg()).to_radians();
                        let (sin, cos) = phi.sin_cos();
                        let quarter = ((phi.to_degrees() / 90.).round() * 90. - phi.to_degrees()).abs() < 1e-7;
                        let (width, height) = if quarter && cos.abs() < 1e-7 { (target.size.0 * sy.abs(), target.size.1 * sx.abs()) } else if quarter { (target.size.0 * sx.abs(), target.size.1 * sy.abs()) } else { (target.size.0 * (sx * cos).hypot(sy * sin), target.size.1 * (sx * sin).hypot(sy * cos)) };
                        // Release changed Fill axes before scaling descendants. Group
                        // geometry itself is fitted from those descendants at commit.
                        if matches!(n.kind, NodeKind::Group { .. }) {
                            let mut sizing = n.layout_sizing;
                            if (width - target.size.0).abs() > 1e-9 { sizing.horizontal = SizingMode::Fixed; }
                            if (height - target.size.1).abs() > 1e-9 { sizing.vertical = SizingMode::Fixed; }
                            if sizing != n.layout_sizing {
                                out.push(Command::UpdateNode { ignore_constraints: meta, id: target.id.clone(), patch: NodePatch {
                                    layout_sizing: Some(sizing), ..Default::default()
                                } });
                            }
                            continue;
                        }
                        let local = target.parent_inv.apply(world_centre);
                        let mut patch = NodePatch { x: Some(local.x - width / 2.), y: Some(local.y - height / 2.), width: Some(width.max(0.01)), height: Some(height.max(0.01)), sizing: matches!(n.kind, NodeKind::Text { .. }).then_some(TextSizing::Fixed), ..Default::default() };
                        resize_axes(doc, n, target.size, &mut patch);
                        out.push(Command::UpdateNode { ignore_constraints: meta, id: target.id.clone(), patch });
                    }
                    return Ok(());
                }
                for target in nodes {
                    let delta = target.parent_inv.linear_apply(Vec2 { x, y });
                    let n = doc.get(&target.id)?;
                    let patch = NodePatch {
                        x: Some(target.local.x + delta.x),
                        y: Some(target.local.y + delta.y),
                        ..Default::default()
                    };
                    if patch.x != Some(n.x) || patch.y != Some(n.y) {
                        out.push(Command::UpdateNode { ignore_constraints: false, id: target.id.clone(), patch });
                    }
                }
            }
        }
        Ok(())
    }
}

fn resize_axes(doc: &Document, n: &Node, start: (f64, f64), patch: &mut NodePatch) {
    if flow_parent(doc, n).is_some() {
        patch.x = None;
        patch.y = None;
    }
    // Re-send changed frame axes when Command toggles at a stationary pointer.
    let frame = matches!(n.kind, NodeKind::Frame { .. } | NodeKind::Instance { .. });
    if (!frame || (start.0 - n.width).abs() < 1e-9) && patch.width.is_some_and(|w| (w - n.width).abs() < 1e-9) {
        patch.width = None;
    }
    if (!frame || (start.1 - n.height).abs() < 1e-9) && patch.height.is_some_and(|h| (h - n.height).abs() < 1e-9) {
        patch.height = None;
    }
}

// Nearest flow box on the pointer's line. MoveNodes indexes the full list after detach.
fn insertion(
    doc: &Document,
    frame: &Node,
    dragged: &str,
    p: Point,
) -> Option<(usize, Point, Point)> {
    let layout = frame.layout().unwrap();
    let a = usize::from(layout.direction == LayoutDirection::Vertical);
    let b = 1 - a;
    let pointer = [p.x, p.y];
    let mut best = (f64::INFINITY, f64::INFINITY);
    let mut result = None;
    let mut removed = 0;
    for (i, id) in frame.kind.children().iter().enumerate() {
        let n = &doc.nodes[id];
        if !n.visible || n.layout_positioning == LayoutPositioning::Absolute {
            continue;
        }
        let centre = [n.x + n.width / 2., n.y + n.height / 2.];
        let half = layout::extent(n, b) / 2.;
        let delta = pointer[a] - centre[a];
        let cross = if layout.wrap {
            ((pointer[b] - centre[b]).abs() - half).max(0.)
        } else {
            0.
        };
        let score = (cross, (delta.abs() - layout::extent(n, a) / 2.).max(0.));
        if score < best {
            best = score;
            let after = delta > 0.;
            let edge = centre[a] + (if after { 0.5 } else { -0.5 }) * layout::extent(n, a);
            let point = |v| {
                if a == 0 {
                    Point { x: edge, y: v }
                } else {
                    Point { x: v, y: edge }
                }
            };
            result = Some((
                i - removed + usize::from(after && id != dragged),
                point(centre[b] - half),
                point(centre[b] + half),
            ));
        }
        if id == dragged {
            removed = 1;
        }
    }
    result
}

fn parent_inverse(scene: &Scene, doc: &Document, id: &str) -> ResultOf<Affine> {
    inverse_for_parent(scene, doc.get(id)?.parent.as_deref())
}

impl TextEdit {
    fn select_at(&self, doc: &Document, scene: &Scene, text: &mut TextService,
                 world: Point, clicks: u32, extend: bool) -> ResultOf<Command> {
        use parley::editing::{Cursor, Selection};
        let p = inverse_for_parent(scene, Some(&self.node))?.apply(world);
        let (x, y) = (p.x as f32, p.y as f32);
        let layout = text.shaped(doc.get(&self.node)?)
            .ok_or_else(|| DispatchError::invalid("id", "expected text"))?;
        let selection = match clicks {
            0 | 1 => Selection::from(Cursor::from_point(layout, x, y)),
            2 => Selection::word_from_point(layout, x, y),
            _ => Selection::line_from_point(layout, x, y),
        };
        let content = doc.content(&self.node)?;
        let scalar = |cursor: Cursor| content[..cursor.index()].chars().count();
        Ok(Command::SetTextSelection {
            anchor: if extend { self.anchor } else { scalar(selection.anchor()) },
            caret: scalar(selection.focus()),
        })
    }
}

fn inverse_for_parent(scene: &Scene, parent: Option<&str>) -> ResultOf<Affine> {
    let Some(id) = parent else { return Ok(Affine::IDENTITY); };
    scene.transform(id)?.inverse().ok_or_else(|| DispatchError::invalid("transform", "singular transform"))
}

fn rotated_resize_patch(
    target: &Target,
    n: &Node,
    handle: Handle,
    dx: f64,
    dy: f64,
    shift: bool,
    alt: bool,
) -> NodePatch {
    let local_delta = target.transform.inverse().map_or(Vec2 { x: dx, y: dy }, |t| t.linear_apply(Vec2 { x: dx, y: dy }));
    let old = Rect { x: 0., y: 0., width: target.size.0, height: target.size.1 };
    let r = resized(old, handle, local_delta.x, local_delta.y, shift);
    let anchor_old = if alt {
        Point { x: target.size.0 / 2., y: target.size.1 / 2. }
    } else {
        let (hx, hy) = handle_sign(handle);
        Point { x: if hx > 0. { 0. } else if hx < 0. { target.size.0 } else { target.size.0 / 2. }, y: if hy > 0. { 0. } else if hy < 0. { target.size.1 } else { target.size.1 / 2. } }
    };
    let (hx, hy) = handle_sign(handle);
    let anchor_new = if alt {
        Point { x: r.width / 2., y: r.height / 2. }
    } else {
        Point { x: if hx > 0. { 0. } else if hx < 0. { r.width } else { r.width / 2. }, y: if hy > 0. { 0. } else if hy < 0. { r.height } else { r.height / 2. } }
    };
    let anchor_parent = target.parent_inv.apply(target.transform.apply(anchor_old));
    let rot = n.orientation();
    let offset = rot.linear_apply(Vec2 { x: anchor_new.x - r.width / 2., y: anchor_new.y - r.height / 2. });
    let centre = Point { x: anchor_parent.x - offset.x, y: anchor_parent.y - offset.y };
    NodePatch { x: Some(centre.x - r.width / 2.), y: Some(centre.y - r.height / 2.), width: Some(r.width), height: Some(r.height), sizing: matches!(n.kind, NodeKind::Text { .. }).then_some(TextSizing::Fixed), ..Default::default() }
}

// Quantize the actual world-space handle direction, including ancestor reflections.
pub(crate) fn cursor_handle(handle: Handle, transform: Affine) -> Handle {
    use Handle::*;
    if handle == Rotate { return Rotate; }
    let (x, y) = handle_sign(handle);
    let dir = transform.linear_apply(Vec2 { x, y });
    let octant = (dir.y.atan2(dir.x).to_degrees() / 45.).round() as i32;
    [Right, BottomRight, Bottom, BottomLeft, Left, TopLeft, Top, TopRight][octant.rem_euclid(8) as usize]
}

pub(crate) fn handle_sign(handle: Handle) -> (f64, f64) {
    match handle {
        Handle::TopLeft => (-1., -1.), Handle::Top => (0., -1.), Handle::TopRight => (1., -1.),
        Handle::Right => (1., 0.), Handle::BottomRight => (1., 1.), Handle::Bottom => (0., 1.),
        Handle::BottomLeft => (-1., 1.), Handle::Left => (-1., 0.), Handle::Rotate => (0., 0.),
    }
}

// Keep the opposite corner (or edge midpoint) stationary. A locked edge
// scales the other dimension about its center.
fn resized(r: Rect, handle: Handle, dx: f64, dy: f64, shift: bool) -> Rect {
    use Handle::*;
    let (hx, hy) = match handle {
        TopLeft => (-1., -1.),
        Top => (0., -1.),
        TopRight => (1., -1.),
        Right => (1., 0.),
        BottomRight => (1., 1.),
        Bottom => (0., 1.),
        BottomLeft => (-1., 1.),
        Left => (-1., 0.),
        Rotate => (0., 0.),
    };
    let mut width = (r.width + hx * dx).max(0.01);
    let mut height = (r.height + hy * dy).max(0.01);
    if shift {
        let sx = width / r.width;
        let sy = height / r.height;
        let scale = if (sx - 1.).abs() >= (sy - 1.).abs() {
            sx
        } else {
            sy
        };
        let scale = scale.max(0.01 / r.width.min(r.height));
        width = r.width * scale;
        height = r.height * scale;
    }
    Rect {
        x: r.x + (r.width - width) * (1. - hx) / 2.,
        y: r.y + (r.height - height) * (1. - hy) / 2.,
        width,
        height,
    }
}

fn point(x: f64, y: f64) -> ResultOf<Point> {
    require(x.is_finite() && y.is_finite(), "pointer")?;
    Ok(Point { x, y })
}

fn camera(Camera { x, y, zoom }: Camera) -> Command {
    Command::SetCamera { x, y, zoom }
}

fn select(ids: Vec<NodeId>) -> Command {
    Command::SetSelection {
        ids,
        mode: SelectionMode::Replace,
    }
}

fn create(
    tool: Tool,
    r: Rect,
    parent: Option<NodeId>,
    scene: &Scene,
    out: &mut Vec<Command>,
) -> ResultOf<()> {
    let inverse = inverse_for_parent(scene, parent.as_deref())?;
    let centre = inverse.apply(Point { x: r.x + r.width / 2., y: r.y + r.height / 2. });
    let kind = match tool {
        Tool::Frame => NodeKind::Frame {
            component_set: None,
            component: None,
            layout: None,
            children: vec![],
            clip_content: true,
        },
        Tool::Rectangle => NodeKind::Rectangle,
        Tool::Ellipse => NodeKind::Ellipse,
        Tool::Text => NodeKind::Text {
            content: String::new(),
            font_family: "Inter".into(),
            font_size: 16.,
            font_weight: 400,
            italic: false,
            underline: false,
            strikethrough: false,
            spans: vec![],
            line_height: None,
            letter_spacing: 0.,
            align: TextAlign::Left,
            sizing: TextSizing::AutoWidth,
        },
        _ => unreachable!(),
    };
    let color = match tool {
        Tool::Frame => "#ffffffff",
        Tool::Text => "#171717ff",
        _ => "#bcbcbcff",
    };
    let node = NodeInit {
        kind,
        name: format!("{tool:?}"),
        blend_mode: if tool == Tool::Frame { BlendMode::PassThrough } else { BlendMode::Normal },
        x: centre.x - r.width / 2.,
        y: centre.y - r.height / 2.,
        rotation: inverse.rotation_deg(),
        flip_x: inverse.det() < 0.,
        width: r.width,
        height: r.height,
        fills: vec![Paint::Solid {
            color: color.into(),
        }],
        ..Default::default()
    };
    let id = uuid::Uuid::new_v4().to_string();
    out.push(Command::CreateNode {
        page: None,
        id: Some(id.clone()),
        parent,
        index: None,
        node,
    });
    out.push(select(vec![id.clone()]));
    out.push(Command::SetTool { tool: Tool::Select });
    if tool == Tool::Text {
        out.push(Command::BeginTextEdit { id, created_empty: true });
    }
    Ok(())
}
