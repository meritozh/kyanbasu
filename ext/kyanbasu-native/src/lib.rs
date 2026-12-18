//! Native exports for the TSX shell.

use nsh_core::prelude::*;
use nsh_gpu::wgpu::TextureFormat;

#[native_module("kyanbasu-native")]
fn native(registry: &mut Registry) {
    registry.module::<Kyanbasu>();
}

/// The editor's native interface.
#[module]
pub struct Kyanbasu;

#[module]
impl Kyanbasu {
    /// Shows the default document name and offscreen format until the canvas is mounted.
    pub fn placeholder() -> String {
        let name = kyanbasu_core::default_document_name();
        let format: TextureFormat = kyanbasu_render::offscreen_format();
        format!("{name} · {format:?}")
    }
}

#[test]
fn placeholder_links_core_and_render() {
    assert_eq!(Kyanbasu::placeholder(), "Untitled · Rgba8Unorm");
}
