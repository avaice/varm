#!/usr/bin/env python3
# HOSPITAL の模様（ho_*.png）を Poly Haven の写真（CC0）から作る。リポジトリ直下で実行する
#   python3 crates/tools/textures/hospital.py
# 元の写真は build/fps/polyhaven に置く。どの模様がどの写真から来たかは SOURCES にある
import io
import os
import urllib.request
import json
import math

import numpy as np
from PIL import Image

import brush

HERE = os.path.dirname(os.path.abspath(__file__))
CACHE = os.path.join(HERE, "../../../build/fps/polyhaven")


def photo(name, res="1k"):
    # Poly Haven の拡散反射の写真。上下左右がつながる
    os.makedirs(CACHE, exist_ok=True)
    path = os.path.join(CACHE, f"{name}_{res}.jpg")
    if not os.path.exists(path):
        get = lambda url: urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "kingy-textures"}))
        with get(f"https://api.polyhaven.com/files/{name}") as r:
            url = json.load(r)["Diffuse"][res]["jpg"]["url"]
        with get(url) as r, open(path, "wb") as f:
            f.write(r.read())
    return np.asarray(Image.open(path).convert("RGB"), dtype=np.float32) / 255.0


def size(img, n):
    return np.asarray(Image.fromarray((img.clip(0, 1) * 255).astype(np.uint8)).resize((n, n), Image.LANCZOS), dtype=np.float32) / 255.0


def gray(img):
    return img @ np.array([0.299, 0.587, 0.114], dtype=np.float32)


def detail(img, n):
    # 明るさの揺らぎだけを取り出す（平均 1）
    g = gray(size(img, n))
    return g / g.mean()


def tile(img, times):
    return np.tile(img, (times, times) + (1,) * (img.ndim - 2))


def tint(d, color):
    return d[..., None] * np.array(color, dtype=np.float32)


def mix(a, b, t):
    t = np.asarray(t, np.float32)
    t = t[..., None] if t.ndim == 2 else t
    return a + (b - a) * t


def cover(m, frac, soft=0.04):
    # m の大きい方から frac の割合だけを 1 にする
    q = np.quantile(m, 1 - frac)
    return smooth(m, q - soft, q + soft)


