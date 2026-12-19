# HOSPITAL のマップを組み立てる共通の部品
# 立体は solids に貯める。部屋の中は Frame（部屋の座標）で書く
import math
import random

solids = []
areas = []
rnd = random.Random(1965)

EXT_T = 0.2         # 外壁の厚さ
PART = 0.06         # 間仕切りの厚さの半分
WALL_LOW = 1.2      # 腰壁（緑）の高さ
BOARD = 0.91        # 天井板の目地の間隔（ho_ceiling の 1.82 m の半分）
GLOW = [3.0, 3.6, 3.2]    # 点いている蛍光灯の明るさ。古い管の、少し緑がかった白
TILE = 0.004        # P タイルの厚さ。床版の上面は床の高さ - TILE


def reset(seed):
    solids.clear()
    areas.clear()
    rnd.seed(seed)


def r(v):
    return round(v, 4)


# ---- 世界の座標で置く ----
def box(material, x, y, z, rotate=None):
    x, y, z = sorted(x), sorted(y), sorted(z)
    if min(x[1] - x[0], y[1] - y[0], z[1] - z[0]) < 1e-4:
        return
    solid = {"type": "box", "material": material, "min": [r(x[0]), r(y[0]), r(z[0])], "max": [r(x[1]), r(y[1]), r(z[1])]}
    if rotate and any(abs(a) > 1e-6 for a in rotate):
        solid["rotate"] = [r(a) for a in rotate]
    solids.append(solid)


def tilted(material, center, size, rotate):
    cx, cy, cz = center
    sx, sy, sz = size
    box(material, (cx - sx / 2, cx + sx / 2), (cy - sy / 2, cy + sy / 2), (cz - sz / 2, cz + sz / 2), rotate)


def cylinder(material, start, end, radius, sides=8):
    solids.append({"type": "cylinder", "material": material, "from": [r(v) for v in start], "to": [r(v) for v in end], "radius": r(radius), "sides": sides})


def stairs(material, x, y, z, up, steps):
    # up は "+x" "-x" "+z" "-z"。1 段は 0.35 未満
    x, y, z = sorted(x), sorted(y), sorted(z)
    solids.append({"type": "stairs", "material": material, "min": [r(x[0]), r(y[0]), r(z[0])], "max": [r(x[1]), r(y[1]), r(z[1])], "up": up, "steps": steps})


def area(name, x, y, z):
    x, y, z = sorted(x), sorted(y), sorted(z)
    areas.append({"name": name, "min": [r(x[0]), r(y[0]), r(z[0])], "max": [r(x[1]), r(y[1]), r(z[1])]})


def wall(x, z, y0, y1, low=True, floor=None):
    # 腰壁（緑）と上の壁（クリーム）。floor を渡すと、腰壁の高さをそこから測る
    # 床から立つ壁は床版の上面まで下ろす（P タイルの厚みの隙間から光が漏れないように）
    base = y0 if floor is None else floor
    if floor is not None and abs(y0 - floor) < 1e-6:
        y0 = floor - TILE
    if low and y0 < base + WALL_LOW:
        box("ho_wall_low", x, (y0, min(y1, base + WALL_LOW)), z)
        if y1 > base + WALL_LOW:
            box("ho_wall_up", x, (base + WALL_LOW, y1), z)
    else:
        box("ho_wall_up", x, (y0, y1), z)


# ---- 部屋の座標 ----
def _euler(m):
    # m = Ry(b) Rx(a) Rz(c) となる [a, b, c]（度）
    a = math.asin(max(-1.0, min(1.0, -m[1][2])))
    c = math.atan2(m[1][0], m[1][1])
    b = math.atan2(m[0][2], m[2][2])
    return [math.degrees(a), math.degrees(b), math.degrees(c)]


def _matrix(rot):
    a, b, c = (math.radians(v) for v in rot)
    ca, sa, cb, sb, cc, sc = math.cos(a), math.sin(a), math.cos(b), math.sin(b), math.cos(c), math.sin(c)
    rz = [[cc, -sc, 0], [sc, cc, 0], [0, 0, 1]]
    rx = [[1, 0, 0], [0, ca, -sa], [0, sa, ca]]
    ry = [[cb, 0, sb], [0, 1, 0], [-sb, 0, cb]]
    return _mul(ry, _mul(rx, rz))


def _mul(p, q):
    return [[sum(p[i][k] * q[k][j] for k in range(3)) for j in range(3)] for i in range(3)]


