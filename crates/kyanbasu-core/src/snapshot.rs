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
    pub transform: Affine,
    pub size: (f64, f64),
    pub aabb: Rect,
    pub clip: Option<u32>,
    pub clip_aabb: Option<Rect>,
    pub opacity: f32,
    pub locked: bool,
    pub text: Option<Arc<TextLayout>>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Handle {
    Rotate,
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
    pub snap: SnapResult,
    pub page_guides: Vec<RulerGuide>,
    /// Node-local Parley geometry with its world transform.
    pub text_edit: Option<TextGeometry>,
    pub anchors: Vec<Point>,
    pub active_anchor: Option<Point>,
    pub knobs: Vec<Point>,
    pub stems: Vec<(Point, Point)>,
    pub insertion_bar: Option<(Point, Point)>,
    pub hover: Option<OrientedBox>,
    pub selection: Option<OrientedBox>,
    pub handles: Vec<(Handle, Point)>,
    pub rotate_zones: Vec<Point>,
    pub creation_preview: Option<Rect>,
    pub marquee: Option<Rect>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrientedBox {
    pub transform: Affine,
    pub size: (f64, f64),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clip {
    pub inv: Affine,
    pub size: (f64, f64),
    pub radii: [f32; 4],
    pub parent: Option<u32>,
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
    pub view_options: ViewOptions,
    pub active_page: PageId,
    #[serde(skip)]
    pub page_views: std::collections::BTreeMap<PageId, PageView>,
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
    pub text_edit: Option<TextEdit>,
    pub input: InputState,
    pub cursor: CursorKind,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageView {
    pub camera: Camera,
    pub selection: Vec<NodeId>,
    pub expanded: BTreeSet<NodeId>,
}

impl EditorState {
    pub(crate) fn switch_page(&mut self, doc: &Document, id: &str) {
        if self.active_page != id {
            let mut view = self.page_views.remove(id).unwrap_or_default();
            std::mem::swap(&mut view.camera, &mut self.camera);
            std::mem::swap(&mut view.selection, &mut self.selection);
            std::mem::swap(&mut view.expanded, &mut self.expanded);
            self.page_views.insert(
                std::mem::replace(&mut self.active_page, id.to_owned()),
                view,
            );
            self.selection.retain(|key| doc.node_page(key) == Some(id));
            self.expanded.retain(|key| doc.node_page(key) == Some(id));
        }
        self.hover = None;
        self.input = Default::default();
        self.zoom_activity = None;
    }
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
    pub page_id: PageId,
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
    pub page: Option<PageId>,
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
    /// Pin decoded data until outstanding renders finish, even across save-time GC.
    pub images: Arc<HashMap<String, Arc<ImageData>>>,
    pub display_list: Arc<Vec<DisplayItem>>,
    pub clips: Arc<Vec<Clip>>,
    pub overlay: Overlay,
    geometry: Arc<HashMap<NodeId, Geometry>>,
    parents: Arc<HashMap<NodeId, (Option<NodeId>, bool)>>,
}
#[derive(Clone, Debug)]
struct Geometry {
    rect: Rect,
    transform: Affine,
    size: (f64, f64),
    aabb: Rect,
    visual_bounds: Rect,
    text: Option<Arc<TextMetrics>>,
    visible: bool,
    locked: bool,
    clip: Option<u32>,
    clip_aabb: Option<Rect>,
}
#[derive(Default)]
pub(crate) struct Scene {
    page: Option<Arc<Page>>,
    images: Arc<HashMap<String, Arc<ImageData>>>,
    list: Arc<Vec<DisplayItem>>,
    geometry: Arc<HashMap<NodeId, Geometry>>,
    clips: Arc<Vec<Clip>>,
    parents: Arc<HashMap<NodeId, (Option<NodeId>, bool)>>,
}
#[derive(Clone, Copy)]
struct Ancestors {
    transform: Affine,
    clip: Option<u32>,
    clip_aabb: Option<Rect>,
    opacity: f32,
    visible: bool,
    locked: bool,
}
fn expand(r: Rect, x: f64, y: f64) -> Rect {
    Rect { x: r.x - x, y: r.y - y, width: r.width + 2. * x, height: r.height + 2. * y }
}

fn layer_bounds(n: &Node, r: Rect) -> Rect {
    let pad = n.layer_blur().map_or(0., |b| 1.5 * f64::from(b.radius));
    expand(r, pad, pad)
}

fn stroke_bounds(n: &Node, r: Rect) -> Rect {
    let stroke = n.stroke.as_ref().map_or(0., |s| {
        let half = f64::from(s.width) * 0.5;
        // Lyon tessellates both paths and dashed primitives about the centerline.
        let mesh = matches!(n.kind, NodeKind::Path { .. }) || !s.dash.is_empty();
        let extent = match s.align {
            _ if mesh => half,
            StrokeAlign::Inside => 0.,
            StrokeAlign::Center => half,
            StrokeAlign::Outside => half * 2.,
        };
        if mesh && s.join == StrokeJoin::Miter {
            extent * f64::from(s.miter_limit.max(1.))
        } else {
            extent
        }
    });
    expand(r, stroke, stroke)
}

fn effect_bounds(n: &Node, transform: Affine, r: Rect) -> Rect {
    let r = stroke_bounds(n, r);
    let mut dx = 0_f64;
    let mut dy = 0_f64;
    for s in n.shadows(false) {
        let offset = transform.linear_apply(Vec2 { x: s.x.into(), y: s.y.into() });
        let pad = 1.5 * f64::from(s.blur) + f64::from(s.spread);
        dx = dx.max(offset.x.abs() + pad);
        dy = dy.max(offset.y.abs() + pad);
    }
    expand(r, dx, dy)
}

impl Document {
    // Pin inactive page images too, so later projections can survive save-time GC.
    pub(crate) fn pin_images(&self, store: &ImageStore) -> Arc<HashMap<String, Arc<ImageData>>> {
        Arc::new(
            self.nodes
                .values()
                .flat_map(|n| n.image_refs())
                .filter_map(|hash| store.get(hash).map(|data| (hash.clone(), data)))
                .collect(),
        )
    }
}

impl Scene {
    pub fn build(
        doc: &Document,
        page: &Arc<Page>,
        text: &mut Option<TextService>,
        fonts: &FontRegistry,
        images: Arc<HashMap<String, Arc<ImageData>>>,
    ) -> Self {
        let capacity = if doc.pages.len() == 1 {
            doc.nodes.len()
        } else {
            page.roots.len()
        };
        let mut list = Vec::with_capacity(capacity);
        let mut geometry = HashMap::with_capacity(capacity);
        let mut clips = Vec::new();
        let mut parents = HashMap::with_capacity(capacity);
        let root = Ancestors {
            transform: Affine::IDENTITY,
            clip: None,
            clip_aabb: None,
            opacity: 1.,
            visible: true,
            locked: false,
        };
        let mut containers = Vec::new();
        let mut stack: Vec<_> = page.roots.iter().rev().map(|id| (id, root)).collect();
        while let Some((id, a)) = stack.pop() {
            let n = &doc.nodes[id];
            parents.insert(
                id.clone(),
                (n.parent.clone(), matches!(n.kind, NodeKind::Group { .. })),
            );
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
                // During gestures auto axes can change before normalization.
                // A wrapped line's advance cannot recover its allocated width.
                let [auto_width, auto_height] = layout::text_axes(n, *sizing);
                if auto_width && !n.max_width.is_some_and(|max| n.width >= max) {
                    width = layout::bound(n, 0, l.metrics.width as f64);
                }
                if auto_height {
                    height = layout::bound(n, 1, l.metrics.height as f64);
                }
            }
            let local = Affine::translate(n.x + width / 2., n.y + height / 2.)
                .mul(n.orientation())
                .mul(Affine::translate(-width / 2., -height / 2.));
            let transform = a.transform.mul(local);
            let corners = [
                transform.apply(Point { x: 0., y: 0. }),
                transform.apply(Point { x: width, y: 0. }),
                transform.apply(Point {
                    x: width,
                    y: height,
                }),
                transform.apply(Point { x: 0., y: height }),
            ];
            let (min_x, max_x) = corners
                .iter()
                .map(|p| p.x)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                    (lo.min(x), hi.max(x))
                });
            let (min_y, max_y) = corners
                .iter()
                .map(|p| p.y)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), y| {
                    (lo.min(y), hi.max(y))
                });
            let aabb = Rect {
                x: min_x,
                y: min_y,
                width: max_x - min_x,
                height: max_y - min_y,
            };
            let centre = transform.apply(Point {
                x: width / 2.,
                y: height / 2.,
            });
            let rect = Rect {
                x: centre.x - width / 2.,
                y: centre.y - height / 2.,
                width,
                height,
            };
            let mut visual_bounds = effect_bounds(n, transform, aabb);
            if n.kind.children().is_empty() {
                visual_bounds = layer_bounds(n, visual_bounds);
            } else {
                containers.push(id);
            }
            geometry.insert(
                id.clone(),
                Geometry {
                    rect,
                    transform,
                    size: (width, height),
                    aabb,
                    visual_bounds,
                    text: layout.as_ref().map(|l| l.metrics.clone()),
                    visible,
                    locked,
                    clip: a.clip,
                    clip_aabb: a.clip_aabb,
                },
            );
            if visible && !matches!(n.kind, NodeKind::Group { .. }) {
                list.push(DisplayItem {
                    node: n.clone(),
                    transform,
                    size: (width, height),
                    aabb,
                    clip: a.clip,
                    clip_aabb: a.clip_aabb,
                    opacity,
                    locked,
                    text: layout,
                });
            }
            if !n.kind.children().is_empty() {
                let clip_content = matches!(&n.kind, NodeKind::Instance { clip_content: true, .. } | NodeKind::Frame { clip_content: true, .. });
                let children = n.kind.children();
                let (clip, clip_aabb) = if clip_content {
                    let inv = transform.inverse().unwrap_or(Affine::IDENTITY);
                    let parent = a.clip;
                    let index = clips.len() as u32 + 1;
                    clips.push(Clip {
                        inv,
                        size: (width, height),
                        radii: n.corner_radius.map(|r| r.min(width.min(height) as f32 * 0.5)),
                        parent,
                    });
                    (
                        Some(index),
                        Some(a.clip_aabb.map_or(aabb, |c| c.intersection(aabb))),
                    )
                } else {
                    (a.clip, a.clip_aabb)
                };
                let next = Ancestors {
                    transform,
                    opacity,
                    locked,
                    visible,
                    clip,
                    clip_aabb,
                };
                stack.extend(children.iter().rev().map(|child| (child, next)));
            }
        }
        // Reverse traversal ensures nested groups have their child bounds first.
        for id in containers.into_iter().rev() {
            let n = &doc.nodes[id];
            let children = n.kind.children();
            let group = matches!(n.kind, NodeKind::Group { .. });
            let bounds = children.iter().map(|c| geometry[c].aabb).reduce(Rect::union);
            let content = children.iter().map(|c| &geometry[c]).filter(|g| g.visible)
                .map(|g| g.visual_bounds).reduce(Rect::union);
            let g = geometry.get_mut(id).unwrap();
            if group {
                g.aabb = bounds.unwrap_or(g.aabb);
                g.visual_bounds = content.unwrap_or(g.aabb);
            } else if let Some(r) = content
                && !matches!(n.kind, NodeKind::Instance { clip_content: true, .. } | NodeKind::Frame { clip_content: true, .. })
            {
                g.visual_bounds = g.visual_bounds.union(r);
            }
            g.visual_bounds = layer_bounds(n, g.visual_bounds);
        }
        Self {
            page: Some(page.clone()),
            images,
            list: Arc::new(list),
            geometry: Arc::new(geometry),
            clips: Arc::new(clips),
            parents: Arc::new(parents),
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
                    let r = i.clip_aabb.map_or(i.aabb, |c| c.intersection(i.aabb));
                    (r.width > 0. && r.height > 0.).then_some(r)
                })
                .reduce(Rect::union),
        }
    }
    fn overlay(&self, state: &EditorState) -> Overlay {
        let visible = |id: &NodeId| {
            let g = self.geometry.get(id)?;
            let r = g.clip_aabb.map_or(g.rect, |c| c.intersection(g.rect));
            (g.visible && r.width > 0. && r.height > 0.).then_some(g)
        };
        let hover = state.hover.as_ref().and_then(visible).and_then(|g| {
            clip_contains(
                &self.clips,
                g.clip,
                g.transform.apply(Point {
                    x: g.size.0 / 2.,
                    y: g.size.1 / 2.,
                }),
            )
            .then_some(OrientedBox {
                transform: g.transform,
                size: g.size,
            })
        });
        let selected: Vec<_> = state.selection.iter().filter_map(visible).collect();
        let selection = if selected.is_empty() {
            None
        } else if let [g] = selected.as_slice() {
            // Preserve exact geometry for single-node resize. Projecting corners
            // and rebuilding the box can lose the identity of the resize target.
            Some(OrientedBox {
                transform: g.transform,
                size: g.size,
            })
        } else {
            let rotation = selected[0].transform.rotation_deg();
            let oriented = selected
                .iter()
                .all(|g| ((g.transform.rotation_deg() - rotation + 90.).rem_euclid(180.) - 90.).abs() <= 0.01);
            if oriented {
                let inv = Affine::rotate_deg(-rotation);
                let bounds = selected
                    .iter()
                    .flat_map(|g| {
                        [
                            Point { x: 0., y: 0. },
                            Point { x: g.size.0, y: 0. },
                            Point {
                                x: g.size.0,
                                y: g.size.1,
                            },
                            Point { x: 0., y: g.size.1 },
                        ]
                        .into_iter()
                        .map(move |p| inv.apply(g.transform.apply(p)))
                    })
                    .fold(None, |acc: Option<Rect>, p| {
                        Some(acc.map_or(
                            Rect {
                                x: p.x,
                                y: p.y,
                                width: 0.,
                                height: 0.,
                            },
                            |r| {
                                r.union(Rect {
                                    x: p.x,
                                    y: p.y,
                                    width: 0.,
                                    height: 0.,
                                })
                            },
                        ))
                    });
                bounds.map(|r| OrientedBox {
                    transform: Affine::rotate_deg(rotation).mul(Affine::translate(r.x, r.y)),
                    size: (r.width, r.height),
                })
            } else {
                selected
                    .iter()
                    .map(|g| g.aabb)
                    .reduce(Rect::union)
                    .map(|r| OrientedBox {
                        transform: Affine::translate(r.x, r.y),
                        size: (r.width, r.height),
                    })
            }
        };
        let mut handles = vec![];
        let mut rotate_zones = vec![];
        if let Some(r) = selection.as_ref()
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
                    x: r.transform
                        .apply(Point {
                            x: r.size.0 * x,
                            y: r.size.1 * y,
                        })
                        .x,
                    y: r.transform
                        .apply(Point {
                            x: r.size.0 * x,
                            y: r.size.1 * y,
                        })
                        .y,
                };
                if state.selection.len() > 1
                    || self.geometry[&state.selection[0]]
                        .clip_aabb
                        .is_none_or(|c| c.contains(p))
                {
                    handles.push((h, p));
                }
            }
            // Rotation zones are the four oriented corners. The input hit test
            // turns these points into quarter-annuli in world space.
            for (x, y) in [(0., 0.), (1., 0.), (1., 1.), (0., 1.)] {
                rotate_zones.push(r.transform.apply(Point {
                    x: r.size.0 * x,
                    y: r.size.1 * y,
                }));
            }
        }
        Overlay {
            hover,
            selection,
            handles,
            rotate_zones,
            ..Default::default()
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
        let mut overlay = self.overlay(&state);
        overlay.snap = state.input.snap_preview();
        if state.view_options.show_rulers && let Some(page) = &self.page {
            overlay.page_guides = state.input.guide_preview(page);
        }
        overlay.creation_preview = state.input.preview();
        overlay.marquee = state.input.marquee();
        overlay.insertion_bar = state.input.insertion_bar();
        overlay.path_overlay(&state, &document, self);
        RenderSnapshot {
            rev,
            seq,
            camera: state.camera,
            viewport: state.viewport,
            background: self
                .page
                .as_ref()
                .and_then(|p| p.background.as_ref())
                .and_then(|s| u32::from_str_radix(&s[1..], 16).ok())
                .map(u32::to_be_bytes)
                .unwrap_or([245, 245, 245, 255]),
            document,
            overlay,
            state,
            meta,
            history,
            images: self.images.clone(),
            display_list: self.list.clone(),
            clips: self.clips.clone(),
            geometry: self.geometry.clone(),
            parents: self.parents.clone(),
        }
    }
}
impl RenderSnapshot {
    pub fn visual_bounds(&self, id: &str) -> Option<Rect> {
        self.geometry.get(id).map(|g| g.visual_bounds)
    }

