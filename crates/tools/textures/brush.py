# 建物や屋台の絵を、numpy で描くための道具（altstadt.py と markt.py が使う）
import math
import os
import random

import numpy as np
from PIL import Image, ImageDraw, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))


def save(picture, name, size=None, kind="jpg"):
    image = Image.fromarray(np.clip(picture, 0, 255).astype(np.uint8))
    if size:
        image = image.resize(size, Image.LANCZOS)
    path = os.path.join(HERE, f"{name}.{kind}")
    image.save(path, **({"quality": 93, "subsampling": 0} if kind == "jpg" else {"optimize": True}))
    print(name, image.size)


# 光る所の絵。強さ（0〜1）を、見た目の明るさで書く
def save_glow(mask, name, size):
    image = Image.fromarray((np.clip(mask, 0, 1) ** (1 / 2.2) * 255).astype(np.uint8))
    image.resize(size, Image.BOX).save(os.path.join(HERE, f"{name}.glow.png"), optimize=True)


def step(low, high, v):
    t = np.clip((v - low) / (high - low), 0, 1)
    return t * t * (3 - 2 * t)


def mix(a, b, part):
    a, b = np.asarray(a, float), np.asarray(b, float)
    return a + (b - a) * (part[..., None] if np.ndim(part) else part)


# 端がつながるむら。平均 0、ばらつき 1。size は横と縦のむらの大きさ（画素）
def noise(shape, size, seed):
    wide, tall = size if isinstance(size, tuple) else (size, size)
    grain = np.random.default_rng(seed).normal(size=shape)
    fx, fy = np.meshgrid(np.fft.rfftfreq(shape[1]), np.fft.fftfreq(shape[0]))
    out = np.fft.irfft2(np.fft.rfft2(grain) * np.exp(-((fx * wide) ** 2 + (fy * tall) ** 2) * 6), shape)
    return (out - out.mean()) / out.std()


def soft(image, radius):
    fx, fy = np.meshgrid(np.fft.rfftfreq(image.shape[1]), np.fft.fftfreq(image.shape[0]))
    return np.fft.irfft2(np.fft.rfft2(image) * np.exp(-2 * (math.pi * radius) ** 2 * (fx * fx + fy * fy)), image.shape)


# 高さ（画素）を、左上からの光で照らした明るさ。くぼみは暗い
def lit(height, strength=1.0, hollow=6.0):
    dx = np.roll(height, -1, 1) - np.roll(height, 1, 1)
    dy = np.roll(height, -1, 0) - np.roll(height, 1, 0)
    slope = (dx * 0.5 + dy * 0.85) * 0.5 * strength
    return np.clip(1 + slope / np.sqrt(1 + slope * slope) * 0.55, 0.3, 1.6) * np.clip(1 - np.clip(soft(height, hollow) - height, 0, None) * 0.09 * strength, 0.45, 1)


FONT = "/usr/share/fonts/opentype/noto/NotoSerifCJK-Bold.ttc"


