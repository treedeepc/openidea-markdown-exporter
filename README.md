# Markdown Exporter for OpenIDEA

[English](README.md) · [简体中文](README.zh-CN.md)

**Author: TreeDeep <shushen@treedeep.cn>**

**Website: https://treedeep.cn**

**Plugin ID: treedeep.mdgo**

**Version: 0.2.9 · Minimum plugin API: 1.22 (OpenIDEA 0.1.59)**

**Source:** https://github.com/treedeepc/openidea-markdown-exporter

**License:** MIT for original source code; fonts and third-party components retain their own licenses. See [NOTICE.md](NOTICE.md).

Export Markdown as **PDF with a navigable outline (hierarchical heading bookmarks)**, **PNG long images or separate pages**, **editable Word documents with an automatic table of contents**, or offline HTML. The plugin description, release notes, native export menus, and settings labels follow the IDE language, with English and Simplified Chinese supported.

PDF, PNG, and Word use a shared rich-text model based on the actual behavior of the original md2other implementation. Conversion runs locally and requires no Chrome, Pandoc, Office, Java, or online conversion service. Windows uses the system PowerShell for IDE-authorized atomic writes of binary files and does not require Python. macOS and Linux retain the Python 3 writer. Rendering and PNG compression run entirely in the plugin.


## Using Document Vault, Code Atlas and Markdown Exporter together

Open `首页.md` in **Document Vault** and link a note with `[First note](笔记/第一篇笔记.md)`. Right-click the home page or folder in the project tree and choose **Atlas: Analyze Current** to inspect links and backlinks. Open the note you want to share and use **Markdown Exporter** to create a PDF, PNG, editable Word document or offline HTML.

Each plugin works independently. They share ordinary Markdown files in the project. Encrypted `.oivault` files are excluded from analysis and export.

## Add a watermark

Enable the watermark in Export Settings. Enter a line of text or choose Image and import a PNG or JPEG from the current project (up to 4 MiB, 8 megapixels and 8192 pixels per side). One image is stored locally across projects and can be removed at any time.

Choose the direction, opacity and placement. Tiled mode targets 2, 6, 12 or 24 copies per A4 page. Watermark size is independent of tile density. Text targets 12, 20 or 32 pt and images target a long edge of 120, 200 or 320 pt. Fewer copies are placed to avoid overlap. Tiled watermarks keep their selected size and repeat past the page edges. The page clips the overflow. Centered watermarks shrink to fit. Tiled watermarks leave two ems of clear space perpendicular to the text by default. Choose Compact, Normal, Wide or Extra wide in Watermark line spacing. Watermarks repeat on pages and along long images. Word puts them behind the body using a header, so opaque content can cover them. HTML remains unmarked.

## Export through MCP

The host must declare mcp.project-root-isolation.v1 at activation. Without it, MCP only allows status checks and removal of the saved watermark. Menu exports and settings remain available.

Enable the MDGo tools in the OpenIDEA MCP server. Use status to check settings, export to generate files, and watermark_image to manage the saved image. Export options apply to one call and overwriting is off by default.

`treedeep_mdgo__status` · `treedeep_mdgo__export` · `treedeep_mdgo__watermark_image`

```json
{"path":"docs/guide.md","format":"pdf","watermark":{"text":"DRAFT","placement":"Tiled","opacity":15}}
```

## Usage

Right-click in the Markdown **source editor**, or right-click a single `.md` or `.markdown` file in an editor tab or the project tree:

- **Markdown Export**: PDF, Word DOCX, HTML, and export settings.
- **Export PNG Long Image**: directly select 72, 96, 150, 200, or 300 DPI.
- **Export PNG Pages**: directly select 72, 96, 150, 200, or 300 DPI.

The Markdown preview body in OpenIDEA 0.1.59 does not expose a plugin context-menu extension point. While previewing, right-click the file's tab or project-tree entry, or switch to the source editor. The source-editor menu uses the current editor; tab and project-tree menus use the file you right-clicked. An invalid target never falls back to exporting another active file.

Choose the format and resolution in native menus. No format-search field or output-folder prompt is needed. All exports are saved beside the Markdown source by default:

    docs/readme.md
    docs/readme.pdf
    docs/readme.png
    docs/readme-001.png
    docs/readme-002.png
    docs/readme.docx
    docs/readme.html

Existing files require overwrite confirmation. Unsaved editor content is included in the export. Paginated images use numbered files in the source folder.