    pub(crate) fn scene(&self) -> Scene {
        Scene {
            page: Some(
                self.document.pages[self.document.page_index(&self.state.active_page).unwrap()]
                    .clone(),
            ),
            images: self.images.clone(),
            list: self.display_list.clone(),
            geometry: self.geometry.clone(),
            clips: self.clips.clone(),
            parents: self.parents.clone(),
        }
    }
    pub fn node(&self, id: &str) -> Option<NodeInfo> {
        let g = self.geometry.get(id)?;
        Some(NodeInfo {
            page_id: self.state.active_page.clone(),
            node: self.document.nodes[id].clone(),
            bounds: g.aabb,
            world_transform: g.transform.coefficients(),
            world_rotation: g.transform.rotation_deg(),
            corners: [
                g.transform.apply(Point { x: 0., y: 0. }),
                g.transform.apply(Point { x: g.size.0, y: 0. }),
                g.transform.apply(Point {
                    x: g.size.0,
                    y: g.size.1,
                }),
                g.transform.apply(Point { x: 0., y: g.size.1 }),
            ],
            text_metrics: g.text.clone(),
        })
    }
    pub fn active_page(&self) -> &Page {
        self.document
            .page(&self.state.active_page)
            .expect("active page")
    }
    pub fn list_pages(&self) -> serde_json::Value {
        let pages: Vec<_> = self.document.pages.iter().map(|p| {
            let count: usize = p.roots.iter().map(|id| self.document.subtree(id).len()).sum();
            serde_json::json!({"id":p.id,"name":p.name,"guides":p.guides,"background":p.background,"root_count":p.roots.len(),"node_count":count})
        }).collect();
        serde_json::json!({"active_page":self.state.active_page,"pages":pages})
    }
    pub fn document_tree(&self, depth: Option<usize>) -> serde_json::Value {
        self.page_tree(None, depth).expect("active page")
    }

