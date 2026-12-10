//! Flexmark-compatible table structure for the original md2other defaults.
//!
//! Standard GFM omits colspan, multiple header rows, captions and excess cells.
//! Detect tables only inside real Markdown paragraphs (never fenced/indented
//! code or raw HTML), then let the shared inline reader parse every cell.
use crate::document::{Alignment, Block, Inline, TableMeta};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::collections::BTreeMap;
use std::ops::Range;

#[derive(Debug)]
struct SourceLine<'a> {
    text: &'a str,
    content_start: usize,
    end: usize,
    prefix: &'a str,
}

#[derive(Debug)]
struct RawRow<'a> {
    cells: Vec<&'a str>,
    spans: Vec<usize>,
}

struct ParsedTable<'a> {
    alignment: Vec<Alignment>,
    rows: Vec<RawRow<'a>>,
    header_rows: usize,
    caption: Option<&'a str>,
    consumed_lines: usize,
}

/// Replace each whole table with one unambiguous paragraph marker. Prefixes
/// remain in place so the final parser retains list/blockquote ownership.
pub(crate) fn preprocess(
    markdown: &str,
    mut inline: impl FnMut(&str) -> Vec<Inline>,
) -> (String, BTreeMap<String, Block>) {
    let mut marker_prefix = "MDGOEXTTABLE".to_owned();
    while markdown.contains(&marker_prefix) {
        marker_prefix.push('X');
    }
    let mut paragraphs = Vec::new();
    let mut quotes = 0usize;
    let mut paragraph = None;
    let options = Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    for (event, range) in Parser::new_ext(markdown, options).into_offset_iter() {
        match event {
            Event::Start(Tag::BlockQuote(_)) => quotes += 1,
            Event::End(TagEnd::BlockQuote(_)) => quotes = quotes.saturating_sub(1),
            Event::Start(Tag::Paragraph) => paragraph = Some((range.start, quotes)),
            Event::End(TagEnd::Paragraph) => {
                if let Some((start, quote_depth)) = paragraph.take() {
                    paragraphs.push((start..range.end, quote_depth));
                }
            }
            _ => {}
        }
    }
    let mut tables = BTreeMap::new();
    let mut replacements = Vec::new();
    for (range, quote_depth) in paragraphs {
        let lines = source_lines(markdown, range, quote_depth);
        let Some(table) = parse_table(&lines) else {
            continue;
        };
        let marker = format!("{marker_prefix}{}", tables.len());
        let first = &lines[0];
        let last = &lines[table.consumed_lines - 1];
        // In a tight list the first prefix can contain "- " or "12. ".
        // A following blank line uses indentation, not a new list marker.
        let continuation = continuation_prefix(first.prefix);
        let replacement = format!("{marker}\n{continuation}\n");
        replacements.push((first.content_start..last.end, replacement));

        let mut parsed_rows = Vec::new();
        let mut spans = Vec::new();
        for row in table.rows {
            parsed_rows.push(row.cells.into_iter().map(&mut inline).collect::<Vec<_>>());
            spans.push(row.spans);
        }
        let header = if table.header_rows > 0 {
            parsed_rows.remove(0)
        } else {
            spans.insert(0, Vec::new());
            Vec::new()
        };
        let caption = table.caption.map(&mut inline).unwrap_or_default();
        tables.insert(
            marker,
            Block::Table {
                alignments: table.alignment,
                header,
                rows: parsed_rows,
                meta: TableMeta {
                    header_rows: table.header_rows,
                    spans,
                    caption,
                },
            },
        );
    }
    if replacements.is_empty() {
        return (markdown.to_owned(), tables);
    }
    let mut protected = String::with_capacity(markdown.len());
    let mut offset = 0;
    for (range, replacement) in replacements {
        // Paragraph source ranges never overlap.
        protected.push_str(&markdown[offset..range.start]);
        protected.push_str(&replacement);
        offset = range.end;
    }
    protected.push_str(&markdown[offset..]);
    (protected, tables)
}

fn continuation_prefix(prefix: &str) -> String {
    prefix
        .chars()
        .map(|c| {
            if c == '>' || c.is_whitespace() {
                c
            } else {
                ' '
            }
        })
        .collect()
}

