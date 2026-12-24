#!/usr/bin/env python3
# 枝先の絵。葉の茂った材質の表面に、bake がたくさん散らす（materials.json の twig）。リポジトリ直下で実行する
#   python3 crates/tools/textures/twigs.py [名前…]
# 128 四方の絵を横に並べた、背景の透けた PNG。根元は絵の下の端の真ん中で、上へ伸びる。ふちの 1 点は透明にする
#   hl_twig.png        広葉樹（丘のマップの木）
#   hl_hedge_twig.png  生け垣と植え込みの、小さい葉
#   xm_fir_twig.png    もみの枝（クリスマスのマップのツリーと飾り）
#   yk_fir_twig.png    雪の積もった、もみの枝（雪の温泉のマップ）
#   yk_far_twig.png    遠くの山の尾根に並ぶ、小さな針葉樹（雪の温泉のマップ）
#   ru_maple_twig.png  色づいた、もみじの枝（廃墟のマップの庭木）
#   ru_ivy_twig.png    つたの茎（廃墟のマップの壁）
#   ru_fern_twig.png   しだの葉（廃墟のマップの庭）
import math
import os
import sys

import numpy as np
from PIL import Image
from scipy import ndimage

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from brush import HERE, mix, noise, step

SIDE = 128
FINE = 8 # 描くときの細かさ


