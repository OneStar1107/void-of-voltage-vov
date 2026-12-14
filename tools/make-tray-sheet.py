# -*- coding: utf-8 -*-
"""Real 24 px tray device icons, dumped by vov.exe --dump-icons on 0.9.6, laid out per skin."""
from PIL import Image, ImageDraw, ImageFont
import os, struct

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RAW = os.path.join(ROOT, "docs", "media", "raw096")
OUT = os.path.join(ROOT, "assets", "readme", "tray-icons.png")
BG = (15, 15, 18)
S, PAD = 120, 44
NAMES = [("rog-keyboard-idle", "keyboard"), ("rog-mouse-idle", "mouse"), ("xib-headset-idle", "headset")]
SKINS = [("void", "VOID", (255, 0, 44)), ("aurora", "AURORA", (122, 167, 255)), ("porcelain", "PORCELAIN", (235, 235, 235))]

def read_bmp(path):
    data = open(path, "rb").read()
    off = struct.unpack_from("<I", data, 10)[0]
    w = struct.unpack_from("<i", data, 18)[0]
    h = struct.unpack_from("<i", data, 22)[0]
    px = data[off:]; im = Image.new("RGBA", (w, h)); out = im.load()
    for y in range(abs(h)):
        src_y = y if h < 0 else h - 1 - y
        for x in range(w):
            i = (y * w + x) * 4
            b, g, r, a = px[i:i + 4]
            out[x, src_y] = (r, g, b, a)
    return im

W = PAD * 2 + len(NAMES) * S + (len(NAMES) - 1) * 32
H = 64 + len(SKINS) * (S + 52) + 28
im = Image.new("RGB", (W, H), BG); d = ImageDraw.Draw(im)
fb = lambda s: ImageFont.truetype("C:/Windows/Fonts/seguisb.ttf", s)
fr = lambda s: ImageFont.truetype("C:/Windows/Fonts/segoeui.ttf", s)
d.text((PAD, 20), "REAL TRAY DEVICE ICONS · 24 px · 5× NEAREST", font=fb(16), fill=(245, 245, 247))
y = 64
for slug, label, accent in SKINS:
    d.text((PAD, y), label, font=fb(15), fill=accent)
    yy = y + 26
    for c, (name, col) in enumerate(NAMES):
        icon = read_bmp(os.path.join(RAW, "icons-" + slug, name + ".bmp")).resize((S, S), Image.NEAREST)
        x = PAD + c * (S + 32)
        tile = Image.new("RGBA", (S, S), (15, 15, 18, 255)); tile.alpha_composite(icon)
        d.rectangle([x - 1, yy - 1, x + S, yy + S], outline=(40, 40, 46))
        im.paste(tile.convert("RGB"), (x, yy))
        d.text((x, yy + S + 6), col, font=fr(11), fill=(150, 150, 158))
    y = yy + S + 52
im.save(OUT, optimize=True)
print(OUT, im.size, os.path.getsize(OUT))