**Export Settings** lets you adjust the default PNG resolution (150 DPI), **Table of contents / bookmarks**, and **PDF page numbers** (both enabled by default). The default PNG commands in command search use this setting; a DPI-specific context-menu action always uses its selected value.

## Content supported in PDF, PNG, and Word

- Headings, paragraphs, mixed Chinese and English text, bold, italic, bold italic, strikethrough, inline code, line breaks, and links.
- Nested ordered and unordered lists, custom ordered-list start numbers, task items, nested block quotes, and horizontal rules.
- Real table cells, alignment, headers, borders, alternating row colors, and the original Flexmark table features: multiple header rows, column spans, captions, and additional data columns.
- Offline syntax highlighting for Kotlin, Java, JSON, and shell; unknown languages retain their source text.
- Local and data-URI images, plus HTTP(S) images authorized by the IDE. Missing or failed images show a visible placeholder while the rest of the document still exports.
- Raw HTML is displayed as text. Standalone HTML horizontal rules and text inside fenced code blocks are handled separately; Markdown scripts are never executed.

### PDF: navigable contents through heading bookmarks

A4 pages with 18 mm margins and bundled Chinese regular and bold fonts. Text remains searchable, selectable, and copyable; embedded fonts are subset to the glyphs actually used. Headings produce a hierarchical outline that links to the corresponding page and position. This is the PDF reader's sidebar navigation, not an additional contents page in the document body. Links are supported, layout tries to keep headings with the following paragraph, and tables repeat their headers across pages.

**PDF page numbers** prints the current page and actual total, such as **1/10**, **2/10**, and **10/10**, centered in the existing bottom margin. A single-page or empty document displays **1/1**. Turn the setting off to omit the footer. This PDF-only setting is independent of heading bookmarks and does not change document pagination or PNG, Word, and HTML output.

### PNG: long images and paginated export

Uses the same rich-text layout as PDF. **Paginated export** produces separate A4 images; **long-image export** lays content out continuously without stitching together A4 screenshots with top and bottom margins. All five DPI levels are available directly, and images include physical-resolution metadata. Rendering and encoding use bounded bands to avoid allocating one huge canvas for the entire long image.

### Word: editable documents with an automatic table of contents

Creates structured DOCX files with editable paragraphs, text, tables, and links. Supports heading navigation, an automatic table-of-contents field for heading levels 1–3, repeated table headers, column spans, code colors, and embedded images. The file requests a field update when opened. If Word does not populate the contents and page numbers automatically, update the table of contents in Word. Fonts are selected from the system fonts and fallback names recorded in the document.

The **Table of contents / bookmarks** setting controls PDF heading bookmarks and the Word table of contents.

SVG support matches the original md2other: **Word retains SVG vector resources; PDF and PNG do not rasterize SVG and display a placeholder at its position.** The original implementation also does not render mathematical formulas or Mermaid diagrams.

## Images and permissions

Required permissions are `project.read`, `editor.read`, and `project.write`. The project must be trusted. For PDF, PNG, and DOCX, approve the platform-specific optional process permission in Settings › Plugins: `process:powershell.exe` on Windows, or `process:python3` on macOS/Linux. Windows uses the operating system's PowerShell; installing or configuring Python is unnecessary. After upgrading an older Windows installation, grant the new PowerShell permission even if the old Python permission was selected. HTML does not require either process permission.

Binary writes use a fixed script with no network access. Paths and file contents are passed only as data, never inserted into executable code. The helper checks the project boundary, refuses symbolic links and Windows junctions, and atomically replaces the file through a temporary file. Existing output still requires the normal overwrite confirmation.

Network-image permissions are optional. For HTTPS images, the IDE asks for authorization per host. Unencrypted external HTTP images require an exact host in **Allowed HTTP image host** and the corresponding permission. Images outside the project and unapproved network addresses remain subject to IDE boundaries; a visible placeholder is used when permission is unavailable. The binary writer does not bypass these permissions.

Image paths support relative paths, absolute paths within the project, file URIs, UTF-8 percent encoding, spaces, and plus signs. Network downloads use at most four concurrent requests, a 10-second transfer limit per image, and a 30-second transfer limit per batch; time spent waiting for host authorization is excluded. Original images are limited to 15 MiB each and resources to 32 MiB in total. Raster images also have dimension and decoded-memory safeguards.

The OpenIDEA Wasm runtime has limited memory. Long images are capped at 30,000 pixels in height; a single binary export at 32 MiB; and the compressed output of a PNG batch at 64 MiB. If a limit is reached, the plugin asks you to lower the DPI, reduce image size, or split the document. HTML uses the IDE text-write API and is limited to 16 MiB per file.

