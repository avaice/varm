# 建物の外: 地面、空堀、この地図で作らない棟と階の外形、屋上
import math

from . import layout as L
from . import seams
from . import shell
from .lib import EXT_T, TILE, area, box, cylinder, rnd, leaves, WORLD

SITE = (-46.0, -52.0, 96.0, 40.0)       # 敷地。塀で囲む
SKY_TOP = 32.0
PARAPET = 1.1
BOIL_TOP = 6.0
CHIMNEY = (66.0, 27.5, 25.0)            # ボイラー棟の煙突 (x, z, 高さ)
# 空堀: (x0, z0, x1, z1)。病棟の地下の窓の前
PIT_FLOOR = -2.7
PITS = [(0.0, -1.2, 36.0, 0.0), (42.0, -1.2, 54.0, 0.0), (0.0, 16.0, 78.0, 17.2)]

EXTRAS = []     # (地図の名前, 関数)。外まわりの作り込みを足す


def extra(mapname):
    def deco(fn):
        EXTRAS.append((mapname, fn))
        return fn
    return deco


def built_floors(name, b):
    spec = shell.BUILT[name]
    if b not in spec["buildings"]:
        return []
    return [f for f in spec["floors"] if f in shell.PRESENT[b]]


def masses(name):
    # 作らない階を、窓のついた箱で埋める
    for b, rect in L.BUILDINGS.items():
        floors = [f for f in shell.PRESENT[b] if f not in ("B1F", "RF")]
        mine = built_floors(name, b)
        runs, cur = [], []
        for f in floors:
            if f in mine:
                if cur:
                    runs.append(cur)
                cur = []
            else:
                cur.append(f)
        if cur:
            runs.append(cur)
        for run in runs:
            y0 = shell.height(run[0])[0]
            if y0 <= 0 and "B1F" not in mine:
                y0 = -0.3
            i = floors.index(run[-1])
            y1 = shell.TOP[b] if i + 1 == len(floors) else shell.height(floors[i + 1])[0] - 0.2
            # つなぎ目はくり抜く
            cuts = seams.regions(name, b)
            ys = sorted({y0, y1} | {y for _, lo, hi in cuts for y in (lo, hi) if y0 < y < y1})
            for ya, yb in zip(ys, ys[1:]):
                holes = [r for r, lo, hi in cuts if lo < (ya + yb) / 2 < hi]
                for x0, z0, x1, z1 in shell.subtract(rect, holes):
                    box("ho_facade", (x0, x1), (ya, yb), (z0, z1))
            fake_windows(name, b, run)


def fake_windows(name, b, run):
    # 長い 2 辺に、階ごと 6 m ごとの窓（汚れたガラス）
    x0, z0, x1, z1 = L.BUILDINGS[b]
    for f in run:
        y = shell.height(f)[0]
        for k in range(int((x1 - x0) / 6.0)):
            a, c = x0 + 6.0 * k + 0.9, x0 + 6.0 * k + 5.1
            for z, s in ((z0, -1), (z1, 1)):
                # つなぎ目には本物の窓がある
                if any(r[0] < c and a < r[2] and r[1] <= z <= r[3] and lo < y + 1.0 < hi for r, lo, hi in seams.regions(name, b)):
                    continue
                zz = (z - 0.03, z) if s < 0 else (z, z + 0.03)
                box("ho_glass", (a, c), (y + shell.SILL, y + shell.HEAD), zz)
                zs = (z - 0.12, z) if s < 0 else (z, z + 0.12)
                box("ho_facade", (a - 0.1, c + 0.1), (y + shell.SILL - 0.06, y + shell.SILL), zs)


def parapet(rect, y, h=PARAPET, gaps=()):
    x0, z0, x1, z1 = rect
    t = 0.15
    for (xs, zs) in (((x0, x1), (z0, z0 + t)), ((x0, x1), (z1 - t, z1)), ((x0, x0 + t), (z0 + t, z1 - t)), ((x1 - t, x1), (z0 + t, z1 - t))):
        box("ho_facade", xs, (y, y + h), zs)
        # 笠木
    for (xs, zs) in (((x0 - 0.03, x1 + 0.03), (z0 - 0.03, z0 + t + 0.03)), ((x0 - 0.03, x1 + 0.03), (z1 - t - 0.03, z1 + 0.03)),
                     ((x0 - 0.03, x0 + t + 0.03), (z0 + t + 0.03, z1 - t - 0.03)), ((x1 - t - 0.03, x1 + 0.03), (z0 + t + 0.03, z1 - t - 0.03))):
        box("ho_slab", xs, (y + h, y + h + 0.05), zs)


