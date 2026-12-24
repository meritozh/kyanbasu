//! Glyph masks and premultiplied emoji in device pixels. A page can only lose glyphs that haven't
//! been referenced by this frame, even if the GPU hasn't seen the draws yet.
use etagere::{Allocation, AtlasAllocator, Size, size2};
use kyanbasu_core::{FontRegistry, TextRun};
use nsh_gpu::wgpu::*;
use std::{
    collections::BTreeMap,
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};
use swash::{
    FontRef,
    scale::{
        Render, ScaleContext, Source, StrikeWith,
        image::{Content, Image},
    },
    zeno::{Angle, Format, Placement, Transform, Vector},
};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    font: [u64; 2],
    coords: u64,
    bold: bool,
    skew: u32,
    glyph: u16,
    ppem: u16,
    bin: u8,
}

impl Key {
    fn new(run: &TextRun, density: f32) -> Self {
        let mut hash = DefaultHasher::new();
        run.normalized_coords.hash(&mut hash);
        Self {
            font: [run.font.blob_id, run.font.index.into()],
            coords: hash.finish(),
            bold: run.embolden,
            skew: run.skew.unwrap_or_default().to_bits(),
            glyph: 0,
            ppem: (run.font_size * density).round().clamp(1., 256.) as u16,
            bin: 0,
        }
    }

    fn phase(self) -> f32 {
        self.bin as f32 * 0.25
    }
}

const CACHE_BYTES: u64 = 8 << 20;

struct Page {
    texture: Texture,
    allocator: AtlasAllocator,
    color: bool,
}

impl Page {
    fn new(device: &Device, side: u32, color: bool) -> Self {
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("Glyph masks"),
            size: Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: if color {
                TextureFormat::Rgba8Unorm
            } else {
                TextureFormat::R8Unorm
            },
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        Self {
            texture,
            allocator: AtlasAllocator::new(size2(side as i32, side as i32)),
            color,
        }
    }
}

struct Entry {
    generation: u64,
    page: usize,
    allocation: Allocation,
    placement: Placement,
}

pub(super) struct Atlas {
    fonts: Arc<FontRegistry>,
    context: ScaleContext,
    pages: BTreeMap<usize, Page>,
    pub fallback: TextureView,
    bindings: BTreeMap<(usize, Option<usize>), BindGroup>,
    sampler: Sampler,
    entries: BTreeMap<Key, Entry>,
    generation: u64,
    #[cfg(test)]
    pub evictions: usize,
}

pub(super) struct GlyphFrame<'a> {
    atlas: &'a mut Atlas,
    device: &'a Device,
    queue: &'a Queue,
    density: f32,
    reuse: bool,
    victims: [Option<Vec<(u64, Key)>>; 2],
}

pub(super) struct Quad {
    pub page: usize,
    pub color: bool,
    pub rect: [f32; 4],
    pub texels: [f32; 4],
}

impl Atlas {
    pub fn new(device: &Device, fonts: Arc<FontRegistry>) -> Self {
        Self::with_side(device, fonts, 1024)
    }

    pub fn with_side(device: &Device, fonts: Arc<FontRegistry>, side: u32) -> Self {
        Self {
            fonts,
            context: ScaleContext::new(),
            pages: BTreeMap::from([(0, Page::new(device, side, false))]),
            fallback: Page::new(device, 1, true)
                .texture
                .create_view(&Default::default()),
            bindings: BTreeMap::new(),
            sampler: device.create_sampler(&SamplerDescriptor {
                min_filter: FilterMode::Linear,
                mag_filter: FilterMode::Linear,
                ..Default::default()
            }),
            entries: BTreeMap::new(),
            generation: 0,
            #[cfg(test)]
            evictions: 0,
        }
    }

