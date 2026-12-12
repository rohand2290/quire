#!/usr/bin/env python3
"""Writes photo-page.pdf with no dependencies: one US Letter page of black text with two
color "photos" (RGB image XObjects), for image-preserving recolor.

- Photo A: a 64 x 48 hue gradient drawn at displayed (72, 300), 240 x 180 pt, by `cm` + `Do`.
- Photo B: a 32 x 32 red/blue checker inside a form XObject with its own /Matrix (scale 2),
  drawn at displayed (350, 300), 160 x 160 pt: the scanner must compose both transforms.

Run from the repository root:  python3 tests/fixtures/src/make_photo.py
"""
import colorsys
import os

W, H = 612, 792
OUT = os.path.join(os.path.dirname(__file__), "..", "photo-page.pdf")


def hue_image(w, h):
    px = bytearray()
    for y in range(h):
        for x in range(w):
            r, g, b = colorsys.hsv_to_rgb(x / w, 0.9, 1.0 - 0.5 * y / h)
            px += bytes((int(r * 255), int(g * 255), int(b * 255)))
    return bytes(px)


def checker(n):
    px = bytearray()
    for y in range(n):
        for x in range(n):
            px += bytes((220, 30, 30)) if (x // 4 + y // 4) % 2 else bytes((30, 60, 220))
    return bytes(px)


def stream(dict_body, data):
    return f"<< {dict_body} /Length {len(data)} >>\nstream\n".encode() + data + b"\nendstream"


def main():
    a, b = hue_image(64, 48), checker(32)
    # Displayed top-left (x, y) -> PDF bottom-left: y_pdf = H - y - h.
    content = (
        "BT /F1 14 Tf 72 740 Td (Photo page: text stays recolored, photos keep their colors.) Tj ET\n"
        f"q 240 0 0 180 72 {H - 300 - 180} cm /ImA Do Q\n"
        f"q 1 0 0 1 350 {H - 300 - 160} cm /Fm Do Q\n"
        "BT /F1 12 Tf 72 200 Td (More black text under the photos.) Tj ET\n"
    ).encode()
    form = b"q 80 0 0 80 0 0 cm /ImB Do Q\n"
    objs = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        f"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".encode(),
        (
            f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {W} {H}] /Contents 4 0 R "
            "/Resources << /Font << /F1 5 0 R >> /XObject << /ImA 6 0 R /Fm 7 0 R >> >> >>"
        ).encode(),
        stream("", content),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        stream("/Type /XObject /Subtype /Image /Width 64 /Height 48 /ColorSpace /DeviceRGB /BitsPerComponent 8", a),
        stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 80 80] /Matrix [2 0 0 2 0 0] "
            "/Resources << /XObject << /ImB 8 0 R >> >>",
            form,
        ),
        stream("/Type /XObject /Subtype /Image /Width 32 /Height 32 /ColorSpace /DeviceRGB /BitsPerComponent 8", b),
    ]
    out = bytearray(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n")
    offsets = []
    for i, body in enumerate(objs, 1):
        offsets.append(len(out))
        out += f"{i} 0 obj\n".encode() + body + b"\nendobj\n"
    xref = len(out)
    out += f"xref\n0 {len(objs) + 1}\n0000000000 65535 f \n".encode()
    for off in offsets:
        out += f"{off:010d} 00000 n \n".encode()
    out += f"trailer\n<< /Size {len(objs) + 1} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n".encode()
    with open(OUT, "wb") as f:
        f.write(out)


if __name__ == "__main__":
    main()
