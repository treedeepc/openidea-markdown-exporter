use super::{
    fonts::Fonts,
    layout::{HEIGHT, Layout, Primitive, WIDTH},
    raster::Builder,
};
use crate::images::{ImageAsset, ImageMap};
use base64::{Engine, engine::general_purpose::STANDARD};
use openidea_plugin::{Error, FileDialog, FileFilter, Invocation, NotificationLevel, host};
use tiny_skia::{FillRule, FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint, Transform};

const KEY: &str = "watermark.image.v1";
const SOURCE: &str = "\0mdgo-watermark";
const EDGE: u32 = 1200;

fn image(bytes: &[u8]) -> Result<Pixmap, String> {
    if bytes.len() > 4 * 1024 * 1024
        || !matches!(
            image::guess_format(bytes),
            Ok(image::ImageFormat::Png | image::ImageFormat::Jpeg)
        )
    {
        return Err("请选择不超过 4 MiB 的 PNG 或 JPEG 水印图片".into());
    }
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let (w, h) = reader.into_dimensions().map_err(|_| "无法识别水印尺寸")?;
    if w == 0 || h == 0 || w.max(h) > 8192 || w as u64 * h as u64 > 8_000_000 {
        return Err("水印图片不能超过 800 万像素，最长边不能超过 8192 像素".into());
    }
    let decoded = image::load_from_memory(bytes).map_err(|_| "水印图片解码失败")?;
    let rgba = if w.max(h) > EDGE {
        decoded.thumbnail(EDGE, EDGE)
    } else {
        decoded
    }
    .into_rgba8();
    let mut pix = Pixmap::new(rgba.width(), rgba.height()).ok_or("水印图片尺寸无效")?;
    for (dst, src) in pix.pixels_mut().iter_mut().zip(rgba.pixels()) {
        let [r, g, b, a] = src.0;
        *dst = tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
    }
    if pix.pixels().iter().all(|p| p.alpha() == 0) {
        return Err("水印图片完全透明，请选择其他图片".into());
    }
    Ok(pix)
}

pub(crate) fn manage(ctx: &Invocation, import: bool) -> Result<Option<String>, Error> {
    let msg = if import {
        let dialog = FileDialog {
            filters: vec![FileFilter {
                name: "PNG / JPEG".into(),
                extensions: vec!["png".into(), "jpg".into(), "jpeg".into()],
            }],
            ..Default::default()
        };
        let Some(path) = host::pick_file("选择当前项目中的水印图片", &dialog)? else {
            return Ok(None);
        };
        store(ctx, &path)?;
        format!(
            "已保存水印图片 {}。请开启水印并将类型设为图片。",
            path.rsplit(['/', '\\']).next().unwrap_or("")
        )
    } else {
        host::storage::delete(KEY)?;
        "已移除水印图片。可关闭水印或改用文字。".into()
    };
    host::notify(NotificationLevel::Info, "Markdown Exporter", &msg);
    Ok(Some(msg))
}

pub(crate) fn store(ctx: &Invocation, path: &str) -> Result<(), Error> {
    let bytes = ctx
        .project()
        .ok_or("请先打开项目")?
        .read_bytes(path)
        .map_err(|_| Error::Invalid("无法读取图片，请从当前项目内选择 PNG 或 JPEG".into()))?;
    let pix = image(&bytes).map_err(Error::Invalid)?;
    let png = pix.encode_png().map_err(|e| Error::Failed(e.to_string()))?;
    host::storage::set(KEY, &STANDARD.encode(png))?;
    Ok(())
}
pub(crate) fn stored() -> Result<bool, Error> {
    Ok(host::storage::get(KEY)?.is_some())
}
pub(crate) fn remove() -> Result<(), Error> {
    host::storage::delete(KEY)
}

