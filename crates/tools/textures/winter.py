#!/usr/bin/env python3
# CHRISTMAS に足した、冬の飾りの絵。リポジトリ直下で実行する
#   python3 crates/tools/textures/winter.py
#   xm_bough.png      飾りを付けたもみの枝（ツリーと鉢植え）。xm_bough.glow.png は、光る小さな電球の所
#   xm_snow_roof.png  雪の積もった板ぶきの屋根
#   xm_snow.png       積もった雪
# 枝と板は、christmas.swift が描いた xm_fir.png と xm_hut_roof.png を下地にする。どれも、端が隣の 1 枚につながる
import math
import os
import random

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

HERE = os.path.dirname(os.path.abspath(__file__))
SIDE = 1024


def read(name):
    return Image.open(os.path.join(HERE, name + ".png")).convert("RGB")


def save(image, name):
    image.convert("RGB").save(os.path.join(HERE, name + ".png"), optimize=True)
    print(name)


# 端がつながるむら。平均 0、ばらつき 1。size は、むらの大きさ（画素）
def noise(size, seed):
    grain = np.random.default_rng(seed).normal(size=(SIDE, SIDE))
    f = np.hypot(*np.meshgrid(np.fft.fftfreq(SIDE), np.fft.fftfreq(SIDE)))
    out = np.fft.ifft2(np.fft.fft2(grain) * np.exp(-(f * size) ** 2 * 6)).real
    return (out - out.mean()) / out.std()


# 端をまたいで、ぼかす
def soft(mask, radius):
    f = np.hypot(*np.meshgrid(np.fft.fftfreq(SIDE), np.fft.fftfreq(SIDE)))
    return np.fft.ifft2(np.fft.fft2(mask) * np.exp(-2 * (math.pi * f * radius) ** 2)).real


def step(low, high, v):
    t = np.clip((v - low) / (high - low), 0, 1)
    return t * t * (3 - 2 * t)


def blend(base, color, part):
    return base + (np.asarray(color, float) - base) * part[..., None]


def tiled(name):
    image = read(name)
    sheet = Image.new("RGB", (SIDE, SIDE))
    half = SIDE // 2
    image = image.resize((half, half), Image.LANCZOS)
    for x in (0, half):
        for y in (0, half):
            sheet.paste(image, (x, y))
    return np.asarray(sheet, float)


# ---- 飾りを付けたもみの枝。1 枚が 2.4 m ----
METER = SIDE / 2.4
GAPS = [(dx * SIDE, dy * SIDE) for dx in (-1, 0, 1) for dy in (-1, 0, 1)]


# たがいに離れた場所を、count か所選ぶ（端をまたいで計る）
def scatter(count, apart, rng, taken=()):
    spots = list(taken)
    found = []
    while len(found) < count:
        p = (rng.random() * SIDE, rng.random() * SIDE)
        gap = lambda q: math.hypot(*(min(abs(a - b), SIDE - abs(a - b)) for a, b in zip(p, q)))
        if all(gap(q) > apart for q in spots):
            spots.append(p)
            found.append(p)
    return found


def around(center, radius):
    ys, xs = np.mgrid[0:SIDE, 0:SIDE]
    dx = (xs + 0.5 - center[0] + SIDE / 2) % SIDE - SIDE / 2
    dy = (ys + 0.5 - center[1] + SIDE / 2) % SIDE - SIDE / 2
    return dx / radius, dy / radius


