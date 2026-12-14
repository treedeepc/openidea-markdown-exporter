#!/usr/bin/env python3
"""Verify actual WASI PDF page numbers with independent parsers and PDFium rendering.
Development dependencies only; the installed plugin does not use Python or PDFium.
"""
from pathlib import Path
import hashlib
import json
import math
import sys

from PIL import Image, ImageChops
import PIL
import pypdf
import pypdfium2 as pdfium

FOOTER_FONT = "/MdgoPageNumber"
MARGIN = 18.0 * 72.0 / 25.4
SCALE = 1.5


def footer_operations(page):
    result = []
    current = None
    size = 0.0
    matrix = None
    content = page.get_contents()
    for operands, operator in content.operations if content is not None else []:
        if operator == b"Tf":
            current, size = str(operands[0]), float(operands[1])
        elif operator == b"Tm":
            matrix = [float(value) for value in operands]
        elif operator == b"Tj" and current == FOOTER_FONT:
            result.append((str(operands[0]), size, matrix))
    return result


def contents(page):
    value = page.get("/Contents")
    if value is None:
        return []
    value = value.get_object()
    streams = value if isinstance(value, pypdf.generic.ArrayObject) else [value]
    return [stream.get_object().get_data() for stream in streams]


def verify(root):
    report = json.loads((root / "report.json").read_text(encoding="utf-8"))
    cases = report["pdf_number_cases"]
    expected = {
        "numbers-ten.pdf": (True, 10),
        "numbers-off.pdf": (False, 10),
        "numbers-single.pdf": (True, 1),
        "numbers-empty.pdf": (True, 1),
        "numbers-empty-off.pdf": (False, 1),
    }
    assert {Path(case["path"]).name for case in cases} == set(expected)
    for case in cases:
        enabled, pages = expected[Path(case["path"]).name]
        assert case["status"] == "PASS" and case["enabled"] == enabled and case["page_count"] == pages
    # Existing rich content must retain the default-on setting as well.
    expected["rich.pdf"] = (True, len(pypdf.PdfReader(root / "rich.pdf", strict=True).pages))
    previews = root / "previews"
    previews.mkdir(exist_ok=True)
    checks = {}

    for name, (enabled, expected_pages) in expected.items():
        path = root / name
        pdf = pypdf.PdfReader(path, strict=True)
        assert len(pdf.pages) == expected_pages, name
        rendered_pdf = pdfium.PdfDocument(path)
        assert len(rendered_pdf) == len(pdf.pages)
        pages = []
        all_text = []
        try:
            for index, page in enumerate(pdf.pages):
                label = f"{index + 1}/{len(pdf.pages)}"
                page_width = float(page.mediabox.width)
                operators = footer_operations(page)
                fonts = page["/Resources"].get("/Font", {})
                fonts = fonts.get_object() if hasattr(fonts, "get_object") else fonts
                assert (FOOTER_FONT in fonts) == enabled, (name, index, fonts)
                assert len(operators) == int(enabled), (name, index, operators)
                metric = None
                if enabled:
                    value, size, matrix = operators[0]
                    assert value == label and size == 9.0
                    assert matrix[:4] == [1.0, 0.0, 0.0, 1.0]
                    font = fonts[FOOTER_FONT].get_object()
                    assert font["/BaseFont"] == "/Helvetica" and font["/Subtype"] == "/Type1"
                    assert font["/Encoding"] == "/WinAnsiEncoding"
                    widths = font["/Widths"]
                    first = int(font["/FirstChar"])
                    advance = sum(float(widths[ord(ch) - first]) for ch in value) * size / 1000.0
                    x, y = matrix[4:]
                    center_error = x + advance / 2 - page_width / 2
                    assert abs(center_error) < 0.02, (name, index, center_error)
                    assert abs(y - MARGIN / 2) < 0.02
                    assert 0 < y - size * 0.25 and y + size < MARGIN
                    metric = {
                        "label": label, "font": "Helvetica", "size_pt": size,
                        "origin_pt": [x, y], "advance_width_pt": advance,
                        "advance_center_error_pt": center_error,
                    }
                text = page.extract_text() or ""
                all_text.append(text)
                render_page = rendered_pdf[index]
                text_page = render_page.get_textpage()
                ink = None
                try:
                    if enabled:
                        search = text_page.search(label, match_case=True)
                        hits = []
                        try:
                            while (hit := search.get_next()) is not None:
                                start, count = hit
                                boxes = [text_page.get_charbox(i) for i in range(start, start + count)]
                                box = [min(v[0] for v in boxes), min(v[1] for v in boxes),
                                       max(v[2] for v in boxes), max(v[3] for v in boxes)]
                                if 0 < box[1] < box[3] < MARGIN:
                                    hits.append(box)
                        finally:
                            search.close()
                        assert len(hits) == 1, (name, index, label, hits)
                        ink = hits[0]
                        assert all(math.isfinite(value) for value in ink)
                        # Glyph side bearings can shift the ink midpoint by
                        # less than 1 pt; typographic advances above center exactly.
                        ink_error = (ink[0] + ink[2]) / 2 - page_width / 2
                        assert abs(ink_error) < 1.0, (name, index, ink_error)
                        metric.update({"pdfium_ink_bbox_pt": ink, "ink_center_error_pt": ink_error})
                    bitmap = render_page.render(scale=SCALE)
                    try:
                        image = bitmap.to_pil().convert("RGB")
                        band_height = math.ceil(MARGIN * SCALE)
                        band = image.crop((0, image.height - band_height, image.width, image.height))
                        visible = ImageChops.difference(band, Image.new("RGB", band.size, "white")).getbbox()
                        assert bool(visible) == enabled, (name, index, visible)
                        preview = None
                        if index in {0, len(pdf.pages) - 1}:
                            preview = f"previews/{path.stem}-page-{index + 1:02}.png"
                            image.save(root / preview)
                        pages.append({
                            "page": index + 1, "footer": metric, "rendered": True,
                            "rendered_size_px": list(image.size),
                            "bottom_margin_has_visible_text": bool(visible), "preview": preview,
                        })
                    finally:
                        bitmap.close()
                finally:
                    text_page.close()
                    render_page.close()
        finally:
            rendered_pdf.close()

        text = "\n".join(all_text)
        if name in {"numbers-ten.pdf", "numbers-off.pdf"}:
            assert all(f"TOKEN-{i:03}" in text for i in range(300)), name
            assert "一文网 ⼀⽂⽹" in text, name
        if name == "numbers-single.pdf":
            assert "单页中文 一文网 ⼀⽂⽹ SINGLE-END" in text, text
        if name == "numbers-empty-off.pdf":
            assert not text.strip(), text
        checks[name] = {
            "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
            "pages": len(pdf.pages), "enabled": enabled, "page_checks": pages,
        }

    numbered = pypdf.PdfReader(root / "numbers-ten.pdf", strict=True)
    unnumbered = pypdf.PdfReader(root / "numbers-off.pdf", strict=True)
    for on, off in zip(numbered.pages, unnumbered.pages, strict=True):
        assert contents(on)[:-1] == contents(off), "PDF footer changed the body content streams"
    result = {
        "status": "PASS",
        "parsers": {"pypdf": pypdf.__version__, "pypdfium2": str(pdfium.PYPDFIUM_INFO),
                    "pdfium": str(pdfium.PDFIUM_INFO), "Pillow": PIL.__version__},
        "body_content_streams_unchanged": True,
        "all_300_paragraphs_and_cjk_aliases_extracted": True,
        "checks": checks,
    }
    (root / "pdf-page-number-verification.json").write_text(
        json.dumps(result, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"status": "PASS", "pdf_page_number_files": len(checks),
                      "actual_pages_rendered": sum(item["pages"] for item in checks.values())}))
    return result


if __name__ == "__main__":
    verify(Path(sys.argv[1]).resolve())
