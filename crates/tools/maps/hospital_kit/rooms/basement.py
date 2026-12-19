# 病棟と中央診療棟の地下 1 階（地図 b1）。光は空堀の高窓だけ
# 部屋の座標は shell.Ctx のとおり。南列は u が +x、v が +z。北列は u が -x、v が -z（v = 0 が外壁側）
import math

from .. import shell, outside, layout as L
from ..lib import (PART, TILE, rnd, solids, area, box, cylinder, stairs as stairs_solid, Frame, WORLD, paper, papers,
                   missing_tiles, dust, curl, sink, stool, leaves, sign)

# 中央診療棟の西の外壁にも、空堀（採光井戸）に面した高窓をあける
shell.DRY.append(("CEN", "x0", -16.0, 0.0))

FLOOR = L.LEVELS["B1F"]         # -4.0
PIT_W = 3.0     # 南の空堀の幅（もとは 1.2）。高窓に日が差すように広げる
PIT_N = 5.0     # 北の空堀の幅。日が当たらない側なので、空が見えるようにもっと広げる


# ================= 外まわり =================
def drop_in(x, z, materials, ymin):
    # 空堀の部品（床板、擁壁、手すり、落ち葉、がれき）を消す。x, z は (下限, 上限)
    for s in list(solids):
        if s["material"] not in materials:
            continue
        if s["type"] == "box":
            lo, hi = s["min"], s["max"]
        else:
            r = s["radius"]
            lo = [min(a, b) - r for a, b in zip(s["from"], s["to"])]
            hi = [max(a, b) + r for a, b in zip(s["from"], s["to"])]
        if lo[0] >= x[0] and hi[0] <= x[1] and lo[2] >= z[0] and hi[2] <= z[1] and lo[1] >= ymin:
            solids.remove(s)


def cut_ground(rect):
    # 地面の板を rect の所だけあける
    x0, z0, x1, z1 = rect
    for s in [s for s in solids if s["type"] == "box" and s["material"] == "ho_ground" and s["min"][1] == -4.2 and s["max"][1] == -TILE]:
        r = (s["min"][0], s["min"][2], s["max"][0], s["max"][2])
        if r[0] < x1 and r[2] > x0 and r[1] < z1 and r[3] > z0:
            solids.remove(s)
            for a0, b0, a1, b1 in shell.subtract(r, [rect]):
                box("ho_ground", (a0, a1), (-4.2, -TILE), (b0, b1))


def dry_pit(x0, z0, x1, z1, gaps=(), walls=(True, True), far_x=None):
    # 広げた空堀。walls は (西の端, 東の端) の壁の有無、far_x は建物から遠い側の擁壁の x の範囲、gaps は手すりの出口
    t = 0.2
    pit = outside.PIT_FLOOR
    south = z1 <= 0
    far = (z0 - t, z0) if south else (z1, z1 + t)
    cut_ground((x0 - t, (z0 - t) if south else z0, x1 + t, z1 if south else z1 + t))
    box("ho_slab", (x0, x1), (pit - 0.3, pit), (z0, z1))
    box("ho_slab", far_x or (x0 - t, x1 + t), (pit - 0.3, -TILE), far)
    if walls[0]:
        box("ho_slab", (x0 - t, x0), (pit - 0.3, -TILE), (z0, z1))
    if walls[1]:
        box("ho_slab", (x1, x1 + t), (pit - 0.3, -TILE), (z0, z1))
    # 縁の手すり（鉄パイプ）。gap は出口の (x0, x1)
    ze = far[0] - 0.1 if south else far[1] + 0.1
    n = max(1, int((x1 - x0) / 2.0))
    xs = [x0 + (x1 - x0) * k / n for k in range(n + 1)]
    segs = [(x0, x1)]
    for g in gaps:
        xs = [x for x in xs if not g[0] - 0.3 < x < g[1] + 0.3]
        segs = [q for a, b in segs for q in (((a, min(b, g[0])), (max(a, g[1]), b)) if a < g[1] and b > g[0] else ((a, b),)) if q[1] - q[0] > 1e-6]
    for x in xs:
        cylinder("ho_steel_sash", [x, -TILE, ze], [x, 1.1, ze], 0.024, 6)
    for a, b in segs:
        cylinder("ho_steel_sash", [a, 1.1, ze], [b, 1.1, ze], 0.024, 6)
        cylinder("ho_steel_sash", [a, 0.6, ze], [b, 0.6, ze], 0.018, 6)
    # 向かいの擁壁の内の面は白いモルタル。窓に光を返す
    fx = far_x or (x0 - t, x1 + t)
    fx = (max(fx[0], x0), min(fx[1], x1))
    if south:
        box("ho_b1_pitwall", fx, (pit, -0.02), (z0, z0 + 0.012))
    else:
        box("ho_b1_pitwall", fx, (pit, -0.02), (z1 - 0.012, z1))
    area("空堀", (x0, x1), (pit, 0), (z0, z1))
    leaves(Frame(0, 0, pit), (x0 + 0.2, x1 - 0.2), (z0 + 0.1, z1 - 0.1), int((x1 - x0) * 0.6))
    for k in range(int((x1 - x0) / 7)):
        x = x0 + 2 + 7 * k + rnd.uniform(0, 3)
        box("ho_debris", (x, x + rnd.uniform(0.4, 1.2)), (pit, pit + rnd.uniform(0.05, 0.2)), (z0 + 0.1, z1 - 0.1))


def hearse_stairs(name, door, direction, z0, z1):
    # 北の空堀に、霊安室（-4.0）の外の戸から地上へ上がる階段。door は戸の (x0, x1)。direction は上がる向き（+1 で東）
    run, n = 0.27, 22
    length = run * n
    y0 = FLOOR
    if direction > 0:
        st = (door[1], door[1] + length)
        land = (st[1], st[1] + 2.4)
        span = (door[0] - 0.6, land[1])
    else:
        st = (door[0] - length, door[0])
        land = (st[0] - 2.4, st[0])
        span = (land[0], door[1] + 0.6)
    for s in [s for s in solids if is_box(s, "ho_slab") and s["min"][1] == -3.0 and s["max"][1] == -2.7
              and s["min"][2] == z0 and s["max"][2] == z1 and s["min"][0] < span[0] and s["max"][0] > span[1]]:
        solids.remove(s)
        box(s["material"], (s["min"][0], span[0]), (-3.0, -2.7), (z0, z1))
        box(s["material"], (span[1], s["max"][0]), (-3.0, -2.7), (z0, z1))
    lo, hi = (span[0], st[0]) if direction > 0 else (st[1], span[1])
    box("ho_slab", (lo, hi), (y0 - 0.2, y0 - TILE), (z0, z1))
    # 踊り場の奥の壁
    box("ho_slab", (span[0], span[0] + 0.25) if direction > 0 else (span[1] - 0.25, span[1]), (y0 - 0.2, -2.7), (z0, z1))
    stairs_solid("ho_slab", st, (y0, 0.0), (z0, z1), "+x" if direction > 0 else "-x", n)
    box("ho_slab", land, (y0 - 0.2, -TILE), (z0, z1))
    # 階段にかかる落ち葉とがれきは消す
    for s in [s for s in solids if s["material"] in ("ho_debris", "ho_leaves") and s["type"] == "box" and s["min"][1] < -2.0
              and s["min"][0] < span[1] and s["max"][0] > span[0] and s["min"][2] >= z0 - 0.01 and s["max"][2] <= z1 + 0.01]:
        solids.remove(s)
    area(name, span, (y0, 0.0), (z0, z1))
    return span, st, land


def is_box(s, material=None):
    return s["type"] == "box" and (material is None or s["material"] == material)


def light_well():
    # 中央診療棟の西の空堀。中央材料室と滅菌室の高窓に面して、食品庫の前の空堀から南へ延びる
    x0, x1, z0, z1 = 51.0, 54.0, -16.2, -PIT_W
    pit = outside.PIT_FLOOR
    t = 0.2
    cut_ground((x0 - t, z0 - t, x1, z1))
    box("ho_slab", (x0, x1), (pit - 0.3, pit), (z0, z1))
    box("ho_slab", (x0 - t, x0), (pit - 0.3, -TILE), (z0 - t, z1))
    box("ho_slab", (x0 - t, x1), (pit - 0.3, -TILE), (z0 - t, z0))
    ex = x0 - t - 0.1
    n = int((z1 - z0) / 2.0)
    for k in range(n + 1):
        z = z0 + (z1 - z0) * k / n
        cylinder("ho_steel_sash", [ex, -TILE, z], [ex, 1.1, z], 0.024, 6)
    cylinder("ho_steel_sash", [ex, 1.1, z0], [ex, 1.1, z1], 0.024, 6)
    cylinder("ho_steel_sash", [ex, 0.6, z0], [ex, 0.6, z1], 0.018, 6)
    area("中材の空堀", (x0, x1), (pit, 0), (z0, z1))
    leaves(Frame(0, 0, pit), (x0 + 0.2, x1 - 0.2), (z0 + 0.1, z1 - 0.1), 6)


@outside.extra("b1")
def b1_outside(name):
    t = 0.2
    # もとの空堀（幅 1.2）を消して、広げて作り直す
    areas_keep = [a for a in __import__("hospital_kit.lib", fromlist=["areas"]).areas if a["name"] != "空堀"]
    from .. import lib
    lib.areas[:] = areas_keep
    for (x0, z0, x1, z1) in outside.PITS:
        south = z1 <= 0
        drop_in((x0 - t - 0.01, x1 + t + 0.01), (z0 - t - 0.01, z1 + 0.01) if south else (z0 - 0.01, z1 + t + 0.01),
                {"ho_slab", "ho_steel_sash", "ho_leaves", "ho_debris"}, -3.01)
    # 西の空堀: 北は霊安室の戸の階段で出られる。南の 2 つ目は、西へ中材の空堀がつながる
    dry_pit(0.0, 16.0, 78.0, 16.0 + PIT_N, gaps=((22.14, 24.54), (59.46, 61.86)))
    dry_pit(0.0, -PIT_W, 36.0, 0.0)
    dry_pit(42.0, -PIT_W, 54.0, 0.0, walls=(True, False), far_x=(42.0 - t, 51.0))
    light_well()
    z0, z1 = 16.0, 16.0 + PIT_N
    hearse_stairs("霊柩車の階段", (13.8, 16.2), +1, z0, z1)
    hearse_stairs("食品搬入の階段", (67.8, 70.2), -1, z0, z1)
    corridor_extras()
    pit_signs(z0, z1)
    pit_extras(z0, z1)


