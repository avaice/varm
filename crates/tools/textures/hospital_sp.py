#!/usr/bin/env python3
# HOSPITAL 病棟の付帯室（詰所、便所、浴室、処置室、談話室など）の模様。リポジトリ直下で実行する
#   python3 crates/tools/textures/hospital_sp.py && python3 crates/tools/textures/hospital_materials.py
import json
import math
import os
import sys

import numpy as np
from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import hospital as base  # noqa: E402
from hospital import photo, size, gray, detail, tint, mix, smooth, stains, save, font, painted, aged  # noqa: E402

MATERIALS = {}


def sign(name, draw, n=512, w=None, seed=0, amount=0.7, out=None):
    # base.sign と同じ。大きく描いて、out（2 の累乗）に縮めて保存する
    w = w or n
    img = Image.new("RGB", (w, n), (236, 234, 226))
    draw(ImageDraw.Draw(img), w, n)
    out = out or n
    save(name, aged(img.resize((out, out), Image.LANCZOS), seed, amount))


def reg(name, **kw):
    MATERIALS[name] = kw


def tex(name, **kw):
    reg(name, **kw)


# ---- 浴槽と浴室のタイル: 100 mm 角の水色の施釉タイル ----
def tile_blue():
    n, k = 512, 10
    px = n // k
    g = detail(photo("dirty_tiles"), n)
    g2 = np.random.default_rng(71)
    img = np.zeros((n, n, 3), np.float32)
    for i in range(k):
        for j in range(k):
            img[i * px:(i + 1) * px, j * px:(j + 1) * px] = np.array([0.45, 0.66, 0.74]) * (0.93 + 0.1 * g2.random())
    img *= (0.92 + 0.08 * g)[..., None]
    line = np.ones((n, n), np.float32)
    for a in range(0, n, px):
        line[a:a + 3, :] = 0.55
        line[:, a:a + 3] = 0.55
    img *= line[..., None]
    img = mix(img, img * np.array([0.6, 0.55, 0.4]), stains(n, seed=31) * 0.8)
    save("ho_sp_tile_blue", img)
    tex("ho_sp_tile_blue", size=512, meters=1.0, bump=0.6)


# ---- 長椅子のビニールレザー: 濃い緑。裂け目と黒ずみ ----
def sofa():
    n = 256
    d = detail(photo("leather_white"), n)
    img = tint(d ** 1.2, [0.26, 0.38, 0.30])
    img = mix(img, img * np.array([0.6, 0.55, 0.45]), stains(n, seed=33) * 0.9)
    save("ho_sp_sofa", img)
    tex("ho_sp_sofa", size=256, meters=1.0, bump=0.6)


# ---- シーツ、白衣のリネン: 洗いざらしの白（黄ばみ） ----
def sheet():
    n = 256
    d = detail(photo("rough_linen"), n)
    img = tint(d, [0.86, 0.84, 0.76])
    img = mix(img, img * np.array([0.78, 0.68, 0.48]), stains(n, seed=34) * 0.8)
    save("ho_sp_sheet", img)
    tex("ho_sp_sheet", size=256, meters=0.8, bump=0.5)


# ---- 畳: 古びて日に焼けた琉球風でない普通の畳 ----
def tatami():
    n = 512
    p = size(photo("tatami_mat"), n)
    img = p * np.array([1.0, 0.98, 0.84])
    img = mix(img, img * np.array([0.6, 0.55, 0.42]), stains(n, seed=35) * 0.7)
    save("ho_sp_tatami", img)
    tex("ho_sp_tatami", size=512, meters=1.82, bump=0.8)


# ---- 板に書き込む札など（1 面に 1 枚） ----
def paper_base(d, w, h, color=(236, 234, 224)):
    d.rectangle((0, 0, w, h), fill=color)


