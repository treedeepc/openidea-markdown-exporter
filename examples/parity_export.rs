//! Native acceptance exporter. This uses real renderers and real files with an
//! SDK MockHost for resource resolution. It does NOT drive a running OpenIDEA.
//!
//! cargo run --release --example parity_export -- --out /tmp/mdgo-parity
//! cargo run --release --example parity_export -- --source docs/demo.md --out /tmp/mdgo-demo --dpi 300
//! Optional: --root /path/to/project --no-navigation --network-fixture URL=local-file
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{ImageEncoder, ImageReader};
use openidea_plugin::{Error, HttpResponse, mock::MockHost};
use openidea_plugin_cn_treedeep_mdgo::{document, docx, images, renderers};
use percent_encoding::percent_decode_str;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    process,
    time::Instant,
};

struct Options {
    source: Option<PathBuf>,
    out: PathBuf,
    root: Option<PathBuf>,
    dpi: u32,
    navigation: bool,
    fixtures: Vec<(String, PathBuf)>,
}

fn options() -> Result<Options, String> {
    let mut options = Options {
        source: None,
        out: env::temp_dir().join("mdgo-parity"),
        root: None,
        dpi: 150,
        navigation: true,
        fixtures: Vec::new(),
    };
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        let value = |args: &mut std::iter::Skip<env::Args>| {
            args.next().ok_or_else(|| format!("{arg} requires a value"))
        };
        match arg.as_str() {
            "--source" => options.source = Some(PathBuf::from(value(&mut args)?)),
            "--out" => options.out = PathBuf::from(value(&mut args)?),
            "--root" => options.root = Some(PathBuf::from(value(&mut args)?)),
            "--dpi" => {
                options.dpi = value(&mut args)?
                    .parse()
                    .map_err(|_| "DPI must be numeric")?
            }
            "--no-navigation" => options.navigation = false,
            "--network-fixture" => {
                let specification = value(&mut args)?;
                let (url, path) = specification
                    .split_once('=')
                    .ok_or("network fixture must be URL=local-file")?;
                if !(url.starts_with("https://") || url.starts_with("http://")) {
                    return Err("network fixture URL must use HTTP(S)".into());
                }
                options.fixtures.push((url.into(), PathBuf::from(path)));
            }
            "--help" | "-h" => {
                println!(
                    "Native parity exporter (not an IDE UI test)\n\
                  --out DIR [--source FILE.md] [--root PROJECT] [--dpi 72|96|150|200|300]\n\
                  [--no-navigation] [--network-fixture URL=FILE]\n\
                  Without --source, creates a shared feature sample and a multi-page sample.\n\
                  Every supported DPI applies to both the long image and separate pages.\n\
                  Network is always offline: only explicit fixture URLs return local bytes."
                );
                process::exit(0);
            }
            _ => return Err(format!("unknown argument: {arg}")),
        }
    }
    if ![72, 96, 150, 200, 300].contains(&options.dpi) {
        return Err("DPI must be 72, 96, 150, 200 or 300".into());
    }
    Ok(options)
}

