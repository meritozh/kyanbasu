use crate::*;
use parking_lot::RwLock;
use sha2::{Digest, Sha256};
use std::{collections::HashMap, io::Cursor, sync::Arc};
use zune_jpeg::{
    JpegDecoder,
    zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions},
};

pub const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;
#[derive(Default, serde::Deserialize, schemars::JsonSchema)]
pub struct ImportImage {
    pub page: Option<PageId>,
    /// Standard base64 PNG or JPEG. Supply exactly one of data or path.
    pub data: Option<String>,
    /// Local file on the app host. Unavailable to panel agents.
    pub path: Option<std::path::PathBuf>,
    pub name: Option<String>,
    pub parent: Option<NodeId>,
    pub x: Option<f64>,
    pub y: Option<f64>,
}

#[derive(Debug, serde::Serialize, schemars::JsonSchema)]
pub struct ImportedImage {
    pub image: String,
    pub width: u32,
    pub height: u32,
    pub node_id: NodeId,
}

pub(crate) fn image_bytes(text: &str) -> ResultOf<Vec<u8>> {
    use base64::prelude::*;
    require(text.len() <= MAX_IMAGE_BYTES.div_ceil(3) * 4, "image.size")?;
    BASE64_STANDARD
        .decode(text)
        .map_err(|_| DispatchError::invalid("image.data", "invalid base64"))
}

const MAX_SIDE: u32 = 8192;

#[derive(Debug)]
pub struct ImageData {
    pub width: u32,
    pub height: u32,
    /// Premultiplied, row-major RGBA8.
    pub rgba: Vec<u8>,
    pub encoded: Vec<u8>,
}

pub struct PreparedImage {
    pub hash: String,
    pub data: Arc<ImageData>,
}

#[derive(Default)]
pub struct ImageStore(RwLock<HashMap<String, Arc<ImageData>>>);

impl Node {
    pub(crate) fn image_refs(&self) -> impl Iterator<Item = &String> {
        self.fills
            .iter()
            .chain(self.stroke.iter().map(|s| &s.paint))
            .filter_map(|p| match p {
                Paint::Image { image, .. } => Some(image),
                _ => None,
            })
    }
}

impl ImageStore {
    pub fn get(&self, hash: &str) -> Option<Arc<ImageData>> {
        self.0.read().get(hash).cloned()
    }

    pub(crate) fn prune(&self, live: &std::collections::HashSet<&String>) {
        self.0.write().retain(|hash, _| live.contains(hash));
    }

    pub(crate) fn merge(&self, other: Self) {
        let mut map = self.0.write();
        for (hash, data) in other.0.into_inner() {
            map.entry(hash).or_insert(data);
        }
    }

    pub(crate) fn validate(&self, doc: &Document, pending: &std::collections::HashSet<&String>) -> ResultOf<()> {
        let map = self.0.read();
        require(
            doc.nodes
                .values()
                .flat_map(|n| n.image_refs())
                .all(|h| pending.contains(h) || map.contains_key(h)),
            "image",
        )
    }

    /// Decode before dispatch, without holding either the editor or cache lock.
    pub fn prepare(encoded: Vec<u8>) -> ResultOf<PreparedImage> {
        require(encoded.len() <= MAX_IMAGE_BYTES, "image.size")?;
        use std::fmt::Write;
        let mut hash = String::from("sha256:");
        for b in Sha256::digest(&encoded) {
            write!(hash, "{b:02x}").unwrap();
        }
        let (width, height, rgba) =
            std::panic::catch_unwind(|| decode(&encoded)).map_err(|_| corrupt())??;
        Ok(PreparedImage {
            hash,
            data: Arc::new(ImageData {
                width,
                height,
                rgba,
                encoded,
            }),
        })
    }

    pub(crate) fn install(&self, prepared: PreparedImage) -> String {
        self.0
            .write()
            .entry(prepared.hash.clone())
            .or_insert(prepared.data);
        prepared.hash
    }

    pub fn insert(&self, encoded: Vec<u8>) -> ResultOf<String> {
        Ok(self.install(Self::prepare(encoded)?))
    }
}

fn corrupt() -> DispatchError {
    DispatchError::invalid("image.data", "invalid or incomplete image")
}

fn dimensions(w: u32, h: u32) -> ResultOf<()> {
    require(
        (1..=MAX_SIDE).contains(&w) && (1..=MAX_SIDE).contains(&h),
        "image.dimensions",
    )
}

fn decode(bytes: &[u8]) -> ResultOf<(u32, u32, Vec<u8>)> {
    if bytes.starts_with(&[0xff, 0xd8]) {
        let options = DecoderOptions::default()
            .set_max_width(MAX_SIDE as usize)
            .set_max_height(MAX_SIDE as usize)
            .set_strict_mode(true)
            .jpeg_set_out_colorspace(ColorSpace::RGBA);
        let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
        // zune-jpeg 0.5.17 reports configured SOF limits as Format, before info().
        decoder.decode_headers().map_err(|error| match error {
            zune_jpeg::errors::DecodeErrors::Format(message)
                if message.contains("greater than width limit")
                    || message.contains("greater than height limit") =>
            {
                DispatchError::invalid("image.dimensions", "invalid image.dimensions")
            }
            _ => corrupt(),
        })?;
        let info = decoder.info().ok_or_else(corrupt)?;
        let (w, h) = (info.width as u32, info.height as u32);
        dimensions(w, h)?;
        let pixels = decoder.decode().map_err(|_| corrupt())?;
        let rgba = match decoder.output_colorspace() {
            Some(ColorSpace::RGBA) => pixels,
            Some(ColorSpace::Luma) => pixels.into_iter().flat_map(|g| [g, g, g, 255]).collect(),
            _ => return Err(corrupt()),
        };
        require(rgba.len() == w as usize * h as usize * 4, "image.data")?;
        return Ok((w, h, rgba));
    }
    require(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "image.format")?;
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let header = decoder.read_header_info().map_err(|_| corrupt())?;
    dimensions(header.width, header.height)?;
    let mut reader = decoder.read_info().map_err(|_| corrupt())?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or_else(corrupt)?];
    let frame = reader.next_frame(&mut buf).map_err(|_| corrupt())?;
    reader.finish().map_err(|_| corrupt())?;
    buf.truncate(frame.buffer_size());
    use png::ColorType::*;
    let mut rgba = match frame.color_type {
        Rgba => buf,
        Rgb => buf
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        Grayscale => buf.into_iter().flat_map(|g| [g, g, g, 255]).collect(),
        GrayscaleAlpha => buf
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        Indexed => return Err(corrupt()),
    };
    for p in rgba.chunks_exact_mut(4) {
        let a = u16::from(p[3]);
        for c in &mut p[..3] {
            *c = ((u16::from(*c) * a + 127) / 255) as u8;
        }
    }
    Ok((frame.width, frame.height, rgba))
}
