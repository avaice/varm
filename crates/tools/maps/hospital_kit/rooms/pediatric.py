# 小児科・産科: 3 階のプレイルームと院内学級、屋上庭園、4 階の新生児室・授乳室・陣痛室・分娩室・沐浴室（地図 mid）
# 部屋の座標は shell.Ctx のとおり。南の列（3 階、4 階）は u が +x、v が +z（v = 0 が外壁の内面、v = D が廊下側の壁の芯）
import math
import random

from .. import shell, outside
from .. import lib
from ..lib import (PART, TILE, rnd, bed, curtain, curtain_bunch, curl, dust, glass_bits, iv_stand, missing_tiles, paper, sink, stool,
                   wheelchair, rail)

MAPS = ("mid",)
HINGE = "ho_steel_white"


# ================= 小さな道具 =================
def pt(c, facing, a, b):
    # 椅子や机の座標。a は横、b は前（facing の向き）
    cu, cv = c
    return {"+u": (cu + b, cv + a), "-u": (cu - b, cv - a), "+v": (cu - a, cv + b), "-v": (cu + a, cv - b)}[facing]


def ob(f, mat, c, facing, a, y, b):
    ps = [pt(c, facing, a[i], b[j]) for i in (0, 1) for j in (0, 1)]
    f.box(mat, (min(p[0] for p in ps), max(p[0] for p in ps)), y, (min(p[1] for p in ps), max(p[1] for p in ps)))


class Wall:
    # 壁に沿って置く。a は壁に沿う座標、d は壁の面から部屋の中へ
    def __init__(self, ctx, side, inset=None):
        self.f, self.W, self.D, self.side = ctx.f, ctx.W, ctx.D, side
        self.inset = inset if inset is not None else (0.0 if side == "v0" else PART)

    def box(self, mat, a, y, d):
        i = self.inset
        if self.side == "v0":
            self.f.box(mat, a, y, (i + d[0], i + d[1]))
        elif self.side == "vD":
            self.f.box(mat, a, y, (self.D - i - d[1], self.D - i - d[0]))
        elif self.side == "u0":
            self.f.box(mat, (i + d[0], i + d[1]), y, a)
        else:
            self.f.box(mat, (self.W - i - d[1], self.W - i - d[0]), y, a)

    def plate(self, mat, a, y):
        # 壁に貼る絵や札
        self.box(mat, a, y, (0.003, 0.014))

    def at(self, a, d):
        i = self.inset
        return {"v0": (a, i + d), "vD": (a, self.D - i - d), "u0": (i + d, a), "uW": (self.W - i - d, a)}[self.side]

    def facing(self):
        # 壁から部屋の中を向く向き
        return {"v0": "+v", "vD": "-v", "u0": "+u", "uW": "-u"}[self.side]


def kid_chair(f, cu, cv, facing="-v", h=0.3, mat="ho_wood"):
    c = (cu, cv)
    ob(f, mat, c, facing, (-0.15, 0.15), (h - 0.03, h), (-0.15, 0.15))
    ob(f, mat, c, facing, (-0.15, 0.15), (h, h + 0.26), (-0.16, -0.13))
    for a in (-0.12, 0.12):
        for b in (-0.12, 0.12):
            ob(f, "ho_steel_sash", c, facing, (a - 0.015, a + 0.015), (0, h - 0.03), (b - 0.015, b + 0.015))


def fallen_chair(f, cu, cv, yaw=30):
    f.tilted("ho_wood", (cu, 0.16, cv), (0.3, 0.03, 0.3), (0, yaw, 90))
    f.tilted("ho_wood", (cu + 0.15 * math.cos(math.radians(yaw)), 0.03, cv - 0.15 * math.sin(math.radians(yaw))), (0.3, 0.26, 0.03), (0, yaw, 0))
    f.cyl("ho_steel_sash", (cu, 0.3, cv - 0.1), (cu + 0.15, 0.04, cv - 0.1), 0.015, 4)


def kid_table(f, cu, cv, a, b, h=0.5, mat="ho_wood", facing="+u"):
    # 木の小さな机。a は facing に直角の向きの長さ、b は facing の向きの長さ
    c = (cu, cv)
    ob(f, mat, c, facing, (-a / 2, a / 2), (h - 0.035, h), (-b / 2, b / 2))
    for sa in (-1, 1):
        for sb in (-1, 1):
            ob(f, mat, c, facing, (sa * (a / 2 - 0.06) - 0.025, sa * (a / 2 - 0.06) + 0.025), (0, h - 0.035), (sb * (b / 2 - 0.06) - 0.025, sb * (b / 2 - 0.06) + 0.025))


def school_desk(f, cu, cv, facing="+u"):
    # 小学校の机。木の天板に鋼管の脚、下に棚
    c = (cu, cv)
    ob(f, "ho_wood", c, facing, (-0.3, 0.3), (0.67, 0.7), (-0.2, 0.2))
    for sa in (-1, 1):
        for sb in (-1, 1):
            ob(f, "ho_steel_sash", c, facing, (sa * 0.26 - 0.015, sa * 0.26 + 0.015), (0, 0.67), (sb * 0.16 - 0.015, sb * 0.16 + 0.015))
    ob(f, "ho_wood", c, facing, (-0.26, 0.26), (0.36, 0.38), (-0.16, 0.12))


def bookcase(f, wall, a, h=0.7, depth=0.3, mat="ho_wood", toys=False):
    # 低い本棚。正面から本の背が見える
    a0, a1 = a
    wall.box(mat, (a0, a1), (0.0, h), (0.0, 0.02))
    wall.box(mat, (a0, a0 + 0.03), (0.0, h), (0.02, depth))
    wall.box(mat, (a1 - 0.03, a1), (0.0, h), (0.02, depth))
    wall.box(mat, (a0, a1), (h - 0.03, h), (0.02, depth))
    wall.box("ho_mi_books", (a0 + 0.03, a1 - 0.03), (0.03, h - 0.03), (0.02, depth - 0.03))
    wall.box(mat, (a0 + 0.03, a1 - 0.03), (0.0, 0.03), (0.02, depth - 0.03))


