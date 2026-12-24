//! World-space instance stream. Only consecutive matching scissors and atlas pages may be batched.
use crate::atlas::GlyphFrame;
use crate::paths::{Mesh, Meshes};
use bytemuck::{Pod, Zeroable};
use kyanbasu_core::{BlendMode, Blur, DropShadow, RenderSnapshot};
use kyanbasu_core::{DisplayItem, NodeKind, Overlay, Paint, Rect, StrokeAlign};
use std::ops::Range;

pub(super) enum Op {
    Draw(Range<usize>),
    Push {
        blend_mode: BlendMode,
        bounds: Rect,
        opacity: f32,
        radius: f32,
        clip: u32,
    },
    Pop {
        exclude: Option<Range<usize>>,
    },
    Backdrop {
        bounds: Rect,
        radius: f32,
        mask: Range<usize>,
        opacity: f32,
    },
    Mask {
        bounds: Rect,
        support: f32,
        offset: f32,
        mask: Range<usize>,
        clip: u32,
    },
    Shadow {
        shadow: DropShadow,
        clip: u32,
    },
    InnerShadow {
        shadow: DropShadow,
        clip: u32,
    },
    EndMask,
}
fn radius(b: Option<Blur>) -> f32 {
    b.map_or(0., |b| b.radius)
}

const SHAPE: u32 = 0;
const SHADOW: u32 = 1;
const OUTLINE: u32 = 2;
const HANDLE: u32 = 3;
const COLOR_GLYPH: u32 = 9;
const GLYPH: u32 = 4;
const MARQUEE: u32 = 5;
const STEM: u32 = 6;
const INNER_SHADOW: u32 = 8;
const TEXT_MARK: u32 = 7;

// Keep these layouts in sync with scene.wgsl.
#[repr(C)]
#[derive(Default, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(super) struct Instance {
    rect: [f32; 4],
    xform: [f32; 6],
    _xform_pad: [f32; 2],
    radii: [f32; 4],
    kind: u32,
    ellipse: u32,
    first: u32,
    count: u32,
    opacity: f32,
    stroke: f32,
    outer: f32,
    sigma: f32,
    clip: u32,
    _pad: [u32; 3],
}
// Must equal the WGSL `Instance` stride in scene.wgsl (scalar padding only).
const _: () = assert!(std::mem::size_of::<Instance>() == 112);

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Brush {
    axis: [f32; 4],
    pub image: [f32; 4],
    first: u32,
    count: u32,
    color: u32,
    mode: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct Stop {
    offset: f32,
    color: u32,
}

pub(super) struct ImageDraw {
    pub batch: usize,
    pub brush: usize,
    pub hash: String,
    pub tile: bool,
}

pub(super) struct Batch {
    pub image: Option<nsh_gpu::wgpu::BindGroup>,
    pub mesh: Option<Mesh>,
    pub mono_page: Option<usize>,
    pub color_page: Option<usize>,
    pub clip: Option<Rect>,
    pub range: Range<u32>,
}

impl Batch {
    pub fn pages(&self) -> (usize, Option<usize>) {
        (self.mono_page.unwrap_or(0), self.color_page)
    }
}
#[derive(Default)]
pub(super) struct Stream {
    pub images: Vec<ImageDraw>,
    pub instances: Vec<Instance>,
    pub brushes: Vec<Brush>,
    pub stops: Vec<Stop>,
    pub batches: Vec<Batch>,
    pub has_text: bool,
    page: usize,
    pub ops: Vec<Op>,
    barrier: bool,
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
        Self::packed(rgba(color))
    }

    fn packed(color: u32) -> Self {
        Self {
            image: [0.; 4],
            axis: [0.; 4],
            first: 0,
            count: 0,
            color,
            mode: 0,
        }
    }
}

