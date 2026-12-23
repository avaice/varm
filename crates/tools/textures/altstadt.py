#!/usr/bin/env python3
# CHRISTMAS の旧市街の建物の絵。リポジトリ直下で実行する
#   python3 crates/tools/textures/altstadt.py [名前…]
#   xm_sandstone.jpg    赤い砂岩の切り石積み。1 枚が 4.8 m
#   xm_roof_tile.jpg    雪の残る、うろこ形の赤い瓦。1 枚が 3.2 m
#   xm_copper.jpg       緑青の出た、銅板ぶきの尖塔。1 枚が 3.2 m
#   xm_lancet.png       教会の縦長の窓（1.7×6.4 m）。xm_lancet.glow.png は、中の灯りで光るステンドグラスの所
#   xm_rose.png         教会のばら窓（5.4×5.4 m）と、その光る所
#   xm_portal.jpg       教会の正面の扉（5×6.4 m）
#   xm_clock.png        市庁舎の時計（2.4×2.4 m）と、その光る所
#   xm_facade_a〜c.png、xm_rathaus.png   christmas.swift が描いた壁の、灯りのともる窓の中を描き直す（何度やっても同じ）
#   xm_gable.png        木組みの家の、三角の妻壁（14×7 m）。窓は xm_facade_c から取る
#   xm_dormer.png       屋根の上の小さな窓（1.5×1.8 m）。xm_facade_a から取る
#   xm_belfry.jpg       鐘楼の、よろい戸の付いた窓（2.2×5 m）
import math
import os
import sys

import numpy as np
from PIL import Image

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from brush import HERE, Sheet, candle_arch, lit, mix, noise, paper_star, save, save_glow, soft, step


# ---- 赤い砂岩の切り石積み ----
def sandstone():
    side, metre = 2048, 2048 / 4.8
    shape = (side, side)
    rng = np.random.default_rng(5)
    ys, xs = np.mgrid[0:side, 0:side].astype(float)
    wave = noise(shape, 90, 1) * 1.2 + noise(shape, 22, 2) * 0.5
    x, y = xs + np.roll(wave, 700, 1), ys + wave
    rows, tall = 12, side / 12
    row = np.floor(y / tall).astype(int) % rows
    top = y % tall
    colors = np.array([(140, 80, 68), (134, 76, 66), (148, 88, 74), (127, 71, 63), (153, 97, 80), (143, 84, 75), (121, 68, 62), (157, 105, 88), (138, 83, 74), (131, 78, 70)], float)
    color, edge, tone, tool = np.zeros((side, side, 3)), np.zeros(shape), np.zeros(shape), np.zeros(shape)
    last = -1
    for r in range(rows):
        wide = rng.uniform(0.55, 1.2, 6)
        wide *= 4.8 / wide.sum()
        cuts = (np.cumsum(wide) + rng.uniform(0, 4.8)) * metre
        here = row == r
        at = (x[here] - cuts[-1]) % side
        ends = (cuts - cuts[-1]) % side
        ends[-1] = side
        block = np.searchsorted(ends, at, side="right")
        starts = np.concatenate([[0], ends[:-1]])
        left, right = at - starts[block], ends[block] - at
        edge[here] = np.minimum(np.minimum(left, right), np.minimum(top[here], tall - top[here]))
        picks = []
        for _ in range(6):
            pick = rng.integers(len(colors))
            while pick == last:
                pick = rng.integers(len(colors))
            picks.append(pick)
            last = pick
        color[here] = colors[np.array(picks)][block]
        tone[here] = rng.uniform(-1, 1, 6)[block]
        tool[here] = rng.choice([-1.0, 1.0], 6)[block]
    # 目地は 1 cm。石の角は少し欠けて丸い
    chip = noise(shape, 9, 3) * 0.8 + noise(shape, 30, 4) * 0.6
    face = step(1.6, 7.5, edge + chip)
    rim = step(12, 17, edge)                                   # ふちの平らな帯
    # のみの跡。石ごとに、斜めの向きが違う
    cut = np.sin((xs * 0.55 + ys) * math.tau / 11.0 + noise(shape, 60, 6) * 1.4)
    back = np.sin((xs * -0.55 + ys) * math.tau / 11.0 + noise(shape, 60, 7) * 1.4)
    marks = np.where(tool > 0, cut, back) * rim * np.clip(0.55 + 0.4 * noise(shape, 40, 8), 0, 1.2)
    pits = np.clip(noise(shape, 5, 9) - 1.7, 0, 1.4) * step(0.2, 1.0, noise(shape, 60, 10))
    height = face * 9 + marks * 0.55 + noise(shape, 26, 11) * 1.3 * face + noise(shape, 3, 12) * 0.25 - pits * 3.5 + tone * 1.2 * face
    # 石の中の、横に流れる層と、赤みのむら
    layer = noise(shape, (260, 9), 13) * 0.6 + noise(shape, (120, 3), 14) * 0.4
    picture = color * (1 + 0.045 * layer + 0.05 * noise(shape, 70, 15) + 0.03 * noise(shape, 2, 16) + 0.06 * tone)[..., None]
    picture = mix(picture, (166, 122, 100), np.clip(noise(shape, (180, 14), 17) - 1.2, 0, 1) * 0.3)
    picture = mix(picture, (78, 50, 48), np.clip(noise(shape, 34, 18) - 1.5, 0, 1) * 0.3)
    mortar = np.asarray((138, 116, 104), float) * (1 + 0.08 * noise(shape, 3, 19) + 0.06 * noise(shape, 40, 20))[..., None]
    picture = mix(mortar, picture, face)
    # 石の下のふちにたまる汚れ
    picture *= (1 - 0.16 * step(tall * 0.72, tall, top) * face)[..., None]
    picture *= lit(height, 0.8)[..., None]
    save(picture, "xm_sandstone")


