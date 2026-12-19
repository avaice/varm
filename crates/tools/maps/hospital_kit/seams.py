# 地図のつなぎ目。となりの地図の境目のまわりを、同じ座標のまま切り取って足す
# 切り替える所の両側が同じ形になるので、歩きながら地図を替えても景色が変わらない
from . import layout as L
from .lib import PART, TILE, areas, box, solids

OUT = 0.15      # 外に面する辺で、外装と窓台の出っ張りを含める幅
SKIN = 0.05     # 中央廊下の外装の厚さ。廊下に続く所は、これより外へ出さない（日の当たる端から光がにじむ）


def stairs(x0, hall=False):
    # 病棟の階段室と、その前の廊下。hall なら、向かいの通り抜けも
    x1 = x0 + 6.0
    out = [(x0 - (PART if x0 else OUT), 9.4 - PART, x1 + PART, 16.0 + OUT),
           (max(x0 - 3.0, -OUT), 6.6 - PART, x1 + 3.0, 9.4 - PART)]
    if hall:
        out.append((x0 - SKIN, 0.0, x1 + SKIN, 6.6 - PART))
    return out


S5 = [(72.0 - PART, -5.0 - PART, 78.0 + OUT, 0.0), (72.0 - PART, -6.2, 78.0 + OUT, -5.0 - PART)]
CEN_HALL = (63.0 - PART, -16.0, 66.0 + PART, 0.0)

# 地図 → (階, 棟, 元の地図, 範囲)。範囲は (x0, z0, x1, z1) で、重ならない
STUBS = {
    "b1": [("1F", "WARD", "low", stairs(0.0) + stairs(36.0)), ("1F", "CEN", "opd", S5)],
    "low": [("B1F", "WARD", "b1", stairs(0.0) + stairs(36.0)), ("3F", "WARD", "mid", stairs(0.0) + stairs(36.0)),
            ("1F", "CEN", "opd", [CEN_HALL, (60.0, -0.2, 63.0 - PART, 0.0)]), ("2F", "CEN", "opd", [CEN_HALL]),
            ("1F", "OPD", "opd", [(36.0 - SKIN, -32.0 - OUT, 42.0 + SKIN, -16.0)]),
            ("2F", "OPD", "opd", [(36.0 - SKIN, -25.4 - PART, 42.0 + SKIN, -16.0)])],
    "mid": [("2F", "WARD", "low", stairs(0.0) + stairs(36.0, True)), ("5F", "WARD", "high", stairs(0.0) + stairs(36.0))],
    "high": [("4F", "WARD", "mid", stairs(0.0) + stairs(36.0) + [(36.0 - PART, -OUT, 42.0 + PART, 6.6 - PART)])],     # 向かいはガラス越しに見える新生児室
    "opd": [("B1F", "CEN", "b1", S5),
            ("1F", "WARD", "low", stairs(36.0, True) + [(60.0 - PART, 0.0, 66.0 + PART, 6.6 - PART), (57.0, 6.6 - PART, 69.0, 9.4 + PART)]),
            ("2F", "WARD", "low", stairs(36.0, True) + [(60.0 - PART, 0.0, 66.0 + PART, 6.6 + PART)])],
}


# 歩く人の足元がここを越えたら、となりの地図に替える。両側の地図に同じ形がある所に引く
# 階段: (下の地図, 上の地図, 範囲, 踊り場の高さ)
LANDINGS = [(low, high, (x0, 6.6, x0 + 6.0, 16.2), (L.LEVELS[a] + L.LEVELS[b]) / 2)
            for low, high, a, b in [("b1", "low", "B1F", "1F"), ("low", "mid", "2F", "3F"), ("mid", "high", "4F", "5F")] for x0 in (0.0, 36.0)]
LANDINGS.append(("b1", "opd", (72.0, -6.2, 78.0, 0.2), (L.LEVELS["B1F"] + L.LEVELS["1F"]) / 2))
# 廊下: (南の地図, 北の地図, x の範囲, 境目の z, 南の端, 北の端)
HALLS = [("opd", "low", (36.0, 42.0), -8.0, -16.0, 0.0), ("opd", "low", (63.0, 66.0), 0.0, -16.0, 6.6)]
GAP = 0.7       # 廊下で、行きと帰りの境目を離して、行ったり来たりさせない
TURN = 0.3      # 踊り場でも同じ


