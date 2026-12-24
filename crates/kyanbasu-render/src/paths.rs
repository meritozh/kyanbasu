//! Local-space meshes survive camera changes. Keep only the current display list.
use kurbo::{BezPath, PathEl};
use kyanbasu_core::{FillRule, Node, NodeId, NodeKind, StrokeCap, StrokeJoin, closed_outline};
use lyon_tessellation::{self as lyon, BuffersBuilder, VertexBuffers, path::Path};
use nsh_gpu::wgpu::{
    Buffer, BufferUsages, Device,
    util::{BufferInitDescriptor, DeviceExt},
};
use std::{
    collections::HashMap,
    sync::{Arc, Weak},
};

#[derive(Clone)]
pub(super) struct Mesh {
    pub vertices: Buffer,
    pub indices: Buffer,
    pub count: u32,
}

#[derive(Default)]
pub(super) struct Meshes(HashMap<(NodeId, u64), Entry>);
#[derive(Default)]
pub(super) struct Entry {
    source: Weak<Node>,
    pub fill: Option<Mesh>,
    pub stroke: Option<Mesh>,
}

impl Meshes {
    pub fn take_or_build(&mut self, old: &mut Self, device: &Device, node: &Arc<Node>) -> &Entry {
        let key = (node.id.clone(), node.rev);
        // A fresh document or undo branch can reuse the same id and revision.
        let cached = old
            .0
            .remove(&key)
            .filter(|e| e.source.as_ptr() == Arc::as_ptr(node));
        self.0
            .entry(key)
            .or_insert_with(|| cached.unwrap_or_else(|| build(device, node)))
    }
}

type Geometry = VertexBuffers<[f32; 2], u32>;
fn upload(device: &Device, data: Geometry) -> Option<Mesh> {
    if data.indices.is_empty() {
        return None;
    }
    let buffer = |usage, contents| {
        device.create_buffer_init(&BufferInitDescriptor {
            label: Some("Kyanbasu path"),
            contents,
            usage,
        })
    };
    Some(Mesh {
        vertices: buffer(BufferUsages::VERTEX, bytemuck::cast_slice(&data.vertices)),
        indices: buffer(BufferUsages::INDEX, bytemuck::cast_slice(&data.indices)),
        count: data.indices.len() as u32,
    })
}

fn convert(elements: impl Iterator<Item = PathEl>) -> Path {
    let point = |p: kurbo::Point| lyon::math::point(p.x as f32, p.y as f32);
    let mut path = Path::svg_builder();
    for el in elements {
        match el {
            PathEl::MoveTo(p) => {
                path.move_to(point(p));
            }
            PathEl::LineTo(p) => {
                path.line_to(point(p));
            }
            PathEl::QuadTo(a, p) => {
                path.quadratic_bezier_to(point(a), point(p));
            }
            PathEl::CurveTo(a, b, p) => {
                path.cubic_bezier_to(point(a), point(b), point(p));
            }
            PathEl::ClosePath => path.close(),
        }
    }
    path.build()
}

fn build(device: &Device, node: &Arc<Node>) -> Entry {
    let mut entry = Entry {
        source: Arc::downgrade(node),
        ..Default::default()
    };
    let curve = match &node.kind {
        NodeKind::Path { path, .. } => BezPath::from_svg(path).ok(),
        _ => closed_outline(node).ok(),
    };
    let Some(curve) = curve else { return entry };
    if let NodeKind::Path { fill_rule, .. } = node.kind
        && (!node.fills.is_empty() || node.background_blur().is_some())
    {
        let rule = match fill_rule {
            FillRule::NonZero => lyon::FillRule::NonZero,
            FillRule::EvenOdd => lyon::FillRule::EvenOdd,
        };
        let mut data = Geometry::new();
        if lyon::FillTessellator::new()
            .tessellate_path(
                &convert(curve.iter()),
                &lyon::FillOptions::default().with_fill_rule(rule),
                &mut BuffersBuilder::new(&mut data, |v: lyon::FillVertex| v.position().to_array()),
            )
            .is_ok()
        {
            entry.fill = upload(device, data);
        }
    }
    if let Some(s) = &node.stroke
        && s.width > 0.
    {
        let path = if s.dash.is_empty() {
            convert(curve.iter())
        } else {
            let pattern: Vec<_> = s.dash.iter().copied().map(f64::from).collect();
            convert(kurbo::dash(curve.iter(), s.dash_offset.into(), &pattern))
        };
        let mut options = lyon::StrokeOptions::default()
            .with_line_width(s.width)
            .with_miter_limit(s.miter_limit.max(1.));
        options.start_cap = match s.cap {
            StrokeCap::Butt => lyon::LineCap::Butt,
            StrokeCap::Round => lyon::LineCap::Round,
            StrokeCap::Square => lyon::LineCap::Square,
        };
        options.end_cap = options.start_cap;
        options.line_join = match s.join {
            StrokeJoin::Miter => lyon::LineJoin::Miter,
            StrokeJoin::Round => lyon::LineJoin::Round,
            StrokeJoin::Bevel => lyon::LineJoin::Bevel,
        };
        let mut data = Geometry::new();
        if lyon::StrokeTessellator::new()
            .tessellate_path(
                &path,
                &options,
                &mut BuffersBuilder::new(&mut data, |v: lyon::StrokeVertex| {
                    v.position().to_array()
                }),
            )
            .is_ok()
        {
            entry.stroke = upload(device, data);
        }
    }
    entry
}
