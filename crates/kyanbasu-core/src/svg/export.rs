//! Emit in document order, using generated fragment ids independent of user names.
use super::{ExportedSvg, OutlineProvider, SvgWarning};
use crate::*;
use base64::prelude::*;
use std::{collections::HashMap, fmt::Write};

pub fn export_svg(
    snapshot: &RenderSnapshot,
    region: Option<Rect>,
    node: Option<&str>,
    outline_text: bool,
    outlines: &mut dyn OutlineProvider,
) -> ResultOf<ExportedSvg> {
    export_scaled_svg(snapshot, region, node, outline_text, outlines, 1.)
}

pub fn export_scaled_svg(
    snapshot: &RenderSnapshot,
    region: Option<Rect>,
    node: Option<&str>,
    outline_text: bool,
    outlines: &mut dyn OutlineProvider,
    scale: f64,
) -> ResultOf<ExportedSvg> {
    require((0.5..=8.).contains(&scale), "svg.scale")?;
    let page = snapshot.active_page();
    let roots = match node {
        Some(id) => {
            require(snapshot.node(id).is_some(), "svg.node")?;
            vec![id.to_owned()]
        }
        None => page.roots.clone(),
    };
    let r = region
        .or_else(|| {
            roots
                .iter()
                .filter(|id| snapshot.document.nodes[*id].visible)
                .filter_map(|id| snapshot.visual_bounds(id))
                .reduce(Rect::union)
        })
        .unwrap_or(Rect {
            width: 1.,
            height: 1.,
            ..Default::default()
        });
    let Rect {
        x,
        y,
        width,
        height,
    } = r;
    require(
        [x, y, width, height].iter().all(|v| v.is_finite()) && width > 0. && height > 0.,
        "svg.region",
    )?;
    let mut w = Writer {
        snapshot,
        items: snapshot
            .display_list
            .iter()
            .map(|i| (i.node.id.as_str(), i))
            .collect(),
        outline_text,
        outlines,
        body: String::new(),
        defs: String::new(),
        warnings: vec![],
        next: 0,
        image_ids: HashMap::new(),
    };
    for id in roots {
        w.node(&id, true)?;
    }
    let (w_px, h_px) = (width * scale, height * scale);
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w_px}" height="{h_px}" viewBox="{x} {y} {width} {height}">"#
    );
    if !w.defs.is_empty() {
        write!(svg, "<defs>{}</defs>", w.defs).unwrap();
    }
    if node.is_none()
        && let Some(bg) = &page.background
    {
        write!(
            svg,
            r#"<rect x="{x}" y="{y}" width="{width}" height="{height}" fill="{bg}"/>"#
        )
        .unwrap();
    }
    svg.push_str(&w.body);
    svg.push_str("</svg>");
    Ok(ExportedSvg {
        svg,
        width: w_px,
        height: h_px,
        rev: snapshot.rev,
        warnings: w.warnings,
    })
}

struct Writer<'a> {
    snapshot: &'a RenderSnapshot,
    items: HashMap<&'a str, &'a DisplayItem>,
    outline_text: bool,
    outlines: &'a mut dyn OutlineProvider,
    body: String,
    defs: String,
    warnings: Vec<SvgWarning>,
    next: usize,
    image_ids: HashMap<String, String>,
}

