#!/usr/bin/env python3
# HILLS（汐見台ヒルズ）のガラスの壁、窓、となりのビル、店先、葉の絵。リポジトリ直下で実行する
#   python3 crates/tools/textures/midtown.py [名前…]
#   hl_leaf.jpg            木と生け垣の葉。1 枚が 2 m
#   hl_tower.jpg           高層棟のガラスの壁。1 枚が 33.6 m（8 階分）
#   hl_curtain.jpg         低層部の 2 階のガラスの壁。1 枚が 14.4×7.2 m。縦の桟は 1.8 m おき
#   hl_window.jpg          事務室の中から見た窓。1 枚が 14.4×3.6 m。hl_window.glow.png は、空の明るい所
#   hl_window_lobby.jpg    ロビーの中から見た、高いガラスの壁。1 枚が 14.4×7.2 m。.glow.png も同じ
#   hl_neighbor_a〜c.jpg   となりと向かいのビル。1 枚が 16×8 m
#   hl_neighbor_base.jpg   その 1 階の店。1 枚が 14.4×3.6 m。.glow.png は、店の灯り
#   hl_glass.jpg           手すりのすりガラス。1 枚が 2 m
#   hl_sign_name.jpg       石の壁に付いた、建物の名前の切り文字。7.2×0.8 m
import math
import os
import random
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFont

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from brush import HERE, Sheet, lit, mix, noise, save, save_glow, soft, step


# 点の場所（m）の表。x は右、y は上が正で、絵の下の端が base（m）。マップでは、高さを絵の高さで割った余りの所に貼られる
def world(size, width, height, base=0.0):
    wide, tall = size
    ys, xs = np.mgrid[0:tall, 0:wide]
    y = (tall - ys - 0.5) / tall * height
    return (xs + 0.5) / wide * width, base + (y - base) % height


# 棒。中心からの距離が half より近い所
def bar(far, half, edge):
    return step(half + edge, half - edge, np.abs(far))


# 一番近い、pitch の倍数 + shift の所からのずれ
def beside(v, pitch, shift=0.0):
    return v - shift - np.round((v - shift) / pitch) * pitch


# ---- 葉 ----
def leaf():
    side, metre = 2048, 1024
    rng = np.random.default_rng(3)
    picture = np.zeros((side, side, 3)) + np.array((10, 16, 8), float)
    height = np.zeros((side, side))
    count = 5200
    for i in range(count):
        depth = i / count                                       # 0 が奥、1 が手前
        long = metre * rng.uniform(0.075, 0.115) * (0.85 + 0.25 * depth)
        wide = long * rng.uniform(0.24, 0.32)
        cx, cy = rng.uniform(0, side, 2)
        angle = rng.normal(math.pi / 2, 0.95)                   # 先は、だいたい下を向く
        reach = int(long / 2 + 10)
        ys, xs = np.mgrid[-reach:reach + 1, -reach:reach + 1]
        rows, columns = (ys + int(cy)) % side, (xs + int(cx)) % side
        c, s = math.cos(angle), math.sin(angle)
        u, v = (xs * c + ys * s) / (long / 2), (-xs * s + ys * c)
        bend = rng.uniform(-0.12, 0.12) * long
        v = v - bend * (1 - u * u)
        shape = wide * np.clip(1 - np.abs(u) ** 1.7, 0, 1) ** 0.75 * (1 - 0.28 * u)
        cover = step(-1.0, 1.0, shape - np.abs(v)) * (np.abs(u) < 1)
        # 下の葉に落ちる影
        shadow = step(-7, 5, wide * np.clip(1 - np.abs(np.clip(u, -1, 1)) ** 1.7, 0, 1) ** 0.75 - np.abs(v) + 2)
        rolled = np.roll(np.roll(shadow, 6, 0), 3, 1) * (np.abs(u) < 1.15)
        picture[rows, columns] *= (1 - 0.42 * rolled)[..., None]
        # 半分ずつ、真ん中の筋で折れている
        tilt, fold = rng.normal(0, 0.16), rng.uniform(0.05, 0.2) * (1 if s * 0.3 + c * 0.5 > 0 else -1)
        light = 0.30 + 0.72 * depth ** 1.5
        light = light * (1 + tilt + np.where(v > 0, fold, -fold) + 0.10 * u)
        young = rng.uniform(0, 1) ** 2.2
        tone = mix(np.array((74, 112, 46), float), np.array((142, 164, 74), float), young * (0.35 + 0.65 * depth))
        tone = mix(tone, np.array((58, 92, 58), float), rng.uniform(0, 0.5))
        color = tone * light[..., None]
        vein = bar(v, 1.1, 1.0) * (np.abs(u) < 0.92)
        color = mix(color, tone * light[..., None] * 1.25 + 12, vein * 0.6)
        side_vein = bar(beside(u * long / 2 + np.abs(v) * 0.9, 13), 0.7, 1.2) * step(2, 5, np.abs(v))
        color = color * (1 + 0.10 * side_vein)[..., None]
        gleam = np.clip(rng.normal(0.0, 0.3), 0, 0.5) * np.exp(-((u + 0.2) ** 2 * 5 + (v / wide - 0.4) ** 2 * 9)) * depth
        color = mix(color, (206, 220, 196), gleam)
        picture[rows, columns] = mix(picture[rows, columns], color, cover)
        height[rows, columns] = np.where(cover > 0.5, depth * 60, height[rows, columns])
    # 奥まった所は暗い
    deep = np.clip((soft(height, 26) - height) / 40, 0, 1)
    picture *= (1 - 0.45 * deep)[..., None]
    picture *= (1 + 0.10 * noise((side, side), 420, 8))[..., None]
    # この上に枝先（twigs.py）が並ぶので、その奥に見える分だけ暗く、くすませる
    picture = mix(picture, picture.mean(2, keepdims=True) * np.array((1.0, 1.08, 0.86)), 0.18) * 0.66
    save(picture, "hl_leaf", (1024, 1024))


# ---- 空と街の映り込み ----
# 雲の浮かぶ空。横は端がつながる。cover は雲の多さ
def clouds(shape, scale, seed, cover=0.1):
    puffs = 0.72 * noise(shape, (scale * 1.5, scale * 0.8), seed) + 0.36 * noise(shape, (scale * 0.55, scale * 0.34), seed + 1) + 0.18 * noise(shape, scale * 0.18, seed + 2) + 0.08 * noise(shape, scale * 0.07, seed + 3)
    dense = step(-0.15, 0.95, puffs + cover)
    under = np.roll(puffs, -int(scale * 0.10), 0) - puffs                 # 下側は、少し灰色
    return dense, np.clip(0.93 + 0.16 * under, 0.74, 1.06)