def blocks(f, cu, cv, n, spread=0.5):
    for k in range(n):
        s = rnd.uniform(0.07, 0.11)
        u, v = cu + rnd.uniform(-spread, spread), cv + rnd.uniform(-spread, spread)
        f.tilted("ho_mi_toy", (u, s / 2 + 0.006, v), (s, s, s), (0, rnd.uniform(0, 90), 0))


def teddy(f, cu, cv, yaw=0):
    m = "ho_mi_plush"
    f.tilted(m, (cu, 0.2, cv), (0.24, 0.3, 0.2), (8, yaw, 0))
    f.tilted(m, (cu, 0.42, cv + 0.01), (0.2, 0.18, 0.18), (0, yaw, 0))
    f.tilted(m, (cu, 0.07, cv + 0.15), (0.26, 0.1, 0.16), (0, yaw, 0))
    f.tilted(m, (cu, 0.5, cv), (0.3, 0.08, 0.05), (0, yaw, 0))


def tricycle(f, cu, cv):
    # 三輪車（前輪が +v）
    f.cyl("ho_steel_sash", (cu - 0.03, 0.17, cv + 0.34), (cu + 0.03, 0.17, cv + 0.34), 0.17, 8)
    f.cyl("ho_red", (cu - 0.2, 0.08, cv - 0.12), (cu + 0.2, 0.08, cv - 0.12), 0.01, 4)
    for s in (-1, 1):
        f.cyl("ho_steel_sash", (cu + s * 0.2, 0.08, cv - 0.12), (cu + s * 0.23, 0.08, cv - 0.12), 0.08, 6)
        f.cyl("ho_red", (cu + s * 0.05, 0.1, cv + 0.34), (cu + s * 0.05, 0.62, cv + 0.3), 0.012, 4)
    f.cyl("ho_red", (cu, 0.1, cv - 0.12), (cu, 0.4, cv + 0.3), 0.015, 4)
    f.box("ho_mattress", (cu - 0.09, cu + 0.09), (0.36, 0.4), (cv - 0.16, cv + 0.02))


def crayon_sheets(f, us, vs, n):
    for _ in range(n):
        f.tilted("ho_mi_art1", (rnd.uniform(*us), 0.003, rnd.uniform(*vs)), (0.297, 0.002, 0.21), (0, rnd.uniform(0, 180), 0))


def room_sign(ctx, key):
    # 廊下に突き出す札（shell の室名札と同じ付け方）
    f, D = ctx.f, ctx.D
    u = ctx.door[0] - 0.2
    top = ctx.ch - 0.2
    f.tilted(f"ho_mi_sign_{key}", (u, top - 0.27, D + PART + 0.18), (0.02, 0.25, 0.34))
    f.box("ho_stainless", (u - 0.01, u + 0.01), (top - 0.14, top), (D + PART + 0.1, D + PART + 0.12))


def wear(ctx, tiles=3, peel=3, d=4):
    f, W, D = ctx.f, ctx.W, ctx.D
    missing_tiles(f, (PART, W - PART), (0.3, D - PART), tiles, 1)
    for _ in range(peel):
        if rnd.random() < 0.5:
            curl(f, W - PART, rnd.uniform(1.6, 2.4), rnd.uniform(1.0, D - 1.0), "u", -1)
        else:
            curl(f, PART, rnd.uniform(1.6, 2.4), rnd.uniform(1.0, D - 1.0), "u", 1)
    dust(f, (PART, W - PART), (0.3, D - 0.4), 2)


def hang_door(ctx, state="open"):
    ctx.door_state = state


# ================= 3 階 プレイルーム =================
@shell.room(name="プレイルーム", floor="3F", maps=MAPS)
def playroom(ctx):
    ctx.open = True
    ctx.door_state = "open"
    ctx.wet = 0.12
    f, W, D, ch = ctx.f, ctx.W, ctx.D, ctx.ch
    S, N, WW, E = Wall(ctx, "v0"), Wall(ctx, "vD"), Wall(ctx, "u0"), Wall(ctx, "uW")
    # 屋上庭園への鉄の両開き戸。左は外へ開ききり、右は少し開いたまま
    for hu, sgn, ang in ((1.84, 1, 88), (4.16, -1, 38)):
        a = math.radians(ang)
        f.tilted("ho_steel_sash", (hu + sgn * 0.6 * math.cos(a), 1.05, -0.1 - 0.6 * math.sin(a)), (1.18, 2.1, 0.04), (0, sgn * ang, 0))
    f.box("ho_stainless", (1.9, 1.94), (0.95, 1.1), (-0.3, -0.2))
    # 壁画（動物たち）と、その下の低い本棚
    WW.plate("ho_mi_mural", (1.2, 4.0), (0.9, 2.3))
    bookcase(f, WW, (1.0, 4.2), 0.6)
    blocks(f, 0.4, 2.0, 3, 0.15)
    f.box("ho_mi_toy", (PART + 0.02, PART + 0.3), (0.6, 0.66), (1.2, 1.6))
    teddy(f, 0.4, 3.4, 90)
    # 東の壁: 子どもの絵と低い本棚
    bookcase(f, E, (1.4, 4.8), 0.7)
    E.plate("ho_mi_art1", (1.3, 2.5), (1.15, 1.95))
    E.plate("ho_mi_art2", (3.2, 4.4), (1.15, 1.95))
    f.box("ho_porcelain", (W - PART - 0.3, W - PART - 0.28), (0.72, 0.76), (2.5, 2.9))
    # 南の壁: 戸の右にクレヨン画「ようこ 7さい」。下に玩具箱
    S.plate("ho_mi_crayon", (4.45, 5.75), (1.05, 2.02))
    S.box("ho_mi_toy", (4.4, 5.8), (0, 0.5), (0.0, 0.4))
    S.box("ho_wood", (4.38, 5.82), (0.5, 0.53), (0.0, 0.42))
    bookcase(f, S, (0.2, 1.6), 0.55)
    f.box("ho_clock", (0.75, 1.05), (1.75, 2.05), (0.003, 0.02))
    # 北の壁（廊下側）の時計
    N.plate("ho_clock", (3.6, 3.9), (2.0, 2.3))
    # 道路のカーペットと、散らかった玩具
    f.box("ho_mi_rug", (2.5, 4.9), (0.002, 0.008), (1.5, 3.7))
    blocks(f, 3.4, 2.5, 5, 0.5)
    tricycle(f, 5.3, 1.1)
    # 木の小さな机と椅子
    kid_table(f, 4.2, 5.3, 1.0, 0.6, facing="+u")
    kid_chair(f, 3.9, 4.6, "+v")
    kid_chair(f, 4.5, 4.6, "+v")
    kid_chair(f, 3.9, 6.0, "-v")
    kid_chair(f, 4.5, 6.0, "-v")
    kid_chair(f, 5.0, 5.3, "-u")
    fallen_chair(f, 5.1, 3.6)
    for k in range(3):
        f.cyl("ho_red" if k == 1 else "ho_mi_toy", (3.95 + 0.1 * k, 0.5 + 0.004, 5.2 + 0.05 * k), (4.1 + 0.1 * k, 0.5 + 0.004, 5.3 + 0.1 * k), 0.007, 4)
    crayon_sheets(f, (3.6, 5.0), (4.4, 5.6), 3)
    paper(f, 1.2, 1.6, material="ho_chart")
    wear(ctx, 3, 3)
    room_sign(ctx, "play")


