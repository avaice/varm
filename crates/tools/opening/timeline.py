"""VARM — FOUR FRAMES. 24 fps の 1 行 1 フレーム。Ruins の座標（m、度）。
曲は 127.8 BPM、1 拍目は 1.17 秒。8 小節の区切りは 1.17 / 16.19 / 31.22 / 46.24。"""
from math import *
from bisect import bisect_right

BEAT = 60 / 127.8
def D(n): return 1.17 + n * 4 * BEAT          # n 小節目の頭
def B(n): return 1.17 + n * BEAT              # n 拍目
PLANT = 18.73                                 # 設置完了（ゲームの 40 秒）
CUT_B = 12.41                                 # 真上からのカット。音の頭より 1 コマ前
TETE = (15.63, 15.86, 15.98)                  # テテテ。3 回切り替える
RUSH_END = 16.22                              # 爆弾へ突っ込み終わる
RUSH_COLOR = (255, 132, 30)
END_MIX, END_COLOR = .176, (0, 0, 0)        # 最後のフレームを最初にそろえる
BLAST = 58.73                                 # 爆発。最後のヒット
DEFUSE = BLAST + 4 / 24 - 6                   # 4 フレーム足りない
SCOPE, FIRE = 45.09, 45.45                    # テテテテでスコープを開いて撃ち、テン！で当たる
F2 = 4.826                                    # 2 階の床
RATE = 96
FRAMES = 1440 + round(BEAT * 24)               # 曲の後に 1 拍あけてから繰り返す

def sat(v): return max(0., min(1., v))
def ease(u): return u * u * (3 - 2 * u)
def lerp(a, b, k): return tuple(x + (y - x) * k for x, y in zip(a, b))
def cam(p, q, zoom=1.5, roll=0):
    x, y, z = [b - a for a, b in zip(p, q)]
    return [*p, degrees(atan2(x, z)), degrees(atan2(y, hypot(x, z))), roll, zoom]
def orbit(c, angle, d, y):
    return (c[0] + sin(radians(angle)) * d, y, c[2] + cos(radians(angle)) * d)

# ---------- 人の動き ----------
# 通る点と時刻を与えると、なめらかにした位置、向き、歩幅の位相を返す。
# 歩く速さ（約 1.2 m/s）は 1 拍 1 歩、走る速さ（約 3.8 m/s）は 1 拍 2 歩になる
def interp(ts, xs, ys):
    """xs の点を直線でつなぎ、ts での値。端の外は端の値"""
    out = []
    for t in ts:
        if t <= xs[0]: out.append(ys[0]); continue
        if t >= xs[-1]: out.append(ys[-1]); continue
        j = bisect_right(xs, t) - 1
        out.append(ys[j] + (t - xs[j]) * (ys[j + 1] - ys[j]) / (xs[j + 1] - xs[j]))
    return out

def gradient(v):
    """1 つ前と後の差の半分。端は隣との差"""
    n = len(v)
    return [v[1] - v[0]] + [(v[i + 1] - v[i - 1]) / 2 for i in range(1, n - 1)] + [v[-1] - v[-2]]

class Mover:
    """同じ時刻の点が続くと、そこで飛ぶ（カットの間に場所を移す）"""
    def __init__(self, keys, smooth=.32, start=0., yaw=None):
        n = 60 * RATE + 1
        ts = [i / RATE for i in range(n)]
        segs = [[]]
        for a in keys:
            if segs[-1] and abs(a[0] - segs[-1][-1][0]) < 1e-6: segs.append([])
            segs[-1].append(a)
        x = [0.] * n; z = [0.] * n; vx = [0.] * n; vz = [0.] * n
        w = max(1, int(smooth * RATE))
        def pad(v):
            """両端を伸ばして、w 個の平均でならす"""
            v = [v[0]] * w + v + [v[-1]] * w
            run = [0.]
            for a in v: run.append(run[-1] + a)
            m = len(v); first = (w - 1) // 2
            out = [(run[min(m, k + 1)] - run[max(0, k + 1 - w)]) / w for k in range(first, first + m)]
            return out[w:-w]
        for j, seg in enumerate(segs):
            kt = [float(a[0]) for a in seg]
            lo = 0 if j == 0 else round(kt[0] * RATE)
            hi = n if j == len(segs) - 1 else round(segs[j + 1][0][0] * RATE)
            sx = pad(interp(ts, kt, [float(a[1]) for a in seg])); sz = pad(interp(ts, kt, [float(a[2]) for a in seg]))
            gx, gz = gradient(sx), gradient(sz)
            for i in range(lo, hi):
                x[i], z[i], vx[i], vz[i] = sx[i], sz[i], gx[i] * RATE, gz[i] * RATE
        sp = [hypot(a, b) for a, b in zip(vx, vz)]
        step = [min(.9, max(.5, .4 + .13 * v)) for v in sp]
        pace = [st / .89 * min(1., max(0., v / .5)) for st, v in zip(step, sp)]
        stride = []; total = 0.
        for v, st in zip(sp, step):
            total += pi * v / st / RATE
            stride.append(total + start)
        heading = [0.] * n; h = radians(yaw if yaw is not None else degrees(atan2(vx[0], vz[0] + 1e-9)))
        for i in range(n):
            if sp[i] > .3:
                target = atan2(vx[i], vz[i])
                h += (target - h + pi) % (2 * pi) - pi
            heading[i] = h
        self.x, self.z, self.sp, self.pace, self.stride, self.yaw = x, z, sp, pace, stride, [degrees(v) for v in heading]
    def at(self, t):
        i = min(60 * RATE, max(0, round(t * RATE)))
        return self.x[i], self.z[i], self.yaw[i], self.stride[i], self.pace[i], self.sp[i]
    def beat(self, t0):
        """t0 に踏み込むよう、歩幅の位相をずらす"""
        i = round(t0 * RATE)
        shift = (pi / 2 - self.stride[i]) % pi
        self.stride = [v + shift for v in self.stride]
        return self

REST, BLINK, FOCUS, HURT, HAPPY, DOWN = range(6)   # cast::FACES の順
def face(t, *keys):
    """(時刻, 表情) を早い順に並べる。t の時点の表情"""
    e = keys[0][1]
    for at, v in keys:
        if t >= at: e = v
    return e
def blinking(t, n):
    return (t + n * .91) % (2.6 + .23 * (n * 7 % 5)) < .11
def flash(t, *hits):
    return max([max(0, 1 - (t - b) * 12) if t >= b else 0 for b in hits] + [0])

# ---------- 煙と投げ物 ----------
SMOKE = 2.8
class Toss:
    """投げてから 0.8 秒で落ち、1.5 秒で開く（ゲームと同じ）"""
    def __init__(self, at, frm, to, color=(.012, .016, .026), k=.34, life=14., height=1.2, dense=1.):
        self.at, self.frm, self.to, self.color, self.k, self.life, self.height, self.dense = at, frm, to, color, k, life, height, dense
    def pop(self): return self.at + 1.5
    def grenade(self, t):
        u = (t - self.at) / .8
        if u < 0 or t >= self.pop(): return None
        u = min(u, 1)
        x, y, z = lerp(self.frm, self.to, u)
        return (x, y + 4.5 * u * (1 - u) * (1 if u < 1 else 0) + .05, z)
    def smoke(self, t, cover=None):
        age = t - self.pop()
        if age < 0 or age > self.life: return None
        r = SMOKE * (1 - exp(-age * 3.5))
        c = sat((self.life - age) / 2) * self.dense if cover is None else cover
        x, y, z = self.to
        return [x, y + self.height, z, r, c, age, *self.color, self.k]

MOON = (.009, .018, .042)
# 煙に当てる色のついた光
GEL = {'magenta': (.34, .04, .26), 'cyan': (.03, .24, .32), 'lime': (.17, .32, .03), 'orange': (.38, .15, .02), 'violet': (.15, .05, .36)}

