# 病室。部屋の座標: u は入口の壁に沿う（0〜W、両端は間仕切りの芯）、v は窓（0、外壁の内面）から入口の壁の芯（D）へ
# 2F の 202 号室は、最初に試作した部屋をそのまま移したもの。ほかの病室の作り込みの見本
from .. import shell
from ..lib import (PART, rnd, bed, cabinet, overbed_table, stool, iv_stand, wheelchair, rail, curl, paper, papers,
                   missing_tiles, dust, sink, curtain, curtain_bunch, sign)


def piping(ctx, beds_v):
    # 酸素と吸引の後付けの露出配管、ナースコールの子機（ベッドの頭の上）
    f, W, D = ctx.f, ctx.W, ctx.D
    for u, s in ((PART, 1), (W - PART, -1)):
        f.cyl("ho_steel_sash", (u + s * 0.04, 1.55, 0.4), (u + s * 0.04, 1.55, D - 0.4), 0.014, 5)
        f.cyl("ho_steel_sash", (u + s * 0.07, 1.6, 0.4), (u + s * 0.07, 1.6, D - 0.4), 0.01, 5)
        for v in beds_v:
            f.box("ho_porcelain", sorted((u, u + s * 0.06)), (1.3, 1.45), (v - 0.12, v + 0.12))
            f.box("ho_steel_white", sorted((u, u + s * 0.03)), (1.15, 1.25), (v + 0.2, v + 0.28))
            if rnd.random() < 0.5:
                # ナースコールのコードが垂れる
                f.cyl("ho_baseboard", (u + s * 0.03, 1.15, v + 0.24), (u + s * 0.25, 0.55, v + 0.3), 0.005, 4)


def peeling(ctx, n):
    f, W, D = ctx.f, ctx.W, ctx.D
    for _ in range(n):
        if rnd.random() < 0.5:
            curl(f, W - PART, rnd.uniform(1.6, 2.4), rnd.uniform(1.0, D - 1.0), "u", -1)
        else:
            curl(f, PART, rnd.uniform(1.6, 2.4), rnd.uniform(1.0, D - 1.0), "u", 1)


def common(ctx):
    ctx.open = True
    ctx.window_curtains = rnd.random() < 0.5
    ctx.radiators = True


def locked(ctx):
    # 2 階より上の病室は、半分ほど鍵がかかって入れない
    if ctx.floor != "2F" and rnd.random() < 0.5:
        ctx.open = False
        return True
    return False


# ---- 一般の多床室（4 床、6 床、重症の 2 床） ----
@shell.room(kind="ward", when=lambda c: c.beds and c.beds >= 2)
def ward(ctx):
    if locked(ctx):
        return
    common(ctx)
    f, W, D = ctx.f, ctx.W, ctx.D
    n = ctx.beds
    per_side = (n + 1) // 2
    vs = {1: (D * 0.45,), 2: (1.5, 4.4), 3: (1.05, 3.0, 4.95)}[min(per_side, 3)]
    ctx.wet = rnd.choice((0.04, 0.08, 0.15))
    if rnd.random() < 0.25:
        u0 = rnd.choice((1.0, W - 2.9))
        ctx.hole = (u0, u0 + 1.82, 2.0, 3.8)
    for v in vs:
        rail(f, ctx.ch, PART, 2.0, (v - 0.55, v + 0.55))
        rail(f, ctx.ch, W - PART, W - 2.0, (v - 0.55, v + 0.55))
    beds = []
    for side, (cu, head, s) in enumerate(((PART + 1.02, "-u", 1), (W - PART - 1.02, "+u", -1))):
        for v in vs[: n - side * per_side if side else per_side]:
            # 運び出された寝台もある
            if rnd.random() < (0.3 if ctx.floor == "2F" else 0.55):
                missing_tiles(f, (cu - 0.8, cu + 0.8), (v - 0.4, v + 0.4), 1, 0)
                continue
            beds.append(v)
            bed(f, cu, v, head, mattress=rnd.random() < 0.55, raised=rnd.choice((0, 0, 0, 30, 45)), skew=rnd.uniform(-6, 6),
                pillow=rnd.random() < 0.3, blanket=rnd.choice((None, None, 1, -1)), name=rnd.random() < 0.6)
            if rnd.random() < 0.6:
                cabinet(f, PART + 0.24 if s > 0 else W - PART - 0.24, v + 0.97, "+u" if s > 0 else "-u", tv=rnd.random() < 0.4,
                        open_door=rnd.random() < 0.3)
            if rnd.random() < 0.5:
                curtain_bunch(f, ctx.ch - 0.03, "v", 2.0 if s > 0 else W - 2.0, v - 0.55, rnd.uniform(1.2, 2.0))
            elif rnd.random() < 0.5:
                curtain(f, ctx.ch - 0.03, "v", 2.0 if s > 0 else W - 2.0, (v - 0.55, v + 0.1), rnd.uniform(1.4, 2.0), 0.16, 0.9, angle=30)
    piping(ctx, sorted(set(beds)))
    sink(f, W / 2 + (0.6 if ctx.door and ctx.door[0] < W / 2 else -0.6), D - PART, -1)
    # 通路のもの
    for _ in range(rnd.randint(0, 2)):
        rnd.choice((lambda: stool(f, rnd.uniform(2.3, W - 2.3), rnd.uniform(1, D - 1.5), fallen=rnd.random() < 0.5),
                    lambda: iv_stand(f, rnd.uniform(2.3, W - 2.3), rnd.uniform(1, D - 1.5)),
                    lambda: overbed_table(f, rnd.uniform(2.4, W - 2.4), rnd.uniform(1, D - 1.5), rnd.uniform(0, 180), fallen=rnd.random() < 0.4)))()
    if rnd.random() < 0.15:
        wheelchair(f, W / 2, rnd.uniform(1.5, D - 2), rnd.uniform(0, 360), folded=True)
    papers(f, (2.2, W - 2.2), (0.8, D - 1.0), rnd.randint(2, 8))
    missing_tiles(f, (PART, W - PART), (0, D - PART), rnd.randint(2, 6), 1)
    peeling(ctx, rnd.randint(2, 6))
    dust(f, (PART, W - PART), (0.2, D - 0.4))


