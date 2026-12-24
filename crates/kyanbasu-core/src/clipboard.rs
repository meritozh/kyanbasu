use crate::*;
use base64::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    sync::Arc,
};

const TAG: &str = "KYAN/1 ";
const LIMIT: usize = 8 << 20;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fragment {
    format: String,
    version: u32,
    source_doc: String,
    origin: Coordinates,
    roots: Vec<NodeId>,
    nodes: Vec<Node>,
    images: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Coordinates {
    x: f64,
    y: f64,
}

fn bounds(doc: &Document, roots: &[NodeId]) -> ResultOf<Rect> {
    let mut rect = doc.world_aabb(&roots[0])?;
    for id in &roots[1..] {
        rect = rect.union(doc.world_aabb(id)?);
    }
    Ok(rect)
}

fn promote_nested_instance(
    doc: &Document,
    id: &str,
    node: &mut Node,
    reroot: &mut HashMap<NodeId, NodeId>,
) -> ResultOf<()> {
    let NodeKind::Instance { component, .. } = &node.kind else {
        return Ok(());
    };
    let component = component.clone();
    let mut ancestors = vec![];
    let mut cur = doc.nodes[id].parent.as_deref();
    while let Some(pid) = cur {
        let p = &doc.nodes[pid];
        if matches!(p.kind, NodeKind::Instance { .. }) {
            ancestors.push(p);
        }
        if p.source.is_none() || p.swap_slot() && doc.owner(id).as_deref() == Some(pid) {
            break;
        }
        cur = p.parent.as_deref();
    }
    ancestors.reverse();
    if ancestors.is_empty() {
        return Ok(());
    }
    // Direct swap children already reference the selected main.
    if node.swap_slot() && let Some(src) = node.source.as_ref()
        && doc.get(src)?.source.is_none()
    {
        let NodeKind::Instance { overrides: outer, .. } = &ancestors[0].kind else {
            unreachable!()
        };
        let mask = components::slot_fields(doc.get(src)?, outer.get(src));
        if let NodeKind::Instance { overrides, .. } = &mut node.props.kind {
            overrides.entry(component).or_default().extend(mask);
        }
        node.props.prop_bindings.clear();
        return Ok(());
    }
    let mut extra: BTreeMap<NodeId, BTreeSet<OverrideField>> = BTreeMap::new();
    for desc in doc.subtree(id) {
        let mut src = doc.nodes[&desc]
            .source
            .clone()
            .ok_or_else(|| DispatchError::invalid("instance", "missing nested source"))?;
        let mut merged = BTreeSet::new();
        for (i, anc) in ancestors.iter().enumerate() {
            if let NodeKind::Instance { overrides, .. } = &anc.kind
                && let Some(mask) = overrides.get(&src)
            {
                merged.extend(mask.iter().copied());
            }
            if desc != id || i + 1 < ancestors.len() {
                src = doc
                    .get(&src)?
                    .source
                    .clone()
                    .ok_or_else(|| DispatchError::invalid("instance", "missing nested source"))?;
            }
        }
        if desc == id {
            merged.remove(&OverrideField::X);
            merged.remove(&OverrideField::Y);
            if !merged.is_empty() {
                extra.entry(component.clone()).or_default().extend(merged);
            }
        } else {
            if !merged.is_empty() {
                extra.entry(src.clone()).or_default().extend(merged);
            }
            reroot.insert(desc, src);
        }
    }
    if let NodeKind::Instance { overrides, .. } = &mut node.props.kind {
        for (k, v) in extra {
            overrides.entry(k).or_default().extend(v);
        }
    }
    Ok(())
}

impl Session {
    pub fn copy_nodes(&self, ids: &[NodeId]) -> ResultOf<String> {
        let snapshot = self.snapshot();
        let doc = &snapshot.document;
        let roots = doc.painter_order(ids)?;
        let rect = bounds(doc, &roots)?;
        let mut nodes = vec![];
        let mut images = BTreeMap::new();
        let mut remaining = LIMIT;
        let mut materialized = HashSet::new();
        let mut reroot = HashMap::new();
        for root in &roots {
            for id in doc.subtree(root) {
                require(nodes.len() < 10_000, "fragment.nodes")?;
                let mut node = (*doc.nodes[&id]).clone();
                if id == *root {
                    let world = doc.world_transform(root)?;
                    let center = world.apply(Point {
                        x: node.width / 2.,
                        y: node.height / 2.,
                    });
                    node.props.x = center.x - node.width / 2.;
                    node.props.y = center.y - node.height / 2.;
                    node.props.set_orientation(world)?;
                    node.parent = None;
                }
                let parent_materialized = node
                    .parent
                    .as_ref()
                    .is_some_and(|p| materialized.contains(p));
                if !parent_materialized {
                    if node.source.is_some() && matches!(node.kind, NodeKind::Instance { .. }) {
                        promote_nested_instance(doc, &id, &mut node, &mut reroot)?;
                    }
                    node.props.source = None;
                } else if let Some(src) = reroot.remove(&id) {
                    node.props.source = Some(src);
                }
                if node.source.is_some() || matches!(node.kind, NodeKind::Instance { .. }) {
                    materialized.insert(id);
                }
                for hash in node.image_refs() {
                    if !images.contains_key(hash) {
                        let data = self
                            .images()
                            .get(hash)
                            .ok_or_else(|| DispatchError::invalid("image", "missing image"))?;
                        let size = data.encoded.len().div_ceil(3) * 4;
                        require(size <= remaining, "fragment.size")?;
                        remaining -= size;
                        images.insert(hash.clone(), BASE64_STANDARD.encode(&data.encoded));
                    }
                }
                nodes.push(node);
            }
        }
        let fragment = Fragment {
            format: "kyanbasu.fragment".into(),
            version: 1,
            source_doc: doc.id.clone(),
            origin: Coordinates {
                x: rect.x,
                y: rect.y,
            },
            roots,
            nodes,
            images,
        };
        let text = serde_json::to_string(&fragment)
            .map_err(|e| DispatchError::invalid("fragment", e.to_string()))?;
        require(text.len() + TAG.len() <= LIMIT, "fragment.size")?;
        Ok(format!("{TAG}{text}"))
    }
}

pub(crate) struct Prepared {
    pub(crate) drop_root: Option<NodeId>,
    tree: Document,
    rect: Rect,
    digest: [u8; 32],
}

pub(crate) fn prepare(text: &str, images: &mut Vec<PreparedImage>) -> ResultOf<Prepared> {
    require(text.len() <= LIMIT, "fragment.size")?;
    let json = text
        .strip_prefix(TAG)
        .ok_or_else(|| DispatchError::invalid("fragment", "expected KYAN/1"))?;
    let f: Fragment = serde_json::from_str(json)
        .map_err(|e| DispatchError::invalid("fragment", e.to_string()))?;
    require(
        f.version == 1 && f.format == "kyanbasu.fragment" && document::valid_id(&f.source_doc),
        "fragment",
    )?;
    require(
        !f.roots.is_empty() && f.nodes.len() <= 10_000,
        "fragment.nodes",
    )?;
    let mut tree = Document::default();
    tree.id = f.source_doc;
    let page = Arc::make_mut(&mut tree.pages[0]);
    page.id = uuid::Uuid::new_v4().to_string();
    page.roots = f.roots;
    for n in f.nodes {
        require(
            tree.nodes.insert(n.id.clone(), Arc::new(n)).is_none(),
            "fragment.id",
        )?;
    }
    tree.validate_tree()?;
    let rect = bounds(&tree, &tree.pages[0].roots)?;
    require(
        (rect.x - f.origin.x).abs() < 1e-6 && (rect.y - f.origin.y).abs() < 1e-6,
        "fragment.origin",
    )?;
    let refs: HashSet<_> = tree.nodes.values().flat_map(|n| n.image_refs()).collect();
    require(refs.len() == f.images.len(), "fragment.images")?;
    for (hash, data) in f.images {
        require(refs.contains(&hash), "fragment.images")?;
        let image = ImageStore::prepare(image_bytes(&data)?)?;
        require(image.hash == hash, "fragment.hash")?;
        images.push(image);
    }
    Ok(Prepared {
        drop_root: None,
        tree,
        rect,
        digest: Sha256::digest(text).into(),
    })
}

#[derive(Clone)]
pub(crate) struct Placement {
    digest: [u8; 32],
    page: PageId,
    delta: f64,
}

fn main(doc: &Document, id: &str) -> bool {
    doc.nodes.get(id).is_some_and(|n| {
        matches!(
            n.kind,
            NodeKind::Frame {
                component: Some(_),
                ..
            }
        ) && n.source.is_none()
    })
}

impl Prepared {
    pub fn insert(
        self,
        doc: &mut Document,
        cmd: &Command,
        state: &mut EditorState,
        last: &mut Option<Placement>,
        rev: u64,
        created: &mut Vec<NodeId>,
    ) -> ResultOf<usize> {
        let Command::PasteNodes {
            page,
            parent,
            at,
            offset,
            ..
        } = cmd
        else {
            unreachable!()
        };
        doc.before_command(cmd)?;
        let dest = doc.destination(parent.as_deref(), page.as_deref())?;
        let page = doc.pages[dest].id.clone();
        let (transform, _) = doc.target(parent.as_deref())?;
        let inv = transform
            .inverse()
            .ok_or_else(|| DispatchError::invalid("parent", "invalid transform"))?;
        let Self { tree, rect, digest, drop_root } = self;
        let roots = &tree.pages[0].roots;
        let same = tree.id == doc.id;
        let delta = if let Some(p) = last
            .as_ref()
            .filter(|p| p.digest == digest && p.page == page)
        {
            p.delta + 16.
        } else {
            16.
        };
        let shift = if let Some(p) = at {
            Point {
                x: p.x - rect.x,
                y: p.y - rect.y,
            }
        } else if let Some(p) = offset {
            *p
        } else if same && roots.iter().all(|id| doc.node_page(id) == Some(&page)) {
            *last = Some(Placement {
                digest,
                page: page.clone(),
                delta,
            });
            Point { x: delta, y: delta }
        } else {
            let camera = if state.active_page == page {
                state.camera
            } else {
                state
                    .page_views
                    .get(&page)
                    .map(|v| v.camera)
                    .unwrap_or_default()
            };
            let center = camera.view_to_world(Point {
                x: state.viewport.width / 2.,
                y: state.viewport.height / 2.,
            });
            Point {
                x: center.x - rect.x - rect.width / 2.,
                y: center.y - rect.y - rect.height / 2.,
            }
        };
        let order: Vec<_> = roots.iter().flat_map(|id| tree.subtree(id)).collect();
        let mut map = HashMap::new();
        for old in &order {
            let mut id = doc.allocate(if old == &roots[0] { drop_root.clone() } else { None })?;
            while tree.nodes.contains_key(&id) {
                id = doc.allocate(None)?;
            }
            map.insert(old.clone(), id.clone());
            created.push(id);
        }
        doc.invalidate_index();
        let mut detached = 0;
        let mut frozen = HashSet::new();
        for old in &order {
            let mut n = (*tree.nodes[old]).clone();
            // Variable IDs are document-local. Keep the materialized values
            // when pasting across documents or after deleting a token.
            if !same || doc.validate_variable_refs(&n).is_err() {
                n.props.bindings.clear();
                n.props.mode_overrides.clear();
            }
            // Resolve references before remapping so unrelated destination IDs
            // cannot capture a foreign swap target.
            let available = |key: &NodeId| main(&tree, key) || same && main(doc, key);
            let defs = match &mut n.props.kind {
                NodeKind::Frame { component: Some(m), .. } => {
                    if n.parent.is_none() {
                        m.variant_values.clear();
                    }
                    Some(&mut m.properties)
                }
                NodeKind::Frame { component_set: Some(s), .. } => Some(&mut s.properties),
                NodeKind::Instance { prop_values, .. } => {
                    prop_values.retain(|_, v| !matches!(v, ComponentPropValue::InstanceSwap(key) if !available(key)));
                    None
                }
                _ => None,
            };
            if let Some(defs) = defs {
                defs.retain(|_, def| {
                    if let ComponentPropDef::InstanceSwap { default, preferred, .. } = def {
                        preferred.retain(available);
                        return available(default);
                    }
                    true
                });
            }
            n.props.remap_variants(&map);
            n.id = map[old].clone();
            n.rev = rev;
            // The outer instance owns overrides for its entire materialized tree.
            let inherited = n.parent.as_ref().is_some_and(|p| frozen.contains(p));
            if inherited {
                frozen.insert(old);
            }
            if let Some(p) = &n.parent {
                let owner = &doc.nodes[&map[p]];
                n.parent = Some(owner.id.clone());
                if owner.source.is_none() && !matches!(owner.kind, NodeKind::Instance { .. }) {
                    n.props.source = None;
                } else if let Some(src) = &mut n.props.source
                    && let Some(id) = map.get(src)
                {
                    *src = id.clone();
                }
            } else {
                n.parent = parent.clone();
                let center = inv.apply(Point {
                    x: n.x + n.width / 2. + shift.x,
                    y: n.y + n.height / 2. + shift.y,
                });
                n.props.x = center.x - n.width / 2.;
                n.props.y = center.y - n.height / 2.;
                let local = inv.mul(n.orientation());
                n.props.set_orientation(local)?;
            }
            if let Some(children) = n.props.kind.children_mut() {
                for child in children {
                    *child = map[child].clone();
                }
            }
            if let NodeKind::Instance {
                component,
                children,
                layout,
                clip_content,
                overrides,
                ..
            } = &mut n.props.kind
            {
                if !inherited && main(&tree, component) {
                    *component = map[component].clone();
                    *overrides = std::mem::take(overrides)
                        .into_iter()
                        .map(|(k, v)| (map.get(&k).cloned().unwrap_or(k), v))
                        .collect();
                } else if inherited || !same || !main(doc, component) {
                    // A frame inside a live outer instance still mirrors its outer main.
                    if inherited || n.props.source.is_none() {
                        frozen.insert(old);
                        n.props.source = None;
                    }
                    n.props.kind = NodeKind::Frame {
                        children: std::mem::take(children),
                        layout: *layout,
                        clip_content: *clip_content,
                        component_set: None,
                        component: None,
                    };
                    detached += 1;
                }
            }
            if frozen.contains(old) {
                n.props.prop_bindings.clear();
            }
            n.validate()?;
            doc.derived.dirty.nodes.insert(n.id.clone());
            doc.nodes.insert(n.id.clone(), Arc::new(n));
        }
        for id in map.values() {
            doc.detach_missing_properties(id, rev);
            // A paired variant may have lost its set or a swap definition.
            if let NodeKind::Instance { component, prop_values, .. } = &doc.nodes[id].kind
                && !prop_values.is_empty()
            {
                let mut retained = prop_values.clone();
                retained.retain(|key, _| doc.definition(component, key).is_some());
                if retained.len() != prop_values.len()
                    && let NodeKind::Instance { prop_values, .. } = &mut doc.edit(id, rev).props.kind
                {
                    *prop_values = retained;
                }
            }
        }
        let ids: Vec<_> = roots.iter().map(|id| map[id].clone()).collect();
        // A paired main can follow its instance in painter order. Compare
        // orientations in destination coordinates once both have been inserted.
        for id in &ids {
            let n = &doc.nodes[id];
            if let NodeKind::Instance { component, .. } = &n.kind
            {
                let main = &doc.nodes[component];
                let changed = [
                    ((main.rotation - n.rotation).abs() > 1e-8, OverrideField::Rotation),
                    (main.flip_x != n.flip_x, OverrideField::FlipX),
                    (main.flip_y != n.flip_y, OverrideField::FlipY),
                ];
                if changed.iter().any(|(diff, _)| *diff) {
                    let n = Arc::make_mut(doc.nodes.get_mut(id).unwrap());
                    if let NodeKind::Instance { component, overrides, .. } = &mut n.props.kind {
                        overrides.entry(component.clone()).or_default()
                            .extend(changed.into_iter().filter_map(|(diff, field)| diff.then_some(field)));
                    }
                }
            }
        }
        doc.siblings(dest, parent.as_deref(), rev)
            .extend(ids.clone());
        doc.validate()?;
        if state.active_page == page {
            state.selection = ids;
        } else {
            state.page_views.entry(page).or_default().selection = ids;
        }
        Ok(detached)
    }
}

// Reuse paste's ID allocation, parent transforms, selection and atomic insertion
// without serializing untrusted XML or manufacturing a public clipboard string.
impl Prepared {
    pub(crate) fn from_svg(nodes: Vec<(Option<usize>, NodeInit)>) -> ResultOf<Self> {
        let mut tree = Document::default();
        for (i, (parent, props)) in nodes.into_iter().enumerate() {
            let id = format!("svg{i}");
            let parent = parent.map(|p| format!("svg{p}"));
            if let Some(p) = &parent {
                let owner = tree.nodes.get_mut(p).ok_or_else(|| DispatchError::invalid("svg.parent", "missing parent"))?;
                Arc::make_mut(owner).props.kind.children_mut()
                    .ok_or_else(|| DispatchError::invalid("svg.parent", "expected container"))?.push(id.clone());
            } else {
                require(i == 0, "svg.root")?;
                Arc::make_mut(&mut tree.pages[0]).roots.push(id.clone());
            }
            tree.nodes.insert(id.clone(), Arc::new(Node { id, parent, props, rev: 0 }));
        }
        tree.validate_tree()?;
        let rect = bounds(&tree, &tree.pages[0].roots)?;
        Ok(Self { drop_root: None, tree, rect, digest: [0; 32] })
    }
}