# 場面ごとの光と色。開始時刻、色相のずれ、置き換えの強さ、主光、補助光、光漏れ、色ずれ
LOOKS = [
    (0.0,   0, .50, (.55, .10, .45), (.05, .22, .35), .28, .35),   # ロビー。マゼンタとシアン
    (4.93, 25, .45, (.62, .30, .06), (.20, .05, .36), .22, .30),   # A。橙と紫
    (8.68, -45, .45, (.08, .45, .50), (.26, .04, .36), .22, .30),  # B。シアンと紫
    (15.0, -20, .55, (.62, .06, .42), (.04, .06, .32), .30, .45),  # ブレイク
    (16.43, 35, .55, (.66, .22, .30), (.04, .30, .36), .34, .45),  # ドロップ後の A
    (23.70, 80, .50, (.36, .56, .10), (.32, .04, .32), .26, .35),  # 移動
    (31.22, -60, .50, (.08, .42, .52), (.40, .05, .34), .26, .40), # 煙の中の交戦
    (46.24, -10, .50, (.56, .06, .22), (.06, .06, .36), .24, .35), # 最後の一人
    (58.73, 0, .50, (.55, .10, .45), (.05, .22, .35), .28, .35),   # 爆発。冒頭とそろえる
]
def smooth(a, b, t):
    x = min(max((t - a) / (b - a), 0), 1)
    return x * x * (3 - 2 * x)

def tone(t):
    row = [r for r in LOOKS if r[0] <= t][-1]
    paint = row[2] * (.35 + .65 * smooth(.8, 2.0, t)) if t < 2 else row[2]
    return [(row[1] + 6 * t) % 360, paint, *row[3], *row[4], row[5] + .25 * (1 - smooth(.6, 1.6, t)), row[6]]
# A。陽動の煙を扉へ
feint = [Toss(4.43, (28.0, 1.4, -18.2), (26.4, 0, -24.0), life=15.6), Toss(4.90, (28.6, 1.4, -18.2), (23.2, 0, -22.6), life=15.6)]
# B。2 か所の入口を先にふさぐ
cover = [Toss(9.1, (75.0, F2 + 1.4, -27.5), (78.0, F2, -20.2), MOON, k=.2, dense=.8), Toss(9.6, (76, F2 + 1.4, -28), (80.6, F2, -41.5), MOON, k=.2, dense=.8)]
# B。設置の間、窓側を隠す
haze = Toss(12.2, (86, F2 + 1.4, -31), (90.8, F2, -28.6), MOON, k=.2, dense=.8, life=16)
# 設置後、橋の出口と星図の前
hold = [Toss(28.4, (80, F2 + 1.4, -33), (71.8, F2, -27.2), MOON, k=.12, dense=.75),
        Toss(31.0, (86, F2 + 1.4, -33), (81.6, F2, -30.0), MOON, k=.12, dense=.6),
        Toss(31.6, (88, F2 + 1.4, -34), (83.2, F2, -38.6), MOON, k=.12, dense=.6),
        Toss(32.4, (87, F2 + 1.4, -30), (84.5, F2, -21.5), MOON, k=.12, dense=.6)]
# 攻撃側が解除を遅らせるために焚いた煙。最後はこの中へ下がって、冒頭へつなぐ
TOSSES = feint + cover + [haze] + hold

# 冒頭と最後の煙。中から見ると同じ色になるようにする
LOOP_COLOR = (.30, .27, .24)

