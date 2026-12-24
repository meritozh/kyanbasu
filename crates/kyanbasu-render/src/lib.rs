//! Native GPU canvas and PNG export share the same frame path.
mod atlas;
mod offscreen;
mod paths;
mod scene;
mod stream;
mod svg;
pub use svg::SvgOutlines;

pub use offscreen::*;
pub use scene::{DrawOptions, SceneRenderer};

use kyanbasu_core::{FontRegistry, RenderSnapshot, Session};
use nsh_gpu::{GpuContext, GpuFrame, GpuRenderer, wgpu};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

pub fn offscreen_format() -> wgpu::TextureFormat {
    wgpu::TextureFormat::Rgba8Unorm
}

enum Source {
    Live { session: Arc<Session>, key: u64 },
    Export(Option<Arc<RenderSnapshot>>),
}

pub struct CanvasRenderer {
    source: Source,
    fonts: Arc<FontRegistry>,
    scene: Option<SceneRenderer>,
    options: DrawOptions,
    failed: bool,
}

impl CanvasRenderer {
    pub fn new(session: Arc<Session>, fonts: Arc<FontRegistry>) -> Self {
        static NEXT_KEY: AtomicU64 = AtomicU64::new(1);
        Self {
            source: Source::Live {
                session,
                key: NEXT_KEY.fetch_add(1, Ordering::Relaxed),
            },
            fonts,
            scene: None,
            options: DrawOptions {
                overlays: true,
                background: None,
            },
            failed: false,
        }
    }

    fn draw(&mut self, frame: &mut GpuFrame<'_>) {
        let snapshot = match &mut self.source {
            Source::Live { session, .. } => session.snapshot(),
            Source::Export(snapshot) => snapshot.take().expect("missing export snapshot"),
        };
        let device = frame.device().clone();
        let queue = frame.queue().clone();
        let target = frame.target().clone();
        let format = frame.format();
        let size = (frame.width(), frame.height());
        let scale = frame.scale();
        let scene = self
            .scene
            .get_or_insert_with(|| SceneRenderer::with_fonts(&device, format, self.fonts.clone()));
        scene.draw(
            &device,
            &queue,
            frame.encoder(),
            &target,
            format,
            size,
            scale,
            &snapshot,
            self.options,
        );
    }
}

impl GpuRenderer for CanvasRenderer {
    fn prepare(&mut self, cx: &GpuContext<'_>) {
        let format = match &self.source {
            Source::Live { session, key } => {
                let wake = cx.waker();
                // Inserting under this mount's key replaces any previous waker.
                session.register_waker(*key, Box::new(move || wake.wake()));
                wgpu::TextureFormat::Bgra8Unorm
            }
            Source::Export(_) => offscreen_format(),
        };
        self.scene = Some(SceneRenderer::with_fonts(
            cx.device(),
            format,
            self.fonts.clone(),
        ));
    }

    fn animating(&self) -> bool {
        self.scene
            .as_ref()
            .is_some_and(|scene| scene.settling_wheel)
    }

    fn render(&mut self, frame: &mut GpuFrame<'_>) {
        self.failed = catch_unwind(AssertUnwindSafe(|| self.draw(frame))).is_err();
        if self.failed {
            self.scene = None;
            // Even the error clear can fail if the device or encoder was lost.
            let _ = catch_unwind(AssertUnwindSafe(|| {
                let target = frame.target().clone();
                let red = wgpu::Color {
                    r: 0.85,
                    g: 0.03,
                    b: 0.15,
                    a: 1.,
                };
                drop(scene::pass(
                    frame.encoder(),
                    &target,
                    None,
                    wgpu::LoadOp::Clear(red),
                ));
            }));
        }
    }
}

impl Drop for CanvasRenderer {
    fn drop(&mut self) {
        if let Source::Live { session, key } = &self.source {
            session.unregister(*key);
        }
    }
}
