#!/usr/bin/env python3
"""Draws the launcher icon variants.

Every icon is a list of flat shapes on a 108 x 108 canvas, the size of Android
adaptive icons; the middle 72 are always visible. One description gives SVG
files, a vector drawable for new and PNG files for old Android versions.

    python tools/icons.py            draw all variants to design/icons
    python tools/icons.py harbour    also install that variant into the app
"""

import math
import sys
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
FRAME, GLASS, STONE, STONE_D = "#F8F3E6", "#3F556B", "#E6DAC3", "#B9AB94"


def poly(color, *p):
    return color, [(float(x), float(y)) for x, y in p]


def rect(color, x0, y0, x1, y1):
    return poly(color, (x0, y0), (x1, y0), (x1, y1), (x0, y1))


def oval(color, x, y, rx, ry, n=40):
    return poly(color, *[(x + rx * math.cos(i * math.tau / n), y + ry * math.sin(i * math.tau / n)) for i in range(n)])


def waves(color, y, size, length, shift):
    top = [(x, y + size * math.sin((x / length + shift) * math.tau)) for x in range(0, 109, 2)]
    return poly(color, *top, (108, 108), (0, 108))


def window(x, y, w=4.4, h=6.0, glass=GLASS):
    return [rect(FRAME, x - w / 2 - 1, y - 1, x + w / 2 + 1, y + h + 1), rect(glass, x - w / 2, y, x + w / 2, y + h)]


def front(x, w, base, top, roof, wall, tile, shade):
    """House seen from the front, its right part in the shade."""
    l, r, o = x - w / 2, x + w / 2, 2.2
    return [
        rect(wall, l, top, r, base),
        rect(shade, x + w * 0.22, top, r, base),
        poly(tile, (l - o, top + 1), (x, top - roof), (r + o, top + 1)),
    ]


def harbour():
    s = [
        *front(37, 17, 70, 48, 11, "#5C9CD6", "#3F5A8C", "#4D88C0"),
        *front(72, 17, 70, 53, 10, "#F6BE4B", "#C4663F", "#E2A93A"),
        *front(54.5, 20, 70, 38, 15, "#E4573D", "#8F3F35", "#C94A33"),
        *window(54.5, 43), *window(50, 55), *window(59, 55), *window(35.5, 55), *window(72, 58),
        rect(STONE, 25, 69, 83, 73), rect(STONE_D, 25, 73, 83, 80),
        waves("#4FA9C4", 76, 1.4, 18, 0.0), waves("#3C93B1", 82, 1.6, 22, 0.35),
    ]
    return "#BFE3EE", s


def iso(cx, cy, r, h, wall, side, tile, tile_d, roof):
    """House seen from above at an angle."""
    q = r * 0.5
    a, b, c, d = (cx - r, cy), (cx, cy + q), (cx + r, cy), (cx, cy - q)
    up = lambda p, k=h: (p[0], p[1] - k)
    o = lambda p: (cx + (p[0] - cx) * 1.14, cy + (p[1] - cy) * 1.14 - h + 1.5)
    top = (cx, cy - h - roof)
    return [
        poly(wall, a, b, up(b), up(a)), poly(side, b, c, up(c), up(b)),
        poly(tile, o(a), o(b), top), poly(tile_d, o(b), o(c), top),
    ]


def skew(p, q, u0, u1, v0, v1, color):
    """Rectangle on an upright wall between two ground points."""
    at = lambda u, v: (p[0] + (q[0] - p[0]) * u, p[1] + (q[1] - p[1]) * u - v)
    return poly(color, at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1))


def block():
    cx, cy, r = 54, 64, 18
    a, b, c = (cx - r, cy), (cx, cy + r / 2), (cx + r, cy)
    s = [
        oval("#8FD3E2", cx, cy + 7, 38, 19), oval("#6CC0D4", cx, cy + 7, 32, 16),
        poly(STONE_D, (cx - 26, cy + 1), (cx, cy + 14), (cx + 26, cy + 1), (cx + 26, cy + 7), (cx, cy + 20), (cx - 26, cy + 7)),
        poly(STONE, (cx - 26, cy + 1), (cx, cy - 12), (cx + 26, cy + 1), (cx, cy + 14)),
        *iso(cx, cy, r, 20, "#F0654A", "#C84832", "#A9473A", "#863730", 17),
        skew(a, b, 0.28, 0.72, 5, 15, FRAME), skew(a, b, 0.35, 0.65, 6.3, 13.7, GLASS),
        skew(b, c, 0.30, 0.70, 0, 14, FRAME), skew(b, c, 0.36, 0.64, 0, 12.7, "#6B3A30"),
    ]
    return "#6CC0D4", s


