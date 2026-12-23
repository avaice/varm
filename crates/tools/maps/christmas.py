#!/usr/bin/env python3
# CHRISTMAS — ドイツの旧市街の広場のクリスマスマーケット（グレーボックス）
#   python3 crates/tools/maps/christmas.py   christmas.json と docs/christmas-layout.svg を書く
# 東が +x、北が +z、上が +y。長さは m
import math
import os
import random
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from varm_map import Map

H = 12.8      # 周りの建物の軒の高さ（壁の絵の 4 階分）
TOP = 24.0    # 道の areas の上端

m = Map("christmas")
# 夕暮れ（ブルーアワーの少し前）。太陽は南西の低い所、空は上が青く地平線が赤い。暗くなりすぎないよう、屋台と街灯の灯りで補う
m.light(sun=(-0.55, 0.3, -0.6), color=(4.6, 3.0, 1.9), horizon=(1.3, 0.85, 0.7), zenith=(0.2, 0.3, 0.85), glow=(1.4, 0.55, 0.2), snow=1.0)
m.wear = 0.5
WARM = (16, 11, 6)        # 電球の連なり
LAMP = (40, 30, 18)       # 街灯
WHITE, GOLD, RED = (4, 2.7, 1.2), (4, 1.9, 0.4), (3.4, 0.3, 0.16)    # 飾りの電球の色
WIRE = ("xm_steel", 0.007)
BOUGH = ("xm_fir", 0.075)  # もみの枝を編んだ飾り
rng = random.Random(24)


# とげの多い、立体の星（ヘルンフートの星）。中から光る
def star(center, radius, power=0.0):
    axes = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)]
    corners = [(x * 0.577, y * 0.577, z * 0.577) for x in (-1, 1) for y in (-1, 1) for z in (-1, 1)]
    for material, long, spikes in (("glow_gold", 1.0, axes), ("glow_white", 0.86, corners)):
        for d in spikes:
            start, end = ([c + v * radius * far for c, v in zip(center, d)] for far in (0.16, long))
            m.cone(material, start, end, radius * 0.25, sides=4, turn=45)
    m.string([center], [GOLD], radius=min(0.25, radius * 0.4), power=power, wink=0)


# もみの枝の 1 段。先の尖った枝を、まわりに tips 本並べる。y は枝先の高さ、top は軸の上の頂点の高さ。枝先の場所を返す
# 枝の下の面は、軸へ向かって 1 m につき 0.8 m 上がる平らな面。keep より軸に近い所は、上の段に隠れるので作らない
def boughs(x, z, y, top, radius, tips, rough=0.06, valley=0.8, keep=0.4, material="xm_bough"):
    turn = rng.random()
    under = y + 0.8 * radius
    # 面を平らにするため、枝先の高さは、谷（隣の枝との境目）の弦と軸の点を通る面の上に置く
    chord = valley * math.cos(math.pi / tips)
    droop = (0.8 * valley * radius) / (chord * radius)
    at = lambda i, r, h: (x + r * math.sin((i + turn) * math.tau / tips), h, z + r * math.cos((i + turn) * math.tau / tips))
    ends = []
    for i in range(tips):
        far = radius * rng.uniform(1 - rough, 1 + rough)
        tip = at(i, far, under - droop * far)
        left, right = (at(i + side, radius * valley, under - 0.8 * valley * radius) for side in (-0.5, 0.5))
        up = lambda p, end: tuple(a + (b - a) * keep for a, b in zip(p, end))
        apex, core = (x, top, z), (x, under, z)
        m.convex(material, [left, tip, right, core, up(left, apex), up(tip, apex), up(right, apex), up(core, apex)],
                 [(0, 1, 5, 4), (1, 2, 6, 5), (0, 1, 2, 3), (0, 3, 7, 4), (2, 3, 7, 6), (4, 5, 6, 7)])
        ends.append(tip)
    return ends


# もみの木に電球を付ける。枝の背に沿って、枝先から up の割合の所まで。out は、葉に埋もれないように外へ出す長さ
def candles(x, z, top, ends, up, gap, radius, power, out):
    for tip in ends:
        far = math.hypot(tip[0] - x, tip[2] - z)
        shift = [(tip[0] - x) / far * out, out * 0.4, (tip[2] - z) / far * out]
        high = [t + (a - t) * up + o for t, a, o in zip(tip, (x, top, z), shift)]
        m.string([[t + o for t, o in zip(tip, shift)], high], [GOLD, WHITE, WHITE, WHITE], gap=gap, radius=radius, power=power, wink=0.45)


FACADES = ["xm_facade_a", "xm_facade_b", "xm_facade_c"]
built = [0]


def building(x, z, h=H):
    m.box(FACADES[built[0] % 3], x, (0, h), z)
    built[0] += 1


# 断面（横、高さ）の形を、along の範囲へ伸ばした立体。ridge は伸ばす向き
def beam(material, section, along, ridge):
    place = (lambda c, y, a: (a, y, c)) if ridge == "x" else (lambda c, y, a: (c, y, a))
    n = len(section)
    m.convex(material, [place(c, y, a) for a in along for c, y in section],
             [tuple(range(n)), tuple(range(n, 2 * n))] + [(i, (i + 1) % n, (i + 1) % n + n, i + n) for i in range(n)])


OVER, EDGE = 0.4, 0.2        # 軒の出と、屋根のふちの厚み


# 四方へ下がる屋根。棟は長い方に沿う。rise は軒から棟までの高さ
def hip(x, z, rise, y=H, material="xm_roof_tile"):
    (x0, x1), (z0, z1) = (x[0] - OVER, x[1] + OVER), (z[0] - OVER, z[1] + OVER)
    low, high, w = y - 0.05, y - 0.05 + EDGE, min(x1 - x0, z1 - z0) / 2
    ends = [((x0 + w, z), (x1 - w, z)) for z in [(z0 + z1) / 2]][0] if x1 - x0 > z1 - z0 else [((x, z0 + w), (x, z1 - w)) for x in [(x0 + x1) / 2]][0]
    corners = [(x0, z0), (x1, z0), (x1, z1), (x0, z1)]
    points = [(a, low, b) for a, b in corners] + [(a, high, b) for a, b in corners] + [(a, y + rise, b) for a, b in ends]
    slopes = [(4, 5, 9, 8), (5, 6, 9), (6, 7, 8, 9), (7, 4, 8)] if x1 - x0 > z1 - z0 else [(4, 5, 8), (5, 6, 9, 8), (6, 7, 9), (7, 4, 8, 9)]
    m.convex(material, points, [(0, 1, 2, 3), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)] + slopes)


# 片流れの屋根。toward は高くなる向き。マップの外側をふさぐ建物に使う
def shed(x, z, rise, toward, y=H, material="xm_roof_tile"):
    lo, hi = x if toward[1] == "x" else z
    along = z if toward[1] == "x" else x
    along = (along[0] - 0.02, along[1] + 0.02)      # 壁と同じ平面に並ばないように、少しだけ出す
    low, high = (lo - OVER, hi + 0.02) if toward[0] == "+" else (hi + OVER, lo - 0.02)
    beam(material, [(low, y - 0.05), (low, y - 0.05 + EDGE), (high, y + rise), (high, y - 0.05)], along, "z" if toward[1] == "x" else "x")


# 正面を向いた三角の妻壁と、その後ろの切妻の屋根。棟は z に沿う。z は妻壁の前と後ろ、front は前の面の向き
def gable(material, x, z, rise, front, y=H):
    (x0, x1), mid = x, (x[0] + x[1]) / 2
    beam(material, [(x0, y), (x1, y), (mid, y + rise)], z, "z")
    slope = rise / (mid - x0)
    along = (z[0] - 0.45, z[1] + 0.02) if front == "-z" else (z[0] - 0.02, z[1] + 0.45)
    for side in (-1, 1):
        edge = mid + side * (mid - x0 + OVER)
        low = y - OVER * slope
        beam("xm_roof_tile", [(edge, low + 0.02), (edge, low + 0.02 + EDGE), (mid, y + rise + 0.02 + EDGE), (mid, y + rise + 0.02)], along, "z")


