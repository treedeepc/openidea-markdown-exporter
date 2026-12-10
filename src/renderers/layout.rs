//! A shared display list keeps PDF and PNG content, pagination and coordinates aligned.
use super::fonts::Fonts;
use crate::document::{Alignment, Block, Inline, TextStyle, plain_text};
use crate::images::{ImageMap, decode_rgba};
use std::collections::BTreeSet;

pub const WIDTH: f32 = 210.0 * 72.0 / 25.4;
pub const HEIGHT: f32 = 297.0 * 72.0 / 25.4;
pub const MARGIN: f32 = 18.0 * 72.0 / 25.4;
const BODY: [u8; 3] = [32, 33, 36];

#[derive(Clone, Debug)]
pub enum Primitive {
    Text {
        x: f32,
        baseline: f32,
        text: String,
        size: f32,
        style: TextStyle,
    },
    Rect {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        fill: [u8; 3],
        stroke: Option<([u8; 3], f32)>,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: [u8; 3],
        width: f32,
    },
    Circle {
        x: f32,
        y: f32,
        radius: f32,
        color: [u8; 3],
    },
    Image {
        source: String,
        alt: String,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    },
}
#[derive(Clone, Debug)]
pub struct Heading {
    pub id: String,
    pub title: String,
    pub level: u8,
    pub page: usize,
    pub x: f32,
    pub y: f32,
}
#[derive(Clone, Debug)]
pub struct Page {
    pub items: Vec<Primitive>,
    pub height: f32,
}
pub struct Layout<'a> {
    pub pages: Vec<Page>,
    pub headings: Vec<Heading>,
    pub images: &'a ImageMap,
    pub warnings: Vec<String>,
    pub continuous: bool,
}
#[derive(Clone)]
enum Fragment {
    Text {
        text: String,
        size: f32,
        style: TextStyle,
        width: f32,
        warning: bool,
        code_background: bool,
    },
    Image {
        source: String,
        alt: String,
        width: f32,
        height: f32,
    },
}
impl Fragment {
    fn width(&self) -> f32 {
        match self {
            Self::Text { width, .. } | Self::Image { width, .. } => *width,
        }
    }
}
#[derive(Clone)]
struct RichLine {
    parts: Vec<Fragment>,
    width: f32,
    height: f32,
}

struct TableRow {
    cells: Vec<Vec<RichLine>>,
    spans: Vec<usize>,
}

