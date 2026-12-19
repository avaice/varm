# 最上階と屋上: 6 階の講堂（x60-78 z0-16）と、屋上の物干し場、ネオン看板、塔屋まわり
# 講堂の座標: u は南（0）から北（W = 15.6）、v は東の外壁の内面（0）から西の間仕切り（D = 17.8）へ。入口は西（v = D）の廊下側
import math

from .. import shell, outside
from ..lib import (PART, rnd, box, cylinder, tilted, leaves, Frame, fixture, missing_tiles, dust, curl, papers, paper,
                   curtain_bunch)

STEEL = "ho_steel_sash"
PIPE = "ho_stainless"


# ================= 講堂の部品 =================
def chair(f, cu, cv, face=-1, mode="up"):
    # パイプ椅子。face は座面の向き（-1 で -v、つまり舞台へ向く）。mode: up / side（横倒し）/ back（後ろへ倒れた）
    s = -face   # 背もたれのある側

    if mode == "up":
        def T(lu, ly, lv):
            return (cu + lu, ly, cv + s * lv)
    elif mode == "side":
        def T(lu, ly, lv):
            return (cu - ly, 0.215 + lu, cv + s * lv)
    else:
        def T(lu, ly, lv):
            return (cu + lu, 0.235 - lv, cv + s * ly)

    def B(mat, lu, ly, lv):
        a, b = T(lu[0], ly[0], lv[0]), T(lu[1], ly[1], lv[1])
        f.box(mat, (a[0], b[0]), (a[1], b[1]), (a[2], b[2]))

    def P(a, b):
        f.cyl(PIPE, T(*a), T(*b), 0.011, 3)
    B("ho_mattress", (-0.21, 0.21), (0.43, 0.47), (-0.2, 0.19))
    B("ho_mattress", (-0.19, 0.19), (0.66, 0.84), (0.2, 0.23))
    for x in (-0.19, 0.19):
        P((x, 0.43, -0.19), (x, 0.0, -0.23))
        P((x, 0.0, 0.23), (x, 0.84, 0.21))


def long_table(f, cu, cv, items=True, cloth=True):
    # 折りたたみの長机（1.8 x 0.45）。cu, cv は中心、長辺は u に沿う
    f.box("ho_wood", (cu - 0.9, cu + 0.9), (0.69, 0.72), (cv - 0.225, cv + 0.225))
    for x in (-0.85, 0.85):
        for z in (-0.19, 0.19):
            f.cyl(PIPE, (cu + x, 0.69, cv + z), (cu + x, 0.0, cv + z), 0.014, 4)
    if cloth:
        # 敷いた白い紙。半分ずり落ちている
        f.box("ho_porcelain", (cu - 0.85, cu + 0.3), (0.7205, 0.7235), (cv - 0.21, cv + 0.21))
        f.tilted("ho_porcelain", (cu + 0.62, 0.62, cv - 0.235), (0.5, 0.003, 0.2), (80, 0, 0))


def cup(f, u, y, v, fallen=False, mat="ho_porcelain"):
    if fallen:
        a = rnd.uniform(0, 6.28)
        f.cyl(mat, (u, y + 0.033, v), (u + 0.085 * math.cos(a), y + 0.033, v + 0.085 * math.sin(a)), 0.033, 6)
    else:
        f.cyl(mat, (u, y, v), (u, y + 0.085, v), 0.033, 6)


def bottle(f, u, y, v, fallen=False):
    if fallen:
        f.cyl("ho_wood", (u, y + 0.033, v), (u + 0.24, y + 0.033, v + 0.05), 0.033, 6)
        f.cyl("ho_wood", (u + 0.24, y + 0.02, v + 0.05), (u + 0.32, y + 0.02, v + 0.06), 0.015, 4)
    else:
        f.cyl("ho_wood", (u, y, v), (u, y + 0.2, v), 0.033, 6)
        f.cyl("ho_wood", (u, y + 0.2, v), (u, y + 0.29, v), 0.015, 4)


def plate(f, u, y, v):
    f.cyl("ho_porcelain", (u, y, v), (u, y + 0.006, v), 0.11, 8)


