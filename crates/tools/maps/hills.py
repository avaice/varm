#!/usr/bin/env python3
# HILLS — 都心の高層オフィスビルの低層部（1F・2F）と南の広場
# 建物は 48 × 32 m。西にロビー（A は 2F の受付・ゲート）、中にギャラリア、東に荷さばき場（B は 2F の事務室）
#   python3 crates/tools/maps/hills.py           hills.json と docs/hills-layout.svg を書く
#   python3 crates/tools/maps/hills.py --signs   1 面に貼る絵の名前と大きさ（m）を並べる
# 東が +x、北が +z、上が +y。長さは m
# 材質は hl_ で始める。textures/materials.json にまだない材質は、FALLBACK の共通の材質で描く
import json
import os
from math import cos, degrees, sin
import random
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from varm_map import Map

F2 = 5.0          # 2F の床
SLAB = 0.3        # 床の厚さ
TOP = 7.8         # 事務室の天井（基準階の天井高 2.8 m。refs のまとめ）
ROOF = 9.0        # 屋根の下面（吹き抜け、2F ロビー、2F の中の天井）
T = 0.3           # 壁の厚さ
DOOR = 2.4        # 扉の高さ

MATERIALS = set(json.load(open(os.path.join(HERE, "../textures/materials.json"))))
FALLBACK = [
    ("hl_granite", "floor"), ("hl_paving", "floor"), ("hl_sidewalk", "floor"), ("hl_asphalt", "floor"),
    ("hl_concrete_floor", "floor"), ("hl_carpet", "floor"), ("hl_soil", "floor"),
    ("hl_stone", "wall"), ("hl_plaster", "wall"), ("hl_concrete", "wall"), ("hl_neighbor", "wall"),
    ("hl_ceiling", "ceiling"), ("hl_slab", "ceiling"),
    ("hl_wood", "crate"), ("hl_desk", "crate"), ("hl_pallet", "crate"), ("hl_carton", "crate"),
    ("hl_leaf", "crate"), ("hl_bark", "crate"),
    ("hl_alu", "steel"), ("hl_stainless", "steel"), ("hl_gate", "steel"), ("hl_rubber", "steel"),
    ("hl_cage", "steel"), ("hl_tire", "steel"), ("hl_truck", "steel"),
]


def material(name):
    if name in MATERIALS or not name.startswith("hl_"):
        return name
    return next((v for k, v in FALLBACK if name.startswith(k)), "painted")


m = Map("hills")
m.light(sun=(0.35, 0.8, -0.5), color=(5.4, 5.0, 4.3), horizon=(1.5, 1.6, 1.8), zenith=(0.55, 0.8, 1.4), glow=(1.0, 0.8, 0.55))
m.wear = 0.25


# 壁。gaps は扉などの開口 (a, b) か (a, b, 高さ)。開口の上は y1 まで壁で埋める
def wall_x(x, z0, z1, y0, y1, gaps=(), mat="hl_stone"):
    cut(lambda a, b, ya, yb: m.box(mat, (x - T / 2, x + T / 2), (ya, yb), (a, b)), z0, z1, y0, y1, gaps)


def wall_z(z, x0, x1, y0, y1, gaps=(), mat="hl_stone"):
    cut(lambda a, b, ya, yb: m.box(mat, (a, b), (ya, yb), (z - T / 2, z + T / 2)), x0, x1, y0, y1, gaps)


def cut(put, s0, s1, y0, y1, gaps):
    at = s0
    for g in sorted(gaps):
        a, b = g[0], g[1]
        h = g[2] if len(g) > 2 else DOOR
        if a > at:
            put(at, a, y0, y1)
        if y0 + h < y1:
            put(a, b, y0 + h, y1)
        at = b
    if at < s1:
        put(at, s1, y0, y1)


# 平面図の書き込み。0 が 1F、1 が 2F
NOTES = ([], [])
ROUTES = ([], [])


def note(level, text, x, z):
    NOTES[level].append((text, x, z))


def route(level, team, points):
    ROUTES[level].append((team, points))


# 1 面に貼る絵。at は壁の面の上の点。板の厚みの分だけ部屋の側に出す
SIGNS = {}


def sign(picture, at, width, height, facing, thick=0.05, frame="hl_alu", wide=False):
    out = 1 if facing[0] == "+" else -1
    x, y, z = at
    if facing[1] == "z":
        z += out * thick
    else:
        x += out * thick
    if wide:
        count = m.wide_sign(picture, (x, y, z), width, height, facing, thick, frame)
        SIGNS[picture] = (width, height, count)
    else:
        m.sign(picture, (x, y, z), width, height, facing, thick, frame)
        SIGNS[picture] = (width, height, 1)


# 床。下の面（下の階の天井）と上の仕上げを分ける
def slab(x, z, under="hl_ceiling", top="hl_granite"):
    m.box(under, x, (F2 - SLAB, F2 - 0.03), z)
    m.box(top, x, (F2 - 0.03, F2), z)


