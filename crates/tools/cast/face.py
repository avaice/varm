# 表情の絵を描く。肌と髪は元データから写した絵を使い、目・眉・口は、原画（三面図）に合わせた線で描く
# 位置は、顔を正面から見た絵（FACE_SIZE 四方、上が 0）の画素。目の形は、幅 80 の半分を 1 とせず、画素のまま k 倍する
import numpy as np
from PIL import Image, ImageDraw

SIZE = 512
FINE = 4  # 線をなめらかにするための、描くときの倍率


def bend(*points, n=20):
    # 通る点と、その間を引っ張る点を、交互に並べた曲線
    out = [points[0]]
    for a, b, c in zip(points[0::2], points[1::2], points[2::2]):
        for t in np.linspace(0, 1, n + 1)[1:]:
            out.append(tuple((1 - t) ** 2 * p + 2 * t * (1 - t) * q + t * t * r for p, q, r in zip(a, b, c)))
    return out


def brush(points, widths):
    # 場所ごとに太さの違う線の、輪郭
    p = np.array(points, float)
    w = np.interp(np.linspace(0, 1, len(p)), np.linspace(0, 1, len(widths)), widths) / 2
    d = np.gradient(p, axis=0)
    d /= np.maximum(np.linalg.norm(d, axis=1), 1e-6)[:, None]
    side = np.stack([-d[:, 1], d[:, 0]], 1) * w[:, None]
    return [tuple(v) for v in np.concatenate([p + side, (p - side)[::-1]])]


class Sheet:
    def __init__(self, base):
        self.rgb = base.astype(float).copy()

    def mask(self, *shapes, cut=None):
        image = Image.new('L', (SIZE * FINE, SIZE * FINE))
        draw = ImageDraw.Draw(image)
        for shape in shapes:
            draw.polygon([(x * FINE, y * FINE) for x, y in shape], fill=255)
        m = np.asarray(image.resize((SIZE, SIZE), Image.BOX)).astype(float) / 255
        return m if cut is None else m * cut

    def put(self, mask, color, alpha=1.0):
        a = (mask * alpha)[:, :, None]
        self.rgb = self.rgb * (1 - a) + np.asarray(color, float) * a

    def tint(self, mask, color):
        # 下の色を残して、色を掛ける
        self.rgb *= 1 - mask[:, :, None] * (1 - np.asarray(color, float))


def ring(center, radius, turn=0.0, n=48):
    t = np.linspace(0, 2 * np.pi, n, endpoint=False)
    x, y = np.cos(t) * radius[0], np.sin(t) * radius[1]
    return list(zip(center[0] + x * np.cos(turn) - y * np.sin(turn), center[1] + x * np.sin(turn) + y * np.cos(turn)))


def heart(center, size):
    t = np.linspace(0, 2 * np.pi, 48, endpoint=False)
    return list(zip(center[0] + size * np.sin(t) ** 3, center[1] - size * (13 * np.cos(t) - 5 * np.cos(2 * t) - 2 * np.cos(3 * t) - np.cos(4 * t)) / 16))


def soft(center, radius):
    y, x = np.mgrid[0:SIZE, 0:SIZE] + 0.5
    d = np.hypot((x - center[0]) / radius[0], (y - center[1]) / radius[1])
    return np.clip(1 - d, 0, 1) ** 2 * (1 + 2 * np.clip(1 - d, 0, 1)) / 3 * 1.0


