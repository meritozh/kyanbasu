use crate::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub type PropId = String;
type Properties = BTreeMap<PropId, ComponentPropDef>;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComponentSetDef {
    #[serde(default)]
    pub description: String,
    pub variant_axes: Vec<VariantAxis>,
    pub default_variant: NodeId,
    #[serde(default)]
    pub properties: Properties,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VariantAxis {
    pub name: String,
    pub values: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ComponentPropDef {
    Boolean {
        name: String,
        default: bool,
    },
    Text {
        name: String,
        default: String,
    },
    InstanceSwap {
        name: String,
        default: NodeId,
        #[serde(default)]
        preferred: Vec<NodeId>,
    },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ComponentPropValue {
    Boolean(bool),
    Text(String),
    InstanceSwap(NodeId),
}
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PropTarget {
    Visible,
    TextContent,
    InstanceComponent,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OnUnmapped {
    #[default]
    Drop,
    Reject,
}

impl ComponentPropDef {
    fn value(&self) -> ComponentPropValue {
        match self {
            Self::Boolean { default, .. } => ComponentPropValue::Boolean(*default),
            Self::Text { default, .. } => ComponentPropValue::Text(default.clone()),
            Self::InstanceSwap { default, .. } => ComponentPropValue::InstanceSwap(default.clone()),
        }
    }
}
impl NodeInit {
    // Page duplication and pasted subtrees retain external references.
    pub(crate) fn remap_variants(&mut self, map: &HashMap<NodeId, NodeId>) {
        let remap = |key: &mut NodeId| {
            if let Some(new) = map.get(key) {
                key.clone_from(new);
            }
        };
        let defs = match &mut self.kind {
            NodeKind::Frame {
                component_set: Some(set),
                ..
            } => {
                remap(&mut set.default_variant);
                &mut set.properties
            }
            NodeKind::Frame {
                component: Some(main),
                ..
            } => &mut main.properties,
            NodeKind::Instance { prop_values, .. } => {
                for v in prop_values.values_mut() {
                    if let ComponentPropValue::InstanceSwap(key) = v {
                        remap(key);
                    }
                }
                return;
            }
            _ => return,
        };
        for def in defs.values_mut() {
            if let ComponentPropDef::InstanceSwap {
                default, preferred, ..
            } = def
            {
                remap(default);
                preferred.iter_mut().for_each(remap);
            }
        }
    }
    pub(crate) fn swap_slot(&self) -> bool {
        self.prop_bindings
            .contains_key(&PropTarget::InstanceComponent)
    }
    pub(crate) fn owns(&self, field: OverrideField) -> bool {
        match field {
            OverrideField::Visible => self.prop_bindings.contains_key(&PropTarget::Visible),
            OverrideField::Content => self.prop_bindings.contains_key(&PropTarget::TextContent),
            _ => false,
        }
    }
    fn set_def(&self) -> Option<&ComponentSetDef> {
        if let NodeKind::Frame { component_set, .. } = &self.kind {
            component_set.as_ref()
        } else {
            None
        }
    }
    fn main_def(&self) -> Option<&ComponentDef> {
        if let NodeKind::Frame { component, .. } = &self.kind {
            component.as_ref()
        } else {
            None
        }
    }
    fn defs_mut(&mut self) -> ResultOf<&mut Properties> {
        match &mut self.kind {
            NodeKind::Frame {
                component: Some(main),
                ..
            } => Ok(&mut main.properties),
            NodeKind::Frame {
                component_set: Some(set),
                ..
            } => Ok(&mut set.properties),
            _ => Err(invalid()),
        }
    }
}
fn invalid() -> DispatchError {
    DispatchError::invalid(
        "component",
        "expected a valid main, set or property reference",
    )
}
impl Document {
    fn enclosing_main(&self, n: &Node) -> Option<&Node> {
        let mut parent = n.parent.as_deref();
        while let Some(id) = parent {
            let p = self.nodes.get(id)?;
            if p.main_def().is_some() {
                return Some(p);
            }
            parent = p.parent.as_deref();
        }
        None
    }
    fn set_for(&self, main: &Node) -> Option<&ComponentSetDef> {
        self.nodes.get(main.parent.as_ref()?)?.set_def()
    }
    pub(crate) fn definition(&self, main: &str, id: &str) -> Option<&ComponentPropDef> {
        let n = self.nodes.get(main)?;
        n.main_def()?
            .properties
            .get(id)
            .or_else(|| self.set_for(n)?.properties.get(id))
    }
    // Structural edits can take a variant or a bound descendant out of scope.
    pub(crate) fn detach_missing_properties(&mut self, id: &str, rev: u64) {
        let n = &self.nodes[id];
        if n.source.is_some() {
            return;
        }
        if !n.prop_bindings.is_empty() {
            let main = self.enclosing_main(n);
            let mut bindings = n.prop_bindings.clone();
            bindings.retain(|target, key| matches!(
                (target, main.and_then(|m| self.definition(&m.id, key)), &n.kind),
                (PropTarget::Visible, Some(ComponentPropDef::Boolean { .. }), _)
                | (PropTarget::TextContent, Some(ComponentPropDef::Text { .. }), NodeKind::Text { .. })
                | (PropTarget::InstanceComponent, Some(ComponentPropDef::InstanceSwap { .. }), NodeKind::Instance { .. })
            ));
            if bindings != n.prop_bindings {
                self.edit(id, rev).props.prop_bindings = bindings;
            }
        }
    }
    fn check_main(&self, id: &str) -> ResultOf<()> {
        require(
            self.nodes
                .get(id)
                .is_some_and(|n| n.source.is_none() && n.main_def().is_some()),
            "component",
        )
    }
    fn validate_set(&self, n: &Node, set: &ComponentSetDef) -> ResultOf<()> {
        let children = n.kind.children();
        require(
            n.main_def().is_none()
                && n.source.is_none()
                && children.len() >= 2
                && children.contains(&set.default_variant),
            "component_set",
        )?;
        let mut names = HashSet::new();
        require(!set.variant_axes.is_empty(), "variant_axes")?;
        for a in &set.variant_axes {
            require(
                !a.name.trim().is_empty()
                    && names.insert(&a.name)
                    && !a.values.is_empty()
                    && a.values.iter().all(|s| !s.trim().is_empty())
                    && a.values.iter().collect::<HashSet<_>>().len() == a.values.len(),
                "variant_axes",
            )?;
        }
        let mut seen = BTreeSet::new();
        for child in children {
            let main = self.nodes[child].main_def().ok_or_else(invalid)?;
            let tuple = &main.variant_values;
            require(
                tuple.len() == names.len()
                    && set
                        .variant_axes
                        .iter()
                        .all(|a| tuple.get(&a.name).is_some_and(|v| a.values.contains(v)))
                    && seen.insert(tuple),
                "variant_values",
            )?;
            require(
                main.properties
                    .keys()
                    .all(|id| !set.properties.contains_key(id)),
                "prop_id",
            )?;
        }
        Ok(())
    }
    // Alternative targets are dependencies of the authored nested instance.
    pub(crate) fn swap_edges(&self) -> ResultOf<HashMap<NodeId, Vec<NodeId>>> {
        let mut edges = HashMap::<NodeId, Vec<NodeId>>::new();
        let mut swaps = HashMap::<(&str, &str), Vec<&str>>::new();
        for n in self.nodes.values().filter(|n| n.source.is_none()) {
            if let Some(set) = n.set_def() {
                self.validate_set(n, set)?;
            }
            if let Some(defs) = n
                .main_def()
                .map(|m| &m.properties)
                .or_else(|| n.set_def().map(|s| &s.properties))
            {
                for (id, def) in defs {
                    let name = match def {
                        ComponentPropDef::Boolean { name, .. }
                        | ComponentPropDef::Text { name, .. } => name,
                        ComponentPropDef::InstanceSwap {
                            name,
                            default,
                            preferred,
                        } => {
                            for key in std::iter::once(default).chain(preferred) {
                                self.check_main(key)?;
                            }
                            name
                        }
                    };
                    require(document::valid_id(id) && !name.trim().is_empty(), "prop_id")?;
                }
            }
            if let NodeKind::Instance {
                component,
                prop_values,
                ..
            } = &n.kind
            {
                for (id, value) in prop_values {
                    let def = self.definition(component, id).ok_or_else(invalid)?;
                    require(
                        std::mem::discriminant(&def.value()) == std::mem::discriminant(value),
                        "value",
                    )?;
                    if let ComponentPropValue::InstanceSwap(target) = value {
                        self.check_main(target)?;
                        swaps.entry((component, id)).or_default().push(target);
                    }
                }
            }
        }
        for n in self
            .nodes
            .values()
            .filter(|n| n.source.is_none() && !n.prop_bindings.is_empty())
        {
            let main = self.enclosing_main(n).ok_or_else(invalid)?;
            for (target, id) in &n.prop_bindings {
                let def = self.definition(&main.id, id).ok_or_else(invalid)?;
                match (target, def, &n.kind) {
                    (PropTarget::Visible, ComponentPropDef::Boolean { .. }, _)
                    | (
                        PropTarget::TextContent,
                        ComponentPropDef::Text { .. },
                        NodeKind::Text { .. },
                    ) => {}
                    (
                        PropTarget::InstanceComponent,
                        ComponentPropDef::InstanceSwap { default, .. },
                        NodeKind::Instance { .. },
                    ) => {
                        let list = edges.entry(n.id.clone()).or_default();
                        list.push(default.clone());
                        if let Some(values) = swaps.get(&(main.id.as_str(), id.as_str())) {
                            list.extend(values.iter().map(|s| s.to_string()));
                        }
                    }
                    _ => return Err(invalid()),
                }
            }
            require(
                !n.bindings.keys().any(|t| n.owns(t.field())),
                "prop_bindings",
            )?;
        }
        Ok(edges)
    }
    pub(crate) fn guard_property_edit(&self, c: &Command) -> ResultOf<()> {
        let denied =
            || DispatchError::invalid("instance", "use set_instance_property for exposed fields");
        match c {
            Command::UpdateNode { id, patch, .. } => {
                let n = self.get(id)?;
                if n.source.is_some()
                    && (patch.prop_bindings.is_some()
                        || patch.slot_id.is_some()
                        || patch.visible.is_some() && n.owns(OverrideField::Visible)
                        || patch.content.is_some() && n.owns(OverrideField::Content))
                {
                    return Err(denied());
                }
            }
            Command::EditText { id, .. }
                if self.get(id)?.source.is_some() && self.get(id)?.owns(OverrideField::Content) =>
            {
                return Err(denied());
            }
            Command::BindVariable { ids, target, .. }
                if ids
                    .iter()
                    .any(|id| self.nodes.get(id).is_some_and(|n| n.owns(target.field()))) =>
            {
                return Err(denied());
            }
            _ => {}
        }
        Ok(())
    }
    pub(crate) fn project_properties(&self, root: &Node, props: &mut NodeInit) -> ResultOf<()> {
        let NodeKind::Instance {
            component,
            prop_values,
            ..
        } = &root.kind
        else {
            unreachable!()
        };
        for (target, id) in &props.prop_bindings {
            let Some(def) = self.definition(component, id) else {
                continue;
            };
            let value = prop_values.get(id).cloned().unwrap_or_else(|| def.value());
            match (target, value, &mut props.kind) {
                (PropTarget::Visible, ComponentPropValue::Boolean(v), _) => props.visible = v,
                (
                    PropTarget::TextContent,
                    ComponentPropValue::Text(v),
                    NodeKind::Text { content, spans, .. },
                ) => {
                    *content = v;
                    rich::project(content, spans);
                }
                (
                    PropTarget::InstanceComponent,
                    ComponentPropValue::InstanceSwap(v),
                    NodeKind::Instance {
                        component,
                        overrides,
                        prop_values,
                        ..
                    },
                ) => {
                    if *component != v {
                        *component = v;
                        overrides.clear();
                        prop_values.clear();
                    }
                }
                _ => return Err(invalid()),
            }
        }
        Ok(())
    }
    pub(crate) fn apply_variant(
        &mut self,
        c: Command,
        rev: u64,
        created: &mut Vec<NodeId>,
        warnings: &mut Vec<String>,
    ) -> ResultOf<()> {
        use Command::*;
        match c {
            CreateComponentSet {
                ids,
                id,
                name,
                description,
                axes,
            } => {
                require(
                    ids.len() >= 2 && self.top_level(&ids)?.len() == ids.len(),
                    "ids",
                )?;
                let mut inferred = BTreeMap::<String, Vec<String>>::new();
                for (i, key) in ids.iter().enumerate() {
                    self.ancestry(Some(key))?;
                    self.check_main(key)?;
                    let n = &self.nodes[key];
                    require(self.set_for(n).is_none(), "component_set")?;
                    let mut tuple = n.main_def().unwrap().variant_values.clone();
                    if tuple.is_empty() {
                        for part in n.name.split(',') {
                            if let Some((a, b)) = part.split_once('=') {
                                require(
                                    tuple.insert(a.trim().into(), b.trim().into()).is_none(),
                                    "variant_values",
                                )?;
                            }
                        }
                    }
                    if tuple.is_empty() {
                        if let Some(axes) = &axes {
                            let mut index = i;
                            for axis in axes.iter().rev() {
                                require(!axis.values.is_empty(), "variant_axes")?;
                                tuple.insert(
                                    axis.name.clone(),
                                    axis.values[index % axis.values.len()].clone(),
                                );
                                index /= axis.values.len();
                            }
                        } else {
                            tuple.insert(
                                "Variant".into(),
                                if n.name.trim().is_empty()
                                    || ids.iter().any(|other| {
                                        other != key && self.nodes[other].name == n.name
                                    })
                                {
                                    key.clone()
                                } else {
                                    n.name.clone()
                                },
                            );
                        }
                    }
                    for (a, b) in &tuple {
                        let values = inferred.entry(a.clone()).or_default();
                        if !values.contains(b) {
                            values.push(b.clone());
                        }
                    }
                    let NodeKind::Frame {
                        component: Some(main),
                        ..
                    } = &mut self.edit(key, rev).props.kind
                    else {
                        unreachable!()
                    };
                    main.variant_values = tuple;
                }
                let default_variant = ids[0].clone();
                self.apply(
                    CreateComponent {
                        ids,
                        id,
                        name: Some(name.unwrap_or_else(|| "Component Set".into())),
                        description: None,
                    },
                    rev,
                    created,
                )?;
                let key = created.last().ok_or_else(invalid)?;
                let n = self.edit(key, rev);
                n.props.layout_sizing = LayoutSizing {
                    horizontal: SizingMode::Hug,
                    vertical: SizingMode::Hug,
                };
                let NodeKind::Frame {
                    component,
                    component_set,
                    layout,
                    ..
                } = &mut n.props.kind
                else {
                    unreachable!()
                };
                *component = None;
                *layout = Some(AutoLayout {
                    gap: 16.,
                    ..Default::default()
                });
                *component_set = Some(ComponentSetDef {
                    description: description.unwrap_or_default(),
                    default_variant,
                    properties: Properties::new(),
                    variant_axes: axes.unwrap_or_else(|| {
                        inferred
                            .into_iter()
                            .map(|(name, values)| VariantAxis { name, values })
                            .collect()
                    }),
                });
            }
            UpdateComponentSet {
                id,
                description,
                variant_axes,
                default_variant,
            } => {
                self.ancestry(Some(&id))?;
                let NodeKind::Frame {
                    component_set: Some(set),
                    ..
                } = &mut self.edit(&id, rev).props.kind
                else {
                    return Err(invalid());
                };
                if let Some(v) = description {
                    set.description = v;
                }
                if let Some(v) = variant_axes {
                    set.variant_axes = v;
                }
                if let Some(v) = default_variant {
                    set.default_variant = v;
                }
            }
            DeleteComponentSet { id } => {
                require(self.get(&id)?.set_def().is_some(), "component_set")?;
                self.apply(DeleteNodes { ids: vec![id] }, rev, created)?;
            }
            DefineComponentProperty {
                component,
                id,
                prop,
            } => {
                self.ancestry(Some(&component))?;
                let key = if let Some(id) = id {
                    id
                } else {
                    let key = self.allocate_prefixed(None, "prop")?;
                    created.push(key.clone());
                    key
                };
                let defs = self.edit(&component, rev).props.defs_mut()?;
                require(defs.insert(key, prop).is_none(), "prop_id")?;
            }
            RemoveComponentProperty { component, prop_id } => {
                self.ancestry(Some(&component))?;
                let n = &self.nodes[&component];
                let mains = if n.set_def().is_some() {
                    n.kind.children().to_vec()
                } else {
                    vec![component.clone()]
                };
                require(
                    self.edit(&component, rev)
                        .props
                        .defs_mut()?
                        .remove(&prop_id)
                        .is_some(),
                    "prop_id",
                )?;
                let affected: Vec<_> = self.nodes.values().filter(|n| {
                    let bound = n.prop_bindings.values().any(|v|v==&prop_id)
                        && self.enclosing_main(n).is_some_and(|m|mains.contains(&m.id));
                    let assigned = matches!(&n.kind, NodeKind::Instance { component, prop_values, .. }
                        if mains.contains(component) && prop_values.contains_key(&prop_id));
                    n.source.is_none() && (bound || assigned)
                }).map(|n| n.id.clone()).collect();
                for key in affected {
                    let binding = self
                        .enclosing_main(&self.nodes[&key])
                        .is_some_and(|m| mains.contains(&m.id));
                    let n = self.edit(&key, rev);
                    if binding {
                        n.props.prop_bindings.retain(|_, v| v != &prop_id);
                    }
                    if let NodeKind::Instance {
                        component,
                        prop_values,
                        ..
                    } = &mut n.props.kind
                        && mains.contains(component)
                    {
                        prop_values.remove(&prop_id);
                    }
                }
            }
            SetInstanceProperty { id, prop_id, value } => {
                self.ancestry(Some(&id))?;
                require(self.nodes[&id].source.is_none(), "instance")?;
                let NodeKind::Instance { prop_values, .. } = &mut self.edit(&id, rev).props.kind
                else {
                    return Err(invalid());
                };
                prop_values.insert(prop_id, value);
            }
            ResetInstanceProperties { id, prop_ids } => {
                self.ancestry(Some(&id))?;
                require(self.nodes[&id].source.is_none(), "instance")?;
                let NodeKind::Instance { prop_values, .. } = &mut self.edit(&id, rev).props.kind
                else {
                    return Err(invalid());
                };
                prop_values
                    .retain(|key, _| prop_ids.as_ref().is_some_and(|ids| !ids.contains(key)));
            }
            SetInstanceVariant {
                id,
                values,
                on_unmapped,
            } => self.switch_variant(&id, values, on_unmapped, rev, warnings)?,
            _ => unreachable!(),
        }
        Ok(())
    }
    fn switch_variant(
        &mut self,
        id: &str,
        values: BTreeMap<String, String>,
        policy: OnUnmapped,
        rev: u64,
        warnings: &mut Vec<String>,
    ) -> ResultOf<()> {
        self.ancestry(Some(id))?;
        let root = self.nodes[id].clone();
        require(root.source.is_none(), "instance")?;
        let NodeKind::Instance {
            component,
            overrides,
            prop_values,
            ..
        } = &root.kind
        else {
            return Err(invalid());
        };
        let main = self.get(component)?;
        let parent = self.get(main.parent.as_deref().ok_or_else(invalid)?)?;
        require(parent.set_def().is_some(), "component_set")?;
        let mut tuple = main.main_def().ok_or_else(invalid)?.variant_values.clone();
        tuple.extend(values);
        let next = parent
            .kind
            .children()
            .iter()
            .find(|key| {
                self.nodes[*key]
                    .main_def()
                    .is_some_and(|m| m.variant_values == tuple)
            })
            .ok_or_else(|| DispatchError::invalid("values", "unknown variant"))?
            .clone();
        if next == *component {
            return Ok(());
        }
        let mut unmapped = |key: &str| -> ResultOf<()> {
            let message = format!("unmapped override {key} in {id} switching to {next}");
            if policy == OnUnmapped::Reject {
                return Err(DispatchError::invalid("overrides", message));
            }
            warnings.push(message);
            Ok(())
        };
        let mut retained = prop_values.clone();
        for (key, value) in prop_values {
            if !self.definition(&next, key).is_some_and(|d| {
                std::mem::discriminant(&d.value()) == std::mem::discriminant(value)
            }) {
                unmapped(key)?;
                retained.remove(key);
            }
        }
        let old = self.subtree(component);
        let new = self.subtree(&next);
        let copies: HashMap<_, _> = self
            .subtree(id)
            .into_iter()
            .skip(1)
            .filter_map(|k| Some((self.nodes[&k].source.clone()?, k)))
            .collect();
        let mut masks = BTreeMap::new();
        let mut links = vec![];
        // Include local edits below a swap boundary even when the slot itself
        // has no field mask on the outer instance.
        let mut transfer = overrides.clone();
        for src in old.iter().skip(1) {
            if self.nodes[src].swap_slot()
                && let Some(copy) = copies.get(src)
                && let NodeKind::Instance {
                    overrides: local, ..
                } = &self.nodes[copy].kind
                && !local.is_empty()
            {
                transfer.entry(src.clone()).or_default();
            }
        }
        for (src, fields) in &transfer {
            if src == component {
                masks.insert(next.clone(), fields.clone());
                continue;
            }
            let Some(n) = self.nodes.get(src) else {
                unmapped(src)?;
                continue;
            };
            let unique = |test: &dyn Fn(&Node) -> bool| {
                let matches = |key: &&String| test(&self.nodes[*key]);
                let mut candidates = new.iter().skip(1).filter(matches);
                let key = candidates.next()?;
                (candidates.next().is_none() && old.iter().skip(1).filter(matches).count() == 1)
                    .then(|| key.clone())
            };
            let same = |m: &Node| n.kind.tag() == m.kind.tag();
            let dest = unique(&|m| {
                same(m)
                    && n.prop_bindings
                        .iter()
                        .any(|(t, p)| m.prop_bindings.get(t) == Some(p))
            })
            .or_else(|| unique(&|m| same(m) && n.slot_id.is_some() && n.slot_id == m.slot_id))
            .or_else(|| unique(&|m| same(m) && n.name == m.name));
            let (Some(key), Some(copy)) = (dest, copies.get(src)) else {
                unmapped(src)?;
                continue;
            };
            if masks.contains_key(&key) {
                unmapped(src)?;
                continue;
            }
            let mut mask = fields.clone();
            mask.retain(|f| !self.nodes[&key].owns(*f));
            if mask.len() != fields.len() {
                unmapped(src)?;
            }
            if fields.is_empty() && !self.nodes[&key].swap_slot() {
                unmapped(src)?;
                continue;
            }
            if !mask.is_empty() || fields.is_empty() {
                masks.insert(key.clone(), mask);
                links.push((copy.clone(), key));
            }
        }
        for (copy, key) in links {
            self.edit(&copy, rev).props.source = Some(key);
        }
        let NodeKind::Instance {
            component,
            overrides,
            prop_values,
            ..
        } = &mut self.edit(id, rev).props.kind
        else {
            unreachable!()
        };
        *component = next;
        *overrides = masks;
        *prop_values = retained;
        Ok(())
    }
}
