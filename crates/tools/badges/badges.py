# VARM のランクバッジとキルバッジ（64x64）を描く
#   python3 crates/tools/badges/badges.py crates/varm/badges [一覧.png]
import colorsys, math, struct, zlib, sys, os

OUT = sys.argv[1]
PREVIEW = sys.argv[2] if len(sys.argv) > 2 else None
N = 64
CELLS = [(x, y) for y in range(N) for x in range(N)]

def png(path, w, h, rows):
    raw = b''.join(b'\x00' + bytes(sum(r, ())) for r in rows)
    def chunk(t, d):
        c = struct.pack('>I', len(d)) + t + d
        return c + struct.pack('>I', zlib.crc32(t + d) & 0xffffffff)
    with open(path, 'wb') as f:
        f.write(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 6, 0, 0, 0))
                + chunk(b'IDAT', zlib.compress(raw, 9)) + chunk(b'IEND', b''))

def hexc(s):
    return tuple(int(s[i:i + 2], 16) for i in (0, 2, 4))

def ramp(anchors, n=12):
    cs = [hexc(a) for a in anchors]
    out = []
    for i in range(n):
        t = i / (n - 1) * (len(cs) - 1)
        k = min(int(t), len(cs) - 2)
        f = t - k
        out.append(tuple(round(a + (b - a) * f) for a, b in zip(cs[k], cs[k + 1])))
    return out

# 明るさの段（暗い → 明るい）
GOLD = [hexc(s) for s in ['2a1704', '4a2a08', '6e420c', '935a12', 'b8741a', 'd48f22', 'eaa82c',
                          'f7c03c', 'ffd45a', 'ffe486', 'fff1b8', 'fffbe8']]
GREEN = ramp(['0a200e', '1c5222', '35913a', '78d05c', 'e8ffd2'])
BRONZE = ramp(['241006', '5a2c12', 'a05a2c', 'd99058', 'ffe2c6'])
SILVER = ramp(['181c22', '48505a', '8a94a0', 'c8d0da', 'ffffff'])
SILVER_FIELD = ramp(['0e1216', '343c46', '646e7a', '9aa4b0', 'dfe5ec'])
PLATINUM = ramp(['0a2026', '235660', '5aa6ac', 'aee4e2', 'f6ffff'])
PLAT_FIELD = ramp(['061c22', '154a52', '3a8c94', '86d0d0', 'e6fbfb'])
DIAMOND = ramp(['0a1440', '1c4cb8', '3aa2f6', 'aef0ff', 'ffffff'])
WHITE = [hexc(s) for s in ['8c8a86', 'aeaca6', 'cac8c2', 'e0ded8', 'efede8', 'f8f7f3', 'ffffff']]

def dark(c, k=0.55):
    return tuple(round(v * k) for v in c)

# ---- 形 ----
def poly_inside(pts):
    def f(px, py):
        hit = False
        for i in range(len(pts)):
            (ax, ay), (bx, by) = pts[i], pts[i - 1]
            if (ay > py) != (by > py) and px < ax + (py - ay) * (bx - ax) / (by - ay):
                hit = not hit
        return hit
    return f

def circle(px, py):
    return math.hypot(px - 32, py - 32) <= 28.5

def rounded_square(px, py):
    r, h = 9, 26
    dx, dy = max(abs(px - 32) - (h - r), 0), max(abs(py - 32) - (h - r), 0)
    return math.hypot(dx, dy) <= r

HEXAGON = poly_inside([(32 + 30.5 * math.cos(math.radians(-90 + 60 * k)),
                        32 + 30.5 * math.sin(math.radians(-90 + 60 * k))) for k in range(6)])

def shield_hw(y):
    if y < 3 or y > 61: return 0
    if y < 7: return 19 + (y - 3)
    if y <= 36: return 23
    t = (y - 36) / 25.5
    return 23 * (1 - t ** 1.7) ** 0.9

def shield(px, py):
    return abs(px - 32) <= shield_hw(py)

