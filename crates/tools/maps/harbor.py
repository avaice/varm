#!/usr/bin/env python3
# HARBOR（潮見埠頭）のマップを作る。リポジトリ直下で実行する
#   python3 crates/tools/maps/harbor.py
# harbor.json と docs/harbor-layout.svg を書く
import json
import os

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "../../..")

solids = []
areas = []


def r(v):
    return round(v, 4)


def box(material, x, y, z, rotate=None, panel=None):
    solid = {"type": "box", "material": material, "min": [r(x[0]), r(y[0]), r(z[0])], "max": [r(x[1]), r(y[1]), r(z[1])]}
    if rotate:
        solid["rotate"] = rotate
    if panel:
        solid["panel"] = panel
    solids.append(solid)


def cylinder(material, start, end, radius, sides=10):
    solids.append({"type": "cylinder", "material": material, "from": [r(v) for v in start], "to": [r(v) for v in end], "radius": radius, "sides": sides})


def girder(material, start, end, width=0.2, height=0.3):
    solids.append({"type": "girder", "material": material, "from": [r(v) for v in start], "to": [r(v) for v in end], "width": width, "height": height})


def stairs(material, x, y, z, up, steps):
    solids.append({"type": "stairs", "material": material, "min": [x[0], y[0], z[0]], "max": [x[1], y[1], z[1]], "up": up, "steps": steps})


def lamp(x, y, z, size=(1.6, 0.3), color=(15, 16, 17), hang=None):
    solids.append({"type": "lamp", "material": "steel", "center": [x, y, z], "size": list(size), "color": list(color)})
    if hang:
        for dx in (-size[0] * 0.35, size[0] * 0.35):
            cylinder("steel", (x + dx, y + 0.09, z), (x + dx, hang, z), 0.015, 4)


# 人のいる空間。床も張る
free = []


def space(name, x, z, ground, top=12.0):
    free.append((name, x, z))
    areas.append({"name": name, "min": [x[0], -0.5, z[0]], "max": [x[1], top, z[1]]})
    if ground:
        box(ground, x, (-0.3, 0), z)


blocks = []


# 中の詰まった建物。上に笠木を載せる
def block(material, x, z, height, cap=True):
    blocks.append((x, z))
    box(material, x, (0, height), z)
    if cap:
        box("floor", (x[0] - 0.12, x[1] + 0.12), (height, height + 0.28), (z[0] - 0.12, z[1] + 0.12))


# 壁に貼る薄い板。at は壁の面の上の中心、facing は板の向く方
def plate(material, at, width, height, facing, thick=0.05):
    x, y, z = at
    ys = (y - height / 2, y + height / 2)
    if facing in ("+z", "-z"):
        sign = 1 if facing == "+z" else -1
        zs = sorted((z - sign * 0.03, z + sign * thick))
        box(material, (x - width / 2, x + width / 2), ys, zs)
    else:
        sign = 1 if facing == "+x" else -1
        xs = sorted((x - sign * 0.03, x + sign * thick))
        box(material, xs, ys, (z - width / 2, z + width / 2))


# 横長の看板。正方形の模様 <material>_0 … を、見て左から count 枚並べる
def banner(material, count, at, width, height, facing, thick=0.05):
    x, y, z = at
    for i in range(count):
        along = (i + 0.5) / count * width - width / 2
        if facing == "+z":
            plate(f"{material}_{i}", (x - along, y, z), width / count, height, facing, thick)
        elif facing == "-z":
            plate(f"{material}_{i}", (x + along, y, z), width / count, height, facing, thick)
        elif facing == "+x":
            plate(f"{material}_{i}", (x, y, z + along), width / count, height, facing, thick)
        else:
            plate(f"{material}_{i}", (x, y, z - along), width / count, height, facing, thick)


def door(at, facing):
    plate("hb_door", (at[0], 1.05, at[1]), 1.0, 2.1, facing)


def shutter(at, width, height, facing):
    plate("st_shutter", (at[0], height / 2, at[1]), width, height, facing, 0.04)
    plate("steel", (at[0], height + 0.15, at[1]), width + 0.3, 0.3, facing, 0.12)


# 壁を伝う管
def pipe(x, z, top, radius=0.06):
    cylinder("steel", (x, 0, z), (x, top, z), radius, 6)


# 壁の高い所の室外機
def cooler(at, facing, y=2.7):
    x, z = at
    deep = 0.36
    if facing in ("+z", "-z"):
        sign = 1 if facing == "+z" else -1
        box("st_inox", (x - 0.42, x + 0.42), (y, y + 0.62), sorted((z, z + sign * deep)))
        box("steel", (x - 0.46, x + 0.46), (y - 0.06, y), sorted((z, z + sign * (deep + 0.04))))
    else:
        sign = 1 if facing == "+x" else -1
        box("st_inox", sorted((x, x + sign * deep)), (y, y + 0.62), (z - 0.42, z + 0.42))
        box("steel", sorted((x, x + sign * (deep + 0.04))), (y - 0.06, y), (z - 0.46, z + 0.46))


# 20 フィートのコンテナ。(x, z) は小さい側の角、axis は長い向き。扉は正の側の端
def container(color, x, z, axis, y=0.0, length=6.06):
    wide, tall = 2.44, 2.59
    lx, lz = (length, wide) if axis == "x" else (wide, length)
    box("hb_cont_" + color, (x, x + lx), (y, y + tall), (z, z + lz))
    # 四隅の柱
    for cx in (x, x + lx):
        for cz in (z, z + lz):
            box("steel", (cx - 0.07, cx + 0.07), (y + 0.01, y + tall + 0.02), (cz - 0.07, cz + 0.07))
    middle = y + tall / 2
    if axis == "x":
        plate("hb_cdoor_" + color, (x + lx, middle, z + wide / 2), 2.28, 2.5, "+x", 0.03)
        sides = (("+z", z + lz, x, 0.8), ("-z", z, x, 0.0))
    else:
        plate("hb_cdoor_" + color, (x + wide / 2, middle, z + lz), 2.28, 2.5, "+z", 0.03)
        sides = (("+x", x + lx, z, 0.0), ("-x", x, z, 0.8))
    # 側面の社名。波板の模様（1.6 m 周期）とつながる位置にだけ貼れる
    top = int((y + 2.3) / 1.6) * 1.6
    if top - 0.8 < y + 0.5:
        return
    for facing, at, start, phase in sides:
        centre = start + (length - 2.4) / 2
        first = round((centre - phase) / 1.6) * 1.6 + phase
        if first < start + 0.15 or first + 2.4 > start + length - 0.15:
            continue
        if facing in ("+z", "-z"):
            banner("hb_logo_" + color, 3, (first + 1.2, top - 0.4, at), 2.4, 0.8, facing, 0.012)
        else:
            banner("hb_logo_" + color, 3, (at, top - 0.4, first + 1.2), 2.4, 0.8, facing, 0.012)


