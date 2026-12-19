#!/usr/bin/env python3
# HOSPITAL 地下 1 階（地図 b1）の模様。リポジトリ直下で実行する
#   python3 crates/tools/textures/hospital_b1.py
# 設定は hospital_b1.materials.json、materials.json へは hospital_materials.py で足す
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import numpy as np  # noqa: E402
from PIL import Image, ImageDraw  # noqa: E402
import hospital as base  # noqa: E402

photo, size, gray, tint, mix, cover, blur, smooth, stains, save, detail = (
    base.photo, base.size, base.gray, base.tint, base.mix, base.cover, base.blur, base.smooth, base.stains, base.save, base.detail)
font, sign = base.font, base.sign
SOURCES = {}


# ---- カルテの保存箱: 黄ばんだ厚紙。角が擦れて染みがある ----
def cardboard():
    n = 256
    d = detail(photo("rough_linen"), n)
    img = tint(0.9 + 0.1 * d, [0.62, 0.49, 0.32])
    img = mix(img, img * np.array([0.6, 0.52, 0.4]), stains(n, seed=31) * 0.8)
    save("ho_b1_cardboard", img)
    SOURCES["ho_b1_cardboard"] = ["rough_linen", "concrete_wall_003"]


def box_label(name, lines, big=False, seed=0):
    # 箱の正面に貼った紙の札。厚紙の地に、白い紙と明朝の活字
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(158, 124, 82))
        d.rectangle((w * 0.04, h * 0.05, w * 0.96, h * 0.95), outline=(120, 92, 60), width=3)
        d.rectangle((w * 0.12, h * 0.14, w * 0.88, h * 0.86), fill=(228, 222, 204))
        d.rectangle((w * 0.12, h * 0.14, w * 0.88, h * 0.86), outline=(70, 70, 80), width=2)
        k = len(lines)
        for i, (t, px) in enumerate(lines):
            y = h * (0.14 + 0.72 * (i + 0.5) / k)
            d.text((w / 2, y), t, font=font("mincho", int(h * px)), fill=(34, 32, 40), anchor="mm")
    sign(name, draw, 256, base=(158, 124, 82), seed=seed, amount=0.5, w=400)


def labels():
    box_label("ho_b1_lbl_hayase", [("昭和40年4月", 0.2), ("産科　第1号", 0.2), ("早瀬", 0.24)], seed=1)
    box_label("ho_b1_lbl_a", [("昭和40年6月", 0.15), ("内科　第57号", 0.17), ("山田　ふじ", 0.17)], seed=2)
    box_label("ho_b1_lbl_b", [("昭和41年2月", 0.15), ("外科　第112号", 0.17), ("佐藤　一郎", 0.17)], seed=3)
    box_label("ho_b1_lbl_c", [("昭和43年9月", 0.15), ("小児科　第9号", 0.17), ("中村　健", 0.17)], seed=4)
    box_label("ho_b1_lbl_d", [("昭和45年11月", 0.15), ("整形外科　第31号", 0.15), ("木村　とく", 0.17)], seed=5)


# ---- 空き瓶に付けた供花の日付札 ----
def date_card(name, month, day, seed):
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(232, 226, 208))
        d.rectangle((6, 6, w - 6, h - 6), outline=(150, 70, 60), width=2)
        d.text((w / 2, h * 0.28), "平成12年", font=font("mincho", int(h * 0.2)), fill=(40, 38, 46), anchor="mm")
        d.text((w / 2, h * 0.7), f"{month}月{day}日", font=font("mincho", int(h * 0.22)), fill=(40, 38, 46), anchor="mm")
    sign(name, draw, 256, base=(232, 226, 208), seed=seed, amount=0.6, w=256)


def date_cards():
    for k, day in enumerate((27, 28, 29, 30)):
        date_card(f"ho_b1_date_{day}", 3, day, 40 + k)


# ---- 戸の上の室名札: 白い樹脂板に黒のゴシック。霊安室だけ縁を暗い緑に ----
PLATES = {
    "chart": ("カルテ書庫", None), "mortuary": ("霊安室", None), "autopsy": ("解剖室", None), "specimen": ("標本庫", None),
    "kitchen": ("給食厨房", None), "laundry": ("洗濯室", None), "food": ("食品庫", None), "linen": ("リネン庫", None),
    "dish": ("食器洗浄室", None), "serve": ("配膳室", "配膳専用"), "elec": ("電気室", "関係者以外立入禁止"),
    "store": ("倉庫", None), "ante": ("霊安室前室", None), "mech": ("機械室", "立入禁止"), "cssd": ("中央材料室", None),
    "steril": ("滅菌室", None), "lift": ("中材リフト", "手術部直通"), "kizai": ("器材庫", None),
}