    pub fn page_tree(
        &self,
        page: Option<&str>,
        depth: Option<usize>,
    ) -> ResultOf<serde_json::Value> {
        let page = self
            .document
            .page(page.unwrap_or(&self.state.active_page))?;
        let mut tree = self.list_pages();
        tree["id"] = self.document.id.clone().into();
        tree["name"] = self.document.name.clone().into();
        tree["version"] = self.document.version.into();
        tree["rev"] = self.rev.into();
        tree["children"] = self
            .document
            .nested(&page.roots, depth.unwrap_or(usize::MAX))
            .into();
        Ok(tree)
    }
    pub fn query_nodes(&self, f: NodeFilter) -> Vec<NodeInfo> {
        let ids = f.ids.as_ref().map(|v| v.iter().collect::<HashSet<_>>());
        let mut pending: Vec<_> = self.active_page().roots.iter().rev().collect();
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
        let mut pending: Vec<_> = self.active_page().roots.iter().map(|id| (id, 0)).collect();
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
        self.hit_test_with_deep(point, space, false)
    }
    pub fn hit_test_with_deep(&self, point: Point, space: Space, deep: bool) -> Option<Hit> {
        let p = match space {
            Space::World => point,
            Space::View => self.camera.view_to_world(point),
        };
        let result = hit(
            &self.display_list,
            &self.clips,
            &self.overlay,
            &self.state,
            p,
            true,
        );
        if deep { result } else { result.map(|h| self.scene().promote(&self.state, h, false)) }
    }
}
impl Scene {
    pub(crate) fn hit(&self, state: &EditorState, p: Point) -> Option<Hit> {
        self.press_hit(state, p, false, false)
    }

