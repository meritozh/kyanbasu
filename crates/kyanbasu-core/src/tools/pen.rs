use super::*;

// Store only the endpoint handles that an open SVG contour cannot represent.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub(crate) struct Pen {
    pub(crate) id: NodeId,
    parent: Option<NodeId>,
    first: Point,
    incoming: Option<Point>,
    last: Point,
    outgoing: Option<Point>,
    pub(crate) count: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub(super) struct PointEdit {
    id: NodeId,
    selected: Option<(usize, usize)>,
}
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
enum Part {
    Anchor,
    Incoming,
    Outgoing,
}
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub(super) struct PointTarget {
    id: NodeId,
    subpath: usize,
    index: usize,
    part: Part,
    pub(super) moved: bool,
}

fn xy(p: kurbo::Point) -> Point {
    Point { x: p.x, y: p.y }
}
fn kp(p: Point) -> kurbo::Point {
    kurbo::Point::new(p.x, p.y)
}
fn parts(doc: &Document, id: &str) -> ResultOf<Vec<path::Subpath>> {
    let NodeKind::Path { path, .. } = &doc.get(id)?.kind else {
        return Err(DispatchError::invalid("path", "expected path"));
    };
    path::parts(path)
}
fn handles(p: Point, end: Point, zoom: f64, alt: bool) -> (Option<Point>, Option<Point>) {
    if kp(p).distance(kp(end)) * zoom < 2. {
        return (None, None);
    }
    (
        (!alt).then(|| Point {
            x: 2. * p.x - end.x,
            y: 2. * p.y - end.y,
        }),
        Some(end),
    )
}

impl InputState {
    pub(crate) fn end_path(&mut self) {
        self.pen = None;
        self.pen_down = None;
        self.pen_cursor = None;
        self.points = None;
    }
    pub(crate) fn prune_path(&mut self, selection: &[NodeId], doc: &Document) {
        if self
            .points
            .as_ref()
            .is_some_and(|e| selection != std::slice::from_ref(&e.id) || !selectable(doc, &e.id))
            || self.pen.as_ref().is_some_and(|p| {
                p.count > 1 && (selection != std::slice::from_ref(&p.id) || !selectable(doc, &p.id))
            })
        {
            self.end_path();
        }
    }
    pub(crate) fn placing(&self) -> bool {
        self.pen_down.is_some()
    }
}

impl EditorState {
    pub(super) fn place_point(
        &mut self,
        p: Point,
        end: Point,
        doc: &Document,
        scene: &Scene,
        out: &mut Vec<Command>,
    ) -> ResultOf<()> {
        let (incoming, outgoing) = handles(p, end, self.camera.zoom, self.input.modifiers.alt);
        self.input.pen_cursor = None;
        let Some(pen) = &mut self.input.pen else {
            self.input.pen = Some(Pen {
                id: String::new(),
                parent: scene.frame_at(p),
                first: p,
                incoming,
                last: p,
                outgoing,
                count: 1,
            });
            out.push(select(vec![]));
            return Ok(());
        };
        let close = kp(pen.first).distance(kp(p)) * self.camera.zoom <= 6.;
        if pen.count == 1 {
            if close {
                return Ok(());
            }
            // Undo retires the old id. Branching from the first anchor needs a fresh one.
            pen.id = uuid::Uuid::new_v4().to_string();
            let inv = inverse_for_parent(scene, pen.parent.as_deref())?;
            let mut curve = kurbo::BezPath::new();
            curve.move_to(kp(inv.apply(pen.first)));
            if pen.outgoing.is_some() || incoming.is_some() {
                curve.curve_to(
                    kp(inv.apply(pen.outgoing.unwrap_or(pen.first))),
                    kp(inv.apply(incoming.unwrap_or(p))),
                    kp(inv.apply(p)),
                );
            } else {
                curve.line_to(kp(inv.apply(p)))
            }
            out.push(Command::CreateNode {
                page: None,
                id: Some(pen.id.clone()),
                parent: pen.parent.clone(),
                index: None,
                node: NodeInit {
                    name: "Path".into(),
                    kind: NodeKind::Path {
                        path: curve.to_svg(),
                        fill_rule: FillRule::NonZero,
                    },
                    fills: vec![],
                    stroke: Some(Stroke::default()),
                    ..Default::default()
                },
            });
            out.push(select(vec![pen.id.clone()]));
        } else {
            let inv = inverse_for_parent(scene, Some(&pen.id))?;
            let local = |p| inv.apply(p);
            let contours = parts(doc, &pen.id)?;
            let a = &contours[0].anchors;
            let index = a.len();
            let mut ops = vec![if close {
                PathOp::Close { subpath: 0 }
            } else {
                PathOp::Insert {
                    subpath: 0,
                    index,
                    point: local(p),
                }
            }];
            if pen.outgoing.is_some() {
                ops.push(PathOp::SetHandles {
                    subpath: 0,
                    index: index - 1,
                    incoming: a[index - 1].incoming.map(xy),
                    outgoing: pen.outgoing.map(local),
                });
            }
            if let Some(h) = if close { pen.incoming } else { incoming } {
                ops.push(PathOp::SetHandles {
                    subpath: 0,
                    index: if close { 0 } else { index },
                    incoming: Some(local(h)),
                    outgoing: if close { a[0].outgoing.map(xy) } else { None },
                });
            }
            out.push(Command::EditPath {
                id: pen.id.clone(),
                ops,
            });
            if close {
                out.push(Command::SetTool { tool: Tool::Select });
                return Ok(());
            }
        }
        pen.last = p;
        pen.outgoing = outgoing;
        pen.count += 1;
        Ok(())
    }

