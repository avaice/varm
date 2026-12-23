#!/usr/bin/env python3
# 店の看板、駅のポスター、店先の絵。実物と同じ作り（灯りの入ったアクリルの箱、切り抜いた金属の字、彫った木の板、印刷物）で描く
# リポジトリ直下で実行する。字は Google Fonts（OFL）のもので、build/fonts に無ければ取ってくる
#   python3 -B crates/tools/textures/kanban.py [名前…]
#   sv3_books, sv3_bread, sv3_cafe, sv3_flower, sv3_kiosk, sv3_mall   STATION の店の看板
#   sv3_fuji, sv3_tea, sv3_bay   STATION に貼った鉄道会社のポスター
#   hs_poster_0〜5   HOUSE のクラブのポスター
#   yk_mural_0〜2   YUKIBI の湯屋の壁の、タイル絵（名前は yk_mural）
#   hl_neighbor_base, hl_shop   HILLS の、となりのビルの 1 階の店先と、珈琲店
import math
import os
import re
import sys
import urllib.request

import numpy as np
from PIL import Image, ImageDraw, ImageFont
from scipy import ndimage

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from brush import HERE, mix, noise, soft, step

FONTS = os.path.join(HERE, "../../../build/fonts")


# 書体。名前は「ファミリー」か「ファミリー:太さ」
def face(name, size):
    family, _, weight = name.partition(":")
    path = os.path.join(FONTS, family.replace(" ", "") + (f"-{weight}" if weight else "") + ".ttf")
    if not os.path.exists(path):
        os.makedirs(FONTS, exist_ok=True)
        ask = "https://fonts.googleapis.com/css2?family=" + family.replace(" ", "+") + (f":wght@{weight}" if weight else "")
        css = urllib.request.urlopen(ask).read().decode()
        urllib.request.urlretrieve(re.search(r"url\((https://fonts\.gstatic\.com/[^)]+)\)", css)[1], path)
    return ImageFont.truetype(path, max(4, int(size)))


# 見る人は看板を下から見上げるので、字の手前の面は奥行きの 0.32 倍だけ上へずれ、下の側面が見える
RISE = 0.32