# 1 つの枝先。色は、見た目の明るさ（0〜255）
class Spray:
    def __init__(self, seed):
        self.size = SIDE * FINE
        self.rng = np.random.default_rng(seed)
        self.color = np.zeros((self.size, self.size, 3))
        self.cover = np.zeros((self.size, self.size))

    # (x, y) から reach（0〜1）までの範囲の、点の場所。中心からの差を、画素で返す
    def view(self, x, y, reach):
        cx, cy, reach = x * self.size, y * self.size, reach * self.size + 6
        a, b = max(0, int(cx - reach)), min(self.size, int(cx + reach) + 2)
        c, d = max(0, int(cy - reach)), min(self.size, int(cy + reach) + 2)
        if a >= b or c >= d:
            return None
        ys, xs = np.mgrid[c:d, a:b]
        return (slice(c, d), slice(a, b)), xs + 0.5 - cx, ys + 0.5 - cy

    def lay(self, at, color, cover):
        self.color[at] = mix(self.color[at], color, cover)
        self.cover[at] = 1 - (1 - self.cover[at]) * (1 - cover)

    def shade(self, at, part):
        self.color[at] *= (1 - part)[..., None]

    # 茎。先へ行くほど細い
    def stem(self, points, wide, color):
        for (x0, y0), (x1, y1), w0, w1 in zip(points, points[1:], wide, wide[1:]):
            got = self.view((x0 + x1) / 2, (y0 + y1) / 2, math.hypot(x1 - x0, y1 - y0) / 2 + 0.02)
            if got is None:
                continue
            at, x, y = got
            dx, dy = (x1 - x0) * self.size, (y1 - y0) * self.size
            far = dx * dx + dy * dy + 1e-6
            t = np.clip((x * dx + y * dy) / far + 0.5, 0, 1)
            off = np.hypot(x - (t - 0.5) * dx, y - (t - 0.5) * dy)
            half = (w0 + (w1 - w0) * t) * self.size
            light = 0.75 + 0.4 * np.clip(-(x - (t - 0.5) * dx) / half, -1, 1)
            self.lay(at, np.asarray(color, float) * light[..., None], step(half + 1, half - 1, off))

    # 葉 1 枚。(x, y) が付け根、angle は先の向き（ラジアン、下が正）、long と wide は絵の一辺に対する割合
    def leaf(self, x, y, angle, long, wide, tone, light, shape=(1.7, 0.75, 0.28), bend=0.0, fold=0.12, vein=0.6, gleam=0.0, shadow=0.42):
        c, s = math.cos(angle), math.sin(angle)
        got = self.view(x + c * long / 2, y + s * long / 2, long / 2 + abs(bend) * long)
        if got is None:
            return
        at, dx, dy = got
        half = long / 2 * self.size
        width = wide / 2 * self.size

        def form(dx, dy):
            u, v = (dx * c + dy * s) / half, -dx * s + dy * c
            v = v - bend * long * self.size * (1 - u * u)
            near = np.clip(1 - np.abs(np.clip(u, -1, 1)) ** shape[0], 0, 1) ** shape[1]
            return u, v, width * near * (1 - shape[2] * u)

        # 下の葉に落ちる影
        drop = 0.012 * self.size
        u, v, side = form(dx - drop * 0.5, dy - drop)
        self.shade(at, shadow * step(-7, 6, side + 2 - np.abs(v)) * (np.abs(u) < 1.12))
        u, v, side = form(dx, dy)
        cover = step(-1.2, 1.2, side - np.abs(v)) * (np.abs(u) < 1)
        glow = light * (1 + np.where(v > 0, fold, -fold) + 0.10 * u)
        color = np.asarray(tone, float) * glow[..., None]
        line = step(2.4, 0.9, np.abs(v)) * (np.abs(u) < 0.94)
        color = mix(color, color * 1.25 + 12 * light, line * vein)
        pitch = long * self.size * 0.115
        ribs = u * half + np.abs(v) * 0.9
        ribs = np.abs(ribs - np.round(ribs / pitch) * pitch)
        color = color * (1 + 0.10 * step(1.9, 0.5, ribs) * step(2, 6, np.abs(v)))[..., None]
        if gleam > 0:
            color = mix(color, (206, 220, 196), gleam * np.exp(-((u + 0.15) ** 2 * 5 + (v / width - 0.45) ** 2 * 9)))
        self.lay(at, color, cover)

    # 手のひらの形の葉（もみじ、つた）。(x, y) が付け根、angle は先の向き、long は付け根から先までの長さ。
    # lobes は、先の 1 つずつの (向き、長さ、幅)。hollow が大きいほど、先と先の間が深く切れ込む
    def palm(self, x, y, angle, long, lobes, tone, light, squash=1.0, edge=None, shadow=0.42, vein=0.5, teeth=0.0):
        got = self.view(x, y, long * 1.1)
        if got is None:
            return
        at, dx, dy = got
        c, s, size = math.cos(angle), math.sin(angle), long * self.size

        def form(dx, dy):
            u, v = (dx * c + dy * s) / size, (-dx * s + dy * c) / size / squash
            inside, ribs = np.full(u.shape, -1.0), np.full(u.shape, 9.0)
            for way, length, wide in lobes:
                p, q = u * math.cos(way) + v * math.sin(way), np.abs(-u * math.sin(way) + v * math.cos(way))
                t = np.clip(p / length, 0, 1)
                saw = teeth * (0.5 - np.abs((t * 9) % 1 - 0.5)) * 2 * (t > 0.3)
                side = wide * np.clip(t * 2.6 + 0.12, 0, 1) ** 0.7 * (1 - t) ** 0.62 * (1 + saw)
                inside = np.maximum(inside, np.where((p > -0.02) & (p < length), side - q, -1.0))
                ribs = np.minimum(ribs, np.where((p > 0) & (p < length * 0.9), q / (1.25 - 0.8 * t), 9.0))
            return u, v, inside, ribs

        drop = 0.010 * self.size
        _, _, inside, _ = form(dx - drop * 0.5, dy - drop)
        self.shade(at, shadow * step(-7, 6, inside * size + 2))
        u, v, inside, ribs = form(dx, dy)
        glow = light * (1 + 0.13 * np.sign(v) * np.clip(np.abs(v) * 12, 0, 1) + 0.10 * u)
        color = np.asarray(tone, float) * glow[..., None]
        if edge is not None:                                          # ふちほど、色が変わっている
            color = mix(color, np.asarray(edge, float) * glow[..., None], step(0.11, 0.0, inside) * 0.8)
        color = mix(color, color * 1.3 + 10 * light, step(2.6, 0.9, ribs * size) * vein)
        self.lay(at, color, step(-1.2, 1.2, inside * size))

    # 128 四方に縮める。色は、光の量のまま、濃さで重みを付けて平均する
    def finish(self):
        light = (np.clip(self.color, 0, 255) / 255) ** 2.2
        # 絵のない所を塗る手間が掛からないように、根元（下の真ん中）はそのままで、葉を絵のふちまで広げる
        ys, xs = np.nonzero(self.cover > 0.3)
        full = SIDE * FINE
        half, top = max(full / 2 - xs.min(), xs.max() + 1 - full / 2), ys.min()
        wide, tall = full / 2 / (half * SIDE / (SIDE - 3)), full / ((full - top) * SIDE / (SIDE - 2))
        fit = lambda v: ndimage.affine_transform(v, (1 / tall, 1 / wide), (full - full / tall, full / 2 - full / 2 / wide), order=1)
        self.grown = wide, tall
        block = lambda v: v.reshape(SIDE, FINE, SIDE, FINE, -1).mean((1, 3))
        solid = fit(self.cover)
        light = np.stack([fit(light[..., k] * self.cover) for k in range(3)], 2)
        cover = block(solid[..., None])
        color = block(light) / np.maximum(cover, 1e-6)
        common = light.sum((0, 1)) / max(solid.sum(), 1)
        color = np.where(cover > 1e-3, color, common)
        # 薄い所を少しだけ締めて、葉の形をはっきりさせる
        cover = np.clip((cover - 0.06) / 0.88, 0, 1)
        cover[[0, -1]] = 0
        cover[:, [0, -1]] = 0
        out = np.concatenate([np.clip(color, 0, 1) ** (1 / 2.2), cover], 2)
        return (out * 255 + 0.5).astype(np.uint8)


