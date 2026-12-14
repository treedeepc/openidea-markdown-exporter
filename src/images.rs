//! Resolve Markdown images through the host's explicit project/network grants.
//!
//! Keep original bytes in the document model (including SVG for editable Word).
//! Raster data is decoded only while drawing one image; it is never cached for
//! all pages. This matters inside OpenIDEA's 256 MiB Wasm memory limit.
use crate::document::{Block, Inline};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{ImageEncoder, ImageFormat, ImageReader, Limits};
use openidea_plugin::{Error, HttpRequest, Project, host};
use percent_encoding::percent_decode_str;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io::Cursor,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const MAX_IMAGE_BYTES: usize = 15 * 1024 * 1024;
const MAX_ASSET_BYTES: usize = 32 * 1024 * 1024;
const MAX_IMAGE_EDGE: u32 = 16_384;
const MAX_IMAGE_PIXELS: u64 = 12_000_000;
const MAX_DECODE_ALLOC: u64 = 96 * 1024 * 1024;
const STREAM_CHUNK: u32 = 256 * 1024;
const PARALLEL_DOWNLOADS: usize = 4;

#[derive(Debug, Clone)]
pub struct ImageAsset {
    pub bytes: Vec<u8>,
    pub mime: String,
    /// Intrinsic size in CSS pixels (96 pixels per inch).
    pub width: u32,
    pub height: u32,
}

pub type ImageMap = BTreeMap<String, ImageAsset>;

#[derive(Debug, Default)]
pub struct ResolvedImages {
    pub images: ImageMap,
    pub warnings: Vec<String>,
    pub cancelled: bool,
}

#[derive(Clone, Copy)]
struct ResolutionLimits {
    image_bytes: usize,
    asset_bytes: usize,
    image_timeout: Duration,
    total_timeout: Duration,
}

impl Default for ResolutionLimits {
    fn default() -> Self {
        Self {
            image_bytes: MAX_IMAGE_BYTES,
            asset_bytes: MAX_ASSET_BYTES,
            image_timeout: Duration::from_secs(10),
            total_timeout: Duration::from_secs(30),
        }
    }
}

/// Resolve every distinct image reference once. `progress` is also the
/// cancellation/heartbeat callback; returning false stops the operation.
/// Missing, denied, malformed or oversized images become warnings. Renderers
/// show the image's alt text and source whenever the map has no usable asset.
pub fn resolve_images(
    project: &Project,
    markdown_path: &str,
    blocks: &[Block],
    progress: &mut dyn FnMut(usize, usize) -> bool,
) -> ResolvedImages {
    resolve_with_limits(
        project,
        markdown_path,
        blocks,
        progress,
        ResolutionLimits::default(),
    )
}

fn collect_sources(blocks: &[Block]) -> Vec<String> {
    fn inlines(items: &[Inline], seen: &mut BTreeSet<String>, out: &mut Vec<String>) {
        for item in items {
            if let Inline::Image { source, .. } = item {
                if seen.insert(source.clone()) {
                    out.push(source.clone());
                }
            }
        }
    }
    fn visit(blocks: &[Block], seen: &mut BTreeSet<String>, out: &mut Vec<String>) {
        for block in blocks {
            match block {
                Block::Paragraph(content) | Block::Heading { content, .. } => {
                    inlines(content, seen, out)
                }
                Block::Quote(children) => visit(children, seen, out),
                Block::List { items, .. } => {
                    for item in items {
                        visit(&item.blocks, seen, out);
                    }
                }
                Block::Table {
                    header, rows, meta, ..
                } => {
                    inlines(&meta.caption, seen, out);
                    for cell in header {
                        inlines(cell, seen, out);
                    }
                    for row in rows {
                        for cell in row {
                            inlines(cell, seen, out);
                        }
                    }
                }
                Block::Code { .. } | Block::Rule { .. } => {}
            }
        }
    }
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    visit(blocks, &mut seen, &mut out);
    out
}

