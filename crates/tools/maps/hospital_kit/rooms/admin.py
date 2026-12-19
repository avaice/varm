# 病棟 1 階の事務方の部屋と、中央廊下
# 部屋の座標: v = 0 が外壁（窓）、v = D が廊下側の壁（入口）。u は入口の壁に沿う
# 北側の列（z0〜6.6）は u が +x、南側の列（z9.4〜16）は u が -x（入口は u の大きい側にある）
import math

from .. import shell, outside
from ..lib import PART, rnd, box, tilted, cylinder, papers, missing_tiles, sink, curl, leaves, bed, iv_stand, glass_bits

WOOD, ST, SW, SS, PORC, VINYL, BLK = ("ho_wood", "ho_steel_sash", "ho_steel_white", "ho_stainless", "ho_porcelain", "ho_mattress", "ho_baseboard")
MAP = ("low",)


# ================= 道具 =================
def surf(ctx):
    # 4 つの壁の、部屋の側の面の座標（外壁は内面、間仕切りは芯から PART）
    f = ctx.f

    def ext(u, v):
        x, z = f.xz(u, v)
        return any(abs(a - b) < 1e-6 for a, b in ((x, 0.2), (x, 77.8), (z, 0.2), (z, 15.8)))
    return {"u0": 0.0 if ext(0, ctx.D / 2) else PART, "uW": ctx.W if ext(ctx.W, ctx.D / 2) else ctx.W - PART, "v0": 0.0, "vD": ctx.D - PART}


def slab(f, mat, wall, s, a0, a1, d0, d1, y0, y1):
    # 壁の面 s から部屋の内へ d0〜d1、壁に沿って a0〜a1 の箱
    if wall == "vD":
        f.box(mat, (a0, a1), (y0, y1), (s - d1, s - d0))
    elif wall == "v0":
        f.box(mat, (a0, a1), (y0, y1), (s + d0, s + d1))
    elif wall == "uW":
        f.box(mat, (s - d1, s - d0), (y0, y1), (a0, a1))
    else:
        f.box(mat, (s + d0, s + d1), (y0, y1), (a0, a1))


def wp(f, mat, wall, s, a, y, w, h, d=0.0):
    # 壁に貼る板（額、掲示）。a は壁に沿う中心、y は中心の高さ、d は壁からの浮き
    slab(f, mat, wall, s, a - w / 2, a + w / 2, d + 0.002, d + 0.012, y - h / 2, y + h / 2)


def ob(f, mat, c, face, oa, lat, ea, eb, y0, y1):
    # c を中心に、向き face の前へ oa、左へ lat ずらした箱。ea は前後、eb は左右の大きさ
    fu, fv = face
    cu = c[0] + oa * fu - lat * fv
    cv = c[1] + oa * fv + lat * fu
    du, dv = (ea, eb) if fu else (eb, ea)
    f.box(mat, (cu - du / 2, cu + du / 2), (y0, y1), (cv - dv / 2, cv + dv / 2))


FACE = {"+u": (1, 0), "-u": (-1, 0), "+v": (0, 1), "-v": (0, -1)}


def flat(f, mat, cu, y, cv, w, h, reader, thick=0.004):
    # 机や床に置いた文字のある板。reader は読む人のいる側。w は読む向きの幅、h は奥行き
    du, dv = FACE[reader]
    t = f.t
    rx, rz = t[0][0] * du + t[0][2] * dv, t[2][0] * du + t[2][2] * dv
    x, y_, z = f.at(cu, y, cv)
    tilted(mat, (x, y_, z), (w, thick, h), (0, math.degrees(math.atan2(rx, rz)), 0))


def plate(ctx, key):
    # 廊下に突き出す室名札（ho_sign_* と同じ付け方）
    f, D = ctx.f, ctx.D
    u = max(0.25, ctx.door[0] - 0.2)
    top = ctx.ch - 0.2
    f.tilted(f"ho_ad_pl_{key}", (u, top - 0.25, D + PART + 0.16), (0.02, 0.22, 0.26))
    f.box(SS, (u - 0.01, u + 0.01), (top - 0.12, top), (D + PART + 0.1, D + PART + 0.12))


def desk(f, c, face, L=1.4, Dp=0.7, ped=1):
    # 鋼製の片袖机。face は座る人の向き。ped は引き出しの側（左 +1、右 -1）
    ob(f, WOOD, c, face, 0, 0, Dp, L, 0.70, 0.73)
    ob(f, ST, c, face, 0, ped * (L / 2 - 0.22), Dp - 0.04, 0.42, 0.0, 0.70)
    ob(f, ST, c, face, 0, -ped * (L / 2 - 0.02), Dp - 0.1, 0.03, 0.0, 0.70)
    ob(f, ST, c, face, Dp / 2 - 0.03, 0, 0.02, L - 0.5, 0.25, 0.70)
    ob(f, BLK, c, face, -Dp / 2 + 0.005, ped * (L / 2 - 0.22), 0.012, 0.3, 0.52, 0.56)


def chair(f, c, face, fallen=False, swivel=False):
    # 座面ビニール張りの事務椅子。face は座る人の向き
    if fallen:
        f.tilted(VINYL, (c[0], 0.2, c[1]), (0.42, 0.42, 0.04), (0, rnd.uniform(0, 180), 80))
        f.tilted(VINYL, (c[0] + 0.25, 0.05, c[1]), (0.42, 0.04, 0.4), (0, rnd.uniform(0, 180), 0))
        return
    ob(f, VINYL, c, face, 0, 0, 0.42, 0.42, 0.42, 0.46)
    ob(f, VINYL, c, face, -0.2, 0, 0.04, 0.4, 0.46, 0.84)
    if swivel:
        f.cyl(ST, (c[0], 0, c[1]), (c[0], 0.42, c[1]), 0.03, 5)
        ob(f, ST, c, face, 0, 0, 0.5, 0.05, 0.0, 0.05)
        ob(f, ST, c, face, 0, 0, 0.05, 0.5, 0.0, 0.05)
    else:
        for s in (-1, 1):
            ob(f, SW, c, face, 0, s * 0.19, 0.38, 0.03, 0.0, 0.42)


def pile(f, cu, cv, y0, n):
    # 机の上の書類の山
    f.tilted("ho_chart", (cu, y0 + 0.005 * n, cv), (0.21, 0.01 * n, 0.297), (0, rnd.uniform(-15, 15), 0))


