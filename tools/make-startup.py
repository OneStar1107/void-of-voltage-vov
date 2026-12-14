# -*- coding: utf-8 -*-
"""Build assets/readme/startup.png from docs/media/raw096/boot-clean.log (one 0.9.6 launch)."""
from PIL import Image, ImageDraw, ImageFont
import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RAW = os.path.join(ROOT, "docs", "media", "raw096", "boot-clean.log")
OUT = os.path.join(ROOT, "assets", "readme", "startup.png")
BG = (10, 10, 12); INK = (245, 245, 247); MUT = (150, 150, 158); LINE = (54, 54, 60)
en = lambda s, b=False: ImageFont.truetype("C:/Windows/Fonts/seguisb.ttf" if b else "C:/Windows/Fonts/segoeui.ttf", s)
mono = lambda s: ImageFont.truetype("C:/Windows/Fonts/consola.ttf", s)
RED = (255, 0, 44); BLUE = (122, 167, 255); GREEN = (110, 210, 150); PURPLE = (200, 170, 255); YELLOW = (255, 200, 110)

def load_marks():
    marks = {}
    with open(RAW, encoding="utf-8-sig") as fh:
        for line in fh:
            line = line.rstrip("\r\n")
            if "\t" not in line: continue
            ms, name = line.split("\t", 1)
            try: ms = int(ms)
            except ValueError: continue
            key = name.split(":")[0].split(" ")[0]
            if name.startswith("settings-ready:panel"): key = "settings-ready:panel"
            if key not in marks:
                marks[key] = (ms, name)
    return marks

marks = load_marks()
def ms(key): return marks[key][0]

W, H = 1600, 640
im = Image.new("RGB", (W, H), BG); d = ImageDraw.Draw(im)
d.text((48, 26), "STARTUP, MEASURED — RELEASE 0.9.6 · 150% · ONE LAUNCH", font=en(24, True), fill=INK)
d.text((48, 64), "boot.log marks, 6 devices in the table, warm OS cache; the tray and taskbar band are native, only the panel uses WebView2", font=mono(12), fill=MUT)

def chart(title, keys, labels, colors, max_ms, ticks, left, right, y0, notes):
    d.text((left, y0 - 44), title, font=en(13, True), fill=MUT)
    axis_y = y0 + len(keys) * 30 + 6
    X = lambda t: left + (right - left) * t / max_ms
    d.line([(left, axis_y), (right, axis_y)], fill=LINE, width=1)
    for t in ticks:
        x = X(t)
        d.line([(x, axis_y - 4), (x, axis_y + 4)], fill=LINE, width=1)
        d.text((x, axis_y + 10), str(t), font=mono(10), fill=MUT, anchor="ma")
    for i, (key, label, color) in enumerate(zip(keys, labels, colors)):
        v = ms(key); x = X(v); y = y0 + i * 30
        d.line([(x, y + 4), (x, axis_y)], fill=(color[0] // 3, color[1] // 3, color[2] // 3), width=1)
        d.ellipse([x - 5, y, x + 5, y + 10], fill=color)
        d.text((left - 12, y - 3), f"{v} ms", font=mono(12), fill=color, anchor="ra")
        d.text((x + 12, y - 3), label, font=en(13), fill=INK)
    return axis_y

y = 140
a1 = chart("NATIVE SURFACES · 0–100 ms",
           ["process-age", "tray-ready", "band-window", "band-first-frame", "band-attached"],
           ["process-age marker", "tray icon ready", "VovBandHost window created", "band first frame on screen", "band attached to taskbar layout"],
           [MUT, GREEN, BLUE, RED, PURPLE], 100, range(0, 101, 10), 166, 1520, y, "")
y = a1 + 70
a2 = chart("WEBVIEW2 PANEL & FIRST FULL SCAN · 0–7500 ms",
           ["panel-prebuild-begin", "settings-ready:panel", "discover-scan-done", "working-set-trimmed"],
           ["panel window prebuilt", "panel page ready (settings 01)", "first full scan finished", "working-set trim"],
           [MUT, BLUE, YELLOW, GREEN], 7500, range(0, 7501, 500), 166, 1520, y, "")
d.text((48, H - 46), "The native tray appears at 30 ms and the band draws its first frame at 74 ms; the WebView2 panel is created later, off the startup path.", font=en(12), fill=MUT)
im.save(OUT, optimize=True)
print(OUT, im.size, os.path.getsize(OUT))