# 吹き抜けの手すり。ガラスの上にステンレスの笠木
def rail(x, z, y=F2):
    m.box("hl_glass", x, (y, y + 1.1), z)
    m.box("hl_stainless", x, (y + 1.1, y + 1.2), z)


def column(x, z, y0, y1, w=1.0, mat="hl_stone"):
    m.box(mat, (x - w / 2, x + w / 2), (y0, y1), (z - w / 2, z + w / 2))


# 1F から 2F へまっすぐ上がる階段（30 度、25 段）。z0 から北へ上がる。sides の x に手すり
RUN = F2 * 3 ** 0.5   # 8.66 m


def straight(x0, x1, z0, sides, mat="hl_granite", glass=True):
    m.stairs(mat, (x0, x1), (0, F2), (z0, z0 + RUN), "+z", 25)
    zc = z0 + RUN / 2
    # 傾いた手すりの上面は歩ける坂で、階段から下り向きに跳べば乗れる。だから 2F まで続けない：
    # 斜めの区間（傾きに沿って s = -5..SB）は上端 4.1 m で止め（乗っても目が 2F の際の天端 6.2 より下）、
    # その先は床から 2F の手すりの高さまでの壁柱
    SB = 1.0
    mid, half = (SB - 5) / 2, (SB + 5) / 2
    for xa, xb in sides:
        gy, gz = F2 / 2 + 0.625 + 0.5 * mid, zc + 0.866 * mid                 # ガラスの中心
        m.box("hl_glass" if glass else "hl_alu", (xa, xb), (gy - 0.575, gy + 0.575), (gz - half, gz + half), rotate=(-30, 0, 0))
        # 笠木。ガラスの上に載せ、ガラスより張り出さない
        hy, hz = gy + 0.625 * 0.866, gz - 0.625 * 0.5
        m.box("hl_rubber" if glass else "hl_alu", (xa + 0.01, xb - 0.01), (hy - 0.05, hy + 0.05), (hz - half, hz + half), rotate=(-30, 0, 0))
        # 下の端の親柱。傾いた端の上の角は外へ張り出すので、床から包む
        m.box("hl_stainless" if glass else "hl_alu", (xa - 0.05, xb + 0.05), (0, 1.35), (z0 - 0.45, z0 + 0.6))
        # 上の壁柱。斜めの区間の端を包む
        m.box("hl_stone", (xa - 0.05, xb + 0.05), (0, F2 + 1.2), (zc + 0.866 * SB - 0.4, z0 + RUN - 0.03))


# 植え込みの木。石の鉢、幹と枝、丸い葉の塊。塊からはみ出した枝先は飾りで、当たり判定がない
def tree(x, z, y=0.0, pot=1.8, crown=1.4, planter=True):
    rng = random.Random(f"{x} {z}")
    y0 = y
    if planter:
        m.box("hl_stone", (x - pot / 2, x + pot / 2), (y, y + 0.75), (z - pot / 2, z + pot / 2))
        m.box("hl_soil", (x - pot / 2 + 0.08, x + pot / 2 - 0.08), (y + 0.75, y + 0.8), (z - pot / 2 + 0.08, z + pot / 2 - 0.08))
        y0 = y + 0.8
    fork = (x + rng.uniform(-0.12, 0.12), y0 + 2.2, z + rng.uniform(-0.12, 0.12))
    m.cone("hl_bark", (x, y0, z), fork, 0.15, 0.10, 7)
    # 真ん中の大きな塊のまわりに、小さな塊を、らせんに並べる
    middle = (fork[0], y0 + 2.5 + 0.75 * crown, fork[2])
    around = lambda way, up, out, tall: (middle[0] + crown * out * cos(way) * (1 - up * up) ** 0.5, middle[1] + crown * tall * out * up, middle[2] + crown * out * sin(way) * (1 - up * up) ** 0.5)
    m.lump("hl_leaf", middle, (crown * 0.80, crown * 0.62, crown * 0.80), seed=rng.randrange(1 << 30))
    spin = rng.uniform(0, 6.28)
    for i in range(13):
        way, up = spin + i * 2.39996, 0.94 - 1.52 * (i + 0.5) / 13
        at, size = around(way, up, rng.uniform(0.84, 1.02), 0.80), crown * rng.uniform(0.35, 0.50)
        m.lump("hl_leaf", at, (size, size * rng.uniform(0.70, 0.88), size * rng.uniform(0.85, 1.1)), rng.uniform(0, 360), rng.uniform(-18, 18), seed=rng.randrange(1 << 30))
        if up < 0.1 and i % 2 == 0:                       # 下の方の塊へ伸びる枝
            m.cone("hl_bark", [a - 0.12 * (b - a) for a, b in zip(fork, at)], at, 0.065, 0.03, 5)
    with m.dressing():
        for i in range(30):
            way, up = spin + 1.0 + i * 2.39996, 0.97 - 1.62 * (i + 0.5) / 30
            size = crown * rng.uniform(0.17, 0.30)
            m.lump("hl_leaf", around(way, up, rng.uniform(1.22, 1.42), 0.86), (size * 1.35, size * 0.42, size), -degrees(way), rng.uniform(-50, 25), sides=4, seed=rng.randrange(1 << 30), rough=0.16)


