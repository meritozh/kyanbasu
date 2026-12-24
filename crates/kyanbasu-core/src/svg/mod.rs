//! SVG exchange. Parse and construct the editable tree before entering dispatch.
use crate::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{io::Read, path::PathBuf};
mod export;
mod import;
mod security;
mod style;
pub use export::{export_svg, export_scaled_svg};

pub trait OutlineProvider {
    /// Local SVG for one positioned glyph, or None for a missing glyph.
    fn glyph(&mut self, run: &TextRun, glyph: &Glyph) -> Option<String>;
}

pub fn png_uri(png: &[u8]) -> String {
    use base64::prelude::*;
    format!("data:image/png;base64,{}", BASE64_STANDARD.encode(png))
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SvgWarning {
    pub element: String,
    pub message: String,
}
#[derive(Debug, Serialize, JsonSchema)]
pub struct ExportedSvg {
    pub svg: String,
    pub width: f64,
    pub height: f64,
    pub rev: u64,
    pub warnings: Vec<SvgWarning>,
}

#[derive(Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SvgPolicy {
    Strict,
    #[default]
    SkipUnsupported,
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ImportSvg {
    /// Raw UTF-8 SVG XML. Supply exactly one of data and path.
    pub data: Option<String>,
    pub path: Option<PathBuf>,
    pub name: Option<String>,
    pub parent: Option<NodeId>,
    pub page: Option<PageId>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub policy: SvgPolicy,
}
#[derive(Debug, Serialize, JsonSchema)]
pub struct ImportedSvg {
    pub node_id: NodeId,
    pub rev: u64,
    pub warnings: Vec<SvgWarning>,
}
pub struct PreparedSvg {
    pub(crate) tree: clipboard::Prepared,
    pub(crate) warnings: Vec<SvgWarning>,
}
const MAX_BYTES: usize = 8 << 20;
impl ImportSvg {
    pub(crate) fn prepare(&mut self) -> ResultOf<PreparedSvg> {
        let xml = match (self.data.take(), self.path.take()) {
            (Some(data), None) => data,
            (None, Some(path)) => {
                let mut data = String::new();
                std::fs::File::open(path)
                    .and_then(|f| f.take(MAX_BYTES as u64 + 1).read_to_string(&mut data))
                    .map_err(|e| DispatchError::new(ErrorKind::Io, e.to_string()))?;
                data
            }
            _ => {
                return Err(DispatchError::invalid(
                    "svg",
                    "supply exactly one of data or path",
                ));
            }
        };
        require(xml.len() <= MAX_BYTES, "svg.size")?;
        let doc = roxmltree::Document::parse_with_options(
            &xml,
            roxmltree::ParsingOptions {
                nodes_limit: 50_001,
                ..Default::default()
            },
        )
        .map_err(|e| DispatchError::invalid("svg.security", e.to_string()))?;
        let root = doc.root_element();
        require(root.has_tag_name("svg"), "svg.root")?;
        let mut warnings = Vec::new();
        security::check(&doc, &mut warnings)?;
        let mut nodes = import::parse(
            root,
            matches!(self.policy, SvgPolicy::SkipUnsupported),
            &mut warnings,
        )?;
        require(!nodes.is_empty(), "svg.root")?;
        if let Some(name) = self.name.take() {
            nodes[0].1.name = name;
        }
        let tree = clipboard::Prepared::from_svg(nodes)?;
        Ok(PreparedSvg { tree, warnings })
    }
}
