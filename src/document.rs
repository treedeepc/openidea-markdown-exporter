//! Lossless Markdown structure shared by PDF, PNG and editable Word.
//! Text formatting, nested containers, cells and image sources stay explicit.
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextStyle {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<String>,
    pub color: Option<[u8; 3]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inline {
    Text {
        text: String,
        style: TextStyle,
    },
    Image {
        source: String,
        alt: String,
        title: String,
    },
    Break,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Alignment {
    #[default]
    None,
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListItem {
    pub checked: Option<bool>,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableMeta {
    /// Total header rows. The first is `header`, the rest begin `rows`.
    pub header_rows: usize,
    /// Colspans for header (index 0), then every entry of `rows`.
    /// A table without a header reserves an empty entry at index 0.
    pub spans: Vec<Vec<usize>>,
    pub caption: Vec<Inline>,
}

impl Default for TableMeta {
    fn default() -> Self {
        Self {
            header_rows: 1,
            spans: Vec::new(),
            caption: Vec::new(),
        }
    }
}

impl TableMeta {
    pub fn span(&self, row: usize, cell: usize) -> usize {
        self.spans
            .get(row)
            .and_then(|cells| cells.get(cell))
            .copied()
            .unwrap_or(1)
            .max(1)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Paragraph(Vec<Inline>),
    Heading {
        level: u8,
        id: String,
        content: Vec<Inline>,
    },
    Code {
        language: String,
        text: String,
    },
    Quote(Vec<Block>),
    List {
        start: Option<u64>,
        items: Vec<ListItem>,
    },
    Table {
        alignments: Vec<Alignment>,
        header: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
        meta: TableMeta,
    },
    Rule {
        explicit: bool,
    },
}

pub fn plain_text(inlines: &[Inline]) -> String {
    inlines
        .iter()
        .map(|item| match item {
            Inline::Text { text, .. } => text.clone(),
            Inline::Image { alt, .. } => alt.clone(),
            Inline::Break => "\n".into(),
        })
        .collect()
}

fn append_text(out: &mut Vec<Inline>, text: &str, style: &TextStyle) {
    if text.is_empty() {
        return;
    }
    if let Some(Inline::Text {
        text: previous,
        style: old,
    }) = out.last_mut()
    {
        if old == style {
            previous.push_str(text);
            return;
        }
    }
    out.push(Inline::Text {
        text: text.to_owned(),
        style: style.clone(),
    });
}

// Match the original Flexmark autolink extension without making links in code
// executable. Explicit Markdown links retain their original destination.
fn append_autolinked(out: &mut Vec<Inline>, text: &str, style: &TextStyle) {
    if style.link.is_some() || style.code {
        append_text(out, text, style);
        return;
    }
    let mut finder = linkify::LinkFinder::new();
    finder.kinds(&[linkify::LinkKind::Url, linkify::LinkKind::Email]);
    let mut offset = 0;
    for link in finder.links(text) {
        append_text(out, &text[offset..link.start()], style);
        let mut linked = style.clone();
        linked.link = Some(match link.kind() {
            linkify::LinkKind::Email => format!("mailto:{}", link.as_str()),
            _ if link.as_str().starts_with("www.") => format!("https://{}", link.as_str()),
            _ => link.as_str().to_owned(),
        });
        append_text(out, link.as_str(), &linked);
        offset = link.end();
    }
    append_text(out, &text[offset..], style);
}

fn is_inline(event: &Event<'_>) -> bool {
    matches!(
        event,
        Event::Text(_)
            | Event::Code(_)
            | Event::InlineHtml(_)
            | Event::SoftBreak
            | Event::HardBreak
            | Event::TaskListMarker(_)
            | Event::FootnoteReference(_)
            | Event::Start(
                Tag::Emphasis
                    | Tag::Strong
                    | Tag::Strikethrough
                    | Tag::Link { .. }
                    | Tag::Image { .. }
            )
    )
}

struct Reader<'a> {
    events: Vec<Event<'a>>,
    index: usize,
    heading_count: usize,
    rules: BTreeSet<String>,
    tables: BTreeMap<String, Block>,
}

impl Reader<'_> {
    fn inlines(
        &mut self,
        end: Option<TagEnd>,
        style: &TextStyle,
        checked: &mut Option<bool>,
    ) -> Vec<Inline> {
        let mut out = Vec::new();
        while self.index < self.events.len() {
            let event = self.events[self.index].clone();
            if let Event::End(tag) = event {
                if Some(tag) == end {
                    self.index += 1;
                }
                break;
            }
            if !is_inline(&event) {
                break;
            }
            self.index += 1;
            match event {
                Event::Text(text) => append_autolinked(&mut out, &text, style),
                Event::Code(text) => {
                    let mut code = style.clone();
                    code.code = true;
                    append_text(&mut out, &text, &code);
                }
                Event::InlineHtml(text) => append_text(&mut out, &text, style),
                Event::SoftBreak => append_text(&mut out, " ", style),
                Event::HardBreak => out.push(Inline::Break),
                Event::TaskListMarker(value) => *checked = Some(value),
                Event::FootnoteReference(value) => {
                    append_text(&mut out, &format!("[{value}]"), style)
                }
                Event::Start(Tag::Image {
                    dest_url, title, ..
                }) => {
                    let alt = self.inlines(Some(TagEnd::Image), &TextStyle::default(), checked);
                    out.push(Inline::Image {
                        source: dest_url.into_string(),
                        alt: plain_text(&alt),
                        title: title.into_string(),
                    });
                }
                Event::Start(
                    tag @ (Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. }),
                ) => {
                    let mut nested = style.clone();
                    match &tag {
                        Tag::Strong => nested.bold = true,
                        Tag::Emphasis => nested.italic = true,
                        Tag::Strikethrough => nested.strike = true,
                        Tag::Link { dest_url, .. } => nested.link = Some(dest_url.to_string()),
                        _ => {}
                    }
                    let inner = self.inlines(Some(tag.to_end()), &nested, checked);
                    out.extend(inner);
                }
                _ => {}
            }
        }
        out
    }

    fn table_row(&mut self, end: TagEnd) -> Vec<Vec<Inline>> {
        let mut cells = Vec::new();
        while self.index < self.events.len() {
            match self.events[self.index].clone() {
                Event::End(tag) if tag == end => {
                    self.index += 1;
                    break;
                }
                Event::Start(Tag::TableCell) => {
                    self.index += 1;
                    cells.push(self.inlines(
                        Some(TagEnd::TableCell),
                        &TextStyle::default(),
                        &mut None,
                    ));
                }
                _ => {
                    self.index += 1;
                }
            }
        }
        cells
    }

    fn blocks(&mut self, end: Option<TagEnd>) -> (Vec<Block>, Option<bool>) {
        let mut blocks = Vec::new();
        let mut checked = None;
        while self.index < self.events.len() {
            let event = self.events[self.index].clone();
            if let Event::End(tag) = event {
                self.index += 1;
                if Some(tag) == end {
                    break;
                }
                continue;
            }
            match event {
                Event::Start(Tag::Paragraph) => {
                    self.index += 1;
                    let content =
                        self.inlines(Some(TagEnd::Paragraph), &TextStyle::default(), &mut checked);
                    let text = plain_text(&content);
                    if let Some(table) = self.tables.remove(&text) {
                        blocks.push(table);
                    } else if self.rules.contains(&text) {
                        blocks.push(Block::Rule { explicit: true });
                    } else {
                        blocks.push(Block::Paragraph(content));
                    }
                }
                Event::Start(Tag::Heading { level, .. }) => {
                    self.index += 1;
                    let content = self.inlines(
                        Some(TagEnd::Heading(level)),
                        &TextStyle::default(),
                        &mut checked,
                    );
                    self.heading_count += 1;
                    blocks.push(Block::Heading {
                        level: match level {
                            HeadingLevel::H1 => 1,
                            HeadingLevel::H2 => 2,
                            HeadingLevel::H3 => 3,
                            HeadingLevel::H4 => 4,
                            HeadingLevel::H5 => 5,
                            HeadingLevel::H6 => 6,
                        },
                        id: format!("md2other-heading-{}", self.heading_count),
                        content,
                    });
                }
                Event::Start(Tag::CodeBlock(kind)) => {
                    let language = match kind {
                        CodeBlockKind::Fenced(info) => {
                            info.split_whitespace().next().unwrap_or("").to_owned()
                        }
                        CodeBlockKind::Indented => String::new(),
                    };
                    self.index += 1;
                    let mut text = String::new();
                    while self.index < self.events.len() {
                        let e = self.events[self.index].clone();
                        self.index += 1;
                        match e {
                            Event::End(TagEnd::CodeBlock) => break,
                            Event::Text(s) | Event::Code(s) => text.push_str(&s),
                            Event::SoftBreak | Event::HardBreak => text.push('\n'),
                            _ => {}
                        }
                    }
                    blocks.push(Block::Code { language, text });
                }
                Event::Start(Tag::BlockQuote(kind)) => {
                    self.index += 1;
                    let (nested, _) = self.blocks(Some(TagEnd::BlockQuote(kind)));
                    blocks.push(Block::Quote(nested));
                }
                Event::Start(Tag::List(start)) => {
                    self.index += 1;
                    let mut items = Vec::new();
                    while self.index < self.events.len() {
                        match self.events[self.index].clone() {
                            Event::Start(Tag::Item) => {
                                self.index += 1;
                                let (blocks, checked) = self.blocks(Some(TagEnd::Item));
                                items.push(ListItem { checked, blocks });
                            }
                            Event::End(TagEnd::List(_)) => {
                                self.index += 1;
                                break;
                            }
                            _ => {
                                self.index += 1;
                            }
                        }
                    }
                    blocks.push(Block::List { start, items });
                }
                Event::Start(Tag::Table(alignments)) => {
                    self.index += 1;
                    let mut header = Vec::new();
                    let mut rows = Vec::new();
                    while self.index < self.events.len() {
                        match self.events[self.index].clone() {
                            Event::Start(Tag::TableHead) => {
                                self.index += 1;
                                header = self.table_row(TagEnd::TableHead);
                            }
                            Event::Start(Tag::TableRow) => {
                                self.index += 1;
                                rows.push(self.table_row(TagEnd::TableRow));
                            }
                            Event::End(TagEnd::Table) => {
                                self.index += 1;
                                break;
                            }
                            _ => {
                                self.index += 1;
                            }
                        }
                    }
                    blocks.push(Block::Table {
                        alignments: alignments
                            .into_iter()
                            .map(|a| match a {
                                pulldown_cmark::Alignment::None => Alignment::None,
                                pulldown_cmark::Alignment::Left => Alignment::Left,
                                pulldown_cmark::Alignment::Center => Alignment::Center,
                                pulldown_cmark::Alignment::Right => Alignment::Right,
                            })
                            .collect(),
                        header,
                        rows,
                        meta: TableMeta::default(),
                    });
                }
                Event::Rule => {
                    self.index += 1;
                    blocks.push(Block::Rule { explicit: false });
                }
                Event::Html(text) => {
                    self.index += 1;
                    // As in md2other, raw HTML is text, never live HTML/script.
                    blocks.push(Block::Paragraph(vec![Inline::Text {
                        text: text.into_string(),
                        style: TextStyle::default(),
                    }]));
                }
                _ if is_inline(&event) => {
                    let content = self.inlines(None, &TextStyle::default(), &mut checked);
                    let text = plain_text(&content);
                    if let Some(table) = self.tables.remove(&text) {
                        blocks.push(table);
                    } else if !content.is_empty() {
                        blocks.push(Block::Paragraph(content));
                    }
                }
                _ => {
                    self.index += 1;
                }
            }
        }
        (blocks, checked)
    }
}

// Only a standalone HTML horizontal rule is permitted as a structural HTML
// exception. Fenced/indented code stays byte-for-byte code.
fn protect_rules(markdown: &str) -> (String, BTreeSet<String>) {
    let mut prefix = "MDGOEXPLICITHR".to_owned();
    while markdown.contains(&prefix) {
        prefix.push('X');
    }
    // The Markdown parser knows fenced code inside list/quote containers too.
    // Use its original-source ranges so an HTML-looking code line stays code.
    let mut code_ranges = Vec::new();
    let mut code_start = None;
    for (event, range) in Parser::new(markdown).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(_)) => code_start = Some(range.start),
            Event::End(TagEnd::CodeBlock) => {
                if let Some(start) = code_start.take() {
                    code_ranges.push(start..range.end);
                }
            }
            _ => {}
        }
    }
    let mut rules = BTreeSet::new();
    let mut out = String::with_capacity(markdown.len());
    let mut offset = 0;
    for (index, line) in markdown.split_inclusive('\n').enumerate() {
        let line_start = offset;
        offset += line.len();
        if code_ranges
            .iter()
            .any(|r| line_start < r.end && offset > r.start)
        {
            out.push_str(line);
            continue;
        }
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        let lower = trimmed.trim_end().to_ascii_lowercase();
        let is_hr = lower.starts_with("<hr")
            && lower.ends_with('>')
            && lower[3..]
                .chars()
                .next()
                .is_some_and(|c| c == '>' || c == '/' || c.is_whitespace())
            && !lower[1..lower.len() - 1].contains(['<', '>']);
        if indent < 4 && is_hr {
            let marker = format!("{prefix}{index}");
            rules.insert(marker.clone());
            out.push_str(&format!("\n{marker}\n\n"));
        } else {
            out.push_str(line);
        }
    }
    (out, rules)
}

