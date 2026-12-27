#!/usr/bin/env python3
"""Renders the pictures of the tutorial with the game itself.

    cargo build --release -p town-desktop
    python tools/lessons.py path/to/town-desktop
"""

import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image

OUT = Path(__file__).resolve().parent.parent / "android/res/drawable-nodpi"
# Colour and camera (yaw, pitch, distance) of every lesson.
SHOTS = [
    (0, "0.7,0.6,4.8"), (0, "0.7,0.42,5.0"), (2, "0.7,0.40,7"), (None, "0.6,0.5,29"), (1, "0.7,0.28,11"),
    (7, "0.7,0.42,5.8"), (2, "0.7,0.42,5.8"), (1, "0.7,0.34,6.8"), (11, "0.7,0.32,7.4"), (3, "0.55,0.62,6.8"),
    (12, "0.7,1.25,7.6"),
    (0, "0.7,0.2,15"), (7, "2.0,0.3,9"), (0, "0.7,0.45,5.6"), (2, "0.7,0.42,6.4"), (1, "1.6,0.28,10"),
]


def shoot(job):
    exe, tmp, i, (color, view) = job
    png = Path(tmp) / f"{i}.png"
    what = ["--seed", "9"] if color is None else ["--lesson", str(i), "--color", str(color)]
    subprocess.run([exe, "--shot", png, *what, "--view", view, "--size", "640x480"], check=True, stdout=subprocess.DEVNULL)
    im = Image.open(png).convert("RGB").resize((320, 240), Image.LANCZOS)
    im.save(OUT / f"lesson_{i}.webp", quality=82, method=6)


def main():
    OUT.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp, ThreadPoolExecutor(4) as pool:
        list(pool.map(shoot, [(sys.argv[1], tmp, i, s) for i, s in enumerate(SHOTS)]))


if __name__ == "__main__":
    main()