    pub(crate) fn press_hit(&self, state: &EditorState, p: Point, deep: bool, double: bool) -> Option<Hit> {
        let hit = hit(&self.list, &self.clips, &self.overlay(state), state, p, true)?;
        Some(if deep { hit } else { self.promote(state, hit, double) })
    }

    fn promote(&self, state: &EditorState, mut hit: Hit, double: bool) -> Hit {
        if hit.handle.is_some() { return hit; }
        let mut groups = Vec::new();
        let mut current = Some(&hit.id);
        while let Some(id) = current {
            let Some((parent, group)) = self.parents.get(id) else { break };
            if *group { groups.push(id); }
            current = parent.as_ref();
        }
        if groups.is_empty() { return hit; }
        let mut entered = std::collections::HashSet::new();
        for id in &state.selection {
            let mut current = self.parents.get(id).and_then(|(parent, _)| parent.as_ref());
            while let Some(key) = current {
                if !entered.insert(key) { break; }
                current = self.parents.get(key).and_then(|(parent, _)| parent.as_ref());
            }
        }
        if let Some(id) = groups.into_iter().rev().filter(|id| !entered.contains(*id)).nth(double as usize) {
            hit.id = id.clone();
        }
        hit
    }

    pub(crate) fn snap_bounds(&self, id: &str) -> Option<Rect> {
        let g = self.geometry.get(id)?;
        if !g.visible { return None; }
        let r = g.clip_aabb.map_or(g.aabb, |clip| g.aabb.intersection(clip));
        if r.width <= 0. || r.height <= 0. { return None; }
        if g.clip.is_some() && ![0., 0.5, 1.].iter().any(|x| {
            [0., 0.5, 1.].iter().any(|y| clip_contains(&self.clips, g.clip,
                Point { x: r.x + x * r.width, y: r.y + y * r.height }))
        }) { return None; }
        Some(r)
    }
    pub(crate) fn locked(&self, id: &str) -> bool {
        self.geometry[id].locked
    }
    pub(crate) fn transform(&self, id: &str) -> ResultOf<Affine> {
        self.geometry
            .get(id)
            .map(|g| g.transform)
            .ok_or_else(|| DispatchError::new(ErrorKind::NotFound, format!("unknown node {id}")))
    }
    pub(crate) fn size(&self, id: &str) -> ResultOf<(f64, f64)> {
        self.geometry
            .get(id)
            .map(|g| g.size)
            .ok_or_else(|| DispatchError::new(ErrorKind::NotFound, format!("unknown node {id}")))
    }
    pub(crate) fn selection_box(&self, state: &EditorState) -> Option<OrientedBox> {
        self.overlay(state).selection
    }
    pub(crate) fn frame_at(&self, p: Point) -> Option<NodeId> {
        self.list
            .iter()
            .rev()
            .find(|item| {
                matches!(item.node.kind, NodeKind::Frame { .. })
                    && item.node.source.is_none()
                    && !item.locked
                    && clip_contains(&self.clips, item.clip, p)
                    && item.contains(p, 1.)
            })
            .map(|item| item.node.id.clone())
    }
    pub(crate) fn marquee_hits(&self, doc: &Document, marquee: Rect) -> Vec<NodeId> {
        let mut hits = vec![];
        let mut consider = |id: &NodeId| {
            let g = &self.geometry[id];
            if g.visible && !g.locked && obb_intersects_rect(g.transform, g.size, marquee) {
                hits.push(id.clone());
            }
        };
        for id in self.page.iter().flat_map(|p| &p.roots) {
            let r = self.geometry[id].aabb;
            if let NodeKind::Frame { children, .. } = &doc.nodes[id].kind
                && !(marquee.contains(Point { x: r.x, y: r.y })
                    && marquee.contains(Point { x: r.x + r.width, y: r.y + r.height }))
            {
                for child in children { consider(child); }
            } else {
                consider(id);
            }
        }
        hits
    }
}

