# 病棟の付帯室（便所、浴室、リネン、処置室、看護婦詰所、配膳室、汚物処理室、医師室、休憩室、ギプス、談話室、面会室）と、
# 2F 南東の手術部まわり（回復室、手術部前室、器材庫、麻酔科）
# 部屋の座標は ward.py と同じ。北列（z9.4–16）は u が西向き（x が減る）、v が南向き。入口は廊下側の v = D。
# 南列（z0–6.6）は u が東向き、v が北向き。どちらも v = 0 が外壁
import math

from .. import shell, lib
from ..lib import (PART, rnd, bed, stool, iv_stand, sink, wheelchair, paper, papers, missing_tiles, dust, curl, leaves)

ST, SW, SS, PO, WD = "ho_steel_sash", "ho_steel_white", "ho_stainless", "ho_porcelain", "ho_wood"
KARTE, SHEET = "ho_sp_karte", "ho_sp_sheet"
WARD_FLOORS = ("2F", "3F", "4F", "5F", "6F")
LEVEL = {"2F": 2, "3F": 3, "4F": 4, "5F": 5, "6F": 6}


class R:
    # 壁ぎわに物を置く道具。side は壁（"v0" 外壁、"vD" 入口の壁、"u0"、"uW"）、a は壁に沿う範囲、d は壁の面からの距離
    def __init__(self, ctx):
        self.ctx, self.f, self.W, self.D, self.ch = ctx, ctx.f, ctx.W, ctx.D, ctx.ch
        ext = {w[0] for w in ctx.windows}
        self.lo = 0.0 if "u0" in ext else PART
        self.hi = ctx.W if "uW" in ext else ctx.W - PART
        self.Dw = ctx.D - PART
        self.n = LEVEL.get(ctx.floor, 2)

    def put(self, m, side, a, d, y):
        f = self.f
        if side == "v0":
            f.box(m, a, y, d)
        elif side == "vD":
            f.box(m, a, y, (self.Dw - d[1], self.Dw - d[0]))
        elif side == "u0":
            f.box(m, (self.lo + d[0], self.lo + d[1]), y, a)
        else:
            f.box(m, (self.hi - d[1], self.hi - d[0]), y, a)

    def plate_out(self, key):
        # 廊下側、入口の脇の室名札
        u = self.ctx.door[0] - 0.4 if self.ctx.door[0] > 1.1 else self.ctx.door[1] + 0.42
        self.f.box(f"ho_sp_plate_{key}", (u - 0.23, u + 0.23), (1.58, 1.73), (self.D + PART, self.D + PART + 0.02))

    def paste(self, m, side, a, y, d=0.015):
        # 壁に貼る札や紙
        self.put(m, side, a, (0.0, d), y)


def finish(ctx, n_paper=4, tiles=2, peel=2, wet=False):
    r = R(ctx)
    papers(r.f, (r.lo + 0.4, r.hi - 0.4), (0.6, r.D - 1.4), n_paper)
    if not wet and tiles:
        missing_tiles(r.f, (r.lo, r.hi), (0, r.D - PART), tiles, 1)
    for _ in range(peel):
        if rnd.random() < 0.5:
            curl(r.f, r.hi, rnd.uniform(1.6, 2.4), rnd.uniform(1.0, r.D - 1.0), "u", -1)
        else:
            curl(r.f, r.lo, rnd.uniform(1.6, 2.4), rnd.uniform(1.0, r.D - 1.0), "u", 1)
    dust(r.f, (r.lo, r.hi), (0.3, r.D - 1.0), 1)


def maybe_closed(ctx, p):
    # 2 階より上は、鍵がかかって入れない部屋がある
    if ctx.floor != "2F" and rnd.random() < p:
        ctx.open = False
        return True
    ctx.open = True
    return False


def door_state(ctx, choices=("half", "half", "open", "off")):
    ctx.door_state = rnd.choice(choices)


# ================= 家具の部品 =================
def desk(f, u0, u1, v0, v1, h=0.72):
    f.box(WD, (u0, u1), (h, h + 0.035), (v0, v1))
    f.box(ST, (u0 + 0.01, u0 + 0.04), (0, h), (v0 + 0.03, v1 - 0.03))
    f.box(ST, (u1 - 0.04, u1 - 0.01), (0, h), (v0 + 0.03, v1 - 0.03))
    f.box(ST, (u0 + 0.04, u1 - 0.04), (h - 0.3, h), (v0 + 0.02, v0 + 0.05))


def chair(f, u, v, face="+v", fallen=False):
    # 鋼管と青いビニールの事務椅子。face は座った人が向く向き
    if fallen:
        f.tilted("ho_mattress", (u, 0.2, v), (0.42, 0.04, 0.42), (80, rnd.uniform(0, 180), 0))
        f.box(SW, (u - 0.2, u + 0.2), (0, 0.03), (v + 0.2, v + 0.23))
        return
    sx, sv = {"+u": (1, 0), "-u": (-1, 0), "+v": (0, 1), "-v": (0, -1)}[face]
    f.box("ho_mattress", (u - 0.21, u + 0.21), (0.42, 0.46), (v - 0.21, v + 0.21))
    if sx:
        f.box("ho_mattress", (u - sx * 0.21 - 0.02, u - sx * 0.21 + 0.02), (0.5, 0.82), (v - 0.2, v + 0.2))
    else:
        f.box("ho_mattress", (u - 0.2, u + 0.2), (0.5, 0.82), (v - sv * 0.21 - 0.02, v - sv * 0.21 + 0.02))
    for du in (-0.18, 0.18):
        for dv in (-0.18, 0.18):
            f.box(SW, (u + du - 0.012, u + du + 0.012), (0, 0.42), (v + dv - 0.012, v + dv + 0.012))


def table_legs(f, u0, u1, v0, v1, h, mat=ST, t=0.025):
    for u in (u0 + 0.03, u1 - 0.03 - t):
        for v in (v0 + 0.03, v1 - 0.03 - t):
            f.box(mat, (u, u + t), (0, h), (v, v + t))


def leaf(f, mat, hinge, along, length, ang, y0=0.15, y1=1.8, thick=0.03):
    # 蝶番を軸に ang 度開いた戸。along は閉じたときの向き。v 向きの戸は +u へ開く
    a = math.radians(ang)
    hu, hv = hinge
    if along == "v":
        f.tilted(mat, (hu + length / 2 * math.sin(a), (y0 + y1) / 2, hv + length / 2 * math.cos(a)), (thick, y1 - y0, length), (0, ang, 0))
    else:
        f.tilted(mat, (hu + length / 2 * math.cos(a), (y0 + y1) / 2, hv - length / 2 * math.sin(a)), (length, y1 - y0, thick), (0, ang, 0))