# ---- 屋根 ----
def snow_color(shape, seed):
    rise = 0.6 * noise(shape, 150, seed) + 0.35 * noise(shape, 48, seed + 1) + 0.12 * noise(shape, 12, seed + 2)
    slope = np.roll(rise, 3, 0) - np.roll(rise, -3, 0)
    light = np.clip(0.93 + 0.035 * rise - 0.6 * slope, 0.72, 1.02)
    return np.stack([light * 232, light * 238 + 1, light * 246 + 4], axis=2)


def roof_tile():
    side, metre = 1024, 1024 / 3.2
    shape = (side, side)
    rng = np.random.default_rng(12)
    ys, xs = np.mgrid[0:side, 0:side].astype(float)
    rows, columns = 20, 20
    tall, wide = side / rows, side / columns
    ys2 = ys + noise(shape, 80, 1) * 1.0
    picture, height = np.zeros((side, side, 3)), np.zeros(shape)
    palette = np.array([(126, 70, 54), (116, 63, 50), (136, 80, 62), (104, 58, 48), (142, 90, 70), (94, 56, 49), (122, 74, 61)], float)
    picks = rng.integers(len(palette), size=(rows, columns))
    tone = rng.normal(0, 1, (rows, columns))
    for up in (1, 0):       # 上の段の瓦が、下の段に重なる。下の端は丸い
        row = np.floor(ys2 / tall).astype(int) - up
        shift = (row % 2) * 0.5
        along = xs / wide + shift
        column = np.floor(along).astype(int)
        u = along - column - 0.5
        v = ys2 / tall - row                                   # 0..1 は見える所、1 から先は次の段の上に垂れる丸い端
        reach = 1 + 0.34 * np.sqrt(np.clip(1 - (u * 2.04) ** 2, 0, 1)) - 0.02
        inside = step(0, 0.035, reach - v) * step(0, 0.05, 0.5 - np.abs(u))
        r, c = row % rows, column % columns
        color = palette[picks[r, c]] * (1 + 0.08 * tone[r, c])[..., None]
        color = color * (0.80 + 0.25 * step(0.0, 0.9, v))[..., None]       # 重なりの影
        rise = (v + 0.4) * 5 - (u * 2) ** 2 * 1.2 + tone[r, c] * 0.5
        shadow = step(-0.16, 0.02, reach - v) * (1 - inside)
        picture = picture * (1 - 0.6 * shadow)[..., None]
        picture = mix(picture, color, inside)
        height = np.where(inside > 0.5, rise, height)
    picture *= (1 + 0.09 * noise(shape, 26, 3) + 0.05 * noise(shape, 3, 4))[..., None]
    picture = mix(picture, (96, 92, 62), np.clip(noise(shape, 40, 5) - 0.7, 0, 1) * 0.4)       # こけ
    picture *= lit(height, 0.9, 5)[..., None]
    # 雪。瓦の段の上の側に残り、下の端から解ける
    v = (ys2 / tall) % 1
    rise = 0.9 * noise(shape, (130, 200), 6) + 0.6 * noise(shape, (46, 70), 7) + 0.3 * noise(shape, 16, 8) + 0.75 * (0.5 - np.abs(v - 0.55) * 1.4)
    cover = step(-0.22, 0.04, rise)
    thin = step(-1.0, -0.05, rise) * 0.5
    shadow = np.clip(np.roll(soft(cover, 3), 4, 0) - cover, 0, 1)
    picture = mix(picture, (30, 20, 20), shadow * 0.6)
    picture = mix(picture, (200, 206, 216), thin)
    picture = mix(picture, snow_color(shape, 60) * (0.88 + 0.12 * np.clip(soft(cover, 4), 0, 1))[..., None], cover)
    save(picture, "xm_roof_tile")


def copper():
    side = 1024
    shape = (side, side)
    ys, xs = np.mgrid[0:side, 0:side].astype(float)
    wide = side / 6                                            # 立てはぜ（板の継ぎ目の立ち上がり）の間
    u = np.abs((xs / wide) % 1 - 0.5)
    seam = step(0.455, 0.475, u)
    sheet = np.floor(xs / wide).astype(int) % 6
    shift = np.array([0.1, 0.62, 0.33, 0.85, 0.47, 0.0])[sheet]
    lap = (ys / side * 3 + shift) % 1
    step_line = step(0.0, 0.012, lap) * step(0.0, 0.004, 1 - lap)
    tone = np.random.default_rng(4).normal(0, 1, (6, 3))[sheet, np.floor(ys / side * 3 + shift).astype(int) % 3]
    streak = noise(shape, (7, 260), 21) * 0.6 + noise(shape, (26, 420), 22) * 0.6
    green = mix(np.array((96, 134, 122), float), np.array((128, 162, 148), float), step(-1.2, 1.6, streak + 0.4 * noise(shape, 60, 23)))
    picture = green * (1 + 0.05 * tone + 0.03 * noise(shape, 3, 24))[..., None]
    picture = mix(picture, (92, 78, 60), np.clip(noise(shape, (14, 300), 25) - 0.9, 0, 1.2) * 0.45)      # 緑青の切れた、茶色い筋
    picture = mix(picture, (62, 96, 86), (1 - step_line) * 0.7)
    height = seam * 7 + step(0.0, 0.05, lap) * -1.0 + noise(shape, 50, 26) * 0.8
    picture *= lit(height, 0.8, 5)[..., None]
    # 雪は、継ぎ目の立ち上がりの脇と、板の重なりの上にだけ、細く残る
    held = np.maximum(step(0.33, 0.47, u) * 1.05, step(0.13, 0.0, lap) * 0.95)
    cover = step(1.55, 1.85, held + 0.42 * noise(shape, (30, 120), 27) + 0.14 * noise(shape, 12, 28) + 0.35)
    picture = mix(picture, snow_color(shape, 70), cover * 0.92)
    save(picture, "xm_copper", (512, 512))


# ---- 教会の窓と扉 ----
GLASS = {"blue": (22, 62, 190), "sky": (70, 138, 224), "red": (204, 20, 30), "gold": (255, 184, 48), "green": (22, 140, 74), "violet": (126, 40, 150), "pale": (255, 230, 176)}
STONE = np.array((196, 170, 140), float)