def plate(key, text, color=(30, 70, 56), pic=None):
    # 廊下側の壁の、入口の脇の札。白いアクリル板に彫って塗った文字
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(60, 80, 70))
        d.rectangle((6, 6, w - 6, h - 6), fill=(238, 236, 226))
        x0 = 0
        if pic:
            c = {"m": (46, 80, 150), "f": (176, 50, 60)}[pic]
            d.rectangle((16, 16, h - 16, h - 16), fill=c)
            d.text((h / 2, h / 2), "男" if pic == "m" else "女", font=font("black", int(h * 0.5)), fill=(240, 240, 236), anchor="mm")
            x0 = h - 10
        px = int(h * 0.56)
        while font("engrave", px).getlength(text) > (w - x0 - 40):
            px -= 2
        d.text(((w + x0) / 2, h * 0.52), text, font=font("engrave", px), fill=color, anchor="mm")
    sign(f"ho_sp_plate_{key}", draw, 256, w=768, seed=sum(map(ord, key)) % 9, amount=0.55)
    tex(f"ho_sp_plate_{key}", size=256, bump=0.15)


PLATES = [
    ("wc_m", "男子便所", "m"), ("wc_f", "女子便所", "f"), ("bath", "浴　室", None), ("linen", "リネン室", None),
    ("treat", "処置室", None), ("station", "看護婦詰所", None), ("serve", "配膳室", None), ("dirty", "汚物処理室", None),
    ("doctor", "医師室", None), ("rest", "休憩室", None), ("lounge", "談話室", None), ("visit", "面会室", None),
    ("cast", "ギプス室", None), ("recov", "回復室", None), ("pre", "手術部前室", None), ("store", "器材庫", None),
    ("anes", "麻酔科", None),
]


# ---- 勤務表（平成12年3月）。2 階外科病棟。主任 早瀬 ----
WARDS = {2: "外科・整形外科", 3: "小児科", 4: "産婦人科", 5: "内科", 6: "内科・特別室"}
STAFF = {
    2: [("婦長", "岩下"), ("主任", "早瀬"), ("副主任", "三浦"), ("", "石井"), ("", "森田"), ("", "田代"), ("", "佐伯"),
        ("", "岡部"), ("", "小山"), ("", "西田"), ("", "川口"), ("准", "吉田"), ("准", "山下")],
    3: [("婦長", "江口"), ("主任", "松岡"), ("", "内田"), ("", "柴田"), ("", "野村"), ("", "菅原"), ("", "秋山"),
        ("", "大塚"), ("", "宮下"), ("准", "平井"), ("准", "遠藤")],
    4: [("婦長", "児玉"), ("主任", "北村"), ("", "浅井"), ("", "島田"), ("", "高木"), ("", "福原"), ("", "原田"),
        ("", "上野"), ("", "坂本"), ("", "久保"), ("助産婦", "矢野"), ("助産婦", "古川")],
    5: [("婦長", "梶原"), ("主任", "榊原"), ("", "今井"), ("", "堤"), ("", "安藤"), ("", "谷口"), ("", "武田"),
        ("", "杉本"), ("", "根岸"), ("准", "水野"), ("准", "戸田")],
    6: [("婦長", "長谷"), ("主任", "梅田"), ("", "近藤"), ("", "石川"), ("", "新井"), ("", "青木"), ("", "平野"),
        ("", "中島"), ("准", "桜井"), ("准", "橋本")],
}