def save(name, sprays):
    picture = np.concatenate([spray.finish() for spray in sprays], 1)
    Image.fromarray(picture, "RGBA").save(os.path.join(HERE, f"{name}.png"), optimize=True)
    print(name, picture.shape, "濃さの平均", round(float(picture[..., 3].mean() / 255), 2), "広げた割合", np.round([spray.grown for spray in sprays], 2).tolist())


def curve(a, b, c, count):
    t = np.linspace(0, 1, count)
    return [((1 - v) ** 2 * a[0] + 2 * v * (1 - v) * b[0] + v * v * c[0], (1 - v) ** 2 * a[1] + 2 * v * (1 - v) * b[1] + v * v * c[1]) for v in t]


# 葉の並んだ枝。leaf(x, y, 向き, 根元からの割合, 裏の葉か) を、奥のものから順に呼ぶ
def branches(spray, reach, side, gap, leaf, bark):
    rng = spray.rng
    tip = (0.5 + rng.uniform(-0.10, 0.10), 1 - reach)
    main = curve((0.5, 1.0), (0.5 + rng.uniform(-0.08, 0.08), 0.62), tip, 14)
    twigs = [(main, 1.0)]
    left = rng.random() < 0.5
    for t in np.linspace(0.18, 0.82, side):
        x, y = main[int(t * 13)]
        x1, y1 = main[min(13, int(t * 13) + 1)]
        way = math.atan2(y1 - y, x1 - x) + (1 if left else -1) * rng.uniform(0.75, 1.15)
        left = not left
        long = rng.uniform(0.75, 1.1) * reach * 0.42 * (1.25 - 0.75 * t)
        end = (x + math.cos(way) * long, y + math.sin(way) * long)
        turn = way + rng.uniform(-0.5, 0.5)
        twigs.append((curve((x, y), (x + math.cos(turn) * long * 0.5, y + math.sin(turn) * long * 0.5), end, 8), 0.6))
    leaves = []
    for points, thick in twigs:
        long = sum(math.dist(a, b) for a, b in zip(points, points[1:]))
        count = max(2, int(long / gap))
        flip = rng.random() < 0.5
        for i in range(count + 1):
            t = 0.12 + 0.88 * i / count
            k = min(len(points) - 2, int(t * (len(points) - 1)))
            (x, y), (x1, y1) = points[k], points[k + 1]
            way = math.atan2(y1 - y, x1 - x)
            flip = not flip
            lean = 0.0 if i == count else (1 if flip else -1) * rng.uniform(0.55, 1.15)
            leaves.append((rng.uniform(0, 1) + 0.35 * t, x, y, way + lean + rng.normal(0, 0.14)))
    leaves.sort()
    half = len(leaves) // 3
    for i, (_, x, y, way) in enumerate(leaves):
        if i == half:
            for points, thick in twigs:
                spray.stem(points, np.linspace(0.0085, 0.003, len(points)) * thick, bark)
        leaf(x, y, way, i / len(leaves))