# 縦横の長さ（m）と画素の数から、点の場所（m）の表を作る。絵は 2 倍で描いて縮める
def sheet(width, height, size):
    wide, tall = size[0] * 2, size[1] * 2
    ys, xs = np.mgrid[0:tall, 0:wide]
    return (xs + 0.5) / wide * width, (ys + 0.5) / tall * height


# 尖ったアーチの内側までの距離（m）。内側が正。half は幅の半分、spring は弧が始まる高さ、base は下の端
def arch(x, y, center, half, spring, base, sharp=1.0):
    dx = np.abs(x - center)
    radius = half * (1 + sharp)
    curve = radius - np.hypot(dx + half * sharp, np.minimum(y - spring, 0))
    return np.minimum(np.where(y < spring, curve, half - dx), base - y)


# 切り石のふち取り。outer は外側の端からの距離、inner は開口からの距離（どちらも m）
def frame(x, y, inner, seed, mouldings=3, wide=0.045):
    shape = x.shape
    joint = np.minimum(np.abs((y / 0.46) % 1 - 0.5), 1)
    stone = STONE * (1 + 0.05 * noise(shape, 40, seed) + 0.04 * noise(shape, 5, seed + 1))[..., None]
    row = np.floor(y / 0.46 + 0.5).astype(int)
    stone *= (1 + 0.06 * np.random.default_rng(seed).normal(0, 1, 64)[row % 64])[..., None]
    stone = mix(stone, (112, 92, 78), step(0.018, 0.006, joint * 0.46) * 0.8)
    # 開口のまわりの、段になった刳形
    out = -inner
    deep = out / (wide * mouldings)
    ring = np.clip(out / wide, 0, mouldings)
    part = ring % 1
    shade = np.where((ring > 0) & (ring < mouldings), 0.62 + 0.55 * np.sin(part * math.pi) ** 0.8, 1.0)
    shade *= np.where(out < wide * mouldings, 0.62 + 0.38 * np.clip(deep, 0, 1), 1.0)
    return stone * shade[..., None]


# ステンドグラスの色。id は、ガラスの 1 枚ずつの番号
def tint(names, pick):
    return np.array([GLASS[n] for n in names], float)[pick % len(names)]


def lancet():
    width, height, size = 1.7, 6.4, (512, 2048)
    x, y = sheet(width, height, size)
    shape = x.shape
    opening = arch(x, y, 0.85, 0.60, 1.62, 6.12)
    picture = frame(x, y, opening, 3)
    # 真ん中の柱と、上の四つ葉の輪で、窓を分ける
    lights = np.maximum(arch(x, y, 0.55, 0.265, 2.02, 6.06), arch(x, y, 1.15, 0.265, 2.02, 6.06))
    cx, cy = x - 0.85, y - 1.32
    far = np.hypot(cx, cy)
    foil = np.max([0.165 - np.hypot(cx - 0.145 * math.cos(a), cy - 0.145 * math.sin(a)) for a in np.arange(4) * math.pi / 2], axis=0)
    holes = np.maximum(lights, foil)
    glass = step(-0.003, 0.003, holes)
    # 柱の丸み
    bar = np.clip(-holes / 0.05, 0, 1)
    tracery = STONE * (0.52 + 0.55 * np.sin(np.clip(bar, 0, 1) * math.pi * 0.5) ** 0.7)[..., None] * (1 + 0.04 * noise(shape, 6, 9))[..., None]
    picture = np.where((opening > 0)[..., None], tracery, picture)
    # ガラス。2 列の窓に、段ごとの丸い絵、ひし形の地、色を並べたふち
    left = x < 0.85
    u = np.where(left, x - 0.55, x - 1.15)
    tall = 0.66
    level = np.floor((y - 1.55) / tall).astype(int)
    v = (y - 1.55) - (level + 0.5) * tall
    pick = level * 2 + left
    grid_a, grid_b = (u + v * 0.62) / 0.115, (u - v * 0.62) / 0.115
    cell = np.floor(grid_a).astype(int) * 7 + np.floor(grid_b).astype(int) * 13
    color = tint(["blue", "blue", "sky", "blue", "violet", "blue"], cell)
    lead = np.minimum(np.abs(grid_a - np.round(grid_a)), np.abs(grid_b - np.round(grid_b))) * 0.115 / 1.18
    r = np.hypot(u, v * 0.92)
    angle = np.arctan2(v, u)
    petals = np.floor((angle / math.tau + 0.5) * 8 + 0.5).astype(int)
    inner = tint(["red", "gold", "green", "red", "pale", "violet", "gold", "sky"], pick * 3 + petals % 2 * (1 + pick % 3))
    core = tint(["pale", "gold", "red", "gold", "pale", "sky"], pick)
    ring = tint(["gold", "pale"], petals + pick)
    color = np.where((r < 0.185)[..., None], ring, color)
    color = np.where((r < 0.155)[..., None], inner, color)
    color = np.where((r < 0.062)[..., None], core, color)
    spoke = np.abs(((angle / math.tau + 0.5) * 8) % 1 - 0.0)
    spoke = np.minimum(spoke, 1 - spoke) * r * math.tau / 8
    lead = np.where(r < 0.185, np.where(r > 0.062, spoke, 1), lead)
    for radius in (0.185, 0.155, 0.062):
        lead = np.minimum(lead, np.abs(r - radius))
    # ふち
    border = np.minimum(np.maximum(arch(x, y, 0.55, 0.265, 2.02, 6.06), arch(x, y, 1.15, 0.265, 2.02, 6.06)), 1)
    strip = np.floor(y / 0.105).astype(int)
    color = np.where(((border < 0.042) & (foil <= 0))[..., None], tint(["red", "gold", "blue", "pale", "red", "green"], strip), color)
    lead = np.where((border < 0.042) & (foil <= 0), np.minimum(np.abs(y / 0.105 - np.round(y / 0.105)) * 0.105, np.abs(border - 0.042)), np.minimum(lead, np.where(foil > 0, 1, np.abs(border - 0.042))))
    # 四つ葉の中
    leaf = np.floor((np.arctan2(cy, cx) / math.tau + 0.625) * 4).astype(int)
    rosette = tint(["red", "blue"], leaf)
    color = np.where((foil > 0)[..., None], np.where((far < 0.075)[..., None], np.asarray(GLASS["gold"], float), rosette), color)
    lead = np.where(foil > 0, np.minimum(np.abs(far - 0.075), np.minimum(np.abs(np.abs(cx) - np.abs(cy)) * 0.7 + (far < 0.075), 1)), lead)
    finish(picture, color, glass, lead, "xm_lancet", size, (32, 128), bars=np.abs((y - 1.55) / tall - np.round((y - 1.55) / tall)) * tall, shine=0.62 + 0.38 * step(1.0, 4.5, y))