fn obb_intersects_rect(transform: Affine, size: (f64, f64), rect: Rect) -> bool {
    let corners = [
        transform.apply(Point { x: 0., y: 0. }),
        transform.apply(Point { x: size.0, y: 0. }),
        transform.apply(Point { x: size.0, y: size.1 }),
        transform.apply(Point { x: 0., y: size.1 }),
    ];
    let axes = [
        Vec2 { x: transform.a, y: transform.b },
        Vec2 { x: transform.c, y: transform.d },
        Vec2 { x: 1., y: 0. },
        Vec2 { x: 0., y: 1. },
    ];
    let rc = [
        Point { x: rect.x, y: rect.y },
        Point { x: rect.x + rect.width, y: rect.y },
        Point { x: rect.x + rect.width, y: rect.y + rect.height },
        Point { x: rect.x, y: rect.y + rect.height },
    ];
    axes.iter().all(|axis| {
        let len = (axis.x * axis.x + axis.y * axis.y).sqrt().max(1e-12);
        let axis = Vec2 { x: axis.x / len, y: axis.y / len };
        let project = |p: Point| p.x * axis.x + p.y * axis.y;
        let (a0, a1) = corners.iter().map(|p| project(*p)).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
        let (b0, b1) = rc.iter().map(|p| project(*p)).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
        a1 >= b0 && b1 >= a0
    })
}
fn hit(
    list: &[DisplayItem],
    clips: &[Clip],
    overlay: &Overlay,
    state: &EditorState,
    p: Point,
    _deep: bool,
) -> Option<Hit> {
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
        if overlay.rotate_zones.len() == 4 {
            let inv = overlay.selection.and_then(|b| b.transform.inverse());
            if let Some(inv) = inv {
                let q = inv.apply(p);
                let b = overlay.selection.unwrap();
                let corners = [(0., 0.), (b.size.0, 0.), (b.size.0, b.size.1), (0., b.size.1)];
                for (i, c) in corners.into_iter().enumerate() {
                    let dx = q.x - c.0;
                    let dy = q.y - c.1;
                    let outside = match i {
                        0 => dx <= 0. && dy <= 0.,
                        1 => dx >= 0. && dy <= 0.,
                        2 => dx >= 0. && dy >= 0.,
                        _ => dx <= 0. && dy >= 0.,
                    };
                    let distance = dx.hypot(dy);
                    if outside && distance >= 4. / state.camera.zoom && distance <= 16. / state.camera.zoom {
                        return Some(Hit { id: id.clone(), handle: Some(Handle::Rotate) });
                    }
                }
            }
        }
    }
    let result = list.iter()
        .rev()
        .find(|item| !item.locked && clip_contains(clips, item.clip, p) && item.contains(p, state.camera.zoom))
        .map(|item| Hit {
            id: item.node.id.clone(),
            handle: None,
        });
    result
}