fn inline_fragment(markdown: &str, references: &pulldown_cmark::RefDefs<'_>) -> Vec<Inline> {
    // Prefixing a plain token forces inline parsing even when a cell begins
    // with "#", "-" or HTML. Remove only that token from the first text run.
    const PREFIX: &str = "MDGOCELLTOKEN ";
    let wrapped = format!("{PREFIX}{markdown}");
    let lookup = |broken: pulldown_cmark::BrokenLink<'_>| {
        references.get(&broken.reference).map(|definition| {
            (
                definition.dest.to_string().into(),
                definition.title.as_deref().unwrap_or("").to_owned().into(),
            )
        })
    };
    let events: Vec<_> = Parser::new_with_broken_link_callback(
        &wrapped,
        Options::ENABLE_STRIKETHROUGH,
        Some(lookup),
    )
    .collect();
    let index = events
        .iter()
        .position(|event| matches!(event, Event::Start(Tag::Paragraph)))
        .map_or(0, |index| index + 1);
    let mut reader = Reader {
        events,
        index,
        heading_count: 0,
        rules: BTreeSet::new(),
        tables: BTreeMap::new(),
    };
    let mut content = reader.inlines(Some(TagEnd::Paragraph), &TextStyle::default(), &mut None);
    if let Some(Inline::Text { text, .. }) = content.first_mut() {
        if let Some(rest) = text.strip_prefix(PREFIX.trim_end()) {
            *text = rest.strip_prefix(' ').unwrap_or(rest).to_owned();
        }
    }
    content.retain(|item| !matches!(item, Inline::Text { text, .. } if text.is_empty()));
    content
}