class Frame:
    # 部屋の座標: u は横、v は奥行き、y は床からの高さ。原点と、u と v が世界のどの向きかで決まる
    #   u_axis, v_axis は ("x", +1) のような (軸, 向き)。片方が x、もう片方が z
    def __init__(self, ox, oz, y, u_axis=("x", 1), v_axis=("z", 1)):
        self.ox, self.oz, self.y = ox, oz, y
        self.ua, self.va = u_axis, v_axis
        # 3x3 の変換（x, y, z の順）
        t = [[0, 0, 0], [0, 1, 0], [0, 0, 0]]
        col = {"x": 0, "z": 2}
        t[col[u_axis[0]]][0] = u_axis[1]
        t[col[v_axis[0]]][2] = v_axis[1]
        self.t = t
        self.tinv = [[t[j][i] for j in range(3)] for i in range(3)]   # 直交なので転置

    def at(self, u, y, v):
        # 部屋の点 → 世界の点
        t = self.t
        lx, ly, lz = u, y, v
        wx = t[0][0] * lx + t[0][2] * lz
        wz = t[2][0] * lx + t[2][2] * lz
        return (self.ox + wx, self.y + ly, self.oz + wz)

    def xz(self, u, v):
        x, _, z = self.at(u, 0, v)
        return x, z

    def size(self, s):
        su, sy, sv = s
        if self.ua[0] == "x":
            return (su, sy, sv)
        return (sv, sy, su)

    def rot(self, rot):
        if not rot or all(abs(a) < 1e-9 for a in rot):
            return None
        m = _mul(self.t, _mul(_matrix(rot), self.tinv))
        return _euler(m)

    def side(self, up):
        # 部屋の向き（"+u" "-u" "+v" "-v"）→ 世界の向き
        axis, sign = (self.ua if up[1] == "u" else self.va)
        s = sign * (1 if up[0] == "+" else -1)
        return ("+" if s > 0 else "-") + axis

    # 部屋の座標で置く。y は床から
    def box(self, material, us, ys, vs, rot=None):
        cu, cv = (us[0] + us[1]) / 2, (vs[0] + vs[1]) / 2
        cy = (ys[0] + ys[1]) / 2
        self.tilted(material, (cu, cy, cv), (abs(us[1] - us[0]), abs(ys[1] - ys[0]), abs(vs[1] - vs[0])), rot)

    def tilted(self, material, center, size, rot=None):
        tilted(material, self.at(*center), self.size(size), self.rot(rot))

    def cyl(self, material, start, end, radius, sides=8):
        cylinder(material, self.at(*start), self.at(*end), radius, sides)

    def stairs(self, material, us, ys, vs, up, steps):
        a, b = self.at(us[0], ys[0], vs[0]), self.at(us[1], ys[1], vs[1])
        stairs(material, (a[0], b[0]), (a[1], b[1]), (a[2], b[2]), self.side(up), steps)

    def wall(self, us, vs, y0, y1, low=True):
        a, b = self.at(us[0], y0, vs[0]), self.at(us[1], y1, vs[1])
        wall((a[0], b[0]), (a[2], b[2]), a[1], b[1], low, floor=self.y)

    def area(self, name, us, ys, vs):
        a, b = self.at(us[0], ys[0], vs[0]), self.at(us[1], ys[1], vs[1])
        area(name, (a[0], b[0]), (a[1], b[1]), (a[2], b[2]))


WORLD = Frame(0, 0, 0)


# ================= 部品。どれも Frame f の上に置く。y は床から =================

def radiator(f, cu, v0, n=16):
    # 鋳鉄の放熱器。cu は中心、v0 は壁側の端。脚つきの柱形セクション
    pitch = 0.06
    w = n * pitch
    for i in range(n):
        u = cu - w / 2 + i * pitch
        f.box("ho_radiator", (u + 0.006, u + pitch - 0.006), (0.15, 0.72), (v0, v0 + 0.16))
    for y in (0.2, 0.67):
        f.cyl("ho_radiator", (cu - w / 2 - 0.02, y, v0 + 0.08), (cu + w / 2 + 0.02, y, v0 + 0.08), 0.025, 6)
    for u in (cu - w / 2 + 0.05, cu + w / 2 - 0.05):
        f.box("ho_radiator", (u - 0.02, u + 0.02), (0, 0.15), (v0 + 0.04, v0 + 0.12))
    e = cu + w / 2 + 0.12
    f.cyl("ho_radiator", (cu + w / 2 + 0.02, 0.2, v0 + 0.08), (e, 0.2, v0 + 0.08), 0.018, 4)
    f.cyl("ho_radiator", (e, 0.2, v0 + 0.08), (e, 0, v0 + 0.08), 0.018, 4)
    f.cyl("ho_radiator", (e, 0.28, v0 + 0.08), (e, 0.31, v0 + 0.08), 0.035, 8)


def lamp(f, cu, y, cv, along="u", glow=GLOW):
    # 点いている蛍光灯。y は光る面の高さ。光は真下へ広がる
    a, b = (f.at(cu + s * (0.6 if along == "u" else 0.09), y, cv + s * (0.09 if along == "u" else 0.6)) for s in (-1, 1))
    solids.append({"type": "lamp", "material": "ho_steel_white", "center": [r((p + q) / 2) for p, q in zip(a, b)],
                   "size": [r(abs(b[0] - a[0])), r(abs(b[2] - a[2]))], "color": glow})