def rack(r, side, a0, a1, depth=0.42, top=1.9, shelves=(0.12, 0.55, 0.98, 1.41, 1.84), stack=None, fill=0.6, stacks_h=(0.12, 0.3)):
    # 鋼製の棚。両端の板と棚板。stack があれば、棚ごとに積み荷を載せる（材質）
    r.put(ST, side, (a0 - 0.03, a0), (0, depth), (0, top))
    r.put(ST, side, (a1, a1 + 0.03), (0, depth), (0, top))
    for s in shelves:
        r.put(ST, side, (a0, a1), (0.0, depth), (s, s + 0.025))
        if stack and rnd.random() < fill:
            x = a0 + rnd.uniform(0.03, 0.15)
            while x < a1 - 0.3:
                w = min(rnd.uniform(0.3, 0.55), a1 - x - 0.03)
                r.put(stack, side, (x, x + w), (0.04, depth - 0.04), (s + 0.025, s + 0.025 + rnd.uniform(*stacks_h)))
                x += w + rnd.uniform(0.04, 0.3)


def glass_cabinet(r, side, a0, a1, depth, y0, y1, front):
    # 前に絵（ガラス戸の中身）を貼った戸棚
    r.put(SW, side, (a0, a1), (0, depth - 0.02), (y0, y1))
    r.put(front, side, (a0 + 0.02, a1 - 0.02), (depth - 0.02, depth), (y0 + 0.02, y1 - 0.02))


def counter(r, side, a0, a1, depth=0.6, h=0.85):
    # 鋼板の流し台。ステンレスの天板
    r.put(SW, side, (a0, a1), (0, depth - 0.02), (0, h))
    r.put(SS, side, (a0 - 0.02, a1 + 0.02), (0, depth), (h, h + 0.025))


def clock(r, u, y=2.2):
    r.paste("ho_clock", "vD", (u - 0.15, u + 0.15), (y, y + 0.3), 0.04)


def tile_walls(r, u0_from=0.0, h=1.5):
    # 水回りの腰の白タイル。shell の lining は間仕切りの芯に置かれて壁の中に隠れるので、面に貼り直す
    f, lo, hi, Dw = r.f, r.lo, r.hi, r.Dw
    t = 0.012
    m = "ho_tile_white"
    f.box(m, (hi - t, hi), (0, h), (0, Dw))
    if u0_from < Dw:
        f.box(m, (lo, lo + t), (0, h), (u0_from, Dw))
    d0, d1 = r.ctx.door
    for a, b in ((lo + t, d0 - 0.07), (d1 + 0.07, hi - t)):
        if b - a > 0.05:
            f.box(m, (a, b), (0, h), (Dw - t, Dw))


# ================= 便所 =================
def booth(f, lo, c, v0, v1, depth, state, deep=True):
    # 和式の便器、金隠し、ハイタンクと洗浄管、扉
    f.box(PO, (lo + 0.28, lo + 0.9), (0, 0.035), (c - 0.17, c + 0.17))
    f.box(PO, (lo + 0.78, lo + 0.9), (0, 0.3), (c - 0.17, c + 0.17))
    if deep:
        f.box("ho_baseboard", (lo + 0.38, lo + 0.78), (0.035, 0.037), (c - 0.1, c + 0.1))
    f.box(PO, (lo, lo + 0.24), (1.9, 2.25), (c - 0.2, c + 0.2))
    f.cyl(SS, (lo + 0.12, 1.9, c), (lo + 0.12, 0.3, c), 0.02, 4)
    x = lo + depth
    if state == "closed":
        f.box("ho_door", (x, x + 0.03), (0.15, 1.8), (v0, v1))
        f.box(SS, (x + 0.03, x + 0.045), (1.0, 1.05), (v1 - 0.12, v1 - 0.04))
    elif state == "ajar":
        leaf(f, "ho_door", (x, v0), "v", v1 - v0, rnd.choice((50, 70, 95)))
    elif state == "fallen":
        f.tilted("ho_door", (x + 0.7, 0.03, (v0 + v1) / 2 + rnd.uniform(-0.2, 0.2)), (0.82, 0.03, 1.65), (2, rnd.uniform(20, 70), 0))


def toilet(ctx, sex):
    r = R(ctx)
    f, D = r.f, r.D
    ctx.wet = 0.35
    door_state(ctx)
    lo, hi = r.lo, r.hi
    rich = ctx.floor == "2F"
    n = (3 if sex == "m" else 4) if rich else (2 if sex == "m" else 3)
    depth = 1.5
    tile_walls(r, n + 0.35)
    for k in range(n + 1):
        p = 0.3 + k
        f.box("ho_door", (lo, lo + depth), (0.12, 1.85), (p - 0.015, p + 0.015))
    for k in range(n):
        booth(f, lo, 0.8 + k, 0.33 + k, 1.27 + k, depth, rnd.choice(("closed", "ajar", "ajar", "gone", "fallen", "closed")), deep=rich)
    if sex == "m":
        # 小便器: 床置きのストール形。壁ぎわに丸い胴の半分と、仕切りの板
        vs = [1.4 + 1.05 * i for i in range(3 if rich else 2)]
        for v in vs:
            f.cyl(PO, (hi - 0.1, 0, v), (hi - 0.1, 1.0, v), 0.21, 8)
            f.cyl(SS, (hi - 0.04, 1.0, v), (hi - 0.04, 1.7, v), 0.014, 4)
        for v in [vs[0] - 0.52] + [x + 0.52 for x in vs]:
            f.box(PO, (hi - 0.5, hi), (0.55, 1.5), (v - 0.012, v + 0.012))
        f.cyl(SS, (hi - 0.04, 1.7, vs[0] - 0.3), (hi - 0.04, 1.7, vs[-1] + 0.3), 0.016, 4)
    elif rich:
        f.box(SW, (hi - 0.26, hi - 0.02), (0, 0.34), (4.0, 4.26))      # 汚物入れ
    # 手洗いと鏡
    for k in range(2 if rich and sex == "m" else 1):
        sink(f, 1.7 + 1.05 * k, r.Dw, -1)
    leaves(f, (lo + 1.6, hi - 0.4), (0.8, D - 1.5), 3 if rich else 1)
    if rich:
        f.tilted("ho_mattress", (rnd.uniform(2.2, 4.4), 0.015, rnd.uniform(1.5, 5.0)), (0.11, 0.03, 0.26), (0, rnd.uniform(0, 180), 0))
        f.cyl(ST, (3.0, 0, 4.4), (3.0, 0.28, 4.4), 0.13, 8)
        r.paste("ho_sp_notice_wc", "vD", (3.0, 3.34), (1.3, 1.72))
    r.plate_out("wc_m" if sex == "m" else "wc_f")


@shell.room(name="便所", building="WARD", floor=WARD_FLOORS)
def wc(ctx):
    sex = "m" if ctx.room.x0 < 40 else "f"
    # 上の階は、女子便所は鍵がかかっていることが多い
    if ctx.floor != "2F" and rnd.random() < (0.25 if sex == "m" else 0.6):
        ctx.open = False
        return
    ctx.open = True
    toilet(ctx, sex)
    finish(ctx, 2 if ctx.floor == "2F" else 1, 0, 0, wet=True)