def frame(i):
    t = i / 24
    def u(a, b): return sat((t - a) / (b - a))
    def s(a, b): return ease(u(a, b))
    def pan(a, b, p, q, f, g, zoom=1.5, roll=0): return cam(lerp(p, q, u(a, b)), lerp(f, g, u(a, b)), zoom, roll)
    actors = []
    def actor(n, x, z, yaw, run=0, y=.024, pitch=-12, look=0, tilt=0, knee=0, twist=0, expression=FOCUS, fall=0, reach=0, fire=0, side=0, hair=0, stride=None, blink=True):
        if fall > .45: expression = DOWN
        elif fall > 0: expression = HURT
        elif blink and expression in (REST, FOCUS) and blinking(t, n): expression = BLINK
        f = sat(fall / .62)
        if f > 0: pitch -= 47 * ease(f)
        st = t * 11.3 + n * 2.2 if stride is None else stride
        breath = sin(4.9 * t + n * .72) * .8
        actors.extend([n, x, y, z, yaw, st, pitch + breath, f, fire, run * (1 - f), side, look, tilt + breath * .45, knee, twist, expression, hair, reach])
    def walker(n, m, y=.024, **kw):
        x, z, yaw, st, pace, sp = m.at(t)
        kw.setdefault('pitch', -12 - 10 * sat(sp / 3.8))
        actor(n, x, z, yaw + kw.pop('turn', 0), pace, y=y, stride=st, **kw)
        return x, z
    mix = 0; color = (255, 249, 237); bomb = -2; fx = [0, 0, 0]; scope = 0
    smokes = []; grenades = []; extra = []
    for k in TOSSES:
        g = k.grenade(t)
        if g: grenades.append(g)
        sm = k.smoke(t)
        if sm: smokes.append(sm)

    if t < D(1):
        # 1. 煙の中から、ロビーへ抜ける。煙は振り返らない
        k = u(0, D(1))
        c = cam(lerp((36.3, .95, -51.6), (40.6, 1.35, -50.4), k), lerp((46.0, 1.0, -50.2), (50.5, 1.2, -48.6), k), 1.2, -3 + 5 * k)
        if t < 2.4:
            # カメラを包む煙。ヒットが終わるまでは画面を埋め、そのあと薄れていく
            smokes.append([c[0] + .3, c[1], c[2], 2.0, 1 - s(1.12, 2.3), 9 + t, *LOOP_COLOR, 0])
    elif t < D(2):
        # 1b. 誰もいない B。床すれすれから星図の壁へ
        k = u(D(1), D(2))
        c = cam(lerp((88.0, F2 + .35, -36.6), (91.2, F2 + .8, -35.4), k), lerp((95.8, F2 + 1.3, -33.9), (95.8, F2 + 1.6, -32.6), k), 1.35, 4 - 6 * k)
    elif t < D(3):
        # 2. 扉から A へ、陽動の煙が投げ込まれる。床すれすれを横へ流れる
        # 床すれすれから後ろへ上がり、止まりきる所で 3 の始まりにつながる
        c = A_SHOT(t)
        a_hold(t, actor)
    elif t < D(4):
        # 3. Nana が煙の壁を見る。金の線へ寄る
        k = u(D(3), D(4))
        a_hold(t, actor)
        c = A_SHOT(t)
    elif t < D(6):
        # 4. B。金の線から引くと、橋から攻撃側が入ってくる
        c = B_SHOT(t)
        for n in range(5):
            walker(n, BMOVE[n], y=F2, look=BLOOK(n, t))
    elif t < TETE[0]:
        # 5. 走って設置場所へ。仲間が左右へ分かれる
        for n in range(5):
            if n == 0 and t >= 14.75:
                shiori(t, actor, walker)
            else:
                walker(n, BMOVE[n], y=F2, look=BLOOK(n, t), turn=BTURN(n, t))
        if t < CUT_B:
            c = B_SHOT(t)
        else:
            # 真上から Shiori を追い、加速しながら回り込んで降り、膝をつくところを正面から
            k = sat((t - CUT_B) / (TETE[0] - CUT_B)); e = surge(k)
            mx, mz = BMOVE[0].at(t)[:2]
            p = orbit((mx, 0, mz), 240 + 250 * e, 2.7 - .9 * e, F2 + 3.3 - 2.15 * e)
            c = cam(p, (mx + .3, F2 + 1.15 - .45 * s_(t, 15.0, 15.6) - .2 * (1 - e), mz), 1.2 + .2 * e, -16 * (1 - e))
    elif t < RUSH_END:
        # 6. ブレイク。煙の中で Shiori が膝をつく。ドロップで爆弾へ突っ込む
        shiori(t, actor, walker)
        others_hold(t, actor)
        bomb = .38 * (1 - s(15.2, 15.85))
        if t < TETE[2]:
            # テ、テ。守りについた仲間の顔へ、一瞬ずつ
            if t < TETE[1]:
                k = u(TETE[0], TETE[1])
                c = cam((86.7 - .12 * k, F2 + 1.4, -26.05), (88.0, F2 + 1.42, -26.0), 2.2 + .5 * k, -6)
            else:
                k = u(TETE[1], TETE[2])
                c = cam((79.75 + .1 * k, F2 + 1.3, -28.6), (81.0, F2 + 1.42, -29.0), 2.0 + .5 * k, 8)
        else:
            k = u(TETE[2], RUSH_END) ** 2
            p0 = (89.9, F2 + .75, -36.6); p1 = (90.02, F2 + .2, -33.24)
            c = cam(lerp(p0, p1, k), (90.02, F2 + .13 + .1 * (1 - k), -33.0), 3.8 + 4 * k)
            mix = s(RUSH_END - .1, RUSH_END); color = RUSH_COLOR
    elif t < D(11):
        # 7. A。金の鶴から引き抜くと、扉の煙をにらむ防衛側
        mix = 1 - s(RUSH_END, RUSH_END + .14); color = RUSH_COLOR
        dt = t - RUSH_END
        d0 = D(10) - RUSH_END
        x = 6.62 + 5.5 * (1 - exp(-dt / .3)) + 1.95 * min(dt, d0) + .5 * (1 - exp(-max(0, dt - d0) / .5))
        turn = s(RUSH_END + .9, D(10) - .3)
        late = s(D(10) - .2, D(11))
        c = cam((x, 2.15 - .55 * sat(dt / 3.5) - .15 * late, -29.1 - 1.2 * turn + .5 * late), lerp((x - 5, 1.9 - .5 * sat(dt / 3.5), -29.1 - .3 * sat(dt / 3.5)), (27.0, 1.3, -21.0), turn),
                1.3 + .25 * (1 - sat(dt / .6)) - .15 * turn + .35 * late, -14 * late)
        a_hold(t, actor)
    elif t < D(12):
        # 9. 仲間の方を振り返り、ひとりだけ逆へ走り出す。レンズの横を抜ける
        a_turn(t, actor, walker)
        k = u(D(11), D(12))
        yx, yz = ROUTE[7].at(t)[:2]
        c = cam(lerp((22.0, 1.45, -27.4), (22.5, 1.35, -27.1), k), (yx, 1.4 - .08 * k, yz), 4.2 - 2.4 * k)
    elif t < D(14):
        # 10. 4 人は階段を上がる。外から追い越す
        for n in TEAM:
            walker(n, ROUTE[n], y=height(ROUTE[n], t), look=RLOOK(n, t))
        k = u(D(12), D(14))
        c = cam((22.4 + .5 * k, .9 + 5.0 * k, -42.4 + 11.4 * k), (24.6, 1.0 + 4.6 * k, -40.8 + 11.6 * k), 1.2, -3 + 5 * k)
    elif t < D(15):
        # 11. Nana はひとり、1 階のロビーを抜ける
        walker(7, ROUTE[7], look=10 * sin(t * 1.7), expression=face(t, (0, FOCUS), (28.2, REST), (28.95, FOCUS)))
        k = u(D(14), D(15))
        yx, yz = ROUTE[7].at(t)[:2]
        c = cam(lerp((38.4, .55, -42.6), (40.0, .7, -43.9), k), (yx, 1.05, yz), 1.9)
    elif t < 30.92:
        # 12. 橋。柱の外から並走する。出口に煙
        for n in TEAM:
            walker(n, ROUTE[n], y=F2, look=RLOOK(n, t))
        yx = ROUTE[6].at(t)[0]
        c = cam((yx + 1.0, F2 + 2.1, -30.7), (yx + .9, F2 + .9, -27.3), 1.5)
    elif t < D(17):
        # 13. 先頭の背中について、煙を抜けて B へ
        fight(t, actor, walker)
        yx, yz = ROUTE[6].at(t)[:2]
        k = u(30.92, D(17))
        c = cam((yx - 1.6, F2 + 1.45, yz - .35), (yx + 3, F2 + 1.2, yz - .2 - 1.2 * k), 1.35)
    elif t < D(21):
        fight(t, actor, walker)
        c = fight_camera(t)
        fx = fight_sparks(t)
        if t >= D(21):
            nana_end(t, actor, walker)
    else:
        # 最後のひとり。南の入口からスナイパーで 1 発。倒れた仲間を見て、解除へ
        fight(t, actor, walker)
        fx = fight_sparks(t)
        c, scope, seen, bullet = clutch_camera(t)
        if bullet:
            grenades.append([bullet[0], bullet[1] + 100, bullet[2]])
        if seen:
            nana_end(t, actor, walker)
        if 0 <= t - FIRE < .085:
            mix, color = .3, (255, 236, 200)
        if D(24) <= t < D(24) + .8:
            # 当たった瞬間に真っ白。白が引くと Nana
            mix, color = 1 - s_(t, D(24) + .15, D(24) + .75), (255, 255, 255)
        if t >= BLAST:
            # 粉塵が広がって画面を埋め、冒頭の煙につながる
            age = t - BLAST
            smokes.append([89.3 - 1.4 * s(BLAST, 60), F2 + 1.1, -33.1, 1.2 + 3.4 * (1 - exp(-age * 2.6)), 1, age, *LOOP_COLOR, 0])
            mix = .3 * (1 - s(BLAST + .04, BLAST + .3))
            color = (255, 190, 120)
            actors.clear()   # 煙は半透明なので、描くと透ける
    if t > 59.0:
        # 最後のフレームの明るさを、最初のフレームにそろえる
        mix, color = END_MIX * s(59.0, 60 - 1 / 24), END_COLOR
    if t >= D(8) - .9 and t < DEFUSE + 6.5:
        if bomb < -1: bomb = 0
    if t >= RUSH_END and t < 30.92:
        bomb = -2
    if t < D(4):
        smokes = [m for m in smokes if m[0] < 50]
    return c + [t, mix, *color, bomb, *fx, scope, len(smokes), *[v for m in smokes for v in m], len(grenades), *[v for g in grenades for v in g]] + actors

# ---------- 場面ごとの動き ----------
# 1. ロビー。煙の中から北へ歩く。1 拍 1 歩
LOBBY = {}
for n, dx, dz in [(0, 0, 0), (1, -1.3, .55), (4, 1.25, .9), (3, -.6, 1.7), (2, .7, 2.3)]:
    lag = dz / 1.2
    keys = [(0, 36.5 + dx, -52.85 - dz), (D(2) + .5, 36.5 + dx + (-1.5 if n == 1 else 0), -52.85 - dz + 1.2 * (D(2) + .5))]
    LOBBY[n] = Mover(keys, smooth=.1).beat(D(0) + (.0 if n in (0, 3) else BEAT * .5 * (n % 2)))
def LOBBY_LOOK(n, t):
    if n == 0: return 0
    if n == 1: return -40 * (s_(t, B(4), B(5)) - s_(t, B(7), B(8)))
    if n == 4: return 25 * s_(t, B(2), B(3)) - 25 * s_(t, B(6), B(7))
    return 6 * sin(t * 1.3 + n)
def s_(t, a, b): return ease(sat((t - a) / (b - a)))

# 3 と 4。A の東の縁の線と、B の西の縁の線。B 側は A 側を 180 度回して重ねる
A0 = (18.93, .015, -30.4)
B0 = (87.07, F2 - .011, -34.0)
def a_line_raw(t):
    # Nana の肩越しから、止まらずに金の線へ降りていく。後半ほど速い
    k = sat((t - D(3)) / (D(4) - D(3)))
    m = k ** 1.7
    h = .16
    end = (A0[0] - .65 * h - .05, A0[1] + h, A0[2] - .25 * h)
    p = lerp((14.6, 1.55, -31.6), end, m)
    q = lerp((17.6, 1.15, -30.6), (A0[0] + .02, A0[1], A0[2]), ease(sat(k * 1.15)))
    return p, q, 2.1 - .8 * m