def fixture(f, cu, cv, ceil, fallen=False, along="u", lit=False):
    # 逆富士の蛍光灯（40W 2 灯）。along は長い向き。ほとんどは切れていて、lit のものだけ非常用の電気で点いている
    L = 0.62

    def P(a, y, b):
        return (cu + a, y, cv + b) if along == "u" else (cu + b, y, cv + a)

    def S(a, y, b):
        return (a, y, b) if along == "u" else (b, y, a)
    if fallen:
        f.tilted("ho_steel_white", P(0, ceil - 0.45, 0), S(2 * L, 0.1, 0.22), (0, 0, 38) if along == "u" else (38, 0, 0))
        f.cyl("ho_steel_white", P(-0.48, ceil - 0.06, 0), P(-0.48, ceil, 0), 0.01, 4)
        f.cyl("ho_porcelain", P(-0.3, 0.018, 0.4), P(0.5, 0.018, 0.1), 0.016, 6)
        for _ in range(6):
            f.tilted("ho_porcelain", P(rnd.uniform(0.4, 0.9), 0.003, rnd.uniform(-0.1, 0.3)), (0.03, 0.004, 0.02), (0, rnd.uniform(0, 180), 0))
        return
    rnd.random(), rnd.random()      # 空引き。減らすと、ほかの物の散らばり方が変わる
    if lit:
        lamp(f, cu, ceil - 0.09, cv, along)
        return
    f.tilted("ho_steel_white", P(0, ceil - 0.05, 0), S(2 * L, 0.1, 0.22))
    # 閉院のときに管は外された


def ceiling_boards(f, us, vs, ceil, wet=0.15, hole=None, material="ho_ceiling"):
    # 岩綿吸音板。0.91 m 角ごとに、ふやけた板（wet の割合）と普通の板を貼り分ける
    # 目地は世界の座標の 0.91 の倍数にそろう。hole は (u0, u1, v0, v1) で、板を貼らない
    t = (ceil, ceil + 0.012)
    x0, z0 = f.xz(us[0], vs[0])
    x1, z1 = f.xz(us[1], vs[1])
    x0, x1 = sorted((x0, x1))
    z0, z1 = sorted((z0, z1))
    hx = None
    if hole:
        a, b = f.xz(hole[0], hole[2]), f.xz(hole[1], hole[3])
        hx = (min(a[0], b[0]), max(a[0], b[0]), min(a[1], b[1]), max(a[1], b[1]))

    def cuts(a, b):
        return [a] + [k * BOARD for k in range(math.ceil(a / BOARD), math.floor(b / BOARD) + 1) if a + 0.05 < k * BOARD < b - 0.05] + [b]
    xs, zs = cuts(x0, x1), cuts(z0, z1)
    y = f.y
    # 普通の板は 1 枚の箱（目地は模様）。ふやけた板だけを、少し下に垂れた別の箱で重ねる
    holes = [(hx[0], hx[2], hx[1], hx[3])] if hx else []
    from .shell import subtract
    for a0, b0, a1, b1 in subtract((x0, z0, x1, z1), holes):
        box(material, (a0, a1), (y + t[0], y + t[1]), (b0, b1))
    for j in range(len(zs) - 1):
        run = None
        for i in range(len(xs) - 1):
            cx, cz = (xs[i] + xs[i + 1]) / 2, (zs[j] + zs[j + 1]) / 2
            gone = hx and hx[0] <= cx <= hx[1] and hx[2] <= cz <= hx[3]
            h = (round(xs[i] / BOARD) * 7919 + round(zs[j] / BOARD) * 104729 + int(y * 10)) % 1000 / 1000
            kind = None if gone else ("ho_ceiling_wet" if h < wet else None)
            if run and run[0] == kind:
                run[2] = xs[i + 1]
                continue
            if run and run[0]:
                sag = 0.004 + (h * 37 % 1) * 0.03
                box(run[0], (run[1] + 0.003, run[2] - 0.003), (y + t[0] - sag, y + t[0] - 0.002), (zs[j] + 0.003, zs[j + 1] - 0.003))
            run = [kind, xs[i], xs[i + 1]]
        if run and run[0]:
            box(run[0], (run[1] + 0.003, run[2] - 0.003), (y + t[0] - 0.01, y + t[0] - 0.002), (zs[j] + 0.003, zs[j + 1] - 0.003))


