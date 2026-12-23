#!/usr/bin/env python3
# TDM 用の 2 つのマップを作る。リポジトリ直下で実行する
#   python3 crates/tools/maps/tdm.py
# depot.json（屋外の貨物ヤード）と atrium.json（屋内のモール）、docs/<名前>-layout.svg を書く
# どちらも陣地の間を色の違う道でつなぎ、陣地どうしは鏡に映した形にする
import json
import os

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "../../..")


def r(v):
    return round(v, 4)


class Map:
    def __init__(self):
        self.solids = []
        self.areas = []
        self.notes = []  # 平面図に書く字。(字, x, z)

    def add(self, solid):
        self.solids.append(solid)

    def box(self, material, x, y, z, rotate=None):
        solid = {"type": "box", "material": material, "min": [r(x[0]), r(y[0]), r(z[0])], "max": [r(x[1]), r(y[1]), r(z[1])]}
        if rotate:
            solid["rotate"] = rotate
        self.add(solid)

    def cylinder(self, material, start, end, radius, sides=10):
        self.add({"type": "cylinder", "material": material, "from": [r(v) for v in start], "to": [r(v) for v in end], "radius": radius, "sides": sides})

    def girder(self, material, start, end, width=0.3, height=0.4):
        self.add({"type": "girder", "material": material, "from": [r(v) for v in start], "to": [r(v) for v in end], "width": width, "height": height})

    def lamp(self, x, y, z, size=(1.6, 0.3), color=(15, 16, 17)):
        self.add({"type": "lamp", "material": "steel", "center": [r(x), r(y), r(z)], "size": list(size), "color": list(color)})

    def area(self, name, x, z, top):
        self.areas.append({"name": name, "min": [x[0], -0.5, z[0]], "max": [x[1], top, z[1]]})

    # 中の詰まった建物。上に笠木を載せる
    def block(self, material, x, z, height, cap="floor"):
        self.box(material, x, (0, height), z)
        if cap:
            self.box(cap, (x[0] - 0.12, x[1] + 0.12), (height, height + 0.28), (z[0] - 0.12, z[1] + 0.12))

    # 壁に貼る薄い板。at は壁の面の上の中心、facing は板の向く方
    def plate(self, material, at, width, height, facing, thick=0.05):
        x, y, z = at
        ys = (y - height / 2, y + height / 2)
        sign = 1 if facing[0] == "+" else -1
        if facing[1] == "z":
            self.box(material, (x - width / 2, x + width / 2), ys, sorted((z - sign * 0.03, z + sign * thick)))
        else:
            self.box(material, sorted((x - sign * 0.03, x + sign * thick)), ys, (z - width / 2, z + width / 2))

        if material == "st_vending":
            self.solids[-1].update(material="ho_steel_white", panel={"side": facing, "material": material})

    # 壁に沿って塗った帯。from と to は壁の面の上の 2 点（x か z のどちらかが同じ）
    def band(self, material, start, end, facing, low=2.2, high=2.6):
        x0, z0 = start
        x1, z1 = end
        if facing[1] == "z":
            self.plate(material, ((x0 + x1) / 2, (low + high) / 2, z0), abs(x1 - x0), high - low, facing, 0.01)
        else:
            self.plate(material, (x0, (low + high) / 2, (z0 + z1) / 2), abs(z1 - z0), high - low, facing, 0.01)

    def line(self, material, x, z):
        self.box(material, x, (0, 0.012), z)

    def crate(self, x, z, size=1.2, y=0.0, turn=0):
        self.box("crate", (x, x + size), (y, y + size), (z, z + size), [0, turn, 0] if turn else None)

    def drum(self, x, z, y=0.0):
        self.cylinder("drum", (x, y, z), (x, y + 0.88, z), 0.29, 12)

    # 20 フィートのコンテナ。(x, z) は小さい側の角、axis は長い向き。扉は正の側の端
    def container(self, color, x, z, axis, y=0.0):
        length, wide, tall = 6.06, 2.44, 2.59
        lx, lz = (length, wide) if axis == "x" else (wide, length)
        self.box("hb_cont_" + color, (x, x + lx), (y, y + tall), (z, z + lz))
        for cx in (x, x + lx):
            for cz in (z, z + lz):
                self.box("steel", (cx - 0.07, cx + 0.07), (y + 0.01, y + tall + 0.02), (cz - 0.07, cz + 0.07))
        if axis == "x":
            self.plate("hb_cdoor_" + color, (x + lx, y + tall / 2, z + wide / 2), 2.28, 2.5, "+x", 0.03)
        else:
            self.plate("hb_cdoor_" + color, (x + wide / 2, y + tall / 2, z + lz), 2.28, 2.5, "+z", 0.03)

    # 同じ形を、axis（"x" か "z"）の 0 の面に映して足す。make の中で足した立体だけを映す
    def mirrored(self, axis, make):
        first = len(self.solids)
        make()
        i = 0 if axis == "x" else 2
        flip = {"+x": "-x", "-x": "+x", "+z": "-z", "-z": "+z"}
        for solid in [dict(s) for s in self.solids[first:]]:
            for key in ("min", "max", "from", "to", "center"):
                if key in solid:
                    solid[key] = list(solid[key])
                    solid[key][i] = r(-solid[key][i])
            if "min" in solid:
                solid["min"][i], solid["max"][i] = solid["max"][i], solid["min"][i]
            if "rotate" in solid:  # 縦の軸のまわりだけ回す
                solid["rotate"] = [0, -solid["rotate"][1], 0]
            if "up" in solid and solid["up"][1] == axis:
                solid["up"] = flip[solid["up"]]
            if "panel" in solid and solid["panel"]["side"][1] == axis:
                solid["panel"] = dict(solid["panel"], side=flip[solid["panel"]["side"]])
            self.add(solid)

    def write(self, name, level):
        level = {**level, "areas": self.areas, "solids": self.solids}
        with open(os.path.join(HERE, f"{name}.json"), "w") as f:
            f.write("{\n")
            for key in ("sun", "sky", "wear"):
                if key in level:
                    f.write(f'  "{key}": {json.dumps(level[key])},\n')
            f.write('  "areas": [\n' + ",\n".join("    " + json.dumps(a) for a in self.areas) + "\n  ],\n")
            f.write('  "spawns": {\n' + ",\n".join(f'    "{team}": {json.dumps(level["spawns"][team])}' for team in ("attack", "defend")) + "\n  },\n")
            f.write('  "sites": [],\n')
            f.write('  "solids": [\n' + ",\n".join("    " + json.dumps(s) for s in self.solids) + "\n  ]\n}\n")

    # 平面図。高い物は濃く、腰までの物は薄く塗る。bounds は (x0, x1, z0, z1)、colors は (材質の頭, 色)
    def plan(self, name, bounds, spawns, colors):
        scale = 10
        x0, x1, z0, z1 = bounds
        px = lambda x, z: ((x - x0) * scale + 20, (z1 - z) * scale + 20)
        width, height = (x1 - x0) * scale + 40, (z1 - z0) * scale + 40
        out = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{width:.0f}" height="{height:.0f}" viewBox="0 0 {width:.0f} {height:.0f}" font-family="sans-serif">',
               f'<rect width="{width:.0f}" height="{height:.0f}" fill="#f4f2ec"/>']
        for solid in self.solids:
            if solid["type"] != "box" or solid["max"][1] <= 0.05 and solid["material"] not in [c[0] for c in colors]:
                continue
            (ax, ay, az), (bx, by, bz) = solid["min"], solid["max"]
            if ay < -0.1 or ay > 2.0:
                continue
            fill = "#3a3f46" if by > 1.6 else "#a9adb2"
            for prefix, color in colors:
                if solid["material"].startswith(prefix) and by <= 0.05:
                    fill = color
            (left, top), (right, bottom) = px(ax, bz), px(bx, az)
            out.append(f'<rect x="{left:.1f}" y="{top:.1f}" width="{right - left:.1f}" height="{bottom - top:.1f}" fill="{fill}"/>')
        for solid in self.solids:
            if solid["type"] == "cylinder" and solid["from"][1] <= 0.05:
                cx, cz = px(solid["from"][0], solid["from"][2])
                out.append(f'<circle cx="{cx:.1f}" cy="{cz:.1f}" r="{max(solid["radius"] * scale, 2):.1f}" fill="#3a3f46"/>')
        for (x, z), color in spawns:
            cx, cz = px(x, z)
            out.append(f'<circle cx="{cx:.1f}" cy="{cz:.1f}" r="5" fill="{color}"/>')
        for text, x, z in self.notes:
            cx, cz = px(x, z)
            out.append(f'<text x="{cx:.1f}" y="{cz:.1f}" font-size="15" font-weight="bold" text-anchor="middle" fill="#1c2733" stroke="#f4f2ec" stroke-width="3" paint-order="stroke">{text}</text>')
        out.append("</svg>")
        with open(os.path.join(ROOT, "docs", f"{name}-layout.svg"), "w") as f:
            f.write("\n".join(out) + "\n")