fn xml(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\r' => out.push_str("&#13;"),
            '\n' => out.push_str("&#10;"),
            '\t' => out.push_str("&#9;"),
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => out.push('\u{fffd}'),
            _ => out.push(c),
        }
    }
    out
}
fn matrix([a, b, c, d, e, f]: [f64; 6]) -> String {
    format!("matrix({a} {b} {c} {d} {e} {f})")
}
fn rgba([r, g, b, a]: [u8; 4]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
}
fn geometry(n: &Node) -> ResultOf<String> {
    let (w, h) = (n.width, n.height);
    Ok(match &n.kind {
        NodeKind::Path { path, fill_rule } => {
            let rule = if *fill_rule == FillRule::EvenOdd {
                "evenodd"
            } else {
                "nonzero"
            };
            format!(
                r#"path d="{}" fill-rule="{rule}" clip-rule="{rule}""#,
                xml(path)
            )
        }
        NodeKind::Ellipse => format!(
            r#"ellipse cx="{0}" cy="{1}" rx="{0}" ry="{1}""#,
            w / 2.,
            h / 2.
        ),
        _ if n.corner_radius == [n.corner_radius[0]; 4] => format!(
            r#"rect width="{w}" height="{h}" rx="{}""#,
            n.corner_radius[0].min((w.min(h) / 2.) as f32)
        ),
        _ => {
            let rect = NodeInit {
                width: w,
                height: h,
                corner_radius: n.corner_radius,
                ..Default::default()
            };
            format!(
                r#"path d="{}" data-kyan-radii="{:?}" data-kyan-width="{w}" data-kyan-height="{h}""#,
                path::outline(&rect)?.to_svg(),
                n.corner_radius
            )
        }
    })
}

