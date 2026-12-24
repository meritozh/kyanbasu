use crate::*;
use std::{collections::HashMap, sync::Arc};

pub(crate) fn page_name(name: &str) -> ResultOf<String> {
    let name = name.trim();
    require(!name.is_empty() && name.chars().count() <= 128, "name")?;
    Ok(name.to_owned())
}

impl Document {
    pub fn page(&self, id: &str) -> ResultOf<&Page> {
        Ok(&self.pages[self.page_index(id)?])
    }

    pub(crate) fn page_index(&self, id: &str) -> ResultOf<usize> {
        self.pages
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| DispatchError::new(ErrorKind::NotFound, format!("unknown page {id}")))
    }

    pub fn node_page(&self, id: &str) -> Option<&str> {
        if let Some(index) = self.derived.index.get() {
            return index.node_to_page.get(id).map(String::as_str);
        }
        // Between structural commands the index has been invalidated.
        self.nodes.get(id)?;
        let root = self.tree_root(id);
        self.pages
            .iter()
            .find(|p| p.roots.iter().any(|r| r == root))
            .map(|p| p.id.as_str())
    }

    pub(crate) fn containing_page(&self, id: &str) -> usize {
        self.page_index(self.node_page(id).expect("attached node"))
            .unwrap()
    }

    pub(crate) fn destination(&self, parent: Option<&str>, page: Option<&str>) -> ResultOf<usize> {
        if let Some(parent) = parent {
            self.get(parent)?;
            let index = self.containing_page(parent);
            require(page.is_none_or(|p| p == self.pages[index].id), "page")?;
            Ok(index)
        } else {
            self.page_index(
                page.ok_or_else(|| DispatchError::invalid("page", "missing destination"))?,
            )
        }
    }

    pub(crate) fn duplicate_page(
        &mut self,
        id: &str,
        new_id: Option<PageId>,
        name: Option<String>,
        rev: u64,
        created: &mut Vec<NodeId>,
    ) -> ResultOf<()> {
        let index = self.page_index(id)?;
        let mut page = (*self.pages[index]).clone();
        page.name = page_name(&name.unwrap_or_else(|| {
            format!("{} copy", page.name.chars().take(123).collect::<String>())
        }))?;
        page.id = self.allocate_prefixed(new_id, "p")?;
        created.push(page.id.clone());
        // Reserve the new page ID before allocating any cloned nodes.
        self.pages.insert(
            index + 1,
            Arc::new(Page {
                roots: vec![],
                ..page.clone()
            }),
        );
        let mut map = HashMap::new();
        for root in &mut page.roots {
            let old = self.subtree(root);
            *root = self.duplicate(root, None, rev, created)?;
            map.extend(old.into_iter().zip(self.subtree(root)));
        }
        let remap = |id: &mut String| {
            if let Some(new) = map.get(id) {
                id.clone_from(new);
            }
        };
        for new in map.values() {
            let props = &mut self.edit(new, rev).props;
            props.remap_variants(&map);
            if let Some(source) = &mut props.source {
                remap(source);
            }
            if let NodeKind::Instance {
                component,
                overrides,
                ..
            } = &mut props.kind
            {
                remap(component);
                for (mut key, fields) in std::mem::take(overrides) {
                    remap(&mut key);
                    overrides.insert(key, fields);
                }
            }
        }
        self.pages[index + 1] = Arc::new(page);
        Ok(())
    }
}