    pub fn frame<'a>(
        &'a mut self,
        device: &'a Device,
        queue: &'a Queue,
        density: f32,
        reuse: bool,
    ) -> GlyphFrame<'a> {
        self.generation += 1;
        GlyphFrame {
            atlas: self,
            device,
            queue,
            density,
            reuse,
            victims: [None, None],
        }
    }

    /// Release surplus pages after a large scene leaves the view. Page zero
    /// is always bound, including for shapes and overlays.
    pub fn trim(&mut self) {
        // Bound cached pages across both formats. Live frame pages are pinned.
        let mut ages = BTreeMap::new();
        for e in self.entries.values() {
            let age = ages.entry(e.page).or_insert(0);
            *age = e.generation.max(*age);
        }
        let mut bytes = 0;
        let mut order: Vec<_> = self
            .pages
            .keys()
            .map(|&i| {
                (
                    if i == 0 {
                        u64::MAX
                    } else {
                        ages.get(&i).copied().unwrap_or(0)
                    },
                    i,
                )
            })
            .collect();
        order.sort_unstable();
        for (age, i) in order.into_iter().rev() {
            let page = &self.pages[&i];
            let cost = u64::from(page.texture.width()).pow(2) * if page.color { 4 } else { 1 };
            if age < self.generation && (page.color || bytes + cost > CACHE_BYTES) {
                self.pages.remove(&i);
            } else {
                bytes += cost;
            }
        }
        self.entries.retain(|_, e| self.pages.contains_key(&e.page));
    }

    pub fn bind(
        &mut self,
        device: &Device,
        pipeline: &RenderPipeline,
        format_changed: bool,
        batches: &[crate::stream::Batch],
    ) {
        if format_changed {
            self.bindings.clear();
        }
        // Shape-only overlays can use the scene atlas without a Labels atlas.
        let needed: std::collections::BTreeSet<_> = batches
            .iter()
            .map(|b| b.pages())
            .chain([(0, None)])
            .collect();
        self.bindings.retain(|pair, _| needed.contains(pair));
        for (mono, color) in needed {
            self.bindings.entry((mono, color)).or_insert_with(|| {
                let view = color.map(|i| self.pages[&i].texture.create_view(&Default::default()));
                device.create_bind_group(&BindGroupDescriptor {
                    label: Some("Glyph atlas"),
                    layout: &pipeline.get_bind_group_layout(1),
                    entries: &[
                        BindGroupEntry {
                            binding: 0,
                            resource: BindingResource::TextureView(
                                &self.pages[&mono].texture.create_view(&Default::default()),
                            ),
                        },
                        BindGroupEntry {
                            binding: 1,
                            resource: BindingResource::Sampler(&self.sampler),
                        },
                        BindGroupEntry {
                            binding: 2,
                            resource: BindingResource::TextureView(
                                view.as_ref().unwrap_or(&self.fallback),
                            ),
                        },
                    ],
                })
            });
        }
    }

    pub fn binding(&self, pages: (usize, Option<usize>)) -> &BindGroup {
        &self.bindings[&pages]
    }

    #[cfg(test)]
    pub fn buckets(&self) -> std::collections::BTreeSet<u16> {
        self.entries
            .iter()
            .filter(|(_, e)| e.generation == self.generation)
            .map(|(k, _)| k.ppem)
            .collect()
    }

    #[cfg(test)]
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }
}

