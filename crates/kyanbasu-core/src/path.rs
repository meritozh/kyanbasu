use crate::{Affine, DispatchError, FillRule, NodeInit, NodeKind, Paint, Point, ResultOf, require};
use crate::{BooleanOp, PathOp};
use kurbo::Point as KPoint;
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

pub(crate) fn refit(doc: &crate::Document, node: &crate::Node) -> Option<NodeInit> {
    let NodeKind::Path { path, fill_rule } = &node.kind else {
        return None;
    };
    // Ingress validates geometry. Leave invalid input for document validation.
    let curve = parse(path).ok()?;
    let b = curve.bounding_box();
    // A line cannot encode its allocated thickness in its curve.
    let mut width = b.width().max(0.01);
    let mut height = b.height().max(0.01);
    if b.width() == 0. || b.height() == 0. {
        let allocated = crate::layout::intrinsic_size(doc, node, [width, height]);
        if b.width() == 0. {
            width = allocated[0];
        }
        if b.height() == 0. {
            height = allocated[1];
        }
    }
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
    let mut props = node.props.clone();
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
        Paint::Image { opacity, .. } => *opacity > 0.,
        Paint::Solid { color } => !color.ends_with("00"),
        Paint::LinearGradient { stops, .. } | Paint::RadialGradient { stops, .. } => stops.iter().any(|s| !s.color.ends_with("00")),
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
    let fill = closed_contours(&path);
    let winding = fill.winding(point);
    match rule {
        FillRule::NonZero => winding != 0,
        FillRule::EvenOdd => winding % 2 != 0,
    }
}

fn closed_contours(path: &BezPath) -> BezPath {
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
    fill
}

#[derive(Default)]
pub(crate) struct Subpath {
    pub anchors: Vec<Anchor>,
    closed: bool,
}

#[derive(Default)]
pub(crate) struct Anchor {
    pub point: KPoint,
    pub incoming: Option<KPoint>,
    pub outgoing: Option<KPoint>,
}

impl Anchor {
    fn connect(&self, next: &Self, curve: &mut BezPath) {
        if self.outgoing.is_some() || next.incoming.is_some() {
            curve.curve_to(
                self.outgoing.unwrap_or(self.point),
                next.incoming.unwrap_or(next.point),
                next.point,
            );
        } else {
            curve.line_to(next.point);
        }
    }
}

fn invalid_ops() -> DispatchError {
    DispatchError::invalid("ops", "invalid anchor, handle or resulting path")
}

fn local(p: Point) -> ResultOf<KPoint> {
    require((p.x as f32).is_finite() && (p.y as f32).is_finite(), "ops")?;
    Ok(KPoint::new(p.x, p.y))
}

pub(crate) fn parts(data: &str) -> ResultOf<Vec<Subpath>> {
    let mut parts = Vec::<Subpath>::new();
    for el in parse(data)? {
        if let PathEl::MoveTo(point) = el {
            parts.push(Subpath {
                anchors: vec![Anchor {
                    point,
                    ..Default::default()
                }],
                closed: false,
            });
            continue;
        }
        let part = parts.last_mut().ok_or_else(invalid_ops)?;
        let a = &mut part.anchors;
        let prev = a.last_mut().ok_or_else(invalid_ops)?;
        let mut next = Anchor::default();
        match el {
            PathEl::ClosePath => {
                part.closed = true;
                if a.len() > 1 && a[0].point == a.last().unwrap().point {
                    let end = a.pop().unwrap();
                    a[0].incoming = end.incoming;
                }
                continue;
            }
            PathEl::LineTo(p) => next.point = p,
            PathEl::QuadTo(q, p) => {
                prev.outgoing = Some(prev.point.lerp(q, 2. / 3.));
                next.incoming = Some(p.lerp(q, 2. / 3.));
                next.point = p;
            }
            PathEl::CurveTo(c, d, p) => {
                prev.outgoing = Some(c);
                next.incoming = Some(d);
                next.point = p;
            }
            PathEl::MoveTo(_) => unreachable!(),
        }
        require(!part.closed, "ops")?;
        a.push(next);
    }
    Ok(parts)
}

