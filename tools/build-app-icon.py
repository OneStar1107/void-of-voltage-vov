#!/usr/bin/env python3
"""Regenerate the app/installer icon from the transparent mark SVGs.

Until 0.8.2 the shipped icon carried a rounded #0B0B0D plate behind the ghost
(the 0.7.0 changelog added it so a near-white ghost would stay visible in a
light Explorer). The owner asked for the plate to go: transparent background,
ghost + bolt only.

The source of truth is assets/logo/mark-*.svg, which are already transparent
rect art. This script rasterises them at the sizes Windows asks for, with
integer snapping so the pixel art stays crisp, and writes both the PNGs Tauri
bundles and a multi-resolution .ico for Explorer / the NSIS wizard.

Run with the bundled Python (Pillow is required):
    <python> tools/build-app-icon.py
"""

import re
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
LOGO = ROOT / "assets" / "logo"
ICONS = ROOT / "app" / "src-tauri" / "icons"

RECT = re.compile(
    r'<rect\s+x="(\d+)"\s+y="(\d+)"\s+width="(\d+)"\s+height="(\d+)"\s+fill="(#[0-9A-Fa-f]{6})"'
)
VIEWBOX = re.compile(r'viewBox="0 0 (\d+) (\d+)"')


def load(name: str):
    text = (LOGO / name).read_text(encoding="utf-8")
    match = VIEWBOX.search(text)
    if not match:
        raise SystemExit(f"{name}: no viewBox")
    size = int(match.group(1))
    rects = [
        (int(x), int(y), int(w), int(h), fill)
        for x, y, w, h, fill in RECT.findall(text)
    ]
    if not rects:
        raise SystemExit(f"{name}: no rects")
    return size, rects


def render(name: str, pixels: int) -> Image.Image:
    viewbox, rects = load(name)
    image = Image.new("RGBA", (pixels, pixels), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    scale = pixels / viewbox
    for x, y, w, h, fill in rects:
        x1, y1 = round(x * scale), round(y * scale)
        x2, y2 = round((x + w) * scale), round((y + h) * scale)
        if x2 > x1 and y2 > y1:
            draw.rectangle([x1, y1, x2 - 1, y2 - 1], fill=fill)
    return image


# Native designs where they exist (the 16/32 marks deliberately drop the bolt,
# because it turns into a red speck below 32 px); the rest scale from the 512
# viewBox with integer snapping.
PNGS = {
    "32x32.png": ("mark-32-small.svg", 32),
    "64x64.png": ("mark-64.svg", 64),
    "128x128.png": ("mark-128.svg", 128),
    "128x128@2x.png": ("mark-256.svg", 256),
    "icon.png": ("mark-256.svg", 512),
}
ICO_SIZES = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]


def main() -> None:
    ICONS.mkdir(parents=True, exist_ok=True)
    for name, (source, pixels) in PNGS.items():
        image = render(source, pixels)
        image.save(ICONS / name, format="PNG")
        print(f"{name}: {pixels}x{pixels} from {source}")

    base = render("mark-256.svg", 256)
    base.save(ICONS / "icon.ico", format="ICO", sizes=ICO_SIZES)
    print(f"icon.ico: {', '.join(f'{w}x{h}' for w, h in ICO_SIZES)}")

    # The plate must be gone: the area the old black rounded square occupied
    # (roughly 8% inset) has to be fully transparent.
    check = Image.open(ICONS / "128x128.png").convert("RGBA")
    plate = check.getpixel((10, 64))[3] + check.getpixel((64, 10))[3]
    if plate != 0:
        raise SystemExit(f"icon still has a plate at the edge (alpha={plate})")
    print("plate check: transparent edge OK")


if __name__ == "__main__":
    main()
