# -*- coding: utf-8 -*-
"""Build the README media from real 0.9.4.0.1.4 captures.

Inputs live in docs/media/raw (local, ignored by git). Outputs are committed
under assets/readme/. Run from the repository root:

    python tools/make-readme-media.py

The captures are Windows screenshots at 150% (1684x1174 for the settings
window). Nothing here fabricates a screen: every panel is a crop or a scaled
capture, and the numbers on the timeline come from %LOCALAPPDATA%\VOV\boot.log.
"""
from PIL import Image, ImageDraw, ImageFont
import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RAW = os.path.join(ROOT, "docs", "media", "raw")
OUT = os.path.join(ROOT, "assets", "readme")
os.makedirs(OUT, exist_ok=True)

BG = (10, 10, 12)
INK = (245, 245, 247)
MUT = (150, 150, 158)
LINE = (54, 54, 60)
RED = (255, 0, 44)
BLUE = (110, 160, 255)

def font(size, bold=False, mono=False):
    names = []
    if mono:
        names = ["C:/Windows/Fonts/consola.ttf", "C:/Windows/Fonts/Consolas.ttf"]
    elif bold:
        names = ["C:/Windows/Fonts/seguisb.ttf", "C:/Windows/Fonts/arialbd.ttf"]
    else:
        names = ["C:/Windows/Fonts/segoeui.ttf", "C:/Windows/Fonts/arial.ttf"]
    for name in names:
        try:
            return ImageFont.truetype(name, size)
        except Exception:
            continue
    return ImageFont.load_default()

def fit(im, w, h):
    im = im.convert("RGB")
    scale = min(w / im.width, h / im.height)
    nw, nh = max(1, round(im.width * scale)), max(1, round(im.height * scale))
    return im.resize((nw, nh), Image.LANCZOS)

def paste_center(canvas, im, box):
    x, y, w, h = box
    canvas.paste(im, (x + (w - im.width) // 2, y + (h - im.height) // 2))

def border(canvas, box, color=LINE):
    x, y, w, h = box
    ImageDraw.Draw(canvas).rectangle([x, y, x + w - 1, y + h - 1], outline=color, width=1)

def header(d, text, x, y, accent=INK, size=22):
    d.text((x, y), text, font=font(size, bold=True), fill=accent)

# ---------------------------------------------------------------- hero
hero_sources = [
    ("void", "VOID", "DARK WORKBENCH", RED),
    ("aurora", "AURORA", "GLASS WINDOW", (122, 167, 255)),
    ("porcelain", "PORCELAIN", "EDITORIAL PAPER", (235, 235, 235)),
]
card_w, card_h, gap, pad, top = 720, 502, 26, 48, 92
W = pad * 2 + card_w * 3 + gap * 2
H = top + card_h + 64
hero = Image.new("RGB", (W, H), BG)
d = ImageDraw.Draw(hero)
for i, (slug, name, sub, accent) in enumerate(hero_sources):
    x = pad + i * (card_w + gap)
    d.text((x, 26), name, font=font(26, bold=True), fill=accent)
    d.text((x, 60), sub, font=font(13, mono=True), fill=MUT)
    src = Image.open(os.path.join(RAW, slug + "-settings-devices.png"))
    paste_center(hero, fit(src, card_w, card_h), (x, top, card_w, card_h))
    border(hero, (x, top, card_w, card_h), (44, 44, 50))
hero.save(os.path.join(OUT, "hero.png"), optimize=True)

# ---------------------------------------------------------------- six widget forms (VOID page crop)
src = Image.open(os.path.join(RAW, "void-settings-widget.png")).crop((140, 290, 1125, 800))
src = fit(src, 1600, 900)
W, H = 1600 + 96, 56 + src.height + 56
wf = Image.new("RGB", (W, H), BG)
d = ImageDraw.Draw(wf)
header(d, "VOID · SIX WIDGET FORMS (ONE LIVE PAGE, NOT MOCKUPS)", 48, 22, INK, 20)
wf.paste(src, (48, 56))
border(wf, (48, 56, src.width, src.height))
wf.save(os.path.join(OUT, "widget-forms.png"), optimize=True)

# ---------------------------------------------------------------- demo gif
frames = [
    ("void", "devices", "VOID · DEVICES"),
    ("void", "look", "VOID · TASKBAR FORMS"),
    ("void", "widget", "VOID · WIDGETS"),
    ("aurora", "devices", "AURORA · DEVICES"),
    ("aurora", "look", "AURORA · TASKBAR FORMS"),
    ("aurora", "widget", "AURORA · WIDGETS"),
    ("porcelain", "devices", "PORCELAIN · DEVICES"),
    ("porcelain", "look", "PORCELAIN · TASKBAR FORMS"),
    ("porcelain", "widget", "PORCELAIN · WIDGETS"),
]
FIT_W, FIT_H, HEAD = 1000, 697, 52
gif_frames = []
for slug, page, title in frames:
    im = Image.open(os.path.join(RAW, f"{slug}-settings-{page}.png"))
    im = fit(im, FIT_W, FIT_H)
    canvas = Image.new("RGB", (FIT_W, FIT_H + HEAD), BG)
    canvas.paste(im, ((FIT_W - im.width) // 2, HEAD + (FIT_H - im.height) // 2))
    d = ImageDraw.Draw(canvas)
    d.rectangle([0, 0, FIT_W, HEAD], fill=(15, 15, 18))
    d.text((28, 15), title, font=font(18, bold=True), fill=INK)
    d.line([(0, HEAD - 1), (FIT_W, HEAD - 1)], fill=(40, 40, 46), width=1)
    gif_frames.append(canvas.convert("P", palette=Image.ADAPTIVE, colors=160))
gif_frames[0].save(os.path.join(OUT, "demo.gif"), save_all=True, append_images=gif_frames[1:],
                   duration=1500, loop=0, optimize=True, disposal=2)

for name in ["hero.png", "widget-forms.png", "demo.gif"]:
    p = os.path.join(OUT, name)
    print(name, os.path.getsize(p))
