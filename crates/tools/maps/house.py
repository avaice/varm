#!/usr/bin/env python3
# HOUSE — DJ イベントのクラブハウス（倉庫を改装したナイトクラブ）。グレーボックス
# 南の通りから攻め、北の楽屋で守る。3 本の道：西は搬入口→機材の通路→A（メインフロアの DJ ブース）、
# 中はエントランス→ホワイエ→A へのクローク裏 / B へのクローク、東はテラス→B の通路→B（バーラウンジ）
#   python3 crates/tools/maps/house.py      house.json と docs/house-layout.svg を書く
# 東が +x、北が +z、上が +y。長さは m
#
# 部屋は長方形で並べ、壁は部屋ごとに内側へ 0.15 m の内張りとして立てる。隣どうしの内張りが背中合わせで 0.3 m の壁になり、
# 両側がそれぞれの部屋の材質になる。部屋のない所は誰も見ないので、areas に入れず、面も残らない
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from varm_map import Map, ROOT

H = 0.15           # 内張りの厚さ（2 部屋で 0.3 m の壁）
DOOR = 2.4         # 扉の高さ
SLAB = 0.3         # 天井の厚さ

m = Map("house")
m.light(sun=None, horizon=(0.05, 0.05, 0.09), zenith=(0.02, 0.02, 0.05), dust=0.012)
m.wear = 0.6

# 名前: (x0, x1, z0, z1, 天井の高さ（None は屋根なし）, 壁, 床, 平面図の名前)
ROOMS = {
    "street":    (-24, 24, -13, 0, None, "hs_brick", "hs_asphalt", "通り（攻撃の開始）"),
    "dock":      (-30, -12, 0, 12, 5.0, "hs_block", "hs_concrete", "搬入口"),
    "gear1":     (-17, -13, 12, 20, 4.0, "hs_block", "hs_concrete", ""),
    "gear2":     (-30, -13, 20, 25, 4.0, "hs_block", "hs_concrete", "機材の通路（A メイン）"),
    "a":         (-30, -12, 25, 45, 8.0, "hs_brick", "hs_concrete", "メインフロア"),
    "lobby":     (-9, 9, 0, 10, 4.5, "hs_brick", "hs_concrete", "エントランス"),
    "ticket":    (-8, -4, 10, 16, 3.5, "hs_block", "hs_concrete", ""),
    "foyer":     (-9, 9, 16, 31, 5.0, "hs_brick", "hs_concrete", "ホワイエ（中）"),
    "cloakback": (-12, -9, 17, 36, 4.0, "hs_block", "hs_concrete", "クローク裏"),
    "staff":     (-2, 2, 36, 44, 3.5, "hs_block", "hs_concrete", "スタッフの通路"),
    "office":    (-2, 8, 31, 36, 3.5, "hs_block", "hs_concrete", ""),
    "green":     (-8, 8, 44, 56, 4.0, "hs_block", "hs_concrete", "楽屋（防御の開始）"),
    "back":      (-30, -8, 45, 49, 3.5, "hs_block", "hs_concrete", "楽屋の廊下"),
    "kitchen":   (8, 30, 44, 52, 4.0, "hs_block", "hs_quarry", "厨房"),
    "cloak":     (9, 16, 14, 24, 4.0, "hs_brick", "hs_concrete", "クローク"),
    "toilet":    (16, 24, 10, 24, 3.5, "hs_block", "hs_tile_floor", "トイレ"),
    "bpass":     (24, 29, 10, 24, 4.0, "hs_block", "hs_concrete", "B の通路"),
    "b":         (10, 30, 24, 44, 5.0, "hs_brick", "hs_oak", "バーラウンジ"),
    "terrace":   (12, 30, 0, 10, None, "hs_brick", "hs_deck", "喫煙テラス"),
}
OPEN_TOP = {"street": 5.0, "terrace": 5.0}   # 屋根のない所の壁の高さ

