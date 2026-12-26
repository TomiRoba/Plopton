#!/usr/bin/env python3
"""Draws the launcher icon variants: one house with bold outlines, in different patterns.

Every icon is a list of shapes on a 108 x 108 canvas, the size of Android
adaptive icons; the middle 72 are always visible. One description gives SVG
files, a vector drawable for new and PNG files for old Android versions.

    python tools/icons.py          draw all variants to design/icons
    python tools/icons.py coral    also install that variant into the app
"""

import math
import sys
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
INK = "#24262E"
LINE = 3.4


def shape(points, fill=None, line=LINE, closed=True, stroke=INK):
    return [(float(x), float(y)) for x, y in points], fill, line, closed, stroke


# The house of the icon: two walls and two roof slopes, seen from above.
LEFT = ((35, 53), (54, 62), (54, 83), (35, 74))
RIGHT = ((54, 62), (73, 53), (73, 74), (54, 83))
HIP = ((45, 31), (45, 31), (54, 64), (31, 54))
SLOPE = ((45, 31), (64, 25), (77, 52.5), (54, 64))


def on(face, u, v):
    """Point of a face, u from left to right and v from top to bottom."""
    a, b, c, d = face
    return tuple((a[i] * (1 - u) + b[i] * u) * (1 - v) + (d[i] * (1 - u) + c[i] * u) * v for i in (0, 1))


def patch(face, u0, v0, u1, v1, color):
    return shape([on(face, u0, v0), on(face, u1, v0), on(face, u1, v1), on(face, u0, v1)], color, 0)


def tiles(face, rows, cols, colors, pick):
    """Staggered tiles, coloured one by one."""
    out = []
    for r in range(rows):
        shift = 0.5 * (r % 2)
        for c in range(cols + 1):
            u0, u1 = max(0, (c - shift) / cols), min(1, (c + 1 - shift) / cols)
            if u1 > u0:
                out.append(patch(face, u0, r / rows, u1, (r + 1) / rows, colors[pick(r, c) % len(colors)]))
    return out


def scales(face, rows, cols, color, line):
    """Round shingles."""
    out = []
    for r in reversed(range(rows)):
        shift = 0.5 * (r % 2)
        for c in range(cols + 1):
            pts = [(0, 0), *[(0.5 - 0.5 * math.cos(k * math.pi / 10), 0.45 + 0.75 * math.sin(k * math.pi / 10)) for k in range(11)], (1, 0)]
            quad = [on(face, min(1, max(0, (c + x - shift) / cols)), min(1, (r + y) / rows)) for x, y in pts]
            out.append(shape(quad, color, 1.5, True, line))
    return out


def lines(face, us=(), vs=(), color=INK, w=1.5):
    return [shape([on(face, u, 0), on(face, u, 1)], None, w, False, color) for u in us] + [
        shape([on(face, 0, v), on(face, 1, v)], None, w, False, color) for v in vs]


def bricks(face, places, color):
    return [patch(face, u, v, u + 0.24, v + 0.11, color) for u, v in places]


def block(walls, roof, door, glass=INK, back="#FFFDF8"):
    """Colours and patterns go below the outlines, which are the same for all."""
    (left, left_marks), (right, right_marks) = walls
    return back, [
        shape(LEFT, left, 0), *left_marks, shape(RIGHT, right, 0), *right_marks,
        shape(LEFT), shape(RIGHT),
        shape([on(LEFT, 0.30, 0.36), on(LEFT, 0.68, 0.36), on(LEFT, 0.68, 0.72), on(LEFT, 0.30, 0.72)], glass, 2.6),
        shape([on(RIGHT, 0.32, 1), on(RIGHT, 0.32, 0.44), on(RIGHT, 0.70, 0.44), on(RIGHT, 0.70, 1)], door, 2.6),
        *roof, shape(HIP[1:]), shape(SLOPE),
    ]


BRICKS_L = [(0.02, 0.18), (0.70, 0.22), (0.04, 0.80), (0.72, 0.62)]
BRICKS_R = [(0.06, 0.30), (0.74, 0.36), (0.74, 0.76), (0.05, 0.72)]