B_END = (77.4, F2 + 1.62, -37.2)
def surge(k):
    # 少し動いた状態から加速し、4 割あたりで最も速く、最後は止まる
    n = 200; v = [(i / n + .08) ** 1.2 * (1 - i / n) ** 2.3 for i in range(n + 1)]
    c = [0]
    for a, b in zip(v, v[1:]): c.append(c[-1] + (a + b) / 2)
    i = min(n - 1, int(sat(k) * n)); f = sat(k) * n - i
    return (c[i] + (c[i + 1] - c[i]) * f) / c[-1]
def smoother(k):
    k = sat(k); return k * k * k * (k * (6 * k - 15) + 10)
def _b_line_pos(t):
    k = sat((t - D(4)) / (D(6) - D(4)))
    return lerp(_B_START[:3], B_END, .3 * k + .7 * k * k)   # すれ違うまで加速し続ける
# すれ違ったあとは止まらずに弧を描いて回り込み、左側から並んで追う
B_TURN = 11.9
B_KEYS = [(B_TURN, None), (12.4, (77.3, F2 + 1.52, -34.7)), (12.9, (77.0, F2 + 1.58, -33.4)), (13.4, (78.6, F2 + 1.64, -31.9)),
          (14.0, (82.6, F2 + 1.7, -30.6)), (14.8, (86.6, F2 + 1.65, -29.9)), (15.7, (88.4, F2 + 1.6, -29.6))]
def b_path(t):
    if t <= B_TURN: return _b_line_pos(t)
    ts = [k[0] for k in B_KEYS]; ps = [_b_line_pos(B_TURN)] + [k[1] for k in B_KEYS[1:]]
    def tan(i):
        if i == 0: return [(a - b) / .02 for a, b in zip(_b_line_pos(B_TURN), _b_line_pos(B_TURN - .02))]
        j = min(i + 1, len(ps) - 1)
        return [(a - b) / (ts[j] - ts[i - 1]) for a, b in zip(ps[j], ps[i - 1])]
    i = max(0, min(len(ts) - 2, sum(1 for x in ts if x <= t) - 1))
    h = ts[i + 1] - ts[i]; u_ = sat((t - ts[i]) / h)
    m0, m1 = tan(i), tan(i + 1)
    h00, h10, h01, h11 = 2 * u_ ** 3 - 3 * u_ ** 2 + 1, u_ ** 3 - 2 * u_ ** 2 + u_, -2 * u_ ** 3 + 3 * u_ ** 2, u_ ** 3 - u_ ** 2
    return tuple(h00 * a + h10 * h * c + h01 * b + h11 * h * d for a, b, c, d in zip(ps[i], ps[i + 1], m0, m1))
def B_SHOT(t):
    # 金の線から上がって橋を向き、走ってくる攻撃側へ前に出る。すれ違うところで振り返り、そのまま止まる
    k = sat((t - D(4)) / (D(6) - D(4)))
    p = b_path(t)
    r = 1 - (1 - k) ** 1.6
    by = _B_START[3] + ((_B_END[3] - _B_START[3] + 180) % 360 - 180) * r
    bp = _B_START[4] + (_B_END[4] - _B_START[4]) * r
    x0, z0 = BMOVE[0].at(t)[:2]
    ry, rp = cam(p, (x0 + .4, F2 + 1.15, z0))[3:5]
    w = smoother((t - 9.4) / 2.0)
    yaw = by + ((ry - by + 180) % 360 - 180) * w
    pitch = bp + (rp - bp) * w
    zoom = 1.3 - .15 * smoother((t - D(4)) / (D(6) - D(4)))
    roll = 18 * (1 - k) + 22 * smoother((t - 11.8) / (D(6) - 11.8)) * (1 - smoother((t - D(6)) / 1.3))
    return [*p, (yaw + 180) % 360 - 180, pitch, roll, zoom]
def B_RUN(t):
    # 走ってくる攻撃側へ、低く前へ出る。すれ違うところで振り返る
    a = B_LINE(10.8)
    k = sat((t - 10.8) / (D(6) - 10.8)); kp = .3 * k + .7 * k * k
    p = lerp(a[:3], (77.4, F2 + 1.62, -35.15), kp)
    x0, z0 = BMOVE[0].at(t)[:2]
    q = (x0 + .4, F2 + 1.15, z0)
    roll = 18 * (1 - sat((t - D(4)) / (D(6) - D(4))))   # B_LINE の傾きをそのまま続ける
    c = cam(p, q, a[6] + (1.15 - a[6]) * s_(t, 10.8, 11.8), roll + 22 * s_(t, 11.9, D(6)))
    # 向きは B_LINE からなめらかに移す
    w = s_(t, 10.8, 11.7)
    c[3] = a[3] + ((c[3] - a[3] + 180) % 360 - 180) * w
    c[4] = a[4] + (c[4] - a[4]) * w
    return c
def A_LINE(t):
    p, q, z = a_line_raw(t)
    return cam(p, q, z, a_roll(t))
def bez(a, b, c, d, k):
    m = 1 - k
    return tuple(m ** 3 * a[i] + 3 * m * m * k * b[i] + 3 * m * k * k * c[i] + k ** 3 * d[i] for i in range(3))
def A_SHOT(t):
    # 2 と 3。床すれすれで扉の煙を見てから、ひとつの弧で上がり、金の線へ降りる。回転は一方向だけ
    k = sat((t - D(2)) / (D(4) - D(2)))
    # ぎりぎりまで部屋を見て、最後に急加速で床へ
    g = .35 * k + .65 * k ** 7
    end = A_LINE(D(4))
    p = bez((16.4, .35, -33.6), (15.9, 1.5, -32.9), (17.4, 1.9, -31.2), end[:3], g)
    y0, p0 = cam((16.4, .35, -33.6), (25.6, .9, -22.6))[3:5]
    yaw = y0 + (end[3] - y0) * (.45 * ease(k) + .55 * k ** 6)
    pitch = p0 + (end[4] - p0) * k ** 8
    zoom = 1.55 + (end[6] - 1.55) * g
    return [*p, yaw, pitch, a_roll(t), zoom]
def a_roll(t):
    # 2 と 3 を通して、同じ向きに少しずつ傾ける
    return 6 + 12 * ease(sat((t - D(2)) / (D(4) - D(2))))
def rot(p, a0, b0):
    return (b0[0] - (p[0] - a0[0]), b0[1] + (p[1] - a0[1]), b0[2] - (p[2] - a0[2]))
def _b_line_raw(k):
    h = .16 + .5 * k ** 1.25 + 1.0 * max(0, k - .3) ** 1.4
    pa = (A0[0] - .65 * h - .05, A0[1] + h, A0[2] - .25 * h)
    p = rot(pa, A0, B0)
    return (p[0] - 4.6 * max(0, k - .3) / .7, p[1], p[2] - .8 * max(0, k - .3) / .7)
_B_START = cam(_b_line_raw(0), (B0[0] - .02, B0[1], B0[2]), 1.3, 18)
_B_END = cam(_b_line_raw(1), (76.0, F2 + 1.0, -32.2), 2.1, 0)
def B_LINE(t):
    # A 側の線から、上がりながら橋の方を向く。位置、向き、ズームとも等速
    k = sat((t - D(4)) / (D(6) - D(4)))
    a, b = list(_B_START), list(_B_END)
    b[3] = a[3] + (b[3] - a[3] + 180) % 360 - 180
    out = [x + (y - x) * k for x, y in zip(a, b)]
    # 向きだけは最初に起こして、なめらかに止める
    r = 1 - (1 - k) ** 2.5
    out[3] = a[3] + (b[3] - a[3]) * r
    out[4] = a[4] + (b[4] - a[4]) * r
    return out