def plates():
    for key, (text, sub) in PLATES.items():
        def draw(d, w, h, text=text, sub=sub, key=key):
            frame = (46, 70, 60) if key in ("mortuary", "ante") else (60, 64, 70)
            d.rectangle((0, 0, w, h), fill=frame)
            d.rectangle((10, 10, w - 10, h - 10), fill=(234, 232, 224))
            px = int(h * (0.46 if len(text) <= 3 else 0.4 if len(text) == 4 else 0.32 if len(text) == 5 else 0.28))
            if sub:
                px = int(px * 0.85)
            d.text((w / 2, h * (0.5 if not sub else 0.38)), text, font=font("gothic", px), fill=(28, 28, 32), anchor="mm")
            if sub:
                d.text((w / 2, h * 0.76), sub, font=font("gothic", int(h * 0.17)), fill=(150, 40, 36), anchor="mm")
        sign(f"ho_b1_plate_{key}", draw, 256, base=(234, 232, 224), seed=len(text), amount=0.6, w=512)


# ---- 空堀の壁の出口札 ----
def hearse_sign():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(34, 56, 48))
        d.rectangle((10, 10, w - 10, h - 10), outline=(226, 224, 214), width=4)
        d.text((w / 2, h * 0.5), "霊柩車　出入口", font=font("black", int(h * 0.36)), fill=(232, 230, 220), anchor="mm")
    sign("ho_b1_hearse", draw, 256, base=(34, 56, 48), seed=7, amount=0.6, w=768)


def food_in():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(34, 56, 48))
        d.rectangle((10, 10, w - 10, h - 10), outline=(226, 224, 214), width=4)
        d.text((w / 2, h * 0.5), "食品搬入口", font=font("black", int(h * 0.36)), fill=(232, 230, 220), anchor="mm")
    sign("ho_b1_foodin", draw, 256, base=(34, 56, 48), seed=8, amount=0.6, w=768)


def directions():
    def make(name, text, right):
        def draw(d, w, h):
            d.rectangle((0, 0, w, h), fill=(236, 234, 226))
            d.rectangle((6, 6, w - 6, h - 6), outline=(40, 70, 60), width=5)
            t = text + "　→" if right else "←　" + text
            d.text((w / 2, h * 0.5), t, font=font("gothic", int(h * 0.34)), fill=(30, 30, 36), anchor="mm")
        sign(name, draw, 256, base=(236, 234, 226), seed=len(text), amount=0.7, w=768)
    make("ho_b1_dir_e", "給食厨房　配膳室", True)
    make("ho_b1_dir_w", "霊安室　解剖室　標本庫", False)


def danger():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(224, 196, 56))
        for k in range(-h, w, 44):
            d.polygon([(k, 0), (k + 22, 0), (k + 22 - h, h), (k - h, h)], fill=(30, 30, 30))
        d.rectangle((w * 0.12, h * 0.2, w * 0.88, h * 0.8), fill=(236, 230, 210))
        d.text((w / 2, h * 0.38), "高圧危険", font=font("black", int(h * 0.26)), fill=(176, 36, 32), anchor="mm")
        d.text((w / 2, h * 0.66), "電気主任技術者", font=font("gothic", int(h * 0.12)), fill=(30, 30, 34), anchor="mm")
    sign("ho_b1_danger", draw, 256, base=(224, 196, 56), seed=9, amount=0.5, w=384)


# ---- 厨房の献立表（閉院の週） ----
def menu():
    rows = [("3/29（水）", "朝　ごはん　みそ汁　焼きのり　納豆"), ("", "昼　カレーライス　サラダ　牛乳"), ("", "夕　焼き魚　ひじき煮　すまし汁"),
            ("3/30（木）", "朝　パン　スクランブルエッグ　牛乳"), ("", "昼　うどん　かき揚げ　煮豆"), ("", "夕　ごはん　鶏の照り焼き　みそ汁"),
            ("3/31（金）", "朝　ごはん　みそ汁　梅干し"), ("", "昼・夕　配食なし（転院）")]

    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(236, 232, 218))
        d.rectangle((8, 8, w - 8, h - 8), outline=(40, 70, 56), width=4)
        d.text((w / 2, h * 0.075), "献　立　表", font=font("mincho", int(h * 0.075)), fill=(30, 30, 40), anchor="mm")
        d.text((w * 0.9, h * 0.075), "給食課", font=font("gothic", int(h * 0.035)), fill=(80, 80, 90), anchor="rm")
        for i, (day, text) in enumerate(rows):
            y = h * (0.17 + i * 0.105)
            if day:
                d.line((w * 0.06, y - h * 0.045, w * 0.94, y - h * 0.045), fill=(60, 80, 100), width=2)
                d.text((w * 0.08, y), day, font=font("gothic", int(h * 0.04)), fill=(30, 50, 90), anchor="lm")
            d.text((w * 0.27, y), text, font=font("mincho", int(h * 0.036)), fill=(30, 30, 40), anchor="lm")
    sign("ho_b1_menu", draw, 512, base=(236, 232, 218), seed=11, amount=0.8, w=512)