def corridor_extras():
    # 地下廊下（z 6.6〜9.4）の天井の配管と、行き先の札
    y = FLOOR + 2.6
    for z, yy, r, mat in ((6.85, 0.17, 0.08, "ho_b1_pipe_w"), (7.15, 0.13, 0.04, "ho_b1_pipe_g"), (9.0, 0.14, 0.045, "ho_b1_pipe_y"),
                          (9.22, 0.19, 0.06, "ho_b1_pipe_w")):
        cylinder(mat, [0.4, y - yy, z], [77.6, y - yy, z], r, 5)
        for x in range(8, 78, 9):
            cylinder("ho_steel_sash", [x, y - yy, z], [x, y, z], 0.005, 4)
    box("ho_steel_sash", (0.4, 77.6), (y - 0.1, y - 0.05), (7.55, 7.85))
    # 行き先の札。吊り棒で天井から
    for x, key, s in ((46.0, "ho_b1_dir_e", -1), (34.0, "ho_b1_dir_w", 1)):
        for dz in (-0.5, 0.5):
            cylinder("ho_steel_sash", [x, y - 0.35, 8.0 + dz], [x, y, 8.0 + dz], 0.006, 4)
        box(key, (x - 0.012, x + 0.012), (y - 0.65, y - 0.35), (7.35, 8.65))


def pit_extras(z0, z1):
    # 空堀の雨樋、排水の格子、捨てられた寝台と車椅子
    from ..lib import bed, wheelchair
    pit = outside.PIT_FLOOR
    for x in (7.5, 30.2, 47.0, 74.5):
        cylinder("ho_b1_pipe_g", [x, pit + 0.12, 16.12], [x, 3.4, 16.12], 0.045, 5)
        cylinder("ho_b1_pipe_g", [x, pit + 0.12, 16.12], [x, pit + 0.12, 16.5], 0.045, 5)
        box("ho_b1_grate", (x - 0.2, x + 0.2), (pit, pit + 0.004), (16.35, 16.75))
        for y in (-1.5, 0.3, 2.2):
            cylinder("ho_steel_sash", [x, y, 16.07], [x, y, 16.12], 0.012, 4)
    for x in (9.0, 33.0):
        cylinder("ho_b1_pipe_g", [x, pit + 0.12, -0.12], [x, 3.4, -0.12], 0.045, 5)
        box("ho_b1_grate", (x - 0.2, x + 0.2), (pit, pit + 0.004), (-0.75, -0.35))
    fr = Frame(0, 0, pit)
    bed(fr, 36.5, 18.2, "+v", mattress=True, skew=18, blanket=1)
    wheelchair(fr, 54.5, 17.4, 200, folded=False)
    leaves(fr, (26.0, 58.0), (16.2, 20.8), 10)


def pit_signs(z0, z1):
    # 空堀の壁の札。階段の向かいに
    box("ho_b1_hearse", (14.25, 15.75), (-2.45, -1.95), (z1 - 0.008, z1))
    box("ho_b1_foodin", (68.25, 69.75), (-2.45, -1.95), (z1 - 0.008, z1))


# ================= 部品 =================
STEEL, STAIN, CARD = "ho_steel_sash", "ho_stainless", "ho_b1_cardboard"
LABELS = ("ho_b1_lbl_a", "ho_b1_lbl_b", "ho_b1_lbl_c", "ho_b1_lbl_d")


def hang_plate(ctx, key, u, side="vD"):
    # 戸の脇の室名札（廊下に突き出す）。u は壁に沿う位置
    f = ctx.f
    top = ctx.ch
    if side == "vD":
        f.tilted(f"ho_b1_plate_{key}", (u, top - 0.3, ctx.D + PART + 0.16), (0.02, 0.2, 0.4))
        f.box("ho_stainless", (u - 0.01, u + 0.01), (top - 0.2, top), (ctx.D + PART + 0.1, ctx.D + PART + 0.12))


def table(f, u0, u1, v0, v1, h=0.85, mat=STAIN, shelf=True):
    f.box(mat, (u0, u1), (h - 0.04, h), (v0, v1))
    for u in (u0 + 0.04, u1 - 0.04):
        for v in (v0 + 0.04, v1 - 0.04):
            f.box(mat, (u - 0.025, u + 0.025), (0, h - 0.04), (v - 0.025, v + 0.025))
    if shelf:
        f.box(mat, (u0 + 0.03, u1 - 0.03), (0.2, 0.23), (v0 + 0.03, v1 - 0.03))


def rack(f, us, vs, levels, along="v", mat=STEEL, post=0.04, step=1.2):
    # 鋼製の棚。along は長い向き。levels は棚板の高さ
    top = max(levels) + 0.1
    if along == "v":
        n = max(1, round((vs[1] - vs[0]) / step))
        for k in range(n + 1):
            v = vs[0] + (vs[1] - vs[0]) * k / n
            for u in us:
                f.box(mat, (u - post / 2, u + post / 2), (0, top), (v - post / 2, v + post / 2))
        for y in levels:
            f.box(mat, (us[0] - post / 2, us[1] + post / 2), (y - 0.015, y + 0.015), (vs[0], vs[1]))
    else:
        n = max(1, round((us[1] - us[0]) / step))
        for k in range(n + 1):
            u = us[0] + (us[1] - us[0]) * k / n
            for v in vs:
                f.box(mat, (u - post / 2, u + post / 2), (0, top), (v - post / 2, v + post / 2))
        for y in levels:
            f.box(mat, (us[0], us[1]), (y - 0.015, y + 0.015), (vs[0] - post / 2, vs[1] + post / 2))


def jar(f, u, y, v, r, h, mat="ho_glass", sides=8):
    f.cyl(mat, (u, y, v), (u, y + h, v), r, sides)


def pipe_run(f, a, b, r, mat, sides=5):
    f.cyl(mat, a, b, r, sides)


def ceiling_pipes(ctx, runs, along="u"):
    # スラブの下の配管。runs は (位置, 高さ, 半径, 材質)。位置は along と直角の座標
    f, W, D, top = ctx.f, ctx.W, ctx.D, ctx.slab
    for pos, y, r, mat in runs:
        if along == "u":
            f.cyl(mat, (PART, top - y, pos), (W - PART, top - y, pos), r, 5)
        else:
            f.cyl(mat, (pos, top - y, PART), (pos, top - y, D - PART), r, 5)


def hanger(f, u, v, y_top, y, mat=STEEL):
    f.cyl(mat, (u, y, v), (u, y_top, v), 0.006, 4)


def lamp_tubes(ctx, cu, cv, along="u", fallen=False):
    # スラブから下げた器具
    from ..lib import fixture
    fixture(ctx.f, cu, cv, ctx.slab - 0.15, along=along, lit=True)
    for du in (-0.4, 0.4):
        ctx.f.cyl(STEEL, (cu + du, ctx.slab - 0.15, cv), (cu + du, ctx.slab, cv), 0.006, 4)


def open_wall(ctx, wall, u0, u1, y1=2.1):
    ctx.holes.append((wall, u0, u1, 0.0, y1))


# ================= カルテ書庫 =================
def archive_box(f, u, y, v, yaw=0.0, label=None, rot=None, bw=0.42, bd=0.32, bh=0.27, face="+v"):
    # 保存箱。正面（face の向き）に札
    r = (rot[0], yaw + rot[1], rot[2]) if rot else (0, yaw, 0)
    f.tilted(CARD, (u, y + bh / 2, v), (bw, bh, bd), r if any(r) else None)
    if label:
        s = 1 if face == "+v" else -1
        f.tilted(label, (u, y + bh / 2, v + s * (bd / 2 + 0.003)), (bw - 0.02, bh - 0.02, 0.004), r if any(r) else None)


