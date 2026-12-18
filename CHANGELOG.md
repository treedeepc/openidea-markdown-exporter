# 0.2.9 · 2026-12-18

- Added a guide to organizing notes in Document Vault, reviewing references with Code Atlas and exporting the selected Markdown document.

# 0.2.5 · 2026-12-15

## Plugin overview

- Include the full Apache License 2.0 and OpenIDEA SDK copyright notice in the packaged NOTICE.md.
- The host must declare mcp.project-root-isolation.v1 at activation. Without it, MCP only allows status checks and removal of the saved watermark. Menu exports and settings remain available.
- Add text and image watermarks for PDF, PNG and Word. Expose settings, export and watermark image management through MCP.
- Update the English and Simplified Chinese descriptions with guidance on choosing a format, starting an export, and finding the output.
- Tiled watermarks keep their selected size and repeat past the page edges. The page clips the overflow. Centered watermarks shrink to fit.
- Tiled watermarks leave two ems of clear space perpendicular to the text by default. Choose Compact, Normal, Wide or Extra wide in Watermark line spacing.

# 0.2.4 · 2026-12-14

## PDF page numbers

- Add the PDF page numbers setting, enabled by default, with English and Simplified Chinese labels. Turn it off to omit page footers.
- Center current page / actual total in the existing bottom margin: 1/10 through 10/10, or 1/1 for a single-page or empty document.
- Preserve body pagination, searchable Chinese text, heading bookmarks, and PNG, Word, and HTML output.

# 0.2.3 · 2026-12-14

## Windows binary exports

- Fix PDF, PNG, and Word exports failing on Windows when `python3` is unavailable or its old process approval points to a missing executable. Windows now writes generated binary files through the system PowerShell; Python is not required on Windows.
- Declare platform-specific process permissions as optional. Grant `process:powershell.exe` in the IDE on Windows, or `process:python3` on macOS/Linux. HTML exports do not require either process permission.
- Pass paths and binary content as data to a fixed writer script. Preserve project-boundary checks, overwrite confirmation, rejection of symbolic links and Windows junctions, and temporary-file atomic writes. Chinese names, spaces, and literal command characters are supported without inserting filenames into executable code.
- Preserve PNG long-image and paginated modes, PDF heading outlines, Word automatic tables of contents, and English/Chinese plugin descriptions and release notes.

# 0.2.2 · 2026-12-14

## English and Simplified Chinese

- The plugin description and complete release-note history now follow the IDE language, with English as the default and a matching Simplified Chinese version.
- Keep English source labels and complete Simplified Chinese translations for native export menus, command titles, settings, and permission descriptions.
- Clarify the existing export modes: PNG long images or separate pages, PDF contents navigation through hierarchical heading bookmarks, and editable Word documents with an automatic table of contents.
- Explain that PDF navigation appears in the reader's outline/sidebar, while Word uses a table-of-contents field that may need updating in Word to display page numbers. Export behavior is unchanged.

# 0.2.1 · 2026-12-11

## Context-menu targets and export context

- Show export menus in editor tabs and the project tree only when a single Markdown file is selected; hide them for directories, multiple selections, and other file types.
- Fix an explicit non-Markdown file target incorrectly falling back to another active Markdown file. Invalid targets now report an error directly to avoid exporting the wrong file.
- Preserve format and resolution menus in the Markdown source editor and export of unsaved content. Document the difference between preview-body and source-editor menus in OpenIDEA 0.1.59.

# 0.2.0 · 2026-12-10

This release uses the original md2other implementation as its baseline and completes the document structure, layout, and export options for PDF, PNG, and Word.

- The community release uses plugin ID `treedeep.mdgo` and publisher `treedeep` to satisfy community publisher-ID rules. Early development links using `cn.treedeep.mdgo` must be removed and linked again; they do not update in place.

## Export workflow

- Save PDF, PNG, Word, and HTML beside the current Markdown source by default, using the same base filename.
- Choose the format directly from context menus; remove format-search and output-folder inputs.
- Export unsaved editor content and ask for confirmation before overwriting existing files.
- Both long images and paginated images support **72, 96, 150, 200, and 300 DPI**. The default is **150 DPI** and can be adjusted in settings.

## PDF and PNG

- Add Chinese text, bold, italic, strikethrough, inline code, links, nested lists, task items, and block quotes.
- Support table alignment, column spans, multiple header rows, repeated headers across pages, and table captions.
- Support Kotlin, Java, JSON, and shell syntax highlighting, plus local, data-URI, and authorized network images.
- Preserve searchable, selectable, and copyable PDF text, with hierarchical heading bookmarks.
- Lay out PNG long images continuously; paginated mode writes numbered A4 images.
- Fix Chinese font mapping, image loading, and binary-file writing. Missing images retain visible placeholders while the rest of the content still exports.

## Word

- Create editable paragraphs, text, tables, links, and embedded images.
- Support heading navigation, an automatic table-of-contents field, ordered-list start numbers, repeated table headers, column spans, and code colors.
- Retain SVG vector images; PDF and PNG display an SVG placeholder.

## Plugin information and package

- Use the original md2other light and dark theme icons.
- Email: **shushen@treedeep.cn**.
- Website: **https://treedeep.cn**.
- Compatible with OpenIDEA 0.1.59 / plugin API 1.22.
