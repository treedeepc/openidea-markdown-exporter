//! Selectable PDF text, vector decoration, embedded images and navigable outlines.
use super::{
    fonts::{self, Fonts},
    layout::{HEIGHT, Heading, Layout, Primitive, WIDTH},
};
use printpdf::lopdf::content::Operation;
use printpdf::lopdf::{self, Dictionary, Object, ObjectId, Stream, StringFormat};
use printpdf::{Color, Mm, PdfDocument, PdfLayerReference, Rgb, TextMatrix};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;

fn mm(pt: f32) -> Mm {
    Mm(pt * 25.4 / 72.0)
}
fn rgb(color: [u8; 3]) -> Color {
    Color::Rgb(Rgb::new(
        color[0] as f32 / 255.0,
        color[1] as f32 / 255.0,
        color[2] as f32 / 255.0,
        None,
    ))
}
fn op(layer: &PdfLayerReference, name: &str, values: &[f32]) {
    layer.add_operation(Operation::new(
        name,
        values.iter().copied().map(Object::Real).collect(),
    ));
}
fn text(
    layer: &PdfLayerReference,
    font: &printpdf::IndirectFontRef,
    fonts: &Fonts,
    x: f32,
    baseline: f32,
    value: &str,
    size: f32,
    style: &crate::document::TextStyle,
) {
    layer.set_fill_color(rgb(style.color.unwrap_or([32, 33, 36])));
    layer.begin_text_section();
    layer.set_font(font, size);
    let skew = if style.italic { 0.21256 } else { 0.0 };
    if style.code {
        let mut pen = x;
        for ch in value.chars() {
            let horizontal = if ch.is_ascii() {
                fonts.advance(ch, size, style)
                    / fonts.natural_advance(ch, size, style.bold).max(size * 0.1)
            } else {
                1.0
            };
            layer.set_text_matrix(TextMatrix::Raw([
                horizontal,
                0.0,
                skew,
                1.0,
                pen,
                HEIGHT - baseline,
            ]));
            layer.write_text(ch.to_string(), font);
            pen += fonts.advance(ch, size, style);
        }
    } else {
        layer.set_text_matrix(TextMatrix::Raw([1.0, 0.0, skew, 1.0, x, HEIGHT - baseline]));
        layer.write_text(value, font);
    }
    layer.end_text_section();
}