fn text(value: &str) -> Result<(Pixmap, f32), String> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > 48 || value.chars().any(char::is_control) {
        return Err("请在导出设置里填写 1 至 48 个字符的单行水印文字".into());
    }
    let fonts = Fonts::new()?;
    let face = fonts.face(true);
    let em = face.units_per_em() as f32;
    let mut paths = Vec::new();
    let mut pen = 0.;
    let (mut left, mut right, mut bottom, mut top) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for ch in value.chars() {
        let id = face
            .glyph_index(ch)
            .ok_or_else(|| format!("内置字体不支持水印字符「{ch}」，请换用图片水印"))?;
        let mut builder = Builder(PathBuilder::new());
        if let (Some(b), Some(path)) = (face.outline_glyph(id, &mut builder), builder.0.finish()) {
            left = left.min(pen + b.x_min as f32);
            right = right.max(pen + b.x_max as f32);
            bottom = bottom.min(b.y_min as f32);
            top = top.max(b.y_max as f32);
            paths.push((pen, path));
        }
        pen += fonts.natural_advance(ch, em, true);
    }
    if paths.is_empty() {
        return Err("水印文字没有可显示的字符".into());
    }
    let scale = (EDGE - 4) as f32 / (right - left).max(top - bottom);
    let mut pix = Pixmap::new(
        ((right - left) * scale).ceil() as u32 + 4,
        ((top - bottom) * scale).ceil() as u32 + 4,
    )
    .ok_or("水印尺寸无效")?;
    let mut paint = Paint::default();
    paint.set_color_rgba8(48, 62, 82, 255);
    for (x, path) in paths {
        pix.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::from_row(
                scale,
                0.,
                0.,
                -scale,
                2. + (x - left) * scale,
                2. + top * scale,
            ),
            None,
        );
    }
    Ok((pix, em * scale))
}

pub(crate) struct Mark {
    pub asset: ImageAsset,
    // Physical dimensions are chosen before arranging copies. The grid never sets the font size.
    points_per_pixel: f32,
    size_ratio: f32,
    line_gap: f32,
    source_size: (f32, f32),
    rotation: (f32, f32),
    grid: (usize, usize),
}

pub(crate) fn configured(
    options: &serde_json::Value,
    custom: Option<&[u8]>,
) -> Result<Option<Mark>, Error> {
    if !options["enabled"].as_bool().unwrap_or(false) {
        return Ok(None);
    }
    let mut pixels_per_em = None;
    let src = if let Some(bytes) = custom {
        image(bytes).map_err(Error::Invalid)?
    } else if options["type"] == "Image" {
        let encoded = host::storage::get(KEY)?.ok_or("请在导出设置里先导入水印图片")?;
        let bytes = STANDARD
            .decode(encoded)
            .map_err(|_| Error::Invalid("请重新导入水印图片".into()))?;
        Pixmap::decode_png(&bytes).map_err(|_| Error::Invalid("请重新导入水印图片".into()))?
    } else {
        let (pix, em) = text(options["text"].as_str().unwrap_or("")).map_err(Error::Invalid)?;
        pixels_per_em = Some(em);
        pix
    };
    let angle: f32 = match options["direction"].as_str() {
        Some("Horizontal") => 0.,
        Some("Down 30°") => 30.,
        Some("Vertical") => 90.,
        _ => -30.,
    };
    let opacity = options["opacity"].as_u64().unwrap_or(15).clamp(5, 100);
    let size = match options["size"].as_str() {
        Some("Small") => 12.,
        Some("Large") => 32.,
        _ => 20.,
    };
    let (s, c) = angle.to_radians().sin_cos();
    let (w, h) = (src.width() as f32, src.height() as f32);
    let (dx, dy) = (c.abs() * w + s.abs() * h, c.abs() * h + s.abs() * w);
    let mut pix = Pixmap::new(dx.ceil() as u32 + 2, dy.ceil() as u32 + 2).ok_or("水印尺寸无效")?;
    let transform = Transform::from_row(
        c,
        s,
        -s,
        c,
        1. + (dx - c * w + s * h) / 2.,
        1. + (dy - s * w - c * h) / 2.,
    );
    let paint = PixmapPaint {
        opacity: opacity as f32 / 100.,
        quality: FilterQuality::Bilinear,
        ..Default::default()
    };
    pix.draw_pixmap(0, 0, src.as_ref(), &paint, transform, None);
    let asset = ImageAsset {
        bytes: pix.encode_png().map_err(|e| Error::Failed(e.to_string()))?,
        mime: "image/png".into(),
        width: pix.width(),
        height: pix.height(),
    };
    Ok(Some(Mark {
        asset,
        points_per_pixel: pixels_per_em.map_or(320. / w.max(h), |em| 32. / em),
        size_ratio: size / 32.,
        line_gap: match options["lineSpacing"].as_str() {
            Some("Compact") => 1.,
            Some("Wide") => 3.,
            Some("Extra wide") => 4.,
            _ => 2.,
        },
        source_size: (w, h),
        rotation: (s, c),
        grid: if options["placement"] != "Tiled" {
            (1, 1)
        } else {
            match options["density"].as_str() {
                Some("Sparse") => (1, 2),
                Some("Dense") => (3, 4),
                Some("Extra dense") => (4, 6),
                _ => (2, 3),
            }
        },
    }))
}