# 屋根の上の小さな窓。at は正面の下の真ん中、deep は屋根の中へ入る長さ
def dormer(at, facing, deep=2.2, wide=1.5, tall=1.75):
    x, y, z = at
    out = 1 if facing[0] == "+" else -1
    across = (x - wide / 2, x + wide / 2) if facing[1] == "z" else (z - wide / 2, z + wide / 2)
    line = z if facing[1] == "z" else x
    into = tuple(sorted((line, line - out * deep)))
    xs, zs = (across, into) if facing[1] == "z" else (into, across)
    m.box("xm_plaster", xs, (y, y + tall), zs, panel=(facing, "xm_dormer"))
    mid = sum(across) / 2
    along = tuple(sorted((line + out * 0.18, line - out * (deep + 0.4))))
    beam("xm_snow_roof", [(across[0] - 0.14, y + tall - 0.04), (across[0] - 0.14, y + tall + 0.08), (mid, y + tall + 0.62), (across[1] + 0.14, y + tall + 0.08), (across[1] + 0.14, y + tall - 0.04)],
         along, facing[1])


# 煙突。y は上の端
def chimney(x, z, y, smoke=False):
    m.box("xm_sandstone", (x - 0.36, x + 0.36), (y - 2.6, y), (z - 0.36, z + 0.36))
    m.box("xm_snow", (x - 0.42, x + 0.42), (y, y + 0.12), (z - 0.42, z + 0.42))
    if smoke:
        m.steam.append({"min": [x - 0.5, y, z - 0.5], "max": [x + 0.5, y + 4.5, z + 0.5], "haze": 0.05})


# 建物の扉。at は扉の下の真ん中（壁の面の上）。壁の絵の窓は 1.6 m から 3.2 m おきなので、3.2 の倍数に置くと窓の間に入る
def door(kind, x, z, facing, y=0.0):
    out = 1 if facing[0] == "+" else -1
    at = (x, y + 1.35, z + out * 0.07) if facing[1] == "z" else (x + out * 0.07, y + 1.35, z)
    m.sign(f"xm_door_{kind}", at, 1.5, 2.7, facing, thick=0.05, frame="xm_plaster", back=0.01)


# 上に積もった雪。x, z は下の物の外形、y は上の面の高さ
def snowed(x, z, y, thick=0.09, out=0.05):
    m.box("xm_snow", (x[0] - out, x[1] + out), (y, y + thick), (z[0] - out, z[1] + out))


# 平らな屋根。板を外へ出し、その上に雪を載せる。sides の側の軒に、小さな電球を並べる
def lidded(x, z, y, sides, power=0.2, gap=0.4):
    m.box("xm_hut_wood", (x[0] - 0.14, x[1] + 0.14), (y, y + 0.07), (z[0] - 0.14, z[1] + 0.14))
    snowed(x, z, y + 0.07, 0.12, 0.09)
    (x0, x1), (z0, z1), low = (x[0] - 0.09, x[1] + 0.09), (z[0] - 0.09, z[1] + 0.09), y - 0.03
    for side, ends in (("s", ((x0, z0), (x1, z0))), ("n", ((x0, z1), (x1, z1))), ("w", ((x0, z0), (x0, z1))), ("e", ((x1, z0), (x1, z1)))):
        if side in sides:
            m.string([(x, low, z) for x, z in ends], [WHITE], gap=gap, radius=0.018, power=power, wink=0.25)


# 売り場の絵を、列をまたいで順に使う
stalls = [0]


# 屋台の列。x, z は列の外形、front は売り場の向き。1 軒の間口はおよそ 3 m
# 寸法は refs のマインツの規定：奥行き 2.25 m、軒 2.25 m、棟 2.95 m、庇 0.9 m。カウンター 1.0 m
EAVE, RIDGE, EAVES_OUT = 2.25, 2.95, 0.9


# rear は、裏の壁に付ける扉の、列の中の場所（0〜1）。裏が見える列では、裏の軒にも弱い電球を並べる
def huts(x, z, front, width=3.0, rear=()):
    along_x = front[1] == "z"
    (a0, a1), (c0, c1) = (x, z) if along_x else (z, x)
    out = 1 if front[0] == "+" else -1
    deep = min(2.25, c1 - c0 - 0.45)
    back, face = (c0, c0 + deep) if out > 0 else (c1, c1 - deep)

    def put(material, along, across, y, kind="box", up=None):
        lo, hi = sorted(across)
        xs, zs = (along, (lo, hi)) if along_x else ((lo, hi), along)
        if kind == "box":
            m.box(material, xs, y, zs)
        else:
            m.ramp(material, xs, y, zs, up)

    # 下は列に 1 つの箱、上は 1 軒ずつの売り場。売り場の絵は中の灯りで光る
    count = max(1, round((a1 - a0) / width))
    step = (a1 - a0) / count
    put("xm_hut_wood", (a0, a1), (back, face), (0, 0.98))
    for i in range(count):
        lo, hi = sorted((back, face))
        xs, zs = ((a0 + i * step, a0 + (i + 1) * step), (lo, hi)) if along_x else ((lo, hi), (a0 + i * step, a0 + (i + 1) * step))
        m.box("xm_hut_wood", xs, (0.98, EAVE - 0.02), zs, panel=(front, f"xm_stall_{stalls[0] % 6}"))
        stalls[0] += 1
    # カウンター（売り場の前、本体に少し埋める）
    put("xm_counter", (a0 + 0.02, a1 - 0.02), (face - out * 0.05, face + out * 0.4), (0, 1.0))
    # 切妻の屋根。棟は列に沿う。前に 0.9 m、後ろに 0.1 m 出す。下に板を張る
    r0, r1 = back - out * 0.1, face + out * EAVES_OUT
    mid = (r0 + r1) / 2
    axis = "z" if along_x else "x"
    up0 = ("+" if r0 < mid else "-") + axis
    up1 = ("+" if r1 < mid else "-") + axis
    put("xm_hut_wood", (a0 - 0.08, a1 + 0.08), (r0 + out * 0.02, r1 - out * 0.02), (EAVE - 0.07, EAVE))
    put("xm_snow_roof", (a0 - 0.1, a1 + 0.1), (r0, mid), (EAVE, RIDGE), "ramp", up0)
    put("xm_snow_roof", (a0 - 0.1, a1 + 0.1), (mid, r1), (EAVE, RIDGE), "ramp", up1)
    # 妻の板。屋根より少し小さくして、まわりに雪の厚みを見せる
    for end, past in ((a0 - 0.1, a0 - 0.125), (a1 + 0.1, a1 + 0.125)):
        beam("xm_hut_wood", [(r0 + out * 0.32, EAVE), (r1 - out * 0.32, EAVE), (mid, RIDGE - 0.09)], (end, past), "x" if along_x else "z")
    # 庇の先に並ぶ、小さな電球。カウンターと通路を照らす
    ends = [(along, EAVE - 0.03, r1 + out * 0.025) for along in (a0 - 0.08, a1 + 0.08)]
    m.string([p if along_x else p[::-1] for p in ends], [WHITE], gap=0.2, radius=0.018, power=0.42, wink=0.25)
    if rear:
        ends = [(along, EAVE - 0.1, r0 + out * 0.03) for along in (a0 - 0.08, a1 + 0.08)]
        m.string([p if along_x else p[::-1] for p in ends], [WHITE], gap=0.4, radius=0.018, power=0.2, wink=0.25)
    for part in rear:
        at = (a0 + (a1 - a0) * part, 1.05, back - out * 0.06)
        m.sign("xm_door_2", at if along_x else at[::-1], 1.15, 2.1, ("-" if out > 0 else "+") + front[1], thick=0.04, frame="xm_hut_wood", back=0.01)