def smooth(x, a, b):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def blur(g, radius):
    im = Image.fromarray((np.clip(g, 0, 1) * 65535).astype(np.uint16).astype(np.int32), mode="I")
    # 端をつなげてぼかす
    n = g.shape[0]
    big = np.tile(g, (3, 3))
    from PIL import ImageFilter
    b = Image.fromarray((np.clip(big, 0, 1) * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(radius))
    return np.asarray(b, dtype=np.float32)[n:2 * n, n:2 * n] / 255.0


def save(name, img):
    Image.fromarray((np.clip(img, 0, 1) * 255 + 0.5).astype(np.uint8)).save(os.path.join(HERE, f"{name}.png"), optimize=True)


rng = np.random.default_rng(1965)
SOURCES = {}


def stains(n, scale=1, seed=0):
    # 水の染みとカビ。concrete_wall_003 の黒い斑を使う
    s = 1 - gray(size(photo("concrete_wall_003"), n))
    s = np.roll(s, (seed * 97) % n, axis=0)
    if scale > 1:
        s = tile(size(s[..., None].repeat(3, 2), n // scale)[..., 0], scale)
    return smooth(s, 0.35, 0.75)


# ---- 床: Pタイル（303 mm 角）。8×8 枚で 2.424 m ----
def ptile():
    n, k = 1024, 8
    px = n // k
    marble = detail(photo("linoleum_brown"), n) ** 1.6
    base = np.array([0.66, 0.65, 0.60])                      # 灰がかった生成り
    img = np.zeros((n, n, 3), np.float32)
    for i in range(k):
        for j in range(k):
            c = base * (0.96 + 0.06 * rng.random()) * np.array([1, 1 + 0.01 * rng.standard_normal(), 1 + 0.015 * rng.standard_normal()])
            img[i * px:(i + 1) * px, j * px:(j + 1) * px] = c
    img *= (0.85 + 0.15 * marble)[..., None]
    # 目地
    line = np.ones((n, n), np.float32)
    for a in range(0, n, px):
        line[a:a + 2, :] = 0.55
        line[:, a:a + 2] = 0.55
    img *= line[..., None]
    # 剥がれたタイル: 黒い接着剤とコンクリート
    glue = tint(detail(photo("concrete_floor_worn_001"), n), [0.16, 0.14, 0.12])
    # 汚れ、足跡、埃
    dirt = 1 - gray(size(photo("garage_floor"), n))
    dirt = smooth(dirt / dirt.max(), 0.35, 0.8)
    grime = gray(size(photo("worn_tile_floor"), n))
    img = mix(img, img * np.array([0.6, 0.55, 0.47]), dirt * 0.6)
    img *= (0.88 + 0.12 * grime / grime.mean())[..., None]
    save("ho_ptile", img)
    SOURCES["ho_ptile"] = ["linoleum_brown", "concrete_floor_worn_001", "garage_floor", "worn_tile_floor"]


# ---- 腰壁: 油性の緑のペンキ。剥げて下地が出る ----
def wall_low():
    n = 1024
    p = size(photo("painted_concrete"), n)
    # 元写真の緑を、病院の淡い緑に寄せる
    g = gray(p)
    green = mix(tint(g / g.mean(), [0.42, 0.58, 0.48]), p, 0.35)
    s = stains(n, seed=1)
    img = mix(green, green * np.array([0.55, 0.5, 0.38]), s * 0.6)
    save("ho_wall_low", img)
    SOURCES["ho_wall_low"] = ["painted_concrete", "concrete_wall_003"]


# ---- 上の壁: クリームの塗装。水染み・カビ・剥がれ ----
def wall_up():
    n = 1024
    a = size(photo("concrete_wall_003"), n)
    b = size(photo("cracked_concrete_wall"), n)
    peel = gray(size(photo("worn_plaster_wall"), n))
    clean = tint(np.full((n, n), 1.0, np.float32), [0.82, 0.80, 0.70]) * (0.92 + 0.08 * gray(b) / gray(b).mean())[..., None]
    img = mix(clean, a * np.array([1.02, 1.0, 0.9]), 0.45 + 0.4 * stains(n, seed=2))
    img = mix(img, img * 0.8, smooth(peel, 0.55, 0.4) * 0.7)
    save("ho_wall_up", img)
    SOURCES["ho_wall_up"] = ["concrete_wall_003", "cracked_concrete_wall", "worn_plaster_wall"]


# ---- 天井: テックス板（455×910 mm）を4×2枚で 1.82 m 角。雨漏りの染み ----
def glue():
    img = tint(detail(photo("concrete_floor_worn_001"), 256), [0.15, 0.13, 0.11])
    save("ho_glue", img)
    SOURCES["ho_glue"] = ["concrete_floor_worn_001"]


def ceiling():
    n = 1024
    base = detail(photo("ceiling_interior"), n)
    img = tint(base ** 0.6, [0.80, 0.78, 0.72])
    holes = detail(photo("terrazzo_tiles"), n)
    img *= (0.94 + 0.06 * holes)[..., None]
    for a in range(0, n, n // 4):
        img[:, a:a + 3] *= 0.6
    for a in range(0, n, n // 2):
        img[a:a + 3, :] *= 0.6
    s = stains(n, seed=3)
    img = mix(img, img * np.array([0.62, 0.52, 0.36]), s * 0.85)
    save("ho_ceiling", img)
    SOURCES["ho_ceiling"] = ["ceiling_interior", "terrazzo_tiles", "concrete_wall_003"]


# ---- コンクリートの床版の裏（天井が落ちた所） ----
def slab():
    img = size(photo("concrete_floor_worn_001"), 512)
    img = mix(img, img * np.array([0.6, 0.55, 0.45]), stains(512, seed=5) * 0.7)
    save("ho_slab", img)
    SOURCES["ho_slab"] = ["concrete_floor_worn_001", "concrete_wall_003"]


# ---- 白い焼付け塗装の鉄（ベッド、床頭台の脚）。錆が浮く ----
def steel_white():
    n = 512
    r = size(photo("rusty_metal_02"), n)
    g = gray(r)
    rust = cover(blur(np.abs(r[..., 0] - r[..., 2]), 1.0), 0.05)
    white = tint(0.95 + 0.05 * gray(r) / gray(r).mean(), [0.84, 0.84, 0.80])
    img = mix(white, r * np.array([1.0, 0.85, 0.7]), rust)
    save("ho_steel_white", img)
    SOURCES["ho_steel_white"] = ["rusty_metal_02"]


# ---- 鋼製サッシと鉄扉: 灰緑の塗装と錆 ----
def steel_sash():
    n = 512
    r = size(photo("painted_metal_shutter"), n)
    rust = size(photo("rusty_metal_02"), n)
    g = gray(r)
    paint = tint(g / g.mean(), [0.48, 0.52, 0.48])
    t = smooth(np.abs(rust[..., 0] - rust[..., 2]), 0.08, 0.3)
    img = mix(paint, rust * 0.8, cover(blur(t, 1.5), 0.12) * 0.9)
    save("ho_steel_sash", img)
    SOURCES["ho_steel_sash"] = ["painted_metal_shutter", "rusty_metal_02"]


# ---- 鋳鉄の放熱器: 銀の塗装が錆びる ----
def radiator():
    n = 256
    r = size(photo("rusty_metal_02"), n)
    rust = cover(blur(np.abs(r[..., 0] - r[..., 2]), 1.5), 0.25)
    img = mix(tint(gray(r) / gray(r).mean(), [0.55, 0.56, 0.55]), r * np.array([0.8, 0.55, 0.35]), rust)
    save("ho_radiator", img)
    SOURCES["ho_radiator"] = ["rusty_metal_02"]


# ---- ビニールレザー張りのマットレス（淡い青）。黄ばみと黒カビ ----
def mattress():
    n = 512
    leather = detail(photo("leather_white"), n)
    img = tint(leather, [0.52, 0.62, 0.68])
    s = stains(n, seed=7)
    img = mix(img, img * np.array([0.75, 0.68, 0.45]), s)
    save("ho_mattress", img)
    SOURCES["ho_mattress"] = ["leather_white", "concrete_wall_003"]


# ---- 間仕切りカーテン: 生成りの綿。日焼けと染み ----
def curtain():
    n = 512
    f = detail(photo("rough_linen"), n)
    img = tint(f, [0.80, 0.78, 0.70])
    # 縦のひだの影
    x = np.linspace(0, 2 * np.pi * 8, n, endpoint=False)
    img *= (0.95 + 0.05 * np.cos(x))[None, :, None]
    s = stains(n, seed=9)
    img = mix(img, img * np.array([0.7, 0.6, 0.42]), s * 0.8)
    save("ho_curtain", img)
    SOURCES["ho_curtain"] = ["rough_linen", "concrete_wall_003"]


# ---- 木部（床頭台の天板、扉の枠、巾木） ----
def wood():
    img = size(photo("wood_table_worn"), 512)
    save("ho_wood", img)
    SOURCES["ho_wood"] = ["wood_table_worn"]


# ---- 木製の引き戸。クリームの塗装が剥げる ----
def door():
    # 何度も塗り重ねた、くすんだ白のペンキ。縦の刷毛の跡、角の欠け、下地の木がのぞくはがれ
    n = 1024
    y, x = (np.mgrid[0:n, 0:n] + 0.5) / n
    grain = brush.noise((n, n), (1.6, 300), 701) * 0.6 + brush.noise((n, n), (5, 160), 702) * 0.4
    flake = brush.noise((n, n), (26, 60), 703) + 0.45 * brush.noise((n, n), (8, 16), 704) + 0.16 * brush.noise((n, n), (3, 5), 705)
    bare, edge = brush.step(2.02, 2.10, flake), brush.step(1.86, 2.04, flake)
    paint = np.array((206, 199, 176.0)) * (1 + 0.018 * grain + 0.030 * brush.noise((n, n), (90, 200), 706))[..., None]
    paint = brush.mix(paint, (150, 132, 100), np.clip(brush.noise((n, n), (10, 420), 707) - 0.9, 0, 1) * 0.45)
    wood = np.array((112, 86, 62.0)) * (1 + 0.16 * grain)[..., None]
    picture = brush.mix(paint, (232, 226, 206), np.clip(edge - bare, 0, 1) * 0.55)
    picture = brush.mix(picture, wood, bare) * brush.lit(-3.2 * bare + 0.35 * grain, 0.9, 5)[..., None]
    brush.save(picture, "ho_door", (512, 512), kind="png")


# ---- 陶器（洗面器）: 白く、ひびと水垢 ----
def porcelain():
    n = 256
    c = gray(size(photo("worn_cracked_plaster"), n))
    img = tint(0.92 + 0.08 * (c / c.mean() - 1), [0.88, 0.88, 0.85])
    save("ho_porcelain", img)
    SOURCES["ho_porcelain"] = ["worn_cracked_plaster"]


# ---- 落ちた天井材と漆喰の破片 ----
def debris():
    img = size(photo("concrete_debris"), 512)
    save("ho_debris", img)
    SOURCES["ho_debris"] = ["concrete_debris"]


# ---- 割れた窓から吹き込んだ落ち葉 ----
def leaves():
    img = size(photo("dry_decay_leaves"), 512)
    save("ho_leaves", img)
    SOURCES["ho_leaves"] = ["dry_decay_leaves"]


# ---- 中庭の地面と、向かいの外来棟の外壁 ----
def ground():
    save("ho_ground", size(photo("forest_leaves_02"), 512))
    SOURCES["ho_ground"] = ["forest_leaves_02"]


def facade():
    img = size(photo("concrete_wall_007"), 512)
    save("ho_facade", img)
    SOURCES["ho_facade"] = ["concrete_wall_007"]


# ---- 巾木: 黒いビニル ----
def baseboard():
    img = tint(detail(photo("rubber_tiles"), 256), [0.12, 0.11, 0.10])
    save("ho_baseboard", img)
    SOURCES["ho_baseboard"] = ["rubber_tiles"]


# ---- 雨漏りでふやけた天井板。0.91 m ごとに切って、普通の天井板と目地をそろえる ----
def ceiling_wet():
    n = 1024
    img = np.asarray(Image.open(os.path.join(HERE, "ho_ceiling.png")), dtype=np.float32) / 255.0
    s = stains(n, scale=2, seed=13)
    rings = blur(stains(n, seed=14), 6)
    img = mix(img, img * np.array([0.55, 0.45, 0.3]), np.clip(s * 0.9 + rings * 0.5, 0, 1))
    mould = cover(blur(1 - gray(size(photo("concrete_wall_003"), n)), 1), 0.1)
    img = mix(img, np.array([0.16, 0.15, 0.12]), mould * 0.7)
    save("ho_ceiling_wet", img)
    SOURCES["ho_ceiling_wet"] = ["ceiling_interior", "concrete_wall_003"]


# ---- ステンレス（膿盆、尿器、点滴棒の受け） ----
def stainless():
    # 縞鋼板の写真をならして、細かい擦り傷と曇りだけ残す
    n = 256
    d = blur(gray(size(photo("rusty_metal_02"), n)), 1.5)
    streak = blur(np.tile(rng.random((1, n)).astype(np.float32), (n, 1)), 0.6)
    img = tint(0.85 + 0.25 * (d / d.mean() - 1) + 0.08 * streak, [0.66, 0.67, 0.67])
    save("ho_stainless", img)
    SOURCES["ho_stainless"] = ["rusty_metal_02"]


# ---- 病院の毛布: 薄い桃色のウール。染みと埃 ----
def blanket():
    n = 256
    img = tint(detail(photo("knitted_fleece"), n), [0.72, 0.66, 0.58])
    img = mix(img, img * np.array([0.7, 0.62, 0.48]), stains(n, seed=15) * 0.8)
    save("ho_blanket", img)
    SOURCES["ho_blanket"] = ["knitted_fleece", "concrete_wall_003"]


# ---- 赤い鉄板（消火栓箱の側面） ----
def red():
    n = 256
    r = size(photo("painted_metal_shutter"), n)
    rust = size(photo("rusty_metal_02"), n)
    img = tint(gray(r) / gray(r).mean(), [0.55, 0.1, 0.08])
    t = smooth(np.abs(rust[..., 0] - rust[..., 2]), 0.08, 0.3)
    img = mix(img, rust * 0.7, cover(blur(t, 1.5), 0.1))
    save("ho_red", img)
    SOURCES["ho_red"] = ["painted_metal_shutter", "rusty_metal_02"]


# ---- 文字や絵のある板。面 1 つに 1 枚を貼る ----
from PIL import ImageDraw, ImageFont
# 書体は用途ごとに当時の作り方に寄せる（Google Fonts の OFL 書体）
#   刷り物（カルテの用紙、カレンダー、名札）: 金属活字の明朝 / 写植のゴシック
#   彫刻プレート（室名札）: 彫刻機の丸い線
#   ペンキの手書き（消火栓）: ゴシックを手で描いたように崩す
FONTS = {
    "mincho": "shipporimincho/ShipporiMincho-Bold",
    "gothic": "zenkakugothicnew/ZenKakuGothicNew-Bold",
    "black": "zenkakugothicnew/ZenKakuGothicNew-Black",
    "engrave": "zenmarugothic/ZenMaruGothic-Bold",
}


def font(kind, px):
    path = os.path.join(CACHE, "../fonts", os.path.basename(FONTS[kind]) + ".ttf")
    if not os.path.exists(path):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        url = f"https://raw.githubusercontent.com/google/fonts/main/ofl/{FONTS[kind]}.ttf"
        with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "kingy-textures"})) as r, open(path, "wb") as f:
            f.write(r.read())
    return ImageFont.truetype(path, px)


def painted(img, xy, text, f, fill, seed, wobble=0.012):
    # 刷毛で描いた文字: 字形を低い周波数でゆがめ、縁を荒らし、塗りにむらを付ける
    w, h = img.size
    mask = Image.new("L", (w, h), 0)
    ImageDraw.Draw(mask).text(xy, text, font=f, fill=255, anchor="mm")
    g = np.random.default_rng(seed)
    m = np.asarray(mask, dtype=np.float32) / 255.0
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    def field():
        f0 = g.standard_normal((6, 6)).astype(np.float32)
        return np.asarray(Image.fromarray(f0).resize((w, h), Image.BICUBIC))
    dx, dy = field() * wobble * w, field() * wobble * h
    xs = np.clip(xx + dx, 0, w - 1).astype(int)
    ys = np.clip(yy + dy, 0, h - 1).astype(int)
    m = m[ys, xs]
    # blur は正方形の画像だけを扱う
    rough = blur(g.random((h, w)).astype(np.float32), 0.8)
    m = smooth(blur(m, 1.2) + (rough - 0.5) * 0.35, 0.35, 0.6)
    streak = blur(np.tile(g.random((1, w)).astype(np.float32), (h, 1)), 2)
    m *= 0.82 + 0.3 * streak
    a = np.asarray(img, dtype=np.float32)
    a = a + (np.array(fill, np.float32) - a) * np.clip(m, 0, 1)[..., None]
    img.paste(Image.fromarray(a.clip(0, 255).astype(np.uint8)))


def aged(img, seed, amount=0.7, color=(0.72, 0.62, 0.42)):
    # 黄ばみと染み。写真の染みを重ねる
    a = np.asarray(img, dtype=np.float32)[..., :3] / 255.0
    n = a.shape[0]
    s = stains(n, seed=seed)
    a = mix(a, a * np.array(color), s * amount)
    grain = detail(photo("worn_cracked_plaster"), n)
    return a * (0.94 + 0.06 * grain)[..., None]


def sign(name, draw, n=512, base=(236, 234, 226), seed=0, amount=0.7, w=None):
    w = w or n
    img = Image.new("RGB", (w, n), base)
    draw(ImageDraw.Draw(img), w, n)
    a = aged(img.resize((n, n)), seed, amount)
    save(name, a)
    SOURCES[name] = ["worn_cracked_plaster", "concrete_wall_003"]


def hydrant():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(150, 28, 22))
        d.rectangle((14, 14, w - 14, h - 14), outline=(110, 18, 14), width=6)
        painted(d._image, (w / 2, h / 2), "消火栓", font("black", int(h * 0.25)), (236, 230, 216), 31)
        d.rectangle((w - 60, h / 2 - 40, w - 40, h / 2 + 40), fill=(70, 70, 66))
    sign("ho_hydrant", draw, 512, seed=16, amount=0.5)


def clock():
    def draw(d, w, h):
        c = w / 2
        # 四角い枠の掛け時計
        d.rectangle((0, 0, w, h), fill=(52, 50, 46))
        d.rectangle((14, 14, w - 14, h - 14), fill=(222, 218, 204))
        d.ellipse((18, 18, w - 18, h - 18), fill=(234, 230, 216), outline=(150, 146, 136), width=2)
        f = font("gothic", int(w * 0.09))
        for k in range(1, 13):
            a = math.radians(k * 30)
            d.text((c + 0.37 * w * math.sin(a), c - 0.37 * w * math.cos(a)), str(k), font=f, fill=(30, 30, 30), anchor="mm")
        for k in range(60):
            a = math.radians(k * 6)
            r0 = 0.44 if k % 5 else 0.42
            d.line((c + r0 * w * math.sin(a), c - r0 * w * math.cos(a), c + 0.46 * w * math.sin(a), c - 0.46 * w * math.cos(a)), fill=(30, 30, 30), width=2)
        # 電池が切れて、3 時 17 分で止まっている
        for deg, ln, wd in ((3 * 30 + 17 * 0.5, 0.24, 9), (17 * 6, 0.36, 6)):
            a = math.radians(deg)
            d.line((c, c, c + ln * w * math.sin(a), c - ln * w * math.cos(a)), fill=(20, 20, 20), width=wd)
        d.ellipse((c - 8, c - 8, c + 8, c + 8), fill=(20, 20, 20))
    sign("ho_clock", draw, 256, seed=17, amount=0.5)


def calendar():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h * 0.42), fill=(120, 150, 170))
        d.text((w * 0.06, h * 0.06), "平成12年", font=font("mincho", 34), fill=(250, 250, 245))
        d.text((w * 0.5, h * 0.24), "3", font=font("mincho", 120), fill=(250, 250, 245), anchor="mm")
        d.text((w * 0.8, h * 0.3), "弥生", font=font("mincho", 32), fill=(250, 250, 245), anchor="mm")
        f = font("gothic", 26)
        week = "日月火水木金土"
        x0, y0, cw, chh = w * 0.06, h * 0.46, w * 0.88 / 7, h * 0.08
        for i, c in enumerate(week):
            d.text((x0 + cw * (i + 0.5), y0), c, font=f, fill=(190, 40, 30) if i == 0 else (40, 40, 40), anchor="mm")
        # 2000 年 3 月 1 日は水曜
        for day in range(1, 32):
            k = day + 2
            col, row = k % 7, k // 7
            d.text((x0 + cw * (col + 0.5), y0 + chh * (row + 1)), str(day), font=f,
                   fill=(190, 40, 30) if col == 0 or day == 20 else (40, 40, 40), anchor="mm")
        # 31 日に赤丸
        k = 33
        cx, cy = x0 + cw * (k % 7 + 0.5), y0 + chh * (k // 7 + 1)
        d.ellipse((cx - 22, cy - 20, cx + 22, cy + 20), outline=(200, 30, 30), width=4)
        d.text((w / 2, h * 0.97), "蒼野薬品株式会社", font=font("mincho", 22), fill=(80, 80, 80), anchor="mb")
    sign("ho_calendar", draw, 512, seed=18, amount=0.9)


def room_sign(number):
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(40, 70, 60))
        d.rectangle((8, 8, w - 8, h - 8), fill=(236, 234, 224))
        # 白いアクリル板に彫って緑を流し込んだ札
        d.text((w / 2, h * 0.42), str(number), font=font("engrave", int(h * 0.48)), fill=(30, 70, 56), anchor="mm")
        d.text((w / 2, h * 0.82), "号　室", font=font("engrave", int(h * 0.15)), fill=(30, 70, 56), anchor="mm")
    sign(f"ho_sign_{number}", draw, 256, seed=number % 7, amount=0.6)


