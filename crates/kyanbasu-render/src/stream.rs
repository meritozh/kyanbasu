//! World-space instance stream. Only consecutive equal scissors may be batched.
use bytemuck::{Pod, Zeroable};
use kyanbasu_core::{DisplayItem, NodeKind, Overlay, Paint, Rect, StrokeAlign};
use std::ops::Range;

const SHAPE: u32 = 0;
const SHADOW: u32 = 1;
const OUTLINE: u32 = 2;
const HANDLE: u32 = 3;

// Keep these layouts in sync with scene.wgsl.
#[repr(C)]
#[derive(Default, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(super) struct Instance {
    rect: [f32; 4],
    radii: [f32; 4],
    kind: u32,
    ellipse: u32,
    first: u32,
    count: u32,
    opacity: f32,
    stroke: f32,
    outer: f32,
    sigma: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Brush {
    axis: [f32; 4],
    first: u32,
    count: u32,
    color: u32,
    pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Stop {
    offset: f32,
    color: u32,
}

pub(super) struct Batch {
    pub clip: Option<Rect>,
    pub range: Range<u32>,
}

#[derive(Default)]
pub(super) struct Stream {
    pub instances: Vec<Instance>,
    pub brushes: Vec<Brush>,
    pub stops: Vec<Stop>,
    pub batches: Vec<Batch>,
}

fn rect(r: Rect) -> [f32; 4] {
    [r.x as f32, r.y as f32, r.width as f32, r.height as f32]
}

fn rgba(hex: &str) -> u32 {
    // Core validates #rrggbbaa. WGSL unpack4x8unorm takes R in the low byte.
    u32::from_str_radix(&hex[1..], 16).unwrap().swap_bytes()
}

impl Brush {
    fn solid(color: &str) -> Self {
        Self {
            axis: [0.; 4],
            first: 0,
            count: 0,
            color: rgba(color),
            pad: 0,
        }
    }
}

impl Stream {
    fn paint(&mut self, paint: &Paint) {
        self.brushes.push(match paint {
            Paint::Solid { color } => Brush::solid(color),
            Paint::LinearGradient { from, to, stops } => {
                let first = self.stops.len() as u32;
                self.stops.extend(stops.iter().map(|s| Stop {
                    offset: s.offset,
                    color: rgba(&s.color),
                }));
                Brush {
                    axis: [from[0], from[1], to[0], to[1]],
                    first,
                    count: stops.len() as u32,
                    color: 0,
                    pad: 0,
                }
            }
        });
    }

    fn push(&mut self, instance: Instance, clip: Option<Rect>) {
        let start = self.instances.len() as u32;
        self.instances.push(instance);
        if let Some(batch) = self.batches.last_mut()
            && batch.clip == clip
        {
            batch.range.end += 1;
        } else {
            self.batches.push(Batch {
                clip,
                range: start..start + 1,
            });
        }
    }

    pub fn build(items: &[DisplayItem]) -> Self {
        let mut stream = Self::default();
        for item in items {
            let node = &item.node;
            if matches!(node.kind, NodeKind::Text { .. }) {
                // Emit one glyph instance per item.text run glyph here via
                // stream.push(glyph, item.clip), preserving exact painter order.
                continue;
            }
            let bounds = rect(item.rect);
            let limit = bounds[2].min(bounds[3]) * 0.5;
            let mut shape = Instance {
                kind: SHAPE,
                rect: bounds,
                radii: node.corner_radius.map(|r| r.min(limit)),
                ellipse: matches!(node.kind, NodeKind::Ellipse) as u32,
                opacity: item.opacity,
                ..Default::default()
            };

            if let Some(s) = &node.shadow
                && s.visible
                && limit + s.spread > 0.
            {
                let mut shadow = shape;
                shadow.kind = SHADOW;
                shadow.rect = [
                    bounds[0] + s.x - s.spread,
                    bounds[1] + s.y - s.spread,
                    bounds[2] + 2. * s.spread,
                    bounds[3] + 2. * s.spread,
                ];
                shadow.radii = shape
                    .radii
                    .map(|r| if r == 0. { 0. } else { (r + s.spread).max(0.) });
                shadow.sigma = s.blur * 0.5;
                shadow.first = stream.brushes.len() as u32;
                stream.brushes.push(Brush::solid(&s.color));
                stream.push(shadow, item.clip);
            }
            shape.first = stream.brushes.len() as u32;
            shape.count = node.fills.len() as u32;
            for fill in &node.fills {
                stream.paint(fill);
            }
            if let Some(s) = &node.stroke {
                shape.stroke = s.width;
                shape.outer = match s.align {
                    StrokeAlign::Inside => 0.,
                    StrokeAlign::Center => s.width * 0.5,
                    StrokeAlign::Outside => s.width,
                };
                stream.paint(&s.paint);
            }
            if shape.count > 0 || shape.stroke > 0. {
                stream.push(shape, item.clip);
            }
        }
        stream
    }
}

pub(super) fn overlays(o: &Overlay) -> Vec<Instance> {
    let mut result = Vec::new();
    for r in [o.hover, o.selection_bounds, o.creation_preview]
        .into_iter()
        .flatten()
    {
        result.push(Instance {
            kind: OUTLINE,
            rect: rect(r),
            ..Default::default()
        });
    }
    for (_, p) in &o.handles {
        result.push(Instance {
            kind: HANDLE,
            rect: [p.x as f32, p.y as f32, 0., 0.],
            ..Default::default()
        });
    }
    result
}