def ceiling_hole(f, hole, ceil, slab, debris=True):
    # 雨漏りで落ちた天井の穴。野縁と吊りボルト、垂れた板、床のがれき
    u0, u1, v0, v1 = hole
    for u in (u0 + 0.3, (u0 + u1) / 2, u1 - 0.3):
        f.box("ho_steel_sash", (u - 0.012, u + 0.012), (ceil + 0.012, ceil + 0.04), (v0 - 0.2, v1 + 0.2))
    for v in (v0 + 0.3, v1 - 0.3):
        f.box("ho_steel_sash", (u0 - 0.2, u1 + 0.2), (ceil + 0.04, ceil + 0.07), (v - 0.015, v + 0.015))
        for u in (u0 + 0.2, u1 - 0.2):
            f.cyl("ho_steel_sash", (u, ceil + 0.07, v), (u, slab, v), 0.005, 4)
    f.box("ho_ceiling_wet", (u0 + 0.6, u0 + 1.1), (slab - 0.003, slab), (v0 + 0.4, v1 - 0.3))
    f.tilted("ho_ceiling_wet", (u0 + 0.25, ceil - 0.38, (v0 + v1) / 2), (0.012, 0.91, 0.455), (0, 0, 8))
    f.tilted("ho_ceiling_wet", ((u0 + u1) / 2 + 0.2, ceil - 0.2, v1 - 0.12), (0.455, 0.45, 0.012), (-25, 0, 0))
    if not debris:
        return
    cu, cv = (u0 + u1) / 2, (v0 + v1) / 2
    for _ in range(4):
        f.tilted("ho_ceiling_wet", (cu + rnd.uniform(-0.6, 0.6), 0.03, cv + rnd.uniform(-0.7, 0.7)), (0.455, 0.012, 0.91), (rnd.uniform(-8, 8), rnd.uniform(0, 180), 0))
    for _ in range(16):
        s = rnd.uniform(0.03, 0.14)
        f.tilted("ho_debris", (cu + rnd.uniform(-1.1, 1.1), s * 0.3, cv + rnd.uniform(-1.1, 1.1)), (s, s * 0.6, s * 0.8), (rnd.uniform(-20, 20), rnd.uniform(0, 180), 0))
    f.tilted("ho_debris", (cu, 0.003, cv), (1.7, 0.006, 1.5), (0, 15, 0))


def rail(f, ceil, u_wall, u_far, vs):
    # 病床の間仕切りカーテンのレール。壁（u_wall）から u_far まで、vs の両端を回る U の字
    y = (ceil - 0.03, ceil)
    for v in vs:
        f.box("ho_steel_white", sorted((u_wall, u_far)), y, (v - 0.015, v + 0.015))
    f.box("ho_steel_white", (u_far - 0.015, u_far + 0.015), y, sorted(vs))


def bed(f, cu, cv, head="-u", mattress=False, raised=0.0, skew=0.0, missing_foot=False, pillow=False, blanket=None, name=True):
    # 白い鋼管の手回しギャッチベッド。長さ 1.95、幅 0.84、床面 0.45
    # head は頭の向き（"-u" "+u" "-v" "+v"）。blanket は毛布のずり落ちる側（-1 / +1）
    LEN, WID = 1.95, 0.84
    base = {"-u": 0, "+u": 180, "-v": 90, "+v": -90}[head]   # 足の向きの角度（+u から +v へ回る）
    ang = math.radians(base + skew)
    yaw = -(base + skew)        # 部屋の座標で y 軸まわりに回す角度

    def at(dx, dz):
        # dx は頭から足へ、dz は横
        return (cu + dx * math.cos(ang) - dz * math.sin(ang), cv + dx * math.sin(ang) + dz * math.cos(ang))

    def pipe(a, b, ya, yb, radius=0.016, material="ho_steel_white", sides=4):
        pa, pb = at(*a), at(*b)
        f.cyl(material, (pa[0], ya, pa[1]), (pb[0], yb, pb[1]), radius, sides)

    def plate(material, c, y, size, extra=(0, 0, 0)):
        f.tilted(material, (c[0], y, c[1]), size, (extra[0], yaw + extra[1], extra[2]))

    h, w = LEN / 2, WID / 2
    top = 0.45
    for dz in (-w, w):
        pipe((-h, dz), (h, dz), top, top)
        for dx in (-h + 0.03, h - 0.03):
            pipe((dx, dz), (dx, dz), 0.08, top + (0.55 if dx < 0 else 0.3), 0.018)
            p = at(dx, dz)
            # キャスター
            f.box("ho_baseboard", (p[0] - 0.025, p[0] + 0.025), (0, 0.08), (p[1] - 0.02, p[1] + 0.02))
    for dx in (-h + 0.03, h - 0.03):
        pipe((dx, -w), (dx, w), top, top)
    pipe((h - 0.1, 0.15), (-h + 0.6, 0.1), top - 0.08, top - 0.04, 0.012, "ho_radiator", 4)
    pipe((-h + 0.03, -w), (-h + 0.03, w), top + 0.55, top + 0.55)
    pipe((h - 0.03, -w), (h - 0.03, w), top + 0.3, top + 0.3)
    plate("ho_steel_white", at(-h + 0.03, 0), top + 0.3, (0.02, 0.4, WID - 0.06))
    if not missing_foot:
        plate("ho_steel_white", at(h - 0.03, 0), top + 0.14, (0.02, 0.24, WID - 0.06))
        if name:
            plate("ho_porcelain", at(h - 0.01, 0.12), top + 0.2, (0.012, 0.07, 0.12))
    else:
        plate("ho_steel_white", at(h + 0.25, 0.1), 0.012, (0.24, 0.02, WID - 0.06), (0, 8, 0))
    plate("ho_steel_sash", at(0, 0), top - 0.01, (LEN - 0.1, 0.012, WID - 0.06))
    p0, p1 = at(h + 0.02, 0.15), at(h + 0.14, 0.15)
    f.cyl("ho_steel_white", (p0[0], top - 0.06, p0[1]), (p1[0], top - 0.18, p1[1]), 0.01, 4)
    mt = 0.12
    if mattress:
        if raised:
            seg = 0.7
            c = at(-h + 0.05 + seg / 2 * math.cos(math.radians(raised)), 0)
            lift = seg / 2 * math.sin(math.radians(raised))
            plate("ho_mattress", c, top + mt / 2 + lift, (seg, mt, WID - 0.04), (0, 0, -raised))
            c = at(-h + 0.05 + seg + (LEN - 0.1 - seg) / 2, 0)
            plate("ho_mattress", c, top + mt / 2, (LEN - 0.1 - seg, mt, WID - 0.04))
        else:
            plate("ho_mattress", at(0, 0), top + mt / 2, (LEN - 0.1, mt, WID - 0.04))
    if pillow:
        lift = 0.25 if raised else 0
        plate("ho_curtain", at(-h + 0.3, 0.05), top + mt + 0.05 + lift, (0.34, 0.09, 0.52), (rnd.uniform(-8, 8), 8, -raised))
    if blanket:
        y = top + (mt if mattress else 0.0) + 0.01
        plate("ho_blanket", at(0.25, 0), y, (1.2, 0.02, WID - 0.1), (0, 3, 0))
        plate("ho_blanket", at(0.3, blanket * (w + 0.03)), y - 0.2, (1.1, 0.42, 0.02), (blanket * 12, 0, 0))
        plate("ho_blanket", at(0.45, blanket * (w + 0.2)), 0.02, (0.9, 0.03, 0.35), (0, 10, 0))