def roster(fl=2):
    names = STAFF[fl]
    W, H = 1280, 1024

    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(240, 238, 226))
        d.rectangle((14, 14, w - 14, h - 14), outline=(90, 100, 120), width=3)
        d.text((w / 2, 62), "平成12年3月　勤　務　表", font=font("mincho", 46), fill=(30, 30, 50), anchor="mm")
        d.text((w - 40, 62), f"{fl}階病棟（{WARDS[fl]}）", font=font("gothic", 22), fill=(60, 60, 70), anchor="rm")
        x0, y0 = 40, 118
        nc, cw = 31, 29
        nw = 170
        rh = 45
        d.rectangle((x0, y0, x0 + nw, y0 + rh * 2), outline=(70, 70, 80), width=2)
        d.text((x0 + nw / 2, y0 + rh), "氏　名", font=font("gothic", 24), fill=(30, 30, 40), anchor="mm")
        wk = "水木金土日月火"
        for c in range(nc):
            x = x0 + nw + c * cw
            sat, sun = wk[c % 7] == "土", wk[c % 7] == "日"
            col = (190, 40, 30) if sun else ((40, 70, 170) if sat else (30, 30, 40))
            d.rectangle((x, y0, x + cw, y0 + rh * 2), outline=(70, 70, 80), width=1, fill=(228, 222, 210) if sun or sat else None)
            d.text((x + cw / 2, y0 + rh * 0.5), str(c + 1), font=font("gothic", 20), fill=col, anchor="mm")
            d.text((x + cw / 2, y0 + rh * 1.5), wk[c % 7], font=font("gothic", 20), fill=col, anchor="mm")
        g = np.random.default_rng(2000)
        base_pat = ["日", "日", "日", "日", "休", "休", "準", "準", "準", "休", "休", "深", "深", "深", "明", "休", "休"]
        rows = len(names)
        for r, (role, name) in enumerate(names):
            y = y0 + rh * 2 + r * rh
            hl = name == "早瀬"
            d.rectangle((x0, y, x0 + nw + nc * cw, y + rh), outline=(70, 70, 80), width=1, fill=(250, 240, 200) if hl else None)
            if role:
                d.text((x0 + 10, y + rh / 2), role, font=font("gothic", 18), fill=(70, 70, 80), anchor="lm")
            d.text((x0 + nw - 12, y + rh / 2), name, font=font("mincho", 28), fill=(20, 20, 30), anchor="rm")
            off = int(g.integers(0, len(base_pat)))
            for c in range(nc):
                x = x0 + nw + c * cw
                s = base_pat[(c + off) % len(base_pat)]
                if name == "早瀬" and c >= 28:
                    s = "日"
                col = {"日": (30, 30, 40), "準": (30, 60, 150), "深": (20, 20, 100), "明": (110, 110, 110), "休": (190, 40, 30)}[s]
                d.text((x + cw / 2, y + rh / 2), s, font=font("gothic", 22), fill=col, anchor="mm")
        yb = y0 + rh * 2 + rows * rh + 24
        d.text((x0, yb), "日＝日勤　準＝準夜　深＝深夜　明＝明け　休＝公休", font=font("gothic", 22), fill=(60, 60, 70))
        d.text((x0, yb + 40), "3/30（木）18:00　講堂にて送別会", font=font("mincho", 26), fill=(30, 30, 50))
        d.text((x0, yb + 80), "3/31（金）全員 7:30 集合　患者さんの転院・移送", font=font("mincho", 26), fill=(150, 30, 30))
        # 3/31 の欄から先に何も書かれていない。末日の列に斜線
    nm = "ho_sp_roster" if fl == 2 else f"ho_sp_roster_{fl}"
    sign(nm, draw, 1024, w=1280, seed=41 + fl, amount=0.7, out=1024 if fl == 2 else 512)
    tex(nm, size=1024 if fl == 2 else 512, bump=0.1)


