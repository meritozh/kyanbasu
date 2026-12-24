//! Layout works in local coordinates. Axis 0 is width/x, axis 1 is height/y.
use crate::*;

fn mode(n: &Node, axis: usize) -> SizingMode {
    [n.layout_sizing.horizontal, n.layout_sizing.vertical][axis]
}

pub(crate) fn bound(n: &Node, axis: usize, value: f64) -> f64 {
    let (min, max) = [(n.min_width, n.max_width), (n.min_height, n.max_height)][axis];
    value
        .max(min.unwrap_or(0.))
        .min(max.unwrap_or(f64::INFINITY))
        .max(0.01)
}

fn size(n: &Node) -> [f64; 2] {
    [n.width, n.height]
}

fn resize(doc: &mut Document, id: &str, mut dims: [f64; 2]) -> bool {
    let n = &doc.nodes[id];
    for a in 0..2 {
        dims[a] = bound(n, a, dims[a]);
    }
    if (n.width - dims[0]).abs() < 1e-9 && (n.height - dims[1]).abs() < 1e-9 {
        return false;
    }
    let rev = n.rev;
    let props = &mut doc.edit(id, rev).props;
    if let NodeKind::Path { path, .. } = &mut props.kind
        && let Ok(curve) = crate::path::parse(path)
    {
        let bounds = kurbo::Shape::bounding_box(&curve);
        let sx = if bounds.width() == 0. {
            1.
        } else {
            dims[0] / props.width
        };
        let sy = if bounds.height() == 0. {
            1.
        } else {
            dims[1] / props.height
        };
        if sx != 1. || sy != 1. {
            *path = (kurbo::Affine::scale_non_uniform(sx, sy) * curve).to_svg();
        }
    }
    [props.width, props.height] = dims;
    true
}

pub(crate) fn flow_parent<'a>(doc: &'a Document, n: &Node) -> Option<&'a Node> {
    let parent = doc.get(n.parent.as_deref()?).ok()?;
    (n.layout_positioning == LayoutPositioning::Auto && parent.layout().is_some()).then_some(parent)
}

pub(crate) fn text_axes(n: &Node, sizing: TextSizing) -> [bool; 2] {
    let horizontal = mode(n, 0);
    let vertical = mode(n, 1);
    [
        horizontal == SizingMode::Hug
            || (horizontal == SizingMode::Fixed && sizing == TextSizing::AutoWidth),
        vertical == SizingMode::Hug
            || (vertical == SizingMode::Fixed && sizing != TextSizing::Fixed),
    ]
}

// Pass 0 and constrained remeasurement share the same text service. A fill
// width must wrap even if the original text was intrinsically auto-width.
fn measure_node(doc: &mut Document, id: &str, measure: &mut dyn Measure) -> bool {
    let n = &doc.nodes[id];
    let mut dims = size(n);
    if let NodeKind::Text { sizing, .. } = n.kind {
        let [width, height] = text_axes(n, sizing);
        if width || height {
            let mut probe = (**n).clone();
            probe.props.max_width = None;
            if let NodeKind::Text { sizing, .. } = &mut probe.props.kind {
                *sizing = if width {
                    TextSizing::AutoWidth
                } else {
                    TextSizing::AutoHeight
                };
            }
            probe.props.width = bound(n, 0, n.width);
            if let Some((w, h)) = measure.text_size(&probe) {
                if width {
                    dims[0] = bound(n, 0, w);
                }
                if height {
                    dims[1] = h;
                    if width && dims[0] < w {
                        probe.props.width = dims[0];
                        // The second probe must wrap even when horizontal sizing is Hug.
                        probe.props.max_width = Some(dims[0]);
                        if let NodeKind::Text { sizing, .. } = &mut probe.props.kind {
                            *sizing = TextSizing::AutoHeight;
                        }
                        if let Some((_, wrapped)) = measure.text_size(&probe) {
                            dims[1] = wrapped;
                        }
                    }
                }
            }
        }
    }
    resize(doc, id, dims)
}