impl Mark {
    pub fn positions(&self, height: f32) -> Vec<[f32; 4]> {
        let (cols, rows_per_page) = self.grid;
        let rows = (height / HEIGHT * rows_per_page as f32).round().max(1.) as usize;
        let (aw, ah) = (self.asset.width as f32, self.asset.height as f32);
        if self.grid == (1, 1) {
            let scale = self
                .points_per_pixel
                .min(WIDTH * 0.94 / aw)
                .min(height * 0.94 / ah)
                * self.size_ratio;
            let (w, h) = (aw * scale, ah * scale);
            let count = rows.min(((height + 4.) / (h + 4.)).floor().max(1.) as usize);
            return (0..count)
                .map(|i| {
                    [
                        (WIDTH - w) * 0.5,
                        (i as f32 + 0.5) * height / count as f32 - h * 0.5,
                        w,
                        h,
                    ]
                })
                .collect();
        }
        // A tiled stamp keeps its physical size even when it crosses a page edge.
        let scale = self.points_per_pixel * self.size_ratio;
        let unit = 32. * self.size_ratio;
        let (sin, cos) = self.rotation;
        // Transpose vertical text so the same traversal works for every direction.
        let vertical = cos.abs() < 0.001;
        let (width, height, w, h, c, s, columns, lines, page_height) = if vertical {
            (
                height,
                WIDTH,
                ah * scale,
                aw * scale,
                1.,
                0.,
                rows_per_page,
                cols,
                WIDTH,
            )
        } else {
            (
                WIDTH,
                height,
                aw * scale,
                ah * scale,
                cos,
                sin,
                cols,
                rows_per_page,
                HEIGHT,
            )
        };
        let along = ((if vertical { HEIGHT } else { WIDTH }) / columns as f32)
            .max(self.source_size.0 * scale + unit);
        let across = (page_height / lines as f32 * c * 0.85)
            .max(self.source_size.1 * scale + unit * self.line_gap);
        let dx = along * c;
        let dy = across / c;
        // Repeat along the baseline, then translate parallel rows. Include partial
        // stamps at both ends without moving the first or last row inward.
        let x0 = (width - w) * 0.5
            + if columns % 2 == 0 && dx <= width * 0.5 {
                dx * 0.5
            } else {
                0.
            };
        let y0 = (height - h) * 0.5
            + if lines % 2 == 0 && dy <= height * 0.5 {
                dy * 0.5
            } else {
                0.
            };
        let visible = |origin: f32, size: f32, limit: f32, step: f32| {
            ((-size - origin) / step).floor() as i32 + 1..((limit - origin) / step).ceil() as i32
        };
        let mut out = Vec::new();
        for i in visible(x0, w, width, dx) {
            let x = x0 + i as f32 * dx;
            let base = y0 + i as f32 * along * s;
            for j in visible(base, h, height, dy) {
                let y = base + j as f32 * dy;
                out.push(if vertical { [y, x, h, w] } else { [x, y, w, h] });
            }
        }
        out
    }
}