## Build and validation

Requires Rust, the `wasm32-wasip2` target, and an `openidea-plugin` tool compatible with OpenIDEA 0.1.59.

    cargo fmt --all --check
    cargo test --lib
    openidea-plugin build
    openidea-plugin check
    openidea-plugin pack . --out treedeep.mdgo-0.2.9.oiplugin

Development directories can be registered with `openidea-plugin link`, followed by a rescan/reload in the IDE plugin settings. Unsigned packages support local installation. Standalone signed packages require the market index to contain the registered `treedeep` publisher public key.

`examples/parity_export.rs` and `tests/fixtures` provide real-file generation and structural verification. Validation reports distinguish native rendering, execution in the official Wasm runtime, and IDE UI interaction. Packages do not include tests, examples, build caches, the original Kotlin project, a Java runtime, or Rust source.

The light and dark icons come from the original md2other resources. Bundled Noto Sans SC regular and bold fonts are stored with lossless Brotli compression and preserve the full glyph set. Their license is included below.

## Noto Sans SC font license

Copyright 2014-2021 Adobe (http://www.adobe.com/), with Reserved Font Name 'Source'

This Font Software is licensed under the SIL Open Font License, Version 1.1.
This license is copied below, and is also available with a FAQ at:
https://scripts.sil.org/OFL


-----------------------------------------------------------
SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007
-----------------------------------------------------------

PREAMBLE
The goals of the Open Font License (OFL) are to stimulate worldwide
development of collaborative font projects, to support the font creation
efforts of academic and linguistic communities, and to provide a free and
open framework in which fonts may be shared and improved in partnership
with others.

The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves. The
fonts, including any derivative works, can be bundled, embedded,
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works. The fonts and derivatives,
however, cannot be released under any other type of license. The
requirement for fonts to remain under this license does not apply
to any document created using the fonts or their derivatives.

DEFINITIONS
"Font Software" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such. This may
include source files, build scripts and documentation.

"Reserved Font Name" refers to any names specified as such after the
copyright statement(s).

"Original Version" refers to the collection of Font Software components as
distributed by the Copyright Holder(s).

"Modified Version" refers to any derivative made by adding to, deleting,
or substituting -- in part or in whole -- any of the components of the
Original Version, by changing formats or by porting the Font Software to a
new environment.

"Author" refers to any designer, engineer, programmer, technical
writer or other person who contributed to the Font Software.

PERMISSION & CONDITIONS
Permission is hereby granted, free of charge, to any person obtaining
a copy of the Font Software, to use, study, copy, merge, embed, modify,
redistribute, and sell modified and unmodified copies of the Font
Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components,
in Original or Modified Versions, may be sold by itself.

2) Original or Modified Versions of the Font Software may be bundled,
redistributed and/or sold with any software, provided that each copy
contains the above copyright notice and this license. These can be
included either as stand-alone text files, human-readable headers or
in the appropriate machine-readable metadata fields within text or
binary files as long as those fields can be easily viewed by the user.

3) No Modified Version of the Font Software may use the Reserved Font
Name(s) unless explicit written permission is granted by the corresponding
Copyright Holder. This restriction only applies to the primary font name as
presented to the users.

4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
Software shall not be used to promote, endorse or advertise any
Modified Version, except to acknowledge the contribution(s) of the
Copyright Holder(s) and the Author(s) or with their explicit written
permission.

5) The Font Software, modified or unmodified, in part or in whole,
must be distributed entirely under this license, and must not be
distributed under any other license. The requirement for fonts to
remain under this license does not apply to any document created
using the Font Software.

TERMINATION
This license becomes null and void if any of the above conditions are
not met.

DISCLAIMER
THE FONT SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT
OF COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT. IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM
OTHER DEALINGS IN THE FONT SOFTWARE.


## printpdf MIT license

MIT License

Copyright (c) 2017 Felix Schütt

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.


## Release information

The official community repository requires publisher IDs without dots. The first community release uses `treedeep.mdgo` (publisher `treedeep`) rather than the development ID `cn.treedeep.mdgo`. OpenIDEA treats these as different plugin IDs.

Initial community release: https://github.com/treedeepc/openidea-markdown-exporter/releases/tag/v0.2.0

Community registration: https://github.com/l0ng-ai/openidea-plugins. **Process permissions require explicit IDE authorization.** Approve `process:powershell.exe` on Windows or `process:python3` on macOS/Linux. The plugin uses the approved program only for a fixed atomic binary writer within the trusted project, without network access.
