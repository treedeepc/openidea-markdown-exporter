//! Editable Word export with the same document structures as md2other.
//!
//! This small OOXML writer keeps vector image types and repeated table headers
//! explicit. The ZIP contains only standard document parts; Markdown is never
//! interpreted as XML, and images are embedded rather than externally linked.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Write};

use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::document::{Alignment, Block, Inline, ListItem, TableMeta, TextStyle, plain_text};
use crate::highlight;
use crate::images::{ImageAsset, ImageMap, as_png, decode_rgba};

const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const OFFICE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PAGE_WIDTH: u32 = 11_906;
const PAGE_HEIGHT: u32 = 16_838;
const PAGE_MARGIN: u32 = 1_020;
const CONTENT_WIDTH: u32 = PAGE_WIDTH - 2 * PAGE_MARGIN;
const MAX_OUTPUT: usize = 32 * 1024 * 1024;
const MAX_XML: usize = 32 * 1024 * 1024;

#[cfg(target_os = "macos")]
const BODY_FONT: &str = "PingFang SC";
#[cfg(target_os = "windows")]
const BODY_FONT: &str = "Microsoft YaHei";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const BODY_FONT: &str = "Noto Sans CJK SC";
#[cfg(target_os = "macos")]
const CODE_FONT: &str = "Menlo";
#[cfg(target_os = "windows")]
const CODE_FONT: &str = "Consolas";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const CODE_FONT: &str = "DejaVu Sans Mono";

#[derive(Clone, Copy, Default)]
struct Context {
    quote: u16,
    list: u16,
}

impl Context {
    fn indent(self) -> u32 {
        if self.list > 0 {
            280 * u32::from(self.list + self.quote)
        } else {
            320 * u32::from(self.quote)
        }
    }

    fn available_points(self) -> f64 {
        f64::from(CONTENT_WIDTH.saturating_sub(self.indent()).max(400)) / 20.0
    }
}

#[derive(Clone, Copy)]
enum ParagraphKind {
    Body,
    Heading(u8),
    Code,
    Rule,
}

#[derive(Clone, Copy)]
struct RunBase {
    size: f64,
    bold: bool,
    color: &'static str,
    block_code: bool,
}

impl Default for RunBase {
    fn default() -> Self {
        Self {
            size: 10.5,
            bold: false,
            color: "202124",
            block_code: false,
        }
    }
}

#[derive(Clone)]
enum Marker {
    Text(String),
    Task(bool),
}

struct Relationship {
    id: String,
    kind: &'static str,
    target: String,
    external: bool,
}

struct Media {
    name: String,
    mime: &'static str,
    bytes: Vec<u8>,
}

#[derive(Clone)]
struct ImageRef {
    id: String,
    width: u32,
    height: u32,
}

struct Writer<'a> {
    images: &'a ImageMap,
    body: String,
    relationships: Vec<Relationship>,
    hyperlinks: BTreeMap<String, String>,
    media: Vec<Media>,
    image_refs: BTreeMap<String, ImageRef>,
    bookmarks: BTreeMap<String, String>,
    bookmark_serial: usize,
    drawing_serial: usize,
    page_break_pending: bool,
}

/// Produces a normal, editable Office Open XML document. All resource access
/// has already happened through the plugin's declared capabilities.
pub fn render(blocks: &[Block], images: &ImageMap, include_toc: bool) -> Result<Vec<u8>, String> {
    render_marked(blocks, images, include_toc, None)
}
pub(crate) fn render_marked(
    blocks: &[Block],
    images: &ImageMap,
    include_toc: bool,
    mark: Option<&crate::renderers::watermark::Mark>,
) -> Result<Vec<u8>, String> {
    let mut writer = Writer {
        images,
        body: String::new(),
        relationships: Vec::new(),
        hyperlinks: BTreeMap::new(),
        media: Vec::new(),
        image_refs: BTreeMap::new(),
        bookmarks: BTreeMap::new(),
        bookmark_serial: 0,
        drawing_serial: 0,
        page_break_pending: false,
    };
    writer.collect_bookmarks(blocks);
    if include_toc {
        writer.contents();
    }
    for block in blocks {
        writer.block(block, Context::default(), None, 0)?;
    }
    if blocks.is_empty() {
        writer.paragraph(&[], Context::default(), ParagraphKind::Body, None, None);
    }

    let title = first_heading(blocks).unwrap_or_else(|| "Markdown".to_string());
    let header = if mark.is_some() {
        r#"<w:headerReference w:type="default" r:id="rIdWatermark"/>"#
    } else {
        ""
    };
    let document = format!(
        "{XML}<w:document xmlns:w=\"{W_NS}\" xmlns:r=\"{OFFICE_REL}\" \
         xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
         xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
         <w:body>{}<w:sectPr>{header}<w:pgSz w:w=\"{PAGE_WIDTH}\" w:h=\"{PAGE_HEIGHT}\"/>\
         <w:pgMar w:top=\"{PAGE_MARGIN}\" w:right=\"{PAGE_MARGIN}\" \
         w:bottom=\"{PAGE_MARGIN}\" w:left=\"{PAGE_MARGIN}\" \
         w:header=\"360\" w:footer=\"360\" w:gutter=\"0\"/>\
         </w:sectPr></w:body></w:document>",
        writer.body,
    );

    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let parts = [
        ("[Content_Types].xml", writer.content_types(mark.is_some())),
        ("_rels/.rels", root_relationships()),
        ("word/document.xml", document),
        (
            "word/_rels/document.xml.rels",
            writer.document_relationships(mark.is_some()),
        ),
        ("word/styles.xml", styles()),
        ("word/settings.xml", settings(include_toc)),
        ("word/fontTable.xml", font_table()),
        ("docProps/core.xml", core_properties(&title)),
        ("docProps/app.xml", app_properties()),
    ];
    for (name, data) in parts {
        archive.start_file(name, options).map_err(zip_error)?;
        archive.write_all(data.as_bytes()).map_err(zip_error)?;
    }
    if let Some(mark) = mark {
        let header = watermark_header(mark);
        let rels = format!(
            r#"{XML}<Relationships xmlns="{REL_NS}"><Relationship Id="rIdMark" Type="{OFFICE_REL}/image" Target="media/watermark.png"/></Relationships>"#
        );
        for (name, bytes) in [
            ("word/header1.xml", header.as_bytes()),
            ("word/_rels/header1.xml.rels", rels.as_bytes()),
            ("word/media/watermark.png", &mark.asset.bytes),
        ] {
            archive.start_file(name, options).map_err(zip_error)?;
            archive.write_all(bytes).map_err(zip_error)?;
        }
    }
    for item in writer.media {
        archive
            .start_file(format!("word/media/{}", item.name), options)
            .map_err(zip_error)?;
        archive.write_all(&item.bytes).map_err(zip_error)?;
    }
    let result = archive.finish().map_err(zip_error)?.into_inner();
    if result.len() > MAX_OUTPUT {
        return Err("Word 文件超过插件的单文件 32 MiB 内存保护上限".into());
    }
    Ok(result)
}

