use crate::{Node, NodeKind, Paint, TextAlign, TextEdit, TextGeometry, scalar_byte};
use parking_lot::RwLock;
use parley::{
    Alignment, FontContext, FontFamily, FontWeight, Layout, LayoutContext, LineHeight,
    PositionedLayoutItem, StyleProperty, fontique::Blob,
};
use schemars::JsonSchema;
use serde::Serialize;
use std::{collections::HashMap, sync::Arc};

type Brush = [u8; 4];
const _: fn() = || {
    fn send<T: Send>() {}
    fn shared<T: Send + Sync>() {}
    send::<FontContext>();
    send::<LayoutContext<Brush>>();
    shared::<Layout<Brush>>();
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FontKey {
    pub blob_id: u64,
    pub index: u32,
}
pub type FontBytes = Arc<dyn AsRef<[u8]> + Send + Sync>;
#[derive(Default)]
pub struct FontRegistry(RwLock<HashMap<FontKey, FontBytes>>);
impl FontRegistry {
    pub fn get(&self, key: FontKey) -> Option<FontBytes> {
        self.0.read().get(&key).cloned()
    }
    fn insert(&self, font: &parley::FontData) -> FontKey {
        let key = FontKey {
            blob_id: font.data.id(),
            index: font.index,
        };
        self.0
            .write()
            .entry(key)
            .or_insert_with(|| font.data.clone().into_raw_parts().0);
        key
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct TextMetrics {
    pub width: f32,
    pub height: f32,
    pub lines: Vec<LineMetrics>,
}
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct LineMetrics {
    pub baseline: f32,
    pub height: f32,
    pub advance: f32,
    pub offset: f32,
}
#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub id: u16,
    pub x: f32,
    pub y: f32,
}
#[derive(Clone, Debug)]
pub struct TextRun {
    pub font: FontKey,
    pub font_size: f32,
    pub normalized_coords: Vec<i16>,
    pub embolden: bool,
    pub skew: Option<f32>,
    pub color: [u8; 4],
    pub opacity: f32,
    pub glyphs: Arc<[Glyph]>,
}
#[derive(Debug)]
pub struct TextLayout {
    pub metrics: Arc<TextMetrics>,
    pub runs: Vec<TextRun>,
}
#[derive(PartialEq, Eq, Hash)]
struct LayoutKey {
    content: String,
    family: String,
    size: u32,
    weight: u16,
    line_height: Option<u32>,
    spacing: u32,
    align: TextAlign,
    width: Option<u32>,
}

#[derive(Default)]
pub(crate) struct TextService {
    font_cx: FontContext,
    layout_cx: LayoutContext<Brush>,
    cache: HashMap<LayoutKey, Layout<Brush>>,
}
impl TextService {
    pub fn new() -> Self {
        let mut service = Self::default();
        let bytes = include_bytes!("../../../assets/fonts/Inter-Regular.ttf").as_slice();
        service
            .font_cx
            .collection
            .register_fonts(Blob::new(Arc::new(bytes)), None);
        service
    }
    fn shaped(&mut self, n: &Node) -> Option<&Layout<Brush>> {
        let NodeKind::Text {
            content,
            font_family,
            font_size,
            font_weight,
            line_height,
            letter_spacing,
            align,
            sizing,
        } = &n.kind
        else {
            return None;
        };
        let width = (!crate::layout::text_axes(n, *sizing)[0] || n.max_width.is_some_and(|max| n.width >= max)).then_some(n.width as f32);
        let key = LayoutKey {
            content: content.clone(),
            family: font_family.clone(),
            size: font_size.to_bits(),
            weight: *font_weight,
            line_height: line_height.map(f32::to_bits),
            spacing: letter_spacing.to_bits(),
            align: *align,
            width: width.map(f32::to_bits),
        };
        if self.cache.len() >= 512 && !self.cache.contains_key(&key) {
            self.cache.clear();
        }
        let layout = self.cache.entry(key).or_insert_with(|| {
            let mut b = self
                .layout_cx
                .ranged_builder(&mut self.font_cx, content, 1.0, false);
            b.push_default(StyleProperty::FontFamily(FontFamily::Source(
                font_family.as_str().into(),
            )));
            b.push_default(StyleProperty::FontSize(*font_size));
            b.push_default(StyleProperty::FontWeight(FontWeight::new(
                *font_weight as f32,
            )));
            b.push_default(StyleProperty::LetterSpacing(*letter_spacing));
            if let Some(h) = line_height {
                b.push_default(StyleProperty::LineHeight(LineHeight::Absolute(*h)));
            }
            let mut layout = b.build(content);
            // Parley 0.14 applies alignment in the line breaker's finish().
            layout.set_alignment(
                match align {
                    TextAlign::Left => Alignment::Left,
                    TextAlign::Right => Alignment::Right,
                    TextAlign::Center => Alignment::Center,
                    TextAlign::Justify => Alignment::Justify,
                },
                Default::default(),
            );
            layout.break_all_lines(width);
            layout
        });
        Some(layout)
    }

    pub fn layout(
        &mut self,
        n: &Node,
        opacity: f32,
        fonts: &FontRegistry,
    ) -> Option<Arc<TextLayout>> {
        let layout = self.shaped(n)?;
        let mut metrics = TextMetrics {
            width: layout.full_width(),
            height: layout.height(),
            lines: vec![],
        };
        let mut runs = vec![];
        // The complete paint stack (including gradients) remains on the display item.
        let color = match n.fills.last() {
            Some(Paint::Solid { color }) => color_bytes(color),
            Some(Paint::LinearGradient { stops, .. } | Paint::RadialGradient { stops, .. }) => {
                color_bytes(&stops[0].color)
            }
            Some(Paint::Image { .. }) | None => [0; 4],
        };
        for line in layout.lines() {
            let m = line.metrics();
            metrics.lines.push(LineMetrics {
                baseline: m.baseline,
                height: m.line_height,
                advance: m.advance,
                offset: m.offset,
            });
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(gr) = item else {
                    continue;
                };
                let run = gr.run();
                runs.push(TextRun {
                    font: fonts.insert(run.font()),
                    font_size: run.font_size(),
                    normalized_coords: run
                        .normalized_coords()
                        .iter()
                        .map(|c| c.to_bits())
                        .collect(),
                    embolden: run.synthesis().embolden(),
                    skew: run.synthesis().skew(),
                    color,
                    opacity,
                    glyphs: gr
                        .positioned_glyphs()
                        .map(|g| Glyph {
                            id: g.id as u16,
                            x: g.x,
                            y: g.y,
                        })
                        .collect(),
                });
            }
        }
        Some(Arc::new(TextLayout {
            metrics: Arc::new(metrics),
            runs,
        }))
    }
}

impl crate::document::Measure for TextService {
    fn text_size(&mut self, node: &Node) -> Option<(f64, f64)> {
        let layout = self.layout(node, 1., &FontRegistry::default())?;
        Some((layout.metrics.width as f64, layout.metrics.height as f64))
    }
}
fn color_bytes(s: &str) -> [u8; 4] {
    u32::from_str_radix(&s[1..], 16)
        .expect("validated color")
        .to_be_bytes()
}

impl TextService {
    // Shape a disposable projection for marked text. The immutable scene keeps
    // the committed runs for exports and the overlay carries their replacement.
    pub fn edit_geometry(
        &mut self,
        item: &crate::DisplayItem,
        edit: &TextEdit,
        fonts: &FontRegistry,
    ) -> Option<TextGeometry> {
        use parley::{
            Affinity, BoundingBox,
            editing::{Cursor, Selection},
        };
        let mut projected = (*item.node).clone();
        let NodeKind::Text { content, .. } = &mut projected.props.kind else {
            return None;
        };
        let mut a = scalar_byte(content, edit.anchor);
        let mut b = scalar_byte(content, edit.caret);
        let start = a.min(b);
        if let Some(mark) = &edit.composition {
            content.replace_range(a.min(b)..a.max(b), &mark.text);
            a = a.min(b) + scalar_byte(&mark.text, mark.cursor);
            b = a;
        }
        let preedit = edit
            .composition
            .as_ref()
            .and_then(|_| self.layout(&projected, item.opacity, fonts));
        let layout = self.shaped(&projected)?;
        let cursor = |i| Cursor::from_byte_index(layout, i, Affinity::Downstream);
        let selection = Selection::new(cursor(a), cursor(b));
        let rect = |r: BoundingBox| crate::Rect {
            x: r.x0,
            y: r.y0,
            width: r.x1 - r.x0,
            height: r.y1 - r.y0,
        };
        let mut underline = vec![];
        if let Some(mark) = &edit.composition {
            for (bounds, _) in Selection::new(cursor(start), cursor(start + mark.text.len())).geometry(layout) {
                let mut line = rect(bounds);
                line.y += line.height - 1.;
                line.height = 1.;
                underline.push(line);
            }
        }
        Some(TextGeometry {
            transform: item.transform,
            underline,
            caret: rect(selection.focus().geometry(layout, 1.)),
            selection: selection
                .geometry(layout)
                .into_iter()
                .map(|(r, _)| rect(r))
                .collect(),
            preedit,
        })
    }
}

/// Shape the fixed numeric repertoire once. The renderer reuses these glyphs
/// in tabular cells, so camera movement never creates new layout cache keys.
pub fn overlay_numbers(fonts: &FontRegistry) -> Arc<TextLayout> {
    let node = Node {
        id: String::new(),
        parent: None,
        rev: 0,
        props: crate::NodeInit {
            kind: NodeKind::Text {
                content: "0123456789.-".into(),
                font_family: "Inter".into(),
                font_size: 10.,
                font_weight: 400,
                line_height: None,
                letter_spacing: 0.,
                align: TextAlign::Left,
                sizing: crate::TextSizing::AutoWidth,
            },
            ..Default::default()
        },
    };
    TextService::new().layout(&node, 1., fonts).unwrap()
}
