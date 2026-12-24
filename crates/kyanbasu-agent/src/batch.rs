use kyanbasu_core::{
    DispatchError, ErrorKind, ExportFormat, RenderSnapshot, Session,
    svg::{SvgWarning, export_scaled_svg},
};
use kyanbasu_render::{Offscreen, Region, SvgOutlines};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::{Component, PathBuf},
    sync::Arc,
};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Batch {
    pub jobs: Vec<Job>,
    pub directory: PathBuf,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Job {
    pub page: Option<String>,
    pub id: String,
    pub preset_ids: Option<Vec<String>>,
}

#[derive(Serialize, JsonSchema)]
pub struct BatchResult {
    rev: u64,
    files: Vec<FileInfo>,
    warnings: Vec<SvgWarning>,
}

#[derive(Serialize, JsonSchema)]
struct FileInfo {
    path: PathBuf,
    format: ExportFormat,
    width: f64,
    height: f64,
}

fn invalid(path: &str, message: impl Into<String>) -> DispatchError {
    DispatchError {
        index: 0,
        kind: ErrorKind::Validation { path: path.into() },
        message: message.into(),
    }
}

pub fn export_batch(
    session: &Session,
    root: &Arc<RenderSnapshot>,
    client: Option<&str>,
    batch: Batch,
    renderer: &mut Offscreen,
) -> Result<BatchResult, DispatchError> {
    if let Some(id) = client {
        session.check_agent(id)?;
    }
    let dir = batch.directory;
    if !dir.is_absolute() || dir.components().any(|c| c == Component::ParentDir) || !dir.is_dir() {
        return Err(invalid(
            "directory",
            "choose an existing absolute folder without ..",
        ));
    }
    let fold = |name: &str| name.to_uppercase().to_lowercase();
    let io = |error: std::io::Error| DispatchError {
        index: 0,
        kind: ErrorKind::Io,
        message: error.to_string(),
    };
    let mut names = HashSet::new();
    for entry in std::fs::read_dir(&dir).map_err(io)? {
        names.insert(fold(&entry.map_err(io)?.file_name().to_string_lossy()));
    }
    let mut pages = HashMap::new();
    let mut plan = Vec::new();
    for job in batch.jobs {
        let page = job.page.unwrap_or_else(|| root.state.active_page.clone());
        let snapshot = match pages.entry(page) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let snapshot = session.project(root, Some(entry.key()))?;
                entry.insert(snapshot)
            }
        };
        let node = snapshot
            .node(&job.id)
            .ok_or_else(|| invalid("jobs.id", "node missing on page"))?
            .node;
        let presets = &node.export_presets;
        let chosen = match job.preset_ids {
            None => presets.iter().collect::<Vec<_>>(),
            Some(ids) => ids
                .iter()
                .map(|id| {
                    presets
                        .iter()
                        .find(|p| &p.id == id)
                        .ok_or_else(|| invalid("jobs.preset_ids", "unknown preset"))
                })
                .collect::<Result<Vec<_>, _>>()?,
        };
        if chosen.is_empty() {
            return Err(invalid("jobs.preset_ids", "no presets"));
        }
        let name = if node.name.trim().is_empty() {
            &job.id
        } else {
            &node.name
        };
        let stem = name
            .trim()
            .replace(|c: char| c.is_control() || "/\\:.".contains(c), "_");
        for preset in chosen {
            let ext = match preset.format {
                ExportFormat::Png => "png",
                ExportFormat::Svg => "svg",
            };
            let filename = format!("{stem}{}.{ext}", preset.suffix.replace(':', "_"));
            let path = dir.join(&filename);
            if path.parent() != Some(dir.as_path()) || filename.len() > 255 || path.exists() {
                return Err(invalid("jobs.filename", "invalid output filename"));
            }
            if !names.insert(fold(&filename)) {
                return Err(invalid(
                    "jobs.filename",
                    format!("duplicate filename: {filename}"),
                ));
            }
            plan.push((path, snapshot.clone(), job.id.clone(), preset.clone()));
        }
    }
    if plan.is_empty() {
        return Err(invalid("jobs", "empty batch"));
    }
    let mut result = BatchResult {
        rev: root.rev,
        files: vec![],
        warnings: vec![],
    };
    let mut outlines = SvgOutlines::new(session.fonts());
    session.write_files(
        client,
        plan.into_iter().map(|(path, s, id, p)| {
            let scale = f64::from(p.scale);
            let (bytes, width, height) = match p.format {
                ExportFormat::Png => {
                    let image = renderer
                        .render_png(&s, Region::Node { id, padding: 0. }, scale, None)
                        .map_err(|e| invalid("jobs.png", e.to_string()))?;
                    (image.bytes, f64::from(image.width), f64::from(image.height))
                }
                ExportFormat::Svg => {
                    let image = export_scaled_svg(
                        &s,
                        None,
                        Some(&id),
                        p.outline_text,
                        &mut outlines,
                        scale,
                    )?;
                    result.warnings.extend(image.warnings);
                    (image.svg.into_bytes(), image.width, image.height)
                }
            };
            result.files.push(FileInfo {
                path: path.clone(),
                format: p.format,
                width,
                height,
            });
            Ok((path, bytes))
        }),
    )?;
    Ok(result)
}
