//! Derived state belongs to a draft and is never part of document identity.
use crate::*;
use std::{
    collections::{BTreeSet, HashMap},
    sync::{Arc, OnceLock},
};

#[derive(Clone, Debug, Default)]
pub(crate) struct Derived {
    pub index: OnceLock<Arc<DocIndex>>,
    pub dirty: DirtySet,
}

// Document equality compares persisted state only.
impl PartialEq for Derived {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct DirtySet {
    pub nodes: BTreeSet<NodeId>,
    pub structural: bool,
    pub full: bool,
}

#[derive(Debug, Default)]
pub(crate) struct DocIndex {
    pub bound_nodes: Vec<NodeId>,
    pub source_to_copies: HashMap<NodeId, Vec<NodeId>>,
    pub component_to_instances: HashMap<NodeId, Vec<NodeId>>,
    pub node_to_page: HashMap<NodeId, PageId>,
    pub root_flags: HashMap<NodeId, RootFlags>,
}

#[derive(Debug, Default)]
pub(crate) struct RootFlags {
    pub has_component: bool,
    pub has_layout: bool,
    pub has_group: bool,
    pub has_path: bool,
    pub has_auto_text: bool,
}

impl RootFlags {
    pub fn reflows(&self) -> bool {
        self.has_layout || self.has_group
    }
}

impl DocIndex {
    pub fn build(doc: &Document) -> Self {
        let mut index = Self::default();
        for page in &doc.pages {
            for root in &page.roots {
                let mut flags = RootFlags::default();
                for id in doc.subtree(root) {
                    index.node_to_page.insert(id.clone(), page.id.clone());
                    let n = &doc.nodes[&id];
                    if !n.bindings.is_empty() {
                        index.bound_nodes.push(id.clone());
                    }
                    if let Some(src) = &n.source {
                        index
                            .source_to_copies
                            .entry(src.clone())
                            .or_default()
                            .push(id.clone());
                    }
                    if let NodeKind::Instance { component, .. } = &n.kind {
                        index
                            .component_to_instances
                            .entry(component.clone())
                            .or_default()
                            .push(id);
                    }
                    flags.has_component |= matches!(
                        n.kind,
                        NodeKind::Frame {
                            component: Some(_),
                            ..
                        }
                    );
                    flags.has_layout |= n.layout().is_some();
                    flags.has_group |= matches!(n.kind, NodeKind::Group { .. });
                    flags.has_path |= matches!(n.kind, NodeKind::Path { .. });
                    if let NodeKind::Text { sizing, .. } = n.kind {
                        flags.has_auto_text |= layout::text_axes(n, sizing).contains(&true);
                    }
                }
                index.root_flags.insert(root.clone(), flags);
            }
        }
        index
    }
}

impl Document {
    pub(crate) fn invalidate_index(&mut self) {
        self.derived.dirty.structural = true;
        self.derived.index.take();
    }

    pub(crate) fn tree_root<'a>(&'a self, mut id: &'a str) -> &'a str {
        while let Some(parent) = self.nodes[id].parent.as_deref() {
            id = parent;
        }
        id
    }
}