def swag(f, p0, p1, sag, n, mat="ho_hi_chain", r=0.034, drop_from=None):
    # 紙の輪飾り。p0, p1 は (u, y, v)、sag は中央のたるみ。drop_from 以降の区間は外れて垂れる
    pts = []
    for k in range(n + 1):
        t = k / n
        pts.append((p0[0] + (p1[0] - p0[0]) * t, p0[1] + (p1[1] - p0[1]) * t - sag * 4 * t * (1 - t), p0[2] + (p1[2] - p0[2]) * t))
    for k in range(n):
        if drop_from is not None and k >= drop_from:
            break
        f.cyl(mat, pts[k], pts[k + 1], r, 5)
    return pts


def hang(f, p, length, mat="ho_hi_chain", r=0.034, lean=(0.0, 0.0)):
    f.cyl(mat, p, (p[0] + lean[0], p[1] - length, p[2] + lean[1]), r, 5)


def framed(f, mat, u0, u1, y0, y1, v):
    # 壁（v の面）に掛けた額。奥の木枠に、模様の板を重ねる
    f.box("ho_wood", (u0 - 0.035, u1 + 0.035), (y0 - 0.035, y1 + 0.035), (v - 0.04, v))
    f.box(mat, (u0, u1), (y0, y1), (v - 0.047, v - 0.04))


