# Markdown Exporter

**Turn project notes into a document for review, a guide to share in chat, or a reference to read offline.**

Markdown Exporter converts Markdown to PDF, PNG, Word, or HTML directly in OpenIDEA. Conversion runs locally without uploading your files or requiring a browser or Office installation.

## Using Document Vault, Code Atlas and Markdown Exporter together

Open `首页.md` in **Document Vault** and link a note with `[First note](笔记/第一篇笔记.md)`. Right-click the home page or folder in the project tree and choose **Atlas: Analyze Current** to inspect links and backlinks. Open the note you want to share and use **Markdown Exporter** to create a PDF, PNG, editable Word document or offline HTML.

Each plugin works independently. They share ordinary Markdown files in the project. Encrypted `.oivault` files are excluded from analysis and export.

## Choose a format

- **PDF** works well for manuals and archives. Use heading bookmarks to jump between sections and page numbers to find them in print.
- **PNG** makes a guide easy to share in chat. Export a short note as one long image or split a tutorial into pages at 72 to 300 DPI.
- **Word** lets reviewers continue editing. The DOCX includes editable text and an automatic table of contents.
- **HTML** lets readers open the document offline in a browser without a Markdown editor.

## Export a file

Right-click in the Markdown source editor, on a file tab, or on a single `.md` or `.markdown` file in the project tree. Choose Markdown Export for PDF, Word, or HTML, or choose a PNG command for a long image or separate pages.

Output goes beside the source file by default. For example, exporting `docs/guide.md` to PDF creates `docs/guide.pdf`.

## Adjust the output

Open Export Settings to configure the table of contents and bookmarks, PDF page numbers, and default PNG resolution. Exports include unsaved editor changes. If a file already exists, the plugin asks before replacing it.

Remote images require permission to access their hosts. The exported document shows a placeholder for images without permission.

## Add a watermark

Enable the watermark in Export Settings. Enter a line of text or choose Image and import a PNG or JPEG from the current project (up to 4 MiB, 8 megapixels and 8192 pixels per side). One image is stored locally across projects and can be removed at any time.

Choose the direction, opacity and placement. Tiled mode targets 2, 6, 12 or 24 copies per A4 page. Watermark size is independent of tile density. Text targets 12, 20 or 32 pt and images target a long edge of 120, 200 or 320 pt. Fewer copies are placed to avoid overlap. Tiled watermarks keep their selected size and repeat past the page edges. The page clips the overflow. Centered watermarks shrink to fit. Tiled watermarks leave two ems of clear space perpendicular to the text by default. Choose Compact, Normal, Wide or Extra wide in Watermark line spacing. Watermarks repeat on pages and along long images. Word puts them behind the body using a header, so opaque content can cover them. HTML remains unmarked.

## Export through MCP

The host must declare mcp.project-root-isolation.v1 at activation. Without it, MCP only allows status checks and removal of the saved watermark. Menu exports and settings remain available.

Enable the MDGo tools in the OpenIDEA MCP server. Use status to check settings, export to generate files, and watermark_image to manage the saved image. Export options apply to one call and overwriting is off by default.