fn resolve_with_limits(
    project: &Project,
    markdown_path: &str,
    blocks: &[Block],
    progress: &mut dyn FnMut(usize, usize) -> bool,
    limits: ResolutionLimits,
) -> ResolvedImages {
    let sources = collect_sources(blocks);
    let total = sources.len();
    let mut result = ResolvedImages::default();
    let mut network = VecDeque::new();
    let mut resolved = 0;
    let mut stored = 0;

    for source in sources {
        if !progress(resolved, total) {
            result.cancelled = true;
            return result;
        }
        let normalized = source.trim();
        if normalized.starts_with("https://") || normalized.starts_with("http://") {
            network.push_back(source);
            continue;
        }
        let loaded = if normalized.starts_with("data:") {
            data_image(normalized, limits.image_bytes)
        } else {
            local_path(markdown_path, normalized)
                .and_then(|path| {
                    // Absolute paths and file: URLs are accepted only when the
                    // host's canonical project boundary accepts them, including
                    // symlinks. Never fall back to a process or a broad fs grant.
                    project.read_bytes(&path).map_err(|e| e.to_string())
                })
                .and_then(|bytes| asset_from_bytes(bytes, "", limits.image_bytes))
        };
        insert_asset(&mut result, source, loaded, &mut stored, limits.asset_bytes);
        resolved += 1;
    }

    if !network.is_empty() {
        resolve_network(
            &mut network,
            &mut result,
            &mut resolved,
            total,
            &mut stored,
            limits,
            progress,
        );
    }
    if !progress(resolved, total) {
        result.cancelled = true;
    }
    result
}

fn short_source(source: &str) -> String {
    if source.starts_with("data:") {
        return format!("{}…", source.split(',').next().unwrap_or("data:image"));
    }
    let mut text: String = source.chars().take(240).collect();
    if source.chars().count() > 240 {
        text.push('…');
    }
    text
}

fn warning(source: &str, reason: impl AsRef<str>) -> String {
    format!(
        "Image unavailable: {} ({})",
        short_source(source),
        reason.as_ref()
    )
}

fn insert_asset(
    result: &mut ResolvedImages,
    source: String,
    asset: Result<ImageAsset, String>,
    stored: &mut usize,
    limit: usize,
) {
    match asset {
        Ok(asset) => {
            if stored
                .checked_add(asset.bytes.len())
                .is_none_or(|n| n > limit)
            {
                result
                    .warnings
                    .push(warning(&source, "total embedded image size exceeds 32 MiB"));
            } else {
                *stored += asset.bytes.len();
                result.images.insert(source, asset);
            }
        }
        Err(reason) => result.warnings.push(warning(&source, reason)),
    }
}

/// Decode an image reference as a local path without granting additional
/// filesystem access. `project.read_bytes` remains the authority on access.
fn local_path(markdown_path: &str, source: &str) -> Result<String, String> {
    let clean = source.split(['?', '#']).next().unwrap_or("").trim();
    if clean.is_empty() {
        return Err("empty image path".into());
    }
    let encoded = if let Some(uri) = clean.strip_prefix("file:") {
        if let Some(rest) = uri.strip_prefix("//") {
            let (authority, _) = rest.split_once('/').ok_or("file URL has no path")?;
            if !authority.is_empty() && !authority.eq_ignore_ascii_case("localhost") {
                return Err("remote file URL is not a local project image".into());
            }
            // Keep the leading slash following an empty or localhost authority.
            &rest[authority.len()..]
        } else if uri.starts_with('/') {
            uri
        } else {
            return Err("file URL must be absolute".into());
        }
    } else {
        if clean.contains("://") || clean.starts_with("data:") {
            return Err("unsupported image URL scheme".into());
        }
        clean
    };
    let decoded = percent_decode_str(encoded)
        .decode_utf8()
        .map_err(|_| "image path contains invalid UTF-8")?;
    if decoded.contains('\0') {
        return Err("image path contains a NUL character".into());
    }
    // WASI's std::Path follows Unix syntax even when the host sends Windows
    // paths. Keep drive/UNC paths absolute and let the host enforce its scope.
    let decoded = if clean.starts_with("file:")
        && decoded.starts_with('/')
        && drive_absolute(&decoded[1..])
    {
        &decoded[1..]
    } else {
        decoded.as_ref()
    };
    let path = Path::new(decoded);
    let path: PathBuf =
        if path.is_absolute() || drive_absolute(decoded) || decoded.starts_with("\\\\") {
            path.to_owned()
        } else {
            Path::new(markdown_path)
                .parent()
                .ok_or("Markdown source has no directory")?
                .join(path)
        };
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| "image path is not UTF-8".into())
}

fn drive_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'/' | b'\\')
}

