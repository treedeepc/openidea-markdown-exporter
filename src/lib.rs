//! Markdown Exporter for OpenIDEA 1.22+ (Rust / WASI Preview 2).
//! Pick a direct format action; save beside the source Markdown.
//! There are no free-text format pickers or save-file dialogs.

pub mod document;
pub mod docx;
pub mod highlight;
pub mod images;
pub mod renderers;
pub mod tables;

use std::path::{Path, PathBuf};

use base64::{Engine, engine::general_purpose::STANDARD};
use openidea_plugin::{
    Error, Invocation, LogLevel, NotificationLevel, Plugin, Project, host, register_plugin,
};

#[derive(Default)]
pub struct Main;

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

// Binary writing is not exposed by Project in OpenIDEA 1.22, while the generic
// fs.write API requires a fixed manifest path and cannot target arbitrary
// project roots. Use the user-approved Python 3 runtime, with no shell,
// file-descriptor writes, and a fixed script that rejects paths outside the
// current (trusted) project. The plugin sends ONLY the rendered bytes on stdin.
const WRITE_BINARY_SCRIPT: &str = r#"
import base64
import os
import pathlib
import sys
import tempfile

root = pathlib.Path.cwd().resolve()
target = pathlib.Path(sys.argv[1])
if not target.is_absolute():
    raise RuntimeError("target must be an absolute path")
parent = target.parent.resolve(strict=True)
if os.path.commonpath([str(root), str(parent)]) != str(root):
    raise RuntimeError("export destination outside trusted project")
if target.is_symlink():
    raise RuntimeError("refusing to overwrite symbolic link")
if target.exists() and not target.is_file():
    raise RuntimeError("target is not a regular file")
data = base64.b64decode(sys.stdin.buffer.read(), validate=True)
fd, temporary = tempfile.mkstemp(dir=str(parent), prefix=".mdgo-", suffix=".tmp")
try:
    with os.fdopen(fd, "wb") as stream:
        stream.write(data)
        stream.flush()
        os.fsync(stream.fileno())
    os.replace(temporary, target)
except BaseException:
    if os.path.exists(temporary):
        os.unlink(temporary)
    raise
print(len(data))
"#;

fn write_binary(project: &Project, target: &str, bytes: &[u8]) -> Result<(), Error> {
    if bytes.len() > 32 * 1024 * 1024 {
        return Err(Error::Invalid(
            "单个导出文件超过插件的 32 MiB 内存保护上限".into(),
        ));
    }
    let args = vec![
        "-I".to_string(), // Python isolated mode: no user site-packages or PYTHONPATH
        "-c".to_string(),
        WRITE_BINARY_SCRIPT.to_string(),
        target.to_owned(),
    ];
    let input = STANDARD.encode(bytes);
    let output = project.run_process("python3", &args, Some(&input))?;
    if output.status != Some(0) {
        return Err(Error::Failed(format!(
            "生成文件写入失败（Python 退出码 {:?}）：{}",
            output.status,
            output.stderr.trim()
        )));
    }
    if output.stdout.trim().parse::<usize>().ok() != Some(bytes.len()) {
        return Err(Error::Failed("写入进程未确认输出字节数".into()));
    }
    Ok(())
}