# 4 と 5。橋から入り、設置場所へ
# 設置後の守り。西の扉と吹き抜けから入ってくる相手を、物の陰から待つ
HOLD = {1: (88.0, -26.0, -94), 2: (81.0, -29.0, -78), 3: (93.0, -21.8, -105), 4: (92.0, -37.6, -61)}
SHIORI_HOLD = (88.4, -37.6, -57)
BMOVE = {
    0: Mover([(D(4), 73.6, -29.6), (10.4, 74.6, -32.6), (11.6, 76.0, -33.4), (12.6, 80.6, -33.6), (14.75, 89.7, -32.9), (19.05, 89.7, -32.9), (21.2, 88.4, -37.6), (60, 88.4, -37.6)]).beat(D(4) + .2),
    1: Mover([(D(4) + .4, 72.6, -28.2), (10.6, 73.8, -32.0), (11.9, 76.4, -34.4), (12.8, 80.6, -34.2), (15.2, 88.0, -26.0), (60, 88.0, -26.0)]),
    2: Mover([(D(4) + .9, 72.4, -30.0), (11.0, 74.2, -33.4), (12.4, 78.0, -34.6), (13.3, 80.8, -33.0), (14.9, 81.0, -29.0), (60, 81.0, -29.0)]),
    3: Mover([(D(4) + 1.3, 72.2, -27.4), (11.3, 73.4, -31.4), (12.3, 75.9, -33.0), (13.4, 80.4, -33.0), (17.5, 93.0, -21.8), (60, 93.0, -21.8)]),
    4: Mover([(D(4) + .2, 73.0, -30.6), (10.9, 74.8, -34.0), (12.0, 78.8, -35.0), (13.2, 84.0, -34.0), (14.9, 92.0, -37.6), (60, 92.0, -37.6)]),
}
def BLOOK(n, t):
    if n == 0: return -35 * (s_(t, 11.0, 11.4) - s_(t, 11.8, 12.2))
    if n == 1: return 40 * (s_(t, 10.9, 11.3) - s_(t, 11.7, 12.1))
    if n == 3: return 30 * s_(t, 12.4, 13.0)
    return 8 * sin(t * 2 + n)
def BTURN(n, t):
    if n == 3: return 60 * s_(t, 13.0, 13.8)
    return 0

def shiori(t, actor, walker):
    m = BMOVE[0]
    x, z, yaw, st, pace, sp = m.at(t)
    knee = s_(t, 15.05, 15.6) - s_(t, PLANT + .15, PLANT + .55)
    reach = s_(t, 15.45, 15.95) - s_(t, PLANT + .05, PLANT + .35)
    nod = s_(t, 14.6, 14.85) - s_(t, 14.85, 15.15)
    actor(0, x, z, 103 if t < PLANT + .3 else (yaw if pace > .05 else SHIORI_HOLD[2]), pace, y=F2, stride=st, pitch=-19 - 38 * knee + 1.6 * sin(t * 6) * knee, tilt=-10 * nod - 34 * knee + 6 * s_(t, 17.9, 18.7), knee=knee, reach=reach,
          expression=face(t, (0, FOCUS), (14.68, REST), (14.80, BLINK), (14.94, REST), (15.12, FOCUS), (PLANT + .35, REST)), blink=not 14.6 < t < 15.2)
def others_hold(t, actor):
    for n, (x, z, yaw) in HOLD.items():
        eyes = {1: TETE[0] + .08, 2: TETE[1] + .045}.get(n, 0)
        actor(n, x, z, yaw, y=F2, pitch=-4, look=10 * sin(t * .9 + n), expression=face(t, (0, BLINK), (eyes, FOCUS)), blink=False)

# 8 と 9。A の守り。扉の煙へ、物の陰や角から角度をつけて待つ
DEF = [7, 6, 9, 5, 8]
TEAM = [6, 9, 5, 8]                               # 階段から橋へ回る 4 人。Nana だけ 1 階から南の入口へ
ROUTE = {}
_start = {7: (21.0, -31.0), 6: (25.5, -25.8), 9: (11.5, -35.5), 5: (16.0, -26.3), 8: (26.5, -34.5)}
A_YAW = {7: 33, 6: 24, 9: 47, 5: 63, 8: 6}
A_KNEE = {7: 0, 6: 0, 9: 0, 5: .55, 8: 0}
_go = {7: D(11) + 1.05, 6: D(11) + 1.15, 9: D(11) + 1.25, 5: D(11) + 1.3, 8: D(11) + 1.4}
CUT_STAIRS, CUT_ROOM, CUT_BRIDGE = D(12), D(14), D(15)
RUN = 3.6
def pace_keys(t0, pts, v=RUN, end=None):
    """pts を速さ v で通る時刻を振る。end までで切る"""
    keys = [(t0, *pts[0])]; tt = t0
    for a, b in zip(pts, pts[1:]):
        d = hypot(b[0] - a[0], b[1] - a[1]); nt = tt + d / v
        if end is not None and nt >= end:
            f = (end - tt) / (nt - tt)
            keys.append((end, a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f)); return keys
        keys.append((nt, *b)); tt = nt
    if end is not None: keys.append((end, *pts[-1]))
    return keys
def back(pts, dist):
    """道の始まりを dist だけ手前へ延ばす"""
    (x0, z0), (x1, z1) = pts[0], pts[1]
    d = hypot(x1 - x0, z1 - z0)
    return [(x0 - (x1 - x0) / d * dist, z0 - (z1 - z0) / d * dist)] + pts[1:]
A_PATH = {6: [(25.5, -25.8), (21.3, -29.6), (21.25, -35), (21.6, -40.2)], 9: [(11.5, -35.5), (13.0, -40.25), (21.6, -40.2)],
          5: [(16.0, -26.3), (20.0, -34.25), (21.25, -38.0), (21.6, -40.2)], 8: [(26.5, -34.5), (26.2, -38.6), (25.4, -40.6)]}
HEAD = {n: degrees(atan2(p[1][0] - p[0][0], p[1][1] - p[0][1])) for n, p in A_PATH.items()}
HEAD[7] = degrees(atan2(21.5 - 21.0, -29.5 + 31.0)) + 30
ORDER = {6: 0, 9: 1, 5: 2, 8: 3}
for n in TEAM:
    i = ORDER[n]; lane = [.4, -.4, .3, -.3][i]
    keys = [(0, *_start[n])] + pace_keys(_go[n], A_PATH[n], end=CUT_STAIRS)
    # 階段。前の人から 1.3 m ずつ遅れて上がる
    stair = back([(23.4 + lane, -43.0), (24.0 + lane, -40.4), (24.0 + lane, -30.4), (25.2 + lane * .5, -27.0 + lane * .5), (30.6, -26.5 + lane * .4)], 1.3 * i)
    keys += pace_keys(CUT_STAIRS, stair, end=CUT_ROOM)
    keys += [(CUT_ROOM, 31.0 - 1.3 * i, -26.5 + lane * .4), (CUT_BRIDGE, 38.0 - 1.3 * i, -27.4 + lane * .3)]
    # 橋から西の扉へ。扉の幅の中を通る
    bridge = back([(64.8, -27.3 + lane * .9), (71.0, -27.3 + lane * .9), (75.2, -27.3 + lane * 1.4)], 1.3 * i)
    keys += pace_keys(CUT_BRIDGE, bridge, v=3.4)
    keys.append((60, *bridge[-1]))
    ROUTE[n] = Mover(keys, smooth=.3)