impl Writer<'_> {
    fn id(&mut self) -> String {
        self.next += 1;
        format!("k{}", self.next)
    }
    fn warn(&mut self, n: &Node, message: &str) {
        self.warnings.push(SvgWarning {
            element: n.id.clone(),
            message: message.into(),
        })
    }
    fn node(&mut self, id: &str, root: bool) -> ResultOf<()> {
        let n = self.snapshot.document.get(id)?;
        if !n.visible {
            return Ok(());
        }
        let m = if root {
            self.snapshot.node(id).unwrap().world_transform
        } else {
            Affine::translate(n.x + n.width / 2., n.y + n.height / 2.)
                .mul(n.orientation())
                .mul(Affine::translate(-n.width / 2., -n.height / 2.))
                .coefficients()
        };
        let mut attrs = format!(r#" transform="{}" opacity="{}""#, matrix(m), n.opacity);
        if n.flip_y {
            attrs.push_str(r#" data-kyan-flip-y="true""#);
        }
        self.effects(n, &mut attrs);
        match &n.kind {
            NodeKind::Text { .. } => self.text(n, &attrs)?,
            NodeKind::Group { .. } | NodeKind::Frame { .. } | NodeKind::Instance { .. } => {
                let mut wrap = false;
                if let NodeKind::Frame { clip_content, .. }
                | NodeKind::Instance { clip_content, .. } = n.kind
                {
                    write!(self.body,r#"<g{attrs} data-kyan-frame="true" data-kyan-width="{}" data-kyan-height="{}" data-kyan-clip="{clip_content}" data-kyan-radii="{:?}">"#,n.width,n.height,n.corner_radius).unwrap();
                    self.shape(n, "")?;
                    if clip_content && !n.kind.children().is_empty() {
                        let clip = self.id();
                        write!(
                            self.defs,
                            r#"<clipPath id="{clip}"><{}/></clipPath>"#,
                            geometry(n)?
                        )
                        .unwrap();
                        write!(
                            self.body,
                            r#"<g data-kyan-children="true" clip-path="url(#{clip})">"#
                        )
                        .unwrap();
                        wrap = true;
                    }
                } else {
                    write!(self.body, "<g{attrs}>").unwrap();
                }
                for child in n.kind.children() {
                    self.node(child, false)?;
                }
                if wrap {
                    self.body.push_str("</g>");
                }
                self.body.push_str("</g>");
            }
            _ => self.shape(n, &attrs)?,
        }
        Ok(())
    }
    fn shape(&mut self, n: &Node, attrs: &str) -> ResultOf<()> {
        let shape = geometry(n)?;
        let overlay = n
            .stroke
            .as_ref()
            .is_some_and(|s| s.align != StrokeAlign::Center);
        let multi = n.fills.len() > 1;
        let wrapped = multi || overlay;
        let primitive = if wrapped {
            write!(self.body, r#"<g{attrs} data-kyan-shape="true">"#).unwrap();
            let id = self.id();
            write!(self.defs, r#"<{shape} id="{id}"/>"#).unwrap();
            format!(r##"use href="#{id}""##)
        } else {
            format!("{shape}{attrs}")
        };
        let mut stroke = String::new();
        if let Some(s) = &n.stroke {
            let width = s.width * if overlay { 2. } else { 1. };
            let paint = self.paint(n, &s.paint)?;
            write!(stroke,r#" stroke="{paint}" stroke-width="{width}" stroke-linecap="{}" stroke-linejoin="{}" stroke-miterlimit="{}""#,format!("{:?}",s.cap).to_lowercase(),format!("{:?}",s.join).to_lowercase(),s.miter_limit).unwrap();
            if !s.dash.is_empty() {
                let dash = s
                    .dash
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" ");
                write!(
                    stroke,
                    r#" stroke-dasharray="{dash}" stroke-dashoffset="{}""#,
                    s.dash_offset
                )
                .unwrap();
            }
            if overlay {
                let id = self.id();
                if s.align == StrokeAlign::Inside {
                    write!(self.defs, r#"<clipPath id="{id}"><{shape}/></clipPath>"#).unwrap();
                    write!(stroke, r#" clip-path="url(#{id})""#).unwrap();
                } else {
                    let pad = f64::from(width) * f64::from(s.miter_limit.max(1.));
                    let area = format!(
                        r#"x="-{pad}" y="-{pad}" width="{}" height="{}""#,
                        n.width + 2. * pad,
                        n.height + 2. * pad
                    );
                    write!(self.defs,r#"<mask id="{id}" maskUnits="userSpaceOnUse" {area}><rect {area} fill="white"/><{shape} fill="black"/></mask>"#).unwrap();
                    write!(stroke, r#" mask="url(#{id})""#).unwrap();
                }
            }
        }
        for i in 0..n.fills.len().max(1) {
            let paint = match n.fills.get(i) {
                Some(p) => self.paint(n, p)?,
                None => "none".into(),
            };
            write!(self.body, r#"<{primitive} fill="{paint}""#).unwrap();
            if i + 1 >= n.fills.len() {
                if overlay {
                    write!(
                        self.body,
                        r#" data-kyan-stroke="{}""#,
                        xml(&serde_json::to_string(&n.stroke).unwrap())
                    )
                    .unwrap();
                } else {
                    self.body.push_str(&stroke);
                }
            }
            self.body.push_str("/>");
        }
        if overlay {
            write!(
                self.body,
                r#"<{primitive} data-kyan-stroke-overlay="true" fill="none"{stroke}/>"#
            )
            .unwrap();
        }
        if wrapped {
            self.body.push_str("</g>");
        }
        Ok(())
    }
    fn paint(&mut self, n: &Node, p: &Paint) -> ResultOf<String> {
        let (w, h) = (n.width, n.height);
        let id = self.id();
        match p {
            Paint::Solid { color } => return Ok(color.clone()),
            Paint::LinearGradient { from, to, stops }
            | Paint::RadialGradient { from, to, stops } => {
                let (x, y) = (f64::from(from[0]) * w, f64::from(from[1]) * h);
                let (u, v) = (f64::from(to[0]) * w, f64::from(to[1]) * h);
                let (tag, axis) = if matches!(p, Paint::LinearGradient { .. }) {
                    (
                        "linearGradient",
                        format!(r#"x1="{x}" y1="{y}" x2="{u}" y2="{v}""#),
                    )
                } else {
                    (
                        "radialGradient",
                        format!(
                            r#"cx="{x}" cy="{y}" r="{}" data-kyan-to="{to:?}""#,
                            (u - x).hypot(v - y)
                        ),
                    )
                };
                write!(
                    self.defs,
                    r#"<{tag} id="{id}" gradientUnits="userSpaceOnUse" {axis}>"#
                )
                .unwrap();
                for stop in stops {
                    write!(
                        self.defs,
                        r#"<stop offset="{}" stop-color="{}"/>"#,
                        stop.offset, stop.color
                    )
                    .unwrap();
                }
                write!(self.defs, "</{tag}>").unwrap();
            }
            Paint::Image {
                image,
                scale_mode,
                transform,
                opacity,
            } => {
                let data = self.snapshot.images.get(image).ok_or_else(|| {
                    DispatchError::invalid("svg.image", "image missing from snapshot")
                })?;
                // Share the encoded image across all sizes, modes, and instances.
                let asset = if let Some(key) = self.image_ids.get(image) {
                    key.clone()
                } else {
                    let key = self.id();
                    let mime = if data.encoded.starts_with(b"\x89PNG") {
                        "png"
                    } else {
                        "jpeg"
                    };
                    write!(self.defs,r#"<image id="{key}" width="1" height="1" preserveAspectRatio="none" href="data:image/{mime};base64,{}"/>"#,BASE64_STANDARD.encode(&data.encoded)).unwrap();
                    self.image_ids.insert(image.clone(), key.clone());
                    key
                };
                let (mut pw, mut ph) = (w, h);
                let (mut pattern, mut image_transform) = (Affine::IDENTITY, Affine::IDENTITY);
                match scale_mode {
                    ImageScaleMode::Fit | ImageScaleMode::Fill => {
                        let (iw, ih) = (f64::from(data.width), f64::from(data.height));
                        let scale = if *scale_mode == ImageScaleMode::Fill {
                            (w / iw).max(h / ih)
                        } else {
                            (w / iw).min(h / ih)
                        };
                        let (dw, dh) = (iw * scale, ih * scale);
                        image_transform = Affine::translate((w - dw) / 2., (h - dh) / 2.)
                            .mul(Affine::scale(dw / w, dh / h));
                    }
                    ImageScaleMode::Crop | ImageScaleMode::Tile => {
                        let tile = *scale_mode == ImageScaleMode::Tile;
                        if tile {
                            pw = data.width.into();
                            ph = data.height.into();
                        }
                        // The shader maps destination coordinates to normalized texture UVs.
                        // SVG transforms the image in the opposite direction.
                        if let Some([a, b, c, d, e, f]) = *transform {
                            let Some(inv) = (Affine { a, b, c, d, e, f }).inverse() else {
                                self.warn(n, "Singular image transform omitted");
                                return Ok("none".into());
                            };
                            let mapped = Affine::scale(pw, ph)
                                .mul(inv)
                                .mul(Affine::scale(1. / pw, 1. / ph));
                            if tile {
                                pattern = mapped;
                            } else {
                                image_transform = mapped;
                            }
                        }
                    }
                }
                let placement = image_transform.mul(Affine::scale(pw, ph));
                write!(self.defs,r##"<pattern id="{id}" patternUnits="userSpaceOnUse" width="{pw}" height="{ph}" patternTransform="{}" overflow="hidden"><use href="#{asset}" transform="{}" opacity="{opacity}"/></pattern>"##,matrix(pattern.coefficients()),matrix(placement.coefficients())).unwrap();
            }
        }
        Ok(format!("url(#{id})"))
    }
    fn effects(&mut self, n: &Node, attrs: &mut String) {
        let mut style = String::new();
        if n.blend_mode != BlendMode::PassThrough {
            let mode = serde_json::to_string(&n.blend_mode)
                .unwrap()
                .replace('_', "-");
            write!(style, "mix-blend-mode:{};", mode.trim_matches('"')).unwrap();
            if !n.kind.children().is_empty() {
                style.push_str("isolation:isolate;");
            }
        }
        if !n.effects.is_empty() {
            write!(
                attrs,
                r#" data-kyan-effects="{}""#,
                xml(&serde_json::to_string(&n.effects).unwrap())
            )
            .unwrap();
        }
        let mut filters = String::new();
        let mut source = "SourceGraphic".to_owned();
        let mut pad = 0_f32;
        for (index, effect) in n.effects.iter().enumerate().filter(|(_, e)| e.visible) {
            let result = format!("effect{index}");
            match &effect.kind {
                EffectKind::BackgroundBlur { blur } => {
                    write!(style, "backdrop-filter:blur({}px);", blur.radius * 0.5).unwrap();
                    self.warn(n, "Backdrop blur depends on viewer CSS support");
                    continue;
                }
                EffectKind::LayerBlur { blur } => {
                    pad += 2. * blur.radius;
                    write!(
                        filters,
                        r#"<feGaussianBlur in="{source}" stdDeviation="{}" result="{result}"/>"#,
                        blur.radius * 0.5
                    )
                    .unwrap();
                }
                EffectKind::DropShadow { shadow } | EffectKind::InnerShadow { shadow } => {
                    let inner = matches!(effect.kind, EffectKind::InnerShadow { .. });
                    let spread = if inner { -shadow.spread } else { shadow.spread };
                    pad += spread.abs() + shadow.blur * 2. + shadow.x.abs().max(shadow.y.abs());
                    let op = if spread < 0. { "erode" } else { "dilate" };
                    let mut mask = "SourceAlpha";
                    if spread != 0. {
                        write!(filters,r#"<feMorphology in="SourceAlpha" operator="{op}" radius="{}" result="spread"/>"#,spread.abs()).unwrap();
                        mask = "spread";
                    }
                    write!(filters,r#"<feGaussianBlur in="{mask}" stdDeviation="{}"/><feOffset dx="{}" dy="{}" result="shift"/>"#,shadow.blur*0.5,shadow.x,shadow.y).unwrap();
                    if inner {
                        filters.push_str(r#"<feComposite in="SourceAlpha" in2="shift" operator="out" result="shift"/>"#);
                    }
                    write!(filters,r#"<feFlood flood-color="{}"/><feComposite in2="shift" operator="in" result="shadow"/>"#,shadow.color).unwrap();
                    let (top, bottom) = if inner {
                        ("shadow", source.as_str())
                    } else {
                        (source.as_str(), "shadow")
                    };
                    write!(filters,r#"<feComposite in="{top}" in2="{bottom}" operator="over" result="{result}"/>"#).unwrap();
                }
            }
            source = result;
        }
        if !filters.is_empty() {
            let id = self.id();
            let pad = f64::from(pad)
                + n.stroke.as_ref().map_or(0., |s| {
                    f64::from(s.width) * f64::from(s.miter_limit.max(1.))
                })
                + 1.;
            write!(self.defs,r#"<filter id="{id}" color-interpolation-filters="sRGB" filterUnits="userSpaceOnUse" x="-{pad}" y="-{pad}" width="{}" height="{}">{filters}</filter>"#,n.width+2.*pad,n.height+2.*pad).unwrap();
            write!(attrs, r#" filter="url(#{id})""#).unwrap();
        }
        if !style.is_empty() {
            write!(attrs, r#" style="{style}""#).unwrap();
        }
    }
    fn text(&mut self, n: &Node, attrs: &str) -> ResultOf<()> {
        let NodeKind::Text {
            content,
            spans,
            italic,
            underline,
            strikethrough,
            font_family,
            font_size,
            font_weight,
            line_height,
            letter_spacing,
            ..
        } = &n.kind
        else {
            unreachable!()
        };
        let Some(layout) = self.items.get(n.id.as_str()).and_then(|i| i.text.clone()) else {
            self.warn(n, "No positioned text layout");
            return Ok(());
        };
        if self.outline_text {
            write!(self.body, "<g{attrs}>").unwrap();
            let mut missing = false;
            for run in &layout.runs {
                for glyph in run.glyphs.iter() {
                    if let Some(fragment) = self.outlines.glyph(run, glyph) {
                        self.body.push_str(&fragment);
                    } else {
                        missing = true;
                    }
                }
                for r in [run.underline, run.strikethrough].into_iter().flatten() {
                    write!(
                        self.body,
                        r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{}"/>"#,
                        r.x,
                        r.y,
                        r.width,
                        r.height,
                        rgba(run.color)
                    )
                    .unwrap();
                }
            }
            self.body.push_str("</g>");
            if missing {
                self.warn(n, "One or more glyph outlines unavailable");
            }
            if n.fills.len() > 1 || n.fills.iter().any(|p| !matches!(p, Paint::Solid { .. })) {
                self.warn(n, "Outlined text uses the shaped glyph run color");
            }
            return Ok(());
        }
        let lines = &layout.metrics.lines;
        if lines.len() > content.split('\n').count() {
            self.warn(
                n,
                "Soft wraps depend on viewer layout; use outline_text for exact positioning",
            );
        }
        if n.fills.len() > 1 {
            self.warn(n, "Semantic text uses the top fill");
        }
        let fill = match n.fills.last() {
            Some(p) => self.paint(n, p)?,
            None => "none".into(),
        };
        let baseline = lines.first().map_or(*font_size, |l| l.baseline);
        write!(self.body,r#"<text{attrs} xml:space="preserve" y="{baseline}" data-kyan-y="0" data-kyan-width="{}" data-kyan-height="{}" font-family="{}" font-size="{font_size}" font-weight="{font_weight}" font-style="{}" text-decoration="{}" letter-spacing="{letter_spacing}" fill="{fill}""#,n.width,n.height,xml(font_family),slant(*italic),decor(*underline,*strikethrough)).unwrap();
        if let Some(h) = line_height {
            write!(self.body, r#" line-height="{h}""#).unwrap();
        }
        self.body.push('>');
        let offsets: Vec<_> = content
            .char_indices()
            .map(|(i, _)| i)
            .chain([content.len()])
            .collect();
        let mut end = 0;
        let mut start_line = true;
        let mut line = 0;
        let mut segment = |value: &str, style: Option<&TextSpanStyle>| {
            for part in value.split_inclusive('\n') {
                self.body.push_str("<tspan");
                if start_line && let Some(metrics) = lines.get(line) {
                    write!(
                        self.body,
                        r#" x="{}" y="{}""#,
                        metrics.offset, metrics.baseline
                    )
                    .unwrap();
                }
                if let Some(s) = style {
                    if let Some(v) = &s.font_family {
                        write!(self.body, r#" font-family="{}""#, xml(v)).unwrap();
                    }
                    if let Some(v) = s.font_size {
                        write!(self.body, r#" font-size="{v}""#).unwrap();
                    }
                    if let Some(v) = s.font_weight {
                        write!(self.body, r#" font-weight="{v}""#).unwrap();
                    }
                    if let Some(v) = s.italic {
                        write!(self.body, r#" font-style="{}""#, slant(v)).unwrap();
                    }
                    if s.underline.is_some() || s.strikethrough.is_some() {
                        write!(
                            self.body,
                            r#" text-decoration="{}""#,
                            decor(
                                s.underline.unwrap_or(*underline),
                                s.strikethrough.unwrap_or(*strikethrough)
                            )
                        )
                        .unwrap();
                    }
                    if let Some(v) = s.letter_spacing {
                        write!(self.body, r#" letter-spacing="{v}""#).unwrap();
                    }
                    if let Some(v) = s.line_height {
                        write!(self.body, r#" line-height="{v}""#).unwrap();
                    }
                    if let Some(v) = &s.color {
                        write!(self.body, r#" fill="{v}""#).unwrap();
                    }
                }
                write!(self.body, ">{}</tspan>", xml(part)).unwrap();
                start_line = part.ends_with('\n');
                if start_line {
                    line += 1;
                }
            }
        };
        for span in spans {
            segment(&content[end..offsets[span.start]], None);
            end = offsets[span.end];
            segment(&content[offsets[span.start]..end], Some(&span.style));
        }
        segment(&content[end..], None);
        self.body.push_str("</text>");
        Ok(())
    }
}
fn slant(italic: bool) -> &'static str {
    if italic { "italic" } else { "normal" }
}
fn decor(underline: bool, strike: bool) -> &'static str {
    match (underline, strike) {
        (true, true) => "underline line-through",
        (true, false) => "underline",
        (false, true) => "line-through",
        (false, false) => "none",
    }
}
