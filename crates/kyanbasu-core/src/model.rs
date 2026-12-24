use crate::{BlendMode, Constraints, Effect, LayoutGrid, RulerGuide, require, DispatchError, ResultOf};
use crate::{BindTarget, CollectionId, ModeId, VariableId, VariableStore};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::Arc,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImageScaleMode {
    #[default]
    Fill,
    Fit,
    Crop,
    Tile,
}

fn default_one() -> f32 { 1. }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Blur {
    pub radius: f32,
}

pub type NodeId = String;
pub type PageId = String;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub id: PageId,
    pub name: String,
    #[serde(default)]
    pub guides: Vec<RulerGuide>,
    #[serde(default)]
    pub mode_overrides: BTreeMap<CollectionId, ModeId>,
    pub roots: Vec<NodeId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
}
pub type NodeStore = HashMap<NodeId, Arc<Node>>;
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Document {
    #[serde(skip)]
    pub(crate) derived: crate::document_index::Derived,
    pub version: u32,
    pub id: String,
    pub name: String,
    pub next_id: u64,
    pub variables: Arc<VariableStore>,
    pub pages: Vec<Arc<Page>>,
    pub nodes: NodeStore,
    // Persist tombstones so that client ids cannot alias deleted nodes after reopen.
    pub(crate) retired: BTreeSet<NodeId>,
}
impl Default for Document {
    fn default() -> Self {
        Self {
            derived: Default::default(),
            version: crate::file::CURRENT_VERSION,
            id: uuid::Uuid::new_v4().to_string(),
            name: crate::default_document_name().into(),
            next_id: 1,
            variables: Arc::default(),
            pages: vec![Arc::new(Page {
                id: "p1".into(),
                name: "Page 1".into(),
                mode_overrides: BTreeMap::new(),
                guides: vec![],
                roots: vec![],
                background: None,
            })],
            nodes: HashMap::new(),
            retired: BTreeSet::new(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GradientStop {
    pub offset: f32,
    pub color: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Paint {
    Image {
        image: String,
        #[serde(default)]
        scale_mode: ImageScaleMode,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transform: Option<[f64; 6]>,
        #[serde(default = "default_one")]
        opacity: f32,
    },
    Solid {
        color: String,
    },
    /// Normalized center and radius endpoint, measured in local points.
    RadialGradient {
        from: [f32; 2],
        to: [f32; 2],
        stops: Vec<GradientStop>,
    },
    LinearGradient {
        from: [f32; 2],
        to: [f32; 2],
        stops: Vec<GradientStop>,
    },
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StrokeAlign {
    Inside,
    #[default]
    Center,
    Outside,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum FillRule {
    #[default]
    NonZero,
    EvenOdd,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum StrokeCap {
    #[default]
    Butt,
    Round,
    Square,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum StrokeJoin {
    #[default]
    Miter,
    Round,
    Bevel,
}
fn default_miter_limit() -> f32 {
    4.
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stroke {
    pub paint: Paint,
    pub width: f32,
    pub align: StrokeAlign,
    #[serde(default)]
    pub dash: Vec<f32>,
    #[serde(default)]
    pub dash_offset: f32,
    #[serde(default)]
    pub cap: StrokeCap,
    #[serde(default)]
    pub join: StrokeJoin,
    #[serde(default = "default_miter_limit")]
    pub miter_limit: f32,
}
impl Default for Stroke {
    fn default() -> Self {
        Self {
            paint: Paint::Solid { color: "#222233ff".into() },
            width: 1.,
            align: StrokeAlign::Center,
            dash: vec![],
            dash_offset: 0.,
            cap: StrokeCap::Butt,
            join: StrokeJoin::Miter,
            miter_limit: default_miter_limit(),
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct StrokePatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paint: Option<Paint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<StrokeAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dash: Option<Vec<f32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dash_offset: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cap: Option<StrokeCap>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub join: Option<StrokeJoin>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub miter_limit: Option<f32>,
}
impl Stroke {
    fn patch(&mut self, p: StrokePatch) {
        if let Some(value) = p.paint { self.paint = value; }
        if let Some(value) = p.width { self.width = value; }
        if let Some(value) = p.align { self.align = value; }
        if let Some(value) = p.dash { self.dash = value; }
        if let Some(value) = p.dash_offset { self.dash_offset = value; }
        if let Some(value) = p.cap { self.cap = value; }
        if let Some(value) = p.join { self.join = value; }
        if let Some(value) = p.miter_limit { self.miter_limit = value; }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DropShadow {
    pub color: String,
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TextSizing {
    Fixed,
    AutoWidth,
    #[default]
    AutoHeight,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Instance,
    Frame,
    Group,
    #[default]
    Rectangle,
    Ellipse,
    Path,
    Text,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LayoutDirection {
    #[default]
    Horizontal,
    Vertical,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PrimaryAlign {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CounterAlign {
    #[default]
    Start,
    Center,
    End,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SizingMode {
    #[default]
    Fixed,
    Hug,
    Fill,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LayoutPositioning {
    #[default]
    Auto,
    Absolute,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct AutoLayout {
    pub direction: LayoutDirection,
    pub gap: f64,
    pub padding: [f64; 4],
    pub primary_align: PrimaryAlign,
    pub counter_align: CounterAlign,
    pub wrap: bool,
    pub counter_gap: f64,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct LayoutSizing {
    pub horizontal: SizingMode,
    pub vertical: SizingMode,
}
fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

pub(crate) fn yes() -> bool {
    true
}
use crate::{PropId, PropTarget, ComponentPropDef, ComponentPropValue, ComponentSetDef};

fn family() -> String {
    "Inter".into()
}
fn size() -> f32 {
    16.
}
fn weight() -> u16 {
    400
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NodeKind {
    Path {
        path: String,
        #[serde(default)]
        fill_rule: FillRule,
    },
    Instance {
        component: NodeId,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        prop_values: BTreeMap<PropId, ComponentPropValue>,
        #[serde(default)]
        children: Vec<NodeId>,
        #[serde(default)]
        clip_content: bool,
        #[serde(default)]
        layout: Option<AutoLayout>,
        #[serde(default)]
        overrides: BTreeMap<NodeId, BTreeSet<OverrideField>>,
    },
    Frame {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        component: Option<ComponentDef>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        component_set: Option<ComponentSetDef>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layout: Option<AutoLayout>,
        #[serde(default)]
        children: Vec<NodeId>,
        #[serde(default = "yes")]
        clip_content: bool,
    },
    Group {
        #[serde(default)]
        children: Vec<NodeId>,
    },
    #[default]
    #[serde(deserialize_with = "no_fields")]
    Rectangle,
    #[serde(deserialize_with = "no_fields")]
    Ellipse,
    Text {
        #[serde(default)]
        content: String,
        #[serde(default)]
        spans: Vec<TextSpan>,
        #[serde(default)]
        italic: bool,
        #[serde(default)]
        underline: bool,
        #[serde(default)]
        strikethrough: bool,

        #[serde(default = "family")]
        font_family: String,
        #[serde(default = "size")]
        font_size: f32,
        #[serde(default = "weight")]
        font_weight: u16,
        /// Absolute line height in document points. None uses the font default.
        line_height: Option<f32>,
        #[serde(default)]
        letter_spacing: f32,
        #[serde(default)]
        align: TextAlign,
        #[serde(default)]
        sizing: TextSizing,
    },
}
// Serde otherwise ignores all extra fields of internally tagged unit variants,
// even with deny_unknown_fields (including illegal child lists on shapes).
pub(crate) fn no_fields<'de, D: Deserializer<'de>>(d: D) -> Result<(), D::Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Empty {}
    Empty::deserialize(d).map(|_| ())
}
impl NodeKind {
    pub fn tag(&self) -> Kind {
        match self {
            Self::Instance { .. } => Kind::Instance,
            Self::Frame { .. } => Kind::Frame,
            Self::Group { .. } => Kind::Group,
            Self::Rectangle => Kind::Rectangle,
            Self::Ellipse => Kind::Ellipse,
            Self::Path { .. } => Kind::Path,
            Self::Text { .. } => Kind::Text,
        }
    }
    pub fn children(&self) -> &[NodeId] {
        match self { Self::Instance { children, .. } | Self::Frame { children, .. } | Self::Group { children } => children, _ => &[] }
    }
    pub fn children_mut(&mut self) -> Option<&mut Vec<NodeId>> {
        match self {
            Self::Instance { children, .. } | Self::Frame { children, .. } | Self::Group { children } => Some(children),
            _ => None,
        }
    }
    pub fn accepts_child(&self, _child: &NodeKind) -> bool {
        matches!(self, Self::Instance { .. } | Self::Frame { .. } | Self::Group { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct NodeInit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<NodeId>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub layout_sizing: LayoutSizing,
    #[serde(default, skip_serializing_if = "is_default")]
    pub layout_positioning: LayoutPositioning,
    #[serde(default, skip_serializing_if = "is_default")]
    pub min_width: Option<f64>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub max_width: Option<f64>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub min_height: Option<f64>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub max_height: Option<f64>,
    #[serde(flatten)]
    pub kind: NodeKind,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub rotation: f64,
    pub corner_radius: [f32; 4],
    pub opacity: f32,
    pub visible: bool,
    pub locked: bool,
    pub fills: Vec<Paint>,
    pub stroke: Option<Stroke>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub flip_x: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub flip_y: bool,
    pub constraints: Constraints,
    pub blend_mode: BlendMode,
    pub effects: Vec<Effect>,
    pub layout_grids: Vec<LayoutGrid>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub mode_overrides: BTreeMap<CollectionId, ModeId>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub bindings: BTreeMap<BindTarget, VariableId>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub prop_bindings: BTreeMap<PropTarget, PropId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot_id: Option<String>,
    pub export_presets: Vec<ExportPreset>,
}
impl Default for NodeInit {
    fn default() -> Self {
        Self {
            source: None,
            layout_sizing: Default::default(),
            layout_positioning: Default::default(),
            min_width: Default::default(),
            max_width: Default::default(),
            min_height: Default::default(),
            max_height: Default::default(),
            kind: NodeKind::Rectangle,
            name: String::new(),
            x: 0.,
            y: 0.,
            width: 100.,
            height: 100.,
            rotation: 0.,
            corner_radius: [0.; 4],
            opacity: 1.,
            visible: true,
            locked: false,
            fills: vec![Paint::Solid {
                color: "#000000ff".into(),
            }],
            stroke: None,
            flip_x: Default::default(),
            flip_y: Default::default(),
            constraints: Default::default(),
            blend_mode: Default::default(),
            effects: Default::default(),
            layout_grids: Default::default(),
            mode_overrides: BTreeMap::new(),
            bindings: BTreeMap::new(),
            prop_bindings: BTreeMap::new(),
            slot_id: None,
            export_presets: vec![],
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Node {
    pub id: NodeId,
    pub parent: Option<NodeId>,
    pub rev: u64,
    #[serde(flatten)]
    pub props: NodeInit,
}
impl std::ops::Deref for Node {
    type Target = NodeInit;
    fn deref(&self) -> &NodeInit {
        &self.props
    }
}

// Missing means leave unchanged. Explicit null removes the property.
fn nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default, deny_unknown_fields)]
pub struct NodePatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prop_bindings: Option<BTreeMap<PropTarget, PropId>>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "nullable")]
    pub slot_id: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant_values: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub component_description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "nullable")]
    pub layout: Option<Option<AutoLayout>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout_sizing: Option<LayoutSizing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout_positioning: Option<LayoutPositioning>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "nullable")]
    pub min_width: Option<Option<f64>>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "nullable")]
    pub max_width: Option<Option<f64>>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "nullable")]
    pub min_height: Option<Option<f64>>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "nullable")]
    pub max_height: Option<Option<f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<[f32; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fills: Option<Vec<Paint>>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "nullable")]
    pub stroke: Option<Option<Stroke>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stroke_patch: Option<StrokePatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill_rule: Option<FillRule>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flip_x: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flip_y: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub constraints: Option<Constraints>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blend_mode: Option<BlendMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effects: Option<Vec<Effect>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout_grids: Option<Vec<LayoutGrid>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clip_content: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strikethrough: Option<bool>,

    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "nullable")]
    pub line_height: Option<Option<f32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub letter_spacing: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<TextAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sizing: Option<TextSizing>,
}
impl NodeInit {
    pub fn layout(&self) -> Option<AutoLayout> {
        match self.kind {
            NodeKind::Instance { layout, .. } | NodeKind::Frame { layout, .. } => layout,
            _ => None,
        }
    }

    pub(crate) fn normalize_rotation(&mut self) -> ResultOf<()> {
        self.rotation = normalize_rotation(self.rotation)?;
        Ok(())
    }
    pub(crate) fn patch(&mut self, p: NodePatch) -> ResultOf<()> {
        if self.locked
            && p != (NodePatch {
                locked: Some(false),
                ..Default::default()
            })
        {
            return Err(DispatchError::new(
                crate::ErrorKind::Locked,
                "unlock the node first",
            ));
        }
        if let Some(v) = p.prop_bindings { self.prop_bindings = v; }
        if let Some(v) = p.slot_id { self.slot_id = v; }
        if let Some(v) = p.variant_values {
            let NodeKind::Frame { component: Some(main), .. } = &mut self.kind else {
                return Err(DispatchError::invalid("component", "expected main"));
            };
            main.variant_values = v;
        }
        if let Some(value) = p.layout_sizing { self.layout_sizing = value; }
        if let Some(value) = p.layout_positioning { self.layout_positioning = value; }
        if let Some(value) = p.min_width { self.min_width = value; }
        if let Some(value) = p.max_width { self.max_width = value; }
        if let Some(value) = p.min_height { self.min_height = value; }
        if let Some(value) = p.max_height { self.max_height = value; }
        if let Some(value) = p.layout {
            if let NodeKind::Instance { layout, .. } | NodeKind::Frame { layout, .. } = &mut self.kind {
                *layout = value;
            } else {
                require(value.is_none(), "layout")?;
            }
        }
        if p.width.is_some() && self.layout_sizing.horizontal != SizingMode::Fixed {
            self.layout_sizing.horizontal = SizingMode::Fixed;
            if let NodeKind::Text { sizing: sizing @ TextSizing::AutoWidth, .. } = &mut self.kind {
                *sizing = TextSizing::AutoHeight;
            }
        }
        if p.height.is_some() && self.layout_sizing.vertical != SizingMode::Fixed {
            self.layout_sizing.vertical = SizingMode::Fixed;
            if let NodeKind::Text { sizing, .. } = &mut self.kind {
                *sizing = TextSizing::Fixed;
            }
        }
        if let Some(value) = p.name {
            self.name = value;
        }
        if let Some(value) = p.x {
            self.x = value;
        }
        if let Some(value) = p.y {
            self.y = value;
        }
        if let NodeKind::Path { path, .. } = &mut self.kind
            && (p.width.is_some() || p.height.is_some())
        {
            let scale = kurbo::Affine::scale_non_uniform(
                p.width.unwrap_or(self.width) / self.width,
                p.height.unwrap_or(self.height) / self.height,
            );
            *path = (scale * crate::path::parse(path)?).to_svg();
        }
        if let Some(value) = p.width {
            self.width = value;
        }
        if let Some(value) = p.height {
            self.height = value;
        }
        if let Some(value) = p.rotation {
            self.rotation = normalize_rotation(value)?;
        }
        if let Some(value) = p.corner_radius {
            self.corner_radius = value;
        }
        if let Some(value) = p.opacity {
            self.opacity = value;
        }
        if let Some(value) = p.visible {
            self.visible = value;
        }
        if let Some(value) = p.locked {
            self.locked = value;
        }
        if let Some(value) = p.fills {
            self.fills = value;
        }
        if let Some(patch) = p.stroke_patch {
            require(p.stroke.is_none(), "stroke_patch")?;
            self.stroke.as_mut().ok_or_else(|| DispatchError::invalid("stroke", "missing stroke"))?.patch(patch);
        }
        if let Some(value) = p.stroke {
            self.stroke = value;
        }
        if let Some(value) = p.flip_x { self.flip_x = value; }
        if let Some(value) = p.flip_y { self.flip_y = value; }
        if let Some(value) = p.constraints { self.constraints = value; }
        if let Some(value) = p.blend_mode { self.blend_mode = value; }
        if let Some(value) = p.effects { self.effects = value; }
        if let Some(value) = p.layout_grids { self.layout_grids = value; }
        if let Some(value) = p.fill_rule {
            let NodeKind::Path { fill_rule, .. } = &mut self.kind else {
                return Err(DispatchError::invalid("fill_rule", "expected a path"));
            };
            *fill_rule = value;
        }
        if let Some(value) = p.component_description {
            let NodeKind::Frame { component: Some(main), .. } = &mut self.kind else {
                return Err(DispatchError::invalid("component_description", "expected a main component"));
            };
            main.description = value;
        }
        if let Some(value) = p.clip_content {
            let (NodeKind::Frame { clip_content, .. } | NodeKind::Instance { clip_content, .. }) = &mut self.kind else {
                return Err(DispatchError::invalid("clip_content", "expected a frame"));
            };
            *clip_content = value;
        }
        if let NodeKind::Text {
            content, spans, italic, underline, strikethrough,
            font_family,
            font_size,
            font_weight,
            line_height,
            letter_spacing,
            align,
            sizing,
        } = &mut self.kind
        {
            if let Some(value) = p.content {
                if *content != value { spans.clear(); }
                *content = value;
            }
            if let Some(value) = p.italic { *italic = value; }
            if let Some(value) = p.underline { *underline = value; }
            if let Some(value) = p.strikethrough { *strikethrough = value; }
            if let Some(value) = p.font_family {
                *font_family = value;
            }
            if let Some(value) = p.font_size {
                *font_size = value;
            }
            if let Some(value) = p.font_weight {
                *font_weight = value;
            }
            if let Some(value) = p.line_height {
                *line_height = value;
            }
            if let Some(value) = p.letter_spacing {
                *letter_spacing = value;
            }
            if let Some(value) = p.align {
                *align = value;
            }
            if let Some(value) = p.sizing {
                *sizing = value;
            }
        } else {
            require(
                p.content.is_none()
                    && p.italic.is_none()
                    && p.underline.is_none()
                    && p.strikethrough.is_none()
                    && p.font_family.is_none()
                    && p.font_size.is_none()
                    && p.font_weight.is_none()
                    && p.line_height.is_none()
                    && p.letter_spacing.is_none()
                    && p.align.is_none()
                    && p.sizing.is_none(),
                "text properties",
            )?;
        }
        self.validate()
    }
    pub fn validate(&self) -> ResultOf<()> {
        let valid = |v: f64| v.is_finite() && v >= 0.;
        if let Some(l) = self.layout() {
            require(valid(l.gap) && valid(l.counter_gap) && l.padding.into_iter().all(valid), "layout")?;
        }
        if [self.layout_sizing.horizontal, self.layout_sizing.vertical].contains(&SizingMode::Hug) {
            require(self.layout().is_some() || matches!(self.kind, NodeKind::Text { .. }), "layout_sizing")?;
        }
        for (min, max, lo, hi) in [
            (self.min_width, self.max_width, "min_width", "max_width"),
            (self.min_height, self.max_height, "min_height", "max_height"),
        ] {
            require(min.is_none_or(valid), lo)?;
            require(max.is_none_or(valid) && min.zip(max).is_none_or(|(a,b)| a <= b), hi)?;
        }
        for (path, value) in [
            ("x", self.x),
            ("y", self.y),
            ("width", self.width),
            ("height", self.height),
        ] {
            require(
                (value as f32).is_finite()
                    && (!matches!(path, "width" | "height") || value >= 0.01),
                path,
            )?;
        }
        if let NodeKind::Path { path, .. } = &self.kind {
            crate::path::parse(path)?;
        }
        require(self.rotation.is_finite(), "rotation")?;
        if matches!(self.kind, NodeKind::Group { .. }) {
            require(self.fills.is_empty() && self.stroke.is_none() && self.corner_radius == [0.; 4], "group")?;
        }
        require(unit(self.opacity), "opacity")?;
        require(
            self.corner_radius.iter().all(|r| r.is_finite() && *r >= 0.)
                && (matches!(self.kind, NodeKind::Instance { .. } | NodeKind::Frame { .. } | NodeKind::Rectangle)
                    || self.corner_radius == [0.; 4]),
            "corner_radius",
        )?;
        for paint in &self.fills {
            paint.validate()?;
        }
        if let Some(s) = &self.stroke {
            require(s.width.is_finite() && s.width >= 0., "stroke.width")?;
            require(s.dash.len() <= 16 && s.dash.iter().all(|d| d.is_finite() && *d >= 0.)
                && (s.dash.is_empty() || s.dash.iter().copied().sum::<f32>() >= 0.1), "stroke.dash")?;
            require(s.dash_offset.is_finite(), "stroke.dash_offset")?;
            require(s.miter_limit.is_finite() && s.miter_limit > 0., "stroke.miter_limit")?;
            s.paint.validate()?;
        }
        self.validate_visuals()?;
        require(self.export_presets.len() <= 16, "export_presets")?;
        for (i, preset) in self.export_presets.iter().enumerate() {
            require(crate::document::valid_id(&preset.id)
                && (0.5..=8.).contains(&preset.scale)
                && !preset.suffix.contains(['/', '\\'])
                && !preset.suffix.contains("..")
                && !preset.suffix.chars().any(char::is_control)
                && self.export_presets[..i].iter().all(|p| p.id != preset.id), "export_presets")?;
        }
        if let NodeKind::Text { content, spans, .. } = &self.kind {
            crate::rich::validate(content, spans)?;
        }
        if let NodeKind::Text {
            font_family,
            font_size,
            font_weight,
            line_height,
            letter_spacing,
            ..
        } = &self.kind
        {
            require(!font_family.trim().is_empty(), "font_family")?;
            require(font_size.is_finite() && *font_size > 0., "font_size")?;
            require((1..=1000).contains(font_weight), "font_weight")?;
            require(
                line_height.is_none_or(|h| h.is_finite() && h > 0.),
                "line_height",
            )?;
            require(letter_spacing.is_finite(), "letter_spacing")?;
        }
        Ok(())
    }
}
fn unit(v: f32) -> bool {
    (0.0..=1.0).contains(&v)
}
pub(crate) fn normalize_rotation(value: f64) -> ResultOf<f64> {
    require(value.is_finite(), "rotation")?;
    let mut value = value.rem_euclid(360.);
    if value > 180. {
        value -= 360.;
    }
    if value == 0. {
        value = 0.;
    }
    Ok(value)
}
pub(crate) fn color(s: &str) -> bool {
    s.len() == 9 && s.starts_with('#') && s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
}
impl Paint {
    fn validate(&self) -> ResultOf<()> {
        match self {
            Self::Image { image, transform, opacity, .. } => {
                require(image.strip_prefix("sha256:").is_some_and(|hex| {
                    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
                }), "image")?;
                require(unit(*opacity), "image.opacity")?;
                require(transform.iter().flatten().all(|&v| (v as f32).is_finite()), "image.transform")
            }
            Self::Solid { color: c } => require(color(c), "color"),
            Self::LinearGradient { from, to, stops } | Self::RadialGradient { from, to, stops } => {
                require(
                    from != to && from.iter().chain(to).copied().all(unit),
                    "gradient endpoints",
                )?;
                require(
                    stops.len() >= 2
                        && stops.iter().all(|s| unit(s.offset) && color(&s.color))
                        && stops.windows(2).all(|w| w[0].offset <= w[1].offset),
                    "gradient stops",
                )
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ComponentDef {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variant_values: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<PropId, ComponentPropDef>,
    #[serde(default)]
    pub description: String,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OverrideField {
    ModeOverrides,
    Name,
    X,
    Y,
    Width,
    Height,
    Rotation,
    CornerRadius,
    Opacity,
    Visible,
    Locked,
    Fills,
    Stroke,
    FlipX,
    FlipY,
    Constraints,
    BlendMode,
    Effects,
    ExportPresets,
    LayoutGrids,
    Layout,
    LayoutSizing,
    LayoutPositioning,
    MinWidth,
    MinHeight,
    MaxWidth,
    MaxHeight,
    ClipContent,
    Path,
    FillRule,
    Content,
    FontFamily,
    FontSize,
    FontWeight,
    TextSpans,
    Italic,
    Underline,
    Strikethrough,
    LineHeight,
    LetterSpacing,
    Align,
    Sizing,
}


#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TextSpan {
    pub start: usize,
    pub end: usize,
    pub style: TextSpanStyle,
}

#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TextSpanStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strikethrough: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub letter_spacing: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_height: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportPreset {
    pub id: String,
    pub format: ExportFormat,
    pub scale: f32,
    pub suffix: String,
    #[serde(default)]
    pub outline_text: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Png,
    Svg,
}