def cabinet(f, cu, cv, facing="+u", tv=False, open_door=False):
    # 床頭台（スチールに木の天板）、W 0.4 D 0.4 H 0.8。facing は引き出しの向き
    f.box("ho_steel_white", (cu - 0.2, cu + 0.2), (0.06, 0.78), (cv - 0.2, cv + 0.2))
    f.box("ho_wood", (cu - 0.21, cu + 0.21), (0.78, 0.81), (cv - 0.21, cv + 0.21))
    f.box("ho_baseboard", (cu - 0.18, cu + 0.18), (0, 0.06), (cv - 0.18, cv + 0.18))
    s = 1 if facing[0] == "+" else -1
    if facing[1] == "u":
        fu = cu + s * 0.2
        f.box("ho_steel_white", (fu, fu + s * 0.18), (0.58, 0.72), (cv - 0.17, cv + 0.17))
        f.box("ho_stainless", (fu + s * 0.18, fu + s * 0.2), (0.64, 0.66), (cv - 0.06, cv + 0.06))
        if open_door:
            f.tilted("ho_steel_white", (fu + s * 0.17, 0.32, cv + 0.32), (0.015, 0.44, 0.36), (0, s * 60, 0))
            f.box("ho_baseboard", (fu - s * 0.01, fu), (0.1, 0.54), (cv - 0.17, cv + 0.17))
        if tv:
            f.box("ho_porcelain", (cu - 0.17, cu + 0.17), (0.81, 1.1), (cv - 0.17, cv + 0.15))
            f.box("ho_crt", (cu + s * 0.17, cu + s * 0.175), (0.82, 1.09), (cv - 0.16, cv + 0.14))
    else:
        fv = cv + s * 0.2
        f.box("ho_steel_white", (cu - 0.17, cu + 0.17), (0.58, 0.72), (fv, fv + s * 0.18))
        f.box("ho_stainless", (cu - 0.06, cu + 0.06), (0.64, 0.66), (fv + s * 0.18, fv + s * 0.2))
        if tv:
            f.box("ho_porcelain", (cu - 0.17, cu + 0.15), (0.81, 1.1), (cv - 0.17, cv + 0.17))
            f.box("ho_crt", (cu - 0.16, cu + 0.14), (0.82, 1.09), (cv + s * 0.17, cv + s * 0.175))


def overbed_table(f, cu, cv, rot, fallen=False):
    a = math.radians(rot)

    def p(du, dv):
        return (cu + du * math.cos(a) + dv * math.sin(a), cv - du * math.sin(a) + dv * math.cos(a))
    if fallen:
        f.tilted("ho_porcelain", (cu, 0.38, cv), (0.85, 0.025, 0.4), (78, rot, 0))
        q0, q1 = p(-0.4, 0.3), p(0.4, 0.3)
        f.cyl("ho_stainless", (q0[0], 0.02, q0[1]), (q1[0], 0.02, q1[1]), 0.015, 6)
        return
    f.tilted("ho_porcelain", (cu, 0.8, cv), (0.85, 0.025, 0.4), (0, rot, 0))
    q0, q1, q2 = p(0.38, 0.0), p(0.38, -0.55), p(0.38, 0.35)
    f.cyl("ho_stainless", (q0[0], 0.79, q0[1]), (q0[0], 0.04, q0[1]), 0.016, 6)
    f.cyl("ho_stainless", (q1[0], 0.04, q1[1]), (q2[0], 0.04, q2[1]), 0.015, 6)


