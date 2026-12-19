#!/usr/bin/env python3
# 旧 蒼野市立病院の平面図（docs/hospital-layout.svg）を作る
# 座標は m。東が +x、北が +z。病棟の南西角が原点
import sys

S = 5.4                        # 1 m あたりの画素
X0, X1 = -36.0, 90.0           # 各階の図に描く範囲
Z0, Z1 = -44.0, 33.0
PW, PH = (X1 - X0) * S, (Z1 - Z0) * S
GAP = 40
W = int(3 * GAP + 2 * PW)

C = {
    "bg": "#f3f0e8", "ink": "#2a2f2e", "sub": "#6c716c", "head": "#2b3a3a", "accent": "#b9d3c8",
    "ward": "#f4e7cf", "med": "#d6e4ec", "wet": "#cfe5df", "hall": "#fbfaf6", "stair": "#efe0a8",
    "staff": "#e6e1d6", "plant": "#d9d4c7", "dark": "#d8cfdb", "out": "#dde6d2", "roof": "#e3e1da",
    "ev": "#b8b4aa", "red": "#a8473b", "bed": "#ffffff", "iso": "#f1dcd4", "road": "#e9e6dc",
}
F = "font-family=\"Arial,'Hiragino Sans',sans-serif\" font-weight=\"600\""

out = []
def put(s): out.append(s)
def rect(u, v, w, h, fill, stroke="none", sw=1, extra=""):
    put(f'<rect x="{u:.1f}" y="{v:.1f}" width="{w:.1f}" height="{h:.1f}" fill="{fill}" stroke="{stroke}" stroke-width="{sw}" {extra}/>')
def text(u, v, s, size=11, fill=C["ink"], anchor="middle", extra=""):
    put(f'<text x="{u:.1f}" y="{v:.1f}" font-size="{size}" fill="{fill}" text-anchor="{anchor}" {F} {extra}>{s}</text>')

# ---- 建物の形 ----
WARD = (0, 0, 78, 16)          # 病棟: 地下1階〜地上6階
OPD = (0, -32, 78, -16)        # 外来棟: 1〜2階
LINK = (36, -16, 42, 0)        # 中央廊下: 1〜2階
CEN = (54, -16, 78, 0)         # 中央診療棟: 地下1階〜2階
ISO = (-32, -12, -10, 0)       # 伝染病棟: 平屋
BOIL = (58, 24, 74, 31)        # ボイラー棟
EXT = (78.6, 4.0, 82.6, 12.0)  # 病棟東の屋外非常階段
CS, CN = 6.6, 9.4              # 病棟の中廊下
OS, ON = -25.4, -22.6          # 外来棟の中廊下