# ---- 空間 ----
m.area("空", (-60.5, 60.5), (6.5, 46), (-60.5, 60.5))                          # 道の外の、屋根と塔。120 m より広くして、空気の升目には入れない
m.space("square", (-32, 32), (-22, 22), ground="xm_cobble", top=TOP)          # 広場
m.space("tram", (-44, 44), (-38, -22), ground="xm_setts", top=TOP)           # 路面電車の通り
m.space("station", (-5, 5), (-52, -38), ground="xm_setts", top=TOP)          # 攻撃の開始（駅前通り）
# 西と東の路地。幅 8 m。電車の通りから北へ上がり、建物の切れ目から東（西）へ折れて広場の端に出る
m.space("westgasse", (-44, -36), (-22, -4), ground="xm_cobble", top=TOP)
m.space("westtor", (-36, -32), (-10, -4), ground="xm_cobble", top=TOP)
m.space("ostgasse", (36, 44), (-22, -4), ground="xm_cobble", top=TOP)
m.space("osttor", (32, 36), (-10, -4), ground="xm_cobble", top=TOP)
m.space("domgasse", (-38, -32), (14, 50), ground="xm_cobble", top=TOP)        # 教会の西。広場には西から入る
m.space("kirchgasse", (-4, 6), (22, 50), ground="xm_cobble", top=TOP)         # 教会と市庁舎のあいだ
m.space("hinterhof", (-38, 20), (42, 50), ground="xm_cobble", top=TOP)        # 裏の通り（防御の開始）
m.space("arkade", (6, 32), (22, 26), ground="xm_cobble", top=TOP)             # 市庁舎の柱廊（奥行き 4 m。refs のミュンスター）
m.space("durchgang", (17, 20), (26, 42), ground="xm_cobble", top=6)           # 市庁舎の通り抜け

# ---- 周りの建物 ----
building((-48, -5), (-52, -38))        # 南の建物（駅前通りの西）
building((5, 48), (-52, -38))          # 南の建物（駅前通りの東）
building((-48, -44), (-38, 56))        # 西の外側
building((-36, -32), (-22, -10))       # 西の路地と広場のあいだ
building((-44, -32), (-4, 14))         # 西の路地の北
building((-44, -38), (14, 56))         # 教会の西の路地の西
building((-32, -28), (22, 42))         # 教会の西の路地と教会のあいだ
building((44, 48), (-38, 56))          # 東の外側
building((32, 36), (-22, -10))         # 東の路地と広場のあいだ
building((32, 44), (-4, 56))           # 東の路地の北（柱廊の東の端もふさぐ）
building((-38, 32), (50, 56))          # 裏の通りの北
building((20, 32), (42, 50))           # 裏の通りの東の端
m.box("xm_facade_c", (-5, 5), (0, H), (-53.5, -52))
gable("xm_gable", (-5, 5), (-53.5, -52), 5.0, "+z")           # 駅前通りの奥の、木組みの家
# 家並みの屋根。外側をふさぐ家は、外へ高くなる片流れにする
hip((-48, -5), (-52, -38), 6.2)
hip((5, 48), (-52, -38), 6.2)
shed((-48, -44), (-38, 56), 3.6, "-x")
shed((44, 48), (-38, 56), 3.6, "+x")
hip((-36, -32), (-22, -10), 2.7)
hip((32, 36), (-22, -10), 2.7)
hip((-44, -32), (-4, 14), 5.8)
hip((32, 44), (-4, 50), 5.8)
shed((-44, -38), (14.4, 50), 5.0, "-x")
hip((-32, -28), (22, 42), 2.7)
shed((-44, 32), (50, 56), 5.0, "+z")
hip((20.38, 31.6), (42, 49.6), 3.4)
for x in (-40, -28.8, -16):
    dormer((x, H + 0.55, -38.6), "+z")
for x in (16, 28.8, 38.4):
    dormer((x, H + 0.55, -38.6), "+z")
for z in (-0.4, 4.8, 10):
    dormer((-32.6, H + 0.55, z), "+x")
    dormer((32.6, H + 0.55, z), "-x")
for x, z, y, smoke in ((-22, -45, 20.6, True), (24, -45.6, 20.4, False), (-38.6, 7.4, 20.2, True), (38, 14.6, 20.2, True), (-34, -16.4, 17.0, False), (34, -14.8, 17.0, False), (7.6, 32, 21.8, False)):
    chimney(x, z, y, smoke)

# ---- 教会（x -28..-4、z 22..42）----
# 赤い砂岩の身廊と、正面の 2 つの塔。ばら窓と縦長の窓は、中の灯りで光る
STONE = "xm_sandstone"
NX, NAVE = -16, (-22.4, -9.6)
m.box(STONE, (-28, -4), (0, 13.2), (27.5, 42))
hip((-28, -4), (25, 42), 11.2, y=13.2)
m.box(STONE, NAVE, (0, 17.4), (22, 27.6))                      # 正面の壁
beam(STONE, [(NAVE[0], 17.4), (NAVE[1], 17.4), (NX, 24.4)], (22, 23), "z")
for side in (-1, 1):
    edge = NX + side * 6.4
    beam("xm_plaster", [(edge, 17.44), (edge + side * 0.22, 17.44), (NX, 24.68), (NX, 24.44)], (21.9, 23.1), "z")
    # 塔。下は壁とそろえ、8.4 m から上は 0.3 m 前へ出す
    tx0, tx1 = sorted((NX + side * 6.4, NX + side * 12))
    mid = (tx0 + tx1) / 2
    m.box(STONE, (tx0, tx1), (0, 8.4), (22, 27.5))
    m.box(STONE, (tx0, tx1), (8.4, 27), (21.7, 27.5))
    for y in (8.3, 18.6, 26.9):                                  # 階の境の帯
        m.box("xm_plaster", (tx0 - 0.12, tx1 + 0.12), (y, y + 0.32), (21.52, 27.62))
    m.sign("xm_lancet", (mid, 13.4, 21.7 - 0.14), 2.1, 8.0, "-z", thick=0.12, frame="xm_plaster", back=0.01)
    m.sign("xm_belfry", (mid, 22.75, 21.7 - 0.10), 2.6, 5.9, "-z", thick=0.08, frame="xm_plaster", back=0.01)
    inner = "+x" if side < 0 else "-x"
    m.sign("xm_belfry", ((tx1 + 0.10) if side < 0 else (tx0 - 0.10), 22.9, 24.6), 2.6, 5.9, inner, thick=0.08, frame="xm_plaster", back=0.01)
    outer = "-x" if side < 0 else "+x"
    m.sign("xm_belfry", ((tx0 - 0.10) if side < 0 else (tx1 + 0.10), 22.75, 24.6), 2.6, 5.9, outer, thick=0.08, frame="xm_plaster", back=0.01)
    # 銅ぶきの尖塔。四隅に小さな尖り
    m.cone("xm_copper", (mid, 27.2, 24.6), (mid, 41.5, 24.6), 3.0, sides=8, turn=22.5)
    for cx in (tx0 + 0.45, tx1 - 0.45):
        for cz in (22.2, 27.0):
            m.cone("xm_copper", (cx, 27.2, cz), (cx, 30.4, cz), 0.62, sides=4, turn=45)
    m.convex("glow_gold", [(mid + 0.24, 41.7, 24.6), (mid - 0.24, 41.7, 24.6), (mid, 41.7, 24.84), (mid, 41.7, 24.36), (mid, 42.3, 24.6), (mid, 41.3, 24.6)],
             [(0, 2, 4), (2, 1, 4), (1, 3, 4), (3, 0, 4), (0, 2, 5), (2, 1, 5), (1, 3, 5), (3, 0, 5)])
