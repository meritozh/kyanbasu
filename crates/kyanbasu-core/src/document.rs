use crate::*;
use std::{collections::{BTreeSet, HashSet}, sync::Arc};

// Bound recursive tree queries and leave room for styles inside serde_json's nesting limit.
const MAX_DEPTH: usize = 48;
pub(crate) fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}
fn parent_error() -> DispatchError {
    DispatchError::new(
        ErrorKind::InvalidParent,
        "expected a frame outside the moved subtree",
    )
}

pub trait Measure {
    fn text_size(&mut self, node: &Node) -> Option<(f64, f64)>;
}

impl Document {
    pub fn validate(&self) -> ResultOf<()> {
        require(self.version == crate::file::CURRENT_VERSION, "version")?;
        require(valid_id(&self.id), "document.id")?;
        require(self.next_id > 0, "next_id")?;
        require(
            self.retired
                .iter()
                .all(|id| valid_id(id) && !self.nodes.contains_key(id)),
            "retired",
        )?;
        self.variables.validate()?;
        self.validate_tree()?;
        // Clipboard fragments have a tree but no variable store. Validate
        // references against the actual document after insertion.
        for node in self.nodes.values() {
            self.validate_variable_refs(node)?;
        }
        self.instance_order().map(|_| ())
    }
    pub(crate) fn validate_tree(&self) -> ResultOf<()> {
        let mut seen = HashSet::new();
        require(!self.pages.is_empty(), "page")?;
        let mut pages = HashSet::new();
        for p in &self.pages {
            require(
                valid_id(&p.id)
                    && pages.insert(&p.id)
                    && !self.nodes.contains_key(&p.id)
                    && !self.retired.contains(&p.id),
                "page",
            )?;
            self.variables.check_modes(&p.mode_overrides)?;
            require(p.name == pages::page_name(&p.name)?, "name")?;
            let mut guides = HashSet::new();
            require(p.guides.iter().all(|g| valid_id(&g.id) && guides.insert(&g.id) && g.position.is_finite()), "guides")?;
            require(p.background.as_deref().is_none_or(model::color), "color")?;
        }
        let mut pending: Vec<_> = self
            .pages
            .iter()
            .flat_map(|p| &p.roots)
            .map(|id| (id, None, 1))
            .collect();
        while let Some((id, parent, depth)) = pending.pop() {
            require(depth <= MAX_DEPTH, "depth")?;
            require(seen.insert(id), "duplicate or cyclic child")?;
            let n = self.get(id)?;
            require(n.id == *id && valid_id(id), "id")?;
            require(n.parent.as_ref() == parent, "parent")?;
            let inside = parent.is_some_and(|p| {
                let owner = &self.nodes[p];
                owner.source.is_some() || matches!(owner.kind, NodeKind::Instance { .. })
            });
            require(n.source.is_some() == inside, "instance")?;
            if inside {
                require(!matches!(n.kind, NodeKind::Frame { component: Some(_), .. }), "component")?;
            }
            n.validate()?;
            pending.extend(
                n.kind
                    .children()
                    .iter()
                    .map(|child| (child, Some(id), depth + 1)),
            );
        }
        require(seen.len() == self.nodes.len(), "unreachable nodes")
    }
    pub(crate) fn get(&self, id: &str) -> ResultOf<&Node> {
        self.nodes
            .get(id)
            .map(AsRef::as_ref)
            .ok_or_else(|| DispatchError::new(ErrorKind::NotFound, format!("unknown node {id}")))
    }
    pub(crate) fn check_ids(&self, ids: &[NodeId]) -> ResultOf<()> {
        let mut unique = HashSet::new();
        for id in ids {
            self.get(id)?;
            require(unique.insert(id), "ids")?;
        }
        Ok(())
    }
    pub(crate) fn allocate(&mut self, id: Option<NodeId>) -> ResultOf<NodeId> {
        self.allocate_prefixed(id, "n")
    }
    pub(crate) fn allocate_prefixed(
        &mut self,
        id: Option<NodeId>,
        prefix: &str,
    ) -> ResultOf<NodeId> {
        let used = |id: &str| {
            self.pages.iter().any(|p| p.id == id)
                || self.nodes.contains_key(id)
                || self.retired.contains(id)
        };
        if let Some(id) = id {
            require(valid_id(&id), "id")?;
            if used(&id) {
                return Err(DispatchError::new(
                    ErrorKind::DuplicateId,
                    format!("id {id} already used"),
                ));
            }
            return Ok(id);
        }
        loop {
            let id = format!("{prefix}{}", self.next_id);
            self.next_id = self
                .next_id
                .checked_add(1)
                .ok_or_else(|| DispatchError::invalid("next_id", "id space exhausted"))?;
            if !used(&id) {
                return Ok(id);
            }
        }
    }
    // Return world origin and depth while checking inherited locks.
    pub(crate) fn ancestry<'a>(&'a self, mut id: Option<&'a str>) -> ResultOf<(Affine, usize)> {
        let mut transform = Affine::IDENTITY;
        let mut depth = 0;
        while let Some(key) = id {
            let n = self.get(key)?;
            if n.locked {
                return Err(DispatchError::new(
                    ErrorKind::Locked,
                    format!("{key} is locked"),
                ));
            }
            let local = Affine::translate(n.x + n.width / 2., n.y + n.height / 2.)
                .mul(n.orientation())
                .mul(Affine::translate(-n.width / 2., -n.height / 2.));
            transform = local.mul(transform);
            depth += 1;
            id = n.parent.as_deref();
        }
        Ok((transform, depth))
    }
    pub(crate) fn target(&self, parent: Option<&str>) -> ResultOf<(Affine, usize)> {
        if let Some(id) = parent
            && !self.get(id)?.kind.accepts_child(&NodeKind::Rectangle)
        {
            return Err(parent_error());
        }
        self.ancestry(parent)
    }
    pub(crate) fn edit(&mut self, id: &str, rev: u64) -> &mut Node {
        self.derived.dirty.nodes.insert(id.to_owned());
        let n = Arc::make_mut(self.nodes.get_mut(id).expect("checked node"));
        n.rev = rev;
        n
    }
    pub(crate) fn siblings(
        &mut self,
        page: usize,
        parent: Option<&str>,
        rev: u64,
    ) -> &mut Vec<NodeId> {
        if let Some(id) = parent {
            self.edit(id, rev).props.kind.children_mut().expect("validated container")
        } else {
            &mut Arc::make_mut(&mut self.pages[page]).roots
        }
    }
    // Normalize a selection containing both a frame and its descendants.
    pub(crate) fn top_level(&self, ids: &[NodeId]) -> ResultOf<Vec<NodeId>> {
        require(!ids.is_empty(), "ids")?;
        self.check_ids(ids)?;
        let set: HashSet<_> = ids.iter().collect();
        let mut roots = vec![];
        'outer: for id in ids {
            self.ancestry(Some(id))?;
            let mut parent = self.nodes[id].parent.as_ref();
            while let Some(key) = parent {
                if set.contains(key) {
                    continue 'outer;
                }
                parent = self.nodes[key].parent.as_ref();
            }
            roots.push(id.clone());
        }
        Ok(roots)
    }

    pub(crate) fn painter_order(&self, ids: &[NodeId]) -> ResultOf<Vec<NodeId>> {
        let mut wanted: HashSet<_> = self.top_level(ids)?.into_iter().collect();
        let mut ordered = Vec::with_capacity(wanted.len());
        let mut stack: Vec<_> = self.pages.iter().flat_map(|p| &p.roots).rev().collect();
        while let Some(id) = stack.pop() {
            if wanted.remove(id) {
                ordered.push(id.clone());
                if wanted.is_empty() { break; }
            } else {
                stack.extend(self.nodes[id].kind.children().iter().rev());
            }
        }
        Ok(ordered)
    }

    pub fn normalize(&mut self, dirty: &BTreeSet<NodeId>, measure: &mut dyn Measure) -> bool {
        // External callers can mutate the public node store directly.
        self.invalidate_index();
        self.derived.dirty.full = dirty.is_empty();
        self.derived.dirty.nodes.extend(dirty.iter().cloned());
        self.normalize_checked(measure)
            .expect("validated component graph")
    }
    pub(crate) fn normalize_checked(&mut self, measure: &mut dyn Measure) -> ResultOf<bool> {
        #[cfg(test)]
        if full_scan_oracle() {
            self.invalidate_index();
            self.derived.dirty.full = true;
        }
        if self.variables.variables.is_empty() && !self.derived.dirty.structural
            && let Some(index) = self.derived.index.get().cloned()
            && let Some(changed) = self.sync_leaves(&index, measure)
        {
            self.derived.dirty = Default::default();
            return Ok(changed);
        }
        let mut changed = self.settle(measure);
        changed |= self.sync_instances(measure)?;
        self.derived.dirty = Default::default();
        #[cfg(test)]
        if full_scan_oracle() {
            return Ok(changed);
        }
        self.derived.index = Arc::new(crate::document_index::DocIndex::build(self)).into();
        Ok(changed)
    }
    pub(crate) fn settle(&mut self, measure: &mut dyn Measure) -> bool {
        let dirty = &self.derived.dirty;
        let ids: Vec<_> = if dirty.full {
            self.nodes.keys().cloned().collect()
        } else {
            dirty
                .nodes
                .iter()
                .filter(|id| self.nodes.contains_key(*id))
                .cloned()
                .collect()
        };
        let roots: HashSet<_> = ids.iter().map(|id| self.tree_root(id)).collect();
        let scope: Vec<_> = if dirty.full {
            ids.clone()
        } else {
            roots
                .into_iter()
                .filter(|root| self.derived.index.get()
                    .and_then(|index| index.root_flags.get(*root))
                    .is_none_or(|flags| flags.reflows()))
                .flat_map(|root| self.subtree(root))
                .collect()
        };
        let mut changed = false;
        // Pass 3 runs on leaves before their enclosing groups fit (pass 2).
        let paths: Vec<_> = ids
            .iter()
            .filter_map(|id| {
                let node = &self.nodes[id];
                crate::path::refit(self, node).map(|props| (id.clone(), node.rev, props))
            })
            .collect();
        for (id, rev, props) in paths {
            self.edit(&id, rev).props = props;
            changed = true;
        }
        // Clamp against refitted path geometry and measure text before pass 1.
        changed |= layout::measure_leaves(self, &ids, measure);
        // A group in flow may change its intrinsic size after a descendant
        // settles. Propagate that change through enclosing layout frames.
        for _ in 0..=MAX_DEPTH {
            changed |= layout::run(self, &scope, measure);
            if !self.fit_groups(&scope) {
                break;
            }
            changed = true;
        }
        changed
    }

    fn fit_groups(&mut self, scope: &[NodeId]) -> bool {
        let mut changed = false;
        // Fit groups bottom-up. Children are shifted in group-local space and
        // the group's centre is moved in its parent space, preserving world corners.
        let mut groups: Vec<_> = scope.iter().filter(|id| self.nodes.get(*id).is_some_and(|n| matches!(n.kind, NodeKind::Group { .. }))).cloned().collect();
        groups.sort_by_key(|id| self.depth(id));
        groups.reverse();
        for id in groups {
            let children = self.nodes[&id].kind.children().to_vec();
            if children.is_empty() {
                let parent = self.nodes[&id].parent.clone();
                self.siblings(
                    self.containing_page(&id),
                    parent.as_deref(),
                    self.nodes[&id].rev,
                )
                .retain(|x| x != &id);
                self.nodes.remove(&id);
                self.retired.insert(id);
                changed = true;
                continue;
            }
            let mut bounds: Option<Rect> = None;
            for child in &children {
                let n = &self.nodes[child];
                let t = Affine::translate(n.x + n.width/2., n.y + n.height/2.)
                    .mul(n.orientation()).mul(Affine::translate(-n.width/2., -n.height/2.));
                let ps = [Point{x:0.,y:0.}, Point{x:n.width,y:0.}, Point{x:n.width,y:n.height}, Point{x:0.,y:n.height}].map(|p| t.apply(p));
                let r = Rect { x: ps.iter().map(|p|p.x).fold(f64::INFINITY,f64::min), y: ps.iter().map(|p|p.y).fold(f64::INFINITY,f64::min), width: ps.iter().map(|p|p.x).fold(f64::NEG_INFINITY,f64::max)-ps.iter().map(|p|p.x).fold(f64::INFINITY,f64::min), height: ps.iter().map(|p|p.y).fold(f64::NEG_INFINITY,f64::max)-ps.iter().map(|p|p.y).fold(f64::INFINITY,f64::min) };
                bounds = Some(bounds.map_or(r, |b| b.union(r)));
            }
            let mut u = bounds.unwrap();
            let g = self.nodes[&id].clone();
            // Fit intrinsic axes only. A managed fill axis owns its allocated
            // box even when the children's union is smaller.
            [u.width, u.height] = layout::intrinsic_size(self, &g, [u.width, u.height]);
            if u.x.abs() > 1e-9 || u.y.abs() > 1e-9 || (g.width-u.width).abs() > 1e-9 || (g.height-u.height).abs() > 1e-9 {
                for child in &children { let n = self.edit(child, g.rev); n.props.x -= u.x; n.props.y -= u.y; }
                let centre = Affine::translate(g.x + g.width/2., g.y + g.height/2.).mul(g.orientation())
                    .mul(Affine::translate(-g.width/2., -g.height/2.))
                    .apply(Point{x:u.x+u.width/2., y:u.y+u.height/2.});
                let n = self.edit(&id, g.rev); n.props.x = centre.x - u.width/2.; n.props.y = centre.y - u.height/2.; n.props.width = u.width.max(0.01); n.props.height = u.height.max(0.01);
                changed = true;
            }
        }
        changed
    }

    pub(crate) fn depth(&self, id: &str) -> usize { let mut d=0; let mut p=self.nodes[id].parent.as_deref(); while let Some(x)=p { d+=1; p=self.nodes[x].parent.as_deref(); } d }

    // Geometry reads include locked descendants. top_level checks edit targets and ancestors.
    pub(crate) fn world_transform(&self, id: &str) -> ResultOf<Affine> {
        let mut chain = vec![];
        let mut current = Some(id);
        while let Some(key) = current {
            let n = self.get(key)?;
            chain.push(n);
            current = n.parent.as_deref();
        }
        let mut world = Affine::IDENTITY;
        for n in chain.into_iter().rev() {
            let local = Affine::translate(n.x + n.width / 2., n.y + n.height / 2.)
                .mul(n.orientation())
                .mul(Affine::translate(-n.width / 2., -n.height / 2.));
            world = world.mul(local);
        }
        Ok(world)
    }

    pub(crate) fn world_aabb(&self, id: &str) -> ResultOf<Rect> {
        let n = self.get(id)?;
        if matches!(n.kind, NodeKind::Group { .. }) {
            let mut out = None;
            for child in n.kind.children() { let r = self.world_aabb(child)?; out = Some(out.map_or(r, |a: Rect| a.union(r))); }
            return Ok(out.unwrap_or(Rect { x:n.x, y:n.y, width:n.width, height:n.height }));
        }
        let t = self.world_transform(id)?;
        let corners = [
            t.apply(Point { x: 0., y: 0. }), t.apply(Point { x: n.width, y: 0. }),
            t.apply(Point { x: n.width, y: n.height }), t.apply(Point { x: 0., y: n.height }),
        ];
        let (min_x, max_x) = corners.iter().map(|p| p.x).fold((f64::INFINITY, f64::NEG_INFINITY), |(a,b), x| (a.min(x), b.max(x)));
        let (min_y, max_y) = corners.iter().map(|p| p.y).fold((f64::INFINITY, f64::NEG_INFINITY), |(a,b), y| (a.min(y), b.max(y)));
        Ok(Rect { x: min_x, y: min_y, width: max_x-min_x, height: max_y-min_y })
    }
    fn detach(&mut self, ids: &[NodeId], rev: u64) {
        let parents: HashSet<_> = ids.iter().map(|id| self.nodes[id].parent.clone()).collect();
        let removed: HashSet<_> = ids.iter().collect();
        for parent in parents {
            if let Some(parent) = parent {
                self.edit(&parent, rev)
                    .props
                    .kind
                    .children_mut()
                    .unwrap()
                    .retain(|id| !removed.contains(id));
            } else {
                for page in &mut self.pages {
                    if page.roots.iter().any(|id| removed.contains(id)) {
                        Arc::make_mut(page).roots.retain(|id| !removed.contains(id));
                    }
                }
            }
        }
    }
    pub(crate) fn duplicate(
        &mut self,
        old: &str,
        parent: Option<NodeId>,
        rev: u64,
        created: &mut Vec<NodeId>,
    ) -> ResultOf<NodeId> {
        let mut n = (*self.nodes[old]).clone();
        n.id = self.allocate(None)?;
        n.parent = parent;
        n.rev = rev;
        created.push(n.id.clone());
        if let Some(children) = n.props.kind.children_mut() {
            for child in children {
                *child = self.duplicate(child, Some(n.id.clone()), rev, created)?;
            }
        }
        if let NodeKind::Frame { component_set: Some(set), children, .. } = &mut n.props.kind {
            let index = self.nodes[old].kind.children().iter()
                .position(|key| key == &set.default_variant)
                .ok_or_else(|| DispatchError::invalid("component_set", "missing default variant"))?;
            set.default_variant = children[index].clone();
        }
        let id = n.id.clone();
        self.derived.dirty.nodes.insert(id.clone());
        self.nodes.insert(id.clone(), Arc::new(n));
        Ok(id)
    }
    pub(crate) fn apply(
        &mut self,
        cmd: Command,
        rev: u64,
        created: &mut Vec<NodeId>,
    ) -> ResultOf<()> {
        self.apply_with_baseline(cmd, rev, created, &mut vec![], None, None)
    }
    pub(crate) fn apply_with_baseline(
        &mut self, cmd: Command, rev: u64, created: &mut Vec<NodeId>, warnings: &mut Vec<String>, start: Option<&Document>,
        pending: Option<&TextSpanStyle>,
    ) -> ResultOf<()> {
        let tracked = self.before_command(&cmd)?;
        self.guard_property_edit(&cmd)?;
        let bound = match &cmd {
            Command::UpdateNode { id, .. } | Command::EditText { id, .. }
            | Command::SetEffects { id, .. } | Command::EditPaint { id, .. } =>
                self.nodes.get(id).filter(|n| !n.bindings.is_empty()).cloned(),
            _ => None,
        };
        if !matches!(cmd, Command::UpdateNode { .. } | Command::SetLayoutGrids { .. } | Command::SetPageGuides { .. } | Command::SetExportPresets { .. } | Command::SetEffects { .. } | Command::EditPaint { .. }
            | Command::FormatText { .. } | Command::EditText { .. } | Command::EditPath { .. } | Command::RotateNodes { .. }
            | Command::FlipNodes { .. } | Command::SetConstraints { .. } | Command::AlignNodes { .. } | Command::DistributeNodes { .. } | Command::SetDocumentName { .. }) {
            self.invalidate_index();
        }
        match cmd {
            c @ (Command::CreateComponentSet { .. } | Command::UpdateComponentSet { .. }
                | Command::DeleteComponentSet { .. } | Command::DefineComponentProperty { .. }
                | Command::RemoveComponentProperty { .. } | Command::SetInstanceProperty { .. }
                | Command::ResetInstanceProperties { .. } | Command::SetInstanceVariant { .. }) =>
                self.apply_variant(c, rev, created, warnings)?,
            Command::CreateVariableCollection { collection } => self.put_collection(collection, true)?,
            Command::UpdateVariableCollection { collection } => self.put_collection(collection, false)?,
            Command::DeleteVariableCollection { id } => self.remove_variables(id, true, rev)?,
            Command::DeleteVariable { id } => self.remove_variables(id, false, rev)?,
            Command::UpsertVariable { variable } => {
                Arc::make_mut(&mut self.variables).variables.insert(variable.id.clone(), variable);
                self.variables.validate()?;
            }
            Command::SetModeOverride { target, collection, mode } =>
                self.set_mode(target, collection, mode, rev)?,
            Command::BindVariable { ids, target, variable } =>
                self.bind(&ids, target, Some(variable), rev)?,
            Command::UnbindVariable { ids, target } => self.bind(&ids, target, None, rev)?,
            Command::CreateComponent {
                ids,
                id,
                name,
                description,
            } => {
                let roots = self.top_level(&ids)?;
                let key = if roots.len() == 1
                    && matches!(self.nodes[&roots[0]].kind, NodeKind::Frame { .. })
                {
                    require(id.as_ref().is_none_or(|id| id == &roots[0]), "id")?;
                    roots[0].clone()
                } else {
                    let key = self.allocate(id)?;
                    self.apply(
                        Command::GroupNodes {
                            ids: roots,
                            id: Some(key.clone()),
                            name: Some(name.clone().unwrap_or_else(|| "Component".into())),
                        },
                        rev,
                        created,
                    )?;
                    self.fit_groups(&self.nodes.keys().cloned().collect::<Vec<_>>());
                    require(self.nodes.contains_key(&key), "ids")?;
                    let n = self.edit(&key, rev);
                    n.props.kind = NodeKind::Frame {
                        component_set: None,
                        component: None,
                        children: n.kind.children().to_vec(),
                        clip_content: false,
                        layout: None,
                    };
                    key
                };
                let n = self.edit(&key, rev);
                if let Some(name) = name {
                    n.props.name = name;
                }
                let NodeKind::Frame { component, .. } = &mut n.props.kind else {
                    unreachable!()
                };
                require(component.is_none(), "component")?;
                *component = Some(ComponentDef {
                    description: description.unwrap_or_default(), ..Default::default()
                });
            }
            Command::CreateInstance {
                page,
                component,
                parent,
                index,
                x,
                y,
                id,
                name,
            } => {
                let page = self.destination(parent.as_deref(), page.as_deref())?;
                self.create_instance(page, component, parent, index, x, y, id, name, rev, created)?;
            }
            Command::DetachInstance { ids } => self.detach_instances(ids, rev)?,
            Command::ResetOverrides { ids, fields } => self.reset_instances(ids, fields, rev)?,

            Command::CreateNode {
                page,
                id,
                parent,
                index,
                mut node,
            } => {
                let page = self.destination(parent.as_deref(), page.as_deref())?;
                let (_, depth) = self.target(parent.as_deref())?;
                require(depth < MAX_DEPTH, "depth")?;
                require(node.kind.children().is_empty(), "children")?;
                require(!matches!(node.kind, NodeKind::Group { .. }), "children")?;
                require(node.source.is_none() && !matches!(node.kind,NodeKind::Instance{..}),"instance")?;
                require(!matches!(node.kind, NodeKind::Frame{component:Some(_),..} | NodeKind::Frame{component_set:Some(_),..}),"component")?;
                node.normalize_rotation()?;
                node.validate()?;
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
                        parent,
                        rev,
                        props: node,
                    }),
                );
            }
            Command::SetConstraints { ids, horizontal, vertical } => {
                require(!ids.is_empty(), "ids")?;
                self.check_ids(&ids)?;
                for id in ids {
                    self.ancestry(Some(&id))?;
                    self.edit(&id, rev).props.constraints = Constraints { horizontal, vertical };
                }
            }
            Command::UpdateNode { id, patch, ignore_constraints } => {
                self.ancestry(self.get(&id)?.parent.as_deref())?;
                let node = self.get(&id)?;
                if patch.layout_positioning.unwrap_or(node.layout_positioning) == LayoutPositioning::Auto
                    && node.parent.as_ref().is_some_and(|p| self.nodes[p].layout().is_some())
                    && (patch.x.is_some() || patch.y.is_some())
                {
                    return Err(DispatchError::invalid(if patch.x.is_some() { "x" } else { "y" }, "managed by auto layout"));
                }
                // Width/height patches can implicitly change text sizing.
                if matches!(node.kind, NodeKind::Text { .. })
                    && (patch.sizing.is_some() || patch.layout_sizing.is_some()
                        || patch.width.is_some() || patch.height.is_some())
                {
                    self.derived.index.take();
                }
                if patch.prop_bindings.is_some() || patch.variant_values.is_some() || patch.slot_id.is_some() {
                    self.invalidate_index();
                }
                if patch.layout.is_some() {
                    self.derived.index.take();
                    self.derived.dirty.nodes.extend(self.nodes[&id].kind.children().iter().cloned());
                }
                let before = (patch.width.is_some() || patch.height.is_some())
                    .then(|| self.nodes[&id].clone());
                self.edit(&id, rev).props.patch(patch)?;
                if let Some(before) = before {
                    self.constrain_children(&before, start, ignore_constraints, rev)?;
                }
            }
            Command::SetExportPresets { id, presets } => {
                self.ancestry(Some(&id))?;
                let props = &mut self.edit(&id, rev).props;
                props.export_presets = presets;
                props.validate()?;
            }
            Command::SetEffects { id, effects } => {
                self.ancestry(Some(&id))?;
                let props = &mut self.edit(&id, rev).props;
                props.effects = effects;
                props.validate_visuals()?;
            }
            Command::EditPaint { id, edit } => {
                self.ancestry(Some(&id))?;
                self.edit(&id, rev).props.edit_paint(edit)?;
            }
            Command::FormatText { id, start, end, style } => {
                self.ancestry(Some(&id))?;
                let NodeKind::Text { content, spans, .. } = &mut self.edit(&id, rev).props.kind else {
                    return Err(DispatchError::invalid("id", "expected text"));
                };
                rich::format(content, spans, start, end, &style)?;
            }
            Command::EditText { id, start, end, text } => {
                self.ancestry(Some(&id))?;
                let NodeKind::Text { content, spans, .. } = &mut self.edit(&id, rev).props.kind else {
                    return Err(DispatchError::invalid("id", "expected text"));
                };
                rich::splice(content, spans, start, end, &text, pending)?;
            }
            Command::EditPath { id, ops } => {
                self.ancestry(Some(&id))?;
                let NodeKind::Path { path, .. } = &mut self.edit(&id, rev).props.kind else {
                    return Err(DispatchError::invalid("ops", "expected a path"));
                };
                *path = path::edited(path, ops)?;
            }
            Command::FlattenNodes { ids } => {
                for id in self.top_level(&ids)? {
                    let n = &mut self.edit(&id, rev).props;
                    require(matches!(n.kind, NodeKind::Rectangle | NodeKind::Ellipse), "ids")?;
                    n.kind = NodeKind::Path { path: path::outline(n)?.to_svg(), fill_rule: FillRule::NonZero };
                    n.corner_radius = [0.; 4];
                    n.bindings.retain(|target, _| !matches!(target, BindTarget::CornerRadius(_)));
                }
            }
            Command::BooleanNodes { ids, op, id, name } => {
                require(ids.len() >= 2, "boolean")?;
                let ids = self.painter_order(&ids)?;
                require(ids.len() >= 2, "boolean")?;
                let front = ids.last().unwrap();
                let page = self.containing_page(front);
                let parent = self.nodes[front].parent.clone();
                let inverse = self.target(parent.as_deref())?.0.inverse()
                    .ok_or_else(|| DispatchError::invalid("boolean", "invalid parent transform"))?;
                let operands = ids.iter().map(|key| {
                    Ok((&self.nodes[key].props, inverse.mul(self.world_transform(key)?)))
                }).collect::<ResultOf<Vec<_>>>()?;
                let path = path::combine(operands, op)?;
                let primary = if op == BooleanOp::Subtract { &ids[0] } else { front };
                let mut node = self.nodes[primary].props.clone();
                node.kind = NodeKind::Path { path, fill_rule: FillRule::EvenOdd };
                for axis in [&mut node.layout_sizing.horizontal, &mut node.layout_sizing.vertical] {
                    if *axis == SizingMode::Hug {
                        *axis = SizingMode::Fixed;
                    }
                }
                node.mode_overrides.clear();
                node.prop_bindings.clear();
                node.bindings.retain(|target, _| !matches!(target.field(),
                    OverrideField::CornerRadius | OverrideField::Layout | OverrideField::Content
                    | OverrideField::FontSize | OverrideField::LineHeight | OverrideField::LetterSpacing));
                node.name = name.unwrap_or(node.name);
                node.corner_radius = [0.; 4];
                node.x = 0.;
                node.y = 0.;
                node.rotation = 0.;
                if node.blend_mode == BlendMode::PassThrough {
                    node.blend_mode = BlendMode::Normal;
                }
                node.layout_grids.clear();
                node.flip_x = false;
                node.flip_y = false;
                // Insert before the front operand, then retire all selected subtrees.
                let index = self
                    .siblings(page, parent.as_deref(), rev)
                    .iter()
                    .position(|x| x == front);
                self.apply(
                    Command::CreateNode {
                        page: Some(self.pages[page].id.clone()),
                        id,
                        parent,
                        index,
                        node,
                    },
                    rev,
                    created,
                )?;
                self.apply(Command::DeleteNodes { ids }, rev, created)?;
            }
            Command::DeleteNodes { ids } => {
                let mut stack = self.top_level(&ids)?;
                self.guard_delete(&stack)?;
                self.detach(&stack, rev);
                while let Some(id) = stack.pop() {
                    let n = self.nodes.remove(&id).unwrap();
                    stack.extend_from_slice(n.kind.children());
                    self.retired.insert(id);
                }
            }
            Command::BringToFront { ref ids }
            | Command::BringForward { ref ids }
            | Command::SendBackward { ref ids }
            | Command::SendToBack { ref ids } => {
                let selected: HashSet<_> = self.top_level(ids)?.into_iter().collect();
                let parents: BTreeSet<_> = selected.iter().map(|id| {
                    (self.containing_page(id), self.nodes[id].parent.clone())
                }).collect();
                for (page, parent) in parents {
                    let list = self.siblings(page, parent.as_deref(), rev);
                    match cmd {
                        Command::BringToFront { .. } => list.sort_by_key(|id| selected.contains(id)),
                        Command::SendToBack { .. } => list.sort_by_key(|id| !selected.contains(id)),
                        _ => {
                            // Scan from the destination end so a selected run moves as a unit.
                            let forward = matches!(cmd, Command::BringForward { .. });
                            for step in 1..list.len() {
                                let i = if forward { list.len() - step } else { step };
                                if selected.contains(&list[i-1]) == forward
                                    && selected.contains(&list[i]) != forward {
                                    list.swap(i-1, i);
                                }
                            }
                        }
                    }
                }
            }
            Command::DuplicateNodes { ids } => {
                for old in self.top_level(&ids)? {
                    let page = self.containing_page(&old);
                    let parent = self.nodes[&old].parent.clone();
                    let id = self.duplicate(&old, parent.clone(), rev, created)?;
                    let list = self.siblings(page, parent.as_deref(), rev);
                    let i = list.iter().position(|k| k == &old).unwrap();
                    list.insert(i + 1, id);
                }
            }
            Command::MoveNodes {
                page,
                ids,
                parent,
                index,
                preserve_world,
            } => {
                let page = self.destination(parent.as_deref(), page.as_deref())?;
                let (dest, depth) = self.target(parent.as_deref())?;
                let ids = self.top_level(&ids)?;
                let mut stack: Vec<_> = ids.iter().map(|id| (id, depth + 1)).collect();
                while let Some((id, d)) = stack.pop() {
                    if Some(id) == parent.as_ref() {
                        return Err(parent_error());
                    }
                    require(d <= MAX_DEPTH, "depth")?;
                    stack.extend(
                        self.nodes[id]
                            .kind
                            .children()
                            .iter()
                            .map(|child| (child, d + 1)),
                    );
                }
                self.detach(&ids, rev);
                for id in &ids {
                    let world = if preserve_world { Some(self.world_transform(id)?) } else { None };
                    let n = self.edit(id, rev);
                    if preserve_world && n.parent != parent {
                        let world = world.unwrap();
                        let parent_world = dest;
                        let parent_inv = parent_world.inverse().ok_or_else(|| parent_error())?;
                        let centre = world.apply(Point { x: n.width / 2., y: n.height / 2. });
                        let local_centre = parent_inv.apply(centre);
                        n.props.x = local_centre.x - n.width / 2.;
                        n.props.y = local_centre.y - n.height / 2.;
                        n.props.set_orientation(parent_inv.mul(world))?;
                        n.validate()?;
                    }
                    n.parent = parent.clone();
                    for key in self.subtree(id) {
                        self.detach_missing_properties(&key, rev);
                    }
                }
                let list = self.siblings(page, parent.as_deref(), rev);
                let i = index.unwrap_or(list.len());
                require(i <= list.len(), "index")?;
                list.splice(i..i, ids);
            }
            Command::FlipNodes { ids, axis } => {
                let ids = self.top_level(&ids)?;
                let mut bounds = None;
                if ids.len() > 1 {
                    for id in &ids {
                        let rect = self.world_aabb(id)?;
                        bounds = Some(bounds.map_or(rect, |b: Rect| b.union(rect)));
                    }
                }
                for id in ids {
                    let n = self.get(&id)?;
                    let mut center = Point { x: n.x + n.width / 2., y: n.y + n.height / 2. };
                    if let Some(r) = bounds {
                        let parent = self.ancestry(n.parent.as_deref())?.0;
                        let mut world = parent.apply(center);
                        match axis {
                            Axis::Horizontal => world.x = 2. * r.x + r.width - world.x,
                            Axis::Vertical => world.y = 2. * r.y + r.height - world.y,
                        }
                        center = parent.inverse().ok_or_else(parent_error)?.apply(world);
                    }
                    let node = &mut self.edit(&id, rev).props;
                    if bounds.is_some() {
                        node.x = center.x - node.width / 2.;
                        node.y = center.y - node.height / 2.;
                    }
                    match axis {
                        Axis::Horizontal => node.flip_x = !node.flip_x,
                        Axis::Vertical => node.flip_y = !node.flip_y,
                    }
                    node.validate()?;
                }
            }
            Command::RotateNodes { ids, by, pivot } => {
                require(by.is_finite(), "by")?;
                let ids = self.top_level(&ids)?;
                let mut union = None;
                for id in &ids {
                    let aabb = self.world_aabb(id)?;
                    union = Some(union.map_or(aabb, |r: Rect| r.union(aabb)));
                }
                let pivot = pivot.unwrap_or_else(|| {
                    let r = union.expect("ids checked");
                    Point { x: r.x + r.width / 2., y: r.y + r.height / 2. }
                });
                require(pivot.x.is_finite() && pivot.y.is_finite(), "pivot")?;
                let turn = Affine::rotate_deg(by);
                for id in ids {
                    let world = self.world_transform(&id)?;
                    let n = self.get(&id)?.clone();
                    let centre = world.apply(Point { x: n.width / 2., y: n.height / 2. });
                    let rotated = pivot_offset(turn, centre, pivot);
                    let parent_world = n.parent.as_deref().map_or(Ok(Affine::IDENTITY), |p| self.world_transform(p))?;
                    let local = parent_world.inverse().ok_or_else(parent_error)?.apply(rotated);
                    let direction = parent_world.det().signum();
                    let node = self.edit(&id, rev);
                    node.props.x = local.x - node.width / 2.;
                    node.props.y = local.y - node.height / 2.;
                    node.props.rotation = normalize_rotation(n.rotation + direction * by)?;
                    node.validate()?;
                }
            }
            Command::GroupNodes { ids, id, name } => {
                let members = self.painter_order(&ids)?;
                let front = members.last().expect("nonempty selection");
                let page = self.containing_page(front);
                let parent = self.nodes[front].parent.clone();
                let list = self.siblings(page, parent.as_deref(), rev);
                let index = list.iter().position(|x| x == front).unwrap();
                let gid = self.allocate(id)?;
                let g = Node { id: gid.clone(), parent: parent.clone(), rev, props: NodeInit { kind: NodeKind::Group { children: vec![] }, name: name.unwrap_or_else(|| "Group".into()), x: 0., y: 0., width: 0.01, height: 0.01, rotation: 0., corner_radius: [0.;4], opacity: 1., visible: true, locked: false, fills: vec![], stroke: None, blend_mode: BlendMode::PassThrough, ..Default::default() } };
                // Insert before the front member while it still occupies its slot.
                // Moving the members out then shifts that slot by exactly the right amount.
                self.nodes.insert(gid.clone(), Arc::new(g));
                created.push(gid.clone());
                self.siblings(page, parent.as_deref(), rev).insert(index, gid.clone());
                self.apply(Command::MoveNodes {
                    page: None,
                    ids: members,
                    parent: Some(gid),
                    index: None,
                    preserve_world: true,
                }, rev, created)?;
            }
            Command::UngroupNodes { ids } => {
                let groups = self.top_level(&ids)?;
                for gid in groups {
                    require(matches!(self.nodes[&gid].kind, NodeKind::Group { .. }), "ids")?;
                    self.ancestry(Some(&gid))?;
                    let g = self.nodes[&gid].clone();
                    let page = self.containing_page(&gid);
                    let parent = g.parent.clone();
                    let index = self
                        .siblings(page, parent.as_deref(), rev)
                        .iter()
                        .position(|x| x == &gid)
                        .unwrap();
                    let children = g.kind.children().to_vec();
                    let gt = Affine::translate(g.x + g.width/2., g.y + g.height/2.).mul(g.orientation()).mul(Affine::translate(-g.width/2., -g.height/2.));
                    for child in &children {
                        let c = self.nodes[child].clone();
                        let ct = Affine::translate(c.x+c.width/2.,c.y+c.height/2.).mul(c.orientation()).mul(Affine::translate(-c.width/2.,-c.height/2.));
                        let wt = gt.mul(ct); let centre=wt.apply(Point{x:c.width/2.,y:c.height/2.});
                        let n = self.edit(child, rev); n.parent=parent.clone(); n.props.x=centre.x-c.width/2.; n.props.y=centre.y-c.height/2.; n.props.set_orientation(wt)?; n.props.opacity=(n.opacity*g.opacity).clamp(0.,1.); n.props.visible &= g.visible;
                    }
                    self.siblings(page, parent.as_deref(), rev).retain(|x| x != &gid);
                    let list=self.siblings(page, parent.as_deref(), rev); list.splice(index..index, children.iter().cloned());
                    self.nodes.remove(&gid); self.retired.insert(gid);
                }
            }
            Command::AlignNodes { ids, align, to } => {
                let ids=self.top_level(&ids)?; let target=to.unwrap_or(if ids.len()==1 { AlignTarget::Parent } else { AlignTarget::Selection });
                let mut rects=ids.iter().map(|id| self.world_aabb(id)).collect::<Result<Vec<_>,_>>()?;
                let reference=match target { AlignTarget::Selection => rects.iter().copied().reduce(Rect::union).unwrap(), AlignTarget::Parent => { let p=self.nodes[&ids[0]].parent.clone().ok_or_else(|| DispatchError::invalid("to", "root has no parent"))?; self.world_aabb(&p)? } };
                for (id,r) in ids.iter().zip(rects.drain(..)) {
                    let delta=match align { Align::Left=>reference.x-r.x, Align::Center=>reference.x+reference.width/2.-r.x-r.width/2., Align::Right=>reference.x+reference.width-r.x-r.width, Align::Top=>reference.y-r.y, Align::Middle=>reference.y+reference.height/2.-r.y-r.height/2., Align::Bottom=>reference.y+reference.height-r.y-r.height };
                    let (dx,dy)=if matches!(align,Align::Left|Align::Center|Align::Right) {(delta,0.)} else {(0.,delta)};
                    let parent=self.nodes[id].parent.clone().map_or(Ok(Affine::IDENTITY), |p| self.world_transform(&p))?;
                    let v=parent.inverse().ok_or_else(parent_error)?.linear_apply(Vec2{x:dx,y:dy}); let n=self.edit(id,rev); n.props.x+=v.x; n.props.y+=v.y;
                }
            }
            Command::DistributeNodes { ids, axis, spacing } => {
                let ids = self.painter_order(&ids)?;
                require(ids.len() >= 3 || (ids.len() >= 2 && spacing.is_some()), "ids")?;
                if let Some(s) = spacing { require(s.is_finite() && s >= 0., "spacing")?; }
                let horizontal = matches!(axis, DistributionAxis::Horizontal);
                let mut items = vec![];
                for id in ids {
                    let r = self.world_aabb(&id)?;
                    let (start, size) = if horizontal { (r.x, r.width) } else { (r.y, r.height) };
                    items.push((id, start, size));
                }
                items.sort_by(|a, b| (a.1 + a.2 / 2.).total_cmp(&(b.1 + b.2 / 2.)));
                let last = items.len() - 1;
                let gap = spacing.unwrap_or_else(|| {
                    let occupied: f64 = items[..last].iter().map(|i| i.2).sum();
                    (items[last].1 - items[0].1 - occupied) / last as f64
                });
                let mut next = items[0].1 + items[0].2 + gap;
                let end = if spacing.is_some() { items.len() } else { last };
                for (id, start, size) in &items[1..end] {
                    let d = next - start;
                    let delta = if horizontal { Vec2 { x: d, y: 0. } } else { Vec2 { x: 0., y: d } };
                    let (parent, _) = self.ancestry(self.nodes[id].parent.as_deref())?;
                    let v = parent.inverse().ok_or_else(parent_error)?.linear_apply(delta);
                    let n = self.edit(id, rev);
                    n.props.x += v.x;
                    n.props.y += v.y;
                    next += size + gap;
                }
            }
            Command::CreatePage {
                id,
                name,
                index,
                background,
            } => {
                let index = index.unwrap_or(self.pages.len());
                require(index <= self.pages.len(), "index")?;
                let id = self.allocate_prefixed(id, "p")?;
                let name = pages::page_name(
                    &name.unwrap_or_else(|| format!("Page {}", self.pages.len() + 1)),
                )?;
                require(background.as_deref().is_none_or(model::color), "color")?;
                created.push(id.clone());
                self.pages.insert(
                    index,
                    Arc::new(Page {
                        id,
                        name,
                        mode_overrides: Default::default(),
                        guides: vec![],
                        background,
                        roots: vec![],
                    }),
                );
            }
            Command::RenamePage { id, name } => {
                let i = self.page_index(&id)?;
                Arc::make_mut(&mut self.pages[i]).name = pages::page_name(&name)?;
            }
            Command::SetPageGuides { id, guides } => {
                let i = self.page_index(&id)?;
                let mut seen = HashSet::new();
                require(guides.iter().all(|g| valid_id(&g.id) && seen.insert(&g.id) && g.position.is_finite()), "guides")?;
                Arc::make_mut(&mut self.pages[i]).guides = guides;
            }
            Command::SetLayoutGrids { id, grids } => {
                self.ancestry(Some(&id))?;
                require(matches!(self.get(&id)?.kind, NodeKind::Frame { .. }), "frame")?;
                let node = self.edit(&id, rev);
                node.props.layout_grids = grids;
                node.validate_visuals()?;
            }
            Command::SetPageBackground { id, color } => {
                let i = self.page_index(&id)?;
                require(color.as_deref().is_none_or(model::color), "color")?;
                Arc::make_mut(&mut self.pages[i]).background = color;
            }
            Command::ReorderPage { id, index } => {
                let i = self.page_index(&id)?;
                require(index < self.pages.len(), "index")?;
                let page = self.pages.remove(i);
                self.pages.insert(index, page);
            }
            Command::DuplicatePage { id, new_id, name } => {
                self.duplicate_page(&id, new_id, name, rev, created)?
            }
            Command::DeletePage { id } => {
                let i = self.page_index(&id)?;
                require(self.pages.len() > 1, "page")?;
                self.guard_delete(&self.pages[i].roots)?;
                let page = self.pages.remove(i);
                for root in &page.roots {
                    for key in self.subtree(root) {
                        self.nodes.remove(&key);
                        self.retired.insert(key);
                    }
                }
                self.retired.insert(id);
            }
            Command::SetDocumentName { name } => self.name = name,
            _ => unreachable!("not a document command"),
        }
        if let Some(old) = bound {
            for target in old.bindings.keys() {
                if target.changed(&old.props, &self.nodes[&old.id].props) {
                    self.edit(&old.id, rev).props.bindings.remove(target);
                    self.invalidate_index();
                }
            }
        }
        self.track_fields(tracked, rev);
        Ok(())
    }
}