class Plan:
    def __init__(self, ox, oy):
        self.ox, self.oy = ox, oy
    def uv(self, x, z):
        return self.ox + (x - X0) * S, self.oy + (Z1 - z) * S
    def box(self, x0, z0, x1, z1, fill, stroke=C["ink"], sw=1.5, extra=""):
        u, v = self.uv(x0, z1)
        rect(u, v, (x1 - x0) * S, (z1 - z0) * S, fill, stroke, sw, extra)
    def label(self, x, z, name, size=9, fill=None):
        u, v = self.uv(x, z)
        lines = name.split("\n")
        for i, line in enumerate(lines):
            text(u, v + 3.5 + (i - (len(lines) - 1) / 2) * (size + 1.5), line, size, fill or C["ink"])
    def room(self, x0, z0, x1, z1, name, kind, size=9, at=None):
        self.box(x0, z0, x1, z1, C[kind])
        if name:
            self.label((x0 + x1) / 2, (z0 + z1) / 2 if at is None else at, name, size)
    def door(self, x, z, side, w=1.2, fill=None):
        # side: 'h' は東西に走る壁、'v' は南北に走る壁。x, z は開口の中心
        fill = fill or C["hall"]
        if side == "h":
            u, v = self.uv(x - w / 2, z)
            rect(u, v - 2, w * S, 4, fill)
        else:
            u, v = self.uv(x, z + w / 2)
            rect(u - 2, v, 4, w * S, fill)
    def beds(self, x0, z0, x1, z1, n, top=True):
        # 東西の壁に頭を付けて並べる。廊下側は空ける
        per = (n + 1) // 2
        span = (z1 - z0) - 2.2
        base = z0 + 0.3 if top else z0 + 1.9
        for side in range(2):
            for i in range(per if side == 0 else n - per):
                z = base + (i + 0.5) * span / per
                bx = x0 + 0.25 if side == 0 else x1 - 2.25
                u, v = self.uv(bx, z + 0.45)
                rect(u, v, 2.0 * S, 0.9 * S, C["bed"], "#9b927f", 0.7)
    def steps(self, x0, z0, x1, z1, up="n"):
        # 折り返し階段: 東西 2 列、中央に手すり
        self.box(x0, z0, x1, z1, C["stair"])
        u0, _ = self.uv(x0, 0)
        u1, _ = self.uv(x1, 0)
        n = max(3, int((z1 - z0) / 0.5))
        for i in range(1, n):
            _, v = self.uv(0, z0 + 1.0 + i * (z1 - z0 - 2.0) / n)
            put(f'<line x1="{u0+2:.1f}" y1="{v:.1f}" x2="{u1-2:.1f}" y2="{v:.1f}" stroke="#b8a25e" stroke-width="0.7"/>')
        um, _ = self.uv((x0 + x1) / 2, 0)
        _, va = self.uv(0, z0 + 1.0)
        _, vb = self.uv(0, z1 - 1.0)
        put(f'<line x1="{um:.1f}" y1="{va:.1f}" x2="{um:.1f}" y2="{vb:.1f}" stroke="{C["ink"]}" stroke-width="1.2"/>')
        ua, _ = self.uv((3 * x0 + x1) / 4, 0)
        a, b = (va, vb) if up == "n" else (vb, va)
        d = 4 if a > b else -4
        put(f'<path d="M{ua:.1f} {a:.1f}V{b:.1f}m-3 {d}l3 {-d} 3 {d}" stroke="{C["ink"]}" fill="none" stroke-width="1.1"/>')
    def stairs(self, x0, z0, x1, z1, name, up="n"):
        self.steps(x0, z0, x1, z1, up)
        u, v = self.uv((x0 + x1) / 2, z1)
        text(u, v - 3, name, 8, C["sub"])
    def ev(self, x0, z0, x1, z1, n=3, name="EV"):
        self.box(x0, z0, x1, z1, C["staff"])
        w = (x1 - x0) / n
        for i in range(n):
            a, b = x0 + i * w + 0.25, x0 + (i + 1) * w - 0.25
            self.box(a, z0 + 1.4, b, z1 - 0.3, C["ev"], C["ink"], 0.9)
            u0, v0 = self.uv(a, z1 - 0.3)
            u1, v1 = self.uv(b, z0 + 1.4)
            put(f'<path d="M{u0:.1f} {v0:.1f}L{u1:.1f} {v1:.1f}M{u1:.1f} {v0:.1f}L{u0:.1f} {v1:.1f}" stroke="#8a867c" stroke-width="0.7"/>')
        self.label((x0 + x1) / 2, z0 + 0.7, name, 7, C["sub"])
    def mark(self, x, z, n):
        u, v = self.uv(x, z)
        put(f'<circle cx="{u:.1f}" cy="{v:.1f}" r="7.5" fill="{C["red"]}" stroke="#fff" stroke-width="1.2"/>')
        text(u, v + 3.5, str(n), 10, "#fff")
    def note(self, x, z, s, size=8, fill=None):
        self.label(x, z, s, size, fill or C["sub"])
    def roof(self, box, name=None):
        self.box(*box, "url(#roof)", "#9a978d", 1)
        if name: self.note((box[0] + box[2]) / 2, (box[1] + box[3]) / 2, name)
    def title(self, floor, name, level):
        text(self.ox, self.oy - 12, floor, 18, C["head"], "start")
        text(self.ox + 46, self.oy - 12, name, 15, C["head"], "start")
        text(self.ox + PW, self.oy - 12, level, 12, C["sub"], "end")

def band(p, x, z0, z1, door_z, items, beds_top=True):
    # 中廊下に沿った部屋の列。items: (幅, 名前, 種類, 床数)
    # 名前が # で始まるものは特別: #ev は EV、#pass は通り抜け（種類の欄が名前）、それ以外は階段
    for w, name, kind, *rest in items:
        n = rest[0] if rest else 0
        a, b = x, x + w
        if name == "#ev":
            p.ev(a, z0, b, z1, 3)
            p.door((a + b) / 2, door_z, "h", w - 1.0, C["staff"])
        elif name == "#pass":
            p.box(a, z0, b, z1, C["hall"])
            p.door((a + b) / 2, z0, "h", w - 0.4); p.door((a + b) / 2, z1, "h", w - 0.4)
            if kind: p.note((a + b) / 2, (z0 + z1) / 2, kind)
        elif name.startswith("#"):
            p.stairs(a, z0, b, z1, name[1:], "n")
            p.door((a + b) / 2, door_z, "h", w - 1.0)
        else:
            at = (z1 - 1.0 if beds_top else z0 + 1.0) if n else None
            p.room(a, z0, b, z1, name, kind, 8 if n else 9, at)
            if n: p.beds(a, z0, b, z1, n, beds_top)
            if door_z is not None: p.door(a + 1.4, door_z, "h")
        x = b