def phone(f, cu, cv, y0=0.73):
    f.box(BLK, (cu - 0.1, cu + 0.1), (y0, y0 + 0.09), (cv - 0.1, cv + 0.1))


def cup(f, cu, cv, y0, r=0.04, h=0.07, mat=PORC):
    f.cyl(mat, (cu, y0, cv), (cu, y0 + h, cv), r, 6)


def cartons(f, cu, cv, n):
    for i in range(n):
        f.tilted("ho_ad_carton", (cu + rnd.uniform(-0.03, 0.03), 0.16 + 0.32 * i, cv), (0.55, 0.32, 0.45), (0, rnd.uniform(-6, 6), 0))


def files(ctx, wall, a0, a1, mat="ho_ad_files", h=1.95, depth=0.4, step=1.0):
    # 壁沿いのスチール書棚（前に中身の写真を貼る）
    f = ctx.f
    s = surf(ctx)[wall]
    n = max(1, round((a1 - a0) / step))
    w = (a1 - a0) / n
    for k in range(n):
        x0, x1 = a0 + k * w, a0 + (k + 1) * w
        slab(f, ST, wall, s, x0 + 0.01, x1 - 0.01, 0.0, depth, 0.0, h)
        slab(f, mat, wall, s, x0 + 0.03, x1 - 0.03, depth + 0.002, depth + 0.012, 0.06, h - 0.06)


def sofa(f, c, face, L=1.8):
    # 応接の長椅子（木の枠にビニールレザー）。face は座る人の向き
    ob(f, WOOD, c, face, 0, 0, 0.8, L, 0.0, 0.2)
    ob(f, VINYL, c, face, 0.05, 0, 0.6, L - 0.3, 0.2, 0.42)
    ob(f, VINYL, c, face, -0.32, 0, 0.16, L - 0.3, 0.42, 0.8)
    for s_ in (-1, 1):
        ob(f, VINYL, c, face, 0, s_ * (L / 2 - 0.07), 0.8, 0.14, 0.2, 0.58)


def mess(ctx, n, tiles=3, loose=1, us=None, vs=None, mat="ho_chart"):
    # 床に散った紙と、剥がれた床タイル
    f, D = ctx.f, ctx.D
    s = surf(ctx)
    papers(f, us or (s["u0"] + 0.4, s["uW"] - 0.4), vs or (0.5, D - 0.7), n, mat)
    missing_tiles(f, (s["u0"], s["uW"]), (0, D - PART), tiles, loose)


def peel(ctx, n):
    f, D = ctx.f, ctx.D
    s = surf(ctx)
    for _ in range(n):
        if rnd.random() < 0.5:
            curl(f, s["uW"], rnd.uniform(1.6, 2.4), rnd.uniform(1.0, D - 1.0), "u", -1)
        else:
            curl(f, s["u0"], rnd.uniform(1.6, 2.4), rnd.uniform(1.0, D - 1.0), "u", 1)


def clock(ctx, wall, a, y=2.25):
    f = ctx.f
    wp(f, "ho_clock", wall, surf(ctx)[wall], a, y, 0.3, 0.3)


# ================= 院長室 =================
@shell.room(name="院長室", floor="1F", maps=MAP)
def director(ctx):
    ctx.window_curtains = True
    ctx.wet = 0.1
    f, W, D = ctx.f, ctx.W, ctx.D
    s = surf(ctx)
    plate(ctx, "director")
    f.box("ho_ad_carpet", (1.2, 5.0), (0.0, 0.012), (0.9, 4.4))
    desk(f, (3.0, 1.55), FACE["+v"], 1.8, 0.9, 1)
    chair(f, (3.0, 0.65), FACE["+v"], swivel=True)
    phone(f, 3.7, 1.7)
    pile(f, 2.3, 1.5, 0.73, 3)
    f.box(WOOD, (3.1, 3.4), (0.73, 0.76), (1.35, 1.55))
    sofa(f, (5.15, 3.4), FACE["-u"], 2.0)
    f.box(WOOD, (3.4, 4.5), (0.0, 0.4), (3.0, 3.8))
    f.box("ho_glass", (3.45, 4.45), (0.4, 0.412), (3.05, 3.75))
    sofa(f, (3.0, 4.7), FACE["+u"], 0.9)
    cup(f, 3.8, 3.3, 0.412)
    cup(f, 4.0, 3.55, 0.412)
    files(ctx, "vD", 2.3, 5.7, "ho_ad_books", 2.0, 0.35, 1.13)
    f.box(ST, (0.35, 0.95), (0.0, 0.85), (0.35, 0.95))
    wp(f, "ho_ad_portrait", "uW", s["uW"], 3.9, 1.95, 1.5, 0.75)
    wp(f, "ho_ad_cert", "uW", s["uW"], 1.8, 1.7, 0.5, 0.36)
    wp(f, "ho_ad_cert", "uW", s["uW"], 1.1, 1.7, 0.5, 0.36)
    clock(ctx, "vD", 5.35)
    mess(ctx, 4, 1)
    peel(ctx, 3)


# ================= 応接室 =================
@shell.room(name="応接室", floor="1F", maps=MAP)
def reception(ctx):
    ctx.wet = 0.12
    f, W, D = ctx.f, ctx.W, ctx.D
    s = surf(ctx)
    plate(ctx, "reception")
    f.box("ho_ad_carpet", (1.0, 5.0), (0.0, 0.012), (1.3, 4.3))
    sofa(f, (0.5, 2.9), FACE["+u"], 1.9)
    sofa(f, (5.5, 2.9), FACE["-u"], 1.9)
    f.box(WOOD, (2.2, 3.8), (0.0, 0.4), (2.5, 3.3))
    f.box("ho_glass", (2.25, 3.75), (0.4, 0.412), (2.55, 3.25))
    cup(f, 2.7, 2.8, 0.412)
    cup(f, 3.2, 3.05, 0.412, 0.1, 0.012, SS)
    chair(f, (2.2, 4.4), FACE["-u"])
    wp(f, "ho_ad_paint", "u0", s["u0"], 2.9, 1.75, 1.1, 0.78)
    wp(f, "ho_ad_cert", "uW", s["uW"], 2.9, 1.7, 0.6, 0.43)
    slab(f, WOOD, "vD", s["vD"], 2.6, 4.2, 0.0, 0.4, 0.0, 0.9)
    for k in range(3):
        cu = 2.9 + k * 0.4
        f.cyl(SS, (cu, 0.9, D - PART - 0.2), (cu, 1.05, D - PART - 0.2), 0.05, 6)
    clock(ctx, "vD", 5.2, 2.0)
    wp(f, "ho_calendar", "vD", s["vD"], 4.6, 1.5, 0.35, 0.45)
    mess(ctx, 3, 2)
    peel(ctx, 3)