m.box("xm_plaster", (NAVE[0] + 0.02, NAVE[1] - 0.02), (8.36, 8.62), (21.84, 22.1))
m.box("xm_plaster", (NAVE[0] + 0.02, NAVE[1] - 0.02), (16.2, 16.46), (21.84, 22.1))
m.sign("xm_rose", (NX, 12.4, 21.86), 6.6, 6.6, "-z", thick=0.12, frame="xm_plaster", back=0.01)
m.sign("xm_clock", (NX, 19.4, 21.88), 2.4, 2.4, "-z", thick=0.10, frame="xm_plaster", back=0.01)
m.sign("xm_portal", (NX, 0.8 + 3.45, 21.84), 5.4, 6.9, "-z", thick=0.14, frame="xm_plaster", back=0.01)
for x in (-25.7, -5.45):                                            # 下の窓
    m.sign("xm_lancet", (x, 4.6, 21.86), 1.7, 6.4, "-z", thick=0.12, frame="xm_plaster", back=0.01)
for x, y in ((30.6, 5.6), (40.2, 5.6)):                             # 東の窓（教会と市庁舎のあいだ）
    m.sign("xm_lancet", (-3.86, y, x), 1.7, 6.4, "+x", thick=0.12, frame="xm_plaster", back=0.01)
m.sign("xm_lancet", (-3.86, 5.6, 25.6), 1.7, 6.4, "+x", thick=0.12, frame="xm_plaster", back=0.01)
for x in (-25.6, -20.8, -16, -11.2, -6.4):                          # 北の窓（裏の通り）
    m.sign("xm_lancet", (x, 6.9, 42.14), 1.7, 6.4, "+z", thick=0.12, frame="xm_plaster", back=0.01)
m.note("教会", -16, 32)
# 教会の階段（0.8 m 上がる踊り場）
m.stairs("xm_sandstone", (-22, -10), (0, 0.8), (18.5, 20.5), "+z", 4)
m.box("xm_sandstone", (-22, -10), (0, 0.8), (20.5, 22))
for x in (-19.35, -12.65):                                          # 扉の両わきの灯り
    m.box("xm_steel", (x - 0.14, x + 0.14), (3.9, 4.4), (21.55, 21.98))
    m.lamp((x, 3.86, 21.72), (0.24, 0.24), (70, 48, 26))
# 正面と塔を下から照らす灯り。控え壁の上に置く
for x, tx, ty in ((-23.0, -25.0, 17), (-9.0, -7.0, 17), (-22.3, -17.6, 14), (-9.7, -14.4, 14)):
    m.spot((x, 8.32, 21.0), (tx, ty, 21.7), (330, 210, 105), radius=0.13, beam=26, depth=0.2, material="xm_steel")

# 市庁舎（x 6..32、z 26..42）。1 階の南は柱廊（z 22..26）
m.box("xm_rathaus", (6, 17), (0, H), (26, 42))
m.box("xm_rathaus", (20, 32), (0, H), (26, 42))
m.box("xm_plaster", (16.98, 20.02), (4.5, 4.85), (25.98, 42.02))            # 通り抜けの天井
m.box("xm_rathaus", (17, 20), (4.8, H), (26, 42))                # 通り抜けの上
m.box("xm_plaster", (5.98, 32.02), (4.5, 4.85), (21.98, 26.02))             # 柱廊の天井
m.box("xm_rathaus", (6, 32), (4.8, H), (22, 26))                 # 柱廊の上（2 階の回廊は入れない）
hip((6, 32), (22, 42), 8.2)
# 正面の、段々の破風。真ん中に光る時計
GABLE = 19.2
for i, half in enumerate((4.8, 3.9, 3.0, 2.1, 1.2)):
    low = H + (0 if i == 0 else 1.6 * i)
    m.box("xm_plaster", (GABLE - half, GABLE + half), (low - 0.02, H + 1.6 * (i + 1)), (21.92, 22.6))
    if i < 4:
        for side in (-1, 1):
            a, b = sorted((GABLE + side * (half - 0.9), GABLE + side * (half + 0.06)))
            m.box("xm_snow", (a, b), (H + 1.6 * (i + 1) - 0.01, H + 1.6 * (i + 1) + 0.13), (21.86, 22.66))
    else:
        m.box("xm_snow", (GABLE - 1.26, GABLE + 1.26), (H + 8.0 - 0.01, H + 8.13), (21.86, 22.66))
m.cone("xm_copper", (GABLE, H + 8.1, 22.26), (GABLE, H + 10.2, 22.26), 0.4, sides=4, turn=45)
beam("xm_roof_tile", [(GABLE - 4.4, H), (GABLE + 4.4, H), (GABLE, H + 7.2)], (22.55, 33), "z")
m.sign("xm_clock", (GABLE, H + 4.7, 21.92 - 0.11), 2.4, 2.4, "-z", thick=0.1, frame="xm_plaster", back=0.01)
for x in (-2.7, -0.9, 0.9, 2.7):
    m.sign("xm_dormer", (GABLE + x, H + 1.75, 21.92 - 0.07), 1.3, 1.6, "-z", thick=0.06, frame="xm_plaster", back=0.01)
for x in (9.0, 12.2, 26.2, 29.4):
    dormer((x, H + 0.6, 22.7), "-z")
for x in (6, 10, 14, 18, 22, 26, 31.2):
    m.box("xm_sandstone", (x, x + 0.8), (0, 4.5), (22, 22.8))     # 柱廊の柱（赤い砂岩）
for x in (8.4, 12.4, 16.4, 20.4, 24.4, 28.6):
    m.lamp((x, 4.45, 24.2), (0.5, 0.5), LAMP)               # 柱廊の天井の吊り灯
for z in (28, 32, 36, 40):
    m.lamp((18.5, 4.45, z), (0.4, 0.8), LAMP)               # 通り抜けの天井
m.note("市庁舎", 19, 34)
# 教会と市庁舎のあいだを S 字に曲げ、裏の通りから広場への射線を切る
m.box("xm_sandstone", (-4, 3), (0, 8), (34, 38))                   # 教会の聖具室
m.box("xm_rathaus", (0, 6), (0, 6.4), (26.5, 30))                  # 市庁舎の別棟
shed((0, 6), (26.5, 30), 2.6, "+x", y=6.4)
beam("xm_roof_tile", [(33.7, 7.95), (33.7, 8.15), (36, 9.9), (38.3, 8.15), (38.3, 7.95)], (-3.9, 3.35), "x")      # 聖具室の屋根
m.sign("xm_lancet", (0.6, 4.2, 33.86), 1.4, 5.3, "-z", thick=0.12, frame="xm_plaster", back=0.01)
m.note("柱廊", 19, 24)

# ---- 屋台 ----
# 屋台の通路は 5 m 以上。どの通路も 25 m ほどで別の屋台に突き当たり、45 m を超えて見通せないようにする
# 南の列（電車の通りに売り場を向ける）。入口は西・中央・東の 3 か所で、西と東の端は建物に付ける
# 西と東の入口は、入った正面が島に突き当たる位置に置く
huts((-32, -16), (-20, -17.3), "-z")
huts((-10, -3), (-20, -17.3), "-z")
huts((3, 10), (-20, -17.3), "-z")
huts((16, 32), (-20, -17.3), "-z")
# 西と東の端の列。建物とのあいだ（幅 6 m）が路地からの裏道になる
huts((-26, -23.3), (-17.3, 10.5), "+x", rear=(0.36, 0.80))
huts((23.3, 26), (-17.3, 11.4), "-x", rear=(0.34, 0.78))      # 北の端はツリーの囲いに付ける
# 西と東の島（背中合わせの 2 列）
# 島の真ん中（z -4..1）を空け、グリューワインの広場から西と東の通路へ抜けられるようにする
# 北の島の通路側は短くし、通路の出口の角を手前から確かめられるようにする
for z0, z1 in ((-12.4, -4), (1, 7.5)):
    huts((-17.4, -14.7), (z0, z1), "-x")
    huts((-14.7, -12), (z0, z1), "+x")
    huts((12, 14.7), (z0, z1), "-x")
    huts((14.7, 17.4), (z0, z1), "+x")