pub(crate) fn layout<'a>(
    blocks: &[crate::document::Block],
    images: &'a mut ImageMap,
    continuous: bool,
    mark: Option<Mark>,
) -> Result<Layout<'a>, String> {
    let Some(mark) = mark else {
        return super::layout(blocks, images, continuous);
    };
    if images.contains_key(SOURCE) {
        return Err("水印资源冲突".into());
    }
    images.insert(SOURCE.into(), mark.asset.clone());
    let mut layout = super::layout(blocks, images, continuous)?;
    for page in &mut layout.pages {
        for [x, y, width, height] in mark.positions(page.height) {
            page.items.push(Primitive::Image {
                source: SOURCE.into(),
                alt: String::new(),
                x,
                y,
                width,
                height,
            });
        }
    }
    Ok(layout)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tilted_lines_keep_clear_space_even_between_adjacent_columns() {
        for direction in ["Up 30°", "Down 30°", "Vertical", "Horizontal"] {
            let mut last = usize::MAX;
            for (spacing, gap) in [
                ("Compact", 32.),
                ("Normal", 64.),
                ("Wide", 96.),
                ("Extra wide", 128.),
            ] {
                let options = serde_json::json!({"enabled":true,"text":"导出水印文字大小与显示效果测试","direction":direction,"placement":"Tiled","density":"Extra dense","size":"Large","lineSpacing":spacing});
                let mark = configured(&options, None).unwrap().unwrap();
                let pos = mark.positions(HEIGHT);
                assert!(pos.len() <= last);
                last = pos.len();
                let (s, c) = mark.rotation;
                for (i, a) in pos.iter().enumerate() {
                    for b in &pos[i + 1..] {
                        let (x, y) = (b[0] - a[0], b[1] - a[1]);
                        let scale = a[2] / mark.asset.width as f32;
                        let across = (x * c + y * s).abs() - mark.source_size.0 * scale;
                        let clear = (-x * s + y * c).abs() - mark.source_size.1 * scale;
                        assert!(
                            across >= 31.99 || clear + 0.01 >= gap,
                            "{direction} {spacing} {clear}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn image_presets_use_points_even_in_dense_grids() {
        let bytes = include_bytes!("../../tests/fixtures/assets/md2other-icon.png");
        for (size, points) in [("Small", 120.), ("Medium", 200.), ("Large", 320.)] {
            let options = serde_json::json!({"enabled":true,"type":"Image","direction":"Horizontal","placement":"Tiled","density":"Extra dense","size":size});
            let mark = configured(&options, Some(bytes)).unwrap().unwrap();
            let [_, _, w, h] = mark.positions(HEIGHT)[0];
            assert!((w.max(h) - points).abs() < points * 0.04);
        }
    }

    #[test]
    fn long_png_matches_the_selected_size_across_densities() {
        let mut options = serde_json::json!({"enabled":true,"text":"导出水印文字大小与显示效果测试","direction":"Up 30°","placement":"Tiled","density":"Extra dense","size":"Large"});
        let mut images = ImageMap::new();
        let mut page = layout(&[], &mut images, true, configured(&options, None).unwrap()).unwrap();
        let height = 3987.8 * 72. / 150.;
        page.pages[0].height = height;
        page.pages[0].items.clear();
        let mark = configured(&options, None).unwrap().unwrap();
        let positions = mark.positions(height);
        options["density"] = serde_json::json!("Sparse");
        assert_eq!(
            positions[0][2],
            configured(&options, None)
                .unwrap()
                .unwrap()
                .positions(height)[0][2]
        );
        for [x, y, width, height] in positions {
            page.pages[0].items.push(Primitive::Image {
                source: SOURCE.into(),
                alt: String::new(),
                x,
                y,
                width,
                height,
            });
        }
        let out = super::super::render_png(&page, 150, false).unwrap();
        let img = image::load_from_memory(&out[0]).unwrap().to_rgb8();
        assert_eq!(img.dimensions(), (1241, 3988));
        assert!(img.pixels().any(|p| p[0] < 245));
    }

    #[test]
    fn density_grids_fit_and_scale_for_long_images() {
        for (density, n) in [
            ("Sparse", 2),
            ("Standard", 6),
            ("Dense", 12),
            ("Extra dense", 24),
        ] {
            let mut options = serde_json::json!({"enabled":true,"text":"审阅","placement":"Tiled","density":density,"size":"Large"});
            let mark = configured(&options, None).unwrap().unwrap();
            assert!(mark.positions(HEIGHT).len() >= n);
            assert!(mark.positions(HEIGHT * 2.).len() >= 2 * n);
            for [x, y, w, h] in mark.positions(118.) {
                assert!(x < WIDTH && y < 118. && x + w > 0. && y + h > 0.)
            }
            options["placement"] = serde_json::json!("Centered");
            assert_eq!(
                configured(&options, None)
                    .unwrap()
                    .unwrap()
                    .positions(HEIGHT)
                    .len(),
                1
            );
        }
    }
}
