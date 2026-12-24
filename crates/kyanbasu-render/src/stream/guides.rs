use super::*;
use crate::atlas::{Atlas, Quad};
use kyanbasu_core::{Affine, Axis, Camera, FontRegistry, Point, TextLayout};
use nsh_gpu::wgpu::{Device, Queue};
use std::sync::Arc;

// The small UI atlas has its own generation. Panning/ruler updates cannot
// evict document masks referenced by the cached scene stream.
pub(crate) struct Labels {
    pub(crate) atlas: Atlas,
    layout: Arc<TextLayout>,
}
impl Labels {
    pub(crate) fn new(device: &Device) -> Self {
        let fonts = Arc::new(FontRegistry::default());
        Self {
            layout: kyanbasu_core::overlay_numbers(&fonts),
            atlas: Atlas::with_side(device, fonts, 256),
        }
    }

    pub(crate) fn numbers(&mut self, device: &Device, queue: &Queue, scale: f32) -> Vec<Quad> {
        let mut frame = self.atlas.frame(device, queue, scale, false);
        let mut digits = Vec::new();
        for run in &self.layout.runs {
            frame.run(run, [0.; 2], |mut quad| {
                quad.rect[0] = (7. - quad.rect[2]) * 0.5;
                digits.push(quad);
            });
        }
        self.atlas.trim();
        digits
    }
}

pub(crate) fn grid_frames(s: &RenderSnapshot) -> impl Iterator<Item = &DisplayItem> {
    s.display_list
        .iter()
        .filter(|i| !i.node.layout_grids.is_empty())
}

const PINK: u32 = u32::from_le_bytes([255, 51, 102, 255]);
const INK: u32 = u32::from_le_bytes([66, 72, 88, 255]);
const PAPER: u32 = u32::from_le_bytes([247, 248, 250, 255]);

impl Stream {
    fn solid(&mut self, bounds: [f64; 4], transform: Affine, color: u32, radius: f64, clip: u32) {
        self.push(
            Instance {
                kind: SHAPE,
                rect: bounds.map(|v| v as f32),
                xform: transform.coefficients().map(|v| v as f32),
                first: color,
                _pad: [1, 0, 0],
                opacity: 1.,
                radii: [radius as f32; 4],
                clip,
                ..Default::default()
            },
            None,
        )
    }

    fn grids(&mut self, s: &RenderSnapshot, width: f64, height: f64) {
        let c = s.camera;
        let center = c.view_to_world(Point {
            x: width / 2.,
            y: height / 2.,
        });
        for (index, item) in grid_frames(s).enumerate() {
            let clip = (s.clips.len() + index + 1) as u32;
            let inv = item.transform.inverse().unwrap_or_default();
            let p = inv.apply(center);
            let dx = (inv.a.abs() * width + inv.c.abs() * height) / (2. * c.zoom);
            let dy = (inv.b.abs() * width + inv.d.abs() * height) / (2. * c.zoom);
            let (w, h) = item.size;
            if p.x + dx < 0. || p.x - dx > w || p.y + dy < 0. || p.y - dy > h {
                continue;
            }
            for grid in &item.node.layout_grids {
                let color = rgba(grid.color());
                for (x, extent, range) in [
                    (true, w, p.x - dx..p.x + dx),
                    (false, h, p.y - dy..p.y + dy),
                ] {
                    for (at, span) in grid.bands(x, extent, c.zoom, range) {
                        let band = if span == 0. { 1. / c.zoom } else { span };
                        let bounds = if x {
                            [at, 0., band, h]
                        } else {
                            [0., at, w, band]
                        };
                        self.solid(bounds, item.transform, color, 0., clip);
                    }
                }
            }
        }
    }
}