# ================= 講堂 =================
@shell.room(floor="6F", when=lambda c: c.room.x0 == 60 and c.room.z0 == 0 and c.room.x1 == 78 and c.room.z1 == 16)
def hall(ctx):
    ctx.open = True
    ctx.ch = 3.1
    ctx.wet = 0.3
    ctx.fixtures = False
    ctx.radiators = False
    ctx.window_curtains = False
    ctx.door_state = "closed"           # 東の非常口は閉まっている
    ctx.hole = (3.0, 5.2, 11.0, 13.0)
    f, W, D, ch = ctx.f, ctx.W, ctx.D, ctx.ch
    SY = 0.42                           # 舞台の高さ
    VF = D - PART                       # 西の間仕切りの面

    # ---- 舞台 ----
    f.box("ho_wood", (0, W), (0, SY), (0, 4.3))
    for u in (1.2, W - 2.8):
        f.box("ho_wood", (u, u + 1.6), (0, SY / 2), (4.3, 4.78))
    # 緞帳の残り（舞台の両袖に束ねたまま）
    for u, ln in ((0.25, 2.6), (W - 0.25, 2.3)):
        curtain_bunch(f, ch - 0.05, "v", u, 0.35, ln)
        curtain_bunch(f, ch - 0.05, "v", u, 0.6, ln - 0.3)
    # 舞台の上の時計と非常口
    f.box("ho_clock", (5.55, 5.9), (2.55, 2.9), (0, 0.03))
    f.box("ho_hi_exit", (7.8 - 0.42, 7.8 + 0.42), (2.2, 2.2 + 0.28), (0, 0.03))

    # ---- 演台 ----
    lu, lv = 3.6, 1.9
    f.box("ho_wood", (lu - 0.36, lu + 0.36), (SY, SY + 1.0), (lv - 0.26, lv + 0.26))
    f.tilted("ho_wood", (lu, SY + 1.04, lv), (0.8, 0.045, 0.6), (-14, 0, 0))
    f.box("ho_stainless", (lu - 0.35, lu + 0.35), (SY + 0.03, SY + 0.05), (lv + 0.26, lv + 0.275))
    f.cyl(PIPE, (lu + 0.18, SY + 1.07, lv - 0.05), (lu + 0.18, SY + 1.5, lv - 0.05), 0.009, 4)
    f.cyl(PIPE, (lu + 0.18, SY + 1.5, lv - 0.05), (lu + 0.18, SY + 1.46, lv + 0.12), 0.009, 4)
    f.cyl("ho_baseboard", (lu + 0.18, SY + 1.46, lv + 0.12), (lu + 0.18, SY + 1.4, lv + 0.12), 0.026, 6)
    cup(f, lu - 0.2, SY + 1.07, lv + 0.02)
    paper(f, lu - 0.05, lv - 0.05, 0, lift=SY + 1.07, rx=-14)
    # 花台と、枯れた花
    f.box("ho_wood", (1.1, 1.5), (SY, SY + 0.75), (1.3, 1.7))
    f.cyl("ho_porcelain", (1.3, SY + 0.75, 1.5), (1.3, SY + 1.05, 1.5), 0.1, 8)
    for a, b in ((-0.1, 0.05), (0.08, -0.05), (0.0, 0.1), (-0.06, -0.08)):
        f.cyl("ho_baseboard", (1.3, SY + 1.05, 1.5), (1.3 + a * 2.4, SY + 1.5 + 0.1 * b * 4, 1.5 + b * 2.4), 0.005, 4)
    # 倒れたマイクのスタンド
    f.cyl(PIPE, (2.2, SY + 0.02, 0.7), (2.2 + 0.8, SY + 0.02, 1.0), 0.01, 4)
    f.cyl("ho_baseboard", (3.0, SY + 0.03, 1.0), (3.1, SY + 0.03, 1.02), 0.025, 6)

    # ---- 移動式の黒板（舞台の上） ----
    bu0, bu1, bv = 9.4, 13.0, 1.2
    by0, by1 = SY + 0.8, SY + 1.95
    for u in (bu0 - 0.1, bu1 + 0.1):
        f.box("ho_wood", (u - 0.04, u + 0.04), (SY, by1 + 0.12), (bv - 0.04, bv + 0.04))
        f.box("ho_wood", (u - 0.04, u + 0.04), (SY, SY + 0.05), (bv - 0.35, bv + 0.35))
    f.box("ho_wood", (bu0 - 0.1, bu1 + 0.1), (by1, by1 + 0.07), (bv - 0.04, bv + 0.06))
    f.box("ho_wood", (bu0 - 0.1, bu1 + 0.1), (by0 - 0.07, by0), (bv - 0.04, bv + 0.06))
    f.box("ho_wood", (bu0 - 0.1, bu1 + 0.1), (by0 - 0.05, by0 - 0.02), (bv + 0.06, bv + 0.16))     # 粉受け
    f.box("ho_hi_blackboard", (bu0, bu1), (by0, by1), (bv + 0.06, bv + 0.066))
    f.box("ho_baseboard", (bu0, bu1), (by0, by1), (bv + 0.04, bv + 0.06))
    # 粉受けの白墨と黒板消し
    for k, u in enumerate((10.1, 10.17, 11.3)):
        f.box("ho_porcelain", (u, u + 0.06), (by0 - 0.02, by0 - 0.005), (bv + 0.09, bv + 0.095 + 0.0 + 0.05 * (k == 2)))
    f.box("ho_baseboard", (12.0, 12.14), (by0 - 0.02, by0 + 0.03), (bv + 0.08, bv + 0.14))

    # ---- アップライトピアノ（舞台の北） ----
    pu0, pu1 = 13.6, 15.3
    f.box("ho_wood", (pu0, pu1), (SY, SY + 1.12), (0.12, 0.74))
    f.box("ho_wood", (pu0 - 0.03, pu1 + 0.03), (SY + 1.12, SY + 1.16), (0.1, 0.78))
    f.box("ho_wood", (pu0, pu1), (SY + 0.66, SY + 0.72), (0.74, 0.98))
    f.box("ho_porcelain", (pu0 + 0.05, pu1 - 0.05), (SY + 0.72, SY + 0.745), (0.76, 0.97))
    f.box("ho_baseboard", (pu0 + 0.05, pu1 - 0.05), (SY + 0.745, SY + 0.765), (0.86, 0.97))
    for u in (pu0 + 0.02, pu1 - 0.1):
        f.box("ho_wood", (u, u + 0.08), (SY, SY + 0.66), (0.74, 0.96))
    f.box("ho_wood", (pu0 + 0.1, pu1 - 0.1), (SY + 0.8, SY + 1.0), (0.74, 0.76))
    f.cyl("ho_mattress", (14.5, SY + 0.46, 1.55), (14.5, SY + 0.5, 1.55), 0.19, 8)
    for a in (0, 2.1, 4.2):
        f.cyl(PIPE, (14.5 + 0.12 * math.cos(a), SY + 0.46, 1.55 + 0.12 * math.sin(a)), (14.5 + 0.2 * math.cos(a), SY, 1.55 + 0.2 * math.sin(a)), 0.011, 3)
    paper(f, 14.0, 0.5, 20, lift=SY + 1.17)

    # ---- 写真（西の壁。入口の南側） ----
    framed(f, "ho_hi_photo_59", 1.55, 2.2, 1.55, 2.0, VF)
    framed(f, "ho_hi_photo_60", 2.45, 3.85, 1.4, 2.25, VF)
    framed(f, "ho_hi_photo_61", 4.1, 4.75, 1.55, 2.0, VF)

    # ---- 椅子の列 ----
    for ri, v in enumerate((6.3, 7.2, 8.1, 9.0)):
        for block, us in enumerate(([1.3 + 0.52 * k for k in range(6)], [9.5 + 0.52 * k for k in range(6)])):
            for u in us:
                r = rnd.random()
                if r < 0.30:
                    continue            # 片づけられた
                jit = rnd.uniform(-0.03, 0.03)
                if r < 0.37:
                    chair(f, u, v + 0.1, -1, "side" if rnd.random() < 0.5 else "back")
                else:
                    chair(f, u + jit, v + rnd.uniform(-0.04, 0.04), -1)
    # 送別会の長机と椅子
    for tu, tv in ((4.0, 12.0), (11.4, 13.0), (11.4, 15.0)):
        long_table(f, tu, tv)
        for du in (-0.55, 0.0, 0.55):
            for side in (-1, 1):
                r = rnd.random()
                if r < 0.25:
                    continue
                if r < 0.33:
                    chair(f, tu + du + rnd.uniform(-0.3, 0.3), tv + side * (0.85 + rnd.uniform(0, 0.3)), -side, rnd.choice(("side", "back")))
                else:
                    chair(f, tu + du, tv + side * 0.62, -side)
    # 机の上: 紙コップ、紙皿、ビール瓶
    for tu, tv, nc in ((4.0, 12.0, 6), (11.4, 13.0, 4), (11.4, 15.0, 2)):
        for k in range(nc):
            cup(f, tu - 0.8 + 0.3 * k + rnd.uniform(-0.05, 0.05), 0.72, tv + rnd.uniform(-0.12, 0.12), fallen=rnd.random() < 0.3)
        if nc > 2:
            for k in range(2):
                plate(f, tu - 0.5 + 0.7 * k, 0.72, tv + rnd.uniform(-0.1, 0.1))
            bottle(f, tu + 0.55, 0.72, tv + 0.05)
            bottle(f, tu + 0.75, 0.72, tv - 0.1, fallen=True)
    # 床に落ちた紙コップ、つぶれた紙コップ
    for _ in range(7):
        cup(f, rnd.uniform(1.0, 14.5), 0.0, rnd.uniform(5.0, 16.0), fallen=rnd.random() < 0.6)
    # 片づけかけた椅子が、西の壁際に折り重なっている
    for k, (cu, cv, mode) in enumerate(((0.8, 16.6, "side"), (1.5, 16.2, "back"), (2.2, 16.7, "up"), (1.1, 15.3, "back"))):
        chair(f, cu, cv, -1 if k % 2 else 1, mode)

    # ---- 紙の輪飾り ----
    ya, yb = ch - 0.25, ch - 0.15
    swag(f, (0.12, ya, 4.6), (W - 0.12, ya, 4.6), 0.55, 10)
    swag(f, (0.12, yb, 8.4), (W - 0.12, yb, 8.4), 0.6, 10, drop_from=6)
    # 外れた先は床へ垂れ下がる
    hang(f, (W * 0.62, yb - 0.38, 8.4), 1.3, lean=(0.08, 0.0))
    hang(f, (W * 0.62 + 0.4, yb - 0.31, 8.4), 0.7, lean=(0.0, 0.1))
    f.cyl("ho_hi_chain", (W * 0.62 + 0.08, 1.0, 8.4), (W * 0.62 + 0.45, 0.04, 8.55), 0.026, 5)
    # 床に落ちた輪飾り
    for _ in range(4):
        u, v = rnd.uniform(1.0, 14.0), rnd.uniform(5.0, 15.0)
        a = rnd.uniform(0, 6.28)
        f.cyl("ho_hi_chain", (u, 0.027, v), (u + 0.45 * math.cos(a), 0.027, v + 0.45 * math.sin(a)), 0.026, 5)
    # 黒板の上にも、とめたまま
    swag(f, (bu0 - 0.2, by1 + 0.3, bv + 0.1), (bu1 + 0.2, by1 + 0.3, bv + 0.1), 0.3, 6)

    # ---- 入口の観音開き（廊下側の戸は開いたまま、1 枚は蝶番が外れて傾く） ----
    f.box("ho_door", (6.58, 6.64), (0, 2.06), (D - 1.2, D - 0.06))
    ang = math.radians(50)
    f.tilted("ho_door", (9.02 - 0.55 * math.cos(ang), 1.03, D - 0.06 - 0.55 * math.sin(ang)), (1.1, 2.06, 0.04), (0, -50, 0))

    # ---- 窓のカーテン（暗幕。北の窓は寄せたまま） ----
    for v, ln in ((12.6, 2.2), (17.1, 2.3), (6.5, 2.2), (11.1, 2.3)):
        curtain_bunch(f, 2.5, "v", W - 0.2, v, ln)
    curtain_bunch(f, 2.5, "v", 0.2, 12.5, 2.2)
    for u in (0.17, W - 0.17):
        f.cyl(PIPE, (u, 2.5, 0.4), (u, 2.5, D - 0.5), 0.012, 4)

    # ---- 壁と柱 ----
    # 南の柱（x72）の消火器
    f.cyl("ho_red", (0.42, 0.25, 5.8), (0.42, 0.7, 5.8), 0.07, 8)
    f.box("ho_steel_white", (0.38, 0.46), (0.7, 0.78), (5.76, 5.84))
    f.cyl("ho_baseboard", (0.42, 0.74, 5.84), (0.2, 0.55, 6.0), 0.008, 4)
    # 蛍光灯（9 本。1 本は落ちている）
    for i, u in enumerate((3.2, 7.8, 12.4)):
        for j, v in enumerate((5.5, 10.0, 14.5)):
            fixture(f, u, v, ch, fallen=(i == 2 and j == 1), along="v")
    # 壁の剥がれ、床の剥がれ、埃と紙
    for _ in range(7):
        curl(f, PART, rnd.uniform(1.8, 2.8), rnd.uniform(1.0, D - 1.0), "u", 1)
        curl(f, W - PART, rnd.uniform(1.8, 2.8), rnd.uniform(1.0, D - 1.0), "u", -1)
    papers(f, (1.0, W - 1.0), (5.0, D - 1.0), 12)
    missing_tiles(f, (PART, W - PART), (4.8, D - PART), 6, 2)
    dust(f, (PART, W - PART), (0.5, D - 0.4), 3)


