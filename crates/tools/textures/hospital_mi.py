#!/usr/bin/env python3
# HOSPITAL 小児科・産科の模様（ho_mi_*.png）。リポジトリ直下で実行する
#   python3 crates/tools/textures/hospital_mi.py [名前...]
import math
import os
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import hospital as base  # noqa: E402

font, photo, size, gray, tint, mix, stains, smooth, blur, save, detail = (
    base.font, base.photo, base.size, base.gray, base.tint, base.mix, base.stains, base.smooth, base.blur, base.save, base.detail)
G = np.random.default_rng(7)


def crayon(img, seed=0, strength=0.35):
    # 紙の目にクレヨンが乗った粒状感
    a = np.asarray(img, dtype=np.float32) / 255.0
    n = a.shape[0]
    g = np.random.default_rng(seed)
    grain = blur(g.random((n, a.shape[1])).astype(np.float32) if a.shape[0] == a.shape[1] else g.random((n, n)).astype(np.float32), 0.7)
    a = a * (1 - strength + strength * 2 * grain)[..., None] if a.shape[:2] == grain.shape else a
    return Image.fromarray((a.clip(0, 1) * 255).astype(np.uint8))


def painted(img, xy, text, f, fill, seed, wobble=0.01):
    # 普通の書体を、クレヨンやチョークで書いたように少し揺らす（長方形の画像でよい）
    w, h = img.size
    mask = Image.new("L", (w, h), 0)
    ImageDraw.Draw(mask).text(xy, text, font=f, fill=255, anchor="mm")
    g = np.random.default_rng(seed)
    m = np.asarray(mask, dtype=np.float32) / 255.0
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)

    def field():
        return np.asarray(Image.fromarray(g.standard_normal((5, 8)).astype(np.float32)).resize((w, h), Image.BICUBIC))
    xs = np.clip(xx + field() * wobble * h, 0, w - 1).astype(int)
    ys = np.clip(yy + field() * wobble * h, 0, h - 1).astype(int)
    m = m[ys, xs]
    m = np.asarray(Image.fromarray((m * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(0.8)), dtype=np.float32) / 255.0
    m = np.clip(m * (0.75 + 0.35 * g.random((h, w)).astype(np.float32)) * 1.2, 0, 1)
    a = np.asarray(img, dtype=np.float32)
    a = a + (np.array(fill, np.float32) - a) * m[..., None]
    img.paste(Image.fromarray(a.clip(0, 255).astype(np.uint8)))


def scribble(d, box, color, g, n=26, width=7):
    # 塗りつぶし: 斜めの往復線
    x0, y0, x1, y1 = box
    for k in range(n):
        t = k / n
        yy = y0 + (y1 - y0) * t
        d.line((x0 + g.integers(-4, 5), yy + g.integers(-3, 4), x1 + g.integers(-4, 5), yy + (y1 - y0) / n * 0.8 + g.integers(-3, 4)), fill=color, width=width)


def save_sign(name, draw, n, w, seed, amount=0.5, base_color=(236, 234, 226), post=None):
    base.sign(name, draw, n, base=base_color, seed=seed, amount=amount, w=w)


# ---- クレヨン画 「ようこ 7さい」: 屋上庭園の花壇 ----
def crayon_picture():
    n, w = 512, 683

    def draw(d, w, h):
        g = np.random.default_rng(3)
        d.rectangle((0, 0, w, h), fill=(244, 238, 220))
        # 空と太陽
        d.rectangle((0, 0, w, h * 0.55), fill=(196, 226, 238))
        scribble(d, (0, 0, w, h * 0.5), (150, 200, 230), g, 20, 9)
        d.ellipse((w - 150, 20, w - 50, 120), fill=(250, 200, 40))
        for k in range(12):
            a = k * math.pi / 6
            d.line((w - 100 + 62 * math.cos(a), 70 + 62 * math.sin(a), w - 100 + 95 * math.cos(a), 70 + 95 * math.sin(a)), fill=(246, 150, 30), width=6)
        # 病院（四角い建物）
        d.rectangle((40, 100, 300, 250), fill=(222, 200, 170), outline=(120, 90, 70), width=5)
        for r in range(2):
            for c in range(5):
                d.rectangle((60 + c * 48, 120 + r * 55, 90 + c * 48, 150 + r * 55), fill=(130, 190, 220), outline=(90, 90, 90), width=3)
        d.rectangle((150, 200, 190, 250), fill=(160, 100, 60))
        # 地面
        d.rectangle((0, h * 0.55, w, h), fill=(120, 190, 90))
        scribble(d, (0, h * 0.55, w, h), (90, 160, 70), g, 22, 8)
        # 花壇
        d.rectangle((60, 330, w - 60, 400), fill=(150, 100, 60), outline=(100, 60, 30), width=5)
        scribble(d, (66, 336, w - 66, 394), (110, 70, 40), g, 8, 6)
        # 花: 赤、ピンク、黄、青
        cols = [(230, 40, 50), (244, 130, 170), (250, 210, 40), (90, 120, 230), (230, 40, 50), (250, 160, 40)]
        for k, c in enumerate(cols):
            x = 100 + k * 90
            top = 250 + (k % 3) * 18
            d.line((x, 335, x, top + 24), fill=(40, 140, 50), width=7)
            d.line((x, 300, x + 30, 282), fill=(40, 140, 50), width=7)
            for j in range(6):
                a = j * math.pi / 3
                d.ellipse((x + 24 * math.cos(a) - 15, top + 24 * math.sin(a) - 15, x + 24 * math.cos(a) + 15, top + 24 * math.sin(a) + 15), fill=c)
            d.ellipse((x - 11, top + 24 - 11, x + 11, top + 24 + 11), fill=(250, 230, 80))
        # 女の子（おさげ）と看護婦さん
        gx, gy = 410, 300
        d.ellipse((gx - 22, gy - 70, gx + 22, gy - 26), fill=(250, 214, 180), outline=(120, 80, 60), width=3)
        d.line((gx - 22, gy - 60, gx - 36, gy - 20), fill=(40, 30, 30), width=8)
        d.line((gx + 22, gy - 60, gx + 36, gy - 20), fill=(40, 30, 30), width=8)
        d.polygon((gx, gy - 26, gx - 30, gy + 40, gx + 30, gy + 40), fill=(240, 90, 120))
        d.line((gx - 12, gy + 40, gx - 12, gy + 80), fill=(60, 40, 40), width=6)
        d.line((gx + 12, gy + 40, gx + 12, gy + 80), fill=(60, 40, 40), width=6)
        d.line((gx + 20, gy - 5, gx + 60, gy - 30), fill=(250, 214, 180), width=6)
        nx = 520
        d.ellipse((nx - 22, gy - 80, nx + 22, gy - 36), fill=(250, 214, 180), outline=(120, 80, 60), width=3)
        d.polygon((nx - 24, gy - 80, nx + 24, gy - 80, nx + 14, gy - 100, nx - 14, gy - 100), fill=(255, 255, 255), outline=(120, 120, 120))
        d.polygon((nx, gy - 36, nx - 34, gy + 50, nx + 34, gy + 50), fill=(255, 255, 255), outline=(150, 150, 150))
        d.line((nx - 20, gy - 5, nx - 60, gy - 28), fill=(250, 214, 180), width=6)
        d.line((nx - 12, gy + 50, nx - 12, gy + 84), fill=(60, 40, 40), width=6)
        d.line((nx + 12, gy + 50, nx + 12, gy + 84), fill=(60, 40, 40), width=6)
        # 蝶
        d.ellipse((330, 120, 360, 150), fill=(250, 150, 200))
        d.ellipse((360, 120, 390, 150), fill=(250, 150, 200))
        # 名前
        f = font("gothic", 30)
        painted(d._image, (w - 130, h - 38), "ようこ  7さい", f, (60, 60, 200), 5, 0.01)
        painted(d._image, (200, 36), "おくじょうの おはな", font("gothic", 28), (200, 60, 60), 6, 0.01)
    base.sign("ho_mi_crayon", draw, n, base=(244, 238, 222), seed=41, amount=0.6, w=w)
    # 画用紙の粒
    im = Image.open(os.path.join(base.HERE, "ho_mi_crayon.png")).convert("RGB")
    save("ho_mi_crayon", np.asarray(crayon(im, 4, 0.22), dtype=np.float32) / 255.0)


# ---- 壁画（動物たち）----
def mural():
    n, w = 512, 1024

    def draw(d, w, h):
        g = np.random.default_rng(11)
        d.rectangle((0, 0, w, h), fill=(236, 226, 190))
        d.rectangle((0, h * 0.78, w, h), fill=(120, 170, 100))
        # ぞう
        d.ellipse((60, 190, 330, 390), fill=(150, 160, 190))
        d.ellipse((250, 150, 400, 300), fill=(150, 160, 190))
        d.line((380, 230, 410, 330), fill=(150, 160, 190), width=34)
        d.ellipse((330, 190, 346, 206), fill=(30, 30, 30))
        for x in (100, 160, 250, 300):
            d.rectangle((x, 360, x + 36, 410), fill=(130, 140, 170))
        d.ellipse((290, 190, 350, 270), fill=(170, 180, 205))
        # きりん
        d.ellipse((470, 270, 640, 380), fill=(250, 210, 90))
        d.rectangle((600, 90, 640, 300), fill=(250, 210, 90))
        d.ellipse((600, 60, 700, 120), fill=(250, 210, 90))
        d.line((620, 60, 620, 36), fill=(160, 90, 40), width=6)
        for x in (490, 530, 590, 620):
            d.rectangle((x, 360, x + 18, 420), fill=(240, 200, 80))
        for (x, y) in ((500, 300), (560, 320), (610, 220), (620, 150), (540, 290)):
            d.ellipse((x, y, x + 26, y + 22), fill=(170, 100, 40))
        # とり、おひさま、ちょうちょ
        d.ellipse((760, 60, 900, 190), fill=(250, 190, 40))
        for k in range(14):
            a = k * math.pi / 7
            d.line((830 + 74 * math.cos(a), 125 + 74 * math.sin(a), 830 + 110 * math.cos(a), 125 + 110 * math.sin(a)), fill=(240, 130, 30), width=8)
        d.ellipse((780, 300, 900, 390), fill=(230, 80, 70))
        d.ellipse((880, 280, 940, 340), fill=(230, 80, 70))
        d.polygon((935, 305, 975, 318, 935, 328), fill=(250, 190, 40))
        d.ellipse((905, 298, 915, 308), fill=(20, 20, 20))
        for x in (940, 980):
            d.ellipse((x, 80, x + 36, 116), fill=(120, 190, 230))
        for k in range(10):
            x = 30 + k * 100
            d.line((x, h * 0.78, x, h * 0.78 + 30), fill=(60, 140, 60), width=5)
            d.ellipse((x - 10, h * 0.78 - 14, x + 10, h * 0.78 + 6), fill=[(240, 80, 100), (250, 220, 60), (150, 120, 230)][k % 3])
    base.sign("ho_mi_mural", draw, n, base=(236, 226, 190), seed=42, amount=1.0, w=w)


# ---- ひらがな表 ----
def aiueo():
    n, w = 512, 368
    rows = ["わらやまはなたさかあ", "をりゆみひにちしきい", "んるよむふぬつすくう", "　れ　めへねてせけえ", "　ろ　もほのとそこお"]

    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(246, 240, 218))
        d.rectangle((8, 8, w - 8, h - 8), outline=(200, 90, 70), width=4)
        d.text((w / 2, 34), "あいうえお ひょう", font=font("black", 32), fill=(200, 80, 60), anchor="mm")
        f = font("gothic", 30)
        cw, ch = (w - 40) / 10, (h - 100) / 5
        cols = [(210, 60, 60), (60, 120, 200), (50, 150, 80), (230, 150, 30), (150, 80, 180)]
        for r, row in enumerate(rows):
            for c, chx in enumerate(row):
                if chx == "　":
                    continue
                d.text((20 + cw * (c + 0.5), 80 + ch * (r + 0.5)), chx, font=f, fill=cols[(c) % 5], anchor="mm")
    save_sign_ = base.sign
    save_sign_("ho_mi_aiueo", draw, n, base=(246, 240, 218), seed=43, amount=0.8, w=w)