pub fn render_pdf(
    layout: &Layout<'_>,
    title: &str,
    bookmarks: bool,
    page_numbers: bool,
) -> Result<Vec<u8>, String> {
    if layout.continuous {
        return Err("PDF 必须使用 A4 分页布局".into());
    }
    let fonts = Fonts::new()?;
    let (doc, first_page, first_layer) = PdfDocument::new(title, mm(WIDTH), mm(HEIGHT), "Markdown");
    let doc = doc
        .with_author("TreeDeep <shushen@treedeep.cn>")
        .with_creator("Markdown Exporter for OpenIDEA")
        .with_producer("TreeDeep · https://treedeep.cn");
    let regular = doc
        .add_external_font_with_subsetting(Cursor::new(fonts::bytes(false)?), true)
        .map_err(|error| format!("PDF 字体嵌入失败: {error}"))?;
    let bold = doc
        .add_external_font_with_subsetting(Cursor::new(fonts::bytes(true)?), true)
        .map_err(|error| format!("PDF 粗体嵌入失败: {error}"))?;
    let sources: BTreeSet<String> = layout
        .pages
        .iter()
        .flat_map(|page| page.items.iter())
        .filter_map(|item| match item {
            Primitive::Image { source, .. } => Some(source.clone()),
            _ => None,
        })
        .collect();
    let names: BTreeMap<String, String> = sources
        .into_iter()
        .enumerate()
        .map(|(i, source)| (source, format!("MdgoImage{i}")))
        .collect();
    for (index, page) in layout.pages.iter().enumerate() {
        let (page_id, layer_id) = if index == 0 {
            (first_page, first_layer)
        } else {
            doc.add_page(mm(WIDTH), mm(HEIGHT), "Markdown")
        };
        let layer = doc.get_page(page_id).get_layer(layer_id);
        for item in &page.items {
            match item {
                Primitive::Text {
                    x,
                    baseline,
                    text: value,
                    size,
                    style,
                } => {
                    text(
                        &layer,
                        if style.bold { &bold } else { &regular },
                        &fonts,
                        *x,
                        *baseline,
                        value,
                        *size,
                        style,
                    );
                }
                Primitive::Rect {
                    x,
                    y,
                    width,
                    height,
                    fill,
                    stroke,
                } => {
                    layer.save_graphics_state();
                    layer.set_fill_color(rgb(*fill));
                    if let Some((color, width)) = stroke {
                        layer.set_outline_color(rgb(*color));
                        layer.set_outline_thickness(*width);
                    }
                    op(&layer, "re", &[*x, HEIGHT - y - height, *width, *height]);
                    op(&layer, if stroke.is_some() { "B" } else { "f" }, &[]);
                    layer.restore_graphics_state();
                }
                Primitive::Line {
                    x1,
                    y1,
                    x2,
                    y2,
                    color,
                    width,
                } => {
                    layer.save_graphics_state();
                    layer.set_outline_color(rgb(*color));
                    layer.set_outline_thickness(*width);
                    op(&layer, "m", &[*x1, HEIGHT - y1]);
                    op(&layer, "l", &[*x2, HEIGHT - y2]);
                    op(&layer, "S", &[]);
                    layer.restore_graphics_state();
                }
                Primitive::Circle {
                    x,
                    y,
                    radius,
                    color,
                } => {
                    let cy = HEIGHT - y;
                    let k = radius * 0.5522848;
                    layer.set_fill_color(rgb(*color));
                    op(&layer, "m", &[x + radius, cy]);
                    op(
                        &layer,
                        "c",
                        &[x + radius, cy + k, x + k, cy + radius, *x, cy + radius],
                    );
                    op(
                        &layer,
                        "c",
                        &[x - k, cy + radius, x - radius, cy + k, x - radius, cy],
                    );
                    op(
                        &layer,
                        "c",
                        &[x - radius, cy - k, x - k, cy - radius, *x, cy - radius],
                    );
                    op(
                        &layer,
                        "c",
                        &[x + k, cy - radius, x + radius, cy - k, x + radius, cy],
                    );
                    op(&layer, "f", &[]);
                }
                Primitive::Image {
                    source,
                    x,
                    y,
                    width,
                    height,
                    ..
                } => {
                    layer.save_graphics_state();
                    op(
                        &layer,
                        "cm",
                        &[*width, 0.0, 0.0, *height, *x, HEIGHT - y - height],
                    );
                    layer.add_operation(Operation::new(
                        "Do",
                        vec![Object::Name(names[source].as_bytes().to_vec())],
                    ));
                    layer.restore_graphics_state();
                }
            }
        }
    }
    // printpdf's public bookmark API only retains one flat bookmark per page.
    // Post-process its valid document with the shared display-list destinations.
    let bytes = doc
        .save_to_bytes()
        .map_err(|error| format!("PDF 生成失败: {error}"))?;
    let mut pdf =
        lopdf::Document::load_mem(&bytes).map_err(|error| format!("PDF 导航处理失败: {error}"))?;
    drop(bytes);
    let page_ids: Vec<ObjectId> = pdf.get_pages().values().copied().collect();
    preserve_source_unicode(&mut pdf, layout, &page_ids, &fonts)?;
    add_images(&mut pdf, layout, &page_ids, &names)?;
    add_links(&mut pdf, layout, &page_ids, &fonts)?;
    if bookmarks && !layout.headings.is_empty() {
        add_outline(&mut pdf, &layout.headings, &page_ids)?;
    } else {
        let catalog_id = pdf
            .trailer
            .get(b"Root")
            .and_then(Object::as_reference)
            .map_err(|e| e.to_string())?;
        let catalog = pdf
            .get_object_mut(catalog_id)
            .and_then(Object::as_dict_mut)
            .map_err(|e| e.to_string())?;
        catalog.remove(b"Outlines");
        catalog.set("PageMode", Object::Name(b"UseNone".to_vec()));
    }
    if page_numbers {
        add_page_numbers(&mut pdf, &page_ids)?;
    }
    pdf.compress();
    let mut output = Vec::new();
    pdf.save_to(&mut output)
        .map_err(|error| format!("PDF 保存失败: {error}"))?;
    super::enforce_size(output)
}

// Helvetica's standard AFM advances in 1/1000 em: slash 278, digits 556.
// Declare these same widths on the independent ASCII font, then measure every
// label from them (1/10 and 10/10 have different widths).
const PAGE_NUMBER_FONT: &str = "MdgoPageNumber";
const PAGE_NUMBER_SIZE: f32 = 9.0;
const PAGE_NUMBER_WIDTHS: [i64; 11] = [278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556];

fn page_number_width(label: &str) -> f32 {
    label
        .bytes()
        .map(|ch| PAGE_NUMBER_WIDTHS[(ch - b'/') as usize] as f32)
        .sum::<f32>()
        * PAGE_NUMBER_SIZE
        / 1000.0
}