fn source_lines(markdown: &str, range: Range<usize>, quote_depth: usize) -> Vec<SourceLine<'_>> {
    let mut lines = Vec::new();
    let mut offset = range.start;
    for (number, raw) in markdown[range.clone()].split_inclusive('\n').enumerate() {
        let start = offset;
        offset += raw.len();
        let without_eol = raw.trim_end_matches(['\r', '\n']);
        let mut trimmed = without_eol;
        if number > 0 {
            // The first paragraph offset already lies after its container
            // markers; later physical lines still contain them.
            for _ in 0..quote_depth {
                let candidate = trimmed.trim_start_matches([' ', '\t']);
                if let Some(tail) = candidate.strip_prefix('>') {
                    trimmed = tail
                        .strip_prefix(' ')
                        .or_else(|| tail.strip_prefix('\t'))
                        .unwrap_or(tail);
                } else {
                    break; // lazy blockquote continuation
                }
            }
        }
        trimmed = trimmed.trim_start_matches([' ', '\t']);
        let content_start = start + without_eol.len() - trimmed.len();
        let line_start = markdown[..content_start].rfind('\n').map_or(0, |i| i + 1);
        lines.push(SourceLine {
            text: trimmed.trim_end_matches([' ', '\t']),
            content_start,
            end: offset,
            prefix: &markdown[line_start..content_start],
        });
    }
    lines
}

fn parse_table<'a>(lines: &[SourceLine<'a>]) -> Option<ParsedTable<'a>> {
    // Flexmark's paragraph preprocessor requires every leading header line to
    // contain a real column delimiter. A preceding ordinary paragraph cannot
    // silently become the first header row.
    let mut rows = Vec::new();
    let mut separator = None;
    let mut caption = None;
    let mut consumed = 0;
    for (number, line) in lines.iter().enumerate() {
        if let Some(row) = split_row(line.text) {
            if separator.is_none() {
                if let Some(alignment) = separator_alignment(&row) {
                    separator = Some((rows.len(), alignment));
                    consumed = number + 1;
                    continue;
                }
            }
            rows.push(row);
            consumed = number + 1;
        } else {
            if separator.is_none() {
                return None;
            }
            // A caption is the immediately following non-pipe paragraph line.
            // A blank line starts another paragraph and never reaches here.
            if !line.text.contains('|') && line.text.starts_with('[') && line.text.ends_with(']') {
                caption = Some(&line.text[1..line.text.len() - 1]);
                consumed = number + 1;
            }
            break;
        }
    }
    let (header_rows, alignment) = separator?;
    Some(ParsedTable {
        alignment,
        rows,
        header_rows,
        caption,
        consumed_lines: consumed,
    })
}

fn separator_alignment(row: &RawRow<'_>) -> Option<Vec<Alignment>> {
    if row.cells.is_empty() || row.spans.iter().any(|span| *span != 1) {
        return None;
    }
    row.cells
        .iter()
        .map(|raw| {
            let text = raw.trim();
            let left = text.starts_with(':');
            let right = text.ends_with(':');
            let dashes = text.strip_prefix(':').unwrap_or(text);
            let dashes = dashes.strip_suffix(':').unwrap_or(dashes);
            if dashes.len() < 3 || !dashes.bytes().all(|b| b == b'-') {
                return None;
            }
            Some(match (left, right) {
                (true, true) => Alignment::Center,
                (true, false) => Alignment::Left,
                (false, true) => Alignment::Right,
                (false, false) => Alignment::None,
            })
        })
        .collect()
}

/// Find real delimiters after normal inline parsing. A pipe inside code,
/// a link/image or an autolink remains literal, matching Flexmark's
/// custom inline-table separator handling.
fn pipes(row: &str) -> Vec<usize> {
    let prefix = "MDGOTABLEROW ";
    let wrapped = format!("{prefix}{row}");
    let mut protected = Vec::new();
    for (event, range) in
        Parser::new_ext(&wrapped, Options::ENABLE_STRIKETHROUGH).into_offset_iter()
    {
        if matches!(
            event,
            Event::Code(_) | Event::Start(Tag::Link { .. } | Tag::Image { .. })
        ) {
            protected.push(
                range.start.saturating_sub(prefix.len())..range.end.saturating_sub(prefix.len()),
            );
        }
    }
    let bytes = row.as_bytes();
    let mut separators = Vec::new();
    for (index, byte) in bytes.iter().enumerate() {
        if *byte != b'|' || protected.iter().any(|range| range.contains(&index)) {
            continue;
        }
        let escapes = bytes[..index]
            .iter()
            .rev()
            .take_while(|b| **b == b'\\')
            .count();
        if escapes % 2 == 0 {
            separators.push(index);
        }
    }
    separators
}

