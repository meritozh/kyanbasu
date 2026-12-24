//! Convert preflighted SVG into parent-first editable nodes. No editor state or I/O.
use super::{
    SvgWarning,
    style::{apply, color, property},
};
use crate::*;
use kurbo::{Affine as Matrix, BezPath, Rect as Bounds, Shape};
use roxmltree::Node as Xml;
use std::collections::HashMap;

type Nodes = Vec<(Option<usize>, NodeInit)>;
type Ids<'a, 'i> = HashMap<&'a str, Xml<'a, 'i>>;

pub(super) fn parse(
    root: Xml<'_, '_>,
    skip: bool,
    warnings: &mut Vec<SvgWarning>,
) -> ResultOf<Nodes> {
    let ids = root
        .descendants()
        .filter_map(|n| Some((n.attribute("id")?, n)))
        .collect();
    let mut parser = Parser {
        ids,
        nodes: vec![],
        skip,
        warnings,
    };
    parser.visit(root, None, Matrix::IDENTITY, None)?;
    Ok(parser.nodes)
}

struct Parser<'a, 'i, 'w> {
    ids: Ids<'a, 'i>,
    nodes: Nodes,
    skip: bool,
    warnings: &'w mut Vec<SvgWarning>,
}

fn length(raw: &str, relative: f64) -> ResultOf<f64> {
    use svgtypes::LengthUnit::*;
    let l: svgtypes::Length = raw
        .trim()
        .parse()
        .map_err(|_| DispatchError::invalid("svg.length", "invalid length"))?;
    let value = l.number
        * match l.unit {
            None | Px => 1.,
            In => 96.,
            Cm => 96. / 2.54,
            Mm => 96. / 25.4,
            Pt => 96. / 72.,
            Pc => 16.,
            Percent => relative / 100.,
            Em => 16.,
            Ex => 8.,
        };
    require(value.is_finite(), "svg.length")?;
    Ok(value)
}

fn number(n: Xml<'_, '_>, key: &str, default: f64) -> ResultOf<f64> {
    let Some(raw) = n.attribute(key) else {
        return Ok(default);
    };
    if !raw.trim_end().ends_with('%') {
        return length(raw, default);
    }
    let Some(svg) = n.ancestors().skip(1).find(|a| a.has_tag_name("svg")) else {
        return length(raw, default);
    };
    let (w, h) = if let Some(view) = svg
        .attribute("viewBox")
        .and_then(|v| v.parse::<svgtypes::ViewBox>().ok())
    {
        (view.w, view.h)
    } else {
        (
            svg.attribute("width")
                .map_or(Ok(300.), |s| length(s, 300.))?,
            svg.attribute("height")
                .map_or(Ok(150.), |s| length(s, 150.))?,
        )
    };
    let base = match key {
        "x" | "x1" | "x2" | "cx" | "width" | "rx" => w,
        "y" | "y1" | "y2" | "cy" | "height" | "ry" => h,
        "r" => w.hypot(h) / std::f64::consts::SQRT_2,
        _ => default,
    };
    length(raw, base)
}

fn transform(n: Xml<'_, '_>) -> ResultOf<Matrix> {
    let Some(raw) = n.attribute("transform") else {
        return Ok(Matrix::IDENTITY);
    };
    let t: svgtypes::Transform = raw
        .parse()
        .map_err(|_| DispatchError::invalid("svg.transform", "invalid matrix"))?;
    Ok(Matrix::new([t.a, t.b, t.c, t.d, t.e, t.f]))
}

fn frame(clip_content: bool) -> NodeKind {
    NodeKind::Frame {
        component_set: None,
        component: None,
        layout: None,
        children: vec![],
        clip_content,
    }
}

fn radii(n: Xml<'_, '_>) -> ResultOf<[f32; 4]> {
    if let Some(raw) = n.attribute("data-kyan-radii") {
        return serde_json::from_str(raw)
            .map_err(|_| DispatchError::invalid("svg.radii", "invalid corner radii"));
    }
    let radius = number(n, "rx", number(n, "ry", 0.)?)?;
    Ok([radius.min(number(n, "ry", radius)?) as f32; 4])
}