# ---- 時間割（院内学級）----
def jikanwari():
    n, w = 512, 683

    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(244, 240, 226))
        d.rectangle((8, 8, w - 8, h - 8), outline=(60, 80, 130), width=3)
        d.text((w / 2, 36), "じかんわり", font=font("black", 34), fill=(40, 60, 120), anchor="mm")
        d.text((w - 24, 22), "ひまわり学級", font=font("mincho", 20), fill=(60, 60, 60), anchor="rm")
        days = ["月", "火", "水", "木", "金"]
        x0, y0 = 78, 68
        cw, rh = (w - x0 - 22) / 5, (h - y0 - 56) / 6
        f = font("gothic", 21)
        fs = font("gothic", 15)
        grid = [
            ["こくご", "さんすう", "こくご", "さんすう", "こくご"],
            ["さんすう", "りか", "ずこう", "こくご", "せいかつ"],
            ["おんがく", "こくご", "さんすう", "しゃかい", "さんすう"],
            ["たいいく*", "しゃかい", "どうとく", "ずこう", "がっかつ"],
            ["", "", "", "", ""],
        ]
        times = ["9:30", "10:25", "11:20", "13:30", "14:20"]
        d.rectangle((x0, y0, x0 + cw * 5, y0 + rh * 6 - rh), outline=(60, 80, 130), width=2)
        for i, day in enumerate(days):
            d.rectangle((x0 + cw * i, y0, x0 + cw * (i + 1), y0 + rh), fill=(214, 224, 242), outline=(60, 80, 130), width=2)
            d.text((x0 + cw * (i + 0.5), y0 + rh / 2), day, font=f, fill=(40, 40, 40), anchor="mm")
        for r in range(5):
            y = y0 + rh * (r + 1)
            d.text((x0 - 8, y + rh / 2 - 8), f"{r + 1}", font=f, fill=(40, 40, 40), anchor="rm")
            d.text((x0 - 8, y + rh / 2 + 12), times[r], font=fs, fill=(90, 90, 90), anchor="rm")
            for c in range(5):
                d.rectangle((x0 + cw * c, y, x0 + cw * (c + 1), y + rh), outline=(60, 80, 130), width=2)
                t = grid[r][c] if r < 4 else ""
                if r == 2 and False:
                    pass
                if r == 4 and c in (1, 3):
                    t = "ほけん" if c == 1 else "えほん"
                if r == 4 and c == 0:
                    t = "ホーム"
                if t.endswith("*"):
                    t = t[:-1]
                    d.rectangle((x0 + cw * c + 3, y + 3, x0 + cw * (c + 1) - 3, y + rh - 3), fill=(238, 214, 190))
                d.text((x0 + cw * (c + 0.5), y + rh / 2), t, font=fs, fill=(30, 30, 30), anchor="mm")
        d.text((16, h - 28), "* たいちょうが よい日に", font=fs, fill=(80, 80, 80))
        d.text((w - 16, h - 28), "蒼野市立 蒼野小学校", font=font("mincho", 17), fill=(60, 60, 60), anchor="rm")
    base.sign("ho_mi_jikanwari", draw, n, base=(244, 240, 226), seed=44, amount=0.8, w=w)


