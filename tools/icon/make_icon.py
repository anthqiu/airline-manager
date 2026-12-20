"""Draws the placeholder app icon (src-tauri/app-icon.png, 1024x1024).

Run ``pnpm tauri icon src-tauri/app-icon.png`` afterwards to regenerate the
platform icon set in ``src-tauri/icons/``. Requires Pillow.
"""

from __future__ import annotations

import math
import sys
from pathlib import Path

from PIL import Image, ImageDraw

SIZE = 1024
SCALE = 4  # Supersampling factor for smooth edges.


def main(out: Path) -> None:
    s = SIZE * SCALE
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    margin = int(s * 0.06)
    draw.rounded_rectangle([margin, margin, s - margin, s - margin], radius=int(s * 0.2), fill=(17, 45, 78, 255))

    # A great-circle style arc between two airports.
    a = (s * 0.22, s * 0.68)
    b = (s * 0.78, s * 0.68)
    peak = s * 0.30
    points = []
    for i in range(201):
        t = i / 200
        x = a[0] + (b[0] - a[0]) * t
        y = a[1] - (a[1] - peak) * math.sin(math.pi * t)
        points.append((x, y))
    draw.line(points, fill=(88, 166, 255, 255), width=int(s * 0.035), joint="curve")
    r = s * 0.055
    for cx, cy in (a, b):
        draw.ellipse([cx - r, cy - r, cx + r, cy + r], fill=(255, 255, 255, 255))

    img.resize((SIZE, SIZE), Image.LANCZOS).save(out)


if __name__ == "__main__":
    main(Path(sys.argv[1]))
