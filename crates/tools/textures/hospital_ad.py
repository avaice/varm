#!/usr/bin/env python3
# HOSPITAL 病棟 1 階（事務・医局まわり）の模様。ho_ad_*.png を作る。リポジトリ直下で実行する
#   python3 crates/tools/textures/hospital_ad.py
# 設定は hospital_ad.materials.json（hospital_materials.py で materials.json に足す）
import math
import os

import numpy as np
from PIL import Image, ImageDraw

import hospital as base
from hospital import font, sign, save, size, gray, detail, tint, mix, smooth, photo

HERE = os.path.dirname(os.path.abspath(__file__))
INK = (34, 34, 44)          # ボールペンの黒
BLUE = (28, 40, 110)        # ボールペンの青
RED = (176, 36, 30)


def pen(d, xy, text, kind, px, fill=INK, seed=0, rot=2.5, jit=1.6, gap=1.0):
    # 普通の書体を、1 字ずつ少しだけ傾けてずらす
    g = np.random.default_rng(seed)
    f = font(kind, px)
    x, y = xy
    for ch in text:
        glyph = Image.new("RGBA", (px * 2, px * 2), (0, 0, 0, 0))
        ImageDraw.Draw(glyph).text((px, px), ch, font=f, fill=tuple(fill) + (255,), anchor="mm")
        glyph = glyph.rotate(float(g.normal(0, rot)), resample=Image.BICUBIC)
        w = f.getlength(ch) * gap
        d._image.paste(glyph, (int(x + w / 2 - px + g.normal(0, jit)), int(y - px + g.normal(0, jit))), glyph)
        x += w


def hanko(d, c, r, text, fill=RED, px=None):
    d.ellipse((c[0] - r, c[1] - r, c[0] + r, c[1] + r), outline=fill, width=max(2, r // 9))
    px = px or int(r * 0.9)
    if len(text) == 1:
        d.text(c, text, font=font("mincho", px), fill=fill, anchor="mm")
    else:
        h = len(text)
        for i, ch in enumerate(text):
            d.text((c[0], c[1] + (i - (h - 1) / 2) * px * 1.05), ch, font=font("mincho", px), fill=fill, anchor="mm")


# ---- カルテ庫 ----
def tag():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(226, 222, 204))
        d.rectangle((26, 26, w - 26, h - 26), outline=(36, 36, 36), width=12)
        d.text((w * 0.47, h * 0.42), "新病院へ移送済", font=font("mincho", 168), fill=(24, 24, 24), anchor="mm")
        d.text((w * 0.47, h * 0.8), "蒼野市立病院　医事課　平成12年3月", font=font("gothic", 56), fill=(70, 70, 70), anchor="mm")
        hanko(d, (w * 0.9, h * 0.66), 78, "確認")
        # 紐を通す穴
        d.ellipse((w * 0.02 + 6, h * 0.5 - 22, w * 0.02 + 50, h * 0.5 + 22), fill=(110, 106, 96))
    sign("ho_ad_tag", draw, 512, w=1536, seed=31, amount=0.6)


def transfer_list(name, rows, page, seed):
    # 連続用紙（緑の横縞、両端のスプロケット穴）の電算出力
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(238, 238, 230))
        band = h / 22
        for k in range(0, 22, 6):
            d.rectangle((0, band * (k + 3) + h * 0.07, w, band * (k + 6) + h * 0.07), fill=(206, 226, 208))
        for x in (w * 0.035, w * 0.965):
            for k in range(14):
                y = 18 + k * h / 13.5
                d.ellipse((x - 9, y - 9, x + 9, y + 9), fill=(120, 120, 112))
        d.line((w * 0.07, 0, w * 0.07, h), fill=(200, 200, 192), width=2)
        d.line((w * 0.93, 0, w * 0.93, h), fill=(200, 200, 192), width=2)
        f = font("gothic", 20)
        d.text((w * 0.09, h * 0.04), f"診療録　移送リスト　　医事課　H12.03.27　{page}", font=font("gothic", 24), fill=INK)
        d.line((w * 0.09, h * 0.1, w * 0.91, h * 0.1), fill=INK, width=3)
        cols = (0.09, 0.24, 0.37, 0.5, 0.6)
        for x, t in zip(cols, ("年度", "診療科", "診療録番号", "冊数", "移送先・備考")):
            d.text((w * x, h * 0.115), t, font=f, fill=INK)
        d.line((w * 0.09, h * 0.16, w * 0.91, h * 0.16), fill=INK, width=2)
        y = h * 0.185
        for r in rows:
            for x, t in zip(cols, r):
                d.text((w * x, y), t, font=f, fill=INK)
            y += h * 0.0345
            if y > h * 0.94:
                break
        # 赤鉛筆の線
        if page.startswith("1"):
            d.line((w * 0.66, h * 0.205, w * 0.92, h * 0.205), fill=RED, width=3)
            d.line((w * 0.06, h * 0.3, w * 0.5, h * 0.3), fill=RED, width=3)
    sign(name, draw, 512, w=700, seed=seed, amount=0.8)


