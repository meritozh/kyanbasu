use base64::prelude::*;
use crate::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{BufReader, BufWriter, Write},
    path::Path,
    sync::Arc,
};
use tempfile::NamedTempFile;

pub const CURRENT_VERSION: u32 = 9;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileData {
    format: String,
    version: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    images: BTreeMap<String, String>,
    document: Tree,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Tree {
    variables: Arc<VariableStore>,
    id: String,
    name: String,
    next_id: u64,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    retired: BTreeSet<NodeId>,
    pages: Vec<FilePage>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FilePage {
    mode_overrides: BTreeMap<CollectionId, ModeId>,
    id: PageId,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    background: Option<String>,
    #[serde(default)]
    guides: Vec<RulerGuide>,
    children: Vec<Value>,
}

fn io(e: impl std::fmt::Display) -> DispatchError {
    DispatchError::new(ErrorKind::Io, e.to_string())
}
fn parse(e: serde_json::Error) -> DispatchError {
    if e.is_io() {
        io(e)
    } else {
        DispatchError::invalid("file", e.to_string())
    }
}
fn v1_to_v2(value: &mut Value) -> ResultOf<()> {
    value["version"] = Value::from(2);
    Ok(())
}
fn v2_to_v3(value: &mut Value) -> ResultOf<()> {
    value["version"] = Value::from(3);
    Ok(())
}
fn v3_to_v4(value: &mut Value) -> ResultOf<()> {
    value["version"] = Value::from(4);
    Ok(())
}
fn v4_to_v5(value: &mut Value) -> ResultOf<()> {
    value["version"] = Value::from(5);
    Ok(())
}
fn v5_to_v6(value: &mut Value) -> ResultOf<()> {
    let doc = value
        .get_mut("document")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| DispatchError::invalid("document", "expected object"))?;
    require(!doc.contains_key("pages"), "pages")?;
    let children = doc
        .remove("children")
        .ok_or_else(|| DispatchError::invalid("children", "missing"))?;
    let mut used: BTreeSet<_> = doc
        .get("retired")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut stack = vec![&children];
    while let Some(list) = stack.pop() {
        for node in list.as_array().into_iter().flatten() {
            if let Some(id) = node["id"].as_str() {
                used.insert(id);
            }
            if let Some(kids) = node.get("children") {
                stack.push(kids);
            }
        }
    }
    let mut n = 1;
    while used.contains(format!("p{n}").as_str()) {
        n += 1;
    }
    let next = doc
        .get("next_id")
        .and_then(Value::as_u64)
        .unwrap_or_default();
    require(next > 0, "next_id")?;
    doc.insert("next_id".into(), Value::from(next.max(n + 1)));
    doc.insert(
        "pages".into(),
        serde_json::json!([{"id":format!("p{n}"),"name":"Page 1","children":children}]),
    );
    value["version"] = Value::from(6);
    Ok(())
}
fn v6_to_v7(value: &mut Value) -> ResultOf<()> {
    fn visit(node: &mut Value) -> ResultOf<()> {
        let obj = node
            .as_object_mut()
            .ok_or_else(|| DispatchError::invalid("children", "expected node"))?;
        let mut effects = vec![];
        for (key, id, kind, payload) in [
            (
                "background_blur",
                "legacy_bg_blur",
                "background_blur",
                "blur",
            ),
            ("shadow", "legacy_shadow", "drop_shadow", "shadow"),
            ("layer_blur", "legacy_layer_blur", "layer_blur", "blur"),
        ] {
            if let Some(mut data) = obj.remove(key).filter(|v| !v.is_null()) {
                let visible = data
                    .as_object_mut()
                    .and_then(|o| o.remove("visible"))
                    .unwrap_or(Value::Bool(true));
                effects.push(
                    serde_json::json!({"kind":kind,"id":id,"visible":visible,(payload):data}),
                );
            }
        }
        obj.insert("effects".into(), Value::Array(effects));
        let container = matches!(
            obj.get("kind").and_then(Value::as_str),
            Some("frame" | "group" | "instance")
        );
        obj.insert(
            "blend_mode".into(),
            if container { "pass_through" } else { "normal" }.into(),
        );
        obj.insert(
            "constraints".into(),
            serde_json::json!({"horizontal":"start","vertical":"start"}),
        );
        obj.insert("layout_grids".into(), Value::Array(vec![]));
        for key in ["flip_x", "flip_y"] {
            obj.insert(key.into(), false.into());
        }
        if let Some(masks) = obj.get_mut("overrides").and_then(Value::as_object_mut) {
            for mask in masks.values_mut().filter_map(Value::as_array_mut) {
                for field in mask {
                    if matches!(
                        field.as_str(),
                        Some("shadow" | "layer_blur" | "background_blur")
                    ) {
                        *field = "effects".into();
                    }
                }
            }
        }
        if let Some(children) = obj.get_mut("children").and_then(Value::as_array_mut) {
            for child in children {
                visit(child)?;
            }
        }
        Ok(())
    }
    let pages = value
        .get_mut("document")
        .and_then(|d| d.get_mut("pages"))
        .and_then(Value::as_array_mut)
        .ok_or_else(|| DispatchError::invalid("pages", "expected pages"))?;
    for page in pages {
        let obj = page
            .as_object_mut()
            .ok_or_else(|| DispatchError::invalid("page", "expected object"))?;
        obj.insert("guides".into(), Value::Array(vec![]));
        if let Some(children) = obj.get_mut("children").and_then(Value::as_array_mut) {
            for child in children {
                visit(child)?;
            }
        }
    }
    value["version"] = 7.into();
    Ok(())
}
fn v7_to_v8(value: &mut Value) -> ResultOf<()> {
    fn visit(node: &mut Value) -> ResultOf<()> {
        require(node.is_object(), "node")?;
        node["export_presets"] = Value::Array(vec![]);
        if node["kind"] == "text" {
            node["spans"] = Value::Array(vec![]);
            for key in ["italic", "underline", "strikethrough"] {
                node[key] = false.into();
            }
        }
        if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
            for child in children { visit(child)?; }
        }
        Ok(())
    }
    for page in value.pointer_mut("/document/pages").and_then(Value::as_array_mut)
        .ok_or_else(|| DispatchError::invalid("pages", "expected pages"))? {
        for node in page.get_mut("children").and_then(Value::as_array_mut).into_iter().flatten() {
            visit(node)?;
        }
    }
    value["version"] = 8.into();
    Ok(())
}
fn v8_to_v9(value: &mut Value) -> ResultOf<()> {
    fn visit(node: &mut Value) -> ResultOf<()> {
        require(node.is_object(), "node")?;
        for key in ["mode_overrides", "bindings", "prop_bindings"] {
            node[key] = serde_json::json!({});
        }
        node["slot_id"] = Value::Null;
        if node["kind"] == "frame" {
            node["component_set"] = Value::Null;
            if let Some(main) = node.get_mut("component").filter(|v| v.is_object()) {
                main["properties"] = serde_json::json!({});
                main["variant_values"] = serde_json::json!({});
            }
        } else if node["kind"] == "instance" {
            node["prop_values"] = serde_json::json!({});
        }
        if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
            for child in children { visit(child)?; }
        }
        Ok(())
    }
    require(value["document"].is_object(), "document")?;
    value["document"]["variables"] = serde_json::json!({"collections": [], "variables": {}});
    for page in value.pointer_mut("/document/pages").and_then(Value::as_array_mut)
        .ok_or_else(|| DispatchError::invalid("pages", "expected pages"))? {
        require(page.is_object(), "page")?;
        page["mode_overrides"] = serde_json::json!({});
        for node in page.get_mut("children").and_then(Value::as_array_mut).into_iter().flatten() {
            visit(node)?;
        }
    }
    value["version"] = 9.into();
    Ok(())
}
fn migrate(value: &mut Value, from: u32) -> ResultOf<()> {
    let mut version = from;
    while version < CURRENT_VERSION {
        match version {
            1 => v1_to_v2(value)?,
            2 => v2_to_v3(value)?,
            3 => v3_to_v4(value)?,
            4 => v4_to_v5(value)?,
            5 => v5_to_v6(value)?,
            6 => v6_to_v7(value)?,
            7 => v7_to_v8(value)?,
            8 => v8_to_v9(value)?,
            _ => return Err(DispatchError::invalid("version", "unsupported migration")),
        }
        version += 1;
    }
    Ok(())
}
impl Document {
    pub(crate) fn nested(&self, ids: &[NodeId], depth: usize) -> Vec<Value> {
        if depth == 0 {
            return vec![];
        }
        ids.iter()
            .map(|id| {
                let node = &self.nodes[id];
                let mut value = serde_json::to_value(node).expect("validated node");
                value.as_object_mut().unwrap().remove("parent");
                if !node.kind.children().is_empty() {
                    let children = node.kind.children();
                    value["children"] = Value::Array(self.nested(children, depth - 1));
                }
                value
            })
            .collect()
    }
    pub(crate) fn save(&self, path: &Path, store: &ImageStore) -> ResultOf<()> {
        require(
            path.extension().is_some_and(|ext| ext == "kyan"),
            "path.extension",
        )?;
        let refs: BTreeSet<_> = self.nodes.values().flat_map(|n| n.image_refs()).cloned().collect();
        let mut images = BTreeMap::new();
        for hash in refs {
            let data = store.get(&hash).ok_or_else(|| DispatchError::invalid("image", "missing blob"))?;
            images.insert(hash, BASE64_STANDARD.encode(&data.encoded));
        }
        let data = FileData {
            images,
            format: "kyanbasu".into(),
            version: self.version,
            document: Tree {
                variables: self.variables.clone(),
                id: self.id.clone(),
                name: self.name.clone(),
                next_id: self.next_id,
                retired: self.retired.clone(),
                pages: self
                    .pages
                    .iter()
                    .map(|p| FilePage {
                        mode_overrides: p.mode_overrides.clone(),
                        id: p.id.clone(),
                        name: p.name.clone(),
                        background: p.background.clone(),
                        guides: p.guides.clone(),
                        children: self.nested(&p.roots, usize::MAX),
                    })
                    .collect(),
            },
        };
        let mut temp =
            NamedTempFile::new_in(path.parent().unwrap_or(Path::new("."))).map_err(io)?;
        {
            let mut out = BufWriter::new(temp.as_file_mut());
            serde_json::to_writer_pretty(&mut out, &data).map_err(io)?;
            out.flush().map_err(io)?;
        }
        temp.as_file().sync_all().map_err(io)?;
        temp.persist(path).map_err(io)?;
        Ok(())
    }
    pub(crate) fn open(path: &Path) -> ResultOf<(Self, ImageStore)> {
        let mut value: Value =
            serde_json::from_reader(BufReader::new(File::open(path).map_err(io)?))
                .map_err(parse)?;
        let raw_version = value.get("version").and_then(Value::as_u64).unwrap_or(0);
        let version = u32::try_from(raw_version).unwrap_or(u32::MAX);
        if version == 0 || raw_version > u64::from(CURRENT_VERSION) {
            return Err(DispatchError::invalid(
                "version",
                format!("saved by a newer Kyanbasu (version {raw_version}); this build reads up to {CURRENT_VERSION}"),
            ));
        }
        migrate(&mut value, version)?;
        let data: FileData = serde_json::from_value(value).map_err(parse)?;
        require(data.format == "kyanbasu", "format")?;
        require(data.version == CURRENT_VERSION, "version")?;
        let Tree {
            variables,
            id,
            name,
            next_id,
            retired,
            pages,
        } = data.document;
        let mut doc = Self {
            derived: Default::default(),
            version: CURRENT_VERSION,
            variables,
            id,
            name,
            next_id,
            retired,
            nodes: NodeStore::new(),
            pages: vec![],
        };
        for p in pages {
            let roots = p
                .children
                .into_iter()
                .map(|child| doc.import(child, None))
                .collect::<ResultOf<_>>()?;
            doc.pages.push(Arc::new(Page {
                mode_overrides: p.mode_overrides,
                id: p.id,
                name: p.name,
                background: p.background,
                guides: p.guides,
                roots,
            }));
        }
        doc.derived.dirty.full = true;
        doc.invalidate_index();
        doc.validate()?;
        let images = ImageStore::default();
        for (hash, text) in data.images {
            let bytes = image_bytes(&text)?;
            require(images.insert(bytes)? == hash, "image.hash")?;
        }
        images.validate(&doc, &Default::default())?;
        Ok((doc, images))
    }
    fn import(&mut self, mut value: Value, parent: Option<NodeId>) -> ResultOf<NodeId> {
        let obj = value
            .as_object_mut()
            .ok_or_else(|| DispatchError::invalid("children", "expected a node"))?;
        require(!obj.contains_key("parent"), "parent")?;
        let nested = obj.remove("children");
        let mut node: Node = serde_json::from_value(value).map_err(parse)?;
        node.props.normalize_rotation()?;
        node.parent = parent;
        if let Some(nested) = nested {
            let Some(children) = node.props.kind.children_mut() else {
                return Err(DispatchError::invalid(
                    "children",
                    "expected a container",
                ));
            };
            let Value::Array(items) = nested else {
                return Err(DispatchError::invalid("children", "expected an array"));
            };
            for item in items {
                children.push(self.import(item, Some(node.id.clone()))?);
            }
        }
        let id = node.id.clone();
        if self.nodes.insert(id.clone(), Arc::new(node)).is_some() {
            return Err(DispatchError::new(ErrorKind::DuplicateId, id));
        }
        Ok(id)
    }
}

#[test]
fn legacy_effect_overrides_collapse_and_preserve_hidden_entries() {
    use serde_json::json;
    let mut file = json!({"version":6,"document":{"pages":[{"children":[{
        "kind":"instance","component":"c","overrides":{"c":["shadow","layer_blur","background_blur","name"]},
        "shadow":{"visible":false,"x":3,"y":0,"color":"#abcdef99","blur":8,"spread":1},
        "layer_blur":{"radius":4},"background_blur":{"radius":9}
    }]}]}});
    v6_to_v7(&mut file).unwrap();
    let node: NodeInit = serde_json::from_value(file["document"]["pages"][0]["children"][0].take()).unwrap();
    let NodeKind::Instance { overrides, .. } = &node.kind else { panic!() };
    assert_eq!(overrides["c"], BTreeSet::from([OverrideField::Name, OverrideField::Effects]));
    assert_eq!(node.effects.len(), 3);
    assert_eq!(node.effects[1].id, "legacy_shadow");
    assert!(!node.effects[1].visible);
    assert!(node.shadow().is_none());
}