# ================= 浴室 =================
@shell.room(name="浴室", building="WARD", floor=WARD_FLOORS)
def bath(ctx):
    if maybe_closed(ctx, 0.5):
        return
    r = R(ctx)
    f = r.f
    ctx.wet = 0.5
    door_state(ctx)
    lo, hi = r.lo, r.hi
    rich = ctx.floor == "2F"
    tile_walls(r, 1.3)
    # タイル張りの浴槽（床に埋まった形）
    T = "ho_sp_tile_blue"
    f.box(T, (lo, lo + 2.0), (0, 0.3), (0, 1.1))
    f.box(T, (lo + 2.0, lo + 2.12), (0, 0.62), (0, 1.22))
    f.box(T, (lo, lo + 2.0), (0, 0.62), (1.1, 1.22))
    f.cyl(SS, (lo + 0.5, 0.3, 0.6), (lo + 0.5, 0.31, 0.6), 0.04, 6)
    f.tilted("ho_leaves", (lo + 1.2, 0.303, 0.5), (0.35, 0.004, 0.25), (0, rnd.uniform(0, 90), 0))
    f.cyl(SS, (lo + 1.75, 0.95, 0.06), (lo + 1.75, 0.95, 0.3), 0.018, 5)
    # 洗い場: 壁の湯水の蛇口、洗面器、風呂椅子、スノコ
    for i in range(3 if rich else 2):
        v = 1.8 + 1.1 * i
        for dv in (-0.1, 0.1):
            f.cyl(SS, (hi, 0.95, v + dv), (hi - 0.1, 0.95, v + dv), 0.02, 5)
        f.cyl(SS, (hi - 0.08, 0.95, v), (hi - 0.18, 0.92, v), 0.014, 4)
        if rnd.random() < 0.7:
            f.cyl(PO, (hi - 0.5, 0, v), (hi - 0.5, 0.1, v), 0.13, 8)
    f.box(WD, (hi - 1.5, hi - 0.45), (0, 0.03), (1.6, 4.3))
    f.box(PO, (hi - 2.2, hi - 1.9), (0, 0.25), (2.6, 2.9))
    if rich:
        f.cyl(SS, (hi - 0.04, 0.9, 5.0), (hi - 0.04, 2.0, 5.0), 0.015, 4)
        f.cyl(SS, (hi - 0.04, 2.0, 5.0), (hi - 0.2, 2.1, 5.0), 0.015, 4)
        f.cyl(ST, (hi - 0.2, 2.1, 5.0), (hi - 0.2, 2.03, 5.0), 0.08, 8)
        # 脱衣の棚と籠、体重計
        for s in (1.0, 1.5):
            r.put(WD, "vD", (0.5, 2.5), (0, 0.3), (s, s + 0.04))
        for u in (0.5, 2.46):
            r.put(WD, "vD", (u, u + 0.04), (0, 0.3), (1.0, 1.54))
        for u in (0.7, 1.4):
            r.put(ST, "vD", (u, u + 0.4), (0.03, 0.27), (1.04, 1.3))
        r.put(PO, "vD", (3.1, 3.5), (0.05, 0.4), (0, 0.1))
        clock(r, 2.9, 2.05)
    finish(ctx, 2, 0, 1, wet=True)
    r.plate_out("bath")


# ================= リネン =================
@shell.room(name="リネン", building="WARD", floor=WARD_FLOORS)
def linen(ctx):
    if maybe_closed(ctx, 0.5):
        return
    r = R(ctx)
    f = r.f
    rich = ctx.floor == "2F"
    rack(r, "uW", 0.4, 2.6, 0.45, stack=SHEET)
    rack(r, "u0", 0.4, 2.2 if rich else 1.4, 0.45, stack=SHEET, shelves=(0.12, 0.6, 1.1, 1.6) if rich else (0.12, 0.7, 1.3))
    if rich:
        # 洗濯物のカート
        f.box(SW, (2.3, 2.9), (0.2, 0.25), (3.5, 4.3))
        for u in (2.3, 2.88):
            f.box(SW, (u, u + 0.02), (0.25, 0.85), (3.5, 4.3))
        for v in (3.5, 4.28):
            f.box(SW, (2.3, 2.9), (0.25, 0.85), (v, v + 0.02))
        f.tilted(SHEET, (2.6, 0.7, 3.9), (0.5, 0.25, 0.7), (4, 20, 6))
    for _ in range(2 if rich else 1):
        f.tilted(SHEET, (rnd.uniform(1.5, 4.5), 0.01, rnd.uniform(1.0, 5.0)), (rnd.uniform(0.5, 0.9), 0.015, rnd.uniform(0.4, 0.7)), (0, rnd.uniform(0, 180), 0))
    finish(ctx, 2, 1, 0)
    r.plate_out("linen")


# ================= 処置室 =================
@shell.room(name="処置室", building="WARD", floor=WARD_FLOORS)
def treat(ctx):
    if maybe_closed(ctx, 0.4):
        return
    r = R(ctx)
    f, ch = r.f, r.ch
    hi = r.hi
    rich = ctx.floor == "2F"
    # 処置台（鋼管の脚にビニールの台）
    f.box(SW, (1.75, 2.35), (0.08, 0.56), (2.0, 3.8))
    f.box("ho_mattress", (1.7, 2.4), (0.56, 0.7), (1.95, 3.85))
    # 器械戸棚（ガラス戸）、洗い場
    glass_cabinet(r, "uW", 0.4, 1.8, 0.4, 0.0, 1.85, "ho_sp_glasscab")
    sink(f, 1.5, r.Dw, -1)
    stool(f, 1.3, 2.9)
    if not rich:
        finish(ctx, 3, 1, 1)
        r.plate_out("treat")
        return
    # 無影灯（小型）: 天井から柱、腕、丸い灯体
    f.cyl(SW, (2.9, ch, 2.9), (2.9, ch - 0.55, 2.9), 0.025, 4)
    f.box(SW, (2.05, 2.9), (ch - 0.58, ch - 0.54), (2.875, 2.925))
    f.cyl(SW, (2.05, ch - 0.7, 2.9), (2.05, ch - 0.54, 2.9), 0.27, 12)
    f.cyl(PO, (2.05, ch - 0.705, 2.9), (2.05, ch - 0.7, 2.9), 0.2, 12)
    # 薬品棚、台の上の滅菌缶
    glass_cabinet(r, "uW", 2.0, 2.9, 0.3, 0.9, 2.0, "ho_sp_medcab")
    counter(r, "uW", 2.0, 2.9, 0.45, 0.9)
    counter(r, "vD", 2.4, 3.4, 0.5)
    for u, h in ((2.7, 0.24), (2.95, 0.3), (3.2, 0.2)):
        f.cyl(SS, (u, 0.875, r.Dw - 0.25), (u, 0.875 + h, r.Dw - 0.25), 0.1, 8)
    # 器具ワゴン、点滴台、汚物缶
    f.box(SS, (4.0, 4.55), (0.82, 0.845), (3.0, 3.5))
    f.box(SS, (4.02, 4.53), (0.18, 0.2), (3.02, 3.48))
    table_legs(f, 4.0, 4.55, 3.0, 3.5, 0.82, SW, 0.024)
    f.tilted(SS, (4.2, 0.86, 3.2), (0.2, 0.025, 0.12), (0, 30, 0))
    f.tilted(PO, (4.4, 0.86, 3.35), (0.1, 0.02, 0.2), (0, -20, 0))
    iv_stand(f, 3.5, 1.2)
    f.cyl(SS, (hi - 0.3, 0, 5.3), (hi - 0.3, 0.45, 5.3), 0.13, 8)
    clock(r, 5.6, 2.2)
    finish(ctx, 5, 2, 3)
    r.plate_out("treat")