# 1 枚の板。場所は m（左上が 0、下が正）、k は 1 m の画素数
class Board:
    def __init__(self, wide, tall, k=560):
        self.wide, self.tall, self.k = wide, tall, k
        self.shape = (int(tall * k), int(wide * k))
        self.y, self.x = (np.mgrid[0:self.shape[0], 0:self.shape[1]] + 0.5) / k
        self.p = np.zeros((*self.shape, 3))
        self.glow = np.zeros(self.shape)

    # 字の形（0〜1）。y は字の高さの真ん中。at は x が左端 l、真ん中 m、右端 r のどれか
    def letters(self, text, x, y, em, font, at="m", gap=0.0, down=False, squeeze=1.0, slant=0.0):
        f, k = face(font, em * self.k), self.k
        if down:
            size = int(em * k * 1.3)
            image = Image.new("L", (size, int((em + gap) * k * len(text) + size)))
            for i, c in enumerate(text):
                a, b, e, g = f.getbbox(c)
                if c in "。、":                                 # 縦書きの句読点は、ますの右上に置く
                    ImageDraw.Draw(image).text((size / 2 + f.size * 0.42 - e, (em + gap) * k * i + size / 2 + f.size * 0.02 - b), c, font=f, fill=255)
                    continue
                ImageDraw.Draw(image).text((size / 2 - (a + e) / 2, (em + gap) * k * (i + 0.5) + size / 2 - f.size * 0.5 - (f.getbbox("国")[1] + f.getbbox("国")[3] - f.size) / 2), c, font=f, fill=255)
        else:
            long = sum(f.getlength(c) + gap * k for c in text) if gap else f.getlength(text)
            image = Image.new("L", (int(long + em * k), int(em * k * 2)))
            pen = em * k * 0.4
            if gap:
                for c in text:
                    ImageDraw.Draw(image).text((pen, em * k * 0.4), c, font=f, fill=255)
                    pen += f.getlength(c) + gap * k
            else:
                ImageDraw.Draw(image).text((pen, em * k * 0.4), text, font=f, fill=255)
        image = image.crop(image.getbbox())
        if slant:
            grow = int(abs(slant) * image.height)
            image = image.transform((image.width + grow, image.height), Image.AFFINE, (1, slant, -grow if slant > 0 else 0, 0, 1, 0), Image.BICUBIC)
        if squeeze != 1:
            image = image.resize((max(1, int(image.width * squeeze)), image.height), Image.LANCZOS)
        return self.place(np.asarray(image, float) / 255, x, y, at)

    # 小さな絵を、板の大きさの表の (x, y) に置く
    def place(self, form, x, y, at="m"):
        out = np.zeros(self.shape)
        left, top = int(x * self.k - form.shape[1] * {"l": 0, "m": 0.5, "r": 1}[at]), int(y * self.k - form.shape[0] / 2)
        a, c = max(0, left), max(0, top)
        b, d = min(self.shape[1], left + form.shape[1]), min(self.shape[0], top + form.shape[0])
        if a < b and c < d:
            out[c:d, a:b] = form[c - top:d - top, a - left:b - left]
        return out

    def box(self, x0, y0, x1, y1, round_=0.0):
        cx, cy, hx, hy = (x0 + x1) / 2, (y0 + y1) / 2, (x1 - x0) / 2 - round_, (y1 - y0) / 2 - round_
        dx, dy = np.abs(self.x - cx) - hx, np.abs(self.y - cy) - hy
        far = round_ - np.hypot(np.maximum(dx, 0), np.maximum(dy, 0)) - np.minimum(np.maximum(dx, dy), 0)
        return np.clip(far * self.k + 0.5, 0, 1)

    def disc(self, cx, cy, r):
        return np.clip((r - np.hypot(self.x - cx, self.y - cy)) * self.k + 0.5, 0, 1)

    def lay(self, mask, color, part=1.0):
        self.p = mix(self.p, color, np.clip(mask, 0, 1) * part)

    # 貼った色の紙（カッティングシート）。裏から光が透ける板では、濃い色ほど光らない
    def vinyl(self, mask, color):
        self.lay(mask, np.asarray(color, float) * (1 + 0.02 * noise(self.shape, 60, 7))[..., None], 0.985)
        edge = np.clip(mask - np.roll(mask, 1, 0), 0, 1)
        self.lay(edge, (255, 255, 255), 0.10)

    # 板から浮かせて付けた、厚みのある字。上からの灯りで、下に影が落ちる
    def raised(self, mask, thick, front, side, away=0.0, shade=0.62, shine=0.5, light=0.0):
        k = self.k
        drop = (thick + away)
        far = np.roll(mask, int(drop * 0.95 * k), 0)
        self.p *= (1 - shade * np.clip(soft(far, max(0.8, drop * 0.24 * k)), 0, 1))[..., None]
        self.p *= (1 - 0.40 * np.clip(soft(mask, max(1.0, drop * 0.55 * k)), 0, 1))[..., None]
        up = max(1, int(thick * RISE * k))
        base = np.roll(mask, -int(away * RISE * k), 0)
        whole = ndimage.maximum_filter1d(base, up + 1, axis=0, origin=(up + 1) // 2 - (0 if (up + 1) % 2 else 1))
        top = np.roll(base, -up, 0)
        self.lay(whole, side)
        self.glow *= 1 - whole
        self.lay(top, front(top) if callable(front) else front)
        above, below = np.clip(top - np.roll(top, 1, 0), 0, 1), np.clip(top - np.roll(top, -1, 0), 0, 1)
        self.lay(above, (255, 252, 244), shine)
        self.lay(below, (0, 0, 0), 0.25)
        if light:
            self.glow = np.maximum(self.glow, top * light)
        return top

    # 板に彫り込んだ字。底に色を差す。上からの灯りなので、上の斜面は暗く、下の斜面は明るい
    def carved(self, mask, deep, fill, part=0.92):
        inside = ndimage.distance_transform_edt(mask > 0.5) / self.k
        height = -np.minimum(inside, deep)
        slope = ndimage.sobel(soft(height, 1.2), axis=0) * self.k / 8
        light = np.clip(1 + 0.75 * slope, 0.35, 1.5)
        fill = np.asarray(fill, float) * np.ones((*self.shape, 3))
        self.lay(mask, np.clip(fill * light[..., None], 0, 255), part)
        rim = np.clip(np.roll(mask, 1, 0) - mask, 0, 1)
        self.lay(rim, (255, 236, 200), 0.35)

    # アルミの枠。上の面は明るく、下の面は暗い
    def frame(self, w, color=(176, 178, 178), seed=5):
        x, y = self.x, self.y
        far = np.minimum(np.minimum(x, self.wide - x), np.minimum(y, self.tall - y))
        on = np.clip((w - far) * self.k + 0.5, 0, 1)
        across = np.clip(far / w, 0, 1)
        flat = (y < x) & (y < self.wide - x) & (y < self.tall / 2)
        low = (self.tall - y < x) & (self.tall - y < self.wide - x) & ~flat
        tone = np.where(flat, 1.10, np.where(low, 0.72, 0.90)) * (0.86 + 0.28 * np.sin(across * math.pi) ** 0.7)
        metal = np.asarray(color, float) * (tone * (1 + 0.03 * noise(self.shape, (60, 1.5), seed)))[..., None]
        inner = np.clip(1 - np.clip(far - w, 0, 1) / 0.018, 0, 1) * (far > w)
        self.p *= (1 - 0.45 * inner ** 1.5)[..., None]
        self.lay(on, metal)
        self.glow *= 1 - on
        miter = np.minimum(np.abs(np.minimum(x, self.wide - x) - np.minimum(y, self.tall - y)), 1) * self.k
        self.lay(on * np.clip(1.2 - miter, 0, 1) * (np.minimum(x, self.wide - x) < w), (70, 72, 74), 0.7)

    def screw(self, x, y, r=0.007, color=(190, 188, 182)):
        self.p *= (1 - 0.5 * np.clip(soft(np.roll(self.disc(x, y, r * 1.15), int(r * 0.5 * self.k), 0), r * 0.4 * self.k), 0, 1))[..., None]
        on = self.disc(x, y, r)
        tone = 1.0 - 0.45 * (self.y - y) / r
        self.lay(on, np.asarray(color, float) * tone[..., None])
        self.lay(self.disc(x, y, r) * (np.abs((self.x - x) * 0.8 + (self.y - y) * 0.6) < r * 0.16), (60, 58, 56), 0.8)

    # 天井の灯りが、上から当たってできる明るい所
    def pools(self, spots, wide=0.62, low=0.55):
        light = np.zeros(self.shape)
        for x in spots:
            light += np.exp(-((self.x - x) / (wide * (0.55 + 0.5 * self.y / self.tall))) ** 2) * np.exp(-((self.y - 0.18 * self.tall) / (0.85 * self.tall)) ** 2)
        self.p *= (low + (1.18 - low) * np.clip(light, 0, 1.15))[..., None]
        return light

    # 上に積もった埃と、下へ流れた汚れ
    def worn(self, seed, dust=0.10, runs=0.10):
        run = np.clip(noise(self.shape, (4, 260), seed), 0, 3) / 3
        self.p *= (1 - runs * run * (0.4 + 0.6 * self.y / self.tall))[..., None]
        self.lay(np.exp(-self.y / 0.018) * (0.7 + 0.3 * noise(self.shape, 30, seed + 1)), (150, 144, 134), dust)
        self.p *= (1 + 0.012 * noise(self.shape, 1.2, seed + 2))[..., None]

    def save(self, name, size, glow=(64, 16), kind="jpg"):
        picture = Image.fromarray(np.clip(self.p, 0, 255).astype(np.uint8)).resize(size, Image.LANCZOS)
        old = os.path.join(HERE, f"{name}.{'png' if kind == 'jpg' else 'jpg'}")
        if os.path.exists(old):
            os.remove(old)
        picture.save(os.path.join(HERE, f"{name}.{kind}"), **({"quality": 94, "subsampling": 0} if kind == "jpg" else {"optimize": True}))
        if glow:
            mask = Image.fromarray((np.clip(self.glow, 0, 1) ** (1 / 2.2) * 255).astype(np.uint8))
            mask.resize(glow, Image.BOX).save(os.path.join(HERE, f"{name}.glow.png"), optimize=True)
        print(name, size)


# ---- 板の材料 ----

# 横に木目の走る板。丸太を縦に切った形から、年輪の縞を作る
def wood(b, tone, seed, boards=1, ring=0.011, line=0.30, gap=0.004):
    rng = np.random.default_rng(seed)
    t = b.tall / boards
    grain = noise(b.shape, (420, 1.6), seed) * 0.6 + noise(b.shape, (90, 1.0), seed + 1) * 0.4
    sway, bend = noise(b.shape, (900, 90), seed + 2), noise(b.shape, (500, 26), seed + 3)
    out, dark = np.zeros((*b.shape, 3)), np.zeros(b.shape)
    for i in range(boards):
        at = slice(int(i * t * b.k), int((i + 1) * t * b.k) if i < boards - 1 else b.shape[0])
        x, y = b.x[at] + rng.uniform(0, 50), b.y[at] - (i + 0.5) * t
        heart = t * rng.uniform(-0.45, 0.45)
        deep = 0.035 + 0.030 * np.sin(x * rng.uniform(0.7, 1.3) + rng.uniform(0, 6)) + 0.02 * sway[at]
        far = np.hypot(y - heart + 0.010 * sway[at] + 0.004 * bend[at], deep)
        phase = (far / ring + 0.2 * bend[at]) % 1
        late = step(0.35, 0.92, phase) * (1 - step(0.92, 1.0, phase))
        base = np.asarray(tone, float) * rng.uniform(0.88, 1.10) * (1 + np.array([0.02, 0, -0.03]) * rng.normal())
        out[at] = base * (1 - line * late + 0.05 * grain[at])[..., None]
        if boards > 1:
            edge = np.minimum(y + t / 2, t / 2 - y)
            dark[at] = np.clip(1 - edge / gap, 0, 1) + 0.25 * np.clip(1 - edge / (gap * 3), 0, 1)
    return out * (1 - 0.8 * np.clip(dark, 0, 1))[..., None]


# 灯りの入った乳白のアクリル。中の蛍光灯の列の所が、わずかに明るい
def acrylic(b, color, tubes, seams=(), seed=11):
    light = np.zeros(b.shape)
    for y in tubes:
        light += np.exp(-((b.y - y) / 0.10) ** 2) * step(0.03, 0.22, b.x) * step(0.03, 0.22, b.wide - b.x)
    light = 0.86 + 0.13 * np.clip(light, 0, 1.1) + 0.006 * noise(b.shape, 160, seed)
    b.p = np.asarray(color, float) * light[..., None]
    b.glow = light * 0.9
    for x in seams:
        b.p *= (1 - 0.35 * np.exp(-((b.x - x) / 0.0022) ** 2))[..., None]


# 下地を塗った金属の板。継ぎ目とねじ
def sheet(b, color, seams, seed, dents=0.02):
    b.p = np.asarray(color, float) * (1 + dents * noise(b.shape, 220, seed) + 0.008 * noise(b.shape, 2, seed + 1))[..., None]
    for x in seams:
        b.p *= (1 - 0.6 * np.exp(-((b.x - x) / 0.0025) ** 2))[..., None]
        b.p *= (1 + 0.12 * np.exp(-((b.x - x - 0.005) / 0.0025) ** 2))[..., None]


# ---- STATION の店 ----

# 本屋。蛍光灯の入ったアクリルの箱に、切った色紙を貼ったもの
def books():
    b = Board(4.6, 1.14)
    acrylic(b, (252, 249, 240), (0.20, 0.57, 0.94), (1.06, 2.83))
    b.vinyl(b.box(0, 0, 1.06, 1.14), (196, 34, 30))
    b.vinyl(b.letters("本", 0.55, 0.57, 0.80, "Zen Kaku Gothic New:900"), (252, 246, 236))
    b.vinyl(b.letters("竹取書房", 2.42, 0.57, 0.60, "Shippori Mincho B1:800", gap=0.015), (34, 30, 30))
    for i, line in enumerate(("雑誌・文庫", "コミック", "文房具")):
        b.vinyl(b.letters(line, 3.80, 0.30 + i * 0.27, 0.145, "Zen Maru Gothic:900", "l"), (28, 58, 128))
    b.glow *= 0.30 + 0.70 * (b.p.mean(2) / 250) ** 0.9
    b.frame(0.028)
    for x in (0.3, 1.5, 2.7, 3.9):
        b.screw(x, 0.014, 0.005)
        b.screw(x, 1.126, 0.005)
    b.worn(21, 0.12, 0.05)
    b.save("sv3_books", (1024, 256))


# パン屋。オークの板に、黒い鉄を切り抜いた字
def bread():
    b = Board(4.6, 1.14)
    b.p = wood(b, (214, 172, 118), 31, boards=6, ring=0.012, line=0.22)
    light = b.pools((0.75, 2.3, 3.85), 0.75, 0.74)
    iron = lambda top: np.array((44, 41, 40.0)) * (1.1 + 0.10 * noise(b.shape, 8, 33))[..., None]
    main = b.letters("麦三昧", 2.62, 0.62, 0.70, "Zen Antique Soft", gap=0.10)
    small = b.letters("石窯パン", 1.24, 0.57, 0.20, "Zen Antique Soft", down=True, gap=0.03)
    ear = np.zeros(b.shape)                              # 麦の穂
    for side in (-1, 1):
        for i in range(6):
            cx, cy = 0.66 + side * 0.055, 0.30 + i * 0.085
            u, v = (b.x - cx) * math.cos(0.5 * side) + (b.y - cy) * math.sin(0.5 * side), -(b.x - cx) * math.sin(0.5 * side) + (b.y - cy) * math.cos(0.5 * side)
            ear = np.maximum(ear, np.clip((1 - np.hypot(u / 0.030, v / 0.062)) * 0.03 * b.k + 0.5, 0, 1))
            ear = np.maximum(ear, np.clip((0.004 - np.abs(b.x - cx - side * (0.02 + 0.45 * (cy - 0.05 - b.y)))) * b.k + 0.5, 0, 1) * (b.y < cy - 0.03) * (b.y > cy - 0.19) * (i < 3))
    ear = np.maximum(ear, np.clip((0.008 - np.abs(b.x - 0.66)) * b.k + 0.5, 0, 1) * (b.y > 0.26) * (b.y < 0.94))
    b.raised(np.clip(main + small + ear, 0, 1), 0.012, iron, (24, 22, 22), away=0.022, shine=0.28)
    b.glow = 0.16 * np.clip(light, 0, 1)
    b.worn(35, 0.06, 0.05)
    b.save("sv3_bread", (1024, 256))


# 茶房。耳の付いた一枚板に、筆の字を彫って、胡粉を差したもの
def cafe():
    b = Board(4.6, 1.14)
    b.p = np.array((58, 74, 58.0)) * (1 + 0.05 * noise(b.shape, 5, 41) + 0.04 * noise(b.shape, 90, 42) + 0.03 * noise(b.shape, 1.5, 43))[..., None]    # 聚楽の塗り壁
    wave = lambda seed: 0.022 * noise(b.shape, (700, 4000), seed)[0] + 0.006 * noise(b.shape, (120, 4000), seed + 1)[0]
    top, low = 0.135 + wave(44), 1.00 + wave(46)
    slab = np.clip(np.minimum(np.minimum(b.y - top, low - b.y), np.minimum(b.x - 0.30, 4.30 - b.x)) * b.k + 0.5, 0, 1)
    grain = wood(b, (150, 98, 56), 47, 1, ring=0.020, line=0.40)
    bark = np.clip(1 - np.minimum(b.y - top, low - b.y) / 0.028, 0, 1)
    grain = mix(grain, (62, 40, 24), bark * 0.85)
    b.raised(slab, 0.045, grain, (54, 34, 20), away=0.01, shine=0.12)
    b.pools((1.2, 3.1), 0.95, 0.62)
    b.carved(b.letters("茶房", 1.42, 0.555, 0.66, "Yuji Boku", gap=0.05), 0.016, (240, 232, 212))
    b.carved(b.letters("葵", 2.92, 0.555, 0.74, "Yuji Boku"), 0.016, (240, 232, 212))
    for i, word in enumerate(("珈琲", "甘味")):
        b.carved(b.letters(word, 4.02 - i * 0.23, 0.555, 0.17, "Yuji Boku", down=True, gap=0.05), 0.006, (228, 196, 120))
    for x in (0.52, 4.18):                               # 吊り金具
        b.raised(b.box(x - 0.02, 0.0, x + 0.02, 0.20), 0.006, (46, 44, 42), (24, 23, 22), shine=0.3)
        b.screw(x, 0.17, 0.009, (90, 86, 80))
    b.glow = 0.14 * np.clip(slab, 0, 1)
    b.worn(49, 0.05, 0.05)
    b.save("sv3_cafe", (1024, 256))


# 花屋。白く塗った羽目板に、看板屋がペンキで書いた字。両わきに描いた花
def flower():
    b = Board(4.6, 1.14)
    grain = wood(b, (232, 226, 210), 51, boards=8, ring=0.012, line=0.07)
    bare = np.clip(noise(b.shape, (160, 5), 52) - 2.1, 0, 1)
    b.p = mix(grain, (172, 146, 112), bare * 0.8)
    green, shade = (24, 84, 58), (150, 178, 150)
    main = np.clip(b.letters("花", 1.62, 0.57, 0.74, "Kiwi Maru") + b.letters("かおる", 2.86, 0.62, 0.50, "Kiwi Maru", gap=0.02), 0, 1)
    main = np.clip(ndimage.maximum_filter(main, 7), 0, 1)
    b.lay(np.roll(np.roll(main, 9, 0), 9, 1), shade, 0.85)
    brush = 0.95 + 0.05 * noise(b.shape, (90, 3), 53)
    b.lay(main, np.array(green, float) * (1 + 0.10 * noise(b.shape, (120, 3), 54))[..., None], brush)
    rng = np.random.default_rng(55)
    for side, cx in ((1, 0.55), (-1, 4.05)):             # 描いた花と葉
        for i in range(26):
            a, r = rng.uniform(0, math.tau), rng.uniform(0.08, 0.40)
            x, y, turn = cx + math.cos(a) * r, 0.58 + math.sin(a) * r * 0.95, rng.uniform(0, math.tau)
            u, v = (b.x - x) * math.cos(turn) + (b.y - y) * math.sin(turn), -(b.x - x) * math.sin(turn) + (b.y - y) * math.cos(turn)
            leaf = np.clip((0.030 * np.clip(1 - (u / 0.10) ** 2, 0, 1) - np.abs(v)) * b.k + 0.5, 0, 1)
            tone = np.array([(60, 112, 66), (88, 134, 78), (44, 92, 62)][i % 3], float)
            b.lay(leaf, tone * (1 + 0.35 * np.sign(v) * 0.4 - 0.25 * np.exp(-(v / 0.002) ** 2))[..., None], 0.93)
        for i in range(9):
            a, r = i * 2.39996 + side, 0.075 + 0.030 * i
            x, y, big = cx + math.cos(a) * r, 0.57 + math.sin(a) * r * 0.95, rng.uniform(0.062, 0.098)
            tone = np.array([(206, 62, 84), (236, 150, 164), (244, 214, 130), (226, 96, 78), (242, 232, 220)][i % 5], float)
            u, v = (b.x - x) / big, (b.y - y) / big
            far, way = np.hypot(u, v), np.arctan2(v, u)
            edge = 0.90 + 0.08 * np.cos(way * 5 + i)
            petal = np.abs(np.sin(way * 1.5 + far * 7.5 + i))              # 巻いた花びら
            on = np.clip((edge - far) * big * b.k + 0.5, 0, 1)
            b.p *= (1 - 0.35 * np.clip(soft(np.roll(on, 6, 0), 5), 0, 1))[..., None]
            b.lay(on, np.clip(tone * (0.72 + 0.42 * petal ** 0.7 - 0.22 * np.exp(-(far / 0.25) ** 2) - 0.12 * v)[..., None], 0, 255), 0.96)
    light = b.pools((0.9, 2.3, 3.7), 0.8, 0.72)
    b.glow = 0.20 * np.clip(light, 0, 1)
    for x in (0.06, 2.3, 4.54):
        for y in (0.07, 0.36, 0.64, 0.93, 1.08):
            b.screw(x, y, 0.005, (205, 200, 186))
    b.worn(57, 0.08, 0.07)
    b.save("sv3_flower", (1024, 256))


# コンビニ。色の帯の入った、灯りの箱
def kiosk():
    b = Board(3.84, 1.14)
    acrylic(b, (250, 250, 246), (0.22, 0.57, 0.92), (1.92,), 61)
    for y0, y1, c in ((0, 0.21, (0, 122, 104)), (0.225, 0.275, (244, 178, 28)), (0.86, 0.91, (228, 92, 30)), (0.925, 1.14, (0, 122, 104))):
        b.vinyl(b.box(-1, y0, 9, y1), c)
    b.vinyl(b.letters("ハッピーユーティル", 1.92, 0.565, 0.375, "RocknRoll One", squeeze=1.04), (0, 104, 90))
    for i, word in enumerate(("酒", "たばこ", "ＡＴＭ", "宅配便")):
        b.vinyl(b.letters(word, 1.30 + i * 0.42, 1.035, 0.105, "Zen Kaku Gothic New:900", "m"), (252, 250, 244))
    b.glow *= 0.32 + 0.68 * (b.p.mean(2) / 250) ** 0.9
    b.frame(0.026)
    b.worn(63, 0.12, 0.04)
    b.save("sv3_kiosk", (1024, 256))


# モールの入口。暗い石の壁に、ステンレスの箱文字。字の裏から、壁へ光が回る
def mall():
    b = Board(4.2, 0.98)
    speck = noise(b.shape, 2.2, 71)
    b.p = np.array((66, 63, 60.0)) * (1 + 0.10 * speck + 0.06 * noise(b.shape, 40, 72) + 0.16 * (noise(b.shape, 3, 73) > 2.2))[..., None]
    for x in (1.05, 2.10, 3.15):
        b.p *= (1 - 0.7 * np.exp(-((b.x - x) / 0.003) ** 2))[..., None]
    b.p *= (1 - 0.7 * np.exp(-((b.y - 0.49) / 0.003) ** 2))[..., None]
    mark = b.letters("KINGMALL", 2.1, 0.50, 0.60, "Jost:500", gap=0.045)
    mark = np.clip(ndimage.maximum_filter(mark, 5), 0, 1)
    halo = 0.75 * soft(mark, 0.020 * b.k) + 0.55 * soft(mark, 0.060 * b.k)
    b.p += np.array((255, 214, 150.0)) * np.clip(halo, 0, 1)[..., None] * 0.80
    b.glow = np.clip(halo, 0, 1) * 0.62
    steel = lambda top: np.array((196, 196, 194.0)) * (0.80 + 0.30 * np.cos((b.y - 0.40) * 7) ** 2 + 0.05 * noise(b.shape, (90, 1.2), 74))[..., None]
    b.raised(mark, 0.035, steel, (104, 100, 94), away=0.015, shade=0.0, shine=0.75)
    b.worn(76, 0.05, 0.04)
    b.save("sv3_mall", (1024, 256))


# ---- ポスター ----

# 紙に刷った絵。写真のような景色の上に、字を組む
class Print(Board):
    def __init__(self, wide, tall, k=560):
        super().__init__(wide, tall, k)
        self.u, self.v = self.x / wide, self.y / tall

    def ink(self, mask, color, part=1.0):
        self.lay(mask, color, part)

    def line(self, text, x, y, em, color, font="BIZ UDPGothic:400", at="l", **more):
        self.ink(self.letters(text, x, y, em, font, at, **more), color)

    # 額。アルミの枠と、紙のふちの影。ガラスに天井の灯りがうっすら映る
    def hang(self, name, size, frame=0.032, glow=0.62):
        self.p *= (1 + 0.010 * noise(self.shape, 1.3, 90))[..., None]
        self.p = np.clip(self.p, 0, 255) * 0.965 + 6
        self.glow = np.full(self.shape, glow)
        self.frame(frame, (168, 170, 170))
        self.save(name, size, (32, 64))


def sky(b, low, high, horizon, cloud, seed, lit=(255, 250, 244)):
    up = np.clip((horizon - b.v) / horizon, 0, 1)
    b.p = mix(np.array(low, float), np.array(high, float), up ** 0.75) * np.ones((*b.shape, 1))
    depth = 1 / (up + 0.10)
    warp = noise(b.shape, (420, 90), seed) + 0.6 * noise(b.shape, (150, 36), seed + 1) + 0.35 * noise(b.shape, (50, 16), seed + 2)
    veil = step(0.3, 2.4, warp + 0.25 * depth - 0.6) * cloud * step(0.0, 0.12, up)
    b.p = mix(b.p, np.array(lit, float), veil)


# 富士山。山頂から広がる谷と尾根に、左からの日が当たる。(cx, top) が山頂、foot が裾の高さ
def fuji(b, cx, top, foot, wide, seed, snow=0.42, haze=0.30, air=(176, 200, 222), rock=((92, 84, 92), (48, 50, 66)), white=((255, 252, 246), (150, 170, 206))):
    x, y = (b.x - cx) / wide, (b.y - top) / (foot - top)
    crest = 0.020 * noise(b.shape, (60, 4000), seed)[0] + 0.012 * noise(b.shape, (16, 4000), seed + 1)[0]
    edge = 0.080 + 0.92 * np.clip(y, 0, 1) ** 1.30                    # 裾の広い、なだらかな線
    inside = (y > crest * np.clip(1 - np.abs(x) / 0.08, 0, 1) - 0.0) & (np.abs(x) < edge)
    way = np.arcsin(np.clip(x / np.maximum(edge, 1e-3), -1, 1))       # 山頂から見た向き
    rib = np.zeros(b.shape)
    rows, cols = b.shape
    for i, (count, size) in enumerate(((9, 1.0), (21, 0.6), (47, 0.34), (97, 0.2))):
        table = noise((512, 1024), (1024 / count / 2.2, 90), seed + 5 + i)
        a = ((way / math.pi + 0.5) * 900 + 18 * np.sin(y * 9 + i)).astype(int) % 1024
        rib += size * table[np.clip((y * 500).astype(int), 0, 511), a]
    slope = np.gradient(rib, axis=1) * b.k * 0.010
    light = np.clip(0.52 - 0.52 * np.sin(way) - 0.42 * slope, 0.0, 1.0)
    rocky = mix(np.array(rock[1], float), np.array(rock[0], float), light)
    snowy = mix(np.array(white[1], float), np.array(white[0], float), step(0.10, 0.75, light))
    line = snow + 0.10 * rib + 0.03 * noise(b.shape, 7, seed + 20)
    body = mix(rocky, snowy, step(-0.05, 0.05, line - y))
    body = mix(body, np.array(air, float), np.clip(haze + 0.55 * y ** 2, 0, 0.92))
    b.p = mix(b.p, body, ndimage.gaussian_filter(inside.astype(float), 0.7))


# 木の茂った丘。上の端は木の頭でぎざぎざになる
def hills(b, base, rise, tone, seed, haze=0.0, air=(176, 200, 222)):
    line = base - rise * (0.5 + 0.5 * np.clip(noise(b.shape, (330, 4000), seed)[0] * 0.6, -1, 1)) - 0.004 * noise(b.shape, (5, 4000), seed + 1)[0]
    on = np.clip((b.y - line) * b.k + 0.5, 0, 1)
    leaf = 1 + 0.26 * noise(b.shape, (7, 5), seed + 2) + 0.16 * noise(b.shape, 22, seed + 3)
    shade = 1 - 0.45 * np.clip((b.y - line) / 0.25, 0, 1)
    b.p = mix(b.p, mix(np.array(tone, float) * (leaf * shade)[..., None], np.array(air, float), haze), on)


# y = level から下を水面にする。上の景色を逆さに映し、さざ波で横へ揺らす
def water(b, level, tone, seed, clear=0.72):
    row = int(level * b.k)
    deep = np.arange(b.shape[0] - row) / b.k
    wave = noise((b.shape[0] - row, b.shape[1]), (90, 5), seed) + 0.6 * noise((b.shape[0] - row, b.shape[1]), (30, 2.4), seed + 1)
    ys = np.clip(row - 1 - (deep[:, None] * b.k * 0.92 + wave * (3 + deep[:, None] * 46)).astype(int), 0, row - 1)
    xs = np.clip(np.arange(b.shape[1])[None] + (wave * 2).astype(int), 0, b.shape[1] - 1)
    face = b.p[ys, xs]
    b.p[row:] = mix(np.array(tone, float), face, clear - 0.35 * np.clip(deep / deep[-1], 0, 1)[:, None] ** 1.5 * np.ones(b.shape[1])) * (1 + 0.05 * wave)[..., None]


# 鉄道会社のポスターの下の帯。白い紙に、会社の印と、日付や問い合わせ先の細かい字
def band(b, y, title, notes, color):
    b.ink(b.box(-1, y, 9, 9), (247, 246, 242))
    b.ink(b.disc(0.135, y + 0.105, 0.052), color)
    b.ink(b.box(0.110, y + 0.075, 0.160, y + 0.135), (247, 246, 242))
    b.ink(b.box(0.122, y + 0.088, 0.148, y + 0.110), color)
    b.line("駿府鉄道", 0.205, y + 0.085, 0.056, (34, 34, 36), "Zen Kaku Gothic New:900")
    b.line("SUNPU RAILWAY", 0.207, y + 0.135, 0.023, (60, 60, 62), "Arimo:500")
    b.line(title, b.wide - 0.09, y + 0.072, 0.036 if b.wide < 1.6 else 0.044, (34, 34, 36), "BIZ UDPGothic:700", "r")
    for i, note in enumerate(notes):
        b.line(note, b.wide - 0.09, y + 0.124 + i * 0.030, 0.0215, (70, 70, 72), at="r")


def fujiposter():
    b = Print(1.42, 2.17)
    sky(b, (214, 226, 232), (52, 108, 178), 0.60, 0.75, 101)
    fuji(b, 0.80, 0.70, 1.52, 1.10, 111)
    hills(b, 1.50, 0.13, (66, 92, 84), 131, 0.45)
    hills(b, 1.54, 0.07, (42, 70, 44), 135, 0.12)
    water(b, 1.545, (40, 70, 92), 141)
    b.line("富士を仰ぐ。", 0.24, 0.62, 0.135, (255, 255, 252), "Shippori Mincho B1:800", "m", down=True, gap=0.022)
    b.line("冬の朝は、いちばん近く見える。", 0.405, 0.555, 0.044, (255, 255, 252), "Shippori Mincho B1:800", "m", down=True, gap=0.012)
    band(b, 1.93, "駿河の旅　冬の日帰りきっぷ　おとな 2,610 円", ("発売　12 月 1 日 〜 2 月 28 日　利用　12 月 8 日 〜 3 月 2 日", "普通列車の自由席が 1 日乗り降り自由　特急列車は別に特急券が必要です", "お求めは　駅のきっぷうりば・指定席券売機で"), (0, 104, 82))
    b.hang("sv3_fuji", (512, 1024))


def tea():
    b = Print(1.42, 2.17)
    sky(b, (236, 232, 214), (112, 164, 206), 0.42, 0.55, 201)
    fuji(b, 0.52, 0.42, 0.98, 0.92, 211, haze=0.42, air=(204, 214, 216))
    hills(b, 0.96, 0.10, (74, 106, 82), 231, 0.45, (204, 214, 216))
    hills(b, 1.01, 0.06, (56, 92, 46), 235, 0.12, (204, 214, 216))
    level = 0.985 + 0.05 * np.sin(b.x * 2.2 + 0.4)                    # 茶畑。丸く刈った畝が、奥へ続く
    down = np.clip(b.y - level, 1e-4, None)
    far = 0.42 / down
    across = (b.x - 0.30) * far * 2.1 + 0.9 * np.sin(far * 0.55)
    part = across / 1.5
    lane = np.abs((part % 1) - 0.5) * 2                               # 0 が畝の真ん中、1 が谷
    dome = np.sqrt(np.clip(1 - (lane / 0.86) ** 2, 0, 1))
    side = np.where((part % 1) < 0.5, 1, -1) * lane
    fine = np.clip(1.6 - far * 0.18, 0.15, 1)
    grain = noise(b.shape, (3.4, 2.6), 241) * 0.6 + noise(b.shape, (9, 6), 242) * 0.4
    light = 0.34 + 0.62 * dome + 0.24 * side
    tone = mix((22, 48, 22), (116, 156, 58), np.clip(light, 0, 1)) * (1 + 0.24 * grain * fine)[..., None]
    tone = mix(tone, (186, 206, 104), np.clip(dome - 0.55, 0, 1) * np.clip(grain - 0.5, 0, 1) * fine * 0.9)
    tone = mix(tone, (34, 40, 22), step(0.84, 0.95, lane) * 0.9)
    tone = mix(tone, (170, 196, 150), np.clip((far - 2.6) / 9, 0, 0.6))
    b.p = mix(b.p, tone, np.clip((b.y - level) * b.k + 0.5, 0, 1))
    b.line("新茶の季節。", 1.20, 0.50, 0.125, (28, 52, 38), "Shippori Mincho B1:800", "m", down=True, gap=0.016)
    b.line("八十八夜の、朝いちばんの葉。", 1.055, 0.455, 0.040, (28, 52, 38), "Shippori Mincho B1:800", "m", down=True, gap=0.010)
    band(b, 1.93, "駿河 新茶まつり　4 月 27 日（日）・ 28 日（月・振休）", ("会場　牧ノ原 茶の郷ひろば　駿府駅から普通列車と臨時バスで 52 分", "茶摘み体験（当日受付、先着 200 名）　手もみ実演　新茶の量り売り", "主催　駿河新茶まつり実行委員会　後援　駿府市・駿府市観光協会"), (44, 110, 48))
    b.hang("sv3_tea", (512, 1024))


def bay():
    b = Print(1.8, 2.7, 460)
    sky(b, (250, 176, 104), (84, 84, 146), 0.56, 0.9, 301, (255, 206, 164))
    b.p = mix(b.p, (255, 232, 176), np.exp(-((b.x - 0.46) ** 2 + (b.y - 1.36) ** 2) / 0.16) * 0.85)
    b.ink(np.clip((0.062 - np.hypot(b.x - 0.46, b.y - 1.36)) * b.k * 0.6 + 0.5, 0, 1), (255, 248, 222))
    fuji(b, 1.16, 0.98, 1.52, 1.02, 311, haze=0.55, air=(206, 142, 130), rock=((120, 84, 96), (74, 62, 92)), white=((255, 214, 178), (176, 150, 184)))
    hills(b, 1.51, 0.05, (76, 60, 80), 331, 0.35, (206, 142, 130))
    water(b, 1.52, (60, 58, 98), 341, 0.80)
    deep = np.clip(b.y - 1.52, 0, None)
    spark = np.clip(noise(b.shape, (26, 2.2), 351) + 0.4 * noise(b.shape, (8, 1.6), 352) - 0.9, 0, 1)
    b.p = mix(b.p, (255, 226, 160), np.clip(spark * np.exp(-((b.x - 0.46) / (0.05 + 0.42 * deep)) ** 2) * (deep > 0) * 1.5, 0, 0.95))
    for x, y, s in ((1.02, 1.60, 1.0), (1.42, 1.575, 0.6)):           # 沖の釣り舟
        hull = (np.abs(b.x - x) < 0.075 * s * (1 - 0.6 * np.clip((b.y - y) / (0.022 * s), 0, 1))) & (b.y > y) & (b.y < y + 0.022 * s)
        cabin = (np.abs(b.x - x + 0.012 * s) < 0.018 * s) & (b.y > y - 0.026 * s) & (b.y <= y)
        mast = (np.abs(b.x - x - 0.03 * s) < 0.0024) & (b.y > y - 0.07 * s) & (b.y <= y)
        b.ink(ndimage.gaussian_filter((hull | cabin | mast).astype(float), 0.8), (44, 36, 52))
    b.line("夕映えの湾。", 1.56, 0.66, 0.160, (255, 252, 244), "Shippori Mincho B1:800", "m", down=True, gap=0.024)
    b.line("港で食べて、海を見て帰る。", 1.365, 0.585, 0.052, (255, 252, 244), "Shippori Mincho B1:800", "m", down=True, gap=0.014)
    band(b, 2.43, "駿河湾 夕やけ列車　毎週 土曜・日曜 運転", ("駿府 16:08 発 → 沼津 17:21 着　全車指定席　乗車券のほかに指定席券 530 円が必要です", "沼津港の食堂で使える 500 円分の食事券つき", "お求めは　駅のきっぷうりば・指定席券売機で　運転日は時刻表をご覧ください"), (22, 74, 136))
    b.hang("sv3_bay", (512, 1024))


# ---- 湯屋の壁の、タイル絵 ----

# 富士山と湖と松を描いた、10 cm 角のタイル。横に 3 枚並べて 1 つの絵になる
def mural():
    b = Print(4.35, 1.45, 430)
    b.v = b.y / b.tall
    sky(b, (226, 236, 232), (78, 146, 196), 0.62, 0.95, 601)
    fuji(b, 1.62, 0.20, 0.92, 1.70, 611, snow=0.50, haze=0.16, air=(150, 190, 206), rock=((92, 116, 158), (44, 70, 120)))
    hills(b, 0.93, 0.13, (60, 124, 112), 631, 0.35, (170, 206, 210))
    hills(b, 0.955, 0.06, (34, 96, 70), 635, 0.10)
    water(b, 0.955, (40, 112, 156), 641, 0.62)
    trunk = np.clip((0.045 + 0.02 * b.y - np.abs(b.x - 4.06 + 0.16 * np.sin(b.y * 3.1))) * b.k + 0.5, 0, 1) * (b.y > 0.36)
    b.lay(trunk, np.array((112, 72, 52.0)) * (0.8 + 0.35 * noise(b.shape, (6, 20), 643))[..., None])
    rng = np.random.default_rng(642)
    for cx, cy, long in ((3.62, 0.60, 0.62), (3.90, 0.40, 0.50), (4.02, 0.78, 0.66), (0.20, 0.98, 0.42)):   # 松の枝。葉の塊を重ねる
        for i in range(17):
            x, y, r = cx + rng.uniform(-0.5, 0.5) * long, cy + rng.uniform(-0.07, 0.07), rng.uniform(0.045, 0.085)
            u, v = (b.x - x) / (r * 1.7), (b.y - y) / (r * 0.62)
            way = np.arctan2(v, u)
            on = np.clip((1 + 0.16 * np.cos(way * 17 + i) - np.hypot(u, v)) * r * 0.62 * b.k + 0.5, 0, 1)
            b.lay(on, np.array((26, 74, 52.0)) + np.array((44, 62, 26.0)) * np.clip(-v * 0.8 + 0.15, 0, 1)[..., None])
    shift = 0.0045 * b.k                                                # 筆の跡
    ys, xs = np.mgrid[0:b.shape[0], 0:b.shape[1]]
    dx, dy = noise(b.shape, (26, 9), 651) * shift, noise(b.shape, (26, 9), 652) * shift
    b.p = np.stack([ndimage.map_coordinates(ndimage.median_filter(b.p[..., c], 7), (ys + dy, xs + dx), order=1, mode="nearest") for c in range(3)], -1)
    b.p *= (1 + 0.035 * noise(b.shape, (40, 5), 653))[..., None]
    side = 1.45 / 15
    a, c = b.x / side, b.y / side
    table = np.random.default_rng(654).normal(size=(16, 46))
    b.p *= (1 + 0.018 * table[np.minimum(c.astype(int), 15), np.minimum(a.astype(int), 45)])[..., None]
    gap = np.minimum(np.minimum(a % 1, 1 - a % 1), np.minimum(c % 1, 1 - c % 1)) * side
    b.p *= (1 + 0.09 * np.exp(-((c % 1 * side - 0.0045) / 0.0022) ** 2) - 0.12 * np.exp(-(((1 - c % 1) * side - 0.0045) / 0.0022) ** 2))[..., None]
    b.lay(np.clip((0.0022 - gap) * b.k + 0.5, 0, 1), np.array((176, 172, 160.0)) * (1 + 0.10 * noise(b.shape, 30, 655))[..., None], 0.9)
    whole = b.p
    for i in range(3):
        part = Board(1.45, 1.45, 430)
        x0 = int(i * 1.45 * 430)
        part.p = whole[:, x0:x0 + part.shape[1]]
        part.save(f"yk_mural_{i}", (512, 512), None)


# ---- クラブのポスター ----

# 色紙に 1 色で刷った、コピー機のポスター。写真は、粗い網点になる
class Flyer(Print):
    def __init__(self, paper, ink, seed):
        super().__init__(1.2, 1.8, 640)
        self.seed, self.paper, self.black = seed, np.array(paper, float), np.array(ink, float)
        self.p[:] = self.paper

    # dark（0〜1）を、斜め 45 度に並んだ網点にして刷る
    def dots(self, dark, pitch=0.0105, on=1.0):
        u, v = (self.x + self.y) / pitch / math.sqrt(2), (self.x - self.y) / pitch / math.sqrt(2)
        edge = 0.5 + 0.25 * (np.cos(math.tau * u) + np.cos(math.tau * v))
        self.ink(np.clip((np.clip(dark, 0, 1) * 1.06 - 0.03 - edge) * 5 + 0.5, 0, 1) * on, self.black)

    def tilt(self, mask, degrees):
        return np.clip(ndimage.rotate(mask, degrees, reshape=False, order=1), 0, 1)

    # 切り貼りした紙の短冊に打った字
    def strip(self, text, x, y, em, turn=0.0, font="Special Elite"):
        form = self.letters(text, x, y, em, font, "l")
        wide = form.max(0).nonzero()[0]
        a, b = wide[0] / self.k - em * 0.35, wide[-1] / self.k + em * 0.35
        slip = self.tilt(self.box(a, y - em * 0.62, b, y + em * 0.62), turn)
        self.ink(np.clip(soft(np.roll(slip, 4, 0), 3), 0, 1), self.black, 0.5)
        self.ink(slip, self.paper)
        self.ink(np.clip(ndimage.grey_dilation(slip, 3) - slip, 0, 1), self.black, 0.8)
        self.ink(self.tilt(form, turn), self.black)

    def foot(self, place, color=None):
        color = self.black if color is None else color
        for i, (text, em) in enumerate((("OPEN 23:00 / ADV ¥2,500 / DOOR ¥3,000", 0.034), ("CLUB HOUSE　海岸 1-8-3　倉庫 B1", 0.030), ("20 歳未満入場不可　写真つき身分証をお持ちください", 0.024))):
            self.line(text, 0.06, place + i * 0.043, em, color, "BIZ UDPGothic:700")

    # 折り目、かすれ、しわ、四隅のテープ
    def paste(self, name, tape=(0, 1)):
        k, n = self.k, lambda size, i: noise(self.shape, size, self.seed + i)
        thin = np.clip(n(2, 60) + 0.5 * n((3, 220), 61) - 2.1, 0, 1)
        self.p = mix(self.p, self.paper, thin * 0.9)
        fold = np.exp(-((self.y - 0.9 - 0.002 * np.sin(self.x * 9)) / 0.004) ** 2)
        self.p = mix(self.p, self.paper * 1.06, fold * 0.5 * np.clip(0.5 + n(9, 62), 0, 1))
        bend = soft(n((260, 90), 63) + 0.5 * n((70, 160), 64), 2)
        self.p *= (1 + 0.55 * np.gradient(bend, axis=0) * 20 / k * 32 + 0.012 * n(1.4, 65) - 0.06 * step(0.88, 0.90, self.v) * (self.v < 0.905))[..., None]
        for i in tape:
            x, y = (0.10, 0.03) if i == 0 else (1.10, 0.03) if i == 1 else (0.10, 1.77) if i == 2 else (1.10, 1.77)
            slip = np.clip(ndimage.rotate(self.box(0.52, 0.875, 0.68, 0.925), 38 * (1 if i in (1, 2) else -1), reshape=False, order=1), 0, 1)
            slip = np.roll(slip, (int((y - 0.9) * k), int((x - 0.6) * k)), (0, 1))
            self.ink(slip, (222, 214, 186), 0.62)
        self.glow[:] = 1
        self.save(name, (512, 1024), None)


# スピーカーの山。箱ごとに、円すいの振動板
def flyer_house():
    b = Flyer((232, 212, 64), (20, 20, 20), 500)
    dark = np.full(b.shape, 0.30) + 0.35 * step(0.6, 1.5, b.y) + 0.06 * noise(b.shape, 60, 501)
    for bx, by, w, h, r in ((0.02, 0.70, 0.56, 0.70, 0.215), (0.62, 0.62, 0.56, 0.78, 0.215), (0.02, 0.44, 0.56, 0.24, 0.0), (0.62, 0.42, 0.56, 0.18, 0.0)):
        on = b.box(bx, by, bx + w, by + h, 0.01)
        dark = mix(dark[..., None], np.array([0.80]), on)[..., 0]
        dark = mix(dark[..., None], np.array([0.45]), on * (1 - b.box(bx + 0.014, by + 0.014, bx + w - 0.014, by + h - 0.014, 0.008)))[..., 0]
        cx = bx + w / 2
        if r:
            cones = ((by + h * 0.60, r), (by + h * 0.15, r * 0.36))
        else:
            cones = ((by + h * 0.5, h * 0.36),)
        for i, (cy, big) in enumerate(cones):
            for sx in ((cx,) if r else (cx - w * 0.28, cx, cx + w * 0.28)):
                far, way = np.hypot(b.x - sx, b.y - cy) / big, np.arctan2(b.y - cy, b.x - sx)
                cone = np.where(far > 0.92, 0.35 + 0.5 * (np.cos(way * 8) > 0.96), np.where(far > 0.80, 0.55 + 0.35 * np.sin((far - 0.80) / 0.12 * math.pi), np.where(far > 0.30, 0.52 - 0.40 * np.cos(way + 2.2) * (1.15 - far), 0.60 + 0.38 * np.cos(way + 2.2) * far * 3.2 - 0.25 * (far < 0.14))))
                dark = np.where(far < 1.0, cone, dark)
    b.dots(np.where(b.y > 0.40, dark, 0))
    b.ink(b.box(-1, -1, 9, 0.40), b.paper)
    b.ink(b.letters("HOUSE", 0.6, 0.215, 0.41, "Anton", squeeze=1.12), b.black)
    b.ink(b.box(-1, 1.40, 9, 9), b.paper)
    for i, (who, turn) in enumerate((("KAZUMA", -1.2), ("LENA ORTIZ", 0.8), ("MOTOI b2b HARU", -0.5), ("residents all night", 1.1))):
        b.strip(who, 0.10 + 0.09 * (i % 2), 0.98 + i * 0.115, 0.075, turn)
    b.ink(b.letters("SAT 14.12", 0.055, 1.535, 0.20, "Anton", "l"), b.black)
    b.foot(1.665)
    b.paste("hs_poster_0")


# ミラーボール
def flyer_deep():
    b = Flyer((228, 222, 208), (190, 34, 40), 510)
    cx, cy, r = 0.76, 0.62, 0.50
    u, v = (b.x - cx) / r, (b.y - cy) / r
    far = np.hypot(u, v)
    z = np.sqrt(np.clip(1 - far ** 2, 1e-4, 1))
    lat = np.arcsin(np.clip(v, -1, 1))
    row = np.floor(lat / 0.115)
    ring = np.maximum(np.cos((row + 0.5) * 0.115), 0.05)
    lon = np.arctan2(u, z)
    col = np.floor(lon * ring / 0.115)
    rng = np.random.default_rng(511)
    table = rng.random((64, 64))
    tile = table[(row.astype(int) + 32) % 64, (col.astype(int) + 32) % 64]
    gap = np.maximum(np.abs((lat / 0.115) % 1 - 0.5), np.abs((lon * ring / 0.115) % 1 - 0.5)) > 0.43
    ball = np.clip(0.25 + 0.75 * tile + 0.30 * v - 0.25 * u + 0.35 * far ** 4, 0, 1)
    ball = np.where(tile < 0.10, 0.0, ball)
    way = np.arctan2(v, u)
    beam = np.zeros(b.shape)
    for i in range(26):
        a = rng.uniform(-math.pi, math.pi)
        beam = np.maximum(beam, np.exp(-(((way - a + math.pi) % math.tau - math.pi) / rng.uniform(0.010, 0.035)) ** 2) * rng.uniform(0.3, 1))
    back = np.clip(0.94 - 0.75 * beam * np.exp(-np.clip(far - 1, 0, 9) * 0.55), 0, 1)
    b.dots(np.where(far < 1, np.where(gap, 0.95, ball), back))
    b.ink(b.box(0.752, -1, 0.768, cy - r), b.paper)
    title = b.letters("DEEP", 0.05, 1.215, 0.36, "Abril Fatface", "l") + b.letters("NIGHT", 0.05, 1.46, 0.36, "Abril Fatface", "l")
    b.ink(np.clip(ndimage.grey_dilation(title, 13), 0, 1), b.black)
    b.ink(title, b.paper)
    b.ink(b.box(-1, 1.605, 9, 9), b.paper)
    b.ink(b.box(-1, -1, 9, 0.105), b.paper)
    b.line("SOPHIE KANE / T.OKADA / RYO (LIVE)", 0.6, 0.060, 0.054, b.black, "Archivo Black", "m")
    b.line("FRI", 1.14, 1.660, 0.060, b.black, "Archivo Black", "r")
    b.line("20.12", 1.14, 1.722, 0.088, b.black, "Archivo Black", "r")
    b.foot(1.655)
    b.paste("hs_poster_1", (0, 3))


# 倉庫の中。柱と梁が奥へ続き、奥の扉だけ明るい
def flyer_warehouse():
    b = Flyer((40, 98, 170), (238, 234, 222), 520)
    u, v = (b.x - 0.60) / 0.60, (b.y - 0.78) / 0.60
    light = np.exp(-(np.hypot(u, v * 1.1) / 0.50) ** 2) * 0.62 + 0.04
    depth = 1 / np.maximum(np.maximum(np.abs(u), np.abs(v) * 1.15), 0.10)
    floor = (v > 0) & (np.abs(v) * 1.15 > np.abs(u))
    wall = np.abs(v) * 1.15 <= np.abs(u)
    light = np.where(floor, light + 0.62 * np.clip(1.05 - np.abs(u / np.maximum(v, 0.05)) * 1.0, 0, 1) * np.exp(-v * 0.5), light)
    rib = (depth * 1.25) % 1
    light = np.where(wall | ((v < 0) & ~wall), light + 0.55 * step(0.78, 0.84, rib) * np.exp(-1 / depth * 0.55), light)
    brick = ((depth * 9).astype(int) + (v * depth * 14).astype(int)) % 2
    light = np.where(wall, light + 0.09 * brick * step(0.2, 0.5, 1 / depth), light)
    door = (np.abs(u) < 0.115) & (v > -0.10) & (v < 0.105)
    light = np.where(door, 1.0, light)
    for sx in (-0.05, 0.035, 0.07):                                       # 逆光に立つ人
        body = (np.abs(u - sx) < 0.013) & (v > 0.0) & (v < 0.108) | (np.hypot(u - sx, v + 0.010) < 0.011)
        light = np.where(body, 0.0, light)
    b.dots(np.clip(light + 0.03 * noise(b.shape, 30, 521), 0, 1), 0.0100)
    b.ink(b.letters("WAREHOUSE", 0.6, 0.235, 0.40, "League Gothic", squeeze=0.92), b.black)
    b.ink(b.letters("SESSIONS", 0.6, 0.545, 0.215, "League Gothic", squeeze=1.0, gap=0.055), b.black)
    b.ink(b.box(0.0, 1.30, 1.2, 1.80), b.paper)
    for i, who in enumerate(("NOA", "DJ MIKAMI", "OSCAR VELL")):
        b.ink(b.letters(who, 0.06, 1.355 + i * 0.092, 0.095, "League Gothic", "l", gap=0.004), b.black)
    b.ink(b.letters("SAT", 1.14, 1.355, 0.095, "League Gothic", "r"), b.black)
    b.ink(b.letters("21.12", 1.14, 1.485, 0.185, "League Gothic", "r"), b.black)
    b.foot(1.655)
    b.paste("hs_poster_2", (0, 1, 2, 3))


# レコード。溝の光と、真ん中のラベル
def flyer_long():
    b = Flyer((236, 134, 54), (24, 22, 22), 530)
    cx, cy, r = 0.80, 0.96, 0.78
    far, way = np.hypot(b.x - cx, b.y - cy), np.arctan2(b.y - cy, b.x - cx)
    groove = 0.10 * np.sin(far * 900) * (far > 0.27)
    shine = np.clip(np.cos((way - 0.9) * 2), 0, 1) ** 9 * 0.75 + np.clip(np.cos((way + 0.35) * 2), 0, 1) ** 30 * 0.35
    band = np.zeros(b.shape)
    for at in (0.40, 0.52, 0.61, 0.70):
        band = np.maximum(band, np.exp(-((far - at) / 0.004) ** 2))
    disc = np.clip(1.0 - shine * (far > 0.27) + groove - 0.4 * band, 0, 1)
    disc = np.where(far < 0.255, 0.12, disc)
    disc = np.where(far < 0.018, 1.0, np.where(far < 0.026, 0.5, disc))
    b.dots(np.where(far < r, disc, 0), 0.0095)
    b.ink(b.letters("SIDE A", cx, cy - 0.135, 0.050, "Archivo Black"), b.black)
    b.ink(b.letters("33 1/3", cx - 0.155, cy, 0.034, "Archivo Black"), b.black)
    b.ink(b.letters("HOUSE REC.", cx, cy + 0.150, 0.036, "Archivo Black"), b.black)
    for i, (word, em) in enumerate((("ALL", 0.33), ("NIGHT", 0.33), ("LONG", 0.33))):
        form = b.tilt(b.letters(word, 0.05, 0.20 + i * 0.255, em, "Bowlby One", "l", squeeze=0.72), 4)
        b.ink(np.clip(ndimage.grey_dilation(form, 13), 0, 1), b.paper)
        b.ink(form, b.black)
    b.ink(b.box(-1, 1.585, 9, 9), b.black)
    for i, who in enumerate(("HIRO TANAKA", "MAYA", "ASTRID")):
        form = b.letters(who, 0.06, 1.265 + i * 0.090, 0.075, "Archivo Black", "l")
        b.ink(np.clip(ndimage.grey_dilation(form, 9), 0, 1), b.paper)
        b.ink(form, b.black)
    b.ink(b.letters("TUE 31.12", 1.15, 1.69, 0.13, "Bowlby One", "r", squeeze=0.72), b.paper)
    b.line("OPEN 23:00 / ADV ¥2,500", 0.06, 1.635, 0.028, b.paper, "BIZ UDPGothic:700")
    b.line("DOOR ¥3,000", 0.06, 1.675, 0.028, b.paper, "BIZ UDPGothic:700")
    b.line("CLUB HOUSE　海岸 1-8-3　要身分証", 0.06, 1.720, 0.024, b.paper, "BIZ UDPGothic:700")
    b.paste("hs_poster_3", (0, 1))


# 花火
def flyer_year():
    b = Flyer((214, 210, 198), (26, 26, 28), 540)
    rng = np.random.default_rng(541)
    light = np.zeros(b.shape)
    for cx, cy, r, n in ((0.36, 0.42, 0.40, 64), (0.88, 0.70, 0.34, 54), (0.62, 0.16, 0.22, 40)):
        for i in range(n):
            a, long = i / n * math.tau + rng.uniform(-0.04, 0.04), r * rng.uniform(0.75, 1.05)
            for t in np.linspace(0.12, 1, 34):
                x, y = cx + math.cos(a) * long * t, cy + math.sin(a) * long * t + 0.09 * t * t
                got = (slice(max(0, int((y - 0.012) * b.k)), max(0, int((y + 0.012) * b.k))), slice(max(0, int((x - 0.012) * b.k)), max(0, int((x + 0.012) * b.k))))
                if b.x[got].size:
                    light[got] = np.maximum(light[got], np.exp(-((b.x[got] - x) ** 2 + (b.y[got] - y) ** 2) / (0.0035 + 0.002 * t) ** 2) * (0.35 + 0.65 * t ** 2))
    glow = soft(light, 22) * 2.2
    town = 1.10 - 0.05 * np.abs(noise((1, b.shape[1]), (60, 1), 542)[0]) - 0.02 * (np.floor(b.x[0] / 0.055) % 3)
    house = b.y > town
    lamp = house & ((b.x % 0.026) < 0.011) & ((b.y % 0.034) < 0.013) & (noise(b.shape, 14, 543) > 0.5)
    b.dots(np.where(lamp, 0.0, np.where(house, 1.0, np.clip(0.93 - light - glow, 0, 1))) * (b.y < 1.20), 0.0092)
    b.ink(b.box(-1, 1.20, 9, 9), b.paper)
    form = b.letters("’25", 0.6, 1.10, 0.92, "League Gothic", squeeze=1.25)
    b.ink(np.clip(ndimage.grey_dilation(form, 11), 0, 1), b.black)
    b.ink(form, b.paper)
    b.ink(b.box(0.0, 1.475, 1.2, 1.80), b.black)
    b.ink(b.letters("NEW YEAR COUNTDOWN", 0.6, 1.525, 0.088, "Archivo Black", squeeze=0.92), b.paper)
    b.line("SPECIAL GUEST / KAZUMA / LENA ORTIZ", 0.6, 1.590, 0.040, b.paper, "Archivo Black", "m")
    b.line("WED 01.01  OPEN 23:00  ADV ¥2,500 / DOOR ¥3,000", 0.6, 1.650, 0.034, b.paper, "Archivo Black", "m")
    b.line("CLUB HOUSE　海岸 1-8-3　20 歳未満入場不可・要身分証", 0.6, 1.705, 0.028, b.paper, "BIZ UDPGothic:700", "m")
    b.paste("hs_poster_4", (0, 1, 3))


# カセットテープ。ラベルに、太いペンの手書き
def flyer_tapes():
    b = Flyer((230, 104, 152), (26, 22, 26), 550)
    case = b.box(0.07, 0.42, 1.13, 1.10, 0.035)
    dark = 0.10 + 0.25 * step(0.2, 1.3, b.y)
    dark = np.where(soft(np.roll(case, 16, 0), 10) > 0.02, np.maximum(dark, 0.75 * np.clip(soft(np.roll(case, 16, 0), 10), 0, 1)), dark)
    body = 0.80 - 0.25 * step(0.46, 0.42, b.y) + 0.05 * noise(b.shape, (90, 2), 551)
    dark = dark * (1 - case) + body * case
    label = b.box(0.14, 0.47, 1.06, 0.92, 0.02)
    dark = dark * (1 - label) + 0.02 * label
    window = b.box(0.36, 0.68, 0.84, 0.83, 0.05)
    dark = dark * (1 - window) + 0.92 * window
    for cx in (0.42, 0.78):
        far, way = np.hypot(b.x - cx, b.y - 0.755), np.arctan2(b.y - 0.755, b.x - cx)
        dark = np.where(far < 0.066, np.where((far > 0.040) & (np.cos(way * 6) > 0.55) | (far > 0.056), 0.05, np.where(far < 0.040, 0.95, 0.9)), dark)
    dark = np.where((np.hypot(b.x - 0.42, b.y - 0.755) > 0.066) & (np.hypot(b.x - 0.42, b.y - 0.755) < 0.15) & (window > 0.5) & (b.x < 0.62), 0.62, dark)
    foot = np.clip((0.33 - np.abs(b.x - 0.6) + (b.y - 1.10) * 0.12) * b.k + 0.5, 0, 1) * (b.y > 0.98) * (b.y < 1.10)
    dark = dark * (1 - foot) + 0.58 * foot
    for cx, cy, r in ((0.12, 0.47, 0.014), (1.08, 0.47, 0.014), (0.12, 1.05, 0.014), (1.08, 1.05, 0.014), (0.40, 1.045, 0.020), (0.80, 1.045, 0.020)):
        far = np.hypot(b.x - cx, b.y - cy)
        dark = np.where(far < r, 0.35 + 0.6 * (far < r * 0.35), dark)
    b.dots(dark, 0.0095)
    b.ink(b.letters("Basement Tapes", 0.6, 0.565, 0.115, "Permanent Marker"), b.black)
    for y in (0.625, 0.885):
        b.ink(b.box(0.17, y, 1.03, y + 0.003), b.black, 0.7)
    b.ink(b.letters("A", 0.20, 0.755, 0.12, "Archivo Black"), b.black)
    b.ink(b.letters("C-90", 0.965, 0.755, 0.050, "Archivo Black"), b.black)
    b.ink(b.box(-1, 1.215, 9, 9), b.paper)
    for i, who in enumerate(("JUN", "RIKO", "THE NORTHERN SIDE")):
        b.ink(b.letters(who, 0.065, 1.285 + i * 0.098, 0.085, "Permanent Marker", "l"), b.black)
    b.ink(b.tilt(b.letters("FRI 10.01", 0.6, 0.90, 0.30, "Permanent Marker", squeeze=0.9), 0) * 0 + np.roll(b.tilt(b.letters("FRI 10.01", 0.6, 0.9, 0.20, "Permanent Marker"), 5), (int(-0.70 * b.k), 0), (0, 1)), b.black)
    b.foot(1.640)
    b.paste("hs_poster_5", (0, 1, 2))


# ---- 丘のマップの店先 ----

def photo(name, size, box=None):
    image = Image.open(os.path.join(HERE, f"{name}.jpg")).convert("RGB")
    return np.asarray((image.crop(box) if box else image).resize(size, Image.LANCZOS), float)


def glow_of(name, size, box=None):
    path = os.path.join(HERE, f"{name}.glow.png")
    if not os.path.exists(path):
        return np.full(size[::-1], 0.35)
    image = Image.open(path).convert("L")
    k = image.width / 1024
    return np.asarray((image.crop([v * k for v in box]) if box else image).resize(size, Image.BILINEAR), float) / 255


# となりのビルの 1 階。駅の店先の写真のような絵を並べ、上に、その店の看板を付ける
def street():
    k = 284
    b = Board(14.4, 3.6, k)
    steel = lambda top: np.array((52, 50, 48.0))
    wide = 3.6 * k
    for i, name in enumerate(("st_bakery", "st_bouquet", "st_market", "st_store")):
        x0, x1 = int(i * wide), int((i + 1) * wide)
        top = int((0.0 if name != "st_bouquet" else 0.62) * k)
        b.p[top:, x0:x1] = photo(name, (x1 - x0, b.shape[0] - top)) * (0.86 if name == "st_bouquet" else 0.94)
        b.glow[top:, x0:x1] = glow_of(name, (x1 - x0, b.shape[0] - top))
    b.lay(b.box(3.6, 0, 7.2, 0.62), np.array((226, 220, 204.0)) * (1 + 0.03 * noise(b.shape, (200, 2), 402))[..., None])      # 花屋の、白く塗った板
    b.glow *= 1 - b.box(3.6, 0, 7.2, 0.62)
    b.raised(b.letters("みなと珈琲", 1.80, 0.30, 0.30, "Zen Antique Soft", gap=0.03), 0.02, steel, (24, 22, 20), away=0.02, shine=0.35)
    leaf = b.letters("花", 4.50, 0.31, 0.40, "Kiwi Maru") + b.letters("なぎさ", 5.70, 0.33, 0.29, "Kiwi Maru", gap=0.03)
    b.lay(np.clip(ndimage.maximum_filter(leaf, 5), 0, 1), (30, 92, 62), 0.95)
    lamp = b.box(7.34, 0.05, 10.66, 0.60)                              # コンビニの、灯りの入った箱
    b.lay(lamp, (248, 248, 244))
    for y0, y1, c in ((0.05, 0.13, (0, 122, 104)), (0.14, 0.165, (244, 178, 28)), (0.485, 0.51, (228, 92, 30)), (0.52, 0.60, (0, 122, 104))):
        b.lay(b.box(7.34, y0, 10.66, y1), c)
    b.lay(b.letters("ハッピーユーティル", 9.0, 0.325, 0.26, "RocknRoll One"), (0, 104, 90))
    lamp2 = b.box(10.96, 0.07, 14.24, 0.58)                            # 本屋の、灯りの入った箱
    b.lay(lamp2, (250, 246, 236))
    b.lay(b.box(10.96, 0.07, 11.47, 0.58), (190, 36, 32))
    b.lay(b.letters("本", 11.215, 0.325, 0.40, "Zen Kaku Gothic New:900"), (250, 244, 234))
    b.lay(b.letters("渚書店", 12.42, 0.325, 0.36, "Shippori Mincho B1:800", gap=0.05), (36, 32, 32))
    b.lay(b.letters("雑誌・文庫", 13.36, 0.22, 0.115, "Zen Maru Gothic:900", "l") + b.letters("文房具", 13.36, 0.43, 0.115, "Zen Maru Gothic:900", "l"), (28, 58, 128))
    for on in (lamp, lamp2):
        rim = np.clip(ndimage.grey_dilation(on, 7) - on, 0, 1)
        b.lay(rim, (120, 122, 122))
        b.glow = np.maximum(b.glow * (1 - on), on * 0.85 * (b.p.mean(2) / 255))
    shade = 1 - 0.55 * np.exp(-np.clip(b.y - 0.66, 0, None) / 0.10) * (b.y > 0.66)
    b.p *= shade[..., None]
    stone = np.array((150, 146, 138.0)) * (1 + 0.05 * noise(b.shape, 3, 405) + 0.05 * noise(b.shape, 40, 406))[..., None]
    for x in (0.0, 3.6, 7.2, 10.8, 14.4):                              # 店の間の、石の柱
        on = np.clip((0.085 - np.abs(b.x - x)) * k + 0.5, 0, 1)
        b.p *= (1 - 0.45 * np.clip(soft(on, 0.05 * k), 0, 1) * (1 - on))[..., None]
        b.lay(on, stone * (1 - 0.35 * np.exp(-(((b.y % 0.9) - 0.45) / 0.004) ** 2))[..., None])
        b.glow *= 1 - on
    foot = np.clip((b.y - 3.48) * k + 0.5, 0, 1)
    b.lay(foot, stone * 0.72)
    b.glow *= 1 - foot
    b.save("hl_neighbor_base", (2048, 512), (512, 128))


# 1 階の珈琲店。ガラスの奥の、棚と、カウンターと、吊り下げの灯り
def coffee():
    b = Board(3.5, 2.6, 400)
    size, box = (b.shape[1], b.shape[0]), (0, 172, 1024, 932)
    b.p = photo("st_bakery", size, box)
    b.glow = glow_of("st_bakery", size, box)
    b.save("hl_shop", (1024, 1024), (128, 128))


PICTURES = {"yk_mural": mural, "hs_poster_0": flyer_house, "hs_poster_1": flyer_deep, "hs_poster_2": flyer_warehouse, "hs_poster_3": flyer_long, "hs_poster_4": flyer_year, "hs_poster_5": flyer_tapes, "hl_neighbor_base": street, "hl_shop": coffee, "sv3_fuji": fujiposter, "sv3_tea": tea, "sv3_bay": bay, "sv3_books": books, "sv3_bread": bread, "sv3_cafe": cafe, "sv3_flower": flower, "sv3_kiosk": kiosk, "sv3_mall": mall}

if __name__ == "__main__":
    for name in sys.argv[1:] or PICTURES:
        PICTURES[name]()
