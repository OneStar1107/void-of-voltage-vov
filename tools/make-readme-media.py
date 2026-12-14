# -*- coding: utf-8 -*-
"""Build the README media from the 0.9.6 captures in docs/media/raw096.

Every panel is a crop, a fitted copy, or a native-resolution capture of the
running app; this script only labels and lays the real pixels out. Run from the
repository root:

    python tools/make-readme-media.py

The raw captures are local (docs/ is ignored by git). Re-run the capture
session from VERIFICATION.md before regenerating on a newer build.
"""
from PIL import Image, ImageDraw, ImageFont
import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RAW = os.path.join(ROOT, "docs", "media", "raw096")
OUT = os.path.join(ROOT, "assets", "readme")
os.makedirs(OUT, exist_ok=True)

BG = (10, 10, 12)
PANEL = (15, 15, 18)
INK = (245, 245, 247)
MUT = (150, 150, 158)
LINE = (48, 48, 55)
RED = (255, 0, 44)
BLUE = (122, 167, 255)


def font(size, bold=False, mono=False):
    names = []
    if mono:
        names = ["C:/Windows/Fonts/consola.ttf"]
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


def save(im, name, **kw):
    p = os.path.join(OUT, name)
    im.save(p, optimize=True, **kw)
    print(name, os.path.getsize(p), im.size)


# ---------------------------------------------------------------- hero
hero_sources = [
    ("void", "VOID", "DARK WORKBENCH", RED),
    ("aurora", "AURORA", "LIGHT CARDS", BLUE),
    ("porcelain", "PORCELAIN", "PAPER RECEIPT", (235, 235, 235)),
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
save(hero, "hero.png")

# ---------------------------------------------------------------- six widget forms (VOID page crop)
src = Image.open(os.path.join(RAW, "void-settings-widget.png")).convert("RGB").crop((150, 325, 1100, 805))
src = fit(src, 1600, 900)
W, H = 1600 + 96, 56 + src.height + 56
wf = Image.new("RGB", (W, H), BG)
d = ImageDraw.Draw(wf)
header(d, "VOID · SIX WIDGET FORMS — LIVE FROM SETTINGS 03", 48, 22, INK, 20)
wf.paste(src, (48, 56))
border(wf, (48, 56, src.width, src.height))
save(wf, "widget-forms.png")

# ---------------------------------------------------------------- real widget window on desktop
# The window is captured with its transparent margin; pure black corners become
# transparent so the card can sit on either GitHub theme without a dark box.
wv = Image.open(os.path.join(RAW, "void-widget-multi.png")).convert("RGBA")
px = wv.load()
for y in range(wv.height):
    for x in range(wv.width):
        r, g, b, a = px[x, y]
        if r + g + b <= 6:
            px[x, y] = (0, 0, 0, 0)
save(wv, "widget-void.png")

# ---------------------------------------------------------------- about page crop
ab = Image.open(os.path.join(RAW, "void-settings-about.png")).convert("RGB").crop((140, 500, 1110, 1060))
save(ab, "about.png")

# ---------------------------------------------------------------- taskbar band matrix (3 skins x 4 forms)
band_skins = [("void", "VOID", RED), ("aurora", "AURORA", BLUE), ("porcelain", "PORCELAIN", (232, 232, 230))]
band_forms = [("chip", "ICON + FIGURE  ·  CHIP"), ("capsule", "CAPSULE"), ("ring", "RING"), ("dial", "DIAL")]
CELL_W, CELL_H = 530, 48
X0 = 48
BLOCK_GAP = 40
W = X0 * 2 + len(band_skins) * CELL_W + (len(band_skins) - 1) * BLOCK_GAP
HEAD = 92
ROW_LABEL = 18
ROW_STEP = ROW_LABEL + CELL_H + 16
H = HEAD + len(band_forms) * ROW_STEP + 44
bf = Image.new("RGB", (W, H), BG)
d = ImageDraw.Draw(bf)
d.text((X0, 22), "TASKBAR BAND — THREE SKINS × FOUR FORMS, NATIVE GDI+", font=font(22, bold=True), fill=INK)
d.text((X0, 54), "real WS_POPUP layered windows owned by the taskbar · 32 DIP box · 150% · 1:1 crops of the live band", font=font(12, mono=True), fill=MUT)
for si, (slug, name, accent) in enumerate(band_skins):
    x = X0 + si * (CELL_W + BLOCK_GAP)
    d.text((x, HEAD - 12), name, font=font(17, bold=True), fill=accent)
    y = HEAD + 18
    for fi, (form, label) in enumerate(band_forms):
        d.text((x, y), label, font=font(12, bold=True), fill=MUT)
        im = Image.open(os.path.join(RAW, f"band-{slug}-{form}.png")).convert("RGB")
        # The bands are right aligned; the widest (AURORA capsules) starts 153 px
        # from the right minus 4 px, so 530 px holds every chip uncut. All four
        # forms are compared at the same scale without resampling.
        strip = im.crop((im.width - CELL_W, 0, im.width, CELL_H))
        bf.paste(strip, (x, y + ROW_LABEL))
        border(bf, (x, y + ROW_LABEL, CELL_W, CELL_H), (46, 46, 53))
        y += ROW_STEP
save(bf, "band-forms.png")

# ---------------------------------------------------------------- demo gif (3 skins x device / look / widget)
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
                   duration=1600, loop=0, optimize=True, disposal=2)
print("demo.gif", os.path.getsize(os.path.join(OUT, "demo.gif")))