def crate(x, z, size=1.2, y=0.0, turn=0, height=None):
    box("crate", (x, x + size), (y, y + (height or size)), (z, z + size), [0, turn, 0] if turn else None)


def drum(x, z, y=0.0):
    cylinder("drum", (x, y, z), (x, y + 0.88, z), 0.29, 12)


def pallet(x, z, y=0.0, axis="x"):
    lx, lz = (1.2, 1.0) if axis == "x" else (1.0, 1.2)
    box("st_oak", (x, x + lx), (y + 0.1, y + 0.14), (z, z + lz))
    for i in range(3):
        if axis == "x":
            box("st_oak", (x, x + lx), (y, y + 0.1), (z + i * 0.45, z + i * 0.45 + 0.1))
        else:
            box("st_oak", (x + i * 0.45, x + i * 0.45 + 0.1), (y, y + 0.1), (z, z + lz))


# 魚箱を count 段に積む。(x, z) は角。箱とふたを分けて、ふたに荷札を貼る
def fish(x, z, count, y=0.0, axis="x"):
    lx, lz = (0.9, 0.6) if axis == "x" else (0.6, 0.9)
    for i in range(count):
        shift = 0.03 if i % 2 else 0.0
        low = y + i * 0.42
        box("hb_fish", (x + shift, x + lx + shift), (low, low + 0.33), (z, z + lz))
        box("hb_fish_lid", (x + shift - 0.008, x + lx + shift + 0.008), (low + 0.33, low + 0.42), (z - 0.008, z + lz + 0.008))


# 樹脂の魚かごを count 段に積む
def tote(color, x, z, count, y=0.0, axis="x"):
    lx, lz = (0.8, 0.55) if axis == "x" else (0.55, 0.8)
    for i in range(count):
        shift = 0.02 if i % 2 else 0.0
        box("hb_tote_" + color, (x + shift, x + lx + shift), (y + i * 0.3, y + i * 0.3 + 0.3), (z, z + lz))


# 消火器の箱
def extinguisher(at, facing):
    plate("hb_fire", (at[0], 0.75, at[1]), 0.3, 0.6, facing, 0.16)


# パレットに魚箱を 2 列
def fish_pallet(x, z, count, axis="x"):
    pallet(x, z, 0.0, axis)
    if axis == "x":
        fish(x + 0.13, z + 0.05, count, 0.14, "z")
        fish(x + 0.5, z + 0.05, max(1, count - 1), 0.14, "z")
    else:
        fish(x + 0.05, z + 0.13, count, 0.14, "x")
        fish(x + 0.05, z + 0.5, max(1, count - 1), 0.14, "x")


def bollard(x, z):
    cylinder("hb_hazard", (x, 0, z), (x, 0.5, z), 0.2, 10)
    cylinder("steel", (x, 0.5, z), (x, 0.56, z), 0.27, 10)


# 地面に塗った線
def line(material, x, z):
    box(material, x, (0, 0.012), z)


def outline(material, x, z, wide=0.12):
    line(material, (x[0], x[1]), (z[0], z[0] + wide))
    line(material, (x[0], x[1]), (z[1] - wide, z[1]))
    line(material, (x[0], x[0] + wide), (z[0] + wide, z[1] - wide))
    line(material, (x[1] - wide, x[1]), (z[0] + wide, z[1] - wide))


def wheel(x, z, axis, radius=0.3, wide=0.2):
    if axis == "x":
        cylinder("st_asphalt", (x, radius, z), (x + wide, radius, z), radius, 10)
    else:
        cylinder("st_asphalt", (x, radius, z), (x, radius, z + wide), radius, 10)


# 軽トラック。(x, z) は角、axis は車の向き、nose は運転席が正の側か
def kei(x, z, axis, nose):
    long, wide = 3.3, 1.45
    def part(material, a, y, b):
        a = a if nose else (long - a[1], long - a[0])
        if axis == "x":
            box(material, (x + a[0], x + a[1]), y, (z + b[0], z + b[1]))
        else:
            box(material, (x + b[0], x + b[1]), y, (z + a[0], z + a[1]))
    part("st_white", (2.1, 3.3), (0.42, 1.25), (0, wide))  # 運転席の下
    part("st_white", (2.2, 3.15), (1.25, 1.82), (0.04, wide - 0.04))
    part("hb_navy", (3.14, 3.18), (1.3, 1.74), (0.1, wide - 0.1))  # 前の窓
    part("steel", (0, 2.1), (0.5, 0.62), (0, wide))  # 荷台
    part("st_white", (0, 2.1), (0.62, 0.92), (0, 0.05))
    part("st_white", (0, 2.1), (0.62, 0.92), (wide - 0.05, wide))
    part("st_white", (0, 0.05), (0.62, 0.92), (0.05, wide - 0.05))
    part("st_white", (2.05, 2.1), (0.62, 1.25), (0.05, wide - 0.05))
    part("hb_tarp", (0.2, 1.9), (0.62, 1.12), (0.12, wide - 0.12))  # 荷物
    for a in (0.45, 2.55):
        for b in (0.0, wide - 0.2):
            a2 = a if nose else long - a
            if axis == "x":
                wheel(x + a2, z + b, "z")
            else:
                wheel(x + b, z + a2, "x")