# ================= 事務室 =================
@shell.room(name="事務室", floor="1F", maps=MAP)
def office(ctx):
    ctx.wet = 0.18
    f, W, D = ctx.f, ctx.W, ctx.D
    s = surf(ctx)
    plate(ctx, "office")
    # 島 2 つ。向かい合う 2 列
    for cu in (3.6, 8.4):
        for k, (du, dv, face, cdv) in enumerate(((-0.7, 2.6, "+v", 1.8), (0.7, 2.6, "+v", 1.8), (-0.7, 3.4, "-v", 4.2), (0.7, 3.4, "-v", 4.2))):
            if cu == 8.4 and k == 3:
                continue
            desk(f, (cu + du, dv), FACE[face], ped=1 if du < 0 else -1)
            if k in (0, 1, 2) and rnd.random() < 0.8:
                chair(f, (cu + du + rnd.uniform(-0.1, 0.1), cdv + rnd.uniform(-0.15, 0.15)), FACE[face], fallen=rnd.random() < 0.12, swivel=k == 0)
            if rnd.random() < 0.5:
                pile(f, cu + du + 0.1, dv + (0.1 if face == "-v" else -0.1), 0.73, rnd.randint(2, 5))
        phone(f, cu - 0.4, 2.5)
    # 課長席
    desk(f, (10.7, 1.4), FACE["-u"], 1.6, 0.8, 1)
    chair(f, (11.45, 1.4), FACE["-u"], swivel=True)
    files(ctx, "vD", 2.5, 8.5, "ho_ad_files")
    files(ctx, "uW", 3.6, 5.6, "ho_ad_files")
    wp(f, "ho_ad_schedule", "u0", s["u0"], 3.3, 1.65, 1.1, 0.8)
    wp(f, "ho_calendar", "u0", s["u0"], 1.6, 1.6, 0.4, 0.5)
    clock(ctx, "u0", 4.8, 2.1)
    clock(ctx, "vD", 10.0)
    for k in range(3):
        wp(f, "ho_chart", "u0", s["u0"], 2.2 + k * 0.4, 1.45 + rnd.uniform(-0.1, 0.1), 0.21, 0.297, 0.002)
    f.box(WOOD, (0.15, 0.6), (0.0, 0.72), (0.35, 0.75))
    f.cyl(SS, (0.38, 0.72, 0.55), (0.38, 1.0, 0.55), 0.09, 8)
    mess(ctx, 8, 3, 1)
    peel(ctx, 3)


# ================= 医事課 =================
@shell.room(name="医事課", floor="1F", maps=MAP)
def medrec(ctx):
    ctx.wet = 0.1
    f, W, D = ctx.f, ctx.W, ctx.D
    s = surf(ctx)
    plate(ctx, "medrec")
    for k, (cu, dv, face, cdv) in enumerate(((2.9, 2.5, "+v", 1.7), (4.3, 2.5, "+v", 1.7), (2.9, 3.3, "-v", 4.1), (4.3, 3.3, "-v", 4.1))):
        desk(f, (cu, dv), FACE[face], 1.4, 0.7, 1 if k % 2 == 0 else -1)
        if k != 3:
            chair(f, (cu + rnd.uniform(-0.1, 0.1), cdv), FACE[face], fallen=k == 2, swivel=True)
    # レセコン（CRT）とドットプリンタ
    for cu in (2.6, 4.1):
        f.box(PORC, (cu - 0.2, cu + 0.2), (0.73, 1.05), (2.3, 2.7))
        f.box("ho_crt", (cu - 0.17, cu + 0.17), (0.78, 1.01), (2.275, 2.295))
    f.box(PORC, (4.9, 5.4), (0.73, 1.0), (3.15, 3.55))
    pile(f, 5.15, 3.35, 1.0, 5)
    files(ctx, "uW", 1.4, 3.4, "ho_ad_files")
    files(ctx, "vD", 2.6, 4.6, "ho_ad_files")
    cartons(f, 0.5, 0.6, 3)
    cartons(f, 0.5, 1.25, 2)
    cartons(f, 1.15, 0.6, 1)
    clock(ctx, "u0", 3.3, 2.1)
    mess(ctx, 10, 3)
    peel(ctx, 3)


# ================= カルテ庫（見どころ 1） =================
def rack(f, u0, u1, v0, v1, double=False):
    # 空になったカルテ棚。u0〜u1 が奥行き、v0〜v1 が長さ
    for k in range(5):
        y = 0.1 + k * 0.42
        f.box(SW, (u0, u1), (y, y + 0.03), (v0, v1))
    for k in range(4):
        v = v0 + 0.02 + k * (v1 - v0 - 0.04) / 3
        for u in (u0 + 0.02, u1 - 0.02):
            f.box(SW, (u - 0.02, u + 0.02), (0.0, 2.0), (v - 0.02, v + 0.02))
    if double:
        f.box(SW, ((u0 + u1) / 2 - 0.01, (u0 + u1) / 2 + 0.01), (0.1, 2.0), (v0, v1))


