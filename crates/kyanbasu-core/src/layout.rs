//! Layout works in local coordinates. Axis 0 is width/x, axis 1 is height/y.
use crate::*;

fn mode(n: &Node, axis: usize) -> SizingMode {
    [n.layout_sizing.horizontal, n.layout_sizing.vertical][axis]
}

pub(crate) fn bound(n: &NodeInit, axis: usize, value: f64) -> f64 {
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
    resize_props(&mut doc.edit(id, rev).props, dims);
    true
}

pub(crate) fn resize_props(props: &mut NodeInit, dims: [f64; 2]) {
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

pub(crate) fn measure_leaves(
    doc: &mut Document,
    ids: &[NodeId],
    measure: &mut dyn Measure,
) -> bool {
    let mut changed = false;
    for id in ids {
        let n = &doc.nodes[id];
        if matches!(n.kind, NodeKind::Text { .. })
            || n.min_width.is_some()
            || n.max_width.is_some()
            || n.min_height.is_some()
            || n.max_height.is_some()
        {
            changed |= measure_node(doc, id, measure);
        }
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

// A frame is a shallow Taffy tree. Nested frames participate as measured boxes
// in the existing bottom-up Hug / top-down Fill waves. Absolute and invisible
// nodes retain their document coordinates outside the flow.
use taffy::prelude::{
    AlignContent, AlignItems, AlignmentSafety, FlexDirection, FlexWrap, Layout, NodeId as Key,
    Size, Style, auto, length,
};
use taffy::tree::{LayoutInput, LayoutOutput, RunMode};

struct Item<'a> {
    node: &'a Node,
    style: Style,
}

struct Frame<'a> {
    style: Style,
    items: Vec<Item<'a>>,
    layouts: Vec<Layout>,
    measure: &'a mut dyn Measure,
}

// Children use dense indices, the frame itself is at items.len().
impl taffy::TraversePartialTree for Frame<'_> {
    type ChildIter<'a>
        = std::iter::Map<std::ops::Range<usize>, fn(usize) -> Key>
    where
        Self: 'a;
    fn child_ids(&self, id: Key) -> Self::ChildIter<'_> {
        (0..self.child_count(id)).map(Key::from)
    }
    fn child_count(&self, id: Key) -> usize {
        if usize::from(id) == self.items.len() {
            self.items.len()
        } else {
            0
        }
    }
    fn get_child_id(&self, _: Key, index: usize) -> Key {
        Key::from(index)
    }
}

impl taffy::LayoutPartialTree for Frame<'_> {
    type CustomIdent = String;
    type CoreContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;
    fn get_core_container_style(&self, id: Key) -> &Style {
        self.items
            .get(usize::from(id))
            .map_or(&self.style, |item| &item.style)
    }
    fn set_unrounded_layout(&mut self, id: Key, layout: &Layout) {
        self.layouts[usize::from(id)] = *layout;
    }
    fn compute_child_layout(&mut self, id: Key, input: LayoutInput) -> LayoutOutput {
        let item = &self.items[usize::from(id)];
        let n = item.node;
        taffy::compute_leaf_layout(
            input,
            &item.style,
            |_, _| 0.,
            |known, _| {
                let mut result = Size {
                    width: extent(n, 0) as f32,
                    height: extent(n, 1) as f32,
                };
                if let NodeKind::Text { sizing, .. } = n.kind
                    && text_axes(n, sizing)[1]
                    && n.rotation == 0.
                    && let Some(w) = known.width
                {
                    let mut probe = n.clone();
                    probe.props.width = bound(n, 0, w as f64);
                    probe.props.max_width = Some(probe.width);
                    if let NodeKind::Text { sizing, .. } = &mut probe.props.kind {
                        *sizing = TextSizing::AutoHeight;
                    }
                    if let Some((_, h)) = self.measure.text_size(&probe) {
                        result.height = bound(n, 1, h) as f32;
                    }
                }
                result
            },
        )
    }
}

impl taffy::LayoutFlexboxContainer for Frame<'_> {
    type FlexboxContainerStyle<'a>
        = &'a Style
    where
        Self: 'a;
    type FlexboxItemStyle<'a>
        = &'a Style
    where
        Self: 'a;
    fn get_flexbox_container_style(&self, _: Key) -> &Style {
        &self.style
    }
    fn get_flexbox_child_style(&self, id: Key) -> &Style {
        &self.items[usize::from(id)].style
    }
}

fn axes<T>(f: impl Fn(usize) -> T) -> Size<T> {
    Size {
        width: f(0),
        height: f(1),
    }
}

