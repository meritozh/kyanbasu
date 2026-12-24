use super::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

// Targets double as JSON object keys. Keep the spelling and the coarse
// instance override field together, including for individually bound slots.
macro_rules! targets {
    ($($variant:ident => $name:literal, $field:ident;)*) => {
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
        #[serde(try_from = "String", into = "String")]
        #[schemars(with = "String")]
        pub enum BindTarget {
            $($variant,)*
            FillColor(usize),
            EffectColor(String),
            CornerRadius(usize),
            LayoutPadding(usize),
        }

        impl From<BindTarget> for String {
            fn from(target: BindTarget) -> Self {
                match target {
                    $(BindTarget::$variant => $name.into(),)*
                    BindTarget::FillColor(i) => format!("fill_color:{i}"),
                    BindTarget::EffectColor(id) => format!("effect_color:{id}"),
                    BindTarget::CornerRadius(i) => format!("corner_radius:{i}"),
                    BindTarget::LayoutPadding(i) => format!("layout_padding:{i}"),
                }
            }
        }

        impl TryFrom<String> for BindTarget {
            type Error = &'static str;
            fn try_from(key: String) -> Result<Self, Self::Error> {
                let error = "invalid binding target";
                match key.as_str() {
                    $($name => Ok(Self::$variant),)*
                    _ => {
                        let (kind, slot) = key.split_once(':').ok_or(error)?;
                        let index = || slot.parse::<usize>().ok().filter(|i| i.to_string() == slot).ok_or(error);
                        match kind {
                            "fill_color" => Ok(Self::FillColor(index()?)),
                            "effect_color" if !slot.is_empty() => Ok(Self::EffectColor(slot.into())),
                            "corner_radius" => Ok(Self::CornerRadius(index()?)),
                            "layout_padding" => Ok(Self::LayoutPadding(index()?)),
                            _ => Err(error),
                        }
                    }
                }
            }
        }

        impl BindTarget {
            pub(crate) fn field(&self) -> OverrideField {
                match self {
                    $(Self::$variant => OverrideField::$field,)*
                    Self::FillColor(_) => OverrideField::Fills,
                    Self::EffectColor(_) => OverrideField::Effects,
                    Self::CornerRadius(_) => OverrideField::CornerRadius,
                    Self::LayoutPadding(_) => OverrideField::Layout,
                }
            }
        }
    };
}
targets! {
    StrokeColor => "stroke_color", Stroke;
    Width => "width", Width;
    Height => "height", Height;
    MinWidth => "min_width", MinWidth;
    MaxWidth => "max_width", MaxWidth;
    MinHeight => "min_height", MinHeight;
    MaxHeight => "max_height", MaxHeight;
    Opacity => "opacity", Opacity;
    StrokeWidth => "stroke_width", Stroke;
    FontSize => "font_size", FontSize;
    LineHeight => "line_height", LineHeight;
    LetterSpacing => "letter_spacing", LetterSpacing;
    LayoutGap => "layout_gap", Layout;
    LayoutCounterGap => "layout_counter_gap", Layout;
    TextContent => "text_content", Content;
    Visible => "visible", Visible;
}

impl BindTarget {
    pub(crate) fn write(&self, n: &mut NodeInit, value: &VariableValue) -> ResultOf<()> {
        use VariableValue::{Boolean, Color, Number};
        let invalid = || DispatchError::invalid("binding", "incompatible target or variable type");
        // Layout and rendering consume f32. Reject overflow and out-of-range
        // values before narrowing can round them into the accepted interval.
        if let Number(v) = value
            && (!(*v as f32).is_finite()
                || (matches!(self, Self::Opacity) && *v > 1.)
                || (!matches!(self, Self::LetterSpacing) && *v < 0.))
        {
            return Err(invalid());
        }
        match (self, value) {
            (Self::FillColor(i), Color(v)) => {
                let Some(Paint::Solid { color }) = n.fills.get_mut(*i) else {
                    return Err(invalid());
                };
                color.clone_from(v);
            }
            (Self::StrokeColor, Color(v)) => {
                let Paint::Solid { color } = &mut n.stroke.as_mut().ok_or_else(invalid)?.paint
                else {
                    return Err(invalid());
                };
                color.clone_from(v);
            }
            (Self::EffectColor(id), Color(v)) => {
                let effect = n
                    .effects
                    .iter_mut()
                    .find(|e| e.id == *id)
                    .ok_or_else(invalid)?;
                match &mut effect.kind {
                    EffectKind::DropShadow { shadow } | EffectKind::InnerShadow { shadow } => {
                        shadow.color.clone_from(v)
                    }
                    _ => return Err(invalid()),
                }
            }
            (Self::Visible, Boolean(v)) => n.visible = *v,
            (Self::Width, Number(v)) => n.width = *v,
            (Self::Height, Number(v)) => n.height = *v,
            (Self::MinWidth, Number(v)) => n.min_width = Some(*v),
            (Self::MaxWidth, Number(v)) => n.max_width = Some(*v),
            (Self::MinHeight, Number(v)) => n.min_height = Some(*v),
            (Self::MaxHeight, Number(v)) => n.max_height = Some(*v),
            (Self::Opacity, Number(v)) => n.opacity = *v as f32,
            (Self::StrokeWidth, Number(v)) => {
                n.stroke.as_mut().ok_or_else(invalid)?.width = *v as f32
            }
            (Self::CornerRadius(i), Number(v))
                if matches!(
                    n.kind,
                    NodeKind::Rectangle | NodeKind::Frame { .. } | NodeKind::Instance { .. }
                ) =>
            {
                *n.corner_radius.get_mut(*i).ok_or_else(invalid)? = *v as f32;
            }
            _ => match (&mut n.kind, self, value) {
                (
                    NodeKind::Text { content, spans, .. },
                    Self::TextContent,
                    VariableValue::String(v),
                ) if spans.is_empty() => content.clone_from(v),
                (NodeKind::Text { font_size, .. }, Self::FontSize, Number(v)) => {
                    *font_size = *v as f32
                }
                (NodeKind::Text { line_height, .. }, Self::LineHeight, Number(v)) => {
                    *line_height = Some(*v as f32)
                }
                (NodeKind::Text { letter_spacing, .. }, Self::LetterSpacing, Number(v)) => {
                    *letter_spacing = *v as f32
                }
                (
                    NodeKind::Frame {
                        layout: Some(l), ..
                    }
                    | NodeKind::Instance {
                        layout: Some(l), ..
                    },
                    target,
                    Number(v),
                ) => match target {
                    Self::LayoutGap => l.gap = *v,
                    Self::LayoutCounterGap => l.counter_gap = *v,
                    Self::LayoutPadding(i) => *l.padding.get_mut(*i).ok_or_else(invalid)? = *v,
                    _ => return Err(invalid()),
                },
                _ => return Err(invalid()),
            },
        }
        Ok(())
    }