# 島型の机。x0..x1 に背中合わせの 2 列、真ん中に低い衝立。席ごとにモニター、1 席おきに椅子
def desks(x0, x1, zc):
    m.box("hl_desk_side", (x0 + 0.05, x1 - 0.05), (F2, F2 + 0.70), (zc - 0.6, zc + 0.6))
    m.box("hl_desk", (x0, x1), (F2 + 0.70, F2 + 0.73), (zc - 0.8, zc + 0.8))
    m.box("hl_partition", (x0, x1), (F2 + 0.73, F2 + 1.15), (zc - 0.03, zc + 0.03))
    seats = int((x1 - x0) / 1.4)
    pitch = (x1 - x0) / seats
    for i in range(seats):
        sx = x0 + pitch * (i + 0.5)
        for s in (-1, 1):
            face = "+z" if s > 0 else "-z"
            m.box("hl_alu", (sx - 0.04, sx + 0.04), (F2 + 0.73, F2 + 0.86), sorted((zc + s * 0.1, zc + s * 0.16)))
            m.box("hl_rubber", (sx - 0.28, sx + 0.28), (F2 + 0.86, F2 + 1.2), sorted((zc + s * 0.16, zc + s * 0.2)), panel=(face, "hl_screen"))
            if (i + (s > 0)) % 2 == 0:
                seat = sorted((zc + s * 1.0, zc + s * 1.5))
                m.box("hl_rubber", (sx - 0.3, sx + 0.3), (F2, F2 + 0.06), seat)
                m.cylinder("hl_alu", (sx, F2 + 0.06, zc + s * 1.25), (sx, F2 + 0.42, zc + s * 1.25), 0.03, 6)
                m.box("hl_fabric", (sx - 0.25, sx + 0.25), (F2 + 0.42, F2 + 0.5), seat)
                m.box("hl_fabric", (sx - 0.23, sx + 0.23), (F2 + 0.5, F2 + 1.0), sorted((zc + s * 1.45, zc + s * 1.52)))


# ---- 空間 ----
m.area("plaza", (-24, 24), (-0.5, 45), (-26, 0))
m.area("street", (-40, 40), (-0.5, 45), (-44, -26))
m.area("building", (-24, 24), (-0.5, ROOF + 0.3), (0, 32))
m.area("hall", (-6, 4), (-0.5, ROOF + 0.3), (32, 37))
TOWER = ROOF + 0.3 + 37 * 4.2          # 高層棟の屋上（39 階建て）
m.area("tower", (-21, 17), (9.2, TOWER + 6), (6, 31))

# 地面
m.box("hl_paving", (-24, 24), (-0.3, 0), (-26, 0))
m.box("hl_granite", (-24, 4), (-0.3, 0), (0, 20))
m.box("hl_concrete_floor", (4, 24), (-0.3, 0), (0, 20))
m.box("floor", (-24, 24), (-0.3, 0), (20, 32))

# ---- 外 ----
# 南の植え込み（広場の端）。向こうは歩道と車道
# 葉は地面から 1 つの箱。石の段に重ねると、継ぎ目の縁に立てて越えられる
m.box("hl_stone", (-24, 24), (0, 0.15), (-26.4, -25.3))
m.box("hl_leaf", (-24, 24), (0.15, 1.4), (-26.4, -25.4))
# 生垣の中の柵（越えられないように 2.1 m）。支柱 2 m おき、上に横の桟
m.box("hl_alu", (-24, 24), (2.0, 2.1), (-25.95, -25.85))
for i in range(25):
    x = -23.9 + i * 47.8 / 24
    m.box("hl_alu", (x - 0.04, x + 0.04), (1.4, 2.0), (-25.94, -25.86))
m.box("hl_sidewalk", (-40, 40), (-0.3, 0.15), (-30, -26.4))
m.box("hl_asphalt", (-40, 40), (-0.3, 0), (-40, -30))
m.box("hl_sidewalk", (-40, 40), (-0.3, 0.15), (-44, -40))
for x in (-30, -16, -2, 12, 26):
    tree(x, -28.2, y=0.15, crown=1.2, planter=False)
# 東西のとなりのビル。1 階は店のガラス。店の幅は 3.6 m で、端を世界の座標で 3.6 m の倍数にそろえる
m.box("hl_neighbor_a", (-40, -23.85), (0, 34), (-27.5, 0))
m.box("hl_neighbor_base", (-23.85, -23.75), (0, 3.6), (-25.2, -0.15))
m.box("hl_neighbor_b", (23.85, 40), (0, 26), (-27.5, 0))
m.box("hl_neighbor_base", (23.75, 23.85), (0, 3.6), (-25.2, -0.15))
# 通りの向かいのビル
m.box("hl_neighbor_c", (-40, -12), (0, 28), (-60, -44))
m.box("hl_tower", (-12, 10), (0, 40), (-60, -44))
m.box("hl_neighbor_a", (10, 40), (0, 22), (-60, -44))
for x0, x1 in ((-39.6, -14.4), (-10.8, 7.2), (10.8, 39.6)):
    m.box("hl_neighbor_base", (x0, x1), (0, 3.6), (-44, -43.9))

