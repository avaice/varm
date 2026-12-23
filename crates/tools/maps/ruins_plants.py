#!/usr/bin/env python3
# 廃墟のマップの、庭の木、壁のつた、崩れた天井から垂れるつるを、ruins.json に書き込む。ほかの立体には触らない
#   cd crates/tools/maps; python3 ruins_plants.py
# 葉は、材質（materials.json の ru_maple、ru_ivy、ru_vine）の枝先として、焼き込みのときに散らす。しだは ru_garden の枝先
import json
import math
import os
import random
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from varm_map import HERE, Map

PLANTS = {"ru_maple", "ru_bark", "ru_ivy", "ru_vine"}
# 庭木の場所と、枝の広がり（m）
TREES = [(5, -7, 3), (10, -9, 2), (15, -6, 3), (68, -6, 2), (73, -4, 3), (81, -8, 3), (86, -10, 2), (91, -12, 2),
         (3, -60, 3), (9, -64, 2), (12, -71, 4), (18, -69, 2), (89, -57, 3), (94, -53, 2), (76, -65, 3), (80, -68, 2),
         (53, -74, 2), (60, -70, 3), (58, -37, 1.7), (69, -52, 2), (60, -53, 1.5), (69, -36, 1.5)]
m = Map("ruins")


# もみじ。平たい枝の層が、互い違いに重なる。葉の茂みは高さ 2.7 m より上で、弾と視線をさえぎる
def maple(x, z, reach):
    rng = random.Random(f"{x} {z}")
    fork = (x + rng.uniform(-0.16, 0.16), 2.3, z + rng.uniform(-0.16, 0.16))
    m.cone("ru_bark", (x, 0, z), fork, 0.32, 0.17, 9, rng.uniform(0, 360))
    spin, count = rng.uniform(0, math.tau), 4 if reach < 2.5 else 5
    m.lump("ru_maple", (fork[0], 4.55, fork[2]), (reach * 0.50, 0.52, reach * 0.50), rng.uniform(0, 360), rng.uniform(-6, 6), seed=rng.randrange(1 << 30))
    for i in range(count):
        way, high = spin + i * math.tau * 0.4 + rng.uniform(-0.25, 0.25), 3.20 + 0.98 * i / (count - 1) + rng.uniform(-0.08, 0.08)
        far, size = reach * rng.uniform(0.50, 0.62), reach * rng.uniform(0.38, 0.50)
        at = (fork[0] + far * math.cos(way), high, fork[2] + far * math.sin(way))
        m.lump("ru_maple", at, (size, rng.uniform(0.34, 0.44), size), rng.uniform(0, 360), rng.uniform(-9, 9), seed=rng.randrange(1 << 30))
        with m.dressing():
            low = [a + (b - a) * -0.05 for a, b in zip(fork, at)]
            middle = (fork[0] + 0.45 * (at[0] - fork[0]), fork[1] + 0.68 * (high - fork[1]), fork[2] + 0.45 * (at[2] - fork[2]))
            m.cone("ru_bark", low, middle, 0.105, 0.07, 6)
            m.cone("ru_bark", [a + (b - a) * -0.06 for a, b in zip(middle, at)], at, 0.07, 0.03, 5)


# へこみのない外側の形
def hull(points):
    def half(points):
        out = []
        for p in points:
            while len(out) > 1 and (out[-1][0] - out[-2][0]) * (p[1] - out[-2][1]) - (out[-1][1] - out[-2][1]) * (p[0] - out[-2][0]) <= 1e-6:
                out.pop()
            out.append(p)
        return out[:-1]
    points = sorted(points)
    return half(points) + half(points[::-1])