OCTAGON = poly_inside([(32 + 31 * math.cos(math.radians(22.5 + 45 * k)),
                        32 + 31 * math.sin(math.radians(22.5 + 45 * k))) for k in range(8)])



# ---- 距離 ----
def distances(inside):
    ins = lambda x, y: inside(x + 0.5, y + 0.5)
    edge = [(x, y) for x in range(-1, N + 1) for y in range(-1, N + 1) if not ins(x, y) and any(
        ins(x + dx, y + dy) for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)))]
    return {(x, y): min(math.hypot(x - ex, y - ey) for ex, ey in edge) for x, y in CELLS if ins(x, y)}

def smooth(a, b, v):
    t = min(1, max(0, (v - a) / (b - a)))
    return t * t * (3 - 2 * t)

def box_sdf(px, py, b):
    x0, y0, x1, y1 = b
    dx = max(x0 - px, 0, px - x1)
    dy = max(y0 - py, 0, py - y1)
    if dx == 0 and dy == 0:
        return -min(px - x0, x1 - px, py - y0, y1 - py)
    return math.hypot(dx, dy)

# ローマ数字（上下に横棒のある形）
def roman(n, cy):
    sw, g, hh = 4, 4, 20
    top, bot = cy - hh / 2, cy + hh / 2
    width = n * sw + (n - 1) * g
    x0 = 32 - width / 2
    boxes = [(x0 + i * (sw + g), top, x0 + i * (sw + g) + sw, bot) for i in range(n)]
    boxes += [(x0 - 2, top, x0 + width + 2, top + 3), (x0 - 2, bot - 3, x0 + width + 2, bot)]
    return boxes

def mark_sdf(x, y, boxes):
    if not boxes:
        return 99
    if callable(boxes):
        return boxes(x + 0.5, y + 0.5)
    return min(box_sdf(x + 0.5, y + 0.5, b) for b in boxes)

def seg_t(px, py, ax, ay, bx, by):
    vx, vy = bx - ax, by - ay
    t = max(0, min(1, ((px - ax) * vx + (py - ay) * vy) / (vx * vx + vy * vy)))
    return t, math.hypot(px - ax - vx * t, py - ay - vy * t)

def taper(px, py, a, b, r0, r1):
    t, d = seg_t(px, py, *a, *b)
    return d - (r0 + (r1 - r0) * t)

def leaf(px, py, cx, cy, a, b, ang):
    c, s = math.cos(ang), math.sin(ang)
    u = (px - cx) * c + (py - cy) * s
    v = -(px - cx) * s + (py - cy) * c
    # 両端のとがった葉（二つの円の重なり）
    r = (a * a + b * b) / (2 * b)
    return max(math.hypot(u, v - (b - r)), math.hypot(u, v + (b - r))) - r

# 双葉
def sprout(px, py):
    stem = taper(px, py, (32, 45), (32, 30), 2.2, 2.0)
    left = leaf(px, py, 24.5, 25.5, 9.0, 4.6, math.radians(28))
    right = leaf(px, py, 39.5, 25.5, 9.0, 4.6, math.radians(-28))
    return min(stem, left, right)

L = (-0.55, -0.7, 0.45)
_l = math.sqrt(sum(v * v for v in L)); L = tuple(v / _l for v in L)
HV = (L[0], L[1], L[2] + 1)
_h = math.sqrt(sum(v * v for v in HV)); HV = tuple(v / _h for v in HV)

def normal(H, x, y):
    hx = (H.get((x + 1, y), 0) - H.get((x - 1, y), 0)) / 2
    hy = (H.get((x, y + 1), 0) - H.get((x, y - 1), 0)) / 2
    nx, ny, nz = -hx, -hy, 1.0
    nl = math.sqrt(nx * nx + ny * ny + nz * nz)
    return nx / nl, ny / nl, nz / nl

def shade(n):
    nx, ny, nz = n
    diff = max(0, nx * L[0] + ny * L[1] + nz * L[2])
    spec = max(0, nx * HV[0] + ny * HV[1] + nz * HV[2]) ** 40
    ry = 2 * nz * ny
    return diff, spec, ry

