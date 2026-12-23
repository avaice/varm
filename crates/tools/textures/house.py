#!/usr/bin/env python3
# HOUSE の模様（hs_*.png）をコードで描き、materials.json に書き足す。リポジトリ直下で実行する
#   python3 crates/tools/textures/house.py
# 資料の番号は crates/tools/maps/house-refs.md の # を指す。写真は使わない
import json
import math
import os

import numpy as np
from PIL import Image, ImageDraw, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
FONT = os.path.join(HERE, "../../../tools/fonts/NotoSansJP.ttf")
MATERIALS = {}
rng = np.random.default_rng(7)


# ---- 雑音（上下左右がつながる） ----
def noise(n, period, seed):
    g = np.random.default_rng(seed).random((period, period))
    t = np.arange(n) * period / n
    i = t.astype(int)
    f = t - i
    f = f * f * (3 - 2 * f)
    j = (i + 1) % period
    a = g[i][:, i] * (1 - f)[None, :] + g[i][:, j] * f[None, :]
    b = g[j][:, i] * (1 - f)[None, :] + g[j][:, j] * f[None, :]
    return a * (1 - f)[:, None] + b * f[:, None]


def cloud(n, period, seed, octaves=4):
    total, weight, out = 0.0, 1.0, np.zeros((n, n))
    for k in range(octaves):
        p = period * 2 ** k
        if p > n:
            break
        out += noise(n, p, seed + 17 * k) * weight
        total += weight
        weight *= 0.5
    return out / total


def grain(n, seed, amount):
    return 1 + (np.random.default_rng(seed).random((n, n)) - 0.5) * amount


def rgb(c):
    c = c.lstrip("#")
    return np.array([int(c[i:i + 2], 16) for i in (0, 2, 4)], dtype=float)


def fill(n, color):
    return np.ones((n, n, 3)) * rgb(color)


def save(name, img, meters=None, bump=1.0, size=None):
    img = np.clip(img, 0, 255).astype(np.uint8)
    im = Image.fromarray(img, "RGB")
    size = size or im.width
    if im.width != size:
        im = im.resize((size, size), Image.LANCZOS)
    im.save(os.path.join(HERE, f"{name}.png"))
    entry = {"size": size}
    if meters is not None:
        entry["meters"] = meters
    entry["bump"] = bump
    MATERIALS[name] = entry


def shade(img, k):
    return img * (k[..., None] if np.ndim(k) == 2 else k)


# ---- 床・壁・天井 ----

# 研磨したコンクリートの床。ソーカットの目地は 4.5 m おきで、目地の脇に削りかすのしみ（#62）
def concrete():
    n, m = 1024, 4.5
    base = fill(n, "#6f6d69")
    c = cloud(n, 4, 1)
    img = shade(base, 0.82 + 0.3 * c)
    img = shade(img, grain(n, 2, 0.10))
    # 骨材の粒（研いで出た砕石の断面）
    g = np.random.default_rng(3)
    for _ in range(2600):
        x, y = g.integers(0, n, 2)
        r = g.integers(1, 4)
        col = rgb(g.choice(["#6f6b64", "#a7a39a", "#5c5852", "#b9b4a8"]))
        img[max(0, y - r):y + r, max(0, x - r):x + r] = img[max(0, y - r):y + r, max(0, x - r):x + r] * 0.4 + col * 0.6
    # 人の通り道のすり減り（明るい）と靴のすれ（黒い筋）
    img = shade(img, 0.95 + 0.1 * cloud(n, 2, 4))
    for _ in range(140):
        x, y = g.integers(0, n, 2)
        L, a = g.integers(10, 60), g.random() * math.pi
        for t in range(L):
            xx, yy = int(x + t * math.cos(a)) % n, int(y + t * math.sin(a)) % n
            img[yy, xx] *= 0.72
    # 目地（端に 1 本ずつ、つなぐと 4.5 m おき）
    w = 3
    for k in range(-14, 15):
        s = 1 - 0.35 * math.exp(-(k / 6) ** 2)
        img[(np.arange(w) + k) % n, :] *= s
        img[:, (np.arange(w) + k) % n] *= s
    img[0:2, :] *= 0.35
    img[:, 0:2] *= 0.35
    save("hs_concrete", img, m, 0.5)