def lists():
    older = []
    for y in range(40, 50):
        older.append((f"昭和{y}年", "全科", f"{(y - 40) * 3000 + 1:06d}〜", f"{2900 + (y * 37) % 400:,}", "保存期間満了・地下書庫"))
    older.append(("", "", "", "", ""))
    older.append(("昭和50年", "全科", "030001〜", "3,610", "新病院へ移送済"))
    older.append(("昭和51年", "全科", "033611〜", "3,742", "新病院へ移送済"))
    older.append(("昭和52年", "全科", "037353〜", "3,801", "新病院へ移送済"))
    older.append(("昭和53年", "全科", "041154〜", "3,955", "新病院へ移送済"))
    older.append(("昭和54年", "全科", "045109〜", "4,020", "新病院へ移送済"))
    older.append(("", "", "", "", ""))
    older.append(("　　　　　　　　　　　　以下 次頁", "", "", "", ""))
    newer = []
    for k, y in enumerate(range(55, 64)):
        newer.append((f"昭和{y}年", "全科", f"{49129 + k * 4300:06d}〜", f"{4100 + (y * 53) % 500:,}", "新病院へ移送済"))
    for k, y in enumerate(range(1, 12)):
        newer.append((f"平成{y}年", "全科", f"{87829 + k * 4600:06d}〜", f"{4500 + (y * 71) % 700:,}", "新病院へ移送済"))
    newer.append(("", "", "", "", ""))
    newer.append(("合計", "", "", "80,128 冊", ""))
    transfer_list("ho_ad_list1", older, "1/2", 32)
    transfer_list("ho_ad_list2", newer, "2/2", 33)


# ---- 守衛室 ----
def diary():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(224, 218, 196))
        mid = w // 2
        d.rectangle((mid - 6, 0, mid + 6, h), fill=(170, 164, 140))
        for x0, label, seed, last in ((20, "平成12年3月30日（木）　天候　曇", 40, False), (mid + 20, "平成12年3月31日（金）　天候　晴", 41, True)):
            pw = mid - 40
            d.text((x0 + pw / 2, 34), "守　衛　日　誌", font=font("mincho", 34), fill=(60, 60, 70), anchor="mm")
            d.rectangle((x0, 62, x0 + pw, h - 24), outline=(110, 124, 150), width=2)
            for k in range(1, 19):
                d.line((x0, 62 + k * 26, x0 + pw, 62 + k * 26), fill=(150, 162, 184), width=1)
            d.line((x0 + 74, 88, x0 + 74, h - 24), fill=(150, 162, 184), width=1)
            pen(d, (x0 + 10, 76), label, "mincho", 20, BLUE, seed)
            rows = (("8:30", "引継ぎ　異常なし"), ("10:00", "搬出業者来院　台帳記入"), ("13:00", "巡回　異常なし"), ("16:00", "巡回　異常なし"),
                    ("19:30", "施錠確認　異常なし")) if not last else \
                   (("7:40", "出勤　引継ぎ　異常なし"), ("9:30", "転院バス到着　患者さん乗車"), ("10:15", "バス出発　見送り"), ("13:00", "市役所　立会い"),
                    ("16:30", "各階巡回　戸締り確認"))
            y = 128
            for k, (t, s) in enumerate(rows):
                pen(d, (x0 + 6, y + 26 * k * 1), t, "gothic", 17, BLUE, seed + k, 1.5, 1.0)
                pen(d, (x0 + 84, y + 26 * k * 1), s, "mincho", 19, BLUE, seed + 10 + k)
            if last:
                y0 = 128 + 26 * 5 + 8
                pen(d, (x0 + 6, y0), "17:40", "gothic", 17, BLUE, 60, 1.5, 1.0)
                pen(d, (x0 + 84, y0), "全館施錠　異常なし", "mincho", 25, BLUE, 61, 1.8, 1.4)
                d.line((x0 + 84, y0 + 20, x0 + 340, y0 + 21), fill=BLUE, width=2)
                hanko(d, (x0 + pw - 52, h - 74), 28, "村田", px=17)
    sign("ho_ad_diary", draw, 512, w=720, seed=42, amount=0.7)


def keys():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(90, 66, 44))
        d.rectangle((16, 16, w - 16, h - 16), fill=(70, 100, 80))
        names = ["正面玄関", "夜間通用", "東口", "薬品庫", "カルテ庫", "医事課", "事務室", "院長室",
                 "屋上", "機械室", "ボイラー", "EV機械", "霊安室", "地下書庫", "配膳室", "倉庫"]
        g = np.random.default_rng(7)
        cw, ch = (w - 60) / 8, (h - 120) / 2
        for i, n in enumerate(names):
            c, r = i % 8, i // 8
            x, y = 30 + cw * (c + 0.5), 80 + ch * r + 30
            d.ellipse((x - 5, y - 5, x + 5, y + 5), fill=(210, 210, 200))
            if g.random() < 0.8:
                d.ellipse((x - 16, y + 12, x + 16, y + 44), outline=(200, 170, 70), width=5)
                d.rectangle((x - 3, y + 44, x + 3, y + 92), fill=(190, 160, 70))
                d.rectangle((x + 3, y + 76, x + 14, y + 82), fill=(190, 160, 70))
            d.rectangle((x - 40, y + ch * 0.62, x + 40, y + ch * 0.62 + 36), fill=(238, 234, 222))
            d.text((x, y + ch * 0.62 + 18), n, font=font("gothic", 18), fill=INK, anchor="mm")
        d.rectangle((40, 22, w - 40, 62), fill=(232, 228, 214))
        d.text((w / 2, 42), "鍵　　　　返却は必ず記帳のこと", font=font("gothic", 26), fill=INK, anchor="mm")
    sign("ho_ad_keys", draw, 512, w=768, seed=43, amount=0.5)