# Nana。1 階のロビーを抜け、南の階段から B へ
NANA_A = pace_keys(_go[7], [(21.0, -31.0), (21.5, -29.5), (26.75, -29.5), (35.0, -36.25)], end=CUT_ROOM)
NANA_LOBBY = pace_keys(CUT_ROOM, [(35.3, -36.5), (36.76, -37.75), (37.26, -41.25), (39.5, -43.0), (48.5, -48.25)], end=34.0)
NANA_STAIR = [(40.61, 82.1, -51.6), (42.95, 82.2, -47.7), (47.3, 82.2, -47.7)]
# 撃ったあと。階段の上から走り出し、見えない間に爆弾の手前へ
NANA_DASH = [(50.6, 82.2, -47.7), (51.41, 82.3, -44.8), (51.41, 89.0, -35.0), (52.0, 89.55, -32.81)]
ROUTE[7] = Mover([(0, 21.0, -31.0)] + NANA_A + NANA_LOBBY + [(40.61, *NANA_LOBBY[-1][1:])] + NANA_STAIR[:2] + NANA_DASH + [(60, 89.55, -32.81)], smooth=.3)
def south_y(z):
    # 南の階段。z -48.5 から南へ下る
    return F2 if z > -48.5 else max(.024, F2 - (-48.5 - z) * .48)
def height(m, t):
    x, z = m.at(t)[:2]
    if 21.8 < x < 26.2 and -40.2 < z < -29.8:
        return .024 + 4.8 * sat((z + 40) / 10)
    return F2 if z > -30.2 and x > 21.8 else .024
def RLOOK(n, t):
    if n == 6: return 10 * sin(t * 1.7)
    return 12 * sin(t * 1.1 + n * 2)

def a_hold(t, actor):
    # 扉の煙へ銃を向けて待つ。少しずつ違う間で重心を移し、目を動かす
    for n, ph in [(7, 0), (6, 1.3), (9, 2.1), (5, .6), (8, 2.8)]:
        x, z = _start[n]
        actor(n, x, z, A_YAW[n] + 3 * sin(t * .9 + ph), look=8 * sin(t * .7 + ph * 2), tilt=2 * sin(t * 1.1 + ph), pitch=-4, knee=A_KNEE[n],
              expression=face(t, (0, REST), (feint[0].pop() + .08 + ph * .12, FOCUS)))

def a_turn(t, actor, walker):
    t0 = D(11)
    eye = s_(t, t0 + .05, t0 + .25)
    head = s_(t, t0 + .2, t0 + .55)
    body_ = s_(t, t0 + .6, t0 + 1.05)
    for n in DEF:
        x, z, yaw, st, pace, sp = ROUTE[n].at(t)
        if t < _go[n]:
            if n == 7:
                # 仲間の方を振り返り、うなずいて、ひとり逆へ
                actor(7, x, z, A_YAW[7] + (HEAD[7] - A_YAW[7]) * body_, look=-70 * head * (1 - body_), twist=-20 * head * (1 - body_), tilt=-3 + 4 * eye - 7 * (s_(t, t0 + .45, t0 + .6) - s_(t, t0 + .6, t0 + .8)),
                      expression=face(t, (0, FOCUS), (t0 + .08, REST), (t0 + .98, FOCUS)), blink=False)
            else:
                react = s_(t, _go[n] - .7, _go[n] - .1)
                actor(n, x, z, A_YAW[n] + (HEAD[n] - A_YAW[n]) * react, look=-30 * react, pitch=-6, knee=A_KNEE[n] * (1 - react),
                      expression=face(t, (0, FOCUS), (_go[n] - .7, REST), (_go[n] - .1, FOCUS)))
        else:
            walker(n, ROUTE[n], pitch=-18)

# ---------- 交戦 ----------
ATT = {  # n: 位置, 向き, 撃つ時刻, 倒れる時刻
    0: (SHIORI_HOLD[:2], SHIORI_HOLD[2], [36.0, 36.3, 40.05, 40.2], D(24)),
    1: ((88.0, -26.0), -94, [32.9, 33.2, 39.0, 39.25], 39.6),
    2: ((81.0, -29.0), -78, [33.8, 34.1, 34.5], 35.0),
    3: ((93.0, -21.8), -105, [36.2, 36.5, 37.4], 37.9),
    4: ((92.0, -37.6), -61, [37.4, 37.8], 39.0),
}
DEFP = {  # 煙の中へ入ってからの位置、撃つ時刻、倒れる時刻
    6: ((74.2, -23.2), 128, [34.6, 35.5, 37.3, 37.6], 38.6),
    9: ((74.9, -31.8), 110, [32.7], 33.45),
    5: ((74.6, -25.6), 90, [35.9, 36.3], 36.65),
    8: ((79.0, -34.0), 111, [37.5, 39.1, 39.5], 40.35),
}
def polyline(pts, k):
    ls = [hypot(b[0] - a[0], b[1] - a[1]) for a, b in zip(pts, pts[1:])]
    d = k * sum(ls)
    for (a, b), l in zip(zip(pts, pts[1:]), ls):
        if d <= l or l == ls[-1]:
            f = min(1, d / l) if l else 1
            return a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f
        d -= l
def corpse_drop(t, hit): return max(0, t - hit)
POV_FWD, POV_Y, POV_SIDE, POV_ZOOM = .25, 1.52, .16, 1.05
def shiori_aim(t):
    # 北の味方の方 → 振り向いて最後の防衛側へ
    y1 = cam((SHIORI_HOLD[0], F2 + 1.4, SHIORI_HOLD[1]), (88.0, F2 + 1.1, -26.0))[3] - 12
    y2, p2 = cam((SHIORI_HOLD[0], F2 + 1.4, SHIORI_HOLD[1]), (79.0, F2 + 1.15, -34.0))[3:5]
    w = ease(s_(t, 39.68, 39.98))
    yaw = y1 + (y2 - y1) * w + 4 * sin(t * .9) * (1 - w) + .6 * sin(t * 7)
    pitch = -3 + (p2 + 3) * w - 2 * (1 - w) * s_(t, 39.6, 39.75)
    # 倒したあと、銃を少し下げて見回し、爆弾の方へ向き直る
    y3 = cam((SHIORI_HOLD[0], F2 + 1.4, SHIORI_HOLD[1]), (88.0, F2 + .3, -26.0))[3]
    y4 = cam((SHIORI_HOLD[0], F2 + 1.4, SHIORI_HOLD[1]), (90.0, F2 + .3, -33.0))[3]
    yaw += (y3 - yaw) * ease(s_(t, 40.75, 41.7))
    yaw += (y4 - yaw) * ease(s_(t, 42.0, 42.85))
    pitch += (-9 - pitch) * ease(s_(t, 40.6, 41.2))
    return yaw, pitch
def fight(t, actor, walker):
    for n, ((x, z), yaw, fires, hit) in ATT.items():
        fire = flash(t, *fires) if t < hit else 0
        look = 7 * sin(t * 3 + n)
        if n == 0:
            # スコープが開いたころ、気配に振り向く
            turn = .8 * s_(t, SCOPE + .3, D(24) - .1)
            yaw += (-148 - yaw) * turn; look *= 1 - turn
        pitch = -3 - 7 * fire
        if n == 0 and D(20) <= t < NANA_IN:
            # 一人称の間は、体ごとカメラの向きへ銃を向ける
            yaw, pitch = shiori_aim(t); look = 0
        mood = face(t, (0, FOCUS), (42.6, REST), (SCOPE + .66, FOCUS)) if n == 0 else FOCUS
        actor(n, x, z, yaw, y=F2, pitch=pitch, look=look, fire=fire, fall=corpse_drop(t, hit), knee=.25 if n in (2, 4) else 0, expression=mood)
    for n in TEAM:
        m = ROUTE[n]
        x, z, yaw, st, pace, sp = m.at(t)
        (px, pz), yaw2, fires, hit = DEFP[n]
        if n == 8:
            # 吹き抜けの南の手すりの外を回る
            k = sat((t - 32.4) / 2.2)
            x, z = polyline([(x, z), (75.3, -33.0), (px, pz)], k)
        else:
            k = s_(t, 31.6 + .2 * ORDER[n], 32.9 + .2 * ORDER[n])
            x, z = x + (px - x) * k, z + (pz - z) * k
        fire = flash(t, *fires) if t < hit else 0
        r = pace * (1 - k) + .4 * (s_(t, hit - .9, hit - .5) if n in (8,) else 0)
        actor(n, x, z, yaw + (yaw2 - yaw) * k, r, y=F2, stride=st, pitch=-4 - 7 * fire, fire=fire, fall=corpse_drop(t, hit), look=6 * sin(t * 2 + n))