pub(crate) fn edited(data: &str, ops: Vec<PathOp>) -> ResultOf<String> {
    require(!ops.is_empty(), "ops")?;
    let mut parts = parts(data)?;
    for op in ops {
        let subpath = match op {
            PathOp::Move { subpath, .. }
            | PathOp::Insert { subpath, .. }
            | PathOp::Delete { subpath, .. }
            | PathOp::SetHandles { subpath, .. }
            | PathOp::Close { subpath } => subpath,
        };
        let part = parts.get_mut(subpath).ok_or_else(invalid_ops)?;
        let a = &mut part.anchors;
        match op {
            PathOp::Insert { index, point, .. } => {
                require(index <= a.len(), "ops")?;
                a.insert(
                    index,
                    Anchor {
                        point: local(point)?,
                        ..Default::default()
                    },
                );
            }
            PathOp::Move { index, point, .. } => {
                let anchor = a.get_mut(index).ok_or_else(invalid_ops)?;
                let p = local(point)?;
                let delta = p - anchor.point;
                anchor.point = p;
                for handle in [&mut anchor.incoming, &mut anchor.outgoing]
                    .into_iter()
                    .flatten()
                {
                    *handle += delta;
                }
            }
            PathOp::SetHandles {
                index,
                incoming,
                outgoing,
                ..
            } => {
                require(
                    part.closed
                        || ((index != 0 || incoming.is_none())
                            && (index < a.len().saturating_sub(1) || outgoing.is_none())),
                    "ops",
                )?;
                let anchor = a.get_mut(index).ok_or_else(invalid_ops)?;
                anchor.incoming = incoming.map(local).transpose()?;
                anchor.outgoing = outgoing.map(local).transpose()?;
            }
            PathOp::Delete { index, .. } => {
                require(index < a.len(), "ops")?;
                a.remove(index);
            }
            PathOp::Close { .. } => part.closed = true,
        }
    }
    let mut curve = BezPath::new();
    for part in parts {
        let a = part.anchors;
        require(!a.is_empty(), "ops")?;
        curve.move_to(a[0].point);
        for pair in a.windows(2) {
            pair[0].connect(&pair[1], &mut curve);
        }
        if part.closed {
            let last = a.last().unwrap();
            if last.outgoing.is_some() || a[0].incoming.is_some() {
                last.connect(&a[0], &mut curve);
            }
            curve.close_path();
        }
    }
    let svg = curve.to_svg();
    parse(&svg).map_err(|_| invalid_ops())?;
    Ok(svg)
}

/// Local outline for filling or boolean operations. Open path contours are closed.
pub fn outline(n: &NodeInit) -> ResultOf<BezPath> {
    let rect = kurbo::Rect::new(0., 0., n.width, n.height);
    Ok(match &n.kind {
        NodeKind::Rectangle | NodeKind::Frame { .. } => {
            let [tl, tr, br, bl] = n.corner_radius.map(f64::from);
            if n.corner_radius == [0.; 4] {
                rect.to_path(0.01)
            } else {
                kurbo::RoundedRect::from_rect(rect, (tl, tr, br, bl))
                    .to_path(0.01_f64.max(n.width.min(n.height) * 1e-7))
            }
        }
        NodeKind::Ellipse => {
            // Eight cubic arcs on the unit circle keep all four extrema exact.
            let unit = kurbo::Ellipse::from_rect(kurbo::Rect::new(-1., -1., 1., 1.)).to_path(5e-6);
            let mut curve = kurbo::Affine::new([
                n.width / 2.,
                0.,
                0.,
                n.height / 2.,
                n.width / 2.,
                n.height / 2.,
            ]) * unit;
            if let [PathEl::MoveTo(start), .., PathEl::CurveTo(_, _, end)] = curve.elements_mut() {
                *end = *start;
            }
            curve.close_path();
            curve
        }
        NodeKind::Path { path, .. } => closed_contours(&parse(path)?),
        _ => return Err(DispatchError::invalid("boolean", "unsupported operand")),
    })
}

fn boolean_error() -> DispatchError {
    DispatchError::invalid("boolean", "empty, degenerate or unsolvable geometry")
}

pub(crate) fn combine(operands: Vec<(&NodeInit, Affine)>, op: BooleanOp) -> ResultOf<String> {
    use linesweeper::{BinaryOp::*, FillRule as Rule};
    std::panic::catch_unwind(|| {
        let solve = |a: &BezPath, b: &BezPath, rule, op| -> ResultOf<BezPath> {
            let contours = linesweeper::binary_op(a, b, rule, op)
                .map_err(|e| DispatchError::invalid("boolean", e.to_string()))?;
            Ok(contours.into_contours().flat_map(|c| c.path).collect())
        };
        // Resolve each operand's own winding rule before mixing contours.
        let mut paths = operands.into_iter().map(|(node, transform)| {
            let p = kurbo::Affine::new(transform.coefficients()) * outline(node)?;
            let rule = match node.kind {
                NodeKind::Path {
                    fill_rule: FillRule::EvenOdd,
                    ..
                } => Rule::EvenOdd,
                _ => Rule::NonZero,
            };
            let p = solve(&p, &BezPath::new(), rule, Union)?;
            require(!p.is_empty(), "boolean")?;
            Ok(p)
        });
        let first = paths.next().ok_or_else(boolean_error)??;
        let result = if op == BooleanOp::Subtract {
            let mut cutters = paths.next().ok_or_else(boolean_error)??;
            for p in paths {
                cutters = solve(&cutters, &p?, Rule::EvenOdd, Union)?;
            }
            require(
                !solve(&first, &cutters, Rule::EvenOdd, Intersection)?.is_empty(),
                "boolean",
            )?;
            solve(&first, &cutters, Rule::EvenOdd, Difference)?
        } else {
            let mut result = first;
            for p in paths {
                let p = p?;
                result = match op {
                    BooleanOp::Union => solve(&result, &p, Rule::EvenOdd, Union)?,
                    BooleanOp::Intersect => solve(&result, &p, Rule::EvenOdd, Intersection)?,
                    BooleanOp::Exclude => solve(&result, &p, Rule::EvenOdd, Xor)?,
                    BooleanOp::Subtract => unreachable!(),
                };
            }
            result
        };
        let svg = result.to_svg();
        parse(&svg).map_err(|_| boolean_error())?;
        Ok(svg)
    })
    .map_err(|_| boolean_error())?
}