# ---- ナースコールの受信盤（1970年代の電球式の呼出表示器） ----
def nursecall(fl=2):
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(150, 156, 148))
        d.rectangle((10, 10, w - 10, h - 10), outline=(100, 106, 100), width=4)
        d.text((w / 2, 40), "呼 出 表 示 器", font=font("gothic", 30), fill=(40, 44, 40), anchor="mm")
        labels = [str(fl * 100 + k) for k in range(1, 9)] + ["便所", "浴室", "処置", "ＥＶ"]
        for i, t in enumerate(labels):
            cx, cy = 60 + (i % 4) * ((w - 120) / 3.0), 130 + (i // 4) * 120
            d.rounded_rectangle((cx - 48, cy - 38, cx + 48, cy + 38), radius=8, fill=(206, 196, 150) if i % 5 else (150, 120, 80), outline=(70, 74, 70), width=3)
            d.text((cx, cy), t, font=font("gothic", 30 if len(t) == 3 else 24), fill=(60, 56, 44), anchor="mm")
        d.rectangle((40, h - 108, w * 0.55, h - 50), fill=(60, 62, 60))
        for k in range(6):
            d.line((50, h - 100 + k * 9, w * 0.55 - 10, h - 100 + k * 9), fill=(110, 112, 108), width=2)
        for k, t in enumerate(("応答", "復旧")):
            cx = w * 0.7 + k * 100
            d.ellipse((cx - 26, h - 100, cx + 26, h - 48), fill=(180, 60, 50) if k == 0 else (60, 60, 60), outline=(40, 40, 40), width=3)
            d.text((cx, h - 30), t, font=font("gothic", 18), fill=(40, 44, 40), anchor="mm")
    nm = "ho_sp_nursecall" if fl == 2 else f"ho_sp_nursecall_{fl}"
    sign(nm, draw, 512, w=640, seed=42 + fl, amount=0.5, out=256)
    tex(nm, size=256, bump=0.3)


# ---- 病床表（入院患者の名札板） ----
def board():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(86, 100, 84))
        d.rectangle((10, 10, w - 10, h - 10), outline=(210, 206, 190), width=6)
        d.text((w / 2, 52), "2 階 病 棟　入 院 患 者", font=font("mincho", 36), fill=(236, 232, 214), anchor="mm")
        g = np.random.default_rng(12)
        for i in range(8):
            y = 100 + i * 100
            d.text((46, y + 40), f"20{i + 1}", font=font("gothic", 30), fill=(236, 232, 214), anchor="lm")
            for k in range(6):
                x = 150 + k * 140
                d.rectangle((x, y + 8, x + 126, y + 76), fill=(30, 40, 30))
                if g.random() < 0.18:
                    d.rectangle((x + 4, y + 12, x + 122, y + 72), fill=(236, 232, 218))
                    d.text((x + 63, y + 42), ["転院", "転院済", "退院"][int(g.integers(0, 3))], font=font("mincho", 28), fill=(40, 40, 60), anchor="mm")
    sign("ho_sp_board", draw, 1024, w=1024, seed=43, amount=0.6, out=512)
    tex("ho_sp_board", size=512, bump=0.2)


# ---- 薬品棚（ガラス戸。中に薬瓶） ----
def bottles(d, x0, y0, x1, y1, g, kinds):
    x = x0 + 8
    while x < x1 - 30:
        k = kinds[int(g.integers(0, len(kinds)))]
        bw, bh = int(g.integers(26, 44)), int(g.integers(50, 86))
        if k == "brown":
            col = (110, 60, 28)
        elif k == "white":
            col = (216, 214, 204)
        elif k == "clear":
            col = (170, 190, 188)
        else:
            col = (60, 70, 120)
        d.rectangle((x, y1 - bh, x + bw, y1), fill=col)
        d.rectangle((x + bw * 0.3, y1 - bh - 12, x + bw * 0.7, y1 - bh), fill=(70, 70, 66))
        d.rectangle((x + 3, y1 - bh * 0.7, x + bw - 3, y1 - bh * 0.3), fill=(230, 226, 210))
        for t in range(2):
            ly = y1 - bh * 0.62 + t * 10
            d.line((x + 6, ly, x + bw - 6, ly), fill=(90, 90, 100), width=1)
        x += bw + int(g.integers(6, 20))