# ---- 黒板 ----
def blackboard():
    n, w = 1024, 3100    # 3.4 m × 1.1 m の板に貼る

    def draw(d, w, h):
        g = np.random.default_rng(9)
        d.rectangle((0, 0, w, h), fill=(44, 72, 60))
        # 木の枠
        d.rectangle((0, 0, w, 22), fill=(150, 112, 70))
        d.rectangle((0, h - 22, w, h), fill=(150, 112, 70))
        d.rectangle((0, 0, 22, h), fill=(150, 112, 70))
        d.rectangle((w - 22, 0, w, h), fill=(150, 112, 70))
        img = d._image
        white, yellow, pink, blue = (236, 236, 228), (240, 220, 110), (240, 170, 180), (150, 200, 240)
        painted(img, (w * 0.5, 130), "3がつ 24にち（きん）", font("gothic", 130), white, 51, 0.006)
        painted(img, (w * 0.5, 330), "しゅうりょうしき", font("gothic", 180), yellow, 52, 0.006)
        painted(img, (w * 0.5, 560), "いちねんかん よく がんばりました", font("gothic", 120), white, 53, 0.006)
        painted(img, (w * 0.5, 740), "あたらしい びょういんでも みんな げんきで", font("gothic", 100), pink, 54, 0.006)
        painted(img, (w * 0.84, 920), "にっちょく ようこ", font("gothic", 72), yellow, 57, 0.006)
        # 花の落書き
        for (x, y, c) in ((w * 0.1, 300, pink), (w * 0.92, 330, yellow)):
            for j in range(5):
                a = j * 2 * math.pi / 5
                d.ellipse((x + 34 * math.cos(a) - 18, y + 34 * math.sin(a) - 18, x + 34 * math.cos(a) + 18, y + 34 * math.sin(a) + 18), outline=c, width=7)
            d.line((x, y + 40, x, y + 130), fill=(150, 220, 150), width=7)
    img = Image.new("RGB", (w, n))
    draw(ImageDraw.Draw(img), w, n)
    a = np.asarray(img.resize((n, n)), dtype=np.float32) / 255.0
    # 消し残しの白い粉の筋
    gg = np.random.default_rng(5)
    rows = blur(np.tile(gg.random((n, 1)).astype(np.float32), (1, n)), 3)
    dust = blur(gg.random((n, n)).astype(np.float32), 18)
    chalk = 0.10 * smooth(dust, 0.45, 0.6) * (0.6 + 0.8 * rows)
    a = mix(a, np.array([0.82, 0.84, 0.8], np.float32), chalk)
    a *= (0.94 + 0.08 * detail(photo("concrete_wall_003"), n))[..., None]
    a = mix(a, a * np.array([0.7, 0.68, 0.55]), stains(n, seed=12) * 0.35)
    save("ho_mi_blackboard", a)


