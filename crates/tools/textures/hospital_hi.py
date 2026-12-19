#!/usr/bin/env python3
# HOSPITAL 6 階の講堂と屋上の模様（ho_hi_*.png）。リポジトリ直下で実行する
#   python3 crates/tools/textures/hospital_hi.py
# 元の写真は Poly Haven（CC0）: concrete_floor_worn_001, concrete_wall_003, concrete_moss, bitumen, rusty_metal_02,
#   rusty_painted_metal, stretch_poplin, worn_cracked_plaster
import math
import os
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import hospital as base  # noqa: E402
from hospital import photo, size, gray, detail, tint, mix, smooth, blur, cover, save, stains, font  # noqa: E402


def arr(img):
    return np.asarray(img, dtype=np.float32) / 255.0


def to_img(a):
    return Image.fromarray((np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8))


def gblur(a, r):
    # 正方形でなくてもよいぼかし（端はつなげない）
    if a.ndim == 2:
        return np.asarray(Image.fromarray((np.clip(a, 0, 1) * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(r)), dtype=np.float32) / 255.0
    return np.stack([gblur(a[..., k], r) for k in range(a.shape[2])], -1)


def noise(h, w, scale, seed):
    # 低周波のむら（0〜1）
    g = np.random.default_rng(seed)
    n = g.random((max(2, h // scale + 2), max(2, w // scale + 2))).astype(np.float32)
    return np.asarray(Image.fromarray(n).resize((w, h), Image.BICUBIC)).clip(0, 1)


def fit(a, w, h):
    return np.asarray(Image.fromarray((np.clip(a, 0, 1) * 255).astype(np.uint8)).resize((w, h), Image.LANCZOS), dtype=np.float32) / 255.0


def square(canvas, n):
    # 縦横比のある絵を、正方形の画像に押し込む（面に貼ると元の比に戻る）
    return fit(canvas, n, n)


# ================= 戴帽式の集合写真 =================
def seed_t(x):
    return int(x * 7.3) % 29


def figure(d, cx, top, s, kind, cap=True, seated=False):
    # 顔は描かない。頭は 1 つの楕円、髪と帽子だけ
    hw, hh = 17 * s, 21 * s
    body = {"white": 214 + (seed_t(cx) % 28), "dark": 52, "gray": 150}[kind]
    sh = 190 * s if seated else 220 * s
    y0 = top + hh * 1.7
    d.polygon([(cx - 27 * s, y0), (cx + 27 * s, y0), (cx + 40 * s, y0 + sh), (cx - 40 * s, y0 + sh)], fill=body)
    if kind == "white":
        d.polygon([(cx - 7 * s, y0), (cx + 7 * s, y0), (cx, y0 + 24 * s)], fill=150)
        d.line([(cx, y0 + 24 * s), (cx, y0 + sh)], fill=205, width=max(1, int(2 * s)))
    elif kind == "dark":
        d.polygon([(cx - 10 * s, y0), (cx + 10 * s, y0), (cx, y0 + 34 * s)], fill=225)
    d.ellipse((cx - 6 * s, top + hh * 1.5, cx + 6 * s, y0 + 6 * s), fill=140)
    d.ellipse((cx - hw, top, cx + hw, top + 2 * hh), fill=170)
    d.pieslice((cx - hw - 2 * s, top - 4 * s, cx + hw + 2 * s, top + 2 * hh), 180, 360, fill=24 + seed_t(cx * 1.7))
    d.rectangle((cx - hw - 1 * s, top + hh * 0.75, cx + hw + 1 * s, top + hh * 1.0), fill=34) if kind != "dark" else None
    d.ellipse((cx - hw * 0.85, top + hh * 0.55, cx + hw * 0.85, top + hh * 1.9), fill=172)
    if cap:
        # 戴帽式の白い帽子（小ぶりの帆形）
        d.polygon([(cx - 15 * s, top + 3 * s), (cx + 15 * s, top + 3 * s), (cx + 13 * s, top - 13 * s), (cx - 13 * s, top - 13 * s)], fill=242)
        d.line([(cx - 15 * s, top + 3 * s), (cx + 15 * s, top + 3 * s)], fill=120, width=max(1, int(2 * s)))


def group_photo(seed, label, caption2, big, candles):
    rng = np.random.default_rng(seed)
    W, H = 1536, 1024
    x0, y0, x1, y1 = 150, 100, 1386, 700
    pw, ph = x1 - x0, y1 - y0
    p = Image.new("L", (pw, ph), 118)
    d = ImageDraw.Draw(p)
    # 幕のひだと、床（ステージ）
    xs = np.arange(pw)
    fold = 0.5 + 0.5 * np.sin(xs / 23.0 + 1.3 * np.sin(xs / 91.0))
    for x in range(pw):
        v = int(78 + 40 * fold[x])
        d.line((x, 0, x, int(ph * 0.72)), fill=v)
    d.rectangle((0, int(ph * 0.72), pw, ph), fill=108)
    # 壇の段（後列は段の上に立つ）
    for k, yy in enumerate((0.60, 0.66)):
        d.rectangle((0, int(ph * yy), pw, int(ph * (yy + 0.06))), fill=96 + 10 * k)
    # 幕の上の掛け文字
    f = font("gothic", 54)
    for i, ch in enumerate("戴 帽 式" if big else label[-3:]):
        d.text((pw / 2 + (i - 2.5) * 62, 52), ch, font=f, fill=212, anchor="mm")
    d.rectangle((pw / 2 - 210, 92, pw / 2 + 210, 96), fill=200)
    # 左右に花台と、右に旗
    for fx in (60, pw - 70):
        d.rectangle((fx - 34, int(ph * 0.45), fx + 34, int(ph * 0.72)), fill=70)
        d.ellipse((fx - 50, int(ph * 0.26), fx + 50, int(ph * 0.47)), fill=190)
        for _ in range(9):
            a = rng.uniform(0, 6.28)
            r = rng.uniform(10, 40)
            d.ellipse((fx + r * math.cos(a) - 14, int(ph * 0.36) + r * math.sin(a) * 0.7 - 14, fx + r * math.cos(a) + 14, int(ph * 0.36) + r * math.sin(a) * 0.7 + 14), fill=int(rng.integers(150, 235)))
    # 後列（教員と学生）、中列、前列（椅子）
    n1 = 19
    for i in range(n1):
        cx = 150 + (pw - 300) * i / (n1 - 1) + rng.uniform(-6, 6)
        kind = "dark" if i in (0, 1, n1 - 2, n1 - 1) else "white"
        figure(d, cx, 138 + rng.uniform(-6, 6), 0.9, kind, cap=kind == "white")
    n2 = 17
    for i in range(n2):
        cx = 175 + (pw - 350) * i / (n2 - 1) + rng.uniform(-6, 6)
        figure(d, cx, 208 + rng.uniform(-6, 6), 1.0, "white")
    n3 = 11
    xs3 = [190 + (pw - 380) * i / (n3 - 1) for i in range(n3)]
    for i, cx in enumerate(xs3):
        center = i == n3 // 2
        # 椅子の背
        d.rectangle((cx - 34, 330, cx + 34, 372), fill=58)
    for i, cx in enumerate(xs3):
        center = i == n3 // 2
        kind = "dark" if center else ("gray" if i in (0, n3 - 1) else "white")
        figure(d, cx + rng.uniform(-3, 3), 292 + rng.uniform(-4, 4), 1.12, kind, cap=True, seated=True)
        # 膝とそろえた足
        if kind != "dark":
            d.ellipse((cx - 36, 478, cx + 36, 520), fill=226)
        else:
            d.ellipse((cx - 38, 478, cx + 38, 520), fill=60)
        d.rectangle((cx - 28, 510, cx - 6, 590), fill=190 if not center else 70)
        d.rectangle((cx + 6, 510, cx + 28, 590), fill=190 if not center else 70)
        d.rectangle((cx - 32, 588, cx - 4, 600), fill=70)
        d.rectangle((cx + 4, 588, cx + 32, 600), fill=70)
    a = arr(p)
    glow = np.zeros_like(a)
    if candles:
        for i, cx in enumerate(xs3):
            if i == n3 // 2:
                continue
            fy = 462
            d2 = ImageDraw.Draw(p)
            d2.rectangle((cx + 12, fy, cx + 17, fy + 30), fill=215)
            d2.ellipse((cx + 10, fy - 14, cx + 19, fy + 2), fill=255)
            glow[fy - 14:fy + 2, int(cx) + 8:int(cx) + 20] = 1.0
        a = arr(p)
    a = gblur(a, 3.2)
    # 写真らしい粒子、フラッシュの明暗
    yy, xx = np.mgrid[0:ph, 0:pw].astype(np.float32)
    fl = 1.12 - 0.5 * (((xx - pw / 2) / (pw * 0.62)) ** 2 + ((yy - ph * 0.55) / (ph * 0.8)) ** 2)
    a = a * fl
    a = a + gblur(glow, 14) * 0.55 + gblur(glow, 4) * 0.4
    a = a + rng.standard_normal(a.shape).astype(np.float32) * 0.055
    a = np.clip(a, 0, 1)
    # 色あせ: 黒が浮き、白が沈む
    a = 0.20 + 0.60 * a
    # 余白（マット）と額
    canvas = np.zeros((H, W, 3), np.float32)
    canvas[:] = np.array([0.90, 0.88, 0.80])
    ink = np.array([1.0, 0.97, 0.88])
    canvas[y0:y1, x0:x1] = a[..., None] * ink * np.array([0.96, 0.92, 0.82])
    img = to_img(canvas)
    d = ImageDraw.Draw(img)
    d.rectangle((x0 - 6, y0 - 6, x1 + 5, y1 + 5), outline=(150, 140, 120), width=3)
    ink = (60, 56, 52)
    d.text((W / 2, 770), label, font=font("mincho", 62), fill=ink, anchor="mm")
    d.text((W / 2, 842), caption2, font=font("mincho", 38), fill=ink, anchor="mm")
    if big:
        d.text((W / 2, 912), "前列中央　総婦長　堀キヨ　　その右　早瀬陽子", font=font("mincho", 34), fill=(84, 78, 72), anchor="mm")
    c = arr(img)
    # 紙の黄ばみと染み、傷
    s = stains(1024, seed=seed)
    s = fit(s, W, H)
    c = mix(c, c * np.array([0.78, 0.70, 0.52]), s * 0.45)
    scr = np.zeros((H, W), np.float32)
    for _ in range(7):
        x = int(rng.integers(x0, x1))
        scr[int(rng.integers(y0, y1 - 200)):, x:x + 1] = rng.uniform(0.1, 0.3)
    c = c + gblur(scr, 0.8)[..., None] * 0.5 * (np.arange(H)[:, None, None] > y0)
    # 額縁（暗い木）
    fr = 38
    wood = np.array([0.20, 0.13, 0.08])
    g = (0.8 + 0.4 * noise(H, W, 6, seed))[..., None]
    for sl in ((slice(0, fr), slice(None)), (slice(H - fr, H), slice(None)), (slice(None), slice(0, fr)), (slice(None), slice(W - fr, W))):
        c[sl] = wood * g[sl]
    c[fr:fr + 5, fr:W - fr] *= 0.6
    return c


# ================= 黒板の寄せ書き =================
def chalk_layer(shape, items, seed):
    # items: (kind, ...) を粉の質感で重ねる。返り値は色つきの層とその濃さ
    H, W = shape
    rng = np.random.default_rng(seed)
    rgb = np.zeros((H, W, 3), np.float32)
    amt = np.zeros((H, W), np.float32)
    colors = {"w": (0.93, 0.93, 0.90), "y": (0.95, 0.86, 0.45), "p": (0.93, 0.62, 0.68), "b": (0.62, 0.82, 0.93), "g": (0.65, 0.88, 0.66)}
    for it in items:
        col = np.array(colors[it["c"]], np.float32)
        pad = int(it.get("pad", 40))
        m = Image.new("L", it["size"], 0)
        dd = ImageDraw.Draw(m)
        it["draw"](dd, it["size"])
        if it.get("rot"):
            m = m.rotate(it["rot"], resample=Image.BICUBIC, expand=True)
        a = arr(m)
        h, w = a.shape
        # 粉のかすれ
        gr = noise(h, w, 3, int(rng.integers(1e6))) * 0.6 + rng.random((h, w)).astype(np.float32) * 0.5
        a = smooth(gblur(a, 1.0) * (0.4 + 0.8 * gr) - 0.15, 0.08, 0.5) * it.get("k", 0.9)
        x, y = it["at"]
        x0, y0 = int(x - w / 2), int(y - h / 2)
        xa, ya = max(0, x0), max(0, y0)
        xb, yb = min(W, x0 + w), min(H, y0 + h)
        if xb <= xa or yb <= ya:
            continue
        sub = a[ya - y0:yb - y0, xa - x0:xb - x0]
        cur = amt[ya:yb, xa:xb]
        new = np.maximum(cur, sub)
        t = (sub / np.maximum(new, 1e-4))[..., None]
        rgb[ya:yb, xa:xb] = rgb[ya:yb, xa:xb] * (1 - t) + col * t
        amt[ya:yb, xa:xb] = new
    return rgb, amt


def text_item(txt, kind, px, at, c="w", rot=0, k=0.9, vertical=False):
    f = font(kind, px)
    n = len(txt)
    w = int(px * (1.05 if vertical else n * 1.06) + 60)
    h = int(px * (n * 1.1 if vertical else 1.0) + 60)

    def draw(d, sz):
        if vertical:
            for i, ch in enumerate(txt):
                d.text((sz[0] / 2, 30 + px * (i + 0.55) * 1.08), ch, font=f, fill=255, anchor="mm")
        else:
            d.text((sz[0] / 2, sz[1] / 2), txt, font=f, fill=255, anchor="mm")
    return {"size": (w, h), "draw": draw, "at": at, "c": c, "rot": rot, "k": k}


def shape_item(fn, w, h, at, c, rot=0, k=0.9):
    return {"size": (w, h), "draw": fn, "at": at, "c": c, "rot": rot, "k": k}


def blackboard():
    W, H = 3072, 1024
    rng = np.random.default_rng(7)
    g = detail(photo("concrete_wall_003"), 1024)
    g = fit(g, W, H)
    base_c = np.array([0.075, 0.125, 0.105])
    img = g[..., None] * base_c * 1.0
    # 黒板消しのあと（広い弧と、白い粉の溜まり）
    smear = np.zeros((H, W), np.float32)
    for _ in range(26):
        cx, cy = rng.uniform(100, W - 100), rng.uniform(100, H - 100)
        ln, ang = rng.uniform(250, 700), rng.uniform(-0.5, 0.5)
        pts = [(cx + ln * (t - 0.5) * math.cos(ang), cy + ln * (t - 0.5) * math.sin(ang) + 30 * math.sin(t * 6)) for t in np.linspace(0, 1, 12)]
        m = Image.new("L", (W, H), 0)
        ImageDraw.Draw(m).line(pts, fill=255, width=int(rng.uniform(70, 120)))
        smear = np.maximum(smear, arr(m) * rng.uniform(0.25, 0.6))
    smear = gblur(smear, 18) * (0.5 + 0.5 * noise(H, W, 40, 3))
    img = img + smear[..., None] * np.array([0.34, 0.37, 0.34])
    # 前に書いてあった字が消し残る（当直表）
    ghost = [text_item("3月 当直表", "gothic", 70, (2650, 250), "w", 2, 0.30),
             text_item("日 準 深", "gothic", 60, (2640, 340), "w", 2, 0.24)]
    gl, ga = chalk_layer((H, W), ghost, 11)
    img = img * (1 - ga[..., None]) + gl * ga[..., None]
    # 本番
    items = []
    items.append(text_item("早瀬主任", "black", 270, (1500, 330), "w", -1.5, 0.98))
    items.append(text_item("お疲れさまでした", "black", 165, (1500, 565), "y", -1.0, 0.96))
    # 下線の波
    def wave(d, sz):
        pts = [(x, 30 + 14 * math.sin(x / 38.0)) for x in range(10, sz[0] - 10, 6)]
        d.line(pts, fill=255, width=9)
    items.append(shape_item(wave, 1500, 60, (1500, 690), "p", -1, 0.9))
    msgs = [
        ("ありがとうございました", 70, (480, 120), "w", -3), ("陽子さん 35年 おつかれさま", 64, (520, 850), "b", 3),
        ("新しい病院でもよろしくね", 62, (2640, 640), "w", -3), ("手術室一同", 70, (2650, 120), "y", 4),
        ("いつも笑顔をありがとう", 62, (2600, 400), "p", -2), ("外科詰所 みんなより", 62, (470, 420), "g", 2),
        ("また会いましょう", 74, (2480, 800), "w", -4), ("小児科 一同", 66, (360, 620), "y", -3),
        ("お世話になりました", 64, (1500, 900), "b", 1), ("夜勤 いっしょにがんばりました", 56, (1700, 85), "g", 1),
        ("山口", 56, (2930, 930), "p", -8), ("小川", 56, (150, 990), "w", 6), ("松本", 58, (2930, 480), "y", -4),
        ("中村", 54, (120, 250), "b", 5), ("高橋", 54, (1100, 985), "g", -2), ("佐々木", 54, (2050, 985), "y", 3),
        ("5病棟", 58, (2200, 240), "w", -6), ("栄養科", 58, (900, 80), "p", 1),
    ]
    for t, px, at, c, rot in msgs:
        items.append(text_item(t, "gothic", px, at, c, rot, 0.85))
    items.append(text_item("平成12年3月30日", "gothic", 56, (2620, 950), "w", 0, 0.8))
    # 落書き: 看護帽、ろうそく、ハート、桜
    def cap(d, sz):
        d.polygon([(30, 100), (200, 100), (180, 30), (50, 30)], outline=255, width=8)
        d.line([(30, 100), (200, 100)], fill=255, width=10)
        d.line([(115, 38), (115, 92)], fill=255, width=7)
        d.line([(88, 65), (142, 65)], fill=255, width=7)
    items.append(shape_item(cap, 230, 130, (1500, 790), "w", 6, 0.9))

    def candle(d, sz):
        d.rectangle((44, 60, 76, 190), outline=255, width=7)
        d.polygon([(60, 8), (44, 48), (76, 48)], outline=255, width=6)
        d.arc((0, 160, 120, 230), 0, 180, fill=255, width=7)
    items.append(shape_item(candle, 120, 240, (110, 470), "y", -4, 0.9))

    def heart(d, sz):
        w, h = sz
        d.polygon([(w / 2, h - 12), (10, h * 0.42), (w * 0.22, 10), (w / 2, h * 0.28), (w * 0.78, 10), (w - 10, h * 0.42)], outline=255, width=8)
    for at, c, s in (((1150, 150), "p", 90), ((2100, 700), "p", 70), ((2960, 520), "p", 100), ((880, 960), "y", 64)):
        items.append(shape_item(heart, s, s, at, c, rng.uniform(-15, 15), 0.9))

    def sakura(d, sz):
        cx, cy = sz[0] / 2, sz[1] / 2
        for k in range(5):
            a = k * 2 * math.pi / 5
            d.ellipse((cx + 24 * math.cos(a) - 17, cy + 24 * math.sin(a) - 17, cx + 24 * math.cos(a) + 17, cy + 24 * math.sin(a) + 17), outline=255, width=6)
    for at in ((1050, 760), (2180, 100), (2880, 100), (1300, 980), (660, 740), (2400, 560), (2950, 790), (140, 70)):
        items.append(shape_item(sakura, 100, 100, at, "p", rng.uniform(0, 70), 0.9))
    layer, amt = chalk_layer((H, W), items, 5)
    img = img * (1 - amt[..., None]) + layer * amt[..., None]
    # 一部が黒板消しでこすれて薄れる
    rub = np.zeros((H, W), np.float32)
    m = Image.new("L", (W, H), 0)
    ImageDraw.Draw(m).line([(2200, 700), (2700, 640), (2900, 820)], fill=255, width=70)
    rub = gblur(arr(m), 25)
    img = img + rub[..., None] * 0.07
    # 粉受けに落ちる粉は下端
    dust = np.zeros((H, W), np.float32)
    dust[H - 28:, :] = 0.5 * noise(28, W, 8, 2)
    img = img + gblur(dust, 6)[..., None] * 0.35
    return img


# ================= 紙の輪飾り =================
def chain():
    n = 128
    g = np.random.default_rng(3)
    pal = np.array([(0.72, 0.18, 0.20), (0.86, 0.80, 0.72), (0.82, 0.48, 0.56), (0.84, 0.74, 0.34), (0.40, 0.62, 0.42), (0.86, 0.80, 0.72)])
    img = np.zeros((n, n, 3), np.float32)
    k = 8
    px = n // k
    for i in range(k):
        for j in range(k):
            img[i * px:(i + 1) * px, j * px:(j + 1) * px] = pal[(i + j * 2 + int(g.integers(0, 2))) % len(pal)]
    # 輪のつなぎ目と、色あせ
    img[:, ::px] *= 0.7
    img = img * (0.85 + 0.15 * noise(n, n, 6, 1))[..., None]
    gr = gray(img)[..., None]
    img = mix(img, np.repeat(gr, 3, 2), 0.35) * 0.92
    save("ho_hi_chain", img)


# ================= 非常口の標識 =================
def exit_sign():
    W, H = 1536, 512
    img = Image.new("RGB", (W, H), (30, 120, 70))
    d = ImageDraw.Draw(img)
    d.rectangle((14, 14, W - 14, H - 14), outline=(225, 235, 225), width=8)
    d.text((W * 0.30, H * 0.52), "非常口", font=font("black", 270), fill=(236, 242, 236), anchor="mm")
    # 走る人（簡略）
    cx, cy = W * 0.78, H * 0.5
    d.ellipse((cx - 28, cy - 150, cx + 28, cy - 94), fill=(236, 242, 236))
    d.line([(cx - 40, cy - 70), (cx + 30, cy - 78)], fill=(236, 242, 236), width=40)
    d.line([(cx - 20, cy - 70), (cx - 50, cy + 20)], fill=(236, 242, 236), width=36)
    d.line([(cx - 50, cy + 20), (cx - 100, cy + 100)], fill=(236, 242, 236), width=34)
    d.line([(cx - 20, cy + 20), (cx + 50, cy + 70)], fill=(236, 242, 236), width=34)
    d.line([(cx + 50, cy + 70), (cx + 40, cy + 140)], fill=(236, 242, 236), width=34)
    d.line([(cx + 30, cy - 78), (cx + 90, cy - 20)], fill=(236, 242, 236), width=30)
    d.line([(cx - 40, cy - 70), (cx - 100, cy - 20)], fill=(236, 242, 236), width=30)
    d.polygon([(W * 0.9, cy - 20), (W * 0.9 + 60, cy + 10), (W * 0.9, cy + 40)], fill=(236, 242, 236))
    a = arr(img)
    s = fit(stains(1024, seed=14), W, H)
    a = mix(a, a * np.array([0.7, 0.66, 0.52]), s * 0.45)
    # 灯の面は日焼けして白っぽく、割れたひびと埃
    a = a * (0.78 + 0.1 * noise(H, W, 30, 4))[..., None]
    a[:40] *= 0.9
    save("ho_hi_exit", square(a, 512))


# ================= 印の入ったシーツ =================
def sheet(stamp=True, name="ho_hi_sheet", seed=21):
    W, H = 1536, 1024
    cloth = size(photo("stretch_poplin"), 1024)
    g = gray(cloth)
    g = g / g.mean()
    g = fit(g, W, H)
    img = g[..., None] * np.array([0.80, 0.78, 0.70])
    # 縁の縫い目（裾）
    img[H - 90:H - 84] *= 0.85
    img[H - 78:H - 74] *= 0.9
    # 使い込んで黄ばみ、洗い残しの茶色い染み、カビ
    s = fit(stains(1024, seed=seed), W, H)
    img = mix(img, img * np.array([0.78, 0.70, 0.52]), s * 0.5)
    mold = cover(fit(blur(stains(1024, seed=4), 3), W, H), 0.025, 0.1)
    img = mix(img, np.array([0.45, 0.48, 0.38]) * g[..., None], mold * 0.3)
    # 竿に当たっていた上端の錆の筋
    top = np.zeros((H, W), np.float32)
    top[:120] = 1
    top = gblur(top, 40) * (0.5 + 0.5 * noise(H, W, 20, 8))
    img = mix(img, img * np.array([0.55, 0.38, 0.22]), top * 0.8)
    # 病院の印: 右下の縁。角印の枠に「蒼野市立病院」
    im = to_img(img)
    if not stamp:
        save(name, square(arr(im), 1024))
        return
    st = Image.new("L", (W, H), 0)
    d = ImageDraw.Draw(st)
    x0, y0, x1, y1 = 640, 700, 1440, 900
    d.rectangle((x0, y0, x1, y1), outline=255, width=9)
    d.rectangle((x0 + 18, y0 + 18, x1 - 18, y1 - 18), outline=255, width=3)
    d.text(((x0 + x1) / 2, (y0 + y1) / 2 + 4), "蒼野市立病院", font=font("mincho", 128), fill=255, anchor="mm")
    m = arr(st)
    rough = noise(H, W, 4, 5) * 0.6 + np.random.default_rng(2).random((H, W)).astype(np.float32) * 0.5
    m = smooth(gblur(m, 1.4) * (0.6 + 0.7 * rough) - 0.1, 0.05, 0.45) * 0.88
    ink = np.array([0.15, 0.17, 0.34])
    a = arr(im)
    a = mix(a, a * 0.3 + ink * 0.7, m)
    save(name, square(a, 1024))


# ================= 屋上の床 =================
def tileable_cracks(n, seed, count, length, width=1.2):
    g = np.random.default_rng(seed)
    m = np.zeros((n, n), np.float32)
    for _ in range(count):
        x, y = g.uniform(0, n, 2)
        ang = g.uniform(0, 6.28)
        for _ in range(length):
            ang += g.normal(0, 0.12)
            x += math.cos(ang) * 3
            y += math.sin(ang) * 3
            xi, yi = int(x) % n, int(y) % n
            m[yi, xi] = 1.0
            if g.random() < 0.02:
                # 枝分かれ
                bx, by, ba = x, y, ang + g.choice([-1, 1]) * 0.9
                for _ in range(length // 4):
                    ba += g.normal(0, 0.4)
                    bx += math.cos(ba) * 3
                    by += math.sin(ba) * 3
                    m[int(by) % n, int(bx) % n] = 0.8
    return np.clip(blur(m, width * 0.7) * 5, 0, 1)


def roof_base():
    # 押さえコンクリート（3 m ごとの目地）。512 画素で 3 m
    n = 512
    p = size(photo("concrete_floor_worn_001"), n)
    wet = size(photo("concrete_moss"), n)
    g = gray(p)
    img = p * np.array([0.95, 0.94, 0.90])
    s = stains(n, seed=31)
    img = mix(img, img * np.array([0.58, 0.55, 0.46]), s * 0.75)
    # 苔が薄く
    gr = np.clip(wet[..., 1] - 0.5 * (wet[..., 0] + wet[..., 2]) + 0.25, 0, 1)
    moss = cover(blur(gr, 2), 0.10)
    img = mix(img, np.array([0.22, 0.30, 0.10]) * (0.6 + 0.8 * gray(wet))[..., None], moss * 0.55)
    # ひび
    cr = tileable_cracks(n, 3, 5, 90)
    img = img * (1 - 0.4 * cr)[..., None]
    # 目地: 世界の 3 m の倍数にそろう（画像の端）
    for k, v in ((0, 0.62), (1, 0.8)):
        img[k] *= v
        img[:, k] *= v
    img[-1] *= 0.85
    img[:, -1] *= 0.85
    save("ho_hi_roof", img)
    return img


def roof_cell(name, painter, seed):
    # 6 m 角（1024 画素）。端は基の模様に戻し、中に痛みを描く
    base_img = np.asarray(Image.open(os.path.join(base.HERE, "ho_hi_roof.png")).convert("RGB"), dtype=np.float32) / 255.0
    img = np.tile(base_img, (2, 2, 1))
    n = 1024
    yy, xx = np.mgrid[0:n, 0:n].astype(np.float32)
    # 端に向かって 0 になる重み
    edge = np.minimum(np.minimum(xx, n - 1 - xx), np.minimum(yy, n - 1 - yy))
    w = smooth(edge, 40, 180)
    out = painter(img, w, seed)
    save(name, out)


def blob(n, cx, cy, rx, ry, seed, rough=0.25):
    g = np.random.default_rng(seed)
    yy, xx = np.mgrid[0:n, 0:n].astype(np.float32)
    ang = np.arctan2((yy - cy) / ry, (xx - cx) / rx)
    r = np.sqrt(((xx - cx) / rx) ** 2 + ((yy - cy) / ry) ** 2)
    # 角度に応じて半径が揺れる
    ph = g.uniform(0, 6.28, 5)
    wob = sum(math.sin(k + 2) * 0 for k in range(1)) + sum((0.5 / (k + 1)) * np.sin((k + 2) * ang + ph[k]) for k in range(5)) * rough
    r = r * (1 + wob) + (noise(n, n, 18, seed) - 0.5) * 0.25
    return r


def paint_puddle(img, w, seed):
    n = 1024
    # 水たまりは低い所にたまる。外周に泥と砂の輪
    r = blob(n, 512, 500, 270, 200, seed)
    inside = smooth(1 - r, 0.0, 0.08)
    ring = smooth(1.12 - r, 0.0, 0.1) - inside
    yy = np.mgrid[0:n, 0:n][0].astype(np.float32)
    sky = np.stack([0.15 + 0.04 * (yy / n), 0.18 + 0.04 * (yy / n), 0.22 + 0.04 * (yy / n)], -1)
    sky = sky * (0.85 + 0.15 * noise(n, n, 60, seed + 1))[..., None]
    # 空の雲の映り込みと、さざ波
    cl = noise(n, n, 90, seed + 2)
    sky = mix(sky, np.array([0.30, 0.33, 0.37]), smooth(cl, 0.5, 0.8) * 0.5)
    rip = 0.012 * np.sin(np.sqrt((np.mgrid[0:n, 0:n][1] - 560.0) ** 2 + (yy - 480.0) ** 2) / 7.0)
    sky = sky + rip[..., None] * inside[..., None]
    out = img.copy()
    mud = np.array([0.30, 0.24, 0.15]) * (0.6 + 0.8 * gray(img))[..., None]
    out = mix(out, out * 0.55, smooth(1.5 - r, 0.0, 0.5) * 0.7)           # 濡れて濃い
    out = mix(out, mud, np.clip(ring, 0, 1) * 0.85)
    out = mix(out, sky, inside * 0.95)
    # 浮いた落ち葉
    g = np.random.default_rng(seed)
    m = Image.new("L", (n, n), 0)
    dd = ImageDraw.Draw(m)
    for _ in range(6):
        a = g.uniform(0, 6.28)
        rr = g.uniform(0, 0.8)
        x, y = 512 + 270 * rr * math.cos(a), 500 + 200 * rr * math.sin(a)
        dd.ellipse((x - 14, y - 6, x + 14, y + 6), fill=255)
    lf = gblur(arr(m), 1.0) * inside
    out = mix(out, np.array([0.20, 0.14, 0.07]), lf * 0.8)
    return mix(img, out, w[..., None])


def paint_moss(img, w, seed):
    n = 1024
    wet = size(photo("concrete_moss"), n)
    gr = np.clip(wet[..., 1] - 0.5 * (wet[..., 0] + wet[..., 2]) + 0.25, 0, 1)
    r = blob(n, 500, 520, 330, 260, seed, 0.35)
    area_ = smooth(1.15 - r, 0.0, 0.5)
    m = area_ * (0.15 + 0.9 * cover(blur(gr, 3), 0.35))
    m = np.clip(m, 0, 1)
    moss = np.array([0.09, 0.13, 0.04])[None, None] * (0.5 + 1.1 * detail(photo("forest_leaves_02"), n))[..., None]
    moss = mix(moss, np.array([0.26, 0.26, 0.09]), noise(n, n, 20, seed + 5)[..., None] * 0.5)
    out = mix(img, moss, np.clip(m * 1.2, 0, 1)[..., None] * 0.8)
    # 苔の縁は湿って濃い
    out = mix(out, out * 0.7, smooth(0.9 - r, 0, 0.25)[..., None] * (1 - m[..., None]) * 0.6)
    cr = tileable_cracks(n, seed, 6, 130, 1.5)
    out = out * (1 - 0.5 * cr * (1 - m))[..., None]
    return mix(img, out, w[..., None])


def paint_asphalt(img, w, seed):
    # 押さえコンクリートが割れて外れ、アスファルト防水が出る。ふくれと破れ
    n = 1024
    r = blob(n, 520, 500, 300, 230, seed, 0.4)
    a_ = smooth(1.0 - r, 0.0, 0.025)
    bit = size(photo("bitumen"), n)
    bit = bit * np.array([0.8, 0.8, 0.82]) * 0.9
    gran = detail(photo("concrete_wall_007") if False else photo("concrete_wall_003"), n)
    bit = bit * (0.85 + 0.2 * gran[..., None])
    # ふくれ（明暗）、白い目地テープ
    bl = noise(n, n, 40, seed + 3)
    bit = bit * (0.7 + 0.7 * bl)[..., None]
    bit = mix(bit, bit * 1.8, smooth(noise(n, n, 120, seed + 9), 0.65, 0.8)[..., None] * 0.4)
    # 外れたコンクリート片が縁に散る
    g = np.random.default_rng(seed)
    m = Image.new("L", (n, n), 0)
    dd = ImageDraw.Draw(m)
    for _ in range(30):
        a = g.uniform(0, 6.28)
        rr = g.uniform(0.85, 1.35)
        x, y = 520 + 300 * rr * math.cos(a), 500 + 230 * rr * math.sin(a)
        s = g.uniform(8, 26)
        dd.polygon([(x - s, y), (x, y - s * 0.7), (x + s, y + s * 0.2), (x, y + s * 0.8)], fill=255)
    chips = arr(m) * (1 - a_)
    out = mix(img, bit, a_[..., None] * 0.95)
    out = mix(out, np.array([0.5, 0.48, 0.43]) * (0.7 + 0.5 * gray(img))[..., None], chips[..., None] * 0.9)
    out = mix(out, out * 0.6, smooth(1.25 - r, 0, 0.4)[..., None] * (1 - a_[..., None]) * 0.5)
    return mix(img, out, w[..., None])


def paint_leaves(img, w, seed):
    # 排水口まわり: 吹き溜まった落ち葉と土
    n = 1024
    r = blob(n, 500, 520, 300, 250, seed, 0.4)
    m = smooth(1.1 - r, 0.0, 0.5)
    lv = size(photo("dry_decay_leaves"), n) * np.array([0.6, 0.55, 0.5])
    soil = size(photo("forest_leaves_02"), n) * np.array([0.5, 0.45, 0.35])
    mm = mix(lv, soil, noise(n, n, 60, seed)[..., None] * 0.7)
    out = mix(img, mm, np.clip(m * 1.4, 0, 1)[..., None] * 0.9)
    # ドレン: 鋳鉄のふた
    yy, xx = np.mgrid[0:n, 0:n].astype(np.float32)
    rr = np.sqrt((xx - 520) ** 2 + (yy - 520) ** 2)
    cap = smooth(70 - rr, 0, 6)
    slots = (np.sin(xx / 8.0) > 0.5).astype(np.float32) * smooth(52 - rr, 0, 4)
    out = mix(out, np.array([0.22, 0.20, 0.18]), cap[..., None] * 0.95)
    out = mix(out, np.array([0.04, 0.04, 0.04]), slots[..., None] * 0.9)
    out = mix(out, np.array([0.30, 0.18, 0.08]), (smooth(rr - 60, 0, 3) * smooth(76 - rr, 0, 3))[..., None] * 0.7)
    return mix(img, out, w[..., None])


# ================= ネオン看板 =================
def neon_letter(idx, ch):
    n = 512
    img = Image.new("RGB", (n, n), (34, 38, 52))
    d = ImageDraw.Draw(img)
    d.rectangle((0, 0, n - 1, n - 1), outline=(70, 68, 62), width=8)
    f = font("black", 400)
    mask = Image.new("L", (n, n), 0)
    ImageDraw.Draw(mask).text((n / 2, n / 2 + 10), ch, font=f, fill=255, anchor="mm")
    m = arr(mask)
    dil = arr(mask.filter(ImageFilter.MaxFilter(9)))
    ero = arr(mask.filter(ImageFilter.MinFilter(9)))
    edge = np.clip(m - ero, 0, 1)
    a = arr(img)
    # 文字の面は色あせたクリーム、縁をぐるりと回るネオン管（ガラスの白）
    a = mix(a, np.array([0.80, 0.74, 0.58]), smooth(ero, 0.3, 0.7)[..., None] * 0.9)
    g = np.random.default_rng(idx)
    tube = np.clip(edge, 0, 1)
    # ところどころ管が欠けている
    gap = (noise(n, n, 40, idx + 50) > 0.62).astype(np.float32)
    tube = tube * (1 - gap)
    a = mix(a, np.array([0.86, 0.62, 0.58]), tube[..., None] * 0.9)
    # 管をとめる碍子の黒い点
    for _ in range(14):
        ys, xs = np.nonzero(edge > 0.9)
        k = int(g.integers(0, len(ys)))
        a[max(0, ys[k] - 4):ys[k] + 5, max(0, xs[k] - 4):xs[k] + 5] = [0.10, 0.10, 0.09]
    # 錆の流れ
    rust = size(photo("rusty_metal_02"), n)
    rm = cover(blur(np.abs(rust[..., 0] - rust[..., 2]), 1.5), 0.14)
    streak = gblur(np.tile((g.random((1, n)) > 0.9).astype(np.float32), (n, 1)), 2) * np.linspace(0, 1, n)[:, None]
    a = mix(a, rust * np.array([1.0, 0.8, 0.6]), np.clip(rm * 0.6 + streak * 0.3, 0, 0.8)[..., None])
    a = mix(a, a * np.array([0.6, 0.55, 0.45]), stains(n, seed=idx + 40)[..., None] * 0.6)
    save(f"ho_hi_neon_{idx}", a)


def neon_plate():
    W, H = 1024, 384
    img = Image.new("RGB", (W, H), (214, 208, 190))
    d = ImageDraw.Draw(img)
    d.rectangle((10, 10, W - 10, H - 10), outline=(40, 60, 100), width=8)
    d.text((W / 2, 120), "電 飾 看 板", font=font("mincho", 100), fill=(30, 50, 90), anchor="mm")
    d.text((W / 2, 250), "蒼野ネオン工業　施工", font=font("mincho", 66), fill=(30, 50, 90), anchor="mm")
    d.text((W / 2, 322), "昭和四十年三月", font=font("mincho", 50), fill=(30, 50, 90), anchor="mm")
    a = arr(img)
    s = fit(stains(512, seed=33), W, H)
    a = mix(a, a * np.array([0.72, 0.62, 0.45]), s * 0.45)
    rust = fit(size(photo("rusty_metal_02"), 512), W, H)
    rm = fit(cover(blur(np.abs(size(photo("rusty_metal_02"), 512)[..., 0] - size(photo("rusty_metal_02"), 512)[..., 2]), 1.5), 0.25), W, H)
    a = mix(a, rust * 0.8, rm[..., None] * 0.35)
    save("ho_hi_plate", square(a, 512))


def rust():
    # 水槽の肌に垂れる錆の筋
    n = 256
    r = size(photo("rusty_metal_02"), n)
    g = np.random.default_rng(5)
    streak = gblur(np.tile((g.random((1, n)) > 0.75).astype(np.float32), (n, 1)), 1.5)
    a = r * np.array([0.9, 0.62, 0.42]) * (0.55 + 0.45 * streak[..., None])
    save("ho_hi_rust", a)


def main():
    for k, (lab, c2, big, seed) in enumerate((("昭和五十九年度　戴帽式記念", "蒼野市立病院付属高等看護学院", False, 59),
                                                ("昭和六十年度　戴帽式記念", "蒼野市立病院付属高等看護学院", True, 60),
                                                ("昭和六十一年度　戴帽式記念", "蒼野市立病院付属高等看護学院", False, 61))):
        c = group_photo(seed, lab, c2, big, candles=True)
        save(f"ho_hi_photo_{seed}", square(c, 1024 if big else 512))
    save("ho_hi_blackboard", square(blackboard(), 1024))
    chain()
    exit_sign()
    sheet()
    sheet(False, "ho_hi_sheet_b", 22)
    rust()
    roof_base()
    roof_cell("ho_hi_roof_puddle", paint_puddle, 11)
    roof_cell("ho_hi_roof_puddle2", paint_puddle, 23)
    roof_cell("ho_hi_roof_moss", paint_moss, 12)
    roof_cell("ho_hi_roof_asphalt", paint_asphalt, 13)
    roof_cell("ho_hi_roof_leaves", paint_leaves, 14)
    for i, ch in enumerate("蒼野市立病院"):
        neon_letter(i, ch)
    neon_plate()


if __name__ == "__main__":
    main()