# ================= 看護婦詰所 =================
def station_window(ctx, r):
    # 廊下側の受付窓: 引き違いのガラス戸が片方だけ残り、帳場の板が両側に出る
    f, D = r.f, r.D
    h0, h1 = 0.35, 2.65
    ctx.holes.append(("vD", h0, h1, 0.95, 2.0))
    for u in (h0, h1 - 0.04):
        f.box(ST, (u, u + 0.04), (0.95, 2.0), (D - PART, D + PART))
    f.box(ST, (h0, h1), (1.96, 2.0), (D - PART, D + PART))
    f.box(WD, (h0 - 0.05, h1 + 0.05), (0.95, 0.99), (r.Dw - 0.55, D + PART + 0.28))
    for y0, y1 in ((1.0, 1.04), (1.9, 1.95)):
        f.box(ST, (h0 + 1.15, h1 - 0.04), (y0, y1), (D - 0.045, D - 0.015))
    for u in (h0 + 1.15, h1 - 0.08):
        f.box(ST, (u, u + 0.04), (1.04, 1.9), (D - 0.045, D - 0.015))
    f.box("ho_glass", (h0 + 1.19, h1 - 0.08), (1.04, 1.9), (D - 0.035, D - 0.025))
    f.tilted("ho_glass", (h0 + 0.7, 0.994, D + 0.15), (0.12, 0.004, 0.08), (0, 30, 0))


def station_cabinets(r, rich):
    # 薬品棚（ガラス戸）と台
    counter(r, "u0", 0.3, 1.7, 0.42, 0.95)
    glass_cabinet(r, "u0", 0.3, 1.0, 0.3, 1.0, 2.0, "ho_sp_medcab")
    glass_cabinet(r, "u0", 1.0, 1.7, 0.3, 1.0, 2.0, "ho_sp_medcab")
    if rich:
        r.put("ho_red", "u0", (0.4, 0.9), (0.03, 0.3), (1.0, 1.22))       # 鍵のかかる毒薬の箱


def karte_shelf(r, a0, a1, levels):
    # 背表紙を並べた開放棚
    r.put(ST, "uW", (a0, a1), (0, 0.38), (0, 0.03))
    r.put(ST, "uW", (a0 - 0.03, a0), (0, 0.38), (0, 1.93))
    r.put(ST, "uW", (a1, a1 + 0.03), (0, 0.38), (0, 1.93))
    r.put(ST, "uW", (a0, a1), (0.0, 0.38), (1.9, 1.93))
    for s in levels:
        r.put(ST, "uW", (a0, a1), (0, 0.38), (s, s + 0.025))
        r.put(KARTE, "uW", (a0 + 0.03, a1 - 0.03), (0.1, 0.12), (s + 0.025, s + 0.025 + 0.32))


def station(ctx):
    rich = ctx.floor == "2F"
    n = LEVEL[ctx.floor]
    ctx.open = True
    ctx.wet = 0.1
    ctx.door_state = "open" if rich else rnd.choice(("half", "open"))
    r = R(ctx)
    f, ch, D, Dw = r.f, r.ch, r.D, r.Dw
    lo, hi = r.lo, r.hi
    station_window(ctx, r)
    station_cabinets(r, rich)
    # 勤務表（入口の隣の壁）、カレンダー、時計
    r.paste("ho_sp_roster" if n == 2 else f"ho_sp_roster_{n}", "vD", (2.85, 3.85), (1.1, 1.9))
    r.paste("ho_calendar", "vD", (5.45, 5.8), (1.35, 1.85))
    clock(r, 4.6, 2.2)
    # 北の窓の下に事務机と椅子
    desk(f, 0.6, 2.3, 0.08, 0.78)
    chair(f, 1.5, 1.35, "-v")
    if rich:
        desk(f, 3.1, 4.8, 0.08, 0.78)
        chair(f, 3.9, 1.5, "-v")
    # カルテ棚
    karte_shelf(r, 0.3, 2.9, (0.35, 0.8, 1.25, 1.7) if rich else (0.5, 1.2))
    # ナースコールの受信盤と、そこから出る電線
    r.paste("ho_sp_nursecall" if n == 2 else f"ho_sp_nursecall_{n}", "uW", (3.3, 3.85), (1.4, 1.84), 0.04)
    f.cyl("ho_baseboard", (hi - 0.02, 1.84, 3.6), (hi - 0.02, ch, 3.6), 0.01, 4)
    f.box(PO, (hi - 0.14, hi), (1.2, 1.38), (3.4, 3.7))
    # 記録台
    f.box(WD, (2.2, 3.8), (0.72, 0.755), (2.5, 3.5))
    table_legs(f, 2.2, 3.8, 2.5, 3.5, 0.72, ST, 0.04)
    chair(f, 2.8, 2.1, "+v")
    chair(f, 3.4, 3.95, "-v", fallen=True)
    paper(f, 3.3, 3.0, 40, "ho_chart")
    if not rich:
        papers(f, (1.0, hi - 0.5), (1.4, 5.0), 5)
        finish(ctx, 0, 1, 2)
        r.plate_out("station")
        return
    # 机の上: 電話、記録の紙、ナースキャップ、ペン立て
    f.box("ho_baseboard", (1.7, 2.0), (0.755, 0.8), (0.3, 0.55))
    f.cyl("ho_baseboard", (1.7, 0.8, 0.43), (1.95, 0.83, 0.43), 0.014, 4)
    paper(f, 3.4, 0.45, 12, "ho_chart")
    paper(f, 4.0, 0.4, -20, "ho_chart")
    f.cyl(PO, (0.9, 0.755, 0.45), (0.9, 0.84, 0.45), 0.09, 8)
    f.cyl(ST, (4.5, 0.755, 0.3), (4.5, 0.85, 0.3), 0.04, 6)
    f.tilted(KARTE, (2.65, 0.84, 3.0), (0.5, 0.18, 0.26), (0, 8, 0))
    paper(f, 3.5, 2.8, -10, "ho_chart")
    f.tilted(KARTE, (0.6, 0.795, 0.4), (0.3, 0.1, 0.2), (0, 15, 0))
    # 壁の掲示（緊急連絡先、当直表）
    # 冷蔵庫と病床表（東の壁）
    r.put(PO, "u0", (2.1, 2.7), (0, 0.6), (0, 1.35))
    r.put(SS, "u0", (2.15, 2.2), (0.6, 0.63), (0.8, 1.0))
    r.put(SS, "u0", (2.15, 2.2), (0.6, 0.63), (1.1, 1.3))
    r.paste("ho_sp_board", "u0", (3.4, 4.4), (0.95, 1.95), 0.025)
    # カルテワゴン: 三段の棚にカルテ立て
    w_u, w_v = 4.7, 3.1
    for y in (0.2, 0.62, 0.98):
        f.box(SS, (w_u - 0.3, w_u + 0.3), (y, y + 0.025), (w_v - 0.22, w_v + 0.22))
    for du, dv in ((-0.28, -0.2), (0.28, -0.2), (-0.28, 0.2), (0.28, 0.2)):
        f.box(SW, (w_u + du - 0.012, w_u + du + 0.012), (0, 1.0), (w_v + dv - 0.012, w_v + dv + 0.012))
    f.box(KARTE, (w_u - 0.26, w_u + 0.26), (0.645, 0.9), (w_v - 0.2, w_v - 0.17))
    f.box(KARTE, (w_u - 0.2, w_u + 0.26), (0.225, 0.4), (w_v + 0.17, w_v + 0.2))
    f.box(SW, (w_u - 0.3, w_u + 0.3), (1.0, 1.14), (w_v - 0.22, w_v - 0.2))
    # 湯沸かしの台
    counter(r, "uW", 4.3, 5.5, 0.5)
    f.cyl(SS, (hi - 0.25, 0.875, 4.6), (hi - 0.25, 1.15, 4.6), 0.08, 8)
    for v in (5.1, 5.3):
        f.cyl(PO, (hi - 0.3, 0.875, v), (hi - 0.3, 0.95, v), 0.05, 6)
    # 折りたたんだ車椅子と点滴台、投薬カート、壁にかけた白衣、床の紙とカルテ
    wheelchair(f, 5.4, 1.1, 0, folded=True)
    iv_stand(f, 5.45, 2.2)
    r.put(SW, "u0", (4.5, 5.2), (0, 0.45), (0, 0.9))
    r.put(SS, "u0", (4.48, 5.22), (0, 0.47), (0.9, 0.925))
    for y in (0.1, 0.36, 0.62):
        r.put(ST, "u0", (4.55, 5.15), (0.45, 0.47), (y, y + 0.2))
    f.tilted(SS, (r.lo + 0.2, 0.94, 4.85), (0.25, 0.025, 0.18), (0, 20, 0))
    r.paste(SHEET, "u0", (5.3, 5.62), (0.9, 1.7), 0.05)
    r.paste(SW, "u0", (5.2, 5.72), (1.72, 1.74), 0.03)
    papers(f, (1.0, hi - 0.5), (1.4, 5.0), 10)
    f.tilted(KARTE, (3.0, 0.06, 4.6), (0.4, 0.12, 0.2), (0, 40, 8))
    f.tilted(KARTE, (3.35, 0.03, 4.9), (0.4, 0.05, 0.2), (0, 70, 0))
    missing_tiles(f, (lo, hi), (0, Dw), 6, 2)
    finish(ctx, 0, 0, 4)
    r.plate_out("station")