impl GlyphFrame<'_> {
    fn allocate(&mut self, size: Size, color: bool) -> Option<(usize, Allocation)> {
        let atlas = &mut self.atlas;
        for (&i, page) in &mut atlas.pages {
            if page.color != color {
                continue;
            }
            if let Some(slot) = page.allocator.allocate(size) {
                return Some((i, slot));
            }
        }
        // Build the LRU only under pressure. A later hit can pin a candidate.
        let victims = self.victims[color as usize].get_or_insert_with(|| {
            let mut v: Vec<_> = atlas
                .entries
                .iter()
                .filter(|(_, e)| {
                    e.generation < atlas.generation && atlas.pages[&e.page].color == color
                })
                .map(|(&k, e)| (e.generation, k))
                .collect();
            v.sort_unstable_by_key(|(age, _)| std::cmp::Reverse(*age));
            v
        });
        while let Some((_, key)) = victims.pop() {
            let entry = &atlas.entries[&key];
            if entry.generation == atlas.generation {
                continue;
            }
            let page = entry.page;
            let allocator = &mut atlas.pages.get_mut(&page).unwrap().allocator;
            allocator.deallocate(entry.allocation.id);
            atlas.entries.remove(&key);
            #[cfg(test)]
            {
                atlas.evictions += 1;
            }
            if let Some(slot) = allocator.allocate(size) {
                return Some((page, slot));
            }
        }
        // All remaining allocations are live. Growing by a page preserves
        // earlier instances' UVs and avoids overwriting queued texture writes.
        let side = atlas.pages[&0]
            .texture
            .width()
            .max(size.width.max(size.height) as u32);
        let mut page = Page::new(self.device, side, color);
        let slot = page.allocator.allocate(size)?;
        let index = (0..).find(|i| !atlas.pages.contains_key(i)).unwrap();
        atlas.pages.insert(index, page);
        Some((index, slot))
    }

    fn insert(&mut self, key: Key, image: Image) -> Option<()> {
        let p = image.placement;
        if p.width == 0 || p.height == 0 {
            return None;
        }
        // Overwrite a transparent gutter as well, including after eviction.
        let width = p.width.checked_add(2)?;
        let height = p.height.checked_add(2)?;
        if width.max(height) > self.device.limits().max_texture_dimension_2d {
            return None;
        }
        let stride = match image.content {
            Content::Mask => 1,
            Content::Color => 4,
            Content::SubpixelMask => return None,
        };
        let (page, allocation) = self.allocate(size2(width as i32, height as i32), stride == 4)?;
        let mut bytes = vec![0; width as usize * height as usize * stride];
        for (src, dst) in image
            .data
            .chunks_exact(p.width as usize * stride)
            .zip(bytes.chunks_exact_mut(width as usize * stride).skip(1))
        {
            let row = &mut dst[stride..stride + src.len()];
            row.copy_from_slice(src);
            if stride == 4 {
                premultiply_color_row(image.source, row);
            }
        }
        let min = allocation.rectangle.min;
        self.queue.write_texture(
            TexelCopyTextureInfo {
                origin: Origin3d {
                    x: min.x as u32,
                    y: min.y as u32,
                    z: 0,
                },
                ..self.atlas.pages[&page].texture.as_image_copy()
            },
            &bytes,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * stride as u32),
                rows_per_image: None,
            },
            Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.atlas.entries.insert(
            key,
            Entry {
                generation: self.atlas.generation,
                page,
                allocation,
                placement: p,
            },
        );
        Some(())
    }

    fn nearest(&self, key: Key) -> Key {
        let start = Key {
            ppem: 1,
            bin: 0,
            ..key
        };
        let end = Key {
            ppem: 256,
            bin: 3,
            ..key
        };
        self.atlas
            .entries
            .range(start..=end)
            .map(|(&k, _)| k)
            .min_by_key(|k| (k.ppem.abs_diff(key.ppem), k.bin.abs_diff(key.bin)))
            .unwrap_or(key)
    }

    pub fn run(&mut self, run: &TextRun, origin: [f32; 2], mut emit: impl FnMut(Quad)) {
        let Some(bytes) = self.atlas.fonts.get(run.font) else {
            return;
        };
        let Some(font) = FontRef::from_index(bytes.as_ref().as_ref(), run.font.index as usize)
        else {
            return;
        };
        let base = Key::new(run, self.density);
        for glyph in run.glyphs.iter() {
            let x = origin[0] + glyph.x;
            let y = origin[1] + glyph.y;
            let bin = (x * self.density * 4.).round().rem_euclid(4.) as u8;
            let mut key = Key {
                glyph: glyph.id,
                bin,
                ..base
            };
            if self
                .atlas
                .entries
                .get(&Key { bin: 0, ..key })
                .is_some_and(|e| self.atlas.pages[&e.page].color)
            {
                key.bin = 0;
            } else if self.reuse {
                key = self.nearest(key);
            }
            if !self.atlas.entries.contains_key(&key) {
                let ppem = key.ppem as f32;
                let mut scaler = self
                    .atlas
                    .context
                    .builder_with_id(font, key.font)
                    .size(ppem)
                    .normalized_coords(&run.normalized_coords)
                    .build();
                let mut render = Render::new(&[
                    Source::ColorOutline(0),
                    Source::ColorBitmap(StrikeWith::BestFit),
                    Source::Outline,
                ]);
                render
                    .format(Format::Alpha)
                    .offset(Vector::new(key.phase(), 0.))
                    .embolden(if run.embolden { ppem / 32. } else { 0. })
                    .transform(
                        run.skew
                            .map(|angle| Transform::skew(Angle::from_degrees(angle), Angle::ZERO)),
                    );
                let Some(mut image) = render.render(&mut scaler, glyph.id) else {
                    continue;
                };
                if image.content == Content::Color && key.bin != 0 {
                    key.bin = 0;
                    let Some(unphased) = render
                        .offset(Vector::new(0., 0.))
                        .render(&mut scaler, glyph.id)
                    else {
                        continue;
                    };
                    image = unphased;
                }
                if self.insert(key, image).is_none() {
                    continue;
                }
            }
            let entry = self.atlas.entries.get_mut(&key).unwrap();
            entry.generation = self.atlas.generation;
            let p = entry.placement;
            let min = entry.allocation.rectangle.min;
            // Reverse the raster phase in the bearing. This also holds when
            // scaling a cached mask across buckets or past the 256 ppem cap.
            let unit = run.font_size / key.ppem as f32;
            emit(Quad {
                page: entry.page,
                color: self.atlas.pages[&entry.page].color,
                rect: [
                    x + (p.left as f32 - key.phase()) * unit,
                    y - p.top as f32 * unit,
                    p.width as f32 * unit,
                    p.height as f32 * unit,
                ],
                texels: [
                    min.x as f32 + 1.,
                    min.y as f32 + 1.,
                    p.width as f32,
                    p.height as f32,
                ],
            });
        }
    }
}

fn premultiply_color_row(source: Source, row: &mut [u8]) {
    // Swash already composites COLRv0 layers into premultiplied RGBA.
    if matches!(source, Source::ColorOutline(_)) {
        return;
    }
    for pixel in row.chunks_exact_mut(4) {
        let a = u16::from(pixel[3]);
        for c in &mut pixel[..3] {
            *c = ((u16::from(*c) * a + 127) / 255) as u8;
        }
    }
}

#[test]
fn color_atlas_premultiplies_only_bitmap_strikes() {
    let expected = [128, 64, 32, 128];
    let mut outline = expected;
    premultiply_color_row(Source::ColorOutline(0), &mut outline);
    assert_eq!(outline, expected);

    let mut bitmap = [255, 127, 63, 128];
    premultiply_color_row(Source::ColorBitmap(StrikeWith::BestFit), &mut bitmap);
    assert_eq!(bitmap, expected);
}