def pick(r, v):
    return r[max(2, min(len(r) - 1, round(v * (len(r) - 1) * 0.92)))] + (255,)

class Metal:
    """縁が盛り上がり、溝の内側がゆるく膨らむ金属の板"""
    def __init__(self, inside, rim, field=None, rim_w=7.0, seam_w=9.5):
        self.D = distances(inside)
        self.rim, self.field = rim, field or rim
        self.RIM, self.SEAM = rim_w, seam_w
        base = {}
        for c in CELLS:
            d = self.D.get(c)
            if d is None:
                base[c] = 0.0
            elif d <= rim_w:
                h = 3.2 * math.sin(min(1, (d - 0.5) / (rim_w - 0.5)) * math.pi * 0.5) ** 0.7
                base[c] = h - 1.8 * smooth(rim_w - 2.0, rim_w, d)
            elif d <= seam_w:
                base[c] = 1.4
            else:
                base[c] = 1.4 + 3.0 * (1 - math.exp(-(d - seam_w) / 5.0))
        fld = [c for c in CELLS if self.D.get(c, 0) > seam_w + 0.5]
        for _ in range(8):
            nb = dict(base)
            for x, y in fld:
                vs = [base[(x + dx, y + dy)] for dx in (-1, 0, 1) for dy in (-1, 0, 1)
                      if self.D.get((x + dx, y + dy), 0) > seam_w + 0.5]
                nb[(x, y)] = sum(vs) / len(vs)
            base = nb
        self.base = base
        ys = [y for x, y in fld]
        self.top, self.bot = min(ys), max(ys)

    def draw(self, boxes):
        D, rim, field = self.D, self.rim, self.field
        H = {c: self.base[c] + 1.6 * smooth(0.8, -0.6, mark_sdf(*c, boxes)) for c in CELLS}
        img = [[(0, 0, 0, 0)] * N for _ in range(N)]
        hz0 = self.top + 0.45 * (self.bot - self.top)
        for x, y in CELLS:
            d = D.get((x, y))
            if d is None:
                continue
            if d < 1.2:
                img[y][x] = dark(rim[0]) + (255,)
                continue
            s = mark_sdf(x, y, boxes)
            if 0.3 < s < 1.3:
                img[y][x] = dark(field[0], 0.8) + (255,)
                continue
            if self.RIM < d < self.RIM + 1.1:
                img[y][x] = rim[1] + (255,)
                continue
            n = normal(H, x, y)
            diff, spec, ry = shade(n)
            if s <= 0.3:
                w = 0.45 + 0.6 * (diff - 0.6) + 0.8 * spec + 0.25 * (1 - n[1])
                img[y][x] = WHITE[max(0, min(len(WHITE) - 1, round(w * (len(WHITE) - 1))))] + (255,)
                continue
            if d > self.SEAM:
                # 映り込み: 上は空で明るく、曲がった水平線で暗くなり、下へまた明るむ
                hz = hz0 + 0.025 * (x + 0.5 - 32) ** 2
                if y < hz:
                    v = 0.98 - 0.22 * (y - self.top) / max(1, hz - self.top)
                else:
                    v = 0.3 + 0.3 * min(1, (y - hz) / 18)
                v += 0.1 * (diff - 0.6) + 0.9 * spec
                img[y][x] = pick(field, v)
                continue
            env = 0.55 - 0.45 * ry
            if ry > 0.12: env -= 0.12
            v = 0.15 + 0.35 * diff + 0.45 * env + 0.9 * spec - 0.006 * (y - 10)
            img[y][x] = pick(rim, v)
        return img

def tri_inside(a, b, c):
    def f(px, py):
        def side(p, q):
            return (q[0] - p[0]) * (py - p[1]) - (q[1] - p[1]) * (px - p[0])
        s1, s2, s3 = side(a, b), side(b, c), side(c, a)
        return (s1 >= 0 and s2 >= 0 and s3 >= 0) or (s1 <= 0 and s2 <= 0 and s3 <= 0)
    return f