def medcab():
    W, H = 700, 1000

    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(206, 208, 200))
        g = np.random.default_rng(5)
        for half in (0, 1):
            x0 = 24 + half * (w / 2 - 12)
            x1 = w / 2 - 12 + half * (w / 2 - 12) if half == 0 else w - 24
            d.rectangle((x0, 24, x1, h - 24), fill=(60, 66, 62))
            d.rectangle((x0 + 12, 36, x1 - 12, h - 36), fill=(132, 140, 134))
            for s in range(5):
                y = 36 + (s + 1) * (h - 72) / 5
                bottles(d, x0 + 12, y - 160, x1 - 12, y, g, ["brown", "white", "clear", "blue"])
                d.rectangle((x0 + 12, y, x1 - 12, y + 10), fill=(170, 172, 164))
            d.rectangle((x1 - 40, h / 2 - 50, x1 - 24, h / 2 + 50), fill=(80, 80, 76))
        # ガラスの映り込みと割れ
        d.polygon([(60, 24), (170, 24), (60, 400)], fill=(190, 196, 190))
        d.line((w * 0.22, h * 0.35, w * 0.3, h * 0.5), fill=(235, 235, 230), width=2)
        d.line((w * 0.3, h * 0.5, w * 0.27, h * 0.62), fill=(235, 235, 230), width=2)
        d.text((w / 2, h - 12), "薬 品", font=font("gothic", 18), fill=(70, 70, 70), anchor="mb")
    sign("ho_sp_medcab", draw, 1024, w=720, seed=44, amount=0.5, out=512)
    tex("ho_sp_medcab", size=512, bump=0.2)


def glasscab():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(214, 216, 210))
        g = np.random.default_rng(8)
        d.rectangle((26, 26, w - 26, h - 26), fill=(120, 128, 124))
        for s in range(4):
            y = 26 + (s + 1) * (h - 52) / 4
            x = 40
            while x < w - 80:
                k = int(g.integers(0, 3))
                if k == 0:
                    d.ellipse((x, y - 36, x + 90, y - 4), fill=(190, 192, 186), outline=(110, 110, 106), width=2)   # 膿盆
                elif k == 1:
                    d.rectangle((x, y - 56, x + 70, y - 4), fill=(180, 184, 180), outline=(100, 100, 100), width=2)
                    d.line((x + 10, y - 40, x + 60, y - 40), fill=(100, 100, 100), width=3)
                else:
                    for t in range(4):
                        d.line((x + t * 12, y - 80, x + t * 12 + 8, y - 6), fill=(200, 202, 198), width=4)
                x += 110
            d.rectangle((26, y, w - 26, y + 10), fill=(176, 178, 172))
        d.line((w / 2, 26, w / 2, h - 26), fill=(80, 82, 78), width=6)
        d.polygon([(40, 26), (120, 26), (40, 250)], fill=(190, 196, 190))
        for cx in (w / 2 - 28, w / 2 + 28):
            d.rectangle((cx - 5, h / 2 - 40, cx + 5, h / 2 + 40), fill=(70, 70, 66))
    sign("ho_sp_glasscab", draw, 1024, w=800, seed=45, amount=0.5, out=512)
    tex("ho_sp_glasscab", size=512, bump=0.2)


# ---- カルテ棚の背表紙 ----
def karte():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(40, 40, 40))
        g = np.random.default_rng(14)
        cols = [(120, 30, 30), (36, 60, 110), (40, 90, 60), (90, 70, 40), (60, 60, 60), (150, 120, 50)]
        x = 4
        k = 0
        while x < w - 20:
            bw = int(g.integers(26, 44))
            c = cols[int(g.integers(0, len(cols)))]
            top = int(g.integers(0, 14)) if g.random() < 0.15 else 0
            d.rectangle((x, 8 + top, x + bw, h - 4), fill=c, outline=(20, 20, 20), width=1)
            d.rectangle((x + 5, 40 + top, x + bw - 5, 110 + top), fill=(232, 228, 212))
            d.text((x + bw / 2, 76 + top), str(2 * 1000 + int(g.integers(100, 999)))[-3:], font=font("gothic", 15), fill=(40, 40, 60), anchor="mm")
            x += bw + 2
            k += 1
    sign("ho_sp_karte", draw, 256, w=1024, seed=46, amount=0.5)
    tex("ho_sp_karte", size=256, bump=0.5)


