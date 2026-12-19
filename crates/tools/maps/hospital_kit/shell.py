# 平面図から、各階の骨組み（床版、壁、開口、扉、窓、天井、階段、EV）を作る
# 部屋の中身は rooms/ のモジュールが、部屋の座標（Frame）で置く
import json
import math
import os

from . import layout as L
from . import seams
from .lib import (solids, EXT_T, PART, TILE, BOARD, Frame, area, box, cylinder, rnd, wall, radiator, ceiling_boards,
                  ceiling_hole, fixture, lamp, sign)

# 建物ごとにある階
PRESENT = {
    "WARD": ["B1F", "1F", "2F", "3F", "4F", "5F", "6F", "RF"],
    "CEN": ["B1F", "1F", "2F"],
    "LINK": ["1F", "2F"],
    "OPD": ["1F", "2F"],
    "ISO": ["1F"],
}
TOP = {"WARD": 22.2, "CEN": 7.8, "LINK": 7.8, "OPD": 7.8, "ISO": 3.6}     # 屋上の高さ
# 地下の窓は、空堀（ドライエリア）に面する所だけ。(建物, 外壁の辺, 始まり, 終わり)
DRY = [("WARD", "z0", 0.0, 36.0), ("WARD", "z0", 42.0, 54.0), ("WARD", "z1", 0.0, 78.0)]
SILL, TRANSOM, HEAD = 0.85, 1.95, 2.35


def height(floor):
    i = L.FLOORS.index(floor)
    return L.LEVELS[floor], (L.LEVELS[L.FLOORS[i + 1]] if i + 1 < len(L.FLOORS) else L.LEVELS[floor] + 3.6)


def ceiling_height(floor):
    y, top = height(floor)
    return 2.8 if top - y > 3.8 else 2.6


class Opening:
    def __init__(self, door, wall_side, u0, u1):
        self.door, self.wall, self.u0, self.u1 = door, wall_side, u0, u1


class Ctx:
    # 部屋の中を書くための情報。furnish(ctx) の中で、決めることを書き換える
    def __init__(self, room, floor, frame, W, D, y, ch, slab):
        self.room, self.name, self.kind, self.beds, self.number = room, room.name, room.kind, room.beds, room.number
        self.floor, self.building, self.special = floor, room.building, room.special
        self.f, self.W, self.D = frame, W, D
        self.y = y              # 床の高さ（世界）
        self.ch = ch            # 天井の高さ（床から）
        self.slab = slab        # 上の床版の下面（床から）
        self.door = None        # 主な入口（u0, u1）。v = D の壁にある
        self.openings = []      # すべての開口（Opening）。wall は "v0" "vD" "u0" "uW"
        self.windows = []       # 窓（wall, u0, u1）。外壁の側
        # ---- furnish で決めること ----
        self.open = room.kind != "plant"     # 開いていて入れる部屋か。閉じた部屋は扉を閉め、中を詰める
        self.door_state = None  # "open" "half" "off"（レールから外れて傾く） "gone" "closed"。None なら open で half
        self.ceiling = "boards"  # "boards" "none"（床版が見える） "custom"（自分で作る）
        self.wet = 0.06         # 染みた天井板の割合
        self.hole = None        # 天井の穴（u0, u1, v0, v1）
        self.fixtures = True    # 天井の蛍光灯を shell が並べる
        self.floor_material = {"wet": "ho_mosaic", "plant": "ho_slab"}.get(room.kind, "ho_ptile")
        self.lining = room.kind == "wet"     # 腰まで白タイル
        self.window_curtains = False
        self.radiators = False  # 窓の下の放熱器（面が多いので、作り込む部屋だけ True にする）
        self.sign = room.number is not None  # 廊下に突き出す室名札
        self.holes = []         # 間仕切りにあける開口 (壁, u0, u1, 下, 上)。壁は "v0" "vD" "u0" "uW"、高さは床から。ガラスや枠は自分で置く

    def __repr__(self):
        return f"<{self.floor} {self.name} {self.W:.2f}x{self.D:.2f}>"


REGISTRY = []   # (条件, 関数)


def room(*, name=None, kind=None, floor=None, building=None, beds=None, special=None, number=None, maps=None, when=None):
    # 部屋の作り方を登録する。条件はすべて満たすもの。後に登録したものほど優先
    def deco(fn):
        REGISTRY.append((dict(name=name, kind=kind, floor=floor, building=building, beds=beds, special=special,
                              number=number, maps=maps, when=when), fn))
        return fn
    return deco


def match(cond, ctx, mapname):
    def ok(key, value):
        want = cond[key]
        if want is None:
            return True
        if isinstance(want, (list, tuple, set)):
            return value in want
        return value == want
    if cond["maps"] is not None and mapname not in cond["maps"]:
        return False
    if cond["beds"] is not None and not (ctx.beds in cond["beds"] if isinstance(cond["beds"], (list, tuple, set)) else ctx.beds == cond["beds"]):
        return False
    for key, value in (("name", ctx.name), ("kind", ctx.kind), ("floor", ctx.floor), ("building", ctx.building),
                       ("special", ctx.special), ("number", ctx.number)):
        if not ok(key, value):
            return False
    return cond["when"] is None or cond["when"](ctx)


def furnisher(ctx, mapname):
    for cond, fn in reversed(REGISTRY):
        if match(cond, ctx, mapname):
            return fn
    return None


# ---- 長方形の計算 ----
def subtract(rect, holes):
    # rect から holes を除いた残りを長方形に分ける
    x0, z0, x1, z1 = rect
    xs = sorted({x0, x1} | {h[0] for h in holes if x0 < h[0] < x1} | {h[2] for h in holes if x0 < h[2] < x1})
    zs = sorted({z0, z1} | {h[1] for h in holes if z0 < h[1] < z1} | {h[3] for h in holes if z0 < h[3] < z1})

    def covered(cx, cz):
        return any(h[0] <= cx <= h[2] and h[1] <= cz <= h[3] for h in holes)
    rows = []
    for j in range(len(zs) - 1):
        runs, run = [], None
        for i in range(len(xs) - 1):
            if covered((xs[i] + xs[i + 1]) / 2, (zs[j] + zs[j + 1]) / 2):
                run = None
                continue
            if run:
                run[1] = xs[i + 1]
            else:
                run = [xs[i], xs[i + 1]]
                runs.append(run)
        rows.append([(a, b, zs[j], zs[j + 1]) for a, b in runs])
    # 縦に同じ幅のものをつなぐ
    out = []
    open_ = {}
    for row in rows:
        nxt = {}
        for a, b, za, zb in row:
            if (a, b) in open_:
                r = open_.pop((a, b))
                r[3] = zb
                nxt[(a, b)] = r
            else:
                r = [a, za, b, zb]
                nxt[(a, b)] = r
        out.extend(open_.values())
        open_ = nxt
    out.extend(open_.values())
    return [tuple(r) for r in out if r[2] - r[0] > 1e-6 and r[3] - r[1] > 1e-6]


