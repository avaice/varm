# 平面図（hospital_plan.py）の各階の描き方をなぞって、部屋・扉・階段・EV を拾う
import functools
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import hospital_plan as hp  # noqa: E402

WARD, OPD, LINK, CEN, ISO, BOIL, EXT = hp.WARD, hp.OPD, hp.LINK, hp.CEN, hp.ISO, hp.BOIL, hp.EXT
CS, CN, OS, ON = hp.CS, hp.CN, hp.OS, hp.ON
LEVELS = dict(hp.LEVELS)        # 階の名前 → 床の高さ
FLOORS = ["B1F", "1F", "2F", "3F", "4F", "5F", "6F", "RF"]
BUILDINGS = {"WARD": WARD, "OPD": OPD, "LINK": LINK, "CEN": CEN, "ISO": ISO}


def building_of(x, z):
    for name, (x0, z0, x1, z1) in BUILDINGS.items():
        if x0 - 1e-6 <= x <= x1 + 1e-6 and z0 - 1e-6 <= z <= z1 + 1e-6:
            return name
    return None


class Room:
    # 平面図の 1 区画。kind は平面図の色分け（ward, med, wet, staff, plant, dark, hall, iso）
    # special は "stairs" / "ev" / "pass" / None
    def __init__(self, floor, x0, z0, x1, z1, name, kind, beds=0, special=None):
        self.floor, self.name, self.kind, self.beds, self.special = floor, name.replace("\n", ""), kind, beds, special
        self.x0, self.z0, self.x1, self.z1 = x0, z0, x1, z1
        self.building = building_of((x0 + x1) / 2, (z0 + z1) / 2)
        self.number = None      # 病室の番号（あとで振る）

    @property
    def rect(self):
        return (self.x0, self.z0, self.x1, self.z1)

    def __repr__(self):
        return f"{self.floor} {self.building} {self.name or self.special}({self.kind}) x{self.x0:g}-{self.x1:g} z{self.z0:g}-{self.z1:g}"


class Door:
    # 開口。side 'h' は東西に走る壁（z が一定）、'v' は南北に走る壁（x が一定）。x, z は中心
    def __init__(self, floor, x, z, side, w):
        self.floor, self.x, self.z, self.side, self.w = floor, x, z, side, w

    def __repr__(self):
        return f"door {self.side} ({self.x:g},{self.z:g}) w{self.w:g}"


class Recorder(hp.Plan):
    def __init__(self, floor):
        super().__init__(0, 0)
        self.floor = floor
        self.rooms, self.doors, self.marks = [], [], []

    def room(self, x0, z0, x1, z1, name, kind, size=9, at=None):
        self.rooms.append(Room(self.floor, x0, z0, x1, z1, name, kind))

    def door(self, x, z, side, w=1.2, fill=None):
        self.doors.append(Door(self.floor, x, z, side, w))

    def stairs(self, x0, z0, x1, z1, name, up="n"):
        self.rooms.append(Room(self.floor, x0, z0, x1, z1, name, "stair", special="stairs"))

    def ev(self, x0, z0, x1, z1, n=3, name="EV"):
        r = Room(self.floor, x0, z0, x1, z1, name, "staff", special="ev")
        r.cars = n
        self.rooms.append(r)

    def mark(self, x, z, n):
        self.marks.append((n, x, z))

    # 絵だけのものは拾わない
    def box(self, *a, **k): pass
    def label(self, *a, **k): pass
    def note(self, *a, **k): pass
    def roof(self, *a, **k): pass
    def title(self, *a, **k): pass
    def steps(self, *a, **k): pass
    def beds(self, *a, **k): pass


def band(p, x, z0, z1, door_z, items, beds_top=True):
    # hospital_plan.band と同じ並べ方で、部屋を拾う
    for w, name, kind, *rest in items:
        n = rest[0] if rest else 0
        a, b = x, x + w
        if name == "#ev":
            p.ev(a, z0, b, z1, 3)
            p.door((a + b) / 2, door_z, "h", w - 1.0)
        elif name == "#pass":
            p.rooms.append(Room(p.floor, a, z0, b, z1, kind or "", "hall", special="pass"))
            p.door((a + b) / 2, z0, "h", w - 0.4)
            p.door((a + b) / 2, z1, "h", w - 0.4)
        elif name.startswith("#"):
            p.stairs(a, z0, b, z1, name[1:])
            p.door((a + b) / 2, door_z, "h", w - 1.0)
        else:
            p.room(a, z0, b, z1, name, kind)
            p.rooms[-1].beds = n
            if door_z is not None:
                p.door(a + 1.4, door_z, "h")
        x = b


hp.band = band
FUNCS = {"B1F": hp.floor_b1, "1F": hp.floor_1, "2F": hp.floor_2, "3F": hp.floor_3, "4F": hp.floor_4,
         "5F": hp.floor_5, "6F": hp.floor_6, "RF": hp.floor_r}


@functools.lru_cache(maxsize=None)
def floor(name):
    p = Recorder(name)
    FUNCS[name](p)
    # 1 階より上には、病棟東の屋外非常階段への出口がある（平面図の ext_stair）
    rooms = [r for r in p.rooms if r.building]       # 敷地のボイラー棟などは別に作る
    if name == "RF":
        # 階段 2 は塔屋まで上がる
        rooms.insert(0, Room(name, 36, CN, 42, 16, "階段2", "stair", special="stairs"))
        rooms[0].building = "WARD"
    number(name, rooms)
    return rooms, p.doors, p.marks


def number(name, rooms):
    # 病室に番号を振る: 階の数字と、西から順の 2 桁（4 と 9 は飛ばさない。昭和 40 年の市立病院の素朴な付け方）
    if name in ("B1F", "RF") or not name[0].isdigit():
        return
    k = 1
    for r in sorted((r for r in rooms if r.building == "WARD" and r.beds), key=lambda r: (r.z0, r.x0)):
        r.number = int(name[0]) * 100 + k
        k += 1


if __name__ == "__main__":
    for f in FLOORS:
        rooms, doors, marks = floor(f)
        print(f, len(rooms), "rooms", len(doors), "doors", marks)
        for r in rooms:
            print("  ", r, r.number or "")
