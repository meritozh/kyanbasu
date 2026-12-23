use crate::{Affine, DispatchError, FillRule, NodeInit, NodeKind, Paint, Point, ResultOf, require};
use kurbo::{BezPath, ParamCurveNearest, PathEl, Shape};

pub(crate) fn parse(data: &str) -> ResultOf<BezPath> {
    // kurbo can otherwise stop at unexpected punctuation and accept a prefix.
    require(
        data.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || b.is_ascii_whitespace()
                || matches!(b, b',' | b'.' | b'-' | b'+')
        }),
        "path",
    )?;
    let path =
        BezPath::from_svg(data).map_err(|e| DispatchError::invalid("path", e.to_string()))?;
    require(path.is_finite(), "path")?;
    let bounds = path.bounding_box();
    require(
        path.segments().any(|segment| {
            let r = segment.bounding_box();
            r.width() > 0. || r.height() > 0.
        }) && [bounds.width(), bounds.height()]
            .iter()
            .all(|&v| (v as f32).is_finite()),
        "path",
    )?;
    Ok(path)
}

pub(crate) fn refit(node: &NodeInit) -> Option<NodeInit> {
    let NodeKind::Path { path, fill_rule } = &node.kind else {
        return None;
    };
    // Ingress validates geometry. Leave invalid input for document validation.
    let curve = parse(path).ok()?;
    let b = curve.bounding_box();
    // Keep a positive selection box even for horizontal and vertical lines.
    let width = b.width().max(0.01);
    let height = b.height().max(0.01);
    let fitted = b.x0.abs() <= 1e-9
        && b.y0.abs() <= 1e-9
        && (width - node.width).abs() <= 1e-9
        && (height - node.height).abs() <= 1e-9;
    let canonical = if fitted {
        curve.to_svg()
    } else {
        (kurbo::Affine::translate((-b.x0, -b.y0)) * curve).to_svg()
    };
    if fitted && canonical == *path {
        return None;
    }
    let mut props = node.clone();
    props.kind = NodeKind::Path {
        path: canonical,
        fill_rule: *fill_rule,
    };
    if !fitted {
        // Map the new box centre through the old transform before changing the pivot.
        let centre = Affine::rotate_deg(node.rotation).apply(Point {
            x: b.x0 + (width - node.width) / 2.,
            y: b.y0 + (height - node.height) / 2.,
        });
        props.x += centre.x + (node.width - width) / 2.;
        props.y += centre.y + (node.height - height) / 2.;
        props.width = width;
        props.height = height;
    }
    Some(props)
}

fn visible(paint: &Paint) -> bool {
    match paint {
        Paint::Solid { color } => !color.ends_with("00"),
        Paint::LinearGradient { stops, .. } => stops.iter().any(|s| !s.color.ends_with("00")),
    }
}

pub(crate) fn hit(node: &NodeInit, data: &str, rule: FillRule, local: Point, zoom: f64) -> bool {
    let Ok(path) = BezPath::from_svg(data) else {
        return false;
    };
    let point = kurbo::Point::new(local.x, local.y);
    if let Some(s) = &node.stroke
        && s.width > 0.
        && visible(&s.paint)
    {
        let radius = f64::from(s.width) / 2. + 3. / zoom;
        if path
            .segments()
            .any(|seg| seg.nearest(point, 1e-6).distance_sq <= radius * radius)
        {
            return true;
        }
    }
    if !node.fills.iter().any(visible) {
        return false;
    }
    // SVG implicitly closes open contours for fill only.
    let mut fill = BezPath::new();
    let mut open = false;
    for el in path.iter() {
        if matches!(el, PathEl::MoveTo(_)) && open {
            fill.close_path();
        }
        fill.push(el);
        open = !matches!(el, PathEl::ClosePath);
    }
    if open {
        fill.close_path();
    }
    let winding = fill.winding(point);
    match rule {
        FillRule::NonZero => winding != 0,
        FillRule::EvenOdd => winding % 2 != 0,
    }
}