def street():
    s = []
    for x, w, top, roof, wall, shade, tile in [
        (28, 18, 50, 11, "#74B266", "#62A055", "#4F6B4A"),
        (80, 18, 47, 11, "#E58FA8", "#D07A94", "#9A5068"),
        (45, 17, 37, 13, "#F6BE4B", "#E2A93A", "#C4663F"),
        (62.5, 18, 43, 12, "#6CC3C9", "#58AFB6", "#4A7387"),
    ]:
        s += front(x, w, 110, top, roof, wall, tile, shade)
    for x, y in [(28, 56), (28, 70), (45, 43), (45, 57), (45, 71), (62.5, 49), (62.5, 63), (62.5, 77), (80, 53), (80, 67)]:
        s += window(x, y, 4.6, 6.6)
    return "#FBE7C6", s


def night():
    lit = "#FFD98A"
    s = [
        *[oval("#8C9AD0", x, y, 0.8, 0.8, 10) for x, y in [(26, 30), (38, 22), (80, 40), (31, 44), (84, 26), (70, 20)]],
        oval("#F7E9C4", 76, 31, 6.5, 6.5),
        *front(38, 17, 72, 54, 11, "#4A5C9C", "#2D3868", "#3F5089"),
        *front(56, 19, 72, 37, 19, "#B5505A", "#59304E", "#96424F"),
        *front(74, 15, 72, 58, 9, "#5E7F9E", "#33486B", "#4F6E8C"),
        *window(56, 42, glass=lit), *window(56, 56, glass=lit), *window(38, 59, glass=lit), *window(74, 62, 3.8, 5, lit),
        rect("#7F86A8", 25, 71, 83, 75), rect("#565E86", 25, 75, 83, 82),
        waves("#2C4683", 79, 1.4, 18, 0.0), waves("#233A70", 85, 1.6, 22, 0.35),
        *[rect(lit, x - w, y, x + w, y + 1.1) for x, y, w in [(56, 83, 4), (56, 87, 2.6), (38, 84, 2.6), (74, 85, 2.2)]],
    ]
    return "#28366B", s


VARIANTS = {"harbour": harbour, "block": block, "street": street, "night": night}


def path(p):
    return "M" + " L".join(f"{x:.2f},{y:.2f}" for x, y in p) + " Z"


def svg(back, shapes):
    body = "".join(f'<path fill="{c}" d="{path(p)}"/>\n' for c, p in shapes)
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="18 18 72 72">\n<clipPath id="r"><rect x="18" y="18" width="72" '
            f'height="72" rx="17"/></clipPath>\n<g clip-path="url(#r)"><rect width="108" height="108" fill="{back}"/>\n{body}</g></svg>\n')


def vector(shapes):
    body = "".join(f'    <path android:fillColor="{c}" android:pathData="{path(p)}" />\n' for c, p in shapes)
    return ('<?xml version="1.0" encoding="utf-8"?>\n<vector xmlns:android="http://schemas.android.com/apk/res/android"\n'
            '    android:width="108dp" android:height="108dp" android:viewportWidth="108" android:viewportHeight="108">\n'
            f'{body}</vector>\n')


def png(back, shapes, size):
    k = 8 * size / 72
    full = round(72 * k)
    im = Image.new("RGB", (full, full), back)
    d = ImageDraw.Draw(im)
    for c, p in shapes:
        d.polygon([((x - 18) * k, (y - 18) * k) for x, y in p], fill=c)
    mask = Image.new("L", (full, full), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, full - 1, full - 1], full * 17 / 72, fill=255)
    im.putalpha(mask)
    return im.resize((size, size), Image.LANCZOS)


def write(file, text):
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(text, "utf-8", newline="\n")


def main():
    out = ROOT / "design/icons"
    out.mkdir(parents=True, exist_ok=True)
    for name, f in VARIANTS.items():
        write(out / f"{name}.svg", svg(*f()))
        png(*f(), 512).save(out / f"{name}.png", optimize=True)
    if len(sys.argv) > 1:
        back, shapes = VARIANTS[sys.argv[1]]()
        res = ROOT / "android/res"
        write(res / "drawable/ic_launcher_foreground.xml", vector(shapes))
        write(res / "values/icon.xml", f'<?xml version="1.0" encoding="utf-8"?>\n<resources>\n    <color name="icon_back">{back}</color>\n</resources>\n')
        write(res / "mipmap-anydpi-v26/ic_launcher.xml",
              '<?xml version="1.0" encoding="utf-8"?>\n<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
              '    <background android:drawable="@color/icon_back" />\n    <foreground android:drawable="@drawable/ic_launcher_foreground" />\n</adaptive-icon>\n')
        for dpi, size in {"mdpi": 48, "xhdpi": 96, "xxhdpi": 144}.items():
            folder = res / f"mipmap-{dpi}"
            folder.mkdir(exist_ok=True)
            png(back, shapes, size).save(folder / "ic_launcher.png", optimize=True)


if __name__ == "__main__":
    main()
