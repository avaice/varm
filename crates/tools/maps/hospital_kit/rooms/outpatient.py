# 外来棟（1〜2F）、中央診療棟（1〜2F）、伝染病棟、敷地（地図 opd）
# 部屋の座標は shell.Ctx のとおり。入口は v = D の壁。扉が u の大きい側にある部屋は、Mir で左右を返して「扉が左」の向きで書く
import math

from .. import shell, outside, layout as L
from ..lib import (PART, TILE, rnd, Frame, WORLD, box as wbox, cylinder as wcyl, area as warea, tilted as wtilted,
                   stool, curtain, curtain_bunch, curl, paper, papers, missing_tiles, dust, sink, iv_stand, wheelchair,
                   leaves, glass_bits, fixture, sign)

MAPS = ("opd",)


# ---------------------------------------------------------------- 道具
class Mir:
    # u を左右反転して書くための Frame の包み。回転は ry と rz の向きが逆になる
    def __init__(self, f, W):
        self._f, self.W = f, W

    def __getattr__(self, k):
        return getattr(self._f, k)

    @staticmethod
    def _r(rot):
        return None if not rot else (rot[0], -rot[1], -rot[2])

    def box(self, m, us, ys, vs, rot=None):
        self._f.box(m, (self.W - us[1], self.W - us[0]), ys, vs, self._r(rot))

    def tilted(self, m, c, s, rot=None):
        self._f.tilted(m, (self.W - c[0], c[1], c[2]), s, self._r(rot))

    def cyl(self, m, a, b, r, sides=8):
        self._f.cyl(m, (self.W - a[0], a[1], a[2]), (self.W - b[0], b[1], b[2]), r, sides)

    def xz(self, u, v):
        return self._f.xz(self.W - u, v)

    def area(self, name, us, ys, vs):
        self._f.area(name, (self.W - us[1], self.W - us[0]), ys, vs)


def cb(f, m, cu, cv, su, sv, y0, y1, rot=None):
    # 中心と大きさで置く箱
    f.box(m, (cu - su / 2, cu + su / 2), (y0, y1), (cv - sv / 2, cv + sv / 2), rot)


def start(ctx, curtains=None, rad=False):
    # 開いた部屋にする。扉が左（u の小さい側）の向きで書けるように f を返す
    ctx.open = True
    ctx.window_curtains = (rnd.random() < 0.4) if curtains is None else curtains
    ctx.radiators = rad
    ctx.wet = rnd.choice((0.04, 0.08, 0.14))
    left = sum(ctx.door) / 2 < ctx.W / 2
    return (ctx.f if left else Mir(ctx.f, ctx.W))


def shut(ctx):
    ctx.open = False


def wear(ctx, papers_n=3, tiles=2, curls=2, dust_n=1, region=None):
    # 紙、剥がれたタイル、剥がれたペンキ、埃（本物の f で、部屋全体に）
    f, W, D = ctx.f, ctx.W, ctx.D
    us, vs = region or ((1.0, W - 1.0), (0.8, D - 1.2))
    papers(f, us, vs, papers_n)
    if tiles:
        missing_tiles(f, (PART, W - PART), (0, D - PART), tiles, 1)
    for _ in range(curls):
        if rnd.random() < 0.5:
            curl(f, W - PART, rnd.uniform(1.6, 2.4), rnd.uniform(1.0, D - 1.0), "u", -1)
        else:
            curl(f, PART, rnd.uniform(1.6, 2.4), rnd.uniform(1.0, D - 1.0), "u", 1)
    if dust_n:
        dust(f, (PART, W - PART), (0.2, D - 0.4), dust_n)


def wsign(ctx, f, material, wall, pos, y, size, t=0.012):
    # 壁（部屋の内側の面）に貼る板。pos は壁に沿う位置。外壁（v0）は面が 0、間仕切りは PART
    W, D = ctx.W, ctx.D
    w, h = size
    v0 = 0.0
    if wall == "v0":
        f.box(material, (pos - w / 2, pos + w / 2), (y - h / 2, y + h / 2), (v0, v0 + t))
    elif wall == "vD":
        f.box(material, (pos - w / 2, pos + w / 2), (y - h / 2, y + h / 2), (D - PART - t, D - PART))
    elif wall == "u0":
        f.box(material, (PART, PART + t), (y - h / 2, y + h / 2), (pos - w / 2, pos + w / 2))
    else:
        f.box(material, (W - PART - t, W - PART), (y - h / 2, y + h / 2), (pos - w / 2, pos + w / 2))


def framed(ctx, f, material, wall, pos, y, size, frame="ho_wood"):
    # 額縁つきの絵・貼り紙。wsign の下に木枠を回す
    W, D = ctx.W, ctx.D
    w, h = size
    b = 0.03
    t = 0.03
    if wall in ("vD", "v0"):
        v = (D - PART - t, D - PART) if wall == "vD" else (0.0, t)
        f.box(frame, (pos - w / 2 - b, pos + w / 2 + b), (y - h / 2 - b, y - h / 2), v)
        f.box(frame, (pos - w / 2 - b, pos + w / 2 + b), (y + h / 2, y + h / 2 + b), v)
        f.box(frame, (pos - w / 2 - b, pos - w / 2), (y - h / 2, y + h / 2), v)
        f.box(frame, (pos + w / 2, pos + w / 2 + b), (y - h / 2, y + h / 2), v)
    else:
        u = (PART, PART + t) if wall == "u0" else (W - PART - t, W - PART)
        f.box(frame, u, (y - h / 2 - b, y - h / 2), (pos - w / 2 - b, pos + w / 2 + b))
        f.box(frame, u, (y + h / 2, y + h / 2 + b), (pos - w / 2 - b, pos + w / 2 + b))
        f.box(frame, u, (y - h / 2, y + h / 2), (pos - w / 2 - b, pos - w / 2))
        f.box(frame, u, (y - h / 2, y + h / 2), (pos + w / 2, pos + w / 2 + b))
    wsign(ctx, f, material, wall, pos, y, size, t=0.004)


# ---------------------------------------------------------------- 家具
def desk(f, u0, u1, v0, v1, ped="L"):
    # 事務机。天板は 0.72〜0.75。袖の引き出し（steel）と、反対側の脚の板
    top, leg = "ho_wood", "ho_steel_white"
    f.box(top, (u0 - 0.02, u1 + 0.02), (0.72, 0.755), (v0 - 0.02, v1 + 0.02))
    if ped in ("L", "B"):
        f.box(leg, (u0, u0 + 0.42), (0.0, 0.72), (v0, v1))
    if ped in ("R", "B"):
        f.box(leg, (u1 - 0.42, u1), (0.0, 0.72), (v0, v1))
    if ped == "L":
        f.box(leg, (u1 - 0.04, u1), (0.0, 0.72), (v0, v1))
    if ped == "R":
        f.box(leg, (u0, u0 + 0.04), (0.0, 0.72), (v0, v1))


def desk_v(f, u0, u1, v0, v1, ped="near"):
    # 長い辺が v に沿う机
    top, leg = "ho_wood", "ho_steel_white"
    f.box(top, (u0 - 0.02, u1 + 0.02), (0.72, 0.755), (v0 - 0.02, v1 + 0.02))
    f.box(leg, (u0, u1), (0.0, 0.72), (v0, v0 + 0.42) if ped == "near" else (v1 - 0.42, v1))
    f.box(leg, (u0, u1), (0.0, 0.72), (v1 - 0.04, v1) if ped == "near" else (v0, v0 + 0.04))


def chair(f, cu, cv, face="+v", tilt=0.0, fallen=False):
    # 事務椅子（スチール脚に合成皮革）。face は座る人の向き
    s = 1 if face[0] == "+" else -1
    if fallen:
        f.tilted("ho_steel_white", (cu, 0.2, cv), (0.4, 0.42, 0.4), (0, 0, 90) if face[1] == "u" else (90, 0, 0))
        return
    if face[1] == "v":
        f.box("ho_steel_white", (cu - 0.04, cu + 0.04), (0.0, 0.42), (cv - 0.04, cv + 0.04))
        f.box("ho_steel_white", (cu - 0.22, cu + 0.22), (0.0, 0.03), (cv - 0.2, cv + 0.2))
        f.box("ho_mattress", (cu - 0.21, cu + 0.21), (0.42, 0.47), (cv - 0.21, cv + 0.21))
        f.box("ho_mattress", (cu - 0.2, cu + 0.2), (0.5, 0.86), (cv - s * 0.2 - 0.02, cv - s * 0.2 + 0.02), (s * tilt, 0, 0) if tilt else None)
    else:
        f.box("ho_steel_white", (cu - 0.04, cu + 0.04), (0.0, 0.42), (cv - 0.04, cv + 0.04))
        f.box("ho_steel_white", (cu - 0.2, cu + 0.2), (0.0, 0.03), (cv - 0.22, cv + 0.22))
        f.box("ho_mattress", (cu - 0.21, cu + 0.21), (0.42, 0.47), (cv - 0.21, cv + 0.21))
        f.box("ho_mattress", (cu - s * 0.2 - 0.02, cu - s * 0.2 + 0.02), (0.5, 0.86), (cv - 0.2, cv + 0.2), (0, 0, -s * tilt) if tilt else None)


def couch(f, u0, v0, length=1.9, width=0.62, along="v", raised=0.0, cover="ho_mattress"):
    # 診察台。脚は両端の板、台は 0.55〜0.63。頭側を起こせる
    if along == "v":
        us, vs = (u0, u0 + width), (v0, v0 + length)
        f.box("ho_steel_white", (us[0] + 0.03, us[1] - 0.03), (0.0, 0.55), (vs[0] + 0.05, vs[0] + 0.09))
        f.box("ho_steel_white", (us[0] + 0.03, us[1] - 0.03), (0.0, 0.55), (vs[1] - 0.09, vs[1] - 0.05))
        f.box("ho_steel_white", (us[0] + 0.03, us[1] - 0.03), (0.50, 0.55), vs)
        if raised:
            f.box(cover, us, (0.55, 0.63), (vs[0] + 0.55, vs[1]))
            f.tilted(cover, ((us[0] + us[1]) / 2, 0.62 + 0.25 * math.sin(math.radians(raised)), vs[0] + 0.27), (width, 0.08, 0.54), (-raised, 0, 0))
        else:
            f.box(cover, us, (0.55, 0.63), vs)
    else:
        us, vs = (u0, u0 + length), (v0, v0 + width)
        f.box("ho_steel_white", (us[0] + 0.05, us[0] + 0.09), (0.0, 0.55), (vs[0] + 0.03, vs[1] - 0.03))
        f.box("ho_steel_white", (us[1] - 0.09, us[1] - 0.05), (0.0, 0.55), (vs[0] + 0.03, vs[1] - 0.03))
        f.box("ho_steel_white", us, (0.50, 0.55), (vs[0] + 0.03, vs[1] - 0.03))
        f.box(cover, us, (0.55, 0.63), vs)


def cabinet_tall(f, u0, u1, v0, v1, facing="+v", bottles=True, door_open=False, glass=True):
    # ガラス戸の器具戸棚（ステンレスの枠）。高さ 1.85。正面は facing の側
    f.box("ho_steel_white", (u0, u1), (0.0, 1.85), (v0, v1))
    if facing[1] == "v":
        s = 1 if facing[0] == "+" else -1
        fv = v1 if s > 0 else v0
        for k in range(3):
            y0 = 0.5 + k * 0.45
            if bottles:
                f.box("ho_op_bottles", (u0 + 0.04, u1 - 0.04), (y0, y0 + 0.3), (fv, fv + s * 0.012) if s > 0 else (fv - 0.012, fv))
        f.box("ho_steel_sash", (u0, u1), (0.45, 0.47), (fv, fv + s * 0.02) if s > 0 else (fv - 0.02, fv))
    else:
        s = 1 if facing[0] == "+" else -1
        fu = u1 if s > 0 else u0
        for k in range(3):
            y0 = 0.5 + k * 0.45
            if bottles:
                f.box("ho_op_bottles", (fu, fu + s * 0.012) if s > 0 else (fu - 0.012, fu), (y0, y0 + 0.3), (v0 + 0.04, v1 - 0.04))
        f.box("ho_steel_sash", (fu, fu + s * 0.02) if s > 0 else (fu - 0.02, fu), (0.45, 0.47), (v0, v1))


def lightbox(f, u, y, v, film, along="v", facing="+u", w=0.62, h=0.5, shot=True):
    # シャーカステン（フィルムを掛けるライトボックス）。along は壁に沿う向き
    if facing[1] == "u":
        s = 1 if facing[0] == "+" else -1
        a = u - s * 0.0
        f.box("ho_steel_white", (min(u, u + s * 0.1), max(u, u + s * 0.1)), (y - h / 2, y + h / 2), (v - w / 2, v + w / 2))
        if shot:
            f.box(film, (u + s * 0.1, u + s * 0.104) if s > 0 else (u - 0.104, u - 0.1), (y - h / 2 + 0.03, y + h / 2 - 0.03), (v - w / 2 + 0.03, v + w / 2 - 0.03))
    else:
        s = 1 if facing[0] == "+" else -1
        f.box("ho_steel_white", (u - w / 2, u + w / 2), (y - h / 2, y + h / 2), (min(v, v + s * 0.1), max(v, v + s * 0.1)))
        if shot:
            f.box(film, (u - w / 2 + 0.03, u + w / 2 - 0.03), (y - h / 2 + 0.03, y + h / 2 - 0.03), (v + s * 0.1, v + s * 0.104) if s > 0 else (v - 0.104, v - 0.1))


def scale(f, cu, cv):
    # 体重計（バネ式）。台と、柱と、目盛りの箱
    f.box("ho_steel_white", (cu - 0.2, cu + 0.2), (0.0, 0.08), (cv - 0.15, cv + 0.15))
    f.box("ho_steel_white", (cu - 0.03, cu + 0.03), (0.08, 1.35), (cv + 0.1, cv + 0.14))
    f.box("ho_porcelain", (cu - 0.1, cu + 0.1), (1.3, 1.5), (cv + 0.04, cv + 0.14))
    f.box("ho_steel_white", (cu - 0.12, cu + 0.12), (0.82, 0.85), (cv + 0.08, cv + 0.26))


def trash(f, cu, cv, r=0.14, h=0.35):
    f.cyl("ho_steel_sash", (cu, 0.0, cv), (cu, h, cv), r, 6)


def clock_on(ctx, f, wall, pos, y=2.25, size=0.3):
    wsign(ctx, f, "ho_clock", wall, pos, y, (size, size), 0.04)


def rack(f, u0, u1, v, y0, y1, ext=0.3, n=3, mat="ho_wood"):
    # 壁の棚（板 n 枚、側板 2 枚）。v は壁の面
    for k in range(n):
        y = y0 + (y1 - y0) * k / max(1, n - 1)
        f.box(mat, (u0, u1), (y, y + 0.025), (v, v + ext))
    for u in (u0, u1 - 0.025):
        f.box(mat, (u, u + 0.025), (y0, y1 + 0.025), (v, v + ext))