/// Append a separate PDF text stream only after the source CID/ToUnicode
/// mapping is finished. The shared display list and embedded CJK fonts stay
/// untouched; the final document page count also covers an empty document.
fn add_page_numbers(pdf: &mut lopdf::Document, pages: &[ObjectId]) -> Result<(), String> {
    let mut font = Dictionary::new();
    font.set("Type", Object::Name(b"Font".to_vec()));
    font.set("Subtype", Object::Name(b"Type1".to_vec()));
    font.set("BaseFont", Object::Name(b"Helvetica".to_vec()));
    font.set("Encoding", Object::Name(b"WinAnsiEncoding".to_vec()));
    font.set("FirstChar", 47);
    font.set("LastChar", 57);
    font.set(
        "Widths",
        Object::Array(
            PAGE_NUMBER_WIDTHS
                .into_iter()
                .map(Object::Integer)
                .collect(),
        ),
    );
    let font_id = pdf.add_object(font);
    for (index, page_id) in pages.iter().enumerate() {
        let page = pdf.get_dictionary(*page_id).map_err(|e| e.to_string())?;
        let mut resources = dictionary(pdf, page.get(b"Resources").map_err(|e| e.to_string())?)?;
        let mut fonts = match resources.get(b"Font") {
            Ok(value) => dictionary(pdf, value)?,
            Err(_) => Dictionary::new(), // A blank document has no body font.
        };
        if fonts.has(PAGE_NUMBER_FONT.as_bytes()) {
            return Err("PDF 页码字体资源名称冲突".into());
        }
        fonts.set(PAGE_NUMBER_FONT, Object::Reference(font_id));
        resources.set("Font", Object::Dictionary(fonts));
        pdf.get_object_mut(*page_id)
            .and_then(Object::as_dict_mut)
            .map_err(|e| e.to_string())?
            .set("Resources", Object::Dictionary(resources));

        let label = format!("{}/{}", index + 1, pages.len());
        let x = (WIDTH - page_number_width(&label)) / 2.0;
        // Body content stops at MARGIN from the bottom. This 9 pt baseline is
        // halfway through that existing 18 mm margin, without changing layout.
        let y = super::layout::MARGIN / 2.0;
        let content = lopdf::content::Content {
            operations: vec![
                Operation::new("q", vec![]),
                Operation::new("BT", vec![]),
                Operation::new(
                    "Tf",
                    vec![
                        Object::Name(PAGE_NUMBER_FONT.as_bytes().to_vec()),
                        PAGE_NUMBER_SIZE.into(),
                    ],
                ),
                Operation::new("Tc", vec![0.into()]),
                Operation::new("Tw", vec![0.into()]),
                Operation::new("Tz", vec![100.into()]),
                Operation::new("Tr", vec![0.into()]),
                Operation::new("Ts", vec![0.into()]),
                Operation::new("rg", vec![0.38f32.into(), 0.39f32.into(), 0.41f32.into()]),
                Operation::new(
                    "Tm",
                    vec![1.into(), 0.into(), 0.into(), 1.into(), x.into(), y.into()],
                ),
                Operation::new(
                    "Tj",
                    vec![Object::String(label.into_bytes(), StringFormat::Literal)],
                ),
                Operation::new("ET", vec![]),
                Operation::new("Q", vec![]),
            ],
        };
        pdf.add_page_contents(*page_id, content.encode().map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Noto maps some CJK letters and Kangxi radicals to the same outline. A
/// glyph-derived ToUnicode table loses which character the author actually used.
/// Give each (subset glyph, source character) its own CID, retaining both aliases
/// in one document without relying on reader-specific ActualText support.
fn preserve_source_unicode(
    pdf: &mut lopdf::Document,
    layout: &Layout<'_>,
    page_ids: &[ObjectId],
    fonts: &Fonts,
) -> Result<(), String> {
    #[derive(Default)]
    struct Mapping {
        cids: BTreeMap<(u16, char), u16>,
        entries: Vec<(u16, char)>,
    }
    let mut mappings: BTreeMap<Vec<u8>, Mapping> = BTreeMap::new();
    for (page_index, page) in layout.pages.iter().enumerate() {
        let mut expected = Vec::new();
        for primitive in &page.items {
            if let Primitive::Text { text, style, .. } = primitive {
                if style.code {
                    for ch in text.chars() {
                        expected.push((ch.to_string(), style.bold));
                    }
                } else {
                    expected.push((text.clone(), style.bold));
                }
            }
        }
        let mut expected = expected.into_iter();
        let bytes = pdf
            .get_page_content(page_ids[page_index])
            .map_err(|e| e.to_string())?;
        let mut content = lopdf::content::Content::decode(&bytes).map_err(|e| e.to_string())?;
        let mut current = Vec::new();
        for operation in &mut content.operations {
            if operation.operator == "Tf" {
                current = operation.operands[0]
                    .as_name()
                    .map_err(|e| e.to_string())?
                    .to_vec();
            }
            if operation.operator != "Tj" {
                continue;
            }
            let (source, bold) = expected.next().ok_or("PDF 文本操作与源文档不一致")?;
            let face = fonts.face(bold);
            let characters: Vec<char> = source
                .chars()
                .filter(|ch| face.glyph_index(*ch).is_some())
                .collect();
            let bytes = operation.operands[0]
                .as_str_mut()
                .map_err(|e| e.to_string())?;
            if bytes.len() != characters.len() * 2 {
                return Err("PDF 字形数量与源文档不一致".into());
            }
            let mapping = mappings.entry(current.clone()).or_default();
            let mut encoded = Vec::with_capacity(bytes.len());
            for (glyph, ch) in bytes.chunks_exact(2).zip(characters) {
                let gid = u16::from_be_bytes([glyph[0], glyph[1]]);
                let key = (gid, ch);
                let cid = if let Some(cid) = mapping.cids.get(&key) {
                    *cid
                } else {
                    let next = u16::try_from(mapping.entries.len() + 1)
                        .map_err(|_| "PDF 字符种类超过字体容量")?;
                    mapping.cids.insert(key, next);
                    mapping.entries.push(key);
                    next
                };
                encoded.extend_from_slice(&cid.to_be_bytes());
            }
            *bytes = encoded;
        }
        if expected.next().is_some() {
            return Err("PDF 源文档文本未完整写入".into());
        }
        pdf.change_page_content(
            page_ids[page_index],
            content.encode().map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
    }
    if mappings.is_empty() {
        return Ok(()); // An empty PDF page has no source font resources to remap.
    }
    let first_page = pdf
        .get_object(page_ids[0])
        .and_then(Object::as_dict)
        .map_err(|e| e.to_string())?;
    let resources = dictionary(
        pdf,
        first_page.get(b"Resources").map_err(|e| e.to_string())?,
    )?;
    let font_resources = dictionary(pdf, resources.get(b"Font").map_err(|e| e.to_string())?)?;
    for (name, mapping) in mappings {
        let font_id = font_resources
            .get(&name)
            .and_then(Object::as_reference)
            .map_err(|e| e.to_string())?;
        let mut font = pdf
            .get_object(font_id)
            .and_then(Object::as_dict)
            .map_err(|e| e.to_string())?
            .clone();
        let descendants = font
            .get(b"DescendantFonts")
            .and_then(Object::as_array)
            .map_err(|e| e.to_string())?;
        let mut descendant = dictionary(pdf, &descendants[0])?;
        let bold = name == b"F1";
        let mut glyph_map = vec![0u8, 0];
        let widths: Vec<Object> = mapping
            .entries
            .iter()
            .map(|(gid, ch)| {
                glyph_map.extend_from_slice(&gid.to_be_bytes());
                Object::Integer(fonts.natural_advance(*ch, 1000.0, bold).round() as i64)
            })
            .collect();
        let mut glyph_stream = Stream::new(Dictionary::new(), glyph_map);
        let _ = glyph_stream.compress();
        descendant.set(
            "CIDToGIDMap",
            Object::Reference(pdf.add_object(glyph_stream)),
        );
        descendant.set("W", Object::Array(vec![1.into(), Object::Array(widths)]));
        descendant.set("DW", 1000);
        font.set(
            "DescendantFonts",
            Object::Array(vec![Object::Reference(pdf.add_object(descendant))]),
        );
        let mut cmap = String::from(
            "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /MdgoSourceUnicode def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
        );
        for (chunk_index, chunk) in mapping.entries.chunks(100).enumerate() {
            cmap.push_str(&format!("{} beginbfchar\n", chunk.len()));
            for (index, (_, ch)) in chunk.iter().enumerate() {
                let cid = chunk_index * 100 + index + 1;
                let mut units = [0u16; 2];
                let encoded = ch
                    .encode_utf16(&mut units)
                    .iter()
                    .map(|unit| format!("{unit:04X}"))
                    .collect::<String>();
                cmap.push_str(&format!("<{cid:04X}> <{encoded}>\n"));
            }
            cmap.push_str("endbfchar\n");
        }
        cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
        let mut cmap_stream = Stream::new(Dictionary::new(), cmap.into_bytes());
        let _ = cmap_stream.compress();
        font.set("ToUnicode", Object::Reference(pdf.add_object(cmap_stream)));
        pdf.objects.insert(font_id, Object::Dictionary(font));
    }
    Ok(())
}
fn dictionary(pdf: &lopdf::Document, value: &Object) -> Result<Dictionary, String> {
    let object = match value {
        Object::Reference(id) => pdf.get_object(*id).map_err(|e| e.to_string())?,
        other => other,
    };
    object.as_dict().cloned().map_err(|error| error.to_string())
}
fn add_images(
    pdf: &mut lopdf::Document,
    layout: &Layout<'_>,
    page_ids: &[ObjectId],
    names: &BTreeMap<String, String>,
) -> Result<(), String> {
    let mut objects = BTreeMap::new();
    for (source, name) in names {
        let asset = layout
            .images
            .get(source)
            .ok_or_else(|| format!("图片资源丢失: {source}"))?;
        // layout() already validated decoding and substitutes failed images before this point.
        let rgba = crate::images::decode_rgba(asset)
            .map_err(|error| format!("图片解码失败: {source} ({error})"))?;
        let pixels = asset.width as usize * asset.height as usize;
        let mut rgb = Vec::with_capacity(pixels * 3);
        let mut alpha = Vec::with_capacity(pixels);
        let mut transparent = false;
        for pixel in rgba.chunks_exact(4) {
            rgb.extend_from_slice(&pixel[..3]);
            alpha.push(pixel[3]);
            transparent |= pixel[3] != 255;
        }
        drop(rgba);
        let mut image = Dictionary::new();
        image.set("Type", Object::Name(b"XObject".to_vec()));
        image.set("Subtype", Object::Name(b"Image".to_vec()));
        image.set("Width", asset.width as i64);
        image.set("Height", asset.height as i64);
        image.set("ColorSpace", Object::Name(b"DeviceRGB".to_vec()));
        image.set("BitsPerComponent", 8);
        image.set("Interpolate", true);
        if transparent {
            let mut mask = Dictionary::new();
            mask.set("Type", Object::Name(b"XObject".to_vec()));
            mask.set("Subtype", Object::Name(b"Image".to_vec()));
            mask.set("Width", asset.width as i64);
            mask.set("Height", asset.height as i64);
            mask.set("ColorSpace", Object::Name(b"DeviceGray".to_vec()));
            mask.set("BitsPerComponent", 8);
            let mut stream = Stream::new(mask, alpha);
            let _ = stream.compress();
            let id = pdf.add_object(stream);
            image.set("SMask", Object::Reference(id));
        }
        let mut stream = Stream::new(image, rgb);
        let _ = stream.compress();
        objects.insert(name.clone(), pdf.add_object(stream));
    }
    for (page_index, id) in page_ids.iter().enumerate() {
        let page = pdf
            .get_object(*id)
            .and_then(Object::as_dict)
            .map_err(|e| e.to_string())?;
        let mut resources = match page.get(b"Resources") {
            Ok(value) => dictionary(pdf, value)?,
            Err(_) => Dictionary::new(),
        };
        let mut xobjects = match resources.get(b"XObject") {
            Ok(value) => dictionary(pdf, value)?,
            Err(_) => Dictionary::new(),
        };
        for primitive in &layout.pages[page_index].items {
            if let Primitive::Image { source, .. } = primitive {
                let name = &names[source];
                xobjects.set(name.as_str(), Object::Reference(objects[name]));
            }
        }
        resources.set("XObject", Object::Dictionary(xobjects));
        pdf.get_object_mut(*id)
            .and_then(Object::as_dict_mut)
            .map_err(|e| e.to_string())?
            .set("Resources", Object::Dictionary(resources));
    }
    Ok(())
}
fn destination(heading: &Heading, page_ids: &[ObjectId]) -> Object {
    Object::Array(vec![
        Object::Reference(page_ids[heading.page]),
        Object::Name(b"XYZ".to_vec()),
        Object::Real(heading.x),
        Object::Real(HEIGHT - heading.y),
        Object::Null,
    ])
}
fn add_links(
    pdf: &mut lopdf::Document,
    layout: &Layout<'_>,
    page_ids: &[ObjectId],
    fonts: &Fonts,
) -> Result<(), String> {
    for (index, page) in layout.pages.iter().enumerate() {
        let mut links = Vec::new();
        for item in &page.items {
            if let Primitive::Text {
                x,
                baseline,
                text,
                size,
                style,
            } = item
            {
                let Some(target) = style.link.as_deref() else {
                    continue;
                };
                let mut annot = Dictionary::new();
                if let Some(anchor) = target.strip_prefix('#') {
                    let Some(heading) = layout.headings.iter().find(|h| h.id == anchor) else {
                        continue;
                    };
                    annot.set("Dest", destination(heading, page_ids));
                } else {
                    let lower = target.to_ascii_lowercase();
                    if !(lower.starts_with("https://")
                        || lower.starts_with("http://")
                        || lower.starts_with("mailto:")
                        || (!target.contains(':') && !target.starts_with("//")))
                    {
                        continue;
                    }
                    let mut action = Dictionary::new();
                    action.set("S", Object::Name(b"URI".to_vec()));
                    action.set(
                        "URI",
                        Object::String(target.as_bytes().to_vec(), StringFormat::Literal),
                    );
                    annot.set("A", Object::Dictionary(action));
                }
                annot.set("Type", Object::Name(b"Annot".to_vec()));
                annot.set("Subtype", Object::Name(b"Link".to_vec()));
                annot.set(
                    "Rect",
                    Object::Array(vec![
                        Object::Real(*x),
                        Object::Real(HEIGHT - baseline - size * 0.2),
                        Object::Real(x + fonts.width(text, *size, style)),
                        Object::Real(HEIGHT - baseline + size),
                    ]),
                );
                annot.set("Border", Object::Array(vec![0.into(), 0.into(), 0.into()]));
                links.push(Object::Reference(pdf.add_object(annot)));
            }
        }
        if !links.is_empty() {
            pdf.get_object_mut(page_ids[index])
                .and_then(Object::as_dict_mut)
                .map_err(|e| e.to_string())?
                .set("Annots", Object::Array(links));
        }
    }
    Ok(())
}
fn unicode(value: &str) -> Object {
    let mut bytes = vec![0xfe, 0xff];
    for unit in value.encode_utf16() {
        bytes.extend_from_slice(&unit.to_be_bytes());
    }
    Object::String(bytes, StringFormat::Hexadecimal)
}
fn add_outline(
    pdf: &mut lopdf::Document,
    headings: &[Heading],
    pages: &[ObjectId],
) -> Result<(), String> {
    let root = pdf.new_object_id();
    let ids: Vec<ObjectId> = headings.iter().map(|_| pdf.new_object_id()).collect();
    let mut parents = vec![None; headings.len()];
    let mut children = vec![Vec::new(); headings.len()];
    let mut roots = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for (index, heading) in headings.iter().enumerate() {
        while stack
            .last()
            .is_some_and(|previous| headings[*previous].level >= heading.level)
        {
            stack.pop();
        }
        if let Some(parent) = stack.last().copied() {
            parents[index] = Some(parent);
            children[parent].push(index);
        } else {
            roots.push(index);
        }
        stack.push(index);
    }
    fn descendants(index: usize, children: &[Vec<usize>]) -> usize {
        children[index]
            .iter()
            .map(|child| 1 + descendants(*child, children))
            .sum()
    }
    for (index, heading) in headings.iter().enumerate() {
        let mut item = Dictionary::new();
        item.set("Title", unicode(&heading.title));
        item.set(
            "Parent",
            Object::Reference(parents[index].map(|parent| ids[parent]).unwrap_or(root)),
        );
        item.set("Dest", destination(heading, pages));
        let siblings = parents[index]
            .map(|parent| &children[parent])
            .unwrap_or(&roots);
        let position = siblings.iter().position(|value| *value == index).unwrap();
        if position > 0 {
            item.set("Prev", Object::Reference(ids[siblings[position - 1]]));
        }
        if position + 1 < siblings.len() {
            item.set("Next", Object::Reference(ids[siblings[position + 1]]));
        }
        if let (Some(first), Some(last)) = (children[index].first(), children[index].last()) {
            item.set("First", Object::Reference(ids[*first]));
            item.set("Last", Object::Reference(ids[*last]));
            item.set("Count", descendants(index, &children) as i64);
        }
        pdf.objects.insert(ids[index], Object::Dictionary(item));
    }
    let mut outline = Dictionary::new();
    outline.set("Type", Object::Name(b"Outlines".to_vec()));
    outline.set("First", Object::Reference(ids[roots[0]]));
    outline.set("Last", Object::Reference(ids[*roots.last().unwrap()]));
    outline.set("Count", headings.len() as i64);
    pdf.objects.insert(root, Object::Dictionary(outline));
    let catalog = pdf
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .map_err(|e| e.to_string())?;
    let catalog = pdf
        .get_object_mut(catalog)
        .and_then(Object::as_dict_mut)
        .map_err(|e| e.to_string())?;
    catalog.set("Outlines", Object::Reference(root));
    catalog.set("PageMode", Object::Name(b"UseOutlines".to_vec()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn extract_cmap_text(pdf: &lopdf::Document) -> String {
        let first = *pdf.get_pages().values().next().unwrap();
        let page = pdf.get_object(first).unwrap().as_dict().unwrap();
        let resources = dictionary(pdf, page.get(b"Resources").unwrap()).unwrap();
        let fonts = dictionary(pdf, resources.get(b"Font").unwrap()).unwrap();
        let mut mappings = BTreeMap::new();
        for (name, value) in fonts.iter() {
            let font = dictionary(pdf, value).unwrap();
            if name.as_slice() == PAGE_NUMBER_FONT.as_bytes() {
                continue; // Only the independent ASCII footer has no source CMap.
            }
            let cmap = font
                .get(b"ToUnicode")
                .expect("every source font must retain its Unicode mapping")
                .as_reference()
                .unwrap();
            let stream = pdf.get_object(cmap).unwrap().as_stream().unwrap();
            let bytes = stream
                .decompressed_content()
                .unwrap_or_else(|_| stream.content.clone());
            let source = String::from_utf8(bytes).unwrap();
            let mut active = false;
            let mut mapping = BTreeMap::new();
            for line in source.lines() {
                if line.contains("beginbfchar") {
                    active = true;
                    continue;
                }
                if line.contains("endbfchar") {
                    active = false;
                    continue;
                }
                if !active {
                    continue;
                }
                let tokens: Vec<_> = line.split_whitespace().collect();
                if tokens.len() != 2 {
                    continue;
                }
                let from = u16::from_str_radix(tokens[0].trim_matches(['<', '>']), 16).unwrap();
                let to = tokens[1].trim_matches(['<', '>']);
                let units: Vec<u16> = to
                    .as_bytes()
                    .chunks_exact(4)
                    .map(|hex| u16::from_str_radix(std::str::from_utf8(hex).unwrap(), 16).unwrap())
                    .collect();
                mapping.insert(from, String::from_utf16(&units).unwrap());
            }
            mappings.insert(name.clone(), mapping);
        }
        let operations =
            lopdf::content::Content::decode(&pdf.get_page_content(first).unwrap()).unwrap();
        let mut current: Option<Vec<u8>> = None;
        let mut output = String::new();
        for operation in operations.operations {
            if operation.operator == "Tf" {
                current = Some(operation.operands[0].as_name().unwrap().to_vec());
            }
            if operation.operator == "Tj" {
                let name = current.as_ref().unwrap();
                if name.as_slice() == PAGE_NUMBER_FONT.as_bytes() {
                    continue;
                }
                let mapping = mappings
                    .get(name)
                    .expect("every source text operation must use a mapped font");
                for glyph in operation.operands[0].as_str().unwrap().chunks_exact(2) {
                    let id = u16::from_be_bytes([glyph[0], glyph[1]]);
                    output.push_str(
                        mapping
                            .get(&id)
                            .expect("every emitted glyph must have a Unicode mapping"),
                    );
                }
            }
        }
        output
    }

    fn page_number(pdf: &lopdf::Document, page: ObjectId) -> Option<(String, f32, f32)> {
        let content =
            lopdf::content::Content::decode(&pdf.get_page_content(page).unwrap()).unwrap();
        let mut footer = false;
        let mut position = (0.0, 0.0);
        for operation in content.operations {
            match operation.operator.as_str() {
                "Tf" => {
                    footer =
                        operation.operands[0].as_name().unwrap() == PAGE_NUMBER_FONT.as_bytes();
                    if footer {
                        assert_eq!(operation.operands[1].as_float().unwrap(), PAGE_NUMBER_SIZE);
                    }
                }
                "Tm" if footer => {
                    position = (
                        operation.operands[4].as_float().unwrap(),
                        operation.operands[5].as_float().unwrap(),
                    );
                }
                "Tj" if footer => {
                    return Some((
                        String::from_utf8(operation.operands[0].as_str().unwrap().to_vec())
                            .unwrap(),
                        position.0,
                        position.1,
                    ));
                }
                _ => {}
            }
        }
        None
    }

    #[test]
    fn pdf_page_numbers_cover_ten_actual_pages_and_keep_body_unchanged() {
        let images = crate::images::ImageMap::new();
        let mut markdown = "# 十页页码验收\n\n".to_owned();
        for index in 0..300 {
            markdown.push_str(&format!(
                "第 {index:03} 段：中文内容 一文网 ⼀⽂⽹ TOKEN-{index:03}\n\n"
            ));
        }
        let scene =
            super::super::layout::layout(&crate::document::parse(&markdown), &images, false)
                .unwrap();
        assert_eq!(scene.pages.len(), 10);
        let enabled =
            lopdf::Document::load_mem(&render_pdf(&scene, "页码", true, true).unwrap()).unwrap();
        let disabled =
            lopdf::Document::load_mem(&render_pdf(&scene, "页码", true, false).unwrap()).unwrap();
        let on_pages: Vec<_> = enabled.get_pages().into_values().collect();
        let off_pages: Vec<_> = disabled.get_pages().into_values().collect();
        assert_eq!(on_pages.len(), 10);
        assert_eq!(on_pages.len(), off_pages.len());
        for (index, (on, off)) in on_pages.iter().zip(&off_pages).enumerate() {
            let (label, x, y) = page_number(&enabled, *on).expect("one footer on every page");
            assert_eq!(label, format!("{}/10", index + 1));
            assert!((x + page_number_width(&label) / 2.0 - WIDTH / 2.0).abs() < 0.001);
            assert!((y - super::super::layout::MARGIN / 2.0).abs() < 0.001);
            assert!(y - PAGE_NUMBER_SIZE * 0.25 > 0.0);
            assert!(y + PAGE_NUMBER_SIZE < super::super::layout::MARGIN);
            assert!(page_number(&disabled, *off).is_none());

            // The additional page stream is the only content difference.
            let on_streams = enabled.get_page_contents(*on);
            let off_streams = disabled.get_page_contents(*off);
            assert_eq!(on_streams.len(), off_streams.len() + 1);
            let body = enabled
                .get_object(on_streams[0])
                .unwrap()
                .as_stream()
                .unwrap();
            let bytes = body
                .decompressed_content()
                .unwrap_or_else(|_| body.content.clone());
            assert_eq!(bytes, disabled.get_page_content(*off).unwrap());
        }
        assert_eq!(extract_cmap_text(&enabled), extract_cmap_text(&disabled));
        assert!(extract_cmap_text(&enabled).contains("一文网 ⼀⽂⽹"));
    }

    #[test]
    fn pdf_page_numbers_single_and_empty_documents_use_one_of_one() {
        let images = crate::images::ImageMap::new();
        for markdown in ["", "单页中文内容。"] {
            let scene =
                super::super::layout::layout(&crate::document::parse(markdown), &images, false)
                    .unwrap();
            for enabled in [true, false] {
                let pdf =
                    lopdf::Document::load_mem(&render_pdf(&scene, "单页", false, enabled).unwrap())
                        .unwrap();
                let pages = pdf.get_pages();
                assert_eq!(pages.len(), 1);
                let page = *pages.values().next().unwrap();
                assert_eq!(
                    page_number(&pdf, page).map(|v| v.0),
                    enabled.then(|| "1/1".to_owned())
                );
                let resources = dictionary(
                    &pdf,
                    pdf.get_dictionary(page).unwrap().get(b"Resources").unwrap(),
                )
                .unwrap();
                let has_footer = resources
                    .get(b"Font")
                    .map(|value| {
                        dictionary(&pdf, value)
                            .unwrap()
                            .has(PAGE_NUMBER_FONT.as_bytes())
                    })
                    .unwrap_or(false);
                assert_eq!(has_footer, enabled);
                assert!(!pdf.catalog().unwrap().has(b"Outlines"));
            }
        }
    }

    #[test]
    fn pdf_has_nested_destinations_links_and_embedded_fonts() {
        let images = crate::images::ImageMap::new();
        let mut md = "# 一级\n\n[官网](https://treedeep.cn)\n\n一文网 ⼀⽂⽹\n\n".to_string();
        md.push_str(&"正文段落。\n\n".repeat(80));
        md.push_str("## 二级\n\n### 三级");
        let scene =
            super::super::layout::layout(&crate::document::parse(&md), &images, false).unwrap();
        let bytes = render_pdf(&scene, "验证", true, true).unwrap();
        let pdf = lopdf::Document::load_mem(&bytes).unwrap();
        // lopdf 0.31 explicitly does not implement Identity-H extraction; inspect
        // the embedded ToUnicode CMaps and actual page text operators instead.
        let text = extract_cmap_text(&pdf);
        assert!(text.contains("一级"), "extracted PDF text: {text:?}");
        assert!(text.contains("官网"));
        assert!(text.contains("一文网 ⼀⽂⽹"));
        let catalog = pdf.catalog().unwrap();
        let outline = pdf
            .get_object(catalog.get(b"Outlines").unwrap().as_reference().unwrap())
            .unwrap()
            .as_dict()
            .unwrap();
        let first = pdf
            .get_object(outline.get(b"First").unwrap().as_reference().unwrap())
            .unwrap()
            .as_dict()
            .unwrap();
        let child = pdf
            .get_object(first.get(b"First").unwrap().as_reference().unwrap())
            .unwrap()
            .as_dict()
            .unwrap();
        assert!(child.get(b"First").is_ok());
        assert_ne!(
            first.get(b"Dest").unwrap().as_array().unwrap()[0]
                .as_reference()
                .unwrap(),
            child.get(b"Dest").unwrap().as_array().unwrap()[0]
                .as_reference()
                .unwrap()
        );
        let first_page = *pdf.get_pages().values().next().unwrap();
        assert!(
            !pdf.get_object(first_page)
                .unwrap()
                .as_dict()
                .unwrap()
                .get(b"Annots")
                .unwrap()
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert!(
            bytes.len() < 2_000_000,
            "font subsets should keep a small sample compact"
        );
    }
}