# 箱形のトラック。x の向きに置き、運転席は -x 側
def truck(x, z):
    box("st_white", (x, x + 1.55), (0.5, 2.25), (z, z + 2.3))
    box("hb_navy", (x - 0.03, x + 0.02), (1.35, 2.05), (z + 0.15, z + 2.15))
    box("steel", (x - 0.1, x + 0.3), (0.35, 0.6), (z - 0.03, z + 2.33))  # バンパー
    box("hb_cont_gray", (x + 1.7, x + 6.2), (0.85, 3.05), (z - 0.05, z + 2.35))
    box("steel", (x + 0.3, x + 6.1), (0.55, 0.85), (z + 0.5, z + 1.8))  # 車台
    for wx in (x + 0.9, x + 4.6, x + 5.3):
        for wz in (z + 0.02, z + 2.0):
            cylinder("st_asphalt", (wx, 0.42, wz), (wx, 0.42, wz + 0.28), 0.42, 12)


# フォークリフト。(x, z) は中心、つめは +z の向き
def forklift(x, z):
    box("hb_yellow", (x - 0.55, x + 0.55), (0.3, 1.0), (z - 1.0, z + 0.35))
    box("steel", (x - 0.5, x + 0.5), (1.0, 1.35), (z - 1.0, z - 0.45))  # おもり
    box("hb_navy", (x - 0.25, x + 0.25), (1.0, 1.1), (z - 0.4, z + 0.05))  # 座席
    for sx in (-0.5, 0.5):
        for sz in (-0.85, 0.3):
            box("steel", (x + sx - 0.03, x + sx + 0.03), (1.0, 2.1), (z + sz - 0.03, z + sz + 0.03))
    box("steel", (x - 0.56, x + 0.56), (2.1, 2.15), (z - 0.9, z + 0.35))  # 屋根
    for sx in (-0.38, 0.38):
        box("steel", (x + sx - 0.05, x + sx + 0.05), (0.1, 2.5), (z + 0.4, z + 0.5))  # 柱
        box("steel", (x + sx - 0.05, x + sx + 0.05), (0.12, 0.17), (z + 0.5, z + 1.5))  # つめ
    box("steel", (x - 0.45, x + 0.45), (0.3, 0.9), (z + 0.5, z + 0.55))
    for sx in (-0.62, 0.42):
        for sz in (-0.7, 0.1):
            cylinder("st_asphalt", (x + sx, 0.3, z + sz), (x + sx + 0.2, 0.3, z + sz), 0.3, 10)


# 手すり。柱と 2 本の横棒
def rail(a, b, y, posts):
    x0, z0 = a
    x1, z1 = b
    for i in range(posts):
        t = i / (posts - 1)
        px, pz = x0 + (x1 - x0) * t, z0 + (z1 - z0) * t
        box("steel", (px - 0.025, px + 0.025), (y, y + 1.0), (pz - 0.025, pz + 0.025))
    for h in (0.5, 1.0):
        if x0 == x1:
            box("steel", (x0 - 0.02, x0 + 0.02), (y + h, y + h + 0.05), (min(z0, z1), max(z0, z1)))
        else:
            box("steel", (min(x0, x1), max(x0, x1)), (y + h, y + h + 0.05), (z0 - 0.02, z0 + 0.02))


# ---- 空間 ----
space("street", (-29, 29), (-30, -24), "st_asphalt")
space("a_long", (-24, -19), (-24, -6), "st_asphalt")
space("a_court", (-29, -15), (-6, 3), "floor")
space("a_gate", (-28, -23), (3, 4), "floor")
space("a_site", (-29, -13), (4, 19), "floor")
space("a_north", (-23, -18), (19, 21), "floor")
space("mid", (-4, 4), (-24, 21), "st_asphalt")
space("alley", (-19, -4), (-19, -16), "st_asphalt")
space("a_short", (-13, -4), (8, 12), "floor")
space("quay", (-29, 29), (21, 27), "floor")
space("b_long", (19, 24), (-24, -6), "st_asphalt")
space("b_court", (15, 29), (-6, 3), "floor")
space("b_door", (23, 27), (3, 4), "floor")
space("b_site", (13, 29), (4, 19), "floor", top=6.0)
space("b_north", (18, 23), (19, 21), "floor")
space("market", (4, 19), (-14, -9), "st_tile", top=3.5)
space("b_short", (4, 13), (8, 11), "floor", top=3.0)
areas.append({"name": "sea", "min": [-29, -2, 27], "max": [29, 16, 190]})

# ---- 建物 ----
block("hb_windows", (-19, -4), (-24, -19), 6.0)
block("hb_brick", (-19, -4), (-16, -6), 7.0)
block("wall", (-15, -4), (-6, 4), 6.0)
block("wall", (-13, -4), (4, 8), 6.0, cap=False)
box("floor", (-13.12, -3.88), (6, 6.28), (3.9, 8.12))
block("ru_plaster", (-13, -4), (12, 21), 6.5)
block("ceiling", (-29, -24), (-24, -6), 7.0)
block("hb_windows", (4, 19), (-24, -14), 6.0)
block("wall", (4, 19), (-9, -6), 5.5)
block("hb_brick", (4, 15), (-6, 4), 7.0, cap=False)
block("hb_brick", (4, 13), (4, 8), 7.0, cap=False)
block("hb_brick", (4, 13), (11, 21), 7.0, cap=False)
box("floor", (3.88, 13.12), (7, 7.28), (3.9, 21.12))
box("floor", (3.88, 15.12), (7, 7.28), (-6.12, 3.9))
block("ceiling", (24, 29), (-24, -6), 7.0)

