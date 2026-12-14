#!/usr/bin/env python3
"""Run the actual plugin component in the official OpenIDEA 1.22 runtime.

Creates only a fresh test project and an isolated build directory. It never
reads or changes installed OpenIDEA grants, trust records, or configuration.
"""
from pathlib import Path
import argparse
import hashlib
import importlib.util
import json
import os
import sys
import tomllib
import re
import shutil
import subprocess
import tempfile

PROJECT = Path(__file__).resolve().parents[2]
HERE = Path(__file__).resolve().parent
REVISION = "d63a0b9"

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--sdk-root", type=Path, help="Official OpenIDEA checkout at d63a0b9 (v0.1.59)")
    p.add_argument("--wasm", type=Path, default=PROJECT/"dist/plugin.wasm")
    p.add_argument("--output", type=Path, required=True, help="New, nonexistent test project directory")
    p.add_argument("--target-dir", type=Path, default=Path(tempfile.gettempdir())/"mdgo-wasi-harness-target")
    p.add_argument("--cargo", type=Path, help="Cargo executable for the development harness")
    p.add_argument("--harness-exe", type=Path, help="Reuse an already built matching harness without compiling")
    p.add_argument("--online", action="store_true", help="Allow Cargo to fetch missing official dependencies")
    args = p.parse_args()
    if os.name == "nt" and any(importlib.util.find_spec(name) is None for name in ("pypdf", "pypdfium2", "PIL")):
        p.error("Windows artifact verification needs pypdf, pypdfium2 and Pillow in this development Python environment; the installed plugin itself does not need Python")
    sdk = args.sdk_root
    if sdk is None:
        candidates = sorted((Path.home()/".cargo/git/checkouts").glob(f"openidea-*/{REVISION}"))
        if len(candidates) != 1:
            p.error("Pass --sdk-root with the official OpenIDEA v0.1.59 source checkout")
        sdk = candidates[0]
    sdk = sdk.resolve()
    revision = subprocess.check_output(["git","-C",str(sdk),"rev-parse","HEAD"], text=True).strip()
    if not revision.startswith(REVISION):
        p.error(f"SDK revision must be {REVISION}, got {revision}")
    if args.output.exists():
        p.error("--output must not exist; existing data is never removed")
    wasm = args.wasm.resolve()
    payload = wasm.read_bytes()
    sha256 = hashlib.sha256(payload).hexdigest()
    work = Path(tempfile.mkdtemp(prefix="mdgo-wasi-harness-"))
    (work/"src").mkdir()
    (work/"component").mkdir()
    snapshot = work/"component/plugin.wasm"
    snapshot.write_bytes(payload)
    for name in ("src/main.rs","src/host_impl.rs","inspect-pdf.swift","verify-artifacts.py","verify-pdf-page-numbers.py"):
        shutil.copyfile(HERE/name,work/name)
    source = (PROJECT/"src/writer.rs").read_text(encoding="utf-8")
    for constant, filename in [
        ("WRITE_BINARY_SCRIPT", "writer-script.py"),
        ("WRITE_WINDOWS_SCRIPT", "writer-script.ps1"),
    ]:
        writer = re.search(r'const ' + constant + r': &str = r#"(.*?)"#;', source, re.S)
        if writer is None:
            p.error(f"Could not locate {constant} in src/writer.rs")
        (work/filename).write_text(writer.group(1), encoding="utf-8", newline="\n")
    dependencies = "\n".join(
        f'{name}={{path={json.dumps(str(sdk/"crates"/name))}}}'
        for name in ("ide-plugin","ide-core","ide-extension")
    )
    (work/"Cargo.toml").write_text(
        '[package]\nname="mdgo-wasi-harness"\nversion="0.1.0"\nedition="2024"\n'
        '[workspace]\n[dependencies]\n' + dependencies +
        '\nserde_json="1"\nbase64="0.22"\npng="0.18.1"\n'
        'lopdf={version="0.31.0",default-features=false,features=["nom_parser"]}\n'
        '[profile.dev]\ndebug=0\n'
    )
    shutil.copyfile(sdk/"Cargo.lock",work/"Cargo.lock")
    target = args.target_dir.resolve()
    executable = args.harness_exe
    if executable is None:
        cargo = args.cargo or shutil.which("cargo") or Path.home()/".cargo/bin/cargo.exe"
        command = [str(cargo), "build", "--jobs", "2", "--target-dir", str(target),
                   "--message-format", "json-render-diagnostics",
                   "--config", f'build.build-dir={json.dumps(str(target/"build"))}']
        if not args.online:
            command.append("--offline")
        build_log = work/"build-artifacts.jsonl"
        with build_log.open("w", encoding="utf-8") as log:
            subprocess.run(command, cwd=work, stdout=log, check=True)
        for line in build_log.read_text(encoding="utf-8").splitlines():
            try:
                item = json.loads(line)
            except json.JSONDecodeError:
                continue
            if item.get("reason") == "compiler-artifact" and item.get("executable"):
                executable = Path(item["executable"])
        if executable is None:
            p.error("Cargo did not report the harness executable")
    if os.name != "nt":
        subprocess.run([
            "/usr/bin/swiftc", "-module-cache-path", str(work/"swift-module-cache"),
            str(work/"inspect-pdf.swift"), "-o", str(work/"inspect-pdf")
        ], check=True)
    environment = dict(os.environ)
    manifest = tomllib.loads((PROJECT/"plugin.toml").read_text(encoding="utf-8"))
    environment["MDGO_PLUGIN_VERSION"] = manifest["version"]
    result = subprocess.run([str(executable), str(snapshot), str(args.output.resolve())],
                            env=environment)
    output = args.output.resolve()
    if output.is_dir():
        shutil.copyfile(snapshot,output/"input-plugin.wasm")
        (output/"component-input.json").write_text(json.dumps({
            "source_path":str(wasm),"snapshot_path":str(snapshot),"bytes":len(payload),
            "sha256":sha256,"sdk_revision":revision,"harness_executable":str(executable),
        },indent=2)+"\n")
    if result.returncode:
        raise SystemExit(result.returncode)
    subprocess.run([sys.executable,str(work/"verify-artifacts.py"),str(output)],check=True)
    print(f"PASS: {output/'report.json'}")
    print(f"PASS: {output/'artifact-verification.json'}")
    print(f"Isolated harness source/build setup: {work}")

if __name__ == "__main__":
    main()
