# -*- coding: utf-8 -*-
"""Lay out the three real 0.9.6 panel windows side by side."""
from PIL import Image, ImageDraw, ImageFont
import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RAW = os.path.join(ROOT, "docs", "media", "raw096")
OUT = os.path.join(ROOT, "assets", "readme", "panels.png")
BG = (10, 10, 12); INK = (245, 245, 247); MUT = (150, 150, 158)
fb = lambda s: ImageFont.truetype("C:/Windows/Fonts/seguisb.ttf", s)
fr = lambda s: ImageFont.truetype("C:/Windows/Fonts/segoeui.ttf", s)
specs = [
    ("void-panel.png", "VOID", "SINGLE COLUMN · MONO FIGURES · PIN LINE"),
    ("aurora-panel.png", "AURORA", "TWO-COLUMN CARDS · PIN STAR"),
    ("porcelain-panel.png", "PORCELAIN", "PAPER RECEIPT · DOTTED ROWS · AVERAGE"),
]
H2 = 560; pics = []
for fn, name, sub in specs:
    im = Image.open(os.path.join(RAW, fn)).convert("RGB")
    s = H2 / im.height
    im = im.resize((round(im.width * s), H2), Image.LANCZOS)
    pics.append((im, name, sub))
W = 48 * 2 + sum(p.width for p, _, _ in pics) + 40 * 2
H = 96 + H2 + 56
canvas = Image.new("RGB", (W, H), BG); d = ImageDraw.Draw(canvas)
d.text((48, 26), "THREE PANELS — THREE STRUCTURES, NOT THREE COLOURS", font=fb(22), fill=INK)
x = 48; y = 96
for im, name, sub in pics:
    d.text((x, y - 36), name, font=fb(18), fill=INK)
    d.text((x, y - 14), sub, font=fr(10), fill=MUT)
    canvas.paste(im, (x, y)); d.rectangle([x, y, x + im.width - 1, y + im.height - 1], outline=(44, 44, 50))
    x += im.width + 40
canvas.save(OUT, optimize=True)
print(OUT, canvas.size, os.path.getsize(OUT))