# -*- coding: utf-8 -*-
"""Real 24 px tray icons, dumped by vov.exe --dump-icons, laid out per skin."""
from PIL import Image, ImageDraw, ImageFont
import struct

ROOT = r"E:\项目\Void Of Voltage（VOV）"
BG = (15, 15, 18)
S, PAD = 120, 44
NAMES = [("rog-keyboard-idle", "keyboard"), ("rog-mouse-idle", "mouse"), ("xib-headset-idle", "headset")]
SKINS = [("void", "VOID", (255, 0, 44)), ("aurora", "AURORA", (122, 167, 255)), ("porcelain", "PORCELAIN", (235, 235, 235))]

def read_bmp(path):
    data = open(path, "rb").read()
    off = struct.unpack_from("<I", data, 10)[0]
    w = struct.unpack_from("<i", data, 18)[0]
    h = struct.unpack_from("<i", data, 22)[0]
    px = data[off:]
    im = Image.new("RGBA", (w, h))
    out = im.load()
    for y in range(h):
        for x in range(w):
            i = ((h - 1 - y) * w + x) * 4
            b, g, r, a = px[i:i + 4]
            out[x, y] = (r, g, b, a)
    return im

W = PAD * 2 + len(NAMES) * S + (len(NAMES) - 1) * 32
H = 64 + len(SKINS) * (S + 52) + 28
im = Image.new("RGB", (W, H), BG)
d = ImageDraw.Draw(im)
fb = lambda s: ImageFont.truetype("C:/Windows/Fonts/seguisb.ttf", s)
fr = lambda s: ImageFont.truetype("C:/Windows/Fonts/segoeui.ttf", s)
d.text((PAD, 20), "REAL TRAY ICONS · 24 px SOURCE · DARK TASKBAR", font=fb(18), fill=(245, 245, 247))
y = 64
for slug, label, accent in SKINS:
    d.text((PAD, y), label, font=fb(15), fill=accent)
    yy = y + 26
    for c, (name, col) in enumerate(NAMES):
        icon = read_bmp(rf"E:/vov-verify/icons-{slug}/{name}.bmp").resize((S, S), Image.NEAREST)
        x = PAD + c * (S + 32)
        tile = Image.new("RGBA", (S, S), (15, 15, 18, 255))
        tile.alpha_composite(icon)
        d.rectangle([x - 1, yy - 1, x + S, yy + S], outline=(40, 40, 46))
        im.paste(tile.convert("RGB"), (x, yy))
        d.text((x, yy + S + 6), col, font=fr(11), fill=(150, 150, 158))
    y = yy + S + 52
im.save(ROOT + r"\assets\readme\tray-icons.png")
print("tray-icons.png", im.size)