@shell.room(name="カルテ書庫", floor="B1F", maps=("b1",))
def chart_archive(ctx):
    ctx.open = True
    ctx.wet = 0.3
    ctx.door_state = "open"
    f, W, D = ctx.f, ctx.W, ctx.D
    hang_plate(ctx, "chart", 1.4)
    levels = (0.12, 0.62, 1.12, 1.62, 2.12)
    BW, BD, BH = 0.42, 0.32, 0.27
    # 壁際の棚。西（入口側）と東
    for us, face in (((PART, 0.55), "-u"), ((W - 0.55, W - PART), "+u")):
        rack(f, us, (0.6, 5.5), levels)
        uc = (us[0] + us[1]) / 2
        for y in levels:
            v = 0.8
            while v < 5.3:
                r = rnd.random()
                if r < 0.18:
                    v += BW
                    continue
                if r < 0.24:
                    # 倒れた箱
                    archive_box(f, uc + rnd.uniform(-0.05, 0.05), y + 0.015, v, rnd.uniform(70, 110), rnd.choice(LABELS), face="+v", rot=(0, 0, rnd.choice((-12, 12))))
                else:
                    f.tilted(CARD, (uc, y + 0.015 + BH / 2, v), (BD, BH, BW))
                    s = 1 if face == "-u" else -1
                    if rnd.random() < 0.85:
                        f.tilted(rnd.choice(LABELS), (uc + s * (BD / 2 + 0.003), y + 0.015 + BH / 2, v), (0.004, BH - 0.02, BW - 0.02))
                v += BW + 0.02
    # 中の背中合わせの棚（箱は両面）
    rack(f, (8.6, 9.5), (1.2, 5.2), levels)
    for y in levels[:4]:
        for uc, s in ((8.82, -1), (9.28, 1)):
            v = 1.4
            while v < 5.1:
                if rnd.random() < 0.8:
                    f.tilted(CARD, (uc, y + 0.015 + BH / 2, v), (BD, BH, BW))
                    if rnd.random() < 0.7:
                        f.tilted(rnd.choice(LABELS), (uc + s * (BD / 2 + 0.003), y + 0.015 + BH / 2, v), (0.004, BH - 0.02, BW - 0.02))
                v += BW + 0.02
    # 倒れかけた箱の山。いちばん上の箱に「早瀬」の札
    cu, cv = 3.5, 3.1
    layers = ((4, 3), (3, 3), (3, 2), (2, 2), (2, 1), (1, 1))
    for k, (nu, nv) in enumerate(layers):
        for j in range(nv):
            for i in range(nu):
                if k == 0 and rnd.random() < 0.1:
                    continue
                u = cu + (i - (nu - 1) / 2) * (BW + 0.01) + rnd.uniform(-0.02, 0.02)
                v = cv + (j - (nv - 1) / 2) * (BD + 0.01) + rnd.uniform(-0.02, 0.02)
                top = k == len(layers) - 1
                lab = "ho_b1_lbl_hayase" if top else (rnd.choice(LABELS) if (j == nv - 1 and rnd.random() < 0.8) else None)
                if top:
                    archive_box(f, u, k * (BH + 0.002), v, 4, lab, bw=0.62, bd=0.4, bh=0.4)
                else:
                    archive_box(f, u, k * (BH + 0.002), v, rnd.uniform(-5, 5), lab, bw=BW, bd=BD, bh=BH)
    # 崩れて床に落ちた箱と、散らばったカルテ
    for _ in range(9):
        u, v = rnd.uniform(1.6, 6.5), rnd.uniform(1.0, 5.4)
        if abs(u - cu) < 1.3 and abs(v - cv) < 1.0:
            continue
        archive_box(f, u, 0.0, v, rnd.uniform(0, 180), rnd.choice(LABELS), rot=(rnd.choice((0, 0, 70)), 0, rnd.choice((0, 0, 20))))
    papers(f, (1.5, 7.8), (0.8, 5.6), 40)
    for _ in range(6):
        f.tilted("ho_chart", (rnd.uniform(2.5, 4.4), rnd.uniform(0.1, 0.7), rnd.uniform(3.6, 4.4)), (0.21, 0.002, 0.297), (rnd.uniform(-60, 60), rnd.uniform(0, 180), rnd.uniform(-30, 30)))
    # 窓の下に積みっぱなしの箱の柱
    for u, nu, n in ((1.4, 2, 5), (7.2, 3, 4), (10.4, 2, 5)):
        for k in range(n):
            for i in range(nu):
                if rnd.random() < 0.1 and k > 1:
                    continue
                uu = u + i * (BW + 0.01) + rnd.uniform(-0.01, 0.01)
                archive_box(f, uu, k * (BH + 0.002), 0.55, rnd.uniform(-3, 3), rnd.choice(LABELS) if rnd.random() < 0.8 else None)
    # 台車に積んだ箱
    f.box("ho_steel_sash", (10.2, 11.1), (0.12, 0.17), (3.6, 4.2))
    for du in (10.25, 11.05):
        for dv in (3.65, 4.15):
            f.box("ho_baseboard", (du - 0.03, du + 0.03), (0.0, 0.12), (dv - 0.03, dv + 0.03))
    f.cyl("ho_steel_sash", (11.1, 0.17, 3.65), (11.1, 1.0, 3.65), 0.012, 4)
    f.cyl("ho_steel_sash", (11.1, 0.17, 4.15), (11.1, 1.0, 4.15), 0.012, 4)
    f.cyl("ho_steel_sash", (11.1, 1.0, 3.65), (11.1, 1.0, 4.15), 0.012, 4)
    for k in range(3):
        for j in range(2):
            archive_box(f, 10.5 + 0.02 * k, 0.17 + k * (BH + 0.002), 3.75 + j * 0.34, rnd.uniform(-4, 4), rnd.choice(LABELS) if j else None, bd=0.32)
    # 雨漏りで天井が抜けた所。バケツと水たまり、濡れた壁
    ctx.hole = (6.6, 8.0, 3.9, 5.1)
    f.cyl("ho_stainless", (7.3, 0.0, 4.5), (7.3, 0.28, 4.5), 0.16, 10)
    f.box("ho_b1_damp", (6.9, 8.1), (1.0, 2.55), (D - PART - 0.012, D - PART - 0.004))
    f.tilted("ho_glass", (7.3, 0.003, 4.5), (0.9, 0.004, 0.7), (0, 12, 0))
    # カード目録の引き出し箱
    f.box("ho_wood", (3.0, 3.7), (0.0, 0.95), (0.7, 1.15))
    for k in range(3):
        for j in range(4):
            f.box("ho_steel_sash", (3.04 + j * 0.16, 3.04 + j * 0.16 + 0.12), (0.1 + k * 0.28, 0.1 + k * 0.28 + 0.2), (1.15, 1.16))
    # 脚立が東の棚に立てかけてある
    f.cyl("ho_wood", (W - 1.0, 0.0, 5.0), (W - 0.62, 2.0, 5.0), 0.02, 4)
    f.cyl("ho_wood", (W - 1.0, 0.0, 5.45), (W - 0.62, 2.0, 5.45), 0.02, 4)
    for y in (0.5, 0.95, 1.4, 1.85):
        f.cyl("ho_wood", (W - 1.0 + y * 0.19, y, 5.0), (W - 1.0 + y * 0.19, y, 5.45), 0.014, 4)
    # 閲覧台と丸椅子
    table(f, 1.0, 2.3, 0.9, 1.6, h=0.75, mat="ho_wood", shelf=False)
    stool(f, 1.7, 2.0, fallen=True)
    dust(f, (PART, W - PART), (0.2, D - 0.4))
    missing_tiles(f, (PART, W - PART), (0, D - PART), 6, 1)


# ================= 南列: 洗濯室、リネン庫、食品庫、電気室、倉庫 =================
def washer(f, u, v, h=1.45, w=1.1, d=0.95, door_r=0.3):
    # 遠心洗濯機。正面は +v。窓側の壁に背を付けて置く
    f.box("ho_porcelain", (u - w / 2, u + w / 2), (0.12, h), (v, v + d))
    f.box("ho_steel_white", (u - w / 2 + 0.05, u - w / 2 + 0.1), (0, 0.12), (v + 0.1, v + d - 0.1))
    f.box("ho_steel_white", (u + w / 2 - 0.1, u + w / 2 - 0.05), (0, 0.12), (v + 0.1, v + d - 0.1))
    f.cyl(STAIN, (u, h * 0.52, v + d), (u, h * 0.52, v + d + 0.05), door_r + 0.05, 12)
    f.cyl("ho_glass", (u, h * 0.52, v + d + 0.05), (u, h * 0.52, v + d + 0.07), door_r, 12)
    f.box("ho_steel_sash", (u - w / 2 + 0.08, u + w / 2 - 0.08), (h - 0.28, h - 0.06), (v + d, v + d + 0.04))
    f.box("ho_red", (u + w / 2 - 0.22, u + w / 2 - 0.14), (h - 0.2, h - 0.12), (v + d + 0.04, v + d + 0.06))


def cart(f, u, v, yaw=0.0, load=True, w=0.8, d=0.65, h=1.2, mat=STEEL):
    # 針金のかご車。yaw は回す角度
    r = (0, yaw, 0) if yaw else None
    f.tilted(mat, (u, 0.12, v), (w, 0.04, d), r)
    for du in (-1, 1):
        for dv in (-1, 1):
            c, s = math.cos(math.radians(-yaw)), math.sin(math.radians(-yaw))
            x, z = du * (w / 2 - 0.02), dv * (d / 2 - 0.02)
            f.tilted(mat, (u + x * c - z * s, h / 2 + 0.1, v + x * s + z * c), (0.025, h - 0.1, 0.025), r)
            f.tilted("ho_baseboard", (u + x * c - z * s, 0.05, v + x * s + z * c), (0.05, 0.1, 0.05), r)
    for y in (h * 0.5, h - 0.02):
        for dv in (-1, 1):
            c, s = math.cos(math.radians(-yaw)), math.sin(math.radians(-yaw))
            z = dv * (d / 2 - 0.02)
            f.tilted(mat, (u - z * s, y + 0.1, v + z * c), (w, 0.015, 0.015), r)
    if load:
        f.tilted("ho_blanket" if rnd.random() < 0.5 else "ho_porcelain", (u, 0.42, v), (w - 0.1, 0.5, d - 0.1), r)


