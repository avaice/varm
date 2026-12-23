# VARM のマップを Python で書くための部品。書式は FORMAT.md
#   import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
#   from varm_map import Map
#   m = Map("harbor2")
#   m.space("street", (-20, 20), (-30, -10), ground="asphalt")
#   m.box("brick", (-20, -19.7), (0, 4), (-30, -10))
#   m.spawn("attack", (0, 0, -28), 0) ...
#   m.write()                 crates/tools/maps/<名前>.json
#   m.plan()                  docs/<名前>-layout.svg（平面図）
# 東が +x、北が +z、上が +y。長さは m。yaw は度で、0 が +z、90 が +x
from contextlib import contextmanager
import itertools
import json
import math
import os
import random

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "../../.."))
SIDES = ("+x", "-x", "+z", "-z")


def r(v):
    return round(v, 4)


def span(a):
    lo, hi = a
    if lo >= hi:
        raise ValueError(f"小さい方を先に書く: {a}")
    return lo, hi


# 塊の元にする、正多面体の面の向き。どの角にも 3 枚の面が集まる形なので、少しずつずらしても、短い辺ができにくい
_A, _B, _C = 0.525731, 0.850651, 3 ** -0.5
FACETS = {
    4: [(_C, _C, _C), (_C, -_C, -_C), (-_C, _C, -_C), (-_C, -_C, _C)],
    6: [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)],
    12: [p for s, t in itertools.product((-1, 1), repeat=2) for p in ((0, s * _A, t * _B), (s * _A, t * _B, 0), (t * _B, 0, s * _A))],
}


# 平面で切り出した、丸い塊の角と面。面は必ず平らになる
def lump(reach, turn, tilt, sides, seed, rough):
    rng = random.Random(seed)
    dot = lambda a, b: sum(x * y for x, y in zip(a, b))
    cross = lambda a, b: (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])
    for _ in range(200):
        # 向きを、でたらめに回してから、少しずつずらす
        q = [rng.gauss(0, 1) for _ in range(4)]
        size = sum(v * v for v in q) ** 0.5
        w, x, y, z = (v / size for v in q)
        spin = ((1 - 2 * (y * y + z * z), 2 * (x * y - w * z), 2 * (x * z + w * y)), (2 * (x * y + w * z), 1 - 2 * (x * x + z * z), 2 * (y * z - w * x)), (2 * (x * z - w * y), 2 * (y * z + w * x), 1 - 2 * (x * x + y * y)))
        planes = []
        for way in FACETS[sides]:
            way = [dot(row, way) + rng.gauss(0, rough) for row in spin]
            size = dot(way, way) ** 0.5
            planes.append(([v / size for v in way], rng.uniform(1 - rough, 1 + rough * 0.4) * (0.5 if sides == 4 else 1)))
        corners, faces = [], [[] for _ in planes]
        for (i, (a, d)), (j, (b, e)), (k, (c, f)) in itertools.combinations(enumerate(planes), 3):
            volume = dot(a, cross(b, c))
            if abs(volume) < 1e-6:
                continue
            p = [(d * u + e * v + f * w) / volume for u, v, w in zip(cross(b, c), cross(c, a), cross(a, b))]
            if all(dot(way, p) < far + 1e-9 for way, far in planes):
                for face in (i, j, k):
                    faces[face].append(len(corners))
                corners.append(p)
        # 尖りすぎた角や、短すぎる辺のある形は、作り直す
        close = min((math.dist(p, q) for p, q in itertools.combinations(corners, 2)), default=0)
        if corners and close > 0.16 and max(math.hypot(*p) for p in corners) < (1.45 if sides > 6 else 2.1) and all(len(face) > 2 for face in faces):
            break
    else:
        raise ValueError(f"塊を作れない: sides {sides}, seed {seed}")
    for (way, _), face in zip(planes, faces):                # 面のまわりを回る順に並べる
        middle = [sum(corners[i][n] for i in face) / len(face) for n in range(3)]
        side = [a - b for a, b in zip(corners[face[0]], middle)]
        other = cross(way, side)
        face.sort(key=lambda i: math.atan2(dot([a - b for a, b in zip(corners[i], middle)], other), dot([a - b for a, b in zip(corners[i], middle)], side)))
    (sin, cos), (dip, flat) = ((math.sin(math.radians(v)), math.cos(math.radians(v))) for v in (turn, tilt))
    points = []
    for p in corners:
        x, y, z = (v * k for v, k in zip(p, reach))
        x, y = x * flat - y * dip, x * dip + y * flat
        points.append((x * cos + z * sin, y, z * cos - x * sin))
    return points, faces


