#!/usr/bin/env python3
"""Draws the launcher icon variants: bold outlines, white shapes, one accent.

Every icon is a list of shapes on a 108 x 108 canvas, the size of Android
adaptive icons; the middle 72 are always visible. One description gives SVG
files, a vector drawable for new and PNG files for old Android versions.

    python tools/icons.py          draw all variants to design/icons
    python tools/icons.py house    also install that variant into the app
"""

import math
import sys
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
INK, WHITE, CORAL, SEA, SUN = "#24262E", "#FFFFFF", "#F2674A", "#7CCBDD", "#FFC24A"
LINE = 3.4


def shape(points, fill=None, line=LINE, closed=True, stroke=INK):
    return [(float(x), float(y)) for x, y in points], fill, line, closed, stroke


def curve(*p, closed=False, n=12):
    """Smooth line through points."""
    out, m = [], len(p)
    at = (lambda i: p[i % m]) if closed else (lambda i: p[max(0, min(m - 1, i))])
    for i in range(m if closed else m - 1):
        a, b, c, d = at(i - 1), at(i), at(i + 1), at(i + 2)
        for k in range(n):
            t = k / n
            out.append(tuple(0.5 * (2 * b[j] + (c[j] - a[j]) * t + (2 * a[j] - 5 * b[j] + 4 * c[j] - d[j]) * t * t
                                    + (3 * b[j] - a[j] - 3 * c[j] + d[j]) * t ** 3) for j in (0, 1)))
    return out if closed else [*out, p[-1]]


def oval(x, y, rx, ry, n=40):
    return [(x + rx * math.cos(i * math.tau / n), y + ry * math.sin(i * math.tau / n)) for i in range(n)]


def box(x0, y0, x1, y1):
    return [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]


def door(x, y, w, h):
    """Round top, standing on y."""
    r = w / 2
    return [(x - r, y), *[(x - r * math.cos(i * math.pi / 14), y - h + r - r * math.sin(i * math.pi / 14)) for i in range(15)], (x + r, y)]


def wave(x0, x1, y, size=1.7, length=12.0):
    n = 60
    return [(x0 + (x1 - x0) * i / n, y + size * math.sin((x1 - x0) * i / n / length * math.tau)) for i in range(n + 1)]


def house():
    """One little house with its feet in the water."""
    return "#FFFDF8", [
        shape([(39, 48), (69, 48), (69, 74), (39, 74)], WHITE),
        shape([(33, 49.5), (54, 29), (75, 49.5)], CORAL),
        shape(door(54, 74, 9, 14), INK, 0),
        shape(wave(33, 75, 82, 1.5, 14), None, LINE, False),
    ]


def plop():
    """A house which just fell into the sea."""
    lean = lambda pts, a=-9, o=(54, 62): [(o[0] + (x - o[0]) * math.cos(math.radians(a)) - (y - o[1]) * math.sin(math.radians(a)),
                                          o[1] + (x - o[0]) * math.sin(math.radians(a)) + (y - o[1]) * math.cos(math.radians(a))) for x, y in pts]
    return "#FFFDF8", [
        shape(oval(54, 72, 27, 9), SEA),
        shape(lean([(42, 50), (66, 50), (66, 74), (42, 74)]), WHITE),
        shape(lean([(36.5, 51), (54, 34), (71.5, 51)]), CORAL),
        shape(lean(box(50.5, 56, 57.5, 63)), INK, 0),
        shape([(27, 72), *[(54 - 27 * math.cos(i * math.pi / 20), 72 + 9 * math.sin(i * math.pi / 20)) for i in range(1, 20)], (81, 72),
               *curve((81, 72), (72, 69.5), (63, 73.5), (54, 71), (45, 74.5), (36, 71.5), (27, 72))[1:-1]], SEA),
        shape(oval(30.5, 55, 1.5, 2.2), INK, 0), shape(oval(79, 53, 1.7, 2.5), INK, 0), shape(oval(74.5, 45, 1.2, 1.7), INK, 0),
    ]


def gull():
    """A seagull resting on a roof."""
    body = curve((37.5, 44), (41, 37.5), (48, 37.5), (51.5, 43), (56.5, 47.5), (66, 47), (76, 43.5), (71, 53), (61, 60), (49, 59.5), (42.5, 53), (41, 47.5), closed=True)
    return "#FFFDF8", [
        shape([(27, 81), (54, 61), (81, 81)], CORAL),
        shape(body, WHITE),
        shape([(38.5, 42), (30.5, 45), (39.5, 47.5)], SUN, 2.8),
        shape(curve((54, 51), (60, 55), (68, 50)), None, 2.8, False),
        shape(oval(44.6, 42.4, 1.5, 1.7), INK, 0),
    ]


def drop():
    """The paint drop of the palette with a house in it."""
    body = curve((54, 26), (61, 37), (71, 49), (75, 61), (70, 74), (54, 81), (38, 74), (33, 61), (37, 49), (47, 37), closed=True)
    return "#FFFDF8", [
        shape(body, CORAL),
        shape([(44.5, 58), (54, 48.5), (63.5, 58), (63.5, 71), (44.5, 71)], WHITE),
        shape(door(54, 71, 6.4, 8.5), INK, 0),
    ]