# ---- 写真「開院記念 第1号」: 昭和40年の白黒写真 ----
def photo_first():
    n, w = 512, 380    # 0.46 × 0.62 m の額

    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(224, 218, 200))
        px0, py0, px1, py1 = 40, 34, w - 40, 372
        # 写真の中: 暗い背景の窓
        ph = Image.new("L", (px1 - px0, py1 - py0), 120)
        pd = ImageDraw.Draw(ph)
        W2, H2 = ph.size
        pd.rectangle((0, 0, W2, H2), fill=110)
        pd.rectangle((W2 * 0.62, 20, W2 * 0.95, H2 * 0.5), fill=205)
        pd.line((W2 * 0.78, 20, W2 * 0.78, H2 * 0.5), fill=90, width=4)
        pd.rectangle((0, H2 * 0.82, W2, H2), fill=70)
        cx = W2 * 0.45
        pd.polygon((cx - 78, H2, cx - 56, H2 * 0.5, cx + 56, H2 * 0.5, cx + 78, H2), fill=235)        # 白衣
        pd.polygon((cx - 56, H2 * 0.5, cx + 56, H2 * 0.5, cx + 20, H2 * 0.56, cx - 20, H2 * 0.56), fill=215)
        pd.ellipse((cx - 30, H2 * 0.27, cx + 30, H2 * 0.5), fill=190)                                  # 顔
        pd.pieslice((cx - 34, H2 * 0.24, cx + 34, H2 * 0.4), 180, 360, fill=40)                        # 髪
        pd.polygon((cx - 38, H2 * 0.27, cx + 38, H2 * 0.27, cx + 30, H2 * 0.14, cx - 30, H2 * 0.14), fill=250)   # 帽子
        pd.line((cx - 38, H2 * 0.27, cx + 38, H2 * 0.27), fill=150, width=3)
        pd.ellipse((cx - 12, H2 * 0.36, cx - 5, H2 * 0.385), fill=50)
        pd.ellipse((cx + 5, H2 * 0.36, cx + 12, H2 * 0.385), fill=50)
        pd.ellipse((cx - 70, H2 * 0.58, cx + 40, H2 * 0.8), fill=250)                                   # おくるみ
        pd.ellipse((cx - 62, H2 * 0.53, cx - 20, H2 * 0.62), fill=200)                                  # 赤ん坊の顔
        pd.line((cx - 56, H2 * 0.57, cx - 28, H2 * 0.6), fill=150, width=2)
        ph = ph.filter(ImageFilter.GaussianBlur(1.6))
        arr = np.asarray(ph, dtype=np.float32) / 255.0
        rg = np.random.default_rng(2)
        arr = np.clip(arr * 1.35 + 0.08, 0, 1) * (0.92 + 0.14 * rg.random(arr.shape))
        yy, xx = np.mgrid[0:arr.shape[0], 0:arr.shape[1]]
        vig = 1 - 0.35 * (((xx / arr.shape[1] - 0.5) ** 2 + (yy / arr.shape[0] - 0.5) ** 2) * 2.5)
        arr = np.clip(arr * vig, 0, 1)
        sep = np.stack([arr * 0.98, arr * 0.92, arr * 0.80], -1)
        d._image.paste(Image.fromarray((sep * 255).astype(np.uint8)), (px0, py0))
        d.rectangle((px0 - 2, py0 - 2, px1 + 1, py1 + 1), outline=(120, 110, 90), width=2)
        d.text((w / 2, 410), "開院記念　第１号", font=font("mincho", 34), fill=(40, 36, 30), anchor="mm")
        d.text((w / 2, 450), "昭和40年4月　早瀬陽子ちゃん", font=font("mincho", 19), fill=(60, 56, 50), anchor="mm")
        d.text((w / 2, 478), "産科婦長　堀 キヨ", font=font("mincho", 15), fill=(70, 66, 60), anchor="mm")
        d.rectangle((0, 0, w - 1, h - 1), outline=(96, 66, 40), width=14)
    base.sign("ho_mi_photo", draw, n, base=(224, 218, 200), seed=45, amount=0.9, w=w)