fn perform_export(
    ctx: &Invocation,
    arg: Option<&str>,
    format: ExportFormat,
    dpi: u32,
) -> Result<Option<String>, Error> {
    let source = choose_source(ctx, arg)?;
    let project = ctx.project().ok_or("请先打开项目再导出")?;
    let markdown = load_source(ctx, &source)?;
    let target = output_path(&source, format)?;

    let task = host::begin_task("导出 Markdown", true);
    task.report(0, Some(3), Some("解析 Markdown"));
    let blocks = document::parse(&markdown);
    if task.is_cancelled() {
        return Ok(None);
    }
    task.report(1, Some(4), Some("读取图片资源"));
    let resolved = images::resolve_images(&project, &source, &blocks, &mut |done, total| {
        task.report(done as u32, Some(total as u32), Some("读取图片资源"));
        !task.is_cancelled()
    });
    if resolved.cancelled || task.is_cancelled() {
        return Err(Error::Cancelled);
    }
    task.report(2, Some(4), Some("生成导出文件"));
    let navigation = host::setting_bool("includeNavigation").unwrap_or(true);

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
            let layout =
                renderers::layout(&blocks, &resolved.images, false).map_err(Error::Failed)?;
            warnings.extend(layout.warnings.clone());
            let title = Path::new(&source)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Markdown");
            let bytes = renderers::render_pdf(&layout, title, navigation).map_err(Error::Failed)?;
            vec![(target, bytes, false)]
        }
        ExportFormat::Docx => {
            let bytes =
                docx::render(&blocks, &resolved.images, navigation).map_err(Error::Failed)?;
            vec![(target, bytes, false)]
        }
        ExportFormat::PngLong | ExportFormat::PngPages => {
            let layout =
                renderers::layout(&blocks, &resolved.images, format == ExportFormat::PngLong)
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
    if !confirm_overwrites(&project, &filenames)? {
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
            write_binary(&project, &path, &bytes)?;
        }
        task.report(2, Some(3), Some(&format!("写入 {}/{}", index + 1, count)));
    }
    task.report(3, Some(3), Some("完成"));
    for issue in &warnings {
        host::log(LogLevel::Warn, issue);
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
    fn run_command(
        &mut self,
        id: &str,
        ctx: &Invocation,
        arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        if id == "export-settings" {
            host::open_settings(None)?;
            return Ok(None);
        }
        let format = ExportFormat::from_command(id)
            .ok_or_else(|| Error::NotFound(format!("unknown command: {id}")))?;
        let result = perform_export(ctx, arg, format, command_dpi(id));
        if let Err(err) = &result {
            if !matches!(err, Error::Cancelled) {
                let details = match err {
                    Error::Denied(_) => format!(
                        "导出被拒绝：{err}。请在插件权限中授权“项目写入”和“python3”，且项目必须受信任。"
                    ),
                    _ => format!("导出失败：{err}"),
                };
                host::notify(NotificationLevel::Error, "Markdown Exporter", &details);
            }
        }
        result
    }
}