def skeleton(f, cu, cv):
    # 骨格標本（スタンドに吊るした等身大の模型）。面を減らして箱と細い円柱で
    f.box("ho_steel_sash", (cu - 0.2, cu + 0.2), (0.0, 0.04), (cv - 0.2, cv + 0.2))
    f.cyl("ho_steel_sash", (cu, 0.04, cv), (cu, 1.75, cv), 0.015, 4)
    f.box("ho_porcelain", (cu - 0.08, cu + 0.08), (1.58, 1.78), (cv - 0.09, cv + 0.09))
    f.box("ho_porcelain", (cu - 0.15, cu + 0.15), (1.12, 1.48), (cv - 0.08, cv + 0.08))
    f.box("ho_porcelain", (cu - 0.13, cu + 0.13), (0.86, 1.1), (cv - 0.06, cv + 0.06))
    for s in (-1, 1):
        f.cyl("ho_porcelain", (cu + s * 0.18, 1.44, cv), (cu + s * 0.22, 0.85, cv + 0.05), 0.016, 4)
        f.cyl("ho_porcelain", (cu + s * 0.07, 0.86, cv), (cu + s * 0.08, 0.05, cv), 0.02, 4)


def waste_pail(f, cu, cv):
    trash(f, cu, cv, 0.15, 0.4)


def bench(f, along, wall, s, a0, a1, d=0.42):
    # 中待合の長椅子（箱 7 個）。along は長い向き（"u" か "v"）、wall は壁の面の座標、s は壁から出る向き
    def B(m, d0, d1, y0, y1, p0=a0, p1=a1):
        lo, hi = sorted((wall + s * d0, wall + s * d1))
        if along == "u":
            f.box(m, (p0, p1), (y0, y1), (lo, hi))
        else:
            f.box(m, (lo, hi), (y0, y1), (p0, p1))
    B("ho_wood", 0.0, d, 0.42, 0.46)
    B("ho_wood", 0.0, 0.05, 0.46, 0.84, a0 + 0.02, a1 - 0.02)
    for p in (a0 + 0.1, a1 - 0.14):
        B("ho_steel_white", 0.04, d - 0.04, 0.0, 0.42, p, p + 0.04)
    for p in (a0, a1 - 0.04):
        B("ho_steel_white", 0.0, d, 0.5, 0.62, p, p + 0.04)


def flyer_on(F, x, z, y, rot=None):
    # 新病院のチラシ（A4）
    F.tilted("ho_op_flyer", (x, y + 0.002, z), (0.21, 0.002, 0.297), (0, rot if rot is not None else rnd.uniform(0, 180), 0))


# ---------------------------------------------------------------- 既定: 作らない部屋は閉じる
@shell.room(building=("OPD", "CEN", "ISO"), maps=MAPS)
def default_closed(ctx):
    if ctx.special:
        return
    ctx.open = False


# ---------------------------------------------------------------- 外来の診察室
def exam_core(ctx, f, dept, couch_pos=True, extra=None, doc_side=1):
    # 診察室の基本: 机と椅子、診察台とカーテン、戸棚、洗面。扉が左の向きで書く
    W, D = ctx.W, ctx.D
    # 机（窓の壁に直角）と医師の椅子、患者の丸椅子
    desk_v(f, 3.2, 3.9, 0.25, 1.85, "near")
    chair(f, 4.5, 1.1, "-u", tilt=rnd.choice((0, 0, 6)))
    stool(f, 2.6, 1.15, fallen=rnd.random() < 0.2)
    # 机の上: 診察券、カルテ立て
    f.box("ho_chart", (3.3, 3.8), (0.756, 0.766), (0.5, 0.8))
    cb(f, "ho_steel_white", 3.55, 1.6, 0.2, 0.12, 0.756, 0.82)
    # 診察台は東の壁沿い。足側にカーテンのレール
    if couch_pos:
        couch(f, W - PART - 0.64, 2.9, 1.9, 0.62, "v", raised=rnd.choice((0, 0, 25)))
        f.box("ho_steel_white", (W - PART - 1.25, W - PART), (ctx.ch - 0.03, ctx.ch), (2.55, 2.58))
        curtain(f, ctx.ch - 0.03, "u", 2.565, (W - PART - 1.25, W - PART - 0.05), rnd.choice((1.7, 1.9, 1.3)), 0.2, 0.7, angle=30)
    # 器具戸棚（北東隅）と洗面
    cabinet_tall(f, W - PART - 0.45, W - PART, 4.9, 5.9, "-u")
    sink(f, 3.5, ctx.D - PART, -1)
    # 西の壁: フィルムのライトボックス、時計は戸の上
    lightbox(f, PART, 1.45, 3.2, rnd.choice(("ho_op_xray_chest", "ho_op_xray_chest", "ho_op_xray_hand")), facing="+u")
    if extra:
        extra()


def exam_finish(ctx, wallu="u0"):
    wear(ctx, papers_n=rnd.randint(2, 5), tiles=rnd.randint(1, 3), curls=rnd.randint(1, 3))


def S(**kw):
    # 外来棟の部屋の登録（地図 opd、名前と階で絞る）
    return shell.room(maps=MAPS, building="OPD", **kw)


@S(name="外科", floor="1F")
def surgery_1f(ctx):
    f = start(ctx, curtains=True)
    W, D = ctx.W, ctx.D

    def extra():
        # 処置用の台車（ステンレスの盆と鉗子）と、床に落ちたガーゼ缶
        cb(f, "ho_stainless", 2.4, 3.3, 0.5, 0.36, 0.78, 0.8)
        f.box("ho_steel_white", (2.17, 2.2), (0.0, 0.78), (3.13, 3.17))
        f.box("ho_steel_white", (2.6, 2.63), (0.0, 0.78), (3.13, 3.17))
        f.box("ho_steel_white", (2.17, 2.63), (0.3, 0.32), (3.13, 3.47))
        f.cyl("ho_stainless", (2.3, 0.8, 3.25), (2.3, 0.95, 3.25), 0.07, 6)
        # 診察用のスタンドライト（足つき）
        f.cyl("ho_steel_sash", (W - 1.2, 0.0, 3.2), (W - 1.2, 1.6, 3.2), 0.015, 4)
        f.box("ho_steel_white", (W - 1.45, W - 0.95), (0.0, 0.03), (2.95, 3.45))
        f.cyl("ho_steel_white", (W - 1.2, 1.6, 3.2), (W - 1.2, 1.78, 3.2), 0.16, 8)
    exam_core(ctx, f, "外科", extra=extra)
    wsign(ctx, ctx.f, "ho_op_poster_tb", "u0", 5.3, 1.7, (0.45, 0.64))
    exam_finish(ctx)


# ---------------------------------------------------------------- 玄関まわり（見どころ 0）
@S(name="風除室", floor="1F")
def vestibule(ctx):
    ctx.open = True
    ctx.window_curtains = False
    ctx.wet = 0.12
    f, W, D = ctx.f, ctx.W, ctx.D
    # 南の外壁の大きな開口。4 枚引きのガラス戸は、西の 1 枚が外れて開いたまま、残りは片側に寄っている
    f.box("ho_steel_sash", (0.2, 5.8), (2.18, 2.26), (0.04, 0.12))
    for u in (0.2, 5.74):
        f.box("ho_steel_sash", (u, u + 0.06), (0, 2.26), (0.04, 0.12))
    for u in (2.2, 3.5):
        f.box("ho_steel_sash", (u, u + 0.05), (0, 2.18), (0.07, 0.11))
        f.box("ho_glass", (u + 0.05, u + 1.25), (0.35, 2.1), (0.085, 0.092)) if u == 2.2 else None
    # 外れて開いた戸（枠だけ。ガラスは割れて床に）
    ang = 62
    for (du, dy0, dy1, w, h) in ((0, 0, 2.1, 0.05, 2.1), (1.2, 0, 2.1, 0.05, 2.1)):
        a = math.radians(ang)
        f.tilted("ho_steel_sash", (0.45 + du * math.cos(a) * 0.9, 1.05, 0.45 + du * math.sin(a) * 0.9), (w, 2.1, 0.05), (0, -ang, 0))
    f.tilted("ho_steel_sash", (0.45 + 0.55 * math.cos(math.radians(ang)), 0.05, 0.45 + 0.55 * math.sin(math.radians(ang))), (1.2, 0.1, 0.05), (0, -ang, 0))
    f.tilted("ho_steel_sash", (0.45 + 0.55 * math.cos(math.radians(ang)), 2.08, 0.45 + 0.55 * math.sin(math.radians(ang))), (1.2, 0.05, 0.05), (0, -ang, 0))
    glass_bits(f, (0.3, 5.6), (0.2, 2.0), 4)
    ctx.hole = (2.1, 3.9, 3.0, 4.8)
    # 玄関マットと、吹き込んだ落ち葉
    f.box("ho_blanket", (1.1, 4.9), (0.002, 0.016), (1.3, 2.7))
    for _ in range(6):
        u, v = rnd.uniform(0.4, 5.6), rnd.uniform(0.3, 2.4)
        f.box("ho_leaves", (u, u + rnd.uniform(0.2, 0.5)), (0.002, 0.012), (v, v + rnd.uniform(0.15, 0.4)))
    # 傘立て（針金の籠）と、傘が 1 本
    f.box("ho_steel_sash", (5.25, 5.7), (0.0, 0.5), (5.0, 5.4))
    f.cyl("ho_steel_sash", (5.6, 0.3, 5.1), (5.1, 0.92, 5.3), 0.014, 4)
    # 西の壁に掲示板。閉院のお知らせ、受付時間、貼り紙
    f.box("ho_wood", (PART, PART + 0.03), (1.15, 2.15), (1.0, 3.8))
    f.box("ho_curtain", (PART + 0.03, PART + 0.036), (1.19, 2.11), (1.04, 3.76))
    f.box("ho_op_notice", (PART + 0.036, PART + 0.04), (1.25, 1.95), (1.15, 1.7))
    f.box("ho_op_board_hours", (PART + 0.036, PART + 0.04), (1.35, 1.95), (1.85, 2.7))
    f.box("ho_op_poster_hands", (PART + 0.036, PART + 0.04), (1.3, 1.9), (2.85, 3.45))
    # 東の壁の下に掲示用の長椅子
    bench(f, "v", W - PART, -1, 1.2, 3.9)
    flyer_on(f, 5.45, 2.5, 0.465, 20)
    flyer_on(f, 5.5, 3.3, 0.465, 75)
    flyer_on(f, 2.0, 4.3, 0.0, 130)
    papers(f, (0.6, 5.4), (3.0, 5.8), 3)
    missing_tiles(f, (PART, W - PART), (0, D - PART), 3, 1)
    # 天井: 吹き込む雨で 1 枚落ちた


@S(name="玄関ホール", floor="1F")
def entrance_hall(ctx):
    # u = 0 が東の壁（x42）、u = W が西の壁（x36）、v = 0 が北（中央廊下へ）、v = D が南（外来の中廊下へ）
    ctx.open = True
    ctx.window_curtains = False
    ctx.wet = 0.1
    f, W, D, ch = ctx.f, ctx.W, ctx.D, ctx.ch
    uw = W - PART
    # 西の壁: 総合受付のカウンターと、その上に開院式の写真
    cu0, cu1 = 4.25, 4.9
    f.box("ho_wood", (cu0 - 0.02, cu1 + 0.02), (1.0, 1.04), (1.3, 4.9))
    f.box("ho_steel_white", (cu0, cu1), (0.0, 1.0), (1.3, 4.9))
    f.box("ho_wall_low", (cu0 - 0.012, cu0), (0.12, 0.95), (1.4, 4.8))
    for v in (1.3, 4.86):
        f.box("ho_wood", (cu0, cu1), (1.04, 1.12), (v, v + 0.04))
    f.box("ho_op_n_recv", (cu0 + 0.1, cu0 + 0.14), (1.04, 1.3), (2.7, 3.4))
    # カウンターの中: 事務机と椅子、ファイル棚、電話
    desk_v(f, 5.2, 5.9, 1.6, 4.1, "far")
    chair(f, 4.8, 2.4, "-u", tilt=6)
    chair(f, 4.7, 3.6, "-u", fallen=True)
    f.box("ho_steel_white", (uw - 0.45, uw), (0.0, 1.1), (4.3, 5.7))
    f.box("ho_op_files", (uw - 0.452, uw - 0.44), (0.5, 1.05), (4.34, 5.66))
    f.box("ho_op_files", (uw - 0.452, uw - 0.44), (0.1, 0.45), (4.34, 5.66))
    cb(f, "ho_steel_white", 5.5, 2.0, 0.22, 0.2, 0.756, 0.85)     # 電話
    f.box("ho_chart", (5.4, 5.8), (0.756, 0.762), (2.7, 3.0))
    # 開院式の写真（額）と、電気の止まった時計
    framed(ctx, f, "ho_op_photo_open", "uW", 3.1, 1.95, (1.62, 1.2))
    wsign(ctx, f, "ho_clock", "uW", 4.95, 2.12, (0.32, 0.32), 0.04)
    # 東の壁: 外来案内板、受付時間、新病院のポスター。下に長椅子
    framed(ctx, f, "ho_op_board_guide", "u0", 2.1, 1.78, (1.2, 0.8), frame="ho_steel_sash")
    framed(ctx, f, "ho_op_board_hours", "u0", 3.55, 1.75, (0.8, 0.56))
    framed(ctx, f, "ho_op_flyer", "u0", 4.7, 1.72, (0.5, 0.707))
    bench(f, "v", PART, 1, 0.5, 3.3)
    bench(f, "v", PART, 1, 3.6, 6.1)
    flyer_on(f, 0.35, 1.2, 0.465, 15)
    flyer_on(f, 0.38, 4.6, 0.465, 100)
    # 公衆電話（緑）と、ごみ入れ、枯れた観葉植物
    f.box("ho_wall_low", (uw - 0.2, uw), (1.05, 1.5), (0.7, 1.05))
    f.box("ho_steel_white", (uw - 0.2, uw), (0.95, 1.05), (0.7, 1.05))
    f.cyl("ho_porcelain", (5.45, 0.0, 0.5), (5.45, 0.55, 0.5), 0.22, 8)
    for k in range(4):
        a = k * 1.7
        f.cyl("ho_leaves", (5.45, 0.5, 0.5), (5.45 + 0.28 * math.cos(a), 1.0 + 0.1 * k, 0.5 + 0.28 * math.sin(a)), 0.012, 4)
    trash(f, 0.5, 6.0, 0.18, 0.5)
    # 床: 散った新病院のチラシ
    for _ in range(4):
        flyer_on(f, rnd.uniform(1.0, 3.8), rnd.uniform(0.6, 6.0), 0.0)
    papers(f, (1.0, 3.8), (0.6, 6.0), 3)
    missing_tiles(f, (PART, W - PART), (0, D - PART), 4, 1)
    wear(ctx, 0, 0, 3, 1)


