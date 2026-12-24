#!/usr/bin/env python3
# CHRISTMAS の屋台の売り場、電車の前、扉の絵。リポジトリ直下で実行する
#   python3 crates/tools/textures/markt.py [名前…]
#   xm_stall_0〜5.png   屋台の売り場（3.0×1.25 m。カウンターの上から軒まで）。.glow.png は、中の灯りで明るい所
#                       0 ガラス玉、1 ハートの焼き菓子、2 星とろうそく、3 木のおもちゃ、4 毛糸の小物、5 マグと炒ったアーモンド
#   xm_tram_front.png   路面電車の前（2.4×3.6 m）
#   xm_door_0〜2.png    建物の扉（1.5×2.7 m）
import math
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from brush import Sheet, candle_arch, mix, noise, paper_star, step


# ---- 屋台の中 ----
W, H = 3.0, 1.25
WOOD = np.array((122, 78, 46), float)


# 板の壁と、上からの灯り。shelves は棚の高さ
def booth(seed, shelves, wall=WOOD, lamps=(0.75, 2.25)):
    s = Sheet(W, H, (1024, 512), seed=seed)
    at, x, y = s.view(0, 0, W, H)
    shape = x.shape
    board = np.floor(x / 0.125).astype(int)
    part = (x / 0.125) % 1
    tone = np.random.default_rng(seed).normal(0, 1, 64)[board % 64]
    grain = noise(shape, (3, 260), seed + 1) * 0.5 + noise(shape, (12, 400), seed + 2) * 0.5
    s.picture = wall * (1 + 0.09 * tone + 0.10 * grain)[..., None] * (0.35 + 0.65 * step(0.0, 0.05, np.minimum(part, 1 - part)))[..., None]
    # 灯りは、上の両わきのランプから落ちる
    s.lamps = lamps
    light = sum(np.exp(-(((x - at_) / 0.75) ** 2 + ((y - 0.25) / 0.85) ** 2)) for at_ in lamps)
    s.light = np.clip(0.34 + 0.85 * light, 0, 1.25)
    for level in shelves:
        shelf(s, level)
    return s


def shelf(s, y):
    s.rect(0.06, y, W - 0.06, y + 0.026, lambda px, py: WOOD * 1.25 * (1 + 0.12 * np.sin(px * 70 + np.sin(px * 13) * 3) * 0.4)[..., None], drop=0.05, shadow=0.7)


# 売り場のふち。柱、上の飾り布、もみの飾り、ランプ
def front(s, cloth, name, glow=0.62):
    # 中の灯りを掛ける
    light = np.clip(s.light, 0, 1.3)[..., None] * (np.array((255, 214, 148), float) / 255) ** 0.35
    s.picture *= light + (1.05 - light) * np.clip(s.glow, 0, 1)[..., None] ** 1.5
    s.glow = np.maximum(s.glow, glow * np.clip(s.light, 0, 1.2) ** 1.3)
    for at_ in s.lamps:                                                   # 吊りランプ
        s.line([(at_, 0.0), (at_, 0.17)], 0.008, (30, 26, 24), shadow=0, glow=0.1)
        s.shape([(at_ - 0.035, 0.16), (at_ + 0.035, 0.16), (at_ + 0.095, 0.225), (at_ - 0.095, 0.225)], (44, 74, 62), shadow=0, glow=0.25)
        s.disc(at_, 0.232, 0.032, (255, 246, 220), shadow=0, glow=1.0)
    for x0, x1 in ((0.0, 0.075), (W - 0.075, W)):                         # 柱
        s.rect(x0, 0, x1, H, lambda px, py: WOOD * 0.82 * (1 + 0.1 * np.sin(px * 260 + np.sin(py * 9)))[..., None], shadow=0.6, drop=0.03, glow=0.10)
    # 飾り布。下の端は波の形
    a, b = (np.asarray(c, float) for c in cloth)
    at, x, y = s.view(0, 0, W, 0.2)
    wave = 0.095 + 0.030 * np.abs(np.sin(x / 0.15 * math.pi)) ** 0.7
    stripe = (np.floor(x / 0.075).astype(int) % 2)[..., None]
    fold = (0.72 + 0.28 * np.sin(x / 0.075 * math.pi) ** 2)[..., None] * (0.62 + 0.38 * y / 0.12)[..., None]
    cover = step(0.002, -0.002, y - wave)
    s.picture[at] *= (1 - 0.6 * step(0.05, 0.0, y - wave))[..., None]
    s.picture[at] = mix(s.picture[at], np.where(stripe, a, b) * fold, cover)
    s.glow[at] = s.glow[at] * (1 - cover) + 0.14 * cover
    s.finish(name, (128, 64))


BAUBLES = [(196, 22, 34), (218, 164, 52), (206, 210, 216), (28, 84, 178), (24, 128, 74), (190, 22, 34), (226, 176, 64), (124, 44, 140), (208, 92, 36)]