# ---- 敷地 ----
def site(p):
    p.box(X0, Z0, X1, Z1, C["out"], "none")
    # 南の市道から車寄せと駐車場へ
    p.box(X0, -44, X1, -41, C["road"], "none"); p.note(-28, -42.5, "市道", 8)
    p.box(26, -41, 52, -32, C["road"], "none")
    p.box(31, -38, 47, -32, "none", "#9aa396", 1, 'stroke-dasharray="4 3"')
    p.box(-6, -41, 22, -34, C["road"], "none"); p.note(8, -37.5, "駐車場", 9)
    for i in range(10):
        u, v = p.uv(-5 + i * 2.6, -41)
        put(f'<line x1="{u:.1f}" y1="{v:.1f}" x2="{u:.1f}" y2="{v - 5 * S:.1f}" stroke="#c9c4b4" stroke-width="1"/>')
    # 東の救急車路と北の裏通路
    p.box(84, -41, 90, 24, C["road"], "none"); p.note(87, -24, "救\n急\n車\n路", 8)
    p.box(X0, 19, 90, 24, C["road"], "none"); p.note(40, 21.5, "裏の通路", 8)
    # 伝染病棟への専用路と植え込み
    p.box(-24, -41, -19, -12, C["road"], "none")
    for x, z, r in [(-6, -6, 2.2), (-6, -1, 2.0), (-6, 4, 2.2), (-6, -11, 2.0), (-34, 8, 2.0), (-28, 12, 1.8), (-14, 12, 2.2),
                    (-14, -26, 2.6), (-32, -30, 2.4), (-4, -22, 1.8), (70, -38, 2.4), (62, -36, 2.0), (80, 28, 1.8), (-30, 28, 2.2)]:
        u, v = p.uv(x, z)
        put(f'<circle cx="{u:.1f}" cy="{v:.1f}" r="{r * S:.1f}" fill="#b9c8a6" stroke="#93a581" stroke-width="1"/>')
    p.note(18, -8, "中庭", 10, "#6e7d63")
    # ボイラー棟と煙突（平屋）
    p.room(*BOIL, "ボイラー棟", "plant", 8)
    u, v = p.uv(76.5, 28)
    put(f'<circle cx="{u:.1f}" cy="{v:.1f}" r="{1.6 * S:.1f}" fill="#bfb8a8" stroke="{C["ink"]}" stroke-width="1.2"/>')
    p.note(80.5, 28, "煙突", 7)
    p.door(66, BOIL[1], "h", 1.6, C["road"])

def iso_roof(p):
    p.roof(ISO, "伝染病棟（平屋）")

def ext_stair(p):
    p.box(78, 7.0, 78.6, 9.0, C["hall"], "none")
    p.steps(*EXT)
    u, v = p.uv(EXT[2] + 0.5, (EXT[1] + EXT[3]) / 2)
    text(u, v, "非常階段", 8, C["sub"], "start", f'transform="rotate(90 {u:.1f} {v:.1f})"')

# ---- 病棟の基準形 ----
NORTH_STD = [(6, "#階段1", ""), (6, "便所", "wet"), (6, "浴室", "wet"), (6, "リネン", "staff"), (6, "処置室", "med"),
             (6, "看護婦\n詰所", "med"), (6, "#階段2", ""), (6, "#ev", ""), (6, "配膳室", "staff"), (6, "汚物\n処理室", "wet"),
             (6, "便所", "wet"), (6, "医師室", "staff"), (6, "休憩室", "staff")]

def ward(p, dept, south, north=NORTH_STD, east_exit=True):
    p.box(*WARD, C["hall"])
    band(p, 0, 0, CS, CS, south)
    band(p, 0, CN, 16, CN, north)
    if east_exit: p.door(78, 8.0, "v", 2.0, C["hall"])
    p.note(27, 8.0, "中廊下　" + dept, 8)
    p.box(51.6, 13.6, 53.6, 15.6, C["ev"], C["ink"], 0.9)   # 配膳室の中の配膳EV