@shell.room(name="洗濯室", floor="B1F", maps=("b1",))
def laundry(ctx):
    ctx.open = True
    ctx.ceiling = "none"
    ctx.fixtures = False
    ctx.door_state = "open"
    f, W, D = ctx.f, ctx.W, ctx.D
    hang_plate(ctx, "laundry", 1.4)
    for u in (1.3, 2.6, 3.9):
        washer(f, u, PART + 0.0, 1.45)
    for u in (7.4, 8.8):
        washer(f, u, PART + 0.0, 1.8, w=1.2, d=1.0)           # 乾燥機
    # ローラーアイロン
    f.box("ho_porcelain", (7.0, 10.6), (0.2, 0.8), (4.5, 5.5))
    f.cyl("ho_stainless", (7.1, 0.98, 5.0), (10.5, 0.98, 5.0), 0.2, 10)
    f.box("ho_steel_white", (7.0, 7.4), (0.8, 1.15), (4.5, 5.5))
    f.box("ho_steel_white", (10.2, 10.6), (0.8, 1.15), (4.5, 5.5))
    f.box("ho_blanket", (7.5, 9.6), (0.78, 0.83), (3.8, 4.5))        # 畳みかけのシーツ
    # 仕分け台
    table(f, 3.2, 5.4, 4.8, 5.6, h=0.8)
    f.box("ho_porcelain", (3.4, 4.3), (0.84, 1.0), (4.9, 5.4))
    f.box("ho_blanket", (4.4, 5.2), (0.84, 0.95), (4.95, 5.45))
    # かご車
    cart(f, 1.2, 3.1, 20)
    cart(f, 2.2, 2.2, -10, load=False)
    cart(f, 6.0, 2.6, 80)
    cart(f, 10.9, 3.5, 5)
    # 床の排水溝
    f.box("ho_b1_grate", (0.5, 11.5), (0.0, 0.004), (3.55, 3.85))
    # 干しっぱなしのシーツ（物干しワイヤー）
    for u in (4.6, 5.4, 6.2):
        f.cyl(STEEL, (u, 2.2, 1.6), (u, 2.2, 3.6), 0.004, 4)
    for u, v in ((4.6, 2.5), (5.4, 3.1), (6.2, 2.0)):
        f.tilted("ho_porcelain", (u, 1.65, v), (0.012, 1.1, 0.9), (0, rnd.uniform(-8, 8), 0))
    # 天井の配管（蒸気は保温、水、ガス）
    ceiling_pipes(ctx, [(1.3, 0.35, 0.09, "ho_b1_pipe_w"), (1.7, 0.4, 0.045, "ho_b1_pipe_g"), (4.3, 0.3, 0.06, "ho_b1_pipe_y"),
                        (4.9, 0.32, 0.1, "ho_b1_pipe_w")])
    for k in range(4):
        u = 2.0 + k * 3.0
        for v, y in ((1.3, 0.35), (4.9, 0.32)):
            hanger(f, u, v, ctx.slab, ctx.slab - y)
    f.box("ho_steel_sash", (1.0, 11.0), (ctx.slab - 0.12, ctx.slab - 0.06), (2.6, 3.0))      # ケーブルラック
    lamp_tubes(ctx, 3.0, 2.8)
    lamp_tubes(ctx, 8.0, 3.2, fallen=False)
    papers(f, (1.0, 11.0), (1.0, 5.8), 4, material="ho_blanket")
    missing_tiles(f, (PART, W - PART), (0, D - PART), 5, 1)


@shell.room(name="リネン庫", floor="B1F", maps=("b1",))
def linen_store(ctx):
    ctx.open = True
    ctx.door_state = "open"
    f, W, D = ctx.f, ctx.W, ctx.D
    hang_plate(ctx, "linen", 1.4)
    levels = (0.15, 0.65, 1.15, 1.65, 2.15)
    mats = ("ho_porcelain", "ho_blanket", "ho_curtain", "ho_mattress")
    for us, s in (((PART, 0.6), 1), ((W - 0.6, W - PART), -1)):
        rack(f, us, (0.7, 5.5), levels)
        uc = (us[0] + us[1]) / 2
        for y in levels:
            v = 0.8
            while v < 5.3:
                n = rnd.randint(1, 4)
                if rnd.random() < 0.8:
                    f.tilted(rnd.choice(mats), (uc, y + 0.015 + 0.04 * n, v + 0.2), (0.46, 0.08 * n, 0.4), (0, rnd.uniform(-3, 3), 0))
                v += 0.46
    # 床に崩れたシーツの山とかご
    for _ in range(5):
        f.tilted(rnd.choice(mats), (rnd.uniform(1.4, W - 1.4), 0.03, rnd.uniform(1.2, 4.5)), (rnd.uniform(0.5, 0.9), 0.05, rnd.uniform(0.4, 0.7)), (0, rnd.uniform(0, 180), 0))
    cart(f, 3.0, 4.0, 15)
    cart(f, 2.2, 2.0, -20, load=False)
    ceiling_pipes(ctx, [(1.4, 0.0, 0, "ho_b1_pipe_w")][:0])
    papers(f, (1.0, 5.0), (1.0, 5.8), 6, material="ho_blanket")
    missing_tiles(f, (PART, W - PART), (0, D - PART), 3, 1)
    dust(f, (PART, W - PART), (0.2, D - 0.4), 3)


@shell.room(name="EV", floor="B1F", building="WARD", maps=("b1",))
def ward_ev(ctx):
    ctx.open = True
    # 寝台 EV の前に、霊安室から戻れなかった安置台
    gurney(ctx.f, 3.0, ctx.D - 0.8, yaw=0, sheet=False)


@shell.room(name="食品庫", floor="B1F", maps=("b1",))
def food_store(ctx):
    ctx.open = True
    ctx.door_state = "open"
    ctx.lining = False
    f, W, D = ctx.f, ctx.W, ctx.D
    hang_plate(ctx, "food", 1.4)
    levels = (0.15, 0.7, 1.25, 1.8)
    # 西の棚: 缶詰と調味料
    rack(f, (PART, 0.5), (0.7, 5.6), levels)
    for y in levels:
        v = 0.85
        while v < 5.4:
            if rnd.random() < 0.8:
                for k in range(rnd.randint(1, 3)):
                    f.cyl("ho_stainless" if rnd.random() < 0.6 else "ho_red", (0.28, y + 0.015, v + k * 0.0), (0.28, y + 0.015 + rnd.choice((0.1, 0.14, 0.2)), v), 0.05, 6)
                    v += 0.1
            v += 0.12
    # 東の壁: 米と小麦粉の袋（積みっぱなし）と一斗缶
    for k in range(3):
        for j in range(5):
            if rnd.random() < 0.2:
                continue
            f.tilted("ho_b1_sack", (W - 0.6 - 0.1 * (k % 2), 0.14 + k * 0.27, 1.0 + j * 0.62), (0.5, 0.26, 0.6), (0, rnd.uniform(-6, 6), 0))
    for k in range(4):
        f.cyl(STAIN, (W - 0.8, 0.0, 5.3 - k * 0.0 + 0.0), (W - 0.8, 0.5, 5.3), 0.14, 8) if k == 0 else None
    # 中央の台に木箱
    table(f, 2.2, 3.8, 1.2, 2.2, h=0.8, mat="ho_wood")
    for u, v in ((2.6, 1.6), (3.3, 1.8)):
        f.box("ho_wood", (u - 0.25, u + 0.25), (0.84, 1.1), (v - 0.2, v + 0.2))
    for _ in range(4):
        f.tilted("ho_wood", (rnd.uniform(1.5, 4.5), 0.12, rnd.uniform(3.0, 5.4)), (0.5, 0.24, 0.4), (0, rnd.uniform(0, 90), 0))
    papers(f, (1.0, 5.0), (1.0, 5.8), 4)
    missing_tiles(f, (PART, W - PART), (0, D - PART), 3, 1)


@shell.room(name="電気室", floor="B1F", maps=("b1",))
def electric_room(ctx):
    ctx.open = True
    ctx.door_state = "half"
    ctx.ceiling = "none"
    ctx.fixtures = False
    f, W, D = ctx.f, ctx.W, ctx.D
    hang_plate(ctx, "elec", 1.2)
    # 高圧受電盤と変圧器盤。東の壁に沿って並べる
    for k in range(5):
        v0 = 0.7 + k * 1.0
        f.box("ho_steel_sash", (W - 1.0, W - PART - 0.02), (0.1, 2.3), (v0, v0 + 0.96))
        f.box("ho_steel_white", (W - 1.01, W - 1.0), (0.4, 1.9), (v0 + 0.08, v0 + 0.88))
        f.box("ho_steel_sash", (W - 1.03, W - 1.01), (1.0, 1.1), (v0 + 0.78, v0 + 0.86))
        f.box("ho_baseboard", (W - 1.02, W - 1.0), (1.95, 2.15), (v0 + 0.1, v0 + 0.5))
    f.box("ho_b1_danger", (W - 1.02, W - 1.0), (1.3, 1.85), (2.2, 2.9))
    # 油入変圧器: 本体と放熱フィン
    f.box("ho_steel_sash", (2.0, 3.6), (0.2, 1.5), (4.2, 5.6))
    for k in range(12):
        v = 4.3 + k * 0.1
        f.box("ho_radiator", (1.88, 2.0), (0.3, 1.35), (v, v + 0.06))
        f.box("ho_radiator", (3.6, 3.72), (0.3, 1.35), (v, v + 0.06))
    for u in (2.4, 3.2):
        f.cyl("ho_porcelain", (u, 1.5, 4.9), (u, 1.75, 4.9), 0.07, 6)
    # 低圧の分電盤（壁掛け）。扉が開いたまま
    f.box("ho_steel_white", (PART, PART + 0.18), (1.1, 2.0), (1.2, 2.2))
    f.tilted("ho_steel_white", (PART + 0.28, 1.55, 2.5), (0.02, 0.9, 0.5), (0, 40, 0))
    # ケーブルラックと電線管
    f.box("ho_steel_sash", (0.4, W - 1.1), (ctx.slab - 0.5, ctx.slab - 0.44), (2.8, 3.2))
    ceiling_pipes(ctx, [(1.5, 0.3, 0.025, "ho_steel_sash"), (1.6, 0.3, 0.025, "ho_steel_sash"), (5.2, 0.28, 0.03, "ho_b1_pipe_g")], along="u")
    for k in range(3):
        hanger(f, 2.0 + k * 3.5, 3.0, ctx.slab, ctx.slab - 0.5)
    # ゴムの絶縁マット
    f.box("ho_baseboard", (W - 2.2, W - 1.05), (0.0, 0.01), (0.7, 5.6))
    # 床に落ちた蛍光管と紙
    papers(f, (1.0, 8.0), (0.8, 5.8), 3)
    missing_tiles(f, (PART, W - PART), (0, D - PART), 3, 1)


