use crate::{
    Blur, DropShadow, NodeInit, NodeKind, ResultOf, document::valid_id, model::color, require,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub type Axis = crate::DistributionAxis;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RulerGuide {
    pub id: String,
    pub axis: Axis,
    pub position: f64,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Constraint {
    #[default]
    Start,
    End,
    Both,
    Center,
    Scale,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Constraints {
    pub horizontal: Constraint,
    pub vertical: Constraint,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BlendMode {
    PassThrough,
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Effect {
    pub id: String,
    #[serde(default = "crate::model::yes")]
    pub visible: bool,
    #[serde(flatten)]
    pub kind: EffectKind,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum EffectKind {
    DropShadow { shadow: DropShadow },
    InnerShadow { shadow: DropShadow },
    LayerBlur { blur: Blur },
    BackgroundBlur { blur: Blur },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GridAlign {
    Start,
    Center,
    End,
    Stretch,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LayoutGrid {
    Uniform {
        id: String,
        size: f64,
        offset: f64,
        color: String,
        visible: bool,
    },
    Columns {
        id: String,
        count: u16,
        gutter: f64,
        margin: f64,
        align: GridAlign,
        size: Option<f64>,
        color: String,
        visible: bool,
    },
    Rows {
        id: String,
        count: u16,
        gutter: f64,
        margin: f64,
        align: GridAlign,
        size: Option<f64>,
        color: String,
        visible: bool,
    },
}

impl NodeInit {
    pub fn shadows(&self, inner: bool) -> impl Iterator<Item = &DropShadow> {
        self.effects.iter().filter(|e| e.visible).filter_map(move |e| match &e.kind {
            EffectKind::DropShadow { shadow } if !inner => Some(shadow),
            EffectKind::InnerShadow { shadow } if inner => Some(shadow),
            _ => None,
        })
    }
    pub fn shadow(&self) -> Option<&DropShadow> {
        self.shadows(false).next()
    }
    pub fn layer_blur(&self) -> Option<Blur> {
        self.effects.iter().find_map(|e| match e.kind {
            EffectKind::LayerBlur { blur } if e.visible => Some(blur),
            _ => None,
        })
    }
    pub fn background_blur(&self) -> Option<Blur> {
        self.effects.iter().find_map(|e| match e.kind {
            EffectKind::BackgroundBlur { blur } if e.visible => Some(blur),
            _ => None,
        })
    }
    pub(crate) fn validate_visuals(&self) -> ResultOf<()> {
        let group = matches!(self.kind, NodeKind::Group { .. });
        let frame = matches!(
            self.kind,
            NodeKind::Frame { .. } | NodeKind::Instance { .. }
        );
        require(
            frame || group || self.blend_mode != BlendMode::PassThrough,
            "blend_mode",
        )?;
        require(self.effects.len() <= 16, "effects")?;
        let mut ids = HashSet::new();
        let mut blurs = [false; 2];
        for e in &self.effects {
            require(valid_id(&e.id) && ids.insert(&e.id), "effects.id")?;
            require(
                !group || matches!(e.kind, EffectKind::LayerBlur { .. }),
                "group",
            )?;
            match &e.kind {
                EffectKind::LayerBlur { blur } | EffectKind::BackgroundBlur { blur } => {
                    let i = usize::from(matches!(e.kind, EffectKind::BackgroundBlur { .. }));
                    require(
                        !blurs[i] && (0. ..=256.).contains(&blur.radius),
                        "effects.blur",
                    )?;
                    blurs[i] = true;
                }
                EffectKind::DropShadow { shadow: s } | EffectKind::InnerShadow { shadow: s } => {
                    require(
                        [s.x, s.y, s.blur, s.spread].into_iter().all(f32::is_finite)
                            && s.blur >= 0.
                            && color(&s.color),
                        "shadow",
                    )?;
                }
            }
        }
        require(frame || self.layout_grids.is_empty(), "layout_grids")?;
        ids.clear();
        for grid in &self.layout_grids {
            let (id, c, ok) = match grid {
                LayoutGrid::Uniform {
                    id,
                    size,
                    offset,
                    color,
                    ..
                } => (
                    id,
                    color,
                    size.is_finite() && *size > 0. && offset.is_finite(),
                ),
                LayoutGrid::Rows {
                    id,
                    count,
                    gutter,
                    margin,
                    size,
                    color,
                    ..
                }
                | LayoutGrid::Columns {
                    id,
                    count,
                    gutter,
                    margin,
                    size,
                    color,
                    ..
                } => (
                    id,
                    color,
                    (1..=256).contains(count)
                        && [gutter, margin]
                            .into_iter()
                            .all(|v| v.is_finite() && *v >= 0.)
                        && size.is_none_or(|v| v.is_finite() && v > 0.),
                ),
            };
            require(
                valid_id(id) && ids.insert(id) && color(c) && ok,
                "layout_grids",
            )?;
        }
        Ok(())
    }
}