def service_window(ctx, f, u0, u1, plate=None):
    # 中廊下に面した受付・会計の窓口。壁の開口（下 0.95、上 2.1）に木のカウンターと枠。廊下側に札
    ctx.holes.append(("vD", u0, u1, 0.95, 2.1))
    D = ctx.D
    f.box("ho_wood", (u0 - 0.04, u1 + 0.04), (0.95, 0.99), (D - 0.2, D + 0.2))
    f.box("ho_steel_sash", (u0, u1), (2.1, 2.14), (D - PART - 0.02, D + PART + 0.02))
    for u in (u0 - 0.04, u1):
        f.box("ho_steel_sash", (u, u + 0.04), (0.99, 2.14), (D - PART - 0.02, D + PART + 0.02))
    # 窓口を仕切る柱（3 つの窓口）
    n = max(1, round((u1 - u0) / 1.5))
    for k in range(1, n):
        u = u0 + (u1 - u0) * k / n
        f.box("ho_steel_sash", (u - 0.02, u + 0.02), (0.99, 2.1), (D - PART - 0.02, D + PART + 0.02))


@S(name="受付", floor="1F")
def reception_1f(ctx):
    f = start(ctx, curtains=False)
    W, D = ctx.W, ctx.D
    service_window(ctx, f, 2.5, 5.6)
    # 窓口の内側: 長い机 2 台と事務椅子
    desk(f, 2.4, 5.7, 4.3, 5.0, "B")
    chair(f, 3.4, 3.7, "+v", tilt=5)
    chair(f, 5.1, 3.9, "+v", fallen=True)
    # 診察券の箱と、スタンプ台、電話
    cb(f, "ho_porcelain", 2.8, 4.65, 0.3, 0.2, 0.756, 0.84)
    cb(f, "ho_steel_white", 4.4, 4.7, 0.22, 0.2, 0.756, 0.85)
    f.box("ho_chart", (3.4, 3.9), (0.756, 0.762), (4.4, 4.7))
    # 西の壁: カルテ棚（紙ばさみの背）。東の壁: 診察券ラックと書類棚
    f.box("ho_steel_white", (PART, PART + 0.4), (0.0, 1.9), (0.4, 3.6))
    for y in (0.15, 0.75, 1.35):
        f.box("ho_op_files", (PART + 0.4, PART + 0.412), (y, y + 0.5), (0.45, 3.55))
    f.box("ho_steel_white", (W - PART - 0.4, W - PART), (0.0, 1.9), (0.6, 2.6))
    f.box("ho_op_files", (W - PART - 0.412, W - PART - 0.4), (0.15, 1.8), (0.65, 2.55))
    # 壁の掲示: 受付の時間、診療科の案内、保険証の貼り紙
    wsign(ctx, f, "ho_op_board_hours", "u0", 5.0, 1.65, (0.72, 0.5))
    wsign(ctx, f, "ho_calendar", "uW", 4.6, 1.7, (0.36, 0.36))
    clock_on(ctx, f, "vD", 5.0, 2.3, 0.28)
    wear(ctx, 4, 2, 3, 1, region=((0.8, W - 0.8), (0.5, 4.0)))


@S(name="会計", floor="1F")
def accounting_1f(ctx):
    f = start(ctx, curtains=False)
    W, D = ctx.W, ctx.D
    service_window(ctx, f, 2.5, 5.6)
    desk(f, 2.4, 4.1, 4.3, 5.0, "L")
    desk(f, 4.3, 5.7, 4.3, 5.0, "R")
    chair(f, 3.2, 3.7, "+v")
    chair(f, 5.0, 3.5, "+v", tilt=6)
    # レジスターと領収書のプリンタ、計算機
    cb(f, "ho_steel_white", 3.0, 4.65, 0.38, 0.34, 0.756, 0.98)
    f.box("ho_stainless", (2.82, 3.18), (0.98, 1.0), (4.5, 4.8))
    cb(f, "ho_steel_sash", 4.9, 4.65, 0.36, 0.3, 0.756, 0.85)
    f.box("ho_porcelain", (4.2, 4.45), (0.756, 0.79), (4.5, 4.7))
    # 金庫と帳簿棚
    f.box("ho_steel_white", (PART, PART + 0.6), (0.0, 0.9), (0.4, 1.1))
    f.box("ho_stainless", (PART + 0.6, PART + 0.612), (0.5, 0.75), (0.65, 0.85))
    f.box("ho_steel_white", (PART, PART + 0.4), (0.0, 1.9), (1.5, 3.8))
    for y in (0.15, 0.75, 1.35):
        f.box("ho_op_files", (PART + 0.4, PART + 0.412), (y, y + 0.5), (1.55, 3.75))
    # 順番の番号札の箱と、呼び出しの板（廊下側は札で、ここは裏）
    f.box("ho_wood", (W - PART - 0.15, W - PART), (1.4, 1.7), (3.0, 3.6))
    wsign(ctx, f, "ho_calendar", "uW", 1.8, 1.65, (0.36, 0.36))
    wear(ctx, 4, 2, 3, 1, region=((0.8, W - 0.8), (0.5, 4.0)))


@S(name="薬局", floor="1F")
def pharmacy(ctx):
    # 北列。u は西から東へ逆（u = 36 - x）。扉は u 10〜11.2（x25）の端。窓口は廊下側
    ctx.open = True
    ctx.window_curtains = False
    ctx.radiators = False
    ctx.wet = 0.1
    f, W, D = ctx.f, ctx.W, ctx.D          # W = 12
    service_window(ctx, f, 3.0, 8.6)
    # 調剤台（島）と、天秤、分包機
    f.box("ho_wood", (2.8, 8.2), (0.84, 0.88), (2.3, 3.1))
    f.box("ho_steel_white", (2.9, 8.1), (0.0, 0.84), (2.4, 3.0))
    cb(f, "ho_steel_white", 4.0, 2.7, 0.5, 0.4, 0.88, 1.18)
    f.box("ho_porcelain", (3.8, 4.2), (1.18, 1.22), (2.55, 2.85))
    cb(f, "ho_porcelain", 6.2, 2.7, 0.32, 0.3, 0.88, 1.0)
    cb(f, "ho_steel_sash", 7.2, 2.7, 0.4, 0.34, 0.88, 1.12)
    f.cyl("ho_porcelain", (5.2, 0.88, 2.7), (5.2, 0.94, 2.7), 0.1, 8)
    # 窓口の内側の机と、背の高い薬品棚（東西の壁）
    desk(f, 3.2, 8.4, 4.2, 4.9, "B")
    chair(f, 4.5, 3.6, "+v", tilt=5)
    for (u0, u1) in ((PART, PART + 0.45), (W - PART - 0.45, W - PART)):
        f.box("ho_steel_white", (u0, u1), (0.0, 1.95), (0.4, 5.6))
    for y in (0.3, 0.8, 1.3, 1.75):
        f.box("ho_op_bottles", (PART + 0.45, PART + 0.462), (y, y + 0.34), (0.45, 5.55))
        f.box("ho_op_bottles", (W - PART - 0.462, W - PART - 0.45), (y, y + 0.34), (0.45, 5.55))
    # 北の壁: 流しと冷蔵庫、粉薬の棚
    f.box("ho_steel_white", (9.6, 10.5), (0.0, 1.6), (0.25, 0.95))
    f.box("ho_steel_sash", (9.6, 10.5), (1.0, 1.04), (0.22, 0.25))
    f.box("ho_stainless", (5.5, 8.6), (0.84, 0.88), (0.2, 0.75))
    f.box("ho_steel_white", (5.5, 8.6), (0.0, 0.84), (0.25, 0.7))
    f.box("ho_porcelain", (6.6, 7.2), (0.88, 0.96), (0.35, 0.65))
    # 床に: 薬びんと、割れたびん、散った処方箋
    for _ in range(4):
        u, v = rnd.uniform(1.2, 8.8), rnd.uniform(1.2, 2.0)
        f.box("ho_leaves", (u, u + 0.08), (0.002, 0.16), (v, v + 0.08))
    glass_bits(f, (1.5, 8.5), (3.3, 5.8), 3)
    wsign(ctx, f, "ho_calendar", "u0", 5.6, 1.65, (0.36, 0.36))
    wear(ctx, 5, 3, 4, 1, region=((1.0, 9.0), (0.8, 5.8)))


@S(name="小児科待合", floor="1F")
def pediatric_waiting(ctx):
    # 西の壁（x0）の戸から外の小児入口に通じる。u = x - 0.2、v = z + 31.8
    ctx.open = True
    ctx.window_curtains = True
    ctx.wet = 0.1
    f, W, D = ctx.f, ctx.W, ctx.D
    # 子どもの低い長椅子（窓の下）と、親の長椅子（東の壁）
    bench(f, "u", 0.0, 1, 0.5, 2.5, 0.3)
    bench(f, "v", W - PART, -1, 3.6, 6.1)
    # 低い絵本棚（紙ばさみの背を絵本に見立てる）と、おもちゃの積み木
    f.box("ho_wood", (PART, PART + 0.3), (0.0, 0.7), (0.5, 2.3))
    f.box("ho_op_files", (PART + 0.3, PART + 0.312), (0.1, 0.65), (0.55, 2.25))
    for k, (m, du, dv) in enumerate((("ho_red", 1.2, 4.6), ("ho_mattress", 1.5, 4.7), ("ho_blanket", 1.35, 4.4), ("ho_curtain", 2.6, 4.9),
                                   ("ho_red", 3.1, 5.2), ("ho_mattress", 2.2, 5.6))):
        s = 0.16 + 0.04 * (k % 3)
        f.tilted(m, (du, s / 2, dv), (s, s, s), (0, rnd.uniform(0, 70), 0))
    # すべり台（鉄の脚、赤い板）
    f.box("ho_red", (3.9, 4.5), (0.45, 0.5), (1.1, 1.5))
    f.box("ho_steel_white", (3.9, 3.94), (0.0, 0.5), (1.1, 1.14))
    f.box("ho_steel_white", (4.46, 4.5), (0.0, 0.5), (1.1, 1.14))
    f.tilted("ho_red", (4.2, 0.28, 2.0), (0.6, 0.03, 1.2), (-24, 0, 0))
    # 空の水槽（台の上）
    f.box("ho_wood", (4.5, 5.5), (0.0, 0.75), (4.4, 5.0))
    f.box("ho_glass", (4.58, 5.42), (0.75, 1.15), (4.46, 4.94))
    f.box("ho_leaves", (4.62, 5.38), (0.752, 0.78), (4.5, 4.9))
    # 壁の絵: うがい・てあらいのポスター、時計
    wsign(ctx, f, "ho_op_poster_hands", "u0", 3.3, 1.55, (0.5, 0.7))
    wsign(ctx, f, "ho_clock", "uW", 1.5, 2.2, (0.3, 0.3), 0.04)
    wear(ctx, 3, 3, 3, 1)


@S(name="小児科", floor="1F")
def pediatrics(ctx):
    f = start(ctx, curtains=True)
    W, D = ctx.W, ctx.D

    def extra():
        # 乳児用の体重計と、ベビーベッド
        f.box("ho_steel_white", (5.0, 5.7), (0.0, 0.1), (0.4, 0.8))
        f.box("ho_stainless", (5.05, 5.65), (0.1, 0.16), (0.45, 0.75))
        f.box("ho_steel_white", (5.0, 5.7), (0.16, 0.4), (0.4, 0.44))
        f.box("ho_steel_white", (5.0, 5.7), (0.16, 0.4), (0.76, 0.8))
        f.box("ho_steel_white", (1.0, 1.04), (0.0, 0.9), (4.7, 5.9))
        f.box("ho_steel_white", (1.9, 1.94), (0.0, 0.9), (4.7, 5.9))
        f.box("ho_mattress", (1.04, 1.9), (0.45, 0.55), (4.75, 5.85))
        for v in (4.72, 5.6, 5.88):
            f.box("ho_steel_white", (1.0, 1.94), (0.55, 0.95), (v - 0.015, v + 0.015))
        # 身長計
        f.box("ho_wood", (3.6, 3.65), (0.0, 1.4), (5.7, 5.9))
    exam_core(ctx, f, "小児科", extra=extra)
    wsign(ctx, ctx.f, "ho_op_poster_hands", "u0", 5.0, 1.55, (0.5, 0.7))
    exam_finish(ctx)


@S(name="内科1", floor="1F")
def internal_1(ctx):
    f = start(ctx, curtains=True)
    W, D = ctx.W, ctx.D

    def extra():
        # 血圧計（水銀）のスタンドと、体重計
        f.cyl("ho_steel_sash", (W - 1.4, 0.0, 1.0), (W - 1.4, 1.25, 1.0), 0.012, 4)
        f.box("ho_steel_white", (W - 1.58, W - 1.22), (0.0, 0.03), (0.82, 1.18))
        f.box("ho_steel_white", (W - 1.5, W - 1.3), (1.25, 1.5), (0.95, 1.05))
        scale(f, W - 0.7, 0.8)
    exam_core(ctx, f, "内科", extra=extra)
    wsign(ctx, ctx.f, "ho_op_poster_tb", "u0", 5.2, 1.65, (0.45, 0.64))
    exam_finish(ctx)


@S(name="整形外科", floor="1F")
def orthopedics(ctx):
    f = start(ctx, curtains=True)
    W, D = ctx.W, ctx.D

    def extra():
        # 骨格標本と、2 枚掛けのライトボックス、牽引の台
        skeleton(f, W - 0.7, 0.8)
        f.box("ho_steel_white", (1.8, 1.84), (0.0, 1.5), (4.5, 4.54))
        f.box("ho_steel_white", (1.8, 2.7), (1.5, 1.54), (4.5, 4.54))
        f.cyl("ho_stainless", (2.4, 1.5, 4.52), (2.4, 1.0, 4.52), 0.02, 4)
        f.box("ho_stainless", (2.3, 2.5), (0.95, 1.0), (4.47, 4.57))
        f.box("ho_steel_white", (1.8, 2.7), (0.0, 0.05), (4.4, 4.7))
    exam_core(ctx, f, "整形外科", extra=extra)
    lightbox(f, PART, 1.45, 4.4, "ho_op_xray_hand", facing="+u", shot=True)
    exam_finish(ctx)