NANA_FIGHT = Mover([(0, 75.2, -28.0), (32.2, 75.2, -28.0), (33.0, 75.3, -30.6), (37.6, 75.3, -30.6), (38.6, 77.0, -32.7), (40.4, 77.0, -32.7),
                    (41.3, 80.4, -33.0), (44.2, 80.4, -33.0), (44.9, 83.0, -33.2), (60, 83.0, -33.2)], smooth=.4)
def nana_fight(t, actor, walker):
    m = ROUTE[7] if t < 32.2 else NANA_FIGHT
    x, z, yaw, st, pace, sp = m.at(t)
    fire = flash(t, 34.55, 34.8, 39.95, 40.15, 41.2, 41.35, 43.6, 43.8, 45.45, 45.75)
    crouch = .35 * (s_(t, 33.0, 33.4) - s_(t, 37.4, 37.8)) + .3 * (s_(t, 42.6, 43.0) - s_(t, 43.9, 44.3))
    aim = {True: 96}[True]
    yy = yaw if sp > .5 else aim + 8 * s_(t, 40.5, 41.0) - 6 * s_(t, 44.5, 45.0)
    stop = s_(t, 42.55, 42.7) - s_(t, 43.3, 43.6)
    actor(7, x, z, yy, pace, y=F2, stride=st, pitch=-4 - 7 * fire, fire=fire, knee=crouch, look=-55 * stop, tilt=-6 * stop, expression=HURT if 42.7 < t < 43.4 else FOCUS)

def fight_sparks(t):
    hits = [(h, *ATT[n][0]) for n, h in [(n, ATT[n][3]) for n in ATT]] + [(DEFP[n][3], *DEFP[n][0]) for n in DEFP]
    for event, px, pz in sorted(hits):
        if 0 < t - event < .57: return [t - event, px, pz]
    return [0, 0, 0]

def fight_camera(t):
    def pan(a, b, p, q, f, g, zoom=1.5, roll=0):
        k = sat((t - a) / (b - a)); return cam(lerp(p, q, k), lerp(f, g, k), zoom, roll)
    if t < D(18):   # 攻撃側の肩越しに望遠。煙の中で撃った光、倒れる影
        return pan(D(17), D(18), (89.5, F2 + 1.6, -24.4), (89.3, F2 + 1.6, -24.7), (76.0, F2 + 1.0, -30.0), (76.2, F2 + 1.0, -30.3), 3.0)
    if t < D(19):   # 欄干の陰で Nana が撃つ。手すり沿いを速く横へ
        return pan(D(18), D(19), (72.8, F2 + .75, -33.8), (73.6, F2 + 1.15, -27.6), (75.6, F2 + 1.0, -30.4), (76.4, F2 + 1.0, -31.0), 1.5, -7 + 12 * sat((t - D(18)) / (D(19) - D(18))))
    if t < D(20):   # 防衛側の背中越し。高い所から降りて、倒れる体が手前を覆う
        return pan(D(19), D(20), (72.6, F2 + 2.4, -19.6), (73.3, F2 + 1.25, -22.0), (84.0, F2 + .7, -31.5), (84.0, F2 + .95, -31.5), 1.15 + .2 * sat((t - D(19)) / (D(20) - D(19))), 6 - 9 * sat((t - D(19)) / (D(20) - D(19))))
    if t < D(21):   # Shiori の一人称。味方が倒れ、振り向いて最後の防衛側を撃つ
        return shiori_pov(t)
    return None
def shiori_pov(t):
    if True:
        yaw, pitch = shiori_aim(t)
        a = radians(yaw); b = radians(pitch)
        d = (sin(a) * cos(b), sin(b), cos(a) * cos(b))
        e = (SHIORI_HOLD[0] + d[0] * POV_FWD - cos(a) * POV_SIDE, F2 + POV_Y, SHIORI_HOLD[1] + d[2] * POV_FWD + sin(a) * POV_SIDE)
        kick = sum(exp(-(t - h) / .09) for h in (40.05, 40.2) if t >= h)
        return [*e, yaw, pitch + 2.2 * kick, -2 * sin(t * 1.3) + 3 * s_(t, 39.65, 39.95) * (1 - s_(t, 39.95, 40.3)), POV_ZOOM]
    # 南の階段。Nana がひとり、静かに上がってくる
    k = sat((t - D(21)) / (D(22) - D(21)))
    yx, yz = ROUTE[7].at(t)[:2]
    return cam(lerp((82.9, F2 + .5, -46.3), (82.7, F2 + .45, -46.8), k), (yx, south_y(yz) + 1.3, yz), 1.8)

def bodies(t, actor):
    for n, ((x, z), yaw, fires, hit) in ATT.items():
        actor(n, x, z, yaw, y=F2, fall=10, expression=5)
    for n, ((x, z), yaw, fires, hit) in DEFP.items():
        actor(n, x, z, yaw, y=F2, fall=10, expression=5)

def last(t, actor, walker):
    lookback = s_(t, 46.38, 47.82) - s_(t, 49.1, 50.46)
    turn = s_(t, 46.86, 48.48) - s_(t, 49.44, 50.68)
    run = s_(t, 50.49, 50.92) - s_(t, 51.67, 52.29)
    knee = s_(t, 52.0, 52.83)
    def launch(dt, r):
        if dt <= -r: return 0
        if dt <= 0: return 0
        return max(0, dt - r / 2) if dt > r else dt * dt / (2 * r)
    a = launch(t - 50.49, .43) - launch(t - 51.67, .62)
    x = 86.54 - .68 * turn + 2.36 * a
    z = -31.7 - .48 * turn - .87 * a
    x = min(x, 89.55); z = max(z, -32.81)
    yaw = 114 + 118 * turn - 24 * s_(t, 51.62, 52.36)
    actor(7, x, z, yaw, run, y=F2, stride=t * 11.3, pitch=-4 - 28 * s_(t, 46.25, 47.49) + 13 * run - 26 * knee, look=57 * (lookback - turn) + 19 * (s_(t, 48.47, 48.98) - s_(t, 49.11, 49.69)),
          tilt=-24 * lookback - 31 * knee, twist=28 * (lookback - turn), knee=knee, reach=s_(t, 52.22, 52.84))

def last_camera(t):
    def pan(a, b, p, q, f, g, zoom=1.5, roll=0):
        k = sat((t - a) / (b - a)); return cam(lerp(p, q, k), lerp(f, g, k), zoom, roll)
    if t < 48.71:
        return pan(D(24), 48.71, (89.82, 9.01, -35.9), (86.86, 7.02, -34.1), (86.17, 5.17, -32.26), (85.62, 5.92, -32.1), 1.24, -3)
    if t < 50.52:
        return pan(48.71, 50.52, (84.75, 6.63, -32.77), (86.57, 6.29, -33.65), (85.76, 6.24, -32.29), (86.61, 6.31, -31.75), 2.68)
    k = sat((t - 50.52) / (DEFUSE - 50.52))
    return cam((87.17 + 3.58 * k, 6.29 - .61 * k, -35.24 + 1.06 * k), (88.0 + 1.5 * k, 6.07 - .65 * s_(t, 51.94, 52.83), -32.2 - .6 * k), 1.12)