fn pivot_offset(turn: Affine, point: Point, pivot: Point) -> Point {
    let delta = Point { x: point.x - pivot.x, y: point.y - pivot.y };
    let rotated = turn.apply(delta);
    Point { x: pivot.x + rotated.x, y: pivot.y + rotated.y }
}

pub(crate) fn full_scan_oracle() -> bool {
    #[cfg(test)]
    {
        FULL_SCAN.get()
    }
    #[cfg(not(test))]
    {
        false
    }
}

#[cfg(test)]
thread_local! { static FULL_SCAN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

#[cfg(test)]
mod differential {
    use super::*;
    use proptest::prelude::*;
    use serde_json::{Value, json};

    fn compare(indexed: &Session, oracle: &Session, batch: Value) {
        let commands: Vec<Command> = serde_json::from_value(batch).unwrap();
        let (a, b) = (indexed.snapshot(), oracle.snapshot());
        let left = indexed.dispatch(Origin::Ui, commands.clone(), None);
        FULL_SCAN.set(true);
        let right = oracle.dispatch(Origin::Ui, commands, None);
        FULL_SCAN.set(false);
        assert_eq!(
            left.map(|r| r.changed_ids).unwrap(),
            right.map(|r| r.changed_ids).unwrap()
        );
        let (x, y) = (indexed.snapshot(), oracle.snapshot());
        let json = |d: &Document| {
            let mut value = serde_json::to_value(d).unwrap();
            value.as_object_mut().unwrap().remove("id"); // Independent session UUIDs.
            value
        };
        assert_eq!(json(&x.document), json(&y.document));
        for (id, node) in &x.document.nodes {
            if let Some(old) = a.document.nodes.get(id) {
                assert_eq!(
                    Arc::ptr_eq(old, node),
                    Arc::ptr_eq(&b.document.nodes[id], &y.document.nodes[id]),
                    "{id}"
                );
            }
        }
    }

    #[test]
    fn sibling_reflow_resizes_main_and_live_copy() {
        let (indexed, oracle) = (Session::new(), Session::new());
        let run = |batch| compare(&indexed, &oracle, batch);
        run(json!([
            {"type":"create_node","id":"outer","node":{"kind":"frame","width":300,"layout":{"direction":"horizontal"}}},
            {"type":"create_node","id":"spacer","parent":"outer","node":{"kind":"rectangle","width":50}},
            {"type":"create_node","id":"main","parent":"outer","node":{"kind":"frame","layout_sizing":{"horizontal":"fill"},"layout":{"direction":"horizontal"}}},
            {"type":"create_node","id":"inner","parent":"main","node":{"kind":"rectangle","layout_sizing":{"horizontal":"fill"}}},
            {"type":"create_component","ids":["main"]},
            {"type":"create_instance","component":"main","id":"copy","x":0,"y":0}
        ]));
        assert_eq!(indexed.node("copy").unwrap().node.width, 250.);
        run(json!([{"type":"update_node","id":"spacer","patch":{"width":150}}]));
        assert_eq!(indexed.node("copy").unwrap().node.width, 150.);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(32))]
        #[test]
        fn indexed_matches_full_scan(steps in prop::collection::vec((0..12u8, 1..200u32), 12..36)) {
            let (indexed, oracle) = (Session::new(), Session::new());
            let run = |batch| compare(&indexed, &oracle, batch);
            run(json!([
                {"type":"create_node","id":"a","node":{"kind":"rectangle"}},
                {"type":"create_component","ids":["a"],"id":"main"},
                {"type":"create_instance","component":"main","id":"inner","x":0,"y":0},
                {"type":"create_component","ids":["inner"],"id":"outer"},
                {"type":"create_instance","component":"outer","id":"copy","x":0,"y":0},
                {"type":"create_node","id":"flow","node":{"kind":"frame","layout":{"direction":"vertical"}}},
                {"type":"create_node","id":"text","parent":"flow","node":{"kind":"text","content":"abc","sizing":"auto_width"}},
                {"type":"create_node","id":"path","parent":"flow","node":{"kind":"path","path":"M0 0 L20 10 L10 20 Z"}},
                {"type":"create_node","id":"box","parent":"flow","node":{"kind":"rectangle"}},
                {"type":"group_nodes","ids":["path","box"],"id":"group"},
                {"type":"create_component","ids":["flow"]},
                {"type":"create_instance","component":"flow","id":"flow_copy","x":100,"y":100}
            ]));
            let child = |id: &str| indexed.node(id).unwrap().node.kind.children()[0].clone();
            let outer_leaf = child(&child("copy"));
            let inner_leaf = child("inner");
            let patch = |id: &str, p: Value| json!([{"type":"update_node","id":id,"patch":p}]);
            run(patch(&outer_leaf, json!({"x":9})));
            let before = indexed.snapshot();
            run(patch("a", json!({"x":23,"width":60})));
            let after = indexed.snapshot();
            assert!(Arc::ptr_eq(before.document.derived.index.get().unwrap(),
                                after.document.derived.index.get().unwrap()));
            assert!(oracle.snapshot().document.derived.index.get().is_none());
            for (op,v) in steps {
                match op {
                    0..=2 => run(patch("a",json!({"x":v,"width":v}))),
                    3 => run(patch(&inner_leaf,json!({"width":v}))),
                    4 => run(patch(&outer_leaf,json!({"x":v}))),
                    5 => run(patch("text",json!({"content":format!("word {v}")}))),
                    6 => run(patch("box",json!({"width":v}))),
                    7 => run(patch("path",json!({"rotation":v}))),
                    8 => run(json!([{"type":"reset_overrides","ids":["copy"]}])),
                    9 => {
                        run(json!([{"type":"undo"}]));
                        run(json!([{"type":"redo"}]));
                    }
                    10 => run(json!([{"type":"duplicate_nodes","ids":["copy"]}])),
                    _ => run(json!([{"type":"update_node","id":"a","patch":{"x":v}},
                                    {"type":"update_node","id":"text","patch":{"font_size":v}}])),
                }
            }
        }
    }
}
