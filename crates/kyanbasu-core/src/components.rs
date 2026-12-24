use crate::*;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    sync::Arc,
};

type Fields = BTreeSet<OverrideField>;
type Overrides = BTreeMap<NodeId, Fields>;

// With no mask collect differences. With a mask overlay just those local fields
// on a fresh source copy. Structural links never participate in overrides.
fn fields(local: &NodeInit, base: &mut NodeInit, mask: Option<&Fields>) -> Fields {
    let mut changed = Fields::new();
    macro_rules! field {
        ($key:ident,$a:expr,$b:expr) => {
            if let Some(mask) = mask {
                if mask.contains(&OverrideField::$key) {
                    *$b = (*$a).clone();
                }
            } else if $a != $b {
                changed.insert(OverrideField::$key);
            }
        };
    }
    macro_rules! common { ($($k:ident:$f:ident),*)=>{$(field!($k,&local.$f,&mut base.$f);)*} }
    if let Some(mask) = mask {
        base.bindings.retain(|target, _| !mask.contains(&target.field()));
        base.bindings.extend(local.bindings.iter()
            .filter(|(target, _)| mask.contains(&target.field()))
            .map(|(target, id)| (target.clone(), id.clone())));
    }
    common!(ModeOverrides:mode_overrides,Name:name,X:x,Y:y,Width:width,Height:height,Rotation:rotation,
    Opacity:opacity,Visible:visible,Locked:locked,Fills:fills,Stroke:stroke,Effects:effects,ExportPresets:export_presets,
    FlipX:flip_x,FlipY:flip_y,Constraints:constraints,BlendMode:blend_mode,LayoutGrids:layout_grids,LayoutSizing:layout_sizing,
    LayoutPositioning:layout_positioning,MinWidth:min_width,MinHeight:min_height,MaxWidth:max_width,MaxHeight:max_height);
    if matches!(base.kind, NodeKind::Rectangle | NodeKind::Frame { .. } | NodeKind::Instance { .. }) {
        common!(CornerRadius:corner_radius);
    }
    macro_rules! variant { ($kind:ident,$($k:ident:$a:ident:$b:ident),*)=>{
        if let (NodeKind::$kind{$($a,)*..},NodeKind::$kind{$($a:$b,)*..})=(&local.kind,&mut base.kind){
            $(field!($k,$a,$b);)*
        }
    }}
    variant!(Text,TextSpans:spans:sp,Italic:italic:it,Underline:underline:u,Strikethrough:strikethrough:st,Content:content:c,FontFamily:font_family:f,FontSize:font_size:s,FontWeight:font_weight:w,LineHeight:line_height:h,LetterSpacing:letter_spacing:l,Align:align:a,Sizing:sizing:z);
    // A content-only override can inherit runs from different text, and
    // vice versa. Keep ranges on graphemes in the projected string.
    if let Some(mask) = mask
        && mask.contains(&OverrideField::Content) != mask.contains(&OverrideField::TextSpans)
        && let NodeKind::Text { content, spans, .. } = &mut base.kind
        && !spans.is_empty()
    {
        rich::project(content, spans);
    }
    variant!(Path,Path:path:p,FillRule:fill_rule:r);
    // A detached nested instance becomes a frame with the same layout fields.
    if let (
        NodeKind::Frame { layout, clip_content, .. } | NodeKind::Instance { layout, clip_content, .. },
        NodeKind::Frame { layout: l, clip_content: c, .. } | NodeKind::Instance { layout: l, clip_content: c, .. },
    ) = (&local.kind, &mut base.kind) {
        field!(Layout, layout, l);
        field!(ClipContent, clip_content, c);
    }
    if let Some(mask) = mask {
        // Keep the local limit. The inherited limit can follow the main again
        // as soon as the two bounds are compatible.
        for (min_key, max_key, min, max) in [
            (OverrideField::MinWidth, OverrideField::MaxWidth, &mut base.min_width, &mut base.max_width),
            (OverrideField::MinHeight, OverrideField::MaxHeight, &mut base.min_height, &mut base.max_height),
        ] {
            if let (Some(lo), Some(hi)) = (*min, *max) && lo > hi {
                match (mask.contains(&min_key), mask.contains(&max_key)) {
                    (true, false) => *max = Some(lo),
                    (false, true) => *min = Some(hi),
                    _ => {}
                }
            }
        }
    }
    if mask.is_some() && base.layout().is_none() && !matches!(base.kind, NodeKind::Text { .. }) {
        let sizing = &mut base.layout_sizing;
        for axis in [&mut sizing.horizontal, &mut sizing.vertical] {
            if *axis == SizingMode::Hug {
                *axis = SizingMode::Fixed;
            }
        }
    }
    changed
}