# ---- 個室、特別室（1 床） ----
@shell.room(kind="ward", beds=1)
def private(ctx):
    common(ctx)
    f, W, D = ctx.f, ctx.W, ctx.D
    v = D * 0.42
    bed(f, PART + 1.02, v, "-u", mattress=True, raised=rnd.choice((0, 35)), skew=rnd.uniform(-4, 4), pillow=True,
        blanket=rnd.choice((1, -1)))
    cabinet(f, PART + 0.24, v + 0.97, "+u", tv=True, open_door=rnd.random() < 0.5)
    rail(f, ctx.ch, PART, 2.0, (v - 0.55, v + 0.55))
    piping(ctx, (v,))
    overbed_table(f, 2.3, v, 90)
    stool(f, 2.6, v + 1.2)
    sink(f, W - 0.9, D - PART, -1)
    # 応接の長椅子（特別室）
    if "特別" in ctx.name:
        f.box("ho_wood", (W - PART - 0.65, W - PART - 0.05), (0, 0.38), (1.0, 2.8))
        f.box("ho_mattress", (W - PART - 0.62, W - PART - 0.08), (0.38, 0.5), (1.05, 2.75))
        f.box("ho_mattress", (W - PART - 0.2, W - PART - 0.06), (0.5, 0.85), (1.05, 2.75))
        f.box("ho_wood", (W - 1.6, W - 1.0), (0, 0.42), (1.4, 2.4))
    papers(f, (1.5, W - 1.5), (0.8, D - 1.0), rnd.randint(2, 5))
    missing_tiles(f, (PART, W - PART), (0, D - PART), rnd.randint(1, 4), 1)
    peeling(ctx, rnd.randint(2, 5))
    dust(f, (PART, W - PART), (0.2, D - 0.4))