# 2 部屋の境の口: (部屋, 部屋, 始め, 終わり, 高さ)。高さ None は天井まで抜ける
DOORS = [
    ("street", "dock", -22, -17, 4.0),          # 搬入口のシャッター
    ("street", "lobby", -2, 2, 3.0),            # 正面の入口
    ("street", "terrace", 15, 19, None),        # テラスの門
    ("dock", "gear1", -16.5, -13.5, 3.0),
    ("gear1", "gear2", -17, -13, None),
    ("gear2", "a", -29.7, -25.7, 3.0),          # A メインの口
    ("lobby", "ticket", -8, -4, 3.5),           # チケットの通路の天井まで
    ("ticket", "foyer", -8, -4, 3.5),
    ("foyer", "cloakback", 17.5, 20.5, DOOR),
    ("cloakback", "a", 32.5, 35.5, DOOR),       # クローク裏から A
    ("foyer", "office", 4.5, 7.5, DOOR),         # 通路は折れてからホワイエへ（楽屋からまっすぐ見通させない）
    ("office", "staff", -2, 2, None),
    ("staff", "green", -1.8, 1.8, DOOR),
    ("green", "back", 45.5, 48.5, DOOR),
    ("back", "a", -29.7, -26.7, DOOR),          # 楽屋の廊下から A
    ("green", "kitchen", 49, 51.5, DOOR),
    ("kitchen", "b", 17.5, 20.5, DOOR),         # 厨房から B
    ("foyer", "cloak", 17.5, 20.5, DOOR),
    ("cloak", "b", 11, 14.5, DOOR),             # クロークから B
    ("cloak", "toilet", 21.3, 23.7, DOOR),      # クロークの口と互い違い
    ("toilet", "bpass", 12, 14.5, DOOR),
    ("terrace", "bpass", 24.5, 27, 3.0),
    ("bpass", "b", 26, 28.6, 3.0),              # B の通路から B（テラスの口と互い違い）
]
FENCE = {("street", "terrace"): (2.4, "hs_railing")}   # テラスと通りの境は柵


def shared(r1, r2):
    """2 部屋の境。('x', 位置, 始め, 終わり) か ('z', ...)"""
    a, b = ROOMS[r1], ROOMS[r2]
    for axis, (p0, p1, q0, q1), (s0, s1, t0, t1) in (("x", a[0:4], b[0:4]), ("z", a[2:4] + a[0:2], b[2:4] + b[0:2])):
        for face, other in ((p1, s0), (p0, s1)):
            lo, hi = max(q0, t0), min(q1, t1)
            if face == other and hi > lo:
                return axis, face, lo, hi
    raise ValueError(f"{r1} と {r2} は隣り合わない")


def top(name):
    r = ROOMS[name]
    return r[4] if r[4] is not None else OPEN_TOP[name]


def cut(put, s0, s1, y1, gaps):
    at = s0
    for a, b, h in sorted(gaps):
        if a > at:
            put(at, a, 0, y1)
        if h is not None and h < y1:
            put(a, b, h, y1)
        at = max(at, b)
    if at < s1:
        put(at, s1, 0, y1)


def build_room(name):
    x0, x1, z0, z1, ceil, wall, floor, _ = ROOMS[name]
    y1 = top(name)
    m.area(name, (x0, x1), (-0.5, (ceil + SLAB) if ceil else 20), (z0, z1))
    m.box(floor, (x0, x1), (-0.3, 0), (z0, z1))
    if ceil:
        m.box("hs_ceiling", (x0, x1), (ceil, ceil + SLAB), (z0, z1))
    # 4 辺。辺ごとに、隣の部屋との口をあける
    for axis, face, s0, s1, inward in (("x", x0, z0, z1, 1), ("x", x1, z0, z1, -1), ("z", z0, x0, x1, 1), ("z", z1, x0, x1, -1)):
        gaps = []
        height, mat = y1, wall
        for d in DOORS:
            if name not in d[:2]:
                continue
            other = d[1] if d[0] == name else d[0]
            ax, f, lo, hi = shared(name, other)
            if ax == axis and f == face:
                gaps.append((d[2], d[3], d[4]))
        for pair, (h, fmat) in FENCE.items():
            if name in pair:
                other = pair[1] if pair[0] == name else pair[0]
                ax, f, lo, hi = shared(name, other)
                if ax == axis and f == face:
                    # 柵の所だけ別に立て、残りはいつもの壁
                    a0, b0 = lo, hi
                    fgaps = [g for g in gaps if a0 <= g[0] and g[1] <= b0]
                    gaps = [g for g in gaps if g not in fgaps] + [(a0, b0, None)]
                    lining(axis, face, inward, a0, b0, h, fgaps, fmat)
        lining(axis, face, inward, s0, s1, height, gaps, mat)


def lining(axis, face, inward, s0, s1, y1, gaps, mat):
    a, b = sorted((face, face + inward * H))
    if axis == "x":
        cut(lambda p, q, ya, yb: m.box(mat, (a, b), (ya, yb), (p, q)), s0, s1, y1, gaps)
    else:
        cut(lambda p, q, ya, yb: m.box(mat, (p, q), (ya, yb), (a, b)), s0, s1, y1, gaps)


for name in ROOMS:
    build_room(name)

NOTES = []
ROUTES = []
for name, r in ROOMS.items():
    if r[7]:
        NOTES.append((r[7], (r[0] + r[1]) / 2, r[3] - 1.5))


def crate(x, z, h, mat="hs_laminate", y0=0.0):
    m.box(mat, x, (y0, y0 + h), z)


def column(x, z, w=0.8, y1=8.0, mat="hs_beam"):
    m.box(mat, (x - w / 2, x + w / 2), (0, y1), (z - w / 2, z + w / 2))