# グリューワインの広場の北の角をふさぎ、A と B の前へは西と東の通路から入るようにする
huts((-12.5, -7), (4.8, 7.5), "-z", rear=(0.3,))
huts((7, 12.5), (4.8, 7.5), "-z", rear=(0.7,))
# 通路の途中をふさぐ短い列（南の通路を 3 つに分ける）
huts((-12, -9.3), (-17.3, -11), "-x", rear=(0.5,))
huts((9.3, 12), (-17.3, -11), "+x", rear=(0.5,))
# 中央
# グリューワインの屋台。八角形で、まわりをカウンターが囲む
GX, GZ = 0, -9.5
m.cylinder("xm_hut_wood", (GX, 0, GZ), (GX, 2.45, GZ), 3.0, 8)
for i in range(8):                                                  # 八角形の 8 面に、1 つおきに売り場の絵を掛ける
    a = (i + 0.5) * math.tau / 8
    at = 3.0 * math.cos(math.pi / 8) + 0.03
    half = 1.06
    out, along = (math.cos(a), math.sin(a)), (-math.sin(a), math.cos(a))
    corner = lambda side, deep: (GX + out[0] * (at + deep) + along[0] * side * half, GZ + out[1] * (at + deep) + along[1] * side * half)
    points = [(corner(side, deep)[0], y, corner(side, deep)[1]) for deep in (-0.02, 0.02) for side, y in ((-1, 1.12), (1, 1.12), (1, 2.38), (-1, 2.38))]
    m.convex(f"xm_stall_{(5, 2)[i % 2]}", points, [(0, 1, 2, 3), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)])
m.cylinder("xm_counter", (GX, 0, GZ), (GX, 1.1, GZ), 3.6, 8)       # カウンター
m.cylinder("xm_hut_wood", (GX, 2.4, GZ), (GX, 2.5, GZ), 4.2, 8)     # 屋根の庇と、板張りの天井
m.cone("xm_snow_roof", (GX, 2.5, GZ), (GX, 4.3, GZ), 4.2, sides=8)   # 屋根の上
rim = lambda r, y, sides, turn=0.0: [(r * math.cos((i + turn) * math.tau / sides), y, r * math.sin((i + turn) * math.tau / sides)) for i in range(sides + 1)]
m.string([(GX + x, y, GZ + z) for x, y, z in rim(4.24, 2.38, 8)], [WHITE], gap=0.2, radius=0.02, power=0.42, wink=0.25)
# 広場の空に張った電球。屋台の屋根の柱から、まわりの屋台の棟へ
MAST = 6.4
m.cylinder("xm_steel", (GX, 4.1, GZ), (GX, MAST, GZ), 0.05, 6)
star((GX, MAST + 0.42, GZ), 0.42, power=0.8)
for ex, ez in ((-13.18, -11.6), (-13.18, -4.8), (-13.18, 2.2), (-8.6, 6.4), (-7, -18.8), (13.18, -11.6), (13.18, -4.8), (13.18, 2.2), (8.6, 6.4), (7, -18.8), (-1.5, 1.6), (1.5, 1.6)):
    m.cylinder("xm_steel", (ex, 2.7, ez), (ex, 3.55, ez), 0.025, 4)
    m.string([(GX, MAST - 0.1, GZ), (ex, 3.5, ez)], [WHITE], gap=0.42, radius=0.024, sag=0.7, power=0.07, wink=0.25, wire=WIRE)
# 立ち飲みテーブル（樽の台に直径 1 m の天板。refs のシェーンブルン）
for tx, tz in ((-7.1, -1), (7.1, -1)):
    m.cylinder("xm_barrel", (tx, 0, tz), (tx, 0.95, tz), 0.3, 10)
    m.cylinder("xm_counter", (tx, 0.95, tz), (tx, 1.05, tz), 0.5, 10)
m.note("グリューワイン", GX, GZ + 5.5)
# グリューワインの屋台の北に背中合わせの屋台。広場を東西に分け、西と東の抜け道どうしを見通せないようにする
huts((-2.7, 0), (-6.3, 2), "-x")
huts((0, 2.7), (-6.3, 2), "+x")
# 教会の西の路地の出口（広場の北西の角）の屋台
huts((-32, -29.3), (8, 13), "+x")
# 計量所（広場の北の真ん中に立つ古い建物）。教会と市庁舎の並びまで届き、A と B を分ける
# 1 階に幅 3.5 m の通り抜け。教会と市庁舎のあいだの通りから中庭に入り、グリューワインの広場へ出る
WX0, WX1, WZ0, WZ1 = -7, 7, 6, 22
# 通り抜けは中庭を挟んで、南の口（東寄り）と北の口（西寄り）をずらし、まっすぐ見通せないようにする
DOOR_H = 3.5
m.box("xm_facade_c", (WX0, -5), (0, H), (WZ0, WZ1))
m.box("xm_facade_c", (5, WX1), (0, H), (WZ0, WZ1))
m.box("xm_facade_c", (-5, 1.5), (0, H), (WZ0, 10))                 # 南の棟（口は x 1.5..5）
m.box("xm_plaster", (1.48, 5.02), (DOOR_H, DOOR_H + 0.35), (WZ0 - 0.02, 10.02))   # 口の天井
m.box("xm_facade_c", (1.5, 5), (DOOR_H + 0.3, H), (WZ0, 10))
m.box("xm_facade_c", (0, 5), (0, H), (18, WZ1))                    # 北の棟（口は x -4..0。教会の角にそろえる）
m.box("xm_facade_c", (-5, -4), (0, H), (18, WZ1))
m.box("xm_plaster", (-4.02, 0.02), (DOOR_H, DOOR_H + 0.35), (17.98, WZ1 + 0.02))
m.box("xm_facade_c", (-4, 0), (DOOR_H + 0.3, H), (18, WZ1))
gable("xm_gable", (WX0, WX1), (WZ0 - 0.04, 10), 7.0, "-z")            # 広場を向いた、木組みの妻壁
hip((WX0, WX1), (18, WZ1), 2.6)
for x0, x1 in ((WX0, -5), (5, WX1)):
    beam("xm_roof_tile", [(x0 - OVER, H - 0.05), (x0 - OVER, H + 0.1), ((x0 + x1) / 2, H + 1.4), (x1 + OVER, H + 0.1), (x1 + OVER, H - 0.05)], (10, 18), "z")
m.lamp((3.25, DOOR_H - 0.05, 8), (0.4, 1.2), WARM)          # 口の天井の灯り
m.lamp((-2, DOOR_H - 0.05, 20), (0.4, 1.2), WARM)
# 中庭の真ん中の市場の泉（台座と像）。南北の口を斜めに見通す線を切る
m.cylinder("xm_sandstone", (0.5, 0, 14), (0.5, 0.6, 14), 1.25, 8)
m.cylinder("xm_sandstone", (0.5, 0.55, 14), (0.5, 3.4, 14), 1.1, 8)
m.cylinder("xm_snow", (0.5, 0.6, 14), (0.5, 0.68, 14), 1.29, 8)
m.cylinder("xm_snow", (0.5, 3.4, 14), (0.5, 3.48, 14), 1.14, 8)
m.cone("xm_copper", (0.5, 3.4, 14), (0.5, 4.7, 14), 0.46, top=0.16, sides=8)      # 銅の像
m.cylinder("xm_copper", (0.5, 4.7, 14), (0.5, 4.98, 14), 0.13, 8)
for side in (-1, 1):
    m.convex("xm_copper", [(0.5 + side * 0.08, 3.8, 14.1), (0.5 + side * 0.08, 4.65, 14.1), (0.5 + side * 0.72, 4.95, 14.2), (0.5 + side * 0.3, 4.3, 14.3)],
             [(0, 1, 2), (0, 1, 3), (1, 2, 3), (0, 2, 3)])
m.note("計量所の中庭", 0, 11)