# 壁をはう、つた。side は壁の向き（"+x" など）、plane は壁の面の座標、points は壁に沿った座標と高さ。
# 塊のまわりへ、先の細い枝が伸びる。床から生えたものは上と横へ、上から垂れたものは下へ
def ivy(side, plane, points, thick=0.07, top=4.5):
    rng = random.Random(f"{side} {plane} {points[0]}")
    out = 1 if side[0] == "+" else -1
    at = (lambda a, y, d: (plane + out * d, y, a)) if side[1] == "x" else (lambda a, y, d: (a, y, plane + out * d))

    def slab(points, thick):
        points = hull(points)
        count = len(points)
        m.convex("ru_ivy", [at(a, y, d) for d in (-0.01, thick) for a, y in points],
                 [tuple(range(count)), tuple(range(count, count * 2))] + [(i, (i + 1) % count, count + (i + 1) % count, count + i) for i in range(count)])

    ca, cy = (sum(p[k] for p in points) / len(points) for k in (0, 1))
    grown = min(y for _, y in points) < 0.1
    # 塊は、少し縮めて、でこぼこにする。塀の上まで届いたものは、上の面と重ならないように、少し越えさせる
    core = [(ca + (a - ca) * k, y if y < 0.1 else top + 0.04 if y >= top - 0.01 else cy + (y - cy) * k) for a, y in points for k in (rng.uniform(0.70, 0.92),)]
    with m.dressing():
        slab(core, thick)
        for i in range(9):
            t = (i + rng.uniform(0.2, 0.8)) / 9 * len(core)
            (a0, y0), (a1, y1) = core[int(t)], core[(int(t) + 1) % len(core)]
            a, y = a0 + (a1 - a0) * (t % 1), y0 + (y1 - y0) * (t % 1)
            if y < 0.5 or y > top - 0.1:
                continue
            # 向きは、塊の外へ、上か下へ寄せる
            way = math.atan2(y - cy + (1.1 if grown else -1.3), a - ca) + rng.uniform(-0.35, 0.35)
            long, wide = rng.uniform(0.7, 1.7), rng.uniform(0.16, 0.28)
            c, s = math.cos(way), math.sin(way)
            a, y = a - c * 0.3, y - s * 0.3
            end = min(long + 0.3, (top - 0.02 - y) / s if s > 0.05 else 9, (y - 0.05) / -s if s < -0.05 else 9)
            if end > 0.6:
                slab([(a - s * wide, y + c * wide), (a + s * wide, y - c * wide), (a + c * end + s * 0.04, y + s * end - c * 0.04), (a + c * end - s * 0.04, y + s * end + c * 0.04)], thick - 0.012 - 0.004 * i)


# 天井の端から垂れるつる
def vine(x, y, z, long, seed):
    rng = random.Random(seed)
    points = [(x, y, z)]
    while y - points[-1][1] < long:
        a, b, c = points[-1]
        points.append((a + rng.uniform(-0.07, 0.07), b - rng.uniform(0.38, 0.55), c + rng.uniform(-0.07, 0.07)))
    with m.dressing():
        for i, (a, b) in enumerate(zip(points, points[1:])):
            wide = lambda k: 0.055 - 0.04 * k / (len(points) - 1)
            m.cone("ru_vine", a, b, wide(i), wide(i + 1), 5, rng.uniform(0, 360))


for tree in TREES:
    maple(*tree)