def bough():
    rng = random.Random(7)
    picture = tiled("xm_fir")
    # 枝先に薄く積もった雪
    frost = step(1.0, 2.2, noise(26, 3) + 0.5 * noise(7, 4)) * step(60, 120, picture[..., 1])
    picture = blend(picture, (214, 226, 238), frost * 0.7)
    balls = scatter(13, 0.36 * METER, rng)
    stars = scatter(4, 0.45 * METER, rng, balls)
    # 玉
    colors = [(176, 18, 24), (206, 150, 44), (176, 18, 24), (222, 206, 176), (206, 150, 44), (150, 14, 40)]
    for i, center in enumerate(balls):
        radius = rng.uniform(0.045, 0.066) * METER
        x, y = around((center[0] + radius * 0.25, center[1] + radius * 0.35), radius * 1.35)
        picture = blend(picture, (6, 16, 12), np.clip(1 - x * x - y * y, 0, 1) * 0.75)       # 枝に落ちる影
        x, y = around(center, radius)
        far = x * x + y * y
        z = np.sqrt(np.clip(1 - far, 0, 1))
        light = np.clip(-0.45 * x - 0.6 * y + 0.66 * z, 0, 1)
        back = np.clip(0.7 * x + 0.5 * y + 0.2 * z, 0, 1) ** 2                                   # まわりの枝と灯りの照り返し
        shade = 0.24 + 0.86 * light + 0.25 * back
        color = np.asarray(colors[i % len(colors)], float) * shade[..., None]
        gleam = np.exp(-((x + 0.38) ** 2 + (y + 0.42) ** 2) * 26) + 0.35 * np.exp(-((x - 0.45) ** 2 + (y - 0.3) ** 2) * 40)
        color = color + (np.asarray((255, 246, 226), float) - color) * np.clip(gleam, 0, 1)[..., None]
        cover = np.clip((1 - np.sqrt(far)) * radius + 0.5, 0, 1)
        picture = picture + (color - picture) * cover[..., None]
        x, y = around((center[0], center[1] - radius * 1.05), radius * 0.24)                     # 留め具
        picture = blend(picture, (196, 158, 74), np.clip((1 - np.maximum(abs(x), abs(y))) * radius * 0.24 + 0.5, 0, 1))
    # わらの星
    layer = Image.new("L", (SIDE * 2, SIDE * 2))
    draw = ImageDraw.Draw(layer)
    for center in stars:
        turn = rng.random()
        for k in range(16):
            angle = (k + turn) * math.tau / 16
            long = (0.085 if k % 2 else 0.06) * METER
            for gx, gy in GAPS:
                a = ((center[0] + gx) * 2, (center[1] + gy) * 2)
                draw.line([a, (a[0] + math.cos(angle) * long * 2, a[1] + math.sin(angle) * long * 2)], fill=255, width=6)
    straw = np.asarray(layer.resize((SIDE, SIDE), Image.LANCZOS), float) / 255
    picture = blend(picture, (10, 20, 14), np.roll(soft(straw, 3), (4, 3), (0, 1)) * 0.6)
    picture = blend(picture, (232, 202, 132), straw)
    # 小さな電球と、まわりの針葉に落ちる灯り
    glow = np.zeros((SIDE, SIDE))
    for center in scatter(70, 0.17 * METER, rng):
        radius = rng.uniform(0.045, 0.06) * METER
        x, y = around(center, radius)
        halo = np.clip(1 - x * x - y * y, 0, 1) ** 2
        # 灯りは針葉の明るい所に強く出る
        needles = picture.mean(axis=2) / 90
        picture = blend(picture, (255, 176, 84), halo * np.clip(0.35 + 0.4 * needles, 0, 0.85))
        x, y = around(center, 0.0115 * METER)
        core = np.clip((1 - np.hypot(x, y)) * 0.0115 * METER + 0.5, 0, 1)
        picture = blend(picture, (255, 246, 214), core)
        glow = np.maximum(glow, np.maximum(halo * 0.55, core))
    save(Image.fromarray(np.clip(picture, 0, 255).astype(np.uint8)), "xm_bough")
    mask = np.clip(glow, 0, 1) ** (1 / 2.2) * 255
    save(Image.fromarray(mask.astype(np.uint8)).resize((256, 256), Image.BOX), "xm_bough.glow")


# 雪の色。日の沈んだ後の空を受けて、くぼみほど青い
def snow_color(seed):
    rise = 0.6 * noise(150, seed) + 0.35 * noise(48, seed + 1) + 0.12 * noise(12, seed + 2)
    slope = np.roll(rise, 3, 0) - np.roll(rise, -3, 0)
    light = np.clip(0.93 + 0.035 * rise - 0.6 * slope, 0.72, 1.02)
    sparkle = (noise(1.6, seed + 3) > 3.1) * 14
    return np.stack([light * 232, light * 238 + 1, light * 246 + 4], axis=2) + sparkle[..., None]


def snow():
    save(Image.fromarray(np.clip(snow_color(20), 0, 255).astype(np.uint8)), "xm_snow")


# 板ぶきの屋根に積もった雪。1 枚が 2.56 m
def roof():
    picture = tiled("xm_hut_roof")
    rise = 0.8 * noise(120, 31) + 0.55 * noise(44, 32) + 0.25 * noise(14, 33) + 0.06 * noise(4, 34)
    seams = (picture.mean(axis=2) - picture.mean()) / 60      # 板の重なりの段には、雪が残りにくい
    cover = step(-1.12, -0.90, rise + 0.10 * seams)
    thin = step(-1.55, -0.95, rise) * 0.45                    # 解けかけた雪のふち
    shadow = np.clip(np.roll(soft(cover, 4), 6, 0) - cover, 0, 1)
    picture = blend(picture, (24, 20, 24), shadow * 0.7)
    picture = blend(picture, (196, 204, 216), thin)
    edge = np.clip(soft(cover, 5) * 1.0, 0, 1)
    color = snow_color(40) * (0.86 + 0.14 * edge)[..., None]  # ふちは丸く落ちて、少し暗い
    picture = picture + (color - picture) * cover[..., None]
    save(Image.fromarray(np.clip(picture, 0, 255).astype(np.uint8)), "xm_snow_roof")


if __name__ == "__main__":
    bough()
    snow()
    roof()
