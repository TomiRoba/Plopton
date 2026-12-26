#!/usr/bin/env python3
"""Draws the launcher icon and installs it into the app: python tools/icon.py

The icon is a list of shapes on a 108 x 108 canvas, the size of Android
adaptive icons; the middle 72 are always visible. One description gives an SVG
file, a vector drawable for new and PNG files for old Android versions.
"""

from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
INK, WHITE, CORAL = "#24262E", "#FFFFFF", "#F2674A"
LINE = 3.4


def shape(points, fill=None, line=LINE, closed=True, stroke=INK):
    return [(float(x), float(y)) for x, y in points], fill, line, closed, stroke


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


def write(file, text):
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(text, "utf-8", newline="\n")


def main():
    back, shapes = block()
    write(ROOT / "design/icon.svg", svg(back, shapes))
    png(back, shapes, 512).save(ROOT / "design/icon.png", optimize=True)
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
