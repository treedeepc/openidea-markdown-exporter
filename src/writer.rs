//! Project-scoped binary output. Rendering stays entirely in Rust/Wasm.
//! API 1.22 has no Project::write_bytes; each fixed helper runs in the trusted
//! project through its own declared process capability. Windows uses the
//! operating system's PowerShell, not a separately installed Python runtime.

use base64::{Engine, engine::general_purpose::STANDARD};
use openidea_plugin::{Error, Project};

const MAX_OUTPUT_BYTES: usize = 32 * 1024 * 1024;

// No paths or document data are interpolated into either fixed script.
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

// stdin consists of exactly two ASCII base64 fields: UTF-8 target, then bytes.
// -Command receives this constant script only, never document content; its
// UTF-8 size stays below the SDK's 4096-byte argument limit.
// Literal paths and reparse-point checks keep PowerShell providers, wildcard
// expansion, junctions, symbolic links, and alternate streams out of the writer.
const WRITE_WINDOWS_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$temporary = $null
try {
    $inputText = [Console]::In.ReadToEnd()
    $fields = $inputText.Split([char[]]@([char]10), 2)
    if ($fields.Length -ne 2) { throw 'invalid binary writer input' }
    $utf8 = New-Object System.Text.UTF8Encoding($false, $true)
    $target = $utf8.GetString([Convert]::FromBase64String($fields[0]))
    if ($target -notmatch '^(?:[A-Za-z]:[\\/]|[\\/]{2}[^\\/]+[\\/][^\\/]+[\\/])') {
        throw 'target must be an absolute path'
    }
    $target = [IO.Path]::GetFullPath($target)
    $name = [IO.Path]::GetFileName($target)
    if (!$name -or $name.IndexOfAny([IO.Path]::GetInvalidFileNameChars()) -ge 0) {
        throw 'invalid output file name'
    }
    $rootItem = Get-Item -LiteralPath ([Environment]::CurrentDirectory) -Force
    if (!$rootItem.PSIsContainer) { throw 'project root is not a directory' }
    $root = $rootItem.FullName.TrimEnd([char[]]@('\', '/'))
    $parent = Get-Item -LiteralPath ([IO.Path]::GetDirectoryName($target)) -Force
    if (!$parent.PSIsContainer) { throw 'output parent is not a directory' }
    $parentPath = $parent.FullName.TrimEnd([char[]]@('\', '/'))
    $comparison = [StringComparison]::OrdinalIgnoreCase
    if (!$parentPath.Equals($root, $comparison) -and
        !$parentPath.StartsWith($root + '\', $comparison)) {
        throw 'export destination outside trusted project'
    }
    $node = $parent
    while ($null -ne $node) {
        if (($node.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
            throw 'refusing output through symbolic link or junction'
        }
        $node = $node.Parent
    }
    $target = [IO.Path]::Combine($parent.FullName, $name)
    $existing = Get-Item -LiteralPath $target -Force -ErrorAction SilentlyContinue
    if ($null -ne $existing) {
        if (($existing.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
            throw 'refusing to overwrite symbolic link or junction'
        }
        if ($existing.PSIsContainer) { throw 'target is not a regular file' }
    }
    $data = [Convert]::FromBase64String($fields[1])
    if ($data.Length -gt 33554432) { throw 'binary output exceeds 32 MiB' }
    $temporary = [IO.Path]::Combine($parent.FullName, '.mdgo-' + [Guid]::NewGuid().ToString('N') + '.tmp')
    $stream = New-Object System.IO.FileStream($temporary, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
    try {
        $stream.Write($data, 0, $data.Length)
        $stream.Flush($true)
    } finally {
        $stream.Dispose()
    }
    if ([IO.File]::Exists($target)) {
        [IO.File]::Replace($temporary, $target, [System.Management.Automation.Language.NullString]::Value)
    } else {
        [IO.File]::Move($temporary, $target)
    }
    $temporary = $null
    [Console]::Out.WriteLine($data.Length)
} catch {
    [Console]::Error.WriteLine($_.Exception.Message)
    exit 1
} finally {
    if ($null -ne $temporary -and [IO.File]::Exists($temporary)) {
        [IO.File]::Delete($temporary)
    }
}
"#;

fn windows_project(root: &str) -> bool {
    (root.len() >= 3
        && root.as_bytes()[0].is_ascii_alphabetic()
        && root.as_bytes()[1] == b':'
        && matches!(root.as_bytes()[2], b'/' | b'\\'))
        || root.starts_with("//")
        || root.starts_with("\\\\")
}

fn windows_command(target: &str, bytes: &[u8]) -> (Vec<String>, String) {
    let args = vec![
        "-NoLogo".into(),
        "-NoProfile".into(),
        "-NonInteractive".into(),
        "-Command".into(),
        WRITE_WINDOWS_SCRIPT.into(),
    ];
    let input = format!("{}\n{}", STANDARD.encode(target), STANDARD.encode(bytes));
    (args, input)
}

pub(super) fn write_binary(project: &Project, target: &str, bytes: &[u8]) -> Result<(), Error> {
    if bytes.len() > MAX_OUTPUT_BYTES {
        return Err(Error::Invalid(
            "单个导出文件超过插件的 32 MiB 内存保护上限".into(),
        ));
    }
    // The SDK normalizes Windows drive and UNC roots to C:/... and //server/...
    // even inside WASI. The guest's compile-time OS is always WASI, not Windows.
    let (program, args, input) = if windows_project(&project.root()?) {
        let (args, input) = windows_command(target, bytes);
        ("powershell.exe", args, input)
    } else {
        (
            "python3",
            vec![
                "-I".into(),
                "-c".into(),
                WRITE_BINARY_SCRIPT.into(),
                target.to_owned(),
            ],
            STANDARD.encode(bytes),
        )
    };
    let output = project.run_process(program, &args, Some(&input))?;
    if output.status != Some(0) {
        return Err(Error::Failed(format!(
            "生成文件写入失败（{program} 退出码 {:?}）：{}",
            output.status,
            output.stderr.trim()
        )));
    }
    if output.stdout.trim().parse::<usize>().ok() != Some(bytes.len()) {
        return Err(Error::Failed("写入进程未确认输出字节数".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_comes_from_host_project_root_not_wasi_build() {
        for root in [
            "C:/project",
            "d:\\project",
            "//server/share/project",
            "\\\\server\\share",
        ] {
            assert!(windows_project(root), "{root}");
        }
        for root in ["/project", "/Users/user/docs", "C:relative", "relative"] {
            assert!(!windows_project(root), "{root}");
        }
    }

    #[test]
    fn windows_writer_keeps_paths_and_bytes_out_of_script_arguments() {
        let target = "C:/project space/中文 $([bad]);'[]+.pdf";
        let bytes = b"%PDF-\0\r\n\xff";
        let (args, input) = windows_command(target, bytes);
        assert_eq!(
            &args[..4],
            ["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"]
        );
        assert_eq!(args[4], WRITE_WINDOWS_SCRIPT);
        assert!(args.iter().all(|argument| argument.len() <= 4096));
        assert!(!args[4].contains(target));
        let (path, data) = input.split_once('\n').unwrap();
        assert_eq!(STANDARD.decode(path).unwrap(), target.as_bytes());
        assert_eq!(STANDARD.decode(data).unwrap(), bytes);
    }
}