def nana_end(t, actor, walker):
    x, z, yaw, st, pace, sp = ROUTE[7].at(t)
    AIM = degrees(atan2(SHIORI_HOLD[0] - 82.2, SHIORI_HOLD[1] + 47.7))
    if t < 42.95:
        walker(7, ROUTE[7], y=south_y(z), pitch=-22, knee=.2)
    elif t < 50.6:
        # 膝をついて構え、撃つ。下ろして立ち、倒れた仲間の方を見て、爆弾へ向き直る
        raise_ = s_(t, 43.35, 43.85) - s_(t, 46.75, 47.2)
        knee = s_(t, 42.95, 43.4) - s_(t, 46.9, 47.5)
        fire = flash(t, FIRE)
        back = s_(t, 47.3, 48.4) - s_(t, 49.2, 50.3)
        yy = AIM + (-15 - AIM) * back + (5 - AIM) * s_(t, 49.2, 50.4) * (1 - back)
        actor(7, 82.2, -47.7, yy, y=F2, pitch=-32 + 29 * raise_ - 9 * fire - 6 * back, tilt=-10 * raise_ - 14 * back, look=-38 * back, twist=-20 * back, knee=knee, fire=fire,
              expression=face(t, (0, FOCUS), (46.85, BLINK), (47.12, REST), (47.6, BLINK), (47.72, REST), (49.05, DOWN), (49.78, REST), (50.0, FOCUS)), blink=t < 46.8)
    elif t < 51.6:
        walker(7, ROUTE[7], y=F2, pitch=-16)
    elif t < DEFUSE:
        knee = s_(t, 52.0, 52.83)
        yy = yaw if t < 51.9 else 14 + 90 * s_(t, 51.9, 52.6)
        actor(7, x, z, yy, pace, y=F2, stride=st, pitch=-4 - 26 * knee, tilt=-31 * knee, knee=knee, reach=s_(t, 52.22, 52.84))
    else:
        rise = s_(t, BLAST - .58, BLAST)
        actor(7, 89.55, -32.81, 104, y=F2, pitch=-58 + sin(8 * t) * 2.1 + 13 * rise, tilt=-34 + 4 * sin(t * 3) + 33 * rise, look=5 * cos(t * 4), knee=1, reach=1, twist=2.5 * sin(t * 5),
              expression=face(t, (0, FOCUS), (BLAST - .6, REST), (BLAST - .24, DOWN)), blink=t < BLAST - .6)

NANA_IN = 42.96                                   # ここから Nana
PERCH = (82.3, F2 + 1.08, -47.45)                 # スコープをのぞく目の位置
HIT = (SHIORI_HOLD[0], F2 + 1.3, SHIORI_HOLD[1])
def bullet_at(t):
    d = [HIT[i] - PERCH[i] for i in range(3)]; l = sqrt(sum(v * v for v in d)); f = [v / l for v in d]
    m = [PERCH[i] + f[i] * .9 for i in range(3)]
    k = sat((t - FIRE) / (D(24) - FIRE))
    return lerp(m, HIT, k), f

def hermite(keys, t):
    ts = [k[0] for k in keys]; ps = [k[1] for k in keys]
    def tan(i):
        a, b = max(0, i - 1), min(len(ps) - 1, i + 1)
        if i in (0, len(ps) - 1): return [0, 0, 0] if i == len(ps) - 1 else [(x - y) / (ts[b] - ts[a]) * .5 for x, y in zip(ps[b], ps[a])]
        return [(x - y) / (ts[b] - ts[a]) for x, y in zip(ps[b], ps[a])]
    i = max(0, min(len(ts) - 2, sum(1 for x in ts if x <= t) - 1))
    h = ts[i + 1] - ts[i]; u_ = sat((t - ts[i]) / h)
    m0, m1 = tan(i), tan(i + 1)
    h00, h10, h01, h11 = 2 * u_ ** 3 - 3 * u_ ** 2 + 1, u_ ** 3 - 2 * u_ ** 2 + u_, -2 * u_ ** 3 + 3 * u_ ** 2, u_ ** 3 - u_ ** 2
    return tuple(h00 * a + h10 * h * c + h01 * b + h11 * h * d for a, b, c, d in zip(ps[i], ps[i + 1], m0, m1))
def clutch_camera(t):
    """カメラ、スコープの円、Nana を描くか、弾の位置"""
    if t < NANA_IN:   # Shiori の一人称のまま
        return shiori_pov(t), 0, True, None
    if t < SCOPE:   # 肩越しにスコープへ寄る。円が閉じる
        k = sat((t - NANA_IN) / (SCOPE - NANA_IN))
        a_ = radians(degrees(atan2(SHIORI_HOLD[0] - 82.2, SHIORI_HOLD[1] + 47.7)))
        fw, rt, e = (sin(a_), 0, cos(a_)), (cos(a_), 0, -sin(a_)), PERCH
        p0 = (e[0] - fw[0] * 1.0 + rt[0] * .55, e[1] + .3, e[2] - fw[2] * 1.0 + rt[2] * .55)
        p1 = (e[0] + fw[0] * .12 + rt[0] * .3, e[1] + .1, e[2] + fw[2] * .12 + rt[2] * .3)
        ring = 2.6 * (1 - s_(t, 44.75, SCOPE))
        return cam(lerp(p0, p1, k * k), HIT, 1.6 + 1.2 * k * k), (ring if t > 44.75 else 0), True, None
    if t < FIRE:   # スコープの中。円が開いて、Shiori に合わせる
        k = ease(sat((t - SCOPE) / (FIRE - SCOPE - .05)))
        q = lerp((HIT[0] - .9, HIT[1] - .35, HIT[2] - .3), HIT, k)
        return cam(PERCH, (q[0] + .02 * sin(t * 2.3), q[1] + .015 * sin(t * 1.7), q[2]), 6.4), s_(t, SCOPE, SCOPE + .12), False, None
    b, f = bullet_at(t)
    if t < D(24):   # 弾を後ろから追う
        k = sat((t - FIRE) / (D(24) - FIRE))
        back = .55 + .4 * (1 - k)
        p = (b[0] - f[0] * back - f[2] * .08, b[1] + .07, b[2] - f[2] * back + f[0] * .08)
        return cam(p, HIT, 1.25 + .5 * k, 25 * k), 0, False, b
    if t < 48.71:   # 構えを下ろして立ち、倒れた仲間の方を見る
        k = sat((t - D(24)) / (48.71 - D(24)))
        return cam(lerp((83.1, F2 + .45, -46.2), (83.4, F2 + .65, -45.9), k), (82.2, F2 + 1.05 + .4 * k, -47.7), 2.0), 0, True, None
    if t < 50.52:   # 顔
        k = sat((t - 48.71) / (50.52 - 48.71))
        return cam(lerp((81.6, F2 + 1.5, -46.5), (81.8, F2 + 1.45, -46.3), k), (82.2, F2 + 1.47, -47.6), 2.6), 0, True, None
    if t < 51.41:   # 走り出す
        yx, yz = ROUTE[7].at(t)[:2]
        return cam((81.6, F2 + 1.3, -48.6), (yx, F2 + 1.1, yz), 1.6), 0, True, None
    if t < DEFUSE:   # 爆弾へ滑り込む
        k = sat((t - 51.41) / (DEFUSE - 51.41))
        yx, yz = ROUTE[7].at(t)[:2]
        return cam(lerp((86.6, F2 + 1.1, -34.9), (87.1, F2 + .85, -34.1), k), (yx, F2 + 1.0 - .3 * s_(t, 52.0, 52.8), yz), 1.5), 0, True, None
    k = sat((t - DEFUSE) / (BLAST - DEFUSE))
    rise = s_(t, BLAST - .58, BLAST)
    if t < BLAST:
        return cam(orbit((89.88, 0, -32.89), 169 - 116 * k, 1.54 - .59 * k, F2 + .58 + .44 * k), (89.95 - .14 * k, F2 + .65 + .337 * k + .115 * rise, -32.92), 1.51 + 1.08 * k), 0, True, None
    k = sat((t - BLAST) / (60 - BLAST))
    return cam((87.6 - 1.2 * k, F2 + .9 + .4 * k, -33.3), (90.2, F2 + .9, -33.0), 1.35), 0, True, None

if __name__ == '__main__':
    for i in range(FRAMES): print(*[round(v, 4) if isinstance(v, float) else v for v in frame(i)])