@S(name="放射線救急へ", floor="1F")
def to_radiology(ctx):
    # 外来の中廊下から中央診療棟へ抜ける玄関のような広間。北（v=0）が中央診療棟の廊下
    ctx.open = True
    ctx.window_curtains = False
    ctx.wet = 0.1
    f, W, D, ch = ctx.f, ctx.W, ctx.D, ctx.ch
    # 天井から吊った案内板と、床の担架
    for u in (1.5, 4.5):
        f.cyl("ho_steel_sash", (u, ch - 0.0, 3.2), (u, ch - 0.55, 3.2), 0.008, 4)
    f.box("ho_op_sign_rad", (1.2, 4.8), (ch - 1.15, ch - 0.55), (3.18, 3.22))
    # 担架（キャンバスの布を張った）と、置き去りの毛布
    f.box("ho_steel_white", (0.6, 0.64), (0.0, 0.42), (1.0, 1.04))
    f.box("ho_steel_white", (1.36, 1.4), (0.0, 0.42), (1.0, 1.04))
    f.box("ho_steel_white", (0.6, 0.64), (0.0, 0.42), (2.9, 2.94))
    f.box("ho_steel_white", (1.36, 1.4), (0.0, 0.42), (2.9, 2.94))
    f.box("ho_blanket", (0.62, 1.38), (0.42, 0.47), (0.9, 3.0))
    f.box("ho_steel_white", (0.55, 1.45), (0.46, 0.49), (0.86, 0.9))
    f.box("ho_steel_white", (0.55, 1.45), (0.46, 0.49), (3.0, 3.04))
    # 壁の消火器と消火栓
    f.cyl("ho_red", (W - 0.2, 0.2, 5.8), (W - 0.2, 0.75, 5.8), 0.08, 8)
    f.box("ho_hydrant", (W - PART - 0.012, W - PART), (1.0, 1.6), (4.6, 5.2))
    bench(f, "v", PART, 1, 4.2, 6.1)
    papers(f, (1.0, 5.0), (0.8, 6.0), 4)
    missing_tiles(f, (PART, W - PART), (0, D - PART), 3, 1)


# ================================================================ 中央診療棟 1F: 放射線と救急
def C(**kw):
    return shell.room(maps=MAPS, building="CEN", **kw)


def xray_tube(f, cu, cv, ch, along="v", h=1.55):
    # 天井レールから下がる X 線管球（コリメータ付き）
    f.box("ho_steel_white", (cu - 0.05, cu + 0.05), (ch - 0.08, ch), (cv - 1.0, cv + 1.0)) if along == "v" else None
    f.cyl("ho_steel_white", (cu, ch - 0.08, cv), (cu, h + 0.32, cv), 0.05, 6)
    f.box("ho_steel_white", (cu - 0.2, cu + 0.2), (h, h + 0.32), (cv - 0.14, cv + 0.14))
    f.box("ho_stainless", (cu - 0.14, cu + 0.14), (h - 0.16, h), (cv - 0.12, cv + 0.12))
    f.box("ho_steel_sash", (cu - 0.1, cu + 0.1), (h - 0.17, h - 0.16), (cv - 0.08, cv + 0.08))


def lead_apron(f, u, y, v, along="v", n=2):
    # 壁の鉤にかかった鉛エプロン（暗灰色）
    for k in range(n):
        vv = v + k * 0.55
        f.box("ho_steel_sash", (u, u + 0.02), (1.65, 1.7), (vv - 0.18, vv + 0.18))
        f.box("ho_slab", (u + 0.01, u + 0.045), (y - 0.1, y + 0.55), (vv - 0.2, vv + 0.2))


@C(name="X線撮影室", floor="1F")
def xray_room(ctx):
    f = start(ctx, curtains=False)
    W, D, ch = ctx.W, ctx.D, ctx.ch
    ctx.lining = False
    ctx.holes.append(("u0", 5.4, 7.4, 1.0, 2.0))
    # 撮影台: 台の脚とスライドする天板
    f.box("ho_steel_white", (2.0, 2.7), (0.0, 0.1), (3.0, 4.8))
    f.box("ho_steel_white", (2.2, 2.5), (0.1, 0.75), (3.5, 4.3))
    f.box("ho_steel_white", (1.95, 2.75), (0.75, 0.8), (2.4, 5.4))
    f.box("ho_mattress", (2.0, 2.7), (0.8, 0.86), (2.5, 5.3))
    f.box("ho_stainless", (1.95, 2.0), (0.8, 0.88), (2.4, 5.4))
    f.box("ho_stainless", (2.7, 2.75), (0.8, 0.88), (2.4, 5.4))
    xray_tube(f, 2.35, 3.9, ch, "v")
    # 立位撮影台（壁際のスタンド）と、東の鉛エプロン
    f.box("ho_steel_white", (3.9, 4.6), (0.0, 0.06), (0.4, 0.9))
    f.box("ho_steel_white", (4.0, 4.5), (0.06, 2.0), (0.5, 0.58))
    f.box("ho_stainless", (4.05, 4.45), (0.7, 1.5), (0.58, 0.64))
    lead_apron(f, PART, 1.0, 5.6)
    # 戸の上の「撮影中」の灯
    f.box("ho_op_sign_surgery", (1.9, 2.5), (2.18, 2.38), (D - PART - 0.04, D - PART))
    # カセッテの棚と、置き去りのフィルム
    f.box("ho_steel_white", (W - PART - 0.4, W - PART), (0.0, 1.0), (1.2, 2.4))
    for k in range(3):
        f.box("ho_baseboard", (W - PART - 0.38, W - PART - 0.3), (0.1 + 0.3 * k, 0.35 + 0.3 * k), (1.25, 2.35))
    paper(f, 1.4, 3.5, 40, "ho_op_xray_chest", 0.0)
    lightbox(f, W - PART, 1.5, 3.6, "ho_op_xray_chest", facing="-u", shot=True)
    clock_on(ctx, ctx.f, "vD", 3.5, 2.3, 0.28)
    wear(ctx, 2, 3, 3, 1)


@C(name="操作室", floor="1F")
def xray_control(ctx):
    f = start(ctx, curtains=False)
    W, D = ctx.W, ctx.D
    # 操作卓（制御盤、つまみ）と椅子。窓（撮影室との間）に向く
    f.box("ho_steel_white", (0.5, 2.5), (0.0, 0.8), (6.0, 7.3))
    f.box("ho_stainless", (0.5, 2.5), (0.8, 0.83), (5.95, 7.35))
    f.box("ho_baseboard", (0.7, 2.3), (0.83, 1.18), (7.0, 7.3))
    f.box("ho_steel_sash", (0.9, 1.5), (0.83, 0.92), (6.2, 6.7))
    f.box("ho_porcelain", (1.7, 2.1), (0.83, 0.9), (6.3, 6.6))
    chair(f, 1.5, 5.4, "+v", tilt=8)
    chair(f, 2.4, 4.0, "-v", fallen=True)
    # 現像したフィルムの掛け干し
    f.box("ho_steel_sash", (PART, PART + 0.03), (1.6, 1.64), (1.0, 4.0))
    for v in (1.4, 2.4, 3.4):
        f.box("ho_op_xray_chest", (PART + 0.03, PART + 0.036), (0.9, 1.6), (v - 0.2, v + 0.2))
    wear(ctx, 3, 2, 2, 1)


@C(name="透視室", floor="1F")
def fluoro_room(ctx):
    f = start(ctx, curtains=False)
    W, D, ch = ctx.W, ctx.D, ctx.ch
    # 透視台: 起こした台に、アームの上の管球とスクリーン
    f.box("ho_steel_white", (1.6, 2.6), (0.0, 0.12), (3.4, 5.4))
    f.box("ho_steel_white", (1.9, 2.3), (0.12, 0.9), (3.9, 4.9))
    f.box("ho_mattress", (1.7, 2.5), (0.9, 0.97), (2.8, 5.5))
    f.box("ho_steel_white", (1.8, 2.4), (1.05, 1.9), (5.6, 5.72))
    f.box("ho_baseboard", (1.85, 2.35), (1.15, 1.75), (5.52, 5.6))
    f.box("ho_steel_white", (1.9, 2.3), (0.97, 1.0), (3.2, 3.6))
    f.cyl("ho_steel_white", (2.1, 0.97, 3.4), (2.1, 0.5, 3.4), 0.05, 6)
    # バリウムの紙コップと、鉛のついたて
    f.box("ho_slab", (3.3, 3.45), (0.0, 1.85), (1.0, 2.3))
    cb(f, "ho_porcelain", 4.2, 6.0, 0.15, 0.15, 0.0, 0.3)
    lead_apron(f, W - PART - 0.04, 0.9, 1.2, n=3)
    lightbox(f, PART, 1.5, 3.3, "ho_op_xray_chest", facing="+u", shot=True)
    wear(ctx, 3, 2, 2, 1)


def gas_cylinder(f, cu, cv, kind="o2", h=1.1):
    # 酸素（黒）と笑気（灰青）のボンベ
    m = "ho_baseboard" if kind == "o2" else "ho_mattress"
    f.cyl(m, (cu, 0.0, cv), (cu, h, cv), 0.07, 6)
    f.cyl("ho_steel_sash", (cu, h, cv), (cu, h + 0.07, cv), 0.03, 4)


def stretcher(f, cu, cv, along="v", raised=0.0, sheet=True, wheels=True):
    # ストレッチャー（脚付きの担架台）。長さ 1.9、幅 0.62、天板 0.7
    if along == "v":
        us, vs = (cu - 0.31, cu + 0.31), (cv - 0.95, cv + 0.95)
        for v in (vs[0] + 0.1, vs[1] - 0.1):
            f.box("ho_steel_white", (us[0] + 0.04, us[1] - 0.04), (0.1, 0.62), (v - 0.02, v + 0.02))
            f.box("ho_baseboard", (us[0] + 0.02, us[1] - 0.02), (0.0, 0.1), (v - 0.04, v + 0.04))
        f.box("ho_steel_white", (us[0] + 0.1, us[1] - 0.1), (0.3, 0.34), vs)
        f.box("ho_steel_white", us, (0.62, 0.68), vs)
        if sheet:
            f.box("ho_blanket", (us[0] + 0.02, us[1] - 0.02), (0.68, 0.74), (vs[0] + 0.05, vs[1] - 0.05))
    else:
        us, vs = (cu - 0.95, cu + 0.95), (cv - 0.31, cv + 0.31)
        for u in (us[0] + 0.1, us[1] - 0.1):
            f.box("ho_steel_white", (u - 0.02, u + 0.02), (0.1, 0.62), (vs[0] + 0.04, vs[1] - 0.04))
            f.box("ho_baseboard", (u - 0.04, u + 0.04), (0.0, 0.1), (vs[0] + 0.02, vs[1] - 0.02))
        f.box("ho_steel_white", (us[0] + 0.1, us[1] - 0.1), (0.3, 0.34), (vs[0] + 0.1, vs[1] - 0.1))
        f.box("ho_steel_white", us, (0.62, 0.68), vs)
        if sheet:
            f.box("ho_blanket", (us[0] + 0.05, us[1] - 0.05), (0.68, 0.74), (vs[0] + 0.02, vs[1] - 0.02))


@C(name="救急処置室", floor="1F")
def emergency_room(ctx):
    f = start(ctx, curtains=False)
    W, D, ch = ctx.W, ctx.D, ctx.ch
    ctx.lining = False
    ctx.wet = 0.18
    # 処置台 2 台（ストレッチャーと、固定の処置台）
    stretcher(f, 1.9, 6.2, "v", sheet=True)
    stretcher(f, 4.0, 5.2, "v", sheet=False)
    # 無影灯（天井から 1 つ）
    f.cyl("ho_steel_white", (1.9, ch, 6.2), (1.9, ch - 0.42, 6.2), 0.04, 6)
    f.cyl("ho_steel_white", (1.9, ch - 0.45, 6.2), (1.9, ch - 0.55, 6.2), 0.36, 12)
    # 壁面: 酸素・吸引の配管のユニットと、ボンベ、救急カート
    f.box("ho_steel_white", (PART, PART + 0.08), (1.0, 1.9), (4.0, 7.0))
    for v in (4.6, 5.5, 6.4):
        f.box("ho_stainless", (PART + 0.08, PART + 0.1), (1.35, 1.5), (v - 0.1, v + 0.1))
    gas_cylinder(f, 0.5, 8.3, "o2")
    gas_cylinder(f, 0.7, 8.4, "n2o", 1.0)
    f.box("ho_steel_white", (0.3, 0.9), (0.0, 0.85), (9.6, 10.3))
    f.box("ho_stainless", (0.3, 0.9), (0.85, 0.88), (9.6, 10.3))
    for y in (0.2, 0.45, 0.7):
        f.box("ho_stainless", (0.9, 0.915), (y, y + 0.18), (9.7, 10.2))
    cb(f, "ho_baseboard", 0.5, 9.95, 0.3, 0.4, 0.88, 1.05)           # 除細動器
    # 洗浄用の流しと、器具戸棚、点滴台
    f.box("ho_steel_white", (W - PART - 0.5, W - PART), (0.0, 0.85), (6.0, 8.0))
    f.box("ho_stainless", (W - PART - 0.5, W - PART), (0.85, 0.88), (6.0, 8.0))
    cabinet_tall(f, W - PART - 0.45, W - PART, 8.4, 10.0, "-u")
    iv_stand(f, 2.7, 6.0)
    iv_stand(f, 4.6, 6.4, fallen_to=(3.4, 7.2))
    # 床: ガーゼと血の跡（茶色のしみ）、倒れた丸椅子
    stool(f, 3.3, 8.2, fallen=True)
    for _ in range(5):
        u, v = rnd.uniform(1.0, 5.0), rnd.uniform(3.0, 10.0)
        f.box("ho_ceiling_wet", (u, u + 0.12), (0.002, 0.012), (v, v + 0.12))
    wear(ctx, 4, 3, 3, 1, region=((1.0, 5.0), (1.0, 10.0)))


@C(name="当直医", floor="1F")
def duty_room(ctx):
    f = start(ctx, curtains=False)
    W, D = ctx.W, ctx.D
    # 二段ベッドの下だけ。布団は畳んだまま
    f.box("ho_steel_white", (PART + 0.02, PART + 0.06), (0.0, 1.8), (1.0, 1.04))
    f.box("ho_steel_white", (PART + 0.02, PART + 0.06), (0.0, 1.8), (2.9, 2.94))
    f.box("ho_steel_white", (PART + 0.9, PART + 0.94), (0.0, 1.8), (1.0, 1.04))
    f.box("ho_steel_white", (PART + 0.9, PART + 0.94), (0.0, 1.8), (2.9, 2.94))
    f.box("ho_mattress", (PART + 0.04, PART + 0.9), (0.4, 0.5), (1.0, 2.94))
    f.box("ho_blanket", (PART + 0.1, PART + 0.8), (0.5, 0.56), (1.1, 2.2))
    f.box("ho_steel_sash", (PART + 0.04, PART + 0.9), (1.2, 1.26), (1.0, 2.94))
    f.box("ho_mattress", (PART + 0.04, PART + 0.9), (1.26, 1.34), (1.0, 2.94))
    # 机と電気ポット、白黒テレビ
    desk(f, 3.5, 4.9, 0.3, 1.0, "R")
    chair(f, 4.2, 1.5, "-v", tilt=6)
    cb(f, "ho_steel_white", 3.9, 0.65, 0.2, 0.2, 0.756, 1.0)
    cb(f, "ho_porcelain", 4.6, 0.65, 0.26, 0.24, 0.756, 1.0)
    f.box("ho_wood", (0.3, 1.1), (0.0, 0.5), (4.4, 5.9))
    cb(f, "ho_porcelain", 0.7, 5.1, 0.5, 0.45, 0.5, 0.95)
    wsign(ctx, f, "ho_calendar", "uW", 4.6, 1.65, (0.36, 0.36))
    wear(ctx, 3, 2, 2, 1)