    pub(super) fn press_point(
        &mut self,
        start: Point,
        p: Point,
        clicks: u32,
        doc: &Document,
        scene: &Scene,
        out: &mut Vec<Command>,
    ) -> ResultOf<bool> {
        if clicks != 2 && self.input.points.is_none() {
            return Ok(false);
        }
        let hit = scene.press_hit(self, p, false, true);
        if clicks == 2
            && let Some(Hit { id, .. }) = &hit
            && self.selection == std::slice::from_ref(id)
            && selectable(doc, id)
            && matches!(doc.get(id)?.kind, NodeKind::Path { .. })
        {
            self.input.points = Some(PointEdit {
                id: id.clone(),
                selected: None,
            });
            return Ok(true);
        }
        let Some(edit) = &mut self.input.points else {
            return Ok(false);
        };
        let t = scene.transform(&edit.id)?;
        for (subpath, part) in parts(doc, &edit.id)?.iter().enumerate() {
            for (index, a) in part.anchors.iter().enumerate() {
                for (part, q) in [
                    (Part::Anchor, Some(a.point)),
                    (Part::Incoming, a.incoming),
                    (Part::Outgoing, a.outgoing),
                ] {
                    if let Some(q) = q
                        && kp(t.apply(xy(q))).distance(kp(p)) * self.camera.zoom <= 5.
                    {
                        edit.selected = Some((subpath, index));
                        self.input.drag = Some(Drag {
                            start,
                            last: start,
                            camera: self.camera,
                            action: Action::Point(PointTarget {
                                id: edit.id.clone(),
                                subpath,
                                index,
                                part,
                                moved: false,
                            }),
                        });
                        out.push(Command::BeginGesture {
                            label: "Edit path".into(),
                        });
                        return Ok(true);
                    }
                }
            }
        }
        edit.selected = None;
        if hit.is_some_and(|h| h.id == edit.id && h.handle.is_none()) {
            return Ok(true);
        }
        self.input.points = None;
        Ok(false)
    }

    pub(super) fn delete_point(&mut self, doc: &Document, out: &mut Vec<Command>) -> ResultOf<()> {
        if let Some(edit) = &mut self.input.points
            && let Some((subpath, index)) = edit.selected.take()
        {
            let ops = vec![PathOp::Delete { subpath, index }];
            // Do not delete the whole layer or leave a degenerate last segment.
            if let NodeKind::Path { path, .. } = &doc.get(&edit.id)?.kind
                && path::edited(path, ops.clone()).is_ok()
            {
                out.push(Command::EditPath {
                    id: edit.id.clone(),
                    ops,
                });
            }
        }
        Ok(())
    }
}

