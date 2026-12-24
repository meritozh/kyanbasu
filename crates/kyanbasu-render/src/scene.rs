mod effects;
mod images;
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

struct Pipelines {
    single: RenderPipeline,
    multi: RenderPipeline,
    path: RenderPipeline,
}
fn pipelines(device: &Device, format: TextureFormat) -> Pipelines {
    let entry = |binding, ty, visibility| BindGroupLayoutEntry {
        binding,
        ty,
        visibility,
        count: None,
    };
    let scene = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: Some("Scene data"),
        entries: &std::array::from_fn::<_, 5, _>(|i| {
            entry(
                i as u32,
                BindingType::Buffer {
                    ty: if i == 0 {
                        BufferBindingType::Uniform
                    } else {
                        BufferBindingType::Storage { read_only: true }
                    },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                if i < 2 {
                    ShaderStages::VERTEX_FRAGMENT
                } else {
                    ShaderStages::FRAGMENT
                },
            )
        }),
    });
    let atlas = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: Some("Glyph page"),
        entries: &[
            entry(
                0,
                BindingType::Texture {
                    sample_type: TextureSampleType::Float { filterable: true },
                    view_dimension: TextureViewDimension::D2,
                    multisampled: false,
                },
                ShaderStages::FRAGMENT,
            ),
            entry(
                2,
                BindingType::Texture {
                    sample_type: TextureSampleType::Float { filterable: true },
                    view_dimension: TextureViewDimension::D2,
                    multisampled: false,
                },
                ShaderStages::FRAGMENT,
            ),
            entry(
                1,
                BindingType::Sampler(SamplerBindingType::Filtering),
                ShaderStages::FRAGMENT,
            ),
        ],
    });
    let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
        label: Some("Kyanbasu scene"),
        bind_group_layouts: &[Some(&scene), Some(&atlas)],
        immediate_size: 0,
    });
    let vertices = [Some(VertexBufferLayout {
        array_stride: 8,
        step_mode: VertexStepMode::Vertex,
        attributes: &[VertexAttribute {
            format: VertexFormat::Float32x2,
            offset: 0,
            shader_location: 0,
        }],
    })];
    let shader = device.create_shader_module(nsh_gpu::wgpu::include_wgsl!("scene.wgsl"));
    let make = |count, path: bool| {
        device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Kyanbasu scene"),
            layout: Some(&layout),
            vertex: VertexState {
                module: &shader,
                entry_point: Some(if path { "pathVs" } else { "vs" }),
                buffers: if path { &vertices } else { &[] },
                compilation_options: Default::default(),
            },
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some(if path { "pathFs" } else { "fs" }),
                compilation_options: Default::default(),
                targets: &[Some(ColorTargetState {
                    format,
                    blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: MultisampleState {
                count,
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        })
    };
    Pipelines {
        single: make(1, false),
        multi: make(4, false),
        path: make(4, true),
    }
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
    resolve_target: Option<&TextureView>,
    load: LoadOp<Color>,
) -> RenderPass<'a> {
    encoder.begin_render_pass(&RenderPassDescriptor {
        label: Some("Kyanbasu"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target,
            ops: Operations {
                load,
                store: if resolve_target.is_some() {
                    StoreOp::Discard
                } else {
                    StoreOp::Store
                },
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
    pipelines: Pipelines,
    msaa: Option<((u32, u32), TextureView)>,
    meshes: crate::paths::Meshes,
    has_paths: bool,
    camera: Buffer,
    instances: Buffer,
    brushes: Buffer,
    stops: Buffer,
    clips: Buffer,
    bindings: Option<BindGroup>,
    pub(super) batches: Vec<Batch>,
    pub(super) ops: Vec<stream::Op>,
    effects: effects::Effects,
    images: images::Images,
    rev: Option<u64>,
    list: Weak<Vec<DisplayItem>>,
    overlay: Vec<Instance>,
    labels: Option<stream::Labels>,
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
            labels: None,
            settling_wheel: false,
            text_view: None,
            format,
            pipelines: pipelines(device, format),
            msaa: None,
            meshes: Default::default(),
            has_paths: false,
            camera: buffer(device, 32, BufferUsages::UNIFORM),
            instances: storage::<Instance>(device, 1),
            brushes: storage::<Brush>(device, 1),
            stops: storage::<Stop>(device, 1),
            clips: storage::<ClipGpu>(device, 1),
            bindings: None,
            batches: vec![],
            ops: vec![],
            effects: Default::default(),
            images: Default::default(),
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
            self.pipelines = pipelines(device, format);
            self.msaa = None;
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
        // Marked runs replace committed glyphs in paint order only for interactive draws.
        let projection = snapshot
            .overlay
            .text_edit
            .as_ref()
            .filter(|_| opts.overlays)
            .and_then(|g| g.preedit.as_deref())
            .zip(snapshot.state.text_edit.as_ref())
            .map(|(layout, edit)| (edit.node.as_str(), layout));
        let changed = projection.is_some()
            || self.text_view.is_some_and(|old| old != text_view)
            || self.rev != Some(snapshot.rev)
            || self.list.as_ptr() != Arc::as_ptr(&snapshot.display_list);
        let mut ui_stream = Stream::default();
        if opts.overlays {
            let numbers = (snapshot.state.view_options.show_rulers
                || !snapshot.overlay.snap.spacing.is_empty())
            .then(|| {
                self.labels
                    .get_or_insert_with(|| stream::Labels::new(device))
                    .numbers(device, queue, scale)
            });
            ui_stream = stream::ui(snapshot, size_px, scale, numbers.as_deref());
        }
        let overlay = ui_stream.instances;
        // Entering point edit or moving the pen can grow the overlay at the same revision.
        // Re-upload scene instances if the shared storage buffer has to be replaced.
        let end = self.batches.last().map_or(0, |b| b.range.end as usize);
        let changed = changed
            || self.instances.size() < ((end + overlay.len()) * size_of::<Instance>()) as u64;
        if changed {
            let mut frame = self.atlas.frame(device, queue, density, reuse);
            let mut stream =
                Stream::build(device, &mut self.meshes, snapshot, projection, &mut frame);
            self.images.prepare(
                device,
                queue,
                encoder,
                &self.pipelines.single.get_bind_group_layout(1),
                &self.atlas.fallback,
                snapshot,
                &mut stream,
            );
            self.text_view = stream.has_text.then_some(text_view);
            self.atlas.trim();
            self.ops = stream.ops;
            self.batches = stream.batches;
            self.has_paths = self.batches.iter().any(|b| b.mesh.is_some());
            // Reserve space after the scene for outlines, handles and a marquee.
            let capacity = stream.instances.len() + overlay.len().max(12);
            if self.instances.size() < (capacity * size_of::<Instance>()) as u64 {
                self.instances = storage::<Instance>(device, capacity);
                self.bindings = None;
            }
            upload(device, queue, &mut self.instances, &stream.instances);
            let brushes_grew = upload(device, queue, &mut self.brushes, &stream.brushes);
            let stops_grew = upload(device, queue, &mut self.stops, &stream.stops);
            let mut clip_data: Vec<_> = snapshot.clips.iter().map(clip_gpu).collect();
            // Even frames without children (or with clip_content off) own
            // a rounded grid clip. Keep IDs stable across view toggles.
            clip_data.extend(stream::grid_frames(snapshot).map(|item| {
                clip_gpu(&Clip {
                    inv: item.transform.inverse().unwrap_or_default(),
                    size: item.size,
                    radii: item
                        .node
                        .corner_radius
                        .map(|r| r.min(item.size.0.min(item.size.1) as f32 * 0.5)),
                    parent: item.clip,
                })
            }));
            let clips_grew = upload(device, queue, &mut self.clips, &clip_data);
            if brushes_grew || stops_grew || clips_grew {
                self.bindings = None;
            }
            self.rev = projection.is_none().then_some(snapshot.rev);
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
        if changed || format_changed {
            self.atlas.bind(
                device,
                &self.pipelines.single,
                format_changed,
                &self.batches,
            );
        }
        if let Some(labels) = &mut self.labels {
            labels.atlas.bind(
                device,
                &self.pipelines.single,
                format_changed,
                &ui_stream.batches,
            );
        }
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
                layout: &self.pipelines.single.get_bind_group_layout(0),
                entries: &entries,
            })
        });
        self.effects.tick();
        let clear = clear_color(opts.background.unwrap_or(snapshot.background));
        let presented = !self.ops.is_empty()
            && self.effects.render(
                device,
                encoder,
                target,
                format,
                size_px,
                scale,
                c,
                clear,
                &self.ops,
                &self.batches,
                &self.pipelines,
                &self.atlas,
                [&self.instances, &self.brushes, &self.stops, &self.clips],
            );
        if !presented {
            let (view, resolve, shapes) = if self.has_paths {
                if self.msaa.as_ref().is_none_or(|(size, _)| *size != size_px) {
                    let texture = device.create_texture(&TextureDescriptor {
                        label: Some("Kyanbasu 4x MSAA"),
                        size: Extent3d {
                            width: size_px.0,
                            height: size_px.1,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 4,
                        dimension: TextureDimension::D2,
                        format,
                        usage: TextureUsages::RENDER_ATTACHMENT,
                        view_formats: &[],
                    });
                    self.msaa = Some((size_px, texture.create_view(&Default::default())));
                }
                (
                    &self.msaa.as_ref().unwrap().1,
                    Some(target),
                    &self.pipelines.multi,
                )
            } else {
                (target, None, &self.pipelines.single)
            };
            let mut scene = pass(encoder, view, resolve, LoadOp::Clear(clear));
            let mut draw = |batches: &[Batch]| {
                draw_batches(
                    &mut scene,
                    shapes,
                    &self.pipelines,
                    bindings,
                    &self.atlas,
                    batches,
                    c,
                    scale,
                    size_px,
                    true,
                )
            };
            if self.ops.is_empty() {
                draw(&self.batches);
            } else {
                // Allocation failure: omit effects and their private mask geometry.
                for op in &self.ops {
                    if let stream::Op::Draw(range) = op {
                        draw(&self.batches[range.clone()]);
                    }
                }
            }
        }
        if !self.overlay.is_empty() {
            let mut ui = pass(encoder, target, None, LoadOp::Load);
            ui.set_pipeline(&self.pipelines.single);
            ui.set_bind_group(0, &*bindings, &[]);
            let atlas = self
                .labels
                .as_ref()
                .map_or(&self.atlas, |labels| &labels.atlas);
            for batch in ui_stream.batches {
                ui.set_bind_group(1, atlas.binding(batch.pages()), &[]);
                ui.draw(0..6, end + batch.range.start..end + batch.range.end);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_batches(
    scene: &mut RenderPass<'_>,
    shapes: &RenderPipeline,
    pipelines: &Pipelines,
    bindings: &BindGroup,
    atlas: &Atlas,
    batches: &[Batch],
    c: Camera,
    scale: f32,
    size_px: (u32, u32),
    coarse_clip: bool,
) {
    scene.set_pipeline(shapes);
    let mut path = false;
    scene.set_bind_group(0, &*bindings, &[]);
    let mut page = None;
    for batch in batches {
        let (x, y, w, h) = scissor(
            if coarse_clip { batch.clip } else { None },
            c,
            scale,
            size_px,
        );
        if w == 0 || h == 0 {
            continue;
        }
        // The pipeline requires a binding even for an initial shape-only draw.
        let required = batch.pages();
        if let Some(image) = &batch.image {
            scene.set_bind_group(1, image, &[]);
            page = None;
        } else if page != Some(required) {
            scene.set_bind_group(1, atlas.binding(required), &[]);
            page = Some(required);
        }
        scene.set_scissor_rect(x, y, w, h);
        if path != batch.mesh.is_some() {
            path = batch.mesh.is_some();
            scene.set_pipeline(if path { &pipelines.path } else { shapes });
        }
        if let Some(mesh) = &batch.mesh {
            scene.set_vertex_buffer(0, mesh.vertices.slice(..));
            scene.set_index_buffer(mesh.indices.slice(..), IndexFormat::Uint32);
            scene.draw_indexed(0..mesh.count, 0, batch.range.clone());
        } else {
            scene.draw(0..6, batch.range.clone());
        }
    }
}