# ガラスに、むらと、鉛の線と、押さえの鉄の棒を入れて書く
def finish(picture, color, glass, lead, name, size, small, bars=None, shine=1.0):
    shape = glass.shape
    pane = 0.80 + 0.20 * step(0.0, 0.03, lead)                       # 1 枚ごとに、ふちが少し暗い
    color = color * (pane * (0.94 + 0.10 * noise(shape, 26, 31) + 0.05 * noise(shape, 6, 32)))[..., None]
    color = mix(color, (255, 244, 214), np.clip(noise(shape, 60, 33) - 1.0, 0, 1) * 0.16)
    line = step(0.0075, 0.0045, lead)
    if bars is not None:
        line = np.maximum(line, step(0.014, 0.010, bars))
    color = mix(color, (14, 13, 16), line)
    edge = soft(glass, 7)                                           # 石の柱の影
    color = color * np.clip(0.35 + 0.65 * step(0.45, 0.95, edge), 0, 1)[..., None]
    picture = mix(picture, color, glass)
    save(picture, name, size, "png")
    save_glow(glass * (1 - line * 0.9) * shine, name, small)


def rose():
    width, size = 5.4, (1024, 1024)
    x, y = sheet(width, width, size)
    shape = x.shape
    x, y = x - width / 2, y - width / 2
    r, angle = np.hypot(x, y), np.arctan2(y, x)
    count = 12
    opening = 2.36 - r
    # 四隅の石には、三つ葉の彫り
    picture = frame(x + 10, y + 10, opening, 13, 4, 0.05)
    for sx in (-1, 1):
        for sy in (-1, 1):
            leaf = np.max([0.17 - np.hypot(x - sx * 2.22 - 0.13 * math.cos(a), y - sy * 2.22 - 0.13 * math.sin(a)) for a in np.arange(3) * math.tau / 3 + math.atan2(-sy, -sx)], axis=0)
            picture *= np.where(leaf > 0, 0.40 + 0.25 * step(0.05, 0.0, leaf), 1 + 0.12 * step(-0.05, 0.0, leaf))[..., None]
    # 花びら 12 枚。それぞれ、外は丸い窓、内は先の丸い細い窓
    turn = angle / math.tau * count
    petal = np.floor(turn + 0.5)
    middle = petal / count * math.tau
    along, across = x * np.cos(middle) + y * np.sin(middle), -x * np.sin(middle) + y * np.cos(middle)
    q = np.hypot(along - 1.84, across)
    circle = 0.415 - q
    spread = math.tan(math.pi / count)
    side = (along * spread - np.abs(across)) * math.cos(math.pi / count) - 0.032
    light = np.minimum(np.minimum(side, along - 0.74), 1.36 - along + np.sqrt(np.clip(0.30 ** 2 - across ** 2, 0, 1)) - 0.30)
    light = np.minimum(light, q - 0.47)
    # 花びらの間の、外側の小さな丸
    half = (np.floor(turn) + 0.5) / count * math.tau
    small = 0.128 - np.hypot(x * np.cos(half) + y * np.sin(half) - 2.17, -x * np.sin(half) + y * np.cos(half))
    # 真ん中の、6 枚の花
    six = np.floor(angle / math.tau * 6 + 0.5) / 6 * math.tau
    a6, c6 = x * np.cos(six) + y * np.sin(six), -x * np.sin(six) + y * np.cos(six)
    q6 = np.hypot(a6 - 0.43, c6)
    flower = np.maximum(0.20 - q6, 0.19 - r)
    holes = np.max([circle, light, small, flower], axis=0)
    glass = step(-0.004, 0.004, holes)
    # 石の桟は、真ん中が高い丸み。大きな輪は、1 段高い
    bar = np.clip(-holes / 0.045, 0, 1)
    rings = np.minimum(np.abs(r - 0.68), np.abs(r - 2.34))
    tracery = STONE * (0.46 + 0.62 * np.sin(bar * math.pi * 0.5) ** 0.7 + 0.14 * step(0.035, 0.015, rings))[..., None]
    tracery *= (1 + 0.04 * noise(shape, 6, 14))[..., None]
    picture = np.where((opening > 0)[..., None], tracery, picture)
    n = petal.astype(int) % count
    edge = np.full(shape, 9.0)                                  # 鉛の線までの距離

    def paint(where, tone, line):
        nonlocal color, edge
        color = np.where(where[..., None], tone, color)
        edge = np.where(where, line, edge)

    color = np.zeros((*shape, 3))
    # 細い窓。色のふちの中に、丸い絵が 3 つ並ぶ
    slot = np.clip(np.floor((along - 0.74) / 0.21), 0, 2)
    center = 0.74 + (slot + 0.5) * 0.21
    disc = np.hypot(along - center, across)
    radius = 0.05 + slot * 0.022
    ground = tint(["blue", "violet"], n)
    cross = np.minimum(np.abs(along - 0.74 - np.round((along - 0.74) / 0.21) * 0.21), np.where(disc > radius, np.abs(across) + (disc < radius), 9))
    paint(light > 0, ground, cross)
    paint((light > 0) & (disc < radius), tint(["gold", "red", "pale"], slot.astype(int) + n), np.minimum(np.abs(disc - radius), 9))
    border = (light > 0) & (light < 0.035) & (disc > radius)
    paint(border, tint(["red", "gold", "red", "sky"], np.floor(along / 0.07).astype(int)), np.minimum(np.abs(light - 0.035), np.abs(along / 0.07 - np.round(along / 0.07)) * 0.07))
    # 丸い窓。8 枚の花びらと、まわりの輪
    spin = np.arctan2(across, along - 1.84) / math.tau * 8
    leaf = np.floor(spin + 0.5).astype(int)
    spoke = np.abs(spin - 0.5 - np.round(spin - 0.5)) * q * math.tau / 8
    paint(circle > 0, np.where((leaf % 2 == 0)[..., None], tint(["red", "blue", "green", "violet"], n), tint(["gold", "sky", "pale", "gold"], n)), spoke)
    paint((circle > 0) & (q > 0.335), tint(["blue", "red", "sky", "red"], np.floor(spin * 2).astype(int) + n), np.minimum(np.abs(q - 0.335), np.abs(spin * 2 - np.round(spin * 2)) * q * math.tau / 16))
    paint((circle > 0) & (q < 0.125), tint(["pale", "gold", "red"], n), np.abs(q - 0.125))
    paint(small > 0, tint(["red", "gold", "blue"], np.floor(turn).astype(int)), np.full(shape, 9.0))
    k = np.round(six / math.tau * 6).astype(int)
    paint(flower > 0, tint(["red", "blue"], k), np.abs(q6 - 0.09))
    paint((flower > 0) & (q6 < 0.09), tint(["pale", "gold"], k), np.abs(q6 - 0.09))
    paint(r < 0.19, np.broadcast_to(np.asarray(GLASS["gold"], float), (*shape, 3)), np.abs(r - 0.10))
    finish(picture, color, glass, np.minimum(edge, np.abs(holes)), "xm_rose", size, (128, 128))