def nameplate(names):
    # 入口の横の名札差し。札は 6 枚分、抜かれずに残ったものがある
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(150, 150, 140))
        for k in range(6):
            y = 10 + k * (h - 20) / 6
            d.rectangle((14, y + 4, w - 14, y + (h - 20) / 6 - 4), fill=(90, 90, 84))
            if names[k]:
                d.rectangle((18, y + 7, w - 18, y + (h - 20) / 6 - 7), fill=(240, 236, 224))
                d.text((w / 2, y + (h - 20) / 12), names[k], font=font("mincho", 32), fill=(30, 30, 40), anchor="mm")
    sign("ho_nameplate", draw, 512, seed=19, amount=0.6)


def chart():
    # 床に散ったカルテの紙。罫線と、薄れたペン書き
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(232, 228, 212))
        d.rectangle((16, 16, w - 16, h - 16), outline=(120, 140, 170), width=2)
        d.text((w / 2, 40), "診 療 録", font=font("mincho", 30), fill=(90, 100, 130), anchor="mm")
        for k in range(14):
            y = 80 + k * 30
            d.line((24, y, w - 24, y), fill=(160, 170, 190), width=1)
        g = np.random.default_rng(3)
        for k in range(11):
            y = 72 + k * 30
            x = 40
            while x < w - 80 * g.random() - 40:
                seg = g.integers(8, 30)
                d.line((x, y - g.integers(0, 6), x + seg, y - g.integers(0, 6)), fill=(50, 50, 90), width=2)
                x += seg + g.integers(2, 12)
    sign("ho_chart", draw, 256, w=181, seed=20, amount=0.9)