# ---- 階ごと ----
def floor_b1(p):
    site(p); iso_roof(p)
    p.roof(OPD, "外来棟（地下なし）")
    # 空堀: 西は霊柩車へ、東は食品の搬入
    for x0, x1, name in [(12, 18, "霊柩車へ"), (66, 72, "食品搬入")]:
        p.box(x0, 16, x1, 19, "#cfc9ba", "none")
        p.steps(x0 + 0.4, 16.2, x1 - 0.4, 19.0)
        p.note((x0 + x1) / 2 + (8 if x0 > 50 else 0), 21.5, name, 8, C["ink"])
    p.box(*WARD, C["hall"])
    band(p, 0, 0, CS, CS, [(12, "電気室", "plant"), (12, "カルテ書庫", "staff"), (12, "洗濯室", "wet"),
                            (6, "倉庫", "staff"), (6, "リネン庫", "staff"), (6, "食品庫", "wet"), (12, "食器洗浄", "wet")])
    p.room(66, 0, 78, CS, "機械室", "plant")
    band(p, 0, CN, 16, CN, [(6, "#階段1", ""), (6, "前室", "dark"), (12, "霊安室", "dark"), (6, "解剖室", "dark"),
                            (6, "標本庫", "dark"), (6, "#階段2", ""), (6, "#ev", "")])
    p.room(48, CN, 54, 16, "配膳車", "wet", 8, 11.4)
    p.box(51.6, 13.6, 53.6, 15.6, C["ev"], C["ink"], 0.9)
    p.room(54, CN, 78, 16, "給食厨房", "wet")
    # 厨房の作業廊下は東側だけ。西の廊下とは壁で分ける
    p.box(48, CS, 78, CN, C["wet"], C["ink"], 1.5)
    p.note(63, 8.0, "厨房の作業廊下", 7)
    for x in (51, 57, 63, 69): p.door(x, CN, "h", 1.6, C["wet"])
    p.door(51, CS, "h", 1.6, C["wet"]); p.door(57, CS, "h", 1.6, C["wet"])
    p.door(15, 16, "h", 2.4, "#cfc9ba"); p.door(69, 16, "h", 2.4, "#cfc9ba")
    p.door(12, 12.7, "v", 1.4, C["dark"]); p.door(24, 12.7, "v", 1.0, C["dark"])
    # 中央診療棟の地下: 中材は手術部の真下
    p.box(*CEN, C["hall"])
    p.room(54, -16, 72, -5, "中央材料室", "med")
    p.room(72, -16, 78, -10, "器材庫", "staff", 8)
    p.room(72, -10, 78, -5, "中材\nリフト", "med", 8, -8.4)
    p.box(74, -9.6, 77, -7.0, C["ev"], C["ink"], 0.9)
    p.room(54, -5, 66, 0, "滅菌室", "med", 8)
    p.ev(66, -5, 72, 0, 1, name="EV")
    p.stairs(72, -5, 78, 0, "階段5", "n")
    p.door(63, -5, "h", 1.6, C["med"]); p.door(69, -5, "h", 1.6, C["med"]); p.door(75, -5, "h", 1.6, C["med"])
    p.door(72, -7.5, "v", 1.4, C["med"]); p.door(72, -13, "v", 1.2, C["med"])
    p.door(75, 0, "h", 1.6, C["plant"])
    p.note(30, 8.0, "地下廊下", 8)
    p.mark(22.4, 1.4, 2)

def ward_shell_1(p):
    p.box(*WARD, C["hall"])
    band(p, 0, 0, CS, CS, [(6, "院長室", "staff"), (6, "応接室", "staff"), (12, "事務室", "staff"), (6, "医事課", "staff"),
                           (6, "カルテ庫", "staff"), (6, "#pass", ""), (6, "売店", "staff"), (6, "面会\n受付", "staff"),
                           (6, "検体\n検査", "med"), (6, "#pass", ""), (6, "読影室", "med"), (6, "薬品庫", "med")])
    band(p, 0, CN, 16, CN, [(6, "#階段1", ""), (6, "守衛室", "staff"), (6, "#pass", "夜間\n通用口"), (12, "医局", "staff"),
                            (6, "職員\n食堂", "staff"), (6, "#階段2", ""), (6, "#ev", ""), (6, "配膳室", "staff"), (6, "便所", "wet"),
                            (6, "更衣室", "staff"), (6, "倉庫", "staff"), (6, "#pass", "東口")])
    p.box(51.6, 13.6, 53.6, 15.6, C["ev"], C["ink"], 0.9)
    p.note(27, 8.0, "中廊下", 8)