fn data_image(source: &str, limit: usize) -> Result<ImageAsset, String> {
    let (meta, payload) = source
        .strip_prefix("data:")
        .ok_or("invalid data URL")?
        .split_once(',')
        .ok_or("data URL is missing its payload")?;
    let mime = meta
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !mime.starts_with("image/") {
        return Err("data URL is not an image".into());
    }
    let base64 = meta
        .split(';')
        .skip(1)
        .any(|v| v.eq_ignore_ascii_case("base64"));
    let bytes = if base64 {
        let encoded_limit = limit.saturating_add(2) / 3 * 4;
        // Whitespace can occur when an HTML/data image was copied with wrapping.
        let encoded: String = payload
            .chars()
            .filter(|c| !c.is_ascii_whitespace())
            .collect();
        if encoded.len() > encoded_limit {
            return Err("image exceeds 15 MiB".into());
        }
        STANDARD
            .decode(&encoded)
            .map_err(|_| "invalid base64 image payload")?
    } else {
        // At most three encoded characters per decoded byte.
        if payload.len() > limit.saturating_mul(3) {
            return Err("image exceeds 15 MiB".into());
        }
        percent_decode_str(payload).collect()
    };
    asset_from_bytes(bytes, &mime, limit)
}

fn raster_mime(format: ImageFormat) -> Option<&'static str> {
    match format {
        ImageFormat::Png => Some("image/png"),
        ImageFormat::Jpeg => Some("image/jpeg"),
        ImageFormat::Gif => Some("image/gif"),
        ImageFormat::Bmp => Some("image/bmp"),
        ImageFormat::WebP => Some("image/webp"),
        ImageFormat::Tiff => Some("image/tiff"),
        _ => None,
    }
}

fn image_limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_EDGE);
    limits.max_image_height = Some(MAX_IMAGE_EDGE);
    limits.max_alloc = Some(MAX_DECODE_ALLOC);
    limits
}

fn check_dimensions(width: u32, height: u32) -> Result<(), String> {
    if width == 0 || height == 0 {
        return Err("image has no positive intrinsic dimensions".into());
    }
    if width > MAX_IMAGE_EDGE
        || height > MAX_IMAGE_EDGE
        || u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS
    {
        return Err("image exceeds the 12 megapixel export budget".into());
    }
    Ok(())
}

fn asset_from_bytes(
    bytes: Vec<u8>,
    declared_mime: &str,
    limit: usize,
) -> Result<ImageAsset, String> {
    if bytes.is_empty() {
        return Err("image is empty".into());
    }
    if bytes.len() > limit {
        return Err("image exceeds 15 MiB".into());
    }
    let looks_svg = declared_mime == "image/svg+xml"
        || std::str::from_utf8(&bytes).ok().is_some_and(|v| {
            v.trim_start_matches('\u{feff}')
                .trim_start()
                .starts_with("<")
        });
    let (mime, width, height) = if looks_svg {
        let (w, h) = svg_dimensions(&bytes)?;
        ("image/svg+xml".to_string(), w, h)
    } else {
        let format = image::guess_format(&bytes).map_err(|_| "unrecognized image format")?;
        let mime = raster_mime(format).ok_or("unsupported image format")?;
        let mut reader = ImageReader::with_format(Cursor::new(&bytes), format);
        reader.limits(image_limits());
        let (w, h) = reader
            .into_dimensions()
            .map_err(|e| format!("invalid image dimensions: {e}"))?;
        (mime.to_owned(), w, h)
    };
    check_dimensions(width, height)?;
    let asset = ImageAsset {
        bytes,
        mime,
        width,
        height,
    };
    if asset.mime != "image/svg+xml" {
        // Header dimensions can be valid while the compressed payload is cut
        // short. Validate pixels before any renderer receives the asset, then
        // release the decoded buffer immediately instead of caching RGBA.
        drop(decode_raster(&asset)?);
    }
    Ok(asset)
}

