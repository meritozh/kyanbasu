use crate::{require, DispatchError, ResultOf};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
};

pub type NodeId = String;
pub type NodeStore = HashMap<NodeId, Arc<Node>>;
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Document {
    pub version: u32,
    pub id: String,
    pub name: String,
    pub next_id: u64,
    pub roots: Vec<NodeId>,
    pub nodes: NodeStore,
    // Persist tombstones so that client ids cannot alias deleted nodes after reopen.
    pub(crate) retired: BTreeSet<NodeId>,
}
impl Default for Document {
    fn default() -> Self {
        Self {
            version: crate::file::CURRENT_VERSION,
            id: uuid::Uuid::new_v4().to_string(),
            name: crate::default_document_name().into(),
            next_id: 1,
            roots: vec![],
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
    Solid {
        color: String,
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stroke {
    pub paint: Paint,
    pub width: f32,
    pub align: StrokeAlign,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DropShadow {
    pub color: String,
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    #[serde(default = "yes")]
    pub visible: bool,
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
    Frame,
    Group,
    #[default]
    Rectangle,
    Ellipse,
    Text,
}
fn yes() -> bool {
    true
}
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
    Frame {
        #[serde(default)]
        children: Vec<NodeId>,
        #[serde(default = "yes")]
        clip_content: bool,
    },
    #[schemars(skip)]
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
            Self::Frame { .. } => Kind::Frame,
            Self::Group { .. } => Kind::Group,
            Self::Rectangle => Kind::Rectangle,
            Self::Ellipse => Kind::Ellipse,
            Self::Text { .. } => Kind::Text,
        }
    }
    pub fn children(&self) -> &[NodeId] {
        match self { Self::Frame { children, .. } | Self::Group { children } => children, _ => &[] }
    }
    pub fn children_mut(&mut self) -> Option<&mut Vec<NodeId>> {
        match self {
            Self::Frame { children, .. } | Self::Group { children } => Some(children),
            _ => None,
        }
    }
    pub fn accepts_child(&self, _child: &NodeKind) -> bool {
        matches!(self, Self::Frame { .. } | Self::Group { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct NodeInit {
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
    pub shadow: Option<DropShadow>,
}
impl Default for NodeInit {
    fn default() -> Self {
        Self {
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
            shadow: None,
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
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "nullable")]
    pub shadow: Option<Option<DropShadow>>,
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
        if let Some(value) = p.name {
            self.name = value;
        }
        if let Some(value) = p.x {
            self.x = value;
        }
        if let Some(value) = p.y {
            self.y = value;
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
        if let Some(value) = p.stroke {
            self.stroke = value;
        }
        if let Some(value) = p.shadow {
            self.shadow = value;
        }
        if let Some(value) = p.clip_content {
            let NodeKind::Frame { clip_content, .. } = &mut self.kind else {
                return Err(DispatchError::invalid("clip_content", "expected a frame"));
            };
            *clip_content = value;
        }
        if let NodeKind::Text {
            content,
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
                *content = value;
            }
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
        require(self.rotation.is_finite(), "rotation")?;
        if matches!(self.kind, NodeKind::Group { .. }) {
            require(self.fills.is_empty() && self.stroke.is_none() && self.shadow.is_none() && self.corner_radius == [0.; 4], "group")?;
        }
        require(unit(self.opacity), "opacity")?;
        require(
            self.corner_radius.iter().all(|r| r.is_finite() && *r >= 0.)
                && (matches!(self.kind, NodeKind::Frame { .. } | NodeKind::Rectangle)
                    || self.corner_radius == [0.; 4]),
            "corner_radius",
        )?;
        for paint in &self.fills {
            paint.validate()?;
        }
        if let Some(s) = &self.stroke {
            require(s.width.is_finite() && s.width >= 0., "stroke.width")?;
            s.paint.validate()?;
        }
        if let Some(s) = &self.shadow {
            require(
                !matches!(self.kind, NodeKind::Text { .. })
                    && [s.x, s.y, s.blur, s.spread].into_iter().all(f32::is_finite)
                    && s.blur >= 0.
                    && color(&s.color),
                "shadow",
            )?;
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
fn color(s: &str) -> bool {
    s.len() == 9 && s.starts_with('#') && s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
}
impl Paint {
    fn validate(&self) -> ResultOf<()> {
        match self {
            Self::Solid { color: c } => require(color(c), "color"),
            Self::LinearGradient { from, to, stops } => {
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