def cut(intervals, a, b):
    out = []
    for p, q in intervals:
        if b <= p or a >= q:
            out.append((p, q))
            continue
        if p < a:
            out.append((p, a))
        if b < q:
            out.append((b, q))
    return out


def merge(intervals):
    out = []
    for p, q in sorted(intervals):
        if out and p <= out[-1][1] + 1e-6:
            out[-1] = (out[-1][0], max(out[-1][1], q))
        else:
            out.append((p, q))
    return out


class Floor:
    def __init__(self, mapname, floor, buildings):
        self.mapname, self.floor = mapname, floor
        self.y, self.next = height(floor)
        self.H = self.next - self.y
        self.ch = ceiling_height(floor)
        self.cor = self.ch - 0.2
        self.buildings = [b for b in buildings if floor in PRESENT[b]]
        rooms, doors, marks = L.floor(floor)
        self.rooms = [r for r in rooms if r.building in self.buildings and r.x1 - r.x0 > 1.0 and r.z1 - r.z0 > 1.0]
        self.doors = doors
        self.marks = marks
        self.ctx = {}

    # ---- 建物の外形 ----
    def outline(self, b):
        return L.BUILDINGS[b]

    def on_outline(self, b, axis, c):
        x0, z0, x1, z1 = self.outline(b)
        return abs(c - (x0 if axis == "x" else z0)) < 1e-6 or abs(c - (x1 if axis == "x" else z1)) < 1e-6

    def outside_free(self, b, axis, c, t):
        # 外形の辺 (axis = c) の外側、位置 t が、この階にある（作らない外形も含めた）ほかの建物の中でないか
        x0, z0, x1, z1 = self.outline(b)
        if axis == "z":
            d = -0.3 if abs(c - z0) < 1e-6 else 0.3
            p = (t, c + d)
        else:
            d = -0.3 if abs(c - x0) < 1e-6 else 0.3
            p = (c + d, t)
        for o in L.BUILDINGS:
            if o == b or self.floor not in PRESENT[o]:
                continue
            ox0, oz0, ox1, oz1 = self.outline(o)
            if ox0 < p[0] < ox1 and oz0 < p[1] < oz1:
                return False
        return True

    def open_air(self, b, axis, c, t):
        # 外形の辺の外が、この階にある（作らない外形も含めた）どの棟の中でもないか。窓を付けてよいか
        x0, z0, x1, z1 = self.outline(b)
        if axis == "z":
            p = (t, c + (-0.3 if abs(c - z0) < 1e-6 else 0.3))
        else:
            p = (c + (-0.3 if abs(c - x0) < 1e-6 else 0.3), t)
        for o, (ox0, oz0, ox1, oz1) in L.BUILDINGS.items():
            if o != b and self.floor in PRESENT[o] and ox0 < p[0] < ox1 and oz0 < p[1] < oz1:
                return False
        return True

    def inner(self, b, rect):
        # 外形に接する辺だけ、外壁の厚さだけ内へ
        x0, z0, x1, z1 = rect
        bx0, bz0, bx1, bz1 = self.outline(b)
        return (x0 + (EXT_T if abs(x0 - bx0) < 1e-6 else 0), z0 + (EXT_T if abs(z0 - bz0) < 1e-6 else 0),
                x1 - (EXT_T if abs(x1 - bx1) < 1e-6 else 0), z1 - (EXT_T if abs(z1 - bz1) < 1e-6 else 0))

    def corridors(self, b):
        rooms = [r.rect for r in self.rooms if r.building == b]
        return subtract(self.outline(b), rooms)

    # ---- 部屋の座標 ----
    def make_ctx(self, r):
        b = r.building
        ix0, iz0, ix1, iz1 = self.inner(b, r.rect)
        # 主な入口: 廊下（どの部屋でもない所）に面した扉
        best = None
        for d in self.doors:
            for edge, (axis, c, lo, hi) in (("z0", ("z", r.z0, r.x0, r.x1)), ("z1", ("z", r.z1, r.x0, r.x1)),
                                            ("x0", ("x", r.x0, r.z0, r.z1)), ("x1", ("x", r.x1, r.z0, r.z1))):
                if (d.side == "h") != (axis == "z"):
                    continue
                if abs((d.z if axis == "z" else d.x) - c) > 1e-6:
                    continue
                t = d.x if axis == "z" else d.z
                if not (lo <= t <= hi):
                    continue
                to_corridor = self.is_corridor(b, axis, c, t, r)
                score = (2 if to_corridor else 1, d.w)
                if best is None or score > best[0]:
                    best = (score, edge, d)
        edge = best[1] if best else "z1"
        if r.name == "階段5":
            edge = "z0"     # 地下には両側に戸がある。上の階と向きを揃える
        if edge == "z1":
            fr = Frame(ix0, iz0, self.y, ("x", 1), ("z", 1)); W, D = ix1 - ix0, iz1 - iz0
        elif edge == "z0":
            fr = Frame(ix1, iz1, self.y, ("x", -1), ("z", -1)); W, D = ix1 - ix0, iz1 - iz0
        elif edge == "x1":
            fr = Frame(ix0, iz1, self.y, ("z", -1), ("x", 1)); W, D = iz1 - iz0, ix1 - ix0
        else:
            fr = Frame(ix1, iz0, self.y, ("z", 1), ("x", -1)); W, D = iz1 - iz0, ix1 - ix0
        ctx = Ctx(r, self.floor, fr, W, D, self.y, self.ch, self.H - 0.2)
        ctx.edge = edge
        # 開口と窓を部屋の座標に直す
        for d in self.doors:
            o = self.local_opening(ctx, r, d)
            if o:
                ctx.openings.append(o)
                if best and d is best[2]:
                    ctx.door = (o.u0, o.u1)
        for (axis, c, lo, hi, kind) in self.window_spans(r):
            ctx.windows.append(self.local_span(ctx, axis, c, lo, hi))
        return ctx

    def local_span(self, ctx, axis, c, lo, hi):
        f = ctx.f
        if axis == "z":
            p, q = self.to_local(f, lo, c), self.to_local(f, hi, c)
        else:
            p, q = self.to_local(f, c, lo), self.to_local(f, c, hi)
        # どの壁か
        if abs(p[1] - q[1]) < 1e-6:
            side = "v0" if abs(p[1]) < 0.5 else "vD"
            return (side, min(p[0], q[0]), max(p[0], q[0]))
        side = "u0" if abs(p[0]) < 0.5 else "uW"
        return (side, min(p[1], q[1]), max(p[1], q[1]))

    def to_local(self, f, x, z):
        # 世界の (x, z) → 部屋の (u, v)
        dx, dz = x - f.ox, z - f.oz
        u = (dx if f.ua[0] == "x" else dz) * f.ua[1]
        v = (dx if f.va[0] == "x" else dz) * f.va[1]
        return (u, v)

    def local_opening(self, ctx, r, d):
        if d.side == "h":
            if abs(d.z - r.z0) > 1e-6 and abs(d.z - r.z1) > 1e-6:
                return None
            if not (r.x0 - 1e-6 <= d.x <= r.x1 + 1e-6):
                return None
            side = self.local_span(ctx, "z", d.z, d.x - d.w / 2, d.x + d.w / 2)
        else:
            if abs(d.x - r.x0) > 1e-6 and abs(d.x - r.x1) > 1e-6:
                return None
            if not (r.z0 - 1e-6 <= d.z <= r.z1 + 1e-6):
                return None
            side = self.local_span(ctx, "x", d.x, d.z - d.w / 2, d.z + d.w / 2)
        return Opening(d, side[0], side[1], side[2])

    def is_corridor(self, b, axis, c, t, r):
        # 部屋 r の辺 (axis = c) の、r でない側が廊下か
        mid = ((r.x0 + r.x1) / 2, (r.z0 + r.z1) / 2)
        if axis == "z":
            p = (t, c + (0.3 if c > mid[1] else -0.3))
        else:
            p = (c + (0.3 if c > mid[0] else -0.3), t)
        x0, z0, x1, z1 = self.outline(b)
        if not (x0 < p[0] < x1 and z0 < p[1] < z1):
            return False
        return not any(o.x0 < p[0] < o.x1 and o.z0 < p[1] < o.z1 for o in self.rooms if o.building == b)

    def window_spans(self, r):
        # 部屋の外壁の辺のうち、窓を付ける所
        if r.special in ("ev",):
            return []
        b = r.building
        bx0, bz0, bx1, bz1 = self.outline(b)
        out = []
        edges = (("z", r.z0, r.x0, r.x1, "z0"), ("z", r.z1, r.x0, r.x1, "z1"), ("x", r.x0, r.z0, r.z1, "x0"), ("x", r.x1, r.z0, r.z1, "x1"))
        for axis, c, lo, hi, name in edges:
            if not self.on_outline(b, axis, c):
                continue
            outline_name = ("z0" if abs(c - bz0) < 1e-6 else "z1") if axis == "z" else ("x0" if abs(c - bx0) < 1e-6 else "x1")
            if self.floor == "B1F" and not any(db == b and de == outline_name and dlo <= (lo + hi) / 2 <= dhi for db, de, dlo, dhi in DRY):
                continue
            lo_i = max(lo, bx0 + EXT_T if axis == "z" else bz0 + EXT_T)
            hi_i = min(hi, bx1 - EXT_T if axis == "z" else bz1 - EXT_T)
            n = max(1, round((hi - lo) / 6.0))
            step = (hi - lo) / n
            for k in range(n):
                a, bb = lo + k * step + 0.54, lo + (k + 1) * step - 0.54
                a, bb = max(a, lo_i + 0.34), min(bb, hi_i - 0.34)
                if bb - a < 0.8 or not self.open_air(b, axis, c, (a + bb) / 2):
                    continue
                # 扉がある所はあけない
                if any(((d.side == "h") == (axis == "z")) and abs((d.z if axis == "z" else d.x) - c) < 1e-6
                       and (d.x if axis == "z" else d.z) + d.w / 2 > a and (d.x if axis == "z" else d.z) - d.w / 2 < bb for d in self.doors):
                    continue
                out.append((axis, c, a, bb, name))
        return out

    # ================= 組み立て =================
    def build(self, furnish=True):
        # 乱数は部屋ごとに決まった種から。ほかの部屋を書き換えても変わらない
        for r in self.rooms:
            ctx = self.make_ctx(r)
            self.ctx[id(r)] = ctx
            fn = furnisher(ctx, self.mapname) if furnish else None
            if fn:
                rnd.seed(f"{self.floor} {r.x0} {r.z0}")
                start = len(solids)
                fn(ctx)
                solids[start:] = [o for o in solids[start:] if not self.floating(o)]
                STATS.append((self.mapname, self.floor, r, fn.__module__.split(".")[-1] + "." + fn.__name__, start, len(solids)))
        rnd.seed(f"{self.mapname} {self.floor}")
        for b in self.buildings:
            self.slab(b)
            self.walls(b)
            start = len(solids)
            for rect in self.corridors(b):
                self.corridor(b, rect)
            if b == "LINK":
                # 中央廊下は 2 つの地図にある。同じ傷み方になるように、種を揃えて作り直す
                state = rnd.getstate()
                del solids[start:]
                rnd.seed(f"LINK {self.floor}")
                for rect in self.corridors(b):
                    self.corridor(b, rect)
                rnd.setstate(state)
        for r in self.rooms:
            ctx = self.ctx[id(r)]
            if r.special == "stairs":
                self.stair(ctx)
            elif r.special == "ev":
                self.ev(ctx)
            else:
                self.interior(ctx)
        self.door_leaves()

    # ---- 床版 ----
    def stair_holes(self, b):
        # 下の階から階段が上がってくる所は、床版をあける（踊り場への入口の帯は残す）
        holes = []
        i = L.FLOORS.index(self.floor)
        if i == 0:
            return holes
        below = L.floor(L.FLOORS[i - 1])[0]
        for r in self.rooms:
            if r.special == "stairs" and r.building == b and any(o.special == "stairs" and o.name == r.name for o in below):
                ctx = self.ctx[id(r)]
                f = ctx.f
                a, c = f.xz(0, 0), f.xz(ctx.W, ctx.D - 1.2)
                holes.append((min(a[0], c[0]), min(a[1], c[1]), max(a[0], c[0]), max(a[1], c[1])))
        return holes

    def slab(self, b):
        y = self.y
        for x0, z0, x1, z1 in subtract(self.outline(b), self.stair_holes(b)):
            box("ho_slab", (x0, x1), (y - 0.2, y - TILE), (z0, z1))
        # この地図に上の階がなければ、天井の床版で閉じる
        i = L.FLOORS.index(self.floor)
        up = L.FLOORS[i + 1] if i + 1 < len(L.FLOORS) else None
        if up is None or up not in PRESENT[b] or up not in BUILT.get(self.mapname, {}).get("floors", []):
            # つなぎ目の階段は、上の階へ続く
            holes = [rect for f, o, _, rects in seams.STUBS[self.mapname] if f == up and o == b for rect in rects]
            for x0, z0, x1, z1 in subtract(self.outline(b), holes):
                box("ho_slab", (x0, x1), (self.next - 0.2, self.next), (z0, z1))

    # ---- 壁 ----
    def lines(self, b):
        # 外形でない、部屋の辺の線
        out = {}
        bx0, bz0, bx1, bz1 = self.outline(b)
        for r in self.rooms:
            if r.building != b:
                continue
            for axis, c, lo, hi in (("z", r.z0, r.x0, r.x1), ("z", r.z1, r.x0, r.x1), ("x", r.x0, r.z0, r.z1), ("x", r.x1, r.z0, r.z1)):
                if self.on_outline(b, axis, c):
                    continue
                # 外壁の内側の面で止める
                lo = max(lo, (bx0 if axis == "z" else bz0) + EXT_T)
                hi = min(hi, (bx1 if axis == "z" else bz1) - EXT_T)
                out.setdefault((axis, round(c, 4)), []).append((lo, hi))
        return {k: merge(v) for k, v in out.items()}

    def blocked(self, b, axis, c, t):
        # 外壁の扉の先が、この地図で作らない棟なら、つなぎ目でないかぎり、扉は閉じたまま（壁を切らない）
        x0, z0, x1, z1 = self.outline(b)
        if axis == "z":
            p = (t, c + (-0.3 if abs(c - z0) < 1e-6 else 0.3))
        else:
            p = (c + (-0.3 if abs(c - x0) < 1e-6 else 0.3), t)
        for o, (ox0, oz0, ox1, oz1) in L.BUILDINGS.items():
            if o != b and o not in self.buildings and not seams.joined(self.mapname, o, self.floor) and ox0 < p[0] < ox1 and oz0 < p[1] < oz1:
                return True
        return False

    def cuts(self, axis, c, intervals, exterior=None):
        # 扉の開口を切る。開口の上は (始まり, 終わり, 開口の高さ) で返す
        tops = []
        for d in self.doors:
            if (d.side == "h") != (axis == "z") or abs((d.z if axis == "z" else d.x) - c) > 1e-6:
                continue
            t = d.x if axis == "z" else d.z
            if exterior and self.blocked(exterior, axis, c, t):
                continue
            if exterior == "CEN" and c == 0 and d.w > 5:
                continue        # 病棟の通り抜けの幅。診療棟の側は廊下の幅だけあける
            a, bb = t - d.w / 2, t + d.w / 2
            if not any(p - 1e-6 <= t <= q + 1e-6 for p, q in intervals):
                continue
            intervals = cut(intervals, a, bb)
            tops.append((a, bb, self.cor if d.w >= 2.4 else 2.1))
        return intervals, tops

    def wall_box(self, axis, c, a, bb, y0, y1, offset, low=True):
        # 線 axis = c に沿って a〜bb。offset は (法線方向の下限, 上限)
        if axis == "z":
            wall((a, bb), (c + offset[0], c + offset[1]), y0, y1, low, floor=self.y)
        else:
            wall((c + offset[0], c + offset[1]), (a, bb), y0, y1, low, floor=self.y)

    def walls(self, b):
        y, top = self.y, self.next - 0.2
        for (axis, c), intervals in self.lines(b).items():
            ivs, tops = self.cuts(axis, c, intervals)
            # 部屋が頼んだ間仕切りの開口（ctx.holes）: 下は腰壁、上は垂れ壁
            for ha, hb, y0, y1 in self.holes(axis, c):
                if any(a - 1e-6 <= ha and hb <= bb + 1e-6 for a, bb in ivs):
                    ivs = cut(ivs, ha, hb)
                    self.wall_box(axis, c, ha, hb, y, y + y0, (-PART, PART))
                    self.wall_box(axis, c, ha, hb, y + y1, top, (-PART, PART), low=y1 < 1.2)
            for a, bb in ivs:
                self.wall_box(axis, c, a, bb, y, top, (-PART, PART))
            for a, bb, h in tops:
                self.wall_box(axis, c, a, bb, y + h, top, (-PART, PART), low=False)
                self.frame_door(axis, c, a, bb, h, (-PART, PART))
        # 外壁
        x0, z0, x1, z1 = self.outline(b)
        for axis, c, lo, hi, inward in (("z", z0, x0, x1, 1), ("z", z1, x0, x1, -1), ("x", x0, z0, z1, 1), ("x", x1, z0, z1, -1)):
            off = (0, EXT_T) if inward > 0 else (-EXT_T, 0)
            skin = (-0.05, 0) if inward > 0 else (0, 0.05)
            ivs, tops = self.cuts(axis, c, [(lo, hi)], b)
            wins = [(a, bb) for r in self.rooms if r.building == b for (ax, cc, a, bb, _) in self.window_spans(r) if ax == axis and abs(cc - c) < 1e-6]
            wins += [(a, bb) for (ax, cc, a, bb) in self.corridor_windows(b) if ax == axis and abs(cc - c) < 1e-6]
            sill, head = (1.6, 2.6) if self.floor == "B1F" else (SILL, HEAD)
            for a, bb in ivs:
                pieces = [(a, bb)]
                for wa, wb in wins:
                    pieces = cut(pieces, wa, wb)
                for p, q in pieces:
                    self.wall_box(axis, c, p, q, y, top, off)
                for wa, wb in wins:
                    if a - 1e-6 <= wa and wb <= bb + 1e-6:
                        self.wall_box(axis, c, wa, wb, y, y + sill, off)
                        self.wall_box(axis, c, wa, wb, y + head, top, off, low=False)
            for a, bb, h in tops:
                self.wall_box(axis, c, a, bb, y + h, top, off, low=False)
                self.frame_door(axis, c, a, bb, h, off)
                # 戸口の床。壁の厚さの分
                if axis == "z":
                    box("ho_ptile", (a, bb), (y - TILE, y), (c + off[0], c + off[1]))
                else:
                    box("ho_ptile", (c + off[0], c + off[1]), (y - TILE, y), (a, bb))
            # 外の皮（外装）。この階の床版の下から上の床版まで
            free = [(p, q) for p, q in [(lo, hi)]]
            for wa, wb in wins:
                free = cut(free, wa, wb)
            for a, bb, h in tops:
                free = cut(free, a, bb)
            for p, q in free:
                if self.outside_free(b, axis, c, (p + q) / 2):
                    self.skin(axis, c, p, q, y - 0.2, self.next - 0.2, skin)
            for wa, wb in wins:
                if self.outside_free(b, axis, c, (wa + wb) / 2):
                    self.skin(axis, c, wa, wb, y - 0.2, y + sill, skin)
                    self.skin(axis, c, wa, wb, y + head, self.next - 0.2, skin)
            for a, bb, h in tops:
                if self.outside_free(b, axis, c, (a + bb) / 2):
                    self.skin(axis, c, a, bb, y + h, self.next - 0.2, skin)
        # 外壁側の柱（病棟の南北、6 m ごと）
        if b == "WARD":
            for x in range(6, 78, 6):
                for z, s in ((z0, 1), (z1, -1)):
                    zz = (z, z + 0.6) if s > 0 else (z - 0.6, z)
                    wall((x - 0.3, x + 0.3), zz, y, top, floor=y)

    def holes(self, axis, c):
        # ctx.holes の (壁, u0, u1, 下, 上) を、世界の線 axis = c の上の (始まり, 終わり, 下, 上) に直す
        out = []
        for ctx in self.ctx.values():
            for wall, u0, u1, y0, y1 in ctx.holes:
                if wall in ("v0", "vD"):
                    v = 0 if wall == "v0" else ctx.D
                    p, q = ctx.f.xz(u0, v), ctx.f.xz(u1, v)
                else:
                    u = 0 if wall == "u0" else ctx.W
                    p, q = ctx.f.xz(u, u0), ctx.f.xz(u, u1)
                k = 1 if axis == "z" else 0
                if abs(p[k] - c) < 1e-6 and abs(q[k] - c) < 1e-6:
                    a, bb = sorted((p[1 - k], q[1 - k]))
                    out.append((a, bb, y0, y1))
        return out

    def skin(self, axis, c, a, bb, y0, y1, off):
        if axis == "z":
            box("ho_facade", (a, bb), (y0, y1), (c + off[0], c + off[1]))
        else:
            box("ho_facade", (c + off[0], c + off[1]), (y0, y1), (a, bb))

    def frame_door(self, axis, c, a, bb, h, off):
        # 入口の木枠（幅 2.4 未満の開口だけ）
        if bb - a >= 2.4:
            return
        t = (off[0] - 0.02, off[1] + 0.02)
        y = self.y
        if axis == "z":
            box("ho_wood", (a - 0.05, a), (y, y + h), (c + t[0], c + t[1]))
            box("ho_wood", (bb, bb + 0.05), (y, y + h), (c + t[0], c + t[1]))
            box("ho_wood", (a - 0.05, bb + 0.05), (y + h, y + h + 0.06), (c + t[0], c + t[1]))
        else:
            box("ho_wood", (c + t[0], c + t[1]), (y, y + h), (a - 0.05, a))
            box("ho_wood", (c + t[0], c + t[1]), (y, y + h), (bb, bb + 0.05))
            box("ho_wood", (c + t[0], c + t[1]), (y + h, y + h + 0.06), (a - 0.05, bb + 0.05))

    def corridor_windows(self, b):
        # 廊下が外壁に当たる所の窓（扉のない所）
        out = []
        if self.floor == "B1F":
            return out
        bx0, bz0, bx1, bz1 = self.outline(b)
        for x0, z0, x1, z1 in self.corridors(b):
            for axis, c, lo, hi in (("x", x0, z0, z1), ("x", x1, z0, z1), ("z", z0, x0, x1), ("z", z1, x0, x1)):
                if not self.on_outline(b, axis, c) or hi - lo < 1.6:
                    continue
                lo2 = max(lo, (bz0 if axis == "x" else bx0) + EXT_T) + 0.3
                hi2 = min(hi, (bz1 if axis == "x" else bx1) - EXT_T) - 0.3
                if hi2 - lo2 < 1.0 or not self.open_air(b, axis, c, (lo2 + hi2) / 2):
                    continue
                if any(((d.side == "h") == (axis == "z")) and abs((d.z if axis == "z" else d.x) - c) < 1e-6
                       and lo <= (d.x if axis == "z" else d.z) <= hi for d in self.doors):
                    continue
                if hi2 - lo2 > 4.0:
                    m = (lo2 + hi2) / 2
                    lo2, hi2 = m - 2.0, m + 2.0
                out.append((axis, c, lo2, hi2))
        return out

    # ---- 窓 ----
    def window(self, axis, c, a, bb, inward, closed, curtains=False, radiators=True):
        # 外壁の窓。外の面から内へ、Frame（u は壁に沿う、v は内向き）で作る
        if axis == "z":
            f = Frame(a, c, self.y, ("x", 1), ("z", inward)) if inward > 0 else Frame(bb, c, self.y, ("x", -1), ("z", -1))
        else:
            f = Frame(c, bb, self.y, ("z", -1), ("x", 1)) if inward > 0 else Frame(c, a, self.y, ("z", 1), ("x", -1))
        w = bb - a
        b1 = self.floor == "B1F"
        sill, head, transom = (1.6, 2.6, 2.6) if b1 else (SILL, HEAD, TRANSOM)
        f.box("ho_wood" if not b1 else "ho_slab", (-0.02, w + 0.02), (sill, sill + 0.03), (0.05, EXT_T + 0.06))
        fz = (0.06, 0.14)
        f.box("ho_steel_sash", (0, w), (sill + 0.03, sill + 0.08), fz)
        f.box("ho_steel_sash", (0, w), (head - 0.05, head), fz)
        if not b1:
            f.box("ho_steel_sash", (0, w), (transom - 0.025, transom + 0.025), fz)
        for u in (0, w - 0.05):
            f.box("ho_steel_sash", (u, u + 0.05), (sill, head), fz)
        mid = w / 2
        if w > 2.0:
            f.box("ho_steel_sash", (mid - 0.04, mid + 0.04), (sill, head), fz)
            pairs = ((0.05, mid - 0.04), (mid + 0.04, w - 0.05))
        else:
            pairs = ((0.05, w - 0.05),)
        low = transom - 0.025 if not b1 else head - 0.05
        for pa, pb in pairs:
            # 引き違いの 2 枚の障子。框は 2 本のレールの奥行きをまとめて 1 本にする（面を減らす）
            zz = (0.07, 0.14)
            gone = not closed and rnd.random() < 0.25     # 片方の障子が外れて無い
            f.box("ho_steel_sash", (pa, pb), (sill + 0.08, sill + 0.11), zz)
            f.box("ho_steel_sash", (pa, pb), (low - 0.03, low), zz)
            mid = (pa + pb) / 2
            for u in (pa, mid - 0.0175, pb - 0.035) if not gone else (pa, pb - 0.035):
                f.box("ho_steel_sash", (u, u + 0.035), (sill + 0.11, low - 0.03), zz)
            if closed:
                # 閉じた部屋は、汚れたガラスが残っていて中が見えない
                f.box("ho_glass", (pa + 0.035, pb - 0.035), (sill + 0.11, low - 0.03), (0.102, 0.108))
            elif rnd.random() < 0.4:
                gu = pa + 0.035 if rnd.random() < 0.5 else pb - 0.035
                f.tilted("ho_glass", (gu, sill + 0.15, 0.105), (0.16, 0.16, 0.004), (0, 0, 45))
        if not b1:
            f.box("ho_steel_sash", (w / 2 - 0.015, w / 2 + 0.015), (transom, head - 0.05), fz)
            if closed:
                f.box("ho_glass", (0.05, w - 0.05), (transom + 0.03, head - 0.05), (0.09, 0.095))
        # 外の水切り
        f.box("ho_facade", (-0.1, w + 0.1), (sill - 0.06, sill), (-0.12, 0))
        if radiators and not closed and not b1:
            radiator(f, w / 2, EXT_T + 0.08, 10)
        if curtains:
            from .lib import curtain
            top = head + 0.12
            f.box("ho_steel_white", (-0.1, w + 0.1), (top - 0.02, top), (EXT_T + 0.08, EXT_T + 0.1))
            curtain(f, top, "u", EXT_T + 0.14, (-0.05, 0.3), 1.95, 0.05, 0.25, angle=60)
            curtain(f, top, "u", EXT_T + 0.14, (w - 0.45, w + 0.05), 1.95, 0.06, 0.2, angle=50)
        return f

    # ---- 部屋の中 ----
    def interior(self, ctx):
        r = ctx.room
        f = ctx.f
        b = r.building
        y = self.y
        # 窓は部屋が開いていなくても作る（外から見える）
        for (axis, c, a, bb, edge) in self.window_spans(r):
            x0, z0, x1, z1 = self.outline(b)
            inward = 1 if abs(c - (z0 if axis == "z" else x0)) < 1e-6 else -1
            self.window(axis, c, a, bb, inward, closed=not ctx.open, curtains=ctx.window_curtains and ctx.open,
                        radiators=ctx.radiators)
        # 床と、壁の芯までの仕上げ。開口の床をひと続きにする
        fx0, fz0, fx1, fz1 = self.finish_rect(b, r.rect)
        box(ctx.floor_material, (fx0, fx1), (y - TILE, y), (fz0, fz1))
        if ctx.sign and ctx.door and f"ho_sign_{r.number}" in MATERIALS:
            # 廊下に突き出す室名札
            u = ctx.door[0] - 0.2
            top = self.cor
            f.tilted(f"ho_sign_{r.number}", (u, top - 0.25, ctx.D + PART + 0.16), (0.02, 0.22, 0.26))
            f.box("ho_stainless", (u - 0.01, u + 0.01), (top - 0.12, top), (ctx.D + PART + 0.1, ctx.D + PART + 0.12))
        if not ctx.open:
            # 入れない部屋は詰める（空洞に窓の隙間から光が入ると、扉枠などに漏れる）
            bx0, bz0, bx1, bz1 = self.outline(b)
            x0, z0, x1, z1 = r.rect
            def ins(c, o):
                return 0.45 if abs(c - o) < 1e-6 else PART + 0.01
            box("ho_slab", (x0 + ins(x0, bx0), x1 - ins(x1, bx1)), (y + 0.01, y + ctx.slab - 0.01), (z0 + ins(z0, bz0), z1 - ins(z1, bz1)))
            return
        top = ctx.ch if ctx.ceiling != "none" else ctx.slab
        # 面する空間は外壁の外面まで（窓のサッシは外壁の厚さの中にある）
        area(ctx.name or r.special or "room", (r.x0, r.x1), (y, y + top), (r.z0, r.z1))
        if ctx.ceiling == "boards":
            ceiling_boards(f, (0, ctx.W), (0, ctx.D), ctx.ch, ctx.wet, ctx.hole)
            if ctx.hole:
                ceiling_hole(f, ctx.hole, ctx.ch, ctx.slab)
            if ctx.fixtures:
                self.room_fixtures(ctx)
        if not ctx.windows or self.floor == "B1F" or b == "CEN":
            self.room_lamps(ctx, top)
        if ctx.lining:
            self.lining(ctx)
        # 巾木（壁の面に。開口はあける）
        if ctx.floor_material == "ho_ptile":
            W, D, t = ctx.W, ctx.D, 0.012
            bx0, bz0, bx1, bz1 = self.outline(b)

            def inset(u, v):
                # 外壁の内面なら 0、間仕切りの芯なら PART
                x, z = f.xz(u, v)
                return 0.0 if min(abs(x - bx0), abs(x - bx1), abs(z - bz0), abs(z - bz1)) < EXT_T + 1e-3 else PART
            e0, eD, eu0, euW = inset(W / 2, 0), inset(W / 2, D), inset(0, D / 2), inset(W, D / 2)
            sides = {"v0": [(eu0, W - euW)], "vD": [(eu0, W - euW)], "u0": [(e0, D - eD)], "uW": [(e0, D - eD)]}
            for o in ctx.openings:
                sides[o.wall] = cut(sides[o.wall], o.u0, o.u1)
            for side, ivs in sides.items():
                for p, q in ivs:
                    if q - p < 0.05:
                        continue
                    if side == "v0":
                        f.box("ho_baseboard", (p, q), (0, 0.1), (e0, e0 + t))
                    elif side == "vD":
                        f.box("ho_baseboard", (p, q), (0, 0.1), (D - eD - t, D - eD))
                    elif side == "u0":
                        f.box("ho_baseboard", (eu0, eu0 + t), (0, 0.1), (p, q))
                    else:
                        f.box("ho_baseboard", (W - euW - t, W - euW), (0, 0.1), (p, q))

    def room_fixtures(self, ctx):
        f = ctx.f
        nu = max(1, round(ctx.W / 3.0))
        nv = max(1, round(ctx.D / 2.8))
        for i in range(nu):
            for j in range(nv):
                cu = ctx.W * (i + 0.5) / nu
                cv = ctx.D * (j + 0.5) / nv
                if ctx.hole and ctx.hole[0] - 0.7 < cu < ctx.hole[1] + 0.7 and ctx.hole[2] - 0.2 < cv < ctx.hole[3] + 0.2:
                    continue
                fixture(f, cu, cv, ctx.ch, fallen=rnd.random() < 0.08)

    def room_lamps(self, ctx, top):
        # 日のほとんど入らない部屋は、6 m ごとに 1 本だけ点いている。作り込んだ部屋に灯があれば足さない
        r, y = ctx.room, self.y
        if any(s["type"] == "lamp" and r.x0 < s["center"][0] < r.x1 and r.z0 < s["center"][2] < r.z1 and y < s["center"][1] < y + ctx.slab for s in solids):
            return
        n = max(1, round(ctx.W / 6.0))
        for i in range(n):
            # 器具の列の間に置く
            lamp(ctx.f, ctx.W * (i + 0.5) / n, top - 0.1, ctx.D / 2 + 0.4)

    def lining(self, ctx):
        # 水回りの腰の白タイル（壁の手前に 1 cm）。開口はあける
        f = ctx.f
        h = 1.5
        walls = {"v0": [(0, ctx.W)], "vD": [(0, ctx.W)], "u0": [(0, ctx.D)], "uW": [(0, ctx.D)]}
        for o in ctx.openings:
            walls[o.wall] = cut(walls[o.wall], o.u0, o.u1)
        for side, ivs in walls.items():
            for p, q in ivs:
                if q - p < 0.05:
                    continue
                if side == "v0":
                    f.box("ho_tile_white", (p, q), (0, h), (0, 0.01))
                elif side == "vD":
                    f.box("ho_tile_white", (p, q), (0, h), (ctx.D - 0.01, ctx.D))
                elif side == "u0":
                    f.box("ho_tile_white", (0, 0.01), (0, h), (p, q))
                else:
                    f.box("ho_tile_white", (ctx.W - 0.01, ctx.W), (0, h), (p, q))

    def finish_rect(self, b, rect):
        x0, z0, x1, z1 = rect
        bx0, bz0, bx1, bz1 = self.outline(b)
        return (x0 + (EXT_T if abs(x0 - bx0) < 1e-6 else 0), z0 + (EXT_T if abs(z0 - bz0) < 1e-6 else 0),
                x1 - (EXT_T if abs(x1 - bx1) < 1e-6 else 0), z1 - (EXT_T if abs(z1 - bz1) < 1e-6 else 0))

    # ---- 廊下 ----
    def corridor(self, b, rect):
        y = self.y
        x0, z0, x1, z1 = self.finish_rect(b, rect)
        box("ho_ptile", (x0, x1), (y - TILE, y), (z0, z1))
        # 面する空間は壁の芯まで（壁の中にある閉じた戸の面も入れる）
        area(f"{self.floor} 廊下", (rect[0], rect[2]), (y, y + self.cor), (rect[1], rect[3]))
        ceiling_boards(Frame(0, 0, y), (x0, x1), (z0, z1), self.cor, 0.05)
        # 蛍光灯を 6 m ごとに 1 列
        f = Frame(0, 0, y)
        if x1 - x0 >= z1 - z0:
            for k in range(int((x1 - x0) / 6.0)):
                fixture(f, x0 + 3.0 + 6.0 * k, (z0 + z1) / 2, self.cor, fallen=rnd.random() < 0.06, along="u", lit=k % 2 == 0)
        else:
            for k in range(int((z1 - z0) / 6.0)):
                fixture(f, (x0 + x1) / 2, z0 + 3.0 + 6.0 * k, self.cor, fallen=rnd.random() < 0.06, along="v", lit=k % 2 == 0 or b == "CEN")
        # 廊下の端の窓
        for (axis, c, a, bb) in self.corridor_windows(b):
            if (axis == "x" and x0 - EXT_T - 1e-6 <= c <= x1 + EXT_T + 1e-6 and z0 - 1e-6 <= a and bb <= z1 + 1e-6) or \
               (axis == "z" and z0 - EXT_T - 1e-6 <= c <= z1 + EXT_T + 1e-6 and x0 - 1e-6 <= a and bb <= x1 + 1e-6):
                bx0, bz0, bx1, bz1 = self.outline(b)
                inward = 1 if abs(c - (bz0 if axis == "z" else bx0)) < 1e-6 else -1
                self.window(axis, c, a, bb, inward, closed=False, radiators=False)

    # ---- 階段 ----
    def stair(self, ctx):
        # 折り返し階段。入口（v = D）の帯から、u の小さい列を奥へ上がり、踊り場で折り返して、u の大きい列を手前へ上がる
        f, W, D = ctx.f, ctx.W, ctx.D
        r = ctx.room
        y = self.y
        i = L.FLOORS.index(self.floor)
        up = L.FLOORS[i + 1] if i + 1 < len(L.FLOORS) else None
        goes_up = up is not None and any(o.special == "stairs" and o.name == r.name for o in L.floor(up)[0])
        arrive = 1.2
        fx0, fz0, fx1, fz1 = self.finish_rect(r.building, r.rect)
        # 床: 入口の帯だけ（下から上がってくるなら）。最下階は全面
        i0 = L.FLOORS.index(self.floor)
        from_below = i0 > 0 and any(o.special == "stairs" and o.name == r.name for o in L.floor(L.FLOORS[i0 - 1])[0])
        if from_below:
            f.box("ho_slab", (0, W), (-TILE, 0), (D - arrive, D))
        else:
            box("ho_slab", (fx0, fx1), (y - TILE, y), (fz0, fz1))
            if self.floor == "B1F":
                lamp(f, W / 2, ctx.slab - 0.1, D - arrive / 2)
        top = self.H if goes_up else ctx.slab
        f.area(ctx.name, (0, W), (0, top), (0, D))
        if not goes_up:
            return
        H = self.H
        n = max(2, math.ceil((H / 2) / 0.18))
        rise = (H / 2) / n
        run = min(0.28, (D - arrive - 1.3) / n)
        v_land = D - arrive - n * run
        lane = (W - 0.12) / 2
        # 奥にも戸があれば、踊り場の下をくぐれるように薄く作る
        under = any(o.wall == "v0" for o in ctx.openings)
        thick, land = (0.3, 0.15) if under else (0.45, 0.2)
        A = (0.0, lane)
        B = (W - lane, W)
        for k in range(n):
            # 上り 1: 列 A、v を減らす向きに上がる
            t = (k + 1) * rise
            va = D - arrive - (k + 1) * run
            f.box("ho_slab", A, (max(-0.0, t - 0.45), t), (va, va + run))
            # 上り 2: 列 B、踊り場から v を増やす向きに上がる
            t2 = H / 2 + (k + 1) * rise
            vb = v_land + k * run
            f.box("ho_slab", B, (t2 - thick, t2), (vb, vb + run))
        # 踊り場
        f.box("ho_slab", (0, W), (H / 2 - land, H / 2), (0, v_land))
        # 列の間の壁と手すり
        f.box("ho_wall_up", (lane, W - lane), (0, H), (v_land, D - arrive))
        for u, (y0, y1) in ((lane - 0.04, (0.85, H / 2 + 0.85)), (W - lane + 0.04, (H + 0.85, H / 2 + 0.85))):
            f.cyl("ho_wood", (u, y0, D - arrive), (u, y1, v_land), 0.02, 6)
        f.area(ctx.name + " 踊り場", (0, W), (H / 2, H / 2 + 2.4), (0, v_land))
        # 踊り場の奥の壁の蛍光灯
        lamp(f, W / 2, H / 2 + 2.3, EXT_T + 0.14)

    # ---- EV ----
    def ev(self, ctx):
        # 乗り場の床と、昇降路の前の壁と扉。昇降路の中は作らない
        f, W, D = ctx.f, ctx.W, ctx.D
        hall = 1.4 if ctx.room.building == "WARD" else 1.6
        f.box("ho_ptile", (0, W), (-TILE, 0), (D - hall, D + PART))
        f.area(ctx.name, (0, W), (0, self.cor), (D - hall, D))
        ceiling_boards(f, (0, W), (D - hall, D), self.cor, 0.1)
        lamp(f, W / 2, self.cor - 0.1, D - hall / 2)
        cars = getattr(ctx.room, "cars", 1)
        f.wall((0, W), (D - hall - 0.2, D - hall), 0, ctx.slab)
        f.box("ho_slab", (0, W), (-0.2, ctx.slab), (0, D - hall - 0.2))
        w = W / cars
        for k in range(cars):
            cu = w * (k + 0.5)
            f.box("ho_steel_sash", (cu - 0.55, cu + 0.55), (0, 2.1), (D - hall, D - hall + 0.02))
            f.box("ho_steel_sash", (cu - 0.01, cu + 0.01), (0, 2.1), (D - hall + 0.02, D - hall + 0.025))
            f.box("ho_stainless", (cu - 0.7, cu + 0.7), (2.1, 2.18), (D - hall, D - hall + 0.03))
            f.box("ho_stainless", (cu + 0.65, cu + 0.75), (1.0, 1.25), (D - hall, D - hall + 0.02))

    # ---- 扉の戸 ----
    def floating(self, o):
        # 壁から剥がれたペンキのうち、戸口にかかって宙に浮くもの
        if o["material"] != "ho_wall_up" or not o.get("rotate") or "min" not in o:
            return False
        x, y, z = ((a + b) / 2 for a, b in zip(o["min"], o["max"]))
        reach = max(b - a for a, b in zip(o["min"], o["max"])) / 2
        for d in self.doors:
            along, across = (x - d.x, z - d.z) if d.side == "h" else (z - d.z, x - d.x)
            if abs(across) < 0.3 and abs(along) < d.w / 2 + reach and y - self.y < (2.1 if d.w < 2.4 else self.cor) + reach:
                return True
        return False

    def door_leaves(self):
        for d in self.doors:
            if d.w >= 2.4:
                continue
            owners, stairs = [], False
            for r in self.rooms:
                ctx = self.ctx.get(id(r))
                if ctx and r.special == "stairs":
                    stairs = stairs or any(o.door is d for o in ctx.openings)
                if not ctx or r.special in ("stairs", "ev", "pass"):
                    continue
                for o in ctx.openings:
                    if o.door is d:
                        owners.append(ctx)
            if not owners:
                continue
            ctx = owners[0]
            opened = all(c.open for c in owners)
            # 階段への戸は、つかえないように開けておく
            state = ctx.door_state or (("open" if stairs else "half") if opened else "closed")
            if not opened:
                state = "closed"
            self.leaf(d, ctx, state)

    def leaf(self, d, ctx, state):
        y = self.y
        h = 2.06
        sliding = ctx.kind == "ward"
        if state == "gone":
            return
        if d.side == "h":
            a, bb, c = d.x - d.w / 2, d.x + d.w / 2, d.z
        else:
            a, bb, c = d.z - d.w / 2, d.z + d.w / 2, d.x
        f = Frame(a, c, y, ("x", 1), ("z", 1)) if d.side == "h" else Frame(c, a, y, ("z", 1), ("x", 1))
        w = bb - a
        material = "ho_door" if ctx.kind in ("ward", "staff", "med", "hall", "iso") else "ho_steel_sash"
        if state == "closed":
            # 開口の高さいっぱいに閉じる（上に隙間があると光の筋が出る）
            f.box(material, (0, w), (0, 2.1 if w < 2.4 else self.cor), (-0.02, 0.02))
            f.box("ho_stainless", (w - 0.12, w - 0.08), (0.9, 1.05), (-0.05, 0.05))
            return
        if sliding:
            # 引き戸は廊下側を滑る
            side = PART + 0.05
            s = 1 if self.corridor_side(d, ctx) > 0 else -1
            if state == "open":
                f.box(material, (w - 0.05, 2 * w - 0.05), (0, h), (s * side - 0.02, s * side + 0.02))
            elif state == "half":
                f.box(material, (w * 0.5, w * 1.5), (0, h), (s * side - 0.02, s * side + 0.02))
            else:
                f.tilted(material, (w * 1.1, h / 2 - 0.02, s * (side + 0.04)), (w, h, 0.04), (0, 0, -2))
            return
        # 開き戸は部屋の内へ開く
        s = -self.corridor_side(d, ctx)
        ang = {"open": 80, "half": 35, "off": 70}[state]
        a_ = math.radians(ang)
        f.tilted(material, (w / 2 * math.cos(a_), h / 2, s * (w / 2 * math.sin(a_) + 0.02)), (w - 0.02, h, 0.035), (0, -s * ang, 0))

    def corridor_side(self, d, ctx):
        # 扉の線から見て、部屋の外（廊下）が + 側なら +1
        r = ctx.room
        if d.side == "h":
            return 1 if d.z >= (r.z0 + r.z1) / 2 else -1
        return 1 if d.x >= (r.x0 + r.x1) / 2 else -1


BUILT = {}
STATS = []      # (地図, 階, 部屋, 作り方, 立体の始まり, 終わり)。面の数を部屋ごとに数える
with open(os.path.join(os.path.dirname(__file__), "../../textures/materials.json")) as _f:
    MATERIALS = set(json.load(_f))      # 地図の名前 → {"floors": [...], "buildings": [...]}