# 外まわり
box("hb_windows", (-30, -29), (0, 6), (-31, -24))
box("ceiling", (-30, -29), (0, 8), (-6, 21))
box("wall", (-30, -29), (0, 8), (21, 60))
box("hb_windows", (29, 30), (0, 6), (-31, -24))
box("hb_brick", (29, 30), (0, 8), (-6, 21))
box("wall", (29, 30), (0, 8), (21, 60))
# 町側の家並み
box("hb_windows", (-29, -18), (0, 6), (-31, -30))
box("wall", (-18, -8), (0, 5), (-31, -30))
box("hb_windows", (-8, 8), (0, 6), (-31, -30))
box("hb_brick", (8, 20), (0, 5), (-31, -30))
box("hb_windows", (20, 29), (0, 6), (-31, -30))
for x in ((-29, -18), (-8, 8), (20, 29)):
    box("floor", (x[0], x[1]), (6, 6.28), (-31, -29.85))
box("floor", (-18, -8), (5, 5.28), (-31, -29.85))
box("floor", (8, 20), (5, 5.28), (-31, -29.85))

# A のヤードの塀と門
box("hb_brick", (-29, -28), (0, 4.5), (3, 4))
box("hb_brick", (-23, -15), (0, 4.5), (3, 4))
box("floor", (-29, -27.9), (4.5, 4.7), (2.9, 4.1))
box("floor", (-23.1, -15), (4.5, 4.7), (2.9, 4.1))
box("hb_hazard", (-28.02, -27.8), (0, 3.2), (2.9, 4.1))  # 門柱
box("hb_hazard", (-23.2, -22.98), (0, 3.2), (2.9, 4.1))
box("hb_brick", (-29, -23), (0, 5), (19, 21))
box("hb_brick", (-18, -13), (0, 5), (19, 21))
box("floor", (-29, -22.9), (5, 5.2), (18.9, 21.1))
box("floor", (-18.1, -13), (5, 5.2), (18.9, 21.1))
girder("painted", (-23, 4.2, 20), (-18, 4.2, 20), 0.3, 0.4)

# 魚市場（中央 ↔ B ロング）
box("wall", (4, 19), (3.5, 5.5), (-14, -9))
box("floor", (3.88, 19.12), (5.5, 5.78), (-14, -5.88))
box("wall", (4, 4.4), (0, 3.5), (-14, -11.7))  # 中央側の戸口（z -11.7〜-9.3）
box("wall", (4, 4.4), (0, 3.5), (-9.3, -9))
box("wall", (4, 4.4), (2.6, 3.5), (-11.7, -9.3))
box("wall", (18.6, 19), (0, 3.5), (-14, -13.7))  # B ロング側の戸口（z -13.7〜-11.3）
box("wall", (18.6, 19), (0, 3.5), (-11.3, -9))
box("wall", (18.6, 19), (2.6, 3.5), (-13.7, -11.3))
box("st_tile", (4.4, 18.6), (0, 1.2), (-14, -13.92))  # 腰のタイル
box("st_tile", (4.4, 18.6), (0, 1.2), (-9.08, -9))
box("st_white", (4.4, 18.6), (1.2, 3.5), (-14, -13.95))
box("st_white", (4.4, 18.6), (1.2, 3.5), (-9.05, -9))
for x in (9, 14):
    box("st_tile", (x - 0.2, x + 0.2), (0, 3.5), (-11.9, -11.5))
for x in (6.6, 11.5, 16.4):
    lamp(x, 3.38, -11.5, (1.8, 0.3), (13, 14, 15))
# 売り台。上に魚箱と氷
for x0, x1 in ((5.2, 8.4), (9.6, 13.4)):
    box("st_inox", (x0, x1), (0, 0.85), (-10.1, -9.2))
    box("st_white", (x0 + 0.05, x1 - 0.05), (0.85, 0.93), (-10.05, -9.25))
    x = x0 + 0.1
    while x + 0.9 < x1:
        box("hb_tote_blue" if int(x * 2) % 3 else "hb_tote_yellow", (x, x + 0.8), (0.93, 1.2), (-9.95, -9.4))
        x += 0.95
box("st_inox", (14.6, 17.6), (0, 0.85), (-13.9, -13.0))
box("st_white", (14.65, 17.55), (0.85, 0.93), (-13.85, -13.05))
fish(14.8, -13.75, 1, 0.93)
box("hb_tote_yellow", (16.4, 17.2), (0.93, 1.2), (-13.75, -13.2))
tote("blue", 8.6, -9.9, 4, 0.0, "z")
box("st_inox", (6.0, 8.0), (0, 2.0), (-13.9, -13.2))  # 冷蔵の棚
fish_pallet(10.4, -13.8, 3)
drum(17.6, -9.6)

# B ショート（中央 ↔ B）
box("hb_brick", (4, 13), (3, 7), (8, 11))
box("st_panel", (4, 13), (0, 3), (8, 8.06))
box("st_panel", (4, 13), (0, 3), (10.94, 11))
lamp(6.5, 2.9, 9.5, (0.3, 1.4), (11, 12, 13))
lamp(10.5, 2.9, 9.5, (0.3, 1.4), (11, 12, 13))
box("st_inox", (8.2, 9.8), (0, 1.9), (8.06, 8.5))  # ロッカー
pipe(5.2, 10.86, 3.0)

# 冷凍倉庫（B）
box("hb_brick", (15, 23), (0, 6.3), (3, 4))
box("hb_brick", (27, 29), (0, 6.3), (3, 4))
box("hb_brick", (23, 27), (3.4, 6.3), (3, 4))
box("st_shutter", (23, 27), (3.0, 3.4), (3.3, 3.42))  # 巻き上げたシャッター
box("hb_brick", (13, 18), (0, 6.3), (19, 21))
box("hb_brick", (23, 29), (0, 6.3), (19, 21))
box("hb_brick", (18, 23), (3.8, 6.3), (19, 21))
box("st_shutter", (18, 23), (3.4, 3.8), (19.8, 19.92))
box("floor", (14.9, 29), (6.3, 6.58), (2.9, 4))
box("floor", (13, 29), (6.3, 6.58), (19, 21.1))
for z in (19, 21):
    box("hb_hazard", (17.8, 18.02), (0, 3.4), (z - 0.1, z + 0.1) if z == 21 else (18.95, 19.15))
    box("hb_hazard", (22.98, 23.2), (0, 3.4), (z - 0.1, z + 0.1) if z == 21 else (18.95, 19.15))
