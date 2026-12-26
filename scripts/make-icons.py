#!/usr/bin/env python3
"""Draws Sono's app icon and saves every size of it. Needs Pillow: python3 scripts/make-icons.py

The dots are a 7 by 7 grid. They sit well inside a circle, so a phone that cuts app icons round
(most do) never cuts off a dot. The Mac keeps the rounded square every Mac app has.
"""
import io
import struct
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
ICONS = ROOT / "app/src-tauri/icons"
RES = ROOT / "app/src-tauri/gen/android/app/src/main/res"

BARS = [2, 4, 6, 7, 5, 3, 4]  # how many dots are lit in each column, from the bottom
BLACK, WHITE, DIM, RED = "#0b0b0b", "#f2f2f2", "#3a3a3a", "#ff3b30"

# All in parts of the round icon's radius: the grid's step, a lit dot and a dim one.
STEP, LIT, OFF = 0.195, 0.064, 0.027


def dots():
    """(x, y, radius, colour) of every dot, around 0,0 in a circle of radius 1."""
    for col, lit in enumerate(BARS):
        for row in range(7):
            on = row < lit
            colour = RED if row == 6 and on else WHITE if on else DIM
            yield (col - 3) * STEP, (3 - row) * STEP, LIT if on else OFF, colour


def draw(size, shape, radius, corner=0.0, grid=1.0):
    """`radius`: the circle's, as a part of the picture's width. `shape`: round, square or none.
    `grid` makes the dots bigger, for a shape with room in its corners."""
    s = max(size * 4, 1024)
    im = Image.new("RGBA", (s, s))
    d = ImageDraw.Draw(im)
    c, r = s / 2, s * radius
    box = (c - r, c - r, c + r, c + r)
    if shape == "round":
        d.ellipse(box, fill=BLACK)
    elif shape == "square":
        d.rounded_rectangle(box, corner * s, fill=BLACK)
    for x, y, dot, colour in dots():
        if colour == DIM and size < 40:
            continue  # only smudges at this size
        x, y, dot = c + x * r * grid, c + y * r * grid, dot * r * grid
        d.ellipse((x - dot, y - dot, x + dot, y + dot), fill=colour)
    return im.resize((size, size), Image.LANCZOS)


def desktop(size):
    return draw(size, "round", 0.48)


def mac(size):
    return draw(size, "square", 0.4375, 0.211, 1.1)


def png(im):
    out = io.BytesIO()
    im.save(out, "PNG", optimize=True)
    return out.getvalue()


def svg():
    r = 0.48 * 1024
    circles = "\n".join(
        f'  <circle cx="{512 + x * r:.1f}" cy="{512 + y * r:.1f}" r="{dot * r:.1f}" fill="{colour}"/>' for x, y, dot, colour in dots()
    )
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">\n'
        f'  <circle cx="512" cy="512" r="{r:.1f}" fill="{BLACK}"/>\n{circles}\n</svg>\n'
    )


def themed():
    """Android 13+: one colour, tinted to match the wallpaper, so only the lit dots."""
    paths = []
    for x, y, dot, colour in dots():
        if colour == DIM:
            continue
        x, y, dot = 54 + x * 36, 54 + y * 36, dot * 36
        paths.append(
            f'    <path android:fillColor="#FF000000" android:pathData="M{x:.2f},{y:.2f}m-{dot:.2f},0'
            f'a{dot:.2f},{dot:.2f} 0,1 1,{2 * dot:.2f} 0a{dot:.2f},{dot:.2f} 0,1 1,-{2 * dot:.2f} 0"/>'
        )
    return (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<!-- Android 13+ "themed icons": Sono\'s dots in one colour, tinted to match the wallpaper.\n'
        "     Drawn by scripts/make-icons.py. -->\n"
        '<vector xmlns:android="http://schemas.android.com/apk/res/android"\n'
        '    android:width="108dp"\n    android:height="108dp"\n'
        '    android:viewportWidth="108"\n    android:viewportHeight="108">\n' + "\n".join(paths) + "\n</vector>\n"
    )


def main():
    (ROOT / "assets/icon.svg").write_text(svg())
    desktop(1024).save(ROOT / "assets/icon.png", optimize=True)

    for name, size in {"32x32": 32, "128x128": 128, "128x128@2x": 256, "icon": 512}.items():
        desktop(size).save(ICONS / f"{name}.png", optimize=True)
    sizes = [16, 24, 32, 48, 64, 256]
    desktop(256).save(ICONS / "icon.ico", sizes=[(s, s) for s in sizes], append_images=[desktop(s) for s in sizes])
    kinds = {"icp4": 16, "icp5": 32, "ic07": 128, "ic08": 256, "ic09": 512, "ic10": 1024, "ic11": 32, "ic12": 64, "ic13": 256, "ic14": 512}
    parts = b"".join(k.encode() + struct.pack(">I", len(p) + 8) + p for k, p in ((k, png(mac(s))) for k, s in kinds.items()))
    (ICONS / "icon.icns").write_bytes(b"icns" + struct.pack(">I", len(parts) + 8) + parts)

    for folder, scale in {"mdpi": 1, "hdpi": 1.5, "xhdpi": 2, "xxhdpi": 3, "xxxhdpi": 4}.items():
        out = RES / f"mipmap-{folder}"
        # Android draws the black behind it and cuts the shape: 72 of the 108 across can show
        draw(int(108 * scale), "none", 36 / 108).save(out / "ic_launcher_foreground.png", optimize=True)
        for name in ("ic_launcher", "ic_launcher_round"):
            desktop(int(48 * scale)).save(out / f"{name}.png", optimize=True)
    (RES / "drawable/ic_launcher_monochrome.xml").write_text(themed())
    colour = RES / "values/ic_launcher_background.xml"
    colour.write_text(f'<?xml version="1.0" encoding="utf-8"?>\n<resources>\n  <color name="ic_launcher_background">{BLACK}</color>\n</resources>\n')


if __name__ == "__main__":
    main()
