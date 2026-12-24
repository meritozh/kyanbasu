use crate::*;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Version {
    pub doc: Arc<Document>,
    // Stable identity of this undo position, independent of publication revision.
    pub token: u64,
}
struct Swap {
    id: NodeId,
    before: Option<Arc<Node>>,
    after: Option<Arc<Node>>,
}
pub(crate) struct Entry {
    pub creation: Option<NodeId>,
    pub label: String,
    pub origin: Origin,
    pub pen: Option<Box<[Option<tools::Pen>; 2]>>,
    swaps: Vec<Swap>,
    roots: Option<[Vec<NodeId>; 2]>,
    names: [String; 2],
    tokens: [u64; 2],
}

pub(crate) fn changed(before: &Document, after: &Document) -> Vec<NodeId> {
    let mut ids: Vec<_> = before
        .nodes
        .iter()
        .filter(|(id, n)| after.nodes.get(*id).is_none_or(|a| !Arc::ptr_eq(a, n)))
        .map(|(id, _)| id.clone())
        .collect();
    ids.extend(
        after
            .nodes
            .keys()
            .filter(|id| !before.nodes.contains_key(*id))
            .cloned(),
    );
    ids.sort_unstable();
    ids
}
impl Entry {
    pub(crate) fn image_refs(&self) -> impl Iterator<Item = &String> {
        self.swaps.iter().flat_map(|s| s.before.iter().chain(&s.after))
            .flat_map(|n| n.image_refs())
    }

    pub fn between(a: &Version, b: &Version, label: String, origin: Origin) -> Option<Self> {
        Self::with_pen(a, b, label, origin, None)
    }
    pub fn with_pen(
        a: &Version,
        b: &Version,
        label: String,
        origin: Origin,
        pen: Option<Box<[Option<tools::Pen>; 2]>>,
    ) -> Option<Self> {
        if pen.is_none() && Arc::ptr_eq(&a.doc, &b.doc) {
            return None;
        }
        let (old, new) = (&a.doc, &b.doc);
        let swaps: Vec<_> = changed(old, new)
            .into_iter()
            .map(|id| Swap {
                id: id.clone(),
                before: old.nodes.get(&id).cloned(),
                after: new.nodes.get(&id).cloned(),
            })
            .collect();
        let roots = (old.roots != new.roots).then(|| [old.roots.clone(), new.roots.clone()]);
        if pen.is_none() && swaps.is_empty() && roots.is_none() && old.name == new.name {
            return None;
        }
        Some(Self {
            creation: None,
            label,
            origin,
            pen,
            swaps,
            roots,
            names: [old.name.clone(), new.name.clone()],
            tokens: [a.token, b.token],
        })
    }
    pub fn draft_only(&self) -> bool {
        self.pen.is_some() && self.tokens[0] == self.tokens[1]
    }
    pub fn restore(&self, v: &mut Version, redo: bool) {
        if self.draft_only() {
            return;
        }
        let i = usize::from(redo);
        let d = Arc::make_mut(&mut v.doc);
        d.invalidate_index();
        for s in &self.swaps {
            if let Some(node) = if redo { &s.after } else { &s.before } {
                d.nodes.insert(s.id.clone(), node.clone());
                d.retired.remove(&s.id);
            } else {
                d.nodes.remove(&s.id);
                d.retired.insert(s.id.clone());
            }
        }
        if let Some(roots) = &self.roots {
            d.roots.clone_from(&roots[i]);
        }
        d.name.clone_from(&self.names[i]);
        v.token = self.tokens[i];
    }
}