# 屋根。天窓が 2 本
for x in ((13, 16), (17.5, 22), (23.5, 29)):
    box("ceiling", x, (6, 6.3), (4, 19))
for x in ((16, 17.5), (22, 23.5)):
    box("ceiling", x, (6, 6.3), (4, 6))
    box("ceiling", x, (6, 6.3), (17, 19))
for z in (7.75, 11.5, 15.25):
    girder("steel", (13, 5.6, z), (29, 5.6, z), 0.25, 0.5)
# 内張り
box("st_panel", (13, 13.08), (0, 6), (4, 8))
box("st_panel", (13, 13.08), (0, 6), (11, 19))
box("st_panel", (13, 13.08), (3, 6), (8, 11))
box("st_panel", (28.92, 29), (0, 6), (4, 19))
box("st_panel", (15, 23), (0, 6), (4, 4.08))
box("st_panel", (13.08, 15), (0, 6), (4, 4.08))
box("st_panel", (27, 28.92), (0, 6), (4, 4.08))
box("st_panel", (13.08, 18), (0, 6), (18.92, 19))
box("st_panel", (23, 28.92), (0, 6), (18.92, 19))
for x, z in ((17, 7.5), (17, 15.5), (25, 7.5), (25, 15.5)):
    box("steel", (x - 0.18, x + 0.18), (0, 6), (z - 0.18, z + 0.18))
    box("hb_hazard", (x - 0.2, x + 0.2), (0, 1.2), (z - 0.2, z + 0.2))
for x, z in ((19, 8), (19, 15), (23.5, 8), (23.5, 15), (15, 11.5), (27, 11.5)):
    lamp(x, 5.0, z, (1.6, 0.3), (17, 19, 22), hang=5.35)
# 冷凍庫
box("st_panel", (13.08, 17), (0, 2.8), (4.08, 7.2))
box("st_inox", (13.08, 17.05), (2.8, 2.86), (4.08, 7.25))
plate("hb_door", (15.6, 1.05, 7.2), 1.1, 2.1, "+z")
plate("hb_keepout", (14.2, 1.55, 7.2), 0.6, 0.9, "+z", 0.02)
# 棚
for z in (12.0, 14.17, 16.33, 18.5):
    for x in (13.25, 14.45):
        box("hb_cont_blue", (x - 0.04, x + 0.04), (0, 4.4), (z - 0.04, z + 0.04))
for y in (1.5, 3.0):
    box("hb_cont_orange", (13.2, 14.5), (y, y + 0.08), (12, 18.5))
crate(13.3, 12.3, 1.0)
crate(13.3, 14.5, 1.0)
box("hb_tarp", (13.3, 14.4), (0, 1.1), (16.6, 18.2))
for z in (12.3, 13.2, 15.0, 17.0):
    fish(13.4, z, 2, 1.58, "z")
crate(13.35, 12.4, 0.95, 3.08)
crate(13.35, 16.8, 0.95, 3.08)
box("hb_tarp", (13.35, 14.35), (3.08, 3.9), (14.3, 15.9))
# 中 2 階と階段
box("steel", (24.5, 28.92), (2.6, 2.8), (14.5, 18.92))
stairs("steel", (27.6, 28.92), (0, 2.6), (6.3, 14.5), "+z", 13)
for x, z in ((24.6, 14.6), (24.6, 18.8), (27.4, 14.6)):
    box("steel", (x - 0.08, x + 0.08), (0, 2.6), (z - 0.08, z + 0.08))
rail((24.52, 14.52), (24.52, 18.9), 2.8, 4)
rail((24.52, 14.52), (27.55, 14.52), 2.8, 3)
box("st_inox", (27.2, 28.9), (2.8, 4.6), (18.3, 18.9))  # 事務の棚
box("st_oak", (25.2, 26.6), (2.8, 3.5), (17.9, 18.7))  # 机
fish_pallet(25.4, 16.2, 3)
fish_pallet(25.4, 17.5, 2)
# 場所のまわり
fish_pallet(25.2, 9.6, 4, "z")
fish_pallet(25.2, 11.0, 3, "z")
fish_pallet(18.3, 5.0, 3)
crate(20.4, 5.0, 1.2)
crate(20.5, 5.1, 0.9, 1.2, 12)
forklift(20.4, 16.4)
pallet(19.9, 17.9)
fish(20.0, 17.95, 2, 0.14, "z")
drum(28.3, 4.7)
drum(27.7, 4.9)
outline("hb_yellow", (18, 24.5), (8, 14.5))
plate("hb_site_b", (29 - 0.08, 3.6, 10.5), 2.0, 2.0, "-x")
plate("hb_site_b", (13.08, 4.2, 9.5), 1.4, 1.4, "+x")
plate("hb_site_b", (25, 4.9, 3), 1.6, 1.6, "-z")
plate("hb_site_b", (20.5, 4.9, 21), 1.6, 1.6, "+z")
banner("hb_cold", 4, (25.8, 5.3, 21), 6.0, 1.5, "+z")
plate("hb_no3", (15.5, 4.6, 21), 1.8, 1.8, "+z")
banner("hb_safety", 4, (21, 5.3, 4.08), 4.0, 1.0, "+z")
extinguisher((17.4, 18.92), "-z")
extinguisher((28.92, 5.4), "-x")
banner("hb_cold", 4, (20.6, 4.9, 3), 4.4, 1.1, "-z")