def stool(f, cu, cv, fallen=False):
    if fallen:
        f.cyl("ho_mattress", (cu - 0.22, 0.16, cv), (cu - 0.18, 0.16, cv), 0.16, 10)
        for k in range(3):
            a = k * 2 * math.pi / 3
            f.cyl("ho_steel_white", (cu - 0.18, 0.16 + 0.1 * math.cos(a), cv + 0.1 * math.sin(a)),
                  (cu + 0.24, 0.16 + 0.15 * math.cos(a), cv + 0.15 * math.sin(a)), 0.011, 4)
        return
    f.cyl("ho_mattress", (cu, 0.42, cv), (cu, 0.46, cv), 0.16, 10)
    for k in range(3):
        a = k * 2 * math.pi / 3
        f.cyl("ho_steel_white", (cu + 0.1 * math.cos(a), 0.42, cv + 0.1 * math.sin(a)), (cu + 0.17 * math.cos(a), 0, cv + 0.17 * math.sin(a)), 0.011, 4)


def iv_stand(f, cu, cv, fallen_to=None):
    if fallen_to:
        f.cyl("ho_stainless", (cu, 0.05, cv), (fallen_to[0], 0.05, fallen_to[1]), 0.012, 5)
        return
    f.cyl("ho_stainless", (cu, 0.08, cv), (cu, 1.85, cv), 0.012, 5)
    for k in range(4):
        a = k * math.pi / 2 + 0.3
        f.cyl("ho_stainless", (cu, 0.08, cv), (cu + 0.28 * math.cos(a), 0.03, cv + 0.28 * math.sin(a)), 0.012, 4)
    f.cyl("ho_stainless", (cu - 0.12, 1.8, cv), (cu + 0.12, 1.8, cv), 0.008, 4)


def wheelchair(f, cu, cv, yaw, folded=False):
    # 鋼管の車いす。yaw は前の向き（0 で +v、90 で +u）
    a = math.radians(yaw)

    def p(df, dy, dr):
        return (cu + df * math.sin(a) + dr * math.cos(a), dy, cv + df * math.cos(a) - dr * math.sin(a))
    half = 0.16 if folded else 0.28
    for s in (-1, 1):
        f.cyl("ho_baseboard", p(-0.15, 0.3, s * (half + 0.04)), p(-0.15, 0.3, s * (half + 0.07)), 0.3, 16)
        f.cyl("ho_stainless", p(-0.15, 0.3, s * (half + 0.075)), p(-0.15, 0.3, s * (half + 0.085)), 0.26, 12)
        f.cyl("ho_baseboard", p(0.32, 0.07, s * (half - 0.01)), p(0.32, 0.07, s * (half + 0.02)), 0.07, 8)
        f.cyl("ho_stainless", p(-0.2, 0.47, s * half), p(0.3, 0.47, s * half), 0.013, 4)
        f.cyl("ho_stainless", p(-0.2, 0.47, s * half), p(-0.25, 0.95, s * half), 0.013, 4)
        f.cyl("ho_stainless", p(-0.25, 0.95, s * half), p(-0.38, 0.95, s * half), 0.016, 4)
        f.cyl("ho_stainless", p(0.3, 0.47, s * half), p(0.32, 0.1, s * half), 0.013, 4)
        f.cyl("ho_baseboard", p(-0.12, 0.7, s * half), p(0.16, 0.7, s * half), 0.022, 6)
        f.tilted("ho_baseboard", p(0.44, 0.12, s * (half - 0.12)), (0.14, 0.01, 0.12), (0, yaw, 0))
    if folded:
        f.tilted("ho_baseboard", p(0.02, 0.5, 0), (0.42, 0.18, 0.012), (0, yaw + 90, 0))
    else:
        f.tilted("ho_baseboard", p(0.05, 0.47, 0), (2 * half, 0.012, 0.42), (0, yaw, 0))
        f.tilted("ho_baseboard", p(-0.22, 0.72, 0), (2 * half, 0.45, 0.012), (12, yaw, 0))


def curl(f, u, y, v, wall="u", s=1):
    # 壁から剥がれて反り返ったペンキ。wall は壁の法線の軸（"u" なら u が一定の壁）、s は室内側の向き
    w, h = rnd.uniform(0.08, 0.22), rnd.uniform(0.06, 0.18)
    ang = rnd.uniform(25, 55) * s
    if wall == "u":
        f.tilted("ho_wall_up", (u + s * h * 0.35, y, v), (0.002, h, w), (0, 0, -ang))
    else:
        f.tilted("ho_wall_up", (u, y, v + s * h * 0.35), (w, h, 0.002), (ang, 0, 0))