# ---- A：市庁舎前のツリーとステージ ----
TREE = (20.5, 13.5)
tx, tz = TREE
# ツリー（高さ 22 m。refs のミュンヘン）。根元は木の囲い。枝は 9 段で、先の尖った枝が段ごとに並ぶ。針葉は、焼き込みのときに散らす（xm_bough の枝先）
m.cylinder("xm_hut_wood", (tx, 0, tz), (tx, 0.95, tz), 4.2, 8)
m.cylinder("xm_bough", (tx, 0.9, tz), (tx, 2.1, tz), 4.0, 12)
m.cone("xm_bough", (tx, 2.1, tz), (tx, 3.4, tz), 4.0, top=3.1, sides=12)
for y0, rad, tips in ((2.0, 4.2, 22), (4.1, 3.7, 20), (6.3, 3.15, 18), (8.5, 2.65, 16), (10.6, 2.2, 14), (12.6, 1.75, 12), (14.5, 1.35, 10), (16.3, 0.98, 9), (18.0, 0.62, 7)):
    top = y0 + rad * 1.95 + 0.2
    candles(tx, tz, top, boughs(tx, tz, y0, top, rad, tips), 0.36, 0.72, 0.028, 0.03, 0.2)
m.cylinder("steel", (tx, 19.3, tz), (tx, 20.6, tz), 0.04, 6)
star((tx, 21.3, tz), 1.0, power=3.0)
m.note("ツリー", tx, tz - 5)
# ステージ（6×4 m、高さ 1 m、屋根付き。refs の屋根付きステージ）。東は建物、奥は柱廊に付けて、裏に隠れる所を作らない
m.box("xm_counter", (26, 32), (0, 1.0), (17.7, 21.7))
m.stairs("xm_counter", (27, 29), (0, 1.0), (16.2, 17.7), "+z", 5)
m.box("xm_curtain", (26, 32), (0, 4.5), (21.7, 22))              # 奥の幕の壁
for px, pz in ((26.15, 17.85), (26.15, 21.55)):
    m.cylinder("xm_steel", (px, 1.0, pz), (px, 4.95, pz), 0.1, 6)
m.box("xm_steel", (25.8, 32), (4.95, 5.25), (17.5, 21.95))      # 屋根
m.lamp((29, 4.9, 19.7), (4.0, 0.3), (24, 20, 16))            # 照明のバー
snowed((25.8, 31.94), (17.5, 21.9), 5.25)
m.box("xm_steel", (31.2, 31.9), (1.0, 2.8), (17.85, 18.55))     # スピーカー（ステージの上の端）
m.note("ステージ", 29, 19.5)
# 薪の山（設置した後に攻撃が身を隠す。柱廊と通り抜けから来る守りに向ける）
m.box("xm_firewood", (11.5, 14), (0, 1.25), (16.5, 17.7))
snowed((11.5, 14), (16.5, 17.7), 1.25)
m.site("A", (10, 24), (0, 3), (8, 21))

# ---- B：教会前の回転木馬 ----
CAROUSEL = (-18.5, 13.5)
cx, cz = CAROUSEL
# 直径 8.2 m、高さ 4.8 m（refs の大型）。床は 0.3 m で上がれる。柱と木馬のあいだを通れる
m.cylinder("xm_counter", (cx, 0, cz), (cx, 0.3, cz), 4.1, 16)
m.cylinder("xm_carousel", (cx, 0.25, cz), (cx, 3.45, cz), 1.2, 12)      # 真ん中の機械の囲い
m.cylinder("xm_carousel", (cx, 3.4, cz), (cx, 3.9, cz), 4.3, 16)        # 天蓋
m.cone("xm_carousel", (cx, 3.88, cz), (cx, 5.5, cz), 4.2, top=0.2, sides=16)
star((cx, 5.95, cz), 0.45, power=0.6)
# 木馬は 4 頭。柱と木馬の組のあいだは 4 m あり、台の上をまっすぐ通り抜けられる
for i in range(4):
    a = math.radians(i * 90)
    px, pz = cx + 3.4 * math.sin(a), cz + 3.4 * math.cos(a)
    m.cylinder("steel", (px, 0.3, pz), (px, 3.45, pz), 0.05, 6)     # 真鍮の柱
    m.box("xm_carousel", (px - 0.6, px + 0.6), (0.85, 1.5), (pz - 0.15, pz + 0.15), rotate=[0, i * 90 + 90, 0])
m.note("回転木馬", cx, cz - 6)
# 東西の裏道の路地の口より南（6×7 m の行き止まり）は、屋台の物置でふさぐ
for x in ((25.95, 32.05), (-32.05, -25.95)):
    m.box("xm_hut_wood", x, (0, 2.6), (-17.35, -10.05))
    m.box("xm_hut_wood", (x[0] - 0.1, x[1] + 0.1), (2.6, 2.68), (-17.42, -9.6))
    snowed(x, (-17.35, -9.75), 2.68, 0.14, 0.08)
    m.sign("xm_door_2", (sum(x) / 2, 1.2, -9.99), 1.35, 2.4, "+z", thick=0.04, frame="xm_hut_wood", back=0.01)
    m.string([(x[0] + 0.1, 2.56, -9.72), (x[1] - 0.1, 2.56, -9.72)], [WHITE], gap=0.2, radius=0.018, power=0.42, wink=0.25)
# 東西の裏道の途中の、壁に付けた荷の山
m.box("xm_firewood", (30.8, 32), (0, 1.25), (-3, -0.5))
m.box("xm_firewood", (-32, -30.8), (0, 1.25), (-3, -0.5))
snowed((30.8, 31.95), (-3, -0.5), 1.25)
snowed((-31.95, -30.8), (-3, -0.5), 1.25)
# 木箱の山（同じく、教会の西の路地から来る守りに向ける）
m.box("xm_firewood", (-32, -29.36), (0, 1.25), (12.9, 15.4))
snowed((-31.95, -29.36), (12.9, 15.4), 1.25)
m.site("B", (-28, -9), (0, 3), (5, 20))

# ---- 路面電車 ----
# 通りの東西の見通しは、奥行きの重なる 2 つの物を、斜めに抜ける隙間を空けて置いて切る（電車の北と南に 1 組ずつ）
m.box("xm_tram", (-30, 15), (0, 3.6), (-31.2, -28.8))        # 北の線路に止まっている電車（45 m、2 両）
m.box("xm_tram", (14, 44), (0, 3.6), (-37.9, -35.5))         # 南の線路に止まっている電車（2 両、30 m）。南の歩道をふさぎ、東の建物まで届く
m.sign("xm_tram_front", (15.05, 1.8, -30), 2.4, 3.6, "+x", thick=0.04, frame="xm_steel", back=0.01)
m.sign("xm_tram_front", (-30.05, 1.8, -30), 2.4, 3.6, "-x", thick=0.04, frame="xm_steel", back=0.01)
m.sign("xm_tram_front", (13.95, 1.8, -36.7), 2.4, 3.6, "-x", thick=0.04, frame="xm_steel", back=0.01)
snowed((-30, 15), (-31.2, -28.8), 3.6, 0.1, 0.02)
snowed((14, 43.9), (-37.9, -35.5), 3.6, 0.1, 0.02)
m.box("xm_setts", (-34, 12), (0, 0.3), (-28.7, -25))           # ホーム（高さ 0.3 m。refs の乗降高さ 34 cm）


# 待合所（ガラスの奥の壁と屋根、奥行き 1.3 m。refs のバーゼル）
def shelter(x0, x1, z_back, z_front):
    zs = sorted((z_back, z_front))
    out = 0.1 if z_front > z_back else -0.1
    m.box("xm_steel", (x0, x1), (0.3, 2.5), tuple(sorted((z_back, z_back + out))))
    m.box("xm_steel", (x0, x0 + 0.1), (0.3, 2.5), zs)
    m.box("xm_steel", (x1 - 0.1, x1), (0.3, 2.5), zs)
    m.box("xm_steel", (x0 - 0.1, x1 + 0.1), (2.5, 2.62), (zs[0] - 0.1, zs[1] + 0.1))
    m.lamp(((x0 + x1) / 2, 2.45, (zs[0] + zs[1]) / 2), (x1 - x0 - 0.6, 0.2), (14, 15, 16))
    snowed((x0 - 0.1, x1 + 0.1), (zs[0] - 0.1, zs[1] + 0.1), 2.62, 0.1, 0.03)