impl PointTarget {
    pub(super) fn update(
        &mut self,
        p: Point,
        doc: &Document,
        scene: &Scene,
        out: &mut Vec<Command>,
    ) -> ResultOf<()> {
        let point = inverse_for_parent(scene, Some(&self.id))?.apply(p);
        let (subpath, index) = (self.subpath, self.index);
        let op = if self.part == Part::Anchor {
            PathOp::Move {
                subpath,
                index,
                point,
            }
        } else {
            let contours = parts(doc, &self.id)?;
            let a = contours
                .get(subpath)
                .and_then(|s| s.anchors.get(index))
                .ok_or_else(|| DispatchError::invalid("ops", "missing anchor"))?;
            PathOp::SetHandles {
                subpath,
                index,
                incoming: if self.part == Part::Incoming {
                    Some(point)
                } else {
                    a.incoming.map(xy)
                },
                outgoing: if self.part == Part::Outgoing {
                    Some(point)
                } else {
                    a.outgoing.map(xy)
                },
            }
        };
        self.moved = true;
        out.push(Command::EditPath {
            id: self.id.clone(),
            ops: vec![op],
        });
        Ok(())
    }
}

impl Overlay {
    fn knob(&mut self, p: Point, q: Option<Point>) {
        if let Some(q) = q
            && p != q
        {
            self.stems.push((p, q));
            self.knobs.push(q);
        }
    }

    pub(crate) fn path_overlay(&mut self, state: &EditorState, doc: &Document, scene: &Scene) {
        let input = &state.input;
        if input.points.is_none() && input.pen.is_none() && input.pen_down.is_none() {
            return;
        }
        self.selection = None;
        self.hover = None;
        self.handles.clear();
        self.rotate_zones.clear();
        let id = input
            .points
            .as_ref()
            .map(|e| &e.id)
            .or_else(|| input.pen.as_ref().map(|p| &p.id));
        if let Some(id) = id
            && let Ok(t) = scene.transform(id)
            && let Ok(contours) = parts(doc, id)
        {
            let world = |q| t.apply(xy(q));
            for (subpath, part) in contours.iter().enumerate() {
                for (index, a) in part.anchors.iter().enumerate() {
                    let p = world(a.point);
                    self.anchors.push(p);
                    if input.points.as_ref().and_then(|e| e.selected) == Some((subpath, index)) {
                        self.active_anchor = Some(p)
                    }
                    self.knob(p, a.incoming.map(world));
                    self.knob(p, a.outgoing.map(world));
                }
            }
        }
        let mut next = input.pen_cursor;
        let mut control = None;
        if let Some(start) = input.pen_down {
            let (i, o) = handles(
                start,
                next.unwrap_or(start),
                state.camera.zoom,
                input.modifiers.alt,
            );
            self.anchors.push(start);
            self.knob(start, i);
            self.knob(start, o);
            next = Some(start);
            control = i;
        }
        if let Some(pen) = &input.pen {
            if pen.count == 1 {
                self.anchors.push(pen.first)
            }
            self.knob(pen.first, pen.incoming);
            self.knob(pen.last, pen.outgoing);
            if let Some(mut end) = next {
                if pen.count > 1 && kp(end).distance(kp(pen.first)) * state.camera.zoom <= 6. {
                    end = pen.first;
                    control = pen.incoming;
                }
                let mut curve = kurbo::BezPath::new();
                curve.move_to(kp(pen.last));
                curve.curve_to(
                    kp(pen.outgoing.unwrap_or(pen.last)),
                    kp(control.unwrap_or(end)),
                    kp(end),
                );
                let mut prev = pen.last;
                kurbo::flatten(curve, 0.5 / state.camera.zoom, |el| {
                    if let kurbo::PathEl::LineTo(q) = el {
                        self.stems.push((prev, xy(q)));
                        prev = xy(q);
                    }
                });
            }
        }
    }
}