# ---- 棚の中身 ----
def shelf_tex(name, kind, seed, levels=5, w=256, n=512):
    g = np.random.default_rng(seed)

    def draw(d, W, H):
        d.rectangle((0, 0, W, H), fill=(60, 62, 60))
        lh = H / levels
        for k in range(levels):
            y1 = H - k * lh - 8
            y0 = y1 - lh + 14
            d.rectangle((0, y1, W, y1 + 8), fill=(120, 124, 116))
            x = 6
            while x < W - 10:
                if g.random() < 0.06:
                    x += g.integers(14, 40)
                    continue
                bw = int(g.integers(8, 18)) if kind != "bottle" else int(g.integers(22, 34))
                bh = (y1 - y0) * (g.uniform(0.82, 0.98) if kind != "bottle" else g.uniform(0.45, 0.8))
                if kind == "files":
                    col = [(36, 36, 40), (30, 44, 80), (86, 50, 40), (60, 64, 56), (24, 60, 52)][g.integers(0, 5)]
                    d.rectangle((x, y1 - bh, x + bw, y1), fill=col)
                    d.rectangle((x + 2, y1 - bh * 0.7, x + bw - 2, y1 - bh * 0.35), fill=(226, 222, 206))
                    d.line((x + 4, y1 - bh * 0.55, x + bw - 4, y1 - bh * 0.55), fill=(90, 90, 100), width=1)
                elif kind == "books":
                    col = [(120, 40, 36), (36, 60, 100), (40, 80, 56), (150, 120, 60), (50, 40, 36), (170, 160, 130)][g.integers(0, 6)]
                    d.rectangle((x, y1 - bh, x + bw, y1), fill=col)
                    d.rectangle((x, y1 - bh * 0.85, x + bw, y1 - bh * 0.8), fill=(214, 184, 100))
                    d.rectangle((x + 3, y1 - bh * 0.6, x + bw - 3, y1 - bh * 0.3), fill=(220, 210, 180))
                elif kind == "env":
                    d.rectangle((x, y1 - bh, x + bw + 6, y1), fill=(176, 146, 100))
                    d.rectangle((x + 2, y1 - bh * 0.8, x + bw + 4, y1 - bh * 0.6), fill=(232, 226, 210))
                    bw += 6
                else:
                    kindb = g.integers(0, 3)
                    if kindb == 0:
                        d.rectangle((x, y1 - bh, x + bw, y1), fill=(110, 66, 30))
                        d.rectangle((x + bw * 0.3, y1 - bh - 10, x + bw * 0.7, y1 - bh), fill=(40, 30, 24))
                        d.rectangle((x + 3, y1 - bh * 0.7, x + bw - 3, y1 - bh * 0.3), fill=(228, 224, 206))
                    elif kindb == 1:
                        bh2 = (y1 - y0) * 0.5
                        d.rectangle((x, y1 - bh2, x + bw + 6, y1), fill=(226, 224, 216))
                        d.rectangle((x, y1 - bh2 * 0.65, x + bw + 6, y1 - bh2 * 0.35), fill=(60, 110, 160))
                        bw += 6
                    else:
                        d.rectangle((x, y1 - bh, x + bw, y1), fill=(180, 190, 180))
                        d.rectangle((x + 2, y1 - bh * 0.65, x + bw - 2, y1 - bh * 0.35), fill=(236, 230, 214))
                        d.rectangle((x + bw * 0.25, y1 - bh - 8, x + bw * 0.75, y1 - bh), fill=(190, 40, 36))
                x += bw + int(g.integers(0, 3))
    sign(name, draw, n, w=w, seed=seed, amount=0.8)


def goods():
    g = np.random.default_rng(11)

    def draw(d, W, H):
        d.rectangle((0, 0, W, H), fill=(188, 192, 186))
        rows = 4
        rh = H / rows
        for k in range(rows):
            y1 = H - k * rh - 8
            d.rectangle((0, y1, W, y1 + 8), fill=(110, 116, 108))
            x = 10
            while x < W - 30:
                c = [(214, 70, 60), (70, 130, 190), (236, 200, 70), (90, 160, 100), (230, 230, 224), (190, 120, 160)][g.integers(0, 6)]
                bw, bh = int(g.integers(22, 50)), rh * g.uniform(0.35, 0.8)
                d.rectangle((x, y1 - bh, x + bw, y1), fill=c)
                d.rectangle((x + 3, y1 - bh * 0.7, x + bw - 3, y1 - bh * 0.4), fill=(240, 238, 228))
                x += bw + int(g.integers(4, 18))
    sign("ho_ad_goods", draw, 512, w=768, seed=44, amount=0.8)