# ---- A のヤード ----
box("floor", (-17, -13), (0, 1.2), (4, 19))  # 荷さばきの台
box("hb_hazard", (-17.03, -16.8), (1.0, 1.21), (4, 19))
stairs("floor", (-19.4, -17.03), (0, 1.2), (13, 16), "+x", 6)
rail((-16.9, 4.1), (-16.9, 7.4), 1.2, 4)
rail((-16.9, 16.2), (-16.9, 18.9), 1.2, 3)
container("red", -27.5, 14.6, "x")
container("blue", -27.5, 14.6, "x", 2.59)
container("orange", -28.8, 6.5, "z")
container("green", -16.5, 4.3, "z", 1.2, 3.0)  # 台の上の 10 フィート
# 台の緑のコンテナ脇の袋小路。飛び越せないようドラム缶を 2 段に積む
drum(-13.53, 7.08, 1.2)
drum(-13.53, 7.08, 2.08)
crate(-19.3, 7.4, 1.2)
crate(-19.2, 8.7, 0.6)
drum(-21.2, 4.6)
drum(-20.5, 4.9)
drum(-20.9, 5.4)
drum(-13.5, 18.3, 1.2)
pallet(-15.4, 16.6, 1.2)
fish(-15.3, 16.7, 3, 1.34)
outline("hb_yellow", (-26, -19.5), (7, 13.5))
# 門形クレーン
for x in (-28.5, -21.2):
    for z in (14.25, 17.4):
        box("painted", (x - 0.18, x + 0.18), (0, 7.2), (z - 0.18, z + 0.18))
    girder("painted", (x, 7.0, 13.6), (x, 7.0, 18.0), 0.3, 0.4)
for z in (14.25, 17.4):
    girder("painted", (-28.8, 7.4, z), (-19.6, 7.4, z), 0.3, 0.5)
box("hb_yellow", (-25.6, -24.2), (6.6, 7.15), (14.6, 17.0))  # 巻き上げ機
for dx in (-0.4, 0.4):
    cylinder("steel", (-24.9 + dx, 5.22, 15.8), (-24.9 + dx, 6.6, 15.8), 0.02, 4)
plate("hb_site_a", (-29, 3.4, 12.5), 2.0, 2.0, "+x")
plate("hb_site_a", (-13, 3.8, 15.5), 1.6, 1.6, "-x")
plate("hb_site_a", (-15.5, 3.8, 19), 1.4, 1.4, "-z")
plate("hb_site_a", (-19, 3.4, 4), 1.4, 1.4, "+z")
banner("hb_yard", 4, (-15.5, 4.1, 21), 4.8, 1.2, "+z")
banner("hb_yard", 4, (-19, 3.6, 3), 4.8, 1.2, "-z")
plate("hb_keepout", (-13, 2.9, 13.4), 0.8, 1.2, "-x", 0.02)
banner("hb_safety", 4, (-29, 5.4, 12.5), 4.8, 1.2, "+x")
extinguisher((-17.5, 4), "+z")

# A ショート（中央 ↔ A）
box("floor", (-13, -8), (0, 1.2), (8, 12))
stairs("floor", (-8, -5.6), (0, 1.2), (8, 12), "-x", 6)
crate(-11.6, 8.05, 1.2, 1.2)
pipe(-6.5, 11.9, 6.0)
cooler((-10, 12), "-z", 3.6)
cooler((-9, 8), "+z", 3.4)

# A の前庭
container("green", -17.6, -5.3, "z")
container("gray", -25.2, -2.6, "x", 0.0, 3.0)
crate(-28.7, 0.9, 1.2)
crate(-28.6, 1.0, 0.9, 1.2, 20)
crate(-27.4, 1.5, 0.8)
drum(-16.0, 2.3)
drum(-15.5, 1.6)
pipe(-28.9, -3, 8.0)
cooler((-15, 1.5), "-x")

# A ロング
drum(-23.5, -13.2)
drum(-23.4, -12.4)
drum(-22.8, -12.9)
crate(-20.3, -9.6, 1.2)
pallet(-23.9, -20.5, 0.0, "z")
fish(-23.85, -20.4, 2, 0.14)
shutter((-24, -17), 3.4, 3.0, "+x")
shutter((-24, -10), 3.4, 3.0, "+x")
pipe(-19.1, -21, 6.0)
cooler((-19, -12), "-x")
cooler((-19, -8), "-x", 3.3)
door((-24, -22), "+x")

# 路地（A ロング ↔ 中央）
box("painted", (-12.0, -10.3), (0, 1.25), (-17.05, -16.02))  # ごみ箱
box("steel", (-12.05, -10.25), (1.25, 1.31), (-17.1, -16.0))
drum(-6.2, -18.6)
cooler((-15, -16), "-z")
cooler((-8, -19), "+z", 3.1)
cooler((-13, -19), "+z")
pipe(-17, -16.08, 7.0)
pipe(-7, -18.92, 6.0)
door((-9, -16), "-z")
for x in (-16, -11, -6):
    cylinder("steel", (x, 4.6, -19), (x, 4.4, -16), 0.015, 4)  # 渡した電線

# 中央
container("blue", -4.0, -10.5, "x", 0.0, 3.0)
crate(-1.0, -10.3, 1.5, 0.0, 0, 1.2)
crate(-0.95, -10.2, 1.4, 1.2, 0, 1.2)
container("orange", 1.0, -6.0, "x", 0.0, 3.0)
crate(-0.5, -5.6, 1.5, 0.0, 0, 1.2)
crate(-0.45, -5.5, 1.4, 1.2, 0, 1.2)
box("painted", (-3.95, -2.6), (0, 1.3), (-22.5, -20.4))  # ごみ箱
box("steel", (-4.0, -2.55), (1.3, 1.36), (-22.55, -20.35))
crate(2.6, -17.2, 1.2)
crate(2.7, -15.9, 1.0)
fish_pallet(-0.6, 8.5, 4)
forklift(0.0, 10.9)
truck(-3.8, 15.6)
bollard(3.4, 14.2)
bollard(-3.4, 2.0)
drum(3.5, 1.0)
drum(3.4, 1.8)
pipe(-3.92, -1, 6.0)
pipe(3.92, 6, 7.0)
cooler((-4, -13), "+x", 3.4)
cooler((4, -2), "-x", 3.0)
banner("hb_to_ar", 2, (-4, 2.7, 5.5), 1.6, 0.8, "+x")
banner("hb_to_bl", 2, (4, 2.7, 5.5), 1.6, 0.8, "-x")
banner("hb_market", 4, (4, 4.5, -11.5), 4.8, 1.2, "-x")
banner("hb_market", 4, (19, 4.5, -11.5), 4.8, 1.2, "+x")
line("hb_yellow", (-0.06, 0.06), (-24, -11))