@C(name="救急入口", floor="1F")
def emergency_entrance(ctx):
    # 東の戸が救急車寄せ。u = z - 5（北向き）、v は西へ
    f = start(ctx, curtains=False)
    W, D = ctx.W, ctx.D
    # 玄関に置き去りのストレッチャーと車椅子
    stretcher(f, 1.2, 1.2, "v")
    wheelchair(f, 3.9, 4.7, 200, folded=False)
    # 受付の机（当直の事務）と、電話
    f.box("ho_wood", (4.1, 4.8), (0.0, 0.9), (4.4, 5.6))
    f.box("ho_wood", (4.05, 4.85), (0.9, 0.94), (4.35, 5.65))
    cb(f, "ho_steel_white", 4.45, 5.0, 0.2, 0.2, 0.94, 1.05)
    # 外へ出る戸の上の「救急入口」
    wear(ctx, 3, 2, 2, 1)


# ================================================================ 中央診療棟 2F: 手術部（見どころ 3）
def surgical_light(f, cu, cv, ch, along="v"):
    # 無影灯（天井の軸から 2 本のアームの先に灯が 2 つ）。ランプの下面は床から ch - 0.75
    f.cyl("ho_steel_white", (cu, ch, cv), (cu, ch - 0.34, cv), 0.05, 6)
    for s in (-1, 1):
        e = (cu, ch - 0.34, cv + s * 0.52) if along == "v" else (cu + s * 0.52, ch - 0.34, cv)
        f.cyl("ho_steel_white", (cu, ch - 0.34, cv), e, 0.025, 4)
        f.cyl("ho_steel_white", e, (e[0], ch - 0.5, e[2]), 0.025, 4)
        f.cyl("ho_steel_white", (e[0], ch - 0.5, e[2]), (e[0], ch - 0.64, e[2]), 0.4, 12)
        f.cyl("ho_stainless", (e[0], ch - 0.64, e[2]), (e[0], ch - 0.68, e[2]), 0.3, 10)
        f.cyl("ho_steel_white", (e[0], ch - 0.68, e[2]), (e[0], ch - 0.8, e[2]), 0.03, 4)


def operating_table(f, cu, cv, tilt_head=14):
    # 手術台（長辺は v に沿う。頭は v の小さい側）。台座、柱、天板、背板を起こした頭側、腕台
    f.box("ho_steel_white", (cu - 0.4, cu + 0.4), (0.0, 0.06), (cv - 0.3, cv + 0.3))
    f.box("ho_stainless", (cu - 0.14, cu + 0.14), (0.06, 0.78), (cv - 0.14, cv + 0.14))
    f.box("ho_stainless", (cu - 0.27, cu + 0.27), (0.78, 0.84), (cv - 1.0, cv + 1.0))
    f.box("ho_mattress", (cu - 0.26, cu + 0.26), (0.84, 0.9), (cv - 0.35, cv + 0.95))
    f.tilted("ho_mattress", (cu, 0.9 + 0.14 * math.sin(math.radians(tilt_head)) + 0.02, cv - 0.65), (0.52, 0.06, 0.5), (tilt_head, 0, 0))
    f.box("ho_stainless", (cu + 0.27, cu + 0.29), (0.82, 0.88), (cv - 0.9, cv + 0.9))
    f.box("ho_stainless", (cu - 0.29, cu - 0.27), (0.82, 0.88), (cv - 0.9, cv + 0.9))
    f.box("ho_stainless", (cu + 0.29, cu + 0.75), (0.82, 0.85), (cv - 0.55, cv - 0.15))


def covered_table(f, cu, cv, w=1.0, d=0.55, cut=False):
    # 布をかけたままの器械台。ステンレスの台に、そのままかけた手術用の布。下に器械の山がふくらむ
    f.box("ho_stainless", (cu - w / 2, cu - w / 2 + 0.03), (0.0, 0.8), (cv - d / 2, cv + d / 2))
    f.box("ho_stainless", (cu + w / 2 - 0.03, cu + w / 2), (0.0, 0.8), (cv - d / 2, cv + d / 2))
    f.box("ho_stainless", (cu - w / 2, cu + w / 2), (0.8, 0.83), (cv - d / 2, cv + d / 2))
    f.box("ho_stainless", (cu - w / 2 + 0.03, cu + w / 2 - 0.03), (0.35, 0.37), (cv - d / 2 + 0.03, cv + d / 2 - 0.03))
    # ふくらみ: 器械の山を布が覆う
    f.box("ho_op_drape", (cu - w / 2 + 0.06, cu + w / 2 - 0.06), (0.83, 0.9), (cv - d / 2 + 0.05, cv + d / 2 - 0.05))
    f.box("ho_op_drape", (cu - w / 2 + 0.14, cu - w / 2 + 0.5), (0.9, 0.97), (cv - d / 2 + 0.1, cv + 0.1))
    f.box("ho_op_drape", (cu + 0.0, cu + w / 2 - 0.12), (0.9, 0.94), (cv - 0.05, cv + d / 2 - 0.1))
    # 垂れた縁（4 辺。手前と奥は長く、床近くまで）
    f.tilted("ho_op_drape", (cu, 0.6, cv - d / 2 - 0.045), (w + 0.1, 0.62, 0.012), (-6, 0, 0))
    f.tilted("ho_op_drape", (cu, 0.6, cv + d / 2 + 0.045), (w + 0.1, 0.62, 0.012), (6, 0, 0))
    f.tilted("ho_op_drape", (cu - w / 2 - 0.045, 0.62, cv), (0.012, 0.56, d + 0.1), (0, 0, 6))
    f.tilted("ho_op_drape", (cu + w / 2 + 0.045, 0.62, cv), (0.012, 0.56, d + 0.1), (0, 0, -6))


def mayo_stand(f, cu, cv, covered=True):
    # メイヨー台（腕のついた小さな台）。布は上にかけたまま
    f.box("ho_stainless", (cu - 0.2, cu + 0.2), (0.0, 0.04), (cv - 0.2, cv + 0.2))
    f.cyl("ho_stainless", (cu, 0.04, cv), (cu, 0.9, cv), 0.025, 4)
    f.box("ho_stainless", (cu - 0.3, cu + 0.3), (0.9, 0.92), (cv - 0.22, cv + 0.22))
    if covered:
        f.box("ho_op_drape", (cu - 0.32, cu + 0.32), (0.92, 0.97), (cv - 0.24, cv + 0.24))
        f.box("ho_op_drape", (cu - 0.2, cu + 0.1), (0.97, 1.03), (cv - 0.1, cv + 0.12))


def anesthesia_machine(f, cu, cv, face="+v"):
    # 麻酔器（箱形の本体、気化器、ボンベ 2 本、蛇管）。face の向きに前面
    f.box("ho_steel_white", (cu - 0.3, cu + 0.3), (0.1, 0.95), (cv - 0.25, cv + 0.25))
    f.box("ho_baseboard", (cu - 0.32, cu + 0.32), (0.0, 0.1), (cv - 0.27, cv + 0.27))
    f.box("ho_stainless", (cu - 0.32, cu + 0.32), (0.95, 0.97), (cv - 0.27, cv + 0.27))
    f.box("ho_steel_white", (cu - 0.28, cu + 0.28), (0.97, 1.25), (cv - 0.2, cv + 0.05))
    f.box("ho_porcelain", (cu - 0.2, cu + 0.2), (1.1, 1.22), (cv + 0.05, cv + 0.07))
    gas_cylinder(f, cu - 0.14, cv - 0.27, "o2", 0.7)
    gas_cylinder(f, cu + 0.14, cv - 0.27, "n2o", 0.7)
    f.cyl("ho_baseboard", (cu + 0.3, 1.1, cv + 0.1), (cu + 0.55, 0.85, cv + 0.3), 0.02, 4)
    f.cyl("ho_baseboard", (cu + 0.55, 0.85, cv + 0.3), (cu + 0.5, 0.55, cv + 0.6), 0.02, 4)


def kick_bucket(f, cu, cv):
    f.box("ho_stainless", (cu - 0.16, cu + 0.16), (0.07, 0.3), (cv - 0.16, cv + 0.16))
    f.box("ho_baseboard", (cu - 0.18, cu + 0.18), (0.0, 0.07), (cv - 0.18, cv + 0.18))


def surgery_wall(ctx, f, film_u=None):
    # 壁: ライトボックス 2 枚、戸棚、時計
    W, D = ctx.W, ctx.D
    lightbox(f, PART, 1.5, 4.2, "ho_op_xray_chest", facing="+u", w=0.6, h=0.5)
    lightbox(f, PART, 1.5, 5.0, "ho_op_xray_hand", facing="+u", w=0.6, h=0.5, shot=True)
    cabinet_tall(f, W - PART - 0.45, W - PART, 5.6, 7.2, "-u")
    wsign(ctx, f, "ho_clock", "vD", 4.3, 2.2, (0.34, 0.34), 0.04)


def operating_room(ctx, table_u, table_v, variant=0):
    f = start(ctx, curtains=False)
    W, D, ch = ctx.W, ctx.D, ctx.ch
    ctx.lining = True
    ctx.wet = 0.14
    # 手術台、無影灯、麻酔器（頭側）
    operating_table(f, table_u, table_v)
    surgical_light(f, table_u, table_v, ch)
    anesthesia_machine(f, table_u + 0.25, table_v - 1.35)
    stool(f, table_u - 0.55, table_v - 1.0, fallen=(variant == 2))
    iv_stand(f, table_u + 0.7, table_v - 0.9)
    # カバーをかけたままの器械台
    covered_table(f, table_u + 1.15 if table_u + 1.15 < W - 1.0 else table_u - 1.15, table_v + 0.55)
    mayo_stand(f, table_u, table_v + 1.35, covered=(variant != 1))
    if variant != 2:
        covered_table(f, table_u - 1.1, table_v + 1.25, 0.9, 0.5)
    kick_bucket(f, table_u - 0.5, table_v + 0.2)
    kick_bucket(f, table_u + 0.45, table_v + 0.7)
    surgery_wall(ctx, f)
    wear(ctx, 3, 3, 3, 1)


@C(name="手術室1", floor="2F")
def or1(ctx):
    operating_room(ctx, 2.9, 4.4, 0)


@C(name="手術室2", floor="2F")
def or2(ctx):
    operating_room(ctx, 2.6, 4.2, 1)


@C(name="手術室3", floor="2F")
def or3(ctx):
    operating_room(ctx, 2.5, 4.3, 2)


@C(name="手術室4", floor="2F")
def or4(ctx):
    operating_room(ctx, 3.2, 6.0, 0)


@C(name="手洗い", floor="2F")
def scrub_room(ctx):
    f = start(ctx, curtains=False)
    ctx.door_state = "open"     # 器材室から手術部へ通り抜けられるように
    W, D, ch = ctx.W, ctx.D, ctx.ch
    # 北の壁に長いステンレスの流し（3 人分）、足で踏む蛇口、鏡
    f.box("ho_stainless", (0.0 + PART, PART + 0.6), (0.82, 0.95), (1.0, 4.9))
    f.box("ho_steel_white", (PART, PART + 0.55), (0.0, 0.82), (1.05, 4.85))
    for v in (1.6, 3.0, 4.4):
        f.cyl("ho_stainless", (PART + 0.12, 0.95, v), (PART + 0.12, 1.3, v), 0.02, 5)
        f.cyl("ho_stainless", (PART + 0.12, 1.3, v), (PART + 0.38, 1.3, v), 0.02, 5)
        f.box("ho_stainless", (PART + 0.2, PART + 0.24), (1.45, 1.55), (v - 0.04, v + 0.04))
        f.box("ho_porcelain", (PART + 0.3, PART + 0.45), (0.95, 1.0), (v - 0.1, v + 0.1))
    f.box("ho_stainless", (PART, PART + 0.012), (1.5, 2.1), (1.0, 4.9))
    # 床のスノコと、サンダルの棚
    f.box("ho_wood", (1.0, 1.9), (0.002, 0.05), (1.0, 4.9))
    f.box("ho_steel_white", (W - PART - 0.35, W - PART), (0.0, 1.2), (0.4, 2.2))
    for y in (0.3, 0.7):
        f.box("ho_steel_sash", (W - PART - 0.35, W - PART), (y, y + 0.02), (0.4, 2.2))
    for v in (0.6, 1.1, 1.6):
        f.box("ho_porcelain", (W - PART - 0.3, W - PART - 0.1), (0.72, 0.8), (v, v + 0.2))
    # 戸の上の「手術中」の灯と、大きな時計
    f.box("ho_op_sign_surgery", (3.2, 3.9), (2.15, 2.4), (ctx.D - PART - 0.04, ctx.D - PART))
    wsign(ctx, f, "ho_clock", "v0", 3.0, 2.0, (0.4, 0.4), 0.04)
    wear(ctx, 2, 2, 2, 1)


@C(name="器材", floor="2F")
def supply_room(ctx):
    f = start(ctx, curtains=False)
    W, D, ch = ctx.W, ctx.D, ctx.ch
    # 北の壁に中材リフトの口（ステンレスの引き出し台に、半分巻き上げたシャッター）
    f.box("ho_stainless", (2.0, 5.0), (0.0, 0.85), (0.0, 0.8))
    f.box("ho_stainless", (2.0, 5.0), (0.85, 0.89), (0.0, 0.86))
    f.box("ho_steel_sash", (2.1, 4.9), (1.2, 2.0), (0.0, 0.05))
    f.box("ho_baseboard", (2.1, 4.9), (0.89, 1.2), (0.0, 0.04))
    f.box("ho_steel_sash", (2.0, 2.06), (0.89, 2.1), (0.0, 0.1))
    f.box("ho_steel_sash", (4.94, 5.0), (0.89, 2.1), (0.0, 0.1))
    f.box("ho_steel_sash", (2.0, 5.0), (2.0, 2.1), (0.0, 0.1))
    # 滅菌した布包みの棚（手洗いへの戸の両脇）と、台車
    for v0 in (0.1, 3.2):
        f.box("ho_steel_white", (W - PART - 0.5, W - PART), (0.0, 1.8), (v0, v0 + 1.7))
        for y in (0.35, 0.8, 1.25, 1.7):
            f.box("ho_steel_sash", (W - PART - 0.5, W - PART), (y, y + 0.02), (v0, v0 + 1.7))
        for y in (0.37, 0.82, 1.27):
            for v in (v0 + 0.15, v0 + 0.95):
                f.box("ho_op_drape", (W - PART - 0.45, W - PART - 0.05), (y, y + 0.26), (v, v + 0.5))
    f.box("ho_stainless", (0.5, 1.3), (0.8, 0.83), (1.5, 3.0))
    f.box("ho_steel_white", (0.5, 0.54), (0.0, 0.8), (1.5, 1.54))
    f.box("ho_steel_white", (1.26, 1.3), (0.0, 0.8), (2.96, 3.0))
    f.box("ho_steel_white", (0.5, 0.54), (0.0, 0.8), (2.96, 3.0))
    f.box("ho_steel_white", (1.26, 1.3), (0.0, 0.8), (1.5, 1.54))
    f.box("ho_op_drape", (0.55, 1.2), (0.83, 0.95), (1.6, 2.9))
    wear(ctx, 3, 2, 3, 1)