def mags():
    g = np.random.default_rng(12)

    def draw(d, W, H):
        d.rectangle((0, 0, W, H), fill=(120, 110, 96))
        cols = 4
        cw = W / cols
        for r in range(2):
            for c in range(cols):
                x0, y0 = c * cw + 8, r * H / 2 + 8
                col = [(214, 70, 60), (70, 130, 190), (236, 200, 70), (90, 160, 100), (230, 130, 150), (60, 60, 70)][g.integers(0, 6)]
                d.rectangle((x0, y0, x0 + cw - 16, y0 + H / 2 - 16), fill=col)
                d.rectangle((x0, y0, x0 + cw - 16, y0 + 40), fill=(240, 236, 224))
                d.text((x0 + (cw - 16) / 2, y0 + 20), ["週刊 蒼野", "月刊 家庭の友", "囲碁と将棋", "ゴルフ入門", "女性ライフ", "旅と温泉", "釣りの世界", "健康百科"][r * cols + c],
                       font=font("gothic", 18), fill=INK, anchor="mm")
                d.rectangle((x0 + 14, y0 + 60, x0 + cw - 30, y0 + 140), fill=(250, 244, 230))
    sign("ho_ad_mags", draw, 512, w=768, seed=45, amount=0.7)


def news():
    g = np.random.default_rng(13)

    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(214, 210, 196))
        d.text((w * 0.5, 54), "蒼 野 新 報", font=font("mincho", 70), fill=(30, 30, 30), anchor="mm")
        d.line((20, 100, w - 20, 100), fill=(40, 40, 40), width=3)
        d.text((24, 112), "平成12年3月31日（金）　第31,204号", font=font("gothic", 20), fill=(50, 50, 50))
        d.text((24, 160), "市立病院　きょう閉院", font=font("mincho", 54), fill=(20, 20, 20))
        d.text((24, 238), "35年の歴史に幕　入院患者は新病院へ", font=font("mincho", 28), fill=(30, 30, 30))
        d.rectangle((24, 300, w * 0.4, h * 0.62), fill=(120, 120, 114))
        d.rectangle((w * 0.12, 340, w * 0.3, 470), fill=(176, 176, 168))
        for c in range(4):
            x = 24 + c * (w - 48) / 4
            for k in range(26):
                y = 300 + k * 22 if c else h * 0.66 + k * 22
                if y > h - 26:
                    break
                if c == 0 and y < h * 0.62:
                    continue
                d.rectangle((x if c else 24, y, x + (w - 48) / 4 - 14 - g.integers(0, 40), y + 10), fill=(70, 70, 70))
        for k in range(8):
            d.rectangle((w * 0.43, 300 + k * 22, w * 0.43 + 200, 310 + k * 22), fill=(70, 70, 70))
    sign("ho_ad_news", draw, 512, w=640, seed=46, amount=1.0)


# ---- 掲示 ----
def notice(name, draw, w, seed, amount=0.6):
    sign(name, draw, 512, w=w, seed=seed, amount=amount)