impl Stream {
    fn paint(&mut self, paint: &Paint) {
        let brush = match paint {
            Paint::Image {
                image,
                scale_mode,
                transform,
                opacity,
            } => {
                use kyanbasu_core::ImageScaleMode::*;
                let [a, b, c, d, e, f] = transform
                    .unwrap_or([1., 0., 0., 1., 0., 0.])
                    .map(|n| n as f32);
                self.images.push(ImageDraw {
                    batch: self.batches.len(),
                    brush: self.brushes.len(),
                    hash: image.clone(),
                    tile: *scale_mode == Tile,
                });
                self.barrier = true;
                Brush {
                    axis: [a, b, c, d],
                    image: [e, f, 0., 0.],
                    mode: match scale_mode {
                        Fill => 2,
                        Fit => 3,
                        Crop => 4,
                        Tile => 5,
                    },
                    color: opacity.to_bits(),
                    first: 0,
                    count: 0,
                }
            }
            Paint::Solid { color } => Brush::solid(color),
            Paint::LinearGradient { from, to, stops }
            | Paint::RadialGradient { from, to, stops } => {
                let first = self.stops.len() as u32;
                self.stops.extend(stops.iter().map(|s| Stop {
                    offset: s.offset,
                    color: rgba(&s.color),
                }));
                Brush {
                    image: [0.; 4],
                    axis: [from[0], from[1], to[0], to[1]],
                    first,
                    count: stops.len() as u32,
                    color: 0,
                    mode: matches!(paint, Paint::RadialGradient { .. }) as u32,
                }
            }
        };
        self.brushes.push(brush);
    }

    fn push(&mut self, instance: Instance, clip: Option<Rect>) {
        // Only glyphs constrain the atlas page of a batch.
        let color_page = (instance.kind == COLOR_GLYPH).then_some(self.page);
        let page = (instance.kind == GLYPH).then_some(self.page);
        let start = self.instances.len() as u32;
        self.instances.push(instance);
        if let Some(batch) = self.batches.last_mut()
            && !self.barrier
            && batch.mesh.is_none()
            && batch.clip == clip
            && (color_page.is_none()
                || batch.color_page.is_none()
                || batch.color_page == color_page)
            && (page.is_none() || batch.mono_page.is_none() || batch.mono_page == page)
        {
            batch.color_page = batch.color_page.or(color_page);
            batch.mono_page = batch.mono_page.or(page);
            batch.range.end += 1;
        } else {
            self.batches.push(Batch {
                image: None,
                mesh: None,
                mono_page: page,
                color_page,
                clip,
                range: start..start + 1,
            });
        }
        self.barrier = self
            .images
            .last()
            .is_some_and(|draw| draw.batch + 1 == self.batches.len());
    }

    fn path(&mut self, instance: Instance, clip: Option<Rect>, mesh: &Mesh) {
        let start = self.instances.len() as u32;
        self.instances.push(instance);
        self.batches.push(Batch {
            image: None,
            mesh: Some(mesh.clone()),
            mono_page: None,
            color_page: None,
            clip,
            range: start..start + 1,
        });
    }