# 宝石を少し小さくして、周りに光の余白を残す
def sc(p, k=0.86, cx=32, cy=33):
    return (cx + (p[0] - cx) * k, cy + (p[1] - cy) * k)

T = [sc(p) for p in [(17, 5), (25, 5), (39, 5), (47, 5)]]
G = [sc(p) for p in [(4, 22), (17, 22), (32, 22), (47, 22), (60, 22)]]
B = sc((32, 61))
P = [sc(p) for p in [(18, 40), (32, 40), (46, 40)]]
GEM = poly_inside([T[0], T[3], G[4], B, G[0]])
# 面ごとの明るさと、光の分かれる色（c 水色、v 紫、p 桃）
FACETS = [
    (tri_inside(G[0], T[0], G[1]), 0.68, 'c'), (tri_inside(T[0], T[1], G[1]), 0.95, None),
    (tri_inside(T[1], G[1], G[2]), 0.6, 'v'), (tri_inside(T[1], T[2], G[2]), 0.9, None),
    (tri_inside(T[2], G[2], G[3]), 0.45, 'c'), (tri_inside(T[2], T[3], G[3]), 0.75, 'p'),
    (tri_inside(T[3], G[3], G[4]), 0.3, 'v'),
    (tri_inside(G[0], G[1], P[0]), 0.72, 'p'), (tri_inside(G[1], P[0], B), 1.0, None),
    (tri_inside(G[1], G[2], P[1]), 0.5, 'c'), (tri_inside(G[1], P[1], B), 0.8, 'v'),
    (tri_inside(G[2], P[1], B), 0.32, None), (tri_inside(G[2], G[3], P[1]), 0.66, 'p'),
    (tri_inside(G[3], P[2], B), 0.22, 'v'), (tri_inside(G[3], G[4], P[2]), 0.5, 'c'),
    (tri_inside(G[0], P[0], B), 0.58, 'v'), (tri_inside(G[4], P[2], B), 0.16, None),
]
TINT = {'c': (120, 255, 255), 'v': (190, 150, 255), 'p': (255, 170, 230)}
GLOW = (140, 215, 255)

def mix(a, b, t):
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))

def over(dst, src, a):
    if dst[3] == 0:
        return src + (round(a * 255),)
    return mix(dst[:3], src, a) + (255,)

# 四方に伸びる光
def sparkle(img, cx, cy, l):
    for k in range(-l, l + 1):
        t = abs(k) / l
        a = (1 - t) ** 1.3
        c = mix((255, 255, 255), (170, 235, 255), t)
        for x, y in ((cx + k, cy), (cx, cy + k)):
            if 0 <= x < N and 0 <= y < N and a > 0.05:
                img[y][x] = over(img[y][x], c, min(1, a * 1.2))
    for dx, dy in ((1, 1), (1, -1), (-1, 1), (-1, -1)):
        img[cy + dy][cx + dx] = over(img[cy + dy][cx + dx], (225, 248, 255), 0.7)

class Facets:
    """面ごとに明るさを決めた宝石"""
    def __init__(self, inside, r):
        self.D = distances(inside)
        self.r = r

    def draw(self, boxes):
        img = [[(0, 0, 0, 0)] * N for _ in range(N)]
        inside = list(self.D)
        for x, y in CELLS:
            d = self.D.get((x, y))
            if d is None:
                # 周りの淡い光
                g = min(math.hypot(x - ix, y - iy) for ix, iy in inside if abs(x - ix) < 8 and abs(y - iy) < 8) if any(
                    abs(x - ix) < 8 and abs(y - iy) < 8 for ix, iy in inside) else 99
                if g < 7:
                    img[y][x] = GLOW + (round(120 * (1 - g / 7) ** 2),)
                continue
            if d < 1.2:
                img[y][x] = dark(self.r[1], 0.6) + (255,)
                continue
            px, py = x + 0.5, y + 0.5
            v, tint = next(((v, t) for f, v, t in FACETS if f(px, py)), (0.5, None))
            v += 0.02 - 0.004 * (y - 8)
            streak = 0 <= (px + py) - 36 < 2.5 or 0 <= (px + py) - 42 < 1.2
            if streak:
                v = max(v + 0.3, 1.05)
            if d < 2.4 and py < 10.5:
                v = max(v, 1.0)
            c = pick(self.r, v)[:3]
            if tint and not streak:
                c = mix(c, TINT[tint], 0.28)
            img[y][x] = c + (255,)
        sparkle(img, 51, 9, 8)
        sparkle(img, 12, 41, 4)
        return img

