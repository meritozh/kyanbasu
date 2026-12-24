use crate::document::valid_id;
use crate::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    sync::Arc,
};

mod target;
pub use target::BindTarget;

pub type CollectionId = String;
pub type ModeId = String;
pub type VariableId = String;
pub const MAX_ALIAS_DEPTH: usize = 16;
type Modes = BTreeMap<CollectionId, ModeId>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VariableStore {
    pub collections: Vec<VariableCollection>,
    pub variables: BTreeMap<VariableId, Variable>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VariableCollection {
    pub id: CollectionId,
    pub name: String,
    pub modes: Vec<VariableMode>,
    pub default_mode: ModeId,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VariableMode {
    pub id: ModeId,
    pub name: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Variable {
    pub id: VariableId,
    pub name: String,
    pub collection: CollectionId,
    pub kind: VariableType,
    pub values: BTreeMap<ModeId, VariableValue>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VariableType {
    Color,
    Number,
    String,
    Boolean,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VariableValue {
    Color(String),
    Number(f64),
    String(String),
    Boolean(bool),
    Alias(VariableId),
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ModeTarget {
    Page(PageId),
    Node(NodeId),
}

fn invalid() -> DispatchError {
    DispatchError::invalid("variable", "invalid variable, mode or alias chain")
}
impl VariableStore {
    fn collection(&self, id: &str) -> ResultOf<&VariableCollection> {
        self.collections
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(invalid)
    }
    pub(crate) fn check_modes(&self, modes: &Modes) -> ResultOf<()> {
        for (id, mode) in modes {
            require(
                self.collection(id)?.modes.iter().any(|m| m.id == *mode),
                "variable",
            )?;
        }
        Ok(())
    }
    pub(crate) fn validate(&self) -> ResultOf<()> {
        let mut ids = BTreeSet::new();
        for c in &self.collections {
            let mut modes = BTreeSet::new();
            require(
                valid_id(&c.id)
                    && ids.insert(&c.id)
                    && !c.name.trim().is_empty()
                    && c.modes.iter().all(|m| {
                        valid_id(&m.id) && !m.name.trim().is_empty() && modes.insert(&m.id)
                    })
                    && modes.contains(&c.default_mode),
                "variable",
            )?;
        }
        let mut depths = HashMap::new();
        for (id, v) in &self.variables {
            let c = self.collection(&v.collection)?;
            require(
                valid_id(id)
                    && id == &v.id
                    && !v.name.trim().is_empty()
                    && v.values.len() == c.modes.len()
                    && c.modes.iter().all(|m| v.values.contains_key(&m.id)),
                "variable",
            )?;
            self.depth(v, 0, &mut depths)?;
        }
        Ok(())
    }
    // Check every mode, including inactive edges. Memoize shared alias tails.
    fn depth<'a>(
        &'a self,
        v: &'a Variable,
        level: usize,
        depths: &mut HashMap<&'a str, usize>,
    ) -> ResultOf<usize> {
        require(level <= MAX_ALIAS_DEPTH, "variable")?;
        if let Some(d) = depths.get(v.id.as_str()) {
            return Ok(*d);
        }
        let mut depth = 0;
        for value in v.values.values() {
            let kind = match value {
                VariableValue::Color(s) => {
                    require(model::color(s), "variable")?;
                    VariableType::Color
                }
                VariableValue::Number(n) => {
                    require(n.is_finite(), "variable")?;
                    VariableType::Number
                }
                VariableValue::String(_) => VariableType::String,
                VariableValue::Boolean(_) => VariableType::Boolean,
                VariableValue::Alias(id) => {
                    let next = self.variables.get(id).ok_or_else(invalid)?;
                    depth = depth.max(1 + self.depth(next, level + 1, depths)?);
                    next.kind
                }
            };
            require(kind == v.kind && depth <= MAX_ALIAS_DEPTH, "variable")?;
        }
        depths.insert(&v.id, depth);
        Ok(depth)
    }
    fn resolve<'a>(&'a self, mut id: &'a str, modes: &Modes) -> ResultOf<&'a VariableValue> {
        for _ in 0..=MAX_ALIAS_DEPTH {
            let v = self.variables.get(id).ok_or_else(invalid)?;
            let c = self.collection(&v.collection)?;
            let mode = modes.get(&c.id).unwrap_or(&c.default_mode);
            match v.values.get(mode).ok_or_else(invalid)? {
                VariableValue::Alias(next) => id = next,
                value => return Ok(value),
            }
        }
        Err(invalid())
    }
}

impl Document {
    pub(crate) fn put_collection(&mut self, c: VariableCollection, create: bool) -> ResultOf<()> {
        let store = Arc::make_mut(&mut self.variables);
        let old = store.collections.iter_mut().find(|v| v.id == c.id);
        require(old.is_none() == create, "variable")?;
        if let Some(old) = old {
            // A newly added mode starts from the previous default.
            for v in store
                .variables
                .values_mut()
                .filter(|v| v.collection == c.id)
            {
                let default = v.values[&old.default_mode].clone();
                v.values = c
                    .modes
                    .iter()
                    .map(|m| {
                        (
                            m.id.clone(),
                            v.values.get(&m.id).unwrap_or(&default).clone(),
                        )
                    })
                    .collect();
            }
            *old = c;
        } else {
            store.collections.push(c);
        }
        store.validate()
    }
    fn local_field(&mut self, id: &str, field: OverrideField, rev: u64) {
        if let Some(owner) = self.owner(id) {
            let source = self.nodes[id].source.clone();
            if let NodeKind::Instance {
                component,
                overrides,
                ..
            } = &mut self.edit(&owner, rev).props.kind
            {
                overrides
                    .entry(source.unwrap_or_else(|| component.clone()))
                    .or_default()
                    .insert(field);
            }
        }
    }
    pub(crate) fn set_mode(
        &mut self,
        target: ModeTarget,
        collection: String,
        mode: Option<String>,
        rev: u64,
    ) -> ResultOf<()> {
        self.variables.collection(&collection)?;
        let modes = match target {
            ModeTarget::Page(id) => {
                let i = self.page_index(&id)?;
                &mut Arc::make_mut(&mut self.pages[i]).mode_overrides
            }
            ModeTarget::Node(id) => {
                self.ancestry(Some(&id))?;
                require(
                    matches!(
                        self.nodes[&id].kind,
                        NodeKind::Frame { .. } | NodeKind::Instance { .. }
                    ),
                    "mode_overrides",
                )?;
                self.local_field(&id, OverrideField::ModeOverrides, rev);
                &mut self.edit(&id, rev).props.mode_overrides
            }
        };
        if let Some(mode) = mode {
            modes.insert(collection, mode);
        } else {
            modes.remove(&collection);
        }
        Ok(())
    }
    pub(crate) fn bind(
        &mut self,
        ids: &[NodeId],
        target: BindTarget,
        variable: Option<String>,
        rev: u64,
    ) -> ResultOf<()> {
        require(!ids.is_empty(), "ids")?;
        self.check_ids(ids)?;
        for id in ids {
            self.ancestry(Some(id))?;
            if let Some(v) = &variable {
                let value = self.variables.resolve(v, &Modes::new())?;
                target.write(&mut self.nodes[id].props.clone(), value)?;
                self.edit(id, rev)
                    .props
                    .bindings
                    .insert(target.clone(), v.clone());
            } else {
                require(self.nodes[id].bindings.contains_key(&target), "binding")?;
                self.edit(id, rev).props.bindings.remove(&target);
            }
            self.local_field(id, target.field(), rev);
        }
        Ok(())
    }
    pub(crate) fn remove_variables(
        &mut self,
        id: String,
        collection: bool,
        rev: u64,
    ) -> ResultOf<()> {
        let old = self.variables.clone();
        let mut removed = BTreeSet::new();
        if collection {
            old.collection(&id)?;
            removed.extend(
                old.variables
                    .values()
                    .filter(|v| v.collection == id)
                    .map(|v| v.id.clone()),
            );
            for page in &mut self.pages {
                if page.mode_overrides.contains_key(&id) {
                    Arc::make_mut(page).mode_overrides.remove(&id);
                }
            }
        } else {
            require(old.variables.contains_key(&id), "variable")?;
            removed.insert(id.clone());
        }
        let store = Arc::make_mut(&mut self.variables);
        if collection {
            store.collections.retain(|c| c.id != id);
        }
        store.variables.retain(|key, _| !removed.contains(key));
        // Materialize broken alias edges in each surviving mode. A cross-collection
        // alias may have different results per subtree, so freeze its consumers too.
        let mut affected = removed.clone();
        for v in store.variables.values_mut() {
            for (mode, value) in &mut v.values {
                if let VariableValue::Alias(key) = value
                    && removed.contains(key)
                {
                    *value = old
                        .resolve(key, &Modes::from([(v.collection.clone(), mode.clone())]))?
                        .clone();
                }
            }
        }
        loop {
            let count = affected.len();
            for v in old.variables.values() {
                if v.values.values().any(
                    |value| matches!(value,VariableValue::Alias(key) if affected.contains(key)),
                ) {
                    affected.insert(v.id.clone());
                }
            }
            if affected.len() == count {
                break;
            }
        }
        for key in self.nodes.keys().cloned().collect::<Vec<_>>() {
            if collection && self.nodes[&key].mode_overrides.contains_key(&id) {
                self.edit(&key, rev).props.mode_overrides.remove(&id);
            }
            let targets: Vec<_> = self.nodes[&key]
                .bindings
                .iter()
                .filter(|(_, v)| affected.contains(*v))
                .map(|(t, _)| t.clone())
                .collect();
            for t in targets {
                self.local_field(&key, t.field(), rev);
                self.edit(&key, rev).props.bindings.remove(&t);
            }
        }
        Ok(())
    }
    pub(crate) fn validate_variable_refs(&self, n: &Node) -> ResultOf<()> {
        if !n.mode_overrides.is_empty() {
            require(
                matches!(n.kind, NodeKind::Frame { .. } | NodeKind::Instance { .. }),
                "mode_overrides",
            )?;
            self.variables.check_modes(&n.mode_overrides)?;
        }
        if !n.bindings.is_empty() {
            let mut props = n.props.clone();
            for (target, id) in &n.bindings {
                target.write(&mut props, self.variables.resolve(id, &Modes::new())?)?;
            }
        }
        Ok(())
    }
    pub(crate) fn resolve_bindings(
        &mut self,
        originals: &mut HashMap<NodeId, Arc<Node>>,
        captured: &mut HashSet<NodeId>,
    ) -> ResultOf<bool> {
        if self.variables.variables.is_empty() {
            return Ok(false);
        }
        // Structural edits and token writes invalidate the index. Ordinary
        // edits only need the dirty roots, including projected copies.
        let dirty = &self.derived.dirty;
        let roots = (!dirty.full && !dirty.structural).then(|| {
            dirty
                .nodes
                .iter()
                .filter(|id| self.nodes.contains_key(*id))
                .map(|id| self.tree_root(id).to_owned())
                .collect::<HashSet<_>>()
        });
        if dirty.structural {
            self.derived.index.take();
        }
        let index = self
            .derived
            .index
            .get_or_init(|| Arc::new(document_index::DocIndex::build(self)))
            .clone();
        let mut changed = false;
        let mut stack: Vec<(NodeId, Modes)> = Vec::new();
        for id in &index.bound_nodes {
            if roots
                .as_ref()
                .is_some_and(|roots| !roots.contains(self.tree_root(id)))
            {
                continue;
            }
            let n = &self.nodes[id];
            let mut path = vec![id.clone()];
            let mut parent = n.parent.as_ref();
            while let Some(p) = parent {
                path.push(p.clone());
                parent = self.nodes[p].parent.as_ref();
            }
            path.reverse();
            let common = stack
                .iter()
                .zip(&path)
                .take_while(|((a, _), b)| a == *b)
                .count();
            stack.truncate(common);
            for key in path.into_iter().skip(common) {
                let mut modes = if let Some((_, m)) = stack.last() {
                    m.clone()
                } else {
                    self.pages[self.page_index(&index.node_to_page[id])?]
                        .mode_overrides
                        .clone()
                };
                modes.extend(self.nodes[&key].mode_overrides.clone());
                stack.push((key, modes));
            }
            let mut props = n.props.clone();
            for (target, v) in &n.bindings {
                target.write(
                    &mut props,
                    self.variables.resolve(v, &stack.last().unwrap().1)?,
                )?;
            }
            if props != n.props {
                props.validate()?;
                // A layout pass may allocate the old size again. Retain only
                // changed nodes and siblings in trees that can actually reflow.
                let root = &stack[0].0;
                if index.root_flags[root].reflows() && captured.insert(root.clone()) {
                    for key in self.subtree(root) {
                        originals
                            .entry(key)
                            .or_insert_with_key(|k| self.nodes[k].clone());
                    }
                }
                originals.entry(id.clone()).or_insert_with(|| n.clone());
                self.edit(id, n.rev).props = props;
                changed = true;
            }
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests;