/// Read SVG dimensions without loading fonts, DTDs, external resources or code.
fn svg_dimensions(bytes: &[u8]) -> Result<(u32, u32), String> {
    let xml = std::str::from_utf8(bytes).map_err(|_| "SVG is not UTF-8")?;
    let document = roxmltree::Document::parse_with_options(
        xml,
        roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: 100_000,
            ..Default::default()
        },
    )
    .map_err(|e| format!("invalid SVG: {e}"))?;
    let root = document.root_element();
    if root.tag_name().name() != "svg" {
        return Err("XML image is not an SVG document".into());
    }
    let width = root.attribute("width").and_then(svg_length);
    let height = root.attribute("height").and_then(svg_length);
    let view_box = root.attribute("viewBox").and_then(|raw| {
        let parts: Vec<f64> = raw
            .split(|c: char| c.is_ascii_whitespace() || c == ',')
            .filter(|p| !p.is_empty())
            .map(str::parse)
            .collect::<Result<_, _>>()
            .ok()?;
        (parts.len() == 4
            && parts.iter().all(|v| v.is_finite())
            && parts[2] > 0.0
            && parts[3] > 0.0)
            .then(|| (parts[2], parts[3]))
    });
    let dimensions = match (width, height, view_box) {
        (Some(w), Some(h), _) => Some((w, h)),
        (Some(w), None, Some((vw, vh))) => Some((w, w * vh / vw)),
        (None, Some(h), Some((vw, vh))) => Some((h * vw / vh, h)),
        (None, None, view_box) => view_box,
        _ => None,
    }
    .ok_or("SVG has no positive width/height or viewBox")?;
    if !dimensions.0.is_finite()
        || !dimensions.1.is_finite()
        || dimensions.0 <= 0.0
        || dimensions.1 <= 0.0
        || dimensions.0 > f64::from(MAX_IMAGE_EDGE)
        || dimensions.1 > f64::from(MAX_IMAGE_EDGE)
    {
        return Err("SVG dimensions exceed the image budget".into());
    }
    Ok((dimensions.0.ceil() as u32, dimensions.1.ceil() as u32))
}

fn svg_length(raw: &str) -> Option<f64> {
    let raw = raw.trim();
    let end = raw
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '+' || c == '-'))
        .unwrap_or(raw.len());
    let number: f64 = raw[..end].parse().ok()?;
    let multiplier = match raw[end..].trim() {
        "" | "px" => 1.0,
        "pt" => 96.0 / 72.0,
        "pc" => 16.0,
        "in" => 96.0,
        "cm" => 96.0 / 2.54,
        "mm" => 96.0 / 25.4,
        _ => return None,
    };
    let pixels = number * multiplier;
    (pixels.is_finite() && pixels > 0.0).then_some(pixels)
}

/// Time spent in a host permission prompt is not transfer time. Header waits
/// are separately bounded by HttpRequest.timeout_ms, so initialization can be
/// excluded from this body-transfer budget without an unbounded connection.
struct TransferBudget {
    started: Instant,
    paused: Duration,
}

impl TransferBudget {
    fn new() -> Self {
        Self {
            started: Instant::now(),
            paused: Duration::ZERO,
        }
    }
    fn pause(&mut self, duration: Duration) {
        self.paused = self.paused.saturating_add(duration);
    }
    fn elapsed_at(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.started)
            .saturating_sub(self.paused)
    }
    fn elapsed(&self) -> Duration {
        self.elapsed_at(Instant::now())
    }
}

struct PendingImage {
    source: String,
    stream: host::ResponseStream,
    budget: TransferBudget,
    mime: String,
    bytes: Vec<u8>,
}

fn open_image_stream(
    source: String,
    timeout: Duration,
    limit: usize,
) -> Result<PendingImage, String> {
    let mut request = HttpRequest::get(source.trim());
    request.timeout_ms = Some(timeout.as_millis().clamp(1, u128::from(u32::MAX)) as u32);
    let stream = host::fetch_stream(&request).map_err(|e| match e {
        Error::Denied(capability) => format!("network permission denied: {capability}"),
        _ => e.to_string(),
    })?;
    if !(200..300).contains(&stream.status()) {
        return Err(format!("HTTP {}", stream.status()));
    }
    let headers = stream.headers();
    let mime = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        .map(|(_, value)| {
            value
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase()
        })
        .unwrap_or_default();
    if !mime.starts_with("image/") {
        return Err("network response is not an image".into());
    }
    if headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .filter_map(|(_, value)| value.trim().parse::<u64>().ok())
        .any(|length| length > limit as u64)
    {
        return Err("network image exceeds 15 MiB".into());
    }
    Ok(PendingImage {
        source,
        stream,
        budget: TransferBudget::new(),
        mime,
        bytes: Vec::new(),
    })
}