@shell.room(name="カルテ庫", floor="1F", maps=MAP)
def chart_room(ctx):
    ctx.wet = 0.2
    f, W, D = ctx.f, ctx.W, ctx.D
    s = surf(ctx)
    plate(ctx, "chart")
    v0, v1 = 0.9, 5.3
    racks = ((s["u0"], s["u0"] + 0.42, "+"), (1.55, 2.4, "+-"), (3.6, 4.45, "+-"), (s["uW"] - 0.42, s["uW"], "-"))
    for a, b, sides in racks:
        rack(f, a, b, v0, v1, len(sides) == 2)
        # 入口側から見える端の札と、通路側の棚板に下げた札
        f.box("ho_ad_tag", (a + 0.04, b - 0.04), (1.45, 1.45 + (b - a - 0.08) / 3), (v1 + 0.002, v1 + 0.012))
        for v in (1.7, 3.2, 4.4):
            if "+" in sides:
                f.box("ho_ad_tag", (b + 0.002, b + 0.012), (0.42, 0.52), (v - 0.17, v + 0.17))
            if "-" in sides:
                f.box("ho_ad_tag", (a - 0.012, a - 0.002), (0.42, 0.52), (v - 0.17, v + 0.17))
    # 取り残された診療録の袋が数冊
    for u, y, v in ((0.25, 0.13, 2.0), (1.95, 1.39, 3.6), (3.95, 0.55, 1.3)):
        f.tilted("ho_chart", (u, y + 0.03, v), (0.3, 0.05, 0.22), (0, rnd.uniform(-10, 10), 0))
    # 運び出しの台車
    f.box(ST, (2.55, 3.45), (0.12, 0.15), (2.9, 3.4))
    for x, z in ((2.6, 2.95), (3.4, 2.95), (2.6, 3.35), (3.4, 3.35)):
        f.cyl(BLK, (x, 0.06, z), (x, 0.06, z + 0.03), 0.06, 6)
    for x in (2.55, 3.45):
        f.cyl(ST, (x, 0.15, 3.4), (x, 1.0, 3.4), 0.015, 4)
    f.cyl(ST, (2.55, 1.0, 3.4), (3.45, 1.0, 3.4), 0.015, 4)
    f.tilted("ho_ad_carton", (2.9, 0.3, 3.1), (0.5, 0.3, 0.4), (0, 10, 0))
    # 床に落ちた移送リスト
    for cu, cv, mat, ry in ((3.0, 4.6, "ho_ad_list1", 12), (3.15, 4.2, "ho_ad_list2", 70), (2.85, 2.0, "ho_ad_list2", 150), (5.0, 2.9, "ho_ad_list1", 40),
                            (1.2, 4.4, "ho_ad_list2", 100), (4.0, 5.7, "ho_ad_list1", 190)):
        f.tilted(mat, (cu, 0.003, cv), (0.38, 0.003, 0.28), (0, ry, 0))
    # 入口の脇（廊下側）と、入ってすぐの壁に大きな札
    f.box("ho_ad_tag", (2.3, 3.1), (1.55, 1.8), (D + PART, D + PART + 0.01))
    wp(f, "ho_ad_tag", "vD", s["vD"], 3.6, 1.9, 0.9, 0.3)
    mess(ctx, 6, 3, 1, (0.6, 5.3), (0.8, 5.5))
    peel(ctx, 3)


# ================= 守衛室（見どころ） =================
@shell.room(name="守衛室", floor="1F", maps=MAP)
def guard(ctx):
    ctx.wet = 0.1
    f, W, D = ctx.f, ctx.W, ctx.D
    s = surf(ctx)
    plate(ctx, "guard")
    # 夜間通用口へ開く受付の小窓（u0 の壁）
    ctx.holes.append(("u0", 1.3, 3.1, 0.95, 2.05))
    desk(f, (1.0, 2.2), FACE["-u"], 1.8, 0.7, 1)
    chair(f, (1.75, 2.2), FACE["-u"], swivel=True)
    # 日誌（最後のページが開いたまま）
    f.tilted(BLK, (0.95, 0.742, 2.15), (0.3, 0.02, 0.44), (0, 4, 0))
    flat(f, "ho_ad_diary", 0.95, 0.756, 2.15, 0.42, 0.29, "+u", 0.004)
    f.cyl(SS, (0.8, 0.76, 1.7), (0.9, 0.766, 1.6), 0.006, 4)
    phone(f, 0.9, 1.35)
    cup(f, 1.2, 2.95, 0.73, 0.05, 0.09)
    # 鍵板、時計、カレンダー、勤務表
    wp(f, "ho_ad_keys", "uW", s["uW"], 2.9, 1.55, 0.95, 0.63)
    clock(ctx, "uW", 1.6, 2.1)
    wp(f, "ho_calendar", "uW", s["uW"], 4.2, 1.55, 0.4, 0.5)
    wp(f, "ho_chart", "uW", s["uW"], 4.9, 1.5, 0.21, 0.297, 0.002)
    # 仮眠用のベッド（窓の下）と石油ストーブ、掛けた制服
    bed(f, 4.4, 1.0, "-u", mattress=True, blanket=-1, pillow=True)
    f.cyl(ST, (5.3, 0.0, 2.7), (5.3, 0.55, 2.7), 0.23, 8)
    f.cyl(SS, (5.3, 0.55, 2.7), (5.3, 0.58, 2.7), 0.2, 8)
    f.cyl(ST, (5.3, 0.58, 2.7), (5.3, 1.9, 2.7), 0.05, 5)
    slab(f, "ho_curtain", "uW", s["uW"], 0.5, 1.0, 0.0, 0.1, 1.15, 1.75)
    slab(f, BLK, "uW", s["uW"], 0.62, 0.88, 0.1, 0.2, 1.75, 1.9)
    mess(ctx, 4, 2)
    peel(ctx, 3)


# ================= 夜間通用口 =================
@shell.room(name="夜間通用口", floor="1F", maps=MAP)
def night_door(ctx):
    ctx.wet = 0.2
    f, W, D = ctx.f, ctx.W, ctx.D
    s = surf(ctx)
    sw = s["uW"]
    # 受付の小窓の枠（守衛室 u0 の壁）と、窓口の札
    for v0, v1 in ((1.26, 1.3), (3.1, 3.14)):
        f.box(WOOD, (sw - 0.1, sw), (0.95, 2.05), (v0, v1))
    f.box(WOOD, (sw - 0.3, sw), (0.93, 0.97), (1.26, 3.14))
    f.box(WOOD, (sw - 0.1, sw), (2.05, 2.09), (1.26, 3.14))
    wp(f, "ho_ad_night", "uW", sw, 4.3, 1.5, 0.9, 0.75)
    f.box(BLK, (sw - 0.1, sw), (1.2, 1.3), (3.5, 3.6))
    wp(f, "ho_clock", "uW", sw, 5.2, 2.3, 0.3, 0.3)
    # 公衆電話
    f.box("ho_wall_low", (s["u0"], s["u0"] + 0.18), (1.0, 1.65), (3.6, 4.0))
    slab(f, "ho_ad_phone", "u0", s["u0"], 3.65, 3.95, 0.181, 0.19, 1.15, 1.6)
    f.cyl(BLK, (s["u0"] + 0.1, 1.55, 3.64), (s["u0"] + 0.1, 1.2, 3.64), 0.015, 4)
    # 長椅子、傘立て、マット
    f.box(WOOD, (s["u0"], s["u0"] + 0.4), (0.42, 0.46), (0.6, 2.4))
    f.box(WOOD, (s["u0"], s["u0"] + 0.04), (0.46, 0.85), (0.6, 2.4))
    for v in (0.65, 2.35):
        f.box(ST, (s["u0"] + 0.02, s["u0"] + 0.36), (0.0, 0.42), (v - 0.02, v + 0.02))
    f.box(BLK, (2.0, 4.0), (0.0, 0.012), (1.5, 2.2))
    f.cyl(ST, (4.9, 0.0, 0.5), (4.9, 0.55, 0.5), 0.15, 8)
    leaves(f, (0.5, 5.5), (0.1, 3.0), 4)
    mess(ctx, 3, 2)
    peel(ctx, 3)