# ---- DEPOT：屋外の貨物ヤード ----
# 東が +x、北が +z。南（z が負）と北に陣地があり、南北は z = 0 に映した形。
# 道は 3 本。西の赤（コンテナの並ぶ開けた道）、中央（広場）、東の青（屋根の下の狭い道）。
# 道の間の倉庫には、z = ±7〜12 に路地が通る
def depot():
    m = Map()
    W, L = 24.0, 35.0  # 半分の幅と長さ
    m.area("yard", (-W, W), (-L, L), 13.0)
    m.box("st_asphalt", (-W, W), (-0.3, 0), (-L, L))
    # まわりの塀
    for x in ((-W - 0.6, -W), (W, W + 0.6)):
        m.box("wall", x, (0, 5), (-L - 0.6, L + 0.6))
    for z in ((-L - 0.6, -L), (L, L + 0.6)):
        m.box("wall", (-W, W), (0, 5), z)
    # 真ん中にあって、映さない物
    m.block("wall", (-14, -6), (-7, 7), 7.0)          # 西の倉庫の真ん中
    m.block("hb_windows", (6, 14), (-7, 7), 7.5)      # 東の事務所の真ん中
    m.container("red", -20.2, -3.03, "z")             # 赤の道の目印。2 段に積む
    m.container("red", -20.2, -3.03, "z", 2.61)
    m.box("st_stone", (-1.6, 1.6), (0, 1.05), (-1.6, 1.6))  # 広場の真ん中の植え込み
    m.box("ho_op_shrub", (-1.45, 1.45), (1.05, 1.25), (-1.45, 1.45))
    # 広場をまたぐ門形クレーン
    for x in (-5.6, 5.6):
        for z in (-1.2, 1.2):
            m.box("hb_yellow", (x - 0.25, x + 0.25), (0, 9.0), (z - 0.25, z + 0.25))
        m.girder("hb_yellow", (x, 9.2, -1.5), (x, 9.2, 1.5), 0.5, 0.4)
    for z in (-1.2, 1.2):
        m.girder("hb_yellow", (-6.0, 9.6, z), (6.0, 9.6, z), 0.5, 0.8)
    # 東の青の道の屋根。柱は x = 19
    m.box("ceiling", (14, W), (4.6, 4.9), (-20, 20))
    for z in (-18, -9, 0, 9, 18):
        m.cylinder("steel", (19, 0, z), (19, 4.6, z), 0.18, 8)
        m.girder("steel", (14, 4.4, z), (W, 4.4, z), 0.2, 0.3)
    for z in (-13.5, -4.5, 4.5, 13.5):
        m.lamp(19, 4.55, z, (1.6, 0.3), (14, 15, 16))
    m.notes += [("赤", -19, 8), ("中央", 0, 8), ("青", 19, 8), ("路地", -10, 9.5), ("路地", 10, 9.5)]

    def half():
        # 陣地。南の端。出口は 3 本の道へ続く
        for x in (-10.5, 8.0):
            m.crate(x, -28.0)
            m.crate(x + 1.25, -28.0, 1.0)
        m.box("st_stone", (-4.0, 4.0), (0, 1.0), (-27.4, -26.8))  # 腰までの塀
        # 道の入口の色の線
        m.line("ho_red", (-W, -14), (-24.6, -24.2))
        m.line("st_white", (-6, 6), (-24.6, -24.2))
        m.line("st_blue", (14, W), (-24.6, -24.2))
        # 道の真ん中の破線
        for z in range(-22, -1, 3):
            for x in (-19, 19):
                m.line("hb_yellow", (x - 0.08, x + 0.08), (z, z + 1.6))
        # 中央の入口の小屋。陣地から向こうの陣地が見えないようにする
        m.block("st_white", (-2.5, 2.5), (-24, -20), 3.2, cap="steel")
        m.plate("st_shutter", (0, 1.2, -24), 3.0, 2.4, "-z", 0.04)
        # 道の間の倉庫。z = -12〜-7 に路地
        m.block("hb_brick", (-14, -6), (-24, -12), 7.0)
        m.block("wall", (6, 14), (-24, -12), 6.5)
        # 倉庫の壁に、道の色の帯
        m.band("ho_red", (-14, -23.9), (-14, -12.1), "-x")
        m.band("ho_red", (-14, -6.9), (-14, 0), "-x")
        m.band("st_blue", (14, -23.9), (14, -12.1), "+x")
        m.band("st_blue", (14, -6.9), (14, 0), "+x")
        for x in (-6, 6):
            facing = "+x" if x < 0 else "-x"
            m.band("st_white", (x, -23.9), (x, -12.1), facing)
            m.band("st_white", (x, -6.9), (x, 0), facing)
        # 路地の床と入口の柱
        m.box("floor", (-14, -6), (0, 0.02), (-12, -7))
        m.box("floor", (6, 14), (0, 0.02), (-12, -7))
        m.drum(-9.5, -11.2)
        m.drum(-8.8, -11.5)
        m.crate(10.6, -8.4, 1.0)
        # 赤の道：陣地を出た所に、壁沿いのコンテナ
        m.container("red", -W, -21.0, "x")
        m.crate(-16.4, -15.0)
        m.crate(-16.4, -15.0, 1.2, 1.2, 15)
        m.drum(-22.6, -9.0)
        m.drum(-22.0, -8.4)
        # 中央：互い違いのコンテナと、腰までの塀
        m.container("gray", 1.8, -18.0, "z")
        m.box("st_stone", (-5.0, -2.0), (0, 1.0), (-9.3, -8.7))
        # 青の道：屋根の下に木箱とかご
        m.crate(15.2, -16.0)
        m.crate(15.2, -14.8)
        m.crate(15.2, -16.0, 1.2, 1.2)
        m.container("blue", W - 2.44, -12.5, "z")
        for z in (-21.5, -20.9):
            for i in range(3):
                m.box("hb_tote_blue", (22.8, 23.6), (i * 0.3, i * 0.3 + 0.3), (z, z + 0.55))

    m.mirrored("z", half)
    spawns = [(x, -31.5) for x in (0, -2, 2, -4, 4)]
    m.write("depot", {
        "sun": {"direction": [-0.4, 0.75, 0.5], "color": [7.4, 6.2, 4.8]},
        "sky": {"horizon": [1.7, 1.75, 1.8], "zenith": [0.55, 0.9, 1.6], "glow": [1.6, 1.2, 0.7]},
        "wear": 0.8,
        "spawns": {
            "attack": [{"at": [x, 0, z], "yaw": 0} for x, z in spawns],
            "defend": [{"at": [x, 0, -z], "yaw": 180} for x, z in spawns],
        },
    })
    m.plan("depot", (-W - 1, W + 1, -L - 1, L + 1), [((x, z), "#e8742c") for x, z in spawns] + [((x, -z), "#3a8de0") for x, z in spawns], [("ho_red", "#c0392b"), ("st_blue", "#2f6fc0"), ("st_white", "#ffffff")])