# ---- 王冠 ----
def ellipse(cx, cy, rx, ry):
    return lambda px, py: ((px - cx) / rx) ** 2 + ((py - cy) / ry) ** 2 <= 1

CROWN_PEAKS = poly_inside([(10, 44), (9, 15), (23, 32), (32, 8), (41, 32), (55, 15), (54, 44)])
CROWN_CAP = lambda px, py: py < 44 and ((px - 32) / 21) ** 2 + ((py - 38) / 18) ** 2 <= 1
CROWN_BAND = lambda px, py: 8 <= px <= 56 and 40 + 0.006 * (px - 32) ** 2 <= py <= 53 + 0.006 * (px - 32) ** 2
CROWN_BALLS = [ellipse(32, 8, 4.0, 4.0), ellipse(9.5, 15, 3.6, 3.6), ellipse(54.5, 15, 3.6, 3.6)]
RUBY = ellipse(32, 46.5, 6.5, 4.6)
RUBY_R = ramp(['2a0206', '780a1a', 'd01c34', 'ff7088', 'fff0f4'])
VELVET = ramp(['0a0103', '1e0306', '360810', '561220', '7a2232'])
RED_METAL = ramp(['140103', '420510', '8a0a18', 'd41426', 'ff5a50', 'ffe0d4'])

def blur_height(D, f, passes=4):
    H = {c: f(d) for c, d in D.items()}
    for _ in range(passes):
        H = {(x, y): sum(H.get((x + dx, y + dy), 0) for dx in (-1, 0, 1) for dy in (-1, 0, 1)) / 9
             for (x, y) in D}
    return H