def floor_1(p):
    site(p)
    # 伝染病棟: 患者は南の専用路から、職員は東の植え込み側から
    p.box(*ISO, C["iso"])
    band(p, -32, -12, -6.8, -6.8, [(3.6, "", "iso", 1)] * 6 + [(0.4, "", "iso")])
    p.box(-32, -6.8, -10, -5.2, C["hall"], "none")
    band(p, -32, -5.2, 0, -5.2, [(3.6, "", "iso", 1)] * 4 + [(3.6, "", "med"), (3.6, "", "wet"), (0.4, "", "iso")], False)
    p.note(-15.8, -2.0, "看護", 7); p.note(-12.2, -2.0, "消毒", 7)
    p.note(-21, -6.0, "伝染病棟　隔離病室 10床", 7)
    p.door(-21.6, -12, "h", 1.6, C["road"]); p.door(-10, -6.0, "v", 1.4, C["out"])
    # 外来棟
    p.box(*OPD, C["hall"])
    band(p, 0, -32, OS, OS, [(6, "小児科\n待合", "med"), (6, "小児科", "med"), (6, "小児\n処置", "med"), (6, "外科", "med"),
                             (6, "外科\n処置", "med"), (6, "受付", "staff"), (6, "#pass", "風除室"), (6, "会計", "staff"),
                             (6, "内科1", "med"), (6, "内科2", "med"), (6, "内科3", "med"), (6, "整形\n外科", "med"), (6, "ギプス", "med")])
    band(p, 0, ON, -16, ON, [(6, "#階段3", ""), (6, "予防\n接種", "med"), (6, "便所", "wet"), (6, "小手術室", "med"),
                             (12, "薬局", "med"), (6, "#pass", "玄関\nホール"), (6, "採血", "med"), (6, "内科\n処置", "med"),
                             (6, "便所", "wet"), (6, "#pass", "放射線\n救急へ"), (6, "理学\n療法", "med"), (6, "#階段4", "")])
    p.door(0, -28.7, "v", 1.6, C["out"])   # 小児科の入口
    for x in list(range(2, 34, 5)) + list(range(44, 76, 5)):   # 中待合の長椅子
        p.box(x, -25.2, x + 3.2, -24.7, "#c7b796", "#8f7f5e", 0.6)
    p.note(39, -36.0, "正面玄関", 9, C["ink"])
    p.note(-3.4, -31.5, "小児入口", 7, C["ink"])
    # 中央廊下
    p.box(*LINK, C["hall"]); p.note(39, -8, "中\n央\n廊\n下", 8)
    # 中央診療棟: 放射線と救急
    p.box(*CEN, C["hall"])
    p.room(54, -16, 63, -11, "X線撮影室", "med", 8)
    p.room(54, -11, 63, -8, "操作室", "med", 8)
    p.room(54, -8, 63, -3, "透視室", "med", 8)
    p.room(54, -3, 63, 0, "暗室", "dark", 8)
    p.room(66, -16, 78, -10, "救急処置室", "med", 8)
    p.room(66, -10, 72, -5, "当直医", "staff", 8)
    p.room(72, -10, 78, -5, "救急入口", "hall", 8)
    p.ev(66, -5, 72, 0, 1, name="EV")
    p.stairs(72, -5, 78, 0, "階段5", "n")
    for z in (-13.5, -9.5, -5.5, -1.5): p.door(63, z, "v", 1.2)
    p.door(66, -13, "v", 1.8); p.door(66, -7.5, "v"); p.door(72, -7.5, "v", 1.8); p.door(66, -2.5, "v", 1.8, C["staff"])
    p.door(75, -10, "h", 1.8); p.door(75, -5, "h", 1.6, C["stair"]); p.door(78, -7.5, "v", 2.4, C["road"])
    p.box(78, -11, 84, -4, "none", "#9aa396", 1, 'stroke-dasharray="4 3"')
    p.note(81, -13.4, "救急車寄せ", 7, C["ink"])
    ward_shell_1(p)
    p.door(64.5, -16, "h", 2.4); p.door(64.5, 0, "h", 2.4)
    p.mark(39, -38.6, 0)
    p.mark(34.6, 1.2, 1)

def floor_2(p):
    site(p); iso_roof(p)
    p.box(*LINK, C["hall"]); p.note(39, -8, "中\n央\n廊\n下", 8)
    p.box(*OPD, C["hall"])
    band(p, 0, -32, OS, OS, [(6, "産婦人科", "med"), (6, "内診室", "med"), (6, "眼科", "med"), (6, "視力\n検査", "med"),
                             (6, "耳鼻科", "med"), (6, "耳鼻科\n処置", "med"), (6, "皮膚科", "med"), (6, "歯科", "med"),
                             (6, "心電図", "med"), (6, "脳波", "med"), (6, "検査科", "med"), (6, "細菌\n検査", "med"), (6, "病理", "med")])
    band(p, 0, ON, -16, ON, [(6, "#階段3", ""), (6, "中待合", "hall"), (6, "便所", "wet"), (6, "眼科\n暗室", "dark"),
                             (6, "聴力\n検査", "med"), (6, "外来\n婦長室", "staff"), (6, "#pass", ""), (6, "歯科\n技工", "med"),
                             (6, "便所", "wet"), (6, "採尿", "wet"), (6, "検査\n準備", "med"), (6, "外来\n医師室", "staff"), (6, "#階段4", "")])
    # 中央診療棟の2階は手術部。入口は病棟側の前室だけ
    p.box(*CEN, C["hall"])
    p.room(54, -16, 63, -10.6, "手術室1", "med", 8)
    p.room(54, -10.6, 63, -5.3, "手術室2", "med", 8)
    p.room(54, -5.3, 63, 0, "手術室3", "med", 8)
    p.room(66, -16, 78, -10, "手術室4", "med", 8)
    p.room(66, -10, 72, -5, "手洗い", "wet", 8)
    p.room(72, -10, 78, -5, "器材", "med", 7, -6.0)
    p.box(74, -9.6, 77, -7.6, C["ev"], C["ink"], 0.9)
    p.ev(66, -5, 72, 0, 1, name="EV")
    p.stairs(72, -5, 78, 0, "階段5", "n")
    for z in (-13.3, -8, -2.6): p.door(63, z, "v", 1.6)
    p.door(66, -13, "v", 1.6); p.door(66, -7.5, "v"); p.door(72, -7.5, "v"); p.door(66, -2.5, "v", 1.8, C["staff"])
    p.door(75, -5, "h", 1.6, C["stair"])
    p.note(64.5, -8, "手\n術\n部", 7)
    ward(p, "外科・整形外科病棟",
         [(6, "4床", "ward", 4), (6, "6床", "ward", 6), (6, "6床", "ward", 6), (6, "6床", "ward", 6), (6, "4床", "ward", 4),
          (6, "重症", "ward", 2), (6, "#pass", ""), (6, "6床", "ward", 6), (6, "6床", "ward", 6),
          (6, "回復室", "med"), (6, "手術部\n前室", "med"), (6, "器材庫", "staff"), (6, "麻酔科", "staff")],
         NORTH_STD[:11] + [(6, "医師室", "staff"), (6, "ギプス", "med")])
    p.door(64.5, 0, "h", 2.4, C["med"]); p.door(60, 3.3, "v", 1.2, C["med"])
    p.mark(34.6, 10.8, 3)

