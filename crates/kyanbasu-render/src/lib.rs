//! Native canvas rendering.

use nsh_gpu::wgpu::TextureFormat;

pub fn offscreen_format() -> TextureFormat {
    TextureFormat::Rgba8Unorm
}

#[test]
fn readback_uses_rgba8_unorm() {
    assert_eq!(offscreen_format(), TextureFormat::Rgba8Unorm);
}