@shell.room(name="看護婦詰所", building="WARD", floor=WARD_FLOORS)
def station_room(ctx):
    station(ctx)


# ================= 配膳室 =================
@shell.room(name="配膳室", building="WARD", floor=WARD_FLOORS)
def serve(ctx):
    if maybe_closed(ctx, 0.5):
        return
    r = R(ctx)
    f = r.f
    hi = r.hi
    rich = ctx.floor == "2F"
    # 流し台（ステンレスの天板、2 槽、蛇口）
    counter(r, "uW", 0.4, 2.7, 0.6)
    for v in (0.95, 2.05):
        r.put("ho_baseboard", "uW", (v - 0.4, v + 0.4), (0.12, 0.5), (0.8751, 0.876))
        f.cyl(SS, (hi - 0.08, 0.875, v), (hi - 0.08, 1.12, v), 0.014, 4)
        f.cyl(SS, (hi - 0.08, 1.12, v), (hi - 0.2, 1.12, v), 0.012, 4)
    glass_cabinet(r, "uW", 3.1, 4.2 if rich else 4.0, 0.4, 0.0, 1.85, "ho_sp_glasscab")
    if rich:
        # 配膳車（ステンレスの保温庫）とお盆
        f.box(SS, (2.2, 2.9), (0.1, 1.0), (4.4, 5.2))
        f.box(SW, (2.25, 2.85), (0.2, 0.9), (4.38, 4.4))
        for _ in range(5):
            f.tilted(SS, (rnd.uniform(1.2, 4.6), 0.012, rnd.uniform(1.0, 5.0)), (0.42, 0.02, 0.3), (rnd.uniform(-4, 4), rnd.uniform(0, 180), 0))
    finish(ctx, 3, 1, 1)
    r.plate_out("serve")


# ================= 汚物処理室 =================
@shell.room(name="汚物処理室", building="WARD", floor=WARD_FLOORS)
def dirty(ctx):
    if maybe_closed(ctx, 0.5):
        return
    r = R(ctx)
    f = r.f
    hi, lo = r.hi, r.lo
    ctx.wet = 0.5
    door_state(ctx)
    rich = ctx.floor == "2F"
    tile_walls(r, 0.0)
    # 汚物流し（ホッパー）: 壁に付いた大きな流しと洗浄弁
    r.put(PO, "uW", (2.3, 2.9), (0, 0.5), (0.45, 0.9))
    r.put("ho_baseboard", "uW", (2.38, 2.82), (0.06, 0.44), (0.9001, 0.901))
    r.put(PO, "uW", (2.3, 2.9), (0, 0.1), (0.9, 1.15))
    f.cyl(SS, (hi - 0.1, 1.15, 2.6), (hi - 0.1, 1.5, 2.6), 0.02, 4)
    f.cyl(SS, (hi - 0.1, 1.5, 2.6), (hi - 0.35, 1.5, 2.6), 0.02, 4)
    # 差し込み便器と尿器の棚
    r.put(SS, "u0", (1.0, 3.2), (0, 0.3), (0.7, 0.725))
    for k in range(4 if rich else 2):
        f.tilted(SS, (lo + 0.15, 0.78, 1.15 + k * 0.5), (0.3, 0.1, 0.34), (0, 0, 8))
    if rich:
        r.put(SS, "u0", (1.0, 3.2), (0, 0.3), (1.2, 1.225))
        for k in range(4):
            f.tilted(SS, (lo + 0.15, 1.27, 1.15 + k * 0.5), (0.3, 0.1, 0.34), (0, 0, -6))
        for v in (3.6, 3.9, 4.2):
            f.cyl(PO, (lo + 0.18, 0.725, v), (lo + 0.18, 0.88, v), 0.05, 6)
        # モップのバケツ、汚物缶
        f.cyl(ST, (3.5, 0, 4.9), (3.5, 0.3, 4.9), 0.17, 8)
        f.cyl(WD, (3.65, 0.3, 4.95), (3.9, 1.5, 5.1), 0.012, 4)
        f.cyl("ho_red", (hi - 0.35, 0, 4.7), (hi - 0.35, 0.7, 4.7), 0.2, 8)
        f.cyl("ho_red", (hi - 0.4, 0, 5.4), (hi - 0.4, 0.5, 5.4), 0.16, 8)
    finish(ctx, 2, 0, 1, wet=True)
    r.plate_out("dirty")