# ================= 3 階 院内学級 =================
@shell.room(name="院内学級", floor="3F", maps=MAPS)
def classroom(ctx):
    ctx.open = True
    ctx.door_state = "open"
    ctx.window_curtains = True
    ctx.wet = 0.1
    f, W, D, ch = ctx.f, ctx.W, ctx.D, ctx.ch
    S, N, WW, E = Wall(ctx, "v0"), Wall(ctx, "vD"), Wall(ctx, "u0"), Wall(ctx, "uW")
    # 黒板（東の壁）と粉受け
    E.plate("ho_mi_blackboard", (1.5, 4.9), (0.85, 1.95))
    E.box("ho_wood", (1.46, 4.94), (0.8, 0.85), (0.0, 0.09))
    f.box("ho_porcelain", (W - PART - 0.06, W - PART - 0.02), (0.85, 0.89), (2.4, 2.6))
    f.box("ho_mattress", (W - PART - 0.1, W - PART - 0.02), (0.85, 0.9), (3.8, 3.95))
    # 西の壁: 時間割とひらがな表
    WW.plate("ho_mi_jikanwari", (2.3, 3.4), (1.05, 1.88))
    WW.plate("ho_mi_aiueo", (4.1, 4.65), (1.05, 1.81))
    # 北の壁（廊下側）: カレンダーと作品
    N.plate("ho_calendar", (2.4, 2.8), (1.4, 1.9))
    N.plate("ho_mi_art2", (3.1, 4.3), (1.3, 2.1))
    N.box("ho_steel_sash", (0.1, 0.65), (0, 1.8), (0.0, 0.45))
    N.box("ho_baseboard", (0.2, 0.55), (1.3, 1.34), (0.45, 0.46))
    # 机と椅子（黒板に向かう）。1 脚は倒れ、1 脚は窓際に動かされた
    for ud in (2.7, 3.9):
        for vd in (1.9, 3.1, 4.3):
            if (ud, vd) == (2.7, 4.3):
                continue
            school_desk(f, ud, vd, "+u")
            if (ud, vd) == (3.9, 3.1):
                fallen_chair(f, ud - 0.5, vd, 80)
            elif (ud, vd) == (2.7, 1.9):
                kid_chair(f, 1.8, 1.2, "+v", 0.34)
            else:
                kid_chair(f, ud - 0.42, vd, "+u", 0.34)
    # 先生の机と椅子、足踏みオルガン
    kid_table(f, 5.3, 5.5, 1.2, 0.6, 0.74, facing="+u")
    kid_chair(f, 4.6, 5.5, "+u", 0.44)
    ob(f, "ho_wood", (3.7, D - 0.4), "-v", (-0.6, 0.6), (0.2, 0.9), (-0.0, 0.34))
    ob(f, "ho_wood", (3.7, D - 0.4), "-v", (-0.6, 0.6), (0.9, 0.95), (-0.0, 0.36))
    ob(f, "ho_porcelain", (3.7, D - 0.4), "-v", (-0.55, 0.55), (0.7, 0.74), (0.34, 0.5))
    # 病室から来た子のための車椅子と点滴台
    iv_stand(f, 1.55, 3.6)
    crayon_sheets(f, (1.0, 2.2), (4.6, 5.8), 3)
    paper(f, 3.2, 0.9, material="ho_chart")
    wear(ctx, 3, 3)
    room_sign(ctx, "class")


# ================= 4 階 新生児室 =================
@shell.room(name="新生児室", floor="4F", maps=MAPS)
def nursery(ctx):
    ctx.open = True
    ctx.door_state = "closed"
    ctx.wet = 0.15
    ctx.radiators = False
    f, W, D, ch = ctx.f, ctx.W, ctx.D, ctx.ch
    # 廊下側のガラス窓。ガラスは割れ、枠だけ残る
    u0, u1 = 2.4, 5.7
    ctx.holes.append(("vD", u0, u1, 0.85, 2.1))
    f.box("ho_wood", (u0 - 0.04, u1 + 0.04), (0.85, 0.89), (D - 0.11, D + 0.11))
    f.box("ho_steel_sash", (u0 - 0.04, u0 + 0.02), (0.89, 2.1), (D - 0.1, D + 0.1))
    f.box("ho_steel_sash", (u1 - 0.02, u1 + 0.04), (0.89, 2.1), (D - 0.1, D + 0.1))
    for u in (3.5, 4.6):
        f.box("ho_steel_sash", (u - 0.03, u + 0.03), (0.89, 2.1), (D - 0.08, D + 0.08))
    f.box("ho_steel_sash", (u0 - 0.04, u1 + 0.04), (1.9, 1.96), (D - 0.07, D + 0.07))
    f.tilted("ho_glass", (u0 + 0.12, 1.72, D - 0.02), (0.22, 0.34, 0.006), (0, 0, 20))
    f.tilted("ho_glass", (5.45, 1.78, D + 0.01), (0.18, 0.28, 0.006), (0, 0, -35))
    f.tilted("ho_glass", (4.05, 0.96, D + 0.04), (0.2, 0.05, 0.006), (0, 0, 15))
    glass_bits(f, (u0, u1), (D - 1.0, D - 0.15), 5)
    glass_bits(f, (u0, u1), (D + 0.2, D + 0.8), 3)
    # 窓の上の掲示（廊下側）
    f.box("ho_mi_notice", (2.5, 3.1), (2.12, 2.52), (D + PART, D + PART + 0.012))
    # 空のベビーコット。名札だけが残る
    cots = [(2.6, 4.1), (4.9, 4.1), (3.7, 2.7), (2.5, 2.2), (4.9, 1.4)]
    for k, (u, v) in enumerate(cots):
        cot(f, u, v, card=k % 2 == 0, blanket=(k == 4))
    # 倒れたコットと、窓際の台
    f.tilted("ho_porcelain", (1.4, 0.22, 2.4), (0.6, 0.3, 0.9), (0, 20, 78))
    f.box("ho_steel_white", (1.0, 1.9), (0.0, 0.8), (0.2, 0.7))
    f.box("ho_stainless", (1.0, 1.9), (0.8, 0.83), (0.2, 0.7))
    f.box("ho_blanket", (1.1, 1.5), (0.83, 0.87), (0.3, 0.6))
    # 開院記念の写真を立てかけた画架
    easel(f, 3.75, 5.45)
    sink(f, 0.9, D - PART, -1)
    wear(ctx, 2, 3)
    room_sign(ctx, "nursery")