# ================================================================ 伝染病棟（平屋）
def I(**kw):
    return shell.room(maps=MAPS, building="ISO", **kw)


def hospital_bed(f, cu, cv, head, **kw):
    from ..lib import bed
    bed(f, cu, cv, head, **kw)


def iso_cell(ctx, variant=0):
    # 隔離病室。外から開かない窓（外側に鉄の桟）、廊下に面した小さな面会窓と配膳口
    f = start(ctx, curtains=False)
    W, D = ctx.W, ctx.D
    ctx.wet = rnd.choice((0.08, 0.14))
    ctx.window_curtains = False
    # 廊下側の壁の面会窓（ガラスは割れて枠だけ）と、窓の下の配膳口
    ctx.holes.append(("vD", W - 1.35, W - 0.5, 1.0, 1.75))
    f.box("ho_wood", (W - 1.4, W - 0.45), (0.96, 1.0), (D - 0.14, D + 0.14))
    f.box("ho_steel_sash", (W - 1.4, W - 0.45), (1.75, 1.8), (D - PART - 0.02, D + PART + 0.02))
    f.box("ho_steel_sash", (W - 1.4, W - 1.35), (1.0, 1.8), (D - PART - 0.02, D + PART + 0.02))
    f.box("ho_steel_sash", (W - 0.5, W - 0.45), (1.0, 1.8), (D - PART - 0.02, D + PART + 0.02))
    # 寝台（頭を窓の壁に）、床頭台、丸椅子
    hospital_bed(f, 2.35, 1.45, "-v", mattress=(variant != 1), raised=rnd.choice((0, 30)), pillow=True, blanket=rnd.choice((1, -1)), skew=rnd.uniform(-3, 3))
    from ..lib import cabinet
    cabinet(f, 1.4, 0.4, "+v", open_door=(variant == 0))
    stool(f, 1.2, 2.5, fallen=(variant == 1))
    iv_stand(f, 3.2, 0.7, fallen_to=(2.9, 2.6) if variant == 2 else None)
    # 入口の脇に消毒の盆（石炭酸の洗面器）と、掛けたままのガウン
    f.box("ho_steel_white", (PART, PART + 0.5), (0.0, 0.7), (D - 1.0, D - PART))
    f.box("ho_stainless", (PART + 0.02, PART + 0.48), (0.7, 0.74), (D - 0.98, D - PART - 0.02))
    f.box("ho_blanket", (PART, PART + 0.04), (0.9, 1.8), (D - 1.9, D - 1.4))
    f.box("ho_steel_sash", (PART, PART + 0.03), (1.82, 1.86), (D - 2.0, D - 1.3))
    wear(ctx, 3, 2, 3, 1)


@I(kind="iso", when=lambda c: c.room.x0 == -28.4 and c.room.z0 < -6)
def iso_s2(ctx):
    iso_cell(ctx, 0)


@I(kind="iso", when=lambda c: c.room.x0 == -24.8 and c.room.z0 < -6)
def iso_s3(ctx):
    # 南の専用路から入る戸のある病室（患者の入口）
    iso_cell(ctx, 1)
    f = ctx.f
    # 外の戸の内側に、ストレッチャーの置き場の跡と、受け渡しの机


@I(kind="iso", when=lambda c: c.room.x0 == -17.6 and c.room.z0 < -6)
def iso_s5(ctx):
    iso_cell(ctx, 2)


@I(kind="iso", when=lambda c: c.room.x0 == -28.4 and c.room.z0 > -6)
def iso_n2(ctx):
    iso_cell(ctx, 1)


@I(kind="med", when=lambda c: c.room.z0 > -6)
def iso_nurse(ctx):
    f = start(ctx, curtains=False)
    W, D = ctx.W, ctx.D
    # 看護の詰所: 記録机、薬品戸棚、体温計立て
    desk(f, 1.4, 3.0, 0.8, 1.5, "L")
    chair(f, 2.2, 2.0, "-v", tilt=5)
    cabinet_tall(f, PART, PART + 0.45, 0.4, 1.9, "+u")
    f.box("ho_steel_white", (W - PART - 0.4, W - PART), (0.0, 0.85), (0.5, 2.5))
    f.box("ho_stainless", (W - PART - 0.4, W - PART), (0.85, 0.88), (0.5, 2.5))
    f.cyl("ho_stainless", (W - 0.4, 0.88, 1.0), (W - 0.4, 1.05, 1.0), 0.05, 6)
    wsign(ctx, f, "ho_calendar", "u0", 3.5, 1.65, (0.36, 0.36))
    wsign(ctx, f, "ho_clock", "uW", 2.3, 2.2, (0.28, 0.28), 0.04)
    wear(ctx, 3, 2, 2, 1)


@I(kind="wet", when=lambda c: c.room.z0 > -6)
def iso_disinfect(ctx):
    f = start(ctx, curtains=False)
    W, D = ctx.W, ctx.D
    ctx.lining = True
    # 消毒槽（ステンレスの深い流し）と、白衣と長靴
    f.box("ho_stainless", (PART, PART + 0.6), (0.8, 0.96), (0.4, 2.4))
    f.box("ho_steel_white", (PART, PART + 0.55), (0.0, 0.8), (0.45, 2.35))
    f.cyl("ho_stainless", (PART + 0.12, 0.96, 1.4), (PART + 0.12, 1.3, 1.4), 0.02, 5)
    f.cyl("ho_stainless", (PART + 0.12, 1.3, 1.4), (PART + 0.4, 1.3, 1.4), 0.02, 5)
    for v in (2.7, 3.2, 3.7):
        f.box("ho_porcelain", (W - PART - 0.12, W - PART), (0.5, 1.7), (v - 0.2, v + 0.2))
        f.box("ho_steel_sash", (W - PART - 0.04, W - PART), (1.72, 1.76), (v - 0.2, v + 0.2))
    f.box("ho_baseboard", (W - PART - 0.4, W - PART - 0.15), (0.0, 0.3), (1.2, 1.5))
    f.cyl("ho_steel_sash", (2.0, 0.0, 3.0), (2.0, 0.45, 3.0), 0.12, 8)
    f.cyl("ho_steel_white", (2.0, 0.45, 3.0), (2.0, 0.6, 3.0), 0.03, 4)
    wear(ctx, 2, 2, 2, 1)


# ================================================================ 外来棟 2F
@S(name="眼科", floor="2F")
def eye_clinic(ctx):
    f = start(ctx, curtains=True)
    W, D = ctx.W, ctx.D
    # 細隙灯（顎台つきの机）と、検眼椅子、診察机
    f.box("ho_wood", (3.0, 3.9), (0.72, 0.755), (0.4, 1.0))
    f.box("ho_steel_white", (3.05, 3.1), (0.0, 0.72), (0.45, 0.95))
    f.box("ho_steel_white", (3.8, 3.85), (0.0, 0.72), (0.45, 0.95))
    f.box("ho_steel_white", (3.3, 3.7), (0.755, 1.02), (0.55, 0.8))
    f.box("ho_baseboard", (3.45, 3.55), (0.755, 1.2), (0.85, 0.95))
    f.cyl("ho_steel_sash", (3.5, 1.02, 0.7), (3.5, 1.3, 0.7), 0.02, 4)
    chair(f, 3.45, 1.7, "-v", tilt=8)
    stool(f, 2.4, 1.6)
    desk(f, 4.6, 5.8, 3.0, 3.7, "R")
    chair(f, 5.2, 4.3, "-v")
    # 視力表は東の壁、患者の椅子は西（5 m 離す）
    wsign(ctx, f, "ho_op_eyechart", "uW", 1.6, 1.55, (0.5, 0.8))
    cabinet_tall(f, PART, PART + 0.45, 4.2, 5.4, "+u")
    sink(f, 3.3, ctx.D - PART, -1)
    wear(ctx, 3, 2, 3, 1)


@S(name="歯科", floor="2F")
def dental(ctx):
    f = start(ctx, curtains=False)
    W, D = ctx.W, ctx.D
    # 診療ユニット: 台座、座面、背（倒れかけ）、ヘッドレスト、アームのライト、スピットン
    cu, cv = 3.3, 2.7
    f.box("ho_steel_white", (cu - 0.3, cu + 0.3), (0.0, 0.1), (cv - 0.5, cv + 0.6))
    f.box("ho_steel_white", (cu - 0.12, cu + 0.12), (0.1, 0.45), (cv - 0.05, cv + 0.15))
    f.box("ho_mattress", (cu - 0.27, cu + 0.27), (0.45, 0.55), (cv - 0.2, cv + 0.35))
    f.tilted("ho_mattress", (cu, 0.78, cv - 0.55), (0.5, 0.08, 0.7), (-52, 0, 0))
    f.box("ho_mattress", (cu - 0.12, cu + 0.12), (1.06, 1.18), (cv - 0.98, cv - 0.84))
    f.box("ho_steel_white", (cu + 0.27, cu + 0.29), (0.55, 0.75), (cv - 0.2, cv + 0.3))
    f.cyl("ho_steel_white", (cu + 0.5, 0.0, cv + 0.7), (cu + 0.5, 0.5, cv + 0.7), 0.06, 6)
    f.cyl("ho_porcelain", (cu + 0.5, 0.5, cv + 0.7), (cu + 0.5, 0.62, cv + 0.7), 0.15, 8)
    f.cyl("ho_steel_white", (cu - 0.6, 0.0, cv - 0.6), (cu - 0.6, 1.9, cv - 0.6), 0.03, 4)
    f.cyl("ho_steel_white", (cu - 0.6, 1.9, cv - 0.6), (cu - 0.1, 1.85, cv - 0.5), 0.02, 4)
    f.cyl("ho_steel_white", (cu - 0.1, 1.85, cv - 0.5), (cu - 0.1, 1.97, cv - 0.5), 0.14, 8)
    # 器具ワゴンと、石膏の型の棚
    f.box("ho_steel_white", (W - PART - 0.5, W - PART), (0.0, 0.85), (0.6, 2.4))
    f.box("ho_stainless", (W - PART - 0.5, W - PART), (0.85, 0.88), (0.6, 2.4))
    f.box("ho_porcelain", (PART, PART + 0.3), (1.2, 1.24), (0.6, 3.0))
    for v in (0.9, 1.5, 2.1, 2.7):
        f.box("ho_porcelain", (PART + 0.02, PART + 0.22), (1.24, 1.4), (v, v + 0.25))
    desk(f, 4.0, 5.2, 4.4, 5.1, "L")
    chair(f, 4.6, 3.8, "+v")
    sink(f, 3.0, ctx.D - PART, -1)
    wear(ctx, 3, 2, 3, 1)


@S(name="産婦人科", floor="2F")
def obstetrics(ctx):
    f = start(ctx, curtains=True)
    W, D = ctx.W, ctx.D
    # 内診台（座面と、脚を掛ける 2 本の腕）とカーテン
    cu, cv = W - 1.4, 3.4
    f.box("ho_steel_white", (cu - 0.3, cu + 0.3), (0.0, 0.08), (cv - 0.4, cv + 0.4))
    f.box("ho_steel_white", (cu - 0.12, cu + 0.12), (0.08, 0.6), (cv - 0.1, cv + 0.1))
    f.box("ho_mattress", (cu - 0.32, cu + 0.32), (0.6, 0.68), (cv - 0.35, cv + 0.7))
    f.tilted("ho_mattress", (cu, 0.82, cv - 0.7), (0.62, 0.07, 0.7), (-25, 0, 0))
    for s in (-1, 1):
        f.cyl("ho_stainless", (cu + s * 0.3, 0.68, cv + 0.6), (cu + s * 0.55, 1.05, cv + 1.0), 0.015, 4)
        f.box("ho_mattress", (cu + s * 0.55 - 0.08, cu + s * 0.55 + 0.08), (1.0, 1.06), (cv + 0.95, cv + 1.15))
    desk(f, 2.6, 4.0, 0.4, 1.1, "L")
    chair(f, 3.3, 1.7, "-v", tilt=6)
    stool(f, 2.0, 1.4)
    # 超音波診断装置のワゴン
    f.box("ho_steel_white", (0.8, 1.3), (0.0, 0.9), (0.5, 1.0))
    f.box("ho_baseboard", (0.85, 1.25), (0.9, 1.3), (0.55, 0.95))
    # 壁の女性の絵のポスターのかわりに、母子手帳の案内
    wsign(ctx, f, "ho_op_poster_tb", "u0", 4.8, 1.6, (0.45, 0.64))
    f.box("ho_steel_white", (W - 3.1, W - 0.4), (ctx.ch - 0.03, ctx.ch), (2.55, 2.58))
    curtain(f, ctx.ch - 0.03, "u", 2.565, (W - 2.8, W - 0.5), 1.9, 0.2, 0.5, angle=30)
    sink(f, 3.5, ctx.D - PART, -1)
    wear(ctx, 3, 2, 3, 1)


@S(name="中待合", floor="2F")
def waiting_2f(ctx):
    f = start(ctx, curtains=False)
    W, D = ctx.W, ctx.D
    bench(f, "v", PART, 1, 0.6, 3.4)
    bench(f, "v", W - PART, -1, 0.6, 3.4)
    bench(f, "u", 0.0, 1, 2.0, 4.6)
    # 隅の高い台にテレビ（白黒、画面は暗い）
    f.box("ho_steel_white", (W - 1.0, W - PART), (0.0, 1.6), (D - 1.0, D - PART - 0.0))
    f.box("ho_porcelain", (W - 0.95, W - 0.2), (1.6, 2.1), (D - 0.9, D - 0.3))
    cb(f, "ho_steel_sash", 1.0, 5.6, 0.25, 0.25, 0.0, 0.6)
    f.cyl("ho_stainless", (1.0, 0.6, 5.6), (1.0, 0.64, 5.6), 0.12, 8)
    wsign(ctx, f, "ho_op_board_hours", "u0", 4.5, 1.7, (0.8, 0.56))
    wear(ctx, 4, 3, 3, 1)


# ================================================================ 廊下の長椅子と戸の上の札
NAME_KEY = {
    "小児科待合": "pedwait", "小児科": "ped", "小児処置": "pedtx", "外科": "surg", "外科処置": "surgtx", "受付": "recv", "会計": "acct",
    "内科1": "med1", "内科2": "med2", "内科3": "med3", "整形外科": "ortho", "ギプス": "cast", "予防接種": "vacc", "小手術室": "minor",
    "薬局": "pharm", "採血": "blood", "内科処置": "medtx", "便所": "wc", "理学療法": "pt", "産婦人科": "ob", "内診室": "pelv",
    "眼科": "eye", "視力検査": "vision", "耳鼻科": "ent", "耳鼻科処置": "enttx", "皮膚科": "derm", "歯科": "dent", "心電図": "ecg",
    "脳波": "eeg", "検査科": "lab", "細菌検査": "bact", "病理": "path", "中待合": "waiting", "眼科暗室": "darkeye", "聴力検査": "hear",
    "外来婦長室": "headnurse", "歯科技工": "dentlab", "採尿": "urine", "検査準備": "labprep", "外来医師室": "doc",
    "X線撮影室": "xray", "操作室": "ctrl", "透視室": "fluoro", "暗室": "dark", "救急処置室": "er", "当直医": "duty", "救急入口": "erdoor",
    "手術室1": "or1", "手術室2": "or2", "手術室3": "or3", "手術室4": "or4", "手洗い": "scrub", "器材": "supply",
}