# ---- 外壁と屋根 ----
# 南面：ロビーとギャラリアは柱の間がすべて入口、荷さばき場は 3 間口
DOCK_GAPS = [(4.15, 9.5, 4), (10.5, 16, 4), (17, 23.85, 4)]
wall_z(0, -24, 24, 0, ROOF, gaps=[(-23.85, -19, 2.6), (-18, -13, 2.6), (-12, -6.15, 2.6), (-5.85, 3.85, 2.6)] + DOCK_GAPS)
wall_x(-24, 0.15, 32, 0, ROOF)
wall_x(24, 0.15, 32, 0, F2 - SLAB, mat="hl_concrete")
wall_x(24, 0.15, 32, F2 - SLAB, ROOF, mat="hl_plaster")
wall_z(32, -24, -6, 0, ROOF, mat="hl_plaster")
wall_z(32, 4, 24, 0, ROOF, mat="hl_plaster")
# 中の EV ホールは北へ 5 m 延びる（守りの開始位置）。下の 1F は詰まっている
wall_x(-6, 32, 37, F2 - SLAB, ROOF, mat="hl_plaster")
wall_x(4, 32, 37, F2 - SLAB, ROOF, mat="hl_plaster")
wall_z(37, -6.15, 4.15, F2 - SLAB, ROOF, mat="hl_plaster")
m.box("hl_stone", (-6, 4), (0, F2 - SLAB), (32.15, 37))
m.box("hl_ceiling_lobby", (-6, 4), (ROOF, ROOF + 0.3), (32, 37))
m.box("hl_ceiling_lobby", (-24, 24), (ROOF, ROOF + 0.3), (0, 32))
m.box("hl_stone", (-24.15, 24.15), (ROOF, ROOF + 1.2), (-0.15, 0.15))            # パラペット
# 南面の 2F はカーテンウォール。方立は 1.8 m おき
m.box("hl_curtain", (-23.85, 23.85), (4.5, 8.6), (-0.35, -0.15))
x = -22.5
while x < 23.5:
    m.box("hl_alu", (x - 0.04, x + 0.04), (4.5, 8.6), (-0.6, -0.35))
    x += 1.8
# ロビーの入口：庇、館名、自動扉の枠
m.box("hl_alu", (-23.85, -6.15), (3.0, 3.2), (-3.0, -0.15))
sign("hl_sign_name", (-15, 3.75, -0.15), 7.2, 0.8, "-z", wide=True)
for a, b in ((-23.85, -19), (-18, -13), (-12, -6.15), (-5.85, 3.85)):
    m.box("hl_alu", (a, b), (2.45, 2.6), (-0.1, 0.1))
# 荷さばき場：巻き上げたシャッターの箱、高さ制限
m.box("hl_alu", (17, 23.85), (2.8, 4.0), (-0.1, 0.1))               # 東の間口はシャッターを途中まで下ろす（広場から B を見通させない）
for a, b, _ in DOCK_GAPS:
    m.box("hl_alu", (a, b), (4.0, 4.45), (-0.6, -0.15))
for x in (10, 16.5):
    sign("hl_sign_height", (x, 2.9, -0.15), 0.6, 0.6, "-z")
# 高層棟（屋根の上に見える）
m.box("hl_tower", (-20, 16), (ROOF + 0.3, TOWER), (7, 30))
m.box("hl_alu", (-20.3, 16.3), (TOWER, TOWER + 1.5), (6.7, 30.3))     # 屋上の笠木
m.box("hl_alu", (-12, 8), (TOWER + 1.5, TOWER + 5), (12, 25))          # 屋上の機械室の目隠し

# 北の詰まった所（EV シャフト、機械室）。1F は z 20 から、2F は z 26 から
m.box("hl_wood", (-23.85, -6), (0, F2 - SLAB), (20, 31.85))
m.box("hl_stone", (-6, 4), (0, F2 - SLAB), (20, 31.85))
m.box("hl_concrete", (4, 23.85), (0, F2 - SLAB), (20, 31.85))
m.box("hl_stone", (-23.85, -6), (F2 - SLAB, ROOF), (26, 31.85))
# 2F の東の詰まった所。EV ホールから事務室の北西へ抜ける廊下（x 4..10、z 26..29.5）を残す
m.box("hl_plaster", (4, 10), (F2 - SLAB, TOP), (29.5, 31.85))
m.box("hl_plaster", (10, 23.85), (F2 - SLAB, TOP), (26, 31.85))