def ward_upper(p, floor):
    site(p); iso_roof(p)
    p.roof(OPD, "外来棟の屋上")
    p.roof(LINK)
    if floor == 3:
        # 中央診療棟の屋上は小児病棟のプレイルームから出る庭
        p.box(*CEN, C["out"], "#9a978d", 1.2)
        p.box(56, -14, 76, -2, "#d3e0c4", "#9a978d", 1)
        for x, z in [(59, -11), (64, -5), (72, -12), (74, -4)]:
            u, v = p.uv(x, z); put(f'<circle cx="{u:.1f}" cy="{v:.1f}" r="{1.4 * S:.1f}" fill="#b9c8a6" stroke="#93a581"/>')
        p.note(66, -8.0, "屋上庭園", 9, C["ink"])
    else:
        p.roof(CEN, "中央診療棟\nの屋上")

def floor_3(p):
    ward_upper(p, 3)
    ward(p, "小児科病棟",
         [(6, "4床", "ward", 4), (6, "6床", "ward", 6), (6, "6床", "ward", 6), (6, "6床", "ward", 6), (6, "4床", "ward", 4),
          (6, "重症", "ward", 2), (6, "談話室", "hall"), (6, "6床", "ward", 6), (6, "6床", "ward", 6), (6, "4床", "ward", 4),
          (6, "プレイ\nルーム", "ward"), (6, "院内\n学級", "staff"), (6, "4床", "ward", 4)])
    p.door(63, 0, "h", 2.4, C["out"])
    p.mark(66, -11.6, 4)

def floor_4(p):
    ward_upper(p, 4)
    ward(p, "産婦人科病棟",
         [(6, "4床", "ward", 4), (6, "6床", "ward", 6), (6, "6床", "ward", 6), (6, "6床", "ward", 6), (6, "4床", "ward", 4),
          (6, "重症", "ward", 2), (6, "新生児室", "med"), (6, "授乳室", "ward"), (6, "6床", "ward", 6), (6, "6床", "ward", 6),
          (6, "陣痛室", "ward"), (6, "分娩室1", "med"), (6, "分娩室2", "med")],
         NORTH_STD[:11] + [(6, "沐浴室", "wet"), (6, "医師室", "staff")])
    u, v = p.uv(36.3, CS)
    rect(u, v - 1.5, 5.4 * S, 3, "#8fb7c9")   # 新生児室は廊下側がガラス
    p.mark(39, 1.6, 5)

def floor_5(p):
    ward_upper(p, 5)
    ward(p, "内科病棟",
         [(6, "4床", "ward", 4), (6, "6床", "ward", 6), (6, "6床", "ward", 6), (6, "6床", "ward", 6), (6, "4床", "ward", 4),
          (6, "重症", "ward", 2), (6, "談話室", "hall"), (6, "6床", "ward", 6), (6, "6床", "ward", 6), (6, "4床", "ward", 4),
          (6, "4床", "ward", 4), (6, "個室", "ward", 1), (6, "面会室", "hall")])

def floor_6(p):
    ward_upper(p, 6)
    ward(p, "内科・特別室",
         [(6, "特別室", "ward", 1), (6, "特別室", "ward", 1), (6, "個室", "ward", 1), (6, "個室", "ward", 1), (6, "4床", "ward", 4),
          (6, "重症", "ward", 2), (6, "談話室", "hall"), (6, "6床", "ward", 6), (6, "6床", "ward", 6), (6, "6床", "ward", 6)],
         NORTH_STD[:10], east_exit=False)
    p.room(60, 0, 78, 16, "", "staff")
    for i in range(5):
        p.box(63, 2.0 + i * 2.2, 75, 2.5 + i * 2.2, "#c7b796", "#8f7f5e", 0.6)
    p.box(64, 14.6, 74, 15.4, "#4a5a52", "none"); p.note(69, 13.4, "講堂　黒板", 7)
    p.door(60, 8.0, "v", 2.4); p.door(78, 8.0, "v", 2.0, C["out"])
    p.mark(66, 7.2, 6)