@shell.room(name="倉庫", floor="B1F", maps=("b1",))
def store_room(ctx):
    ctx.open = False
    hang_plate(ctx, "store", 1.4)


# ================= 北列: 前室、霊安室、解剖室、標本庫 =================
def gurney(f, u, v, along="u", yaw=0.0, sheet=True):
    # 安置台（ステンレスの台車）。長さ 1.95、幅 0.58、高さ 0.8
    L, Wd = 1.95, 0.58
    r = (0, yaw, 0) if yaw else None
    cs, sn = math.cos(math.radians(-yaw)), math.sin(math.radians(-yaw))

    def p(du, dv):
        return (u + du * cs - dv * sn, v + du * sn + dv * cs)
    f.tilted(STAIN, (u, 0.78, v), (L, 0.04, Wd), r)
    f.tilted(STAIN, (u, 0.72, v), (L - 0.1, 0.08, Wd - 0.1), r)
    for du in (-L / 2 + 0.12, L / 2 - 0.12):
        pu, pv = p(du, 0)
        f.tilted(STAIN, (pu, 0.4, pv), (0.04, 0.7, Wd - 0.12), r)
        for dv in (-Wd / 2 + 0.08, Wd / 2 - 0.08):
            qu, qv = p(du, dv)
            f.tilted("ho_baseboard", (qu, 0.05, qv), (0.06, 0.1, 0.04), r)
    for dv in (-Wd / 2 + 0.06, Wd / 2 - 0.06):
        qu, qv = p(0, dv)
        f.tilted(STAIN, (qu, 0.2, qv), (L - 0.3, 0.03, 0.03), r)
    if sheet:
        f.tilted("ho_porcelain", (u, 0.805, v), (L - 0.2, 0.012, Wd - 0.1), r)
        qu, qv = p(L / 2 - 0.4, 0)
        f.tilted("ho_blanket", (qu, 0.83, qv), (0.5, 0.05, Wd - 0.15), r)


def bottle(f, u, y, v, h=0.2, r=0.04, mat="ho_glass"):
    f.cyl(mat, (u, y, v), (u, y + h, v), r, 6)
    f.cyl(mat, (u, y + h, v), (u, y + h + 0.04, v), r * 0.55, 6)


@shell.room(name="霊安室", floor="B1F", maps=("b1",))
def mortuary(ctx):
    ctx.open = True
    ctx.door_state = "open"
    ctx.floor_material = "ho_mosaic"
    ctx.lining = True
    ctx.wet = 0.35
    f, W, D = ctx.f, ctx.W, ctx.D
    hang_plate(ctx, "mortuary", 11.0)
    # 供花棚。戸（霊柩車の出口）の光が届く、西の壁から北の壁の戸の脇へ。空き瓶が並ぶ。いちばん戸に近い瓶が最後
    f.box("ho_wood", (W - 0.36, W - PART), (0.72, 0.76), (0.1, 2.2))
    f.box("ho_wood", (W - 0.36, W - PART), (1.12, 1.16), (0.1, 2.2))
    f.box("ho_wood", (10.45, W - 0.36), (0.72, 0.76), (0.0, 0.34))
    f.box("ho_wood", (10.45, W - 0.36), (1.12, 1.16), (0.0, 0.34))
    for u, v in ((W - 0.2, 0.15), (W - 0.2, 2.15), (10.5, 0.05)):
        f.box("ho_wood", (u - 0.02, u + 0.02), (0.0, 1.16), (v - 0.02, v + 0.02))
    slots = [(W - 0.2, 2.05 - k * 0.2) for k in range(10)] + [(W - 0.4 - k * 0.2, 0.17) for k in range(7)]
    placed = []
    for tier, y in ((0, 0.76), (1, 1.16)):
        for i, (u, v) in enumerate(slots):
            if tier == 1 and rnd.random() < 0.35:
                continue
            if tier == 0 and i < len(slots) - 4 and rnd.random() < 0.1:
                continue
            bottle(f, u, y, v, h=rnd.choice((0.17, 0.2, 0.2, 0.24)), r=rnd.choice((0.04, 0.045)))
            if tier == 0:
                placed.append((i, u, v))
            if rnd.random() < 0.3:
                f.tilted("ho_leaves", (u, y + 0.22, v), (0.05, 0.12, 0.02), (0, 0, rnd.uniform(-40, 40)))
    # 日付札: 最後の 4 本（戸にいちばん近い北の壁の側）。右端が閉院の前日
    last = [p for p in placed][-4:]
    for (i, u, v), day in zip(last, (27, 28, 29, 30)):
        f.tilted(f"ho_b1_date_{day}", (u, 0.84, v + 0.06), (0.1, 0.1, 0.006), (-10, 0, 0))
    # 線香立てと、白木の台
    f.box("ho_wood", (6.0, 7.5), (0.0, 0.7), (0.03, 0.5))
    f.box("ho_porcelain", (6.0, 7.5), (0.7, 0.73), (0.03, 0.55))
    f.cyl("ho_porcelain", (6.75, 0.73, 0.28), (6.75, 0.83, 0.28), 0.09, 12)
    f.cyl("ho_debris", (6.75, 0.83, 0.28), (6.75, 0.835, 0.28), 0.075, 12)
    for k in range(16):
        a = rnd.uniform(0, 6.28)
        rr = rnd.uniform(0, 0.055)
        h = rnd.uniform(0.09, 0.2)
        f.cyl("ho_debris", (6.75 + rr * math.cos(a), 0.83, 0.28 + rr * math.sin(a)), (6.75 + rr * math.cos(a) + rnd.uniform(-0.02, 0.02), 0.83 + h, 0.28 + rr * math.sin(a)), 0.003, 4)
    for u in (6.3, 7.2):
        f.cyl("ho_stainless", (u, 0.73, 0.3), (u, 0.93, 0.3), 0.018, 6)
        f.cyl("ho_porcelain", (u, 0.93, 0.3), (u, 1.0, 0.3), 0.014, 6)
    f.box("ho_wood", (6.3, 7.2), (0.73, 0.75), (0.38, 0.5))
    # 安置台。1 台は戸の方を向き、1 台は部屋の中ほど
    gurney(f, 5.0, 2.6, yaw=0)
    gurney(f, 9.0, 3.7, yaw=84, sheet=False)
    # 吹き込んだ落ち葉と、紙
    leaves(f, (7.6, 10.4), (0.2, 3.0), 6)
    papers(f, (2.0, 10.0), (1.5, 5.5), 3)
    # 壁の札
    missing_tiles(f, (PART, W - PART), (0, D - PART), 4, 1)
    dust(f, (PART, W - PART), (0.2, D - 0.4), 3)


@shell.room(name="前室", floor="B1F", maps=("b1",))
def anteroom(ctx):
    ctx.open = True
    ctx.door_state = "open"
    f, W, D = ctx.f, ctx.W, ctx.D
    hang_plate(ctx, "ante", 4.6)
    # 長椅子（遺族の控え）。壁に沿って 2 つ
    for v0, v1 in ((0.7, 2.4),):
        f.box("ho_wood", (0.2, 0.7), (0.4, 0.46), (v0, v1))
        f.box("ho_wood", (0.12, 0.2), (0.4, 0.95), (v0, v1))
        for v in (v0 + 0.05, v1 - 0.05):
            f.box("ho_wood", (0.22, 0.28), (0.0, 0.4), (v - 0.025, v + 0.025))
            f.box("ho_wood", (0.62, 0.68), (0.0, 0.4), (v - 0.025, v + 0.025))
    f.box("ho_wood", (W - 0.7, W - 0.2), (0.4, 0.46), (0.9, 2.3))
    f.box("ho_wood", (W - 0.2, W - 0.12), (0.4, 0.95), (0.9, 2.3))
    for v in (0.95, 2.25):
        f.box("ho_wood", (W - 0.68, W - 0.62), (0.0, 0.4), (v - 0.025, v + 0.025))
        f.box("ho_wood", (W - 0.28, W - 0.22), (0.0, 0.4), (v - 0.025, v + 0.025))
    # 小机と灰皿、倒れた花瓶
    table(f, 2.2, 3.0, 1.2, 1.8, h=0.5, mat="ho_wood", shelf=False)
    f.cyl("ho_porcelain", (2.6, 0.5, 1.5), (2.6, 0.56, 1.5), 0.07, 8)
    bottle(f, 3.6, 0.0, 2.8, 0.22, 0.045)
    f.tilted("ho_glass", (3.9, 0.04, 3.2), (0.22, 0.08, 0.08), (0, 25, 0))
    # 止まった掛け時計
    f.box("ho_clock", (2.3, 2.6), (2.0, 2.3), (D - PART - 0.04, D - PART))
    papers(f, (0.8, 5.0), (1.0, 5.6), 3)
    leaves(f, (1.0, 5.0), (3.0, 6.0), 3)
    missing_tiles(f, (PART, W - PART), (0, D - PART), 3, 1)