# むき出しのレンガ。目地込み 225×75 mm、長手積み（#64, #66）。古い倉庫なのですすと白華
def brick():
    n, m = 1024, 2.7
    px = n / m
    bw, bh, j = 0.225 * px, 0.075 * px, 0.010 * px
    img = fill(n, "#9a5a3c")
    y = np.arange(n)[:, None]
    x = np.arange(n)[None, :]
    row = (y // bh).astype(int)
    off = (row % 2) * bw / 2
    col = ((x + off) // bw).astype(int)
    inx = ((x + off) % bw)
    iny = (y % bh)
    mortar = (inx < j) | (iny < j)
    ids = (row * 131 + col * 17) % 997
    tone = (np.sin(ids * 12.9898) * 43758.5453) % 1
    palette = np.array([rgb(c) for c in ["#6e3f2f", "#7d4a37", "#62382b", "#84543f", "#5a3428", "#734535"]])
    img = palette[(tone * 6).astype(int) % 6].astype(float)
    img = shade(img, 0.92 + 0.12 * cloud(n, 32, 5))
    img = shade(img, grain(n, 6, 0.14))
    mort = rgb("#6f6a62") * (0.85 + 0.2 * cloud(n, 16, 7))[..., None]
    img = np.where(mortar[..., None], mort, img)
    # すす（上ほど濃い）と白華（下の方に白いしみ）
    soot = cloud(n, 3, 8)
    img = shade(img, 1 - 0.35 * np.clip(soot - 0.4, 0, 1))
    eff = np.clip(cloud(n, 6, 9) - 0.68, 0, 1) * 0.9
    img = img * (1 - eff[..., None]) + rgb("#d8d2c4") * eff[..., None]
    save("hs_brick", img, m, 1.6)


# 黒く塗ったコンクリートブロック。450×225 mm の割付（#65）。塗りむらと台車の当たり傷
def block():
    n, m = 512, 3.6
    px = n / m
    bw, bh, j = 0.45 * px, 0.225 * px, 0.010 * px
    y = np.arange(n)[:, None]
    x = np.arange(n)[None, :]
    row = (y // bh).astype(int)
    off = (row % 2) * bw / 2
    joint = (((x + off) % bw) < j) | ((y % bh) < j)
    img = fill(n, "#34353a")
    img = shade(img, 0.9 + 0.2 * cloud(n, 8, 11))
    img = shade(img, grain(n, 12, 0.18))
    img = np.where(joint[..., None], img * 0.7, img)
    # 下 1 m の当たり傷（地のグレーが出る）
    g = np.random.default_rng(13)
    for _ in range(14):
        x0, y0 = g.integers(0, n), g.integers(0, n)
        L = g.integers(4, 18)
        img[y0:y0 + 1, x0:x0 + L] = img[y0:y0 + 1, x0:x0 + L] * 0.5 + rgb("#6a696d") * 0.5
    save("hs_block", img, m, 1.2)


# 白い耐火塗料を吹いた鉄骨。ゆず肌（#68, #69）
def beam():
    n = 256
    img = fill(n, "#d9d6cf")
    img = shade(img, 0.9 + 0.12 * cloud(n, 32, 21) + 0.06 * cloud(n, 4, 22))
    img = shade(img, grain(n, 23, 0.06))
    g = np.random.default_rng(24)
    for _ in range(6):
        x0, y0 = g.integers(0, n, 2)
        img[y0:y0 + g.integers(2, 8), x0:x0 + g.integers(2, 6)] = rgb("#6d6a66")
    save("hs_beam", img, 2, 1.0)


# 天井。黒く塗った折板の屋根と、その下を走るダクト（遠目なので筋だけ）
def ceiling():
    n = 256
    x = np.arange(n)[None, :]
    rib = 0.75 + 0.25 * (np.abs(((x / n * 8) % 1) - 0.5) * 2)
    img = fill(n, "#1e1f22") * rib[..., None] * np.ones((n, 1, 1))
    img = shade(img, 0.9 + 0.2 * cloud(n, 8, 31))
    save("hs_ceiling", img, 2.4, 2.0)


# 吸音フォーム。600 角のくさび、チャコール（#67）
def foam():
    n, m = 512, 1.2
    t = (np.arange(n) / n * 2 * 12) % 1
    ridge = np.abs(t - 0.5) * 2
    a = ridge[None, :] * np.ones((n, 1))
    # 600 角ごとに向きを 90 度変える
    q = (np.arange(n) // (n // 2))
    cell = (q[:, None] + q[None, :]) % 2
    img = fill(n, "#3b3c40") * (0.6 + 0.5 * np.where(cell, a.T, a))[..., None]
    img = shade(img, grain(n, 41, 0.25))
    save("hs_foam", img, m, 3.0)


# ---- 鉄と機材 ----

# 縞鋼板。ラグ 27×9 mm、ピッチ 54 mm、1 列ごとに 27 mm ずらす（#71）。ミル仕上げとさび（#72）
def checker():
    n, m = 512, 1.08
    px = n / m
    img = fill(n, "#7d8084")
    img = shade(img, 0.85 + 0.25 * cloud(n, 8, 51))
    y, x = np.mgrid[0:n, 0:n].astype(float)
    p = 0.054 * px
    row = (y // (p / 2)).astype(int)
    cx = (x + (row % 2) * p / 2) % p - p / 2
    cy = (y % (p / 2)) - p / 4
    ang = np.where(((x // (p / 2)).astype(int) + row) % 2 == 0, 1, -1) * math.radians(45)
    u = cx * np.cos(ang) + cy * np.sin(ang)
    v = -cx * np.sin(ang) + cy * np.cos(ang)
    lug = (np.abs(u) < 0.0135 * px) & (np.abs(v) < 0.0045 * px)
    img = np.where(lug[..., None], img * 1.25, img)
    rust = np.clip(cloud(n, 6, 52) - 0.6, 0, 1) * 2
    img = img * (1 - rust[..., None]) + rgb("#7a4a2a") * rust[..., None]
    save("hs_checker", img, m, 2.5)


# 亜鉛めっきの鋼材（柵、手すり、バリア）。スパングル（#73, #128）
def galv():
    n = 256
    img = fill(n, "#a3a7a8")
    img = shade(img, 0.9 + 0.12 * cloud(n, 16, 61) + 0.08 * cloud(n, 4, 62))
    img = shade(img, grain(n, 63, 0.08))
    save("hs_galv", img, 1, 0.5)


# 手すりのメッシュ。目合い 50×50 mm、線 3 mm、外枠は丸鋼（#73）。向こうは暗いので隙間は黒
def mesh():
    n, m = 256, 1.0
    px = n / m
    y, x = np.mgrid[0:n, 0:n]
    wire = ((x % (0.05 * px)) < 2) | ((y % (0.05 * px)) < 2)
    img = np.where(wire[..., None], rgb("#9da1a3"), rgb("#16171a"))
    img = shade(img.astype(float), grain(n, 71, 0.1))
    save("hs_mesh", img, m, 0.8)


# 機材ケースの黒い化粧板（フェノール樹脂の細かい凹凸）と、アルミの縁、ボールコーナー（#77）
def case():
    n = 256
    img = fill(n, "#26272a")
    img = shade(img, grain(n, 81, 0.25))
    img = shade(img, 0.9 + 0.15 * cloud(n, 16, 82))
    e = 14
    alu = rgb("#b5b8ba")
    for sl in (np.s_[:e, :], np.s_[-e:, :], np.s_[:, :e], np.s_[:, -e:]):
        img[sl] = alu
    img[e - 2:e, :] = img[-e:-e + 2, :] = rgb("#6c6f71")
    img[:, e - 2:e] = img[:, -e:-e + 2] = rgb("#6c6f71")
    # リベット
    for k in range(e + 10, n - e, 22):
        for a, b in ((e // 2, k), (n - e // 2, k), (k, e // 2), (k, n - e // 2)):
            img[a - 2:a + 2, b - 2:b + 2] = rgb("#e1e3e4")
    # ボールコーナー
    for a in (0, n - 26):
        for b in (0, n - 26):
            img[a:a + 26, b:b + 26] = rgb("#c9cbcc")
    # バタフライ錠（側面の中ほど）
    img[n // 2 - 10:n // 2 + 10, n // 2 - 18:n // 2 + 18] = rgb("#d0d2d3")
    img[n // 2 - 3:n // 2 + 3, n // 2 - 12:n // 2 + 12] = rgb("#5a5c5e")
    save("hs_case", img, None, 0.6)


# 機材ケースの化粧板だけ（長い台に、模様をくり返して貼る）
def laminate():
    n = 256
    img = fill(n, "#28292c")
    img = shade(img, grain(n, 85, 0.25))
    img = shade(img, 0.9 + 0.15 * cloud(n, 16, 86))
    save("hs_laminate", img, 1, 0.6)


# スピーカーの前面。パンチングメタル（穴径 6 mm、開口率 60 %）の奥に黒い布（#79〜#81）
def grille():
    n, m = 256, 0.4
    px = n / m
    y, x = np.mgrid[0:n, 0:n].astype(float)
    p = 0.0075 * px
    row = (y // p).astype(int)
    dx = ((x + (row % 2) * p / 2) % p) - p / 2
    dy = (y % p) - p / 2
    hole = dx * dx + dy * dy < (0.0031 * px) ** 2
    img = np.where(hole[..., None], rgb("#0d0d0e"), rgb("#3a3836"))
    img = shade(img.astype(float), grain(n, 91, 0.1))
    save("hs_grille", img, m, 0.8)


# スピーカーの箱。暗い灰褐色の塗装合板（#79）
def cabinet():
    n = 256
    img = fill(n, "#4a4540")
    img = shade(img, 0.85 + 0.2 * cloud(n, 16, 95))
    img = shade(img, grain(n, 96, 0.22))
    save("hs_cabinet", img, 1, 1.0)


# LED の壁。500 角のパネル（3.9 mm ピッチで 128×128 粒、#78）。映っているのは VJ の縞の映像
def led():
    n, m = 512, 2.0
    y, x = np.mgrid[0:n, 0:n].astype(float)
    u, v = x / n, y / n
    wave = np.sin((u * 2 + v * 1) * 2 * math.pi * 2 + np.sin(v * 2 * math.pi) * 1.5)
    a = (wave > 0.35).astype(float)
    b = (np.sin((u - v) * 2 * math.pi * 3) > 0.8).astype(float)
    color = rgb("#18082a") * np.ones((n, n, 1))
    color = color * (1 - a[..., None]) + rgb("#d0287a") * a[..., None]
    color = color * (1 - b[..., None]) + rgb("#2bb6d6") * b[..., None]
    # 粒の格子（粒の間は黒い）と、パネルの継ぎ目
    dot = ((x % 4) < 3) & ((y % 4) < 3)
    color = np.where(dot[..., None], color, rgb("#050505"))
    seam = ((x % 128) < 1) | ((y % 128) < 1)
    color = np.where(seam[..., None], rgb("#111214"), color)
    save("hs_led", color, m, 0.1)


# ---- バー、ラウンジ ----

# 亜鉛の天板。青灰のパティナと消えない引っかき傷（#85）
def zinc():
    n = 512
    img = fill(n, "#8c949a")
    img = shade(img, 0.82 + 0.3 * cloud(n, 6, 101))
    g = np.random.default_rng(102)
    for _ in range(400):
        x, y = g.integers(0, n, 2)
        L, a = g.integers(8, 80), (g.random() - 0.5) * 0.6
        for t in range(L):
            xx, yy = int(x + t * math.cos(a)) % n, int(y + t * math.sin(a)) % n
            img[yy, xx] = img[yy, xx] * 0.6 + rgb("#c4ccd1") * 0.4
    # グラスの輪じみ
    for _ in range(30):
        cx, cy, r = g.integers(0, n), g.integers(0, n), g.integers(10, 18)
        yy, xx = np.ogrid[:n, :n]
        ring = np.abs(np.hypot(xx - cx, yy - cy) - r) < 1.2
        img[ring] *= 0.93
    save("hs_zinc", img, 1.5, 0.3)


# バーの腰。縦張りのウォルナット（#86）
def walnut():
    n, m = 512, 1.2
    px = n / m
    x = np.arange(n)[None, :]
    plank = (x // (0.12 * px)).astype(int)
    tone = (np.sin(plank * 7.31) * 0.5 + 0.5)
    img = rgb("#4a3022") * (0.8 + 0.35 * tone)[..., None] * np.ones((n, 1, 1))
    img = shade(img, 0.85 + 0.25 * cloud(n, 4, 113))
    img = shade(img, 0.9 + 0.15 * np.sin((x / 3.0) + 6 * noise(n, 8, 114)))
    gap = (x % (0.12 * px)) < 2
    img = np.where((gap * np.ones((n, n), bool))[..., None], img * 0.4, img)
    save("hs_walnut", img, m, 0.8)


# ラウンジの床。濃いオークのフローリング（幅 140 mm）
def oak():
    n, m = 512, 1.4
    px = n / m
    y, x = np.mgrid[0:n, 0:n].astype(float)
    w = 0.14 * px
    row = (x // w).astype(int)
    off = ((row * 0.37) % 1) * n
    seg = ((y + off) // n).astype(int)
    tone = (np.sin(row * 4.1 + seg * 9.7) * 43758.5) % 1
    img = rgb("#4a3626") * (0.88 + 0.14 * tone)[..., None]
    img = shade(img, 0.9 + 0.15 * np.sin(y / 2.5 + 5 * noise(n, 8, 121)))
    img = shade(img, 0.85 + 0.25 * cloud(n, 4, 122))
    gap = ((x % w) < 2) | (((y + off) % n) < 2)
    img = np.where(gap[..., None], img * 0.35, img)
    save("hs_oak", img, m, 0.8)


# バックバーの棚。3 段に、瓶（琥珀、緑、透明）。棚の奥の板と棚板のふちが光り、瓶は後ろから照らされて透ける。
# 下は灯りの入った冷蔵庫（#88）。
# 反射する色 paint と、自分で光る明るさ emit（どちらも線形）を別々に描き、模様の色と光る強さの絵（.glow.png）に分ける
def backbar():
    n, m, light = 1024, 2.6, 5.0
    big = n * 2
    px = big / m
    g = np.random.default_rng(132)
    paint, emit = np.zeros((big, big, 3)), np.zeros((big, big, 3))
    line = lambda c: (rgb(c) / 255) ** 2.2
    yy = m - (np.arange(big) + 0.5) / px          # 床からの高さ
    paint[:] = line("#17120f")
    amber = np.array([1.0, 0.50, 0.15])
    shelves = [(0.92, 1.50), (1.53, 2.08), (2.11, 2.60)]
    for low, high in shelves:                     # 奥の板。棚板の灯りが下から上へ薄れる
        rows = (yy >= low) & (yy < high)
        h = (yy[rows] - low)[:, None]
        side = 1 + 0.10 * np.sin((np.arange(big) + 0.5) / big * 2 * math.pi * 4)[None, :, None]    # 灯りの粒ごとのむら
        emit[rows] = (amber * (0.025 + 1.25 * np.exp(-h / 0.07) + 0.20 * np.exp(-h / 0.22)))[:, None, :] * side
        paint[rows] = line("#3a2617")
    back = emit.copy()

    def glass(cx, low, shape, tint, label, cap, wide, tall):
        # shape: 高さ（0〜1）ごとの半幅（0〜1）
        top, bottom = int((m - low - tall) * px), int((m - low) * px)
        if top < 0:
            top = 0
        ys = np.arange(top, bottom)
        t = (m - (ys + 0.5) / px - low) / tall
        half = np.interp(t, [q[0] for q in shape], [q[1] for q in shape]) * wide * 0.5 * px
        x0, x1 = int(cx - wide * 0.55 * px), int(cx + wide * 0.55 * px) + 1
        xs = np.arange(x0, x1)
        u = (xs[None, :] + 0.5 - cx) / np.maximum(half[:, None], 0.5)
        inside = np.abs(u) < 1
        round_ = np.sqrt(np.clip(1 - u * u, 0, 1))
        at = np.ix_(ys, xs % big)
        behind = back[at]
        full = g.uniform(0.55, 0.95)              # 酒の残り
        depth = np.where(t[:, None] < full * 0.72, 1.0, 0.35) * (0.35 + 0.65 * round_)
        through = tint[None, None, :] ** (depth[..., None] * 1.25)
        lens = 1.25 - 0.95 * np.abs(u) ** 3 + 0.35 * np.exp(-(u / 0.3) ** 2)
        e = behind * through * np.clip(lens, 0.05, 2)[..., None]
        streak = np.exp(-((u + 0.58) / 0.07) ** 2) * 0.16 + np.exp(-((u - 0.72) / 0.05) ** 2) * 0.07
        e = e + streak[..., None] * np.array([1.0, 0.86, 0.7])
        p_ = np.broadcast_to(tint * 0.10 + 0.01, e.shape).copy()
        if label:
            color, ink, lo, hi = label
            on = (t[:, None] > lo) & (t[:, None] < hi) & (np.abs(u) < 0.9)
            v = (t[:, None] - lo) / (hi - lo)
            band = ((np.abs(v - 0.62) < 0.10) & (np.abs(u) < 0.62)) | ((np.abs(v - 0.36) < 0.035) & (np.abs(u) < 0.48)) | ((np.abs(v - 0.24) < 0.03) & (np.abs(u) < 0.4)) \
                | (np.abs(v - 0.05) < 0.022) | (np.abs(v - 0.95) < 0.022)
            face = np.where(band[..., None], line(ink), line(color)) * (0.35 + 0.65 * round_)[..., None]
            e = np.where(on[..., None], face * 0.34, e)
            p_ = np.where(on[..., None], face, p_)
        caps = t[:, None] > 0.915
        e = np.where(caps[..., None], line(cap) * (0.05 + 0.45 * np.exp(-((u + 0.45) / 0.18) ** 2))[..., None], e)
        p_ = np.where(caps[..., None], np.broadcast_to(line(cap), p_.shape), p_)
        emit[at] = np.where(inside[..., None], e, emit[at])
        paint[at] = np.where(inside[..., None], p_, paint[at])

    whisky = [(0, 0.96), (0.04, 1), (0.55, 1), (0.66, 0.82), (0.72, 0.36), (0.9, 0.30), (0.915, 0.42), (1, 0.42)]
    wine = [(0, 0.97), (0.03, 1), (0.52, 1), (0.64, 0.8), (0.74, 0.40), (0.93, 0.36), (1, 0.38)]
    straight = [(0, 0.98), (0.03, 1), (0.66, 1), (0.74, 0.7), (0.78, 0.38), (0.9, 0.34), (0.915, 0.44), (1, 0.44)]
    round_one = [(0, 0.6), (0.08, 0.86), (0.25, 1), (0.42, 0.94), (0.56, 0.6), (0.64, 0.28), (0.9, 0.24), (0.915, 0.4), (1, 0.4)]
    papers = [("#e9dfc6", "#3a2416"), ("#17130f", "#c9a45a"), ("#d9c48a", "#4a1512"), ("#8e1f22", "#eadcb8"), ("#f0ece2", "#20385c"), ("#23402c", "#d8c58c")]
    tints = [((0.86, 0.36, 0.07), 9), ((0.62, 0.17, 0.03), 5), ((0.90, 0.92, 0.90), 5), ((0.16, 0.48, 0.13), 3), ((0.12, 0.36, 0.85), 2), ((0.72, 0.05, 0.05), 2), ((0.92, 0.66, 0.20), 3)]
    weight = np.array([w for _, w in tints], dtype=float)
    for low, high in shelves:
        x = g.uniform(0, 0.03)
        while x < m - 0.05:
            kind = int(g.integers(0, 4))
            tint = np.array(tints[int(g.choice(len(tints), p=weight / weight.sum()))][0])
            wide = float(g.uniform(0.078, 0.10) if kind == 0 else g.uniform(0.070, 0.080) if kind == 1 else g.uniform(0.068, 0.085) if kind == 2 else g.uniform(0.10, 0.125))
            tall = min(float((0.27, 0.32, 0.30, 0.25)[kind] * g.uniform(0.92, 1.12)), high - low - 0.09)
            same = int(g.choice([1, 1, 2, 2, 3]))      # 同じ銘柄を並べる
            label = None if g.random() < 0.1 else (*papers[int(g.integers(0, len(papers)))], float(g.uniform(0.14, 0.2)), float(g.uniform(0.42, 0.52)))
            if kind == 3 and label:
                label = (label[0], label[1], 0.18, 0.40)
            cap = str(g.choice(["#1b1a1a", "#b98f3c", "#8b1d1d", "#8f969c", "#2a2018"]))
            for _ in range(same):
                if x + wide > m - 0.005:
                    break
                glass((x + wide * 0.5) * px, low, (whisky, wine, straight, round_one)[kind], tint, label, cap, wide, tall)
                x += wide + float(g.uniform(0.004, 0.014))
            x += float(g.uniform(0.0, 0.03))
            if x > m - 0.07:
                break
    for low, _ in shelves:                         # 光る棚板のふち
        rows = (yy < low) & (yy >= low - 0.03)
        emit[rows], paint[rows] = np.array([1.0, 0.62, 0.27]) * 3.4, line("#e8d2b0")
        under = (yy < low - 0.03) & (yy >= low - 0.12)      # 棚板の下は陰
        emit[under] *= (0.25 + 0.75 * np.clip((low - 0.03 - yy[under]) / 0.09, 0, 1))[:, None, None]
    # 冷蔵庫。0.65 m ごとの扉。中は上の白い管で照らされる
    rows = yy < 0.86
    emit[rows], paint[rows] = 0, line("#1d2023")
    cool = np.array([0.80, 0.94, 1.0])
    xx = (np.arange(big) + 0.5) / px
    door = 0.65
    for d in range(4):
        x0, x1 = d * door + 0.035, (d + 1) * door - 0.035
        cols = np.where((xx >= x0) & (xx < x1))[0]
        for deck, (low, high) in enumerate(((0.10, 0.44), (0.46, 0.80))):
            r = np.where((yy >= low) & (yy < high))[0]
            fall = 0.12 + 1.0 * np.exp(-(0.80 - yy[r]) / 0.17)
            emit[np.ix_(r, cols)] = (fall[:, None] * 0.26)[..., None] * cool
            paint[np.ix_(r, cols)] = line("#59646a")
            x = x0 + 0.012
            can = deck == 1
            while x < x1 - 0.062:
                wide, tall = (0.060, 0.155) if can else (0.058, 0.215)
                color = line(str(g.choice(["#c23a2c", "#d8d9d6", "#2f6f45", "#d9a02c", "#24508e", "#7a4312"] if can else ["#5a2c0c", "#234f2b", "#5a2c0c", "#c9b36a"])))
                for _ in range(int(g.integers(1, 4))):
                    if x + wide > x1 - 0.006:
                        break
                    ys = np.where((yy >= low + 0.012) & (yy < low + 0.012 + tall))[0]
                    xs = np.arange(int(x * px), int((x + wide) * px))
                    t = (yy[ys] - low - 0.012) / tall
                    half = np.ones_like(t) if can else np.interp(t, [0, 0.55, 0.72, 0.95, 1], [1, 1, 0.42, 0.36, 0.40])
                    if can:
                        half = np.where((t < 0.04) | (t > 0.95), 0.88, 1.0)
                    u = ((xs + 0.5) / px - x - wide / 2)[None, :] / (wide / 2 * half[:, None])
                    inside = np.abs(u) < 1
                    k = 0.30 + 0.70 * np.sqrt(np.clip(1 - u * u, 0, 1)) + 0.5 * np.exp(-((u + 0.45) / 0.14) ** 2)
                    skin = np.broadcast_to(color, (len(ys), len(xs), 3)).copy()
                    if can:
                        skin[(t < 0.05) | (t > 0.94)] = line("#c4c8ca")
                        skin[(np.abs(t - 0.5) < 0.12)] = skin[(np.abs(t - 0.5) < 0.12)] * 0.4 + line("#f2efe6") * 0.6
                    else:
                        skin[(t > 0.16) & (t < 0.42)] = line("#e6dcc0")
                        skin[t > 0.95] = line("#caa24a")
                    lamp_ = (0.34 + 1.1 * np.exp(-(0.80 - yy[ys]) / 0.2))[:, None, None] * cool
                    at = np.ix_(ys, xs)
                    emit[at] = np.where(inside[..., None], skin * k[..., None] * lamp_, emit[at])
                    paint[at] = np.where(inside[..., None], skin, paint[at])
                    x += wide + 0.004
                x += 0.006
        r = np.where((yy >= 0.775) & (yy < 0.80))[0]        # 扉の上の管
        emit[np.ix_(r, cols)] = cool * 2.4
        paint[np.ix_(r, cols)] = 0.8
        r = np.where((yy >= 0.30) & (yy < 0.62))[0]         # 取っ手
        c = np.where(np.abs(xx - x1 - 0.012) < 0.008)[0]
        paint[np.ix_(r, c)] = line("#b9bec2")
    rows = (yy >= 0.86) & (yy < 0.89)                        # 天板
    paint[rows], emit[rows] = line("#9aa1a6"), 0
    small = lambda a: a.reshape(n, 2, n, 2, -1).mean(axis=(1, 3))
    paint, emit = small(paint), small(emit)
    room = 0.3                                               # バーの中の明るさの目安
    mask = np.clip(emit.max(axis=2) / (light * 0.8), 0, 1)
    color = (paint * room + emit) / (room + light * mask)[..., None]
    save("hs_backbar", np.clip(color, 0, 1) ** (1 / 2.2) * 255, m, 0)
    Image.fromarray((mask * 255 + 0.5).astype(np.uint8)).save(os.path.join(HERE, "hs_backbar.glow.png"), optimize=True)
    MATERIALS["hs_backbar"]["light"] = light


# ソファ。濃い赤のビロード（参考画像のメザニンのソファ席）
def velvet():
    n = 256
    img = fill(n, "#5a1a22")
    img = shade(img, 0.8 + 0.3 * cloud(n, 8, 141))
    img = shade(img, grain(n, 142, 0.2))
    save("hs_velvet", img, 1, 1.2)


# ステンレス。ヘアライン（No.4、#95）
def stainless():
    n = 256
    base = np.repeat(np.random.default_rng(151).random((n, 1)), n, axis=1)
    img = rgb("#b8bcbe") * (0.9 + 0.12 * base)[..., None]
    img = shade(img, 0.94 + 0.08 * cloud(n, 4, 152))
    save("hs_stainless", img, 1, 0.2)


# ケグ。304 ステンレスの胴に上下のリング（#83, #84）。高さ 0.6 m に 1 枚
def keg():
    n, m = 256, 0.6
    px = n / m
    img = rgb("#a9adb0") * (0.9 + 0.1 * np.repeat(np.random.default_rng(155).random((1, n)), n, axis=0))[..., None]
    for y0 in (0.0, 0.52):
        a, b = int(n - (y0 + 0.08) * px), int(n - y0 * px)
        img[a:b, :] = rgb("#8f9396")
        img[a:a + 3, :] = rgb("#d5d8da")
    img[int(n - 0.35 * px):int(n - 0.31 * px), :] = rgb("#7d8184")
    img = shade(img, 0.95 + 0.1 * cloud(n, 4, 156))
    save("hs_keg", img, m, 0.4)


# ---- トイレ、厨房 ----

# 白い光沢タイル 200×100、目地 2 mm のダークグレー（#91）
def tile_white():
    n, m = 512, 1.0
    px = n / m
    y, x = np.mgrid[0:n, 0:n].astype(float)
    row = (y // (0.1 * px)).astype(int)
    off = (row % 2) * 0.1 * px
    joint = (((x + off) % (0.2 * px)) < 2) | ((y % (0.1 * px)) < 2)
    ids = (row * 37 + ((x + off) // (0.2 * px)).astype(int) * 11)
    tone = 0.95 + 0.05 * ((np.sin(ids * 3.3) * 0.5) + 0.5)
    img = rgb("#e6e6e1") * tone[..., None]
    img = shade(img, 0.95 + 0.08 * cloud(n, 4, 161))
    img = np.where(joint[..., None], rgb("#55575a"), img)
    # 下の方の黒ずみ
    img = shade(img, 1 - 0.18 * np.clip((y / n - 0.6) * 2.5, 0, 1) * cloud(n, 8, 162))
    save("hs_tile", img, m, 0.4)


# トイレの床。グレーの 300 角タイル
def tile_floor():
    n, m = 512, 1.2
    px = n / m
    y, x = np.mgrid[0:n, 0:n].astype(float)
    joint = ((x % (0.3 * px)) < 2) | ((y % (0.3 * px)) < 2)
    img = fill(n, "#6c6e70")
    img = shade(img, 0.85 + 0.25 * cloud(n, 8, 171))
    img = shade(img, grain(n, 172, 0.1))
    img = np.where(joint[..., None], rgb("#3c3d3e"), img)
    save("hs_tile_floor", img, m, 0.5)


# 個室の仕切り。淡いグレーの HPL（#89）とステッカー
def hpl():
    n = 256
    img = fill(n, "#9a9c9b")
    img = shade(img, 0.94 + 0.08 * cloud(n, 4, 181))
    g = np.random.default_rng(182)
    for _ in range(18):
        x, y = g.integers(0, n - 30, 2)
        w, h = g.integers(10, 30), g.integers(8, 22)
        img[y:y + h, x:x + w] = rgb(g.choice(["#e9e4d4", "#1f1f1f", "#d64535", "#f0c419", "#2a7ab8"]))
        img[y + h // 3:y + h // 3 + 2, x + 2:x + w - 2] = rgb("#333333")
    save("hs_hpl", img, 1, 0.3)


# 厨房の床。クオリータイル 149 角、目地 6 mm のテラコッタ色（#96, #97）
def quarry():
    n, m = 512, 1.24
    px = n / m
    y, x = np.mgrid[0:n, 0:n].astype(float)
    p = 0.155 * px
    joint = ((x % p) < 0.006 * px) | ((y % p) < 0.006 * px)
    ids = (x // p).astype(int) * 13 + (y // p).astype(int) * 7
    tone = 0.88 + 0.14 * ((np.sin(ids * 5.7) * 0.5) + 0.5)
    img = rgb("#8a3524") * tone[..., None]
    img = shade(img, 0.88 + 0.2 * cloud(n, 16, 191))
    img = shade(img, grain(n, 192, 0.12))
    img = np.where(joint[..., None], rgb("#a0705a"), img)
    save("hs_quarry", img, m, 0.8)


# ---- 外 ----

# 古いアスファルト。日に焼けて灰色、骨材が出ている（#100）
def asphalt():
    n = 512
    img = fill(n, "#4d4e50")
    img = shade(img, 0.85 + 0.25 * cloud(n, 8, 201))
    img = shade(img, grain(n, 202, 0.45))
    g = np.random.default_rng(203)
    for _ in range(3000):
        x, y = g.integers(0, n, 2)
        img[y:y + 2, x:x + 2] = rgb(g.choice(["#7b7a76", "#2c2c2e", "#8d8a84"]))
    # ひび
    for _ in range(12):
        x, y = g.integers(0, n, 2).astype(float)
        a = g.random() * 2 * math.pi
        for t in range(g.integers(40, 160)):
            a += (g.random() - 0.5) * 0.5
            x, y = (x + math.cos(a)) % n, (y + math.sin(a)) % n
            img[int(y), int(x)] *= 0.4
    save("hs_asphalt", img, 4, 1.2)


# 歩道。600 角のコンクリート平板（目地は細く）
def paving():
    n, m = 512, 1.8
    px = n / m
    y, x = np.mgrid[0:n, 0:n].astype(float)
    joint = ((x % (0.6 * px)) < 2) | ((y % (0.6 * px)) < 2)
    ids = (x // (0.6 * px)).astype(int) * 5 + (y // (0.6 * px)).astype(int) * 3
    img = rgb("#8f8d88") * (0.92 + 0.1 * ((np.sin(ids * 2.3) * 0.5) + 0.5))[..., None]
    img = shade(img, 0.85 + 0.2 * cloud(n, 8, 211))
    img = shade(img, grain(n, 212, 0.18))
    # ガムの跡
    g = np.random.default_rng(213)
    for _ in range(60):
        cx, cy = g.integers(0, n, 2)
        img[cy:cy + 4, cx:cx + 4] = rgb("#3e3d3b")
    img = np.where(joint[..., None], img * 0.55, img)
    save("hs_paving", img, m, 0.8)


# テラスのデッキ。幅 140 mm、溝付き、暗い灰褐色の樹脂材（#102）
def deck():
    n, m = 512, 1.4
    px = n / m
    y, x = np.mgrid[0:n, 0:n].astype(float)
    w = 0.14 * px
    board = (x // w).astype(int)
    img = rgb("#5b5650") * (0.9 + 0.12 * np.sin(board * 3.1))[..., None]
    img = shade(img, 0.93 + 0.1 * np.sin(x * 1.6))
    img = shade(img, 0.85 + 0.25 * cloud(n, 4, 221))
    img = np.where(((x % w) < 3)[..., None], rgb("#1c1b19"), img)
    save("hs_deck", img, m, 1.2)


# シャッターのスラット。幅 75 mm の亜鉛めっき鋼板（#98）
def shutter():
    n, m = 256, 1.2
    px = n / m
    y = np.arange(n)[:, None] * np.ones((1, n))
    t = (y % (0.075 * px)) / (0.075 * px)
    img = rgb("#9fa3a4") * (0.75 + 0.35 * np.sin(t * math.pi))[..., None]
    img = shade(img, 0.9 + 0.15 * cloud(n, 4, 231))
    save("hs_shutter", img, m, 1.5)


# ドックのバンパー。積層ゴムの黒（#99）
def rubber():
    n = 128
    y = np.arange(n)[:, None] * np.ones((1, n))
    img = rgb("#202022") * (0.8 + 0.25 * ((y // 6) % 2))[..., None]
    img = shade(img, grain(n, 241, 0.2))
    save("hs_rubber", img, 0.6, 1.5)


# 道の鉄柵。縦桟 100 mm おき、亜鉛めっき（#128, #129）。高さ 1.1 m に 1 枚
def railing():
    n, m = 256, 1.1
    px = n / m
    y, x = np.mgrid[0:n, 0:n].astype(float)
    bar = (x % (0.1 * px)) < 3
    rail = (y < 0.04 * px) | (y > n - 0.08 * px) | (np.abs(y - n * 0.45) < 3)
    img = np.where((bar | rail)[..., None], rgb("#a6aaab"), rgb("#2a2b2d"))
    img = shade(img.astype(float), grain(n, 251, 0.1))
    save("hs_railing", img, m, 0.5)


# ---- 看板とポスター（1 面に 1 枚） ----
def font(size, weight="Bold"):
    f = ImageFont.truetype(FONT, size)
    f.set_variation_by_name(weight)
    return f


def canvas(w, h, color):
    im = Image.new("RGB", (w, h), color)
    return im, ImageDraw.Draw(im)


def text(im, s, x, y, size, color, weight="Bold", anchor="mm", squeeze=1.0):
    f = font(size, weight)
    a, b, c, d = f.getbbox(s)
    m = Image.new("L", (c - a + 4, d - b + 4))
    ImageDraw.Draw(m).text((2 - a, 2 - b), s, font=f, fill=255)
    if squeeze != 1.0:
        m = m.resize((max(1, int(m.width * squeeze)), m.height), Image.LANCZOS)
    ox = {"l": 0, "m": 0.5, "r": 1}[anchor[0]] * m.width
    oy = {"t": 0, "m": 0.5, "b": 1}[anchor[1]] * m.height
    im.paste(color, (int(x - ox), int(y - oy)), m)


def wear(im, seed, amount=0.08, dirt=0.15):
    # 退色と、下側にたまる汚れ、印刷のかすれ
    a = np.asarray(im, dtype=float)
    n0, n1 = a.shape[:2]
    c = noise(max(n0, n1), 6, seed)[:n0, :n1]
    g = np.random.default_rng(seed).random((n0, n1))
    a = a * (1 - amount * c[..., None]) + 255 * amount * 0.5 * c[..., None]
    low = np.linspace(0, 1, n0)[:, None] ** 3 * dirt
    a = a * (1 - low[..., None] * (0.6 + 0.4 * c[..., None]))
    a = a * (0.97 + 0.06 * g[..., None])
    return np.clip(a, 0, 255)


def save_sign(name, im, seed, size=None, **kw):
    a = wear(im, seed, **kw).astype(np.uint8)
    h, w = a.shape[:2]
    # 横長は wide_sign の <name>_0.. に、縦長は上から <name>_0.. に分ける（どれも正方形に近く）
    if w / h > 1.6:
        k = round(w / h)
        for i in range(k):
            save(f"{name}_{i}", a[:, i * w // k:(i + 1) * w // k], None, 0.05, size or h)
    elif h / w > 1.6:
        k = round(h / w)
        for i in range(k):
            save(f"{name}_{i}", a[i * h // k:(i + 1) * h // k], None, 0.05, size or w)
    else:
        save(name, a, None, 0.05, size or w)


def running_man(d, x, y, s, color):
    # ISO 7010 の走る人（#103〜#107）。頭、胴、手足を太い線で
    w = int(s * 0.13)
    d.ellipse((x + s * 0.55 - s * 0.11, y, x + s * 0.55 + s * 0.11, y + s * 0.22), fill=color)
    body = [(x + s * 0.5, y + s * 0.28), (x + s * 0.38, y + s * 0.62)]
    d.line(body, fill=color, width=w)
    d.line([(x + s * 0.5, y + s * 0.32), (x + s * 0.72, y + s * 0.45), (x + s * 0.88, y + s * 0.36)], fill=color, width=int(w * 0.8), joint="curve")
    d.line([(x + s * 0.48, y + s * 0.34), (x + s * 0.28, y + s * 0.42), (x + s * 0.14, y + s * 0.55)], fill=color, width=int(w * 0.8), joint="curve")
    d.line([(x + s * 0.38, y + s * 0.62), (x + s * 0.6, y + s * 0.78), (x + s * 0.56, y + s * 0.98)], fill=color, width=w, joint="curve")
    d.line([(x + s * 0.38, y + s * 0.62), (x + s * 0.2, y + s * 0.8), (x + s * 0.02, y + s * 0.84)], fill=color, width=w, joint="curve")


# 非常口（ISO 7010 E001/E002 の並び：走る人と扉、横に矢印。300×150 の内照式、#103〜#107）
# 左向き（E001）は人が左へ走り、扉は人の右。右向きはその鏡像
def exit_sign(name, right):
    g, w = "#0f8a4c", "#f4f4ee"
    im, d = canvas(512, 256, g)
    # 扉の枠と、開いた扉の明るい面
    d.rectangle((200, 34, 330, 222), fill=w)
    d.rectangle((214, 48, 316, 208), fill=g)
    d.rectangle((262, 48, 316, 208), fill=w)
    fig = Image.new("RGB", (200, 200), g)
    running_man(ImageDraw.Draw(fig), 20, 20, 160, w)
    im.paste(fig.transpose(Image.FLIP_LEFT_RIGHT), (120, 30))
    # 矢印（左向き）
    pts = [(100, -18), (50, -18), (50, -48), (0, 0), (50, 48), (50, 18), (100, 18)]
    d.polygon([(24 + p, 128 + q) for p, q in pts], fill=w)
    text(im, "非常口", 420, 100, 46, w, "Black")
    text(im, "EXIT", 420, 160, 46, w, "Black")
    d.rectangle((0, 0, 511, 255), outline="#6c6e6e", width=6)
    if right:
        # 文字は鏡にしない：絵だけ反転して、文字を描き直す
        d.rectangle((350, 60, 500, 200), fill=g)
        im = im.transpose(Image.FLIP_LEFT_RIGHT)
        d = ImageDraw.Draw(im)
        d.rectangle((6, 60, 160, 200), fill=g)
        text(im, "非常口", 92, 100, 46, w, "Black")
        text(im, "EXIT", 92, 160, 46, w, "Black")
    save_sign(name, im, 301 if right else 302, 256, amount=0.04, dirt=0.06)


def staff_only():
    # 600×200 の白い樹脂板。赤い帯に「関係者以外立入禁止」（#111, #112）
    im, d = canvas(768, 256, "#efeee7")
    d.rectangle((0, 0, 767, 92), fill="#c8262c")
    text(im, "関係者以外立入禁止", 384, 48, 54, "#f6f4ee", "Bold")
    text(im, "STAFF ONLY", 384, 168, 92, "#1c1c1c", "Black")
    d.rectangle((0, 0, 767, 255), outline="#9a9a96", width=4)
    for x, y in ((14, 14), (754, 14), (14, 242), (754, 242)):
        d.ellipse((x - 5, y - 5, x + 5, y + 5), fill="#8c8c88")
    save_sign("hs_staff", im, 311, 256)


def no_smoking():
    # 禁煙（ISO 7010 P002。白地に赤い円と斜線、黒いたばこ、#108, #109）
    im, d = canvas(256, 256, "#f2f1ea")
    d.rectangle((70, 122, 190, 140), fill="#1b1b1b")
    d.rectangle((192, 122, 204, 140), fill="#1b1b1b")
    for k in range(3):
        d.arc((150 + k * 8, 70, 180 + k * 8, 118), 200, 340, fill="#1b1b1b", width=5)
    d.ellipse((24, 24, 232, 232), outline="#c8262c", width=26)
    d.line((58, 58, 198, 198), fill="#c8262c", width=26)
    save_sign("hs_nosmoke", im, 321, 256, amount=0.05, dirt=0.05)


def smoking_area():
    # 喫煙所（縦長の白いアルミ板、緑の円に火のついたたばこ、#114, #115）
    im, d = canvas(256, 384, "#f1f0e9")
    d.ellipse((38, 30, 218, 210), fill="#167a45")
    d.rectangle((66, 112, 176, 128), fill="#f1f0e9")
    d.rectangle((176, 112, 190, 128), fill="#e07a2a")
    for k in range(3):
        d.arc((170 + k * 6, 64, 196 + k * 6, 108), 200, 340, fill="#f1f0e9", width=4)
    text(im, "喫煙所", 128, 258, 52, "#167a45", "Black")
    text(im, "SMOKING AREA", 128, 312, 28, "#1c1c1c", "Bold")
    text(im, "灰皿をご利用ください", 128, 350, 20, "#1c1c1c", "Medium")
    save_sign("hs_smoking", im, 331, 256)


def wc():
    # トイレ（ISO 7001 PF 004/005。アルミ板に黒、#110）
    im, d = canvas(512, 256, "#b9bcbd")
    ink = "#202124"
    # 男
    d.ellipse((96, 30, 146, 80), fill=ink)
    d.rectangle((88, 88, 154, 170), fill=ink)
    d.rectangle((92, 170, 118, 236), fill=ink)
    d.rectangle((124, 170, 150, 236), fill=ink)
    # 女
    d.ellipse((366, 30, 416, 80), fill=ink)
    d.polygon([(391, 86), (336, 186), (446, 186)], fill=ink)
    d.rectangle((370, 186, 386, 236), fill=ink)
    d.rectangle((396, 186, 412, 236), fill=ink)
    d.line((256, 30, 256, 230), fill=ink, width=6)
    d.rectangle((0, 0, 511, 255), outline="#7f8283", width=6)
    save_sign("hs_wc", im, 341, 256, amount=0.05, dirt=0.08)


def cloak():
    # クローク（PF 024 のハンガーと番号札の窓口、#110, #116）
    im, d = canvas(768, 256, "#1d1e20")
    ink = "#e9e6dc"
    d.line((60, 160, 128, 110, 196, 160, 60, 160), fill=ink, width=10, joint="curve")
    d.arc((112, 70, 144, 110), 180, 450, fill=ink, width=10)
    text(im, "CLOAK", 470, 100, 110, ink, "Black")
    text(im, "クローク  ¥500 / 1点", 470, 196, 40, ink, "Medium")
    save_sign("hs_cloak", im, 351, 256)


def cctv():
    # 防犯カメラ作動中（黄色地に黒、A4 縦、#113）
    im, d = canvas(256, 362, "#f2c522")
    ink = "#141414"
    d.rectangle((50, 60, 170, 110), fill=ink)
    d.polygon([(170, 70), (206, 56), (206, 124), (170, 100)], fill=ink)
    d.rectangle((96, 110, 112, 150), fill=ink)
    text(im, "防犯カメラ", 128, 210, 44, ink, "Black")
    text(im, "作動中", 128, 262, 44, ink, "Black")
    text(im, "CCTV IN OPERATION", 128, 318, 22, ink, "Bold")
    save_sign("hs_cctv", im, 361, 256)


POSTERS = [
    # 色紙、インク、見出し、出演者、日付（#118〜#122。コピー機の 1〜2 色刷り）
    ("#e9d63a", "#151515", "HOUSE", ["KAZUMA", "LENA ORTIZ", "MOTOI B2B HARU", "RESIDENTS ALL NIGHT"], "SAT 14.12"),
    ("#e7e2d6", "#c4252b", "DEEP\nNIGHT", ["SOPHIE KANE", "T.OKADA", "RYO (LIVE)"], "FRI 20.12"),
    ("#2a6fb8", "#f2efe6", "WAREHOUSE\nSESSIONS", ["NOA", "DJ MIKAMI", "OSCAR VELL"], "SAT 21.12"),
    ("#f08a3a", "#1c1c1c", "ALL NIGHT\nLONG", ["HIRO TANAKA", "MAYA", "ASTRID"], "TUE 31.12"),
    ("#d8d4c6", "#1a1a1a", "NEW YEAR\n'25", ["SPECIAL GUEST", "KAZUMA", "LENA ORTIZ"], "WED 01.01"),
    ("#e95f94", "#141414", "BASEMENT\nTAPES", ["JUN", "RIKO", "THE NORTHERN SIDE"], "FRI 10.01"),
]


def poster(i):
    paper, ink, head, names, date = POSTERS[i]
    w, h = 512, 768
    im, d = canvas(w, h, paper)
    lines = head.split("\n")
    y = 40
    for ln in lines:
        size = 180 if len(lines) == 1 else 128
        text(im, ln, w // 2, y + size // 2, size, ink, "Black", squeeze=0.62 if len(ln) > 5 else 0.8)
        y += int(size * 0.95)
    d.rectangle((36, y + 6, w - 36, y + 14), fill=ink)
    y += 50
    for nm in names:
        text(im, nm, w // 2, y, 44, ink, "Black", squeeze=0.8)
        y += 58
    text(im, date, w // 2, h - 160, 90, ink, "Black", squeeze=0.75)
    text(im, "OPEN 23:00 — ADV ¥2,500 / DOOR ¥3,000", w // 2, h - 92, 24, ink, "Bold")
    text(im, "HOUSE  1-8-3 KAIGAN  20 歳未満入場不可・要身分証", w // 2, h - 56, 20, ink, "Medium")
    a = np.asarray(im, dtype=float)
    # コピーのかすれ（インクの抜け）と、貼ったときのしわ、端のめくれ
    g = np.random.default_rng(400 + i)
    speck = g.random(a.shape[:2]) < 0.015
    a[speck] = rgb(paper)
    wrinkle = 1 - 0.08 * np.abs(np.sin(np.linspace(0, 9, h)[:, None] + 3 * noise(max(w, h), 6, 401 + i)[:h, :w]))
    a = a * wrinkle[..., None]
    a[:18, w - 60:] = a[:18, w - 60:] * 0.6
    im = Image.fromarray(np.clip(a, 0, 255).astype(np.uint8))
    save_sign(f"hs_poster_{i}", im, 410 + i, 512, amount=0.12, dirt=0.18)


def neon():
    # 「CLUB HOUSE」のネオン（参考画像）。黒い背板に径 12 mm の管、消えている所は白っぽい（#123〜#125）
    # 横 4 枚に分ける（wide_sign）
    w, h = 4 * 384, 384
    im, d = canvas(w, h, "#121214")
    # 背板のビス
    for x in range(40, w, 200):
        d.ellipse((x - 4, 18, x + 4, 26), fill="#4a4a4e")
        d.ellipse((x - 4, h - 26, x + 4, h - 18), fill="#4a4a4e")
    m = Image.new("L", (w, h))
    md = ImageDraw.Draw(m)
    f = font(250, "Medium")
    md.text((w // 2, h // 2 + 10), "CLUB HOUSE", font=f, fill=255, anchor="mm")
    # 字の形の縁だけを管にする（外形を細らせて差を取る）
    from PIL import ImageFilter
    inner = m.filter(ImageFilter.MinFilter(13))
    tube = np.asarray(m, dtype=float) - np.asarray(inner, dtype=float)
    tube = np.clip(tube, 0, 255) / 255
    a = np.asarray(im, dtype=float)
    col = rgb("#ff4fa3")
    core = rgb("#ffd6ea")
    a = a * (1 - tube[..., None]) + col * tube[..., None]
    thin = np.asarray(m.filter(ImageFilter.MinFilter(3)), float) - np.asarray(m.filter(ImageFilter.MinFilter(9)), float)
    thin = np.clip(thin, 0, 255) / 255 * 0.7
    a = a * (1 - thin[..., None]) + core * thin[..., None]
    # 管を留める金具
    for x in range(120, w - 100, 170):
        a[h // 2 - 4:h // 2 + 4, x:x + 6] = rgb("#8c8c90")
    for k in range(4):
        part = Image.fromarray(np.clip(a[:, k * 384:(k + 1) * 384], 0, 255).astype(np.uint8))
        save(f"hs_neon_{k}", np.asarray(part), None, 0.05, 256)


def stencil(name, s, sub, seed, color="#e8e2d0", bg="#34353a"):
    # 壁に吹き付けたステンシル文字（搬入口の番号、A/B の印）。下地はブロックの塗装
    im, d = canvas(512, 512, bg)
    a = np.asarray(im, dtype=float)
    a = a * (0.9 + 0.2 * cloud(512, 8, seed))[..., None]
    im = Image.fromarray(a.astype(np.uint8))
    text(im, s, 256, 230, 330 if len(s) <= 2 else 150, color, "Black")
    if sub:
        text(im, sub, 256, 440, 40, color, "Bold")
    a = np.asarray(im, dtype=float)
    # ステンシルの切れ目と吹きむら
    over = np.random.default_rng(seed).random(a.shape[:2]) < 0.04
    a[over] = rgb(color) * 0.8
    save_sign(name, Image.fromarray(np.clip(a, 0, 255).astype(np.uint8)), seed, 256, amount=0.06, dirt=0.1)


def door():
    # 鉄の扉（灰色の塗装、押し棒、上に小窓）。入れない部屋の印
    im, d = canvas(256, 512, "#5c6064")
    d.rectangle((0, 0, 255, 511), outline="#2c2e30", width=8)
    d.rectangle((90, 60, 166, 150), fill="#1b1d1f")
    d.rectangle((96, 66, 160, 144), fill="#2a3036")
    d.rectangle((28, 270, 228, 286), fill="#a9acae")
    d.rectangle((20, 300, 36, 330), fill="#2c2e30")
    a = np.asarray(im, dtype=float)
    a = a * (0.9 + 0.15 * cloud(512, 6, 501)[:512, :256])[..., None]
    a[420:, :] *= 0.85
    save_sign("hs_door", Image.fromarray(np.clip(a, 0, 255).astype(np.uint8)), 502, 256, amount=0.03, dirt=0.05)


def main():
    for f in (concrete, brick, block, beam, ceiling, foam, checker, galv, mesh, case, laminate, grille, cabinet, led,
              zinc, walnut, oak, backbar, velvet, stainless, keg, tile_white, tile_floor, hpl, quarry,
              asphalt, paving, deck, shutter, rubber, railing,
              staff_only, no_smoking, smoking_area, wc, cloak, cctv, neon, door):
        f()
    exit_sign("hs_exit_l", False)
    exit_sign("hs_exit_r", True)
    for i in range(len(POSTERS)):
        poster(i)
    stencil("hs_dock", "2", "LOADING BAY  搬入口", 511, "#f0c419")
    stencil("hs_site_a", "A", "", 512)
    stencil("hs_site_b", "B", "", 513)
    write_materials()


def write_materials():
    path = os.path.join(HERE, "materials.json")
    lines = open(path).read().rstrip().split("\n")
    assert lines[-1] == "}"
    body = [l for l in lines[1:-1] if l.strip()]
    names = {json.loads("{" + l.rstrip(",") + "}").popitem()[0]: i for i, l in enumerate(body)}
    for name, value in MATERIALS.items():
        if name in names:  # 手で足した項目（光る強さなど）は残す
            value = json.loads("{" + body[names[name]].rstrip(",") + "}")[name] | value
        line = f'  "{name}": {json.dumps(value, separators=(",", ":"))}'
        if name in names:
            body[names[name]] = line
        else:
            names[name] = len(body)
            body.append(line)
    text_ = "{\n" + ",\n".join(l.rstrip(",") for l in body) + "\n}\n"
    json.loads(text_)
    open(path, "w").write(text_)


if __name__ == "__main__":
    main()