# 板ごとに、少しずつ違う向きから映す
def broken(field, cell, amount, seed):
    rows, columns = np.indices(field.shape[:2])
    rng = np.random.default_rng(seed)
    dx, dy = (rng.integers(-amount, amount + 1, 4096) for _ in range(2))
    pick = cell % 4096
    return field[(rows + dy[pick]) % field.shape[0], (columns + dx[pick]) % field.shape[1]]


def tower():
    size, width = (2048, 2048), 33.6
    x, y = world(size, width, width)
    shape, edge = x.shape, width / 2048 * 0.7
    panel, floor = np.floor(x / 1.4).astype(int), np.floor(y / 4.2).astype(int)
    up = y - floor * 4.2
    cell = panel + floor * 53
    rng = np.random.default_rng(11)
    dense, light = clouds(shape, 620, 21, 0.05)
    sky = mix(np.array((66, 104, 146), float), np.array((104, 142, 178), float), 0.5 + 0.5 * np.sin((y / width + 0.1) * math.tau))
    sky = mix(sky, np.array((206, 216, 224), float) * light[..., None], dense * 0.80)
    glass = broken(sky, cell, 9, 5)
    # 中の様子。ブラインドと、天井の灯り
    drop = np.where(rng.random(4096) < 0.30, rng.uniform(0.2, 2.6, 4096), 0.0)
    drop = drop[(panel // 3 + floor * 31) % 4096]
    blind = step(-edge, edge, up - (3.75 - drop)) * (drop > 0)
    glass = mix(glass, np.array((176, 184, 186), float) * (0.94 + 0.06 * np.sin(up * math.tau / 0.09))[..., None], blind * 0.42)
    lamps = bar(up - 3.45, 0.05, edge) * bar(beside(x, 1.4, 0.7), 0.42, edge) * (rng.random(4096) < 0.55)[(panel // 4 + floor * 17) % 4096]
    glass = mix(glass, (240, 240, 226), lamps * 0.34)
    # 床の高さの、中の見えない板
    solid = np.maximum(step(0.95 + edge, 0.95 - edge, up), step(3.78 - edge, 3.78 + edge, up))
    glass = mix(glass, glass * 0.58 + np.array((26, 34, 42), float), solid * 0.85)
    picture = glass * (1 + 0.045 * rng.normal(0, 1, 4096)[cell % 4096])[..., None]
    # 縦の桟は、右の側が影になる。横の桟は細い
    metal = np.array((168, 174, 178), float)
    far = beside(x, 1.4)
    picture *= (1 - 0.35 * bar(far - 0.07, 0.05, edge))[..., None]
    picture = mix(picture, metal * (0.80 + 0.30 * step(0.02, -0.02, far))[..., None], bar(far, 0.032, edge))
    for at in (0.0, 0.95, 3.78):
        far = beside(y, 4.2, at)
        picture = mix(picture, metal * 0.84, bar(far, 0.024, edge) * 0.9)
    picture *= (1 + 0.012 * noise(shape, 3, 31))[..., None]
    save(picture, "hl_tower")


# 向かいに並ぶビルの、ぼんやりした姿。top は空との境目の高さ（m）。返すのは、色と、ビルのある割合
def city(x, y, width, base, low, high, seed, haze, unit=(1.6, 4.4), window=(0.75, 0.95)):
    rng = np.random.default_rng(seed)
    color, there = np.zeros((*x.shape, 3)), np.zeros(x.shape)
    edge = 0.012
    at, tones = 0.0, [(150, 152, 150), (172, 164, 150), (128, 140, 152), (186, 184, 178), (140, 122, 110), (112, 126, 140)]
    walls = []
    while at < width - 0.8:
        wide = min(rng.uniform(*unit), width - at)
        walls.append((at, at + wide, base + rng.uniform(low, high), tones[rng.integers(len(tones))], rng.uniform(0.5, 1.0)))
        at += wide * rng.uniform(0.82, 1.0)
    for x0, x1, top, tone, k in sorted(walls, key=lambda w: -w[2]):
        inside = step(-edge, edge, np.minimum(x - x0, x1 - x)) * step(edge, -edge, y - top)
        sx, sy = window[0] * (0.7 + 0.6 * k), window[1] * (0.75 + 0.5 * k)
        panes = bar(beside(x - x0, sx, sx / 2), sx * 0.31, edge * 1.5) * bar(beside(top - y, sy, sy * 0.62), sy * 0.24, edge * 1.5)
        pick = np.random.default_rng(int(top * 977)).random(512)[(np.floor((x - x0) / sx).astype(int) * 7 + np.floor((top - y) / sy).astype(int) * 31) % 512]
        face = np.asarray(tone, float) * (0.86 + 0.14 * step(x0 + (x1 - x0) * 0.3 - 0.02, x0 + (x1 - x0) * 0.3 + 0.02, x))[..., None]
        face = mix(face, mix(np.array((62, 82, 104), float), np.array((150, 172, 190), float), pick), panes * 0.85)
        face = mix(face, np.asarray(haze, float), 0.38 + 0.22 * (1 - k))
        color, there = mix(color, face, inside), np.maximum(there, inside)
    return color, there


def curtain():
    size, width, height = (2048, 1024), 14.4, 7.2
    x, y = world(size, width, height, 2.0)                                # 使うのは 4.5〜8.6 m の所
    shape, edge = x.shape, width / 2048 * 0.7
    panel = np.floor(x / 1.8 + 0.5).astype(int) % 8
    upper = (y > 7.55).astype(int)
    cell = panel + upper * 8
    dense, light = clouds(shape, 760, 41, 0.15)
    up = np.clip((y - 4.5) / 4.1, 0, 1)
    sky = mix(np.array((160, 184, 202), float), np.array((74, 112, 156), float), up ** 0.8)
    sky = mix(sky, np.array((222, 228, 232), float) * light[..., None], dense * 0.85)
    # 向かいの町は、ゆがんだガラスに映るので、ぼやけた形だけにする
    town, there = city(x, y, width, 4.5, 0.6, 1.9, 7, (150, 168, 182), (2.6, 5.6), (1.3, 0.62))
    blur = soft(there, 11)
    town = np.stack([soft(town[..., k] * there, 11) for k in range(3)], -1) / np.maximum(blur, 0.02)[..., None]
    view = mix(sky, town, np.clip(blur, 0, 1) * 0.62)
    view = broken(view, cell, 14, 9)
    # 中は、少し暗い部屋が透けて見える。天井の灯りの列と、机の並び
    rng = np.random.default_rng(12)
    inside = np.array((52, 58, 62), float) * (0.7 + 0.5 * step(5.0, 7.4, y))[..., None]
    for row, tall in ((7.35, 0.05), (7.12, 0.035), (6.98, 0.025)):
        inside = mix(inside, (250, 248, 236), bar(y - row, tall, edge) * bar(beside(x, 1.8 * tall / 0.05, 0.3), 0.5 * tall / 0.05, edge * 2))
    view = view * 0.80 + inside * 0.34
    drop = np.array([0.0, 0.55, 0.55, 0.0, 1.25, 0.0, 0.0, 0.8])[panel]
    blind = step(-edge, edge, y - (7.55 - drop)) * step(edge, -edge, y - 7.55) * (drop > 0)
    view = mix(view, np.array((196, 200, 198), float) * (0.90 + 0.10 * np.sin(y * math.tau / 0.05))[..., None], blind * 0.5)
    view *= (1 + 0.03 * rng.normal(0, 1, 64)[cell])[..., None]
    # 下は、石の色の腰の板。上は庇の下で暗い
    metal = np.array((188, 192, 194), float) * (1 + 0.02 * noise(shape, (4, 300), 51))[..., None]
    waist = step(5.02 + edge, 5.02 - edge, y)
    view = mix(view, np.array((92, 104, 114), float) * (0.9 + 0.12 * up)[..., None], waist)
    head = step(8.28 - edge, 8.28 + edge, y)
    view = mix(view, metal * 0.86, head)
    view *= (1 - 0.40 * step(0.32, 0.0, 8.28 - y) * (1 - head))[..., None]
    for at, half in ((5.02, 0.035), (7.55, 0.028), (8.28, 0.03)):
        far = y - at
        view *= (1 - 0.4 * bar(far + half + 0.02, 0.03, edge * 2))[..., None]
        view = mix(view, metal * (0.84 + 0.22 * step(-half, half, far))[..., None], bar(far, half, edge))
    far = beside(x, 1.8, 0.9)
    view *= (1 - 0.35 * bar(far - 0.07, 0.05, edge * 2))[..., None]
    view = mix(view, metal * (0.78 + 0.26 * step(0.03, -0.03, far))[..., None], bar(far, 0.035, edge))
    save(view, "hl_curtain")


# ---- 中から見た窓 ----
def panorama(shape, x, y, horizon, seed, near):
    dense, light = clouds(shape, 620, seed, -0.05)
    up = np.clip((y - horizon) / 4.0, 0, 1)
    sky = mix(np.array((226, 236, 242), float), np.array((150, 192, 226), float), up ** 0.7)
    sky = mix(sky, np.array((250, 250, 248), float) * np.clip(light + 0.03, 0, 1)[..., None], dense * 0.7)
    glow = np.ones(shape) * (0.86 + 0.14 * up)
    for i, (low, high, unit, haze, amount) in enumerate(near):
        town, there = city(x, y, 14.4, horizon, low, high, seed + 10 + i, (206, 218, 226), unit, (0.32 * amount, 0.36 * amount))
        town = mix(town, np.array((206, 218, 226), float), haze)
        sky, glow = mix(sky, town, there), glow * (1 - there) + there * (0.30 + 0.45 * haze)
    return sky, glow


def frames(picture, glow, x, y, uprights, across, half, seed, tone=(206, 208, 206)):
    metal = np.asarray(tone, float) * (1 + 0.015 * noise(x.shape, (5, 260), seed))[..., None]
    edge = 14.4 / 2048 * 0.7
    for far, h, side in [(beside(x, 1.8, uprights), half, True)] + [(y - at, half * 0.8, False) for at in across]:
        cover = bar(far, h, edge)
        # 桟の厚みの側の面は、外の光を受けて明るい
        shade = 0.46 + 0.42 * step(h * 0.45, h * 0.55, np.abs(far)) if side else 0.46 + 0.50 * step(h * 0.2, h * 0.4, far)
        picture, glow = mix(picture, metal * shade[..., None], cover), glow * (1 - cover)
    return picture, glow


# 横に並ぶ羽根の日よけ。drop は、上の端 top からの長さ
def slats(picture, glow, y, top, drop, pitch=0.05):
    edge = 14.4 / 2048 * 0.7
    cover = step(-edge, edge, y - (top - drop)) * step(edge, -edge, y - top) * (drop > 0)
    part = ((top - y) / pitch) % 1
    light = 0.70 + 0.34 * np.sin(np.clip(part, 0, 1) * math.pi)
    tone = np.array((236, 234, 226), float) * light[..., None]
    foot = bar(y - (top - drop) - 0.018, 0.018, edge) * (drop > 0)
    picture = mix(picture, tone, cover)
    picture = mix(picture, (176, 176, 172), foot)
    return picture, glow * (1 - cover) + 0.34 * light * cover * (1 - foot)


def window():
    size, width, height = (2048, 512), 14.4, 3.6
    x, y = world(size, width, height, 5.0)                                # 使うのは 5.8〜7.65 m の所
    panel = np.floor(x / 1.8).astype(int) % 8
    picture, glow = panorama(x.shape, x, y, 5.72, 61, [(0.55, 1.35, (0.7, 1.7), 0.55, 0.5), (0.35, 0.95, (0.8, 2.2), 0.28, 0.7), (0.12, 0.42, (1.0, 2.6), 0.05, 0.9)])
    drop = np.array([0.42, 0.42, 0.95, 0.42, 0.30, 0.42, 0.42, 0.66])[panel]
    picture, glow = slats(picture, glow, y, 7.62, drop)
    picture, glow = frames(picture, glow, x, y, 0.0, (5.83, 7.63), 0.04, 71)
    save(picture, "hl_window")
    save_glow(glow, "hl_window", (512, 128))


# 横に並ぶ、丸い木の葉の塊。上からの光で、塊ごとに上が明るく、下と塊の間が暗い。色と、塊のある所を返す
def crowns(x, y, width, low, high, seed):
    rng = np.random.default_rng(seed)
    leaves = 0.45 * noise(x.shape, 11, seed + 1) + 0.55 * noise(x.shape, 5, seed + 2)
    high_at, light = np.full(x.shape, -9.0), np.zeros(x.shape)
    at = 0.0
    while at < width:
        r = rng.uniform(0.30, 0.52)
        middle = rng.uniform(low, high) - r * 0.4
        # 1 本の木は、小さな塊のかたまり
        for k in range(26):
            a, far = rng.uniform(0, math.tau), r * math.sqrt(rng.uniform(0, 1)) * 0.9
            cx, cy, own = at + math.cos(a) * far, middle + math.sin(a) * far * 0.8, r * rng.uniform(0.17, 0.36)
            dx, dy = (x - cx + width / 2) % width - width / 2, y - cy
            part = 1 - (dx * dx + dy * dy * 1.5) / own ** 2 + 0.42 * leaves
            front = part + 0.9 * rng.uniform(0, 1)
            # 塊の上と、木全体の上の方が明るい
            shine = 0.52 + 0.24 * np.clip(dy / own, -1, 1) + 0.10 * np.clip(dx / own, -1, 1) + 0.26 * (cy - middle) / r
            over = (part > 0) & (front > high_at)
            high_at, light = np.where(over, front, high_at), np.where(over, shine * (0.66 + 0.34 * np.clip(part * 1.6, 0, 1)), light)
        at += r * rng.uniform(1.1, 1.7)
    there = np.clip(soft((high_at > -9).astype(float), 0.8) + (y < low - 0.25), 0, 1)
    light = np.where(high_at > -9, light, 0.22) * (1 + 0.30 * leaves)
    return mix(np.array((38, 56, 34), float), np.array((132, 160, 84), float), np.clip(soft(light, 0.6), 0, 1.1)), there


def window_lobby():
    size, width, height = (2048, 1024), 14.4, 7.2
    x, y = world(size, width, height, 2.0)                                # 使うのは 2.8〜9.0 m の所
    picture, glow = panorama(x.shape, x, y, 2.6, 81, [(2.2, 4.6, (1.2, 2.8), 0.50, 0.9), (1.4, 3.2, (1.6, 3.8), 0.22, 1.2), (0.6, 1.7, (2.0, 4.6), 0.0, 1.5)])
    # 手前の並木。奥の列ほど、かすんで高い
    for row, (low, high, haze) in enumerate(((3.05, 3.40, 0.42), (2.80, 3.20, 0.20), (2.45, 2.95, 0.0))):
        green, trees = crowns(x, y, width, low, high, 91 + row * 10)
        picture = mix(picture, mix(green, (188, 206, 212), haze), trees)
        glow = glow * (1 - trees) + trees * (0.24 + 0.4 * haze)
    picture, glow = frames(picture, glow, x, y, 0.0, (2.84, 4.7, 6.75, 8.94), 0.05, 72, (176, 180, 182))
    save(picture, "hl_window_lobby")
    save_glow(glow, "hl_window_lobby", (512, 256))


# ---- 建物の名前 ----
def letters(shape, scale, lines):
    image = Image.new("L", (shape[1] * 3, shape[0] * 3))
    draw = ImageDraw.Draw(image)
    for text, tall, cx, cy, kern, weight in lines:
        face = ImageFont.truetype(f"/usr/share/fonts/opentype/noto/NotoSansCJK-{weight}.ttc", int(tall * 1.14 * scale[1] * 3))
        widths = [face.getlength(c) + kern * scale[0] * 3 for c in text]
        at, base = cx * scale[0] * 3 - (sum(widths) - kern * scale[0] * 3) / 2, cy * scale[1] * 3
        for c, wide in zip(text, widths):
            draw.text((at, base), c, fill=255, font=face, anchor="lm")
            at += wide
    return np.asarray(image.resize((shape[1], shape[0]), Image.BOX), float) / 255


def nameplate():
    size, width, height, left, top = (2048, 256), 7.2, 0.8, -18.6, 4.15      # 左と上の端の、マップでの場所
    scale = (size[0] / width, size[1] / height)
    ys, xs = np.mgrid[0:size[1], 0:size[0]]
    # まわりの壁と同じ石（1 枚が 3.6 m）を、つながる位置で敷く
    stone = Image.open(os.path.join(HERE, "hl_stone.jpg")).convert("RGB")
    side = stone.width
    u = ((left + (xs + 0.5) / scale[0]) / 3.6 % 1 * side).astype(int) % side
    v = (-(top - (ys + 0.5) / scale[1]) / 3.6 % 1 * side).astype(int) % side
    picture = np.asarray(stone, float)[v, u]
    form = letters((size[1], size[0]), scale, [("汐見台ヒルズ", 0.40, 2.05, 0.385, 0.10, "Bold"), ("SHIOMIDAI HILLS", 0.20, 5.5, 0.40, 0.05, "Bold")])
    # 壁から浮いた、濃い青銅の文字。日は右上から当たる
    for down, across, blur, dark in ((13, -7, 3.0, 0.42), (7, -4, 1.4, 0.40)):
        shadow = np.roll(np.roll(soft(form, blur), down, 0), across, 1)
        picture *= (1 - dark * np.clip(shadow, 0, 1))[..., None]
    metal = np.array((70, 60, 50), float) * (1 + 0.05 * noise(form.shape, (90, 2), 5) + 0.10 * (0.5 - ys / size[1]))[..., None]
    thick = soft(form, 1.0)
    edge = np.clip((thick - np.roll(np.roll(thick, 2, 0), -2, 1)), -1, 1)      # 右上のふちは光り、左下のふちは暗い
    metal = metal * (1 + np.clip(edge, -1, 0) * 0.5)[..., None] + np.clip(edge, 0, 1)[..., None] * np.array((120, 108, 92), float)
    save(mix(picture, metal, form), "hl_sign_name")


# ---- となりのビル ----
WIDE, TALL = 16.0, 8.0


# 窓のガラス。空と向かいの映り込みに、窓ごとに違うカーテンと灯り
def panes(shape, x, y, cell, seed, tone=(58, 78, 98), kinds=(0.35, 0.2)):
    rng = np.random.default_rng(seed)
    dense, light = clouds(shape, 520, seed, 0.0)
    view = mix(np.asarray(tone, float), np.array((150, 172, 192), float) * light[..., None], dense * 0.55 + 0.10)
    view = broken(view, cell, 40, seed + 1)
    pick = rng.random(4096)[cell % 4096]
    deep = rng.random(4096)[(cell + 77) % 4096]
    return view * (0.88 + 0.24 * deep)[..., None], pick, deep


def neighbor_a():
    size = (2048, 1024)
    x, y = world(size, WIDE, TALL)
    shape, edge = x.shape, WIDE / 2048 * 0.7
    stone = np.array((186, 180, 168), float) * (1 + 0.035 * noise(shape, (90, 30), 1) + 0.03 * noise(shape, 6, 2) + 0.025 * noise(shape, 2, 3))[..., None]
    slabs = np.floor(x / 1.6).astype(int) + np.floor(y / 1.0).astype(int) * 13
    stone *= (1 + 0.030 * np.random.default_rng(4).normal(0, 1, 512)[slabs % 512])[..., None]
    joint = np.maximum(bar(beside(x, 1.6), 0.006, edge), bar(beside(y, 1.0), 0.006, edge))
    stone = mix(stone, (112, 106, 98), joint * 0.75)
    pits = np.clip(noise(shape, (16, 4), 5) - 1.6, 0, 1)                   # トラバーチンの、横に並ぶ小さな穴
    stone = mix(stone, (128, 118, 104), pits * 0.5)
    # 窓。1.6 m おき、幅 0.86、下から 0.75〜3.15 m
    u, v = beside(x, 1.6, 0.8), y % 4.0
    column, floor = np.floor(x / 1.6).astype(int) % 10, np.floor(y / 4.0).astype(int) % 2
    cell = column + floor * 10
    hole = np.minimum(0.45 - np.abs(u), np.minimum(v - 0.72, 3.18 - v))
    under = step(0.0, -0.9, v - 0.72) * bar(u, 0.40, 0.06)                 # 窓台の下の、雨だれの跡
    stone *= (1 - 0.10 * under * np.clip(1 + 0.8 * noise(shape, (9, 240), 6), 0, 2) * step(-0.75, 0.0, v - 0.72) * (v < 0.72))[..., None]
    glass, pick, deep = panes(shape, x, y, cell, 20)
    curtain_ = np.where(pick < 0.42, 1.0, 0.0) * step(0.10, 0.16, np.abs(u)) * (0.5 + 0.5 * (pick < 0.2))
    glass = mix(glass, np.array((190, 188, 178), float) * (0.86 + 0.14 * np.sin(u * 95))[..., None], curtain_ * 0.45)
    shade_drop = np.where(deep > 0.62, (deep - 0.62) * 5.2, 0.0)
    glass = mix(glass, np.array((206, 202, 190), float), step(-edge, edge, v - (3.1 - shade_drop)) * (shade_drop > 0.05) * 0.55)
    # 奥まった窓。上と右の縁の影、下の縁の明るい窓台
    glass *= (1 - 0.55 * step(0.30, 0.02, 3.13 - v) - 0.30 * step(0.14, 0.02, 0.42 - u))[..., None]
    picture = mix(stone, (74, 72, 68), step(-edge, edge, hole))
    picture = mix(picture, np.array((92, 94, 94), float), step(-edge, edge, hole - 0.022))
    picture = mix(picture, glass, step(-edge, edge, hole - 0.065))
    far = np.minimum(np.abs(u), np.abs(v - 1.45))
    picture = mix(picture, (104, 106, 106), bar(far, 0.022, edge) * step(-edge, edge, hole - 0.05))
    sill = bar(u, 0.52, edge) * bar(v - 0.69, 0.045, edge)
    picture = mix(picture, np.array((206, 202, 192), float) * (0.72 + 0.32 * step(0.66, 0.70, v))[..., None], sill)
    band = bar(beside(y, 4.0), 0.09, edge)                                 # 階の境目の、出っ張った帯
    picture = mix(picture, np.array((198, 192, 180), float) * (0.70 + 0.36 * step(-0.05, 0.05, beside(y, 4.0)))[..., None], band)
    picture *= (1 - 0.30 * step(0.28, 0.0, -0.09 - beside(y, 4.0)) * (beside(y, 4.0) < -0.09))[..., None]
    save(picture, "hl_neighbor_a")


def neighbor_b():
    size = (2048, 1024)
    x, y = world(size, WIDE, TALL)
    shape, edge = x.shape, WIDE / 2048 * 0.7
    rng = np.random.default_rng(31)
    # 小さなれんが色のタイル。21×6 cm、段ごとに半分ずれる
    row = np.floor(y / 0.0625).astype(int)
    along = x / 0.2105 + (row % 2) * 0.5
    brick = (np.floor(along).astype(int) % 76) * 131 + row * 17
    palette = np.array([(142, 82, 62), (128, 70, 54), (154, 94, 70), (116, 64, 52), (136, 88, 70), (148, 78, 56)], float)
    tile = palette[rng.integers(6, size=4096)[brick % 4096]] * (1 + 0.07 * rng.normal(0, 1, 4096)[(brick + 5) % 4096])[..., None]
    tile *= (1 + 0.06 * noise(shape, 220, 32) + 0.03 * noise(shape, 2, 33))[..., None]
    joint = np.maximum(bar(beside(y, 0.0625), 0.0045, edge), bar(beside(along, 1.0) * 0.2105, 0.0045, edge))
    tile = mix(tile, (150, 132, 118), joint * 0.62)
    v = y % 4.0
    floor = np.floor(y / 4.0).astype(int) % 2
    column = np.floor(x / 2.0).astype(int) % 8
    cell = column + floor * 8
    u = beside(x, 2.0, 1.0)
    glass, pick, deep = panes(shape, x, y, cell, 40, (46, 60, 74))
    drop = np.where(pick < 0.5, 0.25 + pick * 1.6, 0.0)
    glass = mix(glass, np.array((184, 184, 176), float) * (0.88 + 0.12 * np.sin(v * math.tau / 0.06))[..., None], step(-edge, edge, v - (2.82 - drop)) * (drop > 0) * 0.5)
    lamps = bar(v - 2.62, 0.035, edge) * bar(u, 0.55, edge) * (deep > 0.55)
    glass = mix(glass, (252, 246, 224), lamps * 0.55)
    glass *= (1 - 0.6 * step(0.42, 0.02, 2.84 - v))[..., None]
    ribbon = np.minimum(v - 1.05, 2.90 - v)
    picture = mix(tile, (64, 54, 48), step(-edge, edge, ribbon))
    picture = mix(picture, glass, step(-edge, edge, np.minimum(ribbon - 0.055, 0.955 - np.abs(u))))
    picture = mix(picture, (82, 70, 62), bar(v - 1.62, 0.02, edge) * step(-edge, edge, ribbon - 0.05))
    # 窓の下の、明るい石の帯と、上のまぐさ
    for at, half, k in ((0.99, 0.07, 1.0), (2.955, 0.055, 0.86)):
        far = v - at
        tone = np.array((206, 190, 164), float) * k * (0.74 + 0.30 * step(-half, half * 0.2, far) + 0.02 * noise(shape, (30, 4), 34))[..., None]
        picture = mix(picture, tone, bar(far, half, edge))
        picture *= (1 - 0.34 * step(0.20, 0.0, at - half - v) * (v < at - half))[..., None]
    save(picture, "hl_neighbor_b")


def neighbor_c():
    size = (2048, 1024)
    x, y = world(size, WIDE, TALL)
    shape, edge = x.shape, WIDE / 2048 * 0.7
    rng = np.random.default_rng(51)
    sheet = np.floor(x / 2.0).astype(int) % 8 + np.floor(y / 1.0).astype(int) % 8 * 8
    wall = np.array((206, 208, 206), float) * (1 + 0.016 * rng.normal(0, 1, 512)[sheet])[..., None]
    wall *= (1 + 0.012 * noise(shape, 200, 52) + 0.008 * noise(shape, 2, 53) - 0.035 * np.clip(noise(shape, (8, 420), 54) - 0.7, 0, 2))[..., None]
    joint = np.maximum(bar(beside(x, 2.0), 0.010, edge), bar(beside(y, 1.0), 0.010, edge))
    wall = mix(wall, (128, 130, 130), joint * 0.8)
    v, u = y % 4.0, beside(x, 1.0, 0.5)
    cell = np.floor(x).astype(int) % 16 + np.floor(y / 4.0).astype(int) % 2 * 16
    glass, pick, deep = panes(shape, x, y, cell, 60, (54, 80, 108))
    group = rng.random(4096)[(np.floor(x / 4.0).astype(int) % 4 + np.floor(y / 4.0).astype(int) % 2 * 4 + 9) % 4096]
    drop = np.where(group < 0.6, 0.3 + group * 1.1, 0.0)
    glass = mix(glass, np.array((206, 208, 202), float) * (0.90 + 0.10 * np.sin(v * math.tau / 0.055))[..., None], step(-edge, edge, v - (2.78 - drop)) * (drop > 0) * 0.5)
    glass *= (1 - 0.5 * step(0.30, 0.02, 2.80 - v))[..., None]
    ribbon = np.minimum(v - 1.30, 2.84 - v)
    picture = mix(wall, (150, 154, 156), step(-edge, edge, ribbon + 0.02))
    picture = mix(picture, glass, step(-edge, edge, np.minimum(ribbon - 0.035, 0.474 - np.abs(u))))
    for at in (1.24, 2.90):                                                # 窓の上と下の、薄い金物
        far = v - at
        picture = mix(picture, np.array((190, 194, 196), float) * (0.74 + 0.34 * step(-0.03, 0.03, far))[..., None], bar(far, 0.045, edge))
        picture *= (1 - 0.30 * step(0.18, 0.0, at - 0.045 - v) * (v < at - 0.045))[..., None]
    save(picture, "hl_neighbor_c")


# ---- 手すりのすりガラス ----
def balustrade():
    side = 1024
    x, y = world((side, side), 2.0, 2.0)
    shape, edge = x.shape, 2.0 / side
    glass = mix(np.array((176, 194, 192), float), np.array((206, 218, 216), float), 0.5 + 0.5 * np.sin(y / 2.0 * math.tau))
    glass *= (1 + 0.020 * noise(shape, 260, 1) + 0.012 * noise(shape, (60, 500), 2) + 0.008 * noise(shape, 2, 3))[..., None]
    far = beside(x, 1.0)
    glass = mix(glass, (118, 156, 144), step(0.016, 0.004, np.abs(far)) * 0.85)
    glass = mix(glass, (56, 66, 66), bar(far, 0.0035, edge))
    shine = np.exp(-(((x * 0.8 + y * 0.6) % 1.0 - 0.42) / 0.10) ** 2) * 0.10 + np.exp(-(((x * 0.8 + y * 0.6) % 1.0 - 0.62) / 0.03) ** 2) * 0.07
    glass = mix(glass, (240, 246, 246), shine)
    save(glass, "hl_glass", (512, 512))


# ---- 1 階の店 ----
WARM = np.array((255, 226, 178), float)


# 奥の壁、床、天井のある、店の中。x0〜x1 の幅で、奥の壁は depth だけ縮んで見える
def interior(s, x0, x1, top, foot, wall, floor, ceiling, depth=0.17):
    w, h = x1 - x0, foot - top
    bx0, bx1, by0, by1 = x0 + w * depth, x1 - w * depth, top + h * depth * 0.9, foot - h * depth * 0.9
    s.shape([(x0, top), (x1, top), (bx1, by0), (bx0, by0)], ceiling, shadow=0, glow=0.55)
    s.shape([(x0, foot), (x1, foot), (bx1, by1), (bx0, by1)], floor, shadow=0, glow=0.35)
    side = [c * 0.80 for c in wall]
    s.shape([(x0, top), (bx0, by0), (bx0, by1), (x0, foot)], side, shadow=0, glow=0.38)
    s.shape([(x1, top), (bx1, by0), (bx1, by1), (x1, foot)], side, shadow=0, glow=0.38)
    s.rect(bx0, by0, bx1, by1, wall, shadow=0, glow=0.55)
    return bx0, by0, bx1, by1


def downlights(s, x0, x1, y, count, r=0.022):
    for i in range(count):
        cx = x0 + (x1 - x0) * (i + 0.5) / count
        s.disc(cx, y, r, (255, 250, 236), shadow=0, glow=1.0, edge=0.006)


def cafe(s, x0):
    b = interior(s, x0 + 0.05, x0 + 3.55, 0.75, 3.35, (150, 112, 78), (112, 82, 58), (92, 74, 60))
    rng = s.rng
    # 奥の、びんとカップの棚と、黒板
    for y in (1.42, 1.72, 2.02):
        s.rect(b[0] + 0.12, y, b[2] - 1.15, y + 0.03, (92, 62, 40), drop=0.03)
        x = b[0] + 0.16
        while x < b[2] - 1.22:
            tall, wide = rng.uniform(0.09, 0.20), rng.uniform(0.045, 0.075)
            tone = rng.choice([(228, 220, 204), (176, 92, 52), (72, 92, 76), (236, 236, 228), (120, 70, 44), (206, 168, 96)])
            s.rect(x, y - tall, x + wide, y, tone, bulge=0.5, shadow=0.4, drop=0.008, glow=0.55)
            x += wide + rng.uniform(0.012, 0.05)
    s.rect(b[2] - 1.05, 1.22, b[2] - 0.14, 2.10, (40, 42, 40), drop=0.03, glow=0.2)
    for i in range(7):
        s.rect(b[2] - 0.98, 1.36 + i * 0.095, b[2] - rng.uniform(0.30, 0.62), 1.372 + i * 0.095, (220, 216, 204), shadow=0, glow=0.5)
    # カウンターと、菓子の並ぶガラスの箱
    s.rect(x0 + 0.62, 2.30, x0 + 2.98, 3.12, lambda x, y: np.array((104, 68, 44), float) * (0.9 + 0.14 * np.sin(x * 52))[..., None], drop=0.05, glow=0.42)
    s.rect(x0 + 0.56, 2.25, x0 + 3.04, 2.31, (222, 214, 200), drop=0.03, glow=0.7)
    s.rect(x0 + 0.78, 2.40, x0 + 1.95, 2.86, (255, 238, 204), shadow=0.3, glow=0.95)
    for row in (2.60, 2.82):
        s.rect(x0 + 0.78, row, x0 + 1.95, row + 0.02, (200, 190, 170), shadow=0, glow=0.7)
        for i in range(9):
            cx = x0 + 0.85 + i * 0.125
            s.disc(cx, row - 0.035, 0.042, rng.choice([(196, 132, 66), (120, 64, 40), (232, 190, 130), (180, 60, 56), (244, 226, 196)]), shadow=0.35, drop=0.006, glow=0.7)
    s.rect(x0 + 2.18, 1.92, x0 + 2.72, 2.25, (150, 152, 152), round_=0.02, drop=0.02, glow=0.5)      # エスプレッソの機械
    for i in range(3):
        s.rect(x0 + 2.25 + i * 0.16, 2.06, x0 + 2.33 + i * 0.16, 2.12, (40, 40, 42), shadow=0, glow=0.2)
    # つり下げた灯り
    for i in range(4):
        cx = x0 + 0.72 + i * 0.73
        s.line([(cx, 0.75), (cx, 1.28)], 0.012, (30, 28, 26), shadow=0, glow=0.1)
        s.shape([(cx - 0.05, 1.26), (cx + 0.05, 1.26), (cx + 0.15, 1.42), (cx - 0.15, 1.42)], (56, 78, 70), shadow=0, glow=0.35)
        s.disc(cx, 1.43, 0.055, (255, 248, 224), shadow=0, glow=1.0, edge=0.02)
    # 窓ぎわの、高い机と丸い椅子
    for cx in (0.42, 1.05, 2.45, 3.05):
        s.rect(x0 + cx - 0.02, 2.80, x0 + cx + 0.02, 3.33, (44, 40, 38), shadow=0.3, glow=0.12)
        s.dab((x0 + cx - 0.18, 2.74, x0 + cx + 0.18, 2.82), lambda x, y, cx=x0 + cx: 1 - np.hypot((x - cx) / 0.18, (y - 2.78) / 0.04), (128, 88, 56), shadow=0.3, glow=0.25, edge=0.05)


def boutique(s, x0):
    b = interior(s, x0 + 0.05, x0 + 3.55, 0.75, 3.35, (216, 208, 196), (188, 176, 160), (196, 190, 182))
    rng = s.rng
    downlights(s, x0 + 0.35, x0 + 3.25, 0.90, 7)
    # 奥の壁の、服の掛かる棒
    for y, a, z in ((1.52, b[0] + 0.10, b[0] + 0.98), (1.52, b[2] - 0.98, b[2] - 0.10)):
        s.line([(a, y), (z, y)], 0.02, (70, 66, 62), glow=0.2)
        x = a + 0.05
        while x < z - 0.05:
            wide = rng.uniform(0.055, 0.10)
            tone = rng.choice([(52, 62, 84), (196, 180, 156), (142, 66, 60), (236, 230, 220), (90, 104, 92), (40, 40, 44), (182, 144, 98)])
            long = rng.uniform(0.62, 0.95)
            s.rect(x, y + 0.03, x + wide, y + long, lambda px, py, t=tone, c=x: np.asarray(t, float) * (0.80 + 0.24 * np.sin((px - c) * 90))[..., None], shadow=0.35, drop=0.012, glow=0.42)
            x += wide * 0.86
    s.rect(b[0] + 1.12, 1.12, b[2] - 1.12, 1.98, (92, 78, 70), drop=0.02, glow=0.3)                 # 鏡
    s.rect(b[0] + 1.15, 1.15, b[2] - 1.15, 1.95, (222, 224, 222), shadow=0, glow=0.6)
    # 台の上のかばんと、手前の人形
    s.rect(x0 + 1.32, 2.62, x0 + 2.28, 3.02, (232, 226, 216), drop=0.04, glow=0.6)
    for cx, tone in ((1.50, (146, 88, 52)), (1.80, (44, 48, 60)), (2.10, (176, 48, 48))):
        s.line([(x0 + cx - 0.05, 2.44), (x0 + cx - 0.03, 2.35), (x0 + cx + 0.03, 2.35), (x0 + cx + 0.05, 2.44)], 0.012, tone, shadow=0, glow=0.4)
        s.rect(x0 + cx - 0.09, 2.43, x0 + cx + 0.09, 2.62, tone, round_=0.02, drop=0.012, glow=0.4)
    for cx, coat, skirt in ((0.62, (182, 152, 112), (56, 58, 66)), (2.98, (58, 74, 104), (206, 196, 180))):
        cx += x0
        s.rect(cx - 0.20, 3.20, cx + 0.20, 3.26, (180, 176, 170), drop=0.02, glow=0.4)
        s.rect(cx - 0.012, 2.55, cx + 0.012, 3.22, (150, 148, 144), shadow=0, glow=0.3)
        s.shape([(cx - 0.13, 2.18), (cx + 0.13, 2.18), (cx + 0.21, 2.86), (cx - 0.21, 2.86)], skirt, drop=0.02, glow=0.4)
        s.shape([(cx - 0.20, 1.58), (cx - 0.07, 1.50), (cx + 0.07, 1.50), (cx + 0.20, 1.58), (cx + 0.17, 2.34), (cx - 0.17, 2.34)], coat, drop=0.02, glow=0.45)
        for k in (-1, 1):                                                  # 袖
            s.shape([(cx + k * 0.20, 1.58), (cx + k * 0.25, 1.72), (cx + k * 0.23, 2.22), (cx + k * 0.16, 2.22)], [c * 0.86 for c in coat], shadow=0.2, glow=0.4)
        s.shape([(cx - 0.05, 1.51), (cx + 0.05, 1.51), (cx, 1.86)], (236, 232, 226), shadow=0, glow=0.5)
        s.rect(cx - 0.03, 1.40, cx + 0.03, 1.54, (222, 214, 204), shadow=0, glow=0.5)
        s.dab((cx - 0.085, 1.20, cx + 0.085, 1.44), lambda x, y, c=cx: (1 - np.hypot((x - c) / 0.082, (y - 1.32) / 0.115)) * 0.08, (226, 218, 208), shadow=0, glow=0.55)


def entrance(s, x0):
    b = interior(s, x0 + 0.05, x0 + 3.55, 0.55, 3.45, (172, 160, 144), (146, 138, 128), (206, 198, 184), 0.20)
    downlights(s, x0 + 0.45, x0 + 3.15, 0.74, 5, 0.03)
    # 奥の、木の羽目板と受付、観葉植物
    s.rect(b[0] + 0.02, b[1], b[2] - 0.02, b[3], lambda x, y: np.array((140, 98, 64), float) * (0.82 + 0.26 * np.sin(x * 70) ** 2)[..., None], shadow=0, glow=0.5)
    s.rect(b[0] + 0.62, 1.42, b[2] - 0.62, 1.62, (232, 226, 210), drop=0.02, glow=0.9)
    s.text((b[0] + b[2]) / 2, 1.52, "NAGISA BLDG.", 0.12, (70, 60, 50), SANS)
    s.rect(b[0] + 0.48, 2.36, b[2] - 0.48, 2.86, (214, 206, 194), drop=0.03, glow=0.6)
    s.rect(b[0] + 0.44, 2.32, b[2] - 0.44, 2.38, (90, 72, 58), drop=0.02, glow=0.4)
    for cx in (b[0] + 0.22, b[2] - 0.22):
        s.rect(cx - 0.10, 2.62, cx + 0.10, 2.92, (232, 230, 224), drop=0.02, glow=0.5)
        for i in range(15):
            a = -math.pi / 2 + s.rng.uniform(-1.1, 1.1)
            long = s.rng.uniform(0.25, 0.55)
            tip = (cx + math.cos(a) * long * 0.6, 2.62 + math.sin(a) * long)
            s.line([(cx, 2.62), tip], 0.035, s.rng.choice([(66, 104, 58), (90, 128, 70), (50, 84, 52)]), shadow=0.25, drop=0.008, glow=0.35)
    # 両開きの自動扉
    for k in (0, 1):
        a = x0 + 0.62 + k * 1.18
        for r in ((a, 0.98, a + 0.05, 3.45), (a + 1.13, 0.98, a + 1.18, 3.45), (a, 0.98, a + 1.18, 1.04), (a, 3.36, a + 1.18, 3.45)):
            s.rect(*r, (150, 152, 152), shadow=0.4, drop=0.012, glow=0.05)
        s.rect(a + 0.10, 2.05, a + 1.08, 2.075, (236, 238, 238), shadow=0, glow=0.5)
    for a in (x0 + 1.74, x0 + 1.86):
        s.rect(a - 0.012, 1.95, a + 0.012, 2.65, (206, 208, 208), shadow=0.4, drop=0.01, glow=0.2)


def books(s, x0):
    b = interior(s, x0 + 0.05, x0 + 3.55, 0.75, 3.35, (196, 172, 138), (150, 122, 92), (178, 164, 142))
    rng = s.rng
    downlights(s, x0 + 0.4, x0 + 3.2, 0.89, 6)

    def shelf(x, y0, y1, wide, rows, glow):
        s.rect(x, y0, x + wide, y1, (112, 78, 50), drop=0.03, glow=glow * 0.5)
        tall = (y1 - y0 - 0.04) / rows
        for i in range(rows):
            top, foot = y0 + 0.03 + i * tall, y0 + (i + 1) * tall
            s.rect(x + 0.03, top, x + wide - 0.03, foot, (66, 46, 32), shadow=0, glow=glow * 0.3)
            at = x + 0.035
            while at < x + wide - 0.06:
                w, h = rng.uniform(0.018, 0.042), tall * rng.uniform(0.66, 0.90)
                tone = rng.choice([(196, 60, 48), (232, 224, 206), (60, 92, 132), (224, 178, 76), (84, 122, 92), (64, 60, 70), (204, 128, 82), (150, 170, 182), (238, 238, 234)])
                s.rect(at, foot - h, at + w, foot, tone, shadow=0.3, drop=0.004, glow=glow)
                at += w + rng.uniform(0.0, 0.006)
    shelf(b[0] + 0.05, 1.18, 2.72, 0.72, 5, 0.5)
    shelf(b[0] + 0.84, 1.18, 2.72, 0.72, 5, 0.5)
    shelf(b[0] + 1.63, 1.18, 2.72, 0.68, 5, 0.5)
    # 手前の平積みの台と、花
    s.rect(x0 + 0.55, 2.72, x0 + 2.10, 3.18, (138, 98, 64), drop=0.05, glow=0.35)
    for i in range(7):
        a = x0 + 0.61 + i * 0.21
        tone = rng.choice([(236, 232, 220), (208, 74, 58), (70, 110, 150), (236, 196, 90), (110, 146, 110)])
        for k in range(4):
            s.rect(a, 2.66 - k * 0.028, a + 0.175, 2.69 - k * 0.028, [c * (0.8 + 0.06 * k) for c in tone], shadow=0.25, drop=0.004, glow=0.5)
        s.rect(a + 0.02, 2.36, a + 0.155, 2.56, tone, shadow=0.35, drop=0.01, glow=0.6)
    for cx in (2.48, 2.78, 3.08):
        cx += x0
        s.shape([(cx - 0.10, 2.86), (cx + 0.10, 2.86), (cx + 0.075, 3.22), (cx - 0.075, 3.22)], (150, 156, 156), drop=0.02, glow=0.3)
        for i in range(46):
            a, r = rng.uniform(0, math.tau), rng.uniform(0, 0.17)
            tone = rng.choice([(232, 96, 116), (246, 206, 92), (250, 236, 236), (208, 88, 168), (92, 132, 74), (78, 116, 66), (92, 132, 74)])
            s.disc(cx + math.cos(a) * r, 2.70 + math.sin(a) * r * 0.9, rng.uniform(0.022, 0.040), tone, shadow=0.3, drop=0.006, glow=0.5)


SANS = "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc"


def base():
    s = Sheet(14.4, 3.6, (2048, 512), (64, 64, 66), 5)
    for draw, x0 in ((cafe, 0.0), (boutique, 3.6), (entrance, 7.2), (books, 10.8)):
        draw(s, x0)
    x, y = s.view(0, 0, 14.4, 3.6)[1:]
    shape = x.shape
    s.picture *= (WARM / 255) ** 0.55
    # ガラスに映る空と、向かいの明るい広場
    dense, light = clouds(shape, 900, 77, 0.0)
    shine = 0.10 + 0.13 * dense + 0.10 * step(2.3, 1.0, y)
    s.picture = mix(s.picture, np.array((176, 196, 210), float) * light[..., None], shine)
    s.glow *= 1 - shine
    # 上の看板の帯と、柱、足元の石
    signs = (("COFFEE STAND  みなと珈琲", (34, 58, 50), (240, 230, 206)), ("atelier sion", (232, 228, 220), (52, 48, 46)), (None, (92, 90, 86), None), ("渚ブックス & flowers", (122, 48, 40), (246, 236, 214)))
    for i, (text, back, ink) in enumerate(signs):
        x0 = i * 3.6
        if text:
            s.rect(x0 + 0.05, 0.12, x0 + 3.55, 0.72, lambda px, py, c=back: np.asarray(c, float) * (1.05 - 0.10 * py / 0.7)[..., None], drop=0.05, glow=0.05)
            s.text(x0 + 1.8, 0.42, text, 0.26 if len(text) < 14 else 0.22, ink, SANS)
        else:
            s.rect(x0 + 0.05, 0.12, x0 + 3.55, 0.50, back, drop=0.05, glow=0.05)
    s.rect(0, 0, 14.4, 0.11, (150, 150, 146), drop=0.03, glow=0.0)
    for i in range(5):                                                      # 店の間の、石の柱
        cx = i * 3.6
        for c in (cx,) if 0 < i < 4 else ((0.0,) if i == 0 else (14.4,)):
            s.rect(c - 0.09, 0, c + 0.09, 3.6, lambda px, py: np.array((148, 144, 136), float) * (1 + 0.05 * np.sin(py * 7))[..., None], drop=0.03, glow=0.0)
    for i in (0, 1, 3):                                                    # ガラスの桟
        x0 = i * 3.6
        for cx in (1.2, 2.4):
            s.rect(x0 + cx - 0.022, 0.74, x0 + cx + 0.022, 3.34, (74, 74, 74), shadow=0.35, drop=0.012, glow=0.0)
        s.rect(x0 + 0.09, 3.32, x0 + 3.51, 3.37, (74, 74, 74), shadow=0.3, drop=0.012, glow=0.0)
    s.rect(0, 3.44, 14.4, 3.6, (96, 94, 92), drop=0.02, glow=0.0)
    s.finish("hl_neighbor_base", (512, 128), "jpg")


DRAW = {
    "leaf": leaf, "tower": tower, "curtain": curtain, "window": window, "window_lobby": window_lobby,
    "a": neighbor_a, "b": neighbor_b, "c": neighbor_c, "base": base, "glass": balustrade, "sign": nameplate,
}

for name in sys.argv[1:] or DRAW:
    DRAW[name]()