    pub fn build(
        device: &nsh_gpu::wgpu::Device,
        cache: &mut Meshes,
        snapshot: &RenderSnapshot,
        projection: Option<(&str, &kyanbasu_core::TextLayout)>,
        glyphs: &mut GlyphFrame<'_>,
    ) -> Self {
        let mut stream = Self::default();
        let mut current = Meshes::default();
        let mut active = Vec::new();
        let mut pending = 0;
        let mut chain = Vec::new();
        for item in snapshot.display_list.iter() {
            let node = &item.node;
            chain.clear();
            let mut cursor = Some(node);
            while let Some(n) = cursor {
                let container = matches!(
                    n.kind,
                    NodeKind::Group { .. } | NodeKind::Instance { .. } | NodeKind::Frame { .. }
                );
                let direct = if container {
                    BlendMode::PassThrough
                } else {
                    BlendMode::Normal
                };
                if n.blend_mode != direct
                    || radius(n.layer_blur()) > 0.
                    || (n.opacity < 1.
                        && (container
                            || n.shadows(true).next().is_some()
                            || n.fills
                                .iter()
                                .chain(n.stroke.iter().map(|s| &s.paint))
                                .filter(|p| matches!(p, Paint::Image { .. }))
                                .take(2)
                                .count()
                                > 1))
                {
                    chain.push(n);
                }
                cursor = n.parent.as_ref().map(|id| &snapshot.document.nodes[id]);
            }
            chain.reverse();
            let common = active
                .iter()
                .zip(&chain)
                .take_while(|(a, b)| **a == b.id.as_str())
                .count();
            let backdrop = radius(node.background_blur());
            let drops = node.shadows(false).next().is_some();
            let inner = node.shadows(true).next().is_some();
            let raster = (drops || inner)
                && (item.text.is_some()
                    || matches!(node.kind, NodeKind::Path { .. })
                    || node.fills.iter().any(|p| matches!(p, Paint::Image { .. })));
            let special = backdrop > 0. || raster;
            let clip = item.clip.unwrap_or(0);
            if common != active.len() || common != chain.len() || special {
                if pending < stream.batches.len() {
                    stream.ops.push(Op::Draw(pending..stream.batches.len()));
                }
                for _ in active.drain(common..) {
                    stream.ops.push(Op::Pop { exclude: None });
                }
                for n in &chain[common..] {
                    active.push(n.id.as_str());
                    stream.ops.push(Op::Push {
                        blend_mode: n.blend_mode,
                        bounds: snapshot.visual_bounds(&n.id).unwrap(),
                        opacity: n.opacity,
                        radius: radius(n.layer_blur()),
                        clip,
                    });
                }
                pending = stream.batches.len();
                stream.barrier = true;
            }
            let isolated = active.last().is_some_and(|id| *id == node.id);
            let opacity = if isolated { 1. } else { node.opacity };
            let (drop_end, fill_end) = stream.item(
                device,
                cache,
                &mut current,
                item,
                projection,
                glyphs,
                opacity,
                raster,
            );
            if special {
                let end = stream.batches.len();
                let mut exclude = None;
                let mut mask = pending..end;
                if backdrop > 0. {
                    if item.text.is_none() {
                        stream.barrier = true;
                        let mut shape = Instance {
                            rect: [0., 0., item.size.0 as f32, item.size.1 as f32],
                            xform: item.transform.coefficients().map(|v| v as f32),
                            radii: node
                                .corner_radius
                                .map(|r| r.min(item.size.0.min(item.size.1) as f32 * 0.5)),
                            ellipse: matches!(node.kind, NodeKind::Ellipse) as u32,
                            clip,
                            opacity: 1.,
                            ..Default::default()
                        };
                        shape.first = stream.brushes.len() as u32;
                        shape.count = 1;
                        stream.brushes.push(Brush::solid("#ffffffff"));
                        if matches!(node.kind, NodeKind::Path { .. }) {
                            if let Some(fill) = &current.take_or_build(cache, device, node).fill {
                                stream.path(shape, item.clip_aabb, fill);
                            }
                        } else {
                            stream.push(shape, item.clip_aabb);
                        }
                        mask = end..stream.batches.len();
                    }
                    let backdrop_index = stream.ops.len() - usize::from(isolated);
                    // Composite only the exterior shadow. Sampling it into the
                    // backdrop would darken the glass even if drawn first.
                    if drops {
                        exclude = Some(mask.clone());
                        stream.ops.push(Op::Push {
                            blend_mode: BlendMode::Normal,
                            bounds: snapshot.visual_bounds(&node.id).unwrap(),
                            opacity: 1.,
                            radius: 0.,
                            clip,
                        });
                    }
                    let op = Op::Backdrop {
                        bounds: item.aabb,
                        radius: backdrop,
                        mask,
                        opacity: node.opacity,
                    };
                    // Sample the parent before opening the item's isolated layer.
                    stream.ops.insert(backdrop_index, op);
                }
                let world_shadow = |s: &DropShadow| {
                    let t = item.transform;
                    DropShadow {
                        x: (t.a * s.x as f64 + t.c * s.y as f64) as f32,
                        y: (t.b * s.x as f64 + t.d * s.y as f64) as f32,
                        ..s.clone()
                    }
                };
                // A stroke-only path is itself the inset silhouette. Paint it
                // before the inner shadow and share its mask with drop shadows.
                let fill_end = if raster && fill_end == pending {
                    end
                } else {
                    fill_end
                };
                if raster {
                    // Translation affects which source pixels are needed, not
                    // the padding around the mask for the separable filters.
                    let mut support = 0_f32;
                    let mut offset = 0_f32;
                    for s in node.shadows(false).chain(node.shadows(true)) {
                        support = support.max(1.5 * s.blur + s.spread.abs());
                        offset = offset.max(s.x.hypot(s.y));
                    }
                    let mask = |through| Op::Mask {
                        bounds: item.stroke_bounds(),
                        support,
                        offset,
                        mask: pending..through,
                        clip,
                    };
                    stream.ops.push(mask(if drops { end } else { fill_end }));
                    for s in node.shadows(false) {
                        stream.ops.push(Op::Shadow {
                            shadow: world_shadow(s),
                            clip,
                        });
                    }
                    // Replace the full silhouette only when the inset needs
                    // distinct fill coverage. Op::Mask releases the old surface.
                    if drops && inner && fill_end < end {
                        stream.ops.push(mask(fill_end));
                    }
                }
                if drop_end > pending {
                    stream.ops.push(Op::Draw(pending..drop_end));
                    pending = drop_end;
                }
                if exclude.is_some() {
                    stream.ops.push(Op::Pop { exclude });
                }
                stream.ops.push(Op::Draw(pending..fill_end));
                if raster {
                    for s in node.shadows(true) {
                        stream.ops.push(Op::InnerShadow {
                            shadow: world_shadow(s),
                            clip,
                        });
                    }
                    stream.ops.push(Op::EndMask);
                }
                if fill_end < end {
                    stream.ops.push(Op::Draw(fill_end..end));
                }
                pending = stream.batches.len();
                stream.barrier = true;
            }
        }
        if !stream.ops.is_empty() {
            if pending < stream.batches.len() {
                stream.ops.push(Op::Draw(pending..stream.batches.len()));
            }
            stream
                .ops
                .extend(active.iter().map(|_| Op::Pop { exclude: None }));
        }
        *cache = current;
        stream
    }