def paper(f, u, v, ry=None, material="ho_chart", lift=0.0, rx=0.0):
    ry = rnd.uniform(0, 180) if ry is None else ry
    f.tilted(material, (u, 0.002 + lift, v), (0.21, 0.002, 0.297), (rx, ry, 0))


def papers(f, us, vs, n, material="ho_chart"):
    for _ in range(n):
        paper(f, rnd.uniform(*us), rnd.uniform(*vs), material=material)


def missing_tiles(f, us, vs, n, loose=1):
    # 剥がれた P タイル（303 mm 角、世界の目地にそろえる）と、浮いて反ったタイル
    t = 0.303
    x0, z0 = f.xz(us[0], vs[0])
    x1, z1 = f.xz(us[1], vs[1])
    x0, x1 = sorted((x0, x1))
    z0, z1 = sorted((z0, z1))
    y = f.y
    done = set()
    for _ in range(n):
        i = rnd.randint(math.ceil(x0 / t), math.floor(x1 / t) - 1)
        j = rnd.randint(math.ceil(z0 / t), math.floor(z1 / t) - 1)
        for di, dj in [(0, 0)] + [(rnd.randint(0, 1), rnd.randint(0, 1))] * rnd.randint(0, 2):
            k = (i + di, j + dj)
            if k in done or not (x0 <= k[0] * t and (k[0] + 1) * t <= x1 and z0 <= k[1] * t and (k[1] + 1) * t <= z1):
                continue
            done.add(k)
            box("ho_glue", (k[0] * t, (k[0] + 1) * t), (y - TILE + 0.001, y + 0.001), (k[1] * t, (k[1] + 1) * t))
    for _ in range(loose):
        f.tilted("ho_ptile", (rnd.uniform(*us), 0.02, rnd.uniform(*vs)), (t, 0.004, t), (rnd.uniform(-6, 6), rnd.uniform(0, 90), 0))


def dust(f, us, vs, n=4):
    # 壁際に溜まった塗装の剥片と埃（u が一定の 2 つの壁に沿う）
    for u in (us[0] + 0.08, us[1] - 0.08):
        for _ in range(n):
            f.tilted("ho_debris", (u, 0.004, rnd.uniform(*vs)), (0.12, 0.008, rnd.uniform(0.3, 0.8)), (0, rnd.uniform(-10, 10), 0))


def leaves(f, us, vs, n):
    for _ in range(n):
        f.tilted("ho_leaves", (rnd.uniform(*us), 0.004, rnd.uniform(*vs)), (rnd.uniform(0.2, 0.6), 0.008, rnd.uniform(0.15, 0.45)), (0, rnd.uniform(0, 180), 0))


def glass_bits(f, us, vs, n):
    for _ in range(n):
        s = rnd.uniform(0.04, 0.14)
        f.tilted("ho_glass", (rnd.uniform(*us), 0.003, rnd.uniform(*vs)), (s, 0.004, s * 0.6), (0, rnd.uniform(0, 180), 0))


def sink(f, cu, v_wall, s=1):
    # 洗面器、蛇口、割れた鏡。v_wall は壁の面、s は室内側の向き（+1 で +v）
    def V(d):
        return v_wall + s * d
    f.box("ho_porcelain", (cu - 0.26, cu + 0.26), (0.66, 0.8), (V(0), V(0.42)))
    f.box("ho_baseboard", (cu - 0.04, cu + 0.04), (0, 0.66), (V(0), V(0.12)))
    f.cyl("ho_stainless", (cu, 0.8, V(0.05)), (cu, 0.92, V(0.05)), 0.012, 5)
    f.cyl("ho_stainless", (cu, 0.92, V(0.05)), (cu, 0.92, V(0.16)), 0.01, 5)
    f.box("ho_stainless", (cu - 0.22, cu + 0.22), (1.0, 1.45), (V(0), V(0.012)))
    f.box("ho_wall_up", (cu - 0.2, cu + 0.2), (1.0, 1.18), (V(0.012), V(0.014)))
    f.box("ho_porcelain", (cu - 0.18, cu + 0.18), (1.47, 1.5), (V(0), V(0.1)))


def zigzag(start, fold, angle, width, length, ragged):
    # 布のひだ: 幅 fold の細い布を ±angle 度で交互に折り、端と端をつなぐ。裾は揃え、裂け目で数本ずつ短くする
    step = fold * math.cos(math.radians(angle))
    count = max(2, round(abs(width) / step))
    tear = [0.0] * count
    k = 0
    while k < count:
        run = rnd.randint(3, 7)
        cut = ragged * rnd.random() if rnd.random() < 0.5 else 0.0
        for j in range(k, min(count, k + run)):
            tear[j] = cut + 0.02 * rnd.random()
        k += run
    for k in range(count):
        yield start + step * (k + 0.5) * (1 if width > 0 else -1), length - tear[k], angle if k % 2 else -angle


