use crate::{CanvasRenderer, DrawOptions, Source, offscreen_format};
use kyanbasu_core::{Camera, FontRegistry, NodeId, Rect, RenderSnapshot};
use nsh_gpu::{GpuContext, GpuFrame, GpuFrameParts, GpuRenderer, wgpu::*};
use std::{
    collections::HashSet,
    sync::{Arc, mpsc},
};
use thiserror::Error;

#[derive(Debug, Clone, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Region {
    Viewport,
    Node {
        id: NodeId,
        #[serde(default)]
        padding: f64,
    },
    Rect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
}

#[derive(Debug)]
pub struct PngImage {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("invalid region or scale")]
    InvalidRegion,
    #[error("node {0} not found")]
    NodeNotFound(NodeId),
    #[error("{width} × {height} exceeds the 4096² pixel area limit")]
    TooLarge { width: u32, height: u32 },
    #[error("texture side exceeds device limit {0}")]
    SideTooLong(u32),
    #[error("no GPU adapter")]
    NoAdapter,
    #[error("GPU error: {0}")]
    Gpu(String),
    #[error("renderer panicked")]
    RenderFailed,
    #[error(transparent)]
    Png(#[from] png::EncodingError),
}

fn gpu_error(error: impl std::fmt::Display) -> ExportError {
    ExportError::Gpu(error.to_string())
}

fn crop(
    snapshot: &RenderSnapshot,
    region: Region,
    scale: f64,
) -> Result<(RenderSnapshot, (u32, u32)), ExportError> {
    let mut s = snapshot.clone();
    // PNG output always uses the requested density, even during live zoom.
    s.state.zoom_activity = None;
    s.state.gesture = None;
    let bounds = match region {
        Region::Viewport => None,
        Region::Rect {
            x,
            y,
            width,
            height,
        } => Some(Rect {
            x,
            y,
            width,
            height,
        }),
        Region::Node { id, padding } => {
            if !padding.is_finite() || padding < 0. {
                return Err(ExportError::InvalidRegion);
            }
            let r = s
                .node(&id)
                .ok_or_else(|| ExportError::NodeNotFound(id.clone()))?
                .bounds;
            let mut subtree = HashSet::new();
            let mut stack = vec![&id];
            while let Some(key) = stack.pop() {
                subtree.insert(key);
                stack.extend(s.document.nodes[key].kind.children());
            }
            s.display_list = Arc::new(
                s.display_list
                    .iter()
                    .filter(|item| subtree.contains(&item.node.id))
                    .cloned()
                    .collect(),
            );
            Some(Rect {
                x: r.x - padding,
                y: r.y - padding,
                width: r.width + 2. * padding,
                height: r.height + 2. * padding,
            })
        }
    };
    if let Some(r) = bounds {
        if !r.x.is_finite() || !r.y.is_finite() {
            return Err(ExportError::InvalidRegion);
        }
        s.camera = Camera::new(-r.x, -r.y, 1.);
        s.viewport.width = r.width;
        s.viewport.height = r.height;
        s.background = [0; 4];
    }
    let w = s.viewport.width;
    let h = s.viewport.height;
    if ![w, h, scale].into_iter().all(|v| v.is_finite() && v > 0.) || !(scale as f32).is_normal() {
        return Err(ExportError::InvalidRegion);
    }
    let width = (w * scale).ceil().max(1.) as u32;
    let height = (h * scale).ceil().max(1.) as u32;
    if width as u64 * height as u64 > 4096 * 4096 {
        return Err(ExportError::TooLarge { width, height });
    }
    Ok((s, (width, height)))
}

/// Reuse one exporter across requests. Its private device opens on first use.
#[derive(Default)]
pub struct Offscreen {
    fonts: Arc<FontRegistry>,
    gpu: Option<Gpu>,
}

impl Offscreen {
    pub fn new(fonts: Arc<FontRegistry>) -> Self {
        Self { fonts, gpu: None }
    }