# ================= 屋上 =================
Y = 22.2
CELL = 6.0
# 6 m 角の升目ごとの痛み（(列, 行) → 材質）。ほかは基の押さえコンクリート
CELLS = {
    (0, 2): "ho_hi_roof_leaves", (12, 2): "ho_hi_roof_leaves",
    (1, 1): "ho_hi_roof_moss", (7, 0): "ho_hi_roof_moss", (12, 0): "ho_hi_roof_moss",
    (3, 1): "ho_hi_roof_puddle2", (10, 1): "ho_hi_roof_puddle",
    (5, 1): "ho_hi_roof_asphalt", (9, 2): "ho_hi_roof_asphalt",
}
LETTERS = "蒼野市立病院"


def roof_surface():
    # 屋上の押さえコンクリートの上に、1 cm の痛んだ層を 6 m ごとに貼る
    pent = outside.PENT
    rect = (0.15, 0.15, 77.85, 15.85)
    for i in range(13):
        for j in range(3):
            c = (i * CELL, j * CELL, (i + 1) * CELL, (j + 1) * CELL)
            c = (max(c[0], rect[0]), max(c[1], rect[1]), min(c[2], rect[2]), min(c[3], rect[3]))
            if c[2] <= c[0] or c[3] <= c[1]:
                continue
            mat = CELLS.get((i, j), "ho_hi_roof")
            for x0, z0, x1, z1 in shell.subtract(c, [pent]):
                box(mat, (x0, x1), (Y, Y + 0.01), (z0, z1))