GREENS = ((84, 112, 54), (144, 158, 80), (68, 96, 64))


def green(rng, depth, young=1.0):
    fresh = rng.uniform(0, 1) ** 2.2 * young
    tone = mix(GREENS[0], GREENS[1], fresh * (0.35 + 0.65 * depth))
    return mix(tone, GREENS[2], rng.uniform(0, 0.5))


def hl_twig():
    sprays = []
    for seed in range(6):
        spray = Spray(100 + seed)
        rng = spray.rng

        def leaf(x, y, way, depth):
            long = rng.uniform(0.185, 0.245) * (0.88 + 0.2 * depth)
            inner = 0.62 + 0.42 * min(1, (1 - y) * 1.5)
            light = (0.52 + 0.86 * depth ** 1.2) * inner * (1 + rng.normal(0, 0.10))
            spray.leaf(x, y, way, long, long * rng.uniform(0.40, 0.50), green(rng, depth), light, bend=rng.uniform(-0.1, 0.1), fold=rng.uniform(0.05, 0.2) * rng.choice((-1, 1)), gleam=max(0.0, rng.normal(0.0, 0.32)) * depth)

        branches(spray, 0.74, 6, 0.052, leaf, (92, 76, 58))
        sprays.append(spray)
    save("hl_twig", sprays)


def hl_hedge_twig():
    sprays = []
    for seed in range(4):
        spray = Spray(200 + seed)
        rng = spray.rng

        def leaf(x, y, way, depth):
            long = rng.uniform(0.150, 0.205)
            inner = 0.58 + 0.46 * min(1, (1 - y) * 1.5)
            light = (0.50 + 0.88 * depth ** 1.2) * inner * (1 + rng.normal(0, 0.10))
            spray.leaf(x, y, way, long, long * rng.uniform(0.56, 0.68), green(rng, depth, 0.8) * 0.94, light, shape=(2.2, 0.62, 0.10), bend=rng.uniform(-0.06, 0.06), fold=rng.uniform(0.05, 0.18) * rng.choice((-1, 1)), gleam=max(0.0, rng.normal(0.06, 0.34)) * depth)

        branches(spray, 0.78, 7, 0.046, leaf, (84, 78, 52))
        sprays.append(spray)
    save("hl_hedge_twig", sprays)