def floor_r(p):
    ward_upper(p, 7)
    p.box(*WARD, C["roof"])
    p.box(36, CN, 48, 16, C["staff"])
    p.steps(36, CN, 42, 16)
    p.room(42, CN, 48, 16, "EV\n機械室", "plant", 8)
    p.note(42, 17.4, "塔屋", 8, C["ink"])
    p.door(39, CN, "h", 3.0, C["roof"])
    p.box(24, 10, 30, 15, C["plant"], C["ink"], 1); p.note(27, 12.5, "高架\n水槽", 7)
    # ネオンの病院名は南の縁に、町へ向けて立つ
    p.box(14, 0.4, 34, 1.4, "#b65a4a", C["ink"], 0.8)
    p.note(24, 2.8, "ネオン看板", 7)
    for i in range(4):
        u0, v = p.uv(52, 3 + i * 3); u1, _ = p.uv(74, 0)
        put(f'<line x1="{u0:.1f}" y1="{v:.1f}" x2="{u1:.1f}" y2="{v:.1f}" stroke="#7d7a72" stroke-width="1" stroke-dasharray="2 2"/>')
    p.note(63, 14.4, "物干し場", 9, C["ink"])
    p.box(0, 0, 78, 16, "none", C["ink"], 2.5)
    p.mark(63, 7.6, 7)

# ---- 断面 ----
LEVELS = [("B1F", -4.0), ("1F", 0.0), ("2F", 4.2), ("3F", 7.8), ("4F", 11.4), ("5F", 15.0), ("6F", 18.6), ("RF", 22.2)]

def section(ox, oy, w, h):
    s = 7.0
    text(ox, oy - 12, "断面", 18, C["head"], "start")
    text(ox + 52, oy - 12, "南北方向　x = 39（中央廊下と階段2）", 13, C["head"], "start")
    base = oy + h - 26
    def v(y): return base - (y + 4.6) * s
    def u(z): return ox + 74 + (z + 40) * s
    put(f'<line x1="{u(-42):.1f}" y1="{v(0):.1f}" x2="{u(30):.1f}" y2="{v(0):.1f}" stroke="#93a581" stroke-width="2"/>')
    for (name, y), (_, y2) in zip(LEVELS, LEVELS[1:]):
        rect(u(0), v(y2), 16 * s, (y2 - y) * s, C["ward"] if y >= 4.2 else C["staff"], C["ink"], 1.1)
        if 0 <= y <= 4.2:
            rect(u(-32), v(y2), 16 * s, (y2 - y) * s, C["med"], C["ink"], 1.1)
        if y in (0, 4.2):
            rect(u(-16), v(y2 - (0.6 if y else 0)), 16 * s, (y2 - (0.6 if y else 0) - y) * s, C["hall"], C["ink"], 1.1)
        text(ox + 4, v(y) - 4, name, 11, C["head"], "start")
        text(ox + 66, v(y) - 4, "±0" if y == 0 else f"{y:+.1f}", 9, C["sub"], "end")
    text(ox + 4, v(22.2) - 4, "RF", 11, C["head"], "start")
    text(ox + 66, v(22.2) - 4, "+22.2", 9, C["sub"], "end")
    rect(u(9.4), v(25.6), 6.6 * s, 3.4 * s, C["staff"], C["ink"], 1.1)
    text(u(12.7), v(23.4), "塔屋", 9)
    rect(u(-40), v(3.4), 8 * s, 0.6 * s, C["roof"], C["ink"], 1)
    text(u(-36), v(3.4) - 4, "車寄せ", 8, C["sub"])
    text(u(-24), v(1.6), "外来棟", 9); text(u(-8), v(1.6), "中央廊下", 8); text(u(-8), v(9.0), "中庭", 8, C["sub"])
    text(u(8), v(9.4), "病棟", 9)
    rect(u(16), v(0), 3 * s, 4.0 * s, "#cfc9ba", C["ink"], 1)
    text(u(17.5), v(-5.4), "空堀", 8, C["sub"])
    text(u(28), v(-1.6), "北 →", 9, C["sub"])