pub(crate) fn measure_leaves(doc: &mut Document, measure: &mut dyn Measure) -> bool {
    let ids: Vec<_> = doc
        .nodes
        .iter()
        .filter(|(_, n)| {
            matches!(n.kind, NodeKind::Text { .. })
                || n.min_width.is_some()
                || n.max_width.is_some()
                || n.min_height.is_some()
                || n.max_height.is_some()
        })
        .map(|(id, _)| id.clone())
        .collect();
    let mut changed = false;
    for id in ids {
        changed |= measure_node(doc, &id, measure);
    }
    changed
}

pub(crate) fn extent(n: &Node, axis: usize) -> f64 {
    let (s, c) = n.rotation.to_radians().sin_cos();
    size(n)[axis] * c.abs() + size(n)[1 - axis] * s.abs()
}

fn fills(parent: &Node, n: &Node, a: usize) -> bool {
    mode(parent, a) != SizingMode::Hug && mode(n, a) == SizingMode::Fill
}

pub(crate) fn intrinsic_size(doc: &Document, n: &Node, intrinsic: [f64; 2]) -> [f64; 2] {
    let parent = n.parent.as_ref().map(|id| &doc.nodes[id]);
    std::array::from_fn(|axis| {
        if n.visible
            && n.layout_positioning == LayoutPositioning::Auto
            && parent.is_some_and(|p| p.layout().is_some() && fills(p, n, axis))
        {
            size(n)[axis]
        } else {
            bound(n, axis, intrinsic[axis])
        }
    })
}

// Solve for an equal share after reserving fixed items. Freeze saturated
// children and redistribute the remaining space among the others.
fn distribute(doc: &mut Document, parent: &str, line: &[NodeId], a: usize, space: f64) -> bool {
    let mut left = space;
    let mut pending = vec![];
    for id in line {
        let n = &doc.nodes[id];
        if fills(&doc.nodes[parent], n, a) {
            pending.push(id);
        } else {
            left -= extent(n, a);
        }
    }
    let mut changed = false;
    while !pending.is_empty() {
        let share = left / pending.len() as f64;
        let delta: f64 = pending
            .iter()
            .map(|id| bound(&doc.nodes[*id], a, share) - share)
            .sum();
        pending.retain(|id| {
            let n = &doc.nodes[*id];
            let value = bound(n, a, share);
            if (delta > 1e-9 && value <= share) || (delta < -1e-9 && value >= share) {
                return true;
            }
            let mut dims = size(n);
            dims[a] = value;
            left -= value;
            changed |= resize(doc, id, dims);
            false
        });
    }
    changed
}

