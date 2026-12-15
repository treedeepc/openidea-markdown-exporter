//! PNG rendering uses bounded horizontal bands, including for 300 DPI long images.
//! No full-document RGBA allocation is required.
use super::{
    fonts::Fonts,
    layout::{Layout, Page, Primitive, WIDTH},
};
use crate::document::TextStyle;
use crate::images::{ImageMap, decode_rgba};
use std::collections::{BTreeMap, VecDeque};
use std::io::{self, Write};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};
use ttf_parser::OutlineBuilder;

const BAND_ROWS: usize = 256;
const MAX_LONG_HEIGHT: usize = 30_000;
const GLYPH_CACHE_BYTES: usize = 8 * 1024 * 1024;
const IMAGE_CACHE_BYTES: usize = 48 * 1024 * 1024;
const TOTAL_OUTPUT_BYTES: usize = 64 * 1024 * 1024;

struct LimitedOutput(Vec<u8>);
impl Write for LimitedOutput {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.0.len().saturating_add(bytes.len()) > super::MAX_OUTPUT {
            return Err(io::Error::other(
                "导出 PNG 超过插件的单文件 32 MiB 保护上限，请降低 DPI 或分页导出",
            ));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
pub(super) struct Builder(pub(super) PathBuilder);
impl OutlineBuilder for Builder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y)
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y)
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.quad_to(x1, y1, x, y)
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.cubic_to(x1, y1, x2, y2, x, y)
    }
    fn close(&mut self) {
        self.0.close()
    }
}
struct Glyph {
    left: i32,
    top: i32,
    width: usize,
    height: usize,
    alpha: Vec<u8>,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct GlyphKey {
    ch: char,
    size_64: u32,
    bold: bool,
    italic: bool,
    code: bool,
}
struct GlyphCache {
    items: BTreeMap<GlyphKey, Glyph>,
    bytes: usize,
}
impl GlyphCache {
    fn new() -> Self {
        Self {
            items: BTreeMap::new(),
            bytes: 0,
        }
    }
    fn get(
        &mut self,
        fonts: &Fonts,
        ch: char,
        size: f32,
        style: &TextStyle,
    ) -> Result<&Glyph, String> {
        let key = GlyphKey {
            ch,
            size_64: (size * 64.0).round() as u32,
            bold: style.bold,
            italic: style.italic,
            code: style.code,
        };
        if !self.items.contains_key(&key) {
            let face = fonts.face(style.bold);
            let glyph = face.glyph_index(ch).unwrap_or(ttf_parser::GlyphId(0));
            let mut builder = Builder(PathBuilder::new());
            let bounds = face.outline_glyph(glyph, &mut builder);
            let rendered = if let (Some(bounds), Some(path)) = (bounds, builder.0.finish()) {
                let scale = (key.size_64 as f32 / 64.0) / face.units_per_em() as f32;
                let skew = if style.italic { 0.21256 } else { 0.0 };
                let horizontal = if style.code && ch.is_ascii() {
                    fonts.advance(ch, size, style)
                        / fonts.natural_advance(ch, size, style.bold).max(size * 0.1)
                } else {
                    1.0
                };
                let corners = [
                    bounds.x_min as f32 * horizontal + skew * bounds.y_min as f32,
                    bounds.x_max as f32 * horizontal + skew * bounds.y_min as f32,
                    bounds.x_min as f32 * horizontal + skew * bounds.y_max as f32,
                    bounds.x_max as f32 * horizontal + skew * bounds.y_max as f32,
                ];
                let left = (corners.iter().copied().fold(f32::INFINITY, f32::min) * scale).floor()
                    as i32
                    - 1;
                let right = (corners.iter().copied().fold(f32::NEG_INFINITY, f32::max) * scale)
                    .ceil() as i32
                    + 1;
                let top = (-bounds.y_max as f32 * scale).floor() as i32 - 1;
                let bottom = (-bounds.y_min as f32 * scale).ceil() as i32 + 1;
                let w = (right - left).max(1) as u32;
                let h = (bottom - top).max(1) as u32;
                let mut pixmap = Pixmap::new(w, h).ok_or("字形位图尺寸无效")?;
                let mut paint = Paint::default();
                paint.set_color_rgba8(0, 0, 0, 255);
                pixmap.fill_path(
                    &path,
                    &paint,
                    FillRule::Winding,
                    Transform::from_row(
                        scale * horizontal,
                        0.0,
                        skew * scale,
                        -scale,
                        -left as f32,
                        -top as f32,
                    ),
                    None,
                );
                let alpha = pixmap
                    .data()
                    .chunks_exact(4)
                    .map(|pixel| pixel[3])
                    .collect();
                Glyph {
                    left,
                    top,
                    width: w as usize,
                    height: h as usize,
                    alpha,
                }
            } else {
                Glyph {
                    left: 0,
                    top: 0,
                    width: 0,
                    height: 0,
                    alpha: Vec::new(),
                }
            };
            if self.bytes + rendered.alpha.len() > GLYPH_CACHE_BYTES {
                self.items.clear();
                self.bytes = 0;
            }
            self.bytes += rendered.alpha.len();
            self.items.insert(key, rendered);
        }
        Ok(&self.items[&key])
    }
}
struct ImageCache {
    items: BTreeMap<String, Vec<u8>>,
    order: VecDeque<String>,
    bytes: usize,
}
impl ImageCache {
    fn new() -> Self {
        Self {
            items: BTreeMap::new(),
            order: VecDeque::new(),
            bytes: 0,
        }
    }
    fn get<'a>(&'a mut self, source: &str, images: &ImageMap) -> Result<&'a [u8], String> {
        if !self.items.contains_key(source) {
            let asset = images.get(source).ok_or("图片资源不存在")?;
            let decoded = decode_rgba(asset)?;
            while self.bytes + decoded.len() > IMAGE_CACHE_BYTES {
                let Some(oldest) = self.order.pop_front() else {
                    break;
                };
                if let Some(old) = self.items.remove(&oldest) {
                    self.bytes -= old.len();
                }
            }
            self.bytes += decoded.len();
            self.order.push_back(source.to_string());
            self.items.insert(source.to_string(), decoded);
        }
        Ok(&self.items[source])
    }
}
struct Band {
    pixels: Vec<u8>,
    width: usize,
    height: usize,
    top: usize,
}
impl Band {
    fn new(width: usize, height: usize, top: usize) -> Self {
        Self {
            pixels: vec![255; width * height * 3],
            width,
            height,
            top,
        }
    }
    fn blend(&mut self, x: i32, y: i32, color: [u8; 3], alpha: u8) {
        let y = y - self.top as i32;
        if x < 0 || x >= self.width as i32 || y < 0 || y >= self.height as i32 || alpha == 0 {
            return;
        }
        let index = (y as usize * self.width + x as usize) * 3;
        for channel in 0..3 {
            self.pixels[index + channel] = ((self.pixels[index + channel] as u32
                * (255 - alpha as u32)
                + color[channel] as u32 * alpha as u32
                + 127)
                / 255) as u8;
        }
    }
    fn rectangle(&mut self, x: f32, y: f32, w: f32, h: f32, color: [u8; 3]) {
        let left = (x.floor() as i32).max(0);
        let right = ((x + w).ceil() as i32).min(self.width as i32);
        let top = (y.floor() as i32).max(self.top as i32);
        let bottom = ((y + h).ceil() as i32).min((self.top + self.height) as i32);
        for yy in top..bottom {
            for xx in left..right {
                let coverage = ((xx as f32 + 1.0).min(x + w) - (xx as f32).max(x)).clamp(0.0, 1.0)
                    * ((yy as f32 + 1.0).min(y + h) - (yy as f32).max(y)).clamp(0.0, 1.0);
                self.blend(xx, yy, color, (coverage * 255.0).round() as u8);
            }
        }
    }
    fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: [u8; 3]) {
        let radius = width / 2.0;
        let left = ((x1.min(x2) - radius - 1.0).floor() as i32).max(0);
        let right = ((x1.max(x2) + radius + 1.0).ceil() as i32).min(self.width as i32);
        let top = ((y1.min(y2) - radius - 1.0).floor() as i32).max(self.top as i32);
        let bottom =
            ((y1.max(y2) + radius + 1.0).ceil() as i32).min((self.top + self.height) as i32);
        let dx = x2 - x1;
        let dy = y2 - y1;
        let length = dx * dx + dy * dy;
        for y in top..bottom {
            for x in left..right {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let t = if length > 0.0 {
                    ((px - x1) * dx + (py - y1) * dy) / length
                } else {
                    0.0
                }
                .clamp(0.0, 1.0);
                let distance = ((px - x1 - t * dx).powi(2) + (py - y1 - t * dy).powi(2)).sqrt();
                self.blend(
                    x,
                    y,
                    color,
                    ((radius + 0.5 - distance).clamp(0.0, 1.0) * 255.0).round() as u8,
                );
            }
        }
    }
    fn circle(&mut self, cx: f32, cy: f32, radius: f32, color: [u8; 3]) {
        let left = ((cx - radius - 1.0).floor() as i32).max(0);
        let right = ((cx + radius + 1.0).ceil() as i32).min(self.width as i32);
        let top = ((cy - radius - 1.0).floor() as i32).max(self.top as i32);
        let bottom = ((cy + radius + 1.0).ceil() as i32).min((self.top + self.height) as i32);
        for y in top..bottom {
            for x in left..right {
                let distance =
                    ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                self.blend(
                    x,
                    y,
                    color,
                    ((radius + 0.5 - distance).clamp(0.0, 1.0) * 255.0).round() as u8,
                );
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn text(
        &mut self,
        fonts: &Fonts,
        cache: &mut GlyphCache,
        x: f32,
        baseline: f32,
        value: &str,
        size: f32,
        style: &TextStyle,
        scale: f32,
    ) -> Result<(), String> {
        if baseline + size * 0.4 < self.top as f32
            || baseline - size * 1.4 > (self.top + self.height) as f32
        {
            return Ok(());
        }
        let color = style.color.unwrap_or([32, 33, 36]);
        let mut pen = x;
        for ch in value.chars() {
            let glyph = cache.get(fonts, ch, size, style)?;
            let left = pen.round() as i32 + glyph.left;
            let top = baseline.round() as i32 + glyph.top;
            let from = (self.top as i32 - top).max(0) as usize;
            let to = ((self.top + self.height) as i32 - top)
                .max(0)
                .min(glyph.height as i32) as usize;
            for yy in from..to {
                for xx in 0..glyph.width {
                    self.blend(
                        left + xx as i32,
                        top + yy as i32,
                        color,
                        glyph.alpha[yy * glyph.width + xx],
                    );
                }
            }
            pen += fonts.advance(ch, size / scale, style) * scale;
        }
        Ok(())
    }
    #[allow(clippy::too_many_arguments)]
    fn image(
        &mut self,
        rgba: &[u8],
        source_w: usize,
        source_h: usize,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    ) {
        let left = (x.floor() as i32).max(0);
        let right = ((x + width).ceil() as i32).min(self.width as i32);
        let top = (y.floor() as i32).max(self.top as i32);
        let bottom = ((y + height).ceil() as i32).min((self.top + self.height) as i32);
        for yy in top..bottom {
            let sy = ((yy as f32 + 0.5 - y) / height * source_h as f32 - 0.5)
                .clamp(0.0, source_h.saturating_sub(1) as f32);
            let y0 = sy.floor() as usize;
            let y1 = (y0 + 1).min(source_h - 1);
            let ty = sy - y0 as f32;
            for xx in left..right {
                let sx = ((xx as f32 + 0.5 - x) / width * source_w as f32 - 0.5)
                    .clamp(0.0, source_w.saturating_sub(1) as f32);
                let x0 = sx.floor() as usize;
                let x1 = (x0 + 1).min(source_w - 1);
                let tx = sx - x0 as f32;
                let mut pixel = [0u8; 4];
                for channel in 0..4 {
                    let a = rgba[(y0 * source_w + x0) * 4 + channel] as f32;
                    let b = rgba[(y0 * source_w + x1) * 4 + channel] as f32;
                    let c = rgba[(y1 * source_w + x0) * 4 + channel] as f32;
                    let d = rgba[(y1 * source_w + x1) * 4 + channel] as f32;
                    pixel[channel] = ((a * (1.0 - tx) + b * tx) * (1.0 - ty)
                        + (c * (1.0 - tx) + d * tx) * ty)
                        .round() as u8;
                }
                self.blend(xx, yy, [pixel[0], pixel[1], pixel[2]], pixel[3]);
            }
        }
    }
}
fn draw_band(
    band: &mut Band,
    page: &Page,
    layout: &Layout<'_>,
    fonts: &Fonts,
    glyphs: &mut GlyphCache,
    images: &mut ImageCache,
    scale: f32,
) -> Result<(), String> {
    for primitive in &page.items {
        match primitive {
            Primitive::Text {
                x,
                baseline,
                text,
                size,
                style,
            } => band.text(
                fonts,
                glyphs,
                x * scale,
                baseline * scale,
                text,
                size * scale,
                style,
                scale,
            )?,
            Primitive::Rect {
                x,
                y,
                width,
                height,
                fill,
                stroke,
            } => {
                band.rectangle(x * scale, y * scale, width * scale, height * scale, *fill);
                if let Some((color, thickness)) = stroke {
                    band.line(
                        x * scale,
                        y * scale,
                        (x + width) * scale,
                        y * scale,
                        thickness * scale,
                        *color,
                    );
                    band.line(
                        (x + width) * scale,
                        y * scale,
                        (x + width) * scale,
                        (y + height) * scale,
                        thickness * scale,
                        *color,
                    );
                    band.line(
                        (x + width) * scale,
                        (y + height) * scale,
                        x * scale,
                        (y + height) * scale,
                        thickness * scale,
                        *color,
                    );
                    band.line(
                        x * scale,
                        (y + height) * scale,
                        x * scale,
                        y * scale,
                        thickness * scale,
                        *color,
                    );
                }
            }
            Primitive::Line {
                x1,
                y1,
                x2,
                y2,
                color,
                width,
            } => band.line(
                x1 * scale,
                y1 * scale,
                x2 * scale,
                y2 * scale,
                width * scale,
                *color,
            ),
            Primitive::Circle {
                x,
                y,
                radius,
                color,
            } => band.circle(x * scale, y * scale, radius * scale, *color),
            Primitive::Image {
                source,
                x,
                y,
                width,
                height,
                ..
            } => {
                if (y + height) * scale < band.top as f32
                    || y * scale > (band.top + band.height) as f32
                {
                    continue;
                }
                let asset = layout.images.get(source).ok_or("图片资源不存在")?;
                let data = images.get(source, layout.images)?;
                band.image(
                    data,
                    asset.width as usize,
                    asset.height as usize,
                    x * scale,
                    y * scale,
                    width * scale,
                    height * scale,
                );
            }
        }
    }
    Ok(())
}
pub fn render_png(
    layout: &Layout<'_>,
    dpi: u32,
    split_pages: bool,
) -> Result<Vec<Vec<u8>>, String> {
    if ![72, 96, 150, 200, 300].contains(&dpi) {
        return Err("不支持的 PNG DPI；请选择 72、96、150、200 或 300".into());
    }
    if split_pages == layout.continuous {
        return Err("PNG 布局模式与导出模式不一致".into());
    }
    let fonts = Fonts::new()?;
    let mut glyphs = GlyphCache::new();
    let mut images = ImageCache::new();
    let scale = dpi as f32 / 72.0;
    let width = (WIDTH * scale).ceil() as usize;
    let mut result = Vec::new();
    let mut output_total = 0usize;
    for page in &layout.pages {
        let height = (page.height * scale).ceil() as usize;
        if !split_pages && height > MAX_LONG_HEIGHT {
            return Err(format!(
                "PNG 长图高度 {height} 像素超过 30,000 像素；请分页导出或降低 DPI"
            ));
        }
        let mut output = LimitedOutput(Vec::new());
        {
            let mut encoder = png::Encoder::new(&mut output, width as u32, height as u32);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_pixel_dims(Some(png::PixelDimensions {
                xppu: (dpi as f64 / 0.0254).round() as u32,
                yppu: (dpi as f64 / 0.0254).round() as u32,
                unit: png::Unit::Meter,
            }));
            let mut writer = encoder
                .write_header()
                .map_err(|e| format!("PNG 文件头生成失败: {e}"))?;
            let mut stream = writer
                .stream_writer_with_size(64 * 1024)
                .map_err(|e| format!("PNG 流创建失败: {e}"))?;
            for top in (0..height).step_by(BAND_ROWS) {
                let mut band = Band::new(width, (height - top).min(BAND_ROWS), top);
                draw_band(
                    &mut band,
                    page,
                    layout,
                    &fonts,
                    &mut glyphs,
                    &mut images,
                    scale,
                )?;
                stream
                    .write_all(&band.pixels)
                    .map_err(|e| format!("PNG 编码失败: {e}"))?;
            }
            stream
                .finish()
                .map_err(|e| format!("PNG 编码完成失败: {e}"))?;
            writer
                .finish()
                .map_err(|e| format!("PNG 文件结束失败: {e}"))?;
        }
        output_total = output_total
            .checked_add(output.0.len())
            .ok_or("PNG 总大小溢出")?;
        if output_total > TOTAL_OUTPUT_BYTES {
            return Err("本次 PNG 输出总大小超过 64 MiB，请拆分 Markdown 或降低 DPI".into());
        }
        result.push(output.0);
    }
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    #[test]
    fn supports_all_dpi_values_with_resolution_metadata() {
        let images = ImageMap::new();
        let scene = super::super::layout::layout(
            &crate::document::parse("# 中文 **粗体**\n\n正文 *italic*"),
            &images,
            true,
        )
        .unwrap();
        for dpi in [72, 96, 150, 200, 300] {
            let outputs = render_png(&scene, dpi, false).unwrap();
            let reader = png::Decoder::new(Cursor::new(&outputs[0]))
                .read_info()
                .unwrap();
            assert_eq!(
                reader.info().width,
                (WIDTH * dpi as f32 / 72.0).ceil() as u32
            );
            let physical = reader.info().pixel_dims.unwrap();
            assert_eq!(physical.unit, png::Unit::Meter);
            assert_eq!(physical.xppu, (dpi as f64 / 0.0254).round() as u32);
        }
    }
    #[test]
    fn rejects_long_height_before_creating_a_bitmap() {
        let images = ImageMap::new();
        let mut scene = super::super::layout::layout(&[], &images, true).unwrap();
        scene.pages[0].height = 30_001.0;
        assert!(
            render_png(&scene, 72, false)
                .unwrap_err()
                .contains("30,000")
        );
    }
}