# 機材ケースの山。1 個ずつの箱に分け、間を 3 cm あける
def cases(x, z, h, y0=0.0):
    nx = max(1, round((x[1] - x[0]) / h))
    nz = max(1, round((z[1] - z[0]) / h))
    for i in range(nx):
        for j in range(nz):
            a = x[0] + (x[1] - x[0]) * i / nx + (0.015 if i else 0)
            b = x[0] + (x[1] - x[0]) * (i + 1) / nx - (0.015 if i < nx - 1 else 0)
            c = z[0] + (z[1] - z[0]) * j / nz + (0.015 if j else 0)
            d = z[0] + (z[1] - z[0]) * (j + 1) / nz - (0.015 if j < nz - 1 else 0)
            m.box("hs_case", (a, b), (y0, y0 + h), (c, d))


# ---- 家具や車。1 個の箱で済ませず、何か分かる形に組む ----
def keg(x, z, y0=0.0):
    m.cylinder("hs_keg", (x, y0, z), (x, y0 + 0.6, z), 0.2, 12)


def kegs(x0, z0, nx, nz, layers=1):
    for i in range(nx):
        for j in range(nz):
            for k in range(layers):
                keg(x0 + 0.22 + i * 0.44, z0 + 0.22 + j * 0.44, k * 0.6)


# ソファ。back は背のある側（"+x" "-x" "+z" "-z"）。座 0.45 m、背 0.9 m、両端にひじ掛け
def sofa(x, z, back, y0=0.0, mat="hs_velvet"):
    (x0, x1), (z0, z1) = x, z
    along_x = back[1] == "z"
    m.box(mat, x, (y0, y0 + 0.45), z)
    if back == "-x":
        m.box(mat, (x0, x0 + 0.25), (y0 + 0.45, y0 + 0.9), z)
    elif back == "+x":
        m.box(mat, (x1 - 0.25, x1), (y0 + 0.45, y0 + 0.9), z)
    elif back == "-z":
        m.box(mat, x, (y0 + 0.45, y0 + 0.9), (z0, z0 + 0.25))
    else:
        m.box(mat, x, (y0 + 0.45, y0 + 0.9), (z1 - 0.25, z1))
    for e in ((x0, x0 + 0.2), (x1 - 0.2, x1)) if along_x else ((z0, z0 + 0.2), (z1 - 0.2, z1)):
        if along_x:
            m.box(mat, e, (y0 + 0.45, y0 + 0.65), z)
        else:
            m.box(mat, x, (y0 + 0.45, y0 + 0.65), e)


# 1 本脚のテーブル。(x, z) は中心
def table(x, z, h, w=0.7, top="hs_zinc"):
    m.cylinder("hs_galv", (x, 0, z), (x, h - 0.04, z), 0.05, 8)
    m.box("hs_galv", (x - 0.25, x + 0.25), (0, 0.03), (z - 0.25, z + 0.25))
    m.box(top, (x - w / 2, x + w / 2), (h - 0.04, h), (z - w / 2, z + w / 2))


# ボックス席（x の向きに長い）。南北に背の高いベンチ、真ん中にテーブル
def booth(x, z0, back=1.2):
    z1 = z0 + 2.4
    m.box("hs_velvet", x, (0, back), (z0, z0 + 0.2))
    m.box("hs_velvet", x, (0, 0.45), (z0 + 0.2, z0 + 0.75))
    m.box("hs_walnut", (x[0] + 0.2, x[1] - 0.2), (0.7, 0.75), (z0 + 0.95, z0 + 1.45))
    m.box("hs_galv", ((x[0] + x[1]) / 2 - 0.05, (x[0] + x[1]) / 2 + 0.05), (0, 0.7), (z0 + 1.15, z0 + 1.25))
    m.box("hs_velvet", x, (0, 0.45), (z1 - 0.75, z1 - 0.2))
    m.box("hs_velvet", x, (0, back), (z1 - 0.2, z1))


# 乗用車。(x0..x1) の向きに長い。車体、窓のある上屋、4 つの車輪
def car(x, z, color="hs_cabinet"):
    (x0, x1), (z0, z1) = x, z
    m.box(color, (x0, x1), (0.3, 0.95), (z0 + 0.05, z1 - 0.05))
    m.box("hl_glass", (x0 + 1.1, x1 - 0.9), (0.95, 1.45), (z0 + 0.15, z1 - 0.15))
    m.box(color, (x0 + 1.15, x1 - 0.95), (1.45, 1.5), (z0 + 0.15, z1 - 0.15))
    for wx in (x0 + 0.75, x1 - 0.75):
        for za, zb in ((z0, z0 + 0.25), (z1 - 0.25, z1)):
            m.cylinder("hl_tire", (wx, 0.32, za), (wx, 0.32, zb), 0.32, 12)