register_plugin!(Main);

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::{ProcessOutput, mock::MockHost};
    use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

    fn with_grants() -> MockHost {
        MockHost::install().with_capabilities(&[
            "project.read",
            "editor.read",
            "project.write",
            "process:python3",
        ])
    }

    #[test]
    fn source_selection_prefers_context_path_over_editor() {
        let h = with_grants();
        h.open_editor("/project/other.md", "markdown", "active", &[]);
        h.add_file("/project/chosen.md", "# chosen");
        h.select_paths(&["/project/chosen.md"]);
        assert_eq!(
            choose_source(&h.invocation(), None).unwrap(),
            "/project/chosen.md"
        );
        assert_eq!(
            load_source(&h.invocation(), "/project/chosen.md").unwrap(),
            "# chosen"
        );
    }

    #[test]
    fn source_selection_argument_exports_named_file_over_active_editor() {
        let h = with_grants();
        h.open_editor("/project/active.md", "markdown", "# 活动文件", &[]);
        h.add_file("/project/chosen.markdown", "# 右键目标");

        let result = Main
            .run_command(
                "export-html",
                &h.invocation(),
                Some("/project/chosen.markdown"),
            )
            .unwrap()
            .unwrap();
        let project = h.invocation().project().unwrap();
        assert!(result.contains("/project/chosen.html"));
        let output = project.read_file("/project/chosen.html").unwrap();
        assert!(output.contains("右键目标"));
        assert!(!output.contains("活动文件"));
        assert!(!project.exists("/project/active.html").unwrap());
        assert!(h.process_runs().is_empty());
    }

    #[test]
    fn source_selection_invalid_argument_never_exports_active_editor() {
        let h = with_grants();
        h.open_editor("/project/active.md", "markdown", "# 不应导出", &[]);

        for path in ["/project/main.rs", "/project/docs", ""] {
            assert!(matches!(
                Main.run_command("export-html", &h.invocation(), Some(path)),
                Err(Error::Invalid(_))
            ));
        }
        assert!(
            !h.invocation()
                .project()
                .unwrap()
                .exists("/project/active.html")
                .unwrap()
        );
        assert!(h.process_runs().is_empty());
    }

    #[test]
    fn source_selection_file_context_works_without_open_editor() {
        let h = with_grants();
        h.add_file("/project/README.MD", "# 单独选择的文件");
        h.select_paths(&["/project/README.MD"]);
        assert!(h.invocation().editor().is_none());
        assert_eq!(
            choose_source(&h.invocation(), None).unwrap(),
            "/project/README.MD"
        );
        h.select_paths(&[]);
        assert_eq!(
            choose_source(&h.invocation(), Some("/project/README.MD")).unwrap(),
            "/project/README.MD"
        );
    }

    #[test]
    fn uses_unsaved_editor_content() {
        let h = with_grants();
        h.open_editor("/project/demo.md", "markdown", "# unsaved", &[]);
        h.add_file("/project/demo.md", "# old");
        assert_eq!(
            choose_source(&h.invocation(), None).unwrap(),
            "/project/demo.md"
        );
        assert_eq!(
            load_source(&h.invocation(), "/project/demo.md").unwrap(),
            "# unsaved"
        );
    }

    #[test]
    fn rejects_non_markdown_source_and_multiple_selection() {
        let h = with_grants();
        h.open_editor("/project/active.md", "markdown", "# 不应导出", &[]);
        h.select_paths(&["/project/a.rs"]);
        assert!(choose_source(&h.invocation(), None).is_err());
        h.select_paths(&["/project/a.md", "/project/b.md"]);
        assert!(choose_source(&h.invocation(), None).is_err());
    }

    #[test]
    fn output_is_always_same_directory_as_source() {
        assert_eq!(
            output_path("/project/文档.markdown", ExportFormat::Pdf).unwrap(),
            "/project/文档.pdf"
        );
        assert_eq!(
            output_path("/project/nested/中文.md", ExportFormat::Html).unwrap(),
            "/project/nested/中文.html"
        );
        assert_eq!(
            page_path("/project/nested/文档.png", 1),
            "/project/nested/文档-002.png"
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
            "/project/nested/example.md",
            "markdown",
            "# 未保存内容",
            &[],
        );
        let result = Main
            .run_command("export-html", &h.invocation(), None)
            .unwrap();
        assert!(result.unwrap().contains("/project/nested/example.html"));
        let output = h
            .invocation()
            .project()
            .unwrap()
            .read_file("/project/nested/example.html")
            .unwrap();
        assert!(output.contains("未保存内容"));
        assert!(output.contains("<h1>"));
        assert!(h.process_runs().is_empty());
    }

    #[test]
    fn binary_exports_invoke_atomic_helper_with_correct_bytes() {
        let h = with_grants();
        let captured: Rc<RefCell<BTreeMap<String, Vec<u8>>>> =
            Rc::new(RefCell::new(BTreeMap::new()));
        let captures = Rc::clone(&captured);
        h.on_process("python3", move |args, stdin| {
            assert_eq!(args[0], "-I");
            assert_eq!(args[1], "-c");
            let data = STANDARD.decode(stdin.unwrap()).unwrap();
            captures.borrow_mut().insert(args[3].clone(), data.clone());
            Ok(ProcessOutput {
                status: Some(0),
                stdout: data.len().to_string(),
                stderr: String::new(),
            })
        });
        h.add_file("/project/example.md", "# 标题\n\n正文");
        h.select_paths(&["/project/example.md"]);

        for command in [
            "export-pdf",
            "export-docx",
            "export-png",
            "export-png-pages",
        ] {
            Main.run_command(command, &h.invocation(), None).unwrap();
        }

        let saved = captured.borrow();
        assert!(saved["/project/example.pdf"].starts_with(b"%PDF-"));
        assert!(saved["/project/example.docx"].starts_with(b"PK"));
        assert_eq!(
            &saved["/project/example.png"][..8],
            &[137, 80, 78, 71, 13, 10, 26, 10]
        );
        assert_eq!(
            &saved["/project/example-001.png"][..8],
            &[137, 80, 78, 71, 13, 10, 26, 10]
        );
        assert_eq!(h.process_runs().len(), 4);
        assert!(
            h.process_runs()
                .iter()
                .all(|p| p.cwd.as_deref() == Some("/project"))
        );
    }

    #[test]
    fn refuses_overwrite_without_confirmation() {
        let h = with_grants();
        h.add_file("/project/example.md", "# Source");
        h.add_file("/project/example.html", "existing");
        h.select_paths(&["/project/example.md"]);
        // No prompt response -> cancellation.
        let result = Main
            .run_command("export-html", &h.invocation(), None)
            .unwrap();
        assert!(result.is_none());
        assert_eq!(
            h.invocation()
                .project()
                .unwrap()
                .read_file("/project/example.html")
                .unwrap(),
            "existing"
        );
    }

    #[test]
    fn binary_export_without_program_grant_is_denied() {
        let h = MockHost::install().with_capabilities(&[
            "project.read",
            "editor.read",
            "project.write",
        ]);
        h.add_file("/project/demo.md", "# Title");
        h.select_paths(&["/project/demo.md"]);
        assert!(matches!(
            Main.run_command("export-pdf", &h.invocation(), None),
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
        Main.run_command("export-settings", &h.invocation(), None)
            .unwrap();
        assert_eq!(h.opened_settings(), vec![None]);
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
            Main.run_command("export-html", &h.invocation(), None),
            Err(Error::Invalid(_))
        ));
    }
}
