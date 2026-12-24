use crate::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FillMode {
    None,
    Solid,
    Linear,
    Radial,
}

/// One inspector operation, resolved against the current draft inside dispatch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PaintEdit {
    AppendFill(Paint),
    FillMode {
        index: usize,
        mode: FillMode,
    },
    FillColor {
        index: usize,
        color: String,
        end: bool,
    },
    StrokeEnabled(bool),
    StrokeColor(String),
    StrokeWidth(f32),
    StrokeAlign(StrokeAlign),
    ShadowVisible(bool),
    ShadowColor(String),
    ShadowX(f32),
    ShadowY(f32),
    ShadowBlur(f32),
    ShadowSpread(f32),
}

fn ink() -> Paint {
    Paint::Solid {
        color: "#222233ff".into(),
    }
}

impl Paint {
    fn endpoint(&mut self, end: bool) -> ResultOf<&mut String> {
        match self {
            Self::Solid { color } if !end => Ok(color),
            Self::Image { .. } => Err(DispatchError::invalid(
                "paint",
                "image paint has no editable color stops",
            )),
            Self::Solid { .. } => Err(DispatchError::invalid("paint", "expected a gradient")),
            Self::LinearGradient { stops, .. } | Self::RadialGradient { stops, .. } => {
                // Validated gradients always have at least two stops.
                let index = if end { stops.len() - 1 } else { 0 };
                Ok(&mut stops[index].color)
            }
        }
    }
}

impl NodeInit {
    fn first_shadow_mut(&mut self) -> ResultOf<(&mut bool, &mut DropShadow)> {
        self.effects
            .iter_mut()
            .find_map(|effect| match &mut effect.kind {
                EffectKind::DropShadow { shadow } => Some((&mut effect.visible, shadow)),
                _ => None,
            })
            .ok_or_else(|| DispatchError::invalid("shadow", "shadow no longer exists"))
    }

    fn set_fill_mode(&mut self, index: usize, mode: FillMode) -> ResultOf<()> {
        // Mixed selections can include the first missing slot.
        require(index <= self.fills.len(), "fills.index")?;
        if mode == FillMode::None {
            if index < self.fills.len() {
                self.fills.remove(index);
            }
            return Ok(());
        }
        if index == self.fills.len() {
            self.fills.push(ink());
        }
        let paint = &mut self.fills[index];
        if matches!(paint, Paint::Image { .. }) {
            *paint = ink();
        }
        let stops = match &*paint {
            Paint::Image { .. } => unreachable!(),
            Paint::Solid { color } => vec![
                GradientStop {
                    offset: 0.,
                    color: color.clone(),
                },
                GradientStop {
                    offset: 1.,
                    color: "#ffffffff".into(),
                },
            ],
            Paint::LinearGradient { .. } if mode == FillMode::Linear => return Ok(()),
            Paint::RadialGradient { .. } if mode == FillMode::Radial => return Ok(()),
            Paint::LinearGradient { stops, .. } | Paint::RadialGradient { stops, .. } => {
                stops.clone()
            }
        };
        *paint = match mode {
            FillMode::None => unreachable!(),
            FillMode::Solid => Paint::Solid {
                color: stops[0].color.clone(),
            },
            FillMode::Linear => Paint::LinearGradient {
                from: [0., 0.],
                to: [1., 1.],
                stops,
            },
            FillMode::Radial => Paint::RadialGradient {
                from: [0.5, 0.5],
                to: [1., 0.5],
                stops,
            },
        };
        Ok(())
    }

    pub(crate) fn edit_paint(&mut self, edit: PaintEdit) -> ResultOf<()> {
        let missing_stroke = || DispatchError::invalid("stroke", "stroke no longer exists");
        match edit {
            PaintEdit::AppendFill(paint) => self.fills.push(paint),
            PaintEdit::FillMode { index, mode } => self.set_fill_mode(index, mode)?,
            PaintEdit::FillColor { index, color, end } => {
                let paint = self.fills.get_mut(index).ok_or_else(|| {
                    DispatchError::invalid("fills.index", "fill no longer exists")
                })?;
                *paint.endpoint(end)? = color;
            }
            PaintEdit::StrokeEnabled(true) => {
                self.stroke.get_or_insert_with(|| Stroke {
                    paint: ink(),
                    width: 1.,
                    align: StrokeAlign::Inside,
                    ..Stroke::default()
                });
            }
            PaintEdit::StrokeEnabled(false) => self.stroke = None,
            PaintEdit::StrokeColor(color) => {
                let stroke = self.stroke.as_mut().ok_or_else(missing_stroke)?;
                *stroke.paint.endpoint(false)? = color;
            }
            PaintEdit::StrokeWidth(width) => {
                self.stroke.as_mut().ok_or_else(missing_stroke)?.width = width
            }
            PaintEdit::StrokeAlign(align) => {
                self.stroke.as_mut().ok_or_else(missing_stroke)?.align = align
            }
            PaintEdit::ShadowVisible(true) => {
                if let Ok((visible, _)) = self.first_shadow_mut() {
                    *visible = true;
                } else {
                    self.effects.push(Effect {
                        id: uuid::Uuid::new_v4().to_string(),
                        visible: true,
                        kind: EffectKind::DropShadow {
                            shadow: DropShadow {
                                color: "#00000040".into(),
                                x: 0.,
                                y: 4.,
                                blur: 12.,
                                spread: 0.,
                            },
                        },
                    });
                }
            }
            PaintEdit::ShadowVisible(false) => *self.first_shadow_mut()?.0 = false,
            PaintEdit::ShadowColor(color) => self.first_shadow_mut()?.1.color = color,
            PaintEdit::ShadowX(x) => self.first_shadow_mut()?.1.x = x,
            PaintEdit::ShadowY(y) => self.first_shadow_mut()?.1.y = y,
            PaintEdit::ShadowBlur(blur) => self.first_shadow_mut()?.1.blur = blur,
            PaintEdit::ShadowSpread(spread) => self.first_shadow_mut()?.1.spread = spread,
        }
        self.validate()
    }
}