class Map:
    def __init__(self, name):
        self.name = name
        self.sun = None
        self.sky = {"horizon": [1.4, 1.6, 1.9], "zenith": [0.5, 0.8, 1.5]}
        self.areas = []
        self.spawns = {"attack": [], "defend": []}
        self.sites = []
        self.links = []
        self.steam = []
        self.strings = []  # 飾りの電球
        self.wear = None  # 汚れの濃さ
        self.gloss = {}  # このマップでだけ変えるつや {材質: 値}
        self.shine = {}  # このマップでだけ変える、材質が自分で光る強さ {材質: 値}
        self.solids = []
        self.decor = []  # 見えるだけの飾り。当たり判定はない
        self.notes = []  # 平面図に書く文字 (文字, x, z)
        self.routes = []  # 平面図に書く道 (側, [(x, z), ...])

    # 全体
    # extra は、sky に足す項目（cloud、haze、dust、snow）
    def light(self, sun=None, color=(8, 7, 5.6), horizon=(1.4, 1.6, 1.9), zenith=(0.5, 0.8, 1.5), glow=None, **extra):
        self.sun = {"direction": list(sun), "color": list(color)} if sun else None
        self.sky = {"horizon": list(horizon), "zenith": list(zenith)}
        if glow:
            self.sky["glow"] = list(glow)
        self.sky.update(extra)

    def area(self, name, x, y, z):
        (x0, x1), (y0, y1), (z0, z1) = span(x), span(y), span(z)
        self.areas.append({"name": name, "min": [r(x0), r(y0), r(z0)], "max": [r(x1), r(y1), r(z1)]})

    # 人のいる空間。床を張り、areas に足す
    def space(self, name, x, z, ground=None, floor=0.0, top=None, thick=0.3):
        self.area(name, x, (floor - 0.5, top if top is not None else floor + 12.0), z)
        if ground:
            self.box(ground, x, (floor - thick, floor), z)

    def spawn(self, team, at, yaw):
        self.spawns[team].append({"at": [r(v) for v in at], "yaw": r(yaw)})

    def site(self, name, x, y, z):
        (x0, x1), (y0, y1), (z0, z1) = span(x), span(y), span(z)
        self.sites.append({"name": name, "min": [r(x0), r(y0), r(z0)], "max": [r(x1), r(y1), r(z1)]})

    def link(self, name, x, y, z):
        (x0, x1), (y0, y1), (z0, z1) = span(x), span(y), span(z)
        self.links.append({"name": name, "min": [r(x0), r(y0), r(z0)], "max": [r(x1), r(y1), r(z1)]})

    # 立体
    def box(self, material, x, y, z, rotate=None, panel=None):
        (x0, x1), (y0, y1), (z0, z1) = span(x), span(y), span(z)
        solid = {"type": "box", "material": material, "min": [r(x0), r(y0), r(z0)], "max": [r(x1), r(y1), r(z1)]}
        if rotate:
            solid["rotate"] = [r(v) for v in rotate]
        if panel:
            side, face = panel
            assert side in SIDES, side
            solid["panel"] = {"side": side, "material": face}
        self.solids.append(solid)

    def ramp(self, material, x, y, z, up):
        assert up in SIDES, up
        (x0, x1), (y0, y1), (z0, z1) = span(x), span(y), span(z)
        self.solids.append({"type": "ramp", "material": material, "min": [r(x0), r(y0), r(z0)], "max": [r(x1), r(y1), r(z1)], "up": up})

    # 段の高さが 0.35 未満になる数を、自分で決める
    def stairs(self, material, x, y, z, up, steps=None):
        assert up in SIDES, up
        (x0, x1), (y0, y1), (z0, z1) = span(x), span(y), span(z)
        steps = steps or math.ceil((y1 - y0) / 0.21)
        if (y1 - y0) / steps >= 0.35:
            raise ValueError(f"1 段が 0.35 m 以上になる: {(y1 - y0) / steps:.2f}")
        self.solids.append({"type": "stairs", "material": material, "min": [r(x0), r(y0), r(z0)], "max": [r(x1), r(y1), r(z1)], "up": up, "steps": steps})

    def cylinder(self, material, start, end, radius, sides=12):
        self.solids.append({"type": "cylinder", "material": material, "from": [r(v) for v in start], "to": [r(v) for v in end], "radius": r(radius), "sides": sides})

    # 角の立った円錐（木の枝の段、傘など）。top は end の側の半径で、0 なら尖る。turn は軸のまわりに回す角度
    def cone(self, material, start, end, radius, top=0.0, sides=12, turn=0.0):
        self.solids.append({"type": "cone", "material": material, "from": [r(v) for v in start], "to": [r(v) for v in end], "radius": r(radius), "top": r(top), "sides": sides, "turn": r(turn)})

    # へこみのない立体。faces は、面ごとの、角の points の番号（回る向きはどちらでもよい）
    def convex(self, material, points, faces):
        self.solids.append({"type": "convex", "material": material, "points": [[r(v) for v in p] for p in points], "faces": [list(f) for f in faces]})

    # この中で置いた立体は、見えるだけの飾りになる。当たり判定がなく、人も弾も通り抜ける
    #   with m.dressing(): m.lump("hl_leaf", ...)
    @contextmanager
    def dressing(self):
        solids, self.solids = self.solids, self.decor
        try:
            yield
        finally:
            self.solids = solids

    # でこぼこした丸い塊（木の葉、岩など）。reach は 3 方向の半径、turn は縦の軸のまわりの角度（度）、
    # tilt は傾き（度）、sides は面の数（12 なら五角形 12 枚の丸い塊、6 ならゆがんだ箱、4 なら三角の切れ端）。形は seed で決まる
    def lump(self, material, center, reach, turn=0.0, tilt=0.0, sides=12, seed=0, rough=0.10):
        points, faces = lump(reach, turn, tilt, sides, seed, rough)
        self.solids.append({"type": "convex", "material": material, "points": [[round(c + v, 5) for c, v in zip(center, p)] for p in points], "faces": faces})

    def girder(self, material, start, end, width=0.2, height=0.3):
        self.solids.append({"type": "girder", "material": material, "from": [r(v) for v in start], "to": [r(v) for v in end], "width": r(width), "height": r(height)})

    def lamp(self, center, size=(1.2, 0.2), color=(15, 16, 17), material="steel"):
        self.solids.append({"type": "lamp", "material": material, "center": [r(v) for v in center], "size": [r(v) for v in size], "color": list(color)})

    # 1 点（aim）をねらう丸い照明（舞台の灯り、天井に埋めた灯り）。center は光る面の中心、depth は後ろの筒の長さ、
    # beam は光の筋の中心から端までの角度（度）
    def spot(self, center, aim, color, radius=0.12, beam=14, depth=0.3, material="steel"):
        self.solids.append({"type": "spot", "material": material, "center": [r(v) for v in center], "aim": [r(v) for v in aim],
                            "radius": r(radius), "depth": r(depth), "beam": beam, "color": list(color)})

    # 飾りの電球の列。points の折れ線に沿って gap おきに並べる（点が 1 つなら、そこに 1 つだけ）。当たり判定はない。
    # sag は点と点の間の真ん中のたるみ、power は電球 1 つが 1 m 先の白い面を照らす明るさ（0 なら照らさない）、
    # wink はまたたきの深さ（0〜1）、wire は電球を付ける線の (材質, 半径)
    def string(self, points, colors, gap=0.3, radius=0.02, sag=0.0, power=0.0, wink=0.2, wire=None):
        string = {"along": [[r(v) for v in p] for p in points], "gap": r(gap), "radius": radius, "colors": [list(c) for c in colors]}
        string.update({k: v for k, v in (("sag", sag), ("power", power), ("wink", wink)) if v})
        if wire:
            string["wire"] = {"material": wire[0], "radius": wire[1]}
        self.strings.append(string)

    # 絵を 1 面だけに貼る板（看板、ポスター、扉、自販機の顔など）。ほかの 5 面は frame。
    # at は板の正面の中心、facing は正面が向く方。壁に付けるときは back で壁から少し離す
    def sign(self, picture, at, width, height, facing, thick=0.05, frame="steel", back=0.0):
        x, y, z = at
        ys = (y - height / 2, y + height / 2)
        out = 1 if facing[0] == "+" else -1
        depth = sorted((-out * (thick + back), -out * back))
        if facing[1] == "z":
            self.box(frame, (x - width / 2, x + width / 2), ys, (z + depth[0], z + depth[1]), panel=(facing, picture))
        else:
            self.box(frame, (x + depth[0], x + depth[1]), ys, (z - width / 2, z + width / 2), panel=(facing, picture))

    # 横長の看板を、正方形に近い絵 <picture>_0, _1, ... に分けて、見て左から並べる
    def wide_sign(self, picture, at, width, height, facing, thick=0.05, frame="steel", back=0.0):
        count = max(1, round(width / height))
        x, y, z = at
        # 見て左から右への向き
        right = {"+z": (-1, 0), "-z": (1, 0), "+x": (0, 1), "-x": (0, -1)}[facing]
        for i in range(count):
            along = (i + 0.5) / count * width - width / 2
            self.sign(f"{picture}_{i}", (x + right[0] * along, y, z + right[1] * along), width / count, height, facing, thick, frame, back)
        return count

    # 平面図
    def note(self, text, x, z):
        self.notes.append((text, x, z))

    def route(self, team, points):
        self.routes.append((team, points))

    def data(self):
        data = {}
        if self.sun:
            data["sun"] = self.sun
        data["sky"] = self.sky
        if self.wear is not None:
            data["wear"] = self.wear
        if self.gloss:
            data["gloss"] = self.gloss
        if self.shine:
            data["light"] = self.shine
        data.update({"areas": self.areas, "spawns": self.spawns, "sites": self.sites})
        if self.links:
            data["links"] = self.links
        if self.steam:
            data["steam"] = self.steam
        if self.strings:
            data["strings"] = self.strings
        data["solids"] = self.solids
        if self.decor:
            data["decor"] = self.decor
        return data

    def write(self):
        path = os.path.join(HERE, f"{self.name}.json")
        with open(path, "w") as f:
            json.dump(self.data(), f, ensure_ascii=False, separators=(",", ":"))
            f.write("\n")
        return path

    # 上から見た図。levels は [(名前, 床の高さ), ...]。高さごとに 1 枚ずつ横に並べる
    def plan(self, levels=(("1F", 0.0),), scale=8.0, path=None):
        boxes = [s for s in self.solids if s["type"] in ("box", "stairs", "ramp") and "rotate" not in s]
        xs = [v for s in boxes for v in (s["min"][0], s["max"][0])] or [0, 1]
        zs = [v for s in boxes for v in (s["min"][2], s["max"][2])] or [0, 1]
        x0, x1, z0, z1 = min(xs) - 2, max(xs) + 2, min(zs) - 2, max(zs) + 2
        w, h = (x1 - x0) * scale, (z1 - z0) * scale
        out = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w * len(levels) + 20 * (len(levels) - 1):.0f} {h + 30:.0f}" font-family="sans-serif">']
        for n, (label, floor) in enumerate(levels):
            ox = n * (w + 20)
            px = lambda x: ox + (x - x0) * scale
            pz = lambda z: 30 + (z1 - z) * scale  # 北が上

            def rect(a, b, fill, extra=""):
                return f'<rect x="{px(a[0]):.1f}" y="{pz(b[1]):.1f}" width="{(b[0] - a[0]) * scale:.1f}" height="{(b[1] - a[1]) * scale:.1f}" fill="{fill}"{extra}/>'

            out.append(f'<rect x="{ox}" y="30" width="{w:.0f}" height="{h:.0f}" fill="#2b2f33"/>')
            out.append(f'<text x="{ox + 4}" y="20" font-size="16" font-weight="bold">{label}（床 {floor:g} m）</text>')
            # この階の床、腰高の物、背の高い物
            for s in sorted(boxes, key=lambda s: s["max"][1]):
                (a0, ay, a2), (b0, by, b2) = s["min"], s["max"]
                if by < floor - 0.5 or ay > floor + 2.5:
                    continue
                above = by - floor
                if s["type"] != "box":
                    fill = "#9aa7b0"
                elif abs(above) < 0.4 and by - ay < 1.0:
                    fill = "#d6d2c4"
                elif by - ay < 0.6:
                    fill = "#b3ad9c"  # 高さの違う床（台、中 2 階）
                elif above < 1.4:
                    fill = "#8c8577"
                else:
                    fill = "#4a4640"
                out.append(rect((a0, a2), (b0, b2), fill))
            for s in self.sites:
                if s["min"][1] - 0.5 <= floor <= s["max"][1]:
                    (a0, _, a2), (b0, _, b2) = s["min"], s["max"]
                    out.append(rect((a0, a2), (b0, b2), "none", ' stroke="#e0a800" stroke-width="3"'))
                    out.append(f'<text x="{px((a0 + b0) / 2):.1f}" y="{pz((a2 + b2) / 2) + 10:.1f}" font-size="28" font-weight="bold" fill="#e0a800" text-anchor="middle">{s["name"]}</text>')
            colors = {"attack": "#d0453a", "defend": "#3a7bd0"}
            for team, points in self.routes:
                line = " ".join(f"{px(x):.1f},{pz(z):.1f}" for x, z in points)
                out.append(f'<polyline points="{line}" fill="none" stroke="{colors[team]}" stroke-width="2" stroke-dasharray="6 4"/>')
            for team, spawns in self.spawns.items():
                for sp in spawns:
                    x, y, z = sp["at"]
                    if abs(y - floor) < 2.0:
                        out.append(f'<circle cx="{px(x):.1f}" cy="{pz(z):.1f}" r="4" fill="{colors[team]}"/>')
            for text, x, z in self.notes:
                out.append(f'<text x="{px(x):.1f}" y="{pz(z):.1f}" font-size="11" fill="#f2efe6" text-anchor="middle">{text}</text>')
            # 10 m の目盛りと北
            out.append(f'<rect x="{ox + 8}" y="{h + 18:.0f}" width="{10 * scale:.0f}" height="4" fill="#f2efe6"/>')
            out.append(f'<text x="{ox + 8}" y="{h + 14:.0f}" font-size="10" fill="#f2efe6">10 m</text>')
            out.append(f'<text x="{ox + w - 30:.0f}" y="50" font-size="14" fill="#f2efe6">N↑</text>')
        out.append("</svg>")
        path = path or os.path.join(ROOT, "docs", f"{self.name}-layout.svg")
        with open(path, "w") as f:
            f.write("\n".join(out) + "\n")
        return path
