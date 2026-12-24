use super::*;
use roxmltree::Node as Xml;
use std::collections::HashMap;

fn local<'a>(n: Xml<'a, '_>, key: &str) -> Option<&'a str> {
    n.attribute("style")
        .and_then(|s| {
            s.rsplit(';').find_map(|item| {
                let (k, v) = item.split_once(':')?;
                k.trim().eq_ignore_ascii_case(key).then(|| v.trim())
            })
        })
        .or_else(|| n.attribute(key).map(str::trim))
}
pub(super) fn property<'a>(n: Xml<'a, '_>, key: &str) -> Option<&'a str> {
    if matches!(
        key,
        "opacity" | "filter" | "mix-blend-mode" | "clip-path" | "display"
    ) {
        return local(n, key);
    }
    n.ancestors()
        .find_map(|p| local(p, key).filter(|s| *s != "inherit"))
}
pub(super) fn color(raw: &str, opacity: f32) -> Option<String> {
    let c = raw.parse::<svgtypes::Color>().ok()?;
    let alpha = (c.alpha as f32 * opacity.clamp(0., 1.)).round() as u8;
    Some(format!(
        "#{:02x}{:02x}{:02x}{alpha:02x}",
        c.red, c.green, c.blue
    ))
}
pub(super) fn reference(raw: &str) -> Option<&str> {
    raw.strip_prefix("url(")?
        .split_once(')')?
        .0
        .trim()
        .trim_matches(['\'', '"'])
        .strip_prefix('#')
}
fn number(s: &str) -> Option<f32> {
    let raw = s.trim_end_matches("px");
    let value = if let Some(v) = raw.strip_suffix('%') {
        Some(v.parse::<f32>().ok()? / 100.)
    } else {
        raw.parse().ok()
    };
    value.filter(|v| v.is_finite())
}
fn opacity(n: Xml<'_, '_>, key: &str) -> f32 {
    property(n, key)
        .and_then(number)
        .unwrap_or(1.)
        .clamp(0., 1.)
}
fn gradient(g: Xml<'_, '_>, b: kurbo::Rect, alpha: f32) -> Option<Paint> {
    let user = g.attribute("gradientUnits") == Some("userSpaceOnUse");
    let coord = |key: &str, default: f32, x: bool| {
        let Some(s) = g.attribute(key) else {
            return default;
        };
        let v = number(s).unwrap_or(default);
        if user && !s.ends_with('%') {
            let (min, size) = if x {
                (b.x0, b.width())
            } else {
                (b.y0, b.height())
            };
            ((v - min as f32) / size.max(0.01) as f32).clamp(0., 1.)
        } else {
            v.clamp(0., 1.)
        }
    };
    let mut stops = vec![];
    let mut last = 0.;
    for stop in g.children().filter(|c| c.has_tag_name("stop")) {
        let offset = stop
            .attribute("offset")
            .and_then(number)
            .unwrap_or(0.)
            .clamp(last, 1.);
        last = offset;
        stops.push(GradientStop {
            offset,
            color: color(
                property(stop, "stop-color").unwrap_or("black"),
                alpha * opacity(stop, "stop-opacity"),
            )?,
        });
    }
    if stops.len() < 2 {
        return stops.pop().map(|s| Paint::Solid { color: s.color });
    }
    match g.tag_name().name() {
        "linearGradient" => {
            let from = [coord("x1", 0., true), coord("y1", 0., false)];
            let to = [coord("x2", 1., true), coord("y2", 0., false)];
            (from != to).then_some(Paint::LinearGradient { from, to, stops })
        }
        "radialGradient" => {
            let from = [coord("cx", 0.5, true), coord("cy", 0.5, false)];
            let raw = g.attribute("r").unwrap_or("50%");
            let mut r = number(raw)?;
            if user && !raw.ends_with('%') {
                r /= b.width().max(0.01) as f32;
            }
            let to = g
                .attribute("data-kyan-to")
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or([(from[0] + r).min(1.), from[1]]);
            (from != to).then_some(Paint::RadialGradient { from, to, stops })
        }
        _ => None,
    }
}

