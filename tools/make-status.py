# -*- coding: utf-8 -*-
from PIL import Image, ImageDraw, ImageFont
ROOT = r"E:\项目\Void Of Voltage（VOV）"
BG = (10, 10, 12); INK = (245, 245, 247); MUT = (150, 150, 158)
zh = lambda s: ImageFont.truetype("C:/Windows/Fonts/msyh.ttc", s)
en = lambda s, b=False: ImageFont.truetype("C:/Windows/Fonts/seguisb.ttf" if b else "C:/Windows/Fonts/segoeui.ttf", s)
states = [
    ("正常", "NORMAL", (55, 214, 122), "最近一次应答可信，读数正常。"),
    ("电量偏低", "LOW", (255, 90, 110), "低于阈值（默认 20%）。"),
    ("充电中", "CHARGING", (127, 216, 255), "充电位或电量上升；闪电是唯一标记。"),
    ("满电", "FULL", (155, 227, 139), "100%；浮充按「已通电·满电」说明。"),
    ("已休眠", "ASLEEP", (138, 138, 147), "连续无应答；保留上次读数并变暗。"),
    ("正在连接", "CONNECTING", (168, 192, 208), "刚唤醒或链路重建，短暂显示三个点。"),
    ("读不到", "UNKNOWN", (110, 110, 118), "没有可信读数，显示 —，永远不会是 0%。"),
    ("未连接", "DISCONNECTED", (92, 92, 99), "设备不在；行保留，可恢复显示。"),
]
W, H = 1600, 600
im = Image.new("RGB", (W, H), BG); d = ImageDraw.Draw(im)
d.text((48, 28), "STATE VOCABULARY — WHAT THE NUMBER DOES NOT SAY", font=en(24, True), fill=INK)
d.text((48, 66), "the percentage is a reading, not a claim; an absent reading is never 0%", font=en(13), fill=MUT)
cell_w, cell_h = 368, 200
for i, (label, key, color, desc) in enumerate(states):
    col, row = i % 4, i // 4
    x, y = 48 + col * cell_w, 118 + row * cell_h
    d.ellipse([x, y + 2, x + 22, y + 24], outline=color, width=2)
    d.ellipse([x + 7, y + 9, x + 15, y + 17], fill=color)
    d.text((x + 36, y - 4), label, font=zh(19), fill=INK)
    d.text((x + 36, y + 24), key, font=en(10, True), fill=color)
    line = ""
    yy = y + 58
    for ch in desc:
        if len(line) >= 14:
            d.text((x, yy), line, font=zh(13), fill=MUT); yy += 22; line = ""
        line += ch
    if line: d.text((x, yy), line, font=zh(13), fill=MUT)
# power labels strip
d.line([(48, 500), (1552, 500)], fill=(40, 40, 46))
d.text((48, 516), "POWER LABELS, WHEN THE HARDWARE TELLS US", font=en(11, True), fill=MUT)
chips = [("已通电 · 正在充电", (127, 216, 255)), ("已通电 · 满电（可能浮充）", (155, 227, 139)), ("未连接", (120, 120, 128))]
x = 48
for text, color in chips:
    tw = d.textlength(text, font=zh(13))
    d.rounded_rectangle([x, 542, x + tw + 24, 574], radius=16, outline=color, width=1)
    d.text((x + 12, 548), text, font=zh(13), fill=color)
    x += tw + 40
im.save(ROOT + r"\assets\readme\status.png")
print("status.png", im.size)