# ---- 1F ----
note(0, "エントランスロビー", -15, 1.5)
note(0, "ESC", -19.5, 7)
note(0, "大階段", -13, 7)
note(0, "ギャラリア", -1, 2)
note(0, "荷さばき場", 14, 2)
note(0, "広場", -14, -12)
# ロビー（x -24..-6、z 0..20）。z 0..13 は吹き抜け
wall_x(-6, 0, 20, 0, F2 - SLAB, gaps=[(14, 18, 3)])
wall_x(-6, 0, 12.66, F2 - SLAB, ROOF)
straight(-21, -18, 13 - RUN, [(-21.1, -20.95), (-19.56, -19.44), (-18.05, -17.9)], mat="hl_esc_step")   # エスカレーター
straight(-15, -11, 13 - RUN, [(-15.1, -14.95), (-11.05, -10.9)])                                     # 大階段
# 入口の上の下がり壁（広場から 2F を見通させない）。内側はガラス越しの外
m.box("hl_alu", (-23.85, -6.15), (2.8, ROOF), (0.15, 4), panel=("+z", "hl_window_lobby"))
column(-16.5, 16.5, 0, F2 - SLAB)
m.box("hl_stone", (-9.6, -7.6), (0, 0.45), (6, 10))                 # ロビーの植え込み。木は 2F から葉の上に跳び降りられるので低く
m.box("hl_leaf", (-9.5, -7.7), (0.45, 0.75), (6.1, 9.9))
m.box("hl_stone", (-23.5, -22.9), (0, 0.45), (14, 18.5))         # ベンチ
for x in (-20, -12):                                             # 高層階へのシャトル EV
    sign("hl_ev_door", (x, 1.3, 20), 1.5, 2.6, "-z")
sign("hl_sign_up", (-23.85, 2.2, 2.6), 2.4, 0.6, "+x", wide=True)
sign("hl_sign_floors", (-6.15, 1.5, 6), 1.2, 1.8, "-x")
sign("hl_exit", (-6.15, 3.3, 16), 0.45, 0.15, "-x", thick=0.1)

# ギャラリア（x -6..4、z 0..20）。z 0..12.66 は吹き抜け、北の端に 2F への階段
wall_x(4, 0, 20, 0, F2 - SLAB, gaps=[(14, 18, 3)])
wall_x(4, 0, 12.66, F2 - SLAB, ROOF)
straight(-5.85, 0.15, 12.66 - RUN, [])
# 東側は床から壁。手すりにすると、上から店先・案内カウンター・自販機の上に跳び移れる
m.box("hl_stone", (0.15, 0.35), (0, F2 + 1.2), (12.66 - RUN, 12.63))
column(-1, 16.5, 0, F2 - SLAB, 0.8)
m.box("hl_alu", (-5.85, 3.85), (2.8, ROOF), (0.15, 4), panel=("+z", "hl_window_lobby"))
m.box("hl_wood", (2.3, 3.85), (0, 1.1), (8.5, 11.5), panel=("-x", "hl_info"))   # 案内カウンター
SIGNS["hl_info"] = (3.0, 1.1, 1)
for i, (a, b) in enumerate(((1.2, 2.1), (2.1, 3.0))):           # 自販機（広場からの射線を切る）
    m.box("hl_vend_body", (a, b), (0, 1.83), (13.4, 14), panel=("-z", f"hl_vending_{i}"))
    SIGNS[f"hl_vending_{i}"] = (0.9, 1.83, 1)
sign("hl_shop", (3.85, 1.3, 6.25), 3.5, 2.6, "-x")              # カフェの店先
sign("hl_shop_band", (3.85, 2.95, 6.25), 3.5, 0.5, "-x", wide=True)
sign("hl_hydrant", (2.5, 1.0, 20), 0.75, 1.0, "-z", thick=0.2, frame="hl_hydrant_box")

# 荷さばき場（x 4..24、z 0..20）。北に荷さばき台、東に 2F の事務室への階段
for z0, z1 in ((0.15, 14), (18, 19.85)):                         # ギャラリアとの壁の、荷さばき場の側
    m.box("hl_concrete", (4.15, 4.2), (0, F2 - SLAB), (z0, z1))
m.box("hl_concrete", (7, 19), (0, 1.0), (16.5, 19.85))           # 荷さばき台
m.stairs("hl_concrete", (5.5, 7), (0, 1.0), (16.5, 19.85), "+x", 4)
m.box("hl_hazard", (7, 19), (0.8, 1.0), (16.45, 16.5))
for x in (8.5, 11, 13.5, 16):                                    # 車止めのゴム
    m.box("hl_rubber", (x - 0.25, x + 0.25), (0.15, 0.75), (16.25, 16.5))
straight(19.85, 23.85, 3, [], mat="hl_concrete")
# 西の側桁は床から 2F まで壁。斜めの手すりは 2F の手すりの中に上面が隠れ、跳び乗る足場になる
m.box("hl_concrete", (19.55, 19.7), (0, F2), (3, 11.66))
for z in (6.2, 13.2):                                            # 梁
    m.box("hl_slab", (4.2, 19.55), (4.0, F2 - SLAB), (z, z + 0.6))
for x in (11.0, 14.85):                                          # 車を停める線
    m.box("hl_paint_yellow", (x, x + 0.15), (0, 0.01), (1, 13))