def main():
    floors = [
        ("B1F", "霊安室・厨房・中材", "−4.0 m", floor_b1),
        ("1F", "外来・救急・放射線・事務", "±0 m", floor_1),
        ("2F", "外科病棟・手術部・外来", "+4.2 m", floor_2),
        ("3F", "小児科病棟・屋上庭園", "+7.8 m", floor_3),
        ("4F", "産婦人科病棟", "+11.4 m", floor_4),
        ("5F", "内科病棟", "+15.0 m", floor_5),
        ("6F", "内科・特別室・講堂", "+18.6 m", floor_6),
        ("RF", "屋上・塔屋・物干し場", "+22.2 m", floor_r),
    ]
    rows = 5
    H = int(150 + 4 * (PH + 56) + 300)
    put(f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}">')
    put('<title>HOSPITAL ｜ 旧 蒼野市立病院 平面図</title>')
    put('<defs><pattern id="roof" width="10" height="10" patternUnits="userSpaceOnUse"><rect width="10" height="10" fill="#e3e1da"/><path d="M0 10L10 0" stroke="#cfcbc0"/></pattern></defs>')
    rect(0, 0, W, H, C["bg"])
    rect(0, 0, W, 96, C["head"])
    rect(34, 24, 30, 48, "none", C["accent"], 3)
    rect(46, 30, 6, 36, C["accent"]); rect(37, 45, 24, 6, C["accent"])
    text(82, 66, "HOSPITAL", 46, "#f7f5ee", "start")
    text(352, 50, "旧　蒼野市立病院", 24, "#f7f5ee", "start")
    text(354, 76, "AONO MUNICIPAL HOSPITAL　/　昭和40年竣工・平成12年閉院", 13, C["accent"], "start")
    text(W - GAP, 48, "平面図　改訂 02", 20, "#f7f5ee", "end")
    text(W - GAP, 74, "開院時 215床（一般 205・伝染 10）　地下1階・地上6階", 13, C["accent"], "end")
    for i, (fl, name, lv, fn) in enumerate(floors):
        col, row = i % 2, i // 2
        ox = GAP + col * (PW + GAP)
        oy = 150 + row * (PH + 56)
        p = Plan(ox, oy)
        put(f'<svg x="{ox:.1f}" y="{oy:.1f}" width="{PW:.1f}" height="{PH:.1f}" viewBox="{ox:.1f} {oy:.1f} {PW:.1f} {PH:.1f}" overflow="hidden">')
        fn(p)
        if fl not in ("B1F", "RF"): ext_stair(p)
        put('</svg>')
        p.title(fl, name, lv)
        text(ox + PW - 6, oy + 16, "↑ 北", 11, C["sub"], "end")
    ox, oy = GAP, 150 + 4 * (PH + 56)
    section(ox, oy, PW, 250)
    lx, ly = GAP + PW + GAP, oy
    text(lx, ly - 12, "凡例と見どころ", 18, C["head"], "start")
    legend = [("ward", "病室"), ("med", "診療・検査"), ("wet", "水回り"), ("staff", "事務・職員"), ("plant", "設備"),
              ("dark", "霊安・暗室"), ("iso", "伝染病棟"), ("stair", "階段")]
    for i, (k, s) in enumerate(legend):
        u = lx + (i % 4) * 150
        v = ly + 8 + (i // 4) * 24
        rect(u, v, 14, 14, C[k], C["ink"], 1)
        text(u + 20, v + 12, s, 11, C["ink"], "start")
    spots = ["0 車寄せ　閉院の横断幕", "1 カルテ庫　空の棚と移送リスト", "2 カルテ書庫　残された第1号のカルテ",
             "3 外科詰所　最後の勤務表", "4 屋上庭園　子どもたちの花壇", "5 新生児室　開院記念の写真",
             "6 講堂　戴帽式の写真と寄せ書き", "7 物干し場　取り込まれないシーツ"]
    for i, s in enumerate(spots):
        u = lx + (i % 2) * 320
        v = ly + 84 + (i // 2) * 26
        put(f'<circle cx="{u + 8}" cy="{v - 4}" r="8" fill="{C["red"]}"/>')
        text(u + 8, v - 0.5, s[0], 10, "#fff")
        text(u + 22, v, s[2:], 11, C["ink"], "start")
    v = ly + 84 + 4 * 26 + 8
    for i, s in enumerate(["階段1・2: 地下1階〜6階（階段2は屋上まで）。外来棟2階へは階段3・4と、中央廊下経由で病棟のEV。",
                           "階段5と救急・手術EV: 中央診療棟の地下1階〜2階。非常階段: 病棟東の外、1〜6階。",
                           "手術部の入口は病棟2階の前室だけ。遺体は寝台EVで霊安室、配膳は配膳EVで厨房と直結。",
                           "EVは停止。病棟の寝台用のかごは扉が開いたまま、昇降路の底にある。"]):
        text(lx, v + i * 20, s, 11, C["sub"], "start")
    u, v = lx, H - 24
    rect(u, v, 10 * S, 5, C["head"]); text(u + 10 * S + 8, v + 6, "10 m", 11, C["ink"], "start")
    put('</svg>')
    sys.stdout.write("\n".join(out) + "\n")

if __name__ == "__main__":
    main()