    pub(crate) fn changed(&self, before: &NodeInit, after: &NodeInit) -> bool {
        fn shadow_color<'a>(n: &'a NodeInit, id: &str) -> Option<&'a str> {
            n.effects
                .iter()
                .find(|e| e.id == id)
                .and_then(|e| match &e.kind {
                    EffectKind::DropShadow { shadow } | EffectKind::InnerShadow { shadow } => {
                        Some(shadow.color.as_str())
                    }
                    _ => None,
                })
        }
        match self {
            Self::Width => before.width != after.width,
            Self::Height => before.height != after.height,
            Self::MinWidth => before.min_width != after.min_width,
            Self::MaxWidth => before.max_width != after.max_width,
            Self::MinHeight => before.min_height != after.min_height,
            Self::MaxHeight => before.max_height != after.max_height,
            Self::Opacity => before.opacity != after.opacity,
            Self::Visible => before.visible != after.visible,
            Self::CornerRadius(i) => before.corner_radius.get(*i) != after.corner_radius.get(*i),
            Self::FillColor(i) => before.fills.get(*i) != after.fills.get(*i),
            Self::StrokeColor => {
                before.stroke.as_ref().map(|s| &s.paint) != after.stroke.as_ref().map(|s| &s.paint)
            }
            Self::StrokeWidth => {
                before.stroke.as_ref().map(|s| s.width) != after.stroke.as_ref().map(|s| s.width)
            }
            Self::EffectColor(id) => shadow_color(before, id) != shadow_color(after, id),
            Self::LayoutGap => before.layout().map(|l| l.gap) != after.layout().map(|l| l.gap),
            Self::LayoutCounterGap => {
                before.layout().map(|l| l.counter_gap) != after.layout().map(|l| l.counter_gap)
            }
            Self::LayoutPadding(i) => {
                before.layout().and_then(|l| l.padding.get(*i).copied())
                    != after.layout().and_then(|l| l.padding.get(*i).copied())
            }
            _ => match (&before.kind, &after.kind) {
                (
                    NodeKind::Text {
                        content,
                        font_size,
                        line_height,
                        letter_spacing,
                        ..
                    },
                    NodeKind::Text {
                        content: c,
                        font_size: f,
                        line_height: h,
                        letter_spacing: s,
                        ..
                    },
                ) => match self {
                    Self::TextContent => content != c,
                    Self::FontSize => font_size != f,
                    Self::LineHeight => line_height != h,
                    Self::LetterSpacing => letter_spacing != s,
                    _ => unreachable!(),
                },
                _ => true,
            },
        }
    }
}

#[test]
fn targets_round_trip_as_keys_and_detect_only_their_own_edits() {
    use serde_json::{from_value, json};
    let frame: NodeInit = from_value(json!({
        "kind":"frame", "layout":{},
        "stroke":{"paint":{"type":"solid","color":"#112233ff"},"width":1,"align":"center"},
        "effects":[{"kind":"inner_shadow","id":"e","shadow":{"x":0,"y":0,"blur":1,"spread":0,"color":"#123456ff"}}]
    })).unwrap();
    let text: NodeInit = from_value(json!({"kind":"text"})).unwrap();
    for (node, keys, value) in [
        (
            &frame,
            "fill_color:0 stroke_color effect_color:e",
            VariableValue::Color("#ff0000ff".into()),
        ),
        (
            &frame,
            "width height min_width max_width min_height max_height corner_radius:3 opacity stroke_width layout_gap layout_counter_gap layout_padding:0",
            VariableValue::Number(0.5),
        ),
        (&frame, "visible", VariableValue::Boolean(false)),
        (
            &text,
            "font_size line_height letter_spacing",
            VariableValue::Number(32.0),
        ),
        (&text, "text_content", VariableValue::String("Hello".into())),
    ] {
        let targets: Vec<BindTarget> = keys
            .split_whitespace()
            .map(|key| {
                let target: BindTarget = from_value(json!(key)).unwrap();
                let map = BTreeMap::from([(target.clone(), "v".to_owned())]);
                assert_eq!(json!(map), json!({(key): "v"}));
                assert_eq!(
                    from_value::<BTreeMap<BindTarget, String>>(json!(map)).unwrap(),
                    map
                );
                target
            })
            .collect();
        for target in &targets {
            let mut copy = node.clone();
            target.write(&mut copy, &value).unwrap();
            copy.validate().unwrap();
            for other in &targets {
                assert_eq!(
                    other.changed(node, &copy),
                    other == target,
                    "{other:?} / {target:?}"
                );
            }
        }
    }
}