# 機材を運ぶ箱型のトラック。運転台は x0 の側
def truck(x, z, cab_east=False):
    (x0, x1), (z0, z1) = x, z
    cab = (x1 - 1.9, x1) if cab_east else (x0, x0 + 1.9)
    body = (x0, x1 - 2.0) if cab_east else (x0 + 2.0, x1)
    m.box("hs_stainless", cab, (0.5, 1.7), (z0 + 0.1, z1 - 0.1))
    m.box("hl_glass", cab, (1.7, 2.5), (z0 + 0.15, z1 - 0.15))
    m.box("hs_stainless", cab, (2.5, 2.6), (z0 + 0.1, z1 - 0.1))
    m.box("hl_truck_box", body, (0.9, 3.2), (z0, z1))
    m.box("hs_galv", (x0 + 0.3, x1 - 0.3), (0.45, 0.88), (z0 + 0.4, z1 - 0.4))    # 車台
    wheels = (cab[0] + 0.9, body[0] + 1.0, body[1] - 1.0) if not cab_east else (body[0] + 1.0, body[1] - 1.0, cab[1] - 0.9)
    for wx in wheels:
        for za, zb in ((z0 + 0.05, z0 + 0.35), (z1 - 0.35, z1 - 0.05)):
            m.cylinder("hl_tire", (wx, 0.45, za), (wx, 0.45, zb), 0.45, 12)


# 背板のある棚。back の側に板、4 段
def shelf(x, z, h, back):
    m.box("hs_galv", x, (0, 0.05), z)
    for k in range(1, 5):
        y = h * k / 4
        m.box("hs_galv", x, (y - 0.03, y), z)
    (x0, x1), (z0, z1) = x, z
    plate_ = {"-x": ((x0, x0 + 0.03), z), "+x": ((x1 - 0.03, x1), z), "-z": (x, (z0, z0 + 0.03)), "+z": (x, (z1 - 0.03, z1))}[back]
    m.box("hs_galv", plate_[0], (0, h), plate_[1])
    for px in (x0, x1 - 0.04):
        for pz in (z0, z1 - 0.04):
            m.box("hs_galv", (px, px + 0.04), (0, h), (pz, pz + 0.04))
    for k in range(4):                                                  # 段ごとの段ボール
        y = h * k / 4 + (0.05 if k == 0 else 0)
        n = max(1, int(((z1 - z0) if back[1] == "x" else (x1 - x0)) / 0.55))
        for i in range(n):
            if (i + k) % 3 == 2:
                continue
            if back[1] == "x":
                a = z0 + 0.06 + i * 0.55
                m.box("hl_carton", (x0 + 0.06, x1 - 0.06), (y, y + h / 4 - 0.12), (a, a + 0.48))
            else:
                a = x0 + 0.06 + i * 0.55
                m.box("hl_carton", (a, a + 0.48), (y, y + h / 4 - 0.12), (z0 + 0.06, z1 - 0.06))


# ---- 通り ----
m.box("hs_paving", (-24, 24), (-0.29, 0.01), (-4, 0))                 # 歩道（車道より 1 cm 高い）
# 車は歩道ぎわと向かいに互い違いに停め、通りを端から端まで見通させない
truck((-18.5, -10.5), (-6.7, -4.2))                                    # 機材のトラック（運転台は西）
truck((10.5, 18.5), (-6.7, -4.2), cab_east=True)
car((-23.6, -19.2), (-12.8, -11.0))                                    # 向かいに停めた車
car((15.4, 19.8), (-12.8, -11.0), color="hs_stainless")
car((-2.7, 1.7), (-12.85, -11.05), color="hs_walnut")                  # 開始位置の後ろの車
crate((12.6, 13.6), (-0.75, -0.15), 1.6, "hs_galv")                    # 電気の箱
for x0 in (-14.2, -13.2, 9.5, 10.5):                                    # 自販機
    m.box("hl_vend_body", (x0 + 0.02, x0 + 0.98), (0, 1.83), (-0.95, -0.2), panel=("-z", f"hl_vending_{int(x0) % 2}"))
# バス停の屋根。歩道を横切る両脇の広告板が、歩道を東西に見通させない
for xa, xb in ((-11, -7.4), (6.4, 10.0)):
    m.box("hs_galv", (xa, xb), (2.5, 2.6), (-3.9, -0.9))
    m.box("hl_glass", (xa + 0.1, xb - 0.1), (0.1, 2.3), (-1.0, -0.95))
    for x in (xa, xb - 0.12):
        m.box("hs_galv", (x, x + 0.12), (0, 2.5), (-3.9, -0.9))
    m.sign("hs_poster_2", (xa - 0.005, 1.3, -2.4), 1.2, 1.8, "-x", 0.01, "hs_galv")
    m.sign("hs_poster_5", (xb + 0.005, 1.3, -2.4), 1.2, 1.8, "+x", 0.01, "hs_galv")