class Eye:
    # 絵の左の目は side = -1、右の目は side = 1。形は右の目のもので、x は外向き
    def __init__(self, C, sheet, index):
        self.C, self.sheet = C, sheet
        self.at, self.side, self.k = C.EYES[index], (-1, 1)[index], C.EYE[0] / 80

    def go(self, points):
        return [(self.at[0] + self.side * x * self.k, self.at[1] + y * self.k) for x, y in points]

    def line(self, points, widths, color, alpha=1.0):
        self.sheet.put(self.sheet.mask(self.go(brush(points, widths))), color, alpha)

    def brow(self, lift=0.0, tilt=0.0):
        # tilt が正なら、内側が下がる
        y = -92 - lift
        curve = bend((-44, y + 8 + tilt), (-4, y - 12), (50, y + 10 - tilt * 0.6))
        self.line(curve, [3, 6.5, 6, 2], self.C.BROW, 0.8)

    def lashes(self, top, thick=1.0, wing=True):
        # 上のまつ毛。top はまぶたの縁
        C, n = self.C, len(top)
        body = brush([(x, y - 5 * thick) for x, y in top], [5 * thick, 12 * thick, 15 * thick, 15 * thick, 9 * thick])
        shapes = [self.go(body)]
        if wing:
            x, y = top[-1]
            shapes.append(self.go([(x - 14, y - 20), (x + 2, y - 11), (x + 19, y - 9), (x + 8, y + 3), (x - 4, y + 7)]))
            a, b = top[int(n * 0.80)], top[int(n * 0.90)]
            shapes.append(self.go([(a[0] - 7, a[1] - 8), (a[0] + 7, a[1] - 6), (a[0] + 15, a[1] - 19)]))
            shapes.append(self.go([(b[0] - 5, b[1] - 9), (b[0] + 5, b[1] - 1), (b[0] + 18, b[1] - 14)]))
        m = self.sheet.mask(*shapes)
        self.sheet.put(m, C.LASH)
        # 目尻と目頭だけ、赤みのある色へ
        x = np.abs(np.mgrid[0:SIZE, 0:SIZE][1] + 0.5 - self.at[0]) / self.k
        self.sheet.put(m * np.clip((x - 44) / 34, 0, 1), np.array(C.LASH) * 0.4 + np.array([0.62, 0.30, 0.28]) * 0.6, 0.75)

    def crease(self, top, lift=17):
        curve = [(x * 0.94, y - lift) for x, y in top[3:-2]]
        self.line(curve, [0.5, 3, 3, 0.5], np.array(self.C.LASH) * 0.35 + np.array([0.80, 0.55, 0.50]) * 0.65, 0.75)

    def open(self, lid=0.0, tilt=0.0):
        # lid は、上のまぶたを下げる量。tilt が正なら、内側をさらに下げる
        C, sheet, k = self.C, self.sheet, self.k
        inner, outer = (-49, 12 + lid * 0.15), (59, 0 + lid * 0.25)
        top = bend(inner, (-42, -50 + lid + tilt), (0, -52 + lid + tilt * 0.4), (45, -53 + lid - tilt * 0.2), outer)
        low = bend(outer, (55, 44), (8, 51), (-40, 52), inner)
        shape = sheet.mask(self.go(top + low[1:-1]))
        y, x = np.mgrid[0:SIZE, 0:SIZE] + 0.5
        u, v = (x - self.at[0]) / k, (y - self.at[1]) / k
        sheet.put(shape, (0.97, 0.955, 0.965))
        # 虹彩。上が暗く、下が明るい
        cx, cy, rx, ry = -2 * self.side, -5 + lid * 0.12, 41, 52
        iris = sheet.mask([(self.at[0] + p * k, self.at[1] + q * k) for p, q in ring((cx, cy), (rx, ry))], cut=shape)
        dark, middle, light, pupil = (np.array(c, float) for c in C.IRIS)
        t = np.clip((v + 46) / 90, 0, 1)[:, :, None]
        color = np.where(t < 0.5, dark + (middle - dark) * (t * 2), middle + (light - middle) * (t * 2 - 1))
        d = np.hypot((u - cx) / rx, (v - cy) / ry)
        edge = np.clip((d - 0.80) / 0.16, 0, 1)[:, :, None]
        color = color * (1 - edge * 0.75) + pupil * edge * 0.75
        core = np.clip(1.35 - np.hypot((u - cx) / 14, (v - cy + 5) / 21) , 0, 1)[:, :, None]
        core = np.clip(core * 2.4, 0, 1)
        color = color * (1 - core * 0.85) + pupil * core * 0.85
        # 下半分の、内側からの照り返し
        glow = np.clip(1 - np.hypot((u - cx) / 29, (v - cy - 29) / 18), 0, 1)[:, :, None] ** 0.7
        color = color + (np.minimum(light * 1.12 + 0.05, 1) - color) * glow * 0.75
        sheet.put(iris, 0)
        sheet.rgb += color * iris[:, :, None]
        if C.SPARK == 'heart':
            m = sheet.mask([(self.at[0] + p * k, self.at[1] + q * k) for p, q in heart((cx, cy + 6), 15)], cut=iris)
            sheet.put(m, (1.0, 0.84, 0.91), 0.9)
        elif C.SPARK == 'star':
            for p, q, r in ((-17, 24, 3.6), (-5, 33, 2.6), (9, 26, 4.0), (18, 15, 2.6), (2, 18, 2.0)):
                star = [(cx + p, cy + q - r * 2), (cx + p + r * 0.5, cy + q - r * 0.5), (cx + p + r * 2, cy + q), (cx + p + r * 0.5, cy + q + r * 0.5), (cx + p, cy + q + r * 2), (cx + p - r * 0.5, cy + q + r * 0.5), (cx + p - r * 2, cy + q), (cx + p - r * 0.5, cy + q - r * 0.5)]
                sheet.put(sheet.mask([(self.at[0] + a * k, self.at[1] + b * k) for a, b in star], cut=iris), (0.92, 0.98, 1.0), 0.9)
        # まぶたが落とす影
        sheet.tint(shape * np.clip((lid - 24 - v) / 20, 0, 1) * 0.6, (0.62, 0.55, 0.70))
        # 光。左右の目で同じ側に入る
        for p, q, a, b, alpha in ((-14, -23 + lid * 0.7, 11, 13, 1.0), (15, 22, 5.5, 6.5, 0.85), (-22, -4 + lid * 0.4, 4, 5, 0.7)):
            sheet.put(sheet.mask([(self.at[0] + x * k, self.at[1] + y * k) for x, y in ring((cx + p, cy + q), (a, b), 0.25)], cut=shape), (1.0, 0.995, 1.0), alpha)
        self.line(low[2:22], [1.5, 4, 3, 1], np.array(C.LASH) * 0.65 + np.array([0.62, 0.30, 0.28]) * 0.35, 0.85)
        self.line(low[24:-6], [0.5, 1.8, 0.5], (0.80, 0.52, 0.50), 0.6)
        self.crease(top)
        self.lashes(top)

    def shut(self, drop=20, curve=14, tilt=0.0):
        # 閉じた目。curve が正なら下へふくらむ
        top = bend((-50, drop - 4 - tilt), (0, drop + curve * 2.1), (60, drop - 4 + tilt))
        self.line([(x * 0.86, y - 30) for x, y in top[3:-2]], [0.5, 2.6, 0.5], (0.80, 0.56, 0.52), 0.6)
        body = brush(top, [3, 8, 10, 10, 5])
        x, y = top[-1]
        a, b = top[int(len(top) * 0.72)], top[int(len(top) * 0.87)]
        down = 1 if curve > 0 else -0.6
        spikes = [[(x - 10, y - 4), (x + 1, y + 4), (x + 17, y - 5 * down)],
                  [(b[0] - 5, b[1]), (b[0] + 5, b[1] - 1), (b[0] + 15, b[1] + 13 * down)],
                  [(a[0] - 5, a[1]), (a[0] + 5, a[1] - 1), (a[0] + 9, a[1] + 14 * down)]]
        self.sheet.put(self.sheet.mask(self.go(body), *(self.go(s) for s in spikes)), self.C.LASH)

    def pinch(self):
        # ぎゅっとつぶった目（右の目なら <）
        self.line(bend((60, -26), (14, -8), (-42, 6)), [4, 9, 12], self.C.LASH)
        self.line(bend((-42, 6), (10, 12), (50, 32)), [12, 8, 3], self.C.LASH)
        self.line([(58, -4), (22, 5)], [2, 4], self.C.LASH, 0.9)

    def blush(self, strength):
        self.sheet.tint(soft((self.at[0] + self.side * 4 * self.k, self.at[1] + 98 * self.k), (104 * self.k, 66 * self.k)) * strength, (0.98, 0.66, 0.66))

    def strokes(self):
        # 照れた頬の、斜めの線
        for x in (-16, 0, 16):
            self.line([(x * self.side + 5 * self.side, 84), (x * self.side - 5 * self.side, 102)], [1, 3.5, 1], (0.93, 0.45, 0.48), 0.8)


