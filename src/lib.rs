//! Markdown Exporter for OpenIDEA 1.22+ (Rust / WASI Preview 2).
//! Pick a direct format action; save beside the source Markdown.
//! There are no free-text format pickers or save-file dialogs.

pub mod document;
pub mod docx;
pub mod highlight;
pub mod images;
mod mcp;
pub mod renderers;
pub mod tables;
mod writer;

use renderers::watermark;
use std::path::{Path, PathBuf};

use openidea_plugin::{
    Context, Error, Invocation, LogLevel, NotificationLevel, Plugin, Project, host, register_plugin,
};

#[derive(Default)]
pub struct Main {
    project_write_granted: bool,
    mcp_root_isolated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExportFormat {
    Pdf,
    PngLong,
    PngPages,
    Docx,
    Html,
}

impl ExportFormat {
    fn from_command(command: &str) -> Option<Self> {
        match command {
            "export-pdf" => Some(Self::Pdf),
            "export-png" => Some(Self::PngLong),
            "export-png-pages" => Some(Self::PngPages),
            "export-docx" => Some(Self::Docx),
            "export-html" => Some(Self::Html),
            _ if command
                .strip_prefix("export-png-pages-")
                .and_then(|v| v.parse::<u32>().ok())
                .is_some_and(valid_dpi) =>
            {
                Some(Self::PngPages)
            }
            _ if command
                .strip_prefix("export-png-")
                .and_then(|v| v.parse::<u32>().ok())
                .is_some_and(valid_dpi) =>
            {
                Some(Self::PngLong)
            }
            _ => None,
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::PngLong | Self::PngPages => "png",
            Self::Docx => "docx",
            Self::Html => "html",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Pdf => "PDF",
            Self::PngLong => "PNG 长图",
            Self::PngPages => "PNG 分页",
            Self::Docx => "Word (DOCX)",
            Self::Html => "HTML",
        }
    }
}

fn valid_dpi(dpi: u32) -> bool {
    [72, 96, 150, 200, 300].contains(&dpi)
}

fn command_dpi(command: &str) -> u32 {
    command
        .rsplit_once('-')
        .and_then(|(_, v)| v.parse::<u32>().ok())
        .filter(|v| valid_dpi(*v))
        .or_else(|| {
            host::setting_string("pngDpi")
                .and_then(|v| v.parse::<u32>().ok())
                .filter(|v| valid_dpi(*v))
        })
        .unwrap_or(150)
}

fn portable_absolute(path: &str) -> bool {
    Path::new(path).is_absolute()
        || (path.len() >= 3
            && path.as_bytes()[0].is_ascii_alphabetic()
            && path.as_bytes()[1] == b':'
            && path.as_bytes()[2] == b'/')
}

fn is_markdown(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|v| v.to_str())
        .is_some_and(|v| v.eq_ignore_ascii_case("md") || v.eq_ignore_ascii_case("markdown"))
}

fn choose_source(ctx: &Invocation, arg: Option<&str>) -> Result<String, Error> {
    let selected = ctx.selected_paths();
    if selected.len() > 1 {
        return Err(Error::Invalid("请只选择一个 Markdown 文件".into()));
    }
    if let Some(path) = selected.into_iter().next() {
        if !is_markdown(&path) {
            return Err(Error::Invalid(
                "选中的不是 Markdown 文件（.md/.markdown）".into(),
            ));
        }
        return Ok(path);
    }
    // 文件树、页签或命令参数明确指定的文件优先；无效目标不能退回另一个活动文件。
    if let Some(path) = arg {
        if !is_markdown(path) {
            return Err(Error::Invalid(
                "指定的不是 Markdown 文件（.md/.markdown）".into(),
            ));
        }
        return Ok(path.to_owned());
    }
    // 正文右键不传文件参数或 selected_paths，只有此时才使用当前编辑器。
    if let Some(editor) = ctx.editor() {
        let path = editor.path();
        if is_markdown(&path) {
            return Ok(path);
        }
    }
    Err(Error::Invalid("请先打开或选中一个 Markdown 文件".into()))
}

fn load_source(ctx: &Invocation, path: &str) -> Result<String, Error> {
    if let Some(editor) = ctx.editor() {
        if editor.path() == path {
            return Ok(editor.document()?.text);
        }
    }
    ctx.project().ok_or("请先打开一个项目")?.read_file(path)
}

/// The export path is always the same directory and base name as the source.
/// No file chooser; the user selects the format in the native submenu.
fn output_path(source: &str, format: ExportFormat) -> Result<String, Error> {
    let path = Path::new(source);
    if !portable_absolute(source) || !is_markdown(source) {
        return Err(Error::Invalid("Markdown 文件必须位于当前项目中".into()));
    }
    let target = path.with_extension(format.extension());
    target
        .to_str()
        .map(str::to_owned)
        .ok_or_else(|| Error::Invalid("非法文件名".into()))
}

fn page_path(target: &str, index: usize) -> String {
    let path = Path::new(target);
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("export");
    path.with_file_name(format!("{name}-{:03}.png", index + 1))
        .to_string_lossy()
        .into_owned()
}