// Page-relative header drawings repeat without shifting the editable body.
fn watermark_header(mark: &crate::renderers::watermark::Mark) -> String {
    let mut xml = format!(
        r#"{XML}<w:hdr xmlns:w="{W_NS}" xmlns:r="{OFFICE_REL}" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><w:p>"#
    );
    for (i, rect) in mark
        .positions(PAGE_HEIGHT as f32 / 20.)
        .into_iter()
        .enumerate()
    {
        // DrawingML crops the original asset in thousandths of a percent.
        let [left, top, w, h] = rect;
        let right = left + w - PAGE_WIDTH as f32 / 20.;
        let bottom = top + h - PAGE_HEIGHT as f32 / 20.;
        let [l, t, r, b] = [-left / w, -top / h, right / w, bottom / h]
            .map(|f| (f.clamp(0., 1.) * 100000.).round() as u32);
        let [x, y, cx, cy] = [
            left.max(0.),
            top.max(0.),
            w + left.min(0.) - right.max(0.),
            h + top.min(0.) - bottom.max(0.),
        ]
        .map(|v| (v * 12700.).round() as u32);
        if cx == 0 || cy == 0 {
            continue;
        }
        let serial = 1000000 + i;
        xml.push_str(&format!(r#"<w:r><w:drawing>
<wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="0" behindDoc="1" locked="0" layoutInCell="1" allowOverlap="1">
<wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>{x}</wp:posOffset></wp:positionH>
<wp:positionV relativeFrom="page"><wp:posOffset>{y}</wp:posOffset></wp:positionV>
<wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/>
             <wp:wrapNone/><wp:docPr id="{serial}" name="Image {serial}" />
             <wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect="1"/></wp:cNvGraphicFramePr>
             <a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">
             <pic:pic><pic:nvPicPr><pic:cNvPr id="{serial}" name="Image {serial}"/>
             <pic:cNvPicPr><a:picLocks noChangeAspect="1"/></pic:cNvPicPr></pic:nvPicPr>
             <pic:blipFill><a:blip r:embed="rIdMark"/><a:srcRect l="{l}" t="{t}" r="{r}" b="{b}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>
             <pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>
             <a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>
             </a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#));
    }
    xml.push_str("</w:p></w:hdr>");
    xml
}

fn zip_error(error: impl std::fmt::Display) -> String {
    format!("Word 文档生成失败: {error}")
}

fn first_heading(blocks: &[Block]) -> Option<String> {
    for block in blocks {
        match block {
            Block::Heading { content, .. } => return Some(plain_text(content)),
            Block::Quote(children) => {
                if let Some(title) = first_heading(children) {
                    return Some(title);
                }
            }
            Block::List { items, .. } => {
                for item in items {
                    if let Some(title) = first_heading(&item.blocks) {
                        return Some(title);
                    }
                }
            }
            _ => {}
        }
    }
    None
}

impl Writer<'_> {
    fn collect_bookmarks(&mut self, blocks: &[Block]) {
        // Index before rendering without recursing ahead of block's depth guard.
        let mut pending: Vec<&Block> = blocks.iter().rev().collect();
        while let Some(block) = pending.pop() {
            match block {
                Block::Heading { id, .. } => {
                    let next = self.bookmarks.len() + 1;
                    self.bookmarks
                        .entry(id.clone())
                        .or_insert_with(|| format!("mdgoHeading{next}"));
                }
                Block::Quote(children) => pending.extend(children.iter().rev()),
                Block::List { items, .. } => {
                    for item in items.iter().rev() {
                        pending.extend(item.blocks.iter().rev());
                    }
                }
                _ => {}
            }
        }
    }

    fn contents(&mut self) {
        let title = text_inline(
            "目录",
            TextStyle {
                bold: true,
                ..TextStyle::default()
            },
        );
        self.body.push_str(
            "<w:p><w:pPr><w:spacing w:after=\"120\" w:line=\"276\" w:lineRule=\"auto\"/></w:pPr>",
        );
        self.inline(
            &title,
            RunBase {
                size: 16.0,
                bold: true,
                color: "1F2328",
                block_code: false,
            },
            430.0,
        );
        self.body.push_str("</w:p><w:p><w:fldSimple w:instr=\"TOC \\o &quot;1-3&quot; \\h \\z \\u\" w:dirty=\"true\"><w:r><w:t>打开 Word 后自动更新目录</w:t></w:r></w:fldSimple></w:p>");
        self.page_break_pending = true;
    }

    fn block(
        &mut self,
        block: &Block,
        context: Context,
        marker: Option<&Marker>,
        depth: usize,
    ) -> Result<(), String> {
        if depth > 128 {
            return Err("Word 文档嵌套层级超过 128 层".into());
        }
        match block {
            Block::Paragraph(content) => {
                self.paragraph(content, context, ParagraphKind::Body, marker, None);
            }
            Block::Heading { level, id, content } => {
                self.paragraph(
                    content,
                    context,
                    ParagraphKind::Heading(*level),
                    marker,
                    Some(id),
                );
            }
            Block::Code { language, text } => {
                if marker.is_some() {
                    self.paragraph(&[], context, ParagraphKind::Body, marker, None);
                }
                let highlighted = highlight::highlight(text, language);
                self.paragraph(&highlighted, context, ParagraphKind::Code, None, None);
            }
            Block::Quote(children) => {
                if marker.is_some() {
                    self.paragraph(&[], context, ParagraphKind::Body, marker, None);
                }
                let nested = Context {
                    quote: context.quote + 1,
                    ..context
                };
                for child in children {
                    self.block(child, nested, None, depth + 1)?;
                }
            }
            Block::List { start, items } => {
                if marker.is_some() {
                    self.paragraph(&[], context, ParagraphKind::Body, marker, None);
                }
                self.list(*start, items, context, depth + 1)?;
            }
            Block::Table {
                alignments,
                header,
                rows,
                meta,
            } => {
                if marker.is_some() {
                    self.paragraph(&[], context, ParagraphKind::Body, marker, None);
                }
                self.table(alignments, header, rows, meta, context);
            }
            Block::Rule { .. } => {
                if marker.is_some() {
                    self.paragraph(&[], context, ParagraphKind::Body, marker, None);
                }
                self.paragraph(&[], context, ParagraphKind::Rule, None, None);
            }
        }
        if self.body.len() > MAX_XML {
            return Err("Word 正文结构过大，请拆分文档后导出".into());
        }
        Ok(())
    }

    fn list(
        &mut self,
        start: Option<u64>,
        items: &[ListItem],
        context: Context,
        depth: usize,
    ) -> Result<(), String> {
        let nested = Context {
            list: context.list + 1,
            ..context
        };
        for (index, item) in items.iter().enumerate() {
            let marker = match item.checked {
                Some(checked) => Marker::Task(checked),
                None => Marker::Text(match start {
                    Some(number) => format!("{}. ", number.saturating_add(index as u64)),
                    None => "• ".to_string(),
                }),
            };
            if item.blocks.is_empty() {
                self.paragraph(&[], nested, ParagraphKind::Body, Some(&marker), None);
            }
            for (index, block) in item.blocks.iter().enumerate() {
                self.block(block, nested, (index == 0).then_some(&marker), depth)?;
            }
        }
        Ok(())
    }

    fn paragraph(
        &mut self,
        content: &[Inline],
        context: Context,
        kind: ParagraphKind,
        marker: Option<&Marker>,
        heading_id: Option<&str>,
    ) {
        let (before, mut after, line, base) = match kind {
            ParagraphKind::Heading(level) => (
                match level {
                    1 => 0,
                    2 => 240,
                    3 => 180,
                    _ => 120,
                },
                if level == 1 { 200 } else { 60 },
                276,
                RunBase {
                    size: heading_size(level),
                    bold: true,
                    color: "1F2328",
                    block_code: false,
                },
            ),
            ParagraphKind::Code => (
                100,
                160,
                300,
                RunBase {
                    size: 8.8,
                    color: "24292F",
                    block_code: true,
                    ..RunBase::default()
                },
            ),
            ParagraphKind::Rule => (120, 200, 336, RunBase::default()),
            ParagraphKind::Body => (0, 160, 336, RunBase::default()),
        };
        if matches!(kind, ParagraphKind::Body) {
            if context.list > 0 {
                after = if context.quote > 0 { 40 } else { 60 };
            } else if context.quote > 0 {
                after = 40;
            }
        }
        self.body.push_str("<w:p><w:pPr>");
        if let ParagraphKind::Heading(level) = kind {
            let level = level.clamp(1, 6);
            self.body.push_str(&format!(
                "<w:pStyle w:val=\"Heading{level}\"/><w:keepNext/><w:keepLines/>"
            ));
        }
        if self.page_break_pending {
            self.body.push_str("<w:pageBreakBefore/>");
            self.page_break_pending = false;
        }
        let bottom = match kind {
            ParagraphKind::Heading(1) => Some("D8DEE4"),
            ParagraphKind::Rule => Some("E5E7EB"),
            _ => None,
        };
        if bottom.is_some() || context.quote > 0 {
            self.body.push_str("<w:pBdr>");
            if context.quote > 0 {
                self.body.push_str(
                    "<w:left w:val=\"single\" w:sz=\"8\" w:space=\"6\" w:color=\"D0D7DE\"/>",
                );
            }
            if let Some(color) = bottom {
                self.body.push_str(&format!(
                    "<w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"4\" w:color=\"{color}\"/>"
                ));
            }
            self.body.push_str("</w:pBdr>");
        }
        if context.quote > 0 || matches!(kind, ParagraphKind::Code) {
            self.body
                .push_str("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F6F8FA\"/>");
        }
        self.body.push_str(&format!("<w:spacing w:before=\"{before}\" w:after=\"{after}\" w:line=\"{line}\" w:lineRule=\"auto\"/>"));
        let indent = context.indent();
        if indent > 0 {
            self.body.push_str(&format!("<w:ind w:left=\"{indent}\""));
            if marker.is_some() {
                self.body.push_str(" w:hanging=\"220\"");
            }
            self.body.push_str("/>");
        }
        let images_only = content.iter().any(|v| matches!(v, Inline::Image { .. }))
            && content.iter().all(|v| match v {
                Inline::Image { .. } | Inline::Break => true,
                Inline::Text { text, .. } => text.trim().is_empty(),
            });
        self.body.push_str(if images_only {
            "<w:jc w:val=\"center\"/>"
        } else {
            "<w:jc w:val=\"left\"/>"
        });
        if let ParagraphKind::Heading(level) = kind {
            self.body.push_str(&format!(
                "<w:outlineLvl w:val=\"{}\"/>",
                level.clamp(1, 6) - 1
            ));
        }
        self.body.push_str("</w:pPr>");
        let bookmark = heading_id.and_then(|id| self.bookmarks.get(id)).cloned();
        let bookmark_serial = self.bookmark_serial;
        if let Some(name) = &bookmark {
            self.bookmark_serial += 1;
            self.body.push_str(&format!(
                "<w:bookmarkStart w:id=\"{bookmark_serial}\" w:name=\"{}\"/>",
                xml(name)
            ));
        }
        if let Some(marker) = marker {
            self.marker(marker);
        }
        for inline in content {
            self.inline(inline, base, context.available_points());
        }
        if bookmark.is_some() {
            self.body
                .push_str(&format!("<w:bookmarkEnd w:id=\"{bookmark_serial}\"/>"));
        }
        self.body.push_str("</w:p>");
    }

    fn marker(&mut self, marker: &Marker) {
        match marker {
            Marker::Text(value) => {
                self.text(value, &TextStyle::default(), RunBase::default(), None)
            }
            Marker::Task(checked) => {
                let style = TextStyle {
                    bold: *checked,
                    color: Some(if *checked {
                        [9, 105, 218]
                    } else {
                        [87, 96, 106]
                    }),
                    ..TextStyle::default()
                };
                self.text(
                    if *checked { "☑ " } else { "☐ " },
                    &style,
                    RunBase::default(),
                    Some("Segoe UI Symbol"),
                );
            }
        }
    }

    fn inline(&mut self, inline: &Inline, base: RunBase, available_points: f64) {
        match inline {
            Inline::Text { text, style } => self.text(text, style, base, None),
            Inline::Break => self.body.push_str("<w:r><w:br/></w:r>"),
            Inline::Image { source, alt, title } => {
                let images = self.images;
                let registered = images
                    .get(source)
                    .and_then(|asset| self.register_image(source, asset).ok());
                if let Some(image) = registered {
                    self.drawing(&image, alt, title, available_points);
                } else {
                    let placeholder = format!(
                        "[Image: {} — {}]",
                        if alt.is_empty() { "Image" } else { alt },
                        image_label(source)
                    );
                    self.text(
                        &placeholder,
                        &TextStyle {
                            italic: true,
                            color: Some([87, 96, 106]),
                            ..TextStyle::default()
                        },
                        base,
                        None,
                    );
                }
            }
        }
    }

    fn text(&mut self, value: &str, style: &TextStyle, base: RunBase, font_override: Option<&str>) {
        if value.is_empty() {
            return;
        }
        let link = style
            .link
            .as_deref()
            .filter(|value| !value.trim().is_empty());
        let mut has_link = false;
        if let Some(link) = link.filter(|v| safe_link(v)) {
            if let Some(anchor) = link.strip_prefix('#').and_then(|id| self.bookmarks.get(id)) {
                self.body.push_str(&format!(
                    "<w:hyperlink w:anchor=\"{}\" w:history=\"1\">",
                    xml(anchor)
                ));
            } else {
                let id = self.hyperlink(link);
                self.body
                    .push_str(&format!("<w:hyperlink r:id=\"{id}\" w:history=\"1\">"));
            }
            has_link = true;
        }
        let code = base.block_code || style.code;
        let font = font_override.unwrap_or(if code { CODE_FONT } else { BODY_FONT });
        let size = if style.code && !base.block_code {
            8.6
        } else {
            base.size
        };
        let size_half_points = (size * 2.0).round() as u32;
        let color = if has_link {
            "0969DA".to_string()
        } else {
            style
                .color
                .map(|[r, g, b]| format!("{r:02X}{g:02X}{b:02X}"))
                .unwrap_or_else(|| base.color.to_string())
        };
        self.body.push_str("<w:r><w:rPr>");
        self.body.push_str(&format!(
            "<w:rFonts w:ascii=\"{}\" w:hAnsi=\"{}\" w:eastAsia=\"{}\" w:cs=\"{}\"/>",
            xml(font),
            xml(font),
            xml(font),
            xml(font)
        ));
        if style.bold || base.bold {
            self.body.push_str("<w:b/><w:bCs/>");
        }
        if style.italic {
            self.body.push_str("<w:i/><w:iCs/>");
        }
        if style.strike {
            self.body.push_str("<w:strike/>");
        }
        self.body.push_str(&format!("<w:color w:val=\"{color}\"/><w:sz w:val=\"{size_half_points}\"/><w:szCs w:val=\"{size_half_points}\"/>"));
        if has_link {
            self.body.push_str("<w:u w:val=\"single\"/>");
        }
        if style.code && !base.block_code {
            self.body
                .push_str("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F3F4F6\"/>");
        }
        self.body.push_str("</w:rPr>");
        let normalized = value.replace("\r\n", "\n").replace('\r', "\n");
        if code {
            for (index, line) in normalized.split('\n').enumerate() {
                if index > 0 {
                    self.body.push_str("<w:br/>");
                }
                self.body.push_str(&format!(
                    "<w:t xml:space=\"preserve\">{}</w:t>",
                    xml(&line.replace('\t', "    "))
                ));
            }
        } else {
            self.body.push_str(&format!(
                "<w:t xml:space=\"preserve\">{}</w:t>",
                xml(&normalized.replace('\n', " "))
            ));
        }
        self.body.push_str("</w:r>");
        if has_link {
            self.body.push_str("</w:hyperlink>");
        }
    }

    fn hyperlink(&mut self, target: &str) -> String {
        if let Some(id) = self.hyperlinks.get(target) {
            return id.clone();
        }
        let id = format!("rIdLink{}", self.hyperlinks.len() + 1);
        self.relationships.push(Relationship {
            id: id.clone(),
            kind: "hyperlink",
            target: target.to_string(),
            external: true,
        });
        self.hyperlinks.insert(target.to_string(), id.clone());
        id
    }

    fn register_image(&mut self, source: &str, asset: &ImageAsset) -> Result<ImageRef, String> {
        if let Some(value) = self.image_refs.get(source) {
            return Ok(value.clone());
        }
        if asset.width == 0 || asset.height == 0 || asset.bytes.is_empty() {
            return Err("图片尺寸或内容无效".into());
        }
        let mime_type = asset.mime.split(';').next().unwrap_or("").trim();
        // Header-only image inspection is insufficient: reject a truncated
        // pixel stream before putting unreadable media into a valid DOCX.
        if matches!(
            mime_type,
            "image/png" | "image/jpeg" | "image/gif" | "image/bmp" | "image/tiff"
        ) {
            drop(decode_rgba(asset)?);
        }
        let (extension, mime, bytes) = match mime_type {
            "image/png" => ("png", "image/png", asset.bytes.clone()),
            "image/jpeg" => ("jpg", "image/jpeg", asset.bytes.clone()),
            "image/gif" => ("gif", "image/gif", asset.bytes.clone()),
            "image/bmp" => ("bmp", "image/bmp", asset.bytes.clone()),
            "image/tiff" => ("tiff", "image/tiff", asset.bytes.clone()),
            "image/svg+xml" => ("svg", "image/svg+xml", asset.bytes.clone()),
            _ => ("png", "image/png", as_png(asset)?),
        };
        let serial = self.media.len() + 1;
        let name = format!("image{serial}.{extension}");
        let id = format!("rIdImage{serial}");
        self.relationships.push(Relationship {
            id: id.clone(),
            kind: "image",
            target: format!("media/{name}"),
            external: false,
        });
        self.media.push(Media { name, mime, bytes });
        let reference = ImageRef {
            id,
            width: asset.width,
            height: asset.height,
        };
        self.image_refs
            .insert(source.to_string(), reference.clone());
        Ok(reference)
    }

    fn drawing(&mut self, image: &ImageRef, alt: &str, title: &str, available_points: f64) {
        let width = f64::from(image.width) * 0.75;
        let height = f64::from(image.height) * 0.75;
        let scale = (430.0_f64.min(available_points.max(20.0)) / width)
            .min(600.0 / height)
            .min(1.0);
        let cx = (width * scale * 12_700.0).round().max(1.0) as u64;
        let cy = (height * scale * 12_700.0).round().max(1.0) as u64;
        self.drawing_serial += 1;
        let serial = self.drawing_serial;
        let description = if alt.is_empty() { title } else { alt };
        self.body.push_str(&format!(
            "<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">\
             <wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/>\
             <wp:docPr id=\"{serial}\" name=\"Image {serial}\" descr=\"{}\" title=\"{}\"/>\
             <wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect=\"1\"/></wp:cNvGraphicFramePr>\
             <a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
             <pic:pic><pic:nvPicPr><pic:cNvPr id=\"{serial}\" name=\"Image {serial}\"/>\
             <pic:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></pic:cNvPicPr></pic:nvPicPr>\
             <pic:blipFill><a:blip r:embed=\"{}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
             <pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm>\
             <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>\
             </a:graphicData></a:graphic></wp:inline></w:drawing></w:r>",
            xml(description), xml(title), image.id,
        ));
    }

    fn table(
        &mut self,
        alignments: &[Alignment],
        header: &[Vec<Inline>],
        rows: &[Vec<Vec<Inline>>],
        meta: &TableMeta,
        context: Context,
    ) {
        let all_rows = std::iter::once(header).chain(rows.iter().map(Vec::as_slice));
        let columns = all_rows
            .clone()
            .enumerate()
            .map(|(row_index, row)| {
                row.iter()
                    .enumerate()
                    .map(|(cell, _)| {
                        meta.spans
                            .get(row_index)
                            .and_then(|spans| spans.get(cell))
                            .copied()
                            .unwrap_or(1)
                            .max(1)
                    })
                    .sum::<usize>()
            })
            .chain(std::iter::once(alignments.len()))
            .max()
            .unwrap_or(0);
        if columns == 0 {
            if !meta.caption.is_empty() {
                self.paragraph(&meta.caption, context, ParagraphKind::Body, None, None);
            }
            return;
        }
        if self.page_break_pending {
            // A table cannot carry pageBreakBefore. A one-twip paragraph moves
            // the first body table after the contents page without a blank page.
            self.body.push_str("<w:p><w:pPr><w:pageBreakBefore/><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"1\" w:lineRule=\"exact\"/></w:pPr></w:p>");
            self.page_break_pending = false;
        }
        let width = CONTENT_WIDTH.saturating_sub(context.indent()).max(400);
        let column_width = width / columns as u32;
        self.body.push_str("<w:tbl><w:tblPr>");
        if context.indent() == 0 {
            self.body.push_str("<w:tblW w:w=\"5000\" w:type=\"pct\"/>");
        } else {
            self.body
                .push_str(&format!("<w:tblW w:w=\"{width}\" w:type=\"dxa\"/>"));
        }
        self.body.push_str("<w:jc w:val=\"center\"/>");
        if context.indent() > 0 {
            self.body.push_str(&format!(
                "<w:tblInd w:w=\"{}\" w:type=\"dxa\"/>",
                context.indent()
            ));
        }
        self.body.push_str("<w:tblBorders>");
        for edge in ["top", "left", "bottom", "right", "insideH", "insideV"] {
            self.body.push_str(&format!(
                "<w:{edge} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"D8DEE4\"/>"
            ));
        }
        self.body.push_str("</w:tblBorders><w:tblCellMar><w:top w:w=\"60\" w:type=\"dxa\"/><w:left w:w=\"100\" w:type=\"dxa\"/><w:bottom w:w=\"60\" w:type=\"dxa\"/><w:right w:w=\"100\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr><w:tblGrid>");
        for _ in 0..columns {
            self.body
                .push_str(&format!("<w:gridCol w:w=\"{column_width}\"/>"));
        }
        self.body.push_str("</w:tblGrid>");
        for (row_index, row) in all_rows.enumerate() {
            if row_index == 0 && row.is_empty() {
                continue;
            }
            self.table_row(
                row,
                alignments,
                meta.spans.get(row_index).map(Vec::as_slice).unwrap_or(&[]),
                columns,
                column_width,
                row_index < meta.header_rows,
                row_index,
            );
        }
        self.body.push_str("</w:tbl>");
        if !meta.caption.is_empty() {
            self.paragraph(&meta.caption, context, ParagraphKind::Body, None, None);
        }
    }

    fn table_row(
        &mut self,
        row: &[Vec<Inline>],
        alignments: &[Alignment],
        spans: &[usize],
        columns: usize,
        column_width: u32,
        header: bool,
        row_index: usize,
    ) {
        self.body.push_str("<w:tr><w:trPr><w:cantSplit/>");
        if header {
            self.body.push_str("<w:tblHeader/>");
        }
        self.body.push_str("</w:trPr>");
        let fill = if header {
            "F6F8FA"
        } else if row_index.is_multiple_of(2) {
            "F3F6F9"
        } else {
            "FFFFFF"
        };
        let mut column = 0;
        let mut cell = 0;
        while column < columns {
            let span = if cell < row.len() {
                spans.get(cell).copied().unwrap_or(1).max(1)
            } else {
                1
            }
            .min(columns - column);
            let cell_width = column_width.saturating_mul(span as u32);
            self.body.push_str(&format!(
                "<w:tc><w:tcPr><w:tcW w:w=\"{cell_width}\" w:type=\"dxa\"/>"
            ));
            if span > 1 {
                self.body
                    .push_str(&format!("<w:gridSpan w:val=\"{span}\"/>"));
            }
            self.body.push_str(&format!("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{fill}\"/><w:vAlign w:val=\"top\"/></w:tcPr>"));
            let alignment = match alignments.get(column) {
                Some(Alignment::Center) => "center",
                Some(Alignment::Right) => "right",
                _ => "left",
            };
            self.body.push_str(&format!("<w:p><w:pPr><w:spacing w:after=\"160\" w:line=\"336\" w:lineRule=\"auto\"/><w:jc w:val=\"{alignment}\"/></w:pPr>"));
            if let Some(content) = row.get(cell) {
                for inline in content {
                    self.inline(
                        inline,
                        RunBase {
                            size: 9.5,
                            bold: header,
                            ..RunBase::default()
                        },
                        f64::from(cell_width.saturating_sub(200).max(200)) / 20.0,
                    );
                }
            }
            self.body.push_str("</w:p></w:tc>");
            column += span;
            cell += 1;
        }
        self.body.push_str("</w:tr>");
    }

    fn document_relationships(&self, watermark: bool) -> String {
        let mut result = format!("{XML}<Relationships xmlns=\"{REL_NS}\">");
        for (id, kind, target) in [
            ("rIdStyles", "styles", "styles.xml"),
            ("rIdSettings", "settings", "settings.xml"),
            ("rIdFonts", "fontTable", "fontTable.xml"),
        ] {
            result.push_str(&format!(
                "<Relationship Id=\"{id}\" Type=\"{OFFICE_REL}/{kind}\" Target=\"{target}\"/>"
            ));
        }
        if watermark {
            result.push_str(&format!(r#"<Relationship Id="rIdWatermark" Type="{OFFICE_REL}/header" Target="header1.xml"/>"#));
        }
        for item in &self.relationships {
            result.push_str(&format!(
                "<Relationship Id=\"{}\" Type=\"{OFFICE_REL}/{}\" Target=\"{}\"{} />",
                item.id,
                item.kind,
                xml(&item.target),
                if item.external {
                    " TargetMode=\"External\""
                } else {
                    ""
                }
            ));
        }
        result.push_str("</Relationships>");
        result
    }

    fn content_types(&self, watermark: bool) -> String {
        let mut result = format!(
            "{XML}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>"
        );
        let mut included = BTreeSet::new();
        for item in &self.media {
            let extension = item.name.rsplit('.').next().unwrap_or("png");
            if included.insert(extension) {
                result.push_str(&format!(
                    "<Default Extension=\"{extension}\" ContentType=\"{}\"/>",
                    item.mime
                ));
            }
        }
        for (part, mime) in [
            (
                "/word/document.xml",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
            ),
            (
                "/word/styles.xml",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml",
            ),
            (
                "/word/settings.xml",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml",
            ),
            (
                "/word/fontTable.xml",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml",
            ),
            (
                "/docProps/core.xml",
                "application/vnd.openxmlformats-package.core-properties+xml",
            ),
            (
                "/docProps/app.xml",
                "application/vnd.openxmlformats-officedocument.extended-properties+xml",
            ),
        ] {
            result.push_str(&format!(
                "<Override PartName=\"{part}\" ContentType=\"{mime}\"/>"
            ));
        }
        if watermark {
            result.push_str(r#"<Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/><Override PartName="/word/media/watermark.png" ContentType="image/png"/>"#);
        }
        result.push_str("</Types>");
        result
    }
}

fn heading_size(level: u8) -> f64 {
    match level {
        1 => 20.0,
        2 => 15.0,
        3 => 12.5,
        4 => 11.0,
        5 => 10.5,
        _ => 10.0,
    }
}

fn text_inline(text: &str, style: TextStyle) -> Inline {
    Inline::Text {
        text: text.to_string(),
        style,
    }
}

fn safe_link(value: &str) -> bool {
    let trimmed = value.trim().to_ascii_lowercase();
    !["javascript:", "vbscript:", "data:"]
        .iter()
        .any(|prefix| trimmed.starts_with(prefix))
}

/// XML 1.0 requires invalid control characters to be replaced even in text
/// nodes. Quotes are escaped here too so the same function is safe for attrs.
fn image_label(source: &str) -> String {
    let value = if source.starts_with("data:") {
        source.split(',').next().unwrap_or("data:")
    } else {
        source
    };
    let mut result: String = value.chars().take(240).collect();
    if source.starts_with("data:") || value.chars().count() > 240 {
        result.push('…');
    }
    result
}

fn xml(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&apos;"),
            '\t' | '\r' | '\n' => output.push(ch),
            '\u{0}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => output.push('\u{fffd}'),
            _ => output.push(ch),
        }
    }
    output
}

fn styles() -> String {
    let mut result = format!(
        "{XML}<w:styles xmlns:w=\"{W_NS}\"><w:docDefaults><w:rPrDefault><w:rPr>\
         <w:rFonts w:ascii=\"{}\" w:hAnsi=\"{}\" w:eastAsia=\"{}\"/>\
         <w:sz w:val=\"21\"/><w:szCs w:val=\"21\"/><w:lang w:val=\"en-US\" w:eastAsia=\"zh-CN\"/>\
         </w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"160\" \
         w:line=\"336\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>\
         <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\">\
         <w:name w:val=\"Normal\"/><w:qFormat/></w:style>",
        xml(BODY_FONT),
        xml(BODY_FONT),
        xml(BODY_FONT),
    );
    for level in 1..=6 {
        let size = (heading_size(level) * 2.0).round() as u32;
        result.push_str(&format!("<w:style w:type=\"paragraph\" w:styleId=\"Heading{level}\"><w:name w:val=\"heading {level}\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"9\"/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/><w:outlineLvl w:val=\"{}\"/></w:pPr><w:rPr><w:b/><w:color w:val=\"1F2328\"/><w:sz w:val=\"{size}\"/></w:rPr></w:style>", level - 1));
    }
    for level in 1..=3 {
        result.push_str(&format!("<w:style w:type=\"paragraph\" w:styleId=\"TOC{level}\"><w:name w:val=\"toc {level}\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:spacing w:after=\"100\"/><w:ind w:left=\"{}\"/></w:pPr></w:style>", (level - 1) * 280));
    }
    result.push_str("<w:style w:type=\"character\" w:styleId=\"Hyperlink\"><w:name w:val=\"Hyperlink\"/><w:rPr><w:color w:val=\"0969DA\"/><w:u w:val=\"single\"/></w:rPr></w:style></w:styles>");
    result
}

fn root_relationships() -> String {
    format!(
        "{XML}<Relationships xmlns=\"{REL_NS}\"><Relationship Id=\"rIdDocument\" Type=\"{OFFICE_REL}/officeDocument\" Target=\"word/document.xml\"/><Relationship Id=\"rIdCore\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/><Relationship Id=\"rIdApp\" Type=\"{OFFICE_REL}/extended-properties\" Target=\"docProps/app.xml\"/></Relationships>"
    )
}

fn settings(include_toc: bool) -> String {
    format!(
        "{XML}<w:settings xmlns:w=\"{W_NS}\"><w:zoom w:percent=\"100\"/><w:defaultTabStop w:val=\"420\"/>{}<w:compat><w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat></w:settings>",
        if include_toc {
            "<w:updateFields w:val=\"true\"/>"
        } else {
            ""
        }
    )
}

fn font_table() -> String {
    let mut result = format!("{XML}<w:fonts xmlns:w=\"{W_NS}\">");
    for (font, family, alternative) in [
        (BODY_FONT, "swiss", "PingFang SC"),
        (CODE_FONT, "modern", "Menlo"),
        ("Segoe UI Symbol", "roman", "Apple Symbols"),
    ] {
        result.push_str(&format!("<w:font w:name=\"{}\"><w:altName w:val=\"{}\"/><w:family w:val=\"{family}\"/></w:font>", xml(font), xml(alternative)));
    }
    result.push_str("</w:fonts>");
    result
}

fn core_properties(title: &str) -> String {
    format!(
        "{XML}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title><dc:creator>TreeDeep</dc:creator><cp:lastModifiedBy>Markdown Exporter</cp:lastModifiedBy></cp:coreProperties>",
        xml(title)
    )
}

fn app_properties() -> String {
    format!(
        "{XML}<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>Markdown Exporter</Application><AppVersion>1.0</AppVersion></Properties>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::parse;
    use base64::{Engine, engine::general_purpose::STANDARD};
    use std::io::Read;

    fn part(docx: &[u8], name: &str) -> String {
        let mut archive = zip::ZipArchive::new(Cursor::new(docx)).unwrap();
        let mut result = String::new();
        archive
            .by_name(name)
            .unwrap()
            .read_to_string(&mut result)
            .unwrap();
        result
    }

    fn byte_part(docx: &[u8], name: &str) -> Vec<u8> {
        let mut archive = zip::ZipArchive::new(Cursor::new(docx)).unwrap();
        let mut result = Vec::new();
        archive
            .by_name(name)
            .unwrap()
            .read_to_end(&mut result)
            .unwrap();
        result
    }

    #[test]
    fn docx_preserves_editable_structures_and_inline_styles() {
        let markdown = "# Word 导出\n\n**粗体** *斜体* ~~删除~~ [官网](https://treedeep.cn)\n\n- 列表\n- [x] 已完成\n- [ ] 未完成\n\n> 引用\n\n| 项目 | 结果 |\n| :--- | ---: |\n| 表格 | **通过** |\n| 第二行 | 值 |\n";
        let bytes = render(&parse(markdown), &ImageMap::new(), false).unwrap();
        let document = part(&bytes, "word/document.xml");
        assert_eq!(document.matches("<w:tbl>").count(), 1);
        assert_eq!(document.matches("<w:tr>").count(), 3);
        assert_eq!(document.matches("<w:tblHeader/>").count(), 1);
        assert_eq!(document.matches("<w:cantSplit/>").count(), 3);
        for expected in [
            "<w:b/>",
            "<w:i/>",
            "<w:strike/>",
            "<w:hyperlink",
            "☑ ",
            "☐ ",
            "F3F6F9",
            "<w:left",
            "w:val=\"right\"",
            "w:w=\"11906\"",
            "w:h=\"16838\"",
            "w:top=\"1020\"",
        ] {
            assert!(document.contains(expected), "missing {expected}");
        }
        assert!(
            part(&bytes, "word/_rels/document.xml.rels")
                .contains("Target=\"https://treedeep.cn\" TargetMode=\"External\"")
        );
    }

    #[test]
    fn docx_repeats_all_header_rows_and_keeps_spans_caption_and_extra_cells() {
        let cell = |text: &str| {
            vec![Inline::Text {
                text: text.into(),
                style: TextStyle::default(),
            }]
        };
        let blocks = vec![Block::Table {
            alignments: vec![Alignment::Left, Alignment::Center, Alignment::Right],
            header: vec![cell("组标题"), cell("第三列")],
            rows: vec![
                vec![cell("头甲"), cell("头乙"), cell("头丙")],
                vec![cell("跨列内容"), cell("尾列"), cell("额外内容")],
            ],
            meta: TableMeta {
                header_rows: 2,
                spans: vec![vec![2, 1], vec![1, 1, 1], vec![2, 1, 1]],
                caption: cell("表格标题"),
            },
        }];
        let bytes = render(&blocks, &ImageMap::new(), false).unwrap();
        let document = part(&bytes, "word/document.xml");
        assert_eq!(document.matches("<w:tblHeader/>").count(), 2);
        assert_eq!(document.matches("<w:gridCol ").count(), 4);
        assert_eq!(document.matches("<w:gridSpan w:val=\"2\"/>").count(), 2);
        for text in [
            "组标题",
            "头甲",
            "头乙",
            "头丙",
            "跨列内容",
            "尾列",
            "额外内容",
            "表格标题",
        ] {
            assert!(document.contains(text), "lost {text}");
        }
        assert!(document.find("</w:tbl>").unwrap() < document.find("表格标题").unwrap());
    }

    #[test]
    fn docx_failed_data_image_placeholder_stays_short() {
        let source = format!("data:image/png;base64,{}", "a".repeat(10_000));
        let blocks = vec![Block::Paragraph(vec![Inline::Image {
            source,
            alt: "损坏图片".into(),
            title: String::new(),
        }])];
        let bytes = render(&blocks, &ImageMap::new(), false).unwrap();
        let document = part(&bytes, "word/document.xml");
        assert!(document.contains("data:image/png;base64…"));
        assert!(!document.contains(&"a".repeat(250)));
        assert!(document.contains("损坏图片"));
    }

    #[test]
    fn docx_contents_can_be_disabled_and_headings_remain_navigable() {
        let blocks = parse("# 第一章\n\n## 第一节\n\n正文");
        let with_toc = render(&blocks, &ImageMap::new(), true).unwrap();
        let xml = part(&with_toc, "word/document.xml");
        assert!(xml.contains("TOC \\o &quot;1-3&quot; \\h \\z \\u"));
        assert!(xml.contains("目录"));
        assert_eq!(xml.matches("<w:pageBreakBefore/>").count(), 1);
        assert!(xml.contains("<w:outlineLvl w:val=\"1\"/>"));
        assert!(part(&with_toc, "word/settings.xml").contains("<w:updateFields"));
        let without = render(&blocks, &ImageMap::new(), false).unwrap();
        let xml = part(&without, "word/document.xml");
        assert!(!xml.contains("TOC "));
        assert!(!xml.contains("<w:pageBreakBefore/>"));
        assert!(xml.contains("<w:outlineLvl"));
    }

    #[test]
    fn docx_embeds_real_png_and_svg_with_correct_content_types() {
        let png = STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=").unwrap();
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40" fill="#087CFA"/></svg>"##.to_vec();
        let mut images = ImageMap::new();
        images.insert(
            "pixel.png".into(),
            ImageAsset {
                bytes: png.clone(),
                mime: "image/png".into(),
                width: 1,
                height: 1,
            },
        );
        images.insert(
            "icon.svg".into(),
            ImageAsset {
                bytes: svg.clone(),
                mime: "image/svg+xml".into(),
                width: 40,
                height: 40,
            },
        );
        let bytes = render(
            &parse("![像素](pixel.png)\n\n![图标](icon.svg)\n\n![再次](pixel.png)"),
            &images,
            false,
        )
        .unwrap();
        let document = part(&bytes, "word/document.xml");
        assert_eq!(document.matches("<w:drawing>").count(), 3);
        assert_eq!(document.matches("r:embed=\"rIdImage1\"").count(), 2);
        assert!(
            part(&bytes, "[Content_Types].xml")
                .contains("Extension=\"svg\" ContentType=\"image/svg+xml\"")
        );
        assert_eq!(byte_part(&bytes, "word/media/image1.png"), png);
        assert_eq!(byte_part(&bytes, "word/media/image2.svg"), svg);
        assert!(part(&bytes, "word/_rels/document.xml.rels").contains("media/image2.svg"));
    }

    #[test]
    fn docx_missing_image_is_visible_without_discarding_body() {
        let bytes = render(
            &parse("前文\n\n![缺失图片](missing.png)\n\n后文"),
            &ImageMap::new(),
            false,
        )
        .unwrap();
        let document = part(&bytes, "word/document.xml");
        for value in ["前文", "后文", "缺失图片", "missing.png", "[Image:"] {
            assert!(document.contains(value));
        }
        assert!(!document.contains("<w:drawing>"));
    }

    #[test]
    fn docx_keeps_nested_lists_code_and_xml_text_safe() {
        let fence = "\x60".repeat(3);
        let markdown = format!(
            "3. 父项\n   - 子项\n\n> 引用 **强调**\n\n{fence}kotlin\nfun main() {{\n    println(\"<hello>&\")\n}}\n{fence}"
        );
        let bytes = render(&parse(&markdown), &ImageMap::new(), false).unwrap();
        let document = part(&bytes, "word/document.xml");
        assert!(document.contains(">3. </w:t>"));
        assert!(document.contains("w:left=\"560\""));
        assert!(document.contains("w:fill=\"F6F8FA\""));
        assert!(document.contains("CF222E"));
        assert!(document.contains("<w:br/>"));
        assert!(document.contains("&lt;hello&gt;&amp;"));
        assert_eq!(document.matches("父项").count(), 1);
        assert_eq!(document.matches("子项").count(), 1);
    }

    #[test]
    fn docx_escapes_user_attributes_and_embeds_no_executable_link() {
        let blocks = vec![Block::Paragraph(vec![
            text_inline(
                "A<&\u{0001}B",
                TextStyle {
                    link: Some("https://example.com/?x=\"a\"&y=<b>".into()),
                    ..TextStyle::default()
                },
            ),
            text_inline(
                "inert",
                TextStyle {
                    link: Some("javascript:alert(1)".into()),
                    ..TextStyle::default()
                },
            ),
        ])];
        let bytes = render(&blocks, &ImageMap::new(), false).unwrap();
        let document = part(&bytes, "word/document.xml");
        assert!(document.contains("A&lt;&amp;�B"));
        let relationships = part(&bytes, "word/_rels/document.xml.rels");
        assert!(relationships.contains("?x=&quot;a&quot;&amp;y=&lt;b&gt;"));
        assert!(!relationships.contains("javascript:"));
    }
}