// A swap replaces the inner definition, not the slot's placement or edits.
pub(crate) fn slot_fields(slot: &Node, outer: Option<&Fields>) -> Fields {
    use OverrideField::*;
    let mut mask = Fields::from([Visible, Rotation, FlipX, FlipY, Constraints,
        LayoutSizing, LayoutPositioning, MinWidth, MinHeight, MaxWidth, MaxHeight]);
    if let NodeKind::Instance { component, overrides, .. } = &slot.kind
        && let Some(authored) = overrides.get(component)
    {
        mask.extend(authored);
    }
    mask.extend(slot.bindings.keys().map(BindTarget::field));
    if let Some(local) = outer {
        mask.extend(local);
    }
    mask
}

impl Document {
    // The outermost materialization owns edits. A repeated inner instance has
    // distinct real ids in the enclosing main, even for the same inner source.
    pub(crate) fn owner(&self, id: &str) -> Option<NodeId> {
        let mut n = self.nodes.get(id)?;
        while n.source.is_some() {
            n = self.nodes.get(n.parent.as_ref()?)?;
            // Swapped children point directly into their selected main.
            if n.swap_slot() && n.source.as_ref().is_some_and(|src|
                self.nodes.get(src).is_some_and(|source| source.source.is_none())) {
                return Some(n.id.clone());
            }
        }
        matches!(n.kind, NodeKind::Instance { .. }).then(|| n.id.clone())
    }
    pub(crate) fn guard_delete(&self, roots: &[NodeId]) -> ResultOf<()> {
        let removed: HashSet<_> = roots.iter().flat_map(|r| self.subtree(r)).collect();
        if removed.iter().any(|key| {
            matches!(
                self.nodes[key].kind,
                NodeKind::Frame {
                    component: Some(_),
                    ..
                }
            )
        }) {
            for n in self.nodes.values() {
                if let NodeKind::Instance { component, .. } = &n.kind
                    && removed.contains(component)
                    && !removed.contains(&n.id)
                {
                    return Err(DispatchError::invalid(
                        "component",
                        format!(
                            "detach or delete instance {} on page {} before deleting {component}",
                            n.id, self.node_page(&n.id).unwrap_or_default()
                        ),
                    ));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn before_command(&self, c: &Command) -> ResultOf<Vec<Arc<Node>>> {
        use Command::*;
        match c {
            PasteNodes { parent, .. }
            | CreateNode { parent, .. }
            | MoveNodes { parent, .. }
            | CreateInstance { parent, .. } => {
                if let Some(p) = parent {
                    require(self.owner(p).is_none(), "instance")?;
                }
            }
            _ => {}
        }
        match c {
            DeleteNodes { ids }
            | BringToFront { ids }
            | BringForward { ids }
            | SendBackward { ids }
            | SendToBack { ids }
            | DuplicateNodes { ids }
            | MoveNodes { ids, .. }
            | GroupNodes { ids, .. }
            | UngroupNodes { ids }
            | FlattenNodes { ids }
            | BooleanNodes { ids, .. }
            | CreateComponent { ids, .. } => {
                let mut tracked = vec![];
                for id in self.top_level(ids)? {
                    let node = &self.nodes[&id];
                    require(node.source.is_none(), "instance")?;
                    if matches!(c, MoveNodes { .. })
                        && matches!(node.kind, NodeKind::Instance { .. })
                    {
                        tracked.push(node.clone());
                    }
                    if matches!(c, UngroupNodes { .. }) {
                        tracked.extend(
                            node.kind
                                .children()
                                .iter()
                                .map(|key| &self.nodes[key])
                                .filter(|n| matches!(n.kind, NodeKind::Instance { .. }))
                                .cloned(),
                        );
                    }
                }
                return Ok(tracked);
            }
            UpdateNode { id, .. }
            | SetLayoutGrids { id, .. }
            | SetExportPresets { id, .. }
            | SetEffects { id, .. }
            | EditPaint { id, .. }
            | EditPath { id, .. }
            | FormatText { id, .. }
            | EditText { id, .. } => {
                if self.owner(id).is_some() {
                    return Ok(vec![self.nodes[id].clone()]);
                }
            }
            FlipNodes { ids, .. } | SetConstraints { ids, .. } | RotateNodes { ids, .. } | AlignNodes { ids, .. } | DistributeNodes { ids, .. } => {
                return Ok(ids
                    .iter()
                    .filter(|id| self.owner(id).is_some())
                    .map(|id| self.nodes[id].clone())
                    .collect());
            }
            _ => {}
        }
        Ok(vec![])
    }
    pub(crate) fn track_fields(&mut self, old: Vec<Arc<Node>>, rev: u64) {
        for n in old {
            let root = self.owner(&n.id).unwrap();
            let mut diff = fields(&self.nodes[&n.id], &mut n.props.clone(), None);
            // Arrange commands can temporarily move flow children before layout runs.
            if root == n.id || layout::flow_parent(self, &self.nodes[&n.id]).is_some() {
                diff.remove(&OverrideField::X);
                diff.remove(&OverrideField::Y);
            }
            if diff.is_empty() {
                continue;
            }
            if let NodeKind::Instance {
                overrides,
                component,
                ..
            } = &mut self.edit(&root, rev).props.kind
            {
                overrides
                    .entry(n.source.clone().unwrap_or_else(|| component.clone()))
                    .or_default()
                    .extend(diff);
            }
        }
    }
    pub(crate) fn create_instance(
        &mut self,
        page: usize,
        component: NodeId,
        parent: Option<NodeId>,
        index: Option<usize>,
        x: f64,
        y: f64,
        id: Option<NodeId>,
        name: Option<String>,
        rev: u64,
        created: &mut Vec<NodeId>,
    ) -> ResultOf<()> {
        self.target(parent.as_deref())?;
        let Some(main) = self.nodes.get(&component).filter(|n| {
            matches!(
                n.kind,
                NodeKind::Frame {
                    component: Some(_),
                    ..
                }
            )
        }) else {
            return Err(DispatchError::invalid("component", "expected a main frame"));
        };
        let mut props = main.props.clone();
        let mut overrides = Overrides::new();
        if let Some(name) = name {
            props.name = name;
            overrides
                .entry(component.clone())
                .or_default()
                .insert(OverrideField::Name);
        }
        props.x = x;
        props.y = y;
        props.kind = NodeKind::Instance {
            prop_values: Default::default(),
            component,
            children: vec![],
            layout: props.layout(),
            clip_content: matches!(
                props.kind,
                NodeKind::Frame {
                    clip_content: true,
                    ..
                }
            ),
            overrides,
        };
        let id = self.allocate(id)?;
        let list = self.siblings(page, parent.as_deref(), rev);
        let i = index.unwrap_or(list.len());
        require(i <= list.len(), "index")?;
        list.insert(i, id.clone());
        self.derived.dirty.nodes.insert(id.clone());
        created.push(id.clone());
        self.nodes.insert(
            id.clone(),
            Arc::new(Node {
                id,
                rev,
                parent,
                props,
            }),
        );
        Ok(())
    }

    pub(crate) fn reset_instances(
        &mut self,
        ids: Vec<NodeId>,
        filter: Option<Vec<OverrideField>>,
        rev: u64,
    ) -> ResultOf<()> {
        self.check_ids(&ids)?;
        require(!ids.is_empty(), "ids")?;
        for id in ids {
            self.ancestry(Some(&id))?;
            let root = self
                .owner(&id)
                .ok_or_else(|| DispatchError::invalid("ids", "expected instance or descendant"))?;
            let keys: HashSet<_> = self
                .subtree(&id)
                .into_iter()
                .filter_map(|i| self.nodes[&i].source.clone())
                .collect();
            if let NodeKind::Instance { overrides, .. } = &mut self.edit(&root, rev).props.kind {
                overrides.retain(|key, set| {
                    if root == id || keys.contains(key) {
                        set.retain(|f| filter.as_ref().is_some_and(|v| !v.contains(f)));
                    }
                    !set.is_empty()
                });
            }
        }
        Ok(())
    }
    pub(crate) fn subtree(&self, id: &str) -> Vec<NodeId> {
        let mut ids = vec![id.to_owned()];
        let mut i = 0;
        while i < ids.len() {
            let n = &self.nodes[&ids[i]];
            ids.extend_from_slice(n.kind.children());
            i += 1;
        }
        ids
    }
    pub(crate) fn detach_instances(&mut self, mut ids: Vec<NodeId>, rev: u64) -> ResultOf<()> {
        self.check_ids(&ids)?;
        require(!ids.is_empty(), "ids")?;
        ids.sort_by_key(|id| self.depth(id));
        for id in ids {
            self.ancestry(Some(&id))?;
            let n = self.nodes[&id].clone();
            let NodeKind::Instance {
                children,
                layout,
                clip_content,
                overrides,
                ..
            } = &n.kind
            else {
                return Err(DispatchError::invalid("ids", "expected instance"));
            };
            require(n.source.is_none(), "instance")?;
            self.edit(&id, rev).props.kind = NodeKind::Frame {
                children: children.clone(),
                layout: *layout,
                clip_content: *clip_content,
                component_set: None,
                component: None,
            };
            let mut pending = children.clone();
            while let Some(child) = pending.pop() {
                let slot = self.nodes[&child].swap_slot();
                self.edit(&child, rev).props.prop_bindings.clear();
                let src = self.edit(&child, rev).props.source.take();
                if let NodeKind::Instance { component, .. } = &self.nodes[&child].kind {
                    if slot {
                        let src = src.as_ref().ok_or_else(|| DispatchError::invalid("instance", "missing slot source"))?;
                        let mask = slot_fields(self.get(src)?, overrides.get(src));
                        if let NodeKind::Instance { component, overrides, .. } =
                            &mut self.edit(&child, rev).props.kind
                        {
                            overrides.entry(component.clone()).or_default().extend(mask);
                        }
                        continue;
                    }
                    let mut extra = Overrides::new();
                    if let Some(mask) = src.as_ref().and_then(|s| overrides.get(s)) {
                        extra.insert(component.clone(), mask.clone());
                    }
                    for key in self.subtree(&child).into_iter().skip(1) {
                        let src = self.nodes[&key].source.as_ref().unwrap();
                        let inner = self.get(src)?.source.clone().ok_or_else(|| {
                            DispatchError::invalid("instance", "missing nested source")
                        })?;
                        if let Some(mask) = overrides.get(src) {
                            extra.insert(inner.clone(), mask.clone());
                        }
                        self.edit(&key, rev).props.source = Some(inner);
                    }
                    if let NodeKind::Instance { overrides, .. } =
                        &mut self.edit(&child, rev).props.kind
                    {
                        for (k, v) in extra {
                            overrides.entry(k).or_default().extend(v);
                        }
                    }
                } else {
                    pending.extend_from_slice(self.nodes[&child].kind.children());
                }
            }
        }
        Ok(())
    }
    // Walk definition edges, never the expanded copies. Reject back edges
    // before allocating any descendants, including on file import.
    pub(crate) fn instance_order(&self) -> ResultOf<Vec<NodeId>> {
        fn visit(
            doc: &Document,
            id: &str,
            active: &mut HashSet<NodeId>,
            done: &mut HashMap<NodeId, usize>,
            edges: &HashMap<NodeId, Vec<NodeId>>,
            order: &mut Vec<NodeId>,
        ) -> ResultOf<usize> {
            if let Some(height) = done.get(id) {
                return Ok(*height);
            }
            require(
                active.insert(id.to_owned()) && active.len() <= 48,
                "component",
            )?;
            let NodeKind::Instance { component, .. } = &doc.nodes[id].kind else {
                unreachable!()
            };
            require(
                doc.nodes.get(component).is_some_and(|n| {
                    matches!(
                        n.kind,
                        NodeKind::Frame {
                            component: Some(_),
                            ..
                        }
                    ) && n.source.is_none()
                }),
                "component",
            )?;
            let mut height = 1;
            let mut stack = vec![component];
            stack.extend(edges.get(id).into_iter().flatten());
            while let Some(key) = stack.pop() {
                let node = &doc.nodes[key];
                if matches!(node.kind, NodeKind::Instance { .. }) {
                    height = height.max(1 + visit(doc, key, active, done, edges, order)?);
                    require(height <= 48, "component")?;
                } else {
                    stack.extend(node.kind.children());
                }
            }
            active.remove(id);
            done.insert(id.to_owned(), height);
            order.push(id.to_owned());
            Ok(height)
        }
        let edges = self.swap_edges()?;
        let mut roots = vec![];
        for n in self.nodes.values() {
            if n.source.is_none() && matches!(n.kind, NodeKind::Instance { .. }) {
                roots.push(&n.id);
            }
        }
        roots.sort();
        let (mut active, mut done, mut order) = Default::default();
        for root in roots {
            visit(self, root, &mut active, &mut done, &edges, &mut order)?;
        }
        Ok(order)
    }

    // Project the synced source once, after the direct parent has settled its
    // overrides. A root instance's children point into the owning Main.
    fn project_constraints(
        &self,
        source: &Node,
        parent: &Node,
        props: &mut NodeInit,
        mask: Option<&Fields>,
    ) {
        use OverrideField::{Height, Path, Width, X, Y};
        if props.constraints == Constraints::default()
            || !matches!(
                parent.kind,
                NodeKind::Frame { .. } | NodeKind::Instance { .. }
            )
            || (parent.layout().is_some()
                && props.layout_positioning != LayoutPositioning::Absolute)
        {
            return;
        }
        let base = &self.nodes[source.parent.as_ref().unwrap()];
        let local = |field| mask.is_some_and(|m| m.contains(&field));
        let (x, w) = constraints::axis(
            props.constraints.horizontal,
            props.x,
            props.width,
            base.width,
            layout::bound(parent, 0, parent.width),
        );
        let (y, h) = constraints::axis(
            props.constraints.vertical,
            props.y,
            props.height,
            base.height,
            layout::bound(parent, 1, parent.height),
        );
        if !local(X) {
            props.x = x;
        }
        if !local(Y) {
            props.y = y;
        }
        let w = if local(Width) {
            props.width
        } else {
            layout::bound(props, 0, w)
        };
        let h = if local(Height) {
            props.height
        } else {
            layout::bound(props, 1, h)
        };
        // Width/height overrides change the allocation, but an inherited SVG
        // is still expressed in the source's coordinate system.
        if matches!(props.kind, NodeKind::Path { .. }) && !local(Path) {
            (props.width, props.height) = (source.width, source.height);
        }
        if (w, h) != (props.width, props.height) && !local(Path) {
            layout::resize_props(props, [w, h]);
        }
    }

    // Cmd intentionally holds geometry that would otherwise be reprojected.
    // Rebuild the mask from gesture start so releasing Cmd removes temporary pins.
    pub(crate) fn constraint_bypass(
        &mut self,
        old: &Node,
        parent: &Node,
        start: Option<&Document>,
        bypass: bool,
        rev: u64,
    ) {
        let key = old.source.as_ref().unwrap();
        let owner = self.owner(&old.id).unwrap();
        let baseline = start
            .and_then(|d| d.nodes.get(&owner))
            .unwrap_or(&self.nodes[&owner]);
        let NodeKind::Instance { overrides, .. } = &baseline.kind else {
            return;
        };
        let mut mask = overrides.get(key).cloned().unwrap_or_default();
        if bypass {
            let source = &self.nodes[key];
            let mut projected = source.props.clone();
            fields(old, &mut projected, Some(&mask));
            self.project_constraints(source, parent, &mut projected, Some(&mask));
            for (field, differs) in [
                (OverrideField::X, old.x != projected.x),
                (OverrideField::Y, old.y != projected.y),
                (OverrideField::Width, old.width != projected.width),
                (OverrideField::Height, old.height != projected.height),
            ] {
                if differs {
                    mask.insert(field);
                }
            }
        }
        if let NodeKind::Instance { overrides, .. } = &self.nodes[&owner].kind
            && overrides
                .get(key)
                .map_or(mask.is_empty(), |current| current == &mask)
        {
            return;
        }
        let NodeKind::Instance { overrides, .. } = &mut self.edit(&owner, rev).props.kind else {
            unreachable!()
        };
        if mask.is_empty() {
            overrides.remove(key);
        } else {
            overrides.insert(key.clone(), mask);
        }
    }

    // In the common property-only case walk the trees in parallel. Only
    // structural changes need a source -> destination map and fresh ids.
    fn matching_tree(
        &self,
        source: &Node,
        copy: &Node,
        leaves: &mut HashMap<NodeId, NodeInit>,
        changed: &mut Vec<(NodeId, NodeId)>,
    ) -> bool {
        let a = source.kind.children();
        let b = copy.kind.children();
        if a.len() != b.len() {
            return false;
        }
        for (key, dst) in a.iter().zip(b) {
            let child = &self.nodes[dst];
            if child.source.as_ref() != Some(key) {
                return false;
            }
            let original = &self.nodes[key];
            if original.source.is_none() && original.swap_slot() {
                changed.push((key.clone(), dst.clone()));
                continue;
            }
            if original.prop_bindings.is_empty() && !original.kind.accepts_child(&NodeKind::Rectangle)
                && child.kind.children().is_empty()
            {
                let expected = if let Some(n) = leaves.get(key) {
                    n
                } else {
                    let mut props = original.props.clone();
                    props.source = Some(key.clone());
                    leaves.entry(key.clone()).or_insert(props)
                };
                if child.props == *expected && child.constraints == Constraints::default() {
                    continue;
                }
            } else if !self.matching_tree(original, child, leaves, changed) {
                return false;
            }
            changed.push((key.clone(), dst.clone()));
        }
        true
    }

    // Each materialized leaf has one source. Starting only at originals makes
    // breadth-first traversal a dependency order, even for repeated instances.
    pub(crate) fn sync_leaves(
        &mut self,
        index: &crate::document_index::DocIndex,
        measure: &mut dyn Measure,
    ) -> Option<bool> {
        let mut reflow = HashSet::new();
        let mut queue: Vec<_> = self.derived.dirty.nodes.iter().cloned().collect();
        let mut i = 0;
        while i < queue.len() {
            let key = &queue[i];
            let n = &self.nodes[key];
            let root = self.tree_root(key);
            let flags = index.root_flags.get(root)?;
            // Reflow may also move siblings that are sources in another main.
            if flags.reflows() {
                if flags.has_component || index.source_to_copies.contains_key(key) {
                    return None;
                }
                reflow.insert(root.to_owned());
            }
            if !n.prop_bindings.is_empty() || (n.source.is_some() && self.derived.dirty.nodes.contains(key))
                || !matches!(
                    n.kind,
                    NodeKind::Rectangle
                        | NodeKind::Ellipse
                        | NodeKind::Text {
                            sizing: TextSizing::Fixed,
                            ..
                        }
                )
                || matches!(n.kind, NodeKind::Text { sizing, .. } if layout::text_axes(n, sizing).contains(&true))
                || n.min_width.is_some()
                || n.max_width.is_some()
                || n.min_height.is_some()
                || n.max_height.is_some()
            {
                return None;
            }
            if let Some(copies) = index.source_to_copies.get(key) {
                queue.extend(copies.iter().cloned());
            }
            i += 1;
        }
        let mut originals = HashMap::new();
        for root in &reflow {
            for id in self.subtree(root) {
                originals.insert(id.clone(), self.nodes[&id].clone());
            }
        }
        let mut changed = false;
        for dst in queue.into_iter().skip(self.derived.dirty.nodes.len()) {
            let old = &self.nodes[&dst];
            let key = old.source.as_ref().unwrap();
            let source = &self.nodes[key];
            let owner = &self.nodes[&self.owner(&dst).unwrap()];
            let NodeKind::Instance { overrides, .. } = &owner.kind else {
                unreachable!()
            };
            let mut props = source.props.clone();
            props.source = Some(key.clone());
            if let Some(mask) = overrides.get(key) {
                fields(old, &mut props, Some(mask));
            }
            let parent = &self.nodes[old.parent.as_ref().unwrap()];
            self.project_constraints(source, parent, &mut props, overrides.get(key));
            if props != old.props {
                let rev = old.rev.max(source.rev).max(owner.rev);
                changed |= !originals.contains_key(&dst);
                self.edit(&dst, rev).props = props;
            }
        }
        if !reflow.is_empty() {
            self.settle(measure);
            changed |= self.restore_originals(originals);
        }
        Some(changed)
    }

    pub(crate) fn sync_instances(&mut self, measure: &mut dyn Measure) -> ResultOf<bool> {
        let order = self.instance_order()?;
        if order.is_empty() && self.variables.variables.is_empty() {
            return Ok(false);
        }
        // Layout may resolve copied intrinsic sizes back to their previous
        // allocated values. Retain the old Arc in that case.
        let mut originals = HashMap::new();
        let mut captured = HashSet::new();
        let mut structural = false;
        let mut pending = false;
        let mut unsettled = HashSet::new();
        let mut leaves = HashMap::new();
        let mut order = order.into_iter().rev().collect::<Vec<_>>();
        while let Some(id) = order.pop() {
            if let NodeKind::Instance { component, .. } = &self.nodes[&id].kind
                && unsettled.contains(component)
            {
                self.resolve_bindings(&mut originals, &mut captured)?;
                self.settle(measure);
                leaves.clear();
                unsettled.clear();
                pending = false;
            }
            let root = self.nodes[&id].clone();
            let NodeKind::Instance {
                component,
                overrides,
                ..
            } = &root.kind
            else {
                unreachable!()
            };
            let nested_swap = root.source.is_some();
            let mut pairs = vec![];
            let stable = self.matching_tree(&self.nodes[component], &root, &mut leaves, &mut pairs);
            let mut links = HashMap::new();
            if stable {
                pairs.push((component.clone(), id.clone()));
                pairs.reverse();
            } else {
                pairs.clear();
                let mut stale = HashMap::new();
                // A swap slot owns its own source namespace. Two slots may
                // reference the same main without sharing descendant IDs.
                let mut pending_children = root.kind.children().to_vec();
                let mut boundaries = HashSet::new();
                while let Some(child) = pending_children.pop() {
                    let src = self.nodes[&child]
                        .source
                        .clone()
                        .ok_or_else(|| DispatchError::invalid("instance", "missing source"))?;
                    let n = &self.nodes[&child];
                    if n.swap_slot() && self.nodes.get(&src).is_none_or(|s| s.source.is_none()) {
                        boundaries.insert(child.clone());
                    } else {
                        pending_children.extend_from_slice(n.kind.children());
                    }
                    require(stale.insert(src, child).is_none(), "instance")?;
                }
                links.insert(component.clone(), id.clone());
                let mut sources = vec![component.clone()];
                let mut i = 0;
                while i < sources.len() {
                    let n = &self.nodes[&sources[i]];
                    if n.source.is_some() || !n.swap_slot() {
                        sources.extend_from_slice(n.kind.children());
                    }
                    i += 1;
                }
                for key in sources.iter().skip(1) {
                    let dst = if stale.get(key).is_some_and(|old| !boundaries.contains(old) || self.nodes[key].swap_slot()) {
                        stale.remove(key).unwrap()
                    } else {
                        structural = true;
                        let fresh = self.allocate(None)?;
                        // Reserve immediately, including when explicit ids use nNN.
                        self.nodes.insert(fresh.clone(), self.nodes[key].clone());
                        fresh
                    };
                    links.insert(key.clone(), dst);
                }
                for dst in stale.into_values() {
                    if boundaries.contains(&dst) {
                        for child in self.subtree(&dst).into_iter().skip(1) {
                            self.nodes.remove(&child);
                            self.retired.insert(child);
                        }
                    }
                    self.nodes.remove(&dst);
                    self.retired.insert(dst);
                    structural = true;
                }
                pairs.extend(sources.into_iter().map(|key| {
                    let dst = links[&key].clone();
                    (key, dst)
                }));
            }
            let mut touched = false;
            for (key, ref dst) in pairs {
                let source = &self.nodes[&key];
                let old = &self.nodes[dst];
                let slot = key != *component && source.source.is_none() && source.swap_slot();
                let mut props = source.props.clone();
                let parent = if key == *component {
                    props.x = root.x;
                    props.y = root.y;
                    // The containing frame owns stretched instance axes, just
                    // as it owns placement. No explicit width/height override.
                    if root.parent.as_ref().is_some_and(|p| matches!(self.nodes[p].kind, NodeKind::Frame { .. }))
                        && layout::flow_parent(self, &root).is_none()
                    {
                        if matches!(root.constraints.horizontal, Constraint::Both | Constraint::Scale) {
                            props.width = root.width;
                        }
                        if matches!(root.constraints.vertical, Constraint::Both | Constraint::Scale) {
                            props.height = root.height;
                        }
                    }
                    let mut retained = overrides.clone();
                    retained.retain(|s, mask| {
                        if !stable && !links.contains_key(s) { return false; }
                        if s != component && let Some(n) = self.nodes.get(s) {
                            mask.retain(|f| !n.owns(*f));
                        }
                        !mask.is_empty()
                    });
                    props.kind = NodeKind::Instance {
                        prop_values: match &root.kind {
                            NodeKind::Instance { prop_values, .. } => prop_values.clone(),
                            _ => unreachable!(),
                        },
                        component: component.clone(),
                        children: source.kind.children().to_vec(),
                        clip_content: matches!(
                            source.kind,
                            NodeKind::Frame {
                                clip_content: true,
                                ..
                            }
                        ),
                        layout: source.layout(),
                        overrides: retained,
                    };
                    props.source = root.source.clone();
                    props.prop_bindings.clone_from(&root.prop_bindings);
                    props.slot_id.clone_from(&root.slot_id);
                    root.parent.clone()
                } else {
                    props.source = Some(key.clone());
                    if let NodeKind::Frame { component, component_set, .. } = &mut props.kind {
                        *component = None;
                        *component_set = None;
                    }
                    if stable {
                        old.parent.clone()
                    } else {
                        Some(links[source.parent.as_ref().unwrap()].clone())
                    }
                };
                if let Some(children) = props.kind.children_mut() {
                    if slot {
                        *children = if old.id == *dst && old.swap_slot() {
                            old.kind.children().to_vec()
                        } else { vec![] };
                        order.push(dst.clone());
                    } else if stable {
                        children.clone_from_slice(old.kind.children());
                    } else {
                        for child in children {
                            *child = links[child].clone();
                        }
                    }
                }
                if key != *component && source.source.is_none() && !props.prop_bindings.is_empty() {
                    self.project_properties(&root, &mut props)?;
                }
                if slot && old.id == *dst && old.swap_slot()
                    && let (NodeKind::Instance { component, overrides, .. },
                            NodeKind::Instance { component: before, overrides: local, .. }) =
                        (&mut props.kind, &old.kind)
                    && component == before
                {
                    for (k, fields) in local {
                        overrides.entry(k.clone()).or_default().extend(fields);
                    }
                }
                if let Some(mask) = overrides.get(&key) {
                    if key != *component && !props.prop_bindings.is_empty() {
                        let local = mask.iter().copied().filter(|f| !props.owns(*f)).collect();
                        fields(old, &mut props, Some(&local));
                    } else {
                        fields(old, &mut props, Some(mask));
                    }
                }
                if key == *component && nested_swap {
                    let src = root.source.as_ref().unwrap();
                    let owner = self.owner(&id).ok_or_else(|| DispatchError::invalid("instance", "missing slot owner"))?;
                    let NodeKind::Instance { overrides, .. } = &self.nodes[&owner].kind else {
                        unreachable!()
                    };
                    let mask = slot_fields(self.get(src)?, overrides.get(src));
                    fields(&root, &mut props, Some(&mask));
                }
                if key != *component {
                    let container = &self.nodes[parent.as_ref().unwrap()];
                    self.project_constraints(source, container, &mut props, overrides.get(&key));
                }
                if old.props != props || old.parent != parent || old.id != *dst {
                    if old.id == *dst {
                        originals.entry(dst.clone()).or_insert_with(|| old.clone());
                    }
                    if old.layout() != props.layout() {
                        self.derived.dirty.nodes.extend(props.kind.children().iter().cloned());
                    }
                    self.derived.dirty.nodes.insert(dst.clone());
                    let rev = old.rev.max(source.rev).max(root.rev);
                    self.nodes.insert(
                        dst.clone(),
                        Arc::new(Node {
                            id: dst.clone(),
                            parent,
                            rev,
                            props,
                        }),
                    );
                    pending = true;
                    touched = true;
                }
            }
            if touched {
                let mut top = &id;
                while let Some(key) = self.nodes[top].parent.as_ref() {
                    unsettled.insert(key.clone());
                    top = key;
                }
                // Reflow can temporarily resize ancestors and move siblings.
                // Capture each affected tree once, before its first settle.
                if captured.insert(top.clone()) {
                    let flags = self.derived.index.get().and_then(|idx| idx.root_flags.get(top));
                    if flags.is_some_and(|flags| !flags.reflows()) {
                        continue;
                    }
                    let tree = self.subtree(top);
                    if !crate::document::full_scan_oracle() && flags.is_none() && !tree.iter().any(|key| {
                        let n = &self.nodes[key];
                        n.layout().is_some() || matches!(n.kind, NodeKind::Group { .. })
                    }) {
                        continue;
                    }
                    for key in tree {
                        originals.entry(key).or_insert_with_key(|k| self.nodes[k].clone());
                    }
                }
            }
        }
        let resolved = self.resolve_bindings(&mut originals, &mut captured)?;
        if pending || structural || resolved {
            self.settle(measure);
        }
        Ok(self.restore_originals(originals) || structural)
    }

    fn restore_originals(&mut self, originals: HashMap<NodeId, Arc<Node>>) -> bool {
        let mut changed = false;
        for (id, old) in originals {
            if self
                .nodes
                .get(&id)
                .is_some_and(|n| n.parent == old.parent && n.props == old.props)
            {
                self.nodes.insert(id, old);
            } else {
                changed = true;
            }
        }
        changed
    }
}