def street():
    """Three houses drawn as one line."""
    return "#FFFDF8", [
        shape([(29, 77), (29, 57), (37.5, 48), (46, 57), (46, 77)], WHITE),
        shape([(62, 77), (62, 60), (70.5, 51), (79, 60), (79, 77)], WHITE),
        shape([(45, 77), (45, 47), (63, 47), (63, 77)], WHITE),
        shape([(41.5, 48), (54, 29), (66.5, 48)], CORAL),
        shape(oval(54, 56.5, 2.9, 2.9), INK, 0), shape(door(54, 77, 6.5, 10), INK, 0),
        shape(box(35.4, 61, 39.6, 65.4), INK, 0), shape(box(68.4, 64, 72.6, 68.4), INK, 0),
        shape([(25, 77), (83, 77)], None, LINE, False),
    ]


def block():
    """A block of the game, seen from above."""
    return "#FFFDF8", [
        shape([(35, 53), (54, 62), (54, 83), (35, 74)], WHITE),
        shape([(54, 62), (73, 53), (73, 74), (54, 83)], "#E9EDF0"),
        shape([(31, 54), (45, 31), (54, 64)], CORAL),
        shape([(45, 31), (64, 25), (77, 52.5), (54, 64)], CORAL),
        shape([(41, 63.5), (47.5, 66.6), (47.5, 73.4), (41, 70.3)], INK, 0),
        shape([(60.5, 79.7), (60.5, 68.6), (67, 65.5), (67, 76.6)], INK, 0),
    ]


VARIANTS = {f.__name__: f for f in (house, plop, gull, drop, street, block)}


def path(p, closed):
    return "M" + " L".join(f"{x:.2f},{y:.2f}" for x, y in p) + (" Z" if closed else "")


def svg(back, shapes):
    body = "".join(
        f'<path fill="{fill or "none"}" d="{path(p, closed)}"' + (f' stroke="{ink}" stroke-width="{w}"' if w else "") + "/>\n"
        for p, fill, w, closed, ink in shapes)
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="18 18 72 72" stroke-linejoin="round" stroke-linecap="round">\n'
            f'<clipPath id="r"><rect x="18" y="18" width="72" height="72" rx="17"/></clipPath>\n<g clip-path="url(#r)">'
            f'<rect width="108" height="108" fill="{back}"/>\n{body}</g></svg>\n')


def vector(shapes):
    body = ""
    for p, fill, w, closed, ink in shapes:
        a = f' android:fillColor="{fill}"' if fill else ""
        if w:
            a += f' android:strokeColor="{ink}" android:strokeWidth="{w}" android:strokeLineJoin="round" android:strokeLineCap="round"'
        body += f'    <path{a} android:pathData="{path(p, closed)}" />\n'
    return ('<?xml version="1.0" encoding="utf-8"?>\n<vector xmlns:android="http://schemas.android.com/apk/res/android"\n'
            '    android:width="108dp" android:height="108dp" android:viewportWidth="108" android:viewportHeight="108">\n'
            f'{body}</vector>\n')


def png(back, shapes, size):
    full = max(1024, size * 4)
    k = full / 72
    im = Image.new("RGB", (full, full), back)
    d = ImageDraw.Draw(im)
    for p, fill, w, closed, ink in shapes:
        q = [((x - 18) * k, (y - 18) * k) for x, y in p]
        if fill:
            d.polygon(q, fill=fill)
        if w:
            r = w * k / 2
            ends = [*q, q[0]] if closed else q
            for a, b in zip(ends, ends[1:]):
                d.line([a, b], fill=ink, width=round(2 * r))
            for x, y in q:
                d.ellipse([x - r, y - r, x + r, y + r], fill=ink)
    mask = Image.new("L", (full, full), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, full - 1, full - 1], full * 17 / 72, fill=255)
    im.putalpha(mask)
    return im.resize((size, size), Image.LANCZOS)


def overview(out):
    cell, gap, small = 260, 36, 64
    sheet = Image.new("RGB", (3 * (cell + gap) + gap, 2 * (cell + gap + small + 12) + gap), "#DDE3E6")
    for i, f in enumerate(VARIANTS.values()):
        x, y = gap + i % 3 * (cell + gap), gap + i // 3 * (cell + gap + small + 12)
        for s, dx, dy in [(cell, 0, 0), (small, 0, cell + 12), (36, small + 14, cell + 26)]:
            im = png(*f(), s)
            sheet.paste(im, (x + dx, y + dy), im)
    sheet.save(out / "overview.png", optimize=True)


def write(file, text):
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(text, "utf-8", newline="\n")


def main():
    out = ROOT / "design/icons"
    out.mkdir(parents=True, exist_ok=True)
    for name, f in VARIANTS.items():
        write(out / f"{name}.svg", svg(*f()))
    overview(out)
    if len(sys.argv) > 1:
        back, shapes = VARIANTS[sys.argv[1]]()
        res = ROOT / "android/res"
        write(res / "drawable/ic_launcher_foreground.xml", vector(shapes))
        write(res / "values/icon.xml", f'<?xml version="1.0" encoding="utf-8"?>\n<resources>\n    <color name="icon_back">{back}</color>\n</resources>\n')
        write(res / "mipmap-anydpi-v26/ic_launcher.xml",
              '<?xml version="1.0" encoding="utf-8"?>\n<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
              '    <background android:drawable="@color/icon_back" />\n    <foreground android:drawable="@drawable/ic_launcher_foreground" />\n</adaptive-icon>\n')
        for dpi, size in {"mdpi": 48, "xhdpi": 96, "xxhdpi": 144}.items():
            png(back, shapes, size).save(res / f"mipmap-{dpi}/ic_launcher.png", optimize=True)


if __name__ == "__main__":
    main()