# トラック（2 t の箱車）
m.box("hl_truck_cab", (11.8, 14.2), (0.5, 2.6), (3, 5), panel=("-z", "hl_truck_front"))
SIGNS["hl_truck_front"] = (2.4, 2.1, 1)
m.box("hl_truck_box", (11.6, 14.4), (0.9, 3.3), (5.1, 12), panel=("+z", "hl_truck_rear"))
SIGNS["hl_truck_rear"] = (2.8, 2.4, 1)
m.box("hl_rubber", (12.0, 14.0), (0.35, 0.9), (3.2, 12))
for z in (4.0, 9.6, 10.7):
    for xa, xb in ((11.7, 12.05), (13.95, 14.3)):
        m.cylinder("hl_tire", (xa, 0.45, z), (xb, 0.45, z), 0.45, 12)
for x, z in ((6.5, 6), (6.5, 7.2), (17.5, 13.5), (9, 14.5)):    # パレットの荷
    m.box("hl_pallet", (x - 0.55, x + 0.55), (0, 0.15), (z - 0.55, z + 0.55))
    m.box("hl_carton", (x - 0.5, x + 0.5), (0.15, 1.4), (z - 0.5, z + 0.5))
for x in (9.5, 11):                                             # カゴ台車（荷さばき台の上）
    m.box("hl_cage", (x - 0.4, x + 0.4), (1.0, 2.7), (18, 18.8))
sign("hl_sign_dock", (13, 3.4, 20), 3.0, 0.75, "-z", wide=True)
sign("hl_hydrant", (4.2, 1.0, 10.5), 0.75, 1.0, "+x", thick=0.2, frame="hl_hydrant_box")

# ---- 2F ----
note(1, "2F ロビー（受付・ゲート）", -15, 15)
note(1, "吹き抜け", -15, 6)
note(1, "EV ホール", -1, 26)
note(1, "踊り場", -1, 14.5)
note(1, "吹き抜け", -1, 4)
note(1, "2F 事務室", 12, 2)
# 床
slab((-24, -6), (13, 26))
slab((-6, 0.15), (12.66, 15.5))
slab((0.15, 4), (12.66, 15.5))                                    # ギャラリアの階段の上の踊り場（B の西口へ）
slab((-6, 4), (15.5, 37))
slab((4, 19.85), (0, 26), under="hl_slab", top="hl_carpet")
slab((19.85, 24), (11.66, 26), under="hl_slab", top="hl_carpet")
slab((19.85, 24), (0, 3), under="hl_slab", top="hl_carpet")
slab((4, 10), (26, 29.5), under="hl_ceiling", top="hl_carpet")   # 守りの廊下
# 吹き抜けの手すり
rail((-24, -21), (13, 13.1))
rail((-18, -15), (13, 13.1))
rail((-11, -6), (13, 13.1))
rail((0.25, 3.85), (12.66, 12.76))                                # 踊り場の南は吹き抜け
m.box("hl_alu", (19.55, 19.7), (F2, F2 + 1.2), (3, 11.66))       # 荷さばき場の階段の口
m.box("hl_alu", (19.85, 24), (F2, F2 + 1.2), (2.9, 3))
# 2F ロビーと中の間の壁
# 守りの裏の通路：中の EV ホールから A と B へ、北寄りの扉。攻めの踊り場とホールは壁で仕切る
wall_x(-6, 12.66, 26, F2, ROOF, gaps=[(19, 23.5, 2.6)])
wall_z(16.5, -5.85, 3.85, F2, ROOF, mat="hl_plaster")
# 中と事務室の間：腰壁（1.1 m）。上は事務室の天井の下がり壁
wall_x(4, 12.66, 16.5, F2, TOP - 0.2, gaps=[(13, 16.35, 2.6)], mat="hl_plaster")   # B の西口
wall_x(4, 16.5, 26, F2, TOP - 0.2, gaps=[(19, 23, 2.6)], mat="hl_plaster")
wall_x(4, 12.66, 26, TOP - 0.2, ROOF, mat="hl_plaster")
m.box("hl_ceiling", (4.15, 23.85), (TOP, TOP + 0.3), (0, 26))
m.box("hl_ceiling", (4.15, 10), (TOP, TOP + 0.3), (26, 29.5))
wall_x(4, 26, 29.5, TOP - 0.2, ROOF, mat="hl_plaster")
# 2F ロビー：セキュリティゲート（腰の高さ、通り道 0.95 m）、受付、EV ホール
x = -23.85
while x + 0.25 <= -8:
    m.box("hl_gate", (x, x + 0.25), (F2, F2 + 1.07), (15.7, 17.3))
    m.box("hl_gate_top", (x, x + 0.25), (F2 + 1.07, F2 + 1.1), (15.7, 17.3))
    x += 1.2
m.box("hl_wood", (-10, -7), (F2, F2 + 1.05), (13.8, 14.8), panel=("-z", "hl_reception"))
SIGNS["hl_reception"] = (3.0, 1.05, 1)
m.box("hl_stone", (-10, -7), (F2 + 1.05, F2 + 1.1), (13.8, 14.8))
# 吹き抜けの際の植え込み。守りを手すりから離し、真下の 1F ロビーを撃ち下ろせなくする
# 石の縁は床から 1.2 m で切れ目なし（跳んで乗れない）。葉は内側
for x0, x1, z1 in ((-18, -15, 14.6), (-24, -21, 14.3), (-11, -6, 13.7)):
    m.box("hl_stone", (x0, x1), (F2, F2 + 1.2), (13.1, z1))
    m.box("hl_leaf", (x0 + 0.1, x1 - 0.1), (F2 + 1.0, F2 + 1.3), (13.2, z1 - 0.1))
