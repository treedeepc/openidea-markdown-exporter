# Actual WASM smoke test

This development-only runner executes the built dist/plugin.wasm in the official
OpenIDEA **v0.1.59 / d63a0b9 / API 1.22** ide-plugin::Runtime. It does not launch
or configure the installed IDE. These files are not included in the plugin package.

## Prerequisites and command

Use the existing official SDK checkout, Rust/Cargo, and a Python 3.11+ interpreter
for this development runner. On Windows, install the pinned pypdf, pypdfium2,
and Pillow development requirements from `requirements-windows.txt` in that test
environment. They independently check PDF text, outlines, footer positions, and
actual PDF rasterization; none is a plugin runtime dependency. Build the plugin before this test. The Windows
plugin itself does not require Python; the isolated host invokes the operating
system's PowerShell with the production fixed script. On macOS, the additional
artifact checks use /usr/bin/python3, Pillow, qpdf, and Apple Swift/PDFKit.
The output directory must be new; the runner never removes existing data.

~~~sh
python3 tools/wasi-smoke/run.py --output /tmp/mdgo-wasi-smoke-review
~~~

On Windows, pass a fresh output path containing spaces and Chinese characters
to exercise the actual component boundary:

~~~powershell
python -m venv target\wasi-smoke-env
.\target\wasi-smoke-env\Scripts\python.exe -m pip install -r tools\wasi-smoke\requirements-windows.txt
.\target\wasi-smoke-env\Scripts\python.exe tools/wasi-smoke/run.py --output "target/wasi Windows 中文" --target-dir "target/wasi-harness"
~~~

Use `--cargo` if Cargo is not on the runner's PATH. `--harness-exe` can reuse a
matching previously built harness without recompiling. The runner snapshots the
component and records its hash and the actual harness executable. The development
test never reads or changes the installed IDE's authorization records.

The fixed Windows writer also has a small direct system-PowerShell regression:

~~~powershell
.\target\wasi-smoke-env\Scripts\python.exe tools/wasi-smoke/verify-windows-writer.py --output "target/writer Windows 中文"
~~~

It checks binary fidelity, literal Unicode/space/metacharacter paths, replacement,
nested destinations, and rejection of outside paths, invalid data, directories,
and junctions. File-symlink checks are explicitly marked unavailable when Windows
requires privileges that the test process does not have.

The SDK checkout is discovered under Cargo's Git cache, or can be selected with
--sdk-root /path/to/openidea-at-d63a0b9. Missing Cargo dependencies fail offline
by default; --online explicitly allows fetching them. The default isolated
Cargo target is /tmp/mdgo-wasi-harness-target, with a separately configured
build directory so a global Cargo configuration cannot lock the plugin build.

The runner snapshots the component before loading it and saves its SHA-256.
The JSON reports identify the actual input component and preserved test artifacts.

## What it checks

The same runtime instance sequentially exports a Chinese Markdown fixture with
styles, lists, tasks, code, a local PNG, long tables, multiple header rows, merged
cells, extra cells, a caption, and an end-of-document marker:

- PDF with bookmarks and default page numbers.
- Naturally paginated 10-page PDFs with page numbers on and off, one-page text,
  and empty documents with both settings. The footer must read 1/N through N/N.
- The same PNG, Word, and HTML input with the PDF setting disabled; PNG/HTML
  bytes and every DOCX package member must remain unchanged.
- Continuous PNG at 72 and 300 DPI.
- A4 page PNGs at 150 DPI, producing multiple pages.
- Editable DOCX with TOC, repeated table headers, a PNG, and a native SVG.
- Existing DOCX output: rejecting overwrite preserves a sentinel; accepting
  overwrite produces a new valid document. Exactly two confirmations are expected.

The native png decoder fully decodes every PNG and checks resolution metadata
and nonwhite content; Python also checks every PNG chunk CRC. The native lopdf
parser reads PDF page contents, text drawing operations, and heading bookmarks.
On Windows, pypdf independently verifies the exact end marker, all 55 Chinese
table rows, and the two-level outline; its version and the PDF SHA-256 are recorded.
`verify-pdf-page-numbers.py` also checks each footer's text matrix and Helvetica
advance widths, and obtains actual glyph bounding boxes from PDFium. Every page
is rasterized: the bottom margin contains text only when numbering is enabled.
First/last-page PNG previews are saved under `previews/`. The on/off 10-page
fixtures must retain identical body content streams and all 300 Chinese paragraphs,
including the source CJK/radical aliases. Results are saved in
`pdf-page-number-verification.json` with parser versions and PDF hashes.
On macOS, Pillow, qpdf, and PDFKit provide additional independent image/PDF checks,
including Chinese text and the final marker. Python's ZIP and
XML parsers validate DOCX parts, hyperlinks, TOC, table metadata, text preservation,
and both image formats.

## Runtime and host boundary

RuntimeSetup receives Limits::default() unchanged: 256 MiB linear memory,
5 billion fuel and a 5 second ordinary-call budget; official task APIs enable the
normal 60 second background budget and its fuel scaling/renewal. Success establishes
that these fixtures ran under the enforced limits. Public runtime APIs do not expose
peak linear-memory use or exact consumed fuel, and the reports do not invent them.
Compilation time is recorded separately from export command duration.

Only project.read, editor.read, project.write, and the current platform's writer
permission are granted inside this isolated test runtime: process:powershell.exe
on Windows or process:python3 on macOS. Project reading and existence checks use
the official runtime's project sandbox. The test host accepts only the exact
production fixed script and arguments, an empty added environment, the system
PowerShell (Windows) or /usr/bin/python3 (macOS), and the test root as both working
directory and output parent. It rejects output symlinks. Unused host operations return an explicit
error or panic if unexpectedly called; no generic success mock substitutes for them.

This is actual WASM runtime and output validation, **not IDE installation, trust
dialog, icon/menu, Microsoft Word rendering, or other UI acceptance**.