class Crown:
    """赤い帽子に金の山と帯、真ん中にルビー"""
    def __init__(self):
        self.cap = distances(CROWN_CAP)
        self.peaks = distances(CROWN_PEAKS)
        self.band = distances(CROWN_BAND)
        self.balls = [distances(b) for b in CROWN_BALLS]
        self.ruby = distances(RUBY)

    def gold(self, img, D, top, bot, depth=3.5, soft=3.0, ball=False, shift=0.0, r=GOLD):
        H = blur_height(D, lambda d: depth * (1 - math.exp(-d / soft)))
        for (x, y), d in D.items():
            if d < 1.2:
                img[y][x] = dark(r[0], 0.7) + (255,)
                continue
            n = normal(H, x, y)
            diff, spec, ry = shade(n)
            if ball:
                v = 0.3 + 0.75 * diff + 1.4 * spec
            else:
                # 筒の映り込み: 左に白い照り、中ほど右に暗い帯、右端に照り返し
                c = (x + 0.5 - 32) / 25 + shift
                if c < -0.72: e = 0.5
                elif c < -0.32: e = 0.7 + 0.45 * max(0, 1 - abs(c + 0.52) / 0.12) + 0.08
                elif c < 0.05: e = 0.56
                elif c < 0.45: e = 0.1
                elif c < 0.8: e = 0.4
                else: e = 0.82
                v = e - 0.12 * (y - top) / max(1, bot - top)
                if d < 4.5:
                    v += 0.7 * (diff - 0.6)
                v += 1.2 * spec
                if d < 2.3 and n[1] < -0.3:
                    v = max(v, 0.95)  # 上を向いた縁の照り
            img[y][x] = r[max(1, min(11, round(v * 11)))] + (255,)

    def draw(self, boxes):
        img = [[(0, 0, 0, 0)] * N for _ in range(N)]
        # 帽子（ビロード）
        H = blur_height(self.cap, lambda d: 4 * (1 - math.exp(-d / 6)))
        for (x, y), d in self.cap.items():
            if d < 1.2:
                img[y][x] = dark(VELVET[0]) + (255,)
                continue
            diff, spec, ry = shade(normal(H, x, y))
            v = 0.25 + 0.6 * diff + 0.3 * spec ** 0.3
            img[y][x] = VELVET[max(0, min(11, round(v * 11)))] + (255,)
        self.gold(img, self.peaks, 9, 44, r=RED_METAL)
        for b in self.balls:
            self.gold(img, b, 3, 20, depth=3.0, soft=1.6, ball=True)
        self.gold(img, self.band, 38, 56, depth=2.6, soft=2.0, shift=0.1)
        # ルビー
        H = {c: min(d, 2.2) for c, d in self.ruby.items()}
        for (x, y), d in self.ruby.items():
            if d < 1.2:
                img[y][x] = dark(RUBY_R[0]) + (255,)
                continue
            n = normal(H, x, y)
            diff, spec, ry = shade(n)
            v = 0.3 + 0.6 * diff + 0.9 * spec
            if n[2] > 0.98:
                v = 0.55 + 0.004 * (x - 32) * -4 + (0.35 if 0 <= (x + y) - 74 < 2 else 0)
            img[y][x] = RUBY_R[max(0, min(11, round(v * 11)))] + (255,)
        # 周りの淡い金の光
        solid = [(x, y) for x, y in CELLS if img[y][x][3] == 255]
        for x, y in CELLS:
            if img[y][x][3]:
                continue
            near = [math.hypot(x - sx, y - sy) for sx, sy in solid if abs(x - sx) < 7 and abs(y - sy) < 7]
            if near and min(near) < 7:
                img[y][x] = (255, 90, 80, round(110 * (1 - min(near) / 7) ** 2))
        return img


RANKS = [
    ('green', Metal(circle, GREEN), [None]),
    ('bronze', Metal(rounded_square, BRONZE), [1, 2, 3]),
    ('silver', Metal(HEXAGON, SILVER, SILVER_FIELD), [1, 2, 3]),
    ('gold', Metal(shield, GOLD), [1, 2, 3]),
    ('platinum', Metal(OCTAGON, PLATINUM, PLAT_FIELD), [1, 2, 3]),
    ('diamond', Facets(GEM, DIAMOND), [None]),
    ('professional', Crown(), [None]),
]
MARK_Y = {'platinum': 31}

def scaled(rows_of_imgs, s, bg, pad):
    cols = max(len(r) for r in rows_of_imgs)
    w = cols * (N * s + pad) + pad
    h = len(rows_of_imgs) * (N * s + pad) + pad
    out = [[bg] * w for _ in range(h)]
    for j, row in enumerate(rows_of_imgs):
        for i, img in enumerate(row):
            ox, oy = pad + i * (N * s + pad), pad + j * (N * s + pad)
            for y in range(N):
                for x in range(N):
                    p = img[y][x]
                    if p[3]:
                        for yy in range(s):
                            for xx in range(s):
                                out[oy + y * s + yy][ox + x * s + xx] = p
    return w, h, out

# ---- キルバッジ: 菱形の板に照準。倒した数ほどレア度の色が上がる ----
RARE = [ramp(['16181c', '4a5058', '9aa2ac', 'dfe4ea', 'ffffff']),
        ramp(['06200e', '0e5a26', '22a84a', '8af0a0', 'f0fff4']),
        ramp(['061436', '0c3c9a', '2a7cf0', '9ad0ff', 'f4faff']),
        ramp(['1a0630', '4a1488', '9040e0', 'd8a8ff', 'fbf4ff']),
        ramp(['202020', '585858', 'a0a0a0', 'e0e0e0', 'ffffff'])]