def cot(f, cu, cv, card=False, blanket=False):
    # 鋼管の脚に白い槽（ベビーコット）。幅 0.6、長さ 0.9、高さ 0.85
    for sa in (-1, 1):
        for sb in (-1, 1):
            f.box("ho_steel_white", (cu + sa * 0.27 - 0.015, cu + sa * 0.27 + 0.015), (0, 0.6), (cv + sb * 0.4 - 0.015, cv + sb * 0.4 + 0.015))
    for s in (-1, 1):
        f.box("ho_porcelain", (cu + s * 0.3 - (0.02 if s > 0 else 0), cu + s * 0.3 + (0 if s > 0 else 0.02)), (0.63, 0.82), (cv - 0.45, cv + 0.45))
        f.box("ho_porcelain", (cu - 0.28, cu + 0.28), (0.63, 0.82), (cv + s * 0.45 - (0.02 if s > 0 else 0), cv + s * 0.45 + (0 if s > 0 else 0.02)))
    f.box("ho_mattress", (cu - 0.27, cu + 0.27), (0.63, 0.7), (cv - 0.42, cv + 0.42))
    if blanket:
        f.tilted("ho_blanket", (cu, 0.72, cv - 0.1), (0.4, 0.04, 0.5), (0, 12, 0))
    if card:
        f.box("ho_mi_card", (cu - 0.07, cu + 0.07), (0.7, 0.78), (cv + 0.455, cv + 0.462))


def easel(f, cu, cv):
    # 三脚の画架と、写真「開院記念 第1号」
    for du, dv, top in ((-0.2, 0.0, 0.0), (0.2, 0.0, 0.0)):
        f.cyl("ho_wood", (cu + du, 0, cv - 0.05), (cu + du * 0.3, 1.5, cv - 0.18), 0.015, 4)
    f.cyl("ho_wood", (cu, 0, cv - 0.5), (cu, 1.4, cv - 0.2), 0.014, 4)
    f.tilted("ho_wood", (cu, 0.52, cv - 0.07), (0.5, 0.02, 0.05), (0, 0, 0))
    f.tilted("ho_mi_photo", (cu, 0.97, cv - 0.07), (0.46, 0.62, 0.016), (-12, 0, 0))


# ================= 4 階 授乳室 =================
@shell.room(name="授乳室", floor="4F", maps=MAPS)
def nursing(ctx):
    ctx.open = True
    ctx.wet = 0.12
    ctx.radiators = False
    ctx.window_curtains = True
    f, W, D = ctx.f, ctx.W, ctx.D
    # 肘掛け椅子が窓に向かう
    for u, v, fl in ((1.6, 1.5, False), (3.0, 1.5, False), (4.4, 1.8, True)):
        if fl:
            f.tilted("ho_wood", (u, 0.3, v), (0.55, 0.5, 0.06), (0, 20, 75))
            f.tilted("ho_mattress", (u, 0.06, v + 0.3), (0.5, 0.1, 0.5), (0, 20, 0))
        else:
            ob(f, "ho_wood", (u, v), "-v", (-0.28, 0.28), (0.4, 0.45), (-0.27, 0.27))
            ob(f, "ho_mattress", (u, v), "-v", (-0.25, 0.25), (0.45, 0.52), (-0.24, 0.24))
            ob(f, "ho_wood", (u, v), "-v", (-0.28, 0.28), (0.45, 0.95), (-0.3, -0.27))
            ob(f, "ho_mattress", (u, v), "-v", (-0.24, 0.24), (0.52, 0.9), (-0.27, -0.2))
            for a in (-0.28, 0.28):
                ob(f, "ho_wood", (u, v), "-v", (a - 0.02, a + 0.02), (0.55, 0.6), (-0.25, 0.25))
                for b in (-0.25, 0.25):
                    ob(f, "ho_wood", (u, v), "-v", (a - 0.02, a + 0.02), (0, 0.55), (b - 0.02, b + 0.02))
    stool(f, 1.6, 0.6)
    # おむつ交換台と、ミルクを作る流し台
    f.box("ho_steel_white", (PART, PART + 0.6), (0, 0.8), (2.6, 4.0))
    f.box("ho_mattress", (PART, PART + 0.58), (0.8, 0.86), (2.65, 3.95))
    f.box("ho_stainless", (PART + 0.6, PART + 0.64), (0.8, 0.95), (2.6, 4.0))
    W_ = Wall(ctx, "uW")
    W_.box("ho_steel_white", (3.4, 5.6), (0, 0.85), (0, 0.55))
    W_.box("ho_stainless", (3.4, 5.6), (0.85, 0.88), (0, 0.58))
    for k in range(5):
        u, v = W - PART - 0.2 - 0.12 * (k % 2), 3.7 + 0.2 * k
        f.cyl("ho_porcelain", (u, 0.88, v), (u, 1.02, v), 0.03, 6)
    f.box("ho_stainless", (W - PART - 0.45, W - PART - 0.05), (0.88, 1.1), (5.0, 5.5))
    Wall(ctx, "vD").plate("ho_clock", (3.3, 3.6), (2.0, 2.3))
    wear(ctx, 2, 2)
    room_sign(ctx, "nurse")