def curtain(f, top, along, at, span, length, fold=0.1, ragged=0.0, angle=35):
    # レールから垂れるカーテン。along はレールの向き（"u" / "v"）、at はもう一方の座標、span はレールに沿った範囲
    for c, ln, a in zigzag(span[0], fold, angle, span[1] - span[0], length, ragged):
        if along == "v":
            f.tilted("ho_curtain", (at, top - ln / 2, c), (0.005, ln, fold + 0.004), (0, a, 0))
        else:
            f.tilted("ho_curtain", (c, top - ln / 2, at), (fold + 0.004, ln, 0.005), (0, a, 0))


def curtain_bunch(f, top, along, at, c, length):
    # 端に寄せて束ねたまま。細かく折りたたまれて厚みがある
    curtain(f, top, along, at, (c - 0.09, c + 0.09), length, 0.09, 0.12, angle=68)


def sign(f, material, center, size, normal="+v"):
    # 文字や絵の板。normal は見える側の向き。size は (幅, 高さ)
    u, y, v = center
    w, h = size
    if normal[1] == "v":
        f.box(material, (u - w / 2, u + w / 2), (y - h / 2, y + h / 2), (v - 0.006, v + 0.006))
    else:
        f.box(material, (u - 0.006, u + 0.006), (y - h / 2, y + h / 2), (v - w / 2, v + w / 2))


def faces(items=None):
    # 面の数の上限の見積もり（焼くと、どの領域からも見えない面は落ちて減る）
    n = 0
    for s in (solids if items is None else items):
        t = s["type"]
        if t == "box":
            n += 6
        elif t == "cylinder":
            n += s.get("sides", 16) + 2
        elif t == "stairs":
            n += 2 * s["steps"] + 4
        else:
            n += 8
    return n


def visible(items=None, regions=None):
    # 焼いたあとに残る面の数の見積もり。面の上の数点のどれかが、areas の中で、ほかの立体（回していない箱）に埋まっていなければ残る
    # 回した箱、円柱などは、外接箱が areas にかかれば全部の面を数える
    regions = areas if regions is None else regions
    pool = solids if items is None else items
    N = 0.002
    G = 2.0
    grid = {}
    for k, s in enumerate(solids):
        if s["type"] == "box" and not s.get("rotate"):
            lo, hi = s["min"], s["max"]
            for i in range(int(lo[0] // G), int(hi[0] // G) + 1):
                for j in range(int(lo[2] // G), int(hi[2] // G) + 1):
                    grid.setdefault((i, j), []).append(k)

    def inside(p, me):
        for k in grid.get((int(p[0] // G), int(p[2] // G)), ()):
            if k == me:
                continue
            lo, hi = solids[k]["min"], solids[k]["max"]
            if lo[0] < p[0] < hi[0] and lo[1] < p[1] < hi[1] and lo[2] < p[2] < hi[2]:
                return True
        return False

    def playable(p):
        return any(a["min"][0] < p[0] < a["max"][0] and a["min"][1] < p[1] < a["max"][1] and a["min"][2] < p[2] < a["max"][2] for a in regions)

    def hit(lo, hi):
        return any(all(lo[i] < a["max"][i] and hi[i] > a["min"][i] for i in range(3)) for a in regions)

    index = {id(s): k for k, s in enumerate(solids)}
    n = 0
    for s in pool:
        t = s["type"]
        if t == "box" and not s.get("rotate"):
            lo, hi = s["min"], s["max"]
            me = index.get(id(s), -1)
            for axis in range(3):
                o = [a for a in range(3) if a != axis]
                for side, c in ((-1, lo[axis]), (1, hi[axis])):
                    ok = False
                    for fa in (0.5, 0.1, 0.9):
                        for fb in (0.5, 0.1, 0.9):
                            p = [0.0, 0.0, 0.0]
                            p[axis] = c + side * N
                            p[o[0]] = lo[o[0]] + (hi[o[0]] - lo[o[0]]) * fa
                            p[o[1]] = lo[o[1]] + (hi[o[1]] - lo[o[1]]) * fb
                            if playable(p) and not inside(p, me):
                                ok = True
                                break
                        if ok:
                            break
                    n += ok
            continue
        E = 0.005
        if t == "box":
            c = [(p + q) / 2 for p, q in zip(s["min"], s["max"])]
            r = max(q - p for p, q in zip(s["min"], s["max"]))
            lo, hi, k = [v - r for v in c], [v + r for v in c], 6
        elif t == "cylinder":
            r = s["radius"]
            lo = [min(p, q) - r for p, q in zip(s["from"], s["to"])]
            hi = [max(p, q) + r for p, q in zip(s["from"], s["to"])]
            k = s.get("sides", 16) + 2
        else:
            lo, hi = s.get("min", [-1e9] * 3), s.get("max", [1e9] * 3)
            k = 2 * s.get("steps", 2) + 4
        if hit([v - E for v in lo], [v + E for v in hi]):
            n += k
    return n
