# Markdown Exporter

**Turn project notes into a document for review, a guide to share in chat, or a reference to read offline.**

Markdown Exporter converts Markdown to PDF, PNG, Word, or HTML directly in OpenIDEA. Conversion runs locally without uploading your files or requiring a browser or Office installation.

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

Choose the direction, size, opacity, and centered or tiled placement. Tiled density ranges from Sparse (2) to Standard (6), Dense (12) or Extra dense (24) per A4 page. Watermarks repeat on pages and along long images. Word puts them behind the body using a header, so opaque content can cover them. HTML remains unmarked.

## Export through MCP

Enable the MDGo tools in the OpenIDEA MCP server. Use status to check settings, export to generate files, and watermark_image to manage the saved image. Export options apply to one call and overwriting is off by default.