pub fn parse(markdown: &str) -> Vec<Block> {
    let options = Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    let reference_parser = Parser::new_ext(markdown, options);
    let references = reference_parser.reference_definitions();
    let (protected, rules) = protect_rules(markdown);
    let (protected, tables) =
        crate::tables::preprocess(&protected, |cell| inline_fragment(cell, &references));
    let mut reader = Reader {
        events: Parser::new_ext(&protected, options).collect(),
        index: 0,
        heading_count: 0,
        rules,
        tables,
    };
    reader.blocks(None).0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_nested_inline_formats_links_and_hard_breaks() {
        let blocks = parse(
            "**粗体 *粗斜体* [链接](https://treedeep.cn)** ~~删除~~ \u{60}code\u{60}  \nnext",
        );
        let Block::Paragraph(runs) = &blocks[0] else {
            panic!("paragraph");
        };
        assert!(runs.iter().any(|r| matches!(r, Inline::Text{text,style} if text=="粗斜体" && style.bold && style.italic)));
        assert!(runs.iter().any(|r| matches!(r, Inline::Text{style,..} if style.bold && style.link.as_deref()==Some("https://treedeep.cn"))));
        assert!(
            runs.iter()
                .any(|r| matches!(r, Inline::Text{style,..} if style.strike))
        );
        assert!(
            runs.iter()
                .any(|r| matches!(r, Inline::Text{style,..} if style.code))
        );
        assert!(runs.contains(&Inline::Break));
    }
    #[test]
    fn nested_lists_tasks_and_quotes_are_containers() {
        let doc = parse("3. first\n   - [x] done\n     > quote\n4. second");
        let Block::List { start, items } = &doc[0] else {
            panic!("list")
        };
        assert_eq!(*start, Some(3));
        assert_eq!(items.len(), 2);
        let Block::List { items: nested, .. } = &items[0].blocks[1] else {
            panic!("nested")
        };
        assert_eq!(nested[0].checked, Some(true));
        assert!(
            nested[0]
                .blocks
                .iter()
                .any(|b| matches!(b, Block::Quote(_)))
        );
    }
    #[test]
    fn tables_keep_cells_alignment_and_styles() {
        let doc = parse(
            "| 左 | 中 | 右 |\n|:---|:---:|---:|\n| **甲** | [乙](https://treedeep.cn) | 3 |",
        );
        let Block::Table {
            alignments,
            header,
            rows,
            ..
        } = &doc[0]
        else {
            panic!("table")
        };
        assert_eq!(
            alignments,
            &[Alignment::Left, Alignment::Center, Alignment::Right]
        );
        assert_eq!(header.len(), 3);
        assert_eq!(rows[0].len(), 3);
        assert!(matches!(&rows[0][0][0],Inline::Text{style,..} if style.bold));
    }
    #[test]
    fn image_sources_and_alt_are_not_flattened() {
        let doc = parse("前 ![中文图片](images/a%20b.png \"标题\") 后");
        let Block::Paragraph(runs) = &doc[0] else {
            panic!("paragraph")
        };
        assert!(runs.contains(&Inline::Image {
            source: "images/a%20b.png".into(),
            alt: "中文图片".into(),
            title: "标题".into()
        }));
    }
    #[test]
    fn raw_html_is_text_and_explicit_hr_ignores_code() {
        let fence = "\u{60}\u{60}\u{60}";
        let doc = parse(&format!(
            "<hr class=\"x\"/>\n\n---\n\n{fence}html\n<hr>\n---\n{fence}\n\n<script>bad</script>"
        ));
        assert_eq!(
            doc.iter()
                .filter(|b| matches!(b, Block::Rule { .. }))
                .count(),
            2
        );
        assert!(doc.iter().any(
            |b| matches!(b,Block::Code{text,..} if text.contains("<hr>")&&text.contains("---"))
        ));
        assert!(
            doc.iter()
                .any(|b| matches!(b,Block::Paragraph(r) if plain_text(r).contains("<script>")))
        );
    }
    #[test]
    fn autolinks_and_email_survive_without_linking_code() {
        let doc = parse("https://treedeep.cn shushen@treedeep.cn \u{60}https://example.com\u{60}");
        let Block::Paragraph(runs) = &doc[0] else {
            panic!("paragraph")
        };
        assert!(runs.iter().any(|r|matches!(r,Inline::Text{style,..} if style.link.as_deref()==Some("mailto:shushen@treedeep.cn"))));
        assert!(
            runs.iter()
                .any(|r| matches!(r,Inline::Text{style,..} if style.code&&style.link.is_none()))
        );
    }
    #[test]
    fn empty_document_is_empty() {
        assert!(parse("").is_empty());
    }
}