# ================= 4 階 陣痛室 =================
@shell.room(name="陣痛室", floor="4F", maps=MAPS)
def labor(ctx):
    ctx.open = True
    ctx.wet = 0.15
    ctx.radiators = False
    f, W, D, ch = ctx.f, ctx.W, ctx.D, ctx.ch
    for v, mat, raised in ((1.7, True, 30),):
        rail(f, ch, PART, 2.0, (v - 0.55, v + 0.55))
        bed(f, PART + 1.02, v, "-u", mattress=mat, raised=raised, skew=rnd.uniform(-3, 3), pillow=mat, blanket=1 if mat else None)
    curtain_bunch(f, ch - 0.03, "v", 2.0, 2.85, 1.7)
    # 分娩監視装置のワゴン、長椅子、椅子
    f.box("ho_steel_white", (3.4, 3.9), (0.0, 0.08), (3.4, 3.9))
    f.cyl("ho_stainless", (3.65, 0.08, 3.65), (3.65, 0.95, 3.65), 0.025, 5)
    f.box("ho_porcelain", (3.4, 3.95), (0.95, 1.2), (3.45, 3.9))
    f.box("ho_crt", (3.4, 3.41), (1.0, 1.15), (3.5, 3.85))
    f.box("ho_wood", (W - PART - 0.5, W - PART - 0.05), (0, 0.4), (1.0, 3.0))
    f.box("ho_mattress", (W - PART - 0.47, W - PART - 0.08), (0.4, 0.48), (1.05, 2.95))
    f.box("ho_wood", (W - PART - 0.16, W - PART - 0.06), (0.48, 0.85), (1.05, 2.95))
    kid_chair(f, 4.3, 4.6, "-u", 0.45)
    sink(f, 3.0, D - PART, -1)
    papers_ = [(2.6, 5.0), (3.6, 2.2)]
    for u, v in papers_:
        paper(f, u, v, material="ho_chart")
    wear(ctx, 3, 3)
    room_sign(ctx, "labor")


# ================= 4 階 分娩室 =================
def delivery_table(f, cu, cv, tilt=28):
    # 分娩台。頭が +v、足が -v（窓の側）
    f.box("ho_stainless", (cu - 0.5, cu + 0.5), (0, 0.05), (cv - 0.5, cv + 0.5))
    f.box("ho_steel_white", (cu - 0.2, cu + 0.2), (0.05, 0.74), (cv - 0.25, cv + 0.2))
    f.box("ho_mi_vinyl", (cu - 0.38, cu + 0.38), (0.74, 0.84), (cv - 0.3, cv + 0.32))
    a = math.radians(tilt)
    f.tilted("ho_mi_vinyl", (cu, 0.84 + 0.4 * math.sin(a) + 0.04, cv + 0.32 + 0.4 * math.cos(a)), (0.7, 0.08, 0.8), (-tilt, 0, 0))
    for s in (-1, 1):
        # 足台（支柱と脚受け）
        f.cyl("ho_stainless", (cu + s * 0.42, 0.8, cv - 0.15), (cu + s * 0.5, 1.15, cv - 0.55), 0.015, 5)
        f.tilted("ho_mi_vinyl", (cu + s * 0.5, 1.12, cv - 0.6), (0.14, 0.1, 0.4), (-25, 0, 0))
        f.cyl("ho_stainless", (cu + s * 0.4, 0.84, cv + 0.15), (cu + s * 0.5, 1.02, cv + 0.15), 0.012, 5)
    f.tilted("ho_stainless", (cu, 0.6, cv - 0.55), (0.34, 0.12, 0.3), (0, 0, 0))
    f.tilted("ho_mi_drape", (cu - 0.5, 0.82, cv - 0.3), (0.5, 0.012, 0.7), (0, 0, 40))


def lamp(f, cu, cv, ch, lenses=3):
    # 天井から吊る無影灯
    f.cyl("ho_steel_white", (cu, ch, cv), (cu, ch - 0.02, cv), 0.14, 8)
    f.cyl("ho_steel_white", (cu, ch - 0.02, cv), (cu, 2.2, cv), 0.03, 5)
    f.cyl("ho_steel_white", (cu, 2.2, cv), (cu + 0.5, 2.2, cv), 0.025, 5)
    f.cyl("ho_steel_white", (cu + 0.5, 2.2, cv), (cu + 0.5, 2.0, cv), 0.03, 5)
    f.cyl("ho_porcelain", (cu + 0.5, 1.95, cv), (cu + 0.5, 2.06, cv), 0.34, 10)
    for k in range(lenses):
        a = k * 2 * math.pi / lenses
        f.cyl("ho_glass", (cu + 0.5 + 0.17 * math.cos(a), 1.915, cv + 0.17 * math.sin(a)), (cu + 0.5 + 0.17 * math.cos(a), 1.93, cv + 0.17 * math.sin(a)), 0.07, 6)


def trolley(f, cu, cv, items=True):
    for sa in (-1, 1):
        for sb in (-1, 1):
            f.box("ho_stainless", (cu + sa * 0.27 - 0.015, cu + sa * 0.27 + 0.015), (0, 0.8), (cv + sb * 0.17 - 0.015, cv + sb * 0.17 + 0.015))
    f.box("ho_stainless", (cu - 0.3, cu + 0.3), (0.8, 0.82), (cv - 0.2, cv + 0.2))
    f.box("ho_stainless", (cu - 0.28, cu + 0.28), (0.25, 0.27), (cv - 0.18, cv + 0.18))
    if items:
        f.box("ho_mi_drape", (cu - 0.2, cu + 0.1), (0.82, 0.84), (cv - 0.12, cv + 0.12))
        f.cyl("ho_stainless", (cu + 0.12, 0.83, cv), (cu + 0.28, 0.83, cv + 0.05), 0.012, 4)


