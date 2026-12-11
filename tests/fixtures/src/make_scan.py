#!/usr/bin/env python3
"""Builds a PDF of scan-like raster pages (no dependencies besides typst).

Each page is a full-page grayscale PNG: off-white paper with noise and rows of dark
"words", like a scanned problem set. Distinct images are cycled across pages so the
file stays a manageable size while PDFKit still decodes many different images.

Committed fixture (3 pages, small):
    python3 tests/fixtures/src/make_scan.py --pages 3 --distinct 3 --dpi 100 --noise 0 \
        --out tests/fixtures/scanned-pset.pdf
Large local benchmark file (not committed; M1 acceptance check):
    python3 tests/fixtures/src/make_scan.py --pages 500 --distinct 50 --dpi 200 --noise 12 \
        --out target/bench/scan-500.pdf
"""
import argparse
import os
import random
import struct
import subprocess
import tempfile
import zlib


def png(path, w, h, rows):
    def chunk(kind, data):
        c = struct.pack(">I", len(data)) + kind + data
        return c + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    raw = b"".join(b"\x00" + r for r in rows)
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n")
        f.write(chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 0, 0, 0, 0)))
        f.write(chunk(b"IDAT", zlib.compress(raw, 6)))
        f.write(chunk(b"IEND", b""))


def page_image(path, seed, dpi, noise):
    rnd = random.Random(seed)
    w, h = int(8.5 * dpi), int(11 * dpi)
    # Precompute "ink" spans per row: lines of words between margins.
    ink = [[] for _ in range(h)]
    margin = dpi
    line_h = max(2, dpi // 9)
    y = margin
    while y + line_h < h - margin:
        if rnd.random() < 0.12:  # paragraph gap
            y += line_h * 2
            continue
        x = margin + (dpi // 3 if rnd.random() < 0.1 else 0)
        end = w - margin - (rnd.randrange(w // 3) if rnd.random() < 0.15 else 0)
        while x < end:
            word = rnd.randrange(dpi // 8, dpi // 2)
            for yy in range(y + line_h // 4, y + line_h):
                ink[yy].append((x, min(x + word, end)))
            x += word + dpi // 12
        y += int(line_h * 1.6)
    rows = []
    for yy in range(h):
        base = bytearray(rnd.randrange(236 - noise, 236 + noise + 1) if noise else 236 for _ in range(w)) \
            if noise else bytearray([236]) * w
        for a, b in ink[yy]:
            base[a:b] = bytes([40]) * (b - a)
        rows.append(bytes(base))
    png(path, w, h, rows)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--pages", type=int, required=True)
    ap.add_argument("--distinct", type=int, required=True)
    ap.add_argument("--dpi", type=int, default=150)
    ap.add_argument("--noise", type=int, default=8)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    out = os.path.abspath(a.out)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        for i in range(a.distinct):
            page_image(os.path.join(tmp, f"p{i}.png"), i, a.dpi, a.noise)
        with open(os.path.join(tmp, "scan.typ"), "w") as f:
            f.write('#set page(paper: "us-letter", margin: 0pt)\n')
            f.write(f'#for i in range({a.pages}) {{\n')
            f.write(f'  if i > 0 {{ pagebreak() }}\n')
            f.write(f'  image("p" + str(calc.rem(i, {a.distinct})) + ".png", width: 100%, height: 100%)\n')
            f.write('}\n')
        subprocess.run(["typst", "compile", os.path.join(tmp, "scan.typ"), out], check=True)


if __name__ == "__main__":
    main()