def pole(x, z, h, r=0.03, base=True):
    cylinder(PIPE, [x, Y + 0.01, z], [x, Y + h, z], r, 5)
    if base:
        box("ho_slab", (x - 0.17, x + 0.17), (Y + 0.01, Y + 0.13), (z - 0.17, z + 0.17))


def laundry():
    # 物干し場 x52-74 z3-12。竿は 4 本、門形の支柱が 5 組
    top = 1.9
    xs = (52.0, 57.5, 63.0, 68.5, 74.0)
    for x in xs:
        for z in (3.0, 7.5, 12.0):
            pole(x, z, top)
        cylinder(PIPE, [x, Y + top - 0.05, 3.0], [x, Y + top - 0.05, 12.0], 0.03, 5)
    for z in (3.0, 6.0, 9.0, 12.0):
        yy = Y + top + 0.03
        if z == 9.0:
            # 1 本は東半分が落ちて、斜めに地面へ
            cylinder(PIPE, [52.0, yy, z], [63.0, yy, z], 0.02, 5)
            cylinder(PIPE, [63.0, yy, z], [67.2, Y + 0.25, z + 0.2], 0.02, 5)
        else:
            cylinder(PIPE, [52.0, yy, z], [74.0, yy, z], 0.02, 5)
    # 洗濯ばさみ
    for x, z, c in ((53.3, 3.0, "ho_red"), (53.6, 3.0, "ho_steel_sash"), (60.0, 12.0, "ho_red"), (66.4, 6.0, "ho_blanket"), (71.2, 12.0, "ho_steel_sash")):
        box(c, (x - 0.02, x + 0.02), (Y + top - 0.06, Y + top + 0.09), (z - 0.03, z + 0.03))
    # 取り込まれなかった病院のシーツ（z6 の竿）。二つ折りで竿にかかり、片側が長い
    z = 6.0
    yy = Y + top + 0.03
    x0, x1 = 57.0, 58.7
    tilted("ho_hi_sheet_b", [(x0 + x1) / 2, yy - 0.52, z - 0.05], [x1 - x0, 1.04, 0.012], [-3, 0, 0])
    tilted("ho_hi_sheet", [(x0 + x1) / 2, yy - 0.42, z + 0.05], [x1 - x0, 0.84, 0.012], [4, 0, 0])
    box("ho_hi_sheet", (x0, x1), (yy, yy + 0.02), (z - 0.045, z + 0.045))
    # 裾の破れた切れ端が風でめくれている
    tilted("ho_hi_sheet_b", [x1 + 0.16, yy - 0.85, z - 0.22], [0.5, 0.35, 0.012], [20, -55, 12])
    # 足元: バケツと、倒れた洗濯かご
    cylinder("ho_red", [55.2, Y + 0.01, 4.8], [55.2, Y + 0.3, 4.8], 0.14, 8)
    tilted("ho_blanket", [70.2, Y + 0.17, 10.6], [0.5, 0.3, 0.38], [0, 25, 14])
    tilted("ho_blanket", [70.5, Y + 0.05, 10.9], [0.45, 0.2, 0.012], [0, 25, 0])