@shell.room(name="解剖室", floor="B1F", maps=("b1",))
def autopsy(ctx):
    ctx.open = True
    ctx.door_state = "open"
    ctx.floor_material = "ho_mosaic"
    ctx.lining = True
    f, W, D = ctx.f, ctx.W, ctx.D
    hang_plate(ctx, "autopsy", 4.6)
    # 解剖台: ステンレスの天板（縁が立ち上がる）を 1 本脚で支える
    cu, cv = 3.0, 3.1
    f.box(STAIN, (cu - 0.38, cu + 0.38), (0.84, 0.88), (cv - 1.05, cv + 1.05))
    for s, ((a, b), (c, d)) in {"l": ((cu - 0.38, cu - 0.34), (cv - 1.05, cv + 1.05)), "r": ((cu + 0.34, cu + 0.38), (cv - 1.05, cv + 1.05)),
                               "n": ((cu - 0.34, cu + 0.34), (cv - 1.05, cv - 1.01)), "s": ((cu - 0.34, cu + 0.34), (cv + 1.01, cv + 1.05))}.items():
        f.box(STAIN, (a, b), (0.88, 0.92), (c, d))
    f.box("ho_porcelain", (cu - 0.2, cu + 0.2), (0.0, 0.84), (cv - 0.25, cv + 0.25))
    f.box("ho_porcelain", (cu - 0.35, cu + 0.35), (0.0, 0.05), (cv - 0.35, cv + 0.35))
    f.cyl(STAIN, (cu, 0.9, cv + 1.05), (cu, 0.6, cv + 1.2), 0.03, 6)
    # 無影灯: 天井から下がる円盤
    f.cyl(STEEL, (cu, ctx.ch, cv), (cu, 2.2, cv), 0.02, 5)
    f.cyl("ho_steel_white", (cu, 2.05, cv), (cu, 2.2, cv), 0.4, 16)
    f.cyl("ho_porcelain", (cu, 2.0, cv), (cu, 2.05, cv), 0.32, 16)
    # 器械台、戸棚、洗い場
    table(f, 0.5, 1.5, 4.6, 5.2, h=0.8)
    for k in range(4):
        f.box(STAIN, (0.6 + k * 0.2, 0.7 + k * 0.2), (0.84, 0.855), (4.7, 4.95))
    f.box("ho_steel_white", (W - 0.5, W - PART), (0.0, 1.8), (1.0, 2.2))
    f.box("ho_glass", (W - 0.52, W - 0.5), (0.9, 1.7), (1.05, 2.15))
    f.box("ho_steel_white", (W - 0.5, W - PART), (0.0, 1.8), (4.0, 5.2))
    f.tilted("ho_steel_white", (W - 0.56, 0.9, 4.0), (0.02, 1.7, 0.6), (0, 55, 0))
    f.box("ho_porcelain", (4.5, 5.5), (0.7, 0.9), (0.0, 0.5))
    f.cyl("ho_stainless", (5.0, 0.9, 0.12), (5.0, 1.15, 0.12), 0.015, 5)
    f.cyl("ho_stainless", (5.0, 1.15, 0.12), (5.0, 1.15, 0.4), 0.015, 5)
    # 体重計と、床の排水
    f.box("ho_steel_white", (4.4, 5.0), (0.0, 0.1), (4.6, 5.1))
    f.box("ho_b1_grate", (cu - 0.2, cu + 0.2), (0.0, 0.004), (cv + 1.3, cv + 1.6))
    papers(f, (0.8, 5.2), (1.0, 5.8), 3)
    missing_tiles(f, (PART, W - PART), (0, D - PART), 3, 1)


@shell.room(name="標本庫", floor="B1F", maps=("b1",))
def specimen_store(ctx):
    ctx.open = True
    ctx.door_state = "open"
    f, W, D = ctx.f, ctx.W, ctx.D
    hang_plate(ctx, "specimen", 4.6)
    levels = (0.2, 0.7, 1.2, 1.7, 2.2)

    def shelf_jars(us, vs, along_v=True, double=False):
        rack(f, us, vs, levels, along="v" if along_v else "u")
        for y in levels:
            for uc in ((us[0] + us[1]) / 2,):
                v = vs[0] + 0.15
                while v < vs[1] - 0.1:
                    r = rnd.random()
                    if r < 0.12:
                        v += 0.2
                        continue
                    rr = rnd.choice((0.07, 0.09, 0.11))
                    hh = rnd.choice((0.2, 0.26, 0.32, 0.38)) if y < 2.1 else 0.22
                    if y < 2.1 and hh > 0.42:
                        hh = 0.38
                    jar(f, uc, y + 0.015, v, rr, hh, "ho_glass", 6)
                    v += rr * 2 + 0.07
    shelf_jars((PART, 0.5), (0.7, 5.6))
    shelf_jars((W - 0.5, W - PART), (0.7, 5.6))
    shelf_jars((2.6, 3.4), (1.2, 5.2))
    # 床に落ちて割れた瓶
    for _ in range(6):
        f.tilted("ho_glass", (rnd.uniform(1.0, 5.0), 0.004, rnd.uniform(1.0, 5.5)), (rnd.uniform(0.05, 0.14), 0.004, rnd.uniform(0.04, 0.1)), (0, rnd.uniform(0, 180), 0))
    f.tilted("ho_debris", (1.2, 0.003, 5.2), (0.7, 0.006, 0.5), (0, 30, 0))
    papers(f, (0.8, 5.2), (1.0, 5.8), 3)
    missing_tiles(f, (PART, W - PART), (0, D - PART), 3, 1)


# ================= 厨房まわり =================
def kettle(f, u, v, face="+v"):
    # 回転釜: 台の上に半球の釜（円柱で近似）、傾ける輪、水栓
    f.box(STAIN, (u - 0.5, u + 0.5), (0.0, 0.72), (v - 0.4, v + 0.4))
    f.box("ho_steel_white", (u - 0.52, u + 0.52), (0.72, 0.76), (v - 0.42, v + 0.42))
    f.cyl(STAIN, (u, 0.76, v), (u, 1.22, v), 0.48, 14)
    f.cyl("ho_debris", (u, 1.22, v), (u, 1.225, v), 0.4, 14)
    f.cyl(STEEL, (u - 0.5, 0.95, v + 0.45), (u + 0.5, 0.95, v + 0.45), 0.02, 5)
    f.cyl("ho_red", (u + 0.5, 0.95, v + 0.45), (u + 0.58, 0.95, v + 0.45), 0.06, 8)
    f.cyl(STAIN, (u - 0.2, 1.22, v - 0.46), (u - 0.2, 1.9, v - 0.46), 0.02, 5)
    f.cyl(STAIN, (u - 0.2, 1.9, v - 0.46), (u - 0.2, 1.9, v - 0.1), 0.02, 5)


def range_top(f, u0, u1, v0, v1):
    # ガス台と、上のフード。v0 の側が壁
    f.box(STAIN, (u0, u1), (0.0, 0.85), (v0, v1))
    f.box("ho_steel_white", (u0, u1), (0.85, 0.88), (v0, v1))
    n = max(1, int((u1 - u0) / 0.6))
    for k in range(n):
        uc = u0 + (k + 0.5) * (u1 - u0) / n
        f.cyl("ho_debris", (uc, 0.88, (v0 + v1) / 2), (uc, 0.92, (v0 + v1) / 2), 0.14, 8)
    f.box(STAIN, (u0 - 0.1, u1 + 0.1), (1.9, 2.4), (v0, v1 + 0.15))
    f.box("ho_steel_white", (u0 - 0.1, u1 + 0.1), (2.4, 3.7), (v0, v0 + 0.5))


def tray_stack(f, u, y, v, n):
    for k in range(n):
        f.box("ho_stainless", (u - 0.22, u + 0.22), (y + k * 0.025, y + k * 0.025 + 0.02), (v - 0.16, v + 0.16))


def pot(f, u, y, v, r=0.18, h=0.22, lid=True):
    f.cyl(STAIN, (u, y, v), (u, y + h, v), r, 8)
    if lid:
        f.cyl(STAIN, (u, y + h, v), (u, y + h + 0.025, v), r + 0.01, 8)


def serve_cart(f, u, v, yaw=0.0, trays=True):
    # 配膳車: 両側に棚、引き出しの盆
    cs, sn = math.cos(math.radians(-yaw)), math.sin(math.radians(-yaw))
    r = (0, yaw, 0) if yaw else None

    def P(du, y, dv):
        return (u + du * cs - dv * sn, y, v + du * sn + dv * cs)
    for s in (-0.42, 0.42):
        f.tilted(STAIN, P(s, 0.78, 0), (0.025, 1.3, 0.6), r)
    f.tilted(STAIN, P(0, 0.13, 0), (0.86, 0.025, 0.6), r)
    f.tilted(STAIN, P(0, 1.43, 0), (0.9, 0.03, 0.62), r)
    f.tilted("ho_steel_white", P(0, 0.78, 0.28), (0.86, 1.3, 0.02), r)
    for y in (0.4, 0.7, 1.0, 1.25):
        f.tilted(STAIN, P(0, y, 0), (0.84, 0.012, 0.58), r)
        if trays and rnd.random() < 0.7:
            f.tilted("ho_stainless", P(0, y + 0.02, 0.03), (0.4, 0.025, 0.3), r)
    for du in (-0.38, 0.38):
        for dv in (-0.24, 0.24):
            a = P(du, 0.06, dv)
            f.tilted("ho_baseboard", a, (0.06, 0.1, 0.05), r)
    f.cyl(STEEL, P(-0.45, 1.2, -0.3), P(-0.45, 1.2, 0.3), 0.015, 4)