# ================= 医師室 =================
@shell.room(name="医師室", building="WARD", floor=WARD_FLOORS)
def doctor(ctx):
    if maybe_closed(ctx, 0.5):
        return
    r = R(ctx)
    f = r.f
    hi, lo = r.hi, r.lo
    rich = ctx.floor == "2F"
    desk(f, 0.7, 2.4, 0.1, 0.8)
    chair(f, 1.5, 1.4, "-v", fallen=not rich)
    if rich or rnd.random() < 0.6:
        desk(f, 3.2, 4.9, 0.1, 0.8)
        chair(f, 4.1, 1.4, "-v")
    # 書棚: 医学書の背表紙
    for k in range(3 if rich else 2):
        a0, a1 = 0.3 + k, 1.28 + k
        r.put(WD, "uW", (a0, a1), (0, 0.32), (0, 1.9))
        for y0 in (0.05, 0.55, 1.05, 1.55) if rich else (0.1, 1.0):
            r.paste(KARTE, "uW", (a0 + 0.02, a1 - 0.02), (y0, y0 + 0.35), 0.335)
    if rich:
        # 仮眠の長椅子、レントゲンの観察器
        r.put(WD, "u0", (3.2, 5.0), (0, 0.8), (0, 0.4))
        r.put("ho_sp_sofa", "u0", (3.22, 4.98), (0.0, 0.72), (0.4, 0.5))
        r.put("ho_sp_sofa", "u0", (3.22, 4.98), (0.0, 0.2), (0.5, 0.85))
        f.tilted("ho_blanket", (0.5, 0.6, 4.1), (0.5, 0.1, 0.9), (0, 0, 6))
        r.put(PO, "u0", (1.0, 1.9), (0, 0.1), (1.2, 1.7))
        r.put("ho_baseboard", "u0", (1.1, 1.6), (0.1, 0.103), (1.3, 1.65))
        r.paste("ho_calendar", "vD", (5.4, 5.75), (1.4, 1.9))
        papers(f, (1.0, hi - 1.0), (1.5, 5.0), 3)
    finish(ctx, 2, 1, 1)
    r.plate_out("doctor")


# ================= 休憩室（畳の小上がり） =================
@shell.room(name="休憩室", building="WARD", floor=WARD_FLOORS)
def rest(ctx):
    if maybe_closed(ctx, 0.35):
        return
    r = R(ctx)
    f = r.f
    lo, hi = r.lo, r.hi
    # 小上がり: 縁の木と畳
    f.box(WD, (lo, lo + 3.0), (0, 0.3), (0.0, 3.8))
    f.box("ho_sp_tatami", (lo + 0.02, lo + 2.98), (0.3, 0.33), (0.02, 3.78))
    # ちゃぶ台と座布団
    f.cyl(WD, (lo + 1.5, 0.33, 1.9), (lo + 1.5, 0.37, 1.9), 0.4, 10)
    for du, dv, a in ((0.2, -0.2, 20), (-0.55, 0.5, 60), (0.9, 0.3, 0)):
        f.tilted("ho_curtain", (lo + 1.5 + du, 0.35, 1.9 + dv), (0.45, 0.04, 0.45), (0, a, 0))
    # ロッカー（3 本）
    for k in range(3):
        u = hi - 1.5 + k * 0.5
        r.put(ST, "v0", (u, u + 0.48), (0, 0.5), (0, 1.8))
        r.put(SW, "v0", (u + 0.02, u + 0.46), (0.5, 0.515), (0.03, 1.75))
    # テレビ台とテレビ、湯沸かし
    r.put(WD, "uW", (1.0, 1.9), (0, 0.45), (0, 0.6))
    f.box(PO, (hi - 0.45, hi - 0.05), (0.6, 1.0), (1.15, 1.75))
    f.box("ho_crt", (hi - 0.455, hi - 0.45), (0.63, 0.97), (1.2, 1.7))
    counter(r, "uW", 3.4, 4.4, 0.5)
    f.cyl(SS, (hi - 0.25, 0.875, 3.8), (hi - 0.25, 1.15, 3.8), 0.08, 8)
    r.paste("ho_calendar", "vD", (5.45, 5.8), (1.4, 1.9))
    f.tilted("ho_blanket", (lo + 0.8, 0.345, 3.1), (0.7, 0.05, 1.0), (0, 20, 0))
    finish(ctx, 4, 1, 2)
    r.plate_out("rest")


# ================= ギプス（2F 整形外科） =================
@shell.room(name="ギプス", building="WARD", floor="2F")
def cast(ctx):
    ctx.open = True
    ctx.door_state = "half"
    r = R(ctx)
    f = r.f
    hi = r.hi
    # 処置台
    f.box(SW, (2.0, 2.7), (0.1, 0.62), (1.7, 3.6))
    f.box("ho_mattress", (1.95, 2.75), (0.62, 0.78), (1.65, 3.65))
    # ギプス用の大きな流し（石膏トラップ付き）
    counter(r, "vD", 0.4, 2.2, 0.6)
    r.put("ho_baseboard", "vD", (0.7, 1.9), (0.1, 0.5), (0.8751, 0.876))
    f.cyl(SS, (1.3, 0.875, r.Dw - 0.1), (1.3, 1.2, r.Dw - 0.1), 0.014, 4)
    f.cyl(SS, (1.3, 1.2, r.Dw - 0.1), (1.3, 1.2, r.Dw - 0.3), 0.014, 4)
    # 石膏の巻き包帯の棚
    rack(r, "uW", 0.5, 2.5, 0.35, top=1.8, shelves=(0.9, 1.3, 1.7), stack=SHEET, fill=0.9, stacks_h=(0.12, 0.2))
    # カッターのワゴン
    f.box(SS, (4.0, 4.5), (0.8, 0.825), (3.4, 3.9))
    f.box(SS, (4.02, 4.48), (0.2, 0.22), (3.42, 3.88))
    table_legs(f, 4.0, 4.5, 3.4, 3.9, 0.8, SW, 0.024)
    f.cyl(SS, (4.25, 0.825, 3.65), (4.25, 0.85, 3.65), 0.08, 8)
    f.box("ho_red", (4.1, 4.3), (0.85, 0.92), (3.5, 3.6))
    # 松葉杖
    for v in (0.9, 1.1, 1.3):
        f.cyl(WD, (hi - 0.27, 0.0, v), (hi - 0.07, 1.3, v), 0.014, 4)
        f.cyl(WD, (hi - 0.22, 0.0, v + 0.06), (hi - 0.08, 1.28, v + 0.06), 0.014, 4)
    # 整形外科のレントゲン観察器と、掲示
    r.put(PO, "uW", (5.0, 5.6), (0, 0.1), (1.2, 1.7))
    r.put("ho_baseboard", "uW", (5.05, 5.55), (0.1, 0.103), (1.25, 1.65))
    r.paste("ho_sp_notice_cast", "u0", (2.0, 2.5), (1.3, 1.9))
    for _ in range(4):
        s = rnd.uniform(0.05, 0.15)
        f.tilted(PO, (rnd.uniform(1.0, 3.0), s * 0.3, rnd.uniform(0.6, 3.4)), (s, s * 0.6, s * 0.8), (rnd.uniform(-20, 20), rnd.uniform(0, 180), 0))
    finish(ctx, 3, 2, 1)
    r.plate_out("cast")