def portal():
    width, height, size = 5.0, 6.4, (1536, 2048)
    x, y = sheet(width, height, (size[0] // 2, size[1] // 2))
    shape = x.shape
    center, base = 2.5, 6.4
    # 外の壁の面は、明るい切り石。上に三角の飾り破風
    outer = arch(x, y, center, 2.12, 3.05, base + 1, 0.45)
    stone = frame(x, y, np.full(shape, -9.0), 41)
    height_map = noise(shape, 12, 42) * 0.5
    picture = stone * lit(height_map, 0.6)[..., None]
    # 奥へすぼまる、5 段のアーチ
    ways = 5
    ring = 0.19
    for i in range(ways):
        edge = outer - i * ring
        inside = edge > 0
        part = np.clip(edge / ring, 0, 1)
        roll = 0.42 + 0.72 * np.sin(np.clip(part / 0.62, 0, 1) * math.pi) ** 0.75       # 丸い柱
        roll = np.where(part > 0.62, 0.34 + 0.15 * step(1.0, 0.7, part), roll)            # 柱の間の、奥の溝
        color = (STONE if i % 2 else np.array((168, 104, 84), float)) * (1.02 - i * 0.075)
        stone = color * (roll * (1 + 0.05 * noise(shape, 30, 50 + i) + 0.04 * noise(shape, 4, 60 + i)))[..., None]
        joint = np.abs((np.where(y > 3.05, y, np.arctan2(3.05 - y, np.abs(x - center)) * 2.0) / 0.52) % 1 - 0.5) * 0.52
        stone *= (1 - 0.45 * step(0.014, 0.004, joint))[..., None]
        # 柱頭と台座
        cap = step(0.17, 0.15, np.abs(y - 3.12)) * (part < 0.8)
        leaves = 0.75 + 0.35 * np.sin(x * math.tau / 0.07 + np.sin(y * 40)) * np.sin((y - 3.0) * math.tau / 0.13)
        stone = mix(stone, STONE * (1.05 - i * 0.06) * (leaves * (0.65 + 0.5 * step(3.30, 3.0, y)))[..., None], cap * 0.9)
        foot = step(5.95, 6.0, y)
        stone = mix(stone, STONE * (0.82 - i * 0.06), foot * 0.8 * np.ones(shape))
        picture = np.where(inside[..., None], stone, picture)
    # 扉の上の半円（ティンパヌム）。真ん中に星と、左右の彫りの弧
    door = outer - ways * ring
    top = (door > 0) & (y < 3.30)
    cx, cy = x - center, y - 2.55
    r, angle = np.hypot(cx, cy), np.arctan2(cy, cx)
    rays = np.abs(((angle / math.tau * 8) % 1) - 0.5) * 2
    star = 0.30 - r * (1.45 - 0.9 * rays ** 1.5)
    arcs = np.sin(np.clip(r - 0.36, 0, 9) * math.tau / 0.16) * step(0.34, 0.40, r)
    beads = np.sin(angle * 34) * np.cos(np.clip(r - 0.36, 0, 9) * math.tau / 0.16) * step(0.34, 0.40, r)
    relief = step(0.0, 0.05, star) * 9 + arcs * 2.4 + beads * 1.6
    carved = STONE * 0.80 * (lit(relief, 0.55) * (1 + 0.04 * noise(shape, 5, 71)))[..., None]
    carved = mix(carved, (206, 168, 84), step(0.0, 0.02, star) * 0.65)
    carved *= np.clip(0.45 + 1.3 * door / 0.5, 0.4, 1)[..., None]
    picture = np.where(top[..., None], carved, picture)
    lintel = (door > 0) & (y >= 3.30) & (y < 3.52)
    beam = STONE * 0.86 * (lit(np.sin(x * math.tau / 0.16) * np.sin((y - 3.3) / 0.22 * math.pi) * 3.0, 0.5) * (1 + 0.04 * noise(shape, 5, 72)))[..., None]
    picture = np.where(lintel[..., None], beam, picture)
    # 2 枚の木の扉と、間の柱
    gate = (door > 0) & (y >= 3.52)
    u = np.abs(x - center)
    boards = (u - 0.10) / 0.135
    part = boards % 1
    n = np.floor(boards).astype(int) + (x > center) * 40
    tone = np.random.default_rng(8).normal(0, 1, 128)[n % 128]
    grain = noise(shape, (2.5, 170), 81) * 0.55 + noise(shape, (9, 420), 82) * 0.55
    wood = np.array((104, 58, 36), float) * (1 + 0.10 * tone + 0.13 * grain)[..., None]
    bump = np.sin(np.clip(part, 0, 1) * math.pi) ** 0.35 * 5
    wood *= (lit(bump, 0.7) * (0.45 + 0.55 * step(0.0, 0.07, np.minimum(part, 1 - part))))[..., None]
    # 鉄の帯と、くぎ、取っ手
    iron = np.zeros(shape)
    for level in (3.98, 4.86, 5.86):
        reach = 0.98 - np.abs(y - level) * 2.2
        strap = step(0.050, 0.044, np.abs(y - level)) * (u > 0.22)
        curl = step(0.018, 0.012, np.abs(np.hypot(u - 0.36, np.abs(y - level) - 0.115) - 0.085))
        iron = np.maximum(iron, np.maximum(strap, curl * (reach > 0)))
    ring_y = step(0.014, 0.008, np.abs(np.hypot(u - 0.24, y - 5.18) - 0.085))
    plate = step(0.045, 0.038, np.hypot(u - 0.24, y - 5.09))
    iron = np.maximum(iron, np.maximum(ring_y, plate))
    nails = step(0.022, 0.014, np.hypot((part - 0.5) * 0.135, np.min([np.abs(y - level) for level in (3.98, 4.86, 5.86)], axis=0)))
    metal = np.array((52, 50, 54), float) * (lit(soft(iron, 2.0) * 7 + nails * 4, 0.8) * (1 + 0.08 * noise(shape, 5, 83)))[..., None]
    shadow = np.clip(np.roll(soft(iron, 3), (5, 3), (0, 1)) - iron, 0, 1)
    wood = mix(wood * (1 - 0.6 * shadow)[..., None], metal, np.maximum(iron, nails * iron))
    wood *= np.clip(0.42 + 1.1 * (y - 3.52) / 0.5, 0.4, 1)[..., None] * np.clip(0.5 + 1.4 * door / 0.3, 0.5, 1)[..., None]
    post = u < 0.10
    column = STONE * 0.92 * (0.45 + 0.65 * np.sin(np.clip((u + 0.10) / 0.20, 0, 1) * math.pi) ** 0.7)[..., None]
    picture = np.where(gate[..., None], np.where(post[..., None], column, wood), picture)
    # 下の端の、はねた泥
    picture *= (1 - 0.35 * step(6.0, 6.4, y + 0.08 * noise(shape, 40, 90)))[..., None]
    save(picture, "xm_portal", (1024, 1024))


def clock():
    width, size = 2.4, (512, 512)
    x, y = sheet(width, width, size)
    shape = x.shape
    x, y = x - width / 2, y - width / 2
    r, angle = np.hypot(x, y), (np.arctan2(x, -y) / math.tau) % 1     # 0 が 12 時、右回り
    picture = frame(x + 10, y + 10, 1.06 - r, 21, 2, 0.05)
    for sx in (-1, 1):
        for sy in (-1, 1):
            leaf = np.max([0.085 - np.hypot(x - sx * 1.0 - 0.065 * math.cos(a), y - sy * 1.0 - 0.065 * math.sin(a)) for a in np.arange(3) * math.tau / 3 + math.atan2(-sy, -sx)], axis=0)
            picture *= np.where(leaf > 0, 0.5, 1.0)[..., None]
    face = step(1.05, 1.04, r)
    dial = np.array((255, 236, 196), float) * (0.97 + 0.02 * noise(shape, 60, 22))[..., None]
    ink = np.zeros(shape)
    ink = np.maximum(ink, step(0.014, 0.008, np.abs(r - 0.99)))
    ink = np.maximum(ink, step(0.012, 0.007, np.abs(r - 0.90)))
    ink = np.maximum(ink, step(0.010, 0.006, np.abs(r - 0.60)))
    minute = np.abs(angle * 60 - np.round(angle * 60)) / 60 * math.tau * r
    ink = np.maximum(ink, step(0.012, 0.007, minute) * (r > 0.905) * (r < 0.985))
    # ローマ数字。線の並びで書く
    numerals = ["XII", "I", "II", "III", "IIII", "V", "VI", "VII", "VIII", "IX", "X", "XI"]
    wides = {"I": 0.055, "V": 0.105, "X": 0.105}
    for hour, text in enumerate(numerals):
        a = hour / 12 * math.tau
        up = x * math.sin(a) - y * math.cos(a) - 0.75                 # 外向き
        side = x * math.cos(a) + y * math.sin(a)
        total = sum(wides[c] for c in text)
        at = -total / 2
        inside = step(0.115, 0.108, np.abs(up))
        for c in text:
            u = side - at - wides[c] / 2
            v = up / 0.115
            if c == "I":
                mark = step(0.016, 0.010, np.abs(u))
            elif c == "V":
                mark = np.maximum(step(0.017, 0.010, np.abs(u + 0.020 * (v + 1))), step(0.011, 0.005, np.abs(u - 0.020 * (v + 1))))
            else:
                mark = np.maximum(step(0.017, 0.010, np.abs(u + 0.034 * v)), step(0.011, 0.005, np.abs(u - 0.034 * v)))
            ink = np.maximum(ink, mark * inside * (np.abs(u) < wides[c] / 2 + 0.01))
            at += wides[c]
        ink = np.maximum(ink, step(0.010, 0.005, np.abs(np.abs(up) - 0.112)) * (np.abs(side) < total / 2 - 0.004))
    # 針（4 時 47 分。日の沈むころ）
    for turn, long, wide in (((4 + 47 / 60) / 12, 0.56, 0.042), (47 / 60, 0.88, 0.028)):
        a = turn * math.tau
        up, side = x * math.sin(a) - y * math.cos(a), x * math.cos(a) + y * math.sin(a)
        half = wide * np.clip(1.15 - 0.75 * up / long, 0, 1.15)
        hand = step(0.004, -0.004, np.abs(side) - half) * (up > -0.18) * (up < long)
        bulb = step(0.004, -0.004, np.hypot(side, up - long * 0.72) - wide * 1.7)
        ink = np.maximum(ink, np.maximum(hand, bulb))
    ink = np.maximum(ink, step(0.065, 0.058, r))
    dial = mix(dial, (22, 18, 20), ink)
    picture = mix(picture, dial, face)
    save(picture, "xm_clock", size, "png")
    save_glow(face * (1 - ink), "xm_clock", (256, 256))


# ---- 家の窓 ----
# 灯りのともる窓のガラスの範囲（画素）と、桟の太さの中の位置、桟の色、飾りの種類
DARK, BROWN, BLACK = (70, 70, 68), (84, 52, 40), (60, 42, 34)
WINDOWS = {
    "xm_facade_a": [((171, 123, 341, 357), 3, DARK, "arch"), ((683, 123, 853, 357), 3, DARK, "star")],
    "xm_facade_b": [((171, 635, 341, 869), 3, BROWN, "arch")],
    "xm_facade_c": [((683, 626, 853, 859), 3, DARK, "star")],
    "xm_rathaus": [((168, 88, 344, 376), 4, BLACK, "arch"), ((680, 600, 856, 888), 4, BLACK, "star")],
}


# 灯りのともる部屋。天井の灯り、束ねたカーテン、窓辺の飾り（ろうそくのアーチか、光る紙の星）
def room(size, rows, frame_, kind, seed):
    w, h = size[0] / 160, size[1] / 160
    s = Sheet(w, h, (size[0] * 2, size[1] * 2), seed=seed)
    at, x, y = s.view(0, 0, w, h)
    lamp = np.exp(-(((x - w * 0.56) / 0.42) ** 2 + ((y - 0.24) / 0.55) ** 2))
    s.picture = mix(np.array((150, 88, 44), float), np.array((255, 206, 128), float), np.clip(0.16 + 0.9 * lamp, 0, 1)) * (1 + 0.03 * noise(x.shape, 60, seed))[..., None]
    s.picture *= (1 - 0.25 * step(h * 0.72, h * 0.74, y))[..., None]                        # 腰の板壁
    if kind == "arch":                                                                      # 壁の絵
        s.rect(w * 0.20, 0.42, w * 0.40, 0.70, (96, 62, 40), drop=0.012)
        s.rect(w * 0.225, 0.445, w * 0.375, 0.675, (176, 160, 118), shadow=0)
    s.line([(w * 0.56, 0), (w * 0.56, 0.16)], 0.010, (60, 44, 34), shadow=0)
    s.shape([(w * 0.56 - 0.05, 0.15), (w * 0.56 + 0.05, 0.15), (w * 0.56 + 0.13, 0.26), (w * 0.56 - 0.13, 0.26)], (255, 226, 160), shadow=0)
    s.disc(w * 0.56, 0.275, 0.035, (255, 252, 236), shadow=0, edge=0.01)
    for side in (-1, 1):                                                                    # カーテン
        def cloth(px, py, side=side):
            fall = np.clip(py / (h * 0.68), 0, 1)
            wide = np.where(py < h * 0.68, 0.30 - 0.17 * fall ** 1.6, 0.13 + 0.05 * (py - h * 0.68) / 0.3)
            return wide - (px if side < 0 else w - px)

        def folds(px, py, side=side):
            u = (px if side < 0 else w - px) / np.clip(0.30 - 0.17 * np.clip(py / (h * 0.68), 0, 1) ** 1.6, 0.13, 1)
            return np.array((232, 206, 160), float) * (0.66 + 0.34 * np.sin(u * 17) ** 2)[..., None] * (1.05 - 0.30 * py / h)[..., None]
        s.dab((0, 0, w, h), cloth, folds, shadow=0.3, drop=0.02)
    if kind == "arch":
        candle_arch(s, w / 2, h - 0.02, w * 0.80)
    else:
        paper_star(s, w * 0.5, 0.56, 0.23, (255, 196, 96), 9)
        s.line([(w * 0.5, 0), (w * 0.5, 0.36)], 0.006, (70, 50, 36), shadow=0)
        for i, color in enumerate(((172, 30, 38), (226, 214, 190), (172, 30, 38), (226, 214, 190))):
            cx, top = w * (0.34 + 0.107 * i), h - 0.10 - 0.035 * (i + 1) % 0.09
            s.rect(cx - 0.024, top, cx + 0.024, h, color, bulge=0.4, drop=0.006)
            s.disc(cx, top - 0.022, 0.014, (255, 244, 196), shadow=0, edge=0.006)
    # 桟と、上の影
    for i in range(1, rows):
        s.rect(-0.1, h * i / rows - 0.019, w + 0.1, h * i / rows + 0.019, frame_, shadow=0.25, drop=0.008)
    s.rect(w / 2 - 0.019, -0.1, w / 2 + 0.019, h + 0.1, frame_, shadow=0.25, drop=0.008)
    s.picture *= (0.55 + 0.45 * step(0, 0.05, np.minimum(np.minimum(x, w - x), y)))[..., None]
    return Image.fromarray(np.clip(s.picture, 0, 255).astype(np.uint8)).resize(size, Image.LANCZOS)


def facades():
    for n, (name, windows) in enumerate(WINDOWS.items()):
        path = os.path.join(HERE, name + ".png")
        image = Image.open(path).convert("RGB")
        for i, ((x0, y0, x1, y1), rows, color, kind) in enumerate(windows):
            image.paste(room((x1 - x0, y1 - y0), rows, color, kind, 60 + n * 3 + i), (x0, y0))
        image.save(path, optimize=True)
        print(name, image.size)


# 絵と、光る所の絵から、同じ範囲を切り出す
def cut(name, box):
    picture = Image.open(os.path.join(HERE, name + ".png")).convert("RGB")
    glow = Image.open(os.path.join(HERE, name + ".glow.png")).convert("L").resize(picture.size, Image.NEAREST)
    return picture.crop(box), glow.crop(box)


def dormer():
    picture, glow = cut("xm_facade_a", (138, 90, 374, 384))
    picture.resize((256, 256), Image.LANCZOS).save(os.path.join(HERE, "xm_dormer.png"), optimize=True)
    glow.resize((64, 64), Image.BOX).save(os.path.join(HERE, "xm_dormer.glow.png"), optimize=True)
    print("xm_dormer")


# 三角の妻壁。梁と筋かいを、斜面と階に合わせて組む
def gable():
    width, height, size = 14.0, 7.0, (2048, 1024)
    x, y = sheet(width, height, size)
    shape = x.shape
    near = lambda ax, ay, bx, by: np.hypot(x - ax - (bx - ax) * (t := np.clip(((x - ax) * (bx - ax) + (y - ay) * (by - ay)) / ((bx - ax) ** 2 + (by - ay) ** 2), 0, 1)), y - ay - (by - ay) * t)
    far = np.full(shape, 9.0)

    def beam(ax, ay, bx, by, wide):
        nonlocal far
        far = np.minimum(far, near(ax, ay, bx, by) - wide / 2)
    slope = lambda level: level * (width / 2) / height            # 高さ level での、三角の幅の半分
    floors = (1.75, 4.35, 6.90)
    for level in floors:
        beam(0, level, width, level, 0.24)
    beam(0, height, width / 2, 0, 0.44)
    beam(width / 2, 0, width, height, 0.44)
    middle = width / 2
    spots = {4.35: (-0.95, 0.95), 6.90: (-3.6, -1.2, 1.2, 3.6)}
    for low, high in zip(floors[1:], floors):
        reach = slope(low)
        posts = sorted({round(c + d, 2) for c in spots[low] for d in (-0.72, 0.72)})
        for post in posts:
            beam(middle + post, high, middle + post, low, 0.17)
        for side in (-1, 1):
            end = max(posts) + 0.0
            beam(middle + side * end, low, middle + side * min(end + 1.15, reach), high if reach - end > 1.4 else (low + high) / 2, 0.16)      # 筋かい
            if low > 6:
                beam(middle + side * (end + 1.3), low, middle + side * (end + 1.3), high, 0.16)
        beam(middle - reach, low - 0.62, middle + reach, low - 0.62, 0.13)
        beam(middle - reach, high + 0.42, middle + reach, high + 0.42, 0.13)
    beam(middle, 0, middle, 1.75, 0.18)
    beam(middle - 0.8, 1.75, middle, 0.9, 0.14)
    beam(middle + 0.8, 1.75, middle, 0.9, 0.14)
    plaster = np.array((216, 209, 194), float) * (1 + 0.035 * noise(shape, 60, 5) + 0.02 * noise(shape, 3, 6))[..., None]
    plaster = mix(plaster, (150, 138, 112), 0.55 * step(0.16, 0.0, far))
    plaster = mix(plaster, (128, 84, 74), np.clip(noise(shape, (9, 200), 7) - 1.0, 0, 1) * 0.16)
    wood = np.array((86, 32, 30), float) * (1 + 0.13 * noise(shape, (150, 5), 8) + 0.08 * noise(shape, 24, 9))[..., None]
    height_map = step(0.012, -0.03, far) * 5
    picture = mix(plaster, wood, step(0.006, -0.006, far)) * lit(height_map, 0.8, 5)[..., None]
    picture *= (1 - 0.35 * step(0.40, 0.0, np.abs(x - middle) * 0 + (y * (width / 2) / height - np.abs(x - middle)) * 0.7 - 0.30))[..., None]     # 屋根の軒の影
    picture = np.asarray(Image.fromarray(np.clip(picture, 0, 255).astype(np.uint8)).resize(size, Image.LANCZOS))
    image, glow = Image.fromarray(picture), Image.new("L", size)
    k = size[0] / width
    panes = [cut("xm_facade_c", (672, 614, 864, 869)), cut("xm_facade_c", (160, 102, 352, 357))]
    for n, (cx, low) in enumerate([(c, low) for low in floors[1:] for c in spots[low]]):
        pane, shine = panes[0 if n in (0, 2, 3, 5) else 1]
        w, h = int(1.20 * k), int(1.52 * k)
        at = (int((middle + cx) * k - w / 2), int((low - 0.68) * k - h))
        image.paste(pane.resize((w, h), Image.LANCZOS), at)
        glow.paste(shine.resize((w, h), Image.BOX), at)
    image.save(os.path.join(HERE, "xm_gable.png"), optimize=True)
    glow.resize((256, 128), Image.BOX).save(os.path.join(HERE, "xm_gable.glow.png"), optimize=True)
    print("xm_gable", image.size)


def belfry():
    width, height, size = 2.2, 5.0, (256, 512)
    x, y = sheet(width, height, size)
    shape = x.shape
    opening = arch(x, y, 1.1, 0.72, 1.75, 4.72)
    picture = frame(x, y, opening, 33)
    part = (y / 0.17) % 1
    slat = np.array((74, 66, 62), float) * (0.35 + 0.85 * part ** 1.3)[..., None] * (1 + 0.08 * noise(shape, 12, 34))[..., None]
    slat = mix(slat, (206, 214, 226), step(0.80, 0.9, part) * 0.5)                          # 羽板の先の雪
    slat *= np.clip(0.35 + opening / 0.2, 0.35, 1)[..., None]
    middle = step(0.055, 0.045, np.abs(x - 1.1))
    slat = mix(slat, STONE * 0.85, middle)
    save(mix(picture, slat, step(-0.006, 0.006, opening)), "xm_belfry", size)


if __name__ == "__main__":
    drawings = {"xm_sandstone": sandstone, "xm_roof_tile": roof_tile, "xm_copper": copper, "xm_lancet": lancet, "xm_rose": rose, "xm_portal": portal, "xm_clock": clock,
                "xm_facade": facades, "xm_dormer": dormer, "xm_gable": gable, "xm_belfry": belfry}
    for name in sys.argv[1:] or drawings:
        drawings[name]()