fn clip_contains(clips: &[Clip], mut index: Option<u32>, p: Point) -> bool {
    let mut depth = 0;
    while let Some(i) = index {
        let Some(clip) = i.checked_sub(1).and_then(|n| clips.get(n as usize)) else {
            return false;
        };
        let q = clip.inv.apply(p);
        let h = (clip.size.0 / 2., clip.size.1 / 2.);
        let dx = q.x.min(clip.size.0 - q.x);
        let dy = q.y.min(clip.size.1 - q.y);
        let corner = match (q.x < h.0, q.y < h.1) {
            (true, true) => 0,
            (false, true) => 1,
            (false, false) => 2,
            (true, false) => 3,
        };
        let r = f64::from(clip.radii[corner]).min(h.0.min(h.1));
        if dx < 0. || dy < 0. || (dx < r && dy < r && (r - dx).hypot(r - dy) > r) {
            return false;
        }
        depth += 1;
        if depth >= 64 {
            return false;
        }
        index = clip.parent;
    }
    true
}
impl DisplayItem {
    /// World bounds of the shadow source, before offsets and filters.
    pub fn stroke_bounds(&self) -> Rect {
        stroke_bounds(&self.node, self.aabb)
    }

    fn contains(&self, p: Point, zoom: f64) -> bool {
        let Some(local) = self.transform.inverse().map(|t| t.apply(p)) else {
            return false;
        };
        if let NodeKind::Path { path, fill_rule } = &self.node.kind {
            return self.opacity > 0. && crate::path::hit(&self.node, path, *fill_rule, local, zoom);
        }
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
                page: None,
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
        let scene = black_box(Scene::build(
            doc,
            &doc.pages[0],
            &mut text,
            &fonts,
            doc.pin_images(&ImageStore::default()),
        ));
        samples.push(start.elapsed());
        assert_eq!(scene.list.len(), 10000);
    }
    println!("rectangles raw {samples:?}");
    samples.sort();
    println!(
        "10k rectangles, median scene rebuild over 51 runs: {:?}",
        samples[25]
    );
}