# 1 枚の絵。場所は m（左上が 0、下が正）。2 倍で描いて縮める。glow は、自分で光って見える強さ
class Sheet:
    def __init__(self, width, height, size, back=(0, 0, 0), seed=1):
        self.width, self.height, self.size = width, height, size
        self.wide, self.tall = size[0] * 2, size[1] * 2
        self.kx, self.ky = self.wide / width, self.tall / height
        self.picture = np.zeros((self.tall, self.wide, 3)) + np.asarray(back, float)
        self.glow = np.zeros((self.tall, self.wide))
        self.rng = random.Random(seed)
        self.grain = noise((self.tall, self.wide), 3, seed + 900)

    # 場所の表を、描く範囲だけ切り出す
    def view(self, x0, y0, x1, y1):
        a, b = max(0, int(x0 * self.kx)), min(self.wide, int(x1 * self.kx) + 2)
        c, d = max(0, int(y0 * self.ky)), min(self.tall, int(y1 * self.ky) + 2)
        if a >= b or c >= d:
            return None
        ys, xs = np.mgrid[c:d, a:b]
        return (slice(c, d), slice(a, b)), (xs + 0.5) / self.kx, (ys + 0.5) / self.ky

    # inside は境目からの距離（m、内側が正）。shadow は後ろに落ちる影の濃さ
    def dab(self, box, inside, color, glow=None, shadow=0.55, drop=0.018, edge=0.0016):
        pad = 0.05
        got = self.view(box[0] - pad, box[1] - pad, box[2] + pad, box[3] + pad)
        if got is None:
            return
        at, x, y = got
        if shadow:
            under = inside(x - drop * 0.6, y - drop)
            self.picture[at] *= (1 - shadow * step(-drop, drop * 0.7, under))[..., None]
        cover = step(-edge, edge, inside(x, y))
        tone = color(x, y) if callable(color) else np.asarray(color, float) * np.ones((*x.shape, 3))
        self.picture[at] = mix(self.picture[at], tone, cover)
        if glow is not None:
            self.glow[at] = self.glow[at] * (1 - cover) + (glow(x, y) if callable(glow) else glow) * cover

    def rect(self, x0, y0, x1, y1, color, round_=0.0, bulge=0.0, **more):
        cx, cy, hx, hy = (x0 + x1) / 2, (y0 + y1) / 2, (x1 - x0) / 2, (y1 - y0) / 2

        def inside(x, y):
            dx, dy = np.abs(x - cx) - hx + round_, np.abs(y - cy) - hy + round_
            return round_ - np.hypot(np.maximum(dx, 0), np.maximum(dy, 0)) - np.minimum(np.maximum(dx, dy), 0)

        def tone(x, y):
            base = color(x, y) if callable(color) else np.asarray(color, float) * np.ones((*x.shape, 3))
            if bulge:     # 縦の筒の丸み
                u = np.clip((x - cx) / hx, -1, 1)
                base = base * (1 - bulge + bulge * 1.25 * np.sqrt(np.clip(1 - (u + 0.25) ** 2 * 0.8, 0, 1)))[..., None]
            return base
        self.dab((x0, y0, x1, y1), inside, tone, **more)

    def disc(self, cx, cy, r, color, **more):
        self.dab((cx - r, cy - r, cx + r, cy + r), lambda x, y: r - np.hypot(x - cx, y - cy), color, **more)

    # ガラス玉。灯りの映り込みと、上の留め具
    def ball(self, cx, cy, r, color, cap=True, **more):
        color = np.asarray(color, float)

        def tone(x, y):
            u, v = (x - cx) / r, (y - cy) / r
            z = np.sqrt(np.clip(1 - u * u - v * v, 0, 1))
            light = np.clip(-0.35 * u - 0.62 * v + 0.70 * z, 0, 1)
            back = np.clip(0.55 * u + 0.75 * v + 0.1 * z, 0, 1) ** 2
            base = color * (0.22 + 0.95 * light + 0.45 * back)[..., None]
            gleam = np.exp(-((u + 0.32) ** 2 + (v + 0.46) ** 2) * 30) + 0.5 * np.exp(-((u - 0.38) ** 2 + (v - 0.52) ** 2) * 50) + 0.25 * np.exp(-((u + 0.05) ** 2 * 2 + (v + 0.72) ** 2 * 30))
            return mix(base, (255, 248, 228), np.clip(gleam, 0, 1))
        self.dab((cx - r, cy - r, cx + r, cy + r), lambda x, y: r - np.hypot(x - cx, y - cy), tone, **more)
        if cap:
            self.rect(cx - r * 0.2, cy - r * 1.22, cx + r * 0.2, cy - r * 0.92, (214, 176, 92), shadow=0)

    def line(self, points, wide, color, **more):
        xs, ys = [p[0] for p in points], [p[1] for p in points]

        def inside(x, y):
            far = np.full(x.shape, 9.0)
            for (ax, ay), (bx, by) in zip(points, points[1:]):
                t = np.clip(((x - ax) * (bx - ax) + (y - ay) * (by - ay)) / max((bx - ax) ** 2 + (by - ay) ** 2, 1e-9), 0, 1)
                far = np.minimum(far, np.hypot(x - ax - (bx - ax) * t, y - ay - (by - ay) * t))
            return wide / 2 - far
        self.dab((min(xs) - wide, min(ys) - wide, max(xs) + wide, max(ys) + wide), inside, color, **more)

    # 多角形。角は (x, y)
    def shape(self, points, color, **more):
        xs, ys = [p[0] for p in points], [p[1] for p in points]

        def inside(x, y):
            far, odd = np.full(x.shape, 9.0), np.zeros(x.shape, bool)
            for (ax, ay), (bx, by) in zip(points, points[1:] + points[:1]):
                t = np.clip(((x - ax) * (bx - ax) + (y - ay) * (by - ay)) / max((bx - ax) ** 2 + (by - ay) ** 2, 1e-9), 0, 1)
                far = np.minimum(far, np.hypot(x - ax - (bx - ax) * t, y - ay - (by - ay) * t))
                if ay != by:
                    odd ^= ((ay > y) != (by > y)) & (x < (bx - ax) * (y - ay) / (by - ay) + ax)
            return np.where(odd, far, -far)
        self.dab((min(xs), min(ys), max(xs), max(ys)), inside, color, **more)

    def text(self, cx, cy, text, tall, color, font=FONT):
        k = 2
        face = ImageFont.truetype(font, int(tall * self.ky * k))
        x0, y0, x1, y1 = face.getbbox(text)
        image = Image.new("L", (x1 - x0 + 8, y1 - y0 + 8))
        ImageDraw.Draw(image).text((4 - x0, 4 - y0), text, fill=255, font=face)
        image = image.resize((max(1, int(image.width / k * self.kx / self.ky)), max(1, image.height // k)), Image.LANCZOS)
        mask = np.asarray(image, float) / 255
        a, c = int(cx * self.kx - mask.shape[1] / 2), int(cy * self.ky - mask.shape[0] / 2)
        at = (slice(c, c + mask.shape[0]), slice(a, a + mask.shape[1]))
        self.picture[at] = mix(self.picture[at], color, mask)

    def finish(self, name, small=None, kind="png"):
        self.picture *= (1 + 0.018 * self.grain)[..., None]
        save(self.picture, name, self.size, kind)
        if small:
            save_glow(self.glow, name, small)


# 中から光る紙の星
def paper_star(s, cx, cy, r, color, points=8):
    color = np.asarray(color, float)

    def form(x, y):
        a = np.arctan2(y - cy, x - cx) / math.tau * points
        part = np.abs((a % 1) - 0.5) * 2                                  # 1 が先、0 が谷
        far = np.hypot(x - cx, y - cy) / r
        # 先と谷を結ぶ直線
        half = math.pi / points
        theta = (1 - part) * half
        edge = 0.44 * math.sin(half) / (np.sin(theta) * (1 - 0.44 * math.cos(half)) + 0.44 * math.sin(half) * np.cos(theta))
        return far, edge, a

    def tone(x, y):
        far, edge, a = form(x, y)
        facet = np.where((a % 1) < 0.5, 1.0, 0.74)
        warm = np.clip(1.25 - far * 0.75, 0.3, 1.2)
        return np.clip(mix(color, (255, 244, 206), np.clip(0.75 - far, 0, 1)) * (facet * warm)[..., None], 0, 255)
    s.dab((cx - r, cy - r, cx + r, cy + r), lambda x, y: (form(x, y)[1] - form(x, y)[0]) * r * 0.6, tone, glow=lambda x, y: np.clip(1.1 - form(x, y)[0] * 0.6, 0.4, 1), shadow=0.2)


# ろうそくの並ぶ、木のアーチ（シュヴィップボーゲン）
def candle_arch(s, cx, base, wide):
    r = wide / 2
    wood = (206, 158, 100)
    s.dab((cx - r, base - r * 0.8, cx + r, base), lambda x, y: np.minimum(0.012 - np.abs(np.hypot(x - cx, (y - base) * 1.32) - r * 0.93), base - y), wood, glow=0.3)
    s.rect(cx - r, base - 0.03, cx + r, base, wood, glow=0.25)
    # 切り抜きの、家と木と教会
    for dx, high, w in ((-0.55, 0.16, 0.13), (-0.28, 0.24, 0.10), (0.02, 0.36, 0.13), (0.34, 0.22, 0.12), (0.60, 0.15, 0.12)):
        x0, w, h = cx + dx * r, w * r * 1.6, high * r * 1.5
        s.shape([(x0 - w / 2, base - 0.03), (x0 - w / 2, base - 0.03 - h * 0.6), (x0, base - 0.03 - h), (x0 + w / 2, base - 0.03 - h * 0.6), (x0 + w / 2, base - 0.03)], (150, 104, 60), glow=0.2)
        s.rect(x0 - w * 0.13, base - 0.03 - h * 0.45, x0 + w * 0.13, base - 0.03 - h * 0.2, (255, 214, 120), glow=0.9, shadow=0)
    for i in range(7):
        a = math.pi * (0.08 + i * 0.14)
        x, y = cx - math.cos(a) * r * 0.93, base - math.sin(a) * r * 0.93 / 1.32
        s.rect(x - 0.006, y - 0.045, x + 0.006, y, (244, 236, 214), shadow=0, glow=0.5)
        s.disc(x, y - 0.056, 0.011, (255, 236, 180), shadow=0, glow=1.0, edge=0.004)