shelter(3, 7, -25.1, -26.2)
m.box("xm_steel", (2.3, 2.95), (0.3, 2.0), (-26.2, -25.8))    # 券売機
# 北の組：ホームの上の売店とトイレの車、その先の焼きソーセージの売店
m.box("xm_hut_wood", (-24, -20), (0, 2.9), (-28.9, -23.6))
m.box("xm_hut_wood", (-20, -16.5), (0, 2.9), (-26.2, -19.9))      # 列のカウンターに付け、通りの北の端を切る
m.box("xm_hut_wood", (9.6, 12.2), (0, 2.9), (-26, -23))             # 東の入口の前の新聞の売店
# 南の組：新聞の売店と、電車に寄せたクリスマスツリーの売り場
m.box("xm_hut_wood", (-27, -22), (0, 2.9), (-38, -33.8))
m.box("xm_hut_wood", (-18, -12), (0, 2.2), (-34.6, -31.1))
# 東：トイレの車と、電車の北に寄せたキッチンカー
m.box("xm_hut_wood", (18, 21), (0, 2.9), (-29.5, -19.9))         # 列のカウンターに付ける。電車の端とは 3 m 空ける
m.box("xm_hut_wood", (25, 27.5), (0, 2.9), (-35.4, -27.0))
for x, z, y, sides in (((-24, -20.15), (-28.6, -23.6), 2.9, "wn"), ((-20, -16.5), (-26.2, -19.9), 2.9, "wes"), ((9.6, 12.2), (-26, -23), 2.9, "wesn"), ((-27, -22), (-37.85, -33.8), 2.9, "wen"),
                       ((-18, -12), (-34.6, -31.35), 2.2, "wes"), ((18, 21), (-29.5, -19.9), 2.9, "wes"), ((25, 27.5), (-35.35, -27.0), 2.9, "wen")):
    lidded(x, z, y, sides)
# 売店の、灯りのともる売り場
for kind, at, facing in ((1, (10.9, 1.62, -26.05), "-z"), (3, (-24.5, 1.62, -33.75), "+z"), (5, (24.95, 1.62, -31.2), "-x"), (0, (-20.6, 1.62, -23.55), "+z"), (2, (-15, 1.5, -34.65), "-z")):
    m.sign(f"xm_stall_{kind}", at, 2.4, 1.2, facing, thick=0.04, frame="xm_hut_wood", back=0.01)
m.note("路面電車", -9, -30)

# ---- 小物 ----
# 街灯（細い柱と、下を照らす灯具）
for lx, lz in ((-31.85, -22.15), (-6, -23), (9.55, -22.95), (31.85, -22.15), (-40, -34), (4.85, -37.85), (43.85, -33),
               (-43.85, -14), (43.85, -14), (-31.85, -9.6), (31.85, -9.6), (-4.3, 14), (7.15, 18), (-1, 44),
               (-37.6, 30), (-37.6, 18), (-37.5, 49.6), (19.6, 49.6), (-16, 49.6), (4.6, -48),
               (5.6, 32.5), (-3, 49.85), (-3.85, 29)):
    m.cylinder("xm_steel", (lx, 0, lz), (lx, 4.2, lz), 0.08, 6)
    m.box("xm_steel", (lx - 0.2, lx + 0.2), (4.2, 4.7), (lz - 0.2, lz + 0.2))
    m.lamp((lx, 4.15, lz), (0.35, 0.35), LAMP)
# 広告塔（ドイツの街角の円柱）
for ax, az in ((-43.3, -23.5), (-8.32, 49.3)):
    m.cylinder("xm_poster", (ax, 0, az), (ax, 3.0, az), 0.6, 12)
    m.cylinder("xm_steel", (ax, 2.95, az), (ax, 3.3, az), 0.7, 12)
# 通りの空に張った、もみの飾りと星
def garland(a, b, y, sag=0.75, hang=0.45):
    m.string([(a[0], y, a[1]), (b[0], y, b[1])], [WHITE, WHITE, GOLD], gap=0.33, radius=0.026, sag=sag, power=0.09, wink=0.3, wire=BOUGH)
    x, z = (a[0] + b[0]) / 2, (a[1] + b[1]) / 2
    low = y - sag - hang
    m.cylinder("xm_steel", (x, low, z), (x, y - sag, z), 0.008, 3)
    star((x, low - 0.3, z), 0.34, power=0.5)


for z in (-49.4, -45.2, -41.4, -38.3):
    garland((-5, z), (5, z), 5.9)                             # 駅前通り
for z in (-20, -15.6, -11.2):
    garland((-44, z), (-36, z), 5.5)                          # 西と東の路地
    garland((36, z), (44, z), 5.5)
for z in (24, 31, 38):
    garland((-38, z), (-32, z), 5.2, sag=0.6)                 # 教会の西の路地
for z in (32, 40.4):
    garland((-4, z), (6, z), 5.6)                             # 教会と市庁舎のあいだ
for x in (-26, -16.5, -7, 11):
    garland((x, 42), (x, 50), 5.6)                            # 裏の通り
# 屋台の通路の空を、左右の棟のあいだで行き来する電球
for side in (-1, 1):
    posts = [(side * (24.48 if i % 2 == 0 else 16.22), z) for i, z in enumerate((-16.2, -12, -8.2, -4.6, -1.6, 1.4, 4.3, 7.1, 9.8))]
    for x, z in posts:
        m.cylinder("xm_steel", (x, 2.7, z), (x, 3.65, z), 0.025, 4)
    m.string([(x, 3.6, z) for x, z in posts], [WHITE, WHITE, WHITE, GOLD], gap=0.42, radius=0.024, sag=0.4, power=0.06, wink=0.25, wire=WIRE)
# 柱廊の柱から柱へ
m.string([(x + 0.4, 4.42, 21.9) for x in (6, 10, 14, 18, 22)] + [(25.8, 4.42, 21.9)], [WHITE, GOLD, WHITE, RED], gap=0.3, radius=0.024, sag=0.5, power=0.06, wink=0.3, wire=BOUGH)
# ステージの屋根のふち
m.string([(25.76, 4.92, 21.9), (25.76, 4.92, 17.46), (32, 4.92, 17.46)], [RED, GOLD, WHITE, GOLD], gap=0.3, radius=0.03, power=0.04, wink=0.7)
# 回転木馬の天蓋のふち
for y in (3.36, 3.94):
    m.string([(cx + x, y, cz + z) for x, _, z in rim(4.34, 0, 16)], [GOLD, WHITE, RED, WHITE], gap=0.28, radius=0.028, power=0.03, wink=0.7)
# 樽と鉢植えのもみの木（屋台の列の端）
for bx, bz in ((-3.6, -16.99), (21.37, -16.99), (-23.04, 4.6), (23.04, -4.4)):
    m.cylinder("xm_barrel", (bx, 0, bz), (bx, 0.88, bz), 0.29, 10)
for fx, fz in ((-26.62, 4.8), (26.62, 2.3), (22.28, -16.68)):
    m.cylinder("xm_hut_wood", (fx, 0, fz), (fx, 0.6, fz), 0.45, 8)
    for y0, rad, tips in ((0.62, 0.58, 9), (1.05, 0.46, 8), (1.45, 0.32, 7)):
        top = y0 + rad * 1.7
        candles(fx, fz, top, boughs(fx, fz, y0, top, rad, tips, 0.04, 0.84, material="xm_fir"), 0.3, 0.3, 0.014, 0.0, 0.09)