# 通り（攻撃側）
kei(9.5, -29.6, "x", True)
kei(-22.5, -29.5, "x", False)
box("ho_steel_white", (-12.6, -11.4), (0, 1.9), (-24.75, -24), panel={"side": "-z", "material": "st_vending"})
box("ho_steel_white", (-11.3, -10.1), (0, 1.9), (-24.75, -24), panel={"side": "-z", "material": "st_vending"})
crate(-27.6, -25.6, 1.2)
crate(-27.5, -25.5, 0.9, 1.2, 15)
fish_pallet(15.2, -25.2, 3)
tote("blue", 16.7, -25.1, 4)
tote("yellow", 16.7, -24.5, 2)
extinguisher((-17.6, -24), "-z")
drum(18.3, -24.5)
for x, wide in ((-13, 3.2), (14, 3.2)):
    shutter((x, -30), wide, 2.8, "+z")
shutter((11.5, -24), 3.2, 2.8, "-z")
for x in (-24, -3, 3, 24.5):
    door((x, -30), "+z")
door((-16, -24), "-z")
door((7, -24), "-z")
for x in (-21, -6, 6, 26):
    cooler((x, -30), "+z")
for x in (-18.9, -8, 8, 19.9):
    pipe(x, -29.92, 5.0)
banner("hb_name", 4, (0, 4.4, -30), 6.0, 1.5, "+z")
banner("hb_to_al", 2, (-7, 2.7, -24), 1.6, 0.8, "-z")
banner("hb_to_br", 2, (7.5, 3.6, -24), 1.6, 0.8, "-z")
# ひさし
box("hb_tarp", (-15, -11), (2.95, 3.0), (-29.9, -28.9), [10, 0, 0])
box("hb_tarp", (12, 16), (2.95, 3.0), (-29.9, -28.9), [10, 0, 0])
box("painted", (-13, -9.8), (2.2, 2.25), (-25.0, -24.0), [-10, 0, 0])
for x in (-9, -3, 3, 9):
    line("st_white", (x - 0.06, x + 0.06), (-29.6, -27.4))

# B ロング
crate(22.7, -10.0, 1.2)
crate(22.8, -9.9, 0.9, 1.2, 25)
drum(19.5, -18.5)
drum(19.6, -17.7)
shutter((24, -15), 3.4, 3.0, "-x")
shutter((24, -20.5), 3.4, 3.0, "-x")
pipe(23.9, -8, 7.0)
cooler((19, -21), "+x")
cooler((19, -7.5), "+x", 3.2)
door((19, -16), "+x")

# B の前庭
kei(15.8, -3.4, "z", True)
box("hb_tarp", (26.6, 28.7), (0, 1.5), (0.4, 2.4))
fish_pallet(27.4, -5.0, 3)
fish_pallet(27.4, -3.7, 4)
tote("blue", 25.9, -5.6, 5, 0.0, "z")
tote("blue", 25.9, -4.7, 3, 0.0, "z")
drum(19.4, 2.3)
drum(20.2, 2.4)
crate(15.3, 1.6, 1.2)
door((15, -4.5), "+x")
pipe(28.9, -2, 8.0)
plate("hb_keepout", (29, 2.1, -1), 0.8, 1.2, "-x", 0.02)
plate("hb_no3", (17, 4.9, 3), 1.8, 1.8, "-z")
extinguisher((22.6, 2.99), "-z")

# 岸壁（防御側）
box("floor", (-29, 29), (0, 1.4), (27, 27.4))
box("hb_hazard", (-29, 29), (1.4, 1.42), (27, 27.4))
for x in range(-26, 27, 8):
    bollard(x, 26.3)
container("blue", 7.5, 21.3, "x")
container("gray", -12.3, 21.3, "x", 0.0, 3.0)
fish_pallet(-17.2, 21.3, 3)
fish_pallet(-17.2, 22.6, 2)
tote("blue", 23.3, 21.3, 5)
tote("blue", 24.2, 21.3, 3)
tote("yellow", 23.3, 21.95, 4)
crate(25.2, 21.3, 1.2)
crate(26.5, 21.4, 1.0)
drum(-27.6, 21.6)
drum(-28.2, 22.2)
forklift(16.2, 23.4)
banner("hb_to_ar", 2, (-7.5, 3.0, 21), 1.6, 0.8, "+z")
banner("hb_to_bl", 2, (8.5, 3.6, 21), 1.6, 0.8, "+z")
banner("hb_safety", 4, (8.5, 5.4, 21), 4.8, 1.2, "+z")
plate("hb_keepout", (-27, 2.2, 21), 0.8, 1.2, "+z", 0.02)
banner("hb_name", 4, (-8.5, 4.8, 21), 6.0, 1.5, "+z")
for x in (-9, -3, 3, 9):
    line("st_white", (x - 0.06, x + 0.06), (23.2, 26))
line("hb_yellow", (-29, 29), (26.6, 26.75))

# 海と船
box("hb_water", (-29, 29), (-2, -1), (27.4, 190))
box("hb_navy", (-24, 16), (-1.5, 4.2), (30, 38))
box("hb_hull", (-24.05, 16.05), (-1.5, 0.2), (29.95, 38.05))
box("st_white", (-24.1, 16.1), (4.2, 4.5), (29.9, 38.1))
banner("hb_ship", 5, (-17, 2.9, 30), 6.0, 1.2, "-z")
box("st_white", (5, 13), (4.5, 10.5), (31, 37))
box("hb_navy", (4.95, 13.05), (8.8, 9.7), (30.95, 37.05))  # 船橋の窓
box("st_white", (4.6, 13.4), (10.5, 10.75), (30.6, 37.4))
cylinder("hb_cont_orange", (10.5, 10.75, 34), (10.5, 13.6, 34), 1.0, 12)
cylinder("st_white", (6.5, 10.75, 34), (6.5, 15.5, 34), 0.12, 6)
box("st_white", (6.4, 6.6), (14.2, 14.3), (32.5, 35.5))
colors = ["red", "blue", "green", "orange", "gray"]
for i in range(4):
    for row in range(2):
        for level in range(2 if (i + row) % 3 else 1):
            color = colors[(i * 2 + row + level * 3) % 5]
            box("hb_cont_" + color, (-22.5 + i * 6.3, -22.5 + i * 6.3 + 6.06), (4.5 + level * 2.59, 4.5 + level * 2.59 + 2.59), (31.2 + row * 3.0, 31.2 + row * 3.0 + 2.44))