def glass():
    s = booth(1, (0.60, 0.92))
    rng = s.rng
    # 棚の箱に並ぶ玉
    for level, r, step_ in ((0.60, 0.046, 0.108), (0.92, 0.052, 0.120), (1.25, 0.056, 0.128)):
        x, k = 0.15, rng.randrange(9)
        while x < W - 0.13:
            group = rng.choice((3, 4, 4, 5))
            wide = group * step_
            if x + wide > W - 0.07:
                break
            s.rect(x - 0.008, level - r * 1.0, x + wide + 0.004, level, (150, 112, 74), shadow=0.5)
            color = BAUBLES[k % len(BAUBLES)]
            for row in (1, 0):
                for i in range(group - row):
                    s.ball(x + (i + 0.5 + row * 0.5) * step_, level - r * (1.25 + 1.55 * row), r, np.asarray(color, float) * rng.uniform(0.92, 1.08), cap=row == 1)
            s.rect(x - 0.008, level - r * 0.95, x + wide + 0.004, level + 0.002, lambda px, py: np.array((176, 136, 92), float) * np.ones((*px.shape, 3)), shadow=0.25)
            x += wide + 0.035
            k += 1
    # 上から下がる大きな玉
    for i in range(13):
        x = 0.17 + i * 0.222
        if min(abs(x - lamp) for lamp in s.lamps) < 0.10:
            continue
        r, y = rng.uniform(0.045, 0.07), rng.uniform(0.20, 0.33)
        s.line([(x, 0.1), (x, y - r)], 0.003, (220, 200, 160), shadow=0)
        s.ball(x, y, r, BAUBLES[(i * 4) % len(BAUBLES)])
    front(s, ((178, 28, 34), (236, 226, 204)), "xm_stall_0")


def heart(s, cx, cy, size, ice, text):
    def inside(x, y):
        u, v = np.abs(x - cx) / size, (cy - y) / size + 0.12
        lobe = 0.29 - np.hypot(u - 0.235, v - 0.19)
        # 下のとがり
        point = np.minimum((v + 0.56) * 0.60 - u * 0.62 + 0.0, 0.26 - v)
        return np.maximum(lobe, np.minimum(point, 0.52 - u)) * size
    dough = lambda x, y: np.array((124, 66, 32), float) * (0.86 + 0.3 * np.clip(inside(x, y) / (size * 0.12), 0, 1) - 0.25 * (y - cy) / size)[..., None]
    box = (cx - size * 0.6, cy - size * 0.65, cx + size * 0.6, cy + size * 0.65)
    s.dab(box, inside, dough, drop=0.022)
    # 砂糖のふち。絞り出した粒
    border = lambda x, y: size * 0.030 * (1 + 0.45 * np.cos(np.arctan2(y - cy, x - cx) * 44)) - np.abs(inside(x, y) - size * 0.055)
    s.dab(box, border, lambda x, y: np.asarray(ice, float) * (1.0 - 0.18 * (np.abs(inside(x, y) - size * 0.055) / (size * 0.04)))[..., None], shadow=0.35, drop=0.004)
    if text:
        for i, word in enumerate(text):
            s.text(cx, cy - size * 0.06 + (i - (len(text) - 1) / 2) * size * 0.18, word, size * (0.15 if len(word) < 8 else 0.125), (250, 244, 232))
    for sx in (-1, 1):                                                    # 小さな花
        s.disc(cx + sx * size * 0.20, cy - size * 0.30, size * 0.035, (232, 86, 110), shadow=0)
    s.disc(cx, cy + size * 0.27, size * 0.04, (240, 200, 70), shadow=0)


def hearts():
    s = booth(2, (0.90,), wall=np.array((112, 66, 42), float))
    rng = s.rng
    words = [("Frohe", "Weihnacht"), ("Ich liebe", "Dich"), ("Für", "Mama"), ("Schatz",), ("Bester", "Papa"), ("Grüße", "vom Markt"), ("Engel",), ("Glück",)]
    ices = [(250, 244, 236), (244, 150, 176), (250, 244, 236), (146, 194, 236), (250, 214, 110), (250, 244, 236)]
    for row, (y, size, gap, start) in ((1, (0.67, 0.24, 0.232, 0.17)), (0, (0.37, 0.27, 0.262, 0.20))):
        count = int((W - 2 * start) / gap) + 1
        for i in range(count):
            cx = start + i * (W - 2 * start) / (count - 1)
            wobble = rng.uniform(-0.012, 0.012)
            ribbon = [(196, 30, 40), (30, 110, 64), (220, 180, 70)][(i + row) % 3]
            s.line([(cx, y - 0.40 if row else 0.0), (cx - size * 0.16, y - size * 0.36 + wobble)], 0.010, ribbon, shadow=0.2)
            s.line([(cx, y - 0.40 if row else 0.0), (cx + size * 0.16, y - size * 0.36 + wobble)], 0.010, ribbon, shadow=0.2)
            heart(s, cx, y + wobble, size, ices[(i * 2 + row) % len(ices)], words[(i * 3 + row) % len(words)])
    # カウンターに並ぶ、丸い焼き菓子の山と、袋
    x = 0.14
    while x < W - 0.2:
        kind = rng.randrange(3)
        if kind == 0:
            for k in range(4):
                s.rect(x, 1.215 - k * 0.042, x + 0.19, 1.25 - k * 0.042, [(112, 62, 34), (236, 226, 208), (84, 46, 28), (132, 78, 42)][(k + int(x * 10)) % 4], round_=0.016, shadow=0.4, drop=0.008)
            x += 0.225
        elif kind == 1:
            s.rect(x, 1.02, x + 0.13, 1.25, lambda px, py: np.array((196, 156, 108), float) * (0.9 + 0.1 * np.sin(py * 90))[..., None], round_=0.012, bulge=0.4)
            s.shape([(x + 0.025, 1.02), (x + 0.105, 1.02), (x + 0.125, 0.955), (x + 0.005, 0.955)], (214, 178, 132))
            s.line([(x + 0.01, 1.022), (x + 0.12, 1.022)], 0.016, (190, 28, 36))
            x += 0.165
        else:
            s.rect(x, 1.05, x + 0.155, 1.25, lambda px, py: np.array((188, 206, 206), float) * np.ones((*px.shape, 3)), round_=0.02, bulge=0.5)
            for _ in range(26):
                s.disc(x + rng.uniform(0.02, 0.135), rng.uniform(1.11, 1.235), 0.013, rng.choice([(214, 40, 48), (240, 200, 70), (46, 140, 80), (246, 240, 230)]), shadow=0.3, drop=0.004)
            s.rect(x + 0.01, 1.03, x + 0.145, 1.058, (150, 110, 60), shadow=0)
            x += 0.19
    front(s, ((236, 226, 204), (178, 28, 34)), "xm_stall_1")