def gas_panel(f, wall, a):
    wall.box("ho_steel_white", (a - 0.3, a + 0.3), (1.2, 1.5), (0, 0.06))
    for k in (-1, 0, 1):
        p, q = wall.at(a + k * 0.18, 0.06), wall.at(a + k * 0.18, 0.14)
        f.cyl("ho_stainless", (p[0], 1.35, p[1]), (q[0], 1.35, q[1]), 0.03, 6)


@shell.room(name="分娩室1", floor="4F", maps=MAPS)
def delivery1(ctx):
    ctx.open = True
    ctx.wet = 0.2
    ctx.radiators = False
    ctx.lining = True
    ctx.floor_material = "ho_mosaic"
    ctx.fixtures = False
    f, W, D, ch = ctx.f, ctx.W, ctx.D, ctx.ch
    delivery_table(f, 3.0, 3.3)
    lamp(f, 2.5, 3.2, ch)
    trolley(f, 1.4, 1.2)
    # 新生児を診るウォーマー台と、壁の酸素・吸引
    f.box("ho_steel_white", (4.7, 5.5), (0.0, 0.8), (4.9, 5.7))
    f.box("ho_mattress", (4.75, 5.45), (0.8, 0.86), (4.95, 5.65))
    for s in (-1, 1):
        f.box("ho_stainless", (4.7 + (0.78 if s > 0 else 0), 4.72 + (0.78 if s > 0 else 0)), (0.86, 1.0), (4.9, 5.7))
    gas_panel(f, Wall(ctx, "u0"), 3.0)
    Wall(ctx, "vD").plate("ho_clock", (3.3, 3.6), (2.0, 2.3))
    f.box("ho_red", (2.5, 3.1), (2.3, 2.4), (D - PART - 0.03, D - PART))
    f.tilted("ho_stainless", (5.4, 0.12, 1.3), (0.3, 0.24, 0.3), (0, 20, 0))
    from ..lib import fixture
    fixture(f, 1.5, 4.9, ch)
    fixture(f, 4.5, 1.6, ch, fallen=True)
    sink(f, 1.5, D - PART, -1)
    wear(ctx, 2, 3)
    room_sign(ctx, "birth")


@shell.room(name="分娩室2", floor="4F", maps=MAPS)
def delivery2(ctx):
    ctx.open = True
    ctx.wet = 0.1
    ctx.radiators = False
    ctx.lining = True
    ctx.floor_material = "ho_mosaic"
    f, W, D, ch = ctx.f, ctx.W, ctx.D, ctx.ch
    delivery_table(f, 3.0, 3.4, 20)
    lamp(f, 2.5, 3.3, ch, 2)
    trolley(f, 1.3, 1.5, False)
    Wall(ctx, "vD").plate("ho_calendar", (3.4, 3.8), (1.4, 1.9))
    wear(ctx, 3, 3)
    room_sign(ctx, "birth")


# ================= 4 階 沐浴室 =================
@shell.room(name="沐浴室", floor="4F", maps=MAPS)
def bath(ctx):
    ctx.open = True
    ctx.wet = 0.15
    ctx.radiators = False
    f, W, D, ch = ctx.f, ctx.W, ctx.D, ctx.ch
    S = Wall(ctx, "v0")
    # 窓の下の、タイル張りの台に埋めたステンレスの沐浴槽
    for a0 in (0.7, 2.9):
        S.box("ho_tile_white", (a0, a0 + 1.5), (0, 0.75), (0.0, 0.7))
        S.box("ho_stainless", (a0, a0 + 1.5), (0.75, 0.78), (0.0, 0.7))
        for d in (0.0, 0.62):
            S.box("ho_stainless", (a0 + 0.1, a0 + 1.4), (0.78, 0.95), (d + 0.04, d + 0.08))
        for a in (a0 + 0.1, a0 + 1.36):
            S.box("ho_stainless", (a, a + 0.04), (0.78, 0.95), (0.08, 0.62))
        f.cyl("ho_stainless", (a0 + 0.75, 0.9, 0.04), (a0 + 0.75, 1.1, 0.04), 0.015, 5)
        f.cyl("ho_stainless", (a0 + 0.75, 1.1, 0.04), (a0 + 0.75, 1.1, 0.3), 0.012, 5)
    # 沐浴台と体重計
    f.box("ho_steel_white", (1.2, 2.0), (0.0, 0.85), (3.0, 3.6))
    f.box("ho_mattress", (1.2, 2.0), (0.85, 0.9), (3.0, 3.6))
    f.box("ho_steel_white", (4.5, 5.0), (0.0, 0.9), (3.4, 3.9))
    f.box("ho_porcelain", (4.45, 5.05), (0.9, 0.95), (3.35, 3.95))
    f.cyl("ho_porcelain", (4.75, 0.95, 3.65), (4.75, 1.0, 3.65), 0.1, 8)
    # 床の青いたらい、湯桶
    f.cyl("ho_mi_drape", (3.3, 0.0, 2.4), (3.3, 0.18, 2.4), 0.22, 8)
    f.tilted("ho_stainless", (5.2, 0.1, 2.2), (0.3, 0.2, 0.3), (0, 20, 70))
    sink(f, 5.0, D - PART, -1)
    wear(ctx, 0, 2)
    room_sign(ctx, "bath")


# ================= 屋上庭園（中央診療棟の屋上、高さ 7.8） =================
GX0, GX1, GZ0, GZ1 = 54.15, 77.85, -15.85, -0.15
DOOR = (61.8, 64.2)
LINTEL = 2.6
Y0 = 7.8