def notices():
    def shop(d, w, h):
        d.rectangle((0, 0, w, h), fill=(30, 74, 140))
        d.rectangle((16, 16, w - 16, h - 16), outline=(236, 236, 230), width=8)
        d.text((w * 0.3, h * 0.5), "売　店", font=font("black", 250), fill=(240, 238, 230), anchor="mm")
        d.text((w * 0.72, h * 0.34), "営業時間", font=font("gothic", 56), fill=(240, 238, 230), anchor="mm")
        d.text((w * 0.72, h * 0.54), "午前9時〜午後5時", font=font("gothic", 56), fill=(240, 238, 230), anchor="mm")
        d.text((w * 0.72, h * 0.74), "日曜・祝日は休み", font=font("gothic", 44), fill=(220, 220, 214), anchor="mm")
    notice("ho_ad_shop", shop, 1536, 47)

    def shop2(d, w, h):
        d.rectangle((0, 0, w, h), fill=(238, 236, 224))
        d.text((w / 2, h * 0.14), "お知らせ", font=font("mincho", 56), fill=INK, anchor="mm")
        for k, t in enumerate(("売店は　3月31日（金）をもちまして", "閉店いたします。", "", "長い間のご愛顧", "まことにありがとうございました。")):
            d.text((w / 2, h * (0.32 + k * 0.12)), t, font=font("mincho", 32), fill=INK, anchor="mm")
        d.text((w * 0.9, h * 0.92), "売店", font=font("mincho", 32), fill=INK, anchor="rm")
    notice("ho_ad_shop2", shop2, 700, 48)

    def visit(d, w, h):
        d.rectangle((0, 0, w, h), fill=(240, 238, 228))
        d.rectangle((14, 14, w - 14, h - 14), outline=(40, 90, 70), width=8)
        d.text((w / 2, h * 0.17), "面 会 時 間", font=font("black", 74), fill=(40, 90, 70), anchor="mm")
        d.text((w / 2, h * 0.38), "午後1時 〜 午後8時", font=font("gothic", 60), fill=INK, anchor="mm")
        for k, t in enumerate(("面会の方は受付で「面会票」にご記入のうえ", "名札をお受け取りください。", "鉢植えの花、生ものの持ち込みはご遠慮ください。", "小児の面会は病室までとさせていただきます。")):
            d.text((w / 2, h * (0.56 + k * 0.1)), t, font=font("gothic", 27), fill=INK, anchor="mm")
        d.text((w / 2, h * 0.94), "蒼野市立病院", font=font("gothic", 26), fill=(90, 90, 90), anchor="mm")
    notice("ho_ad_visit", visit, 720, 49)

    def night(d, w, h):
        d.rectangle((0, 0, w, h), fill=(236, 234, 224))
        d.rectangle((0, 0, w, h * 0.3), fill=(34, 66, 120))
        d.text((w / 2, h * 0.15), "夜間・休日通用口", font=font("black", 62), fill=(240, 238, 230), anchor="mm")
        for k, t in enumerate(("診療時間外の御用の方は", "窓口のベルを押してください。", "", "救急の方は 東の救急入口へ")):
            d.text((w / 2, h * (0.45 + k * 0.13)), t, font=font("gothic", 34), fill=INK, anchor="mm")
        d.text((w / 2, h * 0.93), "守衛室", font=font("gothic", 30), fill=(80, 80, 80), anchor="mm")
    notice("ho_ad_night", night, 640, 50)

    def menu(d, w, h):
        d.rectangle((0, 0, w, h), fill=(30, 60, 48))
        d.rectangle((0, 0, w, h), outline=(120, 86, 52), width=22)
        d.text((w / 2, h * 0.14), "本日の定食", font=font("mincho", 52), fill=(232, 232, 224), anchor="mm")
        items = (("A定食　焼魚", "350円"), ("B定食　とんかつ", "400円"), ("カレーライス", "300円"), ("うどん・そば", "250円"), ("ラーメン", "300円"), ("コーヒー", "100円"))
        for k, (t, p) in enumerate(items):
            y = h * (0.3 + k * 0.115)
            d.text((w * 0.12, y), t, font=font("gothic", 38), fill=(232, 232, 224), anchor="lm")
            d.text((w * 0.88, y), p, font=font("gothic", 38), fill=(232, 232, 224), anchor="rm")
        d.text((w / 2, h * 0.95), "3月31日は 昼のみ営業します", font=font("gothic", 26), fill=(214, 214, 150), anchor="mm")
    notice("ho_ad_menu", menu, 640, 51, 0.4)

    def ticket(d, w, h):
        d.rectangle((0, 0, w, h), fill=(150, 150, 142))
        d.rectangle((16, 16, w - 16, h - 16), fill=(196, 196, 186))
        d.text((w / 2, 46), "食　券", font=font("gothic", 38), fill=INK, anchor="mm")
        names = ("A定食", "B定食", "カレー", "うどん", "そば", "ラーメン", "ごはん", "コーヒー")
        prices = ("350", "400", "300", "250", "250", "300", "100", "100")
        for i in range(8):
            c, r = i % 2, i // 2
            x, y = 40 + c * (w - 80) / 2, 90 + r * 96
            d.rectangle((x, y, x + (w - 80) / 2 - 14, y + 78), fill=(238, 232, 214), outline=(60, 60, 60), width=3)
            d.text((x + 10, y + 24), names[i], font=font("gothic", 24), fill=INK, anchor="lm")
            d.text((x + 10, y + 56), prices[i] + "円", font=font("gothic", 22), fill=RED, anchor="lm")
        d.rectangle((w * 0.3, h - 76, w * 0.7, h - 38), fill=(30, 30, 30))
        d.text((w * 0.5, h - 57), "コインを入れてください", font=font("gothic", 15), fill=(120, 120, 110), anchor="mm")
    notice("ho_ad_ticket", ticket, 400, 52, 0.5)

    def board(d, w, h):
        d.rectangle((0, 0, w, h), fill=(224, 226, 222))
        d.rectangle((0, 0, w, h), outline=(120, 124, 120), width=14)
        d.text((w / 2, 52), "医　局　在　室　表", font=font("gothic", 44), fill=INK, anchor="mm")
        names = ["院長", "内科 田中", "内科 佐伯", "外科 吉岡", "外科 高橋", "整形 大塚", "小児 森", "産婦 岩崎"]
        for i, n in enumerate(names):
            y = 100 + i * 46
            d.line((30, y + 36, w - 30, y + 36), fill=(150, 154, 150), width=2)
            d.text((50, y + 14), n, font=font("gothic", 28), fill=INK, anchor="lm")
            for k, (t, col) in enumerate((("在", (60, 130, 80)), ("外来", (60, 100, 170)), ("手術", (190, 120, 40)), ("不在", (150, 60, 60)))):
                x = w * 0.42 + k * 80
                d.rectangle((x, y + 2, x + 66, y + 30), outline=(150, 154, 150), width=1)
                if t == "不在":
                    d.rectangle((x + 2, y + 4, x + 64, y + 28), fill=col)
                    d.text((x + 33, y + 16), t, font=font("gothic", 18), fill=(236, 236, 230), anchor="mm")
        d.text((w / 2, h - 28), "4月1日付　蒼野市民医療センターへ異動", font=font("gothic", 22), fill=RED, anchor="mm")
    notice("ho_ad_drboard", board, 740, 53, 0.4)

    def schedule(d, w, h):
        d.rectangle((0, 0, w, h), fill=(240, 238, 226))
        d.text((w / 2, h * 0.09), "移転作業日程", font=font("gothic", 40), fill=INK, anchor="mm")
        d.line((30, h * 0.16, w - 30, h * 0.16), fill=INK, width=4)
        rows = (("3月20日（月）", "入院患者の転院開始"), ("3月25日（土）", "薬品・検査試薬の搬出"), ("3月27日（月）", "診療録の搬出（医事課）"), ("3月28日（火）", "医療機器・検査機器の搬出"),
                ("3月29日（水）", "事務・医局の備品搬出"), ("3月30日（木）", "病棟・厨房の片付け"), ("3月31日（金）", "最後の患者転院　閉院"))
        for k, (a, b) in enumerate(rows):
            y = h * (0.26 + k * 0.1)
            last = k == len(rows) - 1
            d.text((40, y), a, font=font("gothic", 25), fill=RED if last else INK, anchor="lm")
            d.text((w * 0.34, y), b, font=font("gothic", 25), fill=RED if last else INK, anchor="lm")
            d.line((30, y + h * 0.05, w - 30, y + h * 0.05), fill=(170, 170, 160), width=1)
        for k in range(3):
            d.line((w * 0.33, h * (0.26 + k * 0.1) + 2, w - 60, h * (0.26 + k * 0.1) + 2), fill=(90, 90, 90), width=2)
        d.text((w - 40, h * 0.96), "事務長", font=font("gothic", 24), fill=INK, anchor="rm")
    notice("ho_ad_schedule", schedule, 640, 54, 0.8)

    def exit_(d, w, h):
        d.rectangle((0, 0, w, h), fill=(20, 110, 70))
        d.rectangle((10, 10, w - 10, h - 10), outline=(236, 240, 230), width=6)
        cx = w * 0.22
        d.ellipse((cx - 12, h * 0.2, cx + 12, h * 0.2 + 24), fill=(240, 240, 232))
        d.line((cx, h * 0.2 + 30, cx + 10, h * 0.62), fill=(240, 240, 232), width=12)
        d.line((cx + 4, h * 0.34, cx - 34, h * 0.5), fill=(240, 240, 232), width=9)
        d.line((cx + 6, h * 0.4, cx + 40, h * 0.34), fill=(240, 240, 232), width=9)
        d.line((cx + 10, h * 0.62, cx - 24, h * 0.86), fill=(240, 240, 232), width=11)
        d.line((cx + 10, h * 0.62, cx + 38, h * 0.82), fill=(240, 240, 232), width=11)
        d.text((w * 0.62, h * 0.5), "非常口", font=font("black", 74), fill=(240, 240, 232), anchor="mm")
    notice("ho_ad_exit", exit_, 768, 55, 0.4)

    def phone(d, w, h):
        d.rectangle((0, 0, w, h), fill=(40, 120, 70))
        d.rectangle((24, 24, w - 24, h * 0.34), fill=(210, 214, 200))
        d.text((w / 2, h * 0.19), "公衆電話", font=font("gothic", 42), fill=INK, anchor="mm")
        d.rectangle((w * 0.12, h * 0.4, w * 0.62, h * 0.52), fill=(26, 40, 30))
        d.rectangle((w * 0.7, h * 0.4, w * 0.88, h * 0.43), fill=(20, 20, 20))
        for r in range(4):
            for c in range(3):
                x, y = w * (0.16 + c * 0.17), h * (0.58 + r * 0.075)
                d.rounded_rectangle((x, y, x + w * 0.13, y + h * 0.055), radius=6, fill=(222, 222, 214))
        d.rectangle((w * 0.66, h * 0.6, w * 0.88, h * 0.66), fill=(214, 214, 204))
        d.text((w * 0.77, h * 0.63), "10円 100円", font=font("gothic", 14), fill=INK, anchor="mm")
        d.rectangle((w * 0.68, h * 0.7, w * 0.88, h * 0.78), fill=(30, 30, 30))
        d.text((w * 0.78, h * 0.82), "テレホンカード", font=font("gothic", 14), fill=(236, 236, 230), anchor="mm")
    notice("ho_ad_phone", phone, 300, 56, 0.6)

    def dirs(d, w, h):
        d.rectangle((0, 0, w, h), fill=(34, 66, 120))
        d.rectangle((10, 10, w - 10, h - 10), outline=(236, 236, 230), width=5)
        for k, (t, a) in enumerate((("病棟　事務室・医局", "↑"), ("外来棟　玄関", "↓"))):
            y = h * (0.28 + k * 0.44)
            d.text((w * 0.14, y), a, font=font("black", 110), fill=(240, 238, 230), anchor="mm")
            d.text((w * 0.58, y), t, font=font("black", 52), fill=(240, 238, 230), anchor="mm")
    notice("ho_ad_dir", dirs, 1024, 57, 0.5)

    def dirs2(d, w, h):
        d.rectangle((0, 0, w, h), fill=(34, 66, 120))
        d.rectangle((10, 10, w - 10, h - 10), outline=(236, 236, 230), width=5)
        for k, (t, a) in enumerate((("外来棟　玄関", "↑"), ("病棟　事務室・医局", "↓"))):
            y = h * (0.28 + k * 0.44)
            d.text((w * 0.14, y), a, font=font("black", 110), fill=(240, 238, 230), anchor="mm")
            d.text((w * 0.58, y), t, font=font("black", 52), fill=(240, 238, 230), anchor="mm")
    notice("ho_ad_dir2", dirs2, 1024, 58, 0.5)