# ================= 談話室（3F/5F/6F 南、階段の向かい）、面会室（5F） =================
def sofa(r, side, a0, a1, d=0.8):
    # ビニールレザーの長椅子。座面、背もたれ、肘掛け
    r.put("ho_sp_sofa", side, (a0, a1), (0, d), (0.08, 0.42))
    r.put("ho_sp_sofa", side, (a0, a1), (0, 0.2), (0.42, 0.85))
    for a in (a0, a1 - 0.14):
        r.put("ho_sp_sofa", side, (a, a + 0.14), (0.2, d), (0.42, 0.62))
    r.put("ho_baseboard", side, (a0 + 0.05, a1 - 0.05), (0.03, d - 0.05), (0, 0.08))


def plant(f, u, v):
    # 枯れた鉢植え
    f.cyl("ho_radiator", (u, 0, v), (u, 0.4, v), 0.18, 8)
    for a in (0.0, 2.1, 4.2):
        f.cyl(WD, (u, 0.4, v), (u + 0.25 * math.cos(a), 1.2, v + 0.25 * math.sin(a)), 0.012, 4)
    for _ in range(4):
        f.tilted("ho_leaves", (u + rnd.uniform(-0.3, 0.3), rnd.uniform(1.0, 1.25), v + rnd.uniform(-0.3, 0.3)), (0.18, 0.01, 0.12), (rnd.uniform(-50, 50), rnd.uniform(0, 180), 0))
    leaves(f, (u - 0.35, u + 0.35), (v - 0.35, v + 0.35), 3)


@shell.room(name="談話室", building="WARD", floor=WARD_FLOORS)
def lounge(ctx):
    ctx.open = True
    ctx.window_curtains = rnd.random() < 0.6
    ctx.wet = 0.1
    ctx.door_state = "open"
    r = R(ctx)
    f, Dw = r.f, r.Dw
    lo, hi = r.lo, r.hi
    n = r.n
    # 自動販売機と公衆電話は入口の壁に
    r.put(SW, "vD", (4.7, 5.48), (0, 0.7), (0, 1.8))
    r.paste(SW, "vD", (4.72, 5.46), (0.05, 1.75), 0.72)
    lib.solids[-1]["panel"] = {"side": f.side("-v"), "material": "ho_sp_vending"}
    r.paste("ho_sp_phone", "vD", (2.65, 2.9), (1.1, 1.55), 0.12)
    r.put(SW, "vD", (2.6, 2.95), (0, 0.13), (1.55, 1.58))
    # 長椅子、低い机、灰皿
    sofa(r, "u0", 0.8, 2.6)
    f.box(WD, (lo + 1.35, lo + 1.95), (0.38, 0.42), (0.9, 2.5))
    f.box(ST, (lo + 1.38, lo + 1.42), (0, 0.38), (0.95, 2.45))
    f.box(ST, (lo + 1.88, lo + 1.92), (0, 0.38), (0.95, 2.45))
    f.cyl(SS, (hi - 0.4, 0, 3.2), (hi - 0.4, 0.7, 3.2), 0.012, 4)
    f.cyl(SS, (hi - 0.4, 0.7, 3.2), (hi - 0.4, 0.76, 3.2), 0.09, 8)
    # テレビ台とブラウン管
    r.put(WD, "uW", (1.2, 2.2), (0, 0.5), (0, 0.8))
    f.box(PO, (hi - 0.5, hi - 0.06), (0.8, 1.3), (1.25, 2.15))
    f.box("ho_crt", (hi - 0.505, hi - 0.5), (0.83, 1.27), (1.3, 2.1))
    if n == 3:
        # 小児病棟: 低い机と小さな椅子、絵本
        f.box(WD, (lo + 1.2, lo + 2.1), (0.45, 0.48), (3.4, 4.6))
        f.box(ST, (lo + 1.25, lo + 1.29), (0, 0.45), (3.45, 4.55))
        f.box(ST, (lo + 2.01, lo + 2.05), (0, 0.45), (3.45, 4.55))
        for v in (3.7, 4.3):
            f.box(WD, (lo + 0.6, lo + 0.95), (0.25, 0.28), (v - 0.17, v + 0.17))
            f.box(ST, (lo + 0.62, lo + 0.93), (0, 0.25), (v - 0.015, v + 0.015))
        for _ in range(3):
            f.tilted("ho_calendar", (rnd.uniform(1.8, 3.4), 0.01, rnd.uniform(3.0, 5.2)), (0.22, 0.01, 0.28), (0, rnd.uniform(0, 180), 0))
    else:
        sofa(r, "u0", 3.0, 4.6)
        plant(f, hi - 0.5, 5.2)
    papers(f, (lo + 0.6, hi - 0.4), (1.0, Dw - 1.5), 4)
    r.paste("ho_calendar", "vD", (3.6, 3.95), (1.4, 1.9))
    finish(ctx, 0, 2, 2)
    r.plate_out("lounge")


@shell.room(name="面会室", building="WARD", floor="5F")
def visit(ctx):
    ctx.open = True
    ctx.door_state = "open"
    r = R(ctx)
    f, Dw = r.f, r.Dw
    lo, hi = r.lo, r.hi
    for cu, cv in ((1.9, 2.0), (1.9, 4.2)):
        f.box(WD, (cu - 0.45, cu + 0.45), (0.7, 0.735), (cv - 0.45, cv + 0.45))
        table_legs(f, cu - 0.45, cu + 0.45, cv - 0.45, cv + 0.45, 0.7, ST, 0.04)
        chair(f, cu, cv - 0.7, "+v")
        chair(f, cu, cv + 0.7, "-v", fallen=(cv > 3))
    # 長椅子、面会の掲示
    r.put(WD, "uW", (1.0, 3.2), (0, 0.4), (0, 0.42))
    r.put("ho_sp_sofa", "uW", (1.0, 3.2), (0, 0.4), (0.42, 0.48))
    r.paste("ho_sp_notice_visit", "v0", (1.4, 1.95), (1.2, 1.84))
    r.paste("ho_calendar", "vD", (2.4, 2.75), (1.4, 1.9))
    papers(f, (lo + 0.5, hi - 0.5), (1.0, Dw - 1.5), 5)
    finish(ctx, 0, 2, 2)
    r.plate_out("visit")