fn frame(doc: &mut Document, id: &str, measure: &mut dyn Measure, arrange: bool) -> bool {
    let parent = doc.nodes[id].clone();
    let l = parent.layout().unwrap();
    let a = usize::from(l.direction == LayoutDirection::Vertical);
    let b = 1 - a;
    if !arrange && mode(&parent, 0) != SizingMode::Hug && mode(&parent, 1) != SizingMode::Hug {
        return false;
    }
    let cross_space = size(&parent)[b] - l.padding[a] - l.padding[a + 2];
    let [top, right, bottom, left] = l.padding.map(|v| length(v as f32));
    let hug = |i| mode(&parent, i) == SizingMode::Hug;
    let style = Style {
        display: taffy::Display::Flex,
        flex_direction: if a == 0 {
            FlexDirection::Row
        } else {
            FlexDirection::Column
        },
        flex_wrap: if l.wrap {
            FlexWrap::Wrap
        } else {
            FlexWrap::NoWrap
        },
        padding: taffy::Rect {
            top,
            right,
            bottom,
            left,
        },
        gap: axes(|i| length(if i == a { l.gap } else { l.counter_gap } as f32)),
        size: axes(|i| {
            if hug(i) && !arrange {
                auto()
            } else {
                length(size(&parent)[i] as f32)
            }
        }),
        min_size: axes(|i| length(bound(&parent, i, 0.) as f32)),
        max_size: axes(|i| {
            [parent.max_width, parent.max_height][i].map_or_else(auto, |v| length(v as f32))
        }),
        justify_content: match l.primary_align {
            PrimaryAlign::Start => AlignContent::START,
            PrimaryAlign::Center => AlignContent::CENTER,
            PrimaryAlign::End => AlignContent::END,
            PrimaryAlign::SpaceBetween => AlignContent::SPACE_BETWEEN,
        }
        .with_safety(AlignmentSafety::Safe),
        align_items: match l.counter_align {
            CounterAlign::Start => AlignItems::START,
            CounterAlign::Center => AlignItems::CENTER,
            CounterAlign::End => AlignItems::END,
        },
        align_content: AlignContent::START,
        ..Default::default()
    };
    let mut tree = Frame {
        style,
        items: vec![],
        layouts: vec![],
        measure,
    };
    let mut children = vec![];
    for child in parent.kind.children() {
        let n = &doc.nodes[child];
        if !n.visible || n.layout_positioning == LayoutPositioning::Absolute {
            continue;
        }
        children.push(child);
        let fill = |i| fills(&parent, n, i);
        let reflow = matches!(n.kind, NodeKind::Text { sizing, .. } if text_axes(n, sizing)[1])
            && fill(0)
            && n.rotation == 0.;
        let style = Style {
            flex_shrink: 0.,
            flex_grow: if fill(a) { 1. } else { 0. },
            flex_basis: if fill(a) { length(0.) } else { auto() },
            align_self: (l.wrap && fill(b)).then_some(AlignItems::STRETCH),
            size: axes(|i| {
                // A capped cross Fill still follows counter alignment. CSS
                // stretch would pin a max-constrained item to the start.
                if i == b && fill(b) && !l.wrap {
                    length(bound(n, b, cross_space) as f32)
                } else if fill(i) || (i == 1 && reflow) {
                    auto()
                } else {
                    length(extent(n, i) as f32)
                }
            }),
            min_size: axes(|i| length(if fill(i) { bound(n, i, 0.) as f32 } else { 0. })),
            max_size: axes(|i| {
                if fill(i) {
                    [n.max_width, n.max_height][i].map_or_else(auto, |v| length(v as f32))
                } else {
                    auto()
                }
            }),
            ..Default::default()
        };
        tree.items.push(Item { node: n, style });
    }
    tree.layouts.resize(children.len(), Layout::default());
    let root = Key::from(tree.items.len());
    let result = taffy::compute_flexbox_layout(
        &mut tree,
        root,
        LayoutInput {
            run_mode: RunMode::PerformLayout,
            ..LayoutInput::HIDDEN
        },
    );
    if !arrange {
        let mut dims = size(&parent);
        for (i, v) in [result.size.width, result.size.height]
            .into_iter()
            .enumerate()
        {
            if hug(i) {
                dims[i] = v as f64;
            }
        }
        return resize(doc, id, dims);
    }
    let mut changed = false;
    for (child, layout) in children.into_iter().zip(tree.layouts) {
        let n = &doc.nodes[child];
        let mut dims = size(n);
        for (i, v) in [layout.size.width, layout.size.height]
            .into_iter()
            .enumerate()
        {
            if fills(&parent, n, i) {
                dims[i] = v as f64;
            }
        }
        if dims != size(n) {
            changed |= resize(doc, child, dims);
            changed |= measure_node(doc, child, measure);
        }
        let n = &doc.nodes[child];
        let mut pos = [layout.location.x as f64, layout.location.y as f64];
        for i in 0..2 {
            pos[i] += (extent(n, i) - size(n)[i]) / 2.;
        }
        if (n.x - pos[0]).abs() > 1e-9 || (n.y - pos[1]).abs() > 1e-9 {
            let props = &mut doc.edit(child, n.rev).props;
            [props.x, props.y] = pos;
            changed = true;
        }
    }
    changed
}

pub(crate) fn run(doc: &mut Document, ids: &[NodeId], measure: &mut dyn Measure) -> bool {
    let mut frames: Vec<_> = ids
        .iter()
        .filter(|id| doc.nodes.get(*id).is_some_and(|n| n.layout().is_some()))
        .cloned()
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
