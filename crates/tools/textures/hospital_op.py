#!/usr/bin/env python3
# HOSPITAL の外来棟・中央診療棟・伝染病棟・敷地の模様（ho_op_*.png）。リポジトリ直下で実行する
#   python3 crates/tools/textures/hospital_op.py [名前の前方一致...]
# 設定は hospital_op.materials.json。入れるには python3 crates/tools/textures/hospital_materials.py
import os
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import hospital as base  # noqa: E402

g_rng = np.random.default_rng(2000)
font = base.font
N = 1024


# ---------- 共通 ----------
def to_arr(img):
    return np.asarray(img.convert("RGB"), dtype=np.float32) / 255.0


def wide_weather(a, seed, amount=0.6, color=(0.74, 0.64, 0.44), grain=0.06):
    # 縦横比のある絵（h, w, 3）に、染みと粒を重ねる。染みは元の縦横比のまま取る
    h, w = a.shape[:2]
    s = base.stains(1024, seed=seed)
    if w >= h:
        ch, cw = max(8, int(1024 * h / w)), 1024
    else:
        ch, cw = 1024, max(8, int(1024 * w / h))
    s = s[:ch, :cw]
    s = np.asarray(Image.fromarray((s * 255).astype(np.uint8)).resize((w, h), Image.BICUBIC), np.float32) / 255.0
    a = base.mix(a, a * np.array(color, np.float32), s * amount)
    d = base.detail(base.photo("worn_cracked_plaster"), 1024)[:ch, :cw]
    d = np.asarray(Image.fromarray((d * 128).clip(0, 255).astype(np.uint8)).resize((w, h), Image.BICUBIC), np.float32) / 128.0
    return a * (1 - grain + grain * d)[..., None]


def put(name, a, n=N):
    # 正方形に引き伸ばして保存（面 1 つに 1 枚貼るので、貼る面の縦横比で戻る）
    im = Image.fromarray((np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8))
    if im.size != (n, n):
        im = im.resize((n, n), Image.LANCZOS)
    im.save(os.path.join(base.HERE, f"{name}.png"), optimize=True)
    print(name)


def canvas(w, h, color):
    return Image.new("RGB", (w, h), color)


def text_fit(d, xy, s, kind, size, fill, maxw, anchor="mm"):
    px = size
    while px > 8:
        f = font(kind, px)
        if d.textlength(s, font=f) <= maxw:
            break
        px -= 2
    d.text(xy, s, font=font(kind, px), fill=fill, anchor=anchor)
    return px


def vtext(d, x, y, s, kind, px, fill, gap=1.05):
    # 縦書き（1 字ずつ下へ）
    f = font(kind, px)
    for k, c in enumerate(s):
        d.text((x, y + k * px * gap), c, font=f, fill=fill, anchor="mm")


# ---------- 横断幕: 3 枚の布に分けて貼る ----------
BANNER = [("35年間ありがとう", 5.2), ("ございました", 3.9), ("蒼野市立病院", 3.9)]
BANNER_H = 0.95