column(-16.5, 16.5, F2, ROOF)
column(-16.5, 23, F2, ROOF)
for x in (-21.5, -19, -14, -11.5):
    sign("hl_ev_door", (x, F2 + 1.3, 26), 1.5, 2.6, "-z")
sign("hl_sign_lobby", (-12.5, F2 + 3.2, 26), 6.0, 1.0, "-z", wide=True)
sign("hl_site_a", (-23.85, F2 + 2.2, 21.5), 0.8, 0.8, "+x")
# 中のラウンジ（EV ホール）
# EV ホールの真ん中の壁柱。A と B の扉どうしを一直線に見通させない
m.box("hl_stone", (-1.5, -0.5), (F2, ROOF), (18.8, 23.8))
sign("hl_sign_floors", (-0.5, F2 + 1.5, 21.3), 1.2, 1.8, "+x")
sign("hl_sign_floors", (-1.5, F2 + 1.5, 21.3), 1.2, 1.8, "-x")
m.box("hl_fabric", (-6, -5.35), (F2, F2 + 0.42), (27, 31))       # ソファ
m.box("hl_fabric", (-6, -5.75), (F2 + 0.42, F2 + 0.85), (27, 31))
for x in (-3.5, -0.5, 2.5):
    sign("hl_ev_door", (x, F2 + 1.3, 36.85), 1.5, 2.6, "-z")
sign("hl_sign_floor2", (4, F2 + 1.8, 30.7), 1.2, 1.2, "-x")
sign("hl_exit", (-6, F2 + 2.4, 28.9), 0.45, 0.15, "+x", thick=0.1)
# 事務室。南と東は窓
m.box("hl_plaster", (4.15, 23.85), (F2, TOP), (0.15, 0.2))
m.box("hl_window", (4.4, 23.6), (F2 + 0.8, TOP - 0.15), (0.2, 0.25))
m.box("hl_window", (23.8, 23.85), (F2 + 0.8, TOP - 0.15), (0.4, 25.6))
m.box("hl_plaster", (4.15, 4.2), (F2, TOP), (0.2, 12.66))
for x0, x1 in ((6, 10.5), (12, 16.5)):
    for zc in (6, 11, 16, 21):
        desks(x0, x1, zc)
for zc in (16, 21):
    desks(18.5, 23, zc)
m.box("hl_alu", (12, 16), (F2, F2 + 1.8), (25.2, 25.85), panel=("-z", "hl_cabinet"))          # 書庫
m.box("hl_alu", (4.2, 5.5), (F2, F2 + 1.8), (9.5, 12.66), panel=("+x", "hl_cabinet"))         # 南西の角の書庫
m.box("hl_copier_body", (21, 22.2), (F2, F2 + 1.2), (24.9, 25.85), panel=("-z", "hl_copier"))  # コピー機
SIGNS["hl_copier"] = (1.2, 1.2, 1)
sign("hl_whiteboard", (21.5, F2 + 1.6, 26), 2.4, 1.2, "-z")
sign("hl_site_b", (18, F2 + 2.0, 26), 0.8, 0.8, "-z")
sign("hl_exit", (21.85, F2 + 2.4, 26), 0.45, 0.15, "-z", thick=0.1)

# ---- 広場 ----
for x, z in ((-18, -8), (6, -8), (18, -11)):
    tree(x, z, pot=2.4)
for x0, x1 in ((-14, -8), (2, 6)):                               # 植え込み
    m.box("hl_stone", (x0, x1), (0, 0.45), (-3.5, -2.5))
    m.box("hl_leaf", (x0, x1), (0.45, 0.6), (-3.5, -2.5))
for x in range(7, 20, 3):                                       # 車止め
    m.cylinder("hl_stainless", (x, 0, -1.5), (x, 0.8, -1.5), 0.12, 8)
for x, z in ((-22.5, -6), (-22.5, -18), (22.5, -6), (22.5, -18)):   # 街灯
    m.cylinder("hl_alu", (x, 0, z), (x, 5, z), 0.08, 8)
    m.box("hl_alu", (x - 0.3, x + 0.3), (5, 5.15), (z - 0.15, z + 0.15))

# ---- 爆弾を置く所 ----
m.site("A", (-23, -9), (F2, F2 + 3), (17.5, 25.5))
m.site("B", (10, 21), (F2, F2 + 3), (12, 23))

# ---- 開始位置 ----
for i in range(5):
    m.spawn("attack", (-4 + 2 * i, 0, -19), 0)
    m.spawn("defend", (-4.5 + 2 * i, F2, 31.5), 180)

# ---- 照明 ----
for x in (-20, -13, -8):
    for z in (3, 9):
        m.lamp((x, ROOF - 0.05, z), (2.4, 0.4), (16, 17, 18))
    m.lamp((x, ROOF - 0.05, 15 if x != -8 else 20), (2.4, 0.4), (16, 17, 18))
    m.lamp((x, ROOF - 0.05, 22), (2.4, 0.4), (16, 17, 18))
