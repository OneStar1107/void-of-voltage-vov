# -*- coding: utf-8 -*-
from PIL import Image, ImageDraw, ImageFont
ROOT = r"E:\项目\Void Of Voltage（VOV）"
BG = (10, 10, 12); INK = (245, 245, 247); MUT = (150, 150, 158); LINE = (54, 54, 60)
en = lambda s, b=False: ImageFont.truetype("C:/Windows/Fonts/seguisb.ttf" if b else "C:/Windows/Fonts/segoeui.ttf", s)
mono = lambda s: ImageFont.truetype("C:/Windows/Fonts/consola.ttf", s)
RED = (255, 0, 44); BLUE = (110, 160, 255)
W, H = 1600, 520
im = Image.new("RGB", (W, H), BG); d = ImageDraw.Draw(im)
d.text((48, 28), "COLD START, MEASURED — RELEASE · 150% · 5 DEVICES", font=en(24, True), fill=INK)
d.text((48, 66), "one run, boot.log marks; the band's first frame uses the last known reading", font=mono(13), fill=MUT)
left, right, axis_y = 340, 1520, 340
max_ms = 900
X = lambda ms: left + (right - left) * ms / max_ms
d.text((X(36) + 8, 96), "first WebView2 window", font=mono(11), fill=(120, 140, 175))
d.rectangle([X(36), 118, X(389), axis_y - 10], fill=(22, 26, 36))
d.line([(left, axis_y), (right, axis_y)], fill=LINE, width=1)
for tick in range(0, 1000, 100):
    x = X(tick)
    d.line([(x, axis_y - 5), (x, axis_y + 5)], fill=LINE, width=1)
    d.text((x - 14, axis_y + 14), str(tick), font=mono(11), fill=MUT)
marks = [
    (0, "process created", 0, MUT),
    (18, "loader + runtime", 1, MUT),
    (36, "tray icon", 2, (110, 210, 150)),
    (389, "band window", 3, BLUE),
    (526, "band chips", 4, RED),
    (754, "first new reading", 5, (200, 170, 255)),
]
for ms, label, row, color in marks:
    x = X(ms); y = 132 + row * 34
    d.line([(x, y + 8), (x, axis_y)], fill=(color[0] // 3, color[1] // 3, color[2] // 3), width=1)
    d.ellipse([x - 5, y, x + 5, y + 10], fill=color)
    d.text((left - 10, y - 3), str(ms) + " ms", font=mono(12), fill=color, anchor="ra")
    d.text((x + 14, y - 3), label, font=en(13), fill=INK)
d.text((48, H - 40), "The tray is already in the millisecond range. The band is bounded by the first WebView2 window, not by VOV's own setup (30 ms).", font=en(12), fill=MUT)
im.save(ROOT + r"\assets\readme\startup.png")
print("startup.png", im.size)