def candles():
    s = booth(3, (0.72,), wall=np.array((92, 58, 44), float), lamps=(1.5,))
    rng = s.rng
    colors = [(255, 206, 110), (236, 60, 54), (255, 236, 200), (255, 170, 80), (240, 80, 90), (255, 224, 150)]
    spots = [(0.34, 0.36, 0.17), (0.80, 0.30, 0.13), (1.16, 0.42, 0.11), (1.86, 0.42, 0.11), (2.22, 0.30, 0.13), (2.67, 0.36, 0.17), (0.57, 0.55, 0.085), (0.98, 0.57, 0.075), (2.02, 0.57, 0.075), (2.45, 0.55, 0.085), (1.33, 0.585, 0.065), (1.69, 0.585, 0.065)]
    for i, (x, y, r) in enumerate(spots):
        s.line([(x, 0.0), (x, y - r)], 0.004, (40, 34, 30), shadow=0)
        paper_star(s, x, y, r, colors[(i * 5) % len(colors)], 8 if i % 3 else 10)
    # 棚とカウンターのろうそく
    wax = [(232, 222, 200), (186, 30, 38), (224, 184, 96), (44, 96, 66), (236, 228, 212), (206, 108, 54), (150, 34, 60)]
    for base, low, high in ((0.72, 0.0, 0.0), (1.25, 0.12, 0.36)):
        x = 0.13
        while base > 1 and x < W - 0.12:
            wide, tall = rng.uniform(0.045, 0.085), rng.uniform(low, high)
            color = rng.choice(wax)
            top = base - tall
            s.rect(x, top, x + wide, base, lambda px, py, c=color, t=top: np.asarray(c, float) * (1.15 - 0.5 * np.clip((py - t) / 0.25, 0, 1))[..., None], round_=0.006, bulge=0.45, glow=lambda px, py, t=top: 0.35 + 0.45 * np.exp(-(py - t) / 0.05))
            cx = x + wide / 2
            if rng.random() < 0.72:
                s.line([(cx, top), (cx, top - 0.014)], 0.004, (30, 20, 16), shadow=0)
                flame = lambda px, py, cx=cx, t=top: 0.011 - np.hypot((px - cx) * 1.0, (py - t + 0.032) * np.where(py < t - 0.032, 0.42, 0.85))
                s.dab((cx - 0.02, top - 0.07, cx + 0.02, top), flame, lambda px, py: np.array((255, 214, 120), float) * np.ones((*px.shape, 3)), glow=1.0, shadow=0, edge=0.004)
            x += wide + rng.uniform(0.012, 0.03)
    # 棚の下の列は、色つきのガラスの灯り
    x = 0.16
    while x < W - 0.14:
        color = np.asarray(rng.choice([(214, 40, 40), (232, 150, 40), (60, 130, 190), (70, 150, 84), (190, 60, 130)]), float)
        s.rect(x, 0.626, x + 0.075, 0.72, lambda px, py, c=color, cx=x + 0.0375: np.clip(mix(c, (255, 232, 170), np.exp(-(((px - cx) / 0.022) ** 2 + ((py - 0.685) / 0.03) ** 2))), 0, 255), round_=0.012, glow=lambda px, py, cx=x + 0.0375: 0.45 + 0.55 * np.exp(-(((px - cx) / 0.03) ** 2 + ((py - 0.685) / 0.04) ** 2)))
        x += 0.108
    front(s, ((30, 72, 58), (226, 190, 110)), "xm_stall_2", glow=0.42)