fn confirm_overwrites(project: &Project, files: &[String]) -> Result<bool, Error> {
    let mut existing = 0usize;
    for path in files {
        if project.exists(path)? {
            existing += 1;
        }
    }
    if existing == 0 {
        return Ok(true);
    }
    host::confirm(
        "覆盖已有的导出文件？",
        &format!("当前 Markdown 目录里已有 {existing} 个同名输出文件。确认覆盖吗？"),
    )
}

fn perform_export(
    ctx: &Invocation,
    arg: Option<&str>,
    format: ExportFormat,
    dpi: u32,
    request: Option<&serde_json::Value>,
) -> Result<Option<String>, Error> {
    let source = match request {
        Some(req) => mcp::path(ctx, &req["path"])?,
        None => choose_source(ctx, arg)?,
    };
    let project = ctx.project().ok_or("请先打开项目再导出")?;
    let target = output_path(&source, format)?;
    let markdown = load_source(ctx, &source)?;
    let defaults = mcp::settings();
    let options = request.unwrap_or(&defaults);
    let mark = if format == ExportFormat::Html {
        None
    } else {
        mcp::mark(
            ctx,
            &defaults["watermark"],
            request
                .map(|r| &r["watermark"])
                .unwrap_or(&serde_json::Value::Null),
        )?
    };

    let task = host::begin_task("导出 Markdown", true);
    task.report(0, Some(3), Some("解析 Markdown"));
    let blocks = document::parse(&markdown);
    if task.is_cancelled() {
        return Ok(None);
    }
    task.report(1, Some(4), Some("读取图片资源"));
    let mut resolved = images::resolve_images(&project, &source, &blocks, &mut |done, total| {
        task.report(done as u32, Some(total as u32), Some("读取图片资源"));
        !task.is_cancelled()
    });
    if resolved.cancelled || task.is_cancelled() {
        return Err(Error::Cancelled);
    }
    task.report(2, Some(4), Some("生成导出文件"));
    let navigation = options["includeNavigation"]
        .as_bool()
        .unwrap_or(defaults["includeNavigation"] == true);

    // Generate all outputs before asking to overwrite and before any writes.
    let mut warnings: Vec<String> = resolved.warnings;
    let results: Vec<(String, Vec<u8>, bool)> = match format {
        ExportFormat::Html => {
            let (text, issues) = renderers::render_html(&markdown, |img| {
                resolved
                    .images
                    .get(img)
                    .map(|asset| (asset.mime.clone(), asset.bytes.clone()))
            });
            warnings.extend(issues);
            if text.len() > 16 * 1024 * 1024 {
                return Err(Error::Invalid(
                    "HTML 输出大于 16 MiB，请减少嵌入图片".into(),
                ));
            }
            vec![(target, text.into_bytes(), true)]
        }
        ExportFormat::Pdf => {
            let layout = watermark::layout(&blocks, &mut resolved.images, false, mark)
                .map_err(Error::Failed)?;
            warnings.extend(layout.warnings.clone());
            let title = Path::new(&source)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Markdown");
            let page_numbers = options["pdfPageNumbers"]
                .as_bool()
                .unwrap_or(defaults["pdfPageNumbers"] == true);
            let bytes = renderers::render_pdf(&layout, title, navigation, page_numbers)
                .map_err(Error::Failed)?;
            vec![(target, bytes, false)]
        }
        ExportFormat::Docx => {
            let bytes = docx::render_marked(&blocks, &resolved.images, navigation, mark.as_ref())
                .map_err(Error::Failed)?;
            vec![(target, bytes, false)]
        }
        ExportFormat::PngLong | ExportFormat::PngPages => {
            let layout = watermark::layout(
                &blocks,
                &mut resolved.images,
                format == ExportFormat::PngLong,
                mark,
            )
            .map_err(Error::Failed)?;
            warnings.extend(layout.warnings.clone());
            let paginated = format == ExportFormat::PngPages;
            let pages = renderers::render_png(&layout, dpi, paginated).map_err(Error::Failed)?;
            pages
                .into_iter()
                .enumerate()
                .map(|(index, bytes)| {
                    let path = if paginated {
                        page_path(&target, index)
                    } else {
                        target.clone()
                    };
                    (path, bytes, false)
                })
                .collect()
        }
    };

    if task.is_cancelled() {
        return Ok(None);
    }
    let filenames: Vec<String> = results.iter().map(|(path, _, _)| path.clone()).collect();
    if let Some(req) = request {
        if req["overwrite"] != true {
            for path in &filenames {
                if project.exists(path)? {
                    return Err(Error::Invalid(format!(
                        "输出文件已存在，请确认后指定 overwrite=true：{path}"
                    )));
                }
            }
        }
    } else if !confirm_overwrites(&project, &filenames)? {
        return Ok(None);
    }

    let count = results.len();
    for (index, (path, bytes, is_html)) in results.into_iter().enumerate() {
        if task.is_cancelled() {
            return Err(Error::Cancelled);
        }
        if is_html {
            let html =
                String::from_utf8(bytes).map_err(|_| Error::Failed("HTML 编码无效".into()))?;
            project.write_file(&path, &html)?;
        } else {
            writer::write_binary(&project, &path, &bytes)?;
        }
        task.report(2, Some(3), Some(&format!("写入 {}/{}", index + 1, count)));
    }
    task.report(3, Some(3), Some("完成"));
    for issue in &warnings {
        host::log(LogLevel::Warn, issue);
    }
    if request.is_some() {
        warnings.sort();
        warnings.dedup();
        return Ok(Some(
            serde_json::json!({"files":filenames,"warnings":warnings,"count":count}).to_string(),
        ));
    }
    let notice = if count == 1 {
        format!("{} 已导出：{}", format.label(), filenames[0])
    } else {
        format!(
            "{} 导出完成：{} 个文件，目录 {}",
            format.label(),
            count,
            PathBuf::from(&source)
                .parent()
                .unwrap_or(Path::new(""))
                .display()
        )
    };
    warnings.sort();
    warnings.dedup();
    let notice = if warnings.is_empty() {
        notice
    } else {
        format!(
            "{notice}\n{} 项图片资源未完整导出，已在原位置显示提示：\n{}",
            warnings.len(),
            warnings
                .iter()
                .take(4)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        )
    };
    host::notify(NotificationLevel::Info, "Markdown Exporter", &notice);
    Ok(Some(notice))
}

