//! Input is staged in the same transaction as the commands it produces.
use crate::*;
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
    Grab,
    Grabbing,
    Resize(Handle),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, JsonSchema)]
pub struct InputState {
    pub modifiers: Modifiers,
    pub space: bool,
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
    Pan,
    Draw {
        tool: Tool,
        parent: Option<NodeId>,
        preview: Option<Rect>,
    },
    Transform {
        nodes: Vec<Target>,
        bounds: Rect,
        handle: Option<Handle>,
        click: Option<NodeId>,
        moved: bool,
    },
}

// Freeze world bounds and local origins, even if the selection changes mid-drag.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
struct Target {
    id: NodeId,
    rect: Rect,
    local: Point,
}

impl InputState {
    pub(crate) fn preview(&self) -> Option<Rect> {
        match &self.drag.as_ref()?.action {
            Action::Draw { preview, .. } => *preview,
            _ => None,
        }
    }
    pub(crate) fn dragging(&self) -> bool {
        self.drag.is_some()
    }
}

impl EditorState {
    pub(crate) fn finish_gesture(&mut self, cancel: bool) {
        if let Some(drag) = self.input.drag.take()
            && cancel
            && matches!(drag.action, Action::Pan)
        {
            self.camera = drag.camera;
        }
    }

    pub(crate) fn cursor_kind(&self) -> CursorKind {
        use CursorKind::*;
        if matches!(self.control, Controller::Agent(_)) {
            return Default;
        }
        match self.input.drag.as_ref().map(|d| &d.action) {
            Some(Action::Pan) => Grabbing,
            Some(Action::Draw { .. }) => Crosshair,
            Some(Action::Transform { handle, .. }) => handle.map_or(Move, Resize),
            None if self.input.space || self.tool == Tool::Hand => Grab,
            None if self.tool == Tool::Text => Text,
            None if self.tool != Tool::Select => Crosshair,
            None if self.hover.is_some() => self.input.handle.map_or(Move, Resize),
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
    ) -> ResultOf<Vec<Command>> {
        use InputEvent::*;
        let mut out = vec![];
        match event {
            PointerDown {
                x, y, modifiers, ..
            } => {
                debug_assert!(!self.input.dragging());
                self.input.modifiers = modifiers;
                self.input.handle = None;
                out.push(Command::SetHover { id: None });
                self.press(point(x, y)?, doc, scene, &mut out)?;
            }
            PointerMove { x, y, modifiers } => {
                self.input.modifiers = modifiers;
                let p = point(x, y)?;
                if let Some(drag) = &mut self.input.drag {
                    drag.update(p, modifiers.shift, false, doc, scene, &mut out)?;
                } else {
                    self.hover_at(p, scene, &mut out);
                }
            }
            Hover { x, y } => self.hover_at(point(x, y)?, scene, &mut out),
            PointerUp { x, y } => {
                let p = point(x, y)?;
                if let Some(mut drag) = self.input.drag.take() {
                    drag.update(p, self.input.modifiers.shift, true, doc, scene, &mut out)?;
                    out.push(Command::CommitGesture);
                }
            }
            PointerCancel => {
                self.zoom_activity = None;
                self.cancel(&mut out);
                // Keep the drag until CancelGesture restores a pan's camera.
                self.input = InputState {
                    drag: self.input.drag.take(),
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
                    self.cancel(&mut out);
                } else if let Some(drag) = &mut self.input.drag {
                    if key == "shift" {
                        drag.update(drag.last, modifiers.shift, false, doc, scene, &mut out)?;
                    }
                } else if down && !modifiers.ctrl && !modifiers.meta && !modifiers.alt {
                    self.shortcut(&key, doc, &mut out)?;
                }
            }
        }
        Ok(out)
    }

    fn hover_at(&mut self, p: Point, scene: &Scene, out: &mut Vec<Command>) {
        let hit = scene.hit(self, self.camera.view_to_world(p));
        self.input.handle = hit.as_ref().and_then(|h| h.handle);
        out.push(Command::SetHover {
            id: hit.map(|h| h.id),
        });
    }

    fn cancel(&self, out: &mut Vec<Command>) {
        if self.gesture.is_some() {
            out.push(Command::CancelGesture);
        }
    }

    fn shortcut(&self, key: &str, doc: &Document, out: &mut Vec<Command>) -> ResultOf<()> {
        let tool = match key {
            "v" => Tool::Select,
            "f" => Tool::Frame,
            "r" => Tool::Rectangle,
            "o" => Tool::Ellipse,
            "t" => Tool::Text,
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
                    let patch = NodePatch {
                        x: Some(n.x + dx),
                        y: Some(n.y + dy),
                        ..Default::default()
                    };
                    out.push(Command::UpdateNode { id, patch });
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
        let (label, action) = match tool {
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
                    tool,
                    parent: scene.frame_at(p),
                    preview: None,
                },
            ),
            Tool::Select => {
                let Some(Hit { id, handle }) = scene.hit(self, p) else {
                    out.push(select(vec![]));
                    return Ok(());
                };
                if handle.is_none() && self.input.modifiers.shift {
                    out.push(Command::SetSelection {
                        ids: vec![id],
                        mode: SelectionMode::Toggle,
                    });
                    return Ok(());
                }
                let selected = self.selection.contains(&id);
                let click =
                    (selected && self.selection.len() > 1 && handle.is_none()).then(|| id.clone());
                // The hit itself is unlocked. Layer selection can also include
                // locked siblings or descendants of locked frames.
                let ids = if selected {
                    self.selection
                        .iter()
                        .filter(|key| !scene.locked(key))
                        .cloned()
                        .collect()
                } else {
                    out.push(select(vec![id.clone()]));
                    vec![id]
                };
                let mut nodes = vec![];
                for key in doc.top_level(&ids)? {
                    let n = doc.get(&key)?;
                    nodes.push(Target {
                        rect: scene.rect(&key)?,
                        local: Point { x: n.x, y: n.y },
                        id: key,
                    });
                }
                let bounds = scene.bounds(Some(&ids)).unwrap();
                (
                    if handle.is_some() { "Resize" } else { "Move" },
                    Action::Transform {
                        nodes,
                        bounds,
                        handle,
                        click,
                        moved: false,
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

impl Drag {
    fn update(
        &mut self,
        p: Point,
        shift: bool,
        end: bool,
        doc: &Document,
        scene: &Scene,
        out: &mut Vec<Command>,
    ) -> ResultOf<()> {
        self.last = p;
        let dx = p.x - self.start.x;
        let dy = p.y - self.start.y;
        let (x, y) = (dx / self.camera.zoom, dy / self.camera.zoom);
        match &mut self.action {
            Action::Pan => out.push(camera(Camera::new(
                self.camera.x + dx,
                self.camera.y + dy,
                self.camera.zoom,
            ))),
            Action::Draw {
                tool,
                parent,
                preview,
            } => {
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
                nodes,
                bounds,
                handle,
                click,
                moved,
            } => {
                if !*moved && dx.hypot(dy) < 2. {
                    if end && let Some(id) = click.take() {
                        out.push(select(vec![id]));
                    }
                    return Ok(());
                }
                *moved = true;
                let r = match *handle {
                    None => Rect {
                        x: bounds.x + x,
                        y: bounds.y + y,
                        ..*bounds
                    },
                    Some(h) => resized(*bounds, h, x, y, shift),
                };
                let (sx, sy) = (r.width / bounds.width, r.height / bounds.height);
                for target in nodes {
                    let a = target.rect;
                    let n = doc.get(&target.id)?;
                    let mut patch = NodePatch {
                        x: Some(target.local.x + (r.x - bounds.x) + (a.x - bounds.x) * (sx - 1.)),
                        y: Some(target.local.y + (r.y - bounds.y) + (a.y - bounds.y) * (sy - 1.)),
                        ..Default::default()
                    };
                    if handle.is_some() {
                        patch.width = Some((a.width * sx).max(0.01));
                        patch.height = Some((a.height * sy).max(0.01));
                        if matches!(n.kind, NodeKind::Text { .. }) {
                            patch.sizing = Some(TextSizing::Fixed);
                        }
                    }
                    if patch.x != Some(n.x)
                        || patch.y != Some(n.y)
                        || patch.width.is_some_and(|v| v != n.width)
                        || patch.height.is_some_and(|v| v != n.height)
                    {
                        out.push(Command::UpdateNode {
                            id: target.id.clone(),
                            patch,
                        });
                    }
                }
            }
        }
        Ok(())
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
    let origin = parent
        .as_deref()
        .map(|id| scene.rect(id))
        .transpose()?
        .unwrap_or_default();
    let kind = match tool {
        Tool::Frame => NodeKind::Frame {
            children: vec![],
            clip_content: true,
        },
        Tool::Rectangle => NodeKind::Rectangle,
        Tool::Ellipse => NodeKind::Ellipse,
        Tool::Text => NodeKind::Text {
            content: "Text".into(),
            font_family: "Inter".into(),
            font_size: 16.,
            font_weight: 400,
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
        x: r.x - origin.x,
        y: r.y - origin.y,
        width: r.width,
        height: r.height,
        fills: vec![Paint::Solid {
            color: color.into(),
        }],
        ..Default::default()
    };
    let id = uuid::Uuid::new_v4().to_string();
    out.push(Command::CreateNode {
        id: Some(id.clone()),
        parent,
        index: None,
        node,
    });
    out.push(select(vec![id]));
    out.push(Command::SetTool { tool: Tool::Select });
    Ok(())
}