#[test]
#[ignore = "release timing probe"]
fn components_10k() {
    use std::{hint::black_box, time::Instant};
    let s = Session::new();
    let mut cmds = vec![];
    for i in 0..99 {
        cmds.push(Command::CreateNode {
            page: None,
            id: Some(format!("box{i}")),
            parent: None,
            index: None,
            node: NodeInit::default(),
        });
    }
    cmds.push(Command::CreateComponent {
        ids: (0..99).map(|i| format!("box{i}")).collect(),
        id: Some("main".into()),
        name: None,
        description: None,
    });
    for i in 0..99 {
        cmds.push(Command::CreateInstance {
            page: None,
            component: "main".into(),
            parent: None,
            index: None,
            x: i as f64,
            y: 0.,
            id: Some(format!("copy{i}")),
            name: None,
        });
    }
    s.dispatch(Origin::Ui, cmds, None).unwrap();
    let mut doc = (*s.snapshot().document).clone();
    assert_eq!(doc.nodes.len(), 10000);
    let mut text = Some(TextService::new());
    let mut builds = vec![];
    let mut edits = vec![];
    let mut full = vec![];
    let (fonts, images) = (s.fonts(), s.images());
    for i in 1..=51 {
        let start = Instant::now();
        let scene = black_box(Scene::build(
            &doc,
            &doc.pages[0],
            &mut text,
            &fonts,
            doc.pin_images(&images),
        ));
        builds.push(start.elapsed());
        assert_eq!(scene.list.len(), 10000);
        let cmd = Command::UpdateNode {
            ignore_constraints: false,
            id: "box0".into(),
            patch: NodePatch {
                x: Some(i as f64),
                ..Default::default()
            },
        };
        let start = Instant::now();
        s.dispatch(Origin::Ui, vec![cmd], None).unwrap();
        full.push(start.elapsed());
        doc = (*s.snapshot().document).clone();
        // Isolate normalization from draft cloning, history and scene rebuild.
        doc.edit("box0", i).props.x = -(i as f64);
        let start = Instant::now();
        assert!(doc.normalize_checked(text.as_mut().unwrap()).unwrap());
        edits.push(start.elapsed());
        assert_eq!(
            doc.nodes
                .values()
                .filter(|n| n.source.as_deref() == Some("box0") && n.x == -(i as f64))
                .count(),
            99
        );
    }
    for (label, mut values) in [("build", builds), ("normalize", edits), ("dispatch", full)] {
        println!("{label} raw {values:?}");
        values.sort();
        println!("{label} median {:?} p95 {:?}", values[25], values[48]);
    }
}