# ---- 壁の絵の貼り板（子どもの絵）----
def art(name, seed, items):
    n, w = 512, 768

    def draw(d, w, h):
        g = np.random.default_rng(seed)
        d.rectangle((0, 0, w, h), fill=(200, 170, 120))
        cols = [(250, 246, 232), (252, 240, 200), (236, 246, 250)]
        for k, kind in enumerate(items):
            x0 = 24 + k * (w - 24) / len(items)
            x1 = x0 + (w - 24) / len(items) - 24
            d.rectangle((x0, 30, x1, h - 30), fill=cols[k % 3])
            cx, cy = (x0 + x1) / 2, h / 2
            if kind == "fish":
                d.ellipse((cx - 70, cy - 40, cx + 50, cy + 40), fill=(240, 120, 60))
                d.polygon((cx + 40, cy, cx + 90, cy - 40, cx + 90, cy + 40), fill=(240, 160, 60))
                d.ellipse((cx - 50, cy - 16, cx - 36, cy - 2), fill=(20, 20, 20))
                scribble(d, (x0 + 6, cy + 70, x1 - 6, h - 40), (110, 160, 230), g, 10, 8)
            elif kind == "house":
                d.rectangle((cx - 60, cy - 10, cx + 60, cy + 80), fill=(230, 90, 70))
                d.polygon((cx - 74, cy - 10, cx + 74, cy - 10, cx, cy - 80), fill=(110, 80, 60))
                d.rectangle((cx - 14, cy + 30, cx + 14, cy + 80), fill=(250, 220, 100))
                d.ellipse((x1 - 70, 50, x1 - 20, 100), fill=(250, 200, 40))
            elif kind == "flower":
                d.line((cx, cy + 20, cx, h - 40), fill=(40, 140, 50), width=8)
                for j in range(7):
                    a = j * 2 * math.pi / 7
                    d.ellipse((cx + 40 * math.cos(a) - 24, cy - 20 + 40 * math.sin(a) - 24, cx + 40 * math.cos(a) + 24, cy - 20 + 40 * math.sin(a) + 24), fill=(240, 110, 150))
                d.ellipse((cx - 22, cy - 42, cx + 22, cy + 2), fill=(250, 220, 60))
            elif kind == "train":
                d.rectangle((cx - 90, cy - 20, cx + 20, cy + 40), fill=(70, 120, 210))
                d.rectangle((cx + 20, cy - 50, cx + 80, cy + 40), fill=(220, 60, 60))
                for x in (cx - 70, cx - 20, cx + 40):
                    d.ellipse((x - 16, cy + 30, x + 16, cy + 62), fill=(40, 40, 40))
                scribble(d, (x0 + 4, cy + 66, x1 - 4, cy + 76), (90, 90, 90), g, 2, 6)
            elif kind == "person":
                d.ellipse((cx - 26, cy - 90, cx + 26, cy - 38), fill=(250, 214, 180), outline=(100, 70, 50), width=3)
                d.line((cx, cy - 38, cx, cy + 40), fill=(60, 60, 60), width=8)
                d.line((cx - 50, cy - 10, cx + 50, cy - 20), fill=(60, 60, 60), width=8)
                d.line((cx, cy + 40, cx - 30, cy + 100), fill=(60, 60, 60), width=8)
                d.line((cx, cy + 40, cx + 30, cy + 100), fill=(60, 60, 60), width=8)
    base.sign(name, draw, n, base=(200, 170, 120), seed=seed, amount=0.8, w=w)