def neon_sign():
    # 南の縁 x14-34 z0.4-1.4 の電飾看板の骨組み。両面に箱文字（錆びた鉄）を付けていた
    xs = [14.1 + 3.3 * k for k in range(7)]
    zf, zb = 0.55, 1.25
    ytop = Y + 5.8
    for x in xs:
        for z in (zf, zb):
            cylinder(STEEL, [x, Y + 0.01, z], [x, ytop, z], 0.06, 6)
            box("ho_slab", (x - 0.15, x + 0.15), (Y + 0.01, Y + 0.12), (z - 0.15, z + 0.15))
        for y in (Y + 2.0, ytop - 0.1):
            box(STEEL, (x - 0.04, x + 0.04), (y - 0.04, y + 0.04), (zf, zb))
    for z in (zf, zb):
        for y in (Y + 2.0, ytop - 0.1):
            box(STEEL, (xs[0], xs[-1]), (y - 0.04, y + 0.04), (z - 0.04, z + 0.04))
    # 下の斜材（北面）
    for a, b in zip(xs[:-1], xs[1:]):
        cylinder(STEEL, [a, Y + 0.1, zb + 0.04], [b, Y + 1.95, zb + 0.04], 0.02, 4)
        cylinder(STEEL, [b, Y + 0.1, zb + 0.04], [a, Y + 1.95, zb + 0.04], 0.02, 4)
    # 文字（0〜4）。最後の「院」は倒れて屋上に伏せている
    y0, h, w = Y + 2.3, 3.0, 3.0
    for k in range(6):
        cx = 15.75 + 3.3 * k
        front, back = f"ho_hi_neon_{k}", f"ho_hi_neon_{5 - k}"     # 北から読むと左（東）から「蒼野市立病院」
        if k == 5:
            # 前（南）の面を上にして、北へ倒れている
            box("ho_steel_sash", (cx - 2.1, cx + 0.9), (Y + 0.01, Y + 0.51), (3.0, 6.0))
            box(front, (cx - 2.1, cx + 0.9), (Y + 0.51, Y + 0.54), (3.0, 6.0))
            continue
        # 「病」は片側の留め具が外れて傾く。「市」「立」も少し傾いている
        lean, dy = {4: (7.0, -0.25), 2: (4.0, 0.0), 3: (-3.0, 0.0)}.get(k, (0.0, 0.0))
        if lean:
            c = y0 + h / 2 + dy
            tilted("ho_steel_sash", [cx, c, 0.93], [w, h, 0.5], [0, 0, lean])
            tilted(back, [cx, c, 1.19], [w, h, 0.03], [0, 0, lean])
            tilted(front, [cx, c, 0.67], [w, h, 0.03], [0, 0, lean])
        else:
            box("ho_steel_sash", (cx - w / 2, cx + w / 2), (y0, y0 + h), (0.68, 1.18))
            box(back, (cx - w / 2, cx + w / 2), (y0, y0 + h), (1.18, 1.21))
            box(front, (cx - w / 2, cx + w / 2), (y0, y0 + h), (0.65, 0.68))
    # 変圧器と配線（北面）
    for k in range(6):
        cx = 15.75 + 3.3 * k
        if k == 5:
            continue
        box("ho_steel_white", (cx - 0.3, cx + 0.3), (Y + 0.6, Y + 1.1), (zb + 0.1, zb + 0.4))
        cylinder("ho_baseboard", [cx - 0.1, Y + 1.1, zb + 0.25], [cx - 0.3 + rnd.uniform(0, 0.4), Y + 2.4, zb + 0.06], 0.012, 4)
        cylinder("ho_baseboard", [cx + 0.1, Y + 1.1, zb + 0.25], [cx + 0.4, Y + 2.4 + rnd.uniform(0, 0.3), zb + 0.06], 0.012, 4)
    # 垂れた管（ネオン管の残り）と、屋上に砕けたガラス管
    for x, ln in ((16.8, 0.9), (19.9, 0.6), (23.2, 1.1), (26.2, 0.7), (28.4, 0.5)):
        cylinder("ho_glass", [x, Y + 2.35, zb + 0.05], [x + 0.05, Y + 2.35 - ln, zb + 0.12], 0.011, 4)
    for _ in range(8):
        x, z = rnd.uniform(14.5, 33.5), rnd.uniform(1.6, 3.2)
        a = rnd.uniform(0, 6.28)
        cylinder("ho_glass", [x, Y + 0.025, z], [x + 0.4 * math.cos(a), Y + 0.025, z + 0.4 * math.sin(a)], 0.012, 4)
    # 看板屋の銘板
    box("ho_hi_plate", (14.45, 15.15), (Y + 1.1, Y + 1.36), (zb + 0.045, zb + 0.05))