def roofs(name):
    # 屋上を持つ棟（作った最上階の上、または外形の箱の上）に、立ち上がりと笠木
    for b, rect in L.BUILDINGS.items():
        if b == "WARD" and "RF" in shell.BUILT[name]["floors"]:
            continue
        parapet(rect, shell.TOP[b])
    # ボイラー棟と煙突
    x0, z0, x1, z1 = L.BOIL
    box("ho_facade", (x0, x1), (-0.3, BOIL_TOP), (z0, z1))
    parapet(L.BOIL, BOIL_TOP, 0.6)
    cx, cz, h = CHIMNEY
    cylinder("ho_facade", [cx, BOIL_TOP, cz], [cx, h, cz], 1.0, 16)
    cylinder("ho_slab", [cx, h - 1.2, cz], [cx, h, cz], 1.06, 16)


def ground(name):
    # 地面。地下のある棟の下と、空堀はあける
    holes = []
    spec = shell.BUILT[name]
    b1 = "B1F" in spec["floors"]
    for b in spec["buildings"]:
        holes.append(L.BUILDINGS[b])
    pits = list(PITS) if b1 and "WARD" in spec["buildings"] else []
    if not b1:
        # つなぎ目の地下: 階段室のまわりは土で埋め、窓の前の空堀だけあける
        for floor, b, _, rects in seams.STUBS[name]:
            if floor == "B1F":
                for x0, z0, x1, z1 in shell.subtract(L.BUILDINGS[b], rects):
                    box("ho_ground", (x0, x1), (-4.2, -0.2), (z0, z1))
                if b == "WARD":
                    pits += [(r.x0, 16.0, r.x1, 17.2) for r in seams.stair_rooms(floor, b, rects)]
    holes += pits
    for x0, z0, x1, z1 in shell.subtract(SITE, holes):
        box("ho_ground", (x0, x1), (-4.2, -TILE), (z0, z1))
    # 地下の床版の下も土で埋める（下に空洞があると、壁の中から光が漏れる）
    box("ho_ground", (SITE[0], SITE[2]), (-8.0, -4.2), (SITE[1], SITE[3]))
    for x0, z0, x1, z1 in pits:
        dry_area((x0, z0, x1, z1))


def dry_area(rect):
    x0, z0, x1, z1 = rect
    south = z1 <= 0
    # 底と、外側の擁壁、両端の壁
    box("ho_slab", (x0, x1), (PIT_FLOOR - 0.3, PIT_FLOOR), (z0, z1))
    t = 0.2
    zw = (z0 - t, z0) if south else (z1, z1 + t)
    box("ho_slab", (x0 - t, x1 + t), (PIT_FLOOR - 0.3, -TILE), zw)
    for xs in ((x0 - t, x0), (x1, x1 + t)):
        box("ho_slab", xs, (PIT_FLOOR - 0.3, -TILE), (z0, z1))
    # 縁の手すり（鉄パイプ）
    ze = (z0 - 0.1) if south else (z1 + 0.1)
    n = max(1, int((x1 - x0) / 2.0))
    for k in range(n + 1):
        x = x0 + (x1 - x0) * k / n
        cylinder("ho_steel_sash", [x, -TILE, ze], [x, 1.1, ze], 0.024, 6)
    cylinder("ho_steel_sash", [x0, 1.1, ze], [x1, 1.1, ze], 0.024, 6)
    cylinder("ho_steel_sash", [x0, 0.6, ze], [x1, 0.6, ze], 0.018, 6)
    area("空堀", (x0, x1), (PIT_FLOOR, 0), (z0, z1))
    leaves(WORLD, (x0 + 0.2, x1 - 0.2), (z0 + 0.1, z1 - 0.1), int((x1 - x0) * 0.6))
    for k in range(int((x1 - x0) / 7)):
        x = x0 + 2 + 7 * k + rnd.uniform(0, 3)
        box("ho_debris", (x, x + rnd.uniform(0.4, 1.2)), (PIT_FLOOR, PIT_FLOOR + rnd.uniform(0.05, 0.2)), (z0 + 0.1, z1 - 0.1))


def fence():
    # 敷地を囲むブロック塀
    x0, z0, x1, z1 = SITE
    t = 0.15
    h = 1.8
    for xs, zs in (((x0, x1), (z0, z0 + t)), ((x0, x1), (z1 - t, z1)), ((x0, x0 + t), (z0, z1)), ((x1 - t, x1), (z0, z1))):
        box("ho_facade", xs, (-TILE, h), zs)


def sky_areas(name, tops):
    # 外の空間。棟の外形を避け、棟の上は屋上から上
    feet = [L.BUILDINGS[b] for b in L.BUILDINGS] + [L.BOIL]
    x0, z0, x1, z1 = SITE
    for r in shell.subtract((x0 + 0.15, z0 + 0.15, x1 - 0.15, z1 - 0.15), feet):
        area("外", (r[0], r[2]), (-TILE, SKY_TOP), (r[1], r[3]))
    for b, rect in L.BUILDINGS.items():
        y = tops.get(b, shell.TOP[b])
        area(f"{b} 屋上", (rect[0], rect[2]), (y, SKY_TOP), (rect[1], rect[3]))
    area("ボイラー棟 屋上", (L.BOIL[0], L.BOIL[2]), (BOIL_TOP, SKY_TOP), (L.BOIL[1], L.BOIL[3]))


