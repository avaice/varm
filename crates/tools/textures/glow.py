#!/usr/bin/env python3
# 自分で光る材質の、光る所の絵（<材質>.glow.png、白い所が光る）を作る。リポジトリ直下で実行する
#   python3 crates/tools/textures/glow.py
# 光る強さは materials.json の light。模様の全体が光る材質（看板、ネオン、障子など）には、この絵はいらない。
# 場所は、模様の左上を 0、右下を 1 とした四角（左、上、右、下）と、光る割合で書く
import os

from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
SIDE = 256

# 店の奥の灯りと、自販機の見本の棚
SHELF = [(.077, .02, .90, .55, 1), (.077, .55, .715, .635, 1)]
CANS = [(.044, .016, .956, .065, 1), (.077, .07, .93, .625, 1), (.08, .66, .945, .69, .6)]
RECTS = {
    "st_vending": SHELF,
    "st_bakery": [(0, .155, 1, .76, 1), (0, .76, .265, .80, 1), (.775, .76, 1, .80, 1)],
    "st_store": [(0, .157, 1, .828, 1)],
    "st_market": [(.02, .131, .98, .806, 1)],
    "st_counter": [(.015, .10, .985, .684, 1)],
    "st_shopdoor": [(.0335, .052, .465, .954, 1), (.537, .052, .963, .954, 1)],
    "hl_vending_0": CANS,
    "hl_vending_1": CANS,
    "hl_shop": [(0, .11, 1, .62, 1)],
    "hl_ev_door": [(.363, .04, .635, .113, 1)],
    "xm_tram": [(.027, .657, .195, .86, 1), (.2165, .657, .381, .86, 1), (.41, .613, .59, .89, 1), (.619, .657, .7835, .86, 1), (.805, .657, .971, .86, 1)],
}


# CHRISTMAS の家の壁（christmas.swift の facade と同じ寸法）。階と列ごとの窓が、灯りの窓（1）、カーテン越し（0.3）、暗い窓（0）
def facade(low, high, frame, lights):
    rects = []
    for i, light in enumerate(lights):
        bay, storey = i // 2, i % 2
        x, y = bay * 3.2 + 1.6, 6.4 - storey * 3.2
        rects.append(((x - .6 + frame) / 6.4, (y - high + frame) / 6.4, (x + .6 - frame) / 6.4, (y - low - frame) / 6.4, light))
    return rects


RECTS["xm_facade_a"] = facade(.9, 2.5, .07, (0, 1, .3, 1))
RECTS["xm_facade_b"] = facade(.9, 2.5, .07, (1, 0, 0, .3))
RECTS["xm_facade_c"] = facade(.96, 2.56, .07, (.3, 0, 1, 0))
RECTS["xm_rathaus"] = facade(.8, 2.7, .06, (0, 1, 1, 0))

# 光る管（ネオン管、LED の線）の色。1 色だけの小さな絵
TUBES = {"pink": (255, 40, 140), "violet": (138, 56, 255), "cyan": (24, 190, 255), "amber": (255, 80, 8), "red": (255, 30, 26), "white": (255, 228, 190), "gold": (255, 186, 84)}

if __name__ == "__main__":
    for name, rects in RECTS.items():
        image = Image.new("L", (SIDE, SIDE))
        draw = ImageDraw.Draw(image)
        for x0, y0, x1, y1, light in rects:
            # 値は sRGB で書くので、光る割合を暗い側へ直す
            draw.rectangle([round(x0 * SIDE), round(y0 * SIDE), round(x1 * SIDE) - 1, round(y1 * SIDE) - 1], fill=round(light ** (1 / 2.2) * 255))
        image.convert("RGB").save(os.path.join(HERE, name + ".glow.png"), optimize=True)
        print(name)
    for name, color in TUBES.items():
        Image.new("RGB", (16, 16), color).save(os.path.join(HERE, f"glow_{name}.png"), optimize=True)
