//! Shared rich Markdown rendering for PDF and PNG, plus offline HTML.
mod fonts;
mod layout;
mod pdf;
mod raster;
pub(crate) mod watermark;
use base64::{Engine, engine::general_purpose::STANDARD};
pub use layout::{Layout, layout};
pub use pdf::render_pdf;
use pulldown_cmark::{CowStr, Event, Options, Parser, Tag, html};
pub use raster::render_png;
const MAX_OUTPUT: usize = 32 * 1024 * 1024;
fn enforce_size(bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    if bytes.len() > MAX_OUTPUT {
        Err("单个导出文件超过插件的 32 MiB 保护上限，请拆分文档或降低图片大小".into())
    } else {
        Ok(bytes)
    }
}

const CSS: &str = r#"
:root{color-scheme:light}*{box-sizing:border-box}
body{font:16px/1.65 -apple-system,BlinkMacSystemFont,"Noto Sans SC","Microsoft YaHei",sans-serif;color:#252e3a;background:#fff;
max-width:920px;margin:0 auto;padding:40px 50px}
h1,h2,h3,h4,h5,h6{line-height:1.35;color:#173e66;break-after:avoid}
h1{font-size:2em;border-bottom:1px solid #dbe3ea;padding-bottom:.35em}
h2{font-size:1.6em;border-bottom:1px solid #e7edf1;padding-bottom:.25em}
blockquote{margin:1em 0;padding:.1em 1em;border-left:4px solid #7c9bb6;background:#f4f8fa}
pre,code{font-family:ui-monospace,SFMono-Regular,Consolas,monospace}
pre{background:#f3f6fa;border:1px solid #dfe7ee;border-radius:6px;padding:1em;overflow:auto;white-space:pre-wrap}
code{background:#f3f6fa;padding:.1em .25em}pre code{padding:0}
table{border-collapse:collapse;width:100%;margin:1em 0}
th,td{border:1px solid #cbd5dd;padding:.55em .8em;text-align:left}
th{background:#e9f0f5}tr:nth-child(even){background:#f9fbfc}
img{max-width:100%;height:auto}a{color:#2364a3}hr{border:0;border-top:1px solid #d2dce4;margin:2em 0}
@page{size:A4;margin:20mm}@media print{body{max-width:none;padding:0}pre,blockquote,table{break-inside:avoid}}
"#;

/// HTML is self-contained for supported local images. Remote images are
/// replaced by an inert placeholder; no implicit HTTP request is made.
/// The resolver only gets paths from the Markdown AST, not arbitrary HTML.
pub fn render_html<F>(markdown: &str, mut resolve_image: F) -> (String, Vec<String>)
where
    F: FnMut(&str) -> Option<(String, Vec<u8>)>,
{
    let mut warnings = Vec::new();
    let parser = Parser::new_ext(
        markdown,
        Options::ENABLE_TABLES
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_FOOTNOTES,
    );
    let events = parser.map(|event| match event {
        Event::Html(raw) | Event::InlineHtml(raw) => Event::Text(raw),
        Event::Start(Tag::Image {
            link_type,
            dest_url,
            title,
            id,
        }) => {
            let original = dest_url.to_string();
            let dest = if original.starts_with("data:image/") {
                original.clone()
            } else if let Some((mime, bytes)) = resolve_image(&original) {
                if bytes.len() > 2_000_000 {
                    warnings.push(format!("图片过大，未嵌入: {original}"));
                    placeholder_image()
                } else {
                    format!("data:{mime};base64,{}", STANDARD.encode(bytes))
                }
            } else {
                warnings.push(format!("图片未找到或不支持离线加载: {original}"));
                placeholder_image()
            };
            Event::Start(Tag::Image {
                link_type,
                dest_url: CowStr::Boxed(dest.into_boxed_str()),
                title,
                id,
            })
        }
        other => other,
    });
    let mut body = String::new();
    html::push_html(&mut body, events);
    let full = format!(
        "<!DOCTYPE html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<style>{CSS}</style></head><body><article>{body}</article></body></html>"
    );
    (full, warnings)
}

fn placeholder_image() -> String {
    let svg = "<svg xmlns='http://www.w3.org/2000/svg' width='400' height='40'><rect width='400' height='40' fill='#eef2f6'/><text x='10' y='26' fill='#526071' font-size='14'>Image unavailable</text></svg>";
    format!(
        "data:image/svg+xml;base64,{}",
        STANDARD.encode(svg.as_bytes())
    )
}