# くるみ割り人形
def nutcracker(s, cx, base, tall, coat, hat):
    k = tall
    s.rect(cx - 0.17 * k, base - 0.07 * k, cx + 0.17 * k, base, (70, 44, 30), round_=0.01 * k)
    for sx in (-1, 1):
        s.rect(cx + sx * 0.075 * k - 0.05 * k, base - 0.40 * k, cx + sx * 0.075 * k + 0.05 * k, base - 0.07 * k, (238, 230, 214), bulge=0.45)
        s.rect(cx + sx * 0.075 * k - 0.055 * k, base - 0.20 * k, cx + sx * 0.075 * k + 0.055 * k, base - 0.07 * k, (28, 24, 26), bulge=0.5)
        s.rect(cx + sx * 0.185 * k - 0.040 * k, base - 0.68 * k, cx + sx * 0.185 * k + 0.040 * k, base - 0.38 * k, coat, round_=0.02 * k, bulge=0.45)
        s.disc(cx + sx * 0.185 * k, base - 0.36 * k, 0.034 * k, (232, 186, 150), shadow=0)
    s.rect(cx - 0.145 * k, base - 0.70 * k, cx + 0.145 * k, base - 0.36 * k, coat, round_=0.02 * k, bulge=0.4)
    s.rect(cx - 0.145 * k, base - 0.45 * k, cx + 0.145 * k, base - 0.415 * k, (226, 180, 70), shadow=0)
    for i in range(3):
        s.disc(cx, base - (0.50 + i * 0.065) * k, 0.012 * k, (240, 200, 90), shadow=0)
    s.rect(cx - 0.105 * k, base - 0.86 * k, cx + 0.105 * k, base - 0.68 * k, (236, 192, 158), round_=0.03 * k, bulge=0.3)
    s.rect(cx - 0.085 * k, base - 0.735 * k, cx + 0.085 * k, base - 0.665 * k, (246, 242, 234), round_=0.03 * k, shadow=0)   # ひげ
    s.rect(cx - 0.05 * k, base - 0.765 * k, cx + 0.05 * k, base - 0.745 * k, (40, 26, 22), shadow=0)
    for sx in (-1, 1):
        s.disc(cx + sx * 0.042 * k, base - 0.805 * k, 0.013 * k, (30, 30, 40), shadow=0)
    s.rect(cx - 0.115 * k, base - 1.0 * k, cx + 0.115 * k, base - 0.85 * k, hat, round_=0.02 * k, bulge=0.4)
    s.rect(cx - 0.125 * k, base - 0.875 * k, cx + 0.125 * k, base - 0.845 * k, (226, 180, 70), shadow=0)


# 灯りのともる、陶器の小さな家
def small_house(s, x0, base, wide, tall, color, roof):
    s.rect(x0, base - tall, x0 + wide, base, color, glow=0.25)
    s.shape([(x0 - wide * 0.08, base - tall), (x0 + wide / 2, base - tall - wide * 0.55), (x0 + wide * 1.08, base - tall)], roof, glow=0.15)
    s.line([(x0 - wide * 0.08, base - tall), (x0 + wide / 2, base - tall - wide * 0.55), (x0 + wide * 1.08, base - tall)], 0.012, (240, 244, 250), shadow=0, glow=0.25)
    rows = max(1, int(tall / 0.055))
    for r in range(rows):
        for c in range(2):
            wx, wy = x0 + wide * (0.18 + 0.40 * c), base - tall + 0.012 + r * tall / rows
            s.rect(wx, wy, wx + wide * 0.24, wy + tall / rows * 0.58, (255, 216, 128), shadow=0, glow=1.0)


def wooden():
    s = booth(4, (0.56, 0.90))
    rng = s.rng
    coats = [((178, 26, 34), (28, 28, 36)), ((28, 74, 146), (178, 26, 34)), ((30, 110, 62), (178, 26, 34)), ((198, 146, 44), (92, 26, 60)), ((120, 34, 92), (28, 28, 36))]
    for i in range(7):                                                    # カウンターの人形
        coat, hat = coats[i % len(coats)]
        nutcracker(s, 0.20 + i * 0.172 + (1.42 if i > 3 else 0), 1.25, 0.31 + 0.02 * (i % 3), coat, hat)
    candle_arch(s, 1.38, 1.25, 0.86)
    x = 0.14                                                              # 真ん中の棚の家
    paints = [(222, 206, 172), (196, 104, 76), (176, 190, 170), (214, 170, 96), (164, 96, 90), (206, 214, 220)]
    roofs = [(142, 58, 44), (92, 62, 54), (120, 50, 44), (74, 84, 92)]
    while x < W - 0.24:
        wide, tall = rng.uniform(0.10, 0.15), rng.uniform(0.10, 0.17)
        small_house(s, x, 0.90, wide, tall, rng.choice(paints), rng.choice(roofs))
        x += wide + 0.035
    x = 0.13                                                              # 上の棚の、木の木と小さな人形
    while x < W - 0.14:
        if rng.random() < 0.5:
            tall = rng.uniform(0.15, 0.24)
            green = np.array(rng.choice([(46, 104, 62), (190, 146, 90), (232, 226, 210), (60, 120, 80)]), float)
            for t in range(4):
                w = 0.05 * (1 - t * 0.21)
                top = 0.56 - tall * (0.22 + 0.24 * t)
                s.shape([(x + 0.05 - w, top + tall * 0.12), (x + 0.05, top - tall * 0.16), (x + 0.05 + w, top + tall * 0.12)], green * (0.9 + 0.08 * t), drop=0.006)
            s.disc(x + 0.05, 0.56 - tall * 1.08, 0.011, (246, 206, 90), shadow=0, glow=0.8)
            x += 0.115
        else:
            coat, hat = rng.choice(coats)
            nutcracker(s, x + 0.05, 0.56, rng.uniform(0.19, 0.25), coat, hat)
            x += 0.12
    front(s, ((178, 28, 34), (36, 82, 58)), "xm_stall_3", glow=0.55)


