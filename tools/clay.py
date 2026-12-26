#!/usr/bin/env python3
"""Renders the launcher icon variants as little plasticine models.

A small ray marcher for signed distance fields: every model is a list of
rounded shapes with a colour, uneven like something made by hand.

    python tools/clay.py                 draw all variants to design/icons
    python tools/clay.py house gull      only these
    python tools/clay.py --size 256 ...  quick preview
    python tools/clay.py --install house use a variant as the icon of the app
"""

import argparse
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
RED, BRICK, CREAM, INK = "#E8543C", "#B23A2E", "#FFF3DC", "#3C4A5E"
YELLOW, BLUE, SEA, GREEN, ORANGE, WHITE = "#F7BC45", "#4E8FD0", "#57B9CC", "#6FB56A", "#F28A3A", "#FBF7EF"


def rgb(h):
    c = np.array([int(h[i:i + 2], 16) / 255 for i in (1, 3, 5)], np.float32)
    return c ** 2.2


def turn(p, deg, axis=1):
    a = np.radians(deg)
    c, s = np.float32(np.cos(a)), np.float32(np.sin(a))
    i, j = [(1, 2), (2, 0), (0, 1)][axis]
    q = p.copy()
    q[:, i], q[:, j] = c * p[:, i] + s * p[:, j], c * p[:, j] - s * p[:, i]
    return q


def norm(v):
    return np.sqrt((v * v).sum(1))


def box(at, size, r=0.08, yaw=0, tilt=0):
    at, size = np.array(at, np.float32), np.array(size, np.float32) - r

    def f(p):
        p = p - at
        p = turn(turn(p, yaw), tilt, 2) if tilt else turn(p, yaw)
        q = np.abs(p) - size
        return norm(np.maximum(q, 0)) + np.minimum(q.max(1), 0) - r
    return f


def ball(at, size, yaw=0, tilt=0):
    at, size = np.array(at, np.float32), np.array(size, np.float32)

    def f(p):
        q = turn(turn(p - at, yaw), tilt, 2) if yaw or tilt else p - at
        k0, k1 = norm(q / size), norm(q / (size * size))
        return k0 * (k0 - 1) / np.maximum(k1, 1e-6)
    return f


def roof(at, half, height, depth, r=0.07, yaw=0):
    """Gable along z, `half` wide at the bottom."""
    at = np.array(at, np.float32)
    n = np.array([height, half], np.float32) / np.hypot(height, half)

    def f(p):
        q = turn(p - at, yaw)
        x, y, z = np.abs(q[:, 0]), q[:, 1], np.abs(q[:, 2])
        d = np.stack([x * n[0] + (y - height) * n[1] + r, -y + r, z - depth + r], 1)
        return norm(np.maximum(d, 0)) + np.minimum(d.max(1), 0) - r
    return f


def cone(at, radius, height, r=0.07):
    at = np.array(at, np.float32)
    n = np.array([height, radius], np.float32) / np.hypot(height, radius)

    def f(p):
        q = p - at
        rad = np.hypot(q[:, 0], q[:, 2])
        d = np.stack([rad * n[0] + (q[:, 1] - height) * n[1] + r, -q[:, 1] + r], 1)
        return norm(np.maximum(d, 0)) + np.minimum(d.max(1), 0) - r
    return f


def drum(at, radius, half, r=0.07):
    at = np.array(at, np.float32)

    def f(p):
        q = p - at
        d = np.stack([np.hypot(q[:, 0], q[:, 2]) - radius + r, np.abs(q[:, 1]) - half + r], 1)
        return norm(np.maximum(d, 0)) + np.minimum(d.max(1), 0) - r
    return f


def ring(at, radius, thick, flat=0.7):
    at = np.array(at, np.float32)

    def f(p):
        q = p - at
        return np.hypot(np.hypot(q[:, 0], q[:, 2]) - radius, q[:, 1] / flat) * flat - thick * flat
    return f


def blend(k, *fs):
    def f(p):
        d = fs[0](p)
        for g in fs[1:]:
            e = g(p)
            h = np.maximum(k - np.abs(d - e), 0) / k
            d = np.minimum(d, e) - h * h * k * 0.25
        return d
    return f


# Every model: background, camera (yaw, pitch, height of the target, extent), shapes.

def house():
    y = 0
    return "#F6EBDA", (32, 24, 0.95, 1.62), [
        (RED, box((0, 0.62, 0), (0.72, 0.62, 0.62), 0.13)),
        (INK, roof((0, 1.16, 0), 1.0, 0.86, 0.80, 0.12)),
        (CREAM, box((-0.02, 0.42, 0.63), (0.19, 0.42, 0.07), 0.06, y)),
        (CREAM, box((0.74, 0.70, 0.02), (0.06, 0.21, 0.21), 0.05)),
        (CREAM, ball((0, 1.42, 0.80), (0.15, 0.15, 0.07))),
        (YELLOW, ball((0.09, 0.42, 0.71), (0.045, 0.045, 0.045))),
    ]