# 噴水の中庭。西の壁は、1 階から 2 階の壁へ登る
ivy("+x", 56.12, [(-41.6, 0.0), (-39.9, 0.0), (-38.3, 1.9), (-37.6, 3.9), (-38.7, 5.1), (-41.4, 4.9), (-43.0, 3.3), (-42.7, 1.3)])
ivy("+x", 56.12, [(-41.3, 4.4), (-38.6, 4.4), (-37.5, 6.0), (-38.2, 7.7), (-39.6, 8.3), (-41.0, 7.0), (-41.9, 5.5)], 0.085, 9.2)
ivy("+x", 56.12, [(-46.6, 0.0), (-45.2, 0.0), (-44.2, 1.7), (-44.6, 3.0), (-45.9, 3.4), (-46.8, 1.9)], 0.06)
ivy("-x", 71.88, [(-49.9, 0.0), (-48.2, 0.0), (-46.4, 1.7), (-45.6, 3.6), (-46.6, 4.4), (-49.4, 4.4), (-50.8, 2.9), (-50.7, 1.2)])
ivy("-x", 71.88, [(-45.2, 4.9), (-42.4, 4.9), (-41.6, 6.3), (-42.3, 8.2), (-43.8, 8.9), (-45.4, 7.6), (-45.9, 6.0)], 0.085, 9.2)
ivy("+z", -55.88, [(60.2, 4.5), (62.1, 1.9), (63.4, 1.0), (64.3, 1.8), (66.4, 4.5)])
ivy("+z", -55.88, [(66.0, 4.5), (67.9, 2.7), (69.4, 2.4), (71.8, 3.1), (71.8, 4.5)], 0.06)
ivy("+z", -55.88, [(56.2, 0.0), (57.7, 0.0), (58.5, 1.6), (58.1, 3.1), (56.8, 3.9), (56.2, 3.6)], 0.06)
# 北の庭の、長い壁
ivy("+z", -15.88, [(58.6, 0.0), (60.4, 0.0), (62.0, 1.6), (62.9, 3.4), (62.2, 4.5), (58.9, 4.5), (57.6, 3.2), (57.7, 1.4)])
ivy("+z", -15.88, [(67.2, 4.5), (68.6, 2.8), (70.1, 2.1), (71.0, 3.0), (72.6, 4.5)])
ivy("+z", -15.88, [(75.4, 0.0), (76.8, 0.0), (78.6, 1.9), (78.9, 3.6), (77.2, 4.3), (75.6, 3.2), (74.9, 1.5)], 0.06)
# 玄関の庭
ivy("-z", -68.12, [(28.4, 0.0), (30.0, 0.0), (31.5, 1.8), (31.9, 3.7), (30.8, 4.5), (28.0, 4.5), (26.6, 3.0), (27.0, 1.2)])
ivy("+z", -77.88, [(27.8, 4.5), (29.4, 2.6), (31.2, 1.8), (32.5, 2.7), (33.6, 4.5)])
ivy("+z", -77.88, [(39.6, 0.0), (41.5, 0.0), (43.4, 1.5), (44.2, 3.4), (43.2, 4.5), (39.7, 4.5), (38.2, 3.2), (38.4, 1.4)])
ivy("+x", 24.12, [(-75.8, 0.0), (-74.6, 0.0), (-73.3, 1.7), (-73.0, 3.6), (-74.2, 4.5), (-76.4, 4.4), (-77.3, 2.9), (-76.9, 1.1)])
ivy("-x", 45.88, [(-77.8, 0.0), (-75.7, 0.0), (-74.4, 1.5), (-74.0, 3.1), (-75.3, 4.5), (-77.8, 4.5)])

# 天井の崩れた 3 か所
for x, y, z, long in ((95.05, 9.5, -24.9, 1.15), (95.25, 9.5, -24.4, 0.8), (95.15, 9.5, -25.4, 0.6), (12.2, 4.72, -34.8, 1.2), (12.35, 4.72, -35.3, 0.8), (12.15, 4.72, -35.7, 1.0),
                      (50.15, 4.72, -48.8, 1.4), (50.05, 4.72, -49.3, 0.9), (50.2, 4.72, -49.8, 1.2)):
    vine(x, y, z, long, f"{x} {z}")


# 立体を 1 行に 1 つずつ、元のファイルと同じ書き方で書く
def text(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def lines(values):
    return "[" + ",\n".join(text(value) for value in values) + "]"


path = os.path.join(HERE, "ruins.json")
with open(path, encoding="utf-8") as file:
    level = json.load(file)
trunk = lambda s: s["type"] == "cylinder" and s["material"] == "ru_walnut" and s["radius"] == 0.32 and s["to"][1] == 3
level["solids"] = [s for s in level["solids"] if s.get("material") not in PLANTS and not trunk(s)] + m.solids
level["decor"] = m.decor
parts = []
for key, value in level.items():
    if key == "spawns":
        body = "{" + ",".join(text(team) + ":" + lines(places) for team, places in value.items()) + "}"
    else:
        body = lines(value) if key in ("sites", "solids", "decor") else text(value)
    parts.append(text(key) + ":" + body)
with open(path, "w", encoding="utf-8") as file:
    file.write("{" + ",".join(parts) + "}\n")
print("木", len(TREES), "立体", len(m.solids), "飾り", len(m.decor))