// All UI dimensions below are logical points; invert the camera once at
// emission so labels and strips remain constant size across zoom levels.
struct Ui<'a> {
    stream: Stream,
    camera: Camera,
    numbers: &'a [Quad],
}
impl Ui<'_> {
    fn panel(&mut self, [x, y, w, h]: [f64; 4], color: u32, radius: f64) {
        let p = self.camera.view_to_world(Point { x, y });
        let z = self.camera.zoom;
        self.stream.solid(
            [p.x, p.y, w / z, h / z],
            Affine::IDENTITY,
            color,
            radius / z,
            0,
        )
    }

    fn label(&mut self, text: &str, x: f64, y: f64, vertical: bool, color: u32) {
        let p = self.camera.view_to_world(Point { x, y });
        let mut t = Affine::translate(p.x, p.y);
        if vertical {
            t = t.mul(Affine::rotate_deg(90.));
        }
        for (cell, ch) in text.bytes().enumerate() {
            let index = match ch {
                b'.' => 10,
                b'-' => 11,
                b'0'..=b'9' => (ch - b'0') as usize,
                _ => continue,
            };
            let Some(q) = self.numbers.get(index) else {
                continue;
            };
            let mut rect = q.rect;
            rect[0] += cell as f32 * 7.;
            self.stream.page = q.page;
            self.stream.push(
                Instance {
                    kind: if q.color { COLOR_GLYPH } else { GLYPH },
                    rect: rect.map(|v| v / self.camera.zoom as f32),
                    xform: t.coefficients().map(|v| v as f32),
                    radii: q.texels,
                    first: color,
                    opacity: 1.,
                    ..Default::default()
                },
                None,
            );
        }
    }

    fn rulers(&mut self, width: f64, height: f64) {
        let c = self.camera;
        let target = 64. / c.zoom;
        let base = 10f64.powf(target.log10().floor());
        let step = [1., 2., 5., 10.]
            .map(|n| n * base)
            .into_iter()
            .find(|v| *v >= target)
            .unwrap_or(base * 10.);
        let pitch = step * c.zoom;
        for (vertical, origin, length) in [(false, c.x, width), (true, c.y, height)] {
            let axes = |x, y, w, h| if vertical { [y, x, h, w] } else { [x, y, w, h] };
            self.panel(axes(0., 0., length, 20.), PAPER, 0.);
            self.panel(axes(0., 19., length, 1.), rgba("#c0c4ceff"), 0.);
            let first = (-origin / pitch).floor();
            for i in 0..=(length / pitch).ceil() as usize + 1 {
                let n = first + i as f64;
                let at = n * pitch + origin;
                for minor in 0..5 {
                    let offset = (at + minor as f64 * pitch / 5.).round();
                    let h = if minor == 0 { 9. } else { 4. };
                    self.panel(axes(offset, 19. - h, 1., h), INK, 0.);
                }
                let v = n * step;
                let label = if v == 0. { "0".into() } else { format!("{v}") };
                if vertical {
                    self.label(&label, 13., at + 3., true, INK);
                } else {
                    self.label(&label, at + 3., 1., false, INK);
                }
            }
        }
        self.panel([0., 0., 20., 20.], rgba("#e4e7edff"), 0.);
    }
}

pub(crate) fn ui(
    s: &RenderSnapshot,
    size: (u32, u32),
    scale: f32,
    digits: Option<&[Quad]>,
) -> Stream {
    let (w, h) = (size.0 as f64 / scale as f64, size.1 as f64 / scale as f64);
    let c = s.camera;
    let mut ui = Ui {
        stream: Stream::default(),
        camera: c,
        numbers: digits.unwrap_or_default(),
    };
    let options = &s.state.view_options;
    if options.show_layout_grids {
        ui.stream.grids(s, w, h);
    }
    if options.smart_guides {
        for &(a, b) in &s.overlay.snap.guides {
            let (a, b) = (c.world_to_view(a), c.world_to_view(b));
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let t = Affine::translate((a.x - c.x) / c.zoom, (a.y - c.y) / c.zoom)
                .mul(Affine::rotate_deg(dy.atan2(dx).to_degrees()));
            ui.stream.solid(
                [0., -0.5 / c.zoom, dx.hypot(dy) / c.zoom, 1. / c.zoom],
                t,
                PINK,
                0.,
                0,
            );
            for p in [a, b] {
                ui.panel([p.x - 2., p.y - 2., 4., 4.], PINK, 2.);
            }
        }
        for pill in &s.overlay.snap.spacing {
            let p = c.world_to_view(pill.at);
            let value = format!("{:.1}", pill.distance);
            let label = value.trim_end_matches(".0");
            let width = label.len() as f64 * 7. + 8.;
            ui.panel([p.x - width / 2., p.y - 8., width, 16.], PINK, 4.);
            ui.label(label, p.x - width / 2. + 4., p.y - 6., false, u32::MAX);
        }
    }
    for instance in overlays(&s.overlay) {
        ui.stream.push(instance, None);
    }
    if options.show_rulers {
        for g in &s.overlay.page_guides {
            let pos = g.position * c.zoom;
            let bounds = if g.axis == Axis::Vertical {
                [(pos + c.x).round(), 0., 1., h]
            } else {
                [0., (pos + c.y).round(), w, 1.]
            };
            ui.panel(bounds, rgba("#00aaddff"), 0.);
        }
        ui.rulers(w, h);
    }
    ui.stream
}
