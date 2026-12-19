use crate::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

#[derive(Clone, Debug)]
pub struct DisplayItem {
    /// All paints, stroke, shadow and local radii are shared with the document.
    pub node: Arc<Node>,
    pub rect: Rect,
    pub transform: Affine,
    pub size: (f64, f64),
    pub aabb: Rect,
    pub clip: Option<Rect>,
    pub opacity: f32,
    pub locked: bool,
    pub text: Option<Arc<TextLayout>>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Handle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}
#[derive(Clone, Debug, Default)]
pub struct Overlay {
    pub hover: Option<Rect>,
    pub selection_bounds: Option<Rect>,
    pub handles: Vec<(Handle, Point)>,
    pub creation_preview: Option<Rect>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, JsonSchema)]
pub struct History {
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_origin: Option<Origin>,
    pub redo_origin: Option<Origin>,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct DocMeta {
    pub id: String,
    pub name: String,
    pub generation: u64,
    pub path: Option<PathBuf>,
    pub dirty: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct GestureInfo {
    pub origin: Origin,
    pub label: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, JsonSchema)]
pub struct EditorState {
    /// Transient camera feedback, independent of the controller's edit gesture.
    #[serde(skip)]
    pub zoom_activity: Option<ZoomActivity>,
    pub control: Controller,
    pub selection: Vec<NodeId>,
    pub hover: Option<NodeId>,
    pub expanded: BTreeSet<NodeId>,
    pub tool: Tool,
    pub camera: Camera,
    pub viewport: Viewport,
    pub gesture: Option<GestureInfo>,
    pub input: InputState,
    pub cursor: CursorKind,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ZoomActivity {
    Pinch,
    WheelUntil(std::time::Instant),
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ToolCamera {
    pub tool: Tool,
    pub camera: Camera,
    pub viewport: Viewport,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LayerRow {
    pub id: NodeId,
    pub name: String,
    pub kind: Kind,
    pub depth: usize,
    pub expanded: bool,
    pub visible: bool,
    pub locked: bool,
    pub selected: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct NodeInfo {
    #[serde(flatten)]
    pub node: Arc<Node>,
    pub bounds: Rect,
    pub world_transform: [f64; 6],
    pub world_rotation: f64,
    pub corners: [Point; 4],
    pub text_metrics: Option<Arc<TextMetrics>>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct NodeFilter {
    pub ids: Option<Vec<NodeId>>,
    pub kind: Option<Kind>,
    pub name_contains: Option<String>,
    pub text_contains: Option<String>,
    pub parent: Option<NodeId>,
    pub intersects: Option<Rect>,
    pub limit: Option<usize>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Space {
    View,
    World,
}
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Hit {
    pub id: NodeId,
    pub handle: Option<Handle>,
}

#[derive(Clone, Debug)]
pub struct RenderSnapshot {
    pub rev: u64,
    pub seq: u64,
    pub camera: Camera,
    pub viewport: Viewport,
    pub background: [u8; 4],
    pub document: Arc<Document>,
    pub state: EditorState,
    pub meta: DocMeta,
    pub history: History,
    pub display_list: Arc<Vec<DisplayItem>>,
    pub overlay: Overlay,
    geometry: Arc<HashMap<NodeId, Geometry>>,
}
#[derive(Clone, Debug)]
struct Geometry {
    rect: Rect,
    transform: Affine,
    size: (f64, f64),
    aabb: Rect,
    text: Option<Arc<TextMetrics>>,
    visible: bool,
    locked: bool,
    clip: Option<Rect>,
}
#[derive(Default)]
pub(crate) struct Scene {
    list: Arc<Vec<DisplayItem>>,
    geometry: Arc<HashMap<NodeId, Geometry>>,
}
#[derive(Clone, Copy)]
struct Ancestors {
    transform: Affine,
    clip: Option<Rect>,
    opacity: f32,
    visible: bool,
    locked: bool,
}
impl Scene {
    pub fn build(doc: &Document, text: &mut Option<TextService>, fonts: &FontRegistry) -> Self {
        let mut list = Vec::with_capacity(doc.nodes.len());
        let mut geometry = HashMap::with_capacity(doc.nodes.len());
        let root = Ancestors {
            transform: Affine::IDENTITY,
            clip: None,
            opacity: 1.,
            visible: true,
            locked: false,
        };
        let mut stack: Vec<_> = doc.roots.iter().rev().map(|id| (id, root)).collect();
        while let Some((id, a)) = stack.pop() {
            let n = &doc.nodes[id];
            let opacity = n.opacity * a.opacity;
            let visible = n.visible && a.visible;
            let locked = n.locked || a.locked;
            let layout = if matches!(n.kind, NodeKind::Text { .. }) {
                text.get_or_insert_with(TextService::new)
                    .layout(n, opacity, fonts)
            } else {
                None
            };
            let mut width = n.width;
            let mut height = n.height;
            if let (NodeKind::Text { sizing, .. }, Some(l)) = (&n.kind, &layout) {
                if *sizing == TextSizing::AutoWidth {
                    width = (l.metrics.width as f64).max(0.01);
                }
                if *sizing != TextSizing::Fixed {
                    height = (l.metrics.height as f64).max(0.01);
                }
            }
            let local = Affine::translate(n.x + width / 2., n.y + height / 2.)
                .mul(Affine::rotate_deg(n.rotation))
                .mul(Affine::translate(-width / 2., -height / 2.));
            let transform = a.transform.mul(local);
            let corners = [
                transform.apply(Point { x: 0., y: 0. }),
                transform.apply(Point { x: width, y: 0. }),
                transform.apply(Point { x: width, y: height }),
                transform.apply(Point { x: 0., y: height }),
            ];
            let (min_x, max_x) = corners.iter().map(|p| p.x).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| (lo.min(x), hi.max(x)));
            let (min_y, max_y) = corners.iter().map(|p| p.y).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), y| (lo.min(y), hi.max(y)));
            let aabb = Rect { x: min_x, y: min_y, width: max_x - min_x, height: max_y - min_y };
            let centre = transform.apply(Point { x: width / 2., y: height / 2. });
            let rect = Rect { x: centre.x - width / 2., y: centre.y - height / 2., width, height };
            geometry.insert(
                id.clone(),
                Geometry {
                    rect,
                    transform,
                    size: (width, height),
                    aabb,
                    text: layout.as_ref().map(|l| l.metrics.clone()),
                    visible,
                    locked,
                    clip: a.clip,
                },
            );
            if visible {
                list.push(DisplayItem {
                    node: n.clone(),
                    rect,
                    transform,
                    size: (width, height),
                    aabb,
                    clip: a.clip,
                    opacity,
                    locked,
                    text: layout,
                });
            }
            if let NodeKind::Frame {
                children,
                clip_content,
            } = &n.kind
            {
                let clip = if *clip_content {
                    Some(a.clip.map_or(aabb, |c| c.intersection(aabb)))
                } else {
                    a.clip
                };
                let next = Ancestors {
                    transform,
                    opacity,
                    locked,
                    visible,
                    clip,
                };
                stack.extend(children.iter().rev().map(|child| (child, next)));
            }
        }
        Self {
            list: Arc::new(list),
            geometry: Arc::new(geometry),
        }
    }
    pub fn bounds(&self, ids: Option<&[NodeId]>) -> Option<Rect> {
        match ids {
            Some(ids) => ids
                .iter()
                .filter_map(|id| self.geometry.get(id).map(|g| g.aabb))
                .reduce(Rect::union),
            None => self
                .list
                .iter()
                .filter_map(|i| {
                    let r = i.clip.map_or(i.aabb, |c| c.intersection(i.aabb));
                    (r.width > 0. && r.height > 0.).then_some(r)
                })
                .reduce(Rect::union),
        }
    }
    fn overlay(&self, state: &EditorState) -> Overlay {
        let visible = |id: &NodeId| {
            let g = self.geometry.get(id)?;
            let r = g.clip.map_or(g.rect, |c| c.intersection(g.rect));
            (g.visible && r.width > 0. && r.height > 0.).then_some(g)
        };
        let hover = state.hover.as_ref().and_then(visible).map(|g| g.rect);
        let selection_bounds = state
            .selection
            .iter()
            .filter_map(visible)
            .map(|g| g.rect)
            .reduce(Rect::union);
        let mut handles = vec![];
        if let Some(r) = selection_bounds
            && state
                .selection
                .iter()
                .all(|id| visible(id).is_some_and(|g| !g.locked))
        {
            use Handle::*;
            for (h, x, y) in [
                (TopLeft, 0., 0.),
                (Top, 0.5, 0.),
                (TopRight, 1., 0.),
                (Right, 1., 0.5),
                (BottomRight, 1., 1.),
                (Bottom, 0.5, 1.),
                (BottomLeft, 0., 1.),
                (Left, 0., 0.5),
            ] {
                let p = Point {
                    x: r.x + r.width * x,
                    y: r.y + r.height * y,
                };
                if state.selection.len() > 1
                    || self.geometry[&state.selection[0]]
                        .clip
                        .is_none_or(|c| c.contains(p))
                {
                    handles.push((h, p));
                }
            }
        }
        Overlay {
            hover,
            selection_bounds,
            handles,
            creation_preview: None,
        }
    }
    pub fn snapshot(
        &self,
        rev: u64,
        seq: u64,
        document: Arc<Document>,
        state: EditorState,
        meta: DocMeta,
        history: History,
    ) -> RenderSnapshot {
        RenderSnapshot {
            rev,
            seq,
            camera: state.camera,
            viewport: state.viewport,
            background: [245, 245, 245, 255],
            document,
            overlay: Overlay {
                creation_preview: state.input.preview(),
                ..self.overlay(&state)
            },
            state,
            meta,
            history,
            display_list: self.list.clone(),
            geometry: self.geometry.clone(),
        }
    }
}
impl RenderSnapshot {
    pub(crate) fn scene(&self) -> Scene {
        Scene {
            list: self.display_list.clone(),
            geometry: self.geometry.clone(),
        }
    }
    pub fn node(&self, id: &str) -> Option<NodeInfo> {
        let g = self.geometry.get(id)?;
        Some(NodeInfo {
            node: self.document.nodes[id].clone(),
            bounds: g.aabb,
            world_transform: g.transform.coefficients(),
            world_rotation: g.transform.rotation_deg(),
            corners: [
                g.transform.apply(Point { x: 0., y: 0. }),
                g.transform.apply(Point { x: g.size.0, y: 0. }),
                g.transform.apply(Point { x: g.size.0, y: g.size.1 }),
                g.transform.apply(Point { x: 0., y: g.size.1 }),
            ],
            text_metrics: g.text.clone(),
        })
    }
    pub fn document_tree(&self, depth: Option<usize>) -> serde_json::Value {
        serde_json::json!({"id":self.document.id,"name":self.document.name,"version":self.document.version,"rev":self.rev,"children":self.document.nested(&self.document.roots,depth.unwrap_or(usize::MAX))})
    }
    pub fn query_nodes(&self, f: NodeFilter) -> Vec<NodeInfo> {
        let ids = f.ids.as_ref().map(|v| v.iter().collect::<HashSet<_>>());
        let mut pending: Vec<_> = self.document.roots.iter().rev().collect();
        let mut result = vec![];
        while result.len() < f.limit.unwrap_or(usize::MAX) {
            let Some(id) = pending.pop() else { break };
            let n = &self.document.nodes[id];
            pending.extend(n.kind.children().iter().rev());
            if ids.as_ref().is_some_and(|s| !s.contains(id))
                || f.kind.is_some_and(|k| n.kind.tag() != k)
                || f.name_contains
                    .as_ref()
                    .is_some_and(|s| !n.name.contains(s))
                || f.text_contains.as_ref().is_some_and(
                    |s| !matches!(&n.kind,NodeKind::Text{content,..} if content.contains(s)),
                )
                || (f.parent.is_some() && n.parent != f.parent)
            {
                continue;
            }
            let info = self.node(id).unwrap();
            if let Some(rect) = f.intersects {
                let i = rect.intersection(info.bounds);
                if i.width <= 0. || i.height <= 0. {
                    continue;
                }
            }
            result.push(info);
        }
        result
    }
    pub fn layer_rows(&self) -> Vec<LayerRow> {
        let mut pending: Vec<_> = self.document.roots.iter().map(|id| (id, 0)).collect();
        let mut rows = vec![];
        let selected: HashSet<_> = self.state.selection.iter().collect();
        while let Some((id, depth)) = pending.pop() {
            let node = &self.document.nodes[id];
            let expanded = self.state.expanded.contains(id);
            rows.push(LayerRow {
                id: id.clone(),
                depth,
                name: node.name.clone(),
                kind: node.kind.tag(),
                expanded,
                visible: node.visible,
                locked: node.locked,
                selected: selected.contains(id),
            });
            if expanded {
                pending.extend(node.kind.children().iter().map(|id| (id, depth + 1)));
            }
        }
        rows
    }
    pub fn inspector(&self) -> Vec<NodeInfo> {
        self.state
            .selection
            .iter()
            .filter_map(|id| self.node(id))
            .collect()
    }
    pub fn tool_camera(&self) -> ToolCamera {
        ToolCamera {
            tool: self.state.tool,
            camera: self.camera,
            viewport: self.viewport,
        }
    }
    pub fn hit_test(&self, point: Point, space: Space) -> Option<Hit> {
        let p = match space {
            Space::World => point,
            Space::View => self.camera.view_to_world(point),
        };
        hit(&self.display_list, &self.overlay, &self.state, p)
    }
}
impl Scene {
    pub(crate) fn hit(&self, state: &EditorState, p: Point) -> Option<Hit> {
        hit(&self.list, &self.overlay(state), state, p)
    }
    pub(crate) fn locked(&self, id: &str) -> bool {
        self.geometry[id].locked
    }
    pub(crate) fn rect(&self, id: &str) -> ResultOf<Rect> {
        self.geometry
            .get(id)
            .map(|g| g.rect)
            .ok_or_else(|| DispatchError::new(ErrorKind::NotFound, format!("unknown node {id}")))
    }
    pub(crate) fn frame_at(&self, p: Point) -> Option<NodeId> {
        self.list
            .iter()
            .rev()
            .find(|item| {
                matches!(item.node.kind, NodeKind::Frame { .. })
                    && !item.locked
                    && item.clip.is_none_or(|c| c.contains(p))
                    && item.contains(p)
            })
            .map(|item| item.node.id.clone())
    }
}
fn hit(list: &[DisplayItem], overlay: &Overlay, state: &EditorState, p: Point) -> Option<Hit> {
    if let Some(id) = state.selection.first() {
        let distance = |q: Point| (p.x - q.x).hypot(p.y - q.y);
        if let Some((h, _)) = overlay
            .handles
            .iter()
            .filter(|(_, q)| distance(*q) <= 5. / state.camera.zoom)
            .min_by(|(_, a), (_, b)| distance(*a).total_cmp(&distance(*b)))
        {
            return Some(Hit {
                id: id.clone(),
                handle: Some(*h),
            });
        }
    }
    list.iter()
        .rev()
        .find(|item| !item.locked && item.clip.is_none_or(|c| c.contains(p)) && item.contains(p))
        .map(|item| Hit {
            id: item.node.id.clone(),
            handle: None,
        })
}
impl DisplayItem {
    fn contains(&self, p: Point) -> bool {
        let Some(local) = self.transform.inverse().map(|t| t.apply(p)) else { return false };
        let (width, height) = self.size;
        let x = local.x;
        let y = local.y;
        let outer = self.node.stroke.as_ref().map_or(0., |s| {
            s.width as f64
                * match s.align {
                    StrokeAlign::Inside => 0.,
                    StrokeAlign::Center => 0.5,
                    StrokeAlign::Outside => 1.,
                }
        });
        let dx = x.min(width - x);
        let dy = y.min(height - y);
        if dx < -outer || dy < -outer {
            return false;
        }
        if matches!(self.node.kind, NodeKind::Ellipse) {
            return ((x - width / 2.) / (width / 2. + outer))
                .hypot((y - height / 2.) / (height / 2. + outer))
                <= 1.;
        }
        let index = match (x < width / 2., y < height / 2.) {
            (true, true) => 0,
            (false, true) => 1,
            (false, false) => 2,
            (true, false) => 3,
        };
        let radius = (self.node.corner_radius[index] as f64).min(width.min(height) / 2.);
        dx >= radius || dy >= radius || (radius - dx).hypot(radius - dy) <= radius + outer
    }
}

#[test]
#[ignore = "release timing probe"]
fn rebuild_10k() {
    use std::{hint::black_box, time::Instant};
    let s = Session::new();
    s.dispatch(
        Origin::Ui,
        (0..10000)
            .map(|i| Command::CreateNode {
                id: None,
                parent: None,
                index: None,
                node: NodeInit {
                    x: i as f64,
                    ..Default::default()
                },
            })
            .collect(),
        None,
    )
    .unwrap();
    let doc = &s.snapshot().document;
    let mut text = None;
    let fonts = s.fonts();
    let mut samples = vec![];
    for _ in 0..51 {
        let start = Instant::now();
        let scene = black_box(Scene::build(doc, &mut text, &fonts));
        samples.push(start.elapsed());
        assert_eq!(scene.list.len(), 10000);
    }
    samples.sort();
    println!(
        "10k rectangles, median scene rebuild over 51 runs: {:?}",
        samples[25]
    );
}