fn frame(doc: &mut Document, id: &str, measure: &mut dyn Measure, arrange: bool) -> bool {
    let parent = doc.nodes[id].clone();
    let l = parent.layout().unwrap();
    let a = usize::from(l.direction == LayoutDirection::Vertical);
    let b = 1 - a;
    let [top, right, bottom, left] = l.padding;
    let start = [left, top];
    let padding = [left + right, top + bottom];
    let inner = |axis: usize| (size(&parent)[axis] - padding[axis]).max(0.);
    let limit = if mode(&parent, a) == SizingMode::Hug {
        [parent.max_width, parent.max_height][a].unwrap_or(f64::INFINITY) - padding[a]
    } else {
        inner(a)
    };
    let mut lines: Vec<Vec<NodeId>> = vec![];
    let mut used = 0.;
    let mut changed = false;
    for child in parent.kind.children() {
        let n = &doc.nodes[child];
        if !n.visible || n.layout_positioning == LayoutPositioning::Absolute {
            continue;
        }
        if arrange && fills(&parent, n, b) && !l.wrap {
            let mut dims = size(n);
            dims[b] = inner(b);
            changed |= resize(doc, child, dims);
            changed |= measure_node(doc, child, measure);
        }
        let n = &doc.nodes[child];
        let basis = if fills(&parent, n, a) {
            bound(n, a, 0.)
        } else {
            extent(n, a)
        };
        if lines.is_empty() || (l.wrap && used + l.gap + basis > limit) {
            lines.push(vec![]);
            used = 0.;
        }
        let line = lines.last_mut().unwrap();
        if !line.is_empty() {
            used += l.gap;
        }
        line.push(child.clone());
        used += basis;
    }
    let mut primary: f64 = 0.;
    let mut cross = 0.;
    for (i, line) in lines.iter().enumerate() {
        let gaps = (line.len() - 1) as f64;
        if arrange && mode(&parent, a) != SizingMode::Hug {
            changed |= distribute(doc, id, line, a, inner(a) - l.gap * gaps);
            for child in line {
                if mode(&doc.nodes[child], a) == SizingMode::Fill {
                    changed |= measure_node(doc, child, measure);
                }
            }
        }
        let length = line.iter().map(|k| extent(&doc.nodes[k], a)).sum::<f64>() + l.gap * gaps;
        let mut thickness = line
            .iter()
            .map(|k| extent(&doc.nodes[k], b))
            .fold(0., f64::max);
        if !l.wrap && mode(&parent, b) != SizingMode::Hug {
            thickness = inner(b);
        }
        primary = primary.max(length);
        if i > 0 {
            cross += l.counter_gap;
        }
        if arrange {
            let free = (inner(a) - length).max(0.);
            let mut cursor = start[a]
                + match l.primary_align {
                    PrimaryAlign::Center => free / 2.,
                    PrimaryAlign::End => free,
                    _ => 0.,
                };
            let gap = l.gap
                + if l.primary_align == PrimaryAlign::SpaceBetween && gaps > 0. {
                    free / gaps
                } else {
                    0.
                };
            for child in line {
                let n = &doc.nodes[child];
                if l.wrap && fills(&parent, n, b) {
                    let mut dims = size(n);
                    dims[b] = thickness;
                    changed |= resize(doc, child, dims);
                    changed |= measure_node(doc, child, measure);
                }
                let n = &doc.nodes[child];
                let mut pos = [0.; 2];
                pos[a] = cursor + (extent(n, a) - size(n)[a]) / 2.;
                let offset = match l.counter_align {
                    CounterAlign::Start => 0.,
                    CounterAlign::Center => 0.5,
                    CounterAlign::End => 1.,
                };
                pos[b] = start[b]
                    + cross
                    + offset * (thickness - extent(n, b))
                    + (extent(n, b) - size(n)[b]) / 2.;
                cursor += extent(n, a) + gap;
                if (n.x - pos[0]).abs() > 1e-9 || (n.y - pos[1]).abs() > 1e-9 {
                    let props = &mut doc.edit(child, n.rev).props;
                    [props.x, props.y] = pos;
                    changed = true;
                }
            }
        }
        cross += thickness;
    }
    if !arrange {
        let mut dims = size(&parent);
        if mode(&parent, a) == SizingMode::Hug {
            dims[a] = primary + padding[a];
        }
        if mode(&parent, b) == SizingMode::Hug {
            dims[b] = cross + padding[b];
        }
        changed |= resize(doc, id, dims);
    }
    changed
}

pub(crate) fn run(doc: &mut Document, measure: &mut dyn Measure) -> bool {
    let mut frames: Vec<_> = doc
        .nodes
        .iter()
        .filter(|(_, n)| n.layout().is_some())
        .map(|(id, _)| id.clone())
        .collect();
    if frames.is_empty() {
        return false;
    }
    frames.sort_by_cached_key(|id| doc.depth(id));
    let mut changed = false;
    // Each constraint wave can carry a wrapped height back up a hug chain.
    for _ in 0..doc.depth(frames.last().unwrap()) + 3 {
        let mut dirty = false;
        for id in frames.iter().rev() {
            dirty |= frame(doc, id, measure, false);
        }
        for id in &frames {
            dirty |= frame(doc, id, measure, true);
        }
        if !dirty {
            break;
        }
        changed = true;
    }
    changed
}

#[cfg(test)]
mod tests;
