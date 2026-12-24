//! Shared document and editor engine. Session::dispatch serializes all writes.
//! Readers can retain one [Session::snapshot] for consistent multi-query reads.
//!
//! A create command uses flat node properties, for example
//! `{"type":"create_node","id":"card","node":{"kind":"frame","width":320}}`.
//! Use a second create with `"parent":"card"` to attach a child. Move indices
//! refer to the destination list after removal. Node-local positions and text
//! sizes are in points. Camera translation and handle hit radii use view points.
//! Omit a property to leave it alone, or send null to clear a stroke
//! or explicit line height. Undo and cancel never recycle published IDs.
mod clipboard;
mod command;
mod components;
mod variants;
pub use variants::*;
mod constraints;
mod variables;
pub use variables::*;
mod v7;
pub use v7::*;
mod document;
mod document_index;
mod file;
mod geometry;
mod history;
mod image;
pub use image::*;
mod inline;
pub use inline::*;
mod layout;
mod model;
mod rich;
mod pages;
mod paint_edit;
mod path;
mod session;
mod snap;
pub use snap::*;
mod snapshot;
mod text;
mod tools;

pub use command::*;
pub use document::Measure;
pub use file::CURRENT_VERSION;
pub use geometry::*;
pub use model::*;
pub use paint_edit::*;
pub use path::outline as closed_outline;
pub use session::*;
pub use snapshot::*;
pub use text::*;
pub use tools::{CursorKind, InputState};

pub fn default_document_name() -> &'static str {
    "Untitled"
}
pub mod svg;