RARE_GLOW = [None, (90, 255, 140), (90, 170, 255), (200, 120, 255), (255, 255, 255)]
RHOMB = poly_inside([(32, 2), (62, 32), (32, 62), (2, 32)])

def crosshair(px, py):
    px, py = 32 + (px - 32) / 0.82, 31 + (py - 32) / 0.82
    ring = abs(math.hypot(px - 32, py - 31) - 10.5) - 2.0
    ticks = min(box_sdf(px, py, b) for b in [(30.3, 12, 33.7, 22.5), (30.3, 39.5, 33.7, 50),
                                             (13, 29.3, 23.5, 32.7), (40.5, 29.3, 51, 32.7)])
    return min(ring, ticks, math.hypot(px - 32, py - 31) - 2.6) * 0.82

def glow(img, color, reach, strength):
    solid = [(x, y) for x, y in CELLS if img[y][x][3] == 255]
    for x, y in CELLS:
        if img[y][x][3]:
            continue
        near = [math.hypot(x - sx, y - sy) for sx, sy in solid if abs(x - sx) < reach and abs(y - sy) < reach]
        if near and min(near) < reach:
            img[y][x] = color + (round(strength * (1 - min(near) / reach) ** 2),)

# 丸く磨いた玉
def ball(img, cx, cy, r, colors):
    D = distances(lambda px, py: math.hypot(px - cx, py - cy) <= r)
    H = blur_height(D, lambda d: r * (1 - math.exp(-d / (r * 0.6))), 2)
    for (x, y), d in D.items():
        if d < 1.0:
            img[y][x] = dark(colors[0], 0.7) + (255,)
            continue
        diff, spec, ry = shade(normal(H, x, y))
        v = 0.25 + 0.75 * diff + 1.4 * spec
        img[y][x] = colors[max(1, min(len(colors) - 1, round(v * (len(colors) - 1))))] + (255,)

# 白い照準は残して、板を斜めの虹色に染める
def rainbow(img):
    for x, y in CELLS:
        p = img[y][x]
        if p[3] < 255 or (min(p[:3]) > 200 and max(p[:3]) - min(p[:3]) < 20):
            continue
        r, g, b = colorsys.hls_to_rgb(((x + y * 0.6) / 70) % 1, min(0.92, 0.18 + sum(p[:3]) / 765 * 0.75), 0.85)
        img[y][x] = (round(r * 255), round(g * 255), round(b * 255), 255)

def kill_badge(count, head):
    r = RARE[count - 1]
    img = Metal(RHOMB, r, r, rim_w=6.5, seam_w=9).draw(crosshair)
    if count == 5:
        rainbow(img)
    if head:  # 頭を撃ち抜いたときは、照準の真ん中にルビー
        ball(img, 32, 32, 3.4, RUBY_R)
    if RARE_GLOW[count - 1]:
        glow(img, RARE_GLOW[count - 1], 3 + count, 60 + count * 25)
    for i in range(max(0, count - 2)):
        sparkle(img, [50, 13, 52][i], [12, 50, 50][i], [6, 4, 3][i])
    return img

kills = []
for count in range(1, 6):
    for head in (False, True):
        img = kill_badge(count, head)
        png(os.path.join(OUT, f'kill_{count}{"_head" if head else ""}.png'), N, N, img)
        kills.append(img)

grid = []
for name, look, tiers in RANKS:
    row = []
    for t in tiers:
        img = look.draw(roman(t, MARK_Y.get(name, 28)) if t else sprout if name == 'green' else [])
        png(os.path.join(OUT, f'{name}_{t}.png' if t else f'{name}.png'), N, N, img)
        row.append(img)
    grid.append(row)
grid += [kills[0::2], kills[1::2]]
if PREVIEW:
    w, h, rows = scaled(grid, 3, (24, 24, 24, 255), 16)
    png(PREVIEW, w, h, rows)
