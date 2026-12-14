# -*- coding: utf-8 -*-
"""Build assets/readme/chips.png and chips-en.png from real 0.9.6 taskbar captures.

The strips are native-resolution screen captures of the live VovBandHost window
(the taskbar band itself), not the settings preview. The zoom panels are
NEAREST 3x so every pixel shown is a real pixel of the app. Run from the root:

    python tools/make-chip-sheet.py
"""
from PIL import Image, ImageDraw, ImageFont
import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RAW = os.path.join(ROOT, "docs", "media", "raw096")
OUT = os.path.join(ROOT, "assets", "readme")
BG = (10, 10, 12); PANEL = (16, 16, 19); INK = (244, 244, 247); MUT = (154, 154, 162); DIM = (110, 110, 118); LINE = (40, 40, 46)
ACCENT = {"void": (255, 0, 44), "aurora": (122, 167, 255), "porcelain": (232, 232, 230)}

def font(size, bold=False):
    names = (["C:/Windows/Fonts/msyhbd.ttc", "C:/Windows/Fonts/msyh.ttc"] if bold else
             ["C:/Windows/Fonts/msyh.ttc", "C:/Windows/Fonts/segoeui.ttf"])
    for name in names:
        try:
            return ImageFont.truetype(name, size)
        except Exception:
            pass
    return ImageFont.load_default()

def wrap_px(text, f, maxw):
    lines, line = [], ""
    for word in text.split(" "):
        trial = (line + " " + word).strip()
        if f.getlength(trial) <= maxw or not line:
            line = trial
        else:
            lines.append(line); line = word
    if line: lines.append(line)
    return lines

SKINS = [
    dict(slug="void", name="VOID",
         zh_line="深色工作台 · 等宽数字 · 数字下 2.5px 直尺",
         en_line="dark workbench · monospaced figures · 2.5px rule under the digits",
         zh_cap="实测：ROG 战刃 3 AP 100%（未连接）、ROG 夜魔 X 87%（未连接）、西伯利亚 T7 GT 100%（满电）。右端是 21px 类型轮廓水印（17% 墨）；未连接使用中性暗色与问号，不再借用在线绿色。",
         en_cap="Measured: ROG Gladius III AP 100% (not connected), ROG Azoth X 87% (not connected), XIBERIA T7 GT 100% (full). A 21px type outline sits at the right end at 17% ink; not-connected reads neutral with a question mark instead of online green."),
    dict(slug="aurora", name="AURORA",
         zh_line="浅色玻璃 · 细体数字 · 数字下 1px 连续弧",
         en_line="light glass · thin figures · 1px continuous arc under the digits",
         zh_cap="20px 类型轮廓水印；未连接是中性暗色问号，满电是勾。休眠时圆点、弧与品牌标降到 38%，数字仍可读，左上角保留空心环。",
         en_cap="A 20px type outline; not-connected shows the neutral question mark and full shows a check. When asleep the dot, arc and brand mark drop to 38% while the figure stays readable, with a hollow ring at the top-left."),
    dict(slug="porcelain", name="PORCELAIN",
         zh_line="纸白收据 · 衬线数字 · 数字正下 1px 墨线",
         en_line="paper receipt · serif figures · 1px ink rule directly under the digits",
         zh_cap="21px 类型轮廓水印；未连接是中性暗色问号，满电是勾。休眠时墨线与品牌标变淡，数字仍可读，左上角空心环保留。",
         en_cap="A 21px type outline; not-connected shows the neutral question mark and full shows a check. When asleep the rule and mark fade, the figure stays readable, and the hollow ring remains."),
]

def build(lang):
    zh = lang == "zh"
    W, pad = 1600, 80
    title = "任务栏芯片：原生 GDI+ 绘制，状态一眼分清" if zh else "Taskbar chips: native GDI+, and every state reads at a glance"
    sub = ("图标 + 数字形态 · 150% 真实任务栏的 1:1 裁切 · 放大图为 NEAREST 3×" if zh else
           "icon + figure form · 1:1 crops of the real 150% taskbar · zooms are NEAREST 3x")
    foot = ("水印只在 chip 形态的右端：VOID / PORCELAIN 21px，AURORA 20px；胶囊、数字环、刻度表盘没有水印。芯片高 26 DIP。" if zh else
            "The watermark lives only at the right end of the chip form: 21px on VOID / PORCELAIN, 20px on AURORA. Capsule, ring and dial carry none. Chips are 26 DIP tall.")
    # measure height first
    blocks = []
    for s in SKINS:
        band = Image.open(os.path.join(RAW, f"band-{s['slug']}-chip.png")).convert("RGB")
        # The right 395 px hold the three chips; zoom 3x with nearest.
        zoom_crop = band.crop((band.width - 395, 0, band.width, band.height))
        zoom = zoom_crop.resize((zoom_crop.width * 3, zoom_crop.height * 3), Image.NEAREST)
        blocks.append((s, band, zoom))
    H = 150
    for s, band, zoom in blocks:
        cap = s["zh_cap"] if zh else s["en_cap"]
        cap_lines = wrap_px(cap, font(13), 1185)
        H += 46 + band.height + 12 + zoom.height + 12 + len(cap_lines) * 21 + 44 + 14
    H += 16
    canvas = Image.new("RGB", (W, H), BG); d = ImageDraw.Draw(canvas)
    d.text((pad, 44), title, font=font(30, True), fill=INK)
    d.text((pad, 88), sub, font=font(13), fill=MUT)
    y = 132
    for (s, band, zoom) in blocks:
        inner = 24
        cw = max(band.width, zoom.width) + inner * 2
        x0 = (W - cw) // 2
        cap = s["zh_cap"] if zh else s["en_cap"]
        cap_lines = wrap_px(cap, font(13), 1185)
        block_h = 42 + band.height + 12 + zoom.height + 12 + len(cap_lines) * 21 + 16
        d.rectangle([x0, y - 12, x0 + cw, y - 12 + block_h], fill=PANEL)
        d.text((x0 + inner, y), s["name"], font=font(19, True), fill=ACCENT[s["slug"]])
        d.text((x0 + inner + 150, y + 3), s["zh_line"] if zh else s["en_line"], font=font(13), fill=MUT)
        y += 38
        canvas.paste(band, (x0 + inner, y))
        d.rectangle([x0 + inner - 1, y - 1, x0 + inner + band.width, y + band.height], outline=LINE)
        y += band.height + 12
        canvas.paste(zoom, (x0 + inner, y))
        d.rectangle([x0 + inner - 1, y - 1, x0 + inner + zoom.width, y + zoom.height], outline=LINE)
        y += zoom.height + 12
        for line in cap_lines:
            d.text((x0 + inner, y), line, font=font(13), fill=MUT); y += 21
        y += 44 + 14
    # draw footer after computing final y; H may be slightly larger
    footer_lines = wrap_px(foot, font(12), W - 2 * pad)
    # trim to actual used height plus footer (recompute canvas height correctly)
    final_h = y + len(footer_lines) * 18 + 24
    if final_h < H:
        canvas = canvas.crop((0, 0, W, final_h)); d = ImageDraw.Draw(canvas)
    for line in footer_lines:
        d.text((pad, y + 2), line, font=font(12), fill=DIM); y += 18
    out = os.path.join(OUT, "chips.png" if zh else "chips-en.png")
    canvas.save(out, optimize=True)
    print(out, canvas.size, os.path.getsize(out))

build("zh")
build("en")