# 編み目の模様。pattern は段ごとの柄
def knit(base, second, accent, scale=0.0125):
    base, second, accent = (np.asarray(c, float) for c in (base, second, accent))
    rows = ["0000000000000000", "1010101010101010", "0000000000000000", "0001000000010000", "0011100000111000", "0111110001111100", "0011100200111002", "0001000000010000", "0000000000000000", "1100110011001100", "0011001100110011", "0000000000000000", "2000200020002000", "0202020202020202", "0020002000200020", "0000000000000000"]
    table = np.array([[int(c) for c in row] for row in rows])

    def tone(x, y):
        u, v = x / scale, y / scale
        pick = table[np.floor(v).astype(int) % 16, np.floor(u).astype(int) % 16]
        color = np.where(pick[..., None] == 1, second, np.where(pick[..., None] == 2, accent, base))
        stitch = 0.78 + 0.22 * np.abs(np.sin(u * math.pi)) ** 0.6 * (0.7 + 0.3 * np.abs(np.sin((v + np.abs((u % 1) - 0.5) * 0.9) * math.pi)))
        return color * stitch[..., None]
    return tone


def wool():
    s = booth(5, (0.97,), wall=np.array((128, 92, 62), float))
    rng = s.rng
    sets = [((176, 30, 40), (240, 232, 218), (240, 232, 218)), ((34, 58, 104), (236, 232, 222), (196, 40, 48)), ((224, 214, 194), (150, 34, 44), (40, 90, 70)), ((40, 94, 70), (238, 230, 212), (222, 176, 80)), ((110, 112, 122), (236, 236, 238), (60, 66, 80)), ((150, 74, 104), (244, 230, 226), (240, 200, 120)), ((206, 150, 66), (250, 240, 218), (140, 50, 40))]
    # 横木に掛けたマフラー
    s.line([(0.08, 0.17), (W - 0.08, 0.17)], 0.026, (92, 62, 40))
    x, k = 0.13, 0
    while x < W - 0.22:
        wide, low = rng.uniform(0.13, 0.17), rng.uniform(0.62, 0.86)
        tone = knit(*sets[k % len(sets)])
        s.rect(x, 0.15, x + wide, low, tone, round_=0.012, bulge=0.28, drop=0.03)
        n = int(wide / 0.013)
        for i in range(n):                                                # 房
            fx = x + (i + 0.5) * wide / n
            s.line([(fx, low), (fx + rng.uniform(-0.003, 0.003), low + 0.045)], 0.006, np.asarray(sets[k % len(sets)][0], float) * 0.9, shadow=0.2, drop=0.006)
        x += wide + 0.035
        k += 1
    # 棚とカウンターの帽子、手袋、靴下
    for base, size in ((0.97, 0.0), (1.25, 0.24)):
        x = 0.12
        while size and x < W - 0.28:
            tone = knit(*sets[rng.randrange(len(sets))], scale=0.0105)
            color = sets[rng.randrange(len(sets))]
            if rng.random() < 0.65:                                       # 毛糸の帽子
                cx, w = x + 0.125, 0.115
                s.dab((cx - w, base - 0.2, cx + w, base), lambda px, py, cx=cx, w=w, b=base: np.minimum(w * 1.0 - np.hypot(px - cx, np.minimum(py - b + 0.055, 0) * 0.86), b - py), lambda px, py, t=tone, cx=cx, w=w: t(px, py) * (0.62 + 0.45 * np.sqrt(np.clip(1 - ((px - cx + 0.02) / w) ** 2, 0, 1)))[..., None])
                s.rect(cx - w * 1.03, base - 0.05, cx + w * 1.03, base, lambda px, py, c=color[0]: np.asarray(c, float) * (0.75 + 0.3 * np.abs(np.sin(px * 330)))[..., None], round_=0.015, bulge=0.3, shadow=0.3, drop=0.006)
                pom = np.asarray(color[1], float)
                s.dab((cx - 0.05, base - 0.24, cx + 0.05, base - 0.14), lambda px, py, cx=cx, b=base: 0.036 - np.hypot(px - cx, py - b + 0.185) + 0.004 * np.sin(np.arctan2(py - b + 0.185, px - cx) * 17), lambda px, py, c=pom, cx=cx, b=base: c * (0.95 - 4.5 * (py - b + 0.185) - 2.5 * (px - cx))[..., None])
                x += 0.265
            else:                                                         # たたんだセーター
                for i in range(3):
                    s.rect(x, base - 0.062 * (i + 1), x + 0.25, base - 0.062 * i, knit(*sets[rng.randrange(len(sets))], scale=0.010), round_=0.022, shadow=0.5, drop=0.01)
                x += 0.285
    front(s, ((40, 70, 110), (236, 230, 214)), "xm_stall_4")


