use super::*;
use roxmltree::Node;
use std::collections::HashMap;

const MAX_USE_DEPTH: usize = 16;
fn safe_value(raw: &str) -> bool {
    let s: String = raw
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    !["http:", "https:", "file:", "javascript:", "@import"]
        .iter()
        .any(|v| s.contains(v))
        && s.split("url(")
            .skip(1)
            .all(|v| v.trim_start_matches(['\'', '"']).starts_with('#'))
}

pub(super) fn check(doc: &roxmltree::Document, warnings: &mut Vec<SvgWarning>) -> ResultOf<()> {
    let mut ids = HashMap::new();
    for n in doc.descendants() {
        require(n.pi().is_none(), "svg.security")?;
        if !n.is_element() {
            continue;
        }
        let tag = n.tag_name().name();
        require(
            !matches!(
                tag.to_ascii_lowercase().as_str(),
                "script" | "foreignobject"
            ),
            "svg.security",
        )?;
        require(
            n.ancestors().filter(Node::is_element).take(49).count() <= 48,
            "svg.depth",
        )?;
        if tag.eq_ignore_ascii_case("style") {
            for t in n.children().filter(Node::is_text) {
                require(safe_value(t.text().unwrap_or("")), "svg.security")?;
            }
        }
        if let Some(id) = n.attribute("id") {
            require(ids.insert(id, n).is_none(), "svg.id")?;
        }
        for a in n.attributes() {
            let key = a.name().to_ascii_lowercase();
            let v = a.value().trim();
            require(!key.starts_with("on") && safe_value(v), "svg.security")?;
            if matches!(key.as_str(), "href" | "src" | "base") {
                require(
                    v.starts_with('#')
                        || (tag == "image"
                            && (v.starts_with("data:image/png;base64,")
                                || v.starts_with("data:image/jpeg;base64,"))),
                    "svg.security",
                )?;
            }
            if !key.starts_with("data-")
                && !matches!(
                    key.as_str(),
                    "id" | "version"
                        | "viewbox"
                        | "preserveaspectratio"
                        | "width"
                        | "height"
                        | "x"
                        | "y"
                        | "x1"
                        | "x2"
                        | "y1"
                        | "y2"
                        | "cx"
                        | "cy"
                        | "r"
                        | "rx"
                        | "ry"
                        | "points"
                        | "d"
                        | "style"
                        | "transform"
                        | "href"
                        | "fill"
                        | "stroke"
                        | "fill-opacity"
                        | "stroke-opacity"
                        | "opacity"
                        | "stroke-width"
                        | "stroke-dasharray"
                        | "stroke-dashoffset"
                        | "stroke-linecap"
                        | "stroke-linejoin"
                        | "stroke-miterlimit"
                        | "fill-rule"
                        | "clip-path"
                        | "clip-rule"
                        | "line-height"
                        | "clippathunits"
                        | "gradientunits"
                        | "offset"
                        | "stop-color"
                        | "stop-opacity"
                        | "font-weight"
                        | "font-family"
                        | "font-size"
                        | "font-style"
                        | "letter-spacing"
                        | "text-decoration"
                        | "text-anchor"
                        | "space"
                        | "display"
                        | "visibility"
                        | "mix-blend-mode"
                        | "color"
                        | "filter"
                )
            {
                warnings.push(SvgWarning {
                    element: tag.into(),
                    message: format!("Unsupported attribute {key}"),
                });
            }
        }
    }
    // Walk references even in skipped definitions. Count expanded nodes and
    // bytes so a small DAG cannot allocate an exponential number of paths.
    let mut pending = vec![(doc.root_element(), 1, 0)];
    let mut nodes = 0;
    let mut bytes = 0;
    while let Some((n, depth, uses)) = pending.pop() {
        nodes += 1;
        require(
            nodes <= 50_000 && depth <= 48 && uses <= MAX_USE_DEPTH,
            "svg.expansion",
        )?;
        bytes += n.attributes().map(|a| a.value().len()).sum::<usize>()
            + n.children()
                .filter(Node::is_text)
                .map(|t| t.text().unwrap_or("").len())
                .sum::<usize>();
        // Bound rescanning inherited inline declarations, including those
        // on skipped ancestors of a referenced element.
        for ancestor in n.ancestors().skip(1) {
            bytes += ancestor.attribute("style").map_or(0, str::len);
        }
        require(bytes <= 64 << 20, "svg.expansion")?;
        for key in [
            "fill",
            "stroke",
            "font-family",
            "stroke-dasharray",
            "clip-path",
        ] {
            if let Some(v) = style::property(n, key) {
                bytes += v.len();
                if let Some(id) = style::reference(v)
                    && let Some(def) = ids.get(id)
                {
                    bytes += def.range().len();
                }
            }
        }
        require(bytes <= 64 << 20, "svg.expansion")?;
        if n.has_tag_name("use") {
            for a in n.attributes().filter(|a| a.name() == "href") {
                if let Some(target) =
                    ids.get(a.value().trim().strip_prefix('#').unwrap_or_default())
                {
                    pending.push((*target, depth + 1, uses + 1));
                }
            }
        }
        pending.extend(
            n.children()
                .filter(Node::is_element)
                .map(|c| (c, depth + 1, uses)),
        );
    }
    Ok(())
}