pub(super) fn apply<'a, 'i>(
    n: Xml<'a, 'i>,
    init: &mut NodeInit,
    b: kurbo::Rect,
    warnings: &mut Vec<SvgWarning>,
    ids: &HashMap<&'a str, Xml<'a, 'i>>,
) -> ResultOf<()> {
    let prop = |k: &str| property(n, k);
    let mut warn = |msg: &str| {
        warnings.push(SvgWarning {
            element: n.tag_name().name().into(),
            message: msg.into(),
        })
    };
    init.opacity = opacity(n, "opacity");
    init.visible = prop("display") != Some("none") && prop("visibility") != Some("hidden");
    if let Some(mode) = prop("mix-blend-mode") {
        if let Ok(blend) = serde_json::from_value(serde_json::Value::String(mode.replace('-', "_")))
        {
            init.blend_mode = blend
        } else {
            warn("Unsupported blend mode")
        }
    }
    if let Some(raw) = n.attribute("data-kyan-effects") {
        init.effects = serde_json::from_str(raw)
            .map_err(|_| DispatchError::invalid("svg.effects", "invalid effects"))?;
    } else if prop("filter").is_some() || local(n, "backdrop-filter").is_some() {
        warn("Unsupported SVG filter");
    }
    if let Some(style) = n.attribute("style") {
        for key in style
            .split(';')
            .filter_map(|v| v.split_once(':').map(|p| p.0.trim()))
        {
            if !matches!(
                key,
                "isolation"
                    | "mix-blend-mode"
                    | "opacity"
                    | "display"
                    | "visibility"
                    | "fill"
                    | "fill-rule"
                    | "fill-opacity"
                    | "stroke"
                    | "stroke-width"
                    | "stroke-opacity"
                    | "stroke-linecap"
                    | "stroke-linejoin"
                    | "stroke-miterlimit"
                    | "stroke-dasharray"
                    | "stroke-dashoffset"
                    | "font-family"
                    | "font-weight"
                    | "font-size"
                    | "font-style"
                    | "letter-spacing"
                    | "text-decoration"
                    | "color"
                    | "filter"
                    | "backdrop-filter"
            ) {
                warn(&format!("Unsupported style {key}"))
            }
        }
    }
    if matches!(init.kind, NodeKind::Group { .. } | NodeKind::Frame { .. }) {
        init.fills.clear();
        return Ok(());
    }
    let mut paint = |key: &str, default: &str, alpha: f32| {
        let s = prop(key).unwrap_or(default);
        if s == "none" {
            return None;
        }
        let result = if let Some(id) = reference(s) {
            ids.get(id).and_then(|g| gradient(*g, b, alpha))
        } else {
            color(
                if s.eq_ignore_ascii_case("currentColor") {
                    prop("color").unwrap_or("black")
                } else {
                    s
                },
                alpha,
            )
            .map(|color| Paint::Solid { color })
        };
        if result.is_none() {
            warn("Unsupported paint or unresolved gradient")
        }
        result
    };
    init.fills = paint("fill", "black", opacity(n, "fill-opacity"))
        .into_iter()
        .collect();
    if let Some(raw) = n.attribute("data-kyan-stroke") {
        let stroke: Stroke = serde_json::from_str(raw)
            .map_err(|_| DispatchError::invalid("svg.stroke", "invalid stroke"))?;
        require(!matches!(stroke.paint, Paint::Image { .. }), "svg.stroke")?;
        init.stroke = Some(stroke);
    } else if let Some(paint) = paint("stroke", "none", opacity(n, "stroke-opacity")) {
        let mut dash = vec![];
        if let Some(raw) = prop("stroke-dasharray").filter(|s| *s != "none") {
            for v in svgtypes::NumberListParser::from(raw) {
                dash.push(
                    v.map_err(|_| DispatchError::invalid("svg.stroke", "invalid dash array"))?
                        as f32,
                );
            }
            if dash.len() % 2 == 1 {
                dash.extend_from_within(..)
            }
        }
        init.stroke = Some(Stroke {
            paint,
            width: prop("stroke-width").and_then(number).unwrap_or(1.),
            dash,
            dash_offset: prop("stroke-dashoffset").and_then(number).unwrap_or(0.),
            cap: match prop("stroke-linecap") {
                Some("round") => StrokeCap::Round,
                Some("square") => StrokeCap::Square,
                _ => StrokeCap::Butt,
            },
            join: match prop("stroke-linejoin") {
                Some("round") => StrokeJoin::Round,
                Some("bevel") => StrokeJoin::Bevel,
                _ => StrokeJoin::Miter,
            },
            miter_limit: prop("stroke-miterlimit").and_then(number).unwrap_or(4.),
            ..Default::default()
        });
    }
    Ok(())
}