def banner(idx):
    s_text, wm = BANNER[idx]
    px_m = 400
    w, h = int(wm * px_m), int(BANNER_H * px_m)
    cloth = base.detail(base.photo("rough_linen"), 512)
    cl = np.tile(cloth, (1 + h // 512, 1 + w // 512))[:h, :w]
    a = np.ones((h, w, 3), np.float32) * np.array([0.93, 0.92, 0.88], np.float32) * (0.9 + 0.1 * cl)[..., None]
    img = Image.fromarray((a * 255).astype(np.uint8))
    # 文字は 1 字ずつ刷毛で書く
    cell = int(w / len(s_text))
    total = cell * len(s_text)
    x0 = (w - total) / 2
    for k, ch in enumerate(s_text):
        patch = Image.new("RGB", (512, 512), (255, 255, 255))
        base.painted(patch, (256, 262), ch, font("black", 470 if ch not in "35" else 520), (0, 0, 0), 100 + idx * 10 + k, 0.006)
        m = 1 - np.asarray(patch.convert("L"), np.float32) / 255.0
        m = np.asarray(Image.fromarray((m * 255).astype(np.uint8)).resize((cell, cell), Image.LANCZOS), np.float32) / 255.0
        xi, yi = int(x0 + k * cell), int((h - cell) / 2)
        ink = np.array([0.08, 0.10, 0.22], np.float32)
        reg = a[yi:yi + cell, xi:xi + cell]
        if reg.shape[:2] == m.shape:
            a[yi:yi + cell, xi:xi + cell] = reg + (ink - reg) * m[..., None] * 0.95
    # 縁の縫い目と、上下の補強
    for y in (int(h * 0.035), h - int(h * 0.035)):
        a[y:y + 2, :] *= 0.72
    a[:int(h * 0.03)] *= 0.94
    a[-int(h * 0.03):] *= 0.94
    # 雨だれ（上から垂れる黄褐色の筋）
    for _ in range(int(wm * 7)):
        x = g_rng.integers(0, w)
        ln = int(h * g_rng.uniform(0.25, 1.0))
        wd = g_rng.integers(2, 8)
        t = g_rng.uniform(0.1, 0.35)
        fade = np.linspace(1, 0.2, ln)[:, None]
        a[:ln, x:x + wd] = a[:ln, x:x + wd] * (1 - t * fade[..., None]) + np.array([0.55, 0.42, 0.22]) * t * fade[..., None]
    # カビの黒い斑
    for _ in range(int(wm * 5)):
        cx, cy, r = g_rng.integers(0, w), g_rng.integers(0, h), g_rng.integers(6, 28)
        yy, xx = np.ogrid[:h, :w]
        mk = np.exp(-(((xx - cx) ** 2 + (yy - cy) ** 2) / (2 * r * r)))
        a *= (1 - 0.35 * mk[..., None] * g_rng.uniform(0.4, 1))
    a = wide_weather(a, 40 + idx, 0.55)
    # ハトメ
    img = Image.fromarray((np.clip(a, 0, 1) * 255).astype(np.uint8))
    d = ImageDraw.Draw(img)
    step = int(0.5 * px_m)
    for x in range(step // 2, w, step):
        for y in (int(h * 0.07), h - int(h * 0.07)):
            d.ellipse((x - 5, y - 5, x + 5, y + 5), fill=(120, 118, 108), outline=(70, 68, 62))
    put(f"ho_op_banner_{idx}", to_arr(img))


# ---------- 開院式の写真（昭和40年4月、白黒） ----------
def opening_photo():
    W, H = 1200, 800
    rng = np.random.default_rng(1965)
    img = Image.new("L", (W, H), 200)
    d = ImageDraw.Draw(img)
    # 空
    for y in range(H):
        d.line((0, y, W, y), fill=int(225 - 40 * y / H))
    # 病棟（右）: 6 階建ての箱。窓の帯
    bx0, bx1, by0, by1 = 520, 1160, 80, 520
    d.rectangle((bx0, by0, bx1, by1), fill=205)
    d.rectangle((bx0 - 8, by0 - 14, bx1 + 8, by0), fill=150)
    for fl in range(6):
        y = by0 + 22 + fl * 68
        d.rectangle((bx0, y + 52, bx1, y + 62), fill=170)
        for x in range(bx0 + 20, bx1 - 40, 54):
            d.rectangle((x, y, x + 36, y + 46), fill=70)
            d.line((x + 18, y, x + 18, y + 46), fill=170, width=2)
    # 屋上の塔屋と看板
    d.rectangle((760, 30, 900, by0 - 14), fill=190)
    d.rectangle((775, 42, 885, 68), fill=235)
    # 外来棟（左）と玄関の庇
    d.rectangle((60, 300, 560, 520), fill=198)
    for x in range(80, 540, 62):
        d.rectangle((x, 330, x + 40, 380), fill=75)
        d.rectangle((x, 420, x + 40, 470), fill=75)
    d.rectangle((250, 400, 430, 412), fill=120)
    d.rectangle((250, 412, 430, 520), fill=60)
    # 「祝 開院」のアーチ看板
    d.rectangle((270, 330, 410, 392), fill=235, outline=40, width=3)
    d.text((340, 362), "祝 開院", font=font("black", 40), fill=30, anchor="mm")
    # 旗竿と旗
    for k, x in enumerate(range(80, 560, 90)):
        d.line((x, 250, x, 520), fill=60, width=3)
        d.polygon([(x, 252), (x + 54, 268), (x, 284)], fill=40 if k % 2 else 245, outline=40)
    # 地面
    d.rectangle((0, 520, W, H), fill=165)
    for _ in range(300):
        x, y = rng.integers(0, W), rng.integers(520, H)
        d.ellipse((x, y, x + rng.integers(2, 6), y + 2), fill=int(rng.integers(120, 190)))

    def person(x, base_y, s, role):
        # 立っている人。s は大きさ、role: "suit", "nurse", "white"
        hh = 190 * s
        hw = 52 * s
        head = 30 * s
        if role == "nurse":
            body, skirt = 236, 232
        elif role == "white":
            body, skirt = 232, 70
        else:
            body, skirt = int(rng.integers(30, 70)), int(rng.integers(30, 70))
        d.polygon([(x - hw / 2, base_y - hh * 0.62), (x + hw / 2, base_y - hh * 0.62), (x + hw * 0.62, base_y - hh * 0.28),
                   (x - hw * 0.62, base_y - hh * 0.28)], fill=body)
        d.rectangle((x - hw * 0.4, base_y - hh * 0.3, x + hw * 0.4, base_y), fill=skirt if role != "suit" else body)
        d.rectangle((x - hw * 0.12, base_y - hh * 0.66, x + hw * 0.12, base_y - hh * 0.6), fill=170)
        d.ellipse((x - head / 2, base_y - hh * 0.66 - head, x + head / 2, base_y - hh * 0.66), fill=int(rng.integers(150, 180)))
        if role == "nurse":
            d.polygon([(x - head * 0.55, base_y - hh * 0.66 - head * 0.75), (x + head * 0.55, base_y - hh * 0.66 - head * 0.75),
                       (x, base_y - hh * 0.66 - head * 1.25)], fill=240)
        else:
            d.chord((x - head / 2, base_y - hh * 0.66 - head, x + head / 2, base_y - hh * 0.66 - head * 0.2), 180, 360, fill=20)
        if role == "suit":
            d.line((x, base_y - hh * 0.6, x, base_y - hh * 0.4), fill=230, width=max(1, int(3 * s)))

    # 3 列に並ぶ人たち
    for row, (yb, s, n) in enumerate(((655, 0.62, 16), (705, 0.78, 13), (770, 0.95, 10))):
        for k in range(n):
            x = (k + 0.5) * W / n + rng.uniform(-14, 14)
            role = "nurse" if (row == 0 and k % 3 == 1) or (row == 1 and k % 4 == 2) else ("white" if k % 7 == 3 else "suit")
            person(x, yb + rng.uniform(-5, 5), s, role)
    # 中央のテープカット: 白いテープと、左右に 3 人ずつ
    d.line((420, 690, 790, 690), fill=250, width=6)
    for x in (430, 510, 600, 690, 780):
        d.rectangle((x - 3, 680, x + 3, 700), fill=210)
    a = np.asarray(img, np.float32) / 255.0
    a = blur_gray(a, 1.9)
    # 粒状感とビネット、コントラスト
    a += rng.normal(0, 0.035, a.shape)
    yy, xx = np.mgrid[0:H, 0:W]
    v = 1 - 0.38 * (((xx - W / 2) / (W / 2)) ** 2 + ((yy - H / 2) / (H / 2)) ** 2) / 2
    a = np.clip((a - 0.5) * 1.12 + 0.52, 0, 1) * v
    rgb = np.stack([a * 1.0, a * 0.93, a * 0.78], -1)
    # 焼けた縁の余白と、キャプションの札
    img2 = Image.new("RGB", (1300, 960), (238, 232, 214))
    ph = Image.fromarray((np.clip(rgb, 0, 1) * 255).astype(np.uint8))
    img2.paste(ph, (50, 50))
    d2 = ImageDraw.Draw(img2)
    d2.text((650, 880), "昭和40年4月1日　蒼野市立病院　開院式", font=font("mincho", 46), fill=(60, 52, 40), anchor="mm")
    a2 = to_arr(img2)
    a2 = wide_weather(a2, 51, 0.7, grain=0.04)
    # 折り目の筋
    a2[:, 640:644] *= 0.9
    a2[470:474, :] *= 0.93
    put("ho_op_photo_open", a2)


def blur_gray(a, r):
    im = Image.fromarray((np.clip(a, 0, 1) * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(r))
    return np.asarray(im, np.float32) / 255.0


# ---------- 新病院の案内チラシ（A4） ----------
def flyer():
    W, H = 595, 842
    img = canvas(W, H, (250, 248, 238))
    d = ImageDraw.Draw(img)
    g = (30, 96, 78)
    d.rectangle((0, 0, W, 150), fill=g)
    d.text((W / 2, 38), "移転のお知らせ", font=font("gothic", 26), fill=(240, 244, 236), anchor="mm")
    d.text((W / 2, 92), "蒼野市民医療センター", font=font("black", 56), fill=(255, 255, 255), anchor="mm")
    d.text((W / 2, 132), "平成12年4月1日（土）開院", font=font("gothic", 24), fill=(236, 240, 228), anchor="mm")
    d.text((W / 2, 190), "蒼野市立病院は、平成12年3月31日をもって", font=font("mincho", 22), fill=(30, 30, 30), anchor="mm")
    d.text((W / 2, 220), "閉院し、郊外の新病院へ移転いたします。", font=font("mincho", 22), fill=(30, 30, 30), anchor="mm")
    d.rectangle((40, 250, W - 40, 252), fill=g)
    rows = [("診療科目", "内科　外科　整形外科　小児科　産婦人科\n眼科　耳鼻咽喉科　皮膚科　放射線科　歯科"),
            ("診療時間", "午前8時30分〜11時30分（受付）\n午後は予約の方のみ"),
            ("休診日", "土曜日午後・日曜日・祝日・年末年始"),
            ("病床数", "一般 300床")]
    y = 280
    for k, v in rows:
        d.rectangle((40, y, 140, y + 30), fill=g)
        d.text((90, y + 15), k, font=font("gothic", 18), fill=(255, 255, 255), anchor="mm")
        for i, line in enumerate(v.split("\n")):
            d.text((156, y + 15 + i * 26), line, font=font("mincho", 19), fill=(30, 30, 30), anchor="lm")
        y += 30 + 26 * v.count("\n") + 26
    # 略図: 駅、道、バス停、新病院
    my = y + 10
    d.rectangle((40, my, W - 40, my + 230), outline=(110, 110, 100), width=2)
    d.text((56, my + 14), "案内図", font=font("gothic", 16), fill=(60, 60, 60), anchor="lm")
    d.line((60, my + 150, W - 60, my + 150), fill=(150, 150, 140), width=14)
    d.line((300, my + 30, 300, my + 215), fill=(150, 150, 140), width=10)
    d.line((60, my + 190, W - 60, my + 190), fill=(60, 60, 60), width=3)
    for x in range(70, W - 60, 24):
        d.line((x, my + 184, x, my + 196), fill=(60, 60, 60), width=2)
    d.rectangle((90, my + 120, 150, my + 170), fill=(210, 205, 190), outline=(60, 60, 60), width=2)
    d.text((120, my + 108), "蒼野駅", font=font("gothic", 16), fill=(30, 30, 30), anchor="mm")
    d.rectangle((330, my + 55, 470, my + 120), fill=(190, 215, 200), outline=g, width=3)
    d.text((400, my + 87), "市民医療センター", font=font("gothic", 15), fill=g, anchor="mm")
    d.ellipse((290, my + 140, 310, my + 160), fill=(200, 60, 40))
    d.text((300, my + 172), "医療センター前", font=font("gothic", 14), fill=(120, 40, 30), anchor="mm")
    d.text((W / 2 + 40, my + 130), "市営バス　蒼野駅前から約15分", font=font("gothic", 15), fill=(40, 40, 40), anchor="mm")
    d.text((W / 2, H - 70), "蒼野市立病院　事務局", font=font("mincho", 20), fill=(60, 60, 60), anchor="mm")
    d.text((W / 2, H - 40), "新病院へのお問い合わせは総務課まで", font=font("mincho", 16), fill=(90, 90, 90), anchor="mm")
    a = wide_weather(to_arr(img), 52, 0.8)
    put("ho_op_flyer", a, 512)


# ---------- 閉院のお知らせ（入口に貼った紙） ----------
def notice():
    W, H = 595, 842
    img = canvas(W, H, (248, 246, 238))
    d = ImageDraw.Draw(img)
    d.rectangle((30, 30, W - 30, H - 30), outline=(40, 40, 40), width=4)
    d.text((W / 2, 120), "お知らせ", font=font("black", 80), fill=(20, 20, 20), anchor="mm")
    lines = ["蒼野市立病院は", "昭和40年4月の開院以来", "35年にわたり皆さまの", "ご支援をいただきましたが",
             "平成12年3月31日をもって", "閉院いたしました。", "", "診療は4月1日から", "蒼野市民医療センターで", "行っております。"]
    y = 240
    for ln in lines:
        d.text((W / 2, y), ln, font=font("mincho", 38), fill=(25, 25, 25), anchor="mm")
        y += 56
    d.text((W / 2, H - 100), "平成12年3月31日　蒼野市立病院長", font=font("mincho", 26), fill=(30, 30, 30), anchor="mm")
    a = wide_weather(to_arr(img), 53, 0.9)
    put("ho_op_notice", a, 512)


# ---------- 案内板 ----------
def board_guide():
    # 玄関ホールの外来案内板（深緑の板に白い文字）。昭和の外来案内
    W, H = 1200, 800
    img = canvas(W, H, (30, 62, 52))
    d = ImageDraw.Draw(img)
    d.rectangle((14, 14, W - 14, H - 14), outline=(205, 204, 190), width=6)
    d.text((W / 2, 80), "外　来　案　内", font=font("gothic", 80), fill=(236, 234, 220), anchor="mm")
    d.line((60, 140, W - 60, 140), fill=(205, 204, 190), width=3)
    cols = [("１階", ["小児科・小児処置", "外科・外科処置", "内科１・２・３", "整形外科・ギプス", "予防接種・採血", "薬局　　会計", "放射線科　救急"]),
            ("２階", ["産婦人科・内診", "眼科・視力検査", "耳鼻咽喉科", "皮膚科　歯科", "心電図・脳波", "検査科・細菌検査", "病理"])]
    for k, (fl, items) in enumerate(cols):
        x0 = 70 + k * 570
        d.rectangle((x0, 170, x0 + 130, 250), fill=(236, 234, 220))
        d.text((x0 + 65, 210), fl, font=font("black", 52), fill=(30, 62, 52), anchor="mm")
        for i, it in enumerate(items):
            d.text((x0 + 160, 212 + i * 78 - 0), it, font=font("gothic", 44), fill=(236, 234, 220), anchor="lm")
            if i < len(items) - 1:
                d.line((x0 + 150, 252 + i * 78, x0 + 530, 252 + i * 78), fill=(90, 120, 108), width=1)
    d.text((W / 2, 765), "受付時間　午前８時３０分〜１１時３０分", font=font("gothic", 34), fill=(236, 234, 220), anchor="mm")
    a = wide_weather(to_arr(img), 54, 0.5, color=(0.8, 0.78, 0.66))
    put("ho_op_board_guide", a)


def board_hours():
    W, H = 800, 560
    img = canvas(W, H, (238, 236, 226))
    d = ImageDraw.Draw(img)
    d.rectangle((0, 0, W, 90), fill=(40, 70, 60))
    d.text((W / 2, 46), "受付時間のご案内", font=font("black", 54), fill=(240, 240, 230), anchor="mm")
    rows = [("受付時間", "午前８時３０分〜１１時３０分"), ("午　　後", "予約の方のみ（午後１〜４時）"),
            ("休 診 日", "土曜日午後・日曜日・祝日"), ("", "年末年始（12月29日〜1月3日）")]
    for i, (k, v) in enumerate(rows):
        y = 150 + i * 90
        d.text((50, y), k, font=font("black", 40), fill=(40, 60, 54), anchor="lm")
        d.text((250, y), v, font=font("mincho", 34), fill=(30, 30, 30), anchor="lm")
    d.text((W / 2, 520), "初診の方は保険証をお出しください", font=font("mincho", 30), fill=(60, 50, 40), anchor="mm")
    a = wide_weather(to_arr(img), 55, 0.7)
    put("ho_op_board_hours", a)


# ---------- 戸の上の室名札 ----------
PLATES = {
    "pedwait": "小児科待合", "ped": "小児科", "pedtx": "小児処置", "surg": "外科", "surgtx": "外科処置", "recv": "受付", "acct": "会計",
    "med1": "内科１", "med2": "内科２", "med3": "内科３", "ortho": "整形外科", "cast": "ギプス室", "vacc": "予防接種",
    "minor": "小手術室", "pharm": "薬局", "blood": "採血室", "medtx": "内科処置", "wc": "便　所", "pt": "理学療法", "rad": "放射線科",
    "ob": "産婦人科", "pelv": "内診室", "eye": "眼科", "vision": "視力検査", "ent": "耳鼻咽喉科", "enttx": "耳鼻科処置",
    "derm": "皮膚科", "dent": "歯科", "ecg": "心電図", "eeg": "脳波", "lab": "検査科", "bact": "細菌検査", "path": "病理",
    "waiting": "中待合", "darkeye": "眼科暗室", "hear": "聴力検査", "headnurse": "外来婦長室", "dentlab": "歯科技工",
    "urine": "採尿", "labprep": "検査準備", "doc": "外来医師室", "xray": "Ｘ線撮影室", "ctrl": "操作室", "fluoro": "透視室",
    "dark": "暗　室", "er": "救急処置室", "duty": "当直医室", "erdoor": "救急入口", "or1": "手術室１", "or2": "手術室２",
    "or3": "手術室３", "or4": "手術室４", "scrub": "手洗い", "supply": "器材室", "iso": "隔離病室", "nurse": "看護", "disinf": "消毒",
    "stairs": "階段", "ev": "エレベーター",
}


def plate(key, text):
    W, H = 640, 150
    img = canvas(W, H, (232, 232, 224))
    d = ImageDraw.Draw(img)
    d.rectangle((0, 0, W, H), outline=(80, 80, 74), width=6)
    d.rectangle((10, 10, W - 10, H - 10), outline=(150, 150, 140), width=2)
    text_fit(d, (W / 2, H / 2 + 2), text, "gothic", 108, (28, 30, 30), W - 70)
    a = wide_weather(to_arr(img), 60 + (sum(map(ord, key)) % 17), 0.55)
    put(f"ho_op_n_{key}", a, 256)


# ---------- 貼り紙・検査の絵 ----------
def poster_hands():
    W, H = 600, 840
    img = canvas(W, H, (250, 240, 214))
    d = ImageDraw.Draw(img)
    d.rectangle((0, 0, W, 170), fill=(236, 130, 60))
    d.text((W / 2, 85), "うがい　てあらい", font=font("black", 74), fill=(255, 250, 240), anchor="mm")
    # 手と水と泡
    for k in range(7):
        x, y = 120 + k * 60, 330 + (k % 2) * 60
        d.ellipse((x - 30, y - 30, x + 30, y + 30), fill=(190, 225, 245), outline=(100, 160, 200), width=3)
    d.ellipse((150, 430, 450, 650), fill=(250, 214, 180), outline=(190, 140, 100), width=4)
    for x in range(180, 430, 55):
        d.rounded_rectangle((x, 380, x + 40, 520), radius=18, fill=(250, 214, 180), outline=(190, 140, 100), width=4)
    d.text((W / 2, 740), "かぜを　ひかない　ために", font=font("gothic", 44), fill=(80, 60, 40), anchor="mm")
    d.text((W / 2, 795), "蒼野市保健所", font=font("gothic", 26), fill=(110, 90, 70), anchor="mm")
    a = wide_weather(to_arr(img), 56, 0.8)
    put("ho_op_poster_hands", a, 512)


def poster_tb():
    W, H = 600, 840
    img = canvas(W, H, (236, 242, 236))
    d = ImageDraw.Draw(img)
    d.rectangle((0, 0, W, 130), fill=(40, 90, 120))
    d.text((W / 2, 65), "健康診断を受けましょう", font=font("black", 52), fill=(255, 255, 255), anchor="mm")
    d.text((W / 2, 220), "胸のレントゲン検査は", font=font("gothic", 44), fill=(30, 40, 50), anchor="mm")
    d.text((W / 2, 285), "年に一度。", font=font("gothic", 44), fill=(30, 40, 50), anchor="mm")
    d.ellipse((190, 360, 410, 640), outline=(40, 90, 120), width=8)
    d.line((300, 380, 300, 620), fill=(40, 90, 120), width=8)
    d.text((W / 2, 740), "早期発見　早期治療", font=font("mincho", 46), fill=(160, 40, 30), anchor="mm")
    d.text((W / 2, 800), "蒼野市・蒼野市医師会", font=font("gothic", 26), fill=(90, 90, 90), anchor="mm")
    a = wide_weather(to_arr(img), 57, 0.8)
    put("ho_op_poster_tb", a, 512)


def eyechart():
    # 視力表（ランドルト環）
    W, H = 500, 800
    img = canvas(W, H, (244, 242, 232))
    d = ImageDraw.Draw(img)
    rows = [(0.1, 150), (0.2, 100), (0.3, 70), (0.5, 50), (0.7, 36), (1.0, 26), (1.5, 18)]
    y = 90
    rng = np.random.default_rng(7)
    for v, s in rows:
        n = 2 if s > 60 else 4
        for k in range(n):
            cx = W / 2 + (k - (n - 1) / 2) * s * 2.2
            d.ellipse((cx - s / 2, y - s / 2, cx + s / 2, y + s / 2), outline=(10, 10, 10), width=max(2, int(s / 5)))
            gap = int(rng.integers(0, 4))
            ex = [(s / 2 + 4, 0), (-s / 2 - 4, 0), (0, s / 2 + 4), (0, -s / 2 - 4)][gap]
            d.rectangle((cx + ex[0] - s / 8 - (s / 5 if ex[0] else 0), y + ex[1] - s / 8 - (s / 5 if ex[1] else 0),
                         cx + ex[0] + s / 8 + (s / 5 if ex[0] else 0), y + ex[1] + s / 8 + (s / 5 if ex[1] else 0)), fill=(244, 242, 232))
        d.text((24, y), str(v), font=font("gothic", 22), fill=(40, 40, 40), anchor="lm")
        y += s * 0.5 + 66 if s > 40 else s * 0.5 + 54
    a = wide_weather(to_arr(img), 58, 0.7)
    put("ho_op_eyechart", a, 512)


def xray_chest():
    W, H = 700, 860
    img = Image.new("L", (W, H), 14)
    d = ImageDraw.Draw(img)
    # 肺野（暗い）と縦隔、肋骨、鎖骨
    d.ellipse((90, 120, 330, 640), fill=60)
    d.ellipse((370, 120, 610, 640), fill=60)
    d.polygon([(320, 80), (380, 80), (400, 640), (300, 640)], fill=150)
    d.ellipse((290, 380, 480, 600), fill=135)
    for k in range(9):
        y = 170 + k * 52
        d.arc((60, y - 70, 350, y + 110), 200, 330, fill=170, width=12)
        d.arc((350, y - 70, 640, y + 110), 210, 340, fill=170, width=12)
    d.line((120, 140, 320, 100), fill=185, width=16)
    d.line((580, 140, 380, 100), fill=185, width=16)
    d.rectangle((315, 80, 385, 700), fill=170)
    d.polygon([(90, 640), (610, 640), (700, 860), (0, 860)], fill=110)
    d.text((40, 820), "R", font=font("gothic", 40), fill=230, anchor="mm")
    d.text((620, 40), "S40-4", font=font("gothic", 24), fill=200, anchor="mm")
    a = blur_gray(np.asarray(img, np.float32) / 255.0, 3.0)
    a += np.random.default_rng(3).normal(0, 0.02, a.shape)
    rgb = np.stack([a * 0.92, a * 0.98, a * 1.05], -1)
    rgb = np.clip(rgb, 0, 1)
    # フィルムの縁と文字
    out = np.ones((H + 60, W + 60, 3), np.float32) * np.array([0.05, 0.05, 0.06], np.float32)
    out[30:30 + H, 30:30 + W] = rgb
    put("ho_op_xray_chest", out, 512)


def xray_hand():
    W, H = 700, 860
    img = Image.new("L", (W, H), 18)
    d = ImageDraw.Draw(img)
    # 手の骨: 5 本の指と手根骨
    bones = [(350, 700, 230, 150), (350, 700, 300, 90), (350, 700, 370, 70), (350, 700, 440, 100), (350, 700, 520, 330)]
    for x0, y0, x1, y1 in bones:
        d.line((x0, y0, x1, y1), fill=95, width=44)
        d.line((x0, y0, x1, y1), fill=170, width=18)
        for t in (0.35, 0.62, 0.84):
            cx, cy = x0 + (x1 - x0) * t, y0 + (y1 - y0) * t
            d.ellipse((cx - 14, cy - 14, cx + 14, cy + 14), fill=200)
    d.ellipse((250, 640, 450, 780), fill=150)
    d.rectangle((300, 780, 400, 860), fill=120)
    a = blur_gray(np.asarray(img, np.float32) / 255.0, 2.5)
    rgb = np.stack([a * 0.92, a * 0.98, a * 1.05], -1)
    out = np.ones((H + 60, W + 60, 3), np.float32) * np.array([0.05, 0.05, 0.06], np.float32)
    out[30:30 + H, 30:30 + W] = np.clip(rgb, 0, 1)
    put("ho_op_xray_hand", out, 512)


# ---------- 門の石の表札、外来棟の看板、救急の標識 ----------
def gate_plate():
    W, H = 300, 900
    img = canvas(W, H, (58, 58, 60))
    d = ImageDraw.Draw(img)
    vtext(d, W / 2, 90, "蒼野市立病院", "mincho", 130, (214, 212, 200), 1.18)
    a = to_arr(img)
    grain = base.detail(base.photo("concrete_wall_004"), 1024)[:H, :W] if False else None
    a = wide_weather(a, 61, 0.5, color=(0.8, 0.8, 0.74), grain=0.12)
    put("ho_op_gate_plate", a)


def facade_name():
    W, H = 1800, 260
    img = canvas(W, H, (196, 192, 178))
    d = ImageDraw.Draw(img)
    d.text((W / 2, H / 2 + 6), "蒼　野　市　立　病　院", font=font("black", 190), fill=(54, 56, 54), anchor="mm")
    a = wide_weather(to_arr(img), 62, 0.7, color=(0.7, 0.66, 0.5))
    # 雨だれ
    for _ in range(40):
        x = g_rng.integers(0, W)
        ln = g_rng.integers(40, H)
        a[:ln, x:x + 3] *= 0.84
    put("ho_op_facade_name", a)


def sign_emerg():
    W, H = 900, 300
    img = canvas(W, H, (170, 36, 30))
    d = ImageDraw.Draw(img)
    d.rectangle((14, 14, W - 14, H - 14), outline=(240, 236, 224), width=8)
    d.text((W / 2, H / 2 + 6), "救急入口", font=font("black", 200), fill=(246, 242, 232), anchor="mm")
    a = wide_weather(to_arr(img), 63, 0.6, color=(0.7, 0.6, 0.5))
    put("ho_op_sign_emerg", a)


def sign_parking():
    W, H = 700, 400
    img = canvas(W, H, (30, 66, 110))
    d = ImageDraw.Draw(img)
    d.rectangle((14, 14, W - 14, H - 14), outline=(240, 240, 232), width=6)
    d.text((W / 2, 130), "Ｐ", font=font("black", 190), fill=(246, 246, 238), anchor="mm")
    d.text((W / 2, 300), "患者さま専用駐車場", font=font("gothic", 56), fill=(246, 246, 238), anchor="mm")
    a = wide_weather(to_arr(img), 64, 0.5, color=(0.8, 0.76, 0.66))
    put("ho_op_sign_parking", a)


def sign_iso():
    W, H = 800, 400
    img = canvas(W, H, (232, 228, 214))
    d = ImageDraw.Draw(img)
    d.rectangle((0, 0, W, 120), fill=(170, 40, 34))
    d.text((W / 2, 62), "立入禁止", font=font("black", 90), fill=(250, 246, 236), anchor="mm")
    d.text((W / 2, 220), "伝染病棟", font=font("black", 110), fill=(40, 30, 28), anchor="mm")
    d.text((W / 2, 330), "関係者以外は入らないでください", font=font("gothic", 38), fill=(60, 40, 36), anchor="mm")
    a = wide_weather(to_arr(img), 65, 0.8)
    put("ho_op_sign_iso", a)


def sign_surgery():
    # 手術中の灯（赤い表示窓）
    W, H = 600, 200
    img = canvas(W, H, (30, 30, 28))
    d = ImageDraw.Draw(img)
    d.rectangle((16, 16, W - 16, H - 16), fill=(120, 20, 18))
    d.text((W / 2, H / 2 + 4), "手 術 中", font=font("black", 120), fill=(190, 60, 50), anchor="mm")
    a = wide_weather(to_arr(img), 66, 0.4)
    put("ho_op_sign_surgery", a, 256)


def sheet_drape():
    # 器械台にかけたままの布。手術用の薄緑の布、埃で灰色
    img = base.size(base.photo("rough_linen"), 512)
    gray = base.gray(img)
    a = np.stack([gray * 0.62, gray * 0.8, gray * 0.72], -1)
    a = base.mix(a, a * 0.5 + 0.28, base.stains(512, seed=11) * 0.6)
    a = a * 0.7 + 0.16
    base.save("ho_op_drape", a)


# ---------- 敷地 ----------
def asphalt():
    a = base.size(base.photo("asphalt_01"), 512)
    d = base.detail(a, 512)
    out = base.tint(d, [0.33, 0.33, 0.34])
    # 苔と枯れ葉、ひび
    moss = base.photo("concrete_moss")
    m = base.size(moss, 512)
    cov = base.cover(base.gray(base.size(base.photo("forest_leaves_03"), 512)), 0.18, 0.1)
    out = base.mix(out, m * 0.55, cov * 0.7)
    base.save("ho_op_asphalt", out)


def line_paint():
    # 白線の塗料。消えかけ（かすれ）
    n = 512
    d = base.detail(base.photo("asphalt_01"), n)
    cov = base.cover(base.gray(base.size(base.photo("forest_leaves_03"), n)), 0.55, 0.12)
    paint = np.array([0.88, 0.88, 0.8], np.float32)
    ground = np.array([0.33, 0.33, 0.33], np.float32) * d[..., None]
    out = base.mix(ground, paint * (0.9 + 0.1 * d[..., None]), cov * 0.8)
    base.save("ho_op_line", out)


def shrub():
    n = 512
    leaves = base.size(base.photo("forest_leaves_03"), n)
    moss = base.size(base.photo("concrete_moss"), n)
    d = base.detail(leaves, n)
    out = base.mix(moss * np.array([0.5, 0.75, 0.38]), leaves * np.array([0.9, 1.05, 0.55]), base.cover(d, 0.5, 0.2) * 0.8)
    base.save("ho_op_shrub", out * 0.85)


def ground_dead():
    # 車寄せの前の舗装（コンクリートの洗い出し）
    a = base.size(base.photo("concrete_floor_worn_001"), 512)
    a = a * np.array([0.92, 0.9, 0.84])
    base.save("ho_op_paving", a)


def ambulance():
    # 救急車の側面（白に赤い帯、「救急」の文字）
    W, H = 1200, 400
    img = canvas(W, H, (226, 224, 214))
    d = ImageDraw.Draw(img)
    d.rectangle((0, 190, W, 250), fill=(176, 40, 34))
    d.text((300, 120), "救急車", font=font("black", 120), fill=(176, 40, 34), anchor="mm")
    d.text((900, 120), "蒼野市立病院", font=font("black", 84), fill=(40, 40, 40), anchor="mm")
    d.rectangle((60, 280, 120, 400), fill=(50, 50, 50))
    a = wide_weather(to_arr(img), 67, 0.9)
    put("ho_op_ambulance", a)


def bottles():
    # 薬品棚の 1 段。茶色い薬びん、白い箱、広口びん
    W, H = 1024, 300
    img = canvas(W, H, (60, 56, 50))
    d = ImageDraw.Draw(img)
    rng = np.random.default_rng(5)
    x = 8
    while x < W - 60:
        kind = rng.integers(0, 4)
        w = int(rng.integers(44, 84))
        hh = int(rng.integers(150, 260))
        y1 = H - 10
        if kind == 0:     # 茶びん
            d.rounded_rectangle((x, y1 - hh, x + w, y1), radius=10, fill=(110, 62, 28), outline=(50, 28, 12), width=2)
            d.rectangle((x + w * 0.3, y1 - hh - 28, x + w * 0.7, y1 - hh), fill=(100, 56, 24))
            d.rectangle((x + w * 0.25, y1 - hh - 40, x + w * 0.75, y1 - hh - 26), fill=(30, 30, 30))
            d.rectangle((x + 6, y1 - hh * 0.62, x + w - 6, y1 - hh * 0.2), fill=(228, 224, 210))
            d.line((x + 12, y1 - hh * 0.5, x + w - 12, y1 - hh * 0.5), fill=(60, 60, 60), width=3)
        elif kind == 1:   # 白い箱
            d.rectangle((x, y1 - hh * 0.8, x + w + 10, y1), fill=(222, 220, 206), outline=(120, 120, 110), width=2)
            d.rectangle((x, y1 - hh * 0.55, x + w + 10, y1 - hh * 0.4), fill=(60, 110, 150))
        elif kind == 2:   # 広口びん（白い蓋）
            d.rounded_rectangle((x, y1 - hh * 0.6, x + w + 20, y1), radius=8, fill=(190, 200, 190), outline=(100, 110, 100), width=2)
            d.rectangle((x - 2, y1 - hh * 0.72, x + w + 22, y1 - hh * 0.6), fill=(236, 234, 226))
            d.rectangle((x + 10, y1 - hh * 0.4, x + w + 10, y1 - hh * 0.15), fill=(228, 224, 210))
        else:             # 透明びん（薄い緑）
            d.rounded_rectangle((x, y1 - hh, x + w, y1), radius=10, fill=(120, 150, 140), outline=(60, 80, 70), width=2)
            d.rectangle((x + w * 0.3, y1 - hh - 24, x + w * 0.7, y1 - hh), fill=(110, 140, 130))
            d.rectangle((x + 6, y1 - hh * 0.6, x + w - 6, y1 - hh * 0.25), fill=(236, 232, 218))
        x += w + int(rng.integers(8, 30)) + (20 if kind in (1, 2) else 0)
    a = wide_weather(to_arr(img), 70, 0.7, color=(0.66, 0.6, 0.45))
    put("ho_op_bottles", a, 512)


def files():
    # 棚に並んだ紙ばさみ・ファイルの背
    W, H = 1024, 300
    img = canvas(W, H, (50, 46, 40))
    d = ImageDraw.Draw(img)
    rng = np.random.default_rng(6)
    cols = [(52, 76, 110), (96, 36, 30), (50, 90, 70), (140, 120, 80), (70, 70, 74), (190, 186, 170)]
    x = 6
    while x < W - 30:
        w = int(rng.integers(20, 48))
        hh = int(rng.integers(220, 290))
        c = cols[int(rng.integers(0, len(cols)))]
        d.rectangle((x, H - hh, x + w, H - 4), fill=c, outline=(20, 20, 20), width=2)
        d.rectangle((x + 4, H - hh + 30, x + w - 4, H - hh + 130), fill=(232, 228, 212))
        d.line((x + 8, H - hh + 60, x + w - 8, H - hh + 60), fill=(80, 80, 80), width=2)
        d.line((x + 8, H - hh + 90, x + w - 8, H - hh + 90), fill=(80, 80, 80), width=2)
        x += w + int(rng.integers(0, 5))
    a = wide_weather(to_arr(img), 71, 0.8, color=(0.7, 0.62, 0.46))
    put("ho_op_files", a, 512)


def sign_rad():
    W, H = 900, 300
    img = canvas(W, H, (30, 70, 56))
    d = ImageDraw.Draw(img)
    d.rectangle((12, 12, W - 12, H - 12), outline=(236, 234, 220), width=6)
    d.text((310, 100), "放射線科", font=font("black", 100), fill=(240, 238, 226), anchor="mm")
    d.text((290, 215), "救急入口", font=font("black", 80), fill=(250, 220, 120), anchor="mm")
    d.polygon([(720, 60), (840, 150), (770, 150), (770, 250), (670, 250), (670, 150), (600, 150)], fill=(240, 238, 226))
    a = wide_weather(to_arr(img), 72, 0.6, color=(0.78, 0.74, 0.62))
    put("ho_op_sign_rad", a, 512)


ALL = [
    lambda: [banner(i) for i in range(3)], opening_photo, flyer, notice, board_guide, board_hours,
    lambda: [plate(k, v) for k, v in PLATES.items()], poster_hands, poster_tb, eyechart, xray_chest, xray_hand,
    gate_plate, facade_name, sign_emerg, sign_parking, sign_iso, sign_surgery, sheet_drape, asphalt, line_paint, shrub, ground_dead,
    ambulance, bottles, files, sign_rad,
]
NAMES = ["banner", "opening_photo", "flyer", "notice", "board_guide", "board_hours", "plate", "poster_hands", "poster_tb", "eyechart",
         "xray_chest", "xray_hand", "gate_plate", "facade_name", "sign_emerg", "sign_parking", "sign_iso", "sign_surgery", "sheet_drape",
         "asphalt", "line_paint", "shrub", "ground_dead", "ambulance", "bottles", "files", "sign_rad"]


def main(args):
    for name, fn in zip(NAMES, ALL):
        if args and not any(name.startswith(a) for a in args):
            continue
        fn()


if __name__ == "__main__":
    main(sys.argv[1:])