fn main() {
    if let Err(error) = run() {
        eprintln!("parity_export: {error}");
        process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut options = options()?;
    fs::create_dir_all(&options.out).map_err(io_error)?;
    options.out = fs::canonicalize(&options.out).map_err(io_error)?;
    let sources = if let Some(path) = &options.source {
        vec![fs::canonicalize(path).map_err(io_error)?]
    } else {
        make_fixtures(&options.out, &mut options.fixtures)?
    };
    let mut reports = Vec::new();
    for source in sources {
        reports.push(export_source(&source, &options)?);
    }
    let metadata = format!(
        "{{\n  \"execution\": \"native Rust renderers + SDK MockHost\",\n  \"running_openidea_tested\": false,\n  \"network\": \"offline fixtures only\",\n  \"dpi\": {},\n  \"long_dpi\": {},\n  \"navigation\": {},\n  \"documents\": [{}]\n}}\n",
        options.dpi,
        options.dpi,
        options.navigation,
        reports.join(",\n")
    );
    let metadata_path = options.out.join("parity-metadata.json");
    fs::write(&metadata_path, metadata).map_err(io_error)?;
    println!("metadata: {}", metadata_path.display());
    Ok(())
}

fn io_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn native_image_path(source: &Path, reference: &str) -> Option<PathBuf> {
    if reference.starts_with("data:")
        || reference.starts_with("https://")
        || reference.starts_with("http://")
    {
        return None;
    }
    let cleaned = reference.split(['?', '#']).next()?;
    let path = if let Some(rest) = cleaned.strip_prefix("file://localhost") {
        rest
    } else if let Some(rest) = cleaned.strip_prefix("file://") {
        if !rest.starts_with('/') {
            return None;
        }
        rest
    } else if let Some(rest) = cleaned.strip_prefix("file:") {
        if !rest.starts_with('/') {
            return None;
        }
        rest
    } else {
        cleaned
    };
    let decoded = percent_decode_str(path).decode_utf8().ok()?;
    let path = Path::new(decoded.as_ref());
    Some(if path.is_absolute() {
        path.to_owned()
    } else {
        source.parent()?.join(path)
    })
}

fn image_references(blocks: &[document::Block]) -> BTreeSet<String> {
    fn runs(items: &[document::Inline], result: &mut BTreeSet<String>) {
        for item in items {
            if let document::Inline::Image { source, .. } = item {
                result.insert(source.clone());
            }
        }
    }
    fn visit(blocks: &[document::Block], result: &mut BTreeSet<String>) {
        for block in blocks {
            match block {
                document::Block::Paragraph(items)
                | document::Block::Heading { content: items, .. } => runs(items, result),
                document::Block::Quote(children) => visit(children, result),
                document::Block::List { items, .. } => {
                    for item in items {
                        visit(&item.blocks, result);
                    }
                }
                document::Block::Table {
                    header, rows, meta, ..
                } => {
                    runs(&meta.caption, result);
                    for cell in header {
                        runs(cell, result);
                    }
                    for row in rows {
                        for cell in row {
                            runs(cell, result);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let mut result = BTreeSet::new();
    visit(blocks, &mut result);
    result
}

fn fixture_capability(url: &str) -> Result<String, String> {
    let (scheme, rest) = url.split_once("://").ok_or("fixture URL has no scheme")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err("fixture URL requires a host without credentials".into());
    }
    let host = if authority.starts_with('[') {
        authority
            .strip_prefix('[')
            .and_then(|v| v.split_once(']'))
            .map(|(h, _)| h)
            .ok_or("invalid IPv6 fixture host")?
    } else {
        authority.split(':').next().unwrap_or("")
    };
    let kind = if scheme == "http" && !["localhost", "127.0.0.1", "::1"].contains(&host) {
        "net.http"
    } else {
        "net"
    };
    Ok(format!("{kind}:{host}"))
}

fn fixture_mime(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "webp" => "image/webp",
        "tif" | "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        _ => "image/png",
    }
}

fn export_source(source: &Path, options: &Options) -> Result<String, String> {
    let start = Instant::now();
    let root = fs::canonicalize(
        options
            .root
            .as_deref()
            .unwrap_or(source.parent().ok_or("source has no directory")?),
    )
    .map_err(io_error)?;
    if !source.starts_with(&root) {
        return Err(format!("source is outside --root: {}", source.display()));
    }
    if fs::metadata(source).map_err(io_error)?.len() > 16 * 1024 * 1024 {
        return Err("source exceeds the host's 16 MiB project read limit".into());
    }
    let markdown = fs::read_to_string(source).map_err(io_error)?;
    let blocks = document::parse(&markdown);
    let mut capabilities = BTreeSet::from(["project.read".to_owned()]);
    let mut remote = BTreeMap::new();
    for (url, path) in &options.fixtures {
        capabilities.insert(fixture_capability(url)?);
        let bytes = fs::read(path).map_err(io_error)?;
        if bytes.len() > 15 * 1024 * 1024 {
            return Err(format!("network fixture is too large: {}", path.display()));
        }
        remote.insert(url.clone(), (fixture_mime(path).to_owned(), bytes));
    }
    let grants: Vec<&str> = capabilities.iter().map(String::as_str).collect();
    let mock = MockHost::install().with_capabilities(&grants);
    mock.set_project_root(Some(root.to_str().ok_or("root is not UTF-8")?));
    mock.add_file(
        source.to_str().ok_or("source path is not UTF-8")?,
        &markdown,
    );
    let mut preload_warnings = Vec::new();
    for reference in image_references(&blocks) {
        let Some(path) = native_image_path(source, &reference) else {
            continue;
        };
        let Ok(real) = fs::canonicalize(&path) else {
            continue;
        };
        // Reading the fixture into the mock still respects the selected root's
        // canonical boundary. Symlinks pointing outside it are never followed.
        if !real.starts_with(&root) {
            preload_warnings.push(format!("native fixture refused outside root: {reference}"));
            continue;
        }
        let metadata = fs::metadata(&real).map_err(io_error)?;
        if !metadata.is_file() || metadata.len() > 16 * 1024 * 1024 {
            preload_warnings.push(format!(
                "native fixture refused non-file or oversized image: {reference}"
            ));
            continue;
        }
        let bytes = fs::read(real).map_err(io_error)?;
        mock.add_file_bytes(path.to_str().ok_or("image path is not UTF-8")?, &bytes);
    }
    mock.on_fetch(move |request| {
        remote
            .get(&request.url)
            .map(|(mime, bytes)| HttpResponse {
                status: 200,
                headers: vec![
                    ("Content-Type".into(), mime.clone()),
                    ("Content-Length".into(), bytes.len().to_string()),
                ],
                body: bytes.clone(),
            })
            .ok_or_else(|| {
                Error::Failed("offline native verification: no fixture for this URL".into())
            })
    });
    let project = mock
        .invocation()
        .project()
        .ok_or("mock project is unavailable")?;
    let resolved =
        images::resolve_images(&project, source.to_str().unwrap(), &blocks, &mut |_, _| {
            true
        });
    if resolved.cancelled {
        return Err("unexpected fixture cancellation".into());
    }
    let mut warnings = preload_warnings;
    warnings.extend(resolved.warnings);
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("document");
    let mut artifacts = Vec::new();

    let pages = renderers::layout(&blocks, &resolved.images, false)?;
    warnings.extend(pages.warnings.clone());
    let expected_pages = pages.pages.len();
    let bytes = renderers::render_pdf(&pages, stem, options.navigation, true)?;
    let pdf = printpdf::lopdf::Document::load_mem(&bytes).map_err(io_error)?;
    let pdf_pages = pdf.get_pages().len();
    if pdf_pages != expected_pages {
        return Err(format!(
            "PDF page count mismatch: {pdf_pages} != {expected_pages}"
        ));
    }
    let pdf_path = options.out.join(format!("{stem}.pdf"));
    fs::write(&pdf_path, &bytes).map_err(io_error)?;
    artifacts.push(format!(
        "{{\"format\":\"pdf\",\"path\":{},\"bytes\":{},\"pages\":{pdf_pages}}}",
        json(&pdf_path.to_string_lossy()),
        bytes.len()
    ));

    for (index, bytes) in renderers::render_png(&pages, options.dpi, true)?
        .into_iter()
        .enumerate()
    {
        let path = options
            .out
            .join(format!("{stem}-page-{:03}-{}.png", index + 1, options.dpi));
        artifacts.push(write_png(&path, &bytes, "png-page")?);
    }
    drop(pages);

    let long = renderers::layout(&blocks, &resolved.images, true)?;
    warnings.extend(long.warnings.clone());
    let long_dpi = options.dpi;
    let long_output = renderers::render_png(&long, long_dpi, false)?;
    if long_output.len() != 1 {
        return Err("long-image export did not return exactly one image".into());
    }
    let long_path = options.out.join(format!("{stem}-long-{long_dpi}.png"));
    artifacts.push(write_png(&long_path, &long_output[0], "png-long")?);
    drop(long_output);
    drop(long);

    let bytes = docx::render(&blocks, &resolved.images, options.navigation)?;
    let checks = check_docx(&bytes)?;
    let word_path = options.out.join(format!("{stem}.docx"));
    fs::write(&word_path, &bytes).map_err(io_error)?;
    artifacts.push(format!(
        "{{\"format\":\"docx\",\"path\":{},\"bytes\":{},\"xml_parts\":{},\"media\":{}}}",
        json(&word_path.to_string_lossy()),
        bytes.len(),
        checks.0,
        checks.1
    ));
    warnings.sort();
    warnings.dedup();
    let image_count = resolved.images.len();
    let elapsed = start.elapsed().as_millis();
    println!(
        "{}: {pdf_pages} PDF pages, {image_count} resolved images, {} warnings, {elapsed} ms",
        source.display(),
        warnings.len()
    );
    Ok(format!(
        "{{\"source\":{},\"project_root\":{},\"elapsed_ms\":{elapsed},\"resolved_images\":{image_count},\"warnings\":[{}],\"artifacts\":[{}]}}",
        json(&source.to_string_lossy()),
        json(&root.to_string_lossy()),
        warnings
            .iter()
            .map(|w| json(w))
            .collect::<Vec<_>>()
            .join(","),
        artifacts.join(",")
    ))
}

fn write_png(path: &Path, bytes: &[u8], kind: &str) -> Result<String, String> {
    // Decode pixels, not just the PNG magic/header, so truncated output fails.
    let decoded = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(io_error)?
        .decode()
        .map_err(io_error)?;
    let (width, height) = (decoded.width(), decoded.height());
    if width == 0 || height == 0 {
        return Err("empty PNG".into());
    }
    drop(decoded);
    fs::write(path, bytes).map_err(io_error)?;
    Ok(format!(
        "{{\"format\":{},\"path\":{},\"bytes\":{},\"width\":{width},\"height\":{height}}}",
        json(kind),
        json(&path.to_string_lossy()),
        bytes.len()
    ))
}

fn check_docx(bytes: &[u8]) -> Result<(usize, usize), String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(io_error)?;
    let names: BTreeSet<String> = archive.file_names().map(str::to_owned).collect();
    for required in [
        "[Content_Types].xml",
        "_rels/.rels",
        "word/document.xml",
        "word/styles.xml",
        "word/_rels/document.xml.rels",
    ] {
        if !names.contains(required) {
            return Err(format!("DOCX missing {required}"));
        }
    }
    let mut xml_parts = 0;
    let mut media = 0;
    for index in 0..archive.len() {
        let mut part = archive.by_index(index).map_err(io_error)?;
        let name = part.name().to_owned();
        if name.starts_with("word/media/") {
            media += 1;
        }
        if name.ends_with(".xml") || name.ends_with(".rels") {
            let mut text = String::new();
            part.read_to_string(&mut text).map_err(io_error)?;
            let document = roxmltree::Document::parse(&text).map_err(|e| format!("{name}: {e}"))?;
            xml_parts += 1;
            if name == "word/_rels/document.xml.rels" {
                let mut ids = BTreeSet::new();
                for relationship in document
                    .root_element()
                    .children()
                    .filter(|n| n.is_element())
                {
                    let id = relationship
                        .attribute("Id")
                        .ok_or("relationship has no Id")?;
                    if !ids.insert(id) {
                        return Err(format!("duplicate DOCX relationship {id}"));
                    }
                    if relationship.attribute("TargetMode") != Some("External") {
                        let target = relationship
                            .attribute("Target")
                            .ok_or("relationship has no Target")?;
                        if !names.contains(&format!("word/{target}")) {
                            return Err(format!("DOCX relationship points to missing {target}"));
                        }
                    }
                }
            }
        }
    }
    Ok((xml_parts, media))
}

fn json(value: &str) -> String {
    let mut output = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            c if c < '\u{20}' => output.push_str(&format!("\\u{:04x}", c as u32)),
            c => output.push(c),
        }
    }
    output.push('"');
    output
}

fn make_fixtures(out: &Path, remote: &mut Vec<(String, PathBuf)>) -> Result<Vec<PathBuf>, String> {
    let directory = out.join("fixtures");
    let assets = directory.join("assets");
    fs::create_dir_all(&assets).map_err(io_error)?;
    let mut pixels = vec![255; 320 * 160 * 4];
    for y in 0..160 {
        for x in 0..320 {
            let color = if x < 20 || x > 300 || y < 15 || y > 145 {
                [236, 241, 246, 255]
            } else if x < 150 && y > 50 {
                [55, 126, 205, 255]
            } else if x >= 170 && y > 85 {
                [65, 159, 115, 255]
            } else {
                [255, 255, 255, 255]
            };
            let offset = (y * 320 + x) * 4;
            pixels[offset..offset + 4].copy_from_slice(&color);
        }
    }
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(&pixels, 320, 160, image::ExtendedColorType::Rgba8)
        .map_err(io_error)?;
    let image_path = assets.join("示例 图+1.png");
    fs::write(&image_path, &png).map_err(io_error)?;
    fs::write(
        assets.join("vector.svg"),
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 320 80'><rect x='5' y='5' width='140' height='70' rx='8' fill='#377ecd'/><circle cx='240' cy='40' r='35' fill='#419f73'/></svg>"
    ).map_err(io_error)?;
    let remote_url = "https://images.example.test/fixture.png";
    remote.push((remote_url.into(), image_path.clone()));
    let fence = char::from(96).to_string().repeat(3);
    let markdown = format!(
        "# Markdown 导出功能对齐样例\n\n\
         中文与 English；**粗体**、*斜体*、***粗斜体***、~~删除线~~、`行内代码`。\n\
         [树深技术](https://treedeep.cn) · https://treedeep.cn · shushen@treedeep.cn\n\
         第一行保留硬换行。  \n第二行包含 & < > 和引号 \" '。\n\n\
         ## 列表、任务与引用\n\
         3. 第三个项目\n\
         \x20\x20\x20- 嵌套无序项目\n\
         \x20\x20\x20\x20\x20- [x] 已完成\n\
         \x20\x20\x20\x20\x20- [ ] 待完成\n\
         4. 第四个项目\n\n\
         > 引用中的 **重点** 与 [链接](https://treedeep.cn)。\n\
         >\n\
         > 1. 引用中列表\n\
         > 2. 第二项\n\n\
         ## 表格和对齐\n\n\
         | 左对齐 | 居中 | 右对齐 | 内容保留 |\n\
         | :--- | :---: | ---: | --- |\n\
         | **加粗** | 中文 | 123.45 | 很长的单元格内容应自动换行并保持表格边框与列的结构完整。 |\n\
         | [超链接](https://treedeep.cn) | *斜体* | 678 | `code` 与 ~~删除~~ |\n\
         | 空 | | 0 | ![单元格图片](assets/%E7%A4%BA%E4%BE%8B%20%E5%9B%BE%2B1.png) |\n\n\
         ## 图片资源\n\n\
         ![项目内中文路径图片](assets/%E7%A4%BA%E4%BE%8B%20%E5%9B%BE%2B1.png \"320 × 160\")\n\n\
         ![数据图片](data:image/png;base64,{})\n\n\
         ![离线网络夹具]({remote_url})\n\n\
         ![SVG保留于Word](assets/vector.svg)\n\n\
         ![缺图应显示占位](assets/missing.png)\n\n\
         ## 代码高亮\n\n\
         {fence}kotlin\n@Serializable\ndata class User(val name: String) {{\n    fun greet() = \"你好 <world>\"\n    // UTF-8 comment 注释\n}}\n{fence}\n\n\
         {fence}json\n{{\"title\": \"中文\", \"enabled\": true, \"count\": 42, \"empty\": null}}\n{fence}\n\n\
         {fence}shell\n# 注释\necho \"$HOME\"\nexport BUILD=42\n{fence}\n\n\
         {fence}java\npublic class Demo {{\n    String text = \"safe & editable\";\n}}\n{fence}\n\n\
         {fence}unknown\n<xml>unknown language keeps every byte</xml>\n{fence}\n\n\
         ### 三级标题\n\n正文包含中文标点，括号（这样），不能漏字。\n\n\
         #### 四级标题\n\n四级正文。\n\n\
         ##### 五级标题\n\n五级正文。\n\n\
         ###### 六级标题\n\n六级正文。\n\n\
         ---\n\n原生 Markdown 分割线。\n\n<hr />\n\n显式 HTML 分割线之后。\n\n\
         <script>alert('raw HTML is visible text');</script>\n",
        STANDARD.encode(&png)
    );
    let main = directory.join("parity.md");
    fs::write(&main, markdown).map_err(io_error)?;
    let mut long = String::from("# 多页与长图完整性样例\n\n");
    for section in 1..=6 {
        long.push_str(&format!("## 第 {section} 节：分页边界\n\n"));
        for paragraph in 1..=8 {
            long.push_str(&format!(
                "章节 {section}，段落 {paragraph}。这段文字用于验证跨页内容完整保留、中文自动换行与段落间距。PDF 和分页 PNG 必须采用同一分页布局，长图连续排版并保留全部内容；末尾标记 END-{section}-{paragraph}。\n\n"
            ));
        }
    }
    long.push_str("## 最后一节\n\n最终内容标记 FINAL-CONTENT-END，不应被裁掉。\n");
    let long_path = directory.join("multipage.md");
    fs::write(&long_path, long).map_err(io_error)?;
    Ok(vec![main, long_path])
}
