use crate::*;
use std::{collections::HashSet, sync::Arc};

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
    fn ancestry<'a>(&'a self, mut id: Option<&'a str>) -> ResultOf<(Point, usize)> {
        let mut p = Point::default();
        let mut depth = 0;
        while let Some(key) = id {
            let n = self.get(key)?;
            if n.locked {
                return Err(DispatchError::new(
                    ErrorKind::Locked,
                    format!("{key} is locked"),
                ));
            }
            p.x += n.x;
            p.y += n.y;
            depth += 1;
            id = n.parent.as_deref();
        }
        Ok((p, depth))
    }
    fn target(&self, parent: Option<&str>) -> ResultOf<(Point, usize)> {
        if let Some(id) = parent
            && !matches!(self.get(id)?.kind, NodeKind::Frame { .. })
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
            let NodeKind::Frame { children, .. } = &mut self.edit(id, rev).props.kind else {
                unreachable!("validated frame")
            };
            children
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
                    let origin = self.ancestry(Some(id))?.0;
                    let n = self.edit(id, rev);
                    if preserve_world && n.parent != parent {
                        n.props.x = origin.x - dest.x;
                        n.props.y = origin.y - dest.y;
                        n.validate()?;
                    }
                    n.parent = parent.clone();
                }
                let list = self.siblings(parent.as_deref(), rev);
                let i = index.unwrap_or(list.len());
                require(i <= list.len(), "index")?;
                list.splice(i..i, ids);
            }
            Command::SetDocumentName { name } => self.name = name,
            _ => unreachable!("not a document command"),
        }
        Ok(())
    }
}