def tank_extras():
    x0, z0, x1, z1 = outside.TANK
    cx = (x0 + x1) / 2
    # 水槽の下から、塔屋へ向かう給水管と、バルブ
    cylinder(PIPE, [cx, Y + 0.0, 12.5], [cx, Y + 2.6, 12.5], 0.045, 6)
    cylinder(PIPE, [cx, Y + 0.28, 12.5], [outside.PENT[0], Y + 0.28, 12.5], 0.045, 6)
    for x in (31.5, 34.0):
        box("ho_slab", (x - 0.1, x + 0.1), (Y + 0.01, Y + 0.2), (12.4, 12.6))
    cylinder("ho_red", [cx, Y + 0.9, 12.5], [cx, Y + 0.95, 12.5], 0.1, 8)
    cylinder(PIPE, [cx, Y + 0.75, 12.5], [cx, Y + 0.9, 12.5], 0.02, 4)
    # オーバーフロー管
    cylinder(PIPE, [x1 - 0.2, Y + 2.6 + 2.2, z1 + 0.06], [x1 - 0.2, Y + 0.4, z1 + 0.06], 0.035, 6)
    cylinder(PIPE, [x1 - 0.2, Y + 0.4, z1 + 0.06], [x1 - 0.5, Y + 0.3, z1 + 0.4], 0.035, 6)
    # 錆の筋
    for u in (x0 + 1.0, x0 + 3.2, x1 - 0.8):
        box("ho_hi_rust", (u, u + 0.35), (Y + 2.6 + 0.2, Y + 2.6 + 2.2), (z0 - 0.012, z0))
        box("ho_hi_rust", (u + 0.6, u + 0.9), (Y + 2.6 + 0.5, Y + 2.6 + 2.4), (z1, z1 + 0.012))