# マグ。柄のある筒と取っ手
def mug(s, x, base, wide, tall, color, band):
    color = np.asarray(color, float)
    s.dab((x + wide * 0.9, base - tall, x + wide * 1.5, base), lambda px, py: 0.007 - np.abs(np.hypot((px - x - wide) * 1.0, (py - base + tall * 0.52) * 0.8) - tall * 0.27), color * 0.85)
    s.rect(x, base - tall, x + wide, base, lambda px, py: np.where((np.abs(py - base + tall * 0.5) < tall * 0.22)[..., None], np.asarray(band, float), color), round_=0.008, bulge=0.5)
    s.rect(x + 0.004, base - tall, x + wide - 0.004, base - tall + 0.008, color * 0.45, shadow=0)


def punch():
    s = booth(6, (0.50, 0.78), wall=np.array((104, 66, 42), float))
    rng = s.rng
    colors = [((172, 26, 36), (240, 226, 196)), ((26, 62, 128), (244, 240, 230)), ((34, 104, 66), (240, 206, 110)), ((236, 230, 214), (178, 30, 40))]
    for row, level in enumerate((0.50, 0.78)):
        x = 0.13
        color = colors[row * 2]
        while x < W - 0.17:
            if rng.random() < 0.16:
                color = colors[rng.randrange(4)]
            mug(s, x, level, 0.072, 0.092, *color)
            if row == 0:
                pass
            else:
                mug(s, x + 0.004, level - 0.094, 0.068, 0.085, *color)
            x += 0.118
    # 掛かっているマグ
    for i in range(20):
        x = 0.18 + i * 0.138
        if min(abs(x + 0.03 - lamp) for lamp in s.lamps) > 0.12:
            s.line([(x + 0.035, 0.18), (x + 0.035, 0.235)], 0.004, (40, 34, 30), shadow=0)
            mug(s, x, 0.32, 0.066, 0.085, *colors[(i * 3) % 4])
    # 銅の大鍋が 2 つ。湯気と、赤いワイン
    for cx in (0.62, 1.42):
        copper = lambda px, py, cx=cx: np.array((206, 118, 70), float) * (0.45 + 0.75 * np.sqrt(np.clip(1 - ((px - cx + 0.07) / 0.30) ** 2, 0, 1)) + 0.35 * np.exp(-(((px - cx + 0.12) / 0.035) ** 2)))[..., None]
        s.rect(cx - 0.29, 0.95, cx + 0.29, 1.27, copper, round_=0.05, glow=0.4)
        s.dab((cx - 0.31, 0.90, cx + 0.31, 1.0), lambda px, py, cx=cx: 0.31 - np.hypot(px - cx, (py - 0.955) * 6.5), (224, 146, 92), glow=0.45)
        s.dab((cx - 0.29, 0.90, cx + 0.29, 1.0), lambda px, py, cx=cx: 0.275 - np.hypot(px - cx, (py - 0.957) * 7.6), lambda px, py: np.array((112, 14, 30), float) * (1 + 0.5 * np.exp(-((py - 0.935) / 0.01) ** 2))[..., None], shadow=0, glow=0.35)
        s.line([(cx + 0.08, 0.95), (cx + 0.24, 0.80)], 0.014, (190, 190, 196), glow=0.3)
    # 炒ったアーモンドの紙の筒
    for i in range(9):
        x, base = 1.86 + i * 0.118, 1.25
        paper = lambda px, py, x=x: np.where((np.floor((px * 0.8 + py) / 0.018).astype(int) % 2 == 0)[..., None], np.array((190, 30, 40), float), np.array((244, 236, 220), float)) * (0.72 + 0.35 * np.clip(1 - np.abs(px - x - 0.04) / 0.06, 0, 1))[..., None]
        for k in range(9):
            s.disc(x + 0.045 + rng.uniform(-0.034, 0.034), base - 0.235 + rng.uniform(-0.014, 0.016), 0.0135, np.array((140, 72, 34), float) * rng.uniform(0.75, 1.3), shadow=0.4, drop=0.004)
        s.shape([(x - 0.002, base - 0.225), (x + 0.092, base - 0.225), (x + 0.050, base), (x + 0.040, base)], paper)
    s.rect(1.84, 1.205, 2.93, 1.25, (92, 58, 36), drop=0.02)
    # 湯気
    at, x, y = s.view(0, 0, W, H)
    steam = np.clip(noise(x.shape, (70, 150), 77) * 0.5 + 0.35, 0, 1) * sum(np.exp(-(((x - cx) / 0.20) ** 2)) for cx in (0.62, 1.42)) * step(0.95, 0.80, y) * step(0.15, 0.6, y)
    s.picture = mix(s.picture, (250, 232, 206), steam * 0.30)
    front(s, ((236, 226, 204), (40, 78, 60)), "xm_stall_5")


