use crate::atlas::Atlas;
use crate::stream::{self, Batch, Brush, Instance, Stop, Stream};
use bytemuck::Pod;
use kyanbasu_core::{Camera, Clip, DisplayItem, FontRegistry, Rect, RenderSnapshot, ZoomActivity};
use nsh_gpu::wgpu::*;
use std::sync::{Arc, Weak};

#[derive(Clone, Copy, Default)]
pub struct DrawOptions {
    pub overlays: bool,
    /// Straight sRGB. None uses the snapshot's workspace colour.
    pub background: Option<[u8; 4]>,
}

fn pipeline(device: &Device, format: TextureFormat) -> RenderPipeline {
    let shader = device.create_shader_module(nsh_gpu::wgpu::include_wgsl!("scene.wgsl"));
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some("Kyanbasu scene"),
        layout: None,
        vertex: VertexState {
            module: &shader,
            entry_point: Some("vs"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(ColorTargetState {
                format,
                blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: ColorWrites::ALL,
            })],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn buffer(device: &Device, size: u64, usage: BufferUsages) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: Some("Kyanbasu"),
        size,
        usage: usage | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn storage<T: Pod>(device: &Device, count: usize) -> Buffer {
    buffer(
        device,
        (size_of::<T>() * count.max(1)).next_power_of_two() as u64,
        BufferUsages::STORAGE,
    )
}

#[repr(C)]
#[derive(Clone, Copy, Pod, bytemuck::Zeroable)]
struct ClipGpu {
    inv0: [f32; 4],
    inv1: [f32; 4],
    size: [f32; 2],
    size_pad: [f32; 2],
    radii: [f32; 4],
    parent: u32,
    pad: [u32; 3],
}
// Must equal the WGSL `Clip` stride in scene.wgsl (scalar padding only).
const _: () = assert!(std::mem::size_of::<ClipGpu>() == 80);
fn clip_gpu(c: &Clip) -> ClipGpu {
    ClipGpu {
        inv0: [c.inv.a as f32, c.inv.c as f32, c.inv.e as f32, 0.],
        inv1: [c.inv.b as f32, c.inv.d as f32, c.inv.f as f32, 0.],
        size: [c.size.0 as f32, c.size.1 as f32],
        size_pad: [0.; 2],
        radii: c.radii,
        parent: c.parent.unwrap_or(0),
        pad: [0; 3],
    }
}

fn upload<T: Pod>(device: &Device, queue: &Queue, buf: &mut Buffer, data: &[T]) -> bool {
    let bytes = bytemuck::cast_slice(data);
    let grew = bytes.len() as u64 > buf.size();
    if grew {
        *buf = storage::<T>(device, data.len());
    }
    if !bytes.is_empty() {
        queue.write_buffer(buf, 0, bytes);
    }
    grew
}

pub(super) fn pass<'a>(
    encoder: &'a mut CommandEncoder,
    view: &TextureView,
    load: LoadOp<Color>,
) -> RenderPass<'a> {
    encoder.begin_render_pass(&RenderPassDescriptor {
        label: Some("Kyanbasu"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load,
                store: StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}

fn clear_color(rgba: [u8; 4]) -> Color {
    let [r, g, b, a] = rgba.map(|c| c as f64 / 255.);
    Color {
        r: r * a,
        g: g * a,
        b: b * a,
        a,
    }
}

fn scissor(
    clip: Option<Rect>,
    camera: Camera,
    scale: f32,
    (w, h): (u32, u32),
) -> (u32, u32, u32, u32) {
    let Some(r) = clip else { return (0, 0, w, h) };
    let edge =
        |v: f64, t: f64, max: u32| (((v * camera.zoom + t) * scale as f64).round() as u32).min(max);
    let x = edge(r.x, camera.x, w);
    let y = edge(r.y, camera.y, h);
    (
        x,
        y,
        edge(r.x + r.width, camera.x, w) - x,
        edge(r.y + r.height, camera.y, h) - y,
    )
}

/// Cached resources for one device. Scene data is in world points, including
/// overlay anchors. Only text masks depend on pixel density.
pub struct SceneRenderer {
    pub(super) atlas: Atlas,
    pub(super) settling_wheel: bool,
    text_view: Option<(f32, bool)>,
    format: TextureFormat,
    pipeline: RenderPipeline,
    camera: Buffer,
    instances: Buffer,
    brushes: Buffer,
    stops: Buffer,
    clips: Buffer,
    bindings: Option<BindGroup>,
    batches: Vec<Batch>,
    rev: Option<u64>,
    list: Weak<Vec<DisplayItem>>,
    overlay: Vec<Instance>,
}

impl SceneRenderer {
    /// For scenes without fonts. Use [Self::with_fonts] for text.
    pub fn new(device: &Device, format: TextureFormat) -> Self {
        Self::with_fonts(device, format, Arc::default())
    }

    /// Use the registry that owns the snapshot's font keys for text scenes.
    pub fn with_fonts(device: &Device, format: TextureFormat, fonts: Arc<FontRegistry>) -> Self {
        Self {
            atlas: Atlas::new(device, fonts),
            settling_wheel: false,
            text_view: None,
            format,
            pipeline: pipeline(device, format),
            camera: buffer(device, 32, BufferUsages::UNIFORM),
            instances: storage::<Instance>(device, 1),
            brushes: storage::<Brush>(device, 1),
            stops: storage::<Stop>(device, 1),
            clips: storage::<ClipGpu>(device, 1),
            bindings: None,
            batches: vec![],
            rev: None,
            list: Weak::new(),
            overlay: vec![],
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        device: &Device,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        target: &TextureView,
        format: TextureFormat,
        size_px: (u32, u32),
        scale: f32,
        snapshot: &RenderSnapshot,
        opts: DrawOptions,
    ) {
        let format_changed = format != self.format;
        if format_changed {
            self.pipeline = pipeline(device, format);
            self.format = format;
            self.bindings = None;
        }
        let c = snapshot.camera;
        let density = c.zoom as f32 * scale;
        let uniform = [
            size_px.0 as f32,
            size_px.1 as f32,
            c.x as f32 * scale,
            c.y as f32 * scale,
            density,
            scale,
            0.,
            0.,
        ];
        queue.write_buffer(&self.camera, 0, bytemuck::bytes_of(&uniform));

        let wheel = matches!(snapshot.state.zoom_activity,
            Some(ZoomActivity::WheelUntil(end)) if std::time::Instant::now() < end);
        let zooming = wheel || snapshot.state.zoom_activity == Some(ZoomActivity::Pinch);
        let reuse = (zooming || snapshot.state.gesture.is_some())
            && self
                .text_view
                .is_some_and(|(old, reusing)| old != density || reusing);
        // Keep requesting frames through the first sharp frame after wheel idle.
        self.settling_wheel = wheel && reuse;
        let text_view = (density, reuse);
        // Distinguish independent sessions and subtree exports at the same rev.
        let changed = self.text_view.is_some_and(|old| old != text_view)
            || self.rev != Some(snapshot.rev)
            || self.list.as_ptr() != Arc::as_ptr(&snapshot.display_list);
        let overlay = if opts.overlays {
            stream::overlays(&snapshot.overlay)
        } else {
            vec![]
        };
        if changed {
            let mut frame = self.atlas.frame(device, queue, density, reuse);
            let stream = Stream::build(&snapshot.display_list, &mut frame);
            self.text_view = stream.has_text.then_some(text_view);
            self.atlas.trim();
            self.batches = stream.batches;
            // Reserve space after the scene for outlines, handles and a marquee.
            let capacity = stream.instances.len() + 12;
            if self.instances.size() < (capacity * size_of::<Instance>()) as u64 {
                self.instances = storage::<Instance>(device, capacity);
                self.bindings = None;
            }
            upload(device, queue, &mut self.instances, &stream.instances);
            let brushes_grew = upload(device, queue, &mut self.brushes, &stream.brushes);
            let stops_grew = upload(device, queue, &mut self.stops, &stream.stops);
            let clip_data: Vec<_> = snapshot.clips.iter().map(clip_gpu).collect();
            let clips_grew = upload(device, queue, &mut self.clips, &clip_data);
            if brushes_grew || stops_grew || clips_grew {
                self.bindings = None;
            }
            self.rev = Some(snapshot.rev);
            self.list = Arc::downgrade(&snapshot.display_list);
        }
        let end = self.batches.last().map_or(0, |b| b.range.end);
        if changed || self.overlay != overlay {
            if !overlay.is_empty() {
                queue.write_buffer(
                    &self.instances,
                    end as u64 * size_of::<Instance>() as u64,
                    bytemuck::cast_slice(&overlay),
                );
            }
            self.overlay = overlay;
        }
        self.atlas.bind(device, &self.pipeline, format_changed);
        let bindings = self.bindings.get_or_insert_with(|| {
            let buffers = [
                &self.camera,
                &self.instances,
                &self.brushes,
                &self.stops,
                &self.clips,
            ];
            let entries = std::array::from_fn::<_, 5, _>(|binding| BindGroupEntry {
                binding: binding as u32,
                resource: buffers[binding].as_entire_binding(),
            });
            device.create_bind_group(&BindGroupDescriptor {
                label: Some("Kyanbasu scene"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &entries,
            })
        });
        {
            let clear = clear_color(opts.background.unwrap_or(snapshot.background));
            let mut scene = pass(encoder, target, LoadOp::Clear(clear));
            scene.set_pipeline(&self.pipeline);
            scene.set_bind_group(0, &*bindings, &[]);
            let mut page = None;
            for batch in &self.batches {
                let (x, y, w, h) = scissor(batch.clip, c, scale, size_px);
                if w == 0 || h == 0 {
                    continue;
                }
                // The pipeline requires a binding even for an initial shape-only draw.
                let required = batch.page.or(page).unwrap_or(0);
                if page != Some(required) {
                    scene.set_bind_group(1, self.atlas.binding(required), &[]);
                    page = Some(required);
                }
                scene.set_scissor_rect(x, y, w, h);
                scene.draw(0..6, batch.range.clone());
            }
        }
        if !self.overlay.is_empty() {
            let mut ui = pass(encoder, target, LoadOp::Load);
            ui.set_pipeline(&self.pipeline);
            ui.set_bind_group(0, &*bindings, &[]);
            ui.set_bind_group(1, self.atlas.binding(0), &[]);
            ui.draw(0..6, end..end + self.overlay.len() as u32);
        }
    }
}