# 枝の背に積もった雪。枝に沿ってつながり、ふちは葉の細かさでぎざぎざになる。snow は、雪の載る割合
def pile(spray, twigs, snow, seed):
    size = spray.size
    slow, middle, fine = (noise((size, size), wide, seed + 60 + i) for i, wide in enumerate((190, 70, 15)))
    high = np.zeros((size, size))
    for points, thick in twigs:
        long = sum(math.dist(a, b) for a, b in zip(points, points[1:]))
        count, passed = len(points) - 1, 0.0
        for (x0, y0), (x1, y1) in zip(points, points[1:]):
            span = math.dist((x0, y0), (x1, y1))
            wide = (0.030 + 0.012 * snow) * (0.62 + 0.42 * thick)
            got = spray.view((x0 + x1) / 2, (y0 + y1) / 2, span / 2 + wide * 1.8)
            if got is None:
                continue
            at, x, y = got
            dx, dy = (x1 - x0) * size, (y1 - y0) * size
            t = np.clip((x * dx + y * dy) / (dx * dx + dy * dy + 1e-6) + 0.5, 0, 1)
            off = np.hypot(x - (t - 0.5) * dx, y - (t - 0.5) * dy)
            along = (passed + t * span) / long
            # 雪の少ない所は、細くなって途切れる
            full = np.clip(0.95 * (snow - 0.45) + 0.62 + 0.36 * slow[at] + 0.26 * middle[at], 0, 1.35)
            half = wide * size * full * (1 - 0.42 * along) * np.clip(6.5 * (1 - along), 0, 1) ** 0.5
            part = 1 - (off / np.maximum(half, 1e-3)) ** 2 + 0.20 * fine[at]
            high[at] = np.maximum(high[at], np.where(half > 0.007 * size, np.sqrt(np.clip(part, 0, None)) * half, 0))
            passed += span
    high = ndimage.gaussian_filter(high, 2.2)
    there = step(1.5, 6.0, high)
    fall = ndimage.shift(ndimage.gaussian_filter(there, 6), (8, 2), order=1)       # 下の葉に落ちる影
    spray.color *= (1 - 0.42 * fall * (1 - there))[..., None]
    high = ndimage.gaussian_filter(high + 1.5 * middle * there, 3)
    down, right = np.gradient(high)
    steep = np.sqrt(1 + down ** 2 + right ** 2)
    light = np.clip(0.55 + 0.45 / steep + 0.16 * (down * 0.8 + right * 0.4) / steep, 0, 1)
    spray.color = mix(spray.color, mix(np.array((142, 166, 206), float), np.array((240, 245, 252), float), light), there)
    spray.cover = np.maximum(spray.cover, there)


# もみの枝。平たく広がる小枝に、短い針の葉がびっしり並ぶ。snow は、雪の載る割合
def fir(seed, tones, snow=0.0, bark=(88, 70, 54)):
    spray = Spray(seed)
    rng = spray.rng
    main = curve((0.5, 1.0), (0.5 + rng.uniform(-0.05, 0.05), 0.6), (0.5 + rng.uniform(-0.05, 0.05), 0.17), 20)
    twigs, left = [], rng.random() < 0.5
    for t in np.linspace(0.10, 0.90, 11):
        k = min(18, int(t * 19))
        (x, y), (x1, y1) = main[k], main[k + 1]
        way = math.atan2(y1 - y, x1 - x) + (1 if left else -1) * rng.uniform(0.80, 1.05)
        left = not left
        long = 0.40 * (1.08 - 0.72 * t) * rng.uniform(0.82, 1.1)
        bend = way - (1 if left else -1) * -0.18
        middle = (x + math.cos(way) * long * 0.5, y + math.sin(way) * long * 0.5)
        end = (middle[0] + math.cos(bend) * long * 0.5, middle[1] + math.sin(bend) * long * 0.5)
        twigs.append((curve((x, y), middle, end, 9), 0.6))
    twigs.append((main, 1.0))
    # 奥（下の面）の葉、茎、手前の葉の順。奥ほど暗い
    for layer, (dark, spread, gap) in enumerate(((0.50, 1.05, 0.0105), (0.80, 0.85, 0.0095), (1.10, 0.55, 0.012))):
        if layer == 1:
            for points, thick in twigs:
                spray.stem(points, np.linspace(0.011, 0.004, len(points)) * thick, bark)
        for points, thick in twigs:
            long = sum(math.dist(a, b) for a, b in zip(points, points[1:]))
            count = int(long / gap)
            for i in range(count):
                t = (i + rng.random()) / count
                k = min(len(points) - 2, int(t * (len(points) - 1)))
                part = t * (len(points) - 1) - k
                (x, y), (x1, y1) = points[k], points[k + 1]
                x, y, way = x + (x1 - x) * part, y + (y1 - y) * part, math.atan2(y1 - y, x1 - x)
                for flip in (-1, 1):
                    lean = way + flip * spread * rng.uniform(0.75, 1.2)
                    size = rng.uniform(0.048, 0.066) * (1 - 0.35 * t)
                    tone = mix(mix(tones[0], tones[1], rng.uniform(0, 1) * (0.25 + 0.6 * t)), tones[2], rng.uniform(0, 0.6))
                    light = dark * rng.uniform(0.82, 1.16) * (0.72 + 0.34 * t)
                    end = (x + math.cos(lean) * size, y + math.sin(lean) * size)
                    spray.stem([(x, y), ((x + end[0]) / 2, (y + end[1]) / 2), end], (0.0062, 0.0062, 0.0022), np.asarray(tone) * light)
    if snow > 0:
        pile(spray, twigs, snow, seed)
        # 雪のふちから、葉が突き出す
        for points, thick in twigs:
            long = sum(math.dist(a, b) for a, b in zip(points, points[1:]))
            for i in range(int(long / 0.055)):
                t = rng.random()
                k = min(len(points) - 2, int(t * (len(points) - 1)))
                (x, y), (x1, y1) = points[k], points[k + 1]
                way, flip = math.atan2(y1 - y, x1 - x), rng.choice((-1, 1))
                off, lean = rng.uniform(0.018, 0.030) * flip, way + flip * rng.uniform(0.5, 0.9)
                x, y, size = x - math.sin(way) * off, y + math.cos(way) * off, rng.uniform(0.036, 0.052) * (1 - 0.3 * t)
                tone = mix(tones[0], tones[1], rng.uniform(0, 0.8)) * rng.uniform(0.72, 1.05)
                end = (x + math.cos(lean) * size, y + math.sin(lean) * size)
                spray.stem([(x, y), ((x + end[0]) / 2, (y + end[1]) / 2), end], (0.0056, 0.0056, 0.002), tone)
    return spray