fn path_shape(node: &mut NodeInit, curve: BezPath, rule: FillRule) -> ResultOf<()> {
    require(curve.is_finite(), "svg.path")?;
    let b = curve.bounding_box();
    node.x = b.x0;
    node.y = b.y0;
    node.width = b.width().max(0.01);
    node.height = b.height().max(0.01);
    node.corner_radius = [0.; 4];
    node.kind = NodeKind::Path {
        path: (Matrix::translate((-b.x0, -b.y0)) * curve).to_svg(),
        fill_rule: rule,
    };
    Ok(())
}

fn shape(n: Xml<'_, '_>) -> ResultOf<NodeInit> {
    let mut node = NodeInit::default();
    let tag = n.tag_name().name();
    match tag {
        "rect" | "path" if tag == "rect" || n.has_attribute("data-kyan-radii") => {
            node.x = number(n, "x", 0.)?;
            node.y = number(n, "y", 0.)?;
            node.width = number(n, "width", number(n, "data-kyan-width", 0.)?)?;
            node.height = number(n, "height", number(n, "data-kyan-height", 0.)?)?;
            node.corner_radius = radii(n)?;
        }
        "circle" | "ellipse" => {
            let r = number(n, "r", 0.)?;
            let rx = number(n, "rx", r)?;
            let ry = number(n, "ry", r)?;
            node.kind = NodeKind::Ellipse;
            node.x = number(n, "cx", 0.)? - rx;
            node.y = number(n, "cy", 0.)? - ry;
            node.width = rx * 2.;
            node.height = ry * 2.;
        }
        "text" => text(n, &mut node)?,
        _ => {
            let mut p = BezPath::new();
            match tag {
                "path" => p = crate::path::parse(n.attribute("d").unwrap_or(""))?,
                "line" => {
                    p.move_to((number(n, "x1", 0.)?, number(n, "y1", 0.)?));
                    p.line_to((number(n, "x2", 0.)?, number(n, "y2", 0.)?));
                }
                "polyline" | "polygon" => {
                    let mut points =
                        svgtypes::PointsParser::from(n.attribute("points").unwrap_or(""));
                    p.move_to(
                        points.next().ok_or_else(|| {
                            DispatchError::invalid("svg.points", "missing points")
                        })?,
                    );
                    for point in points {
                        p.line_to(point);
                    }
                    if tag == "polygon" {
                        p.close_path()
                    }
                }
                _ => {
                    return Err(DispatchError::invalid(
                        "svg.element",
                        format!("unsupported {tag}"),
                    ));
                }
            }
            let rule = if property(n, "fill-rule") == Some("evenodd") {
                FillRule::EvenOdd
            } else {
                FillRule::NonZero
            };
            path_shape(&mut node, p, rule)?;
        }
    }
    Ok(node)
}