def crt():
    # 床頭台の上のカード式テレビの前面
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(198, 192, 178))
        d.rounded_rectangle((16, 20, w * 0.74, h - 20), radius=16, fill=(30, 33, 32))
        d.rounded_rectangle((30, 34, w * 0.74 - 14, h - 34), radius=12, fill=(52, 58, 56))
        d.rectangle((w * 0.8, 30, w * 0.94, 48), fill=(60, 60, 60))
        d.text((w * 0.87, 64), "カード", font=font("gothic", 12), fill=(70, 70, 70), anchor="mm")
        for k in range(4):
            d.ellipse((w * 0.84, 90 + k * 22, w * 0.9, 104 + k * 22), fill=(90, 90, 88))
    sign("ho_crt", draw, 128, w=180, seed=21, amount=0.5)


# ---- 窓ガラスの破片: 縁の青緑 ----
def glass():
    img = tint(0.9 + 0.1 * detail(photo("worn_cracked_plaster"), 64), [0.55, 0.66, 0.62])
    save("ho_glass", img)
    SOURCES["ho_glass"] = ["worn_cracked_plaster"]


# ---- 便所の壁: 100 mm 角の白い施釉タイル。目地の黒ずみと水垢 ----
def tile_white():
    n, k = 512, 10
    px = n // k
    g = detail(photo("dirty_tiles"), n)
    img = np.zeros((n, n, 3), np.float32)
    for i in range(k):
        for j in range(k):
            img[i * px:(i + 1) * px, j * px:(j + 1) * px] = 0.86 + 0.04 * rng.random()
    img *= np.array([1.0, 1.0, 0.97])
    img *= (0.94 + 0.06 * g)[..., None]
    line = np.ones((n, n), np.float32)
    for a in range(0, n, px):
        line[a:a + 3, :] = 0.5
        line[:, a:a + 3] = 0.5
    img *= line[..., None]
    img = mix(img, img * np.array([0.62, 0.55, 0.42]), stains(n, seed=22) * 0.7)
    save("ho_tile_white", img)
    SOURCES["ho_tile_white"] = ["dirty_tiles", "concrete_wall_003"]


