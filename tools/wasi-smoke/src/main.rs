use base64::{Engine, engine::general_purpose::STANDARD};
use ide_core::CancellationToken;
use ide_plugin::*;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::time::{Duration, Instant};

fn failed(e: impl std::fmt::Display) -> HostError {
    HostError::Failed(e.to_string())
}

struct HarnessHost {
    root: PathBuf,
    package: PathBuf,
    allow_overwrite: AtomicBool,
    confirms: AtomicU64,
    tasks: AtomicU64,
    notices: Mutex<Vec<String>>,
    pdf_page_numbers: Mutex<Option<bool>>,
}
impl HarnessHost {
    fn guard(&self, path: &Path) -> Result<(), HostError> {
        let parent = path
            .parent()
            .ok_or_else(|| failed("missing parent"))?
            .canonicalize()
            .map_err(failed)?;
        if parent != self.root || path.is_symlink() {
            return Err(HostError::Denied("harness test root only".into()));
        }
        Ok(())
    }
    fn fixed_writer(
        &self,
        cmd: ProcessCommand,
        cwd: Option<&Path>,
        stdin: Option<String>,
        cancel: &CancellationToken,
        timeout: Duration,
    ) -> Result<ProcessOutput, HostError> {
        let (expected_program, executable, target) = if cfg!(windows) {
            if cmd.args
                != [
                    "-NoLogo",
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    include_str!("../writer-script.ps1"),
                ]
            {
                return Err(HostError::Denied(
                    "unexpected Windows writer arguments".into(),
                ));
            }
            let input = stdin
                .as_deref()
                .ok_or_else(|| failed("missing binary writer input"))?;
            let (encoded_target, _) = input
                .split_once('\n')
                .ok_or_else(|| failed("invalid binary writer input"))?;
            let target = String::from_utf8(STANDARD.decode(encoded_target).map_err(failed)?)
                .map_err(failed)?;
            let executable = PathBuf::from(std::env::var("SystemRoot").map_err(failed)?)
                .join("System32/WindowsPowerShell/v1.0/powershell.exe");
            ("powershell.exe", executable, target)
        } else {
            if cmd.args.len() != 4
                || cmd.args[0] != "-I"
                || cmd.args[1] != "-c"
                || cmd.args[2] != include_str!("../writer-script.py")
            {
                return Err(HostError::Denied(
                    "unexpected Python writer arguments".into(),
                ));
            }
            (
                "python3",
                PathBuf::from("/usr/bin/python3"),
                cmd.args[3].clone(),
            )
        };
        if cmd.program != expected_program || !cmd.env.is_empty() {
            return Err(HostError::Denied(
                "harness permits only the fixed platform binary writer".into(),
            ));
        }
        if cwd.and_then(|p| p.canonicalize().ok()).as_ref() != Some(&self.root) {
            return Err(HostError::Denied("harness cwd mismatch".into()));
        }
        self.guard(Path::new(&target))?;
        let mut child = Command::new(executable)
            .args(&cmd.args)
            .current_dir(&self.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(failed)?;
        let start = Instant::now();
        if let Some(mut pipe) = child.stdin.take() {
            pipe.write_all(stdin.unwrap_or_default().as_bytes())
                .map_err(failed)?;
        }
        loop {
            if child.try_wait().map_err(failed)?.is_some() {
                break;
            }
            if cancel.is_cancelled() || start.elapsed() > timeout.min(Duration::from_secs(30)) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(failed("harness process timeout/cancel"));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let output = child.wait_with_output().map_err(failed)?;
        Ok(ProcessOutput {
            status: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).into(),
            stderr: String::from_utf8_lossy(&output.stderr).into(),
        })
    }
}
include!("host_impl.rs");

fn invocation(root: &Path, name: &str) -> Invocation {
    Invocation {
        client: Some("mdgo-wasi-smoke".into()),
        workspace_root: Some(root.to_path_buf()),
        selected_paths: vec![root.join(name)],
        ..Default::default()
    }
}
fn inspect_file(path: &Path, kind: &str) -> Result<serde_json::Value, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let valid = match kind {
        "pdf" => bytes.starts_with(b"%PDF-"),
        "docx" => bytes.starts_with(b"PK"),
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "html" => std::str::from_utf8(&bytes).is_ok_and(|text| text.contains("<!DOCTYPE html>")),
        _ => false,
    };
    if !valid {
        return Err(format!("invalid {kind}: {}", path.display()));
    }
    let mut out = serde_json::json!({"path":path,"bytes":bytes.len(),"kind":kind});
    if kind == "png" {
        let mut reader = png::Decoder::new(std::io::Cursor::new(&bytes))
            .read_info()
            .map_err(|e| e.to_string())?;
        let dimensions = reader
            .info()
            .pixel_dims
            .ok_or("PNG has no resolution metadata")?;
        let mut decoded = vec![
            0;
            reader
                .output_buffer_size()
                .ok_or("PNG dimensions overflow")?
        ];
        let frame = reader.next_frame(&mut decoded).map_err(|e| e.to_string())?;
        if frame.color_type != png::ColorType::Rgb
            || frame.width < 500
            || frame.height < 500
            || !decoded[..frame.buffer_size()]
                .iter()
                .any(|value| *value < 240)
            || dimensions.unit != png::Unit::Meter
        {
            return Err("PNG pixels, dimensions, or resolution are invalid".into());
        }
        out["width"] = frame.width.into();
        out["height"] = frame.height.into();
        out["dpi"] = serde_json::json!([
            dimensions.xppu as f64 * 0.0254,
            dimensions.yppu as f64 * 0.0254
        ]);
        out["full_decode"] = true.into();
        out["nonwhite_content"] = true.into();
    }
    if kind == "pdf" {
        let document = lopdf::Document::load_mem(&bytes).map_err(|e| e.to_string())?;
        let pages = document.get_pages();
        if pages.is_empty() {
            return Err("PDF has no pages".into());
        }
        let catalog = document.catalog().map_err(|e| e.to_string())?;
        let outline_id = catalog
            .get(b"Outlines")
            .and_then(lopdf::Object::as_reference)
            .map_err(|e| format!("PDF outline missing: {e}"))?;
        let outlines = document
            .get_dictionary(outline_id)
            .map_err(|e| e.to_string())?;
        if !outlines.has(b"First") {
            return Err("PDF outline is empty".into());
        }
        let mut text_operations = 0;
        for page_id in pages.values() {
            let content = document
                .get_page_content(*page_id)
                .map_err(|e| e.to_string())?;
            let content = lopdf::content::Content::decode(&content).map_err(|e| e.to_string())?;
            text_operations += content
                .operations
                .iter()
                .filter(|operation| matches!(operation.operator.as_str(), "Tj" | "TJ"))
                .count();
        }
        if text_operations == 0 {
            return Err("PDF contains no text drawing operations".into());
        }
        out["page_count"] = pages.len().into();
        out["parsed_objects"] = document.objects.len().into();
        let bookmark_count = document
            .objects
            .values()
            .filter(|object| {
                object.as_dict().is_ok_and(|dictionary| {
                    dictionary.has(b"Title") && (dictionary.has(b"Dest") || dictionary.has(b"A"))
                })
            })
            .count();
        if bookmark_count < 3 {
            return Err("PDF heading bookmarks are incomplete".into());
        }
        out["bookmark_count"] = bookmark_count.into();
        out["outline_navigation"] = true.into();
        out["text_operations"] = text_operations.into();
        if let Ok(text) = document.extract_text(&pages.keys().copied().collect::<Vec<_>>()) {
            out["final_marker_extracted"] = text.contains("TOKEN-END-55").into();
            out["chinese_extracted"] = text.contains("中文内容 54").into();
        }
    }
    Ok(out)
}
fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let wasm = PathBuf::from(args.get(1).ok_or("usage: harness WASM [test-root]")?);
    let parent = PathBuf::from(
        args.get(2)
            .map(String::as_str)
            .unwrap_or("/tmp/mdgo-wasi-smoke-output"),
    );
    if parent.exists() {
        return Err(format!(
            "test root already exists: {}; choose a fresh root",
            parent.display()
        ));
    }
    std::fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
    let root = parent.canonicalize().map_err(|e| e.to_string())?;
    // Small known-valid RGBA image encoded without extra host dependencies.
    let png: [u8; 68] = [
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 4,
        0, 0, 0, 181, 28, 12, 2, 0, 0, 0, 11, 73, 68, 65, 84, 120, 218, 99, 100, 248, 15, 0, 1, 5,
        1, 1, 39, 24, 227, 102, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    std::fs::write(root.join("pixel.png"), png).map_err(|e| e.to_string())?;
    std::fs::write(root.join("icon.svg"),r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40" fill="#087CFA"/></svg>"##).map_err(|e|e.to_string())?;
    let fence = "\x60".repeat(3);
    let mut markdown = format!(
        "# 实际 WASM 验收\n\n**粗体** *斜体* ~~删除线~~ [官网](https://treedeep.cn)\n\n- 普通列表\n  - 嵌套项\n- [x] 已完成\n- [ ] 待办\n\n> 引用内容\n\n{fence}kotlin\nfun main() {{\n    println(\"hello 中文\")\n}}\n{fence}\n\n![图片](pixel.png)\n\n## 表格\n\n| 项目 | 结果 |\n| :--- | ---: |\n"
    );
    for i in 0..55 {
        markdown.push_str(&format!("| 第 {i} 项 | 中文内容 {i} |\n"));
    }
    markdown.push_str("\n## 扩展表格\n\n| 组标题 | 第二列 | 第三列 |\n| 头甲 | 头乙 | 头丙 |\n| --- | --- | --- |\n| 跨列内容 || 尾列 |\n| 甲 | 乙 | 丙 | 额外内容 |\n[扩展表说明 **加粗**]\n\n## 末尾标题\n\n全文结束 TOKEN-END-55\n");
    for name in ["rich.md", "long72.md", "long300.md", "pages.md", "word.md"] {
        let content = if name == "word.md" {
            format!("{markdown}\n![SVG 图标](icon.svg)\n")
        } else {
            markdown.clone()
        };
        std::fs::write(root.join(name), content).map_err(|e| e.to_string())?;
    }

    let mut numbered_markdown = "# 十页页码验收\n\n".to_owned();
    for index in 0..300 {
        numbered_markdown.push_str(&format!(
            "第 {index:03} 段：中文内容 一文网 ⼀⽂⽹ TOKEN-{index:03}\n\n"
        ));
    }
    for (name, content) in [
        ("numbers-ten.md", numbered_markdown.as_str()),
        ("numbers-off.md", numbered_markdown.as_str()),
        (
            "numbers-single.md",
            "# 单页页码\n\n单页中文 一文网 ⼀⽂⽹ SINGLE-END",
        ),
        ("numbers-empty.md", ""),
        ("numbers-empty-off.md", ""),
        ("long72-off.md", markdown.as_str()),
        ("html.md", markdown.as_str()),
        ("html-off.md", markdown.as_str()),
    ] {
        std::fs::write(root.join(name), content).map_err(|e| e.to_string())?;
    }
    std::fs::write(
        root.join("word-off.md"),
        format!("{markdown}\n![SVG 图标](icon.svg)\n"),
    )
    .map_err(|e| e.to_string())?;

    let host = Arc::new(HarnessHost {
        root: root.clone(),
        package: wasm.parent().unwrap().parent().unwrap().to_path_buf(),
        allow_overwrite: AtomicBool::new(true),
        confirms: AtomicU64::new(0),
        tasks: AtomicU64::new(0),
        notices: Mutex::new(Vec::new()),
        pdf_page_numbers: Mutex::new(None),
    });
    let limits = Limits::default();
    let engine = PluginEngine::new()?;
    let compile_started = Instant::now();
    println!("Compiling real WASM component {}", wasm.display());
    let component = engine.compile(&wasm)?;
    let compile_ms = compile_started.elapsed().as_millis();
    let api = engine.check_component(&component)?.map(|v| v.to_string());
    let mut runtime = Runtime::instantiate(
        &engine,
        &component,
        RuntimeSetup {
            plugin_id: "treedeep.mdgo".into(),
            version: std::env::var("MDGO_PLUGIN_VERSION").unwrap_or_else(|_| "development".into()),
            granted: [
                "project.read",
                "editor.read",
                "project.write",
                if cfg!(windows) {
                    "process:powershell.exe"
                } else {
                    "process:python3"
                },
            ]
            .iter()
            .map(|s| s.parse().unwrap())
            .collect(),
            subject: ide_extension::ledger::Subject::Path(host.package.clone()),
            host: host.clone(),
            limits,
        },
    )?;
    runtime.activate().map_err(|e| format!("activate: {e:?}"))?;
    let mut results = Vec::new();
    for (command, source, target, kind) in [
        ("export-pdf", "rich.md", "rich.pdf", "pdf"),
        ("export-png-72", "long72.md", "long72.png", "png"),
        ("export-png-300", "long300.md", "long300.png", "png"),
        ("export-png-pages", "pages.md", "pages-001.png", "png"),
        ("export-docx", "word.md", "word.docx", "docx"),
        ("export-html", "html.md", "html.html", "html"),
    ] {
        println!("Running {command} from {source}");
        let start = Instant::now();
        let result = runtime.run_command(command, None, invocation(&root, source));
        let elapsed_ms = start.elapsed().as_millis();
        match result {
            Ok(Some(notice)) => {
                let output = inspect_file(&root.join(target), kind)?;
                let value = serde_json::json!({"command":command,"status":"PASS","elapsed_ms":elapsed_ms,"output":output,"notice":notice});
                println!("{value}");
                results.push(value);
            }
            other => {
                let value = serde_json::json!({"command":command,"status":"FAIL","elapsed_ms":elapsed_ms,"error":format!("{other:?}")});
                println!("{value}");
                results.push(value);
                let report = serde_json::json!({"api":api,"limits":{"memory_bytes":limits.memory_bytes,"fuel":limits.fuel,"timeout_s":limits.timeout.as_secs(),"background_s":limits.background.as_secs()},"results":results,"notices":host.notices.lock().unwrap().clone()});
                std::fs::write(
                    root.join("report.json"),
                    serde_json::to_vec_pretty(&report).unwrap(),
                )
                .map_err(|e| e.to_string())?;
                return Err(format!("{command} failed under real WASM"));
            }
        }
    }

    let mut pdf_number_cases = Vec::new();
    for (stem, setting, expected_pages) in [
        ("numbers-ten", None, 10),
        ("numbers-off", Some(false), 10),
        ("numbers-single", Some(true), 1),
        ("numbers-empty", None, 1),
        ("numbers-empty-off", Some(false), 1),
    ] {
        *host.pdf_page_numbers.lock().unwrap() = setting;
        let source = format!("{stem}.md");
        let path = root.join(format!("{stem}.pdf"));
        let start = Instant::now();
        let result = runtime.run_command("export-pdf", None, invocation(&root, &source));
        if !matches!(result, Ok(Some(_))) {
            return Err(format!("PDF page-number fixture {stem} failed: {result:?}"));
        }
        let pdf = lopdf::Document::load(&path).map_err(|e| e.to_string())?;
        let pages = pdf.get_pages();
        if pages.len() != expected_pages {
            return Err(format!(
                "{stem}: actual PDF page count {} != {expected_pages}",
                pages.len()
            ));
        }
        let enabled = setting.unwrap_or(true);
        for page in pages.values() {
            if pdf
                .get_page_fonts(*page)
                .contains_key(b"MdgoPageNumber".as_slice())
                != enabled
            {
                return Err(format!(
                    "{stem}: PDF footer setting did not reach the actual component"
                ));
            }
        }
        let value = serde_json::json!({
            "path":path, "status":"PASS", "setting":setting, "enabled":enabled,
            "page_count":pages.len(), "elapsed_ms":start.elapsed().as_millis(),
        });
        println!("{value}");
        pdf_number_cases.push(value);
    }
    // The same inputs exported with the PDF setting off must leave other
    // formats unchanged. Their independent verifier compares actual bytes/XML.
    *host.pdf_page_numbers.lock().unwrap() = Some(false);
    for (command, source, target, kind) in [
        ("export-png-72", "long72-off.md", "long72-off.png", "png"),
        ("export-docx", "word-off.md", "word-off.docx", "docx"),
        ("export-html", "html-off.md", "html-off.html", "html"),
    ] {
        let result = runtime.run_command(command, None, invocation(&root, source));
        if !matches!(result, Ok(Some(_))) {
            return Err(format!(
                "{command} with PDF page numbers off failed: {result:?}"
            ));
        }
        let output = inspect_file(&root.join(target), kind)?;
        results.push(serde_json::json!({"command":command,"pdf_page_numbers":false,"status":"PASS","output":output}));
    }
    *host.pdf_page_numbers.lock().unwrap() = None;

    let page_files: Vec<_> = std::fs::read_dir(&root)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_name().to_string_lossy().starts_with("pages-")
                && e.path().extension().is_some_and(|x| x == "png")
        })
        .map(|e| e.path())
        .collect();
    if page_files.len() < 2 {
        return Err("split PNG fixture did not create multiple pages".into());
    }
    let page_outputs: Vec<_> = page_files
        .iter()
        .map(|path| inspect_file(path, "png"))
        .collect::<Result<_, _>>()?;
    let target = root.join("word.docx");
    let sentinel = b"existing-output-preserved";
    std::fs::write(&target, sentinel).map_err(|e| e.to_string())?;
    host.allow_overwrite.store(false, Ordering::SeqCst);
    let denial = runtime.run_command("export-docx", None, invocation(&root, "word.md"));
    if !matches!(denial, Ok(None)) || std::fs::read(&target).map_err(|e| e.to_string())? != sentinel
    {
        return Err(format!("overwrite rejection failed: {denial:?}"));
    }
    results
        .push(serde_json::json!({"command":"overwrite-reject","status":"PASS","preserved":true}));
    host.allow_overwrite.store(true, Ordering::SeqCst);
    let allow = runtime.run_command("export-docx", None, invocation(&root, "word.md"));
    if !matches!(allow, Ok(Some(_))) {
        return Err(format!("overwrite acceptance failed: {allow:?}"));
    }
    let output = inspect_file(&target, "docx")?;
    results.push(serde_json::json!({"command":"overwrite-allow","status":"PASS","output":output}));
    if host.confirms.load(Ordering::SeqCst) != 2 {
        return Err(format!(
            "unexpected confirm count {}",
            host.confirms.load(Ordering::SeqCst)
        ));
    }
    let report = serde_json::json!({"status":"PASS","component":wasm,"api":api,"compile_ms":compile_ms,"limits_enforced":{"memory_bytes":limits.memory_bytes,"fuel_per_call":limits.fuel,"background_fuel_multiplier":limits.background.as_millis()/limits.timeout.as_millis(),"timeout_seconds":limits.timeout.as_secs(),"background_seconds":limits.background.as_secs()},"page_files":page_files,"page_outputs":page_outputs,"pdf_number_cases":pdf_number_cases,"results":results,"confirm_count":host.confirms.load(Ordering::SeqCst),"notices":host.notices.lock().unwrap().clone(),"not_ui_acceptance":true});
    std::fs::write(
        root.join("report.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    println!("SMOKE_PASS {}", root.join("report.json").display());
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("SMOKE_FAIL {error}");
        std::process::exit(1);
    }
}