fn resolve_network(
    queue: &mut VecDeque<String>,
    result: &mut ResolvedImages,
    resolved: &mut usize,
    total: usize,
    stored: &mut usize,
    limits: ResolutionLimits,
    progress: &mut dyn FnMut(usize, usize) -> bool,
) {
    let mut budget = TransferBudget::new();
    let mut active: Vec<PendingImage> = Vec::new();
    while !queue.is_empty() || !active.is_empty() {
        if !progress(*resolved, total) {
            result.cancelled = true;
            return;
        }
        if budget.elapsed() >= limits.total_timeout {
            for item in active.drain(..) {
                result
                    .warnings
                    .push(warning(&item.source, "network image batch timed out"));
                *resolved += 1;
            }
            for source in queue.drain(..) {
                result
                    .warnings
                    .push(warning(&source, "network image batch timed out"));
                *resolved += 1;
            }
            break;
        }
        while active.len() < PARALLEL_DOWNLOADS && !queue.is_empty() {
            let remaining = limits.total_timeout.saturating_sub(budget.elapsed());
            if remaining.is_zero() {
                break;
            }
            let source = queue.pop_front().expect("checked queue");
            let opening = Instant::now();
            let opened = open_image_stream(
                source.clone(),
                limits.image_timeout.min(remaining),
                limits.image_bytes,
            );
            let paused = opening.elapsed();
            budget.pause(paused);
            // Opening another host's permission prompt must not expire streams
            // which were already approved and are awaiting their next read.
            for item in &mut active {
                item.budget.pause(paused);
            }
            match opened {
                Ok(item) => active.push(item),
                Err(reason) => {
                    result.warnings.push(warning(&source, reason));
                    *resolved += 1;
                }
            }
            if !progress(*resolved, total) {
                result.cancelled = true;
                return;
            }
        }
        let mut index = 0;
        while index < active.len() {
            if !progress(*resolved, total) {
                result.cancelled = true;
                return;
            }
            let item = &mut active[index];
            let remaining = limits
                .image_timeout
                .saturating_sub(item.budget.elapsed())
                .min(limits.total_timeout.saturating_sub(budget.elapsed()));
            let outcome: Option<Result<(), String>> = if remaining.is_zero() {
                Some(Err("network image timed out".into()))
            } else {
                let max_bytes = (limits.image_bytes.saturating_sub(item.bytes.len()) + 1)
                    .min(STREAM_CHUNK as usize) as u32;
                // The streams' bodies download concurrently on the host; short
                // round-robin reads avoid one stalled server blocking all four.
                let wait_ms = remaining.as_millis().clamp(1, 50) as u32;
                match item.stream.read(max_bytes, wait_ms) {
                    Ok(chunk) => {
                        if item.bytes.len().saturating_add(chunk.bytes.len()) > limits.image_bytes {
                            Some(Err("network image exceeds 15 MiB".into()))
                        } else {
                            item.bytes.extend_from_slice(&chunk.bytes);
                            chunk.done.then_some(Ok(()))
                        }
                    }
                    Err(error) => Some(Err(error.to_string())),
                }
            };
            if let Some(outcome) = outcome {
                let item = active.remove(index);
                let asset = outcome
                    .and_then(|()| asset_from_bytes(item.bytes, &item.mime, limits.image_bytes));
                insert_asset(result, item.source, asset, stored, limits.asset_bytes);
                *resolved += 1;
            } else {
                index += 1;
            }
        }
    }
}

/// Decode one raster image within the Wasm memory budget. SVG is intentionally
/// retained as a vector asset for DOCX and is a visible placeholder in PDF/PNG.
pub fn decode_rgba(asset: &ImageAsset) -> Result<Vec<u8>, String> {
    Ok(decode_raster(asset)?.into_rgba8().into_raw())
}

fn decode_raster(asset: &ImageAsset) -> Result<image::DynamicImage, String> {
    check_dimensions(asset.width, asset.height)?;
    if asset.mime == "image/svg+xml" {
        return Err(
            "SVG rasterization is not available; the original SVG is retained in Word".into(),
        );
    }
    let format = image::guess_format(&asset.bytes).map_err(|_| "unrecognized raster image")?;
    let mut reader = ImageReader::with_format(Cursor::new(&asset.bytes), format);
    reader.limits(image_limits());
    let image = reader
        .decode()
        .map_err(|e| format!("image decoding failed: {e}"))?;
    if image.width() != asset.width || image.height() != asset.height {
        return Err("image dimensions changed during decoding".into());
    }
    Ok(image)
}

