use crate::*;
use schemars::JsonSchema;
use serde::Serialize;
use std::{ops::Range, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, JsonSchema)]
pub struct ViewOptions {
    pub snapping: bool,
    pub smart_guides: bool,
    pub snap_grids: bool,
    pub show_rulers: bool,
    pub show_layout_grids: bool,
}
impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            snapping: true,
            smart_guides: true,
            snap_grids: true,
            show_rulers: false,
            show_layout_grids: true,
        }
    }
}

impl LayoutGrid {
    pub fn color(&self) -> &str {
        match self {
            Self::Uniform { color, .. }
            | Self::Columns { color, .. }
            | Self::Rows { color, .. } => color,
        }
    }
    /// Local band origin and thickness. A zero thickness denotes a hairline.
    pub fn bands(&self, x: bool, extent: f64, zoom: f64, range: Range<f64>) -> Vec<(f64, f64)> {
        let lo = range.start.max(0.);
        let hi = range.end.min(extent);
        if hi < lo {
            return vec![];
        }
        match self {
            Self::Uniform {
                visible: true,
                size,
                offset,
                ..
            } if size * zoom >= 4. => {
                let start = lo + (offset - lo).rem_euclid(*size);
                (0..16384)
                    .map(|i| start + i as f64 * size)
                    .take_while(|v| *v <= hi)
                    .map(|v| (v, 0.))
                    .collect()
            }
            Self::Columns {
                visible: true,
                count,
                gutter,
                margin,
                align,
                size,
                ..
            }
            | Self::Rows {
                visible: true,
                count,
                gutter,
                margin,
                align,
                size,
                ..
            } if matches!(self, Self::Columns { .. }) == x => {
                let n = f64::from(*count);
                let gaps = (n - 1.) * gutter;
                let stretch = (extent - 2. * margin - gaps) / n;
                let width = if *align == GridAlign::Stretch {
                    stretch
                } else {
                    size.unwrap_or(stretch)
                };
                if width * zoom < 4. {
                    return vec![];
                }
                let free = extent - width * n - gaps;
                let start = match align {
                    GridAlign::Center => free / 2.,
                    GridAlign::End => free - margin,
                    _ => *margin,
                };
                (0..*count)
                    .map(|i| start + f64::from(i) * (width + gutter))
                    .filter(|v| *v <= hi && *v + width >= lo)
                    .map(|v| (v, width))
                    .collect()
            }
            _ => vec![],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct DistancePill {
    pub at: Point,
    pub distance: f64,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, JsonSchema)]
pub struct SnapResult {
    pub delta: Point,
    pub guides: Vec<(Point, Point)>,
    pub spacing: Vec<DistancePill>,
}

#[derive(Clone, Debug, PartialEq)]
struct GridTarget {
    world: Affine,
    bounds: Rect,
    frame: Arc<Node>,
    handle: Option<Handle>,
}

// Project the moving box onto each frame's axes before looking up nearby bands.
fn projected(t: Affine, size: (f64, f64)) -> Rect {
    let center = t.apply(Point {
        x: size.0 / 2.,
        y: size.1 / 2.,
    });
    let width = t.a.abs() * size.0 + t.c.abs() * size.1;
    let height = t.b.abs() * size.0 + t.d.abs() * size.1;
    Rect {
        x: center.x - width / 2.,
        y: center.y - height / 2.,
        width,
        height,
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Index {
    bounds: Rect,
    siblings: Vec<Rect>,
    order: [Vec<usize>; 2],
    parents: Vec<Rect>,
    lines: [Vec<f64>; 2],
    grids: Vec<GridTarget>,
    handle: Option<Handle>,
    options: ViewOptions,
    zoom: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SnapDrag {
    index: Arc<Index>,
    held: [Option<f64>; 2],
    grid_held: [Option<f64>; 2],
    pub result: SnapResult,
}
fn axes(r: Rect, i: usize) -> (f64, f64, f64, f64) {
    if i == 0 {
        (r.x, r.width, r.y, r.height)
    } else {
        (r.y, r.height, r.x, r.width)
    }
}
fn point(i: usize, x: f64, y: f64) -> Point {
    if i == 0 {
        Point { x, y }
    } else {
        Point { x: y, y: x }
    }
}

impl Index {
    fn sort_siblings(&mut self) {
        for (axis, order) in self.order.iter_mut().enumerate() {
            order.extend(0..self.siblings.len());
            order.sort_by(|&a, &b| {
                axes(self.siblings[a], axis)
                    .0
                    .total_cmp(&axes(self.siblings[b], axis).0)
            });
        }
    }
}

impl SnapDrag {
    pub fn new(
        doc: &Document,
        page: &Page,
        scene: &Scene,
        ids: &[NodeId],
        parent: Option<&str>,
        bounds: Rect,
        handle: Option<Handle>,
        options: ViewOptions,
        zoom: f64,
    ) -> Self {
        let mut index = Index {
            bounds,
            siblings: vec![],
            order: Default::default(),
            parents: vec![],
            lines: Default::default(),
            grids: vec![],
            handle,
            options,
            zoom,
        };
        if options.show_rulers && options.snapping {
            for g in &page.guides {
                index.lines[usize::from(g.axis == Axis::Horizontal)].push(g.position);
            }
        }
        let moving: std::collections::HashSet<_> = ids.iter().collect();
        let mut parents: std::collections::BTreeSet<_> = ids
            .iter()
            .map(|id| doc.nodes[id].parent.as_deref())
            .collect();
        if ids.is_empty() {
            parents.insert(parent);
        }
        let orientation = if let [id] = ids {
            scene.transform(id).unwrap_or_default()
        } else {
            Affine::IDENTITY
        };
        index.handle = handle.map(|h| tools::cursor_handle(h, orientation));
        let shared_parent = parents.len() == 1;
        for parent in parents {
            let children =
                parent.map_or(page.roots.as_slice(), |key| doc.nodes[key].kind.children());
            for child in children {
                if !moving.contains(child)
                    && doc.nodes[child].opacity > 0.
                    && let Some(r) = scene.snap_bounds(child)
                {
                    index.siblings.push(r);
                }
            }
            let Some(key) = parent else { continue };
            let frame = &doc.nodes[key];
            let Some(r) = scene.snap_bounds(key) else {
                continue;
            };
            index.parents.push(r);
            if !options.snap_grids || !options.show_layout_grids || frame.layout_grids.is_empty() {
                continue;
            }
            let world = scene.transform(key).unwrap_or_default();
            let inv = world.inverse().unwrap_or_default();
            let local = ids
                .iter()
                .filter_map(|id| {
                    Some(projected(
                        inv.mul(scene.transform(id).ok()?),
                        scene.size(id).ok()?,
                    ))
                })
                .reduce(Rect::union)
                .unwrap_or_else(|| {
                    projected(
                        inv.mul(Affine::translate(bounds.x, bounds.y)),
                        (bounds.width, bounds.height),
                    )
                });
            index.grids.push(GridTarget {
                world,
                bounds: local,
                frame: frame.clone(),
                handle: handle.map(|h| tools::cursor_handle(h, inv.mul(orientation))),
            });
        }
        if shared_parent && handle.is_none() && options.snapping {
            index.sort_siblings();
        }
        Self {
            index: Arc::new(index),
            held: [None; 2],
            grid_held: [None; 2],
            result: Default::default(),
        }
    }

    pub fn update(&mut self, x: f64, y: f64, bypass: bool) -> Point {
        let idx = &self.index;
        self.result = SnapResult {
            delta: Point { x, y },
            ..Default::default()
        };
        if bypass {
            self.held = [None; 2];
            self.grid_held = [None; 2];
            return self.result.delta;
        }
        for i in 0..2 {
            let (base, len, cross, height) = axes(idx.bounds, i);
            let delta = [x, y][i];
            let low = cross + [y, x][i];
            let high = low + height;
            let mut anchors = vec![base, base + len / 2., base + len];
            if let Some(h) = idx.handle {
                let (sx, sy) = tools::handle_sign(h);
                let sign = [sx, sy][i];
                if sign == 0. {
                    continue;
                }
                anchors = vec![if sign < 0. { base } else { base + len }];
            }
            let mut best = None;
            let mut error = f64::INFINITY;
            let held = self.held[i];
            let mut consider = |d: f64, line: (Point, Point), gap: Option<[(f64, f64); 2]>| {
                let dist = (d - delta).abs() * idx.zoom;
                let sticky = Some(d) == held && dist <= 8.;
                let score = if sticky { -1. } else { dist };
                if (sticky || dist <= 5.) && score < error {
                    error = score;
                    best = Some((d, line, gap));
                }
            };
            let mut align = |v: f64, a: f64, b: f64| {
                for anchor in &anchors {
                    consider(
                        v - anchor,
                        (point(i, v, a.min(low)), point(i, v, b.max(high))),
                        None,
                    )
                }
            };
            for &v in &idx.lines[i] {
                align(v, low - 12. / idx.zoom, high + 12. / idx.zoom)
            }
            if idx.options.snapping {
                for &r in idx.parents.iter().chain(&idx.siblings) {
                    let (a, w, b, h) = axes(r, i);
                    for v in [a, a + w / 2., a + w] {
                        align(v, b, b + h)
                    }
                }
            }
            if idx.options.snapping && idx.handle.is_none() {
                let row: Vec<_> = idx.order[i]
                    .iter()
                    .map(|&j| axes(idx.siblings[j], i))
                    .filter(|&(_, _, b, h)| b < high && b + h > low)
                    .collect();
                for (j, pair) in row.windows(2).enumerate() {
                    let [(a, w, b, h), (c, u, e, f)] = [pair[0], pair[1]];
                    let gap = c - a - w;
                    let top = b.max(e).max(low);
                    let bottom = (b + h).min(e + f).min(high);
                    if gap <= 0. || top >= bottom {
                        continue;
                    }
                    let mid = (top + bottom) / 2.;
                    let mut equal = |pos: f64, gaps: [(f64, f64); 2]| {
                        consider(
                            pos - base,
                            (point(i, gaps[0].0, mid), point(i, gaps[1].1, mid)),
                            Some(gaps),
                        )
                    };
                    if gap > len {
                        let pos = a + w + (gap - len) / 2.;
                        equal(pos, [(a + w, pos), (pos + len, c)]);
                    }
                    let pos = c + u + gap;
                    if row.get(j + 2).is_none_or(|next| next.0 >= pos + len) {
                        equal(pos, [(a + w, c), (c + u, pos)])
                    }
                    let pos = a - gap - len;
                    if j == 0 || row[j - 1].0 + row[j - 1].1 <= pos {
                        equal(pos, [(pos + len, a), (a + w, c)])
                    }
                }
            }
            self.held[i] = best.map(|b| b.0);
            if let Some((d, (a, b), gaps)) = best {
                if i == 0 {
                    self.result.delta.x = d
                } else {
                    self.result.delta.y = d
                }
                if idx.options.smart_guides {
                    if let Some(gaps) = gaps {
                        let mid = if i == 0 { a.y } else { a.x };
                        for (l, r) in gaps {
                            self.result
                                .guides
                                .push((point(i, l, mid), point(i, r, mid)));
                            self.result.spacing.push(DistancePill {
                                at: point(i, (l + r) / 2., mid),
                                distance: r - l,
                            });
                        }
                    } else {
                        self.result.guides.push((a, b))
                    }
                }
            }
        }
        // Preserve geometric alignment on each resolved world axis. For an
        // oblique frame both world components participate in either local axis.
        let previous = self.grid_held;
        self.grid_held = [None; 2];
        for target in &idx.grids {
            let t = target.world;
            let local = t.inverse().unwrap_or_default().linear_apply(Vec2 { x, y });
            let frame = &target.frame;
            for i in 0..2 {
                let dir = if i == 0 { (t.a, t.b) } else { (t.c, t.d) };
                if (dir.0.abs() > 1e-9 && self.held[0].is_some())
                    || (dir.1.abs() > 1e-9 && self.held[1].is_some())
                {
                    continue;
                }
                let (start, len, other, span) = axes(target.bounds, i);
                let extent = [frame.width, frame.height][i];
                let transverse = [frame.height, frame.width][i];
                let d = [local.x, local.y][i];
                let cross = other + [local.y, local.x][i];
                if cross > transverse || cross + span < 0. {
                    continue;
                }
                let mut best = None;
                let mut score = f64::INFINITY;
                for (j, anchor) in [start, start + len / 2., start + len]
                    .into_iter()
                    .enumerate()
                {
                    if let Some(h) = target.handle {
                        let (sx, sy) = tools::handle_sign(h);
                        let sign = [sx, sy][i];
                        if sign == 0. || j != if sign < 0. { 0 } else { 2 } {
                            continue;
                        }
                    }
                    let at = anchor + d;
                    let radius = 8. / idx.zoom;
                    for grid in &frame.layout_grids {
                        for (v, w) in grid.bands(i == 0, extent, idx.zoom, at - radius..at + radius)
                        {
                            for edge in [v, v + w] {
                                if edge < 0. || edge > extent {
                                    continue;
                                }
                                let dist = (edge - at).abs() * idx.zoom;
                                let sticky = previous[i]
                                    .is_some_and(|prev| (prev - (edge - anchor)).abs() < 1e-8)
                                    && dist <= 8.;
                                let rank = if sticky { -1. } else { dist };
                                if (sticky || dist <= 5.) && rank < score {
                                    score = rank;
                                    best = Some((edge, edge - anchor));
                                }
                            }
                        }
                    }
                }
                if let Some((edge, snapped)) = best {
                    self.grid_held[i] = Some(snapped);
                    self.result.delta.x += dir.0 * (snapped - d);
                    self.result.delta.y += dir.1 * (snapped - d);
                    if idx.options.smart_guides {
                        self.result.guides.push((
                            t.apply(point(i, edge, 0.)),
                            t.apply(point(i, edge, transverse)),
                        ));
                    }
                }
            }
            if self.grid_held.iter().any(Option::is_some) {
                break;
            }
        }
        self.result.delta
    }
}

impl RenderSnapshot {
    pub fn query_snap(
        &self,
        ids: &[NodeId],
        delta: Point,
        handle: Option<Handle>,
        zoom: Option<f64>,
    ) -> ResultOf<SnapResult> {
        let zoom = zoom.unwrap_or(self.camera.zoom);
        require(zoom.is_finite() && zoom > 0., "zoom")?;
        require(delta.x.is_finite() && delta.y.is_finite(), "delta")?;
        let ids = self.document.top_level(ids)?;
        require(
            !ids.is_empty()
                && ids
                    .iter()
                    .all(|id| self.document.node_page(id) == Some(&self.state.active_page)),
            "ids",
        )?;
        if handle.is_none()
            && ids
                .iter()
                .any(|id| layout::flow_parent(&self.document, &self.document.nodes[id]).is_some())
        {
            return Ok(SnapResult {
                delta,
                ..Default::default()
            });
        }
        let scene = self.scene();
        let bounds = scene
            .bounds(Some(&ids))
            .ok_or_else(|| DispatchError::invalid("ids", "missing geometry"))?;
        let mut drag = SnapDrag::new(
            &self.document,
            self.active_page(),
            &scene,
            &ids,
            None,
            bounds,
            handle,
            self.state.view_options,
            zoom,
        );
        drag.update(delta.x, delta.y, false);
        Ok(drag.result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latch_is_in_view_points_and_bypass_resets_it() {
        let doc = Document::default();
        let mut page = (*doc.pages[0]).clone();
        page.guides.push(RulerGuide {
            id: "g".into(),
            axis: Axis::Vertical,
            position: 40.,
        });
        let options = ViewOptions {
            show_rulers: true,
            ..Default::default()
        };
        let mut drag = SnapDrag::new(
            &doc,
            &page,
            &Scene::default(),
            &[],
            None,
            Rect::default(),
            None,
            options,
            2.,
        );
        assert_eq!(drag.update(37., 0., false).x, 37.);
        assert_eq!(drag.update(37.5, 0., false).x, 40.);
        assert_eq!(drag.update(44., 0., false).x, 40.);
        assert_eq!(drag.update(44.1, 0., false).x, 44.1);
        assert_eq!(drag.update(39., 0., false).x, 40.);
        assert_eq!(drag.update(39., 0., true).x, 39.);
        assert!(drag.result.guides.is_empty());
        assert_eq!(drag.update(43., 0., false).x, 43.);

        for hidden in [
            ViewOptions {
                show_rulers: false,
                snapping: true,
                ..Default::default()
            },
            ViewOptions {
                show_rulers: true,
                snapping: false,
                ..Default::default()
            },
        ] {
            let mut off = SnapDrag::new(
                &doc,
                &page,
                &Scene::default(),
                &[],
                None,
                Rect::default(),
                None,
                hidden,
                2.,
            );
            assert_eq!(off.update(39., 0., false).x, 39.);
            assert!(off.result.guides.is_empty());
        }
    }

    #[test]
    fn equal_gaps_require_a_common_transverse_interval() {
        let doc = Document::default();
        let mut drag = SnapDrag::new(
            &doc,
            &doc.pages[0],
            &Scene::default(),
            &[],
            None,
            Rect {
                x: 200.,
                y: 0.,
                width: 20.,
                height: 20.,
            },
            None,
            ViewOptions::default(),
            1.,
        );
        Arc::make_mut(&mut drag.index).siblings = vec![
            Rect {
                x: 0.,
                y: 0.,
                width: 20.,
                height: 20.,
            },
            Rect {
                x: 50.,
                y: 5.,
                width: 20.,
                height: 20.,
            },
        ];
        Arc::make_mut(&mut drag.index).sort_siblings();
        assert_eq!(drag.update(-103., 0., false).x, -100.);
        assert_eq!(drag.result.spacing.len(), 2);
        assert!(drag.result.spacing.iter().all(|p| p.distance == 30.));
        assert_eq!(drag.update(-103., 20., false).x, -103.);
        assert!(drag.result.spacing.is_empty());
    }
}