# ---- 道路のカーペット ----
def rug():
    n = 512
    img = Image.new("RGB", (n, n), (150, 196, 120))
    d = ImageDraw.Draw(img)
    g = np.random.default_rng(1)
    d.rectangle((0, 0, n, n), outline=(170, 70, 60), width=12)
    # 道路
    road = (96, 98, 104)
    d.rectangle((40, 220, n - 40, 292), fill=road)
    d.rectangle((220, 40, 292, n - 40), fill=road)
    for x in range(60, n - 60, 36):
        if not 210 < x < 300:
            d.line((x, 256, x + 18, 256), fill=(240, 220, 90), width=4)
    for y in range(60, n - 60, 36):
        if not 210 < y < 300:
            d.line((256, y, 256, y + 18), fill=(240, 220, 90), width=4)
    # 家、池、木
    for (x, y, c) in ((90, 80, (220, 90, 80)), (380, 90, (240, 200, 90)), (90, 380, (110, 150, 220)), (380, 390, (230, 140, 100))):
        d.rectangle((x, y + 24, x + 56, y + 80), fill=c)
        d.polygon((x - 8, y + 24, x + 64, y + 24, x + 28, y - 10), fill=(120, 70, 60))
        d.rectangle((x + 22, y + 52, x + 38, y + 80), fill=(250, 240, 220))
    d.ellipse((330, 330, 460, 440), fill=(120, 180, 230))
    for (x, y) in ((60, 160), (430, 170), (150, 460), (470, 300)):
        d.ellipse((x - 20, y - 20, x + 20, y + 20), fill=(50, 130, 60))
        d.rectangle((x - 3, y + 18, x + 3, y + 34), fill=(100, 70, 40))
    a = np.asarray(img, dtype=np.float32) / 255.0
    pile = blur(g.random((n, n)).astype(np.float32), 0.6)
    a *= (0.8 + 0.4 * pile)[..., None]
    a = mix(a, a * np.array([0.6, 0.55, 0.45]), stains(n, seed=21) * 0.8)       # 汚れとカビ
    a = mix(a, a * 0.55, smooth(blur(g.random((n, n)).astype(np.float32), 12), 0.55, 0.7) * 0.5)
    save("ho_mi_rug", a)


def toy():
    n = 128
    a = np.zeros((n, n, 3), np.float32)
    cols = [(0.82, 0.18, 0.15), (0.95, 0.78, 0.15), (0.2, 0.42, 0.8), (0.2, 0.62, 0.3)]
    for i in range(2):
        for j in range(2):
            a[i * 64:(i + 1) * 64, j * 64:(j + 1) * 64] = cols[i * 2 + j]
    a *= (0.9 + 0.1 * detail(photo("rubber_tiles"), n))[..., None]
    a[::64, :] *= 0.5
    a[:, ::64] *= 0.5
    a = mix(a, a * 0.7, stains(n, seed=22) * 0.5)
    save("ho_mi_toy", a)


def books():
    n = 256
    g = np.random.default_rng(4)
    a = np.zeros((n, n, 3), np.float32)
    for row in range(2):
        x = 0
        while x < n:
            wd = int(g.integers(10, 26))
            c = np.array([[0.7, 0.2, 0.15], [0.2, 0.4, 0.7], [0.9, 0.75, 0.2], [0.25, 0.55, 0.3], [0.85, 0.85, 0.8], [0.6, 0.35, 0.6]][g.integers(0, 6)])
            a[row * 128 + 6:(row + 1) * 128 - 6 - int(g.integers(0, 14)), x:x + wd] = c * (0.85 + 0.2 * g.random())
            a[row * 128 + 6:(row + 1) * 128 - 6, x:x + 1] = 0.1
            x += wd
        a[row * 128:row * 128 + 6, :] = (0.45, 0.3, 0.2)
        a[(row + 1) * 128 - 6:(row + 1) * 128, :] = (0.45, 0.3, 0.2)
    a[a.sum(-1) == 0] = (0.12, 0.1, 0.08)
    a = mix(a, a * np.array([0.7, 0.65, 0.5]), stains(n, seed=23) * 0.7)
    save("ho_mi_books", a)