def xm_fir_twig():
    save("xm_fir_twig", [fir(300 + i, ((48, 84, 52), (112, 142, 84), (52, 92, 76))) for i in range(4)])


def yk_fir_twig():
    save("yk_fir_twig", [fir(400 + i, ((50, 76, 58), (92, 116, 80), (58, 88, 82)), snow) for i, snow in enumerate((0.3, 0.6, 0.8, 1.0))])


# 遠くの山の尾根に並ぶ、雪をかぶった小さな針葉樹。山の色にかすんでいる
def yk_far_twig():
    sprays = []
    for i in range(4):
        spray = Spray(500 + i)
        rng = spray.rng
        ys, xs = np.mgrid[0:spray.size, 0:spray.size]
        x, y = (xs + 0.5) / spray.size - 0.5, 1 - (ys + 0.5) / spray.size            # y は根元が 0
        tall, wide, count = rng.uniform(0.86, 0.96), rng.uniform(0.17, 0.22), 7
        rough = (noise(x.shape, 26, 500 + i) * 0.030 + noise(x.shape, 9, 520 + i) * 0.014) * np.clip((tall - y) * 2.6, 0.1, 1)
        cover, light = np.zeros(x.shape), np.zeros(x.shape)
        for k in range(count):                                                       # 下の段から
            low, high = tall * (0.10 + 0.86 * k / count), tall * (0.10 + 0.86 * (k + 1.75) / count)
            up = (y - low) / (min(high, tall) - low)
            side = wide * (1 - k / count) ** 0.9 * (1 - np.clip(up, 0, 1)) + 0.012
            lean = (rng.uniform(-0.03, 0.03) - np.abs(x) * 0.35) * (up < 0.5)              # 枝先は垂れる
            there = step(-0.006, 0.006, side + rough - np.abs(x)) * step(-0.012, 0.012, y - low - lean) * step(1.02, 0.98, up)
            shade = 0.24 + 0.66 * np.clip(up * 1.5, 0, 1) + rough * 6
            light, cover = light * (1 - there) + shade * there, np.maximum(cover, there)
        trunk = step(0.020, 0.012, np.abs(x) + 0.012 * np.clip(y / tall, 0, 1)) * (y < tall + 0.02)      # 幹と、とがった先
        white = step(0.50, 0.86, light + 0.55 * noise(x.shape, 40, 540 + i) * 0.3) * cover
        spray.color = mix(mix(np.array((44, 62, 84), float), np.array((86, 110, 134), float), np.clip(light, 0, 1)), np.array((176, 196, 222), float), white * 0.8)
        spray.cover = np.maximum(cover, trunk)
        sprays.append(spray)
    save("yk_far_twig", sprays)