# ---- 便所の床: 25 mm 角の磁器モザイク。灰と水色の混ぜ貼り ----
def mosaic():
    n, k = 512, 20
    px = n // k
    g = detail(photo("dirty_tiles"), n)
    img = np.zeros((n, n, 3), np.float32)
    colors = [np.array([0.62, 0.64, 0.64]), np.array([0.55, 0.62, 0.66]), np.array([0.7, 0.7, 0.68])]
    for i in range(k):
        for j in range(k):
            img[i * px:(i + 1) * px, j * px:(j + 1) * px] = colors[rng.integers(0, 3)] * (0.95 + 0.08 * rng.random())
    img *= (0.9 + 0.1 * g)[..., None]
    line = np.ones((n, n), np.float32)
    for a in range(0, n, px):
        line[a:a + 2, :] = 0.72
        line[:, a:a + 2] = 0.72
    img *= line[..., None]
    img = mix(img, img * np.array([0.5, 0.45, 0.35]), stains(n, seed=23) * 0.8)
    save("ho_mosaic", img)
    SOURCES["ho_mosaic"] = ["dirty_tiles", "concrete_wall_003"]


def main():
    for make in [ptile, glue, wall_low, wall_up, ceiling, slab, steel_white, steel_sash, radiator, mattress, curtain, wood, door,
                 porcelain, debris, leaves, ground, facade, baseboard, ceiling_wet, stainless, blanket, red, hydrant, clock, calendar, chart, crt,
                 glass, tile_white, mosaic]:
        make()
    for number in NUMBERS:
        room_sign(number)
    nameplate(["", "大石 トメ", "", "", "川村 清", ""])
    with open(os.path.join(HERE, "hospital-sources.json"), "w") as f:
        json.dump({k: [f"https://polyhaven.com/a/{s}" for s in v] for k, v in SOURCES.items()}, f, ensure_ascii=False, indent=1)
    print(len(SOURCES), "textures")


# 病室の番号（maps/hospital_kit/layout.py の振り方と同じ）
NUMBERS = list(range(201, 209)) + list(range(301, 311)) + list(range(401, 409)) + list(range(501, 512)) + list(range(601, 610))

if __name__ == "__main__":
    main()