# ---- ATRIUM：屋内のモール ----
# 東が +x、北が +z。西（x が負）と東に陣地があり、東西は x = 0 に映した形。
# 真ん中に天窓のある吹き抜け、まわりを通路が 1 周する。北の通路はオレンジ、南は緑。
# 吹き抜けへは、北と南から 2 本ずつ、東西から 1 本ずつ入れる
def atrium():
    m = Map()
    LOW, HIGH = 4.0, 8.0  # 通路と吹き抜けの天井
    # 外周は 64 × 34 m、吹き抜けは 18 × 12 m。周囲の通路は幅 5.5 m、吹き抜けの入口は幅 4 m
    # 床と天井
    m.box("st_tile", (-32, 32), (-0.3, 0), (-17, 17))
    m.box("st_marble", (-9, 9), (0, 0.01), (-6, 6))
    m.area("mall", (-32, 32), (-17, 17), LOW)
    m.area("atrium", (-9, 9), (-6, 6), HIGH)
    m.area("sky", (-4, 4), (-2.5, 2.5), 30.0)
    # 外の壁
    for z in ((-17.6, -17), (17, 17.6)):
        m.box("st_panel", (-32.6, 32.6), (0, LOW), z)
    for x in ((-32.6, -32), (32, 32.6)):
        m.box("st_panel", x, (0, LOW), (-17, 17))
    # 通路の天井。吹き抜けの上は高い屋根で、真ん中に天窓
    for z in ((-17, -6), (6, 17)):
        m.box("ru_acoustic", (-32, 32), (LOW, LOW + 0.3), z)
    for x in ((-32, -9), (9, 32)):
        m.box("ru_acoustic", x, (LOW, LOW + 0.3), (-6, 6))
    m.box("ru_acoustic", (-9, 9), (HIGH, HIGH + 0.3), (-6, -2.5))
    m.box("ru_acoustic", (-9, 9), (HIGH, HIGH + 0.3), (2.5, 6))
    m.box("ru_acoustic", (-9, -4), (HIGH, HIGH + 0.3), (-2.5, 2.5))
    m.box("ru_acoustic", (4, 9), (HIGH, HIGH + 0.3), (-2.5, 2.5))
    # 吹き抜けの上の壁（通路の天井から屋根まで）
    for z in ((-6.3, -6), (6, 6.3)):
        m.box("st_white", (-9, 9), (LOW + 0.3, HIGH), z)
    for x in ((-9.3, -9), (9, 9.3)):
        m.box("st_white", x, (LOW + 0.3, HIGH), (-6, 6))
    # 吹き抜けの真ん中の案内所と、4 本の柱。陣地の間の見通しを切る
    m.box("st_white", (-1.6, 1.6), (0, 2.6), (-1.6, 1.6))
    m.box("st_info", (-1.7, 1.7), (2.6, 3.4), (-1.7, 1.7))
    for x in (-5.25, 5.25):
        for z in (-3.5, 3.5):
            m.cylinder("st_marble", (x, 0, z), (x, HIGH, z), 0.45, 16)
    for x in (-5, 5):
        m.lamp(x, HIGH - 0.05, -4.6, (1.6, 0.4), (16, 16, 15))
        m.lamp(x, HIGH - 0.05, 4.6, (1.6, 0.4), (16, 16, 15))
    m.notes += [("オレンジ", 0, 14.5), ("緑", 0, -14.5), ("吹き抜け", 0, 4.7)]

    def half():
        # 陣地（西の端の広間 x = -32〜-23、z = -9〜9）。通路へは 2 つの戸口から出る
        m.box("st_panel", (-23, -20), (0, LOW), (-17, -9))
        m.box("st_panel", (-23, -20), (0, LOW), (-5, 5))
        m.box("st_panel", (-23, -20), (0, LOW), (9, 17))
        m.box("st_panel", (-32, -23), (0, LOW), (-17, -9))
        m.box("st_panel", (-32, -23), (0, LOW), (9, 17))
        m.plate("st_locker", (-27.5, 1.0, 9), 3.0, 2.0, "-z", 0.4)
        m.plate("st_vending", (-32, 0.95, -6), 1.0, 1.9, "+x", 0.7)
        m.box("st_stone", (-27.5, -26.9), (0, 1.0), (-3, 3))  # 腰までの仕切り
        # 戸口の枠と床の線を、出た先の通路の色にする
        for color, sign in (("st_orange", 1), ("st_green", -1)):
            for edge in (5, 9):
                z = sign * edge
                m.box(color, (-23.05, -19.95), (0, LOW), sorted((z - sign * 0.3, z + sign * 0.02)) if edge == 5 else sorted((z + sign * 0.3, z - sign * 0.02)))
            m.line(color, (-29, -23), sorted((sign * 6.9, sign * 7.1)))
            m.line(color, (-29.1, -28.9), sorted((sign * 4.6, sign * 7.1)))
        for z in (-6, 6):
            m.lamp(-27.5, LOW - 0.05, z, (1.6, 0.3))
        m.lamp(-27.5, LOW - 0.05, 0, (1.6, 0.3))
        # 店の並ぶ所。通路と吹き抜けの間を埋め、路を空ける
        shops = [
            ((-14.5, -9), (-11.5, -2)),   # 西。z = -2〜2 が吹き抜けへの路
            ((-14.5, -9), (2, 11.5)),
            ((-9, -7), (6, 11.5)),        # 北。x = -7〜-3 が路
            ((-3, 0), (6, 11.5)),
            ((-9, -7), (-11.5, -6)),      # 南
            ((-3, 0), (-11.5, -6)),
        ]
        for x, z in shops:
            m.box("st_white", x, (0, LOW), z)
        # 店の表。通路の側にシャッターと戸
        m.plate("st_shopdoor", (-14.5, 1.3, 7.5), 2.4, 2.6, "-x")
        m.plate("st_shutter", (-14.5, 1.4, -7.5), 3.6, 2.8, "-x", 0.04)
        m.plate("st_shopdoor", (-8.5, 1.3, 11.5), 2.4, 2.6, "+z")
        m.plate("st_shopdoor", (-1.5, 1.3, 11.5), 2.4, 2.6, "+z")
        m.plate("st_shutter", (-8.5, 1.4, -11.5), 2.6, 2.8, "-z", 0.04)
        m.plate("st_shutter", (-1.5, 1.4, -11.5), 2.6, 2.8, "-z", 0.04)
        # 通路の色の帯。北はオレンジ、南は緑
        m.band("st_orange", (-20, 17), (0, 17), "-z")
        m.band("st_orange", (-14.5, 11.5), (0, 11.5), "+z")
        m.band("st_green", (-20, -17), (0, -17), "+z")
        m.band("st_green", (-14.5, -11.5), (0, -11.5), "-z")
        # 床の色の線。通路の真ん中を通す
        m.line("st_orange", (-20, 0), (14.15, 14.35))
        m.line("st_green", (-20, 0), (-14.35, -14.15))
        # 通路の物陰。ベンチと植え込み、自販機
        for x, z in ((-11, 14.3), (-5.5, -14.3)):
            m.box("st_stone", (x - 1.2, x + 1.2), (0, 0.9), (z - 0.6, z + 0.6))
            m.box("ho_op_shrub", (x - 1.1, x + 1.1), (0.9, 1.1), (z - 0.5, z + 0.5))
        m.box("st_oak", (-5.0, -3.0), (0.4, 0.48), (15.6, 16.2))
        m.box("steel", (-4.9, -3.1), (0, 0.4), (15.7, 16.1))
        m.box("st_oak", (-12.0, -10.0), (0.4, 0.48), (-16.2, -15.6))
        m.box("steel", (-11.9, -10.1), (0, 0.4), (-16.1, -15.7))
        m.plate("st_vending", (-17.2, 0.95, -16.95), 1.0, 1.9, "+z", 0.7)
        m.plate("st_vending", (-18.3, 0.95, -16.95), 1.0, 1.9, "+z", 0.7)
        m.box("st_stone", (-18.0, -16.6), (0, 1.0), (-0.7, 0.7))  # 西の通路の真ん中の植え込み
        m.box("ho_op_shrub", (-17.9, -16.7), (1.0, 1.2), (-0.6, 0.6))
        # 吹き抜けの縁のベンチ
        m.box("st_oak", (-7.5, -6.5), (0.4, 0.48), (-2.8, 2.8))
        m.box("steel", (-7.4, -6.6), (0, 0.4), (-2.7, 2.7))
        # 通路の照明
        for x in (-17.25,):
            for z in (-13, -5, 5, 13):
                m.lamp(x, LOW - 0.05, z, (0.3, 1.6))
        for x in (-14, -8, -2):
            m.lamp(x, LOW - 0.05, 14.25, (1.6, 0.3))
            m.lamp(x, LOW - 0.05, -14.25, (1.6, 0.3))
        m.lamp(-11.75, LOW - 0.05, 0, (0.3, 1.2))
        m.lamp(-5, LOW - 0.05, 8.75, (0.3, 1.2))
        m.lamp(-5, LOW - 0.05, -8.75, (0.3, 1.2))

    m.mirrored("x", half)
    spawns = [(-29, z) for z in (0, -2, 2, -4, 4)]
    m.write("atrium", {
        "sun": {"direction": [0.3, 0.85, 0.35], "color": [7.0, 6.2, 5.0]},
        "sky": {"horizon": [1.5, 1.6, 1.75], "zenith": [0.5, 0.8, 1.5]},
        "wear": 0.3,
        "spawns": {
            "attack": [{"at": [x, 0, z], "yaw": 90} for x, z in spawns],
            "defend": [{"at": [-x, 0, z], "yaw": -90} for x, z in spawns],
        },
    })
    m.plan("atrium", (-33, 33, -18, 18), [((x, z), "#e8742c") for x, z in spawns] + [((-x, z), "#3a8de0") for x, z in spawns], [("st_orange", "#e8742c"), ("st_green", "#3f9a4a")])


depot()
atrium()