# もみじの葉。先は 7 つで、深く切れ込む
def momiji(rng):
    turn = [0.0, 0.62, -0.62, 1.22, -1.22, 1.95, -1.95]
    long = [1.0, 0.93, 0.93, 0.74, 0.74, 0.40, 0.40]
    return [(a + rng.normal(0, 0.05), b * rng.uniform(0.92, 1.05), w) for a, b, w in zip(turn, long, (0.150, 0.140, 0.140, 0.115, 0.115, 0.070, 0.070))]


# つたの葉。先は 5 つで、浅く切れ込む
def tsuta(rng):
    turn = [0.0, 0.85, -0.85, 1.75, -1.75]
    long = [1.0, 0.80, 0.80, 0.56, 0.56]
    return [(a + rng.normal(0, 0.06), b * rng.uniform(0.90, 1.08), w) for a, b, w in zip(turn, long, (0.34, 0.30, 0.30, 0.24, 0.24))]


AUTUMN = (((172, 44, 30), (214, 84, 34)), ((190, 66, 28), (226, 138, 48)), ((146, 32, 34), (196, 56, 32)), ((112, 108, 44), (206, 120, 44)))


# 色づいた、もみじの枝
def maple(seed, deep, bright):
    spray = Spray(seed)
    rng = spray.rng

    def leaf(x, y, way, depth):
        long = rng.uniform(0.125, 0.165) * (0.88 + 0.2 * depth)
        inner = 0.62 + 0.42 * min(1, (1 - y) * 1.5)
        light = (0.50 + 0.72 * depth ** 1.2) * inner * (1 + rng.normal(0, 0.10))
        tone = mix(np.array(deep, float), np.array(bright, float), rng.uniform(0, 1) ** 1.4 * (0.4 + 0.6 * depth))
        stalk = 0.045
        end = (x + math.cos(way) * stalk, y + math.sin(way) * stalk)
        spray.stem([(x, y), end], (0.0030, 0.0022), (124, 52, 40))
        # 葉は、だいたい垂れて開く。横から見えるものは細い
        spray.palm(*end, way * 0.7 + 0.3 * rng.uniform(-1, 1), long, momiji(rng), tone, light, squash=rng.uniform(0.72, 1.0), edge=tone * 0.8, vein=0.35)

    branches(spray, 0.78, 7, 0.062, leaf, (84, 62, 52))
    return spray


def ru_maple_twig():
    save("ru_maple_twig", [maple(600 + i, *AUTUMN[k]) for i, k in enumerate((0, 1, 2, 3, 0, 1))])


