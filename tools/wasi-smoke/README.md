# Actual WASM smoke test

This development-only runner executes the built dist/plugin.wasm in the official
OpenIDEA **v0.1.59 / d63a0b9 / API 1.22** ide-plugin::Runtime. It does not launch
or configure the installed IDE. These files are not included in the plugin package.

## Prerequisites and command

On macOS, use the existing official SDK checkout, Rust/Cargo, /usr/bin/python3,
Pillow, qpdf, and the Apple Swift/PDFKit tools. Build the plugin before this test.
The output directory must be new; the runner never removes existing data.

~~~sh
python3 tools/wasi-smoke/run.py --output /tmp/mdgo-wasi-smoke-review
~~~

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

- PDF with bookmarks.
- Continuous PNG at 72 and 300 DPI.
- A4 page PNGs at 150 DPI, producing multiple pages.
- Editable DOCX with TOC, repeated table headers, a PNG, and a native SVG.
- Existing DOCX output: rejecting overwrite preserves a sentinel; accepting
  overwrite produces a new valid document. Exactly two confirmations are expected.

Pillow fully decodes every PNG and checks resolution metadata and nonwhite content;
all PNG chunk CRCs are checked. qpdf and PDFKit independently open the PDF and
verify its pages, Chinese text, final marker, and bookmark root. Python's ZIP and
XML parsers validate DOCX parts, hyperlinks, TOC, table metadata, text preservation,
and both image formats.

## Runtime and host boundary

RuntimeSetup receives Limits::default() unchanged: 256 MiB linear memory,
5 billion fuel and a 5 second ordinary-call budget; official task APIs enable the
normal 60 second background budget and its fuel scaling/renewal. Success establishes
that these fixtures ran under the enforced limits. Public runtime APIs do not expose
peak linear-memory use or exact consumed fuel, and the reports do not invent them.
Compilation time is recorded separately from export command duration.

Only project.read, editor.read, project.write, and process:python3 are granted
inside this isolated test runtime. Project reading and existence checks use the
official runtime's project sandbox. The test host accepts only the current plugin's
exact fixed binary-writer script, the four expected Python arguments, an empty added
environment, /usr/bin/python3, and the test root as both working directory and
output parent. It rejects output symlinks. Unused host operations return an explicit
error or panic if unexpectedly called; no generic success mock substitutes for them.

This is actual WASM runtime and output validation, **not IDE installation, trust
dialog, icon/menu, Microsoft Word rendering, or other UI acceptance**.
