//! All surfaces share the root pixel coordinate system. A layer's origin and
//! power-of-two step define its local camera and the inverse composite mapping.
use super::*;
use kyanbasu_core::BlendMode;
use nsh_gpu::wgpu;
use stream::Op;
use wgpu::util::{BufferInitDescriptor, DeviceExt};

#[derive(Default)]
pub(super) struct Effects {
    pool: Vec<(Arc<Texture>, u8)>,
    filters: Option<Filters>,
}
struct Filters {
    format: TextureFormat,
    over: RenderPipeline,
    replace: RenderPipeline,
    sampler: Sampler,
}
impl Filters {
    fn new(device: &Device, format: TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("effects.wgsl"));
        let make = |blend| {
            device.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some("Layer filter"),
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
                        blend,
                        write_mask: ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            format,
            over: make(Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING)),
            replace: make(None),
            sampler: device.create_sampler(&SamplerDescriptor {
                min_filter: FilterMode::Linear,
                mag_filter: FilterMode::Linear,
                ..Default::default()
            }),
        }
    }
}
#[derive(Clone, Copy)]
struct Area {
    origin: [f32; 2],
    step: f32,
    size: (u32, u32),
}
#[derive(Clone)]
struct Surface {
    area: Area,
    tex: Arc<Texture>,
}
impl Surface {
    fn view(&self) -> TextureView {
        self.tex.create_view(&Default::default())
    }
}
struct Frame<'a> {
    device: &'a Device,
    encoder: &'a mut CommandEncoder,
    filters: &'a Filters,
    pool: &'a mut Vec<(Arc<Texture>, u8)>,
    batches: &'a [Batch],
    pipelines: &'a Pipelines,
    atlas: &'a Atlas,
    buffers: [&'a Buffer; 4],
    translation: [f32; 2],
    density: f32,
    scale: f32,
}
#[derive(Default)]
struct Filter<'a> {
    sigma: f32,
    spread: f32,
    vertical: bool,
    clamp: bool,
    shadow: Option<&'a kyanbasu_core::DropShadow>,
    inner: Option<&'a Surface>,
    blend: Option<(BlendMode, &'a Surface)>,
    exclude: Option<&'a Surface>,
    backdrop: Option<(&'a Surface, &'a Surface)>,
    opacity: Option<f32>,
    clip: u32,
    stop: u32,
}
type Result<T> = std::result::Result<T, ()>;
impl Effects {
    pub(super) fn tick(&mut self) {
        self.pool.retain_mut(|(_, age)| {
            *age += 1;
            *age <= 2
        });
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render(
        &mut self,
        device: &Device,
        encoder: &mut CommandEncoder,
        target: &TextureView,
        format: TextureFormat,
        size: (u32, u32),
        scale: f32,
        c: Camera,
        clear: Color,
        ops: &[Op],
        batches: &[Batch],
        pipelines: &Pipelines,
        atlas: &Atlas,
        buffers: [&Buffer; 4],
    ) -> bool {
        if self.filters.as_ref().is_none_or(|f| f.format != format) {
            self.filters = Some(Filters::new(device, format));
        }
        let mut frame = Frame {
            device,
            encoder,
            filters: self.filters.as_ref().unwrap(),
            pool: &mut self.pool,
            batches,
            pipelines,
            atlas,
            buffers,
            translation: [c.x as f32 * scale, c.y as f32 * scale],
            density: c.zoom as f32 * scale,
            scale,
        };
        let root = Area {
            origin: [0.; 2],
            step: 1.,
            size,
        };
        let Ok(scene) = frame.surface(root, 1) else {
            return false;
        };
        drop(pass(
            frame.encoder,
            &scene.view(),
            None,
            LoadOp::Clear(clear),
        ));
        if frame.run(&scene, ops).is_err() {
            return false;
        }
        frame.blit(
            &scene,
            target,
            root,
            LoadOp::Clear(Color::TRANSPARENT),
            Filter::default(),
        );
        true
    }
}
impl Frame<'_> {
    fn surface(&mut self, area: Area, samples: u32) -> Result<Surface> {
        let (width, height) = area.size;
        let format = self.filters.format;
        if let Some((tex, age)) = self.pool.iter_mut().find(|(t, _)| {
            Arc::strong_count(t) == 1
                && t.width() == width
                && t.height() == height
                && t.format() == format
                && t.sample_count() == samples
        }) {
            *age = 0;
            return Ok(Surface {
                area,
                tex: tex.clone(),
            });
        }
        let bytes = |t: &Texture| {
            u64::from(t.width()) * u64::from(t.height()) * u64::from(t.sample_count()) * 4
        };
        let mut total = self.pool.iter().map(|(t, _)| bytes(t)).sum::<u64>()
            + u64::from(width) * u64::from(height) * u64::from(samples) * 4;
        const LIMIT: u64 = 384 * 1024 * 1024;
        self.pool.retain(|(t, _)| {
            if total > LIMIT && Arc::strong_count(t) == 1 {
                total -= bytes(t);
                false
            } else {
                true
            }
        });
        if total > LIMIT {
            eprintln!("Kyanbasu: layer pool exhausted, skipping effects");
            return Err(());
        }
        let scope = self.device.push_error_scope(ErrorFilter::OutOfMemory);
        let tex = Arc::new(self.device.create_texture(&TextureDescriptor {
            label: Some("Kyanbasu layer"),
            size: Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT
                | if samples == 1 {
                    TextureUsages::TEXTURE_BINDING
                        | TextureUsages::COPY_SRC
                        | TextureUsages::COPY_DST
                } else {
                    TextureUsages::empty()
                },
            view_formats: &[],
        }));
        if let Some(e) = pollster::block_on(scope.pop()) {
            eprintln!("Skipping layer: {e}");
            return Err(());
        }
        self.pool.push((tex.clone(), 0));
        Ok(Surface { area, tex })
    }
    // Crop before choosing the downsample factor. Visual bounds already
    // include effect extents, but source samples outside the parent can
    // contribute through a blur or a translated shadow.
    fn area(
        &self,
        r: Rect,
        parent: Area,
        pad: f32,
        support: f32,
        offset: [f32; 2],
    ) -> Option<Area> {
        let axis = |i: usize, pos: f64, len: f64, size: u32| {
            let start = pos as f32 * self.density + self.translation[i];
            let visible = parent.origin[i] - offset[i] * self.density;
            let lo = (start - pad).max(visible - support).floor();
            let hi = (start + len as f32 * self.density + pad)
                .min(visible + size as f32 * parent.step + support)
                .ceil();
            (lo, hi - lo)
        };
        let (x, w) = axis(0, r.x, r.width, parent.size.0);
        let (y, h) = axis(1, r.y, r.height, parent.size.1);
        if w <= 0. || h <= 0. {
            return None;
        }
        let mut step = 1.;
        while w.max(h) / step > 2048. {
            step *= 2.;
        }
        let bucket = |v: f32| ((v / step).ceil() as u32).max(1).next_multiple_of(16);
        Some(Area {
            origin: [x, y],
            step,
            size: (bucket(w), bucket(h)),
        })
    }
    fn uniform(&self, data: &[f32]) -> Buffer {
        self.device.create_buffer_init(&BufferInitDescriptor {
            label: Some("Layer parameters"),
            contents: bytemuck::cast_slice(data),
            usage: BufferUsages::UNIFORM,
        })
    }
    fn blit(
        &mut self,
        src: &Surface,
        target: &TextureView,
        dst: Area,
        load: LoadOp<Color>,
        f: Filter,
    ) {
        let pipeline = if matches!(load, LoadOp::Load) && f.backdrop.is_none() && f.blend.is_none()
        {
            &self.filters.over
        } else {
            &self.filters.replace
        };
        let mut origin = src.area.origin;
        let mut tint = [1.; 4];
        if let Some(s) = f.shadow {
            origin[0] += s.x * self.density;
            origin[1] += s.y * self.density;
            tint = u32::from_str_radix(&s.color[1..], 16)
                .unwrap()
                .to_be_bytes()
                .map(|v| v as f32 / 255.);
            for i in 0..3 {
                tint[i] *= tint[3];
            }
        }
        let (mask, original) = f.backdrop.unwrap_or((
            f.inner
                .or(f.exclude)
                .or(f.blend.map(|(_, b)| b))
                .unwrap_or(src),
            src,
        ));
        let tile = [
            (mask.area.origin[0] - dst.origin[0]) / dst.step,
            (mask.area.origin[1] - dst.origin[1]) / dst.step,
        ];
        let params = self.uniform(&[
            (dst.origin[0] - origin[0]) / src.area.step,
            (dst.origin[1] - origin[1]) / src.area.step,
            dst.step / src.area.step,
            f.clamp as u8 as f32,
            (dst.origin[0] - self.translation[0]) / self.density,
            (dst.origin[1] - self.translation[1]) / self.density,
            dst.step / self.density,
            dst.step / mask.area.step,
            tint[0],
            tint[1],
            tint[2],
            tint[3],
            f.sigma,
            f.spread,
            f.vertical as u8 as f32,
            f.clip as f32,
            if f.inner.is_some() {
                2.
            } else {
                f.shadow.is_some() as u8 as f32
            },
            f.backdrop.is_some() as u8 as f32,
            f.opacity.unwrap_or(1.),
            f.stop as f32,
            tile[0],
            tile[1],
            f.exclude.is_some() as u8 as f32,
            f.blend.map_or(0., |(mode, _)| {
                (mode as u32 - BlendMode::Normal as u32) as f32
            }),
        ]);
        let views = [src.view(), mask.view(), original.view()];
        let resources = [
            BindingResource::TextureView(&views[0]),
            BindingResource::TextureView(&views[1]),
            BindingResource::TextureView(&views[2]),
            BindingResource::Sampler(&self.filters.sampler),
            params.as_entire_binding(),
            self.buffers[3].as_entire_binding(),
        ];
        let group = self.device.create_bind_group(&BindGroupDescriptor {
            layout: &pipeline.get_bind_group_layout(0),
            label: None,
            entries: &std::array::from_fn::<_, 6, _>(|i| BindGroupEntry {
                binding: i as u32,
                resource: resources[i].clone(),
            }),
        });
        let mut p = pass(self.encoder, target, None, load);
        p.set_pipeline(pipeline);
        p.set_bind_group(0, &group, &[]);
        if f.backdrop.is_some() || f.blend.is_some() {
            let span = |start: f32, length: u32, limit: u32| {
                let start = start.round();
                let lo = (start as u32).min(limit);
                let hi = ((start + length as f32) as u32).min(limit);
                (lo, hi.saturating_sub(lo))
            };
            let (x, w) = span(tile[0], mask.area.size.0, dst.size.0);
            let (y, h) = span(tile[1], mask.area.size.1, dst.size.1);
            if w == 0 || h == 0 {
                return;
            }
            p.set_scissor_rect(x, y, w, h);
        }
        p.draw(0..3, 0..1);
    }
    fn filter(&mut self, src: &Surface, area: Area, f: Filter) -> Result<Surface> {
        let dst = self.surface(area, 1)?;
        self.blit(src, &dst.view(), area, LoadOp::Clear(Color::TRANSPARENT), f);
        Ok(dst)
    }
    fn blur(&mut self, mut src: Surface, radius: f32, spread: f32, clamp: bool) -> Result<Surface> {
        let sigma = radius * 0.5 * self.density;
        while sigma / src.area.step > 16. || spread.abs() * self.density / src.area.step > 64. {
            let mut a = src.area;
            a.step *= 2.;
            a.size = (a.size.0.div_ceil(2), a.size.1.div_ceil(2));
            src = self.filter(
                &src,
                a,
                Filter {
                    clamp,
                    ..Default::default()
                },
            )?;
        }
        for (sigma, spread) in [
            (0., spread * self.density / src.area.step),
            (sigma / src.area.step, 0.),
        ] {
            if sigma == 0. && spread == 0. {
                continue;
            }
            for vertical in [false, true] {
                src = self.filter(
                    &src,
                    src.area,
                    Filter {
                        sigma,
                        spread,
                        vertical,
                        clamp,
                        ..Default::default()
                    },
                )?;
            }
        }
        Ok(src)
    }
    fn draw(
        &mut self,
        dst: &Surface,
        range: std::ops::Range<usize>,
        mask: bool,
        stop: u32,
        clear: bool,
    ) -> Result<()> {
        let batches = &self.batches[range];
        let area = dst.area;
        let (w, h) = area.size;
        let scale = self.scale / area.step;
        let x = (self.translation[0] - area.origin[0]) / area.step;
        let y = (self.translation[1] - area.origin[1]) / area.step;
        let camera = self.uniform(&[
            w as f32,
            h as f32,
            x,
            y,
            self.density / area.step,
            scale,
            mask as u8 as f32,
            stop as f32,
        ]);
        let group = self.device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &self.pipelines.single.get_bind_group_layout(0),
            entries: &std::array::from_fn::<_, 5, _>(|i| BindGroupEntry {
                binding: i as u32,
                resource: if i == 0 { &camera } else { self.buffers[i - 1] }.as_entire_binding(),
            }),
        });
        let multi = batches.iter().any(|b| b.mesh.is_some());
        let msaa = multi.then(|| self.surface(area, 4)).transpose()?;
        let temp = (multi && !clear)
            .then(|| self.surface(area, 1))
            .transpose()?;
        let output = temp.as_ref().unwrap_or(dst).view();
        let view = msaa.as_ref().map(Surface::view);
        let mut p = pass(
            self.encoder,
            view.as_ref().unwrap_or(&output),
            multi.then_some(&output),
            if clear || multi {
                LoadOp::Clear(Color::TRANSPARENT)
            } else {
                LoadOp::Load
            },
        );
        let c = Camera::new(
            (x / scale) as f64,
            (y / scale) as f64,
            (self.density / self.scale) as f64,
        );
        draw_batches(
            &mut p,
            if multi {
                &self.pipelines.multi
            } else {
                &self.pipelines.single
            },
            self.pipelines,
            &group,
            self.atlas,
            batches,
            c,
            scale,
            area.size,
            stop == 0,
        );
        drop(p);
        if let Some(src) = temp {
            self.blit(&src, &dst.view(), area, LoadOp::Load, Filter::default());
        }
        Ok(())
    }
    fn run(&mut self, root: &Surface, ops: &[Op]) -> Result<()> {
        let mut dst = root.clone();
        let mut stop = 0;
        let mut stack = Vec::new();
        let mut orig_mask = None;
        let mut skipped = 0;
        for op in ops {
            if skipped > 0 {
                match op {
                    Op::Push { .. } => skipped += 1,
                    Op::Pop { .. } => skipped -= 1,
                    _ => {}
                }
                continue;
            }
            match op {
                Op::Draw(range) => self.draw(&dst, range.clone(), false, stop, false)?,
                Op::Push {
                    blend_mode,
                    bounds,
                    opacity,
                    radius,
                    clip,
                } => {
                    let support = (1.5 * radius * self.density).ceil();
                    let Some(area) = self.area(*bounds, dst.area, 0., support, [0.; 2]) else {
                        skipped = 1;
                        continue;
                    };
                    let layer = self.surface(area, 1)?;
                    drop(pass(
                        self.encoder,
                        &layer.view(),
                        None,
                        LoadOp::Clear(Color::TRANSPARENT),
                    ));
                    stack.push((dst, stop, *radius, *opacity, *blend_mode));
                    dst = layer;
                    stop = *clip;
                }
                Op::Pop { exclude } => {
                    let (parent, outer, radius, opacity, mode) = stack.pop().unwrap();
                    let coverage = if let Some(mask) = exclude {
                        let coverage = self.surface(dst.area, 1)?;
                        self.draw(&coverage, mask.clone(), true, stop, true)?;
                        Some(coverage)
                    } else {
                        None
                    };
                    let blurred = self.blur(dst, radius, 0., false)?;
                    let filter = || Filter {
                        exclude: coverage.as_ref(),
                        opacity: Some(opacity),
                        clip: stop,
                        stop: outer,
                        ..Default::default()
                    };
                    if matches!(mode, BlendMode::Normal | BlendMode::PassThrough) {
                        self.blit(
                            &blurred,
                            &parent.view(),
                            parent.area,
                            LoadOp::Load,
                            filter(),
                        );
                    } else {
                        // Copy only the intersection, at parent resolution even for a downsampled layer.
                        let a = parent.area;
                        let span = |i: usize, len: u32, limit: u32| {
                            let lo = (blurred.area.origin[i] - a.origin[i]) / a.step;
                            let hi = lo + len as f32 * blurred.area.step / a.step;
                            lo.floor() as u32..(hi.ceil() as u32).min(limit)
                        };
                        let xs = span(0, blurred.area.size.0, a.size.0);
                        let ys = span(1, blurred.area.size.1, a.size.1);
                        for y in ys.clone().step_by(2048) {
                            for x in xs.clone().step_by(2048) {
                                let tile = self.surface(
                                    Area {
                                        origin: [
                                            a.origin[0] + x as f32 * a.step,
                                            a.origin[1] + y as f32 * a.step,
                                        ],
                                        step: a.step,
                                        size: ((xs.end - x).min(2048), (ys.end - y).min(2048)),
                                    },
                                    1,
                                )?;
                                let mut from = parent.tex.as_image_copy();
                                from.origin = Origin3d { x, y, z: 0 };
                                self.encoder.copy_texture_to_texture(
                                    from,
                                    tile.tex.as_image_copy(),
                                    tile.tex.size(),
                                );
                                self.blit(
                                    &blurred,
                                    &parent.view(),
                                    a,
                                    LoadOp::Load,
                                    Filter {
                                        blend: Some((mode, &tile)),
                                        ..filter()
                                    },
                                );
                            }
                        }
                    }
                    dst = parent;
                    stop = outer;
                }
                Op::Mask {
                    bounds,
                    support,
                    offset,
                    mask,
                    clip,
                } => {
                    orig_mask = None;
                    let pad = (support * self.density).ceil() + 1.;
                    if let Some(area) =
                        self.area(*bounds, dst.area, pad, pad + offset * self.density, [0.; 2])
                    {
                        let source = self.surface(area, 1)?;
                        self.draw(&source, mask.clone(), false, *clip, true)?;
                        orig_mask = Some(source);
                    }
                }
                Op::EndMask => orig_mask = None,
                Op::Shadow { shadow, clip } | Op::InnerShadow { shadow, clip } => {
                    let Some(source) = orig_mask.as_ref() else {
                        continue;
                    };
                    let inner = matches!(op, Op::InnerShadow { .. });
                    let spread = if inner { -shadow.spread } else { shadow.spread };
                    let blurred = self.blur(source.clone(), shadow.blur, spread, false)?;
                    self.blit(
                        &blurred,
                        &dst.view(),
                        dst.area,
                        LoadOp::Load,
                        Filter {
                            shadow: Some(shadow),
                            inner: inner.then_some(source),
                            clip: *clip,
                            stop,
                            ..Default::default()
                        },
                    );
                }
                Op::Backdrop {
                    bounds,
                    radius,
                    mask,
                    opacity,
                } => {
                    let pad = (1.5 * radius * self.density).ceil();
                    let Some(mut a) = self.area(*bounds, dst.area, pad, 0., [0.; 2]) else {
                        continue;
                    };
                    let parent = dst.area;
                    let start = |i: usize| {
                        ((a.origin[i] - parent.origin[i]) / parent.step)
                            .floor()
                            .max(0.) as u32
                    };
                    let (x, y) = (start(0), start(1));
                    if x >= parent.size.0 || y >= parent.size.1 {
                        continue;
                    }
                    a.origin = [
                        parent.origin[0] + x as f32 * parent.step,
                        parent.origin[1] + y as f32 * parent.step,
                    ];
                    a.step = a.step.max(parent.step);
                    let ratio = (a.step / parent.step) as u32;
                    a.size = (
                        a.size.0.min((parent.size.0 - x).div_ceil(ratio)),
                        a.size.1.min((parent.size.1 - y).div_ceil(ratio)),
                    );
                    let original = if ratio == 1 {
                        let copy = self.surface(a, 1)?;
                        let mut from = dst.tex.as_image_copy();
                        from.origin = Origin3d { x, y, z: 0 };
                        self.encoder.copy_texture_to_texture(
                            from,
                            copy.tex.as_image_copy(),
                            copy.tex.size(),
                        );
                        copy
                    } else {
                        self.filter(
                            &dst,
                            a,
                            Filter {
                                clamp: true,
                                ..Default::default()
                            },
                        )?
                    };

                    let mut blurred = self.blur(original.clone(), *radius, 0., true)?;
                    if blurred.area.step != a.step {
                        blurred = self.filter(&blurred, a, Filter::default())?;
                    }
                    // Keep coverage at destination resolution even for downsampled glass.
                    let right = parent
                        .size
                        .0
                        .min(x.saturating_add(a.size.0.saturating_mul(ratio)));
                    let bottom = parent
                        .size
                        .1
                        .min(y.saturating_add(a.size.1.saturating_mul(ratio)));
                    for top in (y..bottom).step_by(2048) {
                        for left in (x..right).step_by(2048) {
                            let tile = Area {
                                origin: [
                                    parent.origin[0] + left as f32 * parent.step,
                                    parent.origin[1] + top as f32 * parent.step,
                                ],
                                step: parent.step,
                                size: ((right - left).min(2048), (bottom - top).min(2048)),
                            };
                            let coverage = self.surface(tile, 1)?;
                            self.draw(&coverage, mask.clone(), true, stop, true)?;
                            self.blit(
                                &blurred,
                                &dst.view(),
                                parent,
                                LoadOp::Load,
                                Filter {
                                    backdrop: Some((&coverage, &original)),
                                    opacity: Some(*opacity),
                                    ..Default::default()
                                },
                            );
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