@shell.room(name="給食厨房", floor="B1F", maps=("b1",))
def kitchen(ctx):
    ctx.open = True
    ctx.ceiling = "none"
    ctx.fixtures = False
    ctx.wet = 0.1
    f, W, D, slab = ctx.f, ctx.W, ctx.D, ctx.slab
    hang_plate(ctx, "kitchen", 20.8)
    # 回転釜（窓の下）
    for u in (1.6, 3.2, 4.8, 13.2):
        kettle(f, u, 0.62)
    # ガス台とフード（廊下側の壁）
    for u0, u1 in ((10.4, 12.8), (16.6, 19.0)):
        range_top(f, u0, u1, D - 0.9 - PART, D - PART)
    # 中央の作業台
    for u0, v0 in ((3.0, 3.0), (6.0, 3.0), (11.4, 2.7), (14.4, 2.7), (18.2, 2.9)):
        table(f, u0, u0 + 2.4, v0, v0 + 0.9, h=0.88)
        tray_stack(f, u0 + 0.5, 0.9, v0 + 0.45, rnd.randint(4, 9))
        pot(f, u0 + 1.5, 0.9, v0 + 0.45, rnd.choice((0.15, 0.2, 0.25)), rnd.choice((0.2, 0.3)), rnd.random() < 0.5)
    # 三槽シンク（西の窓の下）
    f.box(STAIN, (19.6, 22.6), (0.78, 0.85), (0.12, 0.72))
    for u in (19.7, 21.6):
        f.box(STAIN, (u, u + 0.04), (0.0, 0.78), (0.15, 0.19))
    for u in (20.1, 21.1):
        f.cyl(STAIN, (u, 0.85, 0.12), (u, 1.1, 0.12), 0.012, 5)
        f.cyl(STAIN, (u, 1.1, 0.12), (u, 1.1, 0.3), 0.012, 5)
    # 鍋掛けの棒と吊るした鍋、お玉
    f.cyl(STEEL, (0.5, 1.7, D - PART - 0.1), (7.0, 1.7, D - PART - 0.1), 0.014, 5)
    for k in range(6):
        u = 0.9 + k * 1.0
        pot(f, u, 1.25, D - PART - 0.12, rnd.choice((0.14, 0.18, 0.2)), 0.18, False)
        f.cyl(STEEL, (u, 1.43, D - PART - 0.12), (u, 1.7, D - PART - 0.1), 0.004, 4)
    # 献立表（閉院の週）
    f.box("ho_b1_menu", (5.4, 6.4), (1.0, 2.0), (D - PART - 0.012, D - PART - 0.004))
    # 床の排水溝
    f.box("ho_b1_grate", (0.8, 22.8), (0.0, 0.004), (2.2, 2.45))
    # 大きなお釜（炊飯器）と、床に落ちた盆
    f.cyl(STAIN, (7.6, 0.0, 5.3), (7.6, 0.9, 5.3), 0.4, 10)
    f.cyl("ho_debris", (7.6, 0.9, 5.3), (7.6, 0.91, 5.3), 0.34, 10)
    for _ in range(5):
        f.tilted("ho_stainless", (rnd.uniform(1, 22), 0.01, rnd.uniform(1, 5.5)), (0.4, 0.02, 0.3), (0, rnd.uniform(0, 180), 0))
    # 配膳車が出口の前に溜まっている
    serve_cart(f, 14.9, 5.6, 8)
    serve_cart(f, 15.6, 5.2, -12, trays=False)
    # 天井の配管、ダクト、器具
    ceiling_pipes(ctx, [(1.2, 0.3, 0.07, "ho_b1_pipe_w"), (1.6, 0.35, 0.04, "ho_b1_pipe_g"), (5.2, 0.28, 0.05, "ho_b1_pipe_y"),
                        (5.6, 0.34, 0.1, "ho_b1_pipe_w")], along="u")
    f.box("ho_steel_white", (0.5, W - 0.5), (slab - 0.9, slab - 0.35), (3.4, 4.0))
    for k in range(6):
        u = 2.0 + k * 4.0
        hanger(f, u, 3.7, slab, slab - 0.9)
        lamp_tubes(ctx, u + 1.6, 1.8 if k % 2 else 4.6)
    papers(f, (1.0, 22.0), (1.0, 5.8), 4, material="ho_chart")
    missing_tiles(f, (PART, W - PART), (0, D - PART), 6, 1)