def ru_ivy_twig():
    sprays = []
    for seed in range(5):
        spray = Spray(700 + seed)
        rng = spray.rng
        main = curve((0.5, 1.0), (0.5 + rng.uniform(-0.16, 0.16), 0.62), (0.5 + rng.uniform(-0.16, 0.16), 0.22), 16)
        spray.stem(main, np.linspace(0.0085, 0.004, 16), (92, 66, 46))
        leaves, left, t = [], rng.random() < 0.5, 0.06
        while t < 1.0:
            k = min(14, int(t * 15))
            (x, y), (x1, y1) = main[k], main[k + 1]
            leaves.append((rng.random() + 0.25 * t, x, y, math.atan2(y1 - y, x1 - x) + (1 if left else -1) * rng.uniform(0.5, 1.25), t))
            left, t = not left, t + rng.uniform(0.055, 0.085)
        leaves.append((2.0, *main[-1], -math.pi / 2 + rng.uniform(-0.5, 0.5), 1.0))
        for i, (_, x, y, way, t) in enumerate(sorted(leaves)):
            depth = i / len(leaves)
            stalk = rng.uniform(0.06, 0.12)
            end = (x + math.cos(way) * stalk, y + math.sin(way) * stalk)
            spray.stem([(x, y), end], (0.0036, 0.0030), (120, 104, 62))
            tone = green(rng, depth, 0.8) * np.array((0.80, 0.94, 0.86))
            old = rng.random() < 0.12
            tone, edge = (np.array((138, 92, 48), float), (104, 66, 40)) if old else (tone, tone * 0.82)
            light = (0.58 + 0.62 * depth) * (0.72 + 0.34 * t) * (1 + rng.normal(0, 0.10))
            spray.palm(*end, way * 0.55 + rng.uniform(-0.35, 0.35) - math.pi / 2 * 0.45, rng.uniform(0.135, 0.205) * (1.1 - 0.35 * t), tsuta(rng), tone, light, squash=rng.uniform(0.78, 1.0), edge=edge, vein=0.75)
        sprays.append(spray)
    save("ru_ivy_twig", sprays)


# しだの株。根元から、弓なりの葉が扇のように広がる。葉の左右には、細い小枝が並び、先へ行くほど短い
def ru_fern_twig():
    sprays = []
    for seed in range(5):
        spray = Spray(800 + seed)
        rng = spray.rng
        fronds = [(a + rng.normal(0, 0.09), rng.uniform(0.40, 0.52)) for a in np.linspace(-1.32, 1.32, 9)]
        order = rng.permutation(len(fronds))
        for rank, k in enumerate(order):
            turn, long = fronds[k]
            depth = rank / (len(fronds) - 1)                                 # 0 が奥、1 が手前
            long *= 1.05 - 0.20 * abs(turn)
            middle = (0.5 + math.sin(turn * 0.62) * long * 0.62, 1 - math.cos(turn * 0.62) * long * 0.78)
            end = (0.5 + math.sin(turn) * long * 1.02, 1 - max(0.05, math.cos(turn) * long * 0.94 - 0.06 * abs(turn)))
            main = curve((0.5, 1.0), middle, end, 40)
            tone = mix(np.array((62, 96, 44), float), np.array((122, 148, 66), float), rng.uniform(0.0, 0.7) * (0.3 + 0.7 * depth))
            count = 19
            for i in range(count):
                t = 0.16 + 0.84 * (i + 0.5) / count
                n = min(38, int(t * 39))
                (x, y), (x1, y1) = main[n], main[n + 1]
                way = math.atan2(y1 - y, x1 - x)
                size = 0.104 * min(1.0, (t - 0.08) * 4.0) * (1 - t) ** 0.62 * rng.uniform(0.88, 1.1) + 0.010
                for flip in (-1, 1):
                    light = (0.46 + 0.62 * depth) * (0.66 + 0.44 * t) * (1.10 if (flip > 0) == (turn < 0) else 0.86) * rng.uniform(0.9, 1.1)
                    spray.leaf(x, y, way + flip * (1.22 - 0.42 * t) + rng.normal(0, 0.05), size, 0.019 * min(1, size / 0.05), tone * rng.uniform(0.9, 1.1), light, shape=(1.9, 0.6, 0.35), fold=0.1 * flip, vein=0.3, shadow=0.25)
            spray.stem(main, np.linspace(0.0050, 0.0016, 40), np.array((112, 100, 58)) * (0.55 + 0.5 * depth))
        sprays.append(spray)
    save("ru_fern_twig", sprays)


if __name__ == "__main__":
    pictures = {name: work for name, work in globals().items() if name.endswith("_twig")}
    for name in sys.argv[1:] or pictures:
        pictures[name]()