def open_door_gap():
    # 病棟 3 階の外壁と、中央診療棟の立ち上がり、笠木に扉の開口をあける
    # 骨組みは、外の棟を作らない地図では扉を閉じたままにするので、できた立体を切る
    g0, g1 = DOOR
    out = []
    for s in lib.solids:
        if s["type"] != "box" or s.get("rotate"):
            out.append(s)
            continue
        lo, hi = s["min"], s["max"]
        hit = lo[0] < g0 - 1e-6 and hi[0] > g1 + 1e-6
        kind = None
        if hit and s["material"] == "ho_facade" and abs(lo[2] + 0.15) < 1e-3 and abs(hi[2]) < 1e-3 and abs(lo[1] - Y0) < 1e-3:
            kind = "parapet"
        elif hit and s["material"] == "ho_slab" and abs(lo[1] - (Y0 + 1.1)) < 1e-3 and lo[2] < -0.1 and hi[2] > 0.0 and hi[2] < 0.1:
            kind = "cap"
        elif hit and s["material"] in ("ho_wall_low", "ho_wall_up") and abs(lo[2]) < 1e-3 and abs(hi[2] - 0.2) < 1e-3 and Y0 - 0.02 < lo[1] < Y0 + 4 and hi[1] < Y0 + 3.7:
            kind = "wall"
        elif hit and s["material"] == "ho_facade" and abs(lo[2] + 0.05) < 1e-3 and abs(hi[2]) < 1e-3 and lo[1] < Y0 and hi[1] > Y0 + 3 and hi[1] < Y0 + 3.7:
            kind = "skin"
        if not kind:
            out.append(s)
            continue
        for xs, ys in (((lo[0], g0), (lo[1], hi[1])), ((g1, hi[0]), (lo[1], hi[1]))):
            out.append({**s, "min": [xs[0], ys[0], lo[2]], "max": [xs[1], ys[1], hi[2]]})
        top = Y0 + LINTEL
        if kind in ("wall", "skin") and hi[1] > top:
            out.append({**s, "min": [g0, max(lo[1], top), lo[2]], "max": [g1, hi[1], hi[2]]})
    lib.solids[:] = out
    # 戸口の木枠
    lib.box("ho_wood", (g0 - 0.05, g0), (Y0, Y0 + LINTEL), (-0.06, 0.22))
    lib.box("ho_wood", (g1, g1 + 0.05), (Y0, Y0 + LINTEL), (-0.06, 0.22))
    lib.box("ho_wood", (g0 - 0.05, g1 + 0.05), (Y0 + LINTEL, Y0 + LINTEL + 0.06), (-0.06, 0.22))


def bed_walls(x0, x1, z0, z1, h=0.45, t=0.2, sides="nsew"):
    y = (Y + 0.0, Y + h)
    if "s" in sides:
        lib.box("ho_mi_brick", (x0, x1), y, (z0, z0 + t))
    if "n" in sides:
        lib.box("ho_mi_brick", (x0, x1), y, (z1 - t, z1))
    zs = (z0 + (t if "s" in sides else 0), z1 - (t if "n" in sides else 0))
    if "w" in sides:
        lib.box("ho_mi_brick", (x0, x0 + t), y, zs)
    if "e" in sides:
        lib.box("ho_mi_brick", (x1 - t, x1), y, zs)
    lib.box("ho_mi_soil", (x0 + (t if "w" in sides else 0), x1 - (t if "e" in sides else 0)), (Y, Y + h - 0.08), zs)


Y = Y0 + 0.006


def stalks(g, x0, x1, z0, z1, n, top=0.7):
    # 枯れた茎と、頭を垂れた枯れ花、枯れ草の塊
    for k in range(n):
        x, z = g.uniform(x0, x1), g.uniform(z0, z1)
        h = g.uniform(0.3, top)
        tx, tz = x + g.uniform(-0.15, 0.15), z + g.uniform(-0.15, 0.15)
        lib.cylinder("ho_mi_stalk", [x, Y + 0.37, z], [tx, Y + 0.37 + h, tz], 0.012, 4)
        if k % 2 == 0:
            lib.tilted("ho_mi_stalk", [tx, Y + 0.37 + h, tz], [0.09, 0.05, 0.09], [g.uniform(-30, 30), g.uniform(0, 90), g.uniform(-30, 30)])
    for _ in range(2):
        x, z = g.uniform(x0, x1), g.uniform(z0, z1)
        s = g.uniform(0.07, 0.12)
        lib.tilted("ho_mi_stalk", [x, Y + 0.37 + s * 0.5, z], [s * 1.6, s, s * 1.4], [g.uniform(-15, 15), g.uniform(0, 90), g.uniform(-15, 15)])


def bench(x, z, facing="+z", w=1.6):
    # 緑のペンキが剥げた公園のベンチ
    s = 1 if facing == "+z" else -1
    lib.box("ho_mi_greenpaint", (x - w / 2, x + w / 2), (Y + 0.43, Y + 0.47), (z - 0.2, z + 0.2))
    lib.box("ho_mi_greenpaint", (x - w / 2, x + w / 2), (Y + 0.6, Y + 0.9), (z - s * 0.2 - 0.02, z - s * 0.2 + 0.02) if s > 0 else (z + 0.18, z + 0.22))
    for e in (-1, 1):
        for dz in (-0.15, 0.15):
            lib.box("ho_steel_sash", (x + e * (w / 2 - 0.1) - 0.025, x + e * (w / 2 - 0.1) + 0.025), (Y, Y + 0.43), (z + dz - 0.025, z + dz + 0.025))


def swing_set(x, z, g):
    top = Y + 2.1
    for e in (-1, 1):
        for d in (-0.7, 0.7):
            lib.cylinder("ho_steel_sash", [x + e * 1.4 + 0, Y, z + d], [x + e * 1.4, top, z], 0.04, 6)
    lib.cylinder("ho_steel_sash", [x - 1.45, top, z], [x + 1.45, top, z], 0.04, 6)
    for k, e in enumerate((-0.5, 0.5)):
        if k == 1:
            # 片側の鎖が切れて斜めに垂れる
            lib.cylinder("ho_steel_sash", [x + e - 0.18, top, z], [x + e - 0.18, Y + 0.5, z], 0.008, 4)
            lib.tilted("ho_wood", [x + e, Y + 0.34, z], [0.42, 0.04, 0.16], [0, 0, 28])
        else:
            for dx in (-0.18, 0.18):
                lib.cylinder("ho_steel_sash", [x + e + dx, top, z], [x + e + dx, Y + 0.45, z], 0.008, 4)
            lib.box("ho_wood", (x + e - 0.2, x + e + 0.2), (Y + 0.41, Y + 0.45), (z - 0.08, z + 0.08))