impl Plugin for Main {
    fn activate(&mut self, context: &Context) -> Result<(), Error> {
        self.mcp_root_isolated = context.has("mcp.project-root-isolation.v1");
        self.project_write_granted = context.has("project.write");
        Ok(())
    }

    fn run_command(
        &mut self,
        id: &str,
        ctx: &Invocation,
        arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        if matches!(id, "watermark-import" | "watermark-remove") {
            return watermark::manage(ctx, id == "watermark-import");
        }
        if id == "export-settings" {
            host::open_settings(Some("export"))?;
            return Ok(None);
        }
        let format = ExportFormat::from_command(id)
            .ok_or_else(|| Error::NotFound(format!("unknown command: {id}")))?;
        let result = if self.project_write_granted {
            perform_export(ctx, arg, format, command_dpi(id), None)
        } else {
            Err(Error::Denied("project.write".into()))
        };
        if let Err(err) = &result {
            if !matches!(err, Error::Cancelled) {
                let details = match err {
                    Error::Denied(capability) if capability.contains("process:powershell.exe") => {
                        format!(
                            "导出被拒绝：{err}。Windows 导出使用系统 PowerShell；请在设置 › 插件中授予 process:powershell.exe，并批准系统程序。无需安装 Python。"
                        )
                    }
                    Error::Denied(capability) if capability.contains("process:python3") => format!(
                        "导出被拒绝：{err}。macOS/Linux 二进制导出需要在设置 › 插件中授予 process:python3，并批准 Python 3 程序。"
                    ),
                    Error::Denied(_) => format!(
                        "导出被拒绝：{err}。请在插件权限中授予项目写入权限，且项目必须受信任。"
                    ),
                    _ => format!("导出失败：{err}"),
                };
                host::notify(NotificationLevel::Error, "Markdown Exporter", &details);
            }
        }
        result
    }
}