# ---- 品物 ----
def locker():
    def draw(d, W, H):
        d.rectangle((0, 0, W, H), fill=(62, 70, 64))
        n = 4
        cw = W / n
        for k in range(n):
            x = k * cw
            d.rectangle((x + 3, 4, x + cw - 3, H - 14), fill=(124, 138, 126))
            d.rectangle((x + 8, 10, x + cw - 8, H - 20), outline=(98, 110, 100), width=2)
            for s in range(7):
                y = 30 + s * 11
                d.rectangle((x + cw * 0.22, y, x + cw * 0.78, y + 4), fill=(48, 54, 50))
            for s in range(3):
                y = H - 90 + s * 11
                d.rectangle((x + cw * 0.22, y, x + cw * 0.78, y + 4), fill=(48, 54, 50))
            d.rectangle((x + cw * 0.62, H * 0.5, x + cw * 0.76, H * 0.5 + 34), fill=(196, 198, 190))
            d.rectangle((x + cw * 0.18, 150, x + cw * 0.6, 178), fill=(232, 228, 214))
            d.text((x + cw * 0.39, 164), ["山田", "佐藤", "鈴木", "高木"][k], font=font("gothic", 12), fill=INK, anchor="mm")
    sign("ho_ad_locker", draw, 512, w=341, seed=58, amount=1.0)