# ================= 医局 =================
@shell.room(name="医局", floor="1F", maps=MAP)
def doctors(ctx):
    ctx.wet = 0.12
    f, W, D = ctx.f, ctx.W, ctx.D
    s = surf(ctx)
    plate(ctx, "doctors")
    # 窓際の机
    for k, cu in enumerate((1.5, 3.2, 7.4, 9.1)):
        desk(f, (cu, 0.5), FACE["+v"], 1.4, 0.65, 1 if k % 2 else -1)
        if k != 1:
            chair(f, (cu + rnd.uniform(-0.1, 0.1), 1.25 + rnd.uniform(0, 0.15)), FACE["-v"], fallen=k == 2, swivel=True)
        if rnd.random() < 0.6:
            pile(f, cu + 0.2, 0.5, 0.73, rnd.randint(2, 5))
    # 長机とパイプ椅子、灰皿と湯呑み
    f.box(WOOD, (4.4, 8.0), (0.7, 0.74), (2.6, 3.5))
    for u in (4.5, 7.9):
        f.box(ST, (u - 0.02, u + 0.02), (0.0, 0.7), (2.65, 3.45))
    for u in (5.0, 6.2):
        chair(f, (u, 2.15), FACE["+v"])
    chair(f, (5.2, 4.0), FACE["-v"])
    chair(f, (6.6, 4.0), FACE["-v"], fallen=True)
    chair(f, (8.6, 3.05), FACE["-u"])
    for cu, cv in ((5.0, 3.1), (6.4, 2.9), (7.2, 3.2)):
        cup(f, cu, cv, 0.74)
    f.cyl(SS, (5.6, 0.74, 3.0), (5.6, 0.78, 3.0), 0.07, 8)
    flat(f, "ho_ad_news", 5.9, 0.746, 3.25, 0.5, 0.38, "-v")
    # 壁の書棚、在室表、シャウカステン
    files(ctx, "u0", 1.2, 3.2, "ho_ad_books", 2.0, 0.35, 1.0)
    wp(f, "ho_ad_drboard", "u0", s["u0"], 4.6, 1.5, 1.0, 0.7)
    wp(f, "ho_ad_film", "uW", s["uW"], 3.0, 1.55, 0.5, 0.42)
    # 流し、冷蔵庫、ソファ
    sofa(f, (W - 0.45, 1.9), FACE["-u"], 1.9)
    f.box(PORC, (W - 0.7, W - PART), (0.0, 0.95), (3.3, 3.8))
    f.box(PORC, (W - 0.7, W - PART), (0.0, 0.8), (4.1, 4.8))
    f.box(SS, (W - 0.7, W - PART), (0.8, 0.83), (4.1, 4.8))
    f.cyl(SS, (W - 0.4, 0.83, 4.45), (W - 0.4, 1.05, 4.45), 0.1, 8)
    # 壁に掛けた白衣
    for cv in (5.0, 5.35, 5.7):
        slab(f, "ho_curtain", "uW", s["uW"], cv - 0.1, cv + 0.1, 0.0, 0.1, 1.0, 1.55)
    cartons(f, 2.0, D - 0.5, 3)
    clock(ctx, "vD", 6.5)
    mess(ctx, 7, 3, 1)
    peel(ctx, 3)


# ================= 職員食堂 =================
@shell.room(name="職員食堂", floor="1F", maps=MAP)
def canteen(ctx):
    ctx.wet = 0.15
    f, W, D = ctx.f, ctx.W, ctx.D
    s = surf(ctx)
    plate(ctx, "canteen")
    for k, (cu, cv) in enumerate(((1.9, 1.3), (4.1, 1.3), (1.9, 3.4), (4.1, 3.4))):
        f.box(PORC, (cu - 0.45, cu + 0.45), (0.7, 0.73), (cv - 0.8, cv + 0.8))
        for u in (cu - 0.38, cu + 0.38):
            f.box(ST, (u - 0.02, u + 0.02), (0.0, 0.7), (cv - 0.7, cv + 0.7))
        for dv in (-0.45, 0.45):
            for du in (-0.65, 0.65):
                if rnd.random() < 0.5:
                    chair(f, (cu + du, cv + dv), FACE["-u"] if du > 0 else FACE["+u"], fallen=rnd.random() < 0.12)
        if rnd.random() < 0.6:
            f.box(SS, (cu - 0.2, cu + 0.1), (0.73, 0.745), (cv - 0.3, cv + 0.1))
            cup(f, cu - 0.1, cv - 0.15, 0.745, 0.05, 0.05)
    # 配膳台（u0 の壁）、食券機（uW の壁）
    slab(f, SS, "u0", s["u0"], 0.9, 3.5, 0.0, 0.6, 0.0, 0.9)
    slab(f, SS, "u0", s["u0"], 0.85, 3.55, 0.0, 0.7, 0.9, 0.93)
    for k in range(4):
        slab(f, SS, "u0", s["u0"], 0.9, 1.4, 0.1 + 0.1 * k, 0.5 + 0.1 * k, 0.93 + 0.02 * k, 0.945 + 0.02 * k)
    f.cyl(SS, (0.3, 0.93, 2.6), (0.3, 1.2, 2.6), 0.15, 8)
    f.cyl(SS, (0.3, 0.93, 3.2), (0.3, 1.1, 3.2), 0.12, 8)
    slab(f, ST, "uW", s["uW"], 1.2, 1.7, 0.0, 0.3, 0.0, 1.4)
    wp(f, "ho_ad_ticket", "uW", s["uW"], 1.45, 1.1, 0.4, 0.55, 0.3)
    wp(f, "ho_ad_menu", "u0", s["u0"], 2.2, 1.9, 1.0, 0.7)
    clock(ctx, "vD", 1.5)
    mess(ctx, 5, 3)
    peel(ctx, 3)
    leaves(f, (0.5, 5.4), (0.2, 1.0), 3)