for x in (-20, -13):
    for z in (15, 18.5):
        m.lamp((x, F2 - SLAB - 0.05, z), (1.6, 0.3))
for z in (3, 8):
    m.lamp((-1, ROOF - 0.05, z), (0.4, 2.4))
for z in (15, 18.5):
    m.lamp((-1, F2 - SLAB - 0.05, z), (0.4, 1.6))
for z in (14.5, 27.5, 31, 34.5):
    m.lamp((-1, ROOF - 0.05, z), (0.4, 2.4), (14, 15, 16))
for x in range(6, 24, 4):
    for z in (2, 7, 12, 17, 22):
        m.lamp((x, TOP - 0.05, z), (1.2, 0.3), (14, 15, 16))
for x in (8, 14, 20):
    for z in (3, 9.5, 16):
        m.lamp((x, F2 - SLAB - 0.05, z), (2.4, 0.4))

for x in (-21, -15.5, -9.5, -3, 1.5):                            # 入口の下がり壁の下と庇の下
    m.lamp((x, 2.8 - 0.05, 2), (1.2, 0.3))
for x in (-21, -15, -9):
    m.lamp((x, 3.0 - 0.05, -1.6), (1.2, 0.3))
for x in (-10.5, 1.5):                                           # ロビーの木の陰、ギャラリアの階段の脇
    m.lamp((x, ROOF - 0.05, 6.5), (2.4, 0.4), (16, 17, 18))

m.lamp((7, TOP - 0.05, 27.75), (1.2, 0.3), (14, 15, 16))       # 守りの廊下
for x in (-3.5, 1.5):                                            # EV ホールの壁柱の両脇
    for z in (19.5, 23.5):
        m.lamp((x, ROOF - 0.05, z), (0.4, 2.4), (14, 15, 16))

# ---- 想定の道 ----
S = (0, -19)
route(0, "attack", [S, (-21.5, -3), (-19.5, 4.3)])                  # ロビー → ESC
route(0, "attack", [S, (-8.5, -3), (-13, 4.3)])                     # ロビー → 大階段
route(0, "attack", [S, (-1, -3), (-2.85, 4)])                       # ギャラリア → 中の階段
route(0, "attack", [S, (17, -3), (21.85, 3)])                       # 荷さばき場 → 事務室の階段
route(0, "attack", [(-1, 10), (-4, 16), (-10, 16)])                 # ギャラリア → ロビーの北
route(0, "attack", [(-1, 10), (2, 16), (10, 15)])                   # ギャラリア → 荷さばき場
route(1, "attack", [(-19.5, 13), (-16, 21)])                        # ESC → A
route(1, "attack", [(-13, 13), (-16, 21)])                          # 大階段 → A
route(1, "attack", [(-2.85, 12.66), (-1, 14.5), (8, 14.5), (16, 17.5)])  # 踊り場 → B
route(1, "attack", [(21.85, 11.66), (16, 17.5)])                    # 階段 → B
route(1, "defend", [(-0.5, 31.5), (-3, 21), (-16, 21)])             # 裏の通路 → A
route(1, "defend", [(-0.5, 31.5), (2, 21), (16, 17.5)])             # 裏の通路 → B
route(1, "defend", [(-0.5, 31.5), (7, 27.75), (7.5, 24), (16, 17.5)])  # 廊下 → B の北西

if "--signs" in sys.argv:
    for name, (w, h, n) in sorted(SIGNS.items()):
        print(f"{name}\t{w} x {h} m\t{n} 枚" if n > 1 else f"{name}\t{w} x {h} m")
    sys.exit()

# まだ描いていない材質は共通の材質で代える
for solid in m.solids:
    solid["material"] = material(solid["material"])
    if "panel" in solid:
        solid["panel"]["material"] = material(solid["panel"]["material"])
m.write()

# 平面図。階ごとに書き込みを替えて描き、横に並べる
parts = []
for level, (label, floor) in enumerate((("1F", 0.0), ("2F", F2))):
    m.notes, m.routes = NOTES[level], ROUTES[level]
    tmp = m.plan(levels=((label, floor),), path=f"/tmp/hills-plan-{level}.svg")
    parts.append(open(tmp).read())
    os.remove(tmp)
sizes = [tuple(float(v) for v in re.search(r'viewBox="0 0 ([\d.]+) ([\d.]+)"', p).groups()) for p in parts]
width = sum(w for w, _ in sizes) + 20
height = max(h for _, h in sizes)
out = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width:.0f} {height:.0f}">']
x = 0
for part, (w, h) in zip(parts, sizes):
    out.append(part.replace("<svg ", f'<svg x="{x:.0f}" width="{w:.0f}" height="{h:.0f}" ', 1))
    x += w + 20
out.append("</svg>")
with open(os.path.join(HERE, "../../../docs/hills-layout.svg"), "w") as f:
    f.write("\n".join(out) + "\n")