/// Convert supported raster formats (including WebP) into an embedded PNG.
pub fn as_png(asset: &ImageAsset) -> Result<Vec<u8>, String> {
    let rgba = decode_rgba(asset)?;
    if asset.mime == "image/png" {
        return Ok(asset.bytes.clone());
    }
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(
            &rgba,
            asset.width,
            asset.height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| format!("PNG encoding failed: {e}"))?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err("converted image exceeds 15 MiB".into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::{HttpResponse, mock::MockHost};

    fn add_fixture_image(host: &MockHost, path: &str, bytes: &[u8]) {
        host.add_file_bytes(path, bytes);
        // MockHost stores exact strings; a real host treats these separator
        // forms as the same path. Register the native join spelling as well.
        let file = Path::new(path);
        let joined = file.parent().unwrap().join(file.file_name().unwrap());
        if joined.to_string_lossy() != path {
            host.add_file_bytes(&joined.to_string_lossy(), bytes);
        }
    }

    fn png() -> Vec<u8> {
        let mut bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut bytes)
            .write_image(&[255, 0, 0, 255], 1, 1, image::ExtendedColorType::Rgba8)
            .unwrap();
        bytes
    }

    fn blocks(sources: &[&str]) -> Vec<Block> {
        vec![Block::Paragraph(
            sources
                .iter()
                .map(|source| Inline::Image {
                    source: (*source).to_owned(),
                    alt: "图片".into(),
                    title: String::new(),
                })
                .collect(),
        )]
    }

    #[test]
    fn resolves_utf8_encoded_paths_plus_absolute_and_file_urls() {
        let host = MockHost::install().with_capabilities(&["project.read"]);
        add_fixture_image(&host, "/project/docs/按钮 图+1.png", &png());
        let project = host.invocation().project().unwrap();
        let references = [
            "%E6%8C%89%E9%92%AE%20%E5%9B%BE%2B1.png?size=2#preview",
            "/project/docs/按钮 图+1.png",
            "file:///project/docs/%E6%8C%89%E9%92%AE%20%E5%9B%BE+1.png",
            "file://localhost/project/docs/按钮%20图+1.png",
        ];
        let result = resolve_images(
            &project,
            "/project/docs/readme.md",
            &blocks(&references),
            &mut |_, _| true,
        );
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
        assert_eq!(result.images.len(), 4);
        assert!(
            result
                .images
                .values()
                .all(|image| image.width == 1 && image.height == 1)
        );
    }

    #[test]
    fn missing_and_outside_project_images_do_not_drop_valid_images() {
        let host = MockHost::install().with_capabilities(&["project.read"]);
        add_fixture_image(&host, "/project/pixel.png", &png());
        add_fixture_image(&host, "/private/outside.png", &png());
        let project = host.invocation().project().unwrap();
        let result = resolve_images(
            &project,
            "/project/doc.md",
            &blocks(&[
                "pixel.png",
                "missing.png",
                "/private/outside.png",
                "../outside.png",
            ]),
            &mut |_, _| true,
        );
        assert_eq!(result.images.len(), 1);
        assert_eq!(result.warnings.len(), 3);
        assert!(!result.cancelled);
    }

    #[test]
    fn data_images_use_real_mime_and_validate_payload() {
        let source = format!("data:image/png;base64,{}", STANDARD.encode(png()));
        let image = data_image(&source, MAX_IMAGE_BYTES).unwrap();
        assert_eq!(image.mime, "image/png");
        assert_eq!(decode_rgba(&image).unwrap(), vec![255, 0, 0, 255]);
        assert!(data_image("data:text/plain;base64,eA==", MAX_IMAGE_BYTES).is_err());
        assert!(data_image("data:image/png;base64,%%%%", MAX_IMAGE_BYTES).is_err());
        assert!(data_image("data:image/png,invalid", MAX_IMAGE_BYTES).is_err());
        assert!(data_image(&source, 2).is_err());
    }

    #[test]
    fn svg_keeps_vector_bytes_and_uses_width_or_viewbox_without_io() {
        let svg = b"<svg xmlns='http://www.w3.org/2000/svg' width='1in' height='36pt'><path d='M0 0'/></svg>".to_vec();
        let image = asset_from_bytes(svg.clone(), "image/svg+xml", MAX_IMAGE_BYTES).unwrap();
        assert_eq!((image.width, image.height), (96, 48));
        assert_eq!(image.bytes, svg);
        assert!(decode_rgba(&image).is_err());
        let encoded = "data:image/svg+xml,%3Csvg%20viewBox%3D%270%200%20640%20360%27%2F%3E";
        let image = data_image(encoded, MAX_IMAGE_BYTES).unwrap();
        assert_eq!((image.width, image.height), (640, 360));
        assert!(
            asset_from_bytes(
                b"<svg width='20000' height='20000'/>".to_vec(),
                "",
                MAX_IMAGE_BYTES
            )
            .is_err()
        );
        assert!(asset_from_bytes(b"<!DOCTYPE svg [<!ENTITY remote SYSTEM 'file:///secret'>]><svg width='1' height='1'/>".to_vec(), "", MAX_IMAGE_BYTES).is_err());
    }

    #[test]
    fn network_responses_download_through_explicit_host_grants_and_fail_independently() {
        let host = MockHost::install().with_capabilities(&["project.read", "net:images.example"]);
        host.on_fetch(|request| {
            if request.url.ends_with("/slow.png") {
                return Err(Error::Failed("timed out".into()));
            }
            let (status, mime, data) = if request.url.ends_with("/missing.png") {
                (404, "image/png", png())
            } else if request.url.ends_with("/html.png") {
                (200, "text/html", b"<html>error</html>".to_vec())
            } else {
                (200, "image/png; charset=binary", png())
            };
            Ok(HttpResponse {
                status,
                headers: vec![("Content-Type".into(), mime.into())],
                body: data,
            })
        });
        let project = host.invocation().project().unwrap();
        let result = resolve_images(
            &project,
            "/project/doc.md",
            &blocks(&[
                "https://images.example/pixel.png",
                "https://images.example/pixel.png",
                "https://images.example/missing.png",
                "https://images.example/html.png",
                "https://images.example/slow.png",
                "https://unapproved.example/pixel.png",
            ]),
            &mut |_, _| true,
        );
        assert_eq!(result.images.len(), 1);
        assert_eq!(result.warnings.len(), 4);
        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.contains("permission denied"))
        );
        assert!(result.warnings.iter().any(|w| w.contains("timed out")));
    }

    #[test]
    fn oversized_and_undeclared_length_downloads_are_bounded() {
        let host = MockHost::install().with_capabilities(&["project.read", "net:images.example"]);
        host.on_fetch(|request| {
            Ok(HttpResponse {
                status: 200,
                headers: if request.url.ends_with("/declared.png") {
                    vec![
                        ("Content-Type".into(), "image/png".into()),
                        ("Content-Length".into(), "65".into()),
                    ]
                } else {
                    vec![("Content-Type".into(), "image/png".into())]
                },
                body: vec![1; 65],
            })
        });
        let project = host.invocation().project().unwrap();
        let result = resolve_with_limits(
            &project,
            "/project/doc.md",
            &blocks(&[
                "https://images.example/declared.png",
                "https://images.example/stream.png",
            ]),
            &mut |_, _| true,
            ResolutionLimits {
                image_bytes: 64,
                ..ResolutionLimits::default()
            },
        );
        assert!(result.images.is_empty());
        assert_eq!(result.warnings.len(), 2);
        assert!(result.warnings.iter().all(|w| w.contains("exceeds")));
    }

    #[test]
    fn cumulative_assets_and_cancelled_batches_are_bounded() {
        let host = MockHost::install().with_capabilities(&["project.read"]);
        let bytes = png();
        add_fixture_image(&host, "/project/one.png", &bytes);
        add_fixture_image(&host, "/project/two.png", &bytes);
        let project = host.invocation().project().unwrap();
        let inputs = blocks(&["one.png", "two.png"]);
        let result = resolve_with_limits(
            &project,
            "/project/doc.md",
            &inputs,
            &mut |_, _| true,
            ResolutionLimits {
                asset_bytes: bytes.len(),
                ..ResolutionLimits::default()
            },
        );
        assert_eq!(result.images.len(), 1);
        assert_eq!(result.warnings.len(), 1);
        let cancelled = resolve_images(&project, "/project/doc.md", &inputs, &mut |_, _| false);
        assert!(cancelled.cancelled);
        assert!(cancelled.images.is_empty());
    }

    #[test]
    fn raster_conversion_preserves_pixels_and_invalid_bodies_fail_cleanly() {
        let source = asset_from_bytes(png(), "image/png", MAX_IMAGE_BYTES).unwrap();
        let encoded = as_png(&source).unwrap();
        assert_eq!(
            image::load_from_memory(&encoded)
                .unwrap()
                .into_rgba8()
                .into_raw(),
            vec![255, 0, 0, 255]
        );
        assert!(asset_from_bytes(vec![0; 20], "image/png", MAX_IMAGE_BYTES).is_err());
        let mut truncated = source.clone();
        truncated.bytes.truncate(16);
        assert!(decode_rgba(&truncated).is_err());
    }

    #[test]
    fn valid_headers_with_truncated_pixels_warn_before_every_format_receives_assets() {
        let mut damaged = png();
        let idat = damaged
            .windows(4)
            .position(|bytes| bytes == b"IDAT")
            .unwrap();
        let payload_length =
            u32::from_be_bytes(damaged[idat - 4..idat].try_into().unwrap()) as usize;
        damaged.truncate(idat + 4 + (payload_length / 2).max(1));
        // The original header-only validation accepted this genuine PNG.
        assert_eq!(
            ImageReader::with_format(Cursor::new(&damaged), ImageFormat::Png)
                .into_dimensions()
                .unwrap(),
            (1, 1)
        );
        assert!(
            asset_from_bytes(damaged.clone(), "image/png", MAX_IMAGE_BYTES)
                .unwrap_err()
                .contains("image decoding failed")
        );

        let host = MockHost::install().with_capabilities(&["project.read", "net:images.example"]);
        add_fixture_image(&host, "/project/good.png", &png());
        add_fixture_image(&host, "/project/damaged.png", &damaged);
        let data_url = format!("data:image/png;base64,{}", STANDARD.encode(&damaged));
        host.on_fetch(move |_| {
            Ok(HttpResponse {
                status: 200,
                headers: vec![("Content-Type".into(), "image/png".into())],
                body: damaged.clone(),
            })
        });
        let project = host.invocation().project().unwrap();
        let result = resolve_images(
            &project,
            "/project/doc.md",
            &blocks(&[
                "good.png",
                "damaged.png",
                &data_url,
                "https://images.example/damaged.png",
            ]),
            &mut |_, _| true,
        );
        assert_eq!(result.images.len(), 1);
        assert!(result.images.contains_key("good.png"));
        assert_eq!(result.warnings.len(), 3);
        assert!(
            result
                .warnings
                .iter()
                .all(|warning| warning.contains("image decoding failed"))
        );
        assert!(!result.cancelled);
    }

    #[test]
    fn wasi_path_interpretation_preserves_windows_drive_and_unc_roots() {
        let markdown = "C:/work/docs/readme.md";
        assert_eq!(
            local_path(markdown, "C:/work/assets/a%20b.png").unwrap(),
            "C:/work/assets/a b.png"
        );
        assert_eq!(
            local_path(markdown, "file:///C:/work/assets/a.png").unwrap(),
            "C:/work/assets/a.png"
        );
        assert_eq!(
            local_path(markdown, "//server/share/a.png").unwrap(),
            "//server/share/a.png"
        );
        assert_eq!(
            local_path(markdown, r"\\server\share\a.png").unwrap(),
            r"\\server\share\a.png"
        );
        assert_eq!(
            Path::new(&local_path(markdown, "images/a.png").unwrap()),
            Path::new("C:/work/docs/images/a.png")
        );
        assert_eq!(
            local_path("/work/docs/readme.md", "/work/assets/a.png").unwrap(),
            "/work/assets/a.png"
        );
    }

    #[test]
    fn first_and_later_host_approval_waits_do_not_consume_transfer_budgets() {
        let now = Instant::now();
        let mut batch = TransferBudget {
            started: now,
            paused: Duration::ZERO,
        };
        // A first host can take a minute to approve before any body is read.
        batch.pause(Duration::from_secs(60));
        let first_opened = now + Duration::from_secs(60);
        let mut first = TransferBudget {
            started: first_opened,
            paused: Duration::ZERO,
        };
        assert_eq!(batch.elapsed_at(first_opened), Duration::ZERO);
        // Two seconds of transfer, then a different host asks for approval.
        let later_approval = Duration::from_secs(45);
        batch.pause(later_approval);
        first.pause(later_approval);
        let after_approval = first_opened + Duration::from_secs(2) + later_approval;
        assert_eq!(batch.elapsed_at(after_approval), Duration::from_secs(2));
        assert_eq!(first.elapsed_at(after_approval), Duration::from_secs(2));
        // Actual body inactivity continues consuming the original ten seconds.
        assert_eq!(
            first.elapsed_at(after_approval + Duration::from_secs(8)),
            Duration::from_secs(10)
        );
    }
}