crate((-23.85, -21.85), (-6.3, -5.0), 1.3, "hs_galv")                  # ごみの大箱
crate((21.85, 23.85), (-12.85, -11.55), 1.3, "hs_galv")
for x0 in (-7, 3):                                                     # 入場待ちの柵
    crate((x0, x0 + 4), (-3.2, -2.95), 1.1, "hs_railing")

# ---- 西：A メイン ----
crate((-29.85, -28), (1.5, 10.5), 1.2, "hs_checker")                  # 荷台の高さの段
cases((-25, -22), (5, 7), 1.5)                                         # 機材ケースの山
cases((-17, -14.5), (8, 9.6), 1.2)
cases((-20.5, -19), (1.5, 3), 1.5)
cases((-16.85, -15.6), (14, 16.5), 1.2)                                # 通路の壁ぎわ
cases((-23, -21.4), (20.15, 21.4), 1.5)
cases((-29.85, -28.6), (20.15, 22), 1.0)
m.girder("hs_galv", (-29.7, 3.6, 22.5), (-13.3, 3.6, 22.5), 0.4, 0.12)   # 天井のケーブルの棚
m.girder("hs_galv", (-15, 3.6, 12.3), (-15, 3.6, 22.5), 0.4, 0.12)

# ---- A：メインフロア x -30..-12、z 25..45、天井 8 m ----
crate((-25, -16), (41, 44.85), 1.0, "hs_checker")                      # DJ ブースの台
m.stairs("hs_checker", (-26.5, -25), (0, 1.0), (41, 44.85), "+x", 3)
m.stairs("hs_checker", (-16, -14.5), (0, 1.0), (41, 44.85), "-x", 3)
m.box("hs_laminate", (-23, -18), (1.0, 2.0), (41.6, 42.6))            # DJ 卓
m.box("hs_laminate", (-25, -16), (2.5, 7.0), (44.7, 44.85), panel=("-z", "hs_led"))   # LED の壁
for x in (-26.6, -15.8):                                               # スピーカーの塔
    m.box("hs_cabinet", (x, x + 1.4), (0, 3.2), (38.4, 39.8), panel=("-z", "hs_grille"))
m.box("hs_galv", (-24.5, -16.5), (0, 1.1), (39.8, 40.0))              # 客を止める柵
cases((-23.5, -19.5), (29, 31), 1.2)                                   # PA 卓
cases((-23.5, -22.3), (29, 31), 0.9, y0=1.2)                           # PA 卓の上のラック
for x, z in ((-25.5, 35), (-16.5, 33)):                                # 太い柱
    column(x, z)
cases((-29.85, -28.2), (30, 32.4), 1.2)                                # 機材ケース
cases((-14.2, -12.15), (37, 39.5), 1.1)
cases((-21, -19.4), (35.8, 37.4), 0.8)                                 # 真ん中の置き場の陰（2 段）
cases((-21, -19.4), (35.8, 37.4), 0.8, y0=0.8)
m.box("hs_foam", (-29.85, -29.8), (3.5, 7.5), (27, 43))               # 吸音材

# ---- 中 ----
crate((6.5, 8.85), (2.5, 7.5), 1.1, "hs_walnut")                      # 受付の台
m.box("hs_brick", (-4.5, 1.0), (0, 4.5), (5.0, 5.3))                  # 入口の目隠しの壁（天井まで。入口から奥を見通させない）
crate((-2.5, -1), (7.5, 8.85), 1.0, "hs_stainless")                   # 荷物検査の台
column(0.5, 26, y1=5.0)                                                # ホワイエの柱
column(-4.5, 24.5, w=0.6, y1=5.0)
crate((5, 8.85), (21.5, 23.5), 1.1, "hs_velvet")                      # 物販の台（布を掛けた机）
sofa((3, 6.5), (29.9, 30.85), "+z")                                    # ホワイエのソファ
sofa((-8.85, -7.95), (25, 29.5), "-x")
cases((-8.85, -7.4), (16.15, 17.3), 1.2)
cases((-11.85, -10.6), (24, 25.6), 1.2)                               # クローク裏のケース

# ---- 東：B ----
crate((13, 15.85), (15, 21.5), 1.1, "hs_walnut")                      # クロークのカウンター
for x in (17, 19, 21):                                                 # 個室の仕切り
    m.box("hs_hpl", (x, x + 0.1), (0.15, 2.2), (10.15, 12.5))
crate((17.5, 23), (20, 21), 1.0, "hs_stainless")                      # 手洗いの台
for x in (16.6, 18.6, 20.6, 22.6):                                     # 個室の便器
    m.box("ho_porcelain", (x - 0.2, x + 0.2), (0, 0.42), (10.15, 10.85))
    m.box("ho_porcelain", (x - 0.22, x + 0.22), (0.42, 0.8), (10.15, 10.35))