def tower_extras():
    px0, pz0, px1, pz1 = outside.PENT
    top = Y + outside.PENT_TOP + 0.15
    # テレビのアンテナと、避雷針
    mx, mz = 44.5, 13.0
    cylinder(PIPE, [mx, top, mz], [mx, top + 3.2, mz], 0.025, 6)
    for k, (yy, ln) in enumerate(((top + 3.1, 0.55), (top + 2.75, 0.62), (top + 2.4, 0.66), (top + 2.05, 0.7), (top + 1.7, 0.72))):
        cylinder(PIPE, [mx - 0.02 - ln * 0.0, yy, mz - ln], [mx - 0.02, yy, mz + ln], 0.013, 4)
    for dx, dz in ((1.2, 0.0), (-0.9, 0.9), (-0.9, -0.9)):
        cylinder("ho_baseboard", [mx, top + 2.4, mz], [mx + dx, top, mz + dz], 0.004, 3)
    box("ho_slab", (mx - 0.2, mx + 0.2), (top, top + 0.1), (mz - 0.2, mz + 0.2))
    cylinder(PIPE, [px0 + 0.3, top, pz1 - 0.4], [px0 + 0.3, top + 1.6, pz1 - 0.4], 0.012, 4)
    # 室外機
    for x, z in ((49.0, 12.0), (49.0, 14.0)):
        box("ho_porcelain", (x, x + 0.8), (Y + 0.01, Y + 0.95), (z, z + 0.35))
        box("ho_steel_sash", (x + 0.8, x + 0.83), (Y + 0.15, Y + 0.9), (z + 0.03, z + 0.32))
        cylinder("ho_baseboard", [x + 0.83, Y + 0.52, z + 0.175], [x + 0.84, Y + 0.52, z + 0.175], 0.15, 8)
    # 冷媒管が塔屋の壁を伝う
    cylinder("ho_baseboard", [49.4, Y + 0.95, 12.2], [48.15, Y + 2.2, 12.2], 0.015, 4)
    # 換気筒
    for x, z in ((12.0, 10.0), (60.0, 14.5), (75.5, 8.5)):
        cylinder("ho_steel_white", [x, Y + 0.01, z], [x, Y + 0.7, z], 0.14, 8)
        cylinder("ho_steel_sash", [x, Y + 0.7, z], [x, Y + 0.74, z], 0.3, 8)


def roof_debris():
    rnd.seed("hi roof")
    for _ in range(7):
        x, z = rnd.uniform(1, 77), rnd.uniform(1, 15)
        s = rnd.uniform(0.1, 0.35)
        if outside.PENT[0] - 1 < x < outside.PENT[2] + 1 and z > 8:
            continue
        tilted("ho_debris", [x, Y + 0.012 + s * 0.3, z], [s, s * 0.6, s * 0.8], [rnd.uniform(-15, 15), rnd.uniform(0, 180), 0])
    rf = Frame(0, 0, Y + 0.01)
    leaves(rf, (0.4, 5.6), (12.4, 15.6), 10)
    leaves(rf, (72.4, 77.6), (12.4, 15.6), 8)


def far_lights():
    # 北東の地平線に、新病院（蒼野市民医療センター）の灯り。下向きの照明を遠くの空に浮かべて、細い光の帯に見せる
    from ..lib import solids, area
    area("遠景", (-46.0, 300.0), (24.0, 44.0), (30.0, 300.0))
    for a, n in ((34.0, 3), (41.0, 4), (47.0, 2)):
        for k in range(n):
            ang = math.radians(a + 0.9 * k)
            d = 230.0
            x, z = 39.0 + d * math.sin(ang), 8.0 + d * math.cos(ang)
            solids.append({"type": "lamp", "material": STEEL, "center": [round(x, 2), 35.0 + 0.5 * k, round(z, 2)], "size": [6.0, 3.0], "color": [60.0, 50.0, 32.0]})


@outside.extra("high")
def roof_top(name):
    rnd.seed("hi roof")
    roof_surface()
    laundry()
    neon_sign()
    tank_extras()
    tower_extras()
    roof_debris()
    far_lights()