def plop():
    return "#FBF4E8", (32, 27, 0.72, 1.72), [
        (SEA, blend(0.12, drum((0, 0.02, 0), 1.28, 0.12, 0.10), ring((0, 0.13, 0), 1.16, 0.13))),
        ("#8ED6E2", ring((0, 0.13, 0), 0.98, 0.055)),
        *[(SEA, ball(p, (s, s * 1.15, s))) for p, s in [((-1.18, 0.62, 0.25), 0.12), ((1.13, 0.75, 0.1), 0.10), ((0.75, 0.50, 1.05), 0.09), ((-0.80, 0.92, -0.65), 0.08)]],
        (RED, box((0, 0.62, 0), (0.56, 0.54, 0.50), 0.12, 0, -7)),
        (YELLOW, roof((0.06, 1.05, 0), 0.80, 0.70, 0.64, 0.11)),
        (CREAM, box((-0.02, 0.58, 0.50), (0.17, 0.18, 0.06), 0.05, 0, -7)),
        (CREAM, box((0.57, 0.62, 0.0), (0.05, 0.17, 0.16), 0.045, 0, -7)),
    ]


def tower():
    return "#CFE8EC", (30, 20, 1.30, 1.98), [
        (YELLOW, box((0, 0.40, 0), (0.70, 0.42, 0.66), 0.15, 4)),
        (RED, box((0.03, 1.08, 0), (0.63, 0.36, 0.59), 0.14, -6)),
        (BLUE, box((-0.02, 1.70, 0), (0.56, 0.35, 0.53), 0.14, 5)),
        (CREAM, cone((0, 1.97, 0), 0.86, 0.92, 0.11)),
        (WHITE, box((0, 0.32, 0.68), (0.16, 0.32, 0.06), 0.055, 4)),
        (WHITE, ball((0.02, 1.10, 0.60), (0.17, 0.17, 0.07))),
        (WHITE, ball((-0.02, 1.71, 0.54), (0.15, 0.15, 0.07))),
        (WHITE, ball((0.68, 1.08, -0.06), (0.07, 0.16, 0.16))),
        (WHITE, ball((0.56, 1.71, 0.03), (0.07, 0.14, 0.14))),
    ]


def gull():
    return "#FDF6EA", (28, 17, 1.02, 1.72), [
        (RED, roof((0, 0.0, 0), 1.42, 0.86, 0.86, 0.13)),
        (BRICK, box((0, 0.84, 0), (0.17, 0.08, 0.92), 0.075)),
        (WHITE, blend(0.34, ball((0.10, 1.32, 0), (0.60, 0.42, 0.40), 0, 12), ball((-0.42, 1.88, 0.04), (0.31, 0.29, 0.29)),
                      ball((0.66, 1.52, 0), (0.30, 0.12, 0.17), 0, 24))),
        ("#D9E2E6", ball((0.20, 1.36, 0.35), (0.42, 0.24, 0.13), 0, 14)),
        (ORANGE, blend(0.06, ball((-0.78, 1.82, 0.05), (0.21, 0.07, 0.12), 0, -4))),
        (INK, ball((-0.55, 1.97, 0.27), (0.05, 0.055, 0.05))),
    ]


def trio():
    return "#F9E4C8", (30, 24, 0.80, 1.78), [
        ("#EADBC0", box((0, -0.02, 0), (1.42, 0.13, 0.78), 0.11)),
        (BLUE, box((-0.80, 0.46, 0.02), (0.39, 0.42, 0.44), 0.11)),
        (INK, roof((-0.80, 0.82, 0.02), 0.56, 0.50, 0.56, 0.09)),
        (RED, box((0.02, 0.80, -0.02), (0.42, 0.76, 0.46), 0.11)),
        (BRICK, cone((0.02, 1.48, -0.02), 0.68, 0.84, 0.09)),
        (GREEN, box((0.84, 0.40, 0.04), (0.39, 0.36, 0.42), 0.11)),
        (YELLOW, roof((0.84, 0.70, 0.04), 0.56, 0.46, 0.55, 0.09)),
        *[(CREAM, ball(p, (0.12, 0.13, 0.06))) for p in [(-0.80, 0.50, 0.46), (0.02, 1.12, 0.44), (0.84, 0.42, 0.46)]],
        (CREAM, box((0.02, 0.32, 0.44), (0.13, 0.24, 0.05), 0.045)),
    ]