def build(name, spec):
    masses(name)
    roofs(name)
    ground(name)
    fence()
    sky_areas(name, {})
    for m, fn in EXTRAS:
        if m == name:
            fn(name)


# ---- 病棟の屋上（high の地図） ----
PENT = (36.0, L.CN, 48.0, 16.0)        # 塔屋: 階段 2 と EV 機械室
PENT_TOP = 3.4
TANK = (24.0, 10.0, 30.0, 15.0)        # 高架水槽


def roof(name):
    y = L.LEVELS["RF"]
    rect = L.WARD
    fl = shell.Floor(name, "RF", ["WARD"])
    stairs = [r for r in fl.rooms if r.special == "stairs"]
    for r in stairs:
        fl.ctx[id(r)] = fl.make_ctx(r)
    holes = fl.stair_holes("WARD")
    for x0, z0, x1, z1 in shell.subtract(rect, holes):
        box("ho_slab", (x0, x1), (y - 0.2, y - TILE), (z0, z1))
    # 防水の押さえコンクリート
    for x0, z0, x1, z1 in shell.subtract((rect[0] + 0.15, rect[1] + 0.15, rect[2] - 0.15, rect[3] - 0.15), holes + [PENT]):
        box("ho_slab", (x0, x1), (y - TILE, y), (z0, z1))
    parapet(rect, y)
    penthouse(fl, stairs, y)
    tank(y)


def penthouse(fl, stairs, y):
    px0, pz0, px1, pz1 = PENT
    top = y + PENT_TOP
    t = EXT_T
    door = (38.5, 39.5)       # 南の壁、階段 2 の出口
    # 階段の部屋（x36〜42）は中空、EV 機械室（x42〜48）は詰める
    sx1 = 42.0
    box("ho_facade", (sx1, px1), (y - TILE, top), (pz0, pz1))
    box("ho_facade", (px0, sx1), (y - TILE, top), (pz1 - t, pz1))
    box("ho_facade", (px0, px0 + t), (y - TILE, top), (pz0, pz1 - t))
    box("ho_facade", (sx1 - t, sx1), (y - TILE, top), (pz0, pz1 - t))
    box("ho_facade", (px0 + t, door[0]), (y - TILE, top), (pz0, pz0 + t))
    box("ho_facade", (door[1], sx1 - t), (y - TILE, top), (pz0, pz0 + t))
    box("ho_facade", door, (y + 2.0, top), (pz0, pz0 + t))
    box("ho_slab", (px0 - 0.1, px1 + 0.1), (top, top + 0.15), (pz0 - 0.1, pz1 + 0.1))
    # 鉄の扉。開いたまま、風で少し閉じかけている
    f = 70
    a = math.radians(f)
    w = door[1] - door[0]
    from .lib import tilted
    tilted("ho_steel_sash", [door[0] + w / 2 * math.cos(a), y + 1.0, pz0 - w / 2 * math.sin(a)], [w, 2.0, 0.04], [0, f, 0])
    for r in stairs:
        ctx = fl.ctx[id(r)]
        fl.stair(ctx)
        ctx.f.area("塔屋", (0, ctx.W), (0, PENT_TOP), (0, ctx.D))
    area("塔屋 出口", (door[0], door[1]), (y, y + 2.0), (pz0, pz0 + t))


def tank(y):
    # 鉄骨の架台の上の、鋼板の水槽
    x0, z0, x1, z1 = TANK
    leg = 2.6
    for x in (x0 + 0.3, x1 - 0.3):
        for z in (z0 + 0.3, z1 - 0.3):
            box("ho_steel_sash", (x - 0.1, x + 0.1), (y, y + leg), (z - 0.1, z + 0.1))
            box("ho_slab", (x - 0.3, x + 0.3), (y, y + 0.3), (z - 0.3, z + 0.3))
    for z in (z0 + 0.3, z1 - 0.3):
        box("ho_steel_sash", (x0 + 0.2, x1 - 0.2), (y + leg - 0.2, y + leg), (z - 0.08, z + 0.08))
    box("ho_steel_white", (x0, x1), (y + leg, y + leg + 2.4), (z0, z1))
    # はしご
    for dz in (-0.2, 0.2):
        cylinder("ho_steel_sash", [x0 - 0.15, y, (z0 + z1) / 2 + dz], [x0 - 0.15, y + leg + 2.6, (z0 + z1) / 2 + dz], 0.02, 6)
    for k in range(1, int((leg + 2.4) / 0.3)):
        cylinder("ho_steel_sash", [x0 - 0.15, y + 0.3 * k, (z0 + z1) / 2 - 0.2], [x0 - 0.15, y + 0.3 * k, (z0 + z1) / 2 + 0.2], 0.012, 6)
    area("水槽の下", (x0, x1), (y, y + leg), (z0, z1))
