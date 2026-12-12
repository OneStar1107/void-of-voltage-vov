# -*- coding: utf-8 -*-
"""Build assets/readme/chips.png and chips-en.png from real 150% captures.

The three band strips are 1:1 crops of the app's own appearance preview (the
same vov-band.css/vov-band.js the real taskbar uses), not redrawn mockups. The
zoom panels are NEAREST 3x, so every pixel shown is a real pixel of the app.
Run from the repository root:

    python tools/make-chip-sheet.py
"""
from PIL import Image, ImageDraw, ImageFont
import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RAW = os.path.join(ROOT, "docs", "media", "raw")
OUT = os.path.join(ROOT, "assets", "readme")
os.makedirs(OUT, exist_ok=True)

BG = (10, 10, 12)
PANEL = (16, 16, 19)
INK = (244, 244, 247)
MUT = (154, 154, 162)
DIM = (110, 110, 118)
LINE = (40, 40, 46)
ACCENT = {"void": (255, 0, 44), "aurora": (122, 167, 255), "porcelain": (232, 232, 230)}


def font(size, bold=False):
    names = ["C:/Windows/Fonts/msyhbd.ttc", "C:/Windows/Fonts/msyh.ttc"] if bold else \
            ["C:/Windows/Fonts/msyh.ttc", "C:/Windows/Fonts/segoeui.ttf"]
    for name in names:
        try:
            return ImageFont.truetype(name, size)
        except Exception:
            continue
    return ImageFont.load_default()


def text(d, xy, s, size=13, fill=MUT, bold=False):
    d.text(xy, s, font=font(size, bold), fill=fill)


# The crop boxes below belong to the 0.9.4.1.0.1 150% captures. The plate grew
# from 22 to 26 DIP in 0.9.4.1.0.2, so retaking docs/media/raw means re-measuring
# every box; the text already describes the enlarged band.
# skin: (band source, band crop, zoom source, zoom crop, accent, zh name, zh line, zh caption, en name, en line, en caption)
SKINS = [
    ("void", "void-taskbar-crop.png", (230, 226, 850, 290),
     "void-taskbar-crop.png", (405, 232, 748, 288),
     "VOID", "深色工作台 · 等宽数字 · 数字下 2.5px 直尺",
     "右端 21px 类型轮廓（鼠标 / 键盘 / 耳机）压在数字后面，17% 墨；数字保留，修饰降到 38%，左上空心环说明这台已休眠。",
     "VOID", "dark workbench · monospaced figures · 2.5px rule under the digits",
     "A 21px type outline (mouse / keyboard / headset) sits at the right end behind the figure at 17% ink; a sleeping chip keeps its last figure, drops the trim to 38% and shows a hollow ring."),
    ("aurora", "aurora-taskbar-crop3.png", (84, 90, 997, 132),
     "aurora-taskbar-crop3.png", (615, 92, 942, 134),
     "AURORA", "浅色玻璃 · 细体数字 · 数字下 1px 连续弧",
     "右端 20px 类型轮廓；休眠时圆点与弧降到 38%，数字仍用中灰而不是隐藏；充满是勾，充电是天蓝闪电。",
     "AURORA", "light glass · thin figures · 1px continuous arc under the digits",
     "A 20px type outline at the right end; when asleep the dot and arc drop to 38% while the figure stays legible; full is a check, charging is a sky-blue bolt."),
    ("porcelain", "porcelain-settings-look.png", (372, 496, 1633, 552),
     "porcelain-settings-look.png", (1122, 498, 1470, 546),
     "PORCELAIN", "纸白收据 · 衬线数字 · 数字正下 1px 墨线",
     "右端 21px 类型轮廓像盖在纸上的浅墨；休眠时数字仍可读，墨线与品牌标变淡，左上空心环保留。",
     "PORCELAIN", "paper receipt · serif figures · 1px ink rule under the digits",
     "A 21px type outline printed in pale ink at the right end; a sleeping chip keeps the figure readable, fades the rule and mark, and keeps the hollow ring."),
]


def build(lang):
    zh = lang == "zh"
    W = 1600
    pad = 80
    head_h = 132
    title = "任务栏芯片：一眼分清类型，休眠不丢读数" if zh else "Taskbar chips: type at a glance, and sleep keeps the reading"
    sub = ("图标 + 数字形态 · 17% 类型轮廓水印 · 以下全部是 150% 真实界面截图的 1:1 裁切，放大图为 NEAREST 3×"
           if zh else
           "Icon + figure form · 17% type-outline watermark · every strip below is a 1:1 crop of a real 150% capture; zooms are NEAREST 3x")
    foot = ("水印只放在芯片右端：品牌标在左，两枚同尺寸图形会缠在一起。芯片尺寸 26px；数字用等宽 / 细体 / 衬线三种排印。"
            if zh else
            "The watermark lives at the right end only: the brand mark sits at the left, and two same-size outlines would cross strokes. Chips are 26px; figures are mono / thin / serif.")
    rows = []
    for (slug, bandf, bandbox, zoomf, zoombox, name, line, cap, ename, eline, ecap) in SKINS:
        band = Image.open(os.path.join(RAW, bandf)).convert("RGB").crop(bandbox)
        zoom = Image.open(os.path.join(RAW, zoomf)).convert("RGB").crop(zoombox)
        zoom = zoom.resize((zoom.width * 3, zoom.height * 3), Image.NEAREST)
        rows.append((slug, name if zh else ename, line if zh else eline, cap if zh else ecap, band, zoom))
    H = head_h + sum(46 + r[4].height + 12 + r[5].height + 44 + 26 for r in rows) + 16
    canvas = Image.new("RGB", (W, H), BG)
    d = ImageDraw.Draw(canvas)
    text(d, (pad, 44), title, 30, INK, True)
    text(d, (pad, 90), sub, 13, MUT)
    y = head_h
    for slug, name, line, cap, band, zoom in rows:
        inner = 24
        cw = max(band.width, zoom.width) + inner * 2
        x0 = (W - cw) // 2
        block_h = 42 + band.height + 12 + zoom.height + 40
        d.rectangle([x0, y - 14, x0 + cw, y - 14 + block_h], fill=PANEL)
        accent = ACCENT[slug]
        text(d, (x0 + inner, y), name, 19, accent, True)
        text(d, (x0 + inner + 140, y + 4), line, 13, MUT)
        y += 40
        canvas.paste(band, (x0 + inner, y))
        d.rectangle([x0 + inner - 1, y - 1, x0 + inner + band.width, y + band.height], outline=LINE)
        y += band.height + 12
        canvas.paste(zoom, (x0 + inner, y))
        d.rectangle([x0 + inner - 1, y - 1, x0 + inner + zoom.width, y + zoom.height], outline=LINE)
        text(d, (x0 + inner, y + zoom.height + 9), cap, 12, DIM)
        y += zoom.height + 40 + 26
    text(d, (pad, H - 44), foot, 12, DIM)
    out = os.path.join(OUT, "chips.png" if zh else "chips-en.png")
    canvas.save(out, optimize=True)
    print(out, os.path.getsize(out), canvas.size)


build("zh")
build("en")
