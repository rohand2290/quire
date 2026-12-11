#!/usr/bin/env python3
"""Writes rotated.pdf and broken.pdf with no dependencies.

rotated.pdf: four US Letter pages with /Rotate 0, 90, 180 and 270. Each page's
content is counter-rotated so that a viewer that honors /Rotate shows it
upright, with a solid black 100 x 100 pt marker in the displayed top-left
corner and a label "Page N - Rotate R" reading left to right.

broken.pdf: the first half of rotated.pdf (no xref, no trailer, no %%EOF).

Run from the repository root:  python3 tests/fixtures/src/make_raw.py
"""
import math
import os

W, H = 612, 792
OUT = os.path.join(os.path.dirname(__file__), "..")


def to_page(rot, dx, dy):
    """Displayed point (top-left origin, after rotation) -> PDF page space."""
    return {
        0: (dx, H - dy),
        90: (dy, dx),
        180: (W - dx, dy),
        270: (W - dy, H - dx),
    }[rot]


def rect_page(rot, dx, dy, dw, dh):
    xs, ys = zip(*(to_page(rot, x, y) for x in (dx, dx + dw) for y in (dy, dy + dh)))
    return min(xs), min(ys), max(xs) - min(xs), max(ys) - min(ys)


def content(n, rot):
    x, y, w, h = rect_page(rot, 0, 0, 100, 100)
    tx, ty = to_page(rot, 130, 60)
    c, s = round(math.cos(math.radians(rot))), round(math.sin(math.radians(rot)))
    return (
        f"0 0 0 rg {x} {y} {w} {h} re f\n"
        f"BT /F1 28 Tf {c} {s} {-s} {c} {tx} {ty} Tm (Page {n} - Rotate {rot}) Tj ET\n"
    ).encode()


def build():
    objs = []  # index i holds object i+1

    def add(body):
        objs.append(body)
        return len(objs)

    catalog = add(None)
    pages = add(None)
    font = add(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
    kids = []
    for n, rot in enumerate((0, 90, 180, 270), start=1):
        data = content(n, rot)
        stream = add(b"<< /Length %d >>\nstream\n" % len(data) + data + b"endstream")
        kids.append(add(
            f"<< /Type /Page /Parent {pages} 0 R /MediaBox [0 0 {W} {H}] /Rotate {rot} "
            f"/Resources << /Font << /F1 {font} 0 R >> >> /Contents {stream} 0 R >>".encode()))
    objs[catalog - 1] = f"<< /Type /Catalog /Pages {pages} 0 R >>".encode()
    objs[pages - 1] = (f"<< /Type /Pages /Count {len(kids)} /Kids ["
                       + " ".join(f"{k} 0 R" for k in kids) + "] >>").encode()

    out = bytearray(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n")
    offsets = []
    for i, body in enumerate(objs, start=1):
        offsets.append(len(out))
        out += b"%d 0 obj\n" % i + body + b"\nendobj\n"
    xref = len(out)
    out += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1)
    for off in offsets:
        out += b"%010d 00000 n \n" % off
    out += b"trailer\n<< /Size %d /Root %d 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, catalog, xref)
    return bytes(out)


if __name__ == "__main__":
    pdf = build()
    with open(os.path.join(OUT, "rotated.pdf"), "wb") as f:
        f.write(pdf)
    with open(os.path.join(OUT, "broken.pdf"), "wb") as f:
        f.write(pdf[: len(pdf) // 2])