# 教会の控え壁（階段の両わき）
m.box("xm_sandstone", (-23.4, -22), (0, 8), (20.5, 22))
m.box("xm_sandstone", (-10, -6.9), (0, 8), (20.5, 22))
# 裏の通りの、市の道具をしまう小屋
for x, z, facing in (((-24, -19), (41.95, 45.8), "+z"), ((-14, -9), (45.4, 49.6), "-z"), ((8, 14), (41.95, 45.4), "+z")):
    m.box("xm_hut_wood", x, (0, 2.6), z)
    beam("xm_snow_roof", [(z[0] - 0.2, 2.56), (z[0] - 0.2, 2.68), (sum(z) / 2, 3.7), (z[1] + 0.2, 2.68), (z[1] + 0.2, 2.56)], (x[0] - 0.2, x[1] + 0.2), "x")
    line, out = (z[1], 1) if facing == "+z" else (z[0], -1)
    m.sign("xm_door_2", (sum(x) / 2 - 1.0, 1.15, line + out * 0.06), 1.3, 2.3, facing, thick=0.04, frame="xm_hut_wood", back=0.01)
    m.sign("xm_dormer", (sum(x) / 2 + 1.1, 1.5, line + out * 0.06), 1.0, 1.2, facing, thick=0.04, frame="xm_hut_wood", back=0.01)
    m.box("xm_hut_wood", (x[0] - 0.22, x[1] + 0.22), (2.5, 2.555), (z[0] - 0.19, z[1] + 0.19))      # 軒の天井と、軒先の板
    for edge, far in ((z[0] - 0.2, z[0] - 0.23), (z[1] + 0.2, z[1] + 0.23)):
        m.box("xm_hut_wood", (x[0] - 0.22, x[1] + 0.22), (2.48, 2.67), tuple(sorted((edge, far))))
    m.string([(x[0] - 0.1, 2.44, line + out * 0.14), (x[1] + 0.1, 2.44, line + out * 0.14)], [WHITE], gap=0.2, radius=0.018, power=0.3, wink=0.25)
# 家の扉
for kind, x, z, facing in ((0, -5, -44.8, "+x"), (1, 5, -41.6, "-x"), (2, 0, -52, "+z"), (0, -9.6, -38, "+z"), (2, -35.2, -38, "+z"), (0, 9.6, -38, "+z"),
                           (2, -44, -16, "+x"), (0, -36, -12.8, "-x"), (1, 44, -12.8, "-x"), (2, 36, -19.2, "+x"),
                           (1, -32, 3.2, "+x"), (0, 32, 3.2, "-x"), (1, 32, 12.8, "-x"), (0, -35.2, -4, "-z"), (1, 35.2, -4, "-z"),
                           (2, -38, 25.6, "+x"), (0, -32, 32, "-x"), (1, -28.8, 50, "-z"), (0, 6.4, 50, "-z"), (2, 20, 44.8, "-x"),
                           (2, 9.6, 26, "-z"), (2, 25.6, 26, "-z"), (0, -3.2, 6, "-z")):
    door(kind, x, z, facing)

# ---- 看板 ----
# 黒板のメニューは、グリューワインの屋台に付いた背中合わせの屋台の売り場に掛ける
m.sign("xm_menu_gluehwein", (2.31, 1.7, -2.2), 0.9, 0.7, "+x", frame="xm_hut_wood", back=0.01)
m.sign("xm_menu_gluehwein", (-2.31, 1.7, -2.2), 0.9, 0.7, "-x", frame="xm_hut_wood", back=0.01)
# 店の名前の板（売り場の上、庇の下）
# sign() は板を at の奥に置くので、at は取り付ける面から厚み + 隙間（0.06 m）だけ手前にする
for picture, at, facing in (("xm_board_bratwurst", (22.82, 2.55, -9), "-x"), ("xm_board_mandeln", (-22.82, 2.55, -4), "+x"),
                            ("xm_board_crepes", (11.53, 2.55, -8), "-x"), ("xm_board_lebkuchen", (-11.53, 2.55, -8), "+x"),
                            ("xm_board_bratwurst", (-24.5, 2.55, -20.48), "-z"), ("xm_board_mandeln", (24.5, 2.55, -20.48), "-z"),
                            ("xm_board_lebkuchen", (-6.5, 2.55, -20.48), "-z"), ("xm_board_crepes", (6.5, 2.55, -20.48), "-z")):
    m.wide_sign(picture, at, 1.5, 0.5, facing, frame="xm_hut_wood", back=0.0)
# 停留所の標識（待合所の横）
m.sign("xm_stop_h", (7.06, 2.1, -25.65), 0.5, 0.5, "+x", frame="xm_steel", back=0.01)
# 爆弾を置く所の印。通路の出口と広場の側から見える所に 1.2 m 四方の板
m.sign("xm_site_a", (14.4, 1.9, 21.94), 0.7, 0.7, "-z", frame="xm_hut_wood", back=0.01)       # 柱廊の柱
m.sign("xm_site_a", (7.06, 2.4, 14), 1.2, 1.2, "+x", frame="xm_hut_wood", back=0.01)          # 計量所の東の壁
m.sign("xm_site_a", (29, 3.0, 21.64), 1.2, 1.2, "-z", frame="xm_hut_wood", back=0.01)         # ステージの幕
m.sign("xm_site_b", (-8.45, 2.2, 20.44), 1.2, 1.2, "-z", frame="xm_hut_wood", back=0.01)      # 教会の控え壁
m.sign("xm_site_b", (-7.06, 2.4, 14), 1.2, 1.2, "-x", frame="xm_hut_wood", back=0.01)         # 計量所の西の壁

# ---- 開始位置 ----
# 守りは裏の通りに広げて置く。西の者は教会の西の路地から B へ、東の者は市庁舎の通り抜けから A へ早く出られる
for i, x in enumerate((-2.4, -1.2, 0, 1.2, 2.4)):
    m.spawn("attack", (x, 0, -44 + (i % 2) * 1.2), 0)
for x, z in ((-11.5, 43.8), (-4, 49.2), (-1.5, 48.6), (1.5, 49.2), (4, 48.6)):
    m.spawn("defend", (x, 0, z), 180)

# ---- 想定の道 ----
m.route("attack", [(0, -44), (0, -33), (-33, -33), (-33, -24), (-40, -22), (-40, -7), (-29, -7), (-29, 6), (-22, 13)])   # 西の路地 → 裏道 → B
m.route("attack", [(0, -44), (0, -33), (-33, -33), (-33, -23), (-13, -22), (-13, -14), (-20, -13), (-20, 10)])         # 西の入口 → B の通路
m.route("attack", [(0, -44), (0, -33), (18, -33), (23, -27), (13, -22), (13, -14), (20, -13), (20, 8)])                 # 東の入口 → A の通路
m.route("attack", [(0, -44), (0, -33), (18, -33), (23, -27), (40, -22), (40, -7), (29, -7), (29, 12), (24, 14)])         # 東の路地 → 裏道 → A
m.route("attack", [(0, -44), (0, -33), (18, -33), (23, -27), (0, -22), (0, -15), (-6, -12), (-6, -1.5), (-20, -1.5)])    # 中央 → 広場 → B の通路
m.route("defend", [(1, 46), (4.5, 36), (-2, 28), (2, 24), (16, 24), (16, 18)])            # 教会と市庁舎のあいだ → 柱廊 → A
m.route("defend", [(1, 46), (18.5, 46), (18.5, 24), (16, 18)])                          # 市庁舎の通り抜け → A
m.route("defend", [(-14, 46), (-35, 46), (-35, 17), (-22, 14)])                         # 教会の西の路地 → B
m.route("defend", [(1, 46), (4.5, 36), (-2, 28), (-3, 20), (0, 14), (3, 8), (3, 4)])    # 計量所の中庭 → グリューワインの広場
m.note("防御", -7, 48.8)
m.note("攻撃", 0, -47)

print(m.write())
print(m.plan(scale=7.0))