# ================= 2F 南: 回復室、手術部前室、器材庫、麻酔科 =================
@shell.room(name="回復室", building="WARD", floor="2F")
def recovery(ctx):
    ctx.open = True
    ctx.door_state = "half"
    r = R(ctx)
    f = r.f
    hi = r.hi
    bed(f, 1.5, 1.35, "-v", mattress=True, raised=30, pillow=True, blanket=1, name=False)
    iv_stand(f, 2.6, 1.0)
    # 壁の酸素と吸引の配管、流量計
    f.box(PO, (1.36, 1.64), (1.3, 1.5), (0.0, 0.05))
    f.cyl(SS, (1.44, 1.3, 0.05), (1.44, 1.0, 0.05), 0.012, 4)
    f.cyl(SW, (1.55, 1.3, 0.05), (1.55, 1.05, 0.05), 0.012, 4)
    # 心電図モニターのワゴン
    f.box(SW, (4.8, 5.3), (0.85, 1.0), (2.6, 3.1))
    f.box("ho_crt", (4.85, 5.25), (1.0, 1.3), (2.6, 3.0))
    table_legs(f, 4.8, 5.3, 2.6, 3.1, 0.85, SW, 0.024)
    r.paste("ho_clock", "vD", (1.7, 2.0), (2.15, 2.45), 0.04)
    finish(ctx, 3, 2, 1)
    r.plate_out("recov")


@shell.room(name="手術部前室", building="WARD", floor="2F")
def or_front(ctx):
    ctx.open = True
    ctx.door_state = "open"
    r = R(ctx)
    f, Dw = r.f, r.Dw
    hi = r.hi
    # 手術部への両開きの扉（壁に面一、ガラス窓）。西の戸は開いたまま。上に「手術中」の表示灯
    u0, u1 = 3.3, 5.7
    m = (u0 + u1) / 2
    a, b = m + 0.01, u1
    f.box(ST, (a, b), (0.0, 2.1), (0.0, 0.05))
    f.box("ho_glass", (a + 0.3, b - 0.3), (1.2, 1.7), (0.05, 0.055))
    f.box(SS, (a, b), (0.0, 0.3), (0.05, 0.06))
    w = b - a
    f.box(ST, (u0 - 0.05, u0), (0.0, 2.1), (0.0, w))
    f.box("ho_glass", (u0, u0 + 0.005), (1.2, 1.7), (0.3, w - 0.3))
    f.box(SS, (u0, u0 + 0.01), (0.0, 0.3), (0.0, w))
    f.box("ho_sp_orlamp", (u0 + 0.9, u1 - 0.9), (2.2, 2.45), (0.0, 0.03))
    r.paste("ho_sp_notice_or", "v0", (1.0, 1.75), (1.25, 1.75))
    # ストレッチャー
    for cu, cv in ((1.9, 3.2), (4.4, 4.4)):
        f.box(SW, (cu - 0.3, cu + 0.3), (0.5, 0.56), (cv - 0.95, cv + 0.95))
        f.box("ho_mattress", (cu - 0.28, cu + 0.28), (0.56, 0.66), (cv - 0.93, cv + 0.93))
        for du, dv in ((-0.27, -0.9), (0.27, -0.9), (-0.27, 0.9), (0.27, 0.9)):
            f.box(SW, (cu + du - 0.015, cu + du + 0.015), (0.08, 0.5), (cv + dv - 0.015, cv + dv + 0.015))
    f.tilted(SHEET, (1.9, 0.67, 3.0), (0.5, 0.03, 1.2), (0, 6, 0))
    # 手術着とサンダルの棚、洗面
    rack(r, "uW", 0.4, 2.4, 0.4, top=1.9, shelves=(0.2, 0.8, 1.4), stack=SHEET, fill=0.5)
    finish(ctx, 2, 1, 0)
    r.plate_out("pre")


@shell.room(name="器材庫", building="WARD", floor="2F")
def store(ctx):
    ctx.open = True
    ctx.door_state = "open"
    r = R(ctx)
    f = r.f
    rack(r, "u0", 0.4, 2.6, 0.5, shelves=(0.15, 0.7, 1.25, 1.8), stack=SS, fill=0.7, stacks_h=(0.1, 0.22))
    # 滅菌ドラム、木箱
    for u, v in ((2.5, 4.2), (2.85, 4.4), (3.2, 4.25)):
        f.cyl(SS, (u, 0, v), (u, 0.3, v), 0.12, 8)
    for u, v, s in ((4.5, 4.6, 0.5), (4.4, 3.4, 0.45)):
        f.box(WD, (u - s / 2, u + s / 2), (0, s * 0.8), (v - s / 2, v + s / 2))
    for u, v in ((4.0, 1.5), (4.35, 1.7)):
        f.cyl(SS, (u, 0, v), (u, 0.3, v), 0.12, 8)
    finish(ctx, 2, 1, 1)
    r.plate_out("store")


@shell.room(name="麻酔科", building="WARD", floor="2F")
def anesthesia(ctx):
    ctx.open = True
    ctx.door_state = "half"
    r = R(ctx)
    f = r.f
    hi = r.hi
    # 麻酔器: 台車の箱、ガスボンベ（酸素は黒、笑気は青灰）、モニター、蛇管のバッグ
    cu, cv = 3.0, 2.0
    f.box(ST, (cu - 0.3, cu + 0.3), (0.12, 1.1), (cv - 0.3, cv + 0.3))
    f.box(ST, (cu - 0.34, cu + 0.34), (1.1, 1.14), (cv - 0.34, cv + 0.34))
    f.box("ho_crt", (cu - 0.2, cu + 0.2), (1.14, 1.5), (cv - 0.05, cv + 0.05))
    f.box(SS, (cu - 0.25, cu + 0.25), (0.7, 0.75), (cv - 0.34, cv - 0.3))
    f.box(SW, (cu - 0.26, cu + 0.26), (0.0, 0.12), (cv - 0.26, cv + 0.26))
    f.cyl("ho_baseboard", (cu - 0.18, 0.12, cv + 0.42), (cu - 0.18, 0.95, cv + 0.42), 0.07, 8)
    f.cyl(ST, (cu + 0.1, 0.12, cv + 0.42), (cu + 0.1, 0.95, cv + 0.42), 0.07, 8)
    f.cyl(PO, (cu + 0.38, 0.85, cv - 0.1), (cu + 0.38, 1.05, cv - 0.1), 0.1, 8)
    # 机と書棚、点滴台
    desk(f, 0.7, 2.3, 4.6, 5.3)
    chair(f, 1.5, 4.1, "+v")
    for k in range(2):
        r.put(WD, "u0", (0.4 + k, 1.38 + k), (0, 0.32), (0, 1.9))
        for y0 in (0.05, 0.55, 1.05, 1.55):
            r.paste(KARTE, "u0", (0.42 + k, 1.36 + k), (y0, y0 + 0.35), 0.335)
    iv_stand(f, 4.5, 3.2)
    r.paste("ho_calendar", "vD", (3.2, 3.55), (1.4, 1.9))
    finish(ctx, 3, 1, 1)
    r.plate_out("anes")
