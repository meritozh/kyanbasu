use crate::*;
use std::{collections::{BTreeSet, HashSet}, sync::Arc};

// Bound recursive tree queries and leave room for styles inside serde_json's nesting limit.
const MAX_DEPTH: usize = 48;
fn valid_id(id: &str) -> bool {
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
        let mut seen = HashSet::new();
        let mut pending: Vec<_> = self.roots.iter().map(|id| (id, None, 1)).collect();
        while let Some((id, parent, depth)) = pending.pop() {
            require(depth <= MAX_DEPTH, "depth")?;
            require(seen.insert(id), "duplicate or cyclic child")?;
            let n = self.get(id)?;
            require(n.id == *id && valid_id(id), "id")?;
            require(n.parent.as_ref() == parent, "parent")?;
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
    fn allocate(&mut self, id: Option<NodeId>) -> ResultOf<NodeId> {
        let used = |id: &str| self.nodes.contains_key(id) || self.retired.contains(id);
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
            let id = format!("n{}", self.next_id);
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
    fn ancestry<'a>(&'a self, mut id: Option<&'a str>) -> ResultOf<(Affine, usize)> {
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
                .mul(Affine::rotate_deg(n.rotation))
                .mul(Affine::translate(-n.width / 2., -n.height / 2.));
            transform = local.mul(transform);
            depth += 1;
            id = n.parent.as_deref();
        }
        Ok((transform, depth))
    }
    fn target(&self, parent: Option<&str>) -> ResultOf<(Affine, usize)> {
        if let Some(id) = parent
            && !self.get(id)?.kind.accepts_child(&NodeKind::Rectangle)
        {
            return Err(parent_error());
        }
        self.ancestry(parent)
    }
    fn edit(&mut self, id: &str, rev: u64) -> &mut Node {
        let n = Arc::make_mut(self.nodes.get_mut(id).expect("checked node"));
        n.rev = rev;
        n
    }
    fn siblings(&mut self, parent: Option<&str>, rev: u64) -> &mut Vec<NodeId> {
        if let Some(id) = parent {
            self.edit(id, rev).props.kind.children_mut().expect("validated container")
        } else {
            &mut self.roots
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

    pub fn normalize(&mut self, _dirty: &BTreeSet<NodeId>, measure: &mut dyn Measure) -> bool {
        let mut updates = vec![];
        for (id, node) in &self.nodes {
            let Some((width, height)) = measure.text_size(node) else { continue };
            let NodeKind::Text { sizing, .. } = &node.kind else { continue };
            let width = (*sizing == TextSizing::AutoWidth).then_some(width.max(0.01));
            let height = (*sizing != TextSizing::Fixed).then_some(height.max(0.01));
            if width.is_some_and(|v| (node.width - v).abs() > 0.000_001)
                || height.is_some_and(|v| (node.height - v).abs() > 0.000_001)
            {
                updates.push((id.clone(), width, height));
            }
        }
        for (id, width, height) in updates.iter().cloned() {
            let n = Arc::make_mut(self.nodes.get_mut(&id).expect("measured node"));
            if let Some(width) = width { n.props.width = width; }
            if let Some(height) = height { n.props.height = height; }
        }
        !updates.is_empty()
    }

    fn world_transform(&self, id: &str) -> ResultOf<Affine> {
        let mut chain = vec![];
        let mut current = Some(id);
        while let Some(key) = current {
            let n = self.get(key)?;
            if n.locked { return Err(DispatchError::new(ErrorKind::Locked, format!("{key} is locked"))); }
            chain.push(n);
            current = n.parent.as_deref();
        }
        let mut world = Affine::IDENTITY;
        for n in chain.into_iter().rev() {
            let local = Affine::translate(n.x + n.width / 2., n.y + n.height / 2.)
                .mul(Affine::rotate_deg(n.rotation))
                .mul(Affine::translate(-n.width / 2., -n.height / 2.));
            world = world.mul(local);
        }
        Ok(world)
    }

    fn world_aabb(&self, id: &str) -> ResultOf<Rect> {
        let n = self.get(id)?;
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
            self.siblings(parent.as_deref(), rev)
                .retain(|id| !removed.contains(id));
        }
    }
    fn duplicate(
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
        if let NodeKind::Frame { children, .. } = &mut n.props.kind {
            for child in children {
                *child = self.duplicate(child, Some(n.id.clone()), rev, created)?;
            }
        }
        let id = n.id.clone();
        self.nodes.insert(id.clone(), Arc::new(n));
        Ok(id)
    }
    pub(crate) fn apply(
        &mut self,
        cmd: Command,
        rev: u64,
        created: &mut Vec<NodeId>,
    ) -> ResultOf<()> {
        match cmd {
            Command::CreateNode {
                id,
                parent,
                index,
                mut node,
            } => {
                let (_, depth) = self.target(parent.as_deref())?;
                require(depth < MAX_DEPTH, "depth")?;
                require(node.kind.children().is_empty(), "children")?;
                node.normalize_rotation()?;
                node.validate()?;
                let id = self.allocate(id)?;
                let list = self.siblings(parent.as_deref(), rev);
                let i = index.unwrap_or(list.len());
                require(i <= list.len(), "index")?;
                list.insert(i, id.clone());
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
            Command::UpdateNode { id, patch } => {
                self.ancestry(self.get(&id)?.parent.as_deref())?;
                self.edit(&id, rev).props.patch(patch)?;
            }
            Command::EditPaint { id, edit } => {
                self.ancestry(Some(&id))?;
                self.edit(&id, rev).props.edit_paint(edit)?;
            }
            Command::DeleteNodes { ids } => {
                let mut stack = self.top_level(&ids)?;
                self.detach(&stack, rev);
                while let Some(id) = stack.pop() {
                    let n = self.nodes.remove(&id).unwrap();
                    stack.extend_from_slice(n.kind.children());
                    self.retired.insert(id);
                }
            }
            Command::DuplicateNodes { ids } => {
                for old in self.top_level(&ids)? {
                    let parent = self.nodes[&old].parent.clone();
                    let id = self.duplicate(&old, parent.clone(), rev, created)?;
                    let list = self.siblings(parent.as_deref(), rev);
                    let i = list.iter().position(|k| k == &old).unwrap();
                    list.insert(i + 1, id);
                }
            }
            Command::MoveNodes {
                ids,
                parent,
                index,
                preserve_world,
            } => {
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
                        let world_rot = world.rotation_deg();
                        let parent_rot = parent_world.rotation_deg();
                        n.props.rotation = normalize_rotation(world_rot - parent_rot)?;
                        n.validate()?;
                    }
                    n.parent = parent.clone();
                }
                let list = self.siblings(parent.as_deref(), rev);
                let i = index.unwrap_or(list.len());
                require(i <= list.len(), "index")?;
                list.splice(i..i, ids);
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
                    let parent_rot = parent_world.rotation_deg();
                    let node = self.edit(&id, rev);
                    node.props.x = local.x - node.width / 2.;
                    node.props.y = local.y - node.height / 2.;
                    node.props.rotation = normalize_rotation(world.rotation_deg() + by - parent_rot)?;
                    node.validate()?;
                }
            }
            Command::SetDocumentName { name } => self.name = name,
            _ => unreachable!("not a document command"),
        }
        Ok(())
    }
}

fn pivot_offset(turn: Affine, point: Point, pivot: Point) -> Point {
    let delta = Point { x: point.x - pivot.x, y: point.y - pivot.y };
    let rotated = turn.apply(delta);
    Point { x: pivot.x + rotated.x, y: pivot.y + rotated.y }
}