// The model rotates and reflects at the box centre, SVG at the user-space origin.
fn place(node: &mut NodeInit, m: Matrix, flip_y: bool) -> ResultOf<()> {
    let [a, b, c, d, ..] = m.as_coeffs();
    let s = a.hypot(b);
    require(s > 0. && m.is_finite(), "svg.transform")?;
    let center = m * kurbo::Point::new(node.x + node.width / 2., node.y + node.height / 2.);
    node.width *= s;
    node.height *= s;
    node.x = center.x - node.width / 2.;
    node.y = center.y - node.height / 2.;
    node.flip_y = flip_y;
    node.set_orientation(Affine {
        a,
        b,
        c,
        d,
        e: 0.,
        f: 0.,
    })?;
    for r in &mut node.corner_radius {
        *r *= s as f32
    }
    if let Some(stroke) = &mut node.stroke {
        stroke.width *= s as f32;
        stroke.dash_offset *= s as f32;
        for d in &mut stroke.dash {
            *d *= s as f32
        }
    }
    if (s - 1.).abs() > 1e-12 {
        match &mut node.kind {
            NodeKind::Path { path, .. } => {
                *path = (Matrix::scale(s) * crate::path::parse(path)?).to_svg()
            }
            NodeKind::Text {
                font_size,
                letter_spacing,
                line_height,
                spans,
                ..
            } => {
                *font_size *= s as f32;
                *letter_spacing *= s as f32;
                for x in line_height.iter_mut() {
                    *x *= s as f32
                }
                for span in spans {
                    for x in [
                        &mut span.style.font_size,
                        &mut span.style.letter_spacing,
                        &mut span.style.line_height,
                    ]
                    .into_iter()
                    .flatten()
                    {
                        *x *= s as f32
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn similarity(m: Matrix) -> bool {
    let [a, b, c, d, ..] = m.as_coeffs();
    let sign = m.determinant().signum();
    (a - d * sign).hypot(b + c * sign) <= 1e-9 * a.hypot(b)
}

fn font(n: Xml<'_, '_>) -> TextSpanStyle {
    let metric = |key| {
        property(n, key)
            .and_then(|s| length(s, 16.).ok())
            .map(|x| x as f32)
    };
    let decoration = property(n, "text-decoration");
    TextSpanStyle {
        font_family: property(n, "font-family").map(|f| f.trim_matches(['\'', '"']).to_owned()),
        font_weight: property(n, "font-weight").and_then(|s| match s {
            "bold" => Some(700),
            "normal" => Some(400),
            _ => s.parse().ok(),
        }),
        font_size: metric("font-size"),
        letter_spacing: metric("letter-spacing"),
        line_height: metric("line-height"),
        italic: property(n, "font-style").map(|s| matches!(s, "italic" | "oblique")),
        underline: decoration.map(|s| s.contains("underline")),
        strikethrough: decoration.map(|s| s.contains("line-through")),
        color: property(n, "fill").and_then(|s| {
            color(
                s,
                property(n, "fill-opacity")
                    .and_then(|x| x.parse().ok())
                    .unwrap_or(1.),
            )
        }),
    }
}

fn text(n: Xml<'_, '_>, node: &mut NodeInit) -> ResultOf<()> {
    let base = font(n);
    let mut content = String::new();
    let mut spans: Vec<TextSpan> = vec![];
    let mut pos = 0;
    for part in n.descendants().filter(|p| p.is_text()) {
        let parent = part.parent_element().unwrap();
        if parent != n && parent.tag_name().name() != "tspan" {
            continue;
        }
        let value = part.text().unwrap_or_default();
        content.push_str(value);
        let start = pos;
        pos += value.chars().count();
        if parent == n || start == pos {
            continue;
        }
        let mut style = font(parent);
        macro_rules! diff { ($($k:ident),*)=>{$(if style.$k==base.$k{style.$k=None})*} }
        diff!(
            font_family,
            font_weight,
            font_size,
            italic,
            underline,
            strikethrough,
            line_height,
            letter_spacing,
            color
        );
        if style == TextSpanStyle::default() {
            continue;
        }
        if let Some(last) = spans.last_mut()
            && last.end == start
            && last.style == style
        {
            last.end = pos
        } else {
            spans.push(TextSpan {
                start,
                end: pos,
                style,
            })
        }
    }
    let font_size = base.font_size.unwrap_or(16.);
    node.x = number(n, "x", 0.)?;
    node.y = number(n, "data-kyan-y", number(n, "y", 0.)? - f64::from(font_size))?;
    node.width = number(
        n,
        "data-kyan-width",
        (pos.max(1) as f64) * f64::from(font_size) * 0.6,
    )?;
    node.height = number(n, "data-kyan-height", f64::from(font_size) * 1.2)?;
    node.kind = NodeKind::Text {
        content,
        spans,
        font_size,
        font_family: base.font_family.unwrap_or_else(|| "sans-serif".into()),
        font_weight: base.font_weight.unwrap_or(400),
        italic: base.italic.unwrap_or(false),
        underline: base.underline.unwrap_or(false),
        strikethrough: base.strikethrough.unwrap_or(false),
        line_height: base.line_height,
        letter_spacing: base.letter_spacing.unwrap_or_default(),
        align: TextAlign::Left,
        sizing: TextSizing::AutoWidth,
    };
    Ok(())
}

fn bounds(node: &NodeInit) -> Bounds {
    Bounds::new(node.x, node.y, node.x + node.width, node.y + node.height)
}

impl<'a, 'i> Parser<'a, 'i, '_> {
    fn warn(&mut self, n: Xml<'_, '_>, message: &str) {
        self.warnings.push(SvgWarning {
            element: n.tag_name().name().into(),
            message: message.into(),
        });
    }
    fn push(&mut self, parent: Option<usize>, node: NodeInit) -> usize {
        let index = self.nodes.len();
        self.nodes.push((parent, node));
        index
    }
    fn target(&self, n: Xml<'a, 'i>) -> Option<Xml<'a, 'i>> {
        let id = n
            .attributes()
            .find(|a| a.name() == "href")?
            .value()
            .trim()
            .strip_prefix('#')?;
        self.ids.get(id).copied()
    }
    fn clip(&self, id: &str, parent: Matrix) -> Option<(NodeInit, Matrix)> {
        let def = self.ids.get(id)?;
        if !def.has_tag_name("clipPath")
            || def.attribute("clipPathUnits") == Some("objectBoundingBox")
        {
            return None;
        }
        let mut children = def.children().filter(Xml::is_element);
        let mut e = children.next()?;
        if children.next().is_some() {
            return None;
        }
        let mut local = transform(*def).ok()?;
        if e.has_tag_name("use") {
            local = local
                * transform(e).ok()?
                * Matrix::translate((number(e, "x", 0.).ok()?, number(e, "y", 0.).ok()?));
            e = self.target(e)?;
        }
        local = local * transform(e).ok()?;
        let m = parent * local;
        if e.has_tag_name("path") && !e.has_attribute("data-kyan-radii") {
            return None;
        }
        if !similarity(m) || !matches!(e.tag_name().name(), "circle" | "rect" | "path") {
            return None;
        }
        let mut node = shape(e).ok()?;
        match node.kind {
            NodeKind::Ellipse => node.corner_radius = [node.width as f32 / 2.; 4],
            NodeKind::Rectangle => {}
            _ => return None,
        }
        node.kind = frame(true);
        node.fills.clear();
        node.name = "Clip".into();
        node.blend_mode = BlendMode::PassThrough;
        let child = Matrix::scale(uniform_scale(m))
            * Matrix::translate((-node.x, -node.y))
            * local.inverse();
        place(&mut node, m, false).ok()?;
        Some((node, child))
    }

    fn visit(
        &mut self,
        n: Xml<'a, 'i>,
        mut parent: Option<usize>,
        matrix: Matrix,
        instance: Option<Xml<'a, 'i>>,
    ) -> ResultOf<()> {
        let tag = n.tag_name().name();
        if matches!(
            tag,
            "defs"
                | "title"
                | "desc"
                | "metadata"
                | "linearGradient"
                | "radialGradient"
                | "clipPath"
                | "filter"
                | "mask"
        ) || n.attribute("data-kyan-stroke-overlay") == Some("true")
        {
            return Ok(());
        }
        let mut m = matrix * transform(n)?;
        if let Some(id) = property(n, "clip-path").and_then(super::style::reference) {
            if let Some((clip, child)) = self.clip(id, m) {
                parent = Some(self.push(parent, clip));
                m = child;
            } else {
                self.warn(
                    n,
                    "Only rectangular, rounded rectangular and circular clip paths are editable",
                );
            }
        }
        if tag == "use" {
            if let Some(target) = self.target(n) {
                let offset = Matrix::translate((number(n, "x", 0.)?, number(n, "y", 0.)?));
                return self.visit(target, parent, m * offset, Some(n));
            }
            if !self.skip {
                return Err(DispatchError::invalid("svg.use", "missing local target"));
            }
            self.warn(n, "Missing local use target");
            return Ok(());
        }
        let name = n.attribute("id").unwrap_or(tag).to_owned();
        let is_frame = n.attribute("data-kyan-frame") == Some("true");
        let wrapped = n.attribute("data-kyan-shape") == Some("true");
        let flip = n.attribute("data-kyan-flip-y") == Some("true");
        if tag == "svg" || (tag == "g" && !wrapped) || (tag == "symbol" && instance.is_some()) {
            let mut node = NodeInit {
                name,
                blend_mode: BlendMode::PassThrough,
                fills: vec![],
                ..Default::default()
            };
            let mut children = n.children().filter(Xml::is_element);
            let mut bg = None;
            if tag == "svg" {
                let view = n
                    .attribute("viewBox")
                    .map(str::parse::<svgtypes::ViewBox>)
                    .transpose()
                    .map_err(|_| DispatchError::invalid("svg.viewBox", "invalid viewBox"))?;
                node.width = number(n, "width", view.map_or(300., |v| v.w))?;
                node.height = number(n, "height", view.map_or(150., |v| v.h))?;
                if parent.is_some() {
                    node.x = number(n, "x", 0.)?;
                    node.y = number(n, "y", 0.)?
                }
                node.kind = frame(true);
                if !similarity(m) {
                    self.warn(
                        n,
                        "Nonuniform SVG viewport transform applied to children only",
                    )
                } else {
                    place(&mut node, m, flip)?;
                    m = Matrix::scale(uniform_scale(m))
                }
                if let Some(v) = view {
                    let (mut sx, mut sy) = (node.width / v.w, node.height / v.h);
                    let aspect = n
                        .attribute("preserveAspectRatio")
                        .unwrap_or("xMidYMid meet");
                    if aspect != "none" {
                        sx = if aspect.contains("slice") {
                            sx.max(sy)
                        } else {
                            sx.min(sy)
                        };
                        sy = sx;
                    }
                    let dx = if aspect.contains("xMin") {
                        0.
                    } else if aspect.contains("xMax") {
                        1.
                    } else {
                        0.5
                    };
                    let dy = if aspect.contains("YMin") {
                        0.
                    } else if aspect.contains("YMax") {
                        1.
                    } else {
                        0.5
                    };
                    m = Matrix::translate((
                        (node.width - v.w * sx) * dx,
                        (node.height - v.h * sy) * dy,
                    )) * Matrix::scale_non_uniform(sx, sy)
                        * Matrix::translate((-v.x, -v.y));
                }
            } else if is_frame {
                node.kind = frame(n.attribute("data-kyan-clip") == Some("true"));
                node.width = number(n, "data-kyan-width", 100.)?;
                node.height = number(n, "data-kyan-height", 100.)?;
                node.corner_radius = radii(n)?;
                bg = children.next();
                place(&mut node, m, flip)?;
                m = Matrix::scale(uniform_scale(m));
            } else {
                node.kind = NodeKind::Group { children: vec![] };
                if similarity(m) {
                    // A unit box supplies a stable pivot until group normalization.
                    node.width = 1.;
                    node.height = 1.;
                    place(&mut node, m, flip)?;
                    m = Matrix::scale(uniform_scale(m));
                }
            }
            let b = bounds(&node);
            apply(n, &mut node, b, self.warnings, &self.ids)?;
            node.fills.clear();
            node.stroke = None;
            if let Some(background) = bg {
                self.paints(background, &mut node)?;
            }
            let index = self.push(parent, node);
            for child in children {
                if child.attribute("data-kyan-children") == Some("true") {
                    for grandchild in child.children().filter(Xml::is_element) {
                        self.visit(grandchild, Some(index), m, instance)?;
                    }
                } else {
                    self.visit(child, Some(index), m, instance)?;
                }
            }
            if self.nodes.len() == index + 1
                && matches!(self.nodes[index].1.kind, NodeKind::Group { .. })
            {
                self.nodes.pop();
            }
            return Ok(());
        }
        let source = if wrapped {
            n.first_element_child()
                .and_then(|e| self.target(e))
                .ok_or_else(|| DispatchError::invalid("svg.use", "missing shape"))?
        } else {
            n
        };
        let mut node = match shape(source) {
            Ok(node) => node,
            Err(e) if self.skip => {
                self.warn(n, &e.message);
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        node.name = name;
        let b = bounds(&node);
        apply(source, &mut node, b, self.warnings, &self.ids)?;
        if wrapped {
            apply(n, &mut node, b, self.warnings, &self.ids)?;
            self.paints(n, &mut node)?;
        } else if let Some(u) = instance {
            let mut paint = NodeInit::default();
            apply(u, &mut paint, b, self.warnings, &self.ids)?;
            if property(n, "fill").is_none() {
                node.fills = paint.fills
            }
            if property(n, "stroke").is_none() {
                node.stroke = paint.stroke
            }
            node.opacity *= paint.opacity;
        }
        if node.width <= 0. || node.height <= 0. || m.determinant() == 0. {
            self.warn(n, "Omitted empty shape");
            return Ok(());
        }
        if similarity(m) {
            place(&mut node, m, flip)?;
        } else if matches!(node.kind, NodeKind::Text { .. }) {
            self.warn(
                n,
                "Text skew or nonuniform scale approximated by uniform scaling",
            );
            place(&mut node, m, flip)?;
        } else {
            let (curve, rule) = match &node.kind {
                NodeKind::Path { path, fill_rule } => (crate::path::parse(path)?, *fill_rule),
                _ => (crate::path::outline(&node)?, FillRule::NonZero),
            };
            let curve = m * Matrix::translate((node.x, node.y)) * curve;
            path_shape(&mut node, curve, rule)?;
            if node.stroke.is_some() {
                self.warn(
                    n,
                    "Stroke width retained after baking nonuniform transformation",
                )
            }
        }
        self.push(parent, node);
        Ok(())
    }

    fn paints(&mut self, n: Xml<'a, 'i>, node: &mut NodeInit) -> ResultOf<()> {
        node.fills.clear();
        let b = Bounds::new(0., 0., node.width, node.height);
        let mut layer = NodeInit::default();
        if n.has_tag_name("g") {
            for child in n.children().filter(Xml::is_element) {
                if child.attribute("data-kyan-stroke-overlay") == Some("true") {
                    continue;
                }
                apply(child, &mut layer, b, self.warnings, &self.ids)?;
                node.fills.append(&mut layer.fills);
            }
        } else {
            apply(n, &mut layer, b, self.warnings, &self.ids)?;
            node.fills = layer.fills;
        }
        node.stroke = layer.stroke;
        Ok(())
    }
}

fn uniform_scale(m: Matrix) -> f64 {
    let [a, b, ..] = m.as_coeffs();
    a.hypot(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(xml: &str) -> Nodes {
        let doc = roxmltree::Document::parse(xml).unwrap();
        let mut warnings = vec![];
        super::super::security::check(&doc, &mut warnings).unwrap();
        parse(doc.root_element(), false, &mut warnings).unwrap()
    }

    #[test]
    fn maximum_nesting_is_accepted() {
        let xml = format!(
            "<svg>{}<circle r='1'/>{}</svg>",
            "<g>".repeat(46),
            "</g>".repeat(46)
        );
        assert_eq!(read(&xml).len(), 48);
    }

    #[test]
    fn viewport_and_local_use_keep_editable_geometry() {
        let nodes = read(
            r##"<svg width="200" height="100" viewBox="10 20 100 50">
            <defs><rect id="tile" width="25%" height="10" rx="2"/></defs>
            <use href="#tile" x="15" y="25" fill="red"/>
            <line x1="10" y1="20" x2="60" y2="20" stroke="blue"/>
            <polyline points="10,20 30,40 40,20"/>
            <polygon points="10,20 30,40 40,20"/>
        </svg>"##,
        );
        let tile = &nodes[1].1;
        assert_eq!(
            (tile.x, tile.y, tile.width, tile.height),
            (10., 10., 50., 20.)
        );
        assert_eq!(tile.corner_radius, [4.; 4]);
        assert_eq!(
            tile.fills,
            vec![Paint::Solid {
                color: "#ff0000ff".into()
            }]
        );
        assert_eq!(nodes[2].1.width, 100.);
        for (index, closed) in [(2, false), (3, false), (4, true)] {
            let NodeKind::Path { path, .. } = &nodes[index].1.kind else {
                panic!()
            };
            assert_eq!(path.ends_with('Z'), closed);
        }
    }

    #[test]
    fn transformed_clip_and_baked_shape_share_coordinates() {
        let nodes = read(
            r##"<svg><defs><clipPath id="c" transform="translate(3 4)">
            <rect x="1" y="2" width="20" height="20"/></clipPath></defs>
            <g clip-path="url(#c)"><rect x="4" y="6" width="10" height="10" transform="scale(2 1)"/></g>
        </svg>"##,
        );
        let clip = &nodes[1].1;
        assert!(matches!(
            clip.kind,
            NodeKind::Frame {
                clip_content: true,
                ..
            }
        ));
        assert_eq!((clip.x, clip.y), (4., 6.));
        assert_eq!(nodes[2].0, Some(1));
        assert_eq!(nodes[3].0, Some(2));
        let shape = &nodes[3].1;
        assert!(matches!(shape.kind, NodeKind::Path { .. }));
        assert_eq!((shape.width, shape.height), (20., 10.));
        assert_eq!((nodes[2].1.x + shape.x, nodes[2].1.y + shape.y), (4., 0.));
    }
}