@shell.room(name="配膳車", floor="B1F", maps=("b1",))
def serve_room(ctx):
    ctx.open = True
    ctx.door_state = "open"
    f, W, D = ctx.f, ctx.W, ctx.D
    hang_plate(ctx, "serve", 3.0)
    # 配膳 EV の扉（昇降路は壁の中）
    f.box("ho_steel_white", (0.4, 2.4), (0.0, 3.0), (0.2, 2.2))
    f.box("ho_steel_sash", (0.65, 1.3), (0.0, 2.1), (2.2, 2.23))
    f.box("ho_steel_sash", (1.3, 1.95), (0.0, 2.1), (2.2, 2.23))
    f.box("ho_stainless", (1.3 - 0.01, 1.3 + 0.01), (0.0, 2.1), (2.23, 2.24))
    f.box("ho_stainless", (0.5, 0.58), (1.0, 1.3), (2.2, 2.24))
    f.tilted("ho_b1_plate_serve", (1.4, 2.4, 2.24), (0.5, 0.25, 0.01))
    # 配膳車の列
    for k in range(5):
        serve_cart(f, 3.0 + (k % 3) * 0.95, 0.7 + (k // 3) * 1.4 if k < 3 else 4.0 + (k - 3) * 0.9, rnd.uniform(-8, 8), trays=rnd.random() < 0.6)
    serve_cart(f, 4.6, 5.0, 100)
    serve_cart(f, 1.3, 4.5, 35, trays=False)
    papers(f, (1.0, 5.0), (1.0, 5.8), 4)
    f.box("ho_b1_grate", (0.6, 5.2), (0.0, 0.004), (3.4, 3.65))
    missing_tiles(f, (PART, W - PART), (0, D - PART), 3, 1)


@shell.room(name="食器洗浄", floor="B1F", maps=("b1",))
def dish_room(ctx):
    ctx.open = True
    ctx.door_state = "open"
    ctx.ceiling = "none"
    ctx.fixtures = False
    f, W, D, slab = ctx.f, ctx.W, ctx.D, ctx.slab
    hang_plate(ctx, "dish", 1.4)
    # トンネル型の食器洗浄機（3 つのモジュール）
    for k in range(3):
        u0 = 5.5 + k * 1.8
        f.box(STAIN, (u0, u0 + 1.76), (0.0, 1.6), (0.4, 1.3))
        f.box("ho_steel_white", (u0 + 0.4, u0 + 1.4), (1.6, 1.7), (0.5, 1.2))
    f.box(STAIN, (5.5, 10.9), (0.85, 0.9), (1.3, 1.5))
    # 食器の籠と皿
    table(f, 1.5, 4.5, 1.6, 2.3, h=0.8)
    for k in range(5):
        f.cyl("ho_porcelain", (1.8 + k * 0.5, 0.82, 1.95), (1.8 + k * 0.5, 0.82 + rnd.uniform(0.1, 0.3), 1.95), 0.12, 8)
    levels = (0.2, 0.7, 1.2, 1.7)
    rack(f, (W - 0.6, W - PART), (0.8, 5.6), levels)
    for y in levels:
        for k in range(6):
            f.cyl("ho_porcelain", (W - 0.3, y + 0.015, 1.0 + k * 0.75), (W - 0.3, y + 0.015 + rnd.uniform(0.1, 0.35), 1.0 + k * 0.75), 0.13, 8)
    ceiling_pipes(ctx, [(1.0, 0.35, 0.06, "ho_b1_pipe_w"), (5.4, 0.3, 0.04, "ho_b1_pipe_g")], along="u")
    f.box("ho_b1_grate", (0.6, W - 0.6), (0.0, 0.004), (3.4, 3.65))
    missing_tiles(f, (PART, W - PART), (0, D - PART), 3, 1)


# ================= 機械室、中央診療棟 =================
def autoclave(f, u, v, w=1.5, d=1.1, h=2.0, face="+v"):
    # 高圧蒸気滅菌器。正面（円い扉）は face の向き。背を壁に付けて置く
    f.box("ho_steel_white", (u - w / 2, u + w / 2), (0.1, h), (v, v + d))
    f.box("ho_steel_sash", (u - w / 2 + 0.08, u - w / 2 + 0.16), (0, 0.1), (v + 0.1, v + d - 0.1))
    f.box("ho_steel_sash", (u + w / 2 - 0.16, u + w / 2 - 0.08), (0, 0.1), (v + 0.1, v + d - 0.1))
    f.cyl(STAIN, (u, 1.0, v + d), (u, 1.0, v + d + 0.06), 0.46, 14)
    f.cyl("ho_steel_sash", (u, 1.0, v + d + 0.06), (u, 1.0, v + d + 0.1), 0.38, 14)
    f.cyl("ho_red", (u + 0.45, 1.0, v + d + 0.1), (u + 0.62, 1.0, v + d + 0.1), 0.03, 6)
    f.box(STAIN, (u - 0.5, u + 0.5), (1.6, 1.85), (v + d, v + d + 0.04))
    f.cyl("ho_porcelain", (u - 0.25, 1.72, v + d + 0.04), (u - 0.25, 1.72, v + d + 0.07), 0.07, 10)
    f.cyl("ho_porcelain", (u + 0.25, 1.72, v + d + 0.04), (u + 0.25, 1.72, v + d + 0.07), 0.07, 10)
    f.cyl("ho_b1_pipe_w", (u - 0.5, h, v + 0.3), (u - 0.5, h + 1.4, v + 0.3), 0.045, 5)


def autoclave_h(f, u, v, length=2.0, d=1):
    # 横置きの円筒の高圧蒸気滅菌器。窓の下に収まる高さ。扉は d の向き（+1 で +u）の端
    r, y = 0.52, 0.95
    u0, u1 = (u, u + length) if d > 0 else (u - length, u)
    f.cyl("ho_steel_white", (u0, y, v), (u1, y, v), r, 12)
    for uu in (u0 + 0.25, u1 - 0.25):
        f.box("ho_steel_sash", (uu - 0.06, uu + 0.06), (0.0, 0.5), (v - 0.5, v + 0.5))
    e = u1 if d > 0 else u0
    f.cyl(STAIN, (e, y, v), (e + 0.09 * d, y, v), 0.56, 12)
    f.cyl("ho_steel_sash", (e + 0.09 * d, y, v), (e + 0.12 * d, y, v), 0.42, 12)
    for k in range(4):
        a = k * 1.5708
        f.cyl(STAIN, (e + 0.12 * d, y + 0.42 * math.cos(a), v + 0.42 * math.sin(a)), (e + 0.12 * d, y - 0.42 * math.cos(a), v - 0.42 * math.sin(a)), 0.012, 4) if k < 2 else None
    f.cyl("ho_red", (e + 0.12 * d, y, v), (e + 0.2 * d, y, v), 0.03, 6)
    f.box("ho_steel_white", (e - 0.3 * d - 0.15, e - 0.3 * d + 0.15) if True else (0, 0), (1.3, 1.5), (v + 0.45, v + 0.6))
    f.cyl("ho_porcelain", (e - 0.3 * d, 1.42, v + 0.6), (e - 0.3 * d, 1.42, v + 0.64), 0.07, 10)
    f.cyl("ho_b1_pipe_w", ((u0 + u1) / 2, y + r, v), ((u0 + u1) / 2, 2.6, v), 0.04, 5)


def drum(f, u, y, v, n=3):
    # 滅菌ドラム（穴あきの胴の円筒缶）を重ねる
    for k in range(n):
        f.cyl(STAIN, (u, y + k * 0.27, v), (u, y + k * 0.27 + 0.25, v), 0.19, 10)
        f.cyl("ho_steel_sash", (u, y + k * 0.27 + 0.1, v), (u, y + k * 0.27 + 0.13, v), 0.195, 10)


def pack_rack(f, us, vs, levels):
    rack(f, us, vs, levels)
    uc = (us[0] + us[1]) / 2
    for y in levels:
        v = vs[0] + 0.2
        while v < vs[1] - 0.2:
            if rnd.random() < 0.75:
                n = rnd.randint(1, 3)
                f.tilted(rnd.choice(("ho_curtain", "ho_curtain", "ho_porcelain")), (uc, y + 0.015 + 0.05 * n, v), (0.4, 0.1 * n, 0.4), (0, rnd.uniform(-4, 4), 0))
            v += 0.46


@shell.room(name="機械室", floor="B1F", maps=("b1",))
def machine_room(ctx):
    # 閉じた設備の部屋のはずだが、中央診療棟への戸があるので通り抜けられる。廊下側に口をあける
    ctx.open = True
    ctx.door_state = "open"
    ctx.ceiling = "none"
    ctx.fixtures = False
    f, W, D, slab = ctx.f, ctx.W, ctx.D, ctx.slab
    open_wall(ctx, "v0", 4.2, 5.6)
    for u, side in ((4.15, 0), (5.6, 1)):
        f.box("ho_wood", (u, u + 0.05), (0, 2.1), (-PART - 0.02, PART + 0.02))
    f.box("ho_wood", (4.15, 5.65), (2.1, 2.16), (-PART - 0.02, PART + 0.02))
    # 温水槽（保温巻き）と膨張タンク、ポンプ
    f.cyl("ho_b1_pipe_w", (9.0, 0.0, 1.8), (9.0, 2.5, 1.8), 0.8, 12)
    f.cyl("ho_b1_pipe_w", (9.0, 0.0, 4.2), (9.0, 2.1, 4.2), 0.6, 12)
    f.cyl(STEEL, (7.2, 0.5, 0.8), (7.2, 0.5, 5.6), 0.07, 6)
    f.cyl("ho_b1_pipe_g", (7.5, 1.8, 0.8), (7.5, 1.8, 5.6), 0.05, 5)
    for v in (3.0,):
        f.cyl("ho_steel_sash", (6.7, 0.35, v), (7.2, 0.35, v), 0.16, 8)
        f.box("ho_steel_white", (7.0, 7.3), (0.0, 0.1), (v - 0.2, v + 0.2))
    f.box("ho_steel_sash", (10.4, 11.7), (0.0, 1.9), (0.5, 1.4))      # 制御盤
    f.box("ho_steel_white", (10.4, 11.7), (1.9, 2.0), (0.5, 1.4))
    ceiling_pipes(ctx, [(1.0, 0.3, 0.07, "ho_b1_pipe_w"), (1.5, 0.3, 0.04, "ho_b1_pipe_y"), (5.6, 0.32, 0.09, "ho_b1_pipe_w")], along="u")
    missing_tiles(f, (PART, W - PART), (0, D - PART), 2, 0)


@shell.room(name="階段5", floor="B1F", maps=("b1",))
def stair5(ctx):
    ctx.open = True


@shell.room(name="中材リフト", floor="B1F", maps=("b1",))
def cssd_lift(ctx):
    ctx.open = True
    ctx.door_state = "open"
    f, W, D, slab = ctx.f, ctx.W, ctx.D, ctx.slab
    hang_plate(ctx, "lift", 3.0)
    # 昇降路の口: 手前の壁に高さ 2.0 の口があき、折りたたみの鉄格子が半分ひらく。上は手術部まで続く
    x0, x1, vf = 2.0, 5.0, 3.0
    f.box("ho_wall_up", (x0, 2.7), (0.0, slab), (0.1, vf))
    f.box("ho_wall_up", (4.3, x1), (0.0, slab), (0.1, vf))
    f.box("ho_wall_up", (2.7, 4.3), (2.1, slab), (0.1, vf))
    f.box("ho_steel_sash", (2.64, 2.7), (0.0, 2.1), (vf, vf + 0.04))
    f.box("ho_steel_sash", (4.3, 4.36), (0.0, 2.1), (vf, vf + 0.04))
    f.box("ho_steel_sash", (2.64, 4.36), (2.1, 2.16), (vf, vf + 0.04))
    for k in range(5):
        u = 2.72 + k * 0.09
        f.cyl("ho_steel_sash", (u, 0.0, vf + 0.04), (u + 0.04, 2.1, vf + 0.1), 0.01, 4)
    f.box("ho_stainless", (3.5, 3.6), (1.0, 1.25), (vf + 0.04, vf + 0.07))
    f.tilted("ho_b1_plate_lift", (3.5, 2.5, vf + 0.02), (0.8, 0.4, 0.01))
    f.area("リフトの口", (2.7, 4.3), (0.0, 2.1), (vf, vf + 0.6))
    # 手前に台車が残っている
    cart(f, 1.2, 4.0, 15, mat=STAIN)
    papers(f, (0.8, 5.0), (3.4, 4.8), 3)
    missing_tiles(f, (PART, W - PART), (0, D - PART), 2, 0)


@shell.room(name="器材庫", floor="B1F", maps=("b1",))
def kizai(ctx):
    ctx.open = False
    hang_plate(ctx, "kizai", 2.8)


@shell.room(name="中央材料室", floor="B1F", maps=("b1",))
def cssd(ctx):
    ctx.open = True
    ctx.door_state = "open"
    ctx.wet = 0.25
    f, W, D, slab = ctx.f, ctx.W, ctx.D, ctx.slab
    hang_plate(ctx, "cssd", 8.8)
    # 西の高窓の側（光が届く）: 滅菌器 2 台
    autoclave_h(f, 0.1, 2.3)
    autoclave_h(f, 0.1, 8.2)
    # 包装台とドラム
    for u0, v0 in ((1.6, 4.2), (1.6, 6.2), (6.6, 3.6)):
        table(f, u0, u0 + 2.4, v0, v0 + 1.0, h=0.88)
        f.box("ho_curtain", (u0 + 0.2, u0 + 0.8), (0.9, 1.0), (v0 + 0.2, v0 + 0.8))
        f.box("ho_porcelain", (u0 + 1.0, u0 + 1.6), (0.9, 0.98), (v0 + 0.2, v0 + 0.7))
    drum(f, 5.4, 0.0, 5.0)
    drum(f, 5.9, 0.0, 5.3, 2)
    drum(f, 6.0, 0.0, 6.5, 3)
    # 洗浄用の流し
    f.box("ho_porcelain", (0.1, 0.8), (0.75, 0.9), (8.2, 9.8))
    f.box("ho_baseboard", (0.2, 0.28), (0.0, 0.75), (8.3, 8.4))
    f.cyl(STAIN, (0.2, 0.9, 9.0), (0.2, 1.2, 9.0), 0.015, 5)
    # 清潔な棚（北の壁に沿って）
    rack(f, (8.0, 14.0), (0.1, 0.5), (0.15, 0.65, 1.15, 1.65), along="u")
    for y in (0.15, 0.65, 1.15, 1.65):
        u = 8.2
        while u < 13.8:
            if rnd.random() < 0.8:
                n = rnd.randint(1, 3)
                f.tilted(rnd.choice(("ho_curtain", "ho_curtain", "ho_porcelain")), (u + 0.2, y + 0.015 + 0.05 * n, 0.3), (0.4, 0.1 * n, 0.36), (0, rnd.uniform(-4, 4), 0))
            u += 0.46
    # 台車
    cart(f, 10.0, 6.0, 25, mat=STAIN)
    cart(f, 12.0, 4.5, -15, mat=STAIN, load=False)
    cart(f, 14.0, 7.5, 70, mat=STAIN)
    # 床に散った器械の紙と包み
    papers(f, (1.0, 16.0), (2.0, 9.5), 6)
    for _ in range(4):
        f.tilted("ho_curtain", (rnd.uniform(2, 15), 0.04, rnd.uniform(2, 9.5)), (0.4, 0.08, 0.4), (0, rnd.uniform(0, 90), 0))
    missing_tiles(f, (PART, W - PART), (0, D - PART), 6, 1)


@shell.room(name="滅菌室", floor="B1F", maps=("b1",))
def sterilizing(ctx):
    ctx.open = True
    ctx.door_state = "open"
    f, W, D, slab = ctx.f, ctx.W, ctx.D, ctx.slab
    hang_plate(ctx, "steril", 2.8)
    # 大型の滅菌器が 2 台。窓（西）に近い側
    autoclave_h(f, W - 0.1, 1.2, d=-1)
    autoclave_h(f, W - 0.1, 3.3, d=-1)
    table(f, 4.4, 6.8, 2.6, 3.4, h=0.88)
    drum(f, 5.0, 0.9, 3.0, 2)
    cart(f, 3.0, 3.3, 10, mat=STAIN)
    papers(f, (1.0, 11.0), (1.0, 4.2), 4)
    missing_tiles(f, (PART, W - PART), (0, D - PART), 3, 1)
