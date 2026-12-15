use super::{ExportFormat, Main, command_dpi, perform_export, watermark};
use openidea_plugin::{Error, Invocation, McpProvider, host};
use serde_json::{Value, json};

pub(super) fn settings() -> Value {
    let string =
        |key: &str, default: &str| host::setting_string(key).unwrap_or_else(|| default.into());
    json!({
        "dpi":command_dpi("export-png"),
        "includeNavigation":host::setting_bool("includeNavigation").unwrap_or(true),
        "pdfPageNumbers":host::setting_bool("pdfPageNumbers").unwrap_or(true),
        "watermark":{
            "enabled":host::setting_bool("watermarkEnabled").unwrap_or(false),
            "type":string("watermarkType","Text"),
            "text":string("watermarkText",""),
            "direction":string("watermarkDirection","Up 30°"),
            "size":string("watermarkSize","Medium"),
            "opacity":string("watermarkOpacity","15%").trim_end_matches('%').parse::<u8>().unwrap_or(15),
            "lineSpacing":string("watermarkLineSpacing","Normal"),
            "density":string("watermarkDensity","Standard"),
            "placement":string("watermarkPlacement","Centered")
        }
    })
}

pub(super) fn path(ctx: &Invocation, value: &Value) -> Result<String, Error> {
    let rel = value.as_str().ok_or("需要项目相对路径")?;
    if rel.len() > 4096
        || rel.contains([':', '\\'])
        || rel.chars().any(char::is_control)
        || rel
            .split('/')
            .any(|p| matches!(p, "" | "." | "..") || p.ends_with([' ', '.']))
    {
        return Err(Error::Invalid("请使用项目内相对路径，以 / 分隔".into()));
    }
    let root = ctx.project().ok_or("请先打开项目")?.root()?;
    Ok(format!("{}/{}", root.trim_end_matches('/'), rel))
}

pub(super) fn mark(
    ctx: &Invocation,
    defaults: &Value,
    options: &Value,
) -> Result<Option<watermark::Mark>, Error> {
    let mut config = defaults.clone();
    if let Some(fields) = options.as_object() {
        for (key, value) in fields {
            config[key] = value.clone()
        }
        if !fields.contains_key("enabled") && !fields.is_empty() {
            config["enabled"] = json!(true)
        }
        if fields.contains_key("imagePath") {
            if fields.contains_key("text") || options["type"] == "Text" {
                return Err(Error::Invalid("不能同时指定文字与图片水印".into()));
            }
            config["type"] = json!("Image");
        } else if fields.contains_key("text") {
            if options["type"] == "Image" {
                return Err(Error::Invalid("图片水印不能指定文字".into()));
            }
            config["type"] = json!("Text");
        }
    }
    let bytes = if config["enabled"] == true && !config["imagePath"].is_null() {
        Some(
            ctx.project()
                .ok_or("请先打开项目")?
                .read_bytes(&path(ctx, &config["imagePath"])?)?,
        )
    } else {
        None
    };
    watermark::configured(&config, bytes.as_deref())
}

impl McpProvider for Main {
    fn call(&mut self, tool: &str, arguments: &str, ctx: &Invocation) -> Result<String, Error> {
        // The host checks types, enums, bounds and additionalProperties against the packaged schemas.
        let req: Value = serde_json::from_str(arguments)
            .map_err(|_| Error::Invalid("参数必须是 JSON 对象".into()))?;
        if !req.is_object() {
            return Err(Error::Invalid("参数必须是 JSON 对象".into()));
        }
        // A client argument or user setting cannot attest to host isolation.
        if !self.mcp_root_isolated
            && (tool == "export" || (tool == "watermark_image" && req["action"] == "import"))
        {
            return Err(Error::Denied("MCP_PROJECT_ROOT_ISOLATION_REQUIRED: 当前宿主未声明 MCP 单项目根隔离，请升级 OpenIDEA".into()));
        }
        match tool {
            "status" => {
                let mut cfg = settings();
                let wm = &mut cfg["watermark"];
                wm["textConfigured"] = json!(!wm["text"].as_str().unwrap_or("").trim().is_empty());
                wm.as_object_mut().unwrap().remove("text");
                wm["imageStored"] = json!(watermark::stored()?);
                Ok(json!({"formats":["pdf","png","png-pages","docx","html"],"settings":cfg,"projectRootIsolation":self.mcp_root_isolated,"projectWrite":self.project_write_granted,"version":env!("CARGO_PKG_VERSION")}).to_string())
            }
            "watermark_image" => {
                match req["action"].as_str() {
                    Some("import") => watermark::store(ctx, &path(ctx, &req["path"])?)?,
                    Some("remove") if req.get("path").is_none() => watermark::remove()?,
                    _ => {
                        return Err(Error::Invalid(
                            "导入需提供 path，移除时不要提供 path".into(),
                        ));
                    }
                }
                Ok(json!({"imageStored":req["action"]=="import"}).to_string())
            }
            "export" => {
                if !self.project_write_granted {
                    return Err(Error::Denied("project.write".into()));
                }
                let format = match req["format"].as_str() {
                    Some("pdf") => ExportFormat::Pdf,
                    Some("docx") => ExportFormat::Docx,
                    Some("html") => ExportFormat::Html,
                    Some("png") => ExportFormat::PngLong,
                    Some("png-pages") => ExportFormat::PngPages,
                    _ => return Err(Error::Invalid("不支持的导出格式".into())),
                };
                if format == ExportFormat::Html && req.get("watermark").is_some() {
                    return Err(Error::Invalid("HTML 不支持水印".into()));
                }
                let dpi = match req.get("dpi") {
                    None => command_dpi("export-png"),
                    Some(v) => v
                        .as_u64()
                        .and_then(|n| u32::try_from(n).ok())
                        .filter(|n| super::valid_dpi(*n))
                        .ok_or("不支持的 DPI")?,
                };
                perform_export(ctx, None, format, dpi, Some(&req))?.ok_or(Error::Cancelled)
            }
            _ => Err(Error::NotFound(tool.into())),
        }
    }
}