# ---- 缶ジュースの自動販売機（冷たい）。銘柄は出さない ----
def vending():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(178, 190, 196))
        d.rectangle((14, 14, w - 14, 150), fill=(60, 100, 150))
        d.text((w / 2, 60), "つめたい", font=font("black", 44), fill=(240, 240, 236), anchor="mm")
        d.text((w / 2, 112), "ジュース・お茶・コーヒー", font=font("gothic", 22), fill=(230, 232, 236), anchor="mm")
        g = np.random.default_rng(15)
        cols = [(180, 40, 40), (230, 200, 60), (50, 120, 70), (200, 130, 40), (60, 90, 150), (90, 60, 40)]
        for r in range(6):
            y = 180 + r * 100
            d.rectangle((24, y - 6, w - 120, y + 84), fill=(30, 34, 36))
            for c in range(5):
                if g.random() < 0.15:
                    continue
                col = cols[int(g.integers(0, len(cols)))]
                d.rectangle((34 + c * 54, y + 2, 34 + c * 54 + 44, y + 74), fill=col)
                d.rectangle((34 + c * 54, y + 20, 34 + c * 54 + 44, y + 44), fill=(236, 232, 220))
            d.rectangle((w - 100, y + 6, w - 30, y + 36), fill=(236, 232, 214))
            d.text((w - 65, y + 21), "￥120" if r < 4 else "￥100", font=font("gothic", 18), fill=(30, 30, 30), anchor="mm")
            d.ellipse((w - 80, y + 46, w - 50, y + 76), fill=(200, 60, 50), outline=(90, 30, 30), width=2)
        d.rectangle((24, h - 190, w - 24, h - 40), fill=(40, 44, 46))
        d.rectangle((w - 100, h - 170, w - 40, h - 140), fill=(20, 20, 20))
        d.text((w - 70, h - 120), "￥100 ￥10", font=font("gothic", 14), fill=(220, 220, 220), anchor="mm")
        d.rectangle((60, h - 180, w - 140, h - 60), fill=(20, 22, 24))
        d.rectangle((40, h - 36, w - 40, h - 14), fill=(130, 136, 140))
        d.rectangle((w * 0.3, h * 0.45, w * 0.7, h * 0.5), fill=(240, 236, 220))
        d.text((w / 2, h * 0.475), "故障中", font=font("gothic", 24), fill=(180, 30, 30), anchor="mm")
    sign("ho_sp_vending", draw, 1024, w=520, seed=47, amount=0.6, out=512)
    tex("ho_sp_vending", size=512, bump=0.3)


# ---- 緑の公衆電話 ----
def phone():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(70, 120, 90))
        d.rectangle((20, 20, w - 20, 110), fill=(30, 50, 40))
        d.rectangle((30, 120, w - 30, 190), fill=(220, 214, 190))
        for k, t in enumerate("123456789*0#"):
            x, y = 40 + (k % 3) * 56, 220 + (k // 3) * 46
            d.rounded_rectangle((x, y, x + 46, y + 38), radius=5, fill=(210, 206, 196))
            d.text((x + 23, y + 19), t, font=font("gothic", 22), fill=(30, 30, 30), anchor="mm")
        d.rectangle((w - 70, 120, w - 36, 160), fill=(30, 30, 30))
        d.text((w / 2, 66), "公衆電話", font=font("gothic", 26), fill=(230, 230, 220), anchor="mm")
        d.text((w / 2, 155), "10円 100円", font=font("gothic", 18), fill=(50, 50, 50), anchor="mm")
    sign("ho_sp_phone", draw, 512, w=256, seed=48, amount=0.5, out=256)
    tex("ho_sp_phone", size=256, bump=0.3)


# ---- 掲示 ----
def notice_visit():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(240, 238, 228))
        d.rectangle((16, 16, w - 16, h - 16), outline=(150, 40, 40), width=6)
        d.text((w / 2, 100), "面 会 の お 願 い", font=font("mincho", 60), fill=(150, 30, 30), anchor="mm")
        lines = ["面会時間　午後1時～午後8時", "一度に　2名様まで", "小学生以下のお子さまは", "病室にお入りになれません", "", "お見舞いの生花は　ご遠慮ください", "", "蒼野市立病院"]
        for i, t in enumerate(lines):
            d.text((w / 2, 200 + i * 62), t, font=font("mincho", 36), fill=(30, 30, 40), anchor="mm")
    sign("ho_sp_notice_visit", draw, 1024, w=800, seed=49, amount=0.7, out=512)
    tex("ho_sp_notice_visit", size=512, bump=0.1)