# ---- 路面電車の前 ----
def tram_front():
    w, h = 2.4, 3.6
    s = Sheet(w, h, (512, 1024), back=(172, 178, 182), seed=9)
    white, blue = np.array((226, 228, 226), float), np.array((44, 92, 158), float)
    at, x, y = s.view(0, 0, w, h)
    curve = 0.72 + 0.34 * np.sqrt(np.clip(1 - ((x - w / 2) / (w * 0.56)) ** 2, 0, 1))
    body = np.where((y < 0.42)[..., None], np.array((150, 156, 160), float), np.where((y > 2.72)[..., None], blue, white))
    body = np.where((y > 3.12)[..., None], np.array((58, 62, 66), float), body)
    s.picture = body * (curve * (1 - 0.10 * step(2.4, 3.4, y)))[..., None]
    glass_ = lambda px, py: np.array((26, 32, 40), float) + np.array((70, 84, 104), float) * np.clip(0.55 - 0.42 * (py - 0.9), 0, 1)[..., None] + np.array((60, 62, 66), float) * (step(0.06, 0.0, np.abs((px * 0.9 + py * 0.5) % 1.3 - 0.4)) * 0.35)[..., None]
    s.rect(0.10, 0.44, 2.30, 2.02, (20, 22, 26), round_=0.16, shadow=0.3)
    s.rect(0.16, 0.86, 2.24, 1.96, glass_, round_=0.12, shadow=0)
    # 運転台の灯り
    s.dab((0.3, 1.0, 2.1, 1.96), lambda px, py: np.minimum(1.93 - py, 0.55 - np.hypot(px - 1.2, (py - 1.75) * 1.4)), lambda px, py: np.array((150, 128, 88), float) * np.clip(1 - np.hypot(px - 1.2, (py - 1.75) * 1.4) / 0.6, 0, 1)[..., None] + np.array((30, 34, 40), float), shadow=0, edge=0.05, glow=0.18)
    s.rect(1.08, 1.50, 1.32, 1.90, (36, 34, 36), round_=0.05, shadow=0)
    s.line([(1.2, 1.94), (0.62, 1.22)], 0.018, (12, 12, 14), shadow=0)      # ワイパー
    s.line([(0.72, 1.36), (0.52, 1.08)], 0.026, (12, 12, 14), shadow=0)
    # 行き先
    s.rect(0.42, 0.52, 1.98, 0.80, (10, 10, 12), round_=0.03, shadow=0)
    at, x, y = s.view(0, 0, w, h)
    s.text(1.30, 0.66, "Marktplatz", 0.16, (255, 176, 60), "/usr/share/fonts/opentype/inter/Inter-Bold.otf")
    s.rect(0.46, 0.55, 0.70, 0.77, (255, 176, 60), round_=0.02, shadow=0)
    s.text(0.58, 0.66, "4", 0.17, (16, 12, 10), "/usr/share/fonts/opentype/inter/Inter-Black.otf")
    sign = s.picture[..., 0] * (y > 0.52) * (y < 0.80) * (x > 0.42) * (x < 1.98)
    s.glow = np.maximum(s.glow, step(60, 200, sign) * 0.9)
    # 前照灯と尾灯
    for side in (-1, 1):
        cx = 1.2 + side * 0.82
        s.rect(cx - 0.20, 2.34, cx + 0.20, 2.60, (34, 36, 40), round_=0.09, shadow=0.3)
        s.disc(cx - side * 0.05, 2.47, 0.095, (255, 250, 232), shadow=0, glow=1.0)
        s.disc(cx + side * 0.115, 2.47, 0.045, (220, 34, 30), shadow=0, glow=0.35)
    s.rect(1.06, 2.36, 1.34, 2.58, white, round_=0.03, shadow=0.3)
    s.text(1.2, 2.47, "412", 0.13, (30, 40, 60), "/usr/share/fonts/opentype/inter/Inter-Bold.otf")
    s.rect(0.16, 2.70, 2.24, 2.735, (214, 180, 70), shadow=0)
    s.rect(0.5, 3.0, 1.9, 3.34, (40, 42, 46), round_=0.05)                  # 連結器の覆い
    s.rect(1.05, 3.10, 1.35, 3.26, (74, 76, 80), round_=0.03)
    for lx in (0.32, 2.08):
        s.line([(lx, 1.98), (lx, 2.30)], 0.010, (96, 100, 104), shadow=0)
    dirt = np.clip(noise(x.shape, (30, 90), 91) * 0.35 + 0.5, 0, 1) * step(2.2, 3.5, y)
    s.picture = mix(s.picture, (70, 64, 58), dirt * 0.38)
    s.finish("xm_tram_front", (64, 128))