def mouth(C, sheet, kind):
    k = C.EYE[0] / 80
    x, y = C.MOUTH
    line = np.array(C.LIP) * 0.8
    go = lambda points: [(x + a * k, y + b * k) for a, b in points]
    def stroke(points, widths, alpha=0.9):
        sheet.put(sheet.mask(go(brush(points, widths))), line, alpha)
    if kind == 'smile':
        stroke(bend((-39, -6), (0, 19), (39, -6)), [2, 5, 4, 5, 2])
    elif kind == 'faint':
        # 真ん中が途切れた、かすかな笑み
        stroke(bend((-30, -3), (-20, 6), (-8, 5)), [1.5, 4.5, 1])
        stroke(bend((30, -3), (20, 6), (8, 5)), [1.5, 4.5, 1])
    elif kind == 'calm':
        stroke(bend((-28, 3), (0, -5), (28, 3)), [2, 4.5, 4, 4.5, 2])
    elif kind == 'pout':
        stroke(bend((-15, 7), (-5, -3), (0, -4), (5, -3), (15, 7)), [2, 5.5, 2])
    elif kind == 'firm':
        stroke(bend((-24, 4), (0, -4), (24, 4)), [2, 6, 2], 1.0)
    elif kind == 'hurt':
        stroke(bend((-35, 12), (-18, -9), (0, -8), (18, -9), (35, 12)), [2.5, 6, 6, 2.5], 1.0)
    elif kind == 'laugh':
        top, low = bend((-37, -9), (0, -1), (37, -9)), bend((37, -9), (31, 33), (0, 34), (-31, 33), (-37, -9))
        shape = sheet.mask(go(top + low[1:-1]))
        sheet.put(shape, np.array(C.LIP) * np.array([0.85, 0.62, 0.68]))
        sheet.put(sheet.mask(go(ring((0, 31), (25, 17))), cut=shape), C.TONGUE)
        sheet.put(sheet.mask(go(bend((-29, -9), (0, -1), (29, -9)) + bend((29, -9), (0, 8), (-29, -9))[1:-1]), cut=shape), (0.98, 0.95, 0.95), 0.9)
        sheet.put(sheet.mask(go(brush(top, [4, 5, 5, 4]))), line)
    elif kind == 'gasp':
        sheet.put(sheet.mask(go(ring((0, 2), (14, 9)))), np.array(C.LIP) * np.array([0.85, 0.62, 0.68]))
        sheet.put(sheet.mask(go(ring((0, 7), (9, 4)))), C.TONGUE, 0.7)


# 並びは cast::FACES と同じ
def draw(C, base):
    out = []
    for name in ('rest', 'blink', 'focus', 'hurt', 'happy', 'down'):
        sheet = Sheet(base)
        for index in (0, 1):
            eye = Eye(C, sheet, index)
            eye.blush({'rest': 0.1, 'happy': 0.7, 'hurt': 0.55}.get(name, 0.15))
            eye.brow(*{'rest': (0, 0), 'focus': (-20, 17), 'hurt': (-10, 17), 'happy': (7, -3), 'down': (-3, -9)}.get(name, (0, 0)))
            if name == 'rest':
                eye.open()
            elif name == 'focus':
                eye.open(24, 11)
            elif name == 'hurt':
                eye.pinch()
            elif name == 'happy':
                eye.shut(6, -19)
                eye.strokes()
            else:
                eye.shut(*((22, 13) if name == 'blink' else (24, 9, 7)))
        mouth(C, sheet, {'focus': 'firm', 'hurt': 'hurt', 'happy': 'laugh', 'down': 'gasp'}.get(name, C.LIPS))
        out.append(np.clip(sheet.rgb, 0, 1))
    return out