for z in (16, 17, 18):                                                 # 小便器
    m.box("ho_porcelain", (23.5, 23.85), (0.55, 1.2), (z - 0.2, z + 0.2))
cases((25.6, 27.4), (15.5, 17.8), 1.1)                                 # 通路の真ん中の機材ケース（2 段。テラスから B を見通させない）
cases((25.6, 27.4), (15.5, 17.8), 1.1, y0=1.1)
kegs(28.0, 19.0, 2, 4)                                                 # ビールの樽
kegs(24.15, 20.5, 2, 4, layers=2)
crate((14, 17), (4.3, 4.7), 0.45, "hs_oak")                            # テラスのベンチ
crate((24, 27), (6.3, 6.7), 0.45, "hs_oak")
m.cylinder("hs_galv", (20.75, 0, 2.75), (20.75, 1.0, 2.75), 0.18, 10)  # 吸い殻入れ

# B：バーラウンジ x 10..30、z 24..44
crate((25.5, 26.5), (30, 42), 1.07, "hs_walnut")                      # バーのカウンター（L 字。南は壁まで閉じる）
crate((26.5, 29.85), (30, 31), 1.07, "hs_walnut")
m.box("hs_laminate", (26.6, 29.85), (1.07, 2.4), (30.2, 30.8))       # バーの南の端のグラスの棚（入口からバーの内側を見通させない）
m.box("hs_zinc", (25.4, 26.6), (1.07, 1.12), (29.9, 42.1))
m.box("hs_laminate", (29.2, 29.85), (0, 2.6), (31, 43.85), panel=("-x", "hs_backbar"))   # バックバーの棚
crate((10.15, 16), (37, 43.85), 0.6, "hs_oak")                        # VIP 席の段
m.stairs("hs_oak", (16, 17.5), (0, 0.6), (38, 42), "-x", 2)
sofa((10.15, 11.05), (37.5, 43.85), "-x", y0=0.6)                     # 段の上のソファ
sofa((11.05, 15.5), (42.95, 43.85), "+z", y0=0.6)
table(13.3, 40.5, 0.6 + 0.45, w=0.9, top="hs_walnut")                 # 段の上のテーブル（脚は段の上から）
booth((18, 22), 27.0)                                                  # ボックス席
table(15, 31, 1.1)                                                     # ハイテーブル
table(22, 35.5, 1.1)
column(16.5, 34, y1=5.0)
m.box("hs_velvet", (16.8, 21.2), (0, 1.8), (40.95, 41.25))            # 背の高い背中合わせのボックス席（厨房の口から B を見通させない）
m.box("hs_velvet", (16.8, 21.2), (0, 0.45), (40.4, 40.95))
m.box("hs_velvet", (16.8, 21.2), (0, 0.45), (41.25, 41.8))
crate((26.5, 29.85), (43.0, 43.85), 1.1, "hs_stainless")              # バーの奥の冷蔵庫
for z in (32, 34, 36, 38, 40):                                         # バーのスツール（跳んで乗れない高さ）
    m.cylinder("hs_galv", (24.9, 0, z), (24.9, 0.78, z), 0.04, 6)
    m.cylinder("hs_velvet", (24.9, 0.74, z), (24.9, 0.8, z), 0.2, 12)
sofa((10.15, 11.05), (27, 30), "-x")                                   # 壁ぎわのソファ
sofa((21, 23.5), (32.6, 33.5), "+z")                                   # ソファとローテーブル
crate((21.3, 23.2), (31.6, 32.3), 0.45, "hs_walnut")
crate((12.8, 15.2), (35.6, 36.4), 0.45, "hs_walnut")
kegs(22.5, 24.15, 5, 2)                                                # 口の脇の樽
m.box("hs_stainless", (10.15, 10.9), (0, 1.4), (31, 35), panel=("+x", "hs_backbar"))   # 壁ぎわの冷蔵ショーケース

# ---- 北：守りの側 ----
sofa((-7.85, -6.95), (50, 55.85), "-x")                                # 楽屋のソファ
crate((3, 7.85), (55.3, 55.85), 0.75, "hs_laminate")                   # 化粧台と鏡
crate((-2, 2), (55.3, 55.85), 0.75, "hs_laminate")
m.box("hs_stainless", (-1.8, 1.8), (1.0, 2.0), (55.82, 55.85))
for x in (-1, 1, 4, 6):                                                # 化粧台の丸いす
    m.cylinder("hs_velvet", (x, 0, 54.6), (x, 0.45, 54.6), 0.2, 10)
