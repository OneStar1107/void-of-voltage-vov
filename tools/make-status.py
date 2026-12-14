# -*- coding: utf-8 -*-
"""Build status.png / status-en.png — the 0.9.6 state vocabulary and power labels."""
from PIL import Image, ImageDraw, ImageFont
import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "assets", "readme")
BG = (10, 10, 12); INK = (245, 245, 247); MUT = (150, 150, 158); LINE = (40, 40, 46)
GREEN = (55, 214, 122); RED = (255, 90, 110); CYAN = (127, 216, 255); LIME = (155, 227, 139)
GREY = (138, 138, 147); CONNECT = (168, 192, 208); UNKNOWN = (110, 110, 118); UNLINKED = (92, 92, 99)

def zh(s): return ImageFont.truetype("C:/Windows/Fonts/msyh.ttc", s)
def en(s, b=False): return ImageFont.truetype("C:/Windows/Fonts/seguisb.ttf" if b else "C:/Windows/Fonts/segoeui.ttf", s)

def wrap_px(d, text, f, maxw):
    lines, line = [], ""
    # CJK: break anywhere; Latin: break on spaces.
    if any("\u4e00" <= ch <= "\u9fff" for ch in text):
        units = list(text)
    else:
        units = text.split(" ")
        sep = " "
    for unit in units:
        if any("\u4e00" <= ch <= "\u9fff" for ch in text):
            trial = line + unit
        else:
            trial = (line + " " + unit).strip()
        if f.getlength(trial) <= maxw or not line:
            line = trial
        else:
            lines.append(line); line = unit
    if line: lines.append(line)
    return lines

ZH = [
    ("正常", "OK", GREEN, "最近一次应答可信，电量高于提醒阈值（默认 20%）。"),
    ("电量偏低", "LOW", RED, "电量低于阈值（15 / 20 / 30，默认 20%）。"),
    ("充电中", "CHARGING", CYAN, "设备自报充电位为真，或由可信的上升证据推得；投影值带 ≈。"),
    ("满电", "FULL", LIME, "电量 100%；已通电时同时显示「已通电 · 满电（可能浮充）」。"),
    ("已休眠", "ASLEEP", GREY, "设备不应答但保留最后实测电量；修饰降到 38%，左上角亮空心环。"),
    ("正在连接", "CONNECTING", CONNECT, "唤醒、输入活动或重连时的过渡态，只由新的真实读数结束；数字不再高亮。"),
    ("读不到", "UNAVAILABLE", UNKNOWN, "没有可信电量时显示 —，永远不会写成 0%。"),
    ("未连接", "NOT CONNECTED", UNLINKED, "通道不可达，或超过 30 分钟没有新读数；任务栏用中性暗色与问号。"),
]
EN = [
    ("Normal", "OK", GREEN, "The latest reply is trusted and the level is above the low threshold (20% by default)."),
    ("Low battery", "LOW", RED, "Below the threshold (15 / 20 / 30, default 20%)."),
    ("Charging", "CHARGING", CYAN, "The device reports a charge bit, or trusted rising evidence infers it; projections carry ≈."),
    ("Full", "FULL", LIME, "100%. On power it also reads On power · full (may be float-charging)."),
    ("Asleep", "ASLEEP", GREY, "No reply, but the last measured level stays. Trim drops to 38% with a hollow ring at top-left."),
    ("Connecting", "CONNECTING", CONNECT, "A transition on wake, input activity or reconnect. Only a fresh real reading ends it; the number is not highlighted."),
    ("Unavailable", "UNAVAILABLE", UNKNOWN, "No trusted level shows an em dash — never 0%."),
    ("Not connected", "NOT CONNECTED", UNLINKED, "Channel unreachable, or no fresh reading for 30 min. The band uses neutral ink and a question mark."),
]
ZH_POWER = ["已通电 · 正在充电", "已通电 · 满电（可能浮充）", "已通电 · 未在充电", "已取下 · 未在充电", "已离线，无法判断", "无法判断"]
EN_POWER = ["On power · charging", "On power · full (may be float-charging)", "On power · not charging", "Off power · not charging", "Offline, can't tell", "Can't tell"]

def build(lang):
    zh_mode = lang == "zh"
    states = ZH if zh_mode else EN
    power = ZH_POWER if zh_mode else EN_POWER
    title = "状态词汇：电量是读数，状态是读数的上下文" if zh_mode else "STATE VOCABULARY — THE NUMBER IS A READING, NOT THE WHOLE STORY"
    sub = ("设备主状态 7 个（含正在连接）＋「未连接」展示覆盖；供电状态另为 6 值，两条轴不混用。" if zh_mode else
           "Seven device states (including Connecting) plus the Not-connected display overlay; PowerState is a separate six-value axis.")
    W, H = 1600, 760
    im = Image.new("RGB", (W, H), BG); d = ImageDraw.Draw(im)
    f_title = zh(26) if zh_mode else en(23, True)
    d.text((48, 28), title, font=f_title, fill=INK)
    d.text((48, 68), sub, font=zh(14) if zh_mode else en(13), fill=MUT)
    cell_w, cell_h = 372, 194
    for i, (label, key, color, desc) in enumerate(states):
        col, row = i % 4, i // 4
        x, y = 48 + col * cell_w, 112 + row * cell_h
        d.ellipse([x, y + 2, x + 22, y + 24], outline=color, width=2)
        d.ellipse([x + 7, y + 9, x + 15, y + 17], fill=color)
        d.text((x + 34, y - 4), label, font=zh(19) if zh_mode else en(17, True), fill=INK)
        d.text((x + 34, y + 26), key, font=en(10, True), fill=color)
        fdesc = zh(13) if zh_mode else en(12)
        yy = y + 58
        for line in wrap_px(d, desc, fdesc, cell_w - 32):
            d.text((x, yy), line, font=fdesc, fill=MUT); yy += 21
    d.line([(48, 508), (1552, 508)], fill=LINE)
    d.text((48, 524), "供电状态 · POWER STATE（与设备主状态分开）" if zh_mode else "POWER STATE · A SEPARATE AXIS FROM DEVICE STATE", font=zh(12) if zh_mode else en(11, True), fill=MUT)
    fchip = zh(13) if zh_mode else en(12)
    for i, label in enumerate(power):
        row, col = i // 3, i % 3
        x = 48 + col * 505; y = 556 + row * 42
        tw = d.textlength(label, font=fchip)
        d.rounded_rectangle([x, y, x + tw + 24, y + 30], radius=15, outline=(110, 120, 130), width=1)
        d.text((x + 12, y + 5), label, font=fchip, fill=(205, 215, 225))
    foot = ("任务栏带把未连接归入中性暗色；正在连接显示三点且不高亮数字；读不到电量显示 —。正在连接、未连接与已休眠可以保留最后一次真实电量。" if zh_mode else
            "In the band, Not connected maps to the neutral Unknown ink; Connecting shows three dots without a highlighted figure; an unavailable reading shows —. Connecting, Not connected and Asleep may preserve the last real level.")
    ffoot = zh(12) if zh_mode else en(11)
    fy = 660
    for line in wrap_px(d, foot, ffoot, W - 96):
        d.text((48, fy), line, font=ffoot, fill=MUT); fy += 19
    out = os.path.join(OUT, "status.png" if zh_mode else "status-en.png")
    im.save(out, optimize=True)
    print(out, im.size, os.path.getsize(out))

build("zh")
build("en")