def plush():
    n = 128
    a = tint(detail(photo("knitted_fleece"), n), [0.55, 0.38, 0.22])
    a = mix(a, a * np.array([0.7, 0.62, 0.5]), stains(n, seed=24) * 0.8)
    save("ho_mi_plush", a)


# ---- 屋上 ----
def deck():
    n = 512
    p = size(photo("concrete_floor_worn_001"), n)
    img = mix(p * np.array([0.9, 0.9, 0.86]), p * np.array([0.5, 0.55, 0.4]), stains(n, seed=31) * 0.5)
    g = np.random.default_rng(8)
    # 苔の斑
    moss = smooth(blur(g.random((n, n)).astype(np.float32), 10), 0.52, 0.62)
    img = mix(img, np.array([0.28, 0.4, 0.17]) * (0.7 + 0.5 * detail(photo("forest_leaves_02"), n))[..., None], moss * 0.8)
    img[:3, :] *= 0.5
    img[:, :3] *= 0.5
    save("ho_mi_deck", img)


def soil():
    n = 256
    d = detail(photo("forest_leaves_02"), n)
    img = tint(d, [0.2, 0.17, 0.13])
    img = mix(img, tint(d, [0.34, 0.3, 0.23]), blur(np.random.default_rng(2).random((n, n)).astype(np.float32), 6) * 0.8)
    save("ho_mi_soil", img)


def stalk():
    n = 128
    d = detail(photo("dry_decay_leaves"), n)
    save("ho_mi_stalk", tint(d, [0.55, 0.42, 0.25]))


def moss():
    n = 256
    d = detail(photo("forest_leaves_02"), n)
    img = tint(d, [0.3, 0.45, 0.18])
    g = np.random.default_rng(3)
    img = mix(img, tint(d, [0.5, 0.45, 0.2]), smooth(blur(g.random((n, n)).astype(np.float32), 5), 0.5, 0.6) * 0.7)
    save("ho_mi_moss", img)


def brick():
    n = 512
    img = np.zeros((n, n, 3), np.float32)
    g = np.random.default_rng(5)
    rh, rw = n // 8, n // 4
    for r in range(8):
        off = (rw // 2) * (r % 2)
        for c in range(-1, 5):
            x0 = c * rw + off
            col = np.array([0.55, 0.28, 0.2]) * (0.8 + 0.3 * g.random()) * np.array([1, 1 + 0.1 * g.standard_normal(), 1])
            xs, xe = max(0, x0 + 3), min(n, x0 + rw - 3)
            if xe > xs:
                img[r * rh + 3:(r + 1) * rh - 3, xs:xe] = col
    img[img.sum(-1) == 0] = (0.55, 0.55, 0.5)
    img *= (0.85 + 0.25 * detail(photo("concrete_wall_007"), n))[..., None]
    img = mix(img, img * np.array([0.5, 0.6, 0.4]), stains(n, seed=32) * 0.7)
    save("ho_mi_brick", img)


def rose():
    # 野生化したバラの茂み: くすんだ葉と、赤い花
    n = 256
    d = detail(photo("dry_decay_leaves"), n) ** 0.8
    img = tint(d, [0.25, 0.38, 0.15])
    img = mix(img, tint(d, [0.4, 0.4, 0.15]), blur(np.random.default_rng(3).random((n, n)).astype(np.float32), 8) * 0.6)
    g = np.random.default_rng(6)
    yy, xx = np.ogrid[:n, :n]
    for _ in range(13):
        x, y = g.integers(0, n, 2)
        r = int(g.integers(12, 17))
        d2 = (xx - x) ** 2 + (yy - y) ** 2
        img[d2 < r * r] = np.array([0.62, 0.07, 0.09]) * (0.8 + 0.3 * g.random())
        img[d2 < (r * 0.65) ** 2] = np.array([0.5, 0.05, 0.08])
        img[d2 < (r * 0.3) ** 2] = np.array([0.32, 0.03, 0.06])
    save("ho_mi_rose", img)


def sand():
    n = 256
    save("ho_mi_sand", tint(detail(photo("concrete_floor_worn_001"), n), [0.68, 0.6, 0.45]))


def greenpaint():
    n = 256
    p = size(photo("wood_peeling_paint_weathered"), n)
    g = gray(p)
    img = mix(tint(g / g.mean(), [0.2, 0.42, 0.3]), p * 0.8, smooth(g, 0.4, 0.2) * 0.5)
    save("ho_mi_greenpaint", img)


def vinyl():
    n = 256
    d = detail(photo("leather_white"), n)
    img = tint(d, [0.18, 0.4, 0.4])
    img = mix(img, img * np.array([0.7, 0.62, 0.45]), stains(n, seed=33) * 0.7)
    save("ho_mi_vinyl", img)


def drape():
    n = 256
    d = detail(photo("rough_linen"), n)
    img = tint(d, [0.22, 0.45, 0.4])
    img = mix(img, img * np.array([0.7, 0.62, 0.45]), stains(n, seed=34) * 0.7)
    save("ho_mi_drape", img)


# ---- 部屋の札（廊下に突き出す）----
def room_signs():
    for key, text in (("play", "プレイルーム"), ("class", "院内学級"), ("nursery", "新生児室"), ("nurse", "授乳室"),
                      ("labor", "陣痛室"), ("birth", "分娩室"), ("bath", "沐浴室")):
        def draw(d, w, h, text=text):
            d.rectangle((0, 0, w, h), fill=(40, 70, 60))
            d.rectangle((8, 8, w - 8, h - 8), fill=(236, 234, 224))
            px = int(min(h * 0.5, (w - 40) / len(text)))
            d.text((w / 2, h / 2), text, font=font("engrave", px), fill=(30, 70, 56), anchor="mm")
        base.sign(f"ho_mi_sign_{key}", draw, 256, base=(236, 234, 226), seed=len(text), amount=0.6, w=349)


def notice():
    # 新生児室の面会の掲示
    n, w = 512, 400

    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(240, 236, 220))
        d.rectangle((10, 10, w - 10, h - 10), outline=(40, 70, 120), width=4)
        d.text((w / 2, 60), "新生児室", font=font("black", 56), fill=(30, 50, 110), anchor="mm")
        d.text((w / 2, 140), "面会は ガラス越しに", font=font("gothic", 30), fill=(40, 40, 40), anchor="mm")
        d.text((w / 2, 200), "午後 2:00〜 3:00", font=font("gothic", 30), fill=(40, 40, 40), anchor="mm")
        d.text((w / 2, 250), "午後 6:00〜 7:00", font=font("gothic", 30), fill=(40, 40, 40), anchor="mm")
        d.text((w / 2, 330), "ご家族の方以外は", font=font("gothic", 26), fill=(160, 40, 40), anchor="mm")
        d.text((w / 2, 370), "ご遠慮ください", font=font("gothic", 26), fill=(160, 40, 40), anchor="mm")
        d.text((w / 2, 450), "小児科・産婦人科病棟", font=font("mincho", 22), fill=(60, 60, 60), anchor="mm")
    base.sign("ho_mi_notice", draw, n, base=(240, 236, 220), seed=46, amount=0.7, w=w)