# ---- 建物の扉 ----
def door(kind):
    w, h = 1.5, 2.7
    s = Sheet(w, h, (512, 1024), seed=20 + kind)
    paint = [(38, 78, 62), (116, 40, 38), (92, 60, 38)][kind]
    stone = np.array([(206, 194, 170), (190, 152, 128), (200, 186, 160)][kind], float)
    at, x, y = s.view(0, 0, w, h)
    block = np.abs((y / 0.45) % 1 - 0.5) * 0.45
    s.picture = stone * (1 + 0.05 * noise(x.shape, 30, 40 + kind) + 0.03 * noise(x.shape, 5, 41))[..., None] * (1 - 0.35 * step(0.012, 0.004, block))[..., None]
    x0, x1, top = 0.17, w - 0.17, 0.17
    s.rect(x0, top, x1, h, (30, 24, 22), shadow=0.6, drop=0.03)
    # 上の明かり窓
    fan = lambda px, py: np.array((255, 206, 120), float) * (1.05 - 0.5 * np.hypot((px - w / 2) / 0.6, (py - 0.55) / 0.5))[..., None]
    s.rect(x0 + 0.05, top + 0.05, x1 - 0.05, 0.62, fan, shadow=0, glow=lambda px, py: np.clip(1.0 - 0.45 * np.hypot((px - w / 2) / 0.6, (py - 0.55) / 0.5), 0.2, 1))
    for i in range(1, 4):
        a = x0 + (x1 - x0) * i / 4
        s.line([(a, top + 0.05), (w / 2 + (a - w / 2) * 0.35, 0.62)], 0.022, np.asarray(paint, float) * 0.7, shadow=0, glow=0.0)
    s.rect(x0, 0.60, x1, 0.70, np.asarray(paint, float) * 0.8, glow=0.0)
    # 2 枚の扉。鏡板 3 段
    for side in (0, 1):
        a, b = (x0 + 0.03, w / 2 - 0.006) if side == 0 else (w / 2 + 0.006, x1 - 0.03)
        grain = lambda px, py: np.asarray(paint, float) * (1 + 0.05 * np.sin(px * 310 + np.sin(py * 5) * 3) + 0.03 * np.sin(px * 90 + py * 2))[..., None]
        s.rect(a, 0.71, b, h - 0.02, grain, shadow=0.2)
        for p0, p1 in ((0.80, 1.40), (1.50, 1.86), (1.96, 2.54)):
            s.rect(a + 0.07, p0, b - 0.07, p1, np.asarray(paint, float) * 0.50, shadow=0)
            s.rect(a + 0.085, p0 + 0.017, b - 0.07, p1, np.asarray(paint, float) * 1.45, shadow=0)
            s.rect(a + 0.085, p0 + 0.017, b - 0.085, p1 - 0.015, grain, shadow=0)
        if kind != 2:                                                     # 上の鏡板はガラス
            s.rect(a + 0.09, 0.82, b - 0.09, 1.38, fan, shadow=0, glow=0.55)
            s.line([(a + 0.09, 1.10), (b - 0.09, 1.10)], 0.016, np.asarray(paint, float) * 0.8, shadow=0, glow=0.0)
    s.rect(w / 2 - 0.022, 0.71, w / 2 + 0.022, h - 0.02, np.asarray(paint, float) * 0.85, bulge=0.4, shadow=0.3, drop=0.008)
    s.rect(w / 2 + 0.05, 1.62, w / 2 + 0.085, 1.86, (206, 164, 78), round_=0.01, shadow=0.4, drop=0.01)
    s.rect(w / 2 + 0.04, 1.70, w / 2 + 0.18, 1.725, (226, 186, 96), round_=0.01, drop=0.012)
    s.rect(x0, h - 0.10, x1, h, (120, 112, 100), shadow=0)
    # もみのリースと赤いリボン
    cx, cy, r = w / 2, 1.17, 0.185
    rng = s.rng
    for i in range(420):
        a, d = rng.random() * math.tau, r + rng.gauss(0, 0.024)
        px, py = cx + math.cos(a) * d, cy + math.sin(a) * d
        b = a + rng.uniform(-1.1, 1.1) + (0 if rng.random() < 0.5 else math.pi / 2)
        green = np.array((34, 84, 50), float) * rng.uniform(0.55, 1.5)
        s.line([(px, py), (px + math.cos(b) * 0.045, py + math.sin(b) * 0.045)], 0.0055, green, shadow=0.25 if i < 160 else 0, drop=0.008)
    for i in range(9):
        a = i * math.tau / 9 + 0.35
        s.ball(cx + math.cos(a) * r, cy + math.sin(a) * r, 0.017, [(190, 24, 34), (222, 172, 60)][i % 2], cap=False, glow=0.08)
    for i in range(12):
        a = i * math.tau / 12 + 0.1
        s.disc(cx + math.cos(a) * (r + 0.012), cy + math.sin(a) * (r + 0.012), 0.0065, (255, 236, 180), shadow=0, glow=1.0)
    for side in (-1, 1):
        s.shape([(cx, cy + r), (cx + side * 0.085, cy + r - 0.045), (cx + side * 0.085, cy + r + 0.045)], (186, 26, 36), drop=0.008)
        s.shape([(cx + side * 0.006, cy + r), (cx + side * 0.05, cy + r + 0.15), (cx + side * 0.015, cy + r + 0.14)], (160, 20, 30), drop=0.008)
    s.disc(cx, cy + r, 0.022, (214, 40, 48), shadow=0)
    s.finish(f"xm_door_{kind}", (64, 128))


if __name__ == "__main__":
    drawings = {"xm_stall_0": glass, "xm_stall_1": hearts, "xm_stall_2": candles, "xm_stall_3": wooden, "xm_stall_4": wool, "xm_stall_5": punch, "xm_tram_front": tram_front}
    drawings.update({f"xm_door_{k}": lambda k=k: door(k) for k in range(3)})
    for name in sys.argv[1:] or drawings:
        drawings[name]()