    #[allow(clippy::too_many_arguments)]
    fn item(
        &mut self,
        device: &nsh_gpu::wgpu::Device,
        cache: &mut Meshes,
        current: &mut Meshes,
        item: &DisplayItem,
        projection: Option<(&str, &kyanbasu_core::TextLayout)>,
        glyphs: &mut GlyphFrame<'_>,
        opacity: f32,
        raster_shadow: bool,
    ) -> (usize, usize) {
        let stream = self;
        let start = stream.batches.len();
        let node = &item.node;
        let projected = projection
            .filter(|(id, _)| *id == node.id)
            .map(|(_, layout)| layout);
        if let Some(text) = projected.or(item.text.as_deref()) {
            stream.has_text = true;
            // Glyph positions are local to the text box. Translation-only
            // nodes contribute their world origin while the atlas is built
            // so its four subpixel bins remain correct. Rotated text uses
            // bin zero and lets the shader sample the mask bilinearly.
            let origin = if item.transform.is_translation() {
                [item.transform.e as f32, item.transform.f as f32]
            } else {
                [0.; 2]
            };
            for run in &text.runs {
                glyphs.run(run, origin, |quad| {
                    stream.page = quad.page;
                    stream.push(
                        Instance {
                            kind: if quad.color { COLOR_GLYPH } else { GLYPH },
                            clip: item.clip.unwrap_or(0),
                            rect: [
                                quad.rect[0] - origin[0],
                                quad.rect[1] - origin[1],
                                quad.rect[2],
                                quad.rect[3],
                            ],
                            xform: item.transform.coefficients().map(|v| v as f32),
                            radii: quad.texels,
                            first: u32::from_le_bytes(run.color),
                            opacity,
                            ..Default::default()
                        },
                        item.clip_aabb,
                    );
                });
                for bar in [run.underline, run.strikethrough].into_iter().flatten() {
                    let first = stream.brushes.len() as u32;
                    stream
                        .brushes
                        .push(Brush::packed(u32::from_le_bytes(run.color)));
                    stream.push(
                        Instance {
                            kind: SHAPE,
                            rect: rect(bar),
                            xform: item.transform.coefficients().map(|v| v as f32),
                            clip: item.clip.unwrap_or(0),
                            first,
                            count: 1,
                            opacity,
                            ..Default::default()
                        },
                        item.clip_aabb,
                    );
                }
            }
            return (start, stream.batches.len());
        }
        let path = matches!(node.kind, NodeKind::Path { .. });
        let bounds = [0., 0., item.size.0 as f32, item.size.1 as f32];
        let limit = bounds[2].min(bounds[3]) * 0.5;
        let mut shape = Instance {
            kind: SHAPE,
            rect: bounds,
            radii: node.corner_radius.map(|r| r.min(limit)),
            ellipse: matches!(node.kind, NodeKind::Ellipse) as u32,
            opacity,
            ..Default::default()
        };

        for s in node
            .shadows(false)
            .filter(|s| !raster_shadow && limit + s.spread > 0.)
        {
            let mut shadow = shape;
            shadow.kind = SHADOW;
            shadow.rect = [
                s.x - s.spread,
                s.y - s.spread,
                bounds[2] + 2. * s.spread,
                bounds[3] + 2. * s.spread,
            ];
            shadow.radii = shape
                .radii
                .map(|r| if r == 0. { 0. } else { (r + s.spread).max(0.) });
            shadow.sigma = s.blur * 0.5;
            shadow.first = stream.brushes.len() as u32;
            stream.brushes.push(Brush::solid(&s.color));
            shadow.xform = item.transform.coefficients().map(|v| v as f32);
            shadow.clip = item.clip.unwrap_or(0);
            stream.push(shadow, item.clip_aabb);
        }
        let drop_end = stream.batches.len();
        if radius(node.background_blur()) > 0. {
            stream.barrier = true;
        }
        shape.first = stream.brushes.len() as u32;
        shape.xform = item.transform.coefficients().map(|v| v as f32);
        shape.clip = item.clip.unwrap_or(0);
        let meshes = (path || node.stroke.as_ref().is_some_and(|s| !s.dash.is_empty()))
            .then(|| current.take_or_build(cache, device, node));
        let path_fill = meshes
            .as_ref()
            .filter(|_| path)
            .and_then(|m| m.fill.as_ref());
        let emit = |stream: &mut Stream, shape: Instance| {
            if let Some(fill) = path_fill {
                stream.path(shape, item.clip_aabb, fill);
            } else {
                stream.push(shape, item.clip_aabb);
            }
        };
        // Each draw binds one texture. Preserve paint order and group opacity
        // when a second image requires another draw.
        let mut has_image = false;
        if !path || path_fill.is_some() {
            for fill in &node.fills {
                if matches!(fill, Paint::Image { .. }) {
                    if has_image {
                        emit(stream, shape);
                        shape.first = stream.brushes.len() as u32;
                        shape.count = 0;
                    }
                    has_image = true;
                }
                stream.paint(fill);
                shape.count += 1;
            }
        }
        let inner = node.shadows(true).next().is_some();
        if inner {
            if shape.count > 0 {
                emit(stream, shape);
            }
            shape.count = 0;
            if !raster_shadow {
                for s in node.shadows(true) {
                    let instance = Instance {
                        kind: INNER_SHADOW,
                        outer: s.spread,
                        sigma: s.blur * 0.5,
                        _pad: [s.x.to_bits(), s.y.to_bits(), 0],
                        first: stream.brushes.len() as u32,
                        ..shape
                    };
                    stream.brushes.push(Brush::solid(&s.color));
                    stream.push(instance, item.clip_aabb);
                }
            }
            shape.first = stream.brushes.len() as u32;
            if raster_shadow {
                stream.barrier = true;
            }
        }
        let fill_end = stream.batches.len();
        if let Some(meshes) = meshes {
            if shape.count > 0 {
                emit(stream, shape);
            }
            if let (Some(s), Some(stroke)) = (&node.stroke, &meshes.stroke) {
                shape.first = stream.brushes.len() as u32;
                shape.count = 1;
                stream.paint(&s.paint);
                stream.path(shape, item.clip_aabb, stroke);
            }
            return (
                drop_end,
                if inner {
                    fill_end
                } else {
                    stream.batches.len()
                },
            );
        }
        if let Some(s) = node.stroke.as_ref().filter(|s| s.width > 0.) {
            if shape.count > 0 && has_image && matches!(s.paint, Paint::Image { .. }) {
                emit(stream, shape);
                shape.first = stream.brushes.len() as u32;
                shape.count = 0;
            }
            shape.stroke = s.width;
            shape.outer = match s.align {
                StrokeAlign::Inside => 0.,
                StrokeAlign::Center => s.width * 0.5,
                StrokeAlign::Outside => s.width,
            };
            stream.paint(&s.paint);
        }
        if shape.count > 0 || shape.stroke > 0. {
            stream.push(shape, item.clip_aabb);
        }
        (
            drop_end,
            if inner {
                fill_end
            } else {
                stream.batches.len()
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_batches_ignore_glyph_page_changes() {
        let mut stream = Stream::default();
        stream.push(
            Instance {
                kind: SHAPE,
                ..Default::default()
            },
            None,
        );
        stream.page = 7;
        stream.push(
            Instance {
                kind: SHAPE,
                ..Default::default()
            },
            None,
        );
        assert_eq!(stream.batches.len(), 1);
        assert_eq!(stream.batches[0].mono_page, None);
        assert_eq!(stream.batches[0].range, 0..2);
        for kind in [GLYPH, SHAPE, GLYPH] {
            stream.push(
                Instance {
                    kind,
                    ..Default::default()
                },
                None,
            );
        }
        assert_eq!(stream.batches.len(), 1);
        assert_eq!(stream.batches[0].mono_page, Some(7));
        assert_eq!(stream.batches[0].range, 0..5);
        stream.page = 8;
        stream.push(
            Instance {
                kind: GLYPH,
                ..Default::default()
            },
            None,
        );
        assert_eq!(stream.batches.len(), 2);
    }
}

pub(super) fn overlays(o: &Overlay) -> Vec<Instance> {
    let mut result = Vec::new();
    if let Some(edit) = &o.text_edit {
        let mut mark = |r, opacity| {
            result.push(Instance {
                kind: TEXT_MARK,
                rect: rect(r),
                xform: edit.transform.coefficients().map(|v| v as f32),
                opacity,
                ..Default::default()
            })
        };
        for &r in &edit.selection {
            mark(r, 0.25);
        }
        for &r in &edit.underline {
            mark(r, 1.);
        }
        mark(edit.caret, 1.);
        return result;
    }
    for b in [o.hover, o.selection].into_iter().flatten() {
        result.push(Instance {
            kind: OUTLINE,
            rect: [0., 0., b.size.0 as f32, b.size.1 as f32],
            xform: b.transform.coefficients().map(|v| v as f32),
            ..Default::default()
        });
    }
    if let Some(r) = o.creation_preview {
        result.push(Instance {
            kind: OUTLINE,
            rect: rect(r),
            xform: [1., 0., 0., 1., 0., 0.],
            ..Default::default()
        });
    }
    if let Some(r) = o.marquee {
        result.push(Instance {
            kind: MARQUEE,
            rect: rect(r),
            xform: [1., 0., 0., 1., 0., 0.],
            ..Default::default()
        });
    }
    for (a, b) in o.stems.iter().chain(&o.insertion_bar) {
        let (x, y) = (b.x - a.x, b.y - a.y);
        let length = x.hypot(y);
        if length == 0. {
            continue;
        }
        let (c, s) = ((x / length) as f32, (y / length) as f32);
        result.push(Instance {
            kind: STEM,
            rect: [0., 0., length as f32, 0.],
            xform: [c, s, -s, c, a.x as f32, a.y as f32],
            ..Default::default()
        });
    }
    for p in &o.knobs {
        result.push(Instance {
            kind: HANDLE,
            ellipse: 1,
            rect: [p.x as f32, p.y as f32, 0., 0.],
            xform: [1., 0., 0., 1., 0., 0.],
            ..Default::default()
        });
    }
    for p in o.handles.iter().map(|(_, p)| p).chain(&o.anchors) {
        result.push(Instance {
            kind: HANDLE,
            rect: [p.x as f32, p.y as f32, 0., 0.],
            first: u32::from(o.active_anchor == Some(*p)),
            // Handles are world-positioned squares; an all-zero xform would collapse them to the origin.
            xform: [1., 0., 0., 1., 0., 0.],
            ..Default::default()
        });
    }
    result
}

mod guides;
pub(super) use guides::{Labels, grid_frames, ui};