# ================= 売店 =================
@shell.room(name="売店", floor="1F", maps=MAP)
def shop(ctx):
    ctx.wet = 0.1
    f, W, D = ctx.f, ctx.W, ctx.D
    s = surf(ctx)
    plate(ctx, "shop")
    # 廊下の看板と、閉店の貼り紙（入口の脇の壁）
    f.box("ho_ad_shop", (2.2, 3.4), (2.3, 2.6), (D + PART, D + PART + 0.012))
    f.box("ho_ad_shop2", (2.2, 2.75), (1.2, 1.6), (D + PART, D + PART + 0.01))
    # ガラスケースの売り台
    f.box(ST, (3.3, 3.9), (0.0, 0.95), (0.9, 4.9))
    f.box("ho_ad_goods", (3.28, 3.298), (0.1, 0.9), (1.0, 4.8))
    f.box(WOOD, (3.25, 3.95), (0.95, 0.98), (0.85, 4.95))
    f.box(PORC, (3.45, 3.85), (0.98, 1.12), (4.0, 4.4))
    cup(f, 3.65, 1.5, 0.98, 0.1, 0.01, SS)
    files(ctx, "uW", 1.0, 4.8, "ho_ad_goods", 2.0, 0.4, 1.27)
    # 冷蔵ケース、雑誌棚
    slab(f, PORC, "u0", s["u0"], 0.4, 1.3, 0.0, 0.6, 0.0, 1.75)
    slab(f, "ho_ad_goods", "u0", s["u0"], 0.45, 1.25, 0.602, 0.612, 0.3, 1.6)
    f.box(WOOD, (2.6, 4.0), (0.0, 0.45), (D - PART - 0.3, D - PART))
    f.tilted("ho_ad_mags", (3.3, 0.78, D - PART - 0.26), (1.4, 0.9, 0.012), (-20, 0, 0))
    f.tilted("ho_ad_news", (2.0, 0.003, 3.5), (0.5, 0.003, 0.38), (0, 25, 0))
    clock(ctx, "vD", 5.3)
    glass_bits(f, (3.0, 5.0), (1.0, 4.0), 4)
    mess(ctx, 4, 2)
    peel(ctx, 3)


