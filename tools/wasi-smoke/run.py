#!/usr/bin/env python3
"""Run the actual plugin component in the official OpenIDEA 1.22 runtime.

Creates only a fresh test project and an isolated build directory. It never
reads or changes installed OpenIDEA grants, trust records, or configuration.
"""
from pathlib import Path
import argparse
import hashlib
import json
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
    p.add_argument("--target-dir", type=Path, default=Path("/tmp/mdgo-wasi-harness-target"))
    p.add_argument("--online", action="store_true", help="Allow Cargo to fetch missing official dependencies")
    args = p.parse_args()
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
    for name in ("src/main.rs","src/host_impl.rs","inspect-pdf.swift","verify-artifacts.py"):
        shutil.copyfile(HERE/name,work/name)
    source = (PROJECT/"src/lib.rs").read_text()
    writer = re.search(r'const WRITE_BINARY_SCRIPT: &str = r#"(.*?)"#;',source,re.S)
    if writer is None:
        p.error("Could not locate the fixed binary writer in src/lib.rs")
    (work/"writer-script.py").write_text(writer.group(1))
    dependencies = "\n".join(
        f'{name}={{path={json.dumps(str(sdk/"crates"/name))}}}'
        for name in ("ide-plugin","ide-core","ide-extension")
    )
    (work/"Cargo.toml").write_text(
        '[package]\nname="mdgo-wasi-harness"\nversion="0.1.0"\nedition="2024"\n'
        '[workspace]\n[dependencies]\n' + dependencies +
        '\nserde_json="1"\n[profile.dev]\ndebug=0\n'
    )
    shutil.copyfile(sdk/"Cargo.lock",work/"Cargo.lock")
    target = args.target_dir.resolve()
    command = ["cargo","build","--target-dir",str(target),
               "--config",f'build.build-dir={json.dumps(str(target/"build"))}']
    if not args.online:
        command.append("--offline")
    subprocess.run(command,cwd=work,check=True)
    subprocess.run([
        "/usr/bin/swiftc","-module-cache-path",str(work/"swift-module-cache"),
        str(work/"inspect-pdf.swift"),"-o",str(work/"inspect-pdf")
    ],check=True)
    result = subprocess.run([str(target/"debug/mdgo-wasi-harness"),str(snapshot),str(args.output.resolve())])
    output = args.output.resolve()
    if output.is_dir():
        shutil.copyfile(snapshot,output/"input-plugin.wasm")
        (output/"component-input.json").write_text(json.dumps({
            "source_path":str(wasm),"snapshot_path":str(snapshot),"bytes":len(payload),
            "sha256":sha256,"sdk_revision":revision,
        },indent=2)+"\n")
    if result.returncode:
        raise SystemExit(result.returncode)
    subprocess.run(["python3",str(work/"verify-artifacts.py"),str(output)],check=True)
    print(f"PASS: {output/'report.json'}")
    print(f"PASS: {output/'artifact-verification.json'}")
    print(f"Isolated harness source/build setup: {work}")

if __name__ == "__main__":
    main()