table(-5, 53, 0.75, w=1.0, top="hs_walnut")                            # ソファの前のテーブル
crate((6.3, 7.85), (52.6, 53.4), 0.9, "hs_stainless")                  # 飲み物の冷蔵庫
m.box("hs_stainless", (3.2, 7.65), (1.0, 2.0), (55.82, 55.85))
cases((4, 6.5), (45, 46.2), 1.2)                                      # 衣装ケース
cases((-6, -4), (45.8, 49.6), 0.9)                                     # ワードローブのケース（2 段。廊下と厨房の口どうしを見通させない）
cases((-6, -4), (45.8, 49.6), 0.9, y0=0.9)
cases((-21, -19), (48, 48.85), 1.0)                                   # 廊下のケース（互い違いに置き、守りを少し遅らせる）
cases((-17, -15), (45.15, 47.0), 1.0)
cases((-25, -23), (47.0, 48.85), 1.0)
cases((-12, -10.5), (45.15, 46.5), 1.2)
crate((13, 25), (47.3, 48.7), 1.0, "hs_stainless")                    # 調理台
crate((27, 29.85), (44.15, 50), 1.0, "hs_stainless")
shelf((19.9, 20.5), (49.5, 51.85), 2.0, "+x")                          # 乾物の棚。背中合わせの両面（背板で厨房を端から端まで見通させない）
shelf((20.5, 21.1), (49.5, 51.85), 2.0, "-x")

# ---- 看板。部屋の壁を名前で指し、内張りの面にぴったり貼る。口に掛かれば止める ----
def plate(picture, at, w, h, facing, thick=0.02, frame="hs_galv"):
    if w / h > 1.6:
        m.wide_sign(picture, at, w, h, facing, thick, frame)
    else:
        m.sign(picture, at, w, h, facing, thick, frame)


def wall_sign(picture, room, wall, along, y, w, h, thick=0.02, frame="hs_galv"):
    x0, x1, z0, z1 = ROOMS[room][:4]
    edge = {"-x": x0, "+x": x1, "-z": z0, "+z": z1}[wall]
    face = edge + (H if wall[0] == "-" else -H)
    out = 1 if wall[0] == "-" else -1                                  # 部屋の内側へ
    axis = wall[1]
    lo, hi = (z0, z1) if axis == "x" else (x0, x1)
    assert lo + 0.2 <= along - w / 2 and along + w / 2 <= hi - 0.2, (picture, room, wall, "壁からはみ出す")
    assert y + h / 2 <= top(room) - 0.1, (picture, room, wall, "天井に掛かる")
    for d in DOORS:
        if room not in d[:2]:
            continue
        ax, f, _, _ = shared(room, d[1] if d[0] == room else d[0])
        if ax == axis and f == edge and d[2] - 0.1 < along + w / 2 and along - w / 2 < d[3] + 0.1:
            door_top = d[4] if d[4] is not None else top(room)
            assert y - h / 2 >= door_top + 0.05, (picture, room, wall, "口に掛かる")
    front = face + out * (thick + 0.005)
    at = (along, y, front) if axis == "z" else (front, y, along)
    plate(picture, at, w, h, ("+" if out > 0 else "-") + axis, thick, frame)


wall_sign("hs_site_a", "a", "-z", -20, 2.0, 1.2, 1.2, frame="hs_block")       # A のステンシル
wall_sign("hs_site_a", "a", "+x", 30, 2.0, 1.2, 1.2, frame="hs_block")
wall_sign("hs_site_b", "b", "-z", 20, 2.0, 1.2, 1.2, frame="hs_block")        # B のステンシル
wall_sign("hs_site_b", "b", "-x", 25.8, 2.0, 1.2, 1.2, frame="hs_block")
wall_sign("hs_neon", "a", "-z", -21, 5.8, 6, 1.5, thick=0.05, frame="hs_laminate")   # メインフロアのネオン
wall_sign("hs_neon", "street", "+z", 0, 3.7, 4, 1, thick=0.05, frame="hs_laminate")  # 正面の入口の上
wall_sign("hs_dock", "street", "+z", -15.3, 2.4, 1.4, 1.4, frame="hs_block")         # 搬入口の番号
wall_sign("hs_exit_l", "a", "-z", -27.7, 3.35, 0.6, 0.3, thick=0.06)                 # 非常口（口の上）
wall_sign("hs_exit_r", "b", "-z", 27.3, 3.35, 0.6, 0.3, thick=0.06)
wall_sign("hs_exit_l", "foyer", "-z", -6, 3.85, 0.6, 0.3, thick=0.06)
wall_sign("hs_staff", "a", "+z", -28.2, 2.75, 0.75, 0.25)                            # 関係者以外立入禁止（口の上）
wall_sign("hs_staff", "b", "+z", 19, 2.75, 0.75, 0.25)
wall_sign("hs_staff", "foyer", "+z", 6, 2.75, 0.75, 0.25)
wall_sign("hs_wc", "cloak", "+x", 22.5, 2.75, 0.5, 0.25)
wall_sign("hs_wc", "bpass", "-x", 13.25, 2.75, 0.5, 0.25)
wall_sign("hs_cloak", "foyer", "+x", 19, 2.95, 1.2, 0.4, thick=0.03, frame="hs_laminate")
for i, x in enumerate((-5.6,)):                                            # 外壁に貼ったポスター
    wall_sign(f"hs_poster_{i}", "street", "+z", x, 1.6, 1.2, 1.8, thick=0.01)