# ---- 202 号室: いちばん作り込む部屋（試作と同じ） ----
@shell.room(number=202, maps=("low",))
def room_202(ctx):
    common(ctx)
    f, W, D, ch = ctx.f, ctx.W, ctx.D, ctx.ch
    ctx.wet = 0.18
    ctx.hole = (3.1 - 0.0, 4.92, 2.53, 4.35)
    ctx.fixtures = False
    from ..lib import fixture
    for cu, cv, fallen in ((1.6, 1.7, False), (4.4, 1.7, False), (1.6, 4.4, False), (4.4, 4.4, True)):
        fixture(f, cu, cv, ch, fallen=fallen)
    for cv in (1.05, 3.0, 4.95):
        rail(f, ch, PART, 2.05, (cv - 0.55, cv + 0.55))
        if cv != 3.0:
            rail(f, ch, W - PART, W - 2.05, (cv - 0.55, cv + 0.55))
    # 西 3 台、東 3 台。西の入口側の 1 台は運び出された
    bed(f, 1.08, 1.05, "-u", True, raised=35, pillow=True, blanket=1)
    bed(f, 1.08, 3.0, "-u")
    bed(f, 4.92, 1.05, "+u", skew=-4, name=False)
    bed(f, 4.92, 3.0, "+u", True, skew=6)           # 天井板が落ちたベッド
    bed(f, 4.92, 4.95, "+u", missing_foot=True)
    f.tilted("ho_mattress", (0.4, 0.95, 4.95), (0.12, 1.9, 0.82), (0, 0, -14))
    # 床頭台
    cabinet(f, 0.32, 2.02, "+u", tv=True)
    cabinet(f, 0.32, 3.97, "+u", open_door=True)
    cabinet(f, 5.68, 2.02, "-u", tv=True)
    cabinet(f, 5.68, 3.97, "-u")
    cabinet(f, 0.32, 0.48, "+u")
    # 膿盆と吸い飲み、尿器
    f.tilted("ho_stainless", (5.68, 0.83, 3.9), (0.25, 0.03, 0.12), (0, 30, 0))
    f.cyl("ho_porcelain", (0.36, 0.81, 0.42), (0.36, 0.9, 0.42), 0.04, 8)
    f.cyl("ho_porcelain", (3.9, 0.08, 5.1), (4.15, 0.08, 5.25), 0.07, 8)
    f.tilted("ho_stainless", (2.25, 0.03, 3.4), (0.35, 0.06, 0.28), (0, 20, 0))
    overbed_table(f, 2.35, 1.4, -90)
    overbed_table(f, 3.7, 5.3, 20, fallen=True)
    stool(f, 2.6, 2.4)
    stool(f, 3.3, 5.6, fallen=True)
    iv_stand(f, 2.35, 0.55)
    iv_stand(f, 3.6, 1.7, fallen_to=(2.3, 2.8))
    piping(ctx, (1.05, 3.0, 4.95))
    # 東の壁の上の、後付けのエアコンと冷媒管
    f.box("ho_porcelain", (W - PART - 0.22, W - PART), (ch - 0.42, ch - 0.12), (2.8, 3.65))
    f.box("ho_baseboard", (W - PART - 0.2, W - PART - 0.02), (ch - 0.41, ch - 0.39), (2.85, 3.6))
    f.box("ho_porcelain", (W - PART - 0.06, W - PART), (ch - 0.4, ch - 0.02), (2.68, 2.76))
    sink(f, 3.4, D - PART, -1)
    # 入口の上の掛け時計（止まっている）と、壁のカレンダー
    f.box("ho_clock", (2.6, 2.9), (2.15, 2.45), (D - PART - 0.04, D - PART))
    f.box("ho_calendar", (4.3, 4.7), (1.35, 1.85), (D - PART - 0.003, D - PART))
    # 入口の引き戸は半分開き、下のレールから外れて傾く
    ctx.door_state = "off"
    # 廊下の名札差し
    f.box("ho_nameplate", (ctx.door[0] - 0.42, ctx.door[0] - 0.12), (1.35, 1.75), (D + PART, D + PART + 0.012))
    # カーテン: 束ねたまま残るもの、半分ちぎれたもの、床に落ちたもの
    curtain_bunch(f, ch - 0.03, "v", 2.05, 0.43, 2.0)
    curtain_bunch(f, ch - 0.03, "v", 2.05, 3.62, 1.6)
    curtain_bunch(f, ch - 0.03, "v", W - 2.23, 0.43, 1.4)
    curtain_bunch(f, ch - 0.03, "v", W - 2.23, 5.57, 1.1)
    curtain(f, ch - 0.03, "v", 2.05, (1.66, 2.3), 2.0, 0.16, 0.9, angle=30)
    f.tilted("ho_curtain", (2.9, 0.01, 4.4), (1.0, 0.015, 0.6), (0, 32, 0))
    f.tilted("ho_curtain", (2.7, 0.03, 4.7), (0.5, 0.02, 0.4), (0, 70, 5))
    # カルテの紙が崩れて散る
    papers(f, (2.3, 3.6), (0.8, 5.8), 14)
    paper(f, 0.6, 1.8, 30, lift=0.55)
    for _ in range(8):
        curl(f, W - PART, rnd.uniform(1.6, 2.4), rnd.uniform(0.8, 5.4), "u", -1)
    for _ in range(5):
        curl(f, PART, rnd.uniform(1.8, 2.5), rnd.uniform(2.3, 4.8), "u", 1)
    missing_tiles(f, (PART, W - PART), (0, D - PART), 10, 3)
    dust(f, (PART, W - PART), (0.2, D - 0.4))