def rose(x, z, g):
    # 柵に絡んで野生化したバラ。根元から細い枝が柵の横木へ這い上がり、節に葉の塊とまばらな赤い花
    base = Y + 0.37
    joints = []
    for k in range(5):
        p0 = (x + (k - 2) * 0.12, base, -15.3)
        p1 = (x + (k - 2) * 0.3 + g.uniform(-0.1, 0.1), base + g.uniform(0.8, 1.1), -15.55)
        lib.cylinder("ho_mi_soil", list(p0), list(p1), 0.022, 4)
        d = 1 if (k % 2 == 0) else -1
        p2 = (p1[0] + d * g.uniform(0.5, 0.9), Y0 + (1.5, 1.95, 2.3, 1.95, 1.5)[k], -15.88)
        lib.cylinder("ho_mi_soil", list(p1), list(p2), 0.015, 4)
        joints += [p1, p2]
        if k % 2 == 0:
            p3 = (p2[0] + d * g.uniform(0.3, 0.7), p2[1] + g.uniform(-0.4, 0.15), -15.9)
            lib.cylinder("ho_mi_soil", list(p2), list(p3), 0.011, 4)
            joints.append(p3)
    for a, b in zip(joints[0::2], joints[1::2]):
        m = [(a[i] + b[i]) / 2 for i in range(3)]
        lib.tilted("ho_mi_rose", [m[0], m[1], m[2] + 0.08], [0.3, 0.26, 0.26], [g.uniform(-8, 8), g.uniform(0, 80), g.uniform(-8, 8)])
    for p in joints:
        sz = g.uniform(0.28, 0.4)
        lib.tilted("ho_mi_rose", [p[0], p[1], p[2] + 0.06], [sz, sz * 0.85, sz * 0.8], [g.uniform(-8, 8), g.uniform(0, 80), g.uniform(-8, 8)])
    for dx in (-0.5, 0.15, 0.7):
        sz = g.uniform(0.4, 0.55)
        lib.tilted("ho_mi_rose", [x + dx, base + sz * 0.4, -15.4], [sz, sz * 0.8, sz * 0.8], [0, g.uniform(0, 60), 0])
    for p in joints[1::2][:6]:
        lib.box("ho_red", (p[0] + 0.1 - 0.05, p[0] + 0.1 + 0.05), (p[1], p[1] + 0.1), (p[2] + 0.22, p[2] + 0.32))


@outside.extra("mid")
def roof_garden(name):
    g = random.Random(47)
    start = len(lib.solids)
    open_door_gap()
    # 防水層の押さえコンクリート。苔が出ている
    lib.box("ho_mi_deck", (GX0, GX1), (Y0, Y), (GZ0, GZ1))
    lib.box("ho_slab", (62.2, 63.8), (Y, Y + 0.005), (-12.0, -0.15))
    lib.box("ho_slab", (60.8, 65.2), (Y, Y + 0.005), (-13.9, -11.8))
    # 戸の両側の植木鉢、庭の札
    for x in (60.9, 65.1):
        lib.cylinder("ho_red", [x, Y, -0.9], [x, Y + 0.32, -0.9], 0.2, 8)
        lib.cylinder("ho_mi_soil", [x, Y + 0.3, -0.9], [x, Y + 0.33, -0.9], 0.17, 8)
    lib.box("ho_mi_gardensign", (65.5, 66.6), (Y0 + 1.5, Y0 + 2.3), (-0.062, -0.05))
    # 枯れた花壇 2 つ（2 年目の春から手入れされていない）
    bed_walls(56.0, 60.4, -9.2, -4.4)
    stalks(g, 56.4, 60.0, -8.8, -4.8, 10)
    lib.cylinder("ho_wood", [57.6, Y + 0.3, -5.4], [57.6, Y + 0.62, -5.4], 0.012, 4)
    lib.tilted("ho_mi_stake", [57.6, Y + 0.7, -5.43], [0.2, 0.125, 0.012], [-8, 0, 3])
    bed_walls(66.0, 70.4, -9.2, -4.4)
    stalks(g, 66.4, 70.0, -8.8, -4.8, 10)
    # 柵とバラの花壇（南の縁）
    bed_walls(63.4, 71.6, -15.85, -14.6, sides="nwe")
    for x in [54.5 + 2.4 * k for k in range(10)]:
        lib.box("ho_steel_sash", (x - 0.03, x + 0.03), (Y0 + 1.15, Y0 + 2.25), (-15.96, -15.9))
    for y in (Y0 + 1.5, Y0 + 1.95, Y0 + 2.25):
        lib.cylinder("ho_steel_sash", [54.2, y, -15.93], [77.8, y, -15.93], 0.025, 4)
    rose(67.5, -15.2, g)
    # ベンチ、砂場、ブランコ
    bench(67.0, -12.9, "+z")
    bench(58.2, -2.6, "-z")
    sx0, sz0 = 56.0, -14.6
    for (a, b, c, d) in ((sx0, sx0 + 3.0, sz0, sz0 + 0.12), (sx0, sx0 + 3.0, sz0 + 2.0, sz0 + 2.12), (sx0, sx0 + 0.12, sz0 + 0.12, sz0 + 2.0),
                         (sx0 + 2.88, sx0 + 3.0, sz0 + 0.12, sz0 + 2.0)):
        lib.box("ho_wood", (a, b), (Y, Y + 0.22), (c, d))
    lib.box("ho_mi_sand", (sx0 + 0.12, sx0 + 2.88), (Y, Y + 0.14), (sz0 + 0.12, sz0 + 2.0))
    lib.cylinder("ho_red", [sx0 + 1.2, Y + 0.14, sz0 + 1.0], [sx0 + 1.2, Y + 0.34, sz0 + 1.0], 0.1, 8)
    lib.tilted("ho_mi_toy", [sx0 + 2.0, Y + 0.17, sz0 + 0.7], [0.14, 0.06, 0.1], [0, 30, 0])
    swing_set(74.2, -9.0, g)
    # 吹き溜まりの落ち葉と、割れ目の雑草
    lib.leaves(lib.WORLD, (GX0 + 0.3, GX1 - 0.3), (GZ0 + 0.3, GZ1 - 0.3), 7)
    for _ in range(6):
        x, z = g.uniform(GX0 + 0.5, GX1 - 0.5), g.uniform(GZ0 + 0.5, GZ1 - 0.5)
        lib.box("ho_mi_deck", (x, x + g.uniform(0.3, 0.6)), (Y, Y + 0.004), (z, z + g.uniform(0.3, 0.6)))
    GARDEN_STATS.append(lib.visible(lib.solids[start:]))


GARDEN_STATS = []