    fn gpu(&mut self) -> Result<&mut Gpu, ExportError> {
        if self.gpu.is_none() {
            self.gpu = Some(Gpu::new(self.fonts.clone())?);
        }
        Ok(self.gpu.as_mut().unwrap())
    }

    /// Scale is pixels per point. The default background is the workspace
    /// colour for the viewport and transparent for node and world crops.
    pub fn render_png(
        &mut self,
        snapshot: &RenderSnapshot,
        region: Region,
        scale: f64,
        background: Option<[u8; 4]>,
    ) -> Result<PngImage, ExportError> {
        let (snapshot, (width, height)) = crop(snapshot, region, scale)?;
        let mut rgba = self.gpu()?.read(
            Arc::new(snapshot),
            (width, height),
            scale as f32,
            offscreen_format(),
            DrawOptions {
                background,
                overlays: false,
            },
        )?;
        for pixel in rgba.as_chunks_mut::<4>().0 {
            let a = pixel[3] as u32;
            for channel in &mut pixel[..3] {
                *channel = (u32::from(*channel) * 255 + a / 2)
                    .checked_div(a)
                    .unwrap_or(0)
                    .min(255) as u8;
            }
        }
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&rgba)?;
        writer.finish()?;
        Ok(PngImage {
            bytes,
            width,
            height,
        })
    }
}

struct Gpu {
    device: Device,
    queue: Queue,
    canvas: CanvasRenderer,
}

impl Gpu {
    fn new(fonts: Arc<FontRegistry>) -> Result<Self, ExportError> {
        let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).map_err(
            |e| match e {
                RequestAdapterError::NotFound { .. } => ExportError::NoAdapter,
                other => gpu_error(other),
            },
        )?;
        #[cfg(test)]
        eprintln!(
            "Offscreen adapter: {} ({:?})",
            adapter.get_info().name,
            adapter.get_info().backend
        );
        let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor {
            label: Some("Kyanbasu offscreen"),
            required_limits: Limits::default().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(gpu_error)?;
        let mut canvas = CanvasRenderer {
            source: Source::Export(None),
            fonts,
            scene: None,
            options: DrawOptions::default(),
            failed: false,
        };
        canvas.prepare(&GpuContext::new(&device, &queue));
        Ok(Self {
            device,
            queue,
            canvas,
        })
    }

    /// Raw premultiplied texels in native channel order, with row padding stripped.
    fn read(
        &mut self,
        snapshot: Arc<RenderSnapshot>,
        (width, height): (u32, u32),
        scale: f32,
        format: TextureFormat,
        options: DrawOptions,
    ) -> Result<Vec<u8>, ExportError> {
        let Self {
            device,
            queue,
            canvas,
        } = self;
        let limit = device.limits().max_texture_dimension_2d;
        if width.max(height) > limit {
            return Err(ExportError::SideTooLong(limit));
        }
        let size = Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("Export"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let target = texture.create_view(&Default::default());
        let mut encoder = device.create_command_encoder(&Default::default());
        canvas.options = options;
        canvas.source = Source::Export(Some(snapshot));
        canvas.render(&mut GpuFrame::new(GpuFrameParts::new(
            device,
            queue,
            &target,
            format,
            (width, height),
            scale,
            Default::default(),
            &mut encoder,
            &mut vec![],
        )));
        if canvas.failed {
            return Err(ExportError::RenderFailed);
        }

        let stride = (width * 4).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&BufferDescriptor {
            label: Some("Readback"),
            size: stride as u64 * height as u64,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: Some(height),
                },
            },
            size,
        );
        queue.submit([encoder.finish()]);
        let (tx, rx) = mpsc::channel();
        buffer.slice(..).map_async(MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device
            .poll(PollType::wait_indefinitely())
            .map_err(gpu_error)?;
        rx.recv().map_err(gpu_error)?.map_err(gpu_error)?;
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for row in buffer
            .slice(..)
            .get_mapped_range()
            .map_err(gpu_error)?
            .chunks_exact(stride as usize)
        {
            pixels.extend_from_slice(&row[..width as usize * 4]);
        }
        buffer.unmap();
        Ok(pixels)
    }
}

#[cfg(test)]
mod tests;