def notice_wc():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(240, 238, 228))
        d.text((w / 2, 70), "お願い", font=font("mincho", 56), fill=(40, 60, 120), anchor="mm")
        for i, t in enumerate(["トイレットペーパー以外の", "ものは　流さないでください", "", "使用後は　きれいに", "お使いください", "", "2階病棟看護婦詰所"]):
            d.text((w / 2, 150 + i * 56), t, font=font("mincho", 32), fill=(30, 30, 40), anchor="mm")
    sign("ho_sp_notice_wc", draw, 512, w=400, seed=50, amount=0.9)
    tex("ho_sp_notice_wc", size=512, bump=0.1)


def notice_cast():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(240, 238, 228))
        d.rectangle((14, 14, w - 14, 100), fill=(190, 150, 40))
        d.text((w / 2, 58), "ギプス室", font=font("black", 50), fill=(30, 30, 30), anchor="mm")
        for i, t in enumerate(["石膏の　流し捨て禁止", "（必ず沈殿槽へ）", "", "ギプスカッター使用後は", "刃を　拭いてください", "", "整形外科"]):
            d.text((w / 2, 150 + i * 56), t, font=font("mincho", 32), fill=(30, 30, 40), anchor="mm")
    sign("ho_sp_notice_cast", draw, 512, w=400, seed=51, amount=0.8)
    tex("ho_sp_notice_cast", size=512, bump=0.1)


def notice_or():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(236, 232, 220))
        d.rectangle((14, 14, w - 14, h - 14), outline=(40, 70, 110), width=6)
        d.text((w / 2, 110), "手 術 部", font=font("black", 90), fill=(40, 70, 110), anchor="mm")
        d.text((w / 2, 220), "関係者以外　立入禁止", font=font("gothic", 44), fill=(170, 30, 30), anchor="mm")
        d.text((w / 2, 300), "履物を　替えてください", font=font("mincho", 38), fill=(30, 30, 40), anchor="mm")
    sign("ho_sp_notice_or", draw, 512, w=768, seed=52, amount=0.6)
    tex("ho_sp_notice_or", size=512, bump=0.1)


# ---- 手術中の表示灯（消えている） ----
def or_lamp():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(50, 50, 50))
        d.rectangle((10, 10, w - 10, h - 10), fill=(104, 36, 30))
        d.text((w / 2, h / 2), "手術中", font=font("black", int(h * 0.55)), fill=(160, 110, 100), anchor="mm")
    sign("ho_sp_orlamp", draw, 256, w=768, seed=53, amount=0.5)
    tex("ho_sp_orlamp", size=256, bump=0.2)


def main():
    tile_blue()
    sofa()
    sheet()
    tatami()
    for key, text, pic in PLATES:
        plate(key, text, pic=pic)
    for fl in range(2, 7):
        roster(fl)
        nursecall(fl)
    board()
    medcab()
    glasscab()
    karte()
    vending()
    phone()
    notice_visit()
    notice_wc()
    notice_cast()
    notice_or()
    or_lamp()
    with open(os.path.join(HERE, "hospital_sp.materials.json"), "w") as f:
        json.dump(MATERIALS, f, ensure_ascii=False, indent=1)
    print(len(MATERIALS), "materials")


if __name__ == "__main__":
    main()