fn split_row(row: &str) -> Option<RawRow<'_>> {
    let row = row.trim();
    let delimiters = pipes(row);
    if delimiters.is_empty() {
        return None;
    }
    let mut index = usize::from(delimiters[0] == 0);
    let mut start = if index == 1 { 1 } else { 0 };
    let mut cells = Vec::new();
    let mut spans = Vec::new();
    while index < delimiters.len() {
        let closing = delimiters[index];
        let cell = row[start..closing].trim();
        let mut span = 1;
        let mut end = closing;
        index += 1;
        // Only adjacent delimiters form a colspan. "| |" is a real empty cell.
        while index < delimiters.len() && delimiters[index] == end + 1 {
            span += 1;
            end = delimiters[index];
            index += 1;
        }
        cells.push(cell);
        spans.push(span);
        start = end + 1;
    }
    if start < row.len() {
        cells.push(row[start..].trim());
        spans.push(1);
    }
    if cells.is_empty() {
        cells.push("");
        spans.push(1);
    }
    Some(RawRow { cells, spans })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{parse, plain_text};

    fn table(source: &str) -> Block {
        parse(source)
            .into_iter()
            .find(|block| matches!(block, Block::Table { .. }))
            .expect("table")
    }

    #[test]
    fn flexmark_spans_do_not_confuse_whitespace_empty_cells() {
        let Block::Table {
            header, rows, meta, ..
        } = table("| A | B | C |\n|---|---|---|\n| x | | z |\n| wide || end |\n| all |||")
        else {
            unreachable!()
        };
        assert_eq!(header.len(), 3);
        assert_eq!(rows.iter().map(Vec::len).collect::<Vec<_>>(), vec![3, 2, 1]);
        assert_eq!(meta.span(1, 1), 1);
        assert_eq!(meta.span(2, 0), 2);
        assert_eq!(meta.span(3, 0), 3);
        assert_eq!(plain_text(&rows[0][1]), "");
        assert_eq!(plain_text(&rows[1][1]), "end");
    }

    #[test]
    fn preserves_all_header_rows_extra_cells_and_caption_rich_text() {
        let Block::Table {
            header, rows, meta, ..
        } = table(
            "| A | B |\n| C | D |\n|:---|---:|\n| E | F | EXTRA |\n[caption **bold** [site](https://treedeep.cn)]",
        )
        else {
            unreachable!()
        };
        assert_eq!(meta.header_rows, 2);
        assert_eq!(plain_text(&header[0]), "A");
        assert_eq!(plain_text(&rows[0][0]), "C");
        assert_eq!(rows[1].len(), 3);
        assert_eq!(plain_text(&rows[1][2]), "EXTRA");
        assert_eq!(plain_text(&meta.caption), "caption bold site");
        assert!(
            meta.caption
                .iter()
                .any(|item| matches!(item, Inline::Text { style, .. } if style.bold))
        );
        assert!(meta.caption.iter().any(|item| matches!(item, Inline::Text { style, .. } if style.link.as_deref() == Some("https://treedeep.cn"))));
    }

    #[test]
    fn raw_pipes_inside_code_and_escaped_pipes_stay_in_one_cell() {
        let ticks = char::from(96).to_string();
        let source = format!(
            "| A | B |\n|---|---|\n| {ticks}x|y{ticks} | z |\n| a\\|b | q |\n| **u|v** | r |"
        );
        let Block::Table { rows, .. } = table(&source) else {
            unreachable!()
        };
        assert_eq!(rows.iter().map(Vec::len).collect::<Vec<_>>(), vec![2, 2, 3]);
        assert_eq!(plain_text(&rows[0][0]), "x|y");
        assert_eq!(plain_text(&rows[1][0]), "a|b");
        // Original Flexmark splits pipes inside emphasis, unlike code/links.
        assert_eq!(plain_text(&rows[2][0]), "**u");
        assert_eq!(plain_text(&rows[2][1]), "v**");
        assert!(
            rows[0][0]
                .iter()
                .any(|item| matches!(item, Inline::Text { style, .. } if style.code))
        );
    }

    #[test]
    fn link_and_image_pipes_are_literal_but_emphasis_pipes_are_columns() {
        let Block::Table { rows, .. } = table(
            "| A | B |\n|---|---|\n| [u|v](https://treedeep.cn) | end |\n| ![u|v](icon.png) | end |\n| [u](https://treedeep.cn/a|b) | end |\n| <https://treedeep.cn/a|b> | end |\n| *u|v* | end |\n| ~~u|v~~ | end |",
        ) else {
            unreachable!()
        };
        assert_eq!(
            rows.iter().map(Vec::len).collect::<Vec<_>>(),
            vec![2, 2, 2, 2, 3, 3]
        );
        assert_eq!(plain_text(&rows[0][0]), "u|v");
        assert!(
            rows[1][0]
                .iter()
                .any(|item| matches!(item, Inline::Image { alt, .. } if alt == "u|v"))
        );
        assert!(rows[2][0].iter().any(|item| matches!(item, Inline::Text { style, .. } if style.link.as_deref() == Some("https://treedeep.cn/a|b"))));
        assert_eq!(plain_text(&rows[4][0]), "*u");
        assert_eq!(plain_text(&rows[4][1]), "v*");
        assert_eq!(plain_text(&rows[5][0]), "~~u");
        assert_eq!(plain_text(&rows[5][1]), "v~~");
    }

    #[test]
    fn preserves_nested_quote_and_list_ownership_without_touching_code() {
        let doc = parse("> | A | B |\n> | C | D |\n> |---|---|\n> | x ||\n> [caption]");
        let Block::Quote(children) = &doc[0] else {
            panic!("quote")
        };
        let Block::Table { meta, .. } = &children[0] else {
            panic!("nested table")
        };
        assert_eq!(meta.header_rows, 2);
        assert_eq!(plain_text(&meta.caption), "caption");

        let list = parse("- | A | B |\n  |---|---|\n  | x | y |\n\n- after");
        let Block::List { items, .. } = &list[0] else {
            panic!("list")
        };
        assert_eq!(items.len(), 2);
        assert!(
            items[0]
                .blocks
                .iter()
                .any(|b| matches!(b, Block::Table { .. }))
        );
        let fence = char::from(96).to_string().repeat(3);
        let code = parse(&format!(
            "{fence}markdown\n| A | B |\n|---|---|\n| x ||\n{fence}"
        ));
        assert!(matches!(&code[0], Block::Code { text, .. } if text.contains("| x ||")));
        assert!(!code.iter().any(|b| matches!(b, Block::Table { .. })));
    }

    #[test]
    fn zero_headers_missing_cells_and_non_table_paragraphs_match_original() {
        let Block::Table {
            header, rows, meta, ..
        } = table("|---|---|\n| a | b |")
        else {
            unreachable!()
        };
        assert!(header.is_empty());
        assert_eq!(meta.header_rows, 0);
        assert_eq!(meta.spans[0], Vec::<usize>::new());
        assert_eq!(rows.len(), 1);
        let Block::Table { rows, .. } = table("| A | B | C |\n|---|---|---|\n| x | y |") else {
            unreachable!()
        };
        assert_eq!(rows[0].len(), 2);
        let plain = parse("intro\n| A | B |\n|---|---|\n| x | y |");
        assert!(!plain.iter().any(|b| matches!(b, Block::Table { .. })));
    }

    #[test]
    fn caption_ends_table_and_reference_links_keep_document_definitions() {
        let doc = parse(
            "| A | B |\n|---|---|\n| [website][site] | ![icon][image] |\n[caption]\nafter\n\n[site]: https://treedeep.cn \"title\"\n[image]: assets/pixel.png",
        );
        let Block::Table { rows, meta, .. } = &doc[0] else {
            panic!("table")
        };
        assert_eq!(plain_text(&meta.caption), "caption");
        assert!(rows[0][0].iter().any(|item| matches!(item, Inline::Text { style, .. } if style.link.as_deref() == Some("https://treedeep.cn"))));
        assert!(rows[0][1].iter().any(
            |item| matches!(item, Inline::Image { source, .. } if source == "assets/pixel.png")
        ));
        assert!(
            doc.iter()
                .any(|b| matches!(b, Block::Paragraph(items) if plain_text(items) == "after"))
        );
        let blank = parse("| A | B |\n|---|---|\n| x | y |\n\n[caption]");
        let Block::Table { meta, .. } = &blank[0] else {
            panic!("table")
        };
        assert!(meta.caption.is_empty());
    }
}