for i, x in enumerate((3.6, 5.0)):
    wall_sign(f"hs_poster_{i + 3}", "street", "+z", x, 1.6, 1.2, 1.8, thick=0.01)
for i, z in enumerate((14, 17)):                                                     # 通路のポスター
    wall_sign(f"hs_poster_{(i + 2) % 6}", "gear1", "+x", z, 1.6, 0.6, 0.9, thick=0.01)
for i, z in enumerate((12, 20)):
    wall_sign(f"hs_poster_{(i + 3) % 6}", "bpass", "+x", z, 1.6, 0.6, 0.9, thick=0.01)
for i, z in enumerate((3, 6.5)):
    wall_sign(f"hs_poster_{(i + 4) % 6}", "lobby", "-x", z, 1.7, 0.8, 1.2, thick=0.01)
for i, x in enumerate((-3.2, -1.6)):                                                  # 目隠しの壁のポスター
    m.sign(f"hs_poster_{(i + 1) % 6}", (x, 1.7, 5.0 - 0.005), 0.8, 1.2, "-z", 0.01, "hs_galv")

# ---- 光（仮。グレーボックスで歩くための白い灯り） ----
CLUB = ((22, 5, 17), (5, 13, 22), (16, 11, 8))
WARM = ((22, 15, 8),)
DIM = ((16, 14, 11),)


def lamps(name, step=5.0, colors=DIM, y=None):
    x0, x1, z0, z1, ceil = ROOMS[name][:5]
    y = y or ceil - 0.05
    nx, nz = max(1, round((x1 - x0) / step)), max(1, round((z1 - z0) / step))
    k = 0
    for i in range(nx):
        for j in range(nz):
            m.lamp((x0 + (i + 0.5) * (x1 - x0) / nx, y, z0 + (j + 0.5) * (z1 - z0) / nz), (0.8, 0.8), colors[k % len(colors)])
            k += 1


for name in ROOMS:
    if name in ("street", "terrace"):
        continue
    lamps(name, colors=CLUB if name == "a" else WARM if name in ("b", "foyer", "lobby", "cloak") else DIM, y=7.6 if name == "a" else None)
for x in (-21, -7, 7, 21):                                             # 通りの街灯
    for z in (-11.5, -4.5):
        m.lamp((x, 6, z), (0.6, 0.6), (40, 36, 28))
        m.cylinder("hs_galv", (x, 0, z), (x, 6.05, z), 0.08, 8)
for x, z in ((15, 3), (22, 3), (28, 3), (15, 8), (22, 8), (28, 8)):  # テラスの灯り
    m.lamp((x, 3.0, z), (0.5, 0.5), (30, 26, 20))
    m.cylinder("hs_galv", (x, 0, z), (x, 3.05, z), 0.06, 8)

# ---- 開始位置と爆弾の場所 ----
for i in range(5):
    m.spawn("attack", (-4 + 2 * i, 0, -10), 0)
    m.spawn("defend", (-3 + 2 * i, 0, 54), 180)
m.site("A", (-28, -14), (0, 3), (31, 44.5))
m.site("B", (13, 25), (0, 3), (30, 42))

ROUTES += [
    ("attack", [(0, -10), (-19.5, -2), (-19.5, 4), (-15, 11), (-15, 22), (-27.7, 22.5), (-27.7, 27), (-21, 37)]),
    ("attack", [(0, -10), (0, -1), (-3, 3), (-6, 7), (-6, 16), (-8, 19), (-10.5, 19), (-10.5, 34), (-14, 34), (-21, 37)]),
    ("attack", [(-6, 16), (5, 19), (12.5, 19), (12.5, 25), (19, 36)]),
    ("attack", [(0, -10), (17, -2), (25.7, 9), (24.8, 14), (24.8, 19), (27.3, 22), (27.3, 26), (19, 36)]),
    ("attack", [(26.5, 13), (20, 15), (17, 22.5), (12.5, 20)]),
    ("defend", [(0, 54), (-8, 47), (-28.2, 47), (-28.2, 44), (-21, 37)]),
    ("defend", [(0, 54), (0, 34), (6, 33), (6, 29), (2, 24)]),
    ("defend", [(0, 54), (8, 50), (19, 46), (19, 44), (19, 36)]),
]

note = lambda *a: None

if __name__ == "__main__":
    m.notes = NOTES
    m.routes = ROUTES
    print(m.write())
    path = os.path.join(ROOT, "docs", "house-layout.svg")
    m.plan(levels=(("1F", 0.0),), path=path)
    print(path)
