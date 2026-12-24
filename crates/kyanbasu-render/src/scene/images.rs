use super::*;
use kyanbasu_core::ImageData;
use std::collections::HashMap;

const BUDGET: u64 = 256 << 20;

struct Entry {
    view: TextureView,
    bytes: u64,
    used: u64,
}

#[derive(Default)]
pub(super) struct Images {
    entries: HashMap<String, Entry>,
    clock: u64,
    bytes: u64,
    blit: Option<RenderPipeline>,
}

fn binding(
    device: &Device,
    layout: &BindGroupLayout,
    view: &TextureView,
    sampler: &Sampler,
    fallback: Option<&TextureView>,
) -> BindGroup {
    let entries = [
        BindGroupEntry {
            binding: 0,
            resource: BindingResource::TextureView(view),
        },
        BindGroupEntry {
            binding: 1,
            resource: BindingResource::Sampler(sampler),
        },
        BindGroupEntry {
            binding: 2,
            resource: BindingResource::TextureView(fallback.unwrap_or(view)),
        },
    ];
    device.create_bind_group(&BindGroupDescriptor {
        label: Some("Image paint"),
        layout,
        entries: if fallback.is_some() {
            &entries
        } else {
            &entries[..2]
        },
    })
}

impl Images {
    pub(super) fn prepare(
        &mut self,
        device: &Device,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        layout: &BindGroupLayout,
        fallback: &TextureView,
        snapshot: &RenderSnapshot,
        stream: &mut Stream,
    ) {
        if stream.images.is_empty() {
            return;
        }
        let sampler = |mode| {
            device.create_sampler(&SamplerDescriptor {
                address_mode_u: mode,
                address_mode_v: mode,
                min_filter: FilterMode::Linear,
                mag_filter: FilterMode::Linear,
                mipmap_filter: MipmapFilterMode::Linear,
                ..Default::default()
            })
        };
        let clamp = sampler(AddressMode::ClampToEdge);
        let repeat = sampler(AddressMode::Repeat);
        let blit = self.blit.get_or_insert_with(|| pipeline(device));
        for stream::ImageDraw {
            batch,
            brush,
            hash,
            tile,
        } in stream.images.drain(..)
        {
            let data = &snapshot.images[&hash];
            stream.brushes[brush].image[2..]
                .copy_from_slice(&[data.width as f32, data.height as f32]);
            let entry = self.entries.entry(hash).or_insert_with(|| {
                let entry = upload_image(device, queue, encoder, blit, &clamp, data);
                self.bytes += entry.bytes;
                entry
            });
            self.clock += 1;
            entry.used = self.clock;
            stream.batches[batch].image = Some(binding(
                device,
                layout,
                &entry.view,
                if tile { &repeat } else { &clamp },
                Some(fallback),
            ));
        }
        // Active draw bindings and submitted commands retain their own handles.
        if self.bytes > BUDGET {
            let mut ages: Vec<_> = self
                .entries
                .iter()
                .map(|(k, v)| (v.used, k.clone()))
                .collect();
            ages.sort_unstable();
            for (_, key) in ages {
                self.bytes -= self.entries.remove(&key).unwrap().bytes;
                if self.bytes <= BUDGET {
                    break;
                }
            }
        }
    }
}

// Box filter premultiplied pixels before the first GPU allocation.
fn reduce(src: &[u8], width: u32, height: u32) -> Vec<u8> {
    let mut dst = Vec::with_capacity((width.div_ceil(2) * height.div_ceil(2) * 4) as usize);
    for y in (0..height).step_by(2) {
        for x in (0..width).step_by(2) {
            let mut sum = [0u16; 4];
            let mut n = 0;
            for j in y..(y + 2).min(height) {
                for i in x..(x + 2).min(width) {
                    let start = ((j * width + i) * 4) as usize;
                    for c in 0..4 {
                        sum[c] += src[start + c] as u16;
                    }
                    n += 1;
                }
            }
            dst.extend(sum.map(|v| ((v + n / 2) / n) as u8));
        }
    }
    dst
}

fn upload_image(
    device: &Device,
    queue: &Queue,
    encoder: &mut CommandEncoder,
    blit: &RenderPipeline,
    sampler: &Sampler,
    data: &ImageData,
) -> Entry {
    let limit = device.limits().max_texture_dimension_2d.min(4096);
    let (mut width, mut height) = (data.width, data.height);
    let mut pixels = std::borrow::Cow::Borrowed(data.rgba.as_slice());
    while width.max(height) > limit {
        pixels = std::borrow::Cow::Owned(reduce(&pixels, width, height));
        width = width.div_ceil(2);
        height = height.div_ceil(2);
    }
    let size = Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let levels = width.max(height).ilog2() + 1;
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("Image mip chain"),
        size,
        mip_level_count: levels,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::TEXTURE_BINDING
            | TextureUsages::COPY_DST
            | TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    queue.write_texture(
        texture.as_image_copy(),
        &pixels,
        TexelCopyBufferLayout {
            bytes_per_row: Some(width * 4),
            ..Default::default()
        },
        size,
    );
    let level = |base_mip_level| {
        texture.create_view(&TextureViewDescriptor {
            base_mip_level,
            mip_level_count: Some(1),
            ..Default::default()
        })
    };
    let mut src = level(0);
    let mut bytes = pixels.len() as u64;
    for i in 1..levels {
        let dst = level(i);
        let group = binding(device, &blit.get_bind_group_layout(0), &src, sampler, None);
        let mut p = pass(encoder, &dst, None, LoadOp::Clear(Color::TRANSPARENT));
        p.set_pipeline(blit);
        p.set_bind_group(0, &group, &[]);
        p.draw(0..3, 0..1);
        bytes += ((width >> i).max(1) * (height >> i).max(1) * 4) as u64;
        src = dst;
    }
    Entry {
        view: texture.create_view(&Default::default()),
        bytes,
        used: 0,
    }
}

fn pipeline(device: &Device) -> RenderPipeline {
    let format = TextureFormat::Rgba8Unorm;
    let blend = None;
    let shader = device.create_shader_module(nsh_gpu::wgpu::include_wgsl!("mip.wgsl"));

    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some("Image mip blit"),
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
}