def tiled():
    """Coral tiles, sunny plaster with some bricks showing."""
    pick = lambda r, c: r * 2 + c * 3
    warm = ["#F2674A", "#F2674A", "#FF8763", "#DB5238", "#F2674A"]
    return block((("#FFD069", bricks(LEFT, BRICKS_L, "#EFAF3C")), ("#F7B945", bricks(RIGHT, BRICKS_R, "#DE9A2C"))),
                 tiles(HIP, 4, 2, ["#D9513A", "#E45D43", "#CB4631"], pick) + tiles(SLOPE, 4, 3, warm, pick), "#4E93C4", "#BFE6F0")


def patchwork():
    """Every tile another colour of the palette, plain walls."""
    pick = lambda r, c: r * 2 + c * 3
    many = ["#F2674A", "#FFC24A", "#6FBFA5", "#5C9CD6", "#F29BB0"]
    return block((("#FFFFFF", []), ("#E9EDF0", [])),
                 tiles(HIP, 4, 2, many, lambda r, c: pick(r, c) + 1) + tiles(SLOPE, 4, 3, many, pick), "#F2674A")


def shingled():
    """Round shingles and wooden siding in sea colours."""
    return block((("#9ADBD3", lines(LEFT, vs=(0.2, 0.4, 0.6, 0.8), color="#6DBDB6")), ("#7CCBC6", lines(RIGHT, vs=(0.2, 0.4, 0.6, 0.8), color="#56A9A6"))),
                 [shape(HIP[1:], "#D9513A", 0), *scales(HIP, 4, 2, "#DD573E", "#B53F2C"), shape(SLOPE, "#F2674A", 0), *scales(SLOPE, 4, 3, "#F2674A", "#C94A33")],
                 "#FFC24A", "#FFF6DC")


def timbered():
    """Timber frame below a blue roof."""
    beam = "#8A5A3C"
    cross = lambda f: [shape([on(f, 0, 0.98), on(f, 0.30, 0.5)], None, 2, False, beam), shape([on(f, 1, 0.98), on(f, 0.70, 0.5)], None, 2, False, beam)]
    pick = lambda r, c: r * 3 + c * 2
    return block((("#FFF3D9", lines(LEFT, vs=(0.24, 0.84), color=beam, w=2)), ("#F3E0BC", lines(RIGHT, vs=(0.3,), color=beam, w=2) + cross(RIGHT))),
                 tiles(HIP, 4, 2, ["#4478B0", "#3D6CA1", "#4F86BE"], pick) + tiles(SLOPE, 4, 3, ["#5C9CD6", "#5C9CD6", "#79B2E4", "#4C89C2"], pick),
                 "#F2674A", "#FFD069")


def coral():
    """Closest to the first drawing: coral tiles, white walls with a few bricks."""
    pick = lambda r, c: r * 2 + c * 3
    return block((("#FFFFFF", bricks(LEFT, BRICKS_L, "#DCE3E8")), ("#E9EDF0", bricks(RIGHT, BRICKS_R, "#CBD5DC"))),
                 tiles(HIP, 4, 2, ["#DB5238", "#E45D43", "#CB4631"], pick)
                 + tiles(SLOPE, 4, 3, ["#F2674A", "#F2674A", "#FF8763", "#DB5238", "#F2674A"], pick), "#5C9CD6", "#FFD069")


def meadow():
    """Green roof with seams, pink walls."""
    return block((("#FFC3CD", bricks(LEFT, BRICKS_L, "#F29BB0")), ("#F4A6B8", bricks(RIGHT, BRICKS_R, "#DB839A"))),
                 [shape(HIP[1:], "#4F9A72", 0), *lines(HIP, us=(0.33, 0.67), color="#3B7F5B", w=1.7),
                  shape(SLOPE, "#6FBF8B", 0), *lines(SLOPE, us=(0.2, 0.4, 0.6, 0.8), color="#4F9A72", w=1.7)], "#FFF6DC", "#FFF6DC")


VARIANTS = {f.__name__: f for f in (coral, tiled, patchwork, shingled, timbered, meadow)}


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
