# Markdown Exporter 0.2.0 validation

Validation basis: the original Kotlin `md2other` implementation and the
`tests/fixtures/` Markdown documents in this repository.

- 55 Rust unit tests passed for Markdown model, extended tables, raster output,
  editable DOCX, PDF text mapping, image assets, permissions and output paths.
- WASM component checked against OpenIDEA plugin API **1.22**.
- Official WASM runtime harness tested PDF, DOCX, 72-DPI and 300-DPI continuous
  PNG, 150-DPI paginated PNG, and reject/allow overwrite flows under the
  default 256-MiB memory limit.
- Independent readers confirmed PNG pixels and DPI metadata; readable Chinese
  PDF text, page geometry and bookmarks; and valid DOCX XML, tables, repeat
  headers, SVG/PNG media, hyperlinks and an automatic TOC field.
- The release archive contains only the release manifest, component, icons,
  localization, settings, changelog, README, NOTICE, LICENSE and signature.

**Limitations:** No end-to-end human acceptance has yet been performed in the
running OpenIDEA user interface. SVG is retained as a vector resource in Word;
PDF and PNG show its placeholder rather than rasterizing it. Missing or blocked
images generate a warning and do not discard document content. Large files are
subject to WASM memory, export size and maximum PNG image-height limits.

Build/verify locally:

```sh
cargo fmt --all --check
cargo test --lib --locked
openidea-plugin build
openidea-plugin check
```

The full local test artifacts are intentionally **not** committed to the public
repository. Tests and reproducible fixture sources remain in `tests/`.