def carton():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(176, 142, 96))
        d.rectangle((0, h * 0.44, w, h * 0.54), fill=(150, 112, 70))
        d.rectangle((w * 0.06, h * 0.08, w * 0.5, h * 0.3), fill=(196, 160, 112))
        d.text((w * 0.28, h * 0.19), "輸液 500ml", font=font("gothic", 28), fill=(40, 40, 120), anchor="mm")
        d.text((w * 0.7, h * 0.74), "天地無用", font=font("black", 38), fill=(180, 40, 30), anchor="mm")
        d.text((w * 0.3, h * 0.78), "蒼野薬品㈱", font=font("gothic", 24), fill=(50, 50, 50), anchor="mm")
    sign("ho_ad_carton", draw, 256, seed=59, amount=0.9)


def film():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(190, 196, 190))
        d.rectangle((22, 22, w - 22, h - 22), fill=(10, 12, 14))
        cx = w / 2
        for s in (-1, 1):
            d.ellipse((cx + s * w * 0.2 - w * 0.17, h * 0.2, cx + s * w * 0.2 + w * 0.17, h * 0.74), fill=(60, 66, 72))
        d.rectangle((cx - 9, h * 0.1, cx + 9, h * 0.9), fill=(190, 196, 200))
        d.ellipse((cx - w * 0.04, h * 0.5, cx + w * 0.2, h * 0.8), fill=(150, 156, 160))
        for k in range(8):
            y = h * 0.2 + k * h * 0.075
            for s in (-1, 1):
                d.arc((cx + (s - 1) * w * 0.36 - 4, y - 30, cx + (s + 1) * w * 0.36 + 4, y + 90), 200 if s < 0 else -20, 340 if s < 0 else 160, fill=(170, 176, 182), width=5)
        d.line((cx - w * 0.3, h * 0.2, cx - 8, h * 0.28), fill=(200, 206, 210), width=6)
        d.line((cx + w * 0.3, h * 0.2, cx + 8, h * 0.28), fill=(200, 206, 210), width=6)
        d.rectangle((34, 34, w * 0.33, 80), fill=(214, 214, 206))
        d.text((42, 57), "H12.03.28 胸部正面", font=font("gothic", 14), fill=INK, anchor="lm")
        d.text((w - 40, h - 50), "R", font=font("gothic", 28), fill=(220, 220, 214), anchor="rm")
    sign("ho_ad_film", draw, 512, w=400, seed=60, amount=0.4)