def moon():
    glow = "#FFD36B"
    return "#2B3A6B", (32, 22, 1.02, 1.74), [
        ("#F3E9D6", box((0, 0.60, 0), (0.70, 0.60, 0.60), 0.13)),
        (RED, roof((0, 1.12, 0), 0.98, 0.84, 0.78, 0.12)),
        (glow, box((0, 0.60, 0.61), (0.20, 0.20, 0.06), 0.05)),
        (glow, box((0.71, 0.62, 0), (0.06, 0.18, 0.18), 0.05)),
        (glow, ball((-0.98, 1.80, -0.6), (0.27, 0.27, 0.16), 32)),
        (BRICK, box((0.42, 1.78, -0.25), (0.13, 0.32, 0.13), 0.06)),
    ]


MODELS = {f.__name__: f for f in (house, plop, tower, gull, trio, moon)}


def uneven(p):
    """Dents of fingers: broad waves and a little grain."""
    x, y, z = p[:, 0], p[:, 1], p[:, 2]
    a = np.sin(x * 5.1 + 1.3 * np.sin(y * 3.7)) * np.sin(y * 4.3 + z * 2.9 + 0.7) + 0.8 * np.sin(z * 5.9 + x * 2.1) * np.sin(y * 6.7 - x * 3.1)
    b = np.sin(x * 17 + 2 * np.sin(z * 11)) * np.sin(y * 19 + 2 * np.sin(x * 13)) * np.sin(z * 16 + y * 5)
    return 0.013 * a + 0.0042 * b


def render(name, size, samples=2):
    back, (yaw, pitch, height, extent), shapes = MODELS[name]()
    n = size * samples
    colors = np.stack([rgb(c) for c, _ in shapes])

    def field(p):
        d = shapes[0][1](p)
        for _, f in shapes[1:]:
            d = np.minimum(d, f(p))
        return d + uneven(p)

    ya, pa = np.radians(yaw), np.radians(pitch)
    toward = np.array([np.sin(ya) * np.cos(pa), np.sin(pa), np.cos(ya) * np.cos(pa)], np.float32)
    right = np.array([np.cos(ya), 0, -np.sin(ya)], np.float32)
    up = np.cross(toward, right).astype(np.float32)
    g = ((np.arange(n, dtype=np.float32) + 0.5) / n * 2 - 1) * extent
    gx, gy = [a.ravel() for a in np.meshgrid(g, -g)]
    target = np.array([0, height, 0], np.float32)
    eye = target + toward * 9
    aim = target + gx[:, None] * right + gy[:, None] * up
    rays = aim - eye
    rays /= norm(rays)[:, None]

    def march(o, d, far, steps):
        t = np.zeros(len(o), np.float32)
        hit = np.zeros(len(o), bool)
        live = np.arange(len(o))
        for _ in range(steps):
            if not len(live):
                break
            s = field(o[live] + d[live] * t[live, None])
            t[live] += s * 0.85
            near = s < 0.0025
            hit[live[near]] = True
            live = live[~near & (t[live] < far)]
        return t, hit

    # Nothing is nearer than the bounding sphere.
    start = eye + rays * 5.5
    t, hit = march(start, rays, 7.5, 90)
    pos = start + rays * t[:, None]
    # The ground is an endless plane in the colour of the background.
    floor = -start[:, 1] / np.minimum(rays[:, 1], -1e-3)
    ground = ~hit
    gpos = start + rays * floor[:, None]
    gpos[:, 1] = 0
    sun = right * -0.52 + np.array([0, 0.86, 0], np.float32) + np.cross(right, [0, 1, 0]).astype(np.float32) * 0.42
    sun /= np.linalg.norm(sun)

    def shade_light(p, nrm):
        lit = np.ones(len(p), np.float32)
        s = np.full(len(p), 0.04, np.float32)
        for _ in range(26):
            d = field(p + nrm * 0.02 + sun * s[:, None])
            lit = np.minimum(lit, 0.5 + 0.5 * d / (0.16 * s))
            s += np.clip(d, 0.03, 0.22)
        lit = np.clip(lit, 0, 1)
        lit = lit * lit * (3 - 2 * lit)
        occ = np.zeros(len(p), np.float32)
        for h, w in [(0.06, 1.0), (0.14, 0.7), (0.28, 0.45), (0.5, 0.28)]:
            occ += w * np.clip(h - field(p + nrm * h), 0, h) / h
        return lit, np.clip(1 - 0.55 * occ, 0.3, 1)

    out = np.zeros((n * n, 3), np.float32)
    p = pos[hit]
    e = np.float32(0.004)
    nrm = np.stack([field(p + np.eye(3, dtype=np.float32)[i] * e) - field(p - np.eye(3, dtype=np.float32)[i] * e) for i in range(3)], 1)
    nrm /= np.maximum(norm(nrm), 1e-6)[:, None]
    col = colors[np.argmin(np.stack([f(p) for _, f in shapes]), 0)]
    lit, occ = shade_light(p, nrm)
    ndl = nrm @ sun
    wrap = np.clip((ndl + 0.25) / 1.25, 0, 1)
    sky = 0.5 + 0.5 * nrm[:, 1]
    view = -rays[hit]
    half = view + sun
    half /= norm(half)[:, None]
    gloss = np.clip((nrm * half).sum(1), 0, 1) ** 26 * 0.13 * lit
    rim = (1 - np.clip((nrm * view).sum(1), 0, 1)) ** 3
    warm, cool = np.array([1.0, 0.95, 0.86], np.float32), np.array([0.86, 0.93, 1.0], np.float32)
    c = col * (1.02 * wrap * lit)[:, None] * warm + col * ((0.24 + 0.34 * sky) * occ)[:, None] * cool
    # Light travels a little through plasticine, so its shadows keep some colour.
    c += col ** 1.4 * (0.14 * (1 - wrap * lit) * occ)[:, None]
    c += (gloss + 0.07 * rim * occ)[:, None]
    out[hit] = c
    b = rgb(back)
    q = gpos[ground]
    lit, occ = shade_light(q, np.broadcast_to(np.array([0, 1, 0], np.float32), q.shape))
    dark = 0.62 if name != "moon" else 0.5
    k = (dark + (1 - dark) * lit) * (0.62 + 0.38 * occ)
    tone = b * np.array([0.80, 0.84, 0.95], np.float32)
    out[ground] = b * k[:, None] + tone * (1 - k)[:, None] * 0.55
    img = np.clip(out, 0, 1).reshape(n, n, 3).reshape(size, samples, size, samples, 3).mean((1, 3)) ** (1 / 2.2)
    return Image.fromarray((img * 255 + 0.5).astype(np.uint8))