level = {
    "sun": {"direction": [-0.25, 0.8, -0.55], "color": [7.2, 6.0, 4.6]},
    "sky": {"horizon": [1.7, 1.75, 1.8], "zenith": [0.55, 0.9, 1.6], "glow": [1.6, 1.2, 0.7]},
    "wear": 1.0,
    "gloss": {"floor": 0.06},  # 屋外の乾いたコンクリート。映り込みがあると、日なたの影の中が濡れて見える
    "areas": areas,
    "spawns": {
        "attack": [{"at": [x, 0, -27.3], "yaw": 0} for x in (0, -2.2, 2.2, -4.4, 4.4)],
        "defend": [{"at": [x, 0, 24.6], "yaw": 180} for x in (0, -5, 5, -7.5, 7.5)],
    },
    "sites": [
        {"name": "A", "min": [-26, 0, 7], "max": [-19.5, 2, 13.5]},
        {"name": "B", "min": [18, 0, 8], "max": [24.5, 2, 14.5]},
    ],
    "solids": solids,
}

with open(os.path.join(HERE, "harbor.json"), "w") as f:
    f.write("{\n")
    for key in ("sun", "sky", "wear", "gloss"):
        f.write(f'  "{key}": {json.dumps(level[key])},\n')
    f.write('  "areas": [\n' + ",\n".join("    " + json.dumps(a) for a in areas) + "\n  ],\n")
    f.write('  "spawns": {\n' + ",\n".join(f'    "{team}": {json.dumps(level["spawns"][team])}' for team in ("attack", "defend")) + "\n  },\n")
    f.write('  "sites": ' + json.dumps(level["sites"]) + ",\n")
    f.write('  "solids": [\n' + ",\n".join("    " + json.dumps(s) for s in solids) + "\n  ]\n}\n")

# ---- 平面図 ----
SCALE = 12


def px(x, z):
    return (x + 31) * SCALE, (40 - z) * SCALE


def rect(x, z, fill, extra=""):
    (left, top), (right, bottom) = px(x[0], z[1]), px(x[1], z[0])
    return f'<rect x="{left:.1f}" y="{top:.1f}" width="{right - left:.1f}" height="{bottom - top:.1f}" fill="{fill}"{extra}/>'


def label(text, x, z, size=13, fill="#1c2733", weight="bold"):
    left, top = px(x, z)
    return f'<text x="{left:.1f}" y="{top:.1f}" font-size="{size}" font-weight="{weight}" fill="{fill}" text-anchor="middle" font-family="Hiragino Sans, sans-serif">{text}</text>'


svg = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {62 * SCALE} {73 * SCALE}">', rect((-31, 31), (-33, 40), "#3b4650")]
svg.append(rect((-29, 29), (27.4, 40), "#3f7f95"))
svg.append(rect((-24, 16), (30, 38), "#2a3550"))
for name, x, z in free:
    indoor = name in ("b_site", "market", "b_short")
    svg.append(rect(x, z, "#d9d2bd" if indoor else "#c9ccc6"))
for s in solids:
    if s["type"] == "box" and "rotate" not in s and s["min"][1] < 1.5 and s["max"][1] > 0.4 and s["max"][2] <= 27.5:
        x, z = (s["min"][0], s["max"][0]), (s["min"][2], s["max"][2])
        if any(x[0] >= fx[0] - 0.01 and x[1] <= fx[1] + 0.01 and z[0] >= fz[0] - 0.01 and z[1] <= fz[1] + 0.01 for _, fx, fz in free):
            tall = s["max"][1] >= 1.7
            svg.append(rect(x, z, "#6b5a48" if tall else "#a08f78"))
    if s["type"] == "stairs":
        svg.append(rect((s["min"][0], s["max"][0]), (s["min"][2], s["max"][2]), "#8fa3b5"))
for site in level["sites"]:
    svg.append(rect((site["min"][0], site["max"][0]), (site["min"][2], site["max"][2]), "none", ' stroke="#e0a800" stroke-width="3"'))
    svg.append(label(site["name"], (site["min"][0] + site["max"][0]) / 2, (site["min"][2] + site["max"][2]) / 2 - 0.7, 30, "#b07f00"))
for team, color in (("attack", "#d6452f"), ("defend", "#2f66d6")):
    for spawn in level["spawns"][team]:
        cx, cy = px(spawn["at"][0], spawn["at"][2])
        svg.append(f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="5" fill="{color}"/>')
for text, x, z in (("通り（攻撃側）", 0, -28.9), ("岸壁（防御側）", 0, 25.6), ("A ロング", -21.5, -14), ("前庭", -22, -4.6), ("路地", -11.5, -17.8), ("中央", 0, -1), ("A ショート", -8.5, 9.7), ("台", -15, 11),
                   ("B ロング", 21.5, -16), ("前庭", 22, -1.8), ("魚市場", 11.5, -11.8), ("B ショート", 8.5, 9.2), ("冷凍倉庫", 21, 17.3), ("第一ヤード", -23, 5.2)):
    svg.append(label(text, x, z, 12, "#1c2733", "normal"))
svg.append("</svg>")
with open(os.path.join(ROOT, "docs/harbor-layout.svg"), "w") as f:
    f.write("\n".join(svg) + "\n")
print(len(solids), "solids")