def door_plates(F, fl_y):
    # 廊下に面した戸の上に、室名の札を貼る
    for r in F.rooms:
        if r.special in ("stairs", "ev", "pass"):
            continue
        key = NAME_KEY.get(r.name)
        if r.building == "ISO":
            key = {"iso": "iso", "med": "nurse", "wet": "disinf"}.get(r.kind)
        if not key:
            continue
        for d in F.doors:
            if d.w >= 2.4:
                continue
            for axis, c, lo, hi in (("z", r.z0, r.x0, r.x1), ("z", r.z1, r.x0, r.x1), ("x", r.x0, r.z0, r.z1), ("x", r.x1, r.z0, r.z1)):
                if (d.side == "h") != (axis == "z") or abs((d.z if axis == "z" else d.x) - c) > 1e-6:
                    continue
                t = d.x if axis == "z" else d.z
                if not (lo <= t <= hi) or not F.is_corridor(r.building, axis, c, t, r):
                    continue
                mid = (r.z0 + r.z1) / 2 if axis == "z" else (r.x0 + r.x1) / 2
                s = 1 if c > mid else -1
                w = min(1.0, d.w - 0.2)
                face = c + s * PART
                a = (face, face + s * 0.014)
                a = (min(a), max(a))
                if axis == "z":
                    wbox(f"ho_op_n_{key}", (t - w / 2, t + w / 2), (fl_y + 2.17, fl_y + 2.41), a)
                else:
                    wbox(f"ho_op_n_{key}", a, (fl_y + 2.17, fl_y + 2.41), (t - w / 2, t + w / 2))


def corridor_benches(F, axis_c, s, spans, skip, length=3.0, limit=None, flyers=0.5):
    # 壁の面 axis_c（z）に沿って、戸のない所に長椅子を並べる。spans は (始まり, 終わり) の戸のない区間
    n = 0
    for lo, hi in spans:
        if hi - lo < length + 0.6:
            continue
        mid = (lo + hi) / 2
        if any(a < mid < b for a, b in skip):
            continue
        x0 = mid - length / 2
        if rnd.random() < 0.18:
            continue            # 運び出された
        bench(F, "u", axis_c, s, x0, x0 + length)
        if rnd.random() < flyers:
            flyer_on(F, rnd.uniform(x0 + 0.4, x0 + length - 0.4), axis_c + s * 0.22, 0.462)
        n += 1
        if limit and n >= limit:
            break


def free_spans(doors_x, lo, hi, margin=0.25):
    pts = sorted(doors_x)
    out, cur = [], lo
    for a, b in pts:
        if a - margin > cur:
            out.append((cur, a - margin))
        cur = max(cur, b + margin)
    if hi > cur:
        out.append((cur, hi))
    return out


def corridor_furniture(F, fl, fy, south_z, north_z, benches_s, benches_n):
    # 外来の中廊下（z = south_z .. north_z）の長椅子。戸と窓口のない所に
    doors = [d for d in F.doors if d.side == "h"]
    south = [(d.x - d.w / 2, d.x + d.w / 2) for d in doors if abs(d.z - south_z) < 1e-6]
    north = [(d.x - d.w / 2, d.x + d.w / 2) for d in doors if abs(d.z - north_z) < 1e-6]
    Fw = Frame(0, 0, fy)
    skip = [(33.0, 45.0)]
    corridor_benches(Fw, south_z + PART, 1, free_spans(south, 0.3, 77.7), skip, limit=benches_s)
    corridor_benches(Fw, north_z - PART, -1, free_spans(north, 0.3, 77.7), skip, limit=benches_n)


# ================================================================ 敷地（地図 opd の外まわり）
def slab_at(m, x, z, h0=-TILE, h1=0.004):
    wbox(m, x, (h0, h1), z)


def bush(x, z, r, h=1.1):
    # 伸び放題の低木。箱の塊
    wbox("ho_op_shrub", (x - r, x + r), (0.0, h), (z - r, z + r))
    wbox("ho_op_shrub", (x - r * 0.5, x + r * 1.0), (0.0, h * 1.35), (z - r * 0.9, z + r * 0.3))
    wtilted("ho_op_shrub", (x + r * 0.2, h * 0.9, z + r * 0.4), (r * 1.2, h * 0.9, r * 1.1), (0, rnd.uniform(15, 70), 0))


def tree(x, z, h=7.0, r=2.2):
    wcyl("ho_wood", (x, 0.0, z), (x, h * 0.6, z), 0.22, 6)
    wbox("ho_op_shrub", (x - r, x + r), (h * 0.45, h * 0.8), (z - r, z + r))
    wbox("ho_op_shrub", (x - r * 0.6, x + r * 0.6), (h * 0.8, h), (z - r * 0.6, z + r * 0.6))


def lamp_post(x, z, arm=1):
    wcyl("ho_steel_sash", (x, 0.0, z), (x, 5.0, z), 0.07, 6)
    wbox("ho_steel_sash", (min(x, x + 1.0 * arm), max(x, x + 1.0 * arm)), (5.0, 5.06), (z - 0.04, z + 0.04))
    wbox("ho_steel_white", (x + arm * 0.8 - 0.25, x + arm * 0.8 + 0.25), (4.82, 4.98), (z - 0.15, z + 0.15))


def porch():
    # 正面玄関の車寄せ（x31〜47、z-38〜-32）。庇と柱、横断幕「35年間ありがとうございました」
    y0 = 3.5
    wbox("ho_op_paving", (30.0, 48.0), (-TILE, 0.006), (-42.0, -32.05))
    wbox("ho_facade", (31.0, 47.0), (y0, y0 + 0.3), (-38.0, -32.05))
    wbox("ho_facade", (30.9, 47.1), (3.1, y0 + 0.3), (-38.15, -38.0))
    # 庇の下は、雨で染みた天井。柱 4 本
    for x in (31.8, 35.2, 42.8, 46.2):
        wbox("ho_facade", (x - 0.22, x + 0.22), (0.0, 3.1), (-37.7, -37.26))
        wbox("ho_slab", (x - 0.3, x + 0.3), (0.0, 0.12), (-37.78, -37.18))
    # 横断幕（3 枚の布。ほどけた右端が垂れる）
    z = -38.2
    wtilted("ho_op_banner_0", (35.1, 2.57, z), (5.2, 0.95, 0.02), (2.5, 0, 0))
    wtilted("ho_op_banner_1", (39.65, 2.55, z), (3.9, 0.95, 0.02), (1.5, 0, 0.6))
    wtilted("ho_op_banner_2", (43.55, 2.38, z - 0.04), (3.9, 0.95, 0.02), (4.0, 0, 5.5))
    for x in (32.55, 37.7, 41.6):
        wcyl("ho_baseboard", (x, 3.1, -38.12), (x + 0.02, 2.95, -38.17), 0.012, 4)
    # 建物の名前（外来棟 2 階の上）
    wbox("ho_op_facade_name", (36.6, 41.4), (6.82, 7.5), (-32.1, -32.05))
    # 玄関の脇の傘立てかわりに、折れた立て看板
    wtilted("ho_wood", (34.3, 0.55, -34.0), (0.7, 1.1, 0.04), (0, 25, 8))


def parking():
    # 駐車場（x-6〜22、z-41〜-34）の消えかけた白線、置き去りの車と、看板
    slab_at("ho_op_asphalt", (-6.0, 22.0), (-41.5, -33.5))
    for k in range(11):
        x = -5.0 + k * 2.6
        wbox("ho_op_line", (x - 0.06, x + 0.06), (0.004, 0.0065), (-41.0, -36.0))
    wbox("ho_op_line", (-5.06, 20.06), (0.004, 0.0065), (-36.06, -35.94))
    # 車（昭和 50 年代のセダンの残骸）。タイヤはつぶれて、窓は割れて
    cx, cz = 6.7, -38.6
    wbox("ho_red", (cx - 0.9, cx + 0.9), (0.28, 0.95), (cz - 2.1, cz + 2.1))
    wbox("ho_glass", (cx - 0.82, cx + 0.82), (0.95, 1.4), (cz - 1.1, cz + 0.9))
    wbox("ho_red", (cx - 0.86, cx + 0.86), (1.4, 1.46), (cz - 1.2, cz + 1.0))
    for dx in (-0.82, 0.82):
        for dz in (-1.35, 1.35):
            wcyl("ho_baseboard", (cx + dx - 0.1, 0.24, cz + dz), (cx + dx + 0.1, 0.24, cz + dz), 0.26, 8)
    # 看板
    wcyl("ho_steel_sash", (-6.8, 0.0, -36.0), (-6.8, 2.3, -36.0), 0.04, 5)
    wbox("ho_op_sign_parking", (-7.3, -6.3), (1.6, 2.3), (-36.05, -36.0))


def roads():
    # 構内の道（アスファルト）。正門から車寄せへ、駐車場、伝染病棟の専用路、救急車路、裏の通路
    slab_at("ho_op_asphalt", (35.0, 43.0), (-51.85, -45.5))
    slab_at("ho_op_asphalt", (-24.0, 43.0), (-45.5, -41.5))
    slab_at("ho_op_asphalt", (-24.0, -19.0), (-41.5, -12.0))
    slab_at("ho_op_asphalt", (84.0, 90.0), (-41.0, 19.0))
    slab_at("ho_op_asphalt", (78.0, 84.0), (-12.0, -3.0))
    slab_at("ho_op_asphalt", (-36.0, 90.0), (19.0, 24.0))
    # 道の端の白線（消えかけ）と、救急車路の中央線
    for z0 in range(-40, 18, 6):
        wbox("ho_op_line", (86.95, 87.05), (0.004, 0.0065), (z0, z0 + 3.0))
    wbox("ho_op_line", (84.2, 84.3), (0.004, 0.0065), (-40.5, 18.5))
    wbox("ho_op_line", (35.1, 35.2), (0.004, 0.0065), (-51.5, -46.0))
    wbox("ho_op_line", (42.8, 42.9), (0.004, 0.0065), (-51.5, -46.0))
    # 街灯
    for x, z, a in ((34.0, -47.0, 1), (44.0, -47.0, -1), (34.0, -43.0, 1), (44.0, -43.0, -1)):
        lamp_post(x, z, a)


def gate():
    # 正門（x35〜43）の門柱と鉄の門扉。表札は石。塀の柱型
    for x in (34.2, 43.0):
        wbox("ho_facade", (x, x + 0.8), (-TILE, 2.3), (-52.35, -51.5))
        wbox("ho_slab", (x - 0.05, x + 0.85), (2.3, 2.4), (-52.4, -51.45))
        wbox("ho_op_gate_plate", (x + 0.23, x + 0.57), (0.6, 1.9), (-51.5, -51.496))
        wbox("ho_op_gate_plate", (x + 0.23, x + 0.57), (0.6, 1.9), (-52.354, -52.35))
    # 閉ざされた鉄の扉（2 枚）。横桟 3 本と縦棒
    for xs in ((35.0, 39.0), (39.0, 43.0)):
        for y in (0.3, 0.9, 1.5):
            wbox("ho_steel_sash", xs, (y, y + 0.07), (-51.76, -51.68))
        for k in range(6):
            x = xs[0] + 0.15 + k * (xs[1] - xs[0] - 0.3) / 5
            wbox("ho_steel_sash", (x - 0.03, x + 0.03), (0.3, 1.57), (-51.72, -51.68))
    wbox("ho_steel_sash", (38.9, 39.1), (0.3, 1.57), (-51.78, -51.68))
    # 塀の柱型（南側、8 m ごと）
    for x in range(-40, 96, 8):
        if 33.0 < x < 46.0:
            continue
        wbox("ho_facade", (x - 0.2, x + 0.2), (-TILE, 2.05), (-51.85, -51.45))


def shrubs():
    # 植え込み（低木は箱の塊）。平面図の円の位置
    for x, z, r in [(-6, -6, 1.5), (-6, -1, 1.5), (-6, 4, 1.5), (-6, -11, 1.5), (-34, 8, 1.8), (-28, 12, 1.6), (-14, 12, 2.0),
                    (-14, -26, 2.3), (-32, -30, 2.2), (-4, -22, 1.6), (70, -38, 2.2), (62, -36, 1.8), (80, 28, 1.6), (-30, 28, 2.0)]:
        bush(x, z, r, rnd.uniform(0.9, 1.4))
    # 外来棟の南の壁際の植え込み（窓の下、伸び放題）
    for x0, x1 in ((2.0, 14.0), (18.0, 29.0), (50.0, 63.0), (66.0, 76.0)):
        wbox("ho_op_shrub", (x0, x1), (0.0, 0.9), (-34.2, -32.4))
        wbox("ho_op_shrub", (x0 + 1.5, x1 - 2.0), (0.9, 1.4), (-34.0, -32.7))
    for x, z, h in ((-18.0, -36.0, 7.0), (28.0, -48.0, 8.0), (52.0, -45.0, 7.0), (-16.0, 18.0, 6.5)):
        tree(x, z, h, 2.4)


BOIL_TOP_ = outside.BOIL_TOP


def boiler():
    # ボイラー棟（outside.py が箱と煙突を作っている）。扉、配管、燃料タンク、煙突のはしご
    x0, z0, x1, z1 = L.BOIL
    wbox("ho_steel_sash", (65.2, 66.8), (0.0, 2.3), (z0 - 0.06, z0))
    wbox("ho_slab", (65.1, 66.9), (2.3, 2.4), (z0 - 0.1, z0))
    wbox("ho_baseboard", (65.2, 66.8), (0.9, 1.0), (z0 - 0.08, z0 - 0.06))
    for x in (60.0, 70.5):
        wbox("ho_steel_white", (x - 0.7, x + 0.7), (2.5, 3.6), (z0 - 0.1, z0))
        wbox("ho_baseboard", (x - 0.55, x + 0.55), (2.65, 3.45), (z0 - 0.11, z0 - 0.1))
    # 壁に沿う配管と、屋上の通気管
    wcyl("ho_steel_sash", (58.2, 4.6, z0 - 0.3), (73.8, 4.6, z0 - 0.3), 0.1, 6)
    wcyl("ho_steel_sash", (58.2, 4.9, z0 - 0.3), (73.8, 4.9, z0 - 0.3), 0.06, 6)
    for x in (59.0, 66.0, 72.5):
        wbox("ho_steel_sash", (x - 0.04, x + 0.04), (4.4, 5.0), (z0 - 0.3, z0))
    for x in (60.5, 63.0):
        wcyl("ho_steel_sash", (x, 6.0, 25.0), (x, 7.2, 25.0), 0.25, 8)
    # 重油タンク（東の外）
    wcyl("ho_steel_white", (x1 + 1.2, 1.1, z0 + 1.0), (x1 + 1.2, 1.1, z0 + 5.5), 1.0, 12)
    wbox("ho_slab", (x1 + 0.1, x1 + 2.3), (0.0, 0.1), (z0 + 0.6, z0 + 5.9))
    # 煙突: 中ほどの輪とはしご
    cx, cz, h = outside.CHIMNEY
    for y in (10.0, 15.0, 20.0):
        wcyl("ho_slab", (cx, y, cz), (cx, y + 0.3, cz), 1.1, 16)
    # 煙突のはしご（レール 2 本、段 12）
    for dx in (-0.2, 0.2):
        wbox("ho_steel_sash", (cx + dx - 0.025, cx + dx + 0.025), (BOIL_TOP_, 21.0), (cz - 1.2, cz - 1.15))
    for k in range(12):
        y = BOIL_TOP_ + 0.8 + k * 1.2
        wbox("ho_steel_sash", (cx - 0.2, cx + 0.2), (y, y + 0.04), (cz - 1.2, cz - 1.15))