struct Engine<'a> {
    fonts: Fonts,
    result: Layout<'a>,
    invalid_images: BTreeSet<String>,
    y: f32,
}
impl<'a> Engine<'a> {
    fn new(images: &'a ImageMap, continuous: bool) -> Result<Self, String> {
        let mut warnings = Vec::new();
        let mut invalid_images = BTreeSet::new();
        // Validate one decoded image at a time. No document-sized bitmap cache is retained.
        for (source, asset) in images {
            if let Err(error) = decode_rgba(asset) {
                invalid_images.insert(source.clone());
                warnings.push(format!(
                    "图片无法显示，已使用占位提示: {} ({error})",
                    display_source(source)
                ));
            }
        }
        Ok(Self {
            fonts: Fonts::new()?,
            result: Layout {
                pages: vec![Page {
                    items: Vec::new(),
                    height: HEIGHT,
                }],
                headings: Vec::new(),
                images,
                warnings,
                continuous,
            },
            invalid_images,
            y: MARGIN,
        })
    }
    fn page(&self) -> usize {
        self.result.pages.len() - 1
    }
    fn push(&mut self, item: Primitive) {
        self.result.pages.last_mut().unwrap().items.push(item);
    }
    fn new_page(&mut self) -> Result<(), String> {
        if self.result.continuous {
            return Ok(());
        }
        if self.result.pages.len() >= 500 {
            return Err("文档超过 500 页，请拆分后导出".into());
        }
        self.result.pages.push(Page {
            items: Vec::new(),
            height: HEIGHT,
        });
        self.y = MARGIN;
        Ok(())
    }
    fn ensure(&mut self, height: f32) -> Result<(), String> {
        if !self.result.continuous && self.y + height > HEIGHT - MARGIN && self.y > MARGIN + 0.1 {
            self.new_page()?;
        }
        Ok(())
    }
    fn wrap(
        &self,
        content: &[Inline],
        width: f32,
        size: f32,
        leading: f32,
        default_color: [u8; 3],
        bold: bool,
        code_block: bool,
    ) -> Vec<RichLine> {
        let mut lines = Vec::new();
        let mut line = RichLine {
            parts: Vec::new(),
            width: 0.0,
            height: size * leading,
        };
        let flush = |line: &mut RichLine, lines: &mut Vec<RichLine>| {
            lines.push(std::mem::replace(
                line,
                RichLine {
                    parts: Vec::new(),
                    width: 0.0,
                    height: size * leading,
                },
            ));
        };
        for inline in content {
            match inline {
                Inline::Break => flush(&mut line, &mut lines),
                Inline::Image { source, alt, .. } => {
                    if let Some(asset) = self
                        .result
                        .images
                        .get(source)
                        .filter(|_| !self.invalid_images.contains(source))
                    {
                        let iw = asset.width.max(1) as f32 * 72.0 / 96.0;
                        let ih = asset.height.max(1) as f32 * 72.0 / 96.0;
                        let page_scale = if self.result.continuous {
                            1.0
                        } else {
                            (HEIGHT - 2.0 * MARGIN - 40.0) / ih
                        };
                        let scale = (width / iw).min(page_scale).min(1.0);
                        let (iw, ih) = (iw * scale, ih * scale);
                        if line.width > 0.0 && line.width + iw > width {
                            flush(&mut line, &mut lines);
                        }
                        line.parts.push(Fragment::Image {
                            source: source.clone(),
                            alt: alt.clone(),
                            width: iw,
                            height: ih,
                        });
                        line.width += iw;
                        line.height = line.height.max(ih);
                    } else {
                        let text = format!(
                            "Image unavailable: {} - {}",
                            if alt.is_empty() { "Image" } else { alt },
                            display_source(source)
                        );
                        let style = TextStyle {
                            color: Some([123, 83, 0]),
                            ..TextStyle::default()
                        };
                        self.wrap_text(
                            &text, &style, size, leading, width, true, &mut line, &mut lines,
                            code_block,
                        );
                    }
                }
                Inline::Text { text, style } => {
                    let mut style = style.clone();
                    style.bold |= bold;
                    style.color = Some(style.color.unwrap_or(if style.link.is_some() {
                        [9, 105, 218]
                    } else {
                        default_color
                    }));
                    let run_size = if style.code && !code_block {
                        size * 8.6 / 10.5
                    } else {
                        size
                    };
                    self.wrap_text(
                        text, &style, run_size, leading, width, false, &mut line, &mut lines,
                        code_block,
                    );
                }
            }
        }
        if !line.parts.is_empty() || lines.is_empty() {
            lines.push(line);
        }
        for line in &mut lines {
            line.height = line.height.max(size * leading);
        }
        lines
    }
    #[allow(clippy::too_many_arguments)]
    fn wrap_text(
        &self,
        text: &str,
        style: &TextStyle,
        size: f32,
        leading: f32,
        width: f32,
        warning: bool,
        line: &mut RichLine,
        lines: &mut Vec<RichLine>,
        preserve_spaces: bool,
    ) {
        let flush = |line: &mut RichLine, lines: &mut Vec<RichLine>| {
            lines.push(std::mem::replace(
                line,
                RichLine {
                    parts: Vec::new(),
                    width: 0.0,
                    height: size * leading,
                },
            ));
        };
        // Western words move together when possible; CJK characters and very long tokens may wrap.
        let mut tokens = Vec::new();
        let mut word = String::new();
        for ch in text.chars() {
            if ch.is_whitespace() || is_cjk(ch) {
                if !word.is_empty() {
                    tokens.push(std::mem::take(&mut word));
                }
                tokens.push(ch.to_string());
            } else {
                word.push(ch);
            }
        }
        if !word.is_empty() {
            tokens.push(word);
        }
        for token in tokens {
            if token == "\n" {
                flush(line, lines);
                continue;
            }
            let token = if token == "\t" {
                "    ".to_string()
            } else {
                token
            };
            let token_width = self.fonts.width(&token, size, style);
            if line.width > 0.0 && line.width + token_width > width && token_width <= width {
                flush(line, lines);
                if !preserve_spaces && token.trim().is_empty() {
                    continue;
                }
            }
            for ch in token.chars() {
                let advance = self.fonts.advance(ch, size, style);
                if line.width > 0.0 && line.width + advance > width {
                    flush(line, lines);
                    if !preserve_spaces && ch.is_whitespace() {
                        continue;
                    }
                }
                if line.width == 0.0 && ch.is_whitespace() && !preserve_spaces {
                    continue;
                }
                let append = match line.parts.last_mut() {
                    Some(Fragment::Text {
                        text,
                        size: previous_size,
                        style: previous_style,
                        width: previous_width,
                        warning: previous_warning,
                        ..
                    }) if *previous_size == size
                        && previous_style == style
                        && *previous_warning == warning =>
                    {
                        text.push(ch);
                        *previous_width += advance;
                        true
                    }
                    _ => false,
                };
                if !append {
                    line.parts.push(Fragment::Text {
                        text: ch.to_string(),
                        size,
                        style: style.clone(),
                        width: advance,
                        warning,
                        code_background: style.code && !preserve_spaces,
                    });
                }
                line.width += advance;
                line.height = line.height.max(size * leading);
            }
        }
    }
    fn draw_line(&mut self, line: &RichLine, x: f32, y: f32, width: f32, alignment: &Alignment) {
        let mut pen = x + match alignment {
            Alignment::Center => ((width - line.width) / 2.0).max(0.0),
            Alignment::Right => (width - line.width).max(0.0),
            _ => 0.0,
        };
        for part in &line.parts {
            match part {
                Fragment::Text {
                    text,
                    size,
                    style,
                    warning,
                    code_background,
                    ..
                } => {
                    let baseline = y + self.fonts.baseline(*size, line.height);
                    if *code_background || *warning {
                        self.push(Primitive::Rect {
                            x: pen - 1.0,
                            y: baseline - size * 0.95,
                            width: part.width() + 2.0,
                            height: size * 1.25,
                            fill: if *warning {
                                [255, 248, 197]
                            } else {
                                [243, 244, 246]
                            },
                            stroke: None,
                        });
                    }
                    self.push(Primitive::Text {
                        x: pen,
                        baseline,
                        text: text.clone(),
                        size: *size,
                        style: style.clone(),
                    });
                    if style.strike {
                        self.push(Primitive::Line {
                            x1: pen,
                            y1: baseline - size * 0.32,
                            x2: pen + part.width(),
                            y2: baseline - size * 0.32,
                            color: style.color.unwrap_or(BODY),
                            width: 0.65,
                        });
                    }
                }
                Fragment::Image {
                    source,
                    alt,
                    width,
                    height,
                } => self.push(Primitive::Image {
                    source: source.clone(),
                    alt: alt.clone(),
                    x: pen,
                    y: y + line.height - height,
                    width: *width,
                    height: *height,
                }),
            }
            pen += part.width();
        }
    }
    fn lines(
        &mut self,
        lines: &[RichLine],
        x: f32,
        width: f32,
        alignment: &Alignment,
    ) -> Result<(), String> {
        for line in lines {
            self.ensure(line.height)?;
            self.draw_line(line, x, self.y, width, alignment);
            self.y += line.height;
        }
        Ok(())
    }
    fn decorate(
        &mut self,
        start_page: usize,
        start_y: f32,
        start_index: usize,
        x: f32,
        width: f32,
        fill: [u8; 3],
        border: bool,
        quote: bool,
    ) {
        let last = self.page();
        for page in start_page..=last {
            let top = if page == start_page { start_y } else { MARGIN };
            let bottom = if page == last {
                if self.result.continuous {
                    self.y
                } else {
                    self.y.min(HEIGHT - MARGIN)
                }
            } else {
                HEIGHT - MARGIN
            };
            let insert = if page == start_page { start_index } else { 0 };
            let rect = Primitive::Rect {
                x,
                y: top,
                width,
                height: (bottom - top).max(0.0),
                fill,
                stroke: border.then_some(([229, 231, 235], 1.0)),
            };
            self.result.pages[page].items.insert(insert, rect);
            if quote {
                self.result.pages[page].items.insert(
                    insert + 1,
                    Primitive::Line {
                        x1: x + 1.5,
                        y1: top,
                        x2: x + 1.5,
                        y2: bottom,
                        color: [208, 215, 222],
                        width: 3.0,
                    },
                );
            }
        }
    }
    fn first_block_height(&self, block: &Block, width: f32) -> f32 {
        if width < 18.0 {
            return 14.175;
        }
        match block {
            Block::Paragraph(content) => self
                .wrap(content, width, 10.5, 1.35, BODY, false, false)
                .first()
                .map_or(14.175, |line| line.height),
            Block::Heading { level, content, .. } => {
                let size = match level {
                    1 => 22.0,
                    2 => 16.0,
                    3 => 13.0,
                    _ => 11.0,
                };
                self.wrap(content, width, size, 1.3, BODY, true, false)
                    .iter()
                    .map(|line| line.height)
                    .sum::<f32>()
                    + 10.0
            }
            Block::Code { language, text } => {
                self.wrap(
                    &crate::highlight::highlight(text, language),
                    width - 24.0,
                    9.0,
                    1.5,
                    BODY,
                    false,
                    true,
                )
                .iter()
                .map(|line| line.height)
                .sum::<f32>()
                    + 20.0
            }
            Block::Quote(children) => {
                children
                    .first()
                    .map_or(14.175, |child| self.first_block_height(child, width - 23.0))
                    + 6.0
            }
            Block::List { items, .. } => items
                .first()
                .and_then(|item| item.blocks.first())
                .map_or(14.175, |child| self.first_block_height(child, width - 14.0)),
            Block::Table {
                header, rows, meta, ..
            } => {
                let columns = header.len().max(rows.first().map_or(0, Vec::len)).max(1);
                let cell_width = (width / columns as f32 - 14.0).max(4.0);
                let row_height = |row: &[Vec<Inline>]| {
                    row.iter()
                        .map(|cell| {
                            self.wrap(cell, cell_width, 10.5, 1.35, BODY, false, false)
                                .iter()
                                .map(|line| line.height)
                                .sum::<f32>()
                        })
                        .fold(0.0, f32::max)
                        + 10.0
                };
                let headers = if meta.header_rows == 0 {
                    0.0
                } else {
                    row_height(header)
                        + rows
                            .iter()
                            .take(meta.header_rows.saturating_sub(1))
                            .map(|row| row_height(row))
                            .sum::<f32>()
                };
                let first_body = rows
                    .get(meta.header_rows.saturating_sub(1))
                    .map_or(0.0, |row| row_height(row));
                let caption = if meta.caption.is_empty() {
                    0.0
                } else {
                    self.wrap(&meta.caption, width, 10.5, 1.35, BODY, false, false)
                        .iter()
                        .map(|line| line.height)
                        .sum::<f32>()
                        + 4.0
                };
                headers + first_body + caption
            }
            Block::Rule { .. } => 37.0,
        }
    }
    fn blocks(
        &mut self,
        blocks: &[Block],
        x: f32,
        width: f32,
        color: [u8; 3],
        tight: bool,
    ) -> Result<(), String> {
        for (block_index, block) in blocks.iter().enumerate() {
            if width < 18.0 {
                return Err("Markdown 嵌套层级超出可打印宽度".into());
            }
            match block {
                Block::Paragraph(content) => {
                    let lines = self.wrap(content, width, 10.5, 1.35, color, false, false);
                    self.lines(&lines, x, width, &Alignment::Left)?;
                    self.y += if tight { 3.0 } else { 10.0 };
                }
                Block::Heading { level, id, content } => {
                    let (size, before, after) = match level {
                        1 => (22.0, 0.0, 18.0),
                        2 => (16.0, 20.0, 10.0),
                        3 => (13.0, 16.0, 8.0),
                        4 => (11.0, 12.0, 6.0),
                        5 => (10.0, 10.0, 5.0),
                        _ => (9.0, 8.0, 4.0),
                    };
                    let lines = self.wrap(content, width, size, 1.3, [23, 24, 26], true, false);
                    let height: f32 = lines.iter().map(|line| line.height).sum();
                    let following = blocks
                        .get(block_index + 1)
                        .map_or(0.0, |next| self.first_block_height(next, width));
                    let keep_height = before + height + after + following;
                    self.ensure(if keep_height <= HEIGHT - 2.0 * MARGIN {
                        keep_height
                    } else {
                        before + height + after + 14.175
                    })?;
                    if self.y > MARGIN + 0.1 {
                        self.y += before;
                    }
                    self.result.headings.push(Heading {
                        id: id.clone(),
                        title: plain_text(content),
                        level: *level,
                        page: self.page(),
                        x,
                        y: self.y,
                    });
                    self.lines(&lines, x, width, &Alignment::Left)?;
                    self.y += after;
                }
                Block::Code { language, text } => {
                    let content = crate::highlight::highlight(text, language);
                    let mut lines = self.wrap(&content, width - 24.0, 9.0, 1.5, color, false, true);
                    // Code block has its own background; inline-code backgrounds are unnecessary.
                    for line in &mut lines {
                        for fragment in &mut line.parts {
                            if let Fragment::Text { style, .. } = fragment {
                                style.code = true;
                            }
                        }
                    }
                    let total = lines.iter().map(|line| line.height).sum::<f32>() + 20.0;
                    if total <= HEIGHT - 2.0 * MARGIN {
                        self.ensure(total)?;
                    } else {
                        self.ensure(33.5)?;
                    }
                    let start_page = self.page();
                    let start_y = self.y;
                    let index = self.result.pages[start_page].items.len();
                    self.y += 10.0;
                    for line in &lines {
                        self.ensure(line.height + 10.0)?;
                        self.draw_line(line, x + 12.0, self.y, width - 24.0, &Alignment::Left);
                        self.y += line.height;
                    }
                    self.y += 10.0;
                    self.decorate(
                        start_page,
                        start_y,
                        index,
                        x,
                        width,
                        [246, 248, 250],
                        true,
                        false,
                    );
                    self.y += 10.0;
                }
                Block::Quote(children) => {
                    self.ensure(30.0)?;
                    let start_page = self.page();
                    let start_y = self.y;
                    let index = self.result.pages[start_page].items.len();
                    self.y += 6.0;
                    self.blocks(children, x + 13.0, width - 23.0, [87, 96, 106], false)?;
                    self.y += 1.0;
                    self.decorate(
                        start_page,
                        start_y,
                        index,
                        x,
                        width,
                        [246, 248, 250],
                        false,
                        true,
                    );
                    self.y += 10.0;
                }
                Block::List { start, items } => {
                    for (offset, item) in items.iter().enumerate() {
                        self.ensure(16.0)?;
                        let first_page = self.page();
                        let item_start_y = self.y;
                        let first_index = self.result.pages[first_page].items.len();
                        let marker_text = start.map(|value| format!("{}.", value + offset as u64));
                        let indent = marker_text
                            .as_ref()
                            .map_or(14.0, |text| {
                                self.fonts.width(text, 10.5, &TextStyle::default()) + 7.0
                            })
                            .max(14.0);
                        self.blocks(&item.blocks, x + indent, width - indent, color, true)?;
                        let mut location = None;
                        for page in first_page..=self.page() {
                            let skip = if page == first_page { first_index } else { 0 };
                            location =
                                self.result.pages[page]
                                    .items
                                    .iter()
                                    .skip(skip)
                                    .find_map(|draw| match draw {
                                        Primitive::Text { baseline, .. } => Some((page, *baseline)),
                                        Primitive::Image { y, .. } => Some((page, *y + 11.0)),
                                        _ => None,
                                    });
                            if location.is_some() {
                                break;
                            }
                        }
                        if location.is_none() {
                            location = Some((
                                first_page,
                                item_start_y + self.fonts.baseline(10.5, 14.175),
                            ));
                            if self.y == item_start_y && self.page() == first_page {
                                self.y += 17.175;
                            }
                        }
                        if let Some((page, baseline)) = location {
                            let draw = &mut self.result.pages[page].items;
                            if let Some(checked) = item.checked {
                                draw.push(Primitive::Rect {
                                    x,
                                    y: baseline - 8.5,
                                    width: 9.0,
                                    height: 9.0,
                                    fill: if checked {
                                        [9, 105, 218]
                                    } else {
                                        [255, 255, 255]
                                    },
                                    stroke: Some((
                                        if checked {
                                            [9, 105, 218]
                                        } else {
                                            [140, 149, 159]
                                        },
                                        0.8,
                                    )),
                                });
                                if checked {
                                    draw.push(Primitive::Line {
                                        x1: x + 1.8,
                                        y1: baseline - 4.3,
                                        x2: x + 3.8,
                                        y2: baseline - 2.3,
                                        color: [255, 255, 255],
                                        width: 1.2,
                                    });
                                    draw.push(Primitive::Line {
                                        x1: x + 3.8,
                                        y1: baseline - 2.3,
                                        x2: x + 7.5,
                                        y2: baseline - 6.8,
                                        color: [255, 255, 255],
                                        width: 1.2,
                                    });
                                }
                            } else if let Some(text) = marker_text {
                                draw.push(Primitive::Text {
                                    x,
                                    baseline,
                                    text,
                                    size: 10.5,
                                    style: TextStyle {
                                        color: Some(color),
                                        ..TextStyle::default()
                                    },
                                });
                            } else {
                                draw.push(Primitive::Circle {
                                    x: x + 4.0,
                                    y: baseline - 3.0,
                                    radius: 1.6,
                                    color: [85, 89, 95],
                                });
                            }
                        }
                    }
                    if !tight {
                        self.y += 7.0;
                    }
                }
                Block::Table {
                    alignments,
                    header,
                    rows,
                    meta,
                } => self.table(alignments, header, rows, meta, x, width, color)?,
                Block::Rule { explicit } => {
                    self.ensure(37.0)?;
                    self.y += 18.0;
                    self.push(Primitive::Line {
                        x1: x,
                        y1: self.y,
                        x2: x + width,
                        y2: self.y,
                        color: if *explicit {
                            [184, 194, 204]
                        } else {
                            [216, 222, 228]
                        },
                        width: 1.0,
                    });
                    self.y += 19.0;
                }
            }
        }
        Ok(())
    }
    fn table(
        &mut self,
        alignments: &[Alignment],
        header: &[Vec<Inline>],
        rows: &[Vec<Vec<Inline>>],
        meta: &crate::document::TableMeta,
        x: f32,
        width: f32,
        color: [u8; 3],
    ) -> Result<(), String> {
        // Each span consumes physical columns, while its content remains one editable cell.
        let mut source_rows: Vec<(usize, &[Vec<Inline>])> = Vec::new();
        if meta.header_rows > 0 || !header.is_empty() {
            source_rows.push((0, header));
        }
        source_rows.extend(
            rows.iter()
                .enumerate()
                .map(|(index, row)| (index + 1, row.as_slice())),
        );
        let count = source_rows
            .iter()
            .map(|(row_id, row)| {
                row.iter()
                    .enumerate()
                    .map(|(cell, _)| meta.span(*row_id, cell))
                    .sum::<usize>()
            })
            .max()
            .unwrap_or(0)
            .max(alignments.len());
        if count == 0 {
            return Ok(());
        }
        if count > 40 {
            return Err("表格超过 40 列，请拆分后导出".into());
        }
        let mut desired = vec![32.0f32; count];
        for (row_id, row) in &source_rows {
            let mut column = 0;
            for (index, cell) in row.iter().enumerate() {
                let span = meta.span(*row_id, index).min(count - column);
                let want = (self
                    .fonts
                    .width(&plain_text(cell), 10.5, &TextStyle::default())
                    + 14.0)
                    .min(180.0)
                    / span as f32;
                for value in &mut desired[column..column + span] {
                    *value = value.max(want);
                }
                column += span;
                if column == count {
                    break;
                }
            }
        }
        let min_width = (width / count as f32).min(35.0);
        let remaining = (width - min_width * count as f32).max(0.0);
        let total: f32 = desired.iter().sum();
        let widths: Vec<f32> = desired
            .iter()
            .map(|want| min_width + remaining * want / total)
            .collect();
        let wrap_row = |this: &Self, row_id: usize, row: &[Vec<Inline>], bold: bool| -> TableRow {
            let mut cells = vec![Vec::new(); count];
            let mut spans = vec![0; count];
            let mut column = 0;
            for (index, cell) in row.iter().enumerate() {
                if column >= count {
                    break;
                }
                let span = meta.span(row_id, index).min(count - column);
                let cell_width = widths[column..column + span].iter().sum::<f32>() - 14.0;
                cells[column] =
                    this.wrap(cell, cell_width.max(4.0), 10.5, 1.35, color, bold, false);
                spans[column] = span;
                column += span;
            }
            // Flexmark appends missing columns as empty cells, including after a span.
            while column < count {
                cells[column] = this.wrap(
                    &[],
                    (widths[column] - 14.0).max(4.0),
                    10.5,
                    1.35,
                    color,
                    bold,
                    false,
                );
                spans[column] = 1;
                column += 1;
            }
            TableRow { cells, spans }
        };
        let header_count = meta.header_rows.min(source_rows.len());
        let headers: Vec<TableRow> = source_rows
            .iter()
            .take(header_count)
            .map(|(id, row)| wrap_row(self, *id, row, true))
            .collect();
        let header_height = headers
            .iter()
            .map(|row| row_height(&row.cells))
            .sum::<f32>();
        if !self.result.continuous && header_height > HEIGHT - 2.0 * MARGIN - 30.0 {
            return Err("表格表头超过一页，请缩短表头内容".into());
        }
        let first_row_height = source_rows
            .get(header_count)
            .map(|(id, row)| row_height(&wrap_row(self, *id, row, false).cells))
            .unwrap_or(0.0);
        let caption = self.wrap(&meta.caption, width, 10.5, 1.35, color, false, false);
        let caption_height = if meta.caption.is_empty() {
            0.0
        } else {
            caption.iter().map(|line| line.height).sum::<f32>() + 4.0
        };
        self.ensure(
            caption_height
                + header_height
                + first_row_height
                    .min((HEIGHT - 2.0 * MARGIN - header_height - caption_height).max(14.175)),
        )?;
        if !meta.caption.is_empty() {
            self.lines(&caption, x, width, &Alignment::Center)?;
            self.y += 4.0;
        }
        self.table_headers(&headers, &widths, alignments, x);
        for (row_index, (row_id, row)) in source_rows.iter().skip(header_count).enumerate() {
            let row = wrap_row(self, *row_id, row, false);
            let total_height = row_height(&row.cells);
            let available_page = HEIGHT - 2.0 * MARGIN - header_height;
            if !self.result.continuous
                && total_height <= available_page
                && self.y + total_height > HEIGHT - MARGIN
            {
                self.new_page()?;
                self.table_headers(&headers, &widths, alignments, x);
            }
            let mut offsets = vec![0usize; count];
            while offsets
                .iter()
                .enumerate()
                .any(|(i, offset)| *offset < row.cells[i].len())
            {
                let available = if self.result.continuous {
                    f32::MAX
                } else {
                    HEIGHT - MARGIN - self.y - 10.0
                };
                let mut ends = offsets.clone();
                let mut fragment_height = 0.0f32;
                for column in 0..count {
                    let mut height = 0.0;
                    while ends[column] < row.cells[column].len()
                        && height + row.cells[column][ends[column]].height <= available
                    {
                        height += row.cells[column][ends[column]].height;
                        ends[column] += 1;
                    }
                    fragment_height = fragment_height.max(height);
                }
                if ends == offsets {
                    self.new_page()?;
                    self.table_headers(&headers, &widths, alignments, x);
                    if row.cells.iter().enumerate().any(|(i, cell)| {
                        cell.get(offsets[i]).is_some_and(|line| {
                            line.height > HEIGHT - 2.0 * MARGIN - header_height - 10.0
                        })
                    }) {
                        return Err("表格单元格中的图片过高，请缩小图片后导出".into());
                    }
                    continue;
                }
                let height = fragment_height + 10.0;
                let fill = if row_index % 2 == 1 {
                    [243, 246, 249]
                } else {
                    [255, 255, 255]
                };
                self.table_fragment(&row, &offsets, &ends, &widths, alignments, x, height, fill);
                self.y += height;
                offsets = ends;
                if offsets
                    .iter()
                    .enumerate()
                    .any(|(i, offset)| *offset < row.cells[i].len())
                {
                    self.new_page()?;
                    self.table_headers(&headers, &widths, alignments, x);
                }
            }
        }
        self.y += 10.0;
        Ok(())
    }
    fn table_headers(
        &mut self,
        headers: &[TableRow],
        widths: &[f32],
        alignments: &[Alignment],
        x: f32,
    ) {
        for row in headers {
            let height = row_height(&row.cells);
            self.table_fragment(
                row,
                &vec![0; widths.len()],
                &row.cells.iter().map(Vec::len).collect::<Vec<_>>(),
                widths,
                alignments,
                x,
                height,
                [246, 248, 250],
            );
            self.y += height;
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn table_fragment(
        &mut self,
        row: &TableRow,
        starts: &[usize],
        ends: &[usize],
        widths: &[f32],
        alignments: &[Alignment],
        x: f32,
        height: f32,
        fill: [u8; 3],
    ) {
        let mut cell_x = x;
        for column in 0..widths.len() {
            let span = row.spans[column];
            if span > 0 {
                let cell_width = widths[column..column + span].iter().sum::<f32>();
                self.push(Primitive::Rect {
                    x: cell_x,
                    y: self.y,
                    width: cell_width,
                    height,
                    fill,
                    stroke: Some(([216, 222, 228], 0.75)),
                });
                let mut cell_y = self.y + 5.0;
                for line in &row.cells[column][starts[column]..ends[column]] {
                    self.draw_line(
                        line,
                        cell_x + 7.0,
                        cell_y,
                        cell_width - 14.0,
                        alignments.get(column).unwrap_or(&Alignment::Left),
                    );
                    cell_y += line.height;
                }
            }
            cell_x += widths[column];
        }
    }
}
fn display_source(source: &str) -> String {
    if source.starts_with("data:") {
        format!(
            "{},…",
            source
                .split(',')
                .next()
                .unwrap_or("data:image")
                .chars()
                .take(100)
                .collect::<String>()
        )
    } else if source.chars().count() > 240 {
        format!("{}…", source.chars().take(239).collect::<String>())
    } else {
        source.to_owned()
    }
}
fn row_height(cells: &[Vec<RichLine>]) -> f32 {
    cells
        .iter()
        .map(|lines| lines.iter().map(|line| line.height).sum::<f32>())
        .fold(0.0, f32::max)
        + 10.0
}
fn is_cjk(ch: char) -> bool {
    matches!(ch as u32,0x2e80..=0x9fff | 0xac00..=0xd7af | 0xf900..=0xfaff | 0x20000..=0x3134f)
}
pub fn layout<'a>(
    blocks: &[Block],
    images: &'a ImageMap,
    continuous: bool,
) -> Result<Layout<'a>, String> {
    let mut engine = Engine::new(images, continuous)?;
    engine.blocks(blocks, MARGIN, WIDTH - 2.0 * MARGIN, BODY, false)?;
    if continuous {
        engine.result.pages[0].height = (engine.y + MARGIN).max(2.0 * MARGIN + 14.175);
    }
    Ok(engine.result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::parse;
    #[test]
    fn continuous_layout_has_no_a4_gaps_and_keeps_rich_styles() {
        let images = ImageMap::new();
        let md = "# 标题\n\n**粗体** *斜体* ~~删除~~ [链接](https://treedeep.cn)\n\n> 引用\n\n| A | B |\n|---|---|\n|左|右|";
        let scene = layout(&parse(md), &images, true).unwrap();
        assert_eq!(scene.pages.len(), 1);
        assert!(scene.pages[0].height < HEIGHT);
        assert!(
            scene.pages[0]
                .items
                .iter()
                .any(|item| matches!(item,Primitive::Text{style,..} if style.bold))
        );
        assert!(
            scene.pages[0]
                .items
                .iter()
                .any(|item| matches!(item,Primitive::Text{style,..} if style.italic))
        );
        assert!(
            scene.pages[0]
                .items
                .iter()
                .any(|item| matches!(item,Primitive::Text{style,..} if style.link.is_some()))
        );
        assert!(scene.pages[0].items.iter().any(|item| matches!(
            item,
            Primitive::Rect {
                stroke: Some(_),
                ..
            }
        )));
    }
    #[test]
    fn merged_cells_multiline_headers_and_caption_survive_pagination() {
        let cell = |text: &str| {
            vec![Inline::Text {
                text: text.into(),
                style: TextStyle::default(),
            }]
        };
        let mut rows = vec![vec![cell("Second A"), cell("Second B"), cell("Second C")]];
        rows.extend(
            (0..85).map(|index| vec![cell(&format!("Row {index}")), cell("正文"), cell("value")]),
        );
        let block = Block::Table {
            alignments: vec![Alignment::Left, Alignment::Center, Alignment::Right],
            header: vec![cell("Merged"), cell("Top C")],
            rows,
            meta: crate::document::TableMeta {
                header_rows: 2,
                spans: vec![vec![2, 1], vec![1, 1, 1]],
                caption: cell("Caption"),
            },
        };
        let images = ImageMap::new();
        let scene = layout(&[block], &images, false).unwrap();
        assert!(scene.pages.len() > 1);
        for page in &scene.pages {
            assert!(
                page.items
                    .iter()
                    .any(|item| matches!(item,Primitive::Text{text,..} if text=="Merged"))
            );
            assert!(
                page.items
                    .iter()
                    .any(|item| matches!(item,Primitive::Text{text,..} if text=="Second A"))
            );
        }
        let widths: Vec<f32> = scene.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                Primitive::Rect {
                    width,
                    fill,
                    stroke: Some(_),
                    ..
                } if *fill == [246, 248, 250] => Some(*width),
                _ => None,
            })
            .take(2)
            .collect();
        assert_eq!(widths.len(), 2);
        assert!(
            widths[0] > widths[1],
            "the first cell spans two physical columns"
        );
        assert!((widths.iter().sum::<f32>() - (WIDTH - 2.0 * MARGIN)).abs() < 0.01);
        let caption_y = scene.pages[0]
            .items
            .iter()
            .find_map(|item| match item {
                Primitive::Text { text, baseline, .. } if text == "Caption" => Some(*baseline),
                _ => None,
            })
            .unwrap();
        let merged_y = scene.pages[0]
            .items
            .iter()
            .find_map(|item| match item {
                Primitive::Text { text, baseline, .. } if text == "Merged" => Some(*baseline),
                _ => None,
            })
            .unwrap();
        assert!(caption_y < merged_y);
    }
    #[test]
    fn empty_task_items_keep_a_visible_checkbox_and_data_sources_stay_short() {
        let images = ImageMap::new();
        let blocks = vec![Block::List {
            start: None,
            items: vec![crate::document::ListItem {
                checked: Some(false),
                blocks: vec![],
            }],
        }];
        let scene = layout(&blocks, &images, true).unwrap();
        assert!(scene.pages[0].items.iter().any(
            |item| matches!(item,Primitive::Rect{width,height,..}if *width==9.0&&*height==9.0)
        ));
        let source = format!("data:image/png;base64,{}", "A".repeat(100_000));
        let scene = layout(
            &[Block::Paragraph(vec![Inline::Image {
                source,
                alt: "broken".into(),
                title: String::new(),
            }])],
            &images,
            true,
        )
        .unwrap();
        assert!(scene.pages[0].height < 300.0);
    }
    #[test]
    fn table_headers_repeat_across_pages() {
        let mut md = "| Header | 值 |\n|---|---|\n".to_string();
        for i in 0..100 {
            md.push_str(&format!("| Row {i} | 内容 |\n"));
        }
        let images = ImageMap::new();
        let scene = layout(&parse(&md), &images, false).unwrap();
        assert!(scene.pages.len() > 1);
        for page in &scene.pages {
            assert!(
                page.items
                    .iter()
                    .any(|item| matches!(item,Primitive::Text{text,..} if text=="Header"))
            );
        }
    }
}