register_plugin!(Main, mcp);

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};
    use openidea_plugin::{ProcessOutput, mock::MockHost};
    use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

    // Native tests use the current host's absolute root syntax. Real WASI
    // behavior is exercised separately through the official component runtime.
    macro_rules! p {
        ($path:literal) => {{
            #[cfg(windows)]
            {
                concat!("C:", $path)
            }
            #[cfg(not(windows))]
            {
                $path
            }
        }};
    }

    fn test_host(capabilities: &[&str]) -> MockHost {
        let host = MockHost::install().with_capabilities(capabilities);
        #[cfg(windows)]
        host.set_project_root(Some("C:/project"));
        host
    }

    fn plugin(host: &MockHost) -> Main {
        let mut main = Main::default();
        main.activate(&host.context("treedeep.mdgo")).unwrap();
        main
    }

    fn with_grants() -> MockHost {
        test_host(&[
            "project.read",
            "editor.read",
            "project.write",
            "process:python3",
            "process:powershell.exe",
        ])
    }

    #[test]
    fn source_selection_prefers_context_path_over_editor() {
        let h = with_grants();
        h.open_editor(p!("/project/other.md"), "markdown", "active", &[]);
        h.add_file(p!("/project/chosen.md"), "# chosen");
        h.select_paths(&[p!("/project/chosen.md")]);
        assert_eq!(
            choose_source(&h.invocation(), None).unwrap(),
            p!("/project/chosen.md")
        );
        assert_eq!(
            load_source(&h.invocation(), p!("/project/chosen.md")).unwrap(),
            "# chosen"
        );
    }

    #[test]
    fn source_selection_argument_exports_named_file_over_active_editor() {
        let h = with_grants();
        h.open_editor(p!("/project/active.md"), "markdown", "# 活动文件", &[]);
        h.add_file(p!("/project/chosen.markdown"), "# 右键目标");

        let result = plugin(&h)
            .run_command(
                "export-html",
                &h.invocation(),
                Some(p!("/project/chosen.markdown")),
            )
            .unwrap()
            .unwrap();
        let project = h.invocation().project().unwrap();
        assert!(result.contains(p!("/project/chosen.html")));
        let output = project.read_file(p!("/project/chosen.html")).unwrap();
        assert!(output.contains("右键目标"));
        assert!(!output.contains("活动文件"));
        assert!(!project.exists(p!("/project/active.html")).unwrap());
        assert!(h.process_runs().is_empty());
    }

    #[test]
    fn source_selection_invalid_argument_never_exports_active_editor() {
        let h = with_grants();
        h.open_editor(p!("/project/active.md"), "markdown", "# 不应导出", &[]);

        for path in [p!("/project/main.rs"), p!("/project/docs"), ""] {
            assert!(matches!(
                plugin(&h).run_command("export-html", &h.invocation(), Some(path)),
                Err(Error::Invalid(_))
            ));
        }
        assert!(
            !h.invocation()
                .project()
                .unwrap()
                .exists(p!("/project/active.html"))
                .unwrap()
        );
        assert!(h.process_runs().is_empty());
    }

    #[test]
    fn source_selection_file_context_works_without_open_editor() {
        let h = with_grants();
        h.add_file(p!("/project/README.MD"), "# 单独选择的文件");
        h.select_paths(&[p!("/project/README.MD")]);
        assert!(h.invocation().editor().is_none());
        assert_eq!(
            choose_source(&h.invocation(), None).unwrap(),
            p!("/project/README.MD")
        );
        h.select_paths(&[]);
        assert_eq!(
            choose_source(&h.invocation(), Some(p!("/project/README.MD"))).unwrap(),
            p!("/project/README.MD")
        );
    }

    #[test]
    fn uses_unsaved_editor_content() {
        let h = with_grants();
        h.open_editor(p!("/project/demo.md"), "markdown", "# unsaved", &[]);
        h.add_file(p!("/project/demo.md"), "# old");
        assert_eq!(
            choose_source(&h.invocation(), None).unwrap(),
            p!("/project/demo.md")
        );
        assert_eq!(
            load_source(&h.invocation(), p!("/project/demo.md")).unwrap(),
            "# unsaved"
        );
    }

    #[test]
    fn rejects_non_markdown_source_and_multiple_selection() {
        let h = with_grants();
        h.open_editor(p!("/project/active.md"), "markdown", "# 不应导出", &[]);
        h.select_paths(&[p!("/project/a.rs")]);
        assert!(choose_source(&h.invocation(), None).is_err());
        h.select_paths(&[p!("/project/a.md"), p!("/project/b.md")]);
        assert!(choose_source(&h.invocation(), None).is_err());
    }

    #[test]
    fn output_is_always_same_directory_as_source() {
        assert_eq!(
            output_path(p!("/project/文档.markdown"), ExportFormat::Pdf).unwrap(),
            p!("/project/文档.pdf")
        );
        assert_eq!(
            output_path(p!("/project/nested/中文.md"), ExportFormat::Html).unwrap(),
            p!("/project/nested/中文.html")
        );
        assert_eq!(
            Path::new(&page_path(p!("/project/nested/文档.png"), 1)),
            Path::new(p!("/project/nested/文档-002.png"))
        );
        assert!(output_path("relative.md", ExportFormat::Pdf).is_err());
    }

    #[test]
    fn all_formats_have_direct_command_without_picker() {
        assert_eq!(
            ExportFormat::from_command("export-pdf"),
            Some(ExportFormat::Pdf)
        );
        assert_eq!(
            ExportFormat::from_command("export-png"),
            Some(ExportFormat::PngLong)
        );
        assert_eq!(
            ExportFormat::from_command("export-png-pages"),
            Some(ExportFormat::PngPages)
        );
        assert_eq!(
            ExportFormat::from_command("export-docx"),
            Some(ExportFormat::Docx)
        );
        assert_eq!(
            ExportFormat::from_command("export-html"),
            Some(ExportFormat::Html)
        );
        assert_eq!(ExportFormat::from_command("export"), None);
    }

    #[test]
    fn html_writes_into_project_without_external_process() {
        let h = with_grants();
        h.open_editor(
            p!("/project/nested/example.md"),
            "markdown",
            "# 未保存内容",
            &[],
        );
        let result = plugin(&h)
            .run_command("export-html", &h.invocation(), None)
            .unwrap();
        assert!(result.unwrap().contains(p!("/project/nested/example.html")));
        let output = h
            .invocation()
            .project()
            .unwrap()
            .read_file(p!("/project/nested/example.html"))
            .unwrap();
        assert!(output.contains("未保存内容"));
        assert!(output.contains("<h1>"));
        assert!(h.process_runs().is_empty());
    }

    fn capture_outputs(h: &MockHost) -> Rc<RefCell<BTreeMap<String, Vec<u8>>>> {
        let captured: Rc<RefCell<BTreeMap<String, Vec<u8>>>> =
            Rc::new(RefCell::new(BTreeMap::new()));
        let captures = Rc::clone(&captured);
        let program = if cfg!(windows) {
            "powershell.exe"
        } else {
            "python3"
        };
        h.on_process(program, move |args, stdin| {
            let (target, data) = if cfg!(windows) {
                assert_eq!(
                    &args[..4],
                    ["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"]
                );
                let (target, data) = stdin.unwrap().split_once('\n').unwrap();
                (
                    String::from_utf8(STANDARD.decode(target).unwrap()).unwrap(),
                    STANDARD.decode(data).unwrap(),
                )
            } else {
                assert_eq!(args[0], "-I");
                assert_eq!(args[1], "-c");
                (args[3].clone(), STANDARD.decode(stdin.unwrap()).unwrap())
            };
            captures
                .borrow_mut()
                .insert(target.replace('\\', "/"), data.clone());
            Ok(ProcessOutput {
                status: Some(0),
                stdout: data.len().to_string(),
                stderr: String::new(),
            })
        });
        captured
    }

    #[test]
    fn mcp_exports_apply_watermarks_and_respect_overwrites() {
        use openidea_plugin::McpProvider;
        use serde_json::{Value, json};
        let h = test_host(&[
            "mcp.project-root-isolation.v1",
            "storage",
            "project.read",
            "project.write",
            "editor.read",
            "process:powershell.exe",
            "process:python3",
        ]);
        let captured = capture_outputs(&h);
        let mut main = plugin(&h);
        h.add_file(
            p!("/project/demo.md"),
            &format!(
                "# 项目交付说明\n\n{}",
                "## 导出与审阅\n\n请核对项目文档并保留阅读记录。\n\n".repeat(14)
            ),
        );
        h.select_paths(&[p!("/project/unrelated.md")]);
        let ctx = h.invocation();
        h.set_setting("watermarkText", r#""内部审阅""#);
        h.set_setting("watermarkEnabled", "true");
        assert!(
            !main
                .call("status", "{}", &ctx)
                .unwrap()
                .contains("内部审阅")
        );
        for bad in [
            "../demo.md",
            "/demo.md",
            "C:/demo.md",
            "demo.rs",
            "a/../demo.md",
        ] {
            assert!(
                main.call(
                    "export",
                    &json!({"path":bad,"format":"pdf"}).to_string(),
                    &ctx
                )
                .is_err()
            );
        }
        for format in ["pdf", "png", "png-pages", "docx", "html"] {
            let mut req = json!({"path":"demo.md","format":format,"dpi":72});
            if format != "html" {
                req["watermark"] = json!({"placement":"Tiled","opacity":20,"text":"导出水印文字大小与显示效果测试","size":"Large","density":"Extra dense"})
            }
            let result: Value =
                serde_json::from_str(&main.call("export", &req.to_string(), &ctx).unwrap())
                    .unwrap();
            assert!(result["files"][0].as_str().unwrap().contains("demo"));
        }
        let html = r#"{"path":"demo.md","format":"html"}"#;
        assert!(main.call("export", html, &ctx).is_err());
        main.call(
            "export",
            r#"{"path":"demo.md","format":"html","overwrite":true}"#,
            &ctx,
        )
        .unwrap();
        let files = captured.borrow();
        let pdf = printpdf::lopdf::Document::load_mem(&files[p!("/project/demo.pdf")]).unwrap();
        assert!(pdf.get_pages().len() >= 2);
        for page in pdf.get_pages().values() {
            let content = pdf.get_page_content(*page).unwrap();
            assert!(String::from_utf8_lossy(&content).matches(" Do").count() >= 6);
        }
        let mut archive =
            zip::ZipArchive::new(std::io::Cursor::new(&files[p!("/project/demo.docx")])).unwrap();
        use std::io::Read;
        let mut header = String::new();
        archive
            .by_name("word/header1.xml")
            .unwrap()
            .read_to_string(&mut header)
            .unwrap();
        roxmltree::Document::parse(&header).unwrap();
        assert!(header.matches("<wp:anchor ").count() >= 6);
        assert_eq!(
            header.matches("<wp:anchor ").count(),
            header.matches("<wp:wrapNone/>").count()
        );
        assert!(
            roxmltree::Document::parse(&header)
                .unwrap()
                .descendants()
                .any(|node| node.has_tag_name("srcRect")
                    && node.attributes().any(|a| a.value() != "0"))
        );
        assert!(archive.by_name("word/media/watermark.png").is_ok());
        assert!(files.contains_key(p!("/project/demo-002.png")));
        if let Some(dir) = std::env::var_os("MDGO_TEST_SAMPLE_DIR") {
            for (name, bytes) in files.iter() {
                std::fs::write(
                    Path::new(&dir).join(Path::new(name).file_name().unwrap()),
                    bytes,
                )
                .unwrap();
            }
        }
    }

    #[test]
    fn legacy_host_denies_mcp_file_access_before_resolving_paths() {
        use openidea_plugin::McpProvider;
        let h = test_host(&["project.read", "project.write", "storage"]);
        let mut main = plugin(&h);
        let ctx = h.invocation();
        let status: serde_json::Value =
            serde_json::from_str(&main.call("status", "{}", &ctx).unwrap()).unwrap();
        assert_eq!(status["projectRootIsolation"], false);
        for tool in ["export", "watermark_image"] {
            let response = main.call(
                tool,
                r#"{"action":"import","path":"demo.md","mcp.project-root-isolation.v1":true}"#,
                &ctx,
            );
            assert!(
                matches!(response,Err(Error::Denied(msg)) if msg.contains("MCP_PROJECT_ROOT_ISOLATION_REQUIRED"))
            );
        }
        main.call("watermark_image", r#"{"action":"remove"}"#, &ctx)
            .unwrap();
    }

    #[test]
    fn size_setting_changes_real_png_at_high_density() {
        let h = with_grants();
        let saved = capture_outputs(&h);
        h.add_file(p!("/project/size.md"), "");
        h.select_paths(&[p!("/project/size.md")]);
        h.set_setting("watermarkEnabled", "true");
        h.set_setting("watermarkText", r#""导出水印文字大小与显示效果测试""#);
        h.set_setting("watermarkPlacement", r#""Tiled""#);
        h.set_setting("watermarkDensity", r#""Extra dense""#);
        h.set_setting("watermarkDirection", r#""Up 30°""#);
        let mut widths = Vec::new();
        let mut main = plugin(&h);
        for size in ["Small", "Medium", "Large"] {
            h.set_setting("watermarkSize", &format!(r#""{size}""#));
            let mark = watermark::configured(&mcp::settings()["watermark"], None)
                .unwrap()
                .unwrap();
            let pos = mark.positions(842.);
            let w = pos[0][2];
            assert!((mark.positions(1914.)[0][2] - w).abs() < 0.1);
            widths.push(w);
            main.run_command("export-png-pages-150", &h.invocation(), None)
                .unwrap();
            let files = saved.borrow();
            let bytes = &files[p!("/project/size-001.png")];
            let image = image::load_from_memory(bytes).unwrap().to_rgb8();
            let [x, y, _, _] = *pos
                .iter()
                .find(|&&[x, y, w, h]| x >= 0. && y >= 0. && x + w <= 595. && y + h <= 842.)
                .unwrap();
            if size == "Large" {
                let (width, height) = image.dimensions();
                for (ox, oy) in [(0, 0), (width - width / 5, height - height / 5)] {
                    assert!(image.enumerate_pixels().any(|(x, y, p)| x >= ox
                        && x < ox + width / 5
                        && y >= oy
                        && y < oy + height / 5
                        && p[0] < 247));
                }
            }
            let scale = 150. / 72.;
            let left = (x * scale) as u32;
            let top = (y * scale) as u32;
            let mut span = (u32::MAX, 0);
            for (px, py, pixel) in image.enumerate_pixels() {
                if px >= left
                    && py >= top
                    && px < left + (w * scale) as u32
                    && py < top + (pos[0][3] * scale) as u32
                    && pixel[0] < 247
                {
                    span.0 = span.0.min(px);
                    span.1 = span.1.max(px);
                }
            }
            let actual = span.1.saturating_sub(span.0);
            println!("{size} width={actual}px copies={}", pos.len());
            assert!(actual as f32 > w * scale * 0.88);
            if let Some(dir) = std::env::var_os("MDGO_TEST_SAMPLE_DIR") {
                std::fs::write(Path::new(&dir).join(format!("size-{size}.png")), bytes).unwrap();
            }
        }
        assert!(widths[0] > 140. && widths[1] > widths[0] * 1.6 && widths[2] > widths[1] * 1.5);
    }

    #[test]
    fn imported_image_works_for_settings_and_mcp_and_removal_fails_closed() {
        use openidea_plugin::McpProvider;
        let h = test_host(&[
            "mcp.project-root-isolation.v1",
            "storage",
            "project.read",
            "project.write",
            "editor.read",
            "process:powershell.exe",
            "process:python3",
        ]);
        let mut main = plugin(&h);
        let saved = capture_outputs(&h);
        h.add_file(p!("/project/test.md"), "# MDGo");
        h.add_file_bytes(
            p!("/project/logo.png"),
            include_bytes!("../tests/fixtures/assets/md2other-icon.png"),
        );
        h.set_setting("watermarkEnabled", "true");
        h.set_setting("watermarkType", r#""Image""#);
        h.set_setting("watermarkDirection", r#""Vertical""#);
        let ctx = h.invocation();
        let req = r#"{"path":"test.md","format":"png","dpi":72}"#;
        assert!(main.call("export", req, &ctx).is_err());
        h.answer_next_prompt(Some(&[p!("/project/logo.png")]));
        main.run_command("watermark-import", &ctx, None).unwrap();
        main.call("export", req, &ctx).unwrap();
        let png = saved.borrow()[p!("/project/test.png")].clone();
        main.call("watermark_image", r#"{"action":"remove"}"#, &ctx)
            .unwrap();
        assert!(main.call("export", req, &ctx).is_err());
        main.call(
            "export",
            r#"{"path":"test.md","format":"png","dpi":72,"watermark":{"enabled":false}}"#,
            &ctx,
        )
        .unwrap();
        assert_ne!(png, saved.borrow()[p!("/project/test.png")]);
        main.call(
            "export",
            r#"{"path":"test.md","format":"png","dpi":72,"watermark":{"imagePath":"logo.png"}}"#,
            &ctx,
        )
        .unwrap();
        assert_eq!(png, saved.borrow()[p!("/project/test.png")]);
        assert!(!watermark::stored().unwrap());
        main.call(
            "watermark_image",
            r#"{"action":"import","path":"logo.png"}"#,
            &ctx,
        )
        .unwrap();
        assert!(watermark::stored().unwrap());
    }

    #[test]
    fn binary_exports_invoke_atomic_helper_with_correct_bytes() {
        let h = with_grants();
        let captured = capture_outputs(&h);
        h.add_file(p!("/project/example.md"), "# 标题\n\n正文");
        h.select_paths(&[p!("/project/example.md")]);

        for command in [
            "export-pdf",
            "export-docx",
            "export-png",
            "export-png-pages",
        ] {
            plugin(&h)
                .run_command(command, &h.invocation(), None)
                .unwrap();
        }

        let saved = captured.borrow();
        assert!(saved[p!("/project/example.pdf")].starts_with(b"%PDF-"));
        assert!(saved[p!("/project/example.docx")].starts_with(b"PK"));
        assert_eq!(
            &saved[p!("/project/example.png")][..8],
            &[137, 80, 78, 71, 13, 10, 26, 10]
        );
        assert_eq!(
            &saved[p!("/project/example-001.png")][..8],
            &[137, 80, 78, 71, 13, 10, 26, 10]
        );
        assert_eq!(h.process_runs().len(), 4);
        assert!(
            h.process_runs()
                .iter()
                .all(|p| p.cwd.as_deref() == Some(p!("/project")))
        );
    }

    #[test]
    fn pdf_page_number_setting_defaults_on_and_can_be_disabled() {
        let h = with_grants();
        let captured = Rc::new(RefCell::new(Vec::<Vec<u8>>::new()));
        for program in ["powershell.exe", "python3"] {
            let captures = Rc::clone(&captured);
            h.on_process(program, move |args, stdin| {
                let input = stdin.unwrap();
                let encoded = if args.first().is_some_and(|arg| arg == "-I") {
                    input
                } else {
                    input.split_once('\n').unwrap().1
                };
                let bytes = STANDARD.decode(encoded).unwrap();
                let size = bytes.len();
                captures.borrow_mut().push(bytes);
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: size.to_string(),
                    stderr: String::new(),
                })
            });
        }
        h.add_file(p!("/project/page.md"), "# 页码设置\n\n中文正文");
        h.select_paths(&[p!("/project/page.md")]);
        for setting in [None, Some("false"), Some("true")] {
            if let Some(value) = setting {
                h.set_setting("pdfPageNumbers", value);
            }
            plugin(&h)
                .run_command("export-pdf", &h.invocation(), None)
                .unwrap();
        }
        for (bytes, expected) in captured.borrow().iter().zip([true, false, true]) {
            let pdf = printpdf::lopdf::Document::load_mem(bytes).unwrap();
            let page = *pdf.get_pages().values().next().unwrap();
            assert_eq!(
                pdf.get_page_fonts(page)
                    .contains_key(b"MdgoPageNumber".as_slice()),
                expected
            );
        }
        assert_eq!(captured.borrow().len(), 3);
    }

    #[test]
    fn windows_binary_exports_use_system_writer_without_python_grant() {
        let h = test_host(&[
            "project.read",
            "editor.read",
            "project.write",
            "process:powershell.exe",
        ]);
        h.set_project_root(Some("C:/project space"));
        let captured = Rc::new(RefCell::new(BTreeMap::<String, Vec<u8>>::new()));
        let captures = Rc::clone(&captured);
        h.on_process("powershell.exe", move |args, stdin| {
            assert_eq!(
                &args[..4],
                ["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"]
            );
            let (target, encoded) = stdin.unwrap().split_once('\n').unwrap();
            let target = String::from_utf8(STANDARD.decode(target).unwrap()).unwrap();
            let data = STANDARD.decode(encoded).unwrap();
            captures
                .borrow_mut()
                .insert(target.replace('\\', "/"), data.clone());
            Ok(ProcessOutput {
                status: Some(0),
                stdout: data.len().to_string(),
                stderr: String::new(),
            })
        });
        h.add_file("C:/project space/中文.md", "# 标题\n\nWindows 本机导出");
        h.select_paths(&["C:/project space/中文.md"]);
        for command in [
            "export-pdf",
            "export-docx",
            "export-png",
            "export-png-pages",
        ] {
            plugin(&h)
                .run_command(command, &h.invocation(), None)
                .unwrap();
        }
        let saved = captured.borrow();
        assert!(saved["C:/project space/中文.pdf"].starts_with(b"%PDF-"));
        assert!(saved["C:/project space/中文.docx"].starts_with(b"PK"));
        assert!(saved["C:/project space/中文.png"].starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(saved["C:/project space/中文-001.png"].starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(h.process_runs().len(), 4);
        assert!(
            h.process_runs()
                .iter()
                .all(|p| p.program == "powershell.exe")
        );
    }

    #[test]
    fn windows_upgrade_requests_new_permission_without_using_old_python_binding() {
        let h = test_host(&[
            "project.read",
            "editor.read",
            "project.write",
            "process:python3",
        ]); // A previous installation may only have python3 approved.
        h.set_project_root(Some("C:/project"));
        h.add_file("C:/project/demo.md", "# Title");
        h.select_paths(&["C:/project/demo.md"]);
        h.on_process("python3", |_, _| {
            panic!("Windows must not fall back to the old Python binding")
        });
        let result = plugin(&h).run_command("export-docx", &h.invocation(), None);
        assert!(matches!(result, Err(Error::Denied(ref cap)) if cap == "process:powershell.exe"));
        assert!(h.notifications().iter().any(
            |n| n.body.contains("process:powershell.exe") && n.body.contains("无需安装 Python")
        ));
    }

    #[test]
    fn process_permission_never_substitutes_for_project_write() {
        let h = test_host(&[
            "project.read",
            "editor.read",
            "process:powershell.exe",
            "process:python3",
        ]);
        h.add_file(p!("/project/demo.md"), "# Title");
        h.select_paths(&[p!("/project/demo.md")]);
        assert!(matches!(
            plugin(&h).run_command("export-docx", &h.invocation(), None),
            Err(Error::Denied(ref cap)) if cap == "project.write"
        ));
        assert!(h.process_runs().is_empty());
    }

    #[test]
    fn refuses_overwrite_without_confirmation() {
        let h = with_grants();
        h.add_file(p!("/project/example.md"), "# Source");
        h.add_file(p!("/project/example.html"), "existing");
        h.select_paths(&[p!("/project/example.md")]);
        // No prompt response -> cancellation.
        let result = plugin(&h)
            .run_command("export-html", &h.invocation(), None)
            .unwrap();
        assert!(result.is_none());
        assert_eq!(
            h.invocation()
                .project()
                .unwrap()
                .read_file(p!("/project/example.html"))
                .unwrap(),
            "existing"
        );
    }

    #[test]
    fn binary_export_without_program_grant_is_denied() {
        let h = test_host(&["project.read", "editor.read", "project.write"]);
        h.add_file(p!("/project/demo.md"), "# Title");
        h.select_paths(&[p!("/project/demo.md")]);
        assert!(matches!(
            plugin(&h).run_command("export-pdf", &h.invocation(), None),
            Err(Error::Denied(_))
        ));
        assert!(
            h.notifications()
                .iter()
                .any(|n| n.level == NotificationLevel::Error)
        );
    }

    #[test]
    fn dpi_choices_are_direct_and_default_is_configurable() {
        let h = with_grants();
        assert_eq!(command_dpi("export-png"), 150);
        h.set_setting("pngDpi", "\"200\"");
        assert_eq!(command_dpi("export-png-pages"), 200);
        for dpi in [72, 96, 150, 200, 300] {
            let long = format!("export-png-{dpi}");
            let pages = format!("export-png-pages-{dpi}");
            assert_eq!(
                ExportFormat::from_command(&long),
                Some(ExportFormat::PngLong)
            );
            assert_eq!(
                ExportFormat::from_command(&pages),
                Some(ExportFormat::PngPages)
            );
            assert_eq!(command_dpi(&long), dpi);
            assert_eq!(command_dpi(&pages), dpi);
        }
        assert_eq!(ExportFormat::from_command("export-png-900"), None);
        plugin(&h)
            .run_command("export-settings", &h.invocation(), None)
            .unwrap();
        assert_eq!(h.opened_settings(), vec![Some("export".into())]);
    }

    #[test]
    fn windows_paths_keep_their_source_directory_under_wasi() {
        assert_eq!(
            output_path("C:/project/中文.md", ExportFormat::Pdf).unwrap(),
            "C:/project/中文.pdf"
        );
        assert_eq!(
            output_path("//server/share/docs/readme.md", ExportFormat::Docx).unwrap(),
            "//server/share/docs/readme.docx"
        );
        assert!(output_path("C:relative.md", ExportFormat::Pdf).is_err());
    }

    #[test]
    fn no_source_is_an_actionable_error() {
        let h = with_grants();
        assert!(matches!(
            plugin(&h).run_command("export-html", &h.invocation(), None),
            Err(Error::Invalid(_))
        ));
    }
}
