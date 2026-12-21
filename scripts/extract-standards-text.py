#!/usr/bin/env python3
"""Extract plain text from the locally downloaded specification PDFs.

Optional helper for grepping specs. Output goes to docs/standards/local/text/
(git-ignored). Requires `pypdf` (pip install pypdf). Extraction of equations
and tables is imperfect: always confirm numbers against the PDF itself.
"""
import pathlib
import sys

try:
    import pypdf
except ImportError:
    sys.exit("pypdf is required: python3 -m pip install pypdf")

root = pathlib.Path(__file__).resolve().parent.parent
src = root / "docs" / "standards" / "local"
dst = src / "text"
dst.mkdir(parents=True, exist_ok=True)

for pdf in sorted(src.glob("ts_*.pdf")):
    out = dst / (pdf.stem + ".txt")
    reader = pypdf.PdfReader(str(pdf))
    with out.open("w", encoding="utf-8") as f:
        for i, page in enumerate(reader.pages, start=1):
            f.write(f"\n=== page {i} ===\n")
            f.write(page.extract_text() or "")
    print(f"{pdf.name} -> {out.relative_to(root)} ({len(reader.pages)} pages)")