def iso_site():
    # 伝染病棟: 隔離病室の窓は外から開かない。外側に鉄の桟と錠、専用路の立入禁止の札
    F = shell.Floor("opd", "1F", ["ISO"])
    for r in F.rooms:
        for axis, c, a, b, _ in F.window_spans(r):
            if axis == "z":
                s = -1 if c < r.z1 - 1e-6 and abs(c - r.z0) < 1e-6 else 1
                d0, d1 = (c - 0.2, c - 0.14) if s < 0 else (c + 0.14, c + 0.2)
                for y in (1.05, 1.9):
                    wbox("ho_steel_sash", (a - 0.1, b + 0.1), (y, y + 0.05), (d0, d1))
                n = max(2, int((b - a) / 0.65))
                for k in range(n + 1):
                    x = a + (b - a) * k / n
                    wbox("ho_steel_sash", (x - 0.025, x + 0.025), (0.9, 2.3), (d0, d1))
                xm = (a + b) / 2
                wbox("ho_steel_white", (xm - 0.1, xm + 0.1), (1.45, 1.6), (d0 - 0.02, d1 + 0.0))
            else:
                s = -1 if abs(c - r.x0) < 1e-6 else 1
                d0, d1 = (c - 0.2, c - 0.14) if s < 0 else (c + 0.14, c + 0.2)
                for y in (1.05, 1.9):
                    wbox("ho_steel_sash", (d0, d1), (y, y + 0.05), (a - 0.1, b + 0.1))
                n = max(2, int((b - a) / 0.65))
                for k in range(n + 1):
                    z = a + (b - a) * k / n
                    wbox("ho_steel_sash", (d0, d1), (0.9, 2.3), (z - 0.025, z + 0.025))
    # 専用路の入口に立入禁止の札（2 本の柱）
    for x in (-22.4, -20.6):
        wbox("ho_wood", (x - 0.05, x + 0.05), (0.0, 1.7), (-31.05, -30.95))
    wbox("ho_op_sign_iso", (-22.5, -20.5), (1.1, 1.7), (-31.0, -30.95))


def cen_site():
    # 救急車寄せ（x78〜84、z-11〜-4）の庇と、救急車
    wbox("ho_facade", (78.0, 84.0), (3.4, 3.65), (-11.0, -4.0))
    for z in (-10.6, -4.4):
        wbox("ho_facade", (83.5, 83.9), (0.0, 3.4), (z - 0.2, z + 0.2))
    wbox("ho_op_sign_emerg", (77.95, 78.0), (2.75, 3.3), (-8.6, -6.4))
    # 救急車: 白い箱の車体に赤い帯。サイドに文字
    cx, cz = 81.2, -9.5
    wbox("ho_porcelain", (cx - 0.95, cx + 0.95), (0.55, 2.05), (cz - 1.8, cz + 1.9))
    wbox("ho_porcelain", (cx - 0.95, cx + 0.95), (0.55, 1.45), (cz + 1.9, cz + 2.9))
    wbox("ho_glass", (cx - 0.93, cx + 0.93), (1.0, 1.4), (cz + 2.0, cz + 2.9))
    wbox("ho_op_ambulance", (cx + 0.95, cx + 0.96), (0.7, 1.9), (cz - 1.7, cz + 1.8))
    wbox("ho_op_ambulance", (cx - 0.96, cx - 0.95), (0.7, 1.9), (cz - 1.7, cz + 1.8))
    wbox("ho_red", (cx - 0.25, cx + 0.25), (2.05, 2.15), (cz - 0.4, cz + 0.4))
    for dx in (-0.9, 0.9):
        for dz in (-1.1, 2.1):
            wcyl("ho_baseboard", (cx + dx - 0.1, 0.34, cz + dz), (cx + dx + 0.1, 0.34, cz + dz), 0.36, 8)


@outside.extra("opd")
def site(name):
    rnd.seed("op site")
    porch()
    parking()
    roads()
    gate()
    shrubs()
    boiler()
    iso_site()
    cen_site()
    # 廊下の長椅子と戸の上の札
    for fl in ("1F", "2F"):
        F = shell.Floor("opd", fl, ["OPD", "CEN", "LINK", "ISO"])
        fy = L.LEVELS[fl]
        door_plates(F, fy)
        if fl in shell.BUILT[name]["floors"]:
            corridor_furniture(F, fl, fy, -25.4, -22.6, 14 if fl == "1F" else 8, 8 if fl == "1F" else 4)


# ================================================================ 外来棟 1F の残りの診察・処置
@S(name="小手術室", floor="1F")
def minor_surgery(ctx):
    f = start(ctx, curtains=False)
    W, D, ch = ctx.W, ctx.D, ctx.ch
    ctx.lining = True
    # 手術台と、床に立てるタイプの無影灯。覆いをかけたままの器械台
    operating_table(f, 3.3, 2.9, tilt_head=10)
    f.cyl("ho_steel_white", (4.5, 0.0, 2.9), (4.5, 1.95, 2.9), 0.04, 6)
    f.box("ho_steel_white", (4.3, 4.7), (0.0, 0.05), (2.7, 3.1))
    f.cyl("ho_steel_white", (4.5, 1.95, 2.9), (3.5, 2.2, 2.9), 0.025, 4)
    f.cyl("ho_steel_white", (3.4, 2.1, 2.9), (3.4, 2.3, 2.9), 0.3, 10)
    covered_table(f, 1.4, 3.7)
    mayo_stand(f, 3.3, 4.5, covered=False)
    kick_bucket(f, 2.6, 2.2)
    cabinet_tall(f, W - PART - 0.45, W - PART, 1.0, 2.6, "-u")
    sink(f, 3.0, D - PART, -1)
    stool(f, 2.4, 4.8)
    wsign(ctx, f, "ho_clock", "uW", 4.2, 2.1, (0.3, 0.3), 0.04)
    wear(ctx, 3, 3, 3, 1)


@S(name="採血", floor="1F")
def blood_room(ctx):
    f = start(ctx, curtains=False)
    W, D = ctx.W, ctx.D
    # 採血台（腕を置く台が 3 つ並ぶ長い机）と丸椅子。ガラス管の立てと、針の廃棄箱
    f.box("ho_wood", (1.0, 4.2), (0.74, 0.78), (0.6, 1.3))
    f.box("ho_steel_white", (1.0, 1.04), (0.0, 0.74), (0.6, 1.3))
    f.box("ho_steel_white", (4.16, 4.2), (0.0, 0.74), (0.6, 1.3))
    f.box("ho_steel_white", (1.0, 4.2), (0.3, 0.33), (0.6, 0.64))
    for u in (1.6, 2.6, 3.6):
        f.box("ho_mattress", (u - 0.18, u + 0.18), (0.78, 0.86), (0.7, 1.2))
        stool(f, u, 2.0, fallen=(u == 3.6 and rnd.random() < 0.6))
    for u in (1.3, 3.1):
        f.box("ho_porcelain", (u, u + 0.4), (0.78, 0.88), (0.35, 0.55)) if False else None
    cb(f, "ho_red", 4.0, 0.9, 0.2, 0.2, 0.78, 0.98)
    f.box("ho_steel_white", (PART, PART + 0.5), (0.0, 0.85), (2.5, 4.4))
    f.box("ho_stainless", (PART, PART + 0.5), (0.85, 0.88), (2.5, 4.4))
    f.cyl("ho_steel_white", (PART + 0.25, 0.88, 3.4), (PART + 0.25, 1.05, 3.4), 0.1, 8)
    couch(f, W - PART - 0.64, 2.8, 1.9, 0.62, "v")
    wsign(ctx, f, "ho_op_poster_tb", "u0", 5.4, 1.65, (0.45, 0.64))
    wear(ctx, 3, 2, 2, 1)


@S(name="内科2", floor="1F")
def internal_2(ctx):
    f = start(ctx, curtains=False)
    W, D = ctx.W, ctx.D

    def extra():
        # 聴診器を掛けた衝立と、ベッド脇の踏み台
        f.box("ho_wood", (1.0, 1.04), (0.0, 1.6), (4.2, 5.4))
        f.box("ho_curtain", (1.04, 1.07), (0.3, 1.5), (4.25, 5.35))
        f.box("ho_wood", (5.0, 5.4), (0.0, 0.2), (1.8, 2.4))
        # 心電計のワゴン
        f.box("ho_steel_white", (3.6, 4.2), (0.0, 0.8), (5.2, 5.7))
        f.box("ho_baseboard", (3.65, 4.15), (0.8, 1.0), (5.25, 5.65))
    exam_core(ctx, f, "内科", extra=extra)
    exam_finish(ctx)


@S(name="理学療法", floor="1F")
def physical_therapy(ctx):
    f = start(ctx, curtains=False)
    W, D = ctx.W, ctx.D
    # 平行棒（鉄パイプ 2 本、2.4 m）と、歩行訓練のための踏み台
    for v in (1.4, 2.3):
        f.cyl("ho_stainless", (1.0, 0.9, v), (3.4, 0.9, v), 0.025, 6)
        for u in (1.0, 3.4):
            f.cyl("ho_stainless", (u, 0.0, v), (u, 0.9, v), 0.025, 6)
    f.box("ho_wood", (1.0, 3.4), (0.002, 0.05), (1.3, 2.4))
    # 治療台 2 台（足がスチール、座面は青）と、赤外線ランプ、ホットパック槽
    couch(f, 4.2, 3.0, 2.0, 0.7, "u", cover="ho_mattress")
    couch(f, 1.2, 4.6, 2.0, 0.7, "u")
    f.cyl("ho_steel_white", (5.3, 0.0, 3.0), (5.3, 1.5, 3.0), 0.02, 4)
    f.cyl("ho_steel_white", (5.3, 1.5, 3.0), (5.3, 1.7, 3.0), 0.15, 8)
    f.box("ho_steel_white", (5.1, 5.5), (0.0, 0.03), (2.8, 3.2))
    f.box("ho_stainless", (W - PART - 0.5, W - PART), (0.0, 0.9), (4.2, 5.4))
    f.box("ho_steel_white", (W - PART - 0.5, W - PART), (0.9, 0.95), (4.2, 5.4))
    f.box("ho_stainless", (PART, PART + 0.012), (0.9, 1.9), (3.0, 5.6))
    wear(ctx, 3, 2, 2, 1)


@S(name="ギプス", floor="1F")
def cast_room(ctx):
    f = start(ctx, curtains=False)
    W, D = ctx.W, ctx.D
    # ギプス台（厚いパッドの台）、水の溜まる流しと石膏のバケツ、巻いたギプス包帯の棚、置き去りの副木
    couch(f, 2.5, 1.5, 2.0, 0.7, "u")
    f.box("ho_steel_white", (W - PART - 0.6, W - PART), (0.0, 0.85), (1.0, 3.0))
    f.box("ho_stainless", (W - PART - 0.6, W - PART), (0.85, 0.88), (1.0, 3.0))
    f.cyl("ho_stainless", (W - 0.9, 0.88, 1.5), (W - 0.9, 1.15, 1.5), 0.02, 5)
    f.cyl("ho_steel_sash", (W - 1.2, 0.0, 3.6), (W - 1.2, 0.35, 3.6), 0.18, 8)
    f.box("ho_steel_white", (PART, PART + 0.35), (0.0, 1.7), (1.6, 4.4))
    for y in (0.35, 0.8, 1.25, 1.65):
        f.box("ho_steel_sash", (PART, PART + 0.35), (y, y + 0.02), (1.6, 4.4))
    for k, y in enumerate((0.37, 0.82, 1.27)):
        for v in (1.7, 2.3, 2.9, 3.5):
            f.box("ho_porcelain", (PART + 0.04, PART + 0.3), (y, y + 0.2), (v, v + 0.4))
    for _ in range(5):
        u, v = rnd.uniform(1.2, 4.0), rnd.uniform(3.4, 5.6)
        f.box("ho_porcelain", (u, u + 0.2), (0.002, 0.04), (v, v + 0.12))
    stool(f, 3.6, 3.6)
    wear(ctx, 3, 2, 2, 1)


@S(name="心電図", floor="2F")
def ecg_room(ctx):
    f = start(ctx, curtains=True)
    W, D = ctx.W, ctx.D
    couch(f, W - PART - 0.7, 1.4, 1.9, 0.65, "v")
    # 心電計のワゴン（記録紙が垂れる）と、電極のクリーム
    f.box("ho_steel_white", (3.6, 4.3), (0.0, 0.85), (1.0, 1.6))
    f.box("ho_baseboard", (3.65, 4.25), (0.85, 1.08), (1.05, 1.55))
    f.box("ho_chart", (3.7, 4.0), (0.6, 0.85), (1.6, 1.62))
    desk(f, 1.2, 2.6, 4.2, 4.9, "L")
    chair(f, 1.9, 3.5, "+v")
    sink(f, 4.2, D - PART, -1)
    wsign(ctx, f, "ho_op_poster_hands", "u0", 3.6, 1.6, (0.5, 0.7))
    wear(ctx, 3, 2, 2, 1)


@S(special="pass", floor="2F")
def pass_2f(ctx):
    # 中央廊下へ抜ける 2 階の広間。案内板と長椅子、割れた鉢植え
    ctx.open = True
    ctx.window_curtains = False
    f, W, D = ctx.f, ctx.W, ctx.D
    framed(ctx, f, "ho_op_board_guide", "u0", 2.6, 1.7, (1.2, 0.8), frame="ho_steel_sash")
    bench(f, "v", PART, 1, 3.3, 6.0)
    bench(f, "v", W - PART, -1, 0.5, 3.2)
    f.cyl("ho_porcelain", (5.2, 0.0, 5.7), (5.2, 0.5, 5.7), 0.2, 8)
    f.box("ho_leaves", (4.9, 5.6), (0.002, 0.02), (5.2, 6.0))
    flyer_on(f, 0.38, 4.3, 0.465, 80)
    wear(ctx, 3, 2, 2, 1)