def rounded(im):
    k = 4
    mask = Image.new("L", (im.width * k, im.height * k), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, im.width * k - 1, im.height * k - 1], im.width * k * 0.235, fill=255)
    im = im.convert("RGBA")
    im.putalpha(mask.resize(im.size, Image.LANCZOS))
    return im


def draw(job):
    return job[0], render(*job)


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("names", nargs="*", default=[])
    a.add_argument("--size", type=int, default=512)
    a.add_argument("--out", type=Path, default=ROOT / "design/icons")
    a.add_argument("--install")
    a = a.parse_args()
    a.out.mkdir(parents=True, exist_ok=True)
    if a.install:
        install(a.install)
        return
    names = a.names or list(MODELS)
    with ProcessPoolExecutor(6) as pool:
        for name, im in pool.map(draw, [(n, a.size) for n in names]):
            rounded(im).save(a.out / f"clay-{name}.png", optimize=True)
    pics = [Image.open(a.out / f"clay-{n}.png") for n in names]
    cell, gap = 300, 28
    cols = min(3, len(pics))
    rows = -(-len(pics) // cols)
    sheet = Image.new("RGB", (cols * (cell + gap) + gap, rows * (cell + gap) + gap), "white")
    for i, im in enumerate(pics):
        im = im.resize((cell, cell), Image.LANCZOS)
        sheet.paste(im, (gap + i % cols * (cell + gap), gap + i // cols * (cell + gap)), im)
    sheet.save(a.out / "clay-overview.png", optimize=True)


def install(name):
    """The picture fills both layers of the adaptive icon: 72 of 108 units are visible."""
    back, (yaw, pitch, height, extent), shapes = MODELS[name]()
    MODELS[name] = lambda: (back, (yaw, pitch, height, extent * 108 / 72), shapes)
    full = render(name, 432)
    res = ROOT / "android/res"
    (res / "drawable-nodpi").mkdir(exist_ok=True)
    full.save(res / "drawable-nodpi/icon.webp", quality=90, method=6)
    xml = '<?xml version="1.0" encoding="utf-8"?>\n'
    (res / "mipmap-anydpi-v26/ic_launcher.xml").write_text(
        xml + '<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
        '    <background android:drawable="@drawable/icon" />\n'
        '    <foreground android:drawable="@android:color/transparent" />\n</adaptive-icon>\n', "utf-8", newline="\n")
    seen = rounded(full.crop((72, 72, 360, 360)))
    for dpi, size in {"mdpi": 48, "xhdpi": 96, "xxhdpi": 144}.items():
        seen.resize((size, size), Image.LANCZOS).save(res / f"mipmap-{dpi}/ic_launcher.png", optimize=True)


if __name__ == "__main__":
    main()