def garden_sign():
    n, w = 512, 683

    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(220, 214, 190))
        d.rectangle((14, 14, w - 14, h - 14), outline=(40, 90, 60), width=6)
        d.text((w / 2, 80), "屋上庭園", font=font("black", 84), fill=(40, 90, 60), anchor="mm")
        d.text((w / 2, 170), "小児病棟の おともだちの 庭です", font=font("gothic", 32), fill=(40, 40, 40), anchor="mm")
        d.text((w / 2, 240), "ご利用は 午後 2:00〜 4:00", font=font("gothic", 32), fill=(40, 40, 40), anchor="mm")
        d.text((w / 2, 300), "かならず 看護婦と いっしょに", font=font("gothic", 32), fill=(160, 40, 40), anchor="mm")
        d.text((w / 2, 380), "花を つまないでください", font=font("gothic", 26), fill=(70, 70, 70), anchor="mm")
        d.text((w / 2, 450), "蒼野市立病院　小児科", font=font("mincho", 24), fill=(70, 70, 70), anchor="mm")
    base.sign("ho_mi_gardensign", draw, n, base=(220, 214, 190), seed=47, amount=0.9, w=w)


def stake():
    # 花壇に挿した木の札
    n, w = 256, 400

    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(226, 218, 192))
        d.rectangle((6, 6, w - 6, h - 6), outline=(150, 120, 80), width=4)
        painted(d._image, (w * 0.5, h * 0.36), "ひまわり", font("gothic", 66), (200, 60, 50), 61, 0.01)
        painted(d._image, (w * 0.5, h * 0.74), "ようこ", font("gothic", 76), (40, 70, 170), 62, 0.01)
    base.sign("ho_mi_stake", draw, n, base=(226, 218, 192), seed=49, amount=1.0, w=w)


def cot_card():
    n = 128

    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(246, 236, 232))
        d.rectangle((4, 4, w - 4, h - 4), outline=(210, 120, 130), width=3)
        d.text((w / 2, 30), "ベビー", font=font("gothic", 26), fill=(200, 90, 100), anchor="mm")
        d.line((14, 62, w - 14, 62), fill=(150, 150, 150), width=2)
        d.line((14, 92, w - 14, 92), fill=(150, 150, 150), width=2)
    base.sign("ho_mi_card", draw, n, base=(246, 236, 232), seed=48, amount=0.5, w=n)


ALL = [crayon_picture, mural, aiueo, jikanwari, blackboard, photo_first, rug, toy, books, plush, deck, soil, stalk, moss, brick, rose,
       sand, greenpaint, vinyl, drape, room_signs, notice, garden_sign, stake, cot_card]


def main(names):
    for fn in ALL:
        if not names or fn.__name__ in names:
            fn()
    for k, items in (("ho_mi_art1", ("house", "fish", "flower")), ("ho_mi_art2", ("train", "person", "flower"))):
        if not names or "art" in names:
            art(k, 50 + len(k) + len(items[0]), items)
    print("done")


if __name__ == "__main__":
    main(sys.argv[1:])