def links(name):
    # この地図から出る所: となりの地図と範囲
    out = []

    def add(to, lo, hi):
        out.append({"name": f"hospital_{to}", "min": [round(v, 4) for v in lo], "max": [round(v, 4) for v in hi]})

    # 下りる側の階段は東、上る側は西にある。踊り場の真ん中で替えると、上下の廊下の戸が見えない
    for low, high, (x0, z0, x1, z1), y in LANDINGS:
        x = (x0 + x1) / 2
        if name == low:
            add(high, (x0, y - 0.3, z0), (x - TURN, y + 4.0, z1))
        if name == high:
            add(low, (x + TURN, y - 4.0, z0), (x1, y + 0.3, z1))
    for south, north, (x0, x1), z, z0, z1 in HALLS:
        if name == north:
            add(south, (x0, -0.5, z0), (x1, 7.5, z - GAP))
        if name == south:
            add(north, (x0, -0.5, z + GAP), (x1, 7.5, z1))
    return out


def span(floor):
    # 階の床版の下から、上の階の床版の下まで
    i = L.FLOORS.index(floor)
    return L.LEVELS[floor] - 0.2, L.LEVELS[L.FLOORS[i + 1]] - 0.2


def regions(name, building):
    # この地図で、外形の箱をくり抜く所: (範囲, 下, 上)
    return [(rect, *span(floor)) for floor, b, _, rects in STUBS[name] if b == building for rect in rects]


def joined(name, building, floor):
    return any(f == floor and b == building for f, b, _, _ in STUBS[name])


def stair_rooms(floor, building, rects):
    return [r for r in L.floor(floor)[0] if r.special == "stairs" and r.building == building
            and any(x0 <= r.x0 + 0.5 and r.x1 - 0.5 <= x1 and z0 <= r.z0 + 0.5 and r.z1 - 0.5 <= z1 for x0, z0, x1, z1 in rects)]


def clip(item, lo, hi):
    a = [max(p, q) for p, q in zip(item["min"], lo)]
    b = [min(p, q) for p, q in zip(item["max"], hi)]
    if any(q - p < 1e-3 for p, q in zip(a, b)):
        return None
    return {**item, "min": [round(v, 4) for v in a], "max": [round(v, 4) for v in b]}


def middle(s):
    if "center" in s:
        return s["center"]
    a, b = (s["from"], s["to"]) if "from" in s else (s["min"], s["max"])
    return [(p + q) / 2 for p, q in zip(a, b)]


def small(s):
    # 10 m 以上先からしか見えない所では省く、細かい物
    if "from" in s:
        return max(abs(p - q) for p, q in zip(s["from"], s["to"])) + 2 * s.get("radius", 0) < 0.5 or s.get("radius", 1) < 0.02
    return "center" not in s and max(q - p for p, q in zip(s["min"], s["max"])) < 0.5


def stitch(name, spec, cores, fitted):
    # spec はこの地図で作る階と棟。cores は地図 → (立体, 空間)。fitted は、面に 1 枚をぴったり貼る材質（切ると絵が変わる）
    for floor, building, source, rects in STUBS[name]:
        y0, y1 = span(floor)
        i = L.FLOORS.index(floor)
        floors = spec["floors"] if building in spec["buildings"] else []
        above = i + 1 < len(L.FLOORS) and L.FLOORS[i + 1] in floors
        below = i > 0 and (L.FLOORS[i - 1] in floors or joined(name, building, L.FLOORS[i - 1]))
        stairwells = stair_rooms(floor, building, rects)
        for rect in rects:
            # 上の階がこの地図にあれば、階段は床版を抜けて上の床まで届く
            shaft = any(rect[0] <= r.x0 + 0.5 and r.x1 - 0.5 <= rect[2] and rect[1] <= r.z0 + 0.5 and r.z1 - 0.5 <= rect[3] for r in stairwells)
            top = y1 + (0.2 if shaft and above else 0.0)
            lo, hi = (rect[0], y0, rect[1]), (rect[2], top, rect[3])
            for s in cores[source][0]:
                if building == "OPD" and small(s):
                    continue
                if s["type"] == "box" and not s.get("rotate") and s["material"] not in fitted:
                    s = clip(s, lo, hi)
                elif shaft and above and s["type"] == "lamp":
                    # 踊り場の灯は、上の階の床より少し高い所にある
                    if not all(p <= v < q for p, v, q in zip(lo, middle(s), (hi[0], hi[1] + 0.8, hi[2]))):
                        s = None
                elif not all(p <= v < q for p, v, q in zip(lo, middle(s), hi)):
                    s = None
                if s:
                    solids.append(s)
            areas.extend(a for a in (clip(a, lo, hi) for a in cores[source][1]) if a)
        for r in stairwells:
            if not above and not joined(name, building, L.FLOORS[i + 1]):
                box("ho_slab", (r.x0, r.x1), (y1 - 0.02, y1), (r.z0, r.z1))
            if not below and i > 0:
                # さらに下へ降りる階段の穴
                box("ho_slab", (r.x0, r.x1), (y0, y0 + 0.2 - TILE), (r.z0 + 1.2, r.z1))