def paintings():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(110, 90, 50))
        d.rectangle((26, 26, w - 26, h - 26), fill=(156, 188, 214))
        d.polygon([(26, h * 0.62), (w * 0.3, h * 0.3), (w * 0.52, h * 0.55), (w * 0.72, h * 0.28), (w - 26, h * 0.6), (w - 26, h - 26), (26, h - 26)], fill=(76, 110, 100))
        d.polygon([(w * 0.58, h * 0.32), (w * 0.72, h * 0.28), (w * 0.84, h * 0.45), (w * 0.72, h * 0.4)], fill=(236, 238, 236))
        d.rectangle((26, h * 0.7, w - 26, h - 26), fill=(70, 110, 160))
        d.ellipse((w * 0.14, h * 0.1, w * 0.26, h * 0.1 + w * 0.12), fill=(240, 232, 190))
    sign("ho_ad_paint", draw, 512, w=700, seed=61, amount=0.6)


def cert():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(150, 120, 60))
        d.rectangle((18, 18, w - 18, h - 18), fill=(238, 232, 214))
        d.rectangle((38, 38, w - 38, h - 38), outline=(120, 90, 40), width=4)
        d.text((w / 2, h * 0.17), "感　謝　状", font=font("mincho", 62), fill=(40, 30, 30), anchor="mm")
        d.text((w * 0.14, h * 0.34), "蒼野市立病院　殿", font=font("mincho", 32), fill=(40, 30, 30), anchor="lm")
        for k, t in enumerate(("貴院は開院以来、地域医療の", "充実と市民の健康増進に尽力され", "その功績はまことに顕著であります", "ここに深く感謝の意を表します")):
            d.text((w * 0.5, h * (0.47 + k * 0.095)), t, font=font("mincho", 22), fill=(40, 30, 30), anchor="mm")
        d.text((w * 0.82, h * 0.88), "蒼野県知事", font=font("mincho", 22), fill=(40, 30, 30), anchor="rm")
        hanko(d, (w * 0.86, h * 0.88), 30, "印", px=26)
    sign("ho_ad_cert", draw, 512, w=720, seed=62, amount=0.6)


def portraits():
    def draw(d, w, h):
        d.rectangle((0, 0, w, h), fill=(80, 60, 40))
        d.rectangle((16, 16, w - 16, h - 16), fill=(220, 206, 176))
        d.text((w / 2, 52), "歴代院長", font=font("mincho", 46), fill=(40, 30, 30), anchor="mm")
        for k, (t, y) in enumerate((("初代　昭和40年", "岡部 正雄"), ("2代　昭和52年", "水野 英一"), ("3代　平成 4年", "三好 剛"))):
            cx = w * (0.2 + 0.3 * k)
            d.rectangle((cx - 90, 100, cx + 90, 310), fill=(150, 140, 124), outline=(60, 50, 40), width=4)
            d.ellipse((cx - 36, 140, cx + 36, 222), fill=(190, 180, 164))
            d.pieslice((cx - 78, 214, cx + 78, 400), 180, 360, fill=(60, 60, 64))
            d.polygon([(cx - 14, 214), (cx + 14, 214), (cx, 260)], fill=(230, 230, 224))
            d.text((cx, 336), t, font=font("mincho", 20), fill=(40, 30, 30), anchor="mm")
            d.text((cx, 366), y, font=font("mincho", 26), fill=(40, 30, 30), anchor="mm")
    sign("ho_ad_portrait", draw, 512, w=1024, seed=63, amount=0.9)


def carpet():
    n = 256
    p = size(photo("dirty_carpet"), n)
    g = gray(p)
    img = tint(g / g.mean(), [0.26, 0.11, 0.11])
    img = mix(img, img * np.array([0.7, 0.62, 0.5]), base.stains(n, seed=64) * 0.8)
    save("ho_ad_carpet", img)


def room_plates():
    # 廊下に突き出す室名札。ho_sign_* と同じ、緑に彫った白い札
    names = {"director": "院長室", "reception": "応接室", "office": "事務室", "medrec": "医事課", "chart": "カルテ庫", "shop": "売店", "visit": "面会受付",
             "lab": "検体検査", "xray": "読影室", "pharm": "薬品庫", "guard": "守衛室", "doctors": "医局", "canteen": "職員食堂",
             "serving": "配膳室", "wc": "便所", "locker": "更衣室", "store": "倉庫"}
    for key, t in names.items():
        def draw(d, w, h, t=t):
            d.rectangle((0, 0, w, h), fill=(40, 70, 60))
            d.rectangle((8, 8, w - 8, h - 8), fill=(236, 234, 224))
            px = int(w * 0.8 / max(2, len(t)))
            px = min(px, int(h * 0.5))
            d.text((w / 2, h * 0.5), t, font=font("engrave", px), fill=(30, 70, 56), anchor="mm")
        sign(f"ho_ad_pl_{key}", draw, 128, seed=len(key), amount=0.6)


def main():
    tag()
    lists()
    diary()
    keys()
    shelf_tex("ho_ad_files", "files", 70)
    shelf_tex("ho_ad_books", "books", 71)
    shelf_tex("ho_ad_env", "env", 72)
    shelf_tex("ho_ad_bottles", "bottle", 73, 4, 256, 512)
    goods()
    mags()
    news()
    notices()
    locker()
    carton()
    film()
    paintings()
    cert()
    portraits()
    carpet()
    room_plates()


if __name__ == "__main__":
    main()
