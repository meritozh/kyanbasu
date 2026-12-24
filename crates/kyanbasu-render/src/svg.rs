//! CPU-only SVG glyph conversion using the same font handles and variation
//! coordinates as the canvas. No device, editor, or platform font lookup.
use kurbo::BezPath;
use kyanbasu_core::{
    FontRegistry, Glyph, TextRun,
    svg::{OutlineProvider, png_uri},
};
use std::sync::Arc;
use swash::{
    FontRef,
    scale::{
        Render, ScaleContext, Source, StrikeWith,
        image::{Content, Image},
    },
    zeno::{Angle, Command, PathData, Point, Transform},
};

pub struct SvgOutlines {
    fonts: Arc<FontRegistry>,
    context: ScaleContext,
}

impl SvgOutlines {
    pub fn new(fonts: Arc<FontRegistry>) -> Self {
        Self {
            fonts,
            context: ScaleContext::new(),
        }
    }
}

impl OutlineProvider for SvgOutlines {
    fn glyph(&mut self, run: &TextRun, glyph: &Glyph) -> Option<String> {
        let bytes = self.fonts.get(run.font)?;
        let font = FontRef::from_index(bytes.as_ref().as_ref(), run.font.index as usize)?;
        let key = [run.font.blob_id, run.font.index.into()];
        // Keep bitmap allocations bounded and use a high resolution strike
        // even when the exported SVG renders the glyph at a small size.
        let ppem = (run.font_size * 2.).clamp(64., 256.);
        let unit = run.font_size / ppem;
        let mut scaler = self
            .context
            .builder_with_id(font, key)
            .size(ppem)
            .normalized_coords(&run.normalized_coords)
            .build();
        let skew = run
            .skew
            .map(|degrees| Transform::skew(Angle::from_degrees(degrees), Angle::ZERO));
        if let Some(image) = Render::new(&[
            Source::ColorOutline(0),
            Source::ColorBitmap(StrikeWith::BestFit),
        ])
        .transform(skew)
        .render(&mut scaler, glyph.id)
            && image.content == Content::Color
        {
            return emoji(image, glyph, unit);
        }
        let mut outline = scaler.scale_outline(glyph.id)?;
        if run.embolden {
            outline.embolden(ppem / 32., ppem / 32.);
        }
        if let Some(transform) = skew {
            outline.transform(&transform);
        }
        // Font coordinates are y-up. Glyph positions already include the
        // shaped baseline and offsets in local y-down node coordinates.
        let pos = |p: Point| {
            (
                f64::from(glyph.x + p.x * unit),
                f64::from(glyph.y - p.y * unit),
            )
        };
        let mut path = BezPath::new();
        for cmd in outline.path().commands() {
            match cmd {
                Command::MoveTo(p) => path.move_to(pos(p)),
                Command::LineTo(p) => path.line_to(pos(p)),
                Command::QuadTo(a, p) => path.quad_to(pos(a), pos(p)),
                Command::CurveTo(a, b, p) => path.curve_to(pos(a), pos(b), pos(p)),
                Command::Close => path.close_path(),
            }
        }
        if path.is_empty() {
            return Some(String::new());
        }
        let [r, g, b, a] = run.color;
        Some(format!(
            r##"<path fill="#{r:02x}{g:02x}{b:02x}" fill-opacity="{}" d="{}"/>"##,
            f32::from(a) / 255.,
            path.to_svg()
        ))
    }
}

fn emoji(mut image: Image, glyph: &Glyph, unit: f32) -> Option<String> {
    let p = image.placement;
    if p.width == 0 || p.height == 0 {
        return Some(String::new());
    }
    // Swash composites COLR layers into premultiplied pixels. PNG expects
    // straight RGBA, which the bitmap strikes already supply.
    if matches!(image.source, Source::ColorOutline(_)) {
        for pixel in image.data.chunks_exact_mut(4) {
            let a = u16::from(pixel[3]);
            if a != 0 {
                for c in &mut pixel[..3] {
                    *c = ((u16::from(*c) * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
    }
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, p.width, p.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&image.data).ok()?;
        writer.finish().ok()?;
    }
    Some(format!(
        r#"<image x="{}" y="{}" width="{}" height="{}" href="{}"/>"#,
        glyph.x + p.left as f32 * unit,
        glyph.y - p.top as f32 * unit,
        p.width as f32 * unit,
        p.height as f32 * unit,
        png_uri(&png)
    ))
}