# ---- 配管の塗り分け: 黄（ガス）、緑（水）、白い保温巻き（蒸気、湯） ----
def pipe(name, color, seed, rust=0.35, white=False):
    n = 256
    r = size(photo("rusty_metal_02"), n)
    g = gray(r)
    paint = tint(0.9 + 0.1 * g / g.mean(), color)
    rs = cover(blur(np.abs(r[..., 0] - r[..., 2]), 1.0), rust * 0.25)
    img = mix(paint, r * np.array([1.0, 0.8, 0.6]), rs)
    img = mix(img, img * np.array([0.6, 0.55, 0.45]), stains(n, seed=seed) * 0.6)
    save(name, img)
    SOURCES[name] = ["rusty_metal_02", "concrete_wall_003"]


def pipes():
    pipe("ho_b1_pipe_y", [0.86, 0.7, 0.22], 51)
    pipe("ho_b1_pipe_g", [0.3, 0.5, 0.36], 52)
    pipe("ho_b1_pipe_w", [0.8, 0.78, 0.7], 53, rust=0.1)


# ---- 水が染みて黒ずんだ壁と、白華（エフロレッセンス）。端を壁になじませて貼る ----
def damp():
    n = 1024
    a = size(photo("concrete_wall_003"), n)
    s = stains(n, seed=61)
    cream = mix(a * np.array([1.02, 1.0, 0.9]), a * np.array([0.42, 0.4, 0.33]), s * 0.95)
    img = mix(cream, np.array([0.86, 0.85, 0.8], np.float32), smooth(blur(stains(n, seed=62), 2), 0.7, 0.85) * 0.5)
    save("ho_b1_damp", img)
    SOURCES["ho_b1_damp"] = ["concrete_wall_003"]


# ---- 空堀の向かいの壁: 白いモルタル塗り。窓へ光を返す。雨だれの黒ずみ ----
def pitwall():
    n = 512
    a = size(photo("concrete_wall_003"), n)
    g = gray(a) / gray(a).mean()
    img = tint(0.9 + 0.1 * g, [0.88, 0.87, 0.8])
    streak = blur(np.tile(rng_streak(n), (n, 1)), 3)
    img = mix(img, img * np.array([0.62, 0.6, 0.52]), np.clip(stains(n, seed=81) * 0.5 + streak * 0.5, 0, 1) * 0.7)
    save("ho_b1_pitwall", img)
    SOURCES["ho_b1_pitwall"] = ["concrete_wall_003"]


def rng_streak(n):
    g = np.random.default_rng(5)
    v = g.random((1, n)).astype(np.float32)
    return (v > 0.86).astype(np.float32) * 0.9


# ---- 床の排水溝の鉄格子と、洗濯機の黒ずんだ白 ----
def grate():
    n = 256
    img = np.full((n, n, 3), 0.16, np.float32)
    for a in range(0, n, 32):
        img[a:a + 20, :] = 0.46
    r = size(photo("rusty_metal_02"), n)
    img = mix(img, r * 0.7, 0.4)
    save("ho_b1_grate", img)
    SOURCES["ho_b1_grate"] = ["rusty_metal_02"]


# ---- 麻袋（米や小麦粉の袋） ----
def sack():
    n = 256
    d = detail(photo("hessian_230") if False else photo("rough_linen"), n)
    img = tint(0.85 + 0.15 * d, [0.7, 0.6, 0.42])
    img = mix(img, img * np.array([0.7, 0.62, 0.5]), stains(n, seed=71) * 0.7)
    save("ho_b1_sack", img)
    SOURCES["ho_b1_sack"] = ["rough_linen", "concrete_wall_003"]


def main():
    sack()
    cardboard()
    labels()
    date_cards()
    plates()
    hearse_sign()
    food_in()
    directions()
    danger()
    menu()
    pipes()
    damp()
    pitwall()
    grate()


if __name__ == "__main__":
    main()