# ================= 面会受付 =================
@shell.room(name="面会受付", floor="1F", maps=MAP)
def visit(ctx):
    ctx.wet = 0.12
    f, W, D = ctx.f, ctx.W, ctx.D
    s = surf(ctx)
    plate(ctx, "visit")
    f.box(ST, (2.5, W - PART), (0.0, 1.0), (3.2, 3.7))
    f.box(WOOD, (2.45, W - PART), (1.0, 1.04), (3.15, 3.8))
    f.box(PORC, (3.0, 3.35), (1.04, 1.1), (3.4, 3.6))
    pile(f, 4.2, 3.5, 1.04, 3)
    desk(f, (3.2, 1.8), FACE["+v"], 1.4, 0.7, 1)
    chair(f, (3.2, 1.0), FACE["+v"], swivel=True)
    phone(f, 3.8, 1.7)
    # 面会者の札掛け
    slab(f, WOOD, "u0", s["u0"], 3.7, 4.9, 0.0, 0.03, 1.2, 1.8)
    for k in range(8):
        slab(f, VINYL, "u0", s["u0"], 3.8 + (k % 4) * 0.28, 4.0 + (k % 4) * 0.28, 0.03, 0.045, 1.3 + (k // 4) * 0.3, 1.45 + (k // 4) * 0.3)
    wp(f, "ho_ad_visit", "uW", s["uW"], 4.0, 1.7, 0.8, 0.57)
    files(ctx, "uW", 1.0, 2.0, "ho_ad_files")
    chair(f, (0.5, 4.5), FACE["+u"])
    chair(f, (0.5, 5.1), FACE["+u"], fallen=True)
    clock(ctx, "vD", 5.3)
    mess(ctx, 5, 2)
    peel(ctx, 3)


# ================= 検体検査 =================
@shell.room(name="検体検査", floor="1F", maps=MAP)
def lab(ctx):
    ctx.wet = 0.1
    f, W, D = ctx.f, ctx.W, ctx.D
    s = surf(ctx)
    plate(ctx, "lab")
    f.box(ST, (0.5, 5.6), (0.0, 0.8), (0.3, 0.95))
    f.box(SS, (0.45, 5.65), (0.8, 0.83), (0.28, 0.98))
    for cu in (1.0, 2.2):
        f.cyl(PORC, (cu, 0.83, 0.65), (cu, 1.05, 0.65), 0.17, 8)
    for cu in (3.2, 4.0):
        f.box(PORC, (cu - 0.12, cu + 0.12), (0.83, 0.88), (0.5, 0.85))
        f.box(PORC, (cu - 0.04, cu + 0.04), (0.88, 1.2), (0.55, 0.65))
        f.cyl(SS, (cu, 0.95, 0.52), (cu, 1.2, 0.8), 0.025, 5)
    f.box(PORC, (4.5, 5.3), (0.83, 1.25), (0.4, 0.9))
    f.box("ho_crt", (4.55, 5.25), (0.95, 1.2), (0.898, 0.908))
    slab(f, PORC, "u0", s["u0"], 1.4, 2.1, 0.0, 0.7, 0.0, 1.75)
    f.box(ST, (3.0, 5.4), (0.0, 0.85), (D - PART - 0.65, D - PART))
    f.box(SS, (3.0, 5.4), (0.85, 0.88), (D - PART - 0.7, D - PART))
    chair(f, (2.3, 1.55), FACE["-v"], swivel=True)
    chair(f, (4.4, 2.2), FACE["+v"], fallen=True)
    for k in range(3):
        f.cyl("ho_glass", (3.2 + k * 0.07, 0.9, D - 0.55), (3.2 + k * 0.07, 1.05, D - 0.55), 0.015, 4)
    f.box(WOOD, (3.15, 3.5), (0.88, 0.9), (D - 0.62, D - 0.48))
    clock(ctx, "vD", 5.3)
    mess(ctx, 3, 1)
    peel(ctx, 2)


# ================= 読影室 =================
@shell.room(name="読影室", floor="1F", maps=MAP)
def xray(ctx):
    ctx.wet = 0.12
    ctx.window_curtains = True
    f, W, D = ctx.f, ctx.W, ctx.D
    s = surf(ctx)
    plate(ctx, "xray")
    for v in (1.2, 2.4, 3.6):
        slab(f, PORC, "uW", s["uW"], v - 0.5, v + 0.5, 0.0, 0.1, 1.1, 1.65)
        slab(f, "ho_ad_film", "uW", s["uW"], v - 0.43, v + 0.43, 0.101, 0.105, 1.15, 1.6)
    desk(f, (4.6, 2.4), FACE["-u"], 1.6, 0.8, 1)
    chair(f, (5.35, 2.4), FACE["-u"], swivel=True)
    pile(f, 4.7, 2.0, 0.73, 3)
    files(ctx, "vD", 2.6, 5.6, "ho_ad_env")
    for _ in range(2):
        f.tilted("ho_chart", (rnd.uniform(0.8, 3.5), 0.004, rnd.uniform(2.5, 5.0)), (0.35, 0.003, 0.43), (0, rnd.uniform(0, 180), 0))
    clock(ctx, "u0", 3.5, 2.1)
    mess(ctx, 2, 1)
    peel(ctx, 2)


# ================= 薬品庫 =================
@shell.room(name="薬品庫", floor="1F", maps=MAP)
def pharmacy(ctx):
    ctx.wet = 0.1
    f, W, D = ctx.f, ctx.W, ctx.D
    s = surf(ctx)
    plate(ctx, "pharm")
    files(ctx, "vD", 2.4, 5.4, "ho_ad_bottles", 2.0, 0.4, 1.0)
    files(ctx, "u0", 1.0, 4.0, "ho_ad_bottles", 2.0, 0.4, 1.0)
    f.box(ST, (2.3, 4.3), (0.0, 0.85), (2.0, 2.7))
    f.box(SS, (2.25, 4.35), (0.85, 0.88), (1.95, 2.75))
    f.box(PORC, (3.0, 3.3), (0.88, 1.0), (2.2, 2.5))
    slab(f, PORC, "uW", s["uW"], 3.0, 3.7, 0.0, 0.6, 0.0, 0.85)
    slab(f, ST, "uW", s["uW"], 4.0, 4.55, 0.0, 0.55, 0.0, 0.85)
    slab(f, SS, "uW", s["uW"], 4.1, 4.4, 0.55, 0.565, 0.4, 0.5)
    cartons(f, 1.3, 0.6, 3)
    cartons(f, 2.0, 0.7, 2)
    clock(ctx, "vD", 1.6)
    glass_bits(f, (1.0, 4.0), (0.8, 3.0), 3)
    mess(ctx, 3, 2)
    peel(ctx, 2)


# ================= 配膳室 =================
@shell.room(name="配膳室", floor="1F", maps=MAP)
def serving(ctx):
    ctx.wet = 0.12
    f, W, D = ctx.f, ctx.W, ctx.D
    s = surf(ctx)
    plate(ctx, "serving")
    for cu, cv, a in ((1.4, 1.5, 0), (2.6, 2.3, 20)):
        f.tilted(SS, (cu, 0.55, cv), (0.55, 0.9, 0.9), (0, a, 0))
        f.tilted(SS, (cu, 1.03, cv), (0.62, 0.04, 0.96), (0, a, 0))
    for k in range(4):
        f.tilted(SS, (1.4, 1.08 + k * 0.012, 1.4), (0.5, 0.01, 0.35), (0, k * 5, 0))
    slab(f, SS, "vD", s["vD"], 0.4, 2.4, 0.0, 0.65, 0.0, 0.85)
    slab(f, SS, "vD", s["vD"], 0.35, 2.45, 0.0, 0.7, 0.85, 0.88)
    slab(f, WOOD, "u0", s["u0"], 2.0, 4.6, 0.0, 0.4, 0.0, 1.9)
    slab(f, "ho_ad_goods", "u0", s["u0"], 2.05, 4.55, 0.402, 0.412, 0.2, 1.8)
    # 配膳エレベーターの小荷物の扉（uW の壁）
    slab(f, SS, "uW", s["uW"], 0.7, 1.7, 0.0, 0.05, 0.85, 1.85)
    slab(f, BLK, "uW", s["uW"], 1.2, 1.24, 0.05, 0.06, 0.85, 1.85)
    f.cyl(SS, (s["uW"] - 0.07, 1.3, 1.5), (s["uW"] - 0.07, 1.5, 1.5), 0.012, 4)
    cup(f, 0.8, D - 0.5, 0.88, 0.1, 0.25, SS)
    clock(ctx, "u0", 5.4)
    mess(ctx, 3, 2)
    peel(ctx, 2)


# ================= 便所 =================
@shell.room(name="便所", floor="1F", maps=MAP)
def toilet(ctx):
    ctx.wet = 0.25
    f, W, D = ctx.f, ctx.W, ctx.D
    s = surf(ctx)
    plate(ctx, "wc")
    for u in (0.9, 1.95, 3.0, 4.05):
        f.box("ho_wall_low", (u - 0.015, u + 0.015), (0.15, 1.85), (0.0, 1.55))
    for k, cu in enumerate((1.425, 2.475, 3.525)):
        f.box(PORC, (cu - 0.2, cu + 0.2), (0.0, 0.38), (0.5, 0.95))
        f.box(PORC, (cu - 0.2, cu + 0.2), (0.38, 0.8), (0.05, 0.25))
        if k == 1:
            f.tilted("ho_door", (cu - 0.35, 0.9, 1.6), (0.9, 1.5, 0.03), (0, 70, 0))
        else:
            f.box("ho_wall_low", (cu - 0.45, cu + 0.45), (0.2, 1.7), (1.54, 1.57))
    for v in (1.4, 2.4):
        f.box(PORC, (s["uW"] - 0.3, s["uW"]), (0.4, 1.0), (v - 0.17, v + 0.17))
    sink(f, 1.2, D - PART, -1)
    sink(f, 2.4, D - PART, -1)
    f.cyl(SS, (3.0, 0.15, 4.4), (3.0, 0.38, 4.4), 0.14, 8)
    glass_bits(f, (1.0, 5.0), (2.0, 5.0), 3)
    mess(ctx, 2, 2)


# ================= 更衣室 =================
@shell.room(name="更衣室", floor="1F", maps=MAP)
def lockers(ctx):
    ctx.wet = 0.1
    f, W, D = ctx.f, ctx.W, ctx.D
    s = surf(ctx)
    plate(ctx, "locker")
    for a in (0.9, 2.1, 3.3, 4.5):
        slab(f, ST, "u0", s["u0"], a + 0.01, a + 1.19, 0.0, 0.5, 0.0, 1.8)
        slab(f, "ho_ad_locker", "u0", s["u0"], a + 0.02, a + 1.18, 0.502, 0.512, 0.04, 1.78)
    for a in (1.5, 2.7):
        slab(f, ST, "uW", s["uW"], a + 0.01, a + 1.19, 0.0, 0.5, 0.0, 1.8)
        slab(f, "ho_ad_locker", "uW", s["uW"], a + 0.02, a + 1.18, 0.502, 0.512, 0.04, 1.78)
    f.box(WOOD, (2.2, 2.55), (0.42, 0.46), (1.4, 3.6))
    for v in (1.5, 3.5):
        f.box(ST, (2.25, 2.5), (0.0, 0.42), (v - 0.02, v + 0.02))
    for _ in range(3):
        cu, cv = rnd.uniform(1.0, 5.0), rnd.uniform(1.2, 4.0)
        f.tilted(PORC, (cu, 0.04, cv), (0.1, 0.07, 0.26), (0, rnd.uniform(0, 180), 0))
        f.tilted(PORC, (cu + 0.14, 0.04, cv), (0.1, 0.07, 0.26), (0, rnd.uniform(0, 180), 0))
    sink(f, 1.5, D - PART, -1)
    clock(ctx, "vD", 2.8)
    mess(ctx, 4, 3)
    peel(ctx, 2)


# ================= 倉庫 =================
@shell.room(name="倉庫", floor="1F", maps=MAP)
def store(ctx):
    ctx.wet = 0.18
    f, W, D = ctx.f, ctx.W, ctx.D
    plate(ctx, "store")
    for cu, cv, n in ((0.6, 0.7, 4), (0.6, 1.5, 3), (1.5, 0.7, 2), (5.3, 0.8, 4), (5.3, 1.6, 2), (0.6, 4.6, 3)):
        cartons(f, cu, cv, n)
    f.cyl(VINYL, (2.2, 0.15, 3.0), (3.4, 0.15, 3.1), 0.15, 8)
    f.cyl(VINYL, (2.3, 0.15, 3.35), (3.5, 0.15, 3.4), 0.15, 8)
    iv_stand(f, 4.5, 2.5)
    iv_stand(f, 4.8, 3.0, fallen_to=(3.8, 3.3))
    mess(ctx, 3, 2)
    peel(ctx, 2)


# ================= 東口 =================
@shell.room(name="東口", floor="1F", maps=MAP)
def east_door(ctx):
    ctx.wet = 0.25
    f, W, D = ctx.f, ctx.W, ctx.D
    s = surf(ctx)
    for a in (0.6, 2.1):
        slab(f, ST, "uW", s["uW"], a, a + 1.4, 0.0, 0.32, 0.0, 1.1)
    f.box(BLK, (1.5, 3.9), (0.0, 0.012), (0.8, 1.8))
    f.cyl(ST, (4.6, 0.0, 0.6), (4.6, 0.55, 0.6), 0.14, 8)
    leaves(f, (0.4, 5.4), (0.1, 3.0), 6)
    mess(ctx, 2, 3)


# ================= 中央廊下（1〜2 階） =================
@outside.extra("low")
@outside.extra("opd")
def link(name):
    # 中庭を抜ける渡り廊下。窓の下に長椅子、吊り下げの案内、床に落ち葉
    x0, x1 = 36.2, 41.8
    for y in (0.0, 4.2):
        for z0 in (-13.4, -3.3):
            box(WOOD, (x0, x0 + 0.42), (y + 0.44, y + 0.48), (z0, z0 + 2.2))
            box(WOOD, (x0, x0 + 0.05), (y + 0.48, y + 0.85), (z0, z0 + 2.2))
            for z in (z0 + 0.1, z0 + 2.1):
                box(ST, (x0 + 0.03, x0 + 0.38), (y, y + 0.44), (z - 0.02, z + 0.02))
        box(WOOD, (x1 - 0.42, x1), (y + 0.44, y + 0.48), (-9.5, -7.3))
        box(WOOD, (x1 - 0.05, x1), (y + 0.48, y + 0.85), (-9.5, -7.3))
        for z in (-9.4, -7.4):
            box(ST, (x1 - 0.38, x1 - 0.03), (y, y + 0.44), (z - 0.02, z + 0.02))
        # 吊り下げの案内（両面）
        tilted("ho_ad_dir", (39.0, y + 2.1, -11.02), (0.9, 0.5, 0.012), (0, 0, 0))
        tilted("ho_ad_dir2", (39.0, y + 2.1, -10.98), (0.9, 0.5, 0.012), (0, 180, 0))
        for x in (38.65, 39.35):
            cylinder(SS, (x, y + 2.35, -11.0), (x, y + 2.6, -11.0), 0.008, 4)
        rnd.seed(f"link {y}")
        box("ho_hydrant", (x0, x0 + 0.15), (y + 0.8, y + 1.5), (-1.8, -1.2))
        for _ in range(5):
            tilted("ho_leaves", (rnd.uniform(36.5, 41.5), y + 0.004, rnd.uniform(-10.5, -5.5)), (rnd.uniform(0.2, 0.5), 0.008, rnd.uniform(0.15, 0.4)), (0, rnd.uniform(0, 180), 0))
        for _ in range(3):
            tilted("ho_debris", (rnd.uniform(36.4, 41.6), y + 0.004, rnd.uniform(-14, -1)), (0.12, 0.008, rnd.uniform(0.3, 0.8)), (0, rnd.uniform(-10, 10), 0))
