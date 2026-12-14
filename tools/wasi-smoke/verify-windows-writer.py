#!/usr/bin/env python3
"""Exercise the production fixed Windows writer against isolated local fixtures.

This is a development test only. The plugin does not need Python on Windows.
Pass a new --output directory; existing directories are never removed.
"""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import subprocess


def b64(value):
    return base64.b64encode(value).decode("ascii")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if os.name != "nt":
        raise SystemExit("this test requires Windows")
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    project = output / "project space 中文"
    project.mkdir()
    outside = output / "project space 中文-other"
    outside.mkdir()
    source_path = Path(__file__).resolve().parents[2] / "src" / "writer.rs"
    source = source_path.read_text(encoding="utf-8")
    script = source.split('const WRITE_WINDOWS_SCRIPT: &str = r#"', 1)[1].split('"#;', 1)[0]
    powershell = Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
    command = [str(powershell), "-NoLogo", "-NoProfile", "-NonInteractive",
               "-Command", script]
    assert all(len(argument.encode("utf-8")) <= 4096 for argument in command[1:])
    records = []

    def invoke(name, target, data, success, encoded_data=None):
        request = b64(str(target).encode("utf-8")) + "\n" + (
            b64(data) if encoded_data is None else encoded_data)
        result = subprocess.run(command, input=request.encode("ascii"), cwd=project,
                                capture_output=True, timeout=20)
        record = {"case": name, "exit_code": result.returncode,
                  "stdout": result.stdout.decode(errors="replace").strip(),
                  "stderr": result.stderr.decode(errors="replace").strip()}
        records.append(record)
        assert (result.returncode == 0) == success, record
        if success:
            assert record["stdout"] == str(len(data)), record
            assert Path(target).read_bytes() == data
        assert not list(project.rglob(".mdgo-*.tmp")), record

    target = project / "chapter $([bad]);'[]+中文.pdf"
    invoke("unicode_spaces_literal_metacharacters", target, bytes(range(256)) * 7, True)
    invoke("atomic_existing_file_replace", target, b"replacement\0\r\n\xff", True)
    nested = project / "nested 目录"
    nested.mkdir()
    invoke("nested_directory", nested / "note+中文.docx", b"PK\x03\x04fixture", True)
    other = outside / "unchanged.pdf"
    other.write_bytes(b"sentinel")
    invoke("outside_project_and_prefix_sibling_rejected", other, b"bad", False)
    assert other.read_bytes() == b"sentinel"
    invoke("relative_destination_rejected", "relative.pdf", b"bad", False)
    assert not (project / "relative.pdf").exists()
    directory = project / "directory.docx"
    directory.mkdir()
    invoke("directory_destination_rejected", directory, b"bad", False)
    assert directory.is_dir()
    invoke("invalid_base64_rejected", project / "invalid.pdf", b"", False, "%%%not-base64")
    assert not (project / "invalid.pdf").exists()

    link = project / "linked directory"
    setup = (
        "$ErrorActionPreference='Stop';"
        "$f=[Console]::In.ReadToEnd().Split([char]10);"
        "$a=[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($f[0]));"
        "$b=[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($f[1]));"
        "New-Item -ItemType Junction -Path $a -Value $b | Out-Null"
    )
    junction = subprocess.run(
        [str(powershell), "-NoLogo", "-NoProfile", "-NonInteractive", "-EncodedCommand",
         b64(setup.encode("utf-16le"))],
        input=(b64(str(link).encode()) + "\n" + b64(str(outside).encode())).encode(),
        cwd=project, capture_output=True, timeout=20)
    assert junction.returncode == 0, junction.stderr.decode(errors="replace")
    invoke("junction_parent_rejected", link / "unchanged.pdf", b"bad", False)
    assert other.read_bytes() == b"sentinel"
    invoke("junction_destination_rejected", link, b"bad", False)

    # Creating a file symlink can require Developer Mode. Junction rejection
    # above is mandatory and does not depend on that machine setting.
    symlink = project / "file-link.pdf"
    try:
        symlink.symlink_to(other)
    except OSError as error:
        records.append({"case": "file_symlink", "status": "not_available",
                        "windows_error": getattr(error, "winerror", None)})
    else:
        invoke("file_symlink_rejected", symlink, b"bad", False)
        assert other.read_bytes() == b"sentinel"

    report = {"powershell": str(powershell), "writer_source": str(source_path),
              "writer_script_sha256": hashlib.sha256(script.encode()).hexdigest(),
              "project": str(project), "cases": records,
              "passed": sum("exit_code" in record for record in records)}
    (output / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2),
                                      encoding="utf-8")
    print(json.dumps(report, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
