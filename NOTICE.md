# Third-party components and licenses

This repository uses third-party libraries and font assets under their
respective licenses. The top-level `LICENSE` (MIT) covers our original plugin
source; it does **not** replace third-party licenses.

| Component | Use | License and attribution |
| --- | --- | --- |
| Noto Sans SC Regular and Bold, compressed in `assets/` | Chinese PDF/PNG rendering | SIL Open Font License 1.1; `assets/OFL.txt` contains the full text and copyright notice. The `.ttf.br` files are lossless compressed font data. |
| `printpdf` 0.7.0, patched WASI build in `vendor/printpdf` | PDF generation | MIT, Copyright (c) 2017 Felix Schütt; `vendor/printpdf/LICENSE`. The vendored copy includes a WASI clock compatibility fix and the extensions necessary for this exporter. |
| Bundled ICC color profiles in `vendor/printpdf/assets/` | Upstream printpdf source assets | Original upstream distribution and its `Color Profile Bundling License_10.15.08.pdf` are retained without re-licensing. |
| Cargo dependencies | Rust Markdown parsing, DOCX, image codecs and WASM SDK | Refer to the exact version and source in `Cargo.lock` and each dependency's own `Cargo.toml` / LICENSE from crates.io or GitHub. |

No third-party font file is distributed as a separate download: only compressed
bundles in source and the fonts embedded inside the compiled WASM package.
Do not rename the fonts in a manner that violates their Reserved Font Names.
