"""凹凸から模様を描く道具と、それで描いた HARBOR の模様（れんが、コンテナ、町の建物の壁、海）

  python3 relief.py [名前...]     （numpy、scipy、Pillow が要る。名前を省くと全部）

色は反射率（0〜1、画面の色の 2.2 乗）、高さは m で持つ。へこんだ所の陰と、上からの空の明るさは、高さから求めて色に掛ける。
日なたと日陰は bake が焼くので、ここでは付けない。どの模様も上下左右がつながる。
配置と平均の明るさは、harbor.swift が描いていた前の絵に合わせてある。
社名の字と扉は、harbor.swift が描いた plain/ の絵を下地にして、波板やさびを付ける。
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image
from scipy import ndimage

HERE = Path(__file__).parent
PLAIN = HERE / "plain"
MEAN = {  # 前の絵の平均の反射率
    "hb_brick": 0.1239, "hb_windows": 0.3277, "hb_water": 0.0742,
    "hb_cont_red": 0.1019, "hb_cont_blue": 0.1007, "hb_cont_green": 0.0744, "hb_cont_orange": 0.2121, "hb_cont_gray": 0.3244,
}


def blur(a, size):
    size = (size, size, 0)[: a.ndim] if np.isscalar(size) else size
    return ndimage.gaussian_filter(a, size, mode="wrap")


def step(a, low, high):
    t = np.clip((a - low) / (high - low), 0, 1)
    return t * t * (3 - 2 * t)


def grid(size):
    at = (np.arange(size, dtype=np.float32) + 0.5) / size
    return np.meshgrid(at, at)


def cloud(size, seed, wide, power=1.6, stretch=(1, 1)):
    """つながる雑音（平均 0、散らばり 1）。wide はむらの大きさの上限（画素）、power が大きいほどなめらか、stretch は横と縦に伸ばす割合"""
    spectrum = np.fft.rfft2(np.random.default_rng(seed).standard_normal((size, size)))
    y, x = np.fft.fftfreq(size)[:, None] * stretch[1], np.fft.rfftfreq(size)[None] * stretch[0]
    far = np.hypot(x, y)
    spectrum *= np.maximum(far, 1 / wide) ** -power * (far > 0)
    out = np.fft.irfft2(spectrum, (size, size)).astype(np.float32)
    return (out - out.mean()) / out.std()


def lit(height, pixel, depth=1.0):
    """高さ（m）から、空の光の当たり方を求める。平らな所が 1。pixel は 1 画素の長さ（m）"""
    shade = np.zeros_like(height)
    # まわりより低い所ほど、空が見えない
    for reach, weight in [(0.004, 0.25), (0.012, 0.35), (0.035, 0.4)]:
        size = max(reach / pixel, 0.7)
        shade += weight * np.clip((blur(height, size) - height) / reach, 0, 1.6)
    down = (np.roll(height, -1, 0) - np.roll(height, 1, 0)) / (2 * pixel)
    return np.exp(-1.5 * depth * shade) * (1 + 0.42 * np.tanh(-down * 0.9) * -1 * depth)


def drip(source, length, pixel, seed):
    """source から下へ流れた筋。length は長さの目安（m）"""
    size = len(source)
    keep = np.exp(-pixel / (length * np.clip(1 + 0.5 * cloud(size, seed, 24, 1.0)[0], 0.3, 2))).astype(np.float32)
    out, flow = np.zeros_like(source), np.zeros(size, np.float32)
    for turn in range(2):
        for y in range(size):
            flow = np.maximum(source[y], flow * keep)
            out[y] = flow
    ragged = 0.55 + 0.45 * step(cloud(size, seed + 1, 200, 1.3, (1, 20)), -0.6, 0.9)
    return blur(out, (0, 0.8)) * ragged


def mix(a, b, t):
    return a + (np.asarray(b, np.float32) - a) * t[..., None]


def flat(size, color):
    return np.broadcast_to(np.asarray(color, np.float32), (size, size, 3)).copy()


def ink(*rgb):
    return (np.array(rgb, np.float32) / 255) ** 2.2


def save(name, color, mean=None):
    """mean（前の絵の平均の反射率）を渡すと、明るさをそれに合わせる"""
    if mean is not None:
        color = color * (mean / color.mean())
    encoded = np.clip(color, 0, 1) ** (1 / 2.2) * 255
    Image.fromarray((encoded + 0.5).astype(np.uint8)).save(HERE / f"{name}.jpg", quality=92, subsampling=0)
    print(name, len(color))


def brick():
    """24 × 7.5 cm のれんが、目地 1 cm。1 枚は 2.4 m"""
    size, pixel = 1024, 2.4 / 1024
    rows, columns = 28, 10
    u, v = grid(size)
    # 積み方の小さな乱れと、欠けて丸くなった縁
    wobble = cloud(size, 1, 90, 1.2) * 0.0011
    row = np.floor(v * rows).astype(int)
    x = u * columns + (row % 2) * 0.5
    column = np.floor(x).astype(int) % columns
    rng = np.random.default_rng(9)
    own = lambda low, high: rng.uniform(low, high, (rows, columns))[row, column].astype(np.float32)
    side = (np.minimum(x % 1, 1 - x % 1) * 0.24, np.minimum(v * rows % 1, 1 - v * rows % 1) * 2.4 / rows)
    chip = np.clip(cloud(size, 2, 26, 1.1) - 1.0, 0, 3) * 0.0022
    inside = np.minimum(side[0] - own(0.0042, 0.0066), side[1] - own(0.0040, 0.0062)) + wobble - chip
    corner = np.hypot(np.clip(0.012 - (side[0] - 0.005), 0, 1), np.clip(0.012 - (side[1] - 0.005), 0, 1))
    inside = np.minimum(inside, 0.0125 - corner + wobble)
    face = step(inside, -0.0006, 0.0016)
    rough = cloud(size, 3, 14, 0.9)
    pits = step(cloud(size, 4, 5, 0.4), 1.75, 2.6)
    lean = (x % 1 - 0.5) * own(-0.0022, 0.0022) + (v * rows % 1 - 0.5) * own(-0.0014, 0.0014)
    body = 0.0065 + own(-0.0016, 0.0016) + lean + np.clip(inside, 0, 0.006) * 0.35 + rough * 0.00022 - pits * 0.0011
    mortar = cloud(size, 5, 9, 0.7) * 0.00045 - 0.0012 * step(cloud(size, 6, 60, 1.3), 0.7, 1.8)
    height = mortar * (1 - face) + body * face
    # れんが 1 つごとの色（元の絵と同じ 3 色の間）と、中のむら。焼きの強い所は黒ずむ
    burnt, warm = own(0, 1), own(0, 0.5)
    clay = mix(mix(flat(size, ink(142, 66, 46)), ink(104, 48, 38), burnt), ink(170, 96, 60), warm)
    clay *= (1 + 0.13 * cloud(size, 7, 60, 1.4) + 0.07 * rough + own(-0.12, 0.12))[..., None]
    scorch = step(cloud(size, 8, 70, 1.5) + own(-1.6, 1.2), 0.9, 2.2) * 0.55
    clay = mix(clay, ink(66, 40, 36), scorch) * (1 - 0.5 * pits[..., None])
    sand = mix(flat(size, ink(190, 182, 168)), ink(142, 134, 120), step(cloud(size, 10, 120, 1.6), -0.8, 1.6) * 0.7)
    sand *= (1 + 0.10 * cloud(size, 11, 5, 0.4))[..., None]
    color = mix(sand, [0, 0, 0], np.zeros_like(u)) * (1 - face[..., None]) + clay * face[..., None]
    # 目地から吹いた白い粉と、雨の黒ずみ
    # 目立つむらは、広い壁で 2.4 m ごとに同じ形が並んで見えるので、ごく薄くする
    lime = step(cloud(size, 12, 60, 1.3) + 0.35 * rough, 0.6, 2.6) * (0.35 + 0.4 * (1 - face))
    color = mix(color, ink(176, 160, 146), lime * 0.24)
    soot = step(cloud(size, 13, 120, 1.4, (1, 3)), 0.0, 2.4)
    color *= (1 - 0.16 * soot - 0.10 * step(cloud(size, 14, 40, 1.0, (1, 5)), 0.8, 2.2))[..., None]
    save("hb_brick", color * lit(height, pixel, 0.75)[..., None], MEAN["hb_brick"])


PAINTS = {  # コンテナの色と、書いてある字の色
    "red": ((158, 52, 40), 1, (236, 232, 222)),
    "blue": ((44, 86, 140), 2, (236, 232, 222)),
    "green": ((54, 112, 84), 3, (236, 232, 222)),
    "orange": ((206, 118, 44), 4, (40, 40, 44)),
    "gray": ((168, 172, 172), 5, (30, 52, 96)),
}


def rusted(color, height, pixel, seed, amount=1.0):
    """塗装のはげと、そこから広がるさび、流れた筋。色と、はげた深さを引いた高さを返す"""
    size = len(color)
    spots = 0.85 * cloud(size, seed, 34, 1.7) + 0.42 * cloud(size, seed + 5, 9, 0.9) + 0.45 * cloud(size, seed + 1, 260, 1.7)
    edge = 2.75 - 0.35 * amount
    bare, halo = step(spots, edge, edge + 0.22), step(spots, edge - 0.55, edge + 0.25)
    grain = cloud(size, seed + 2, 8, 0.7)
    rust = mix(flat(size, ink(112, 70, 48)), ink(64, 44, 36), step(grain, -0.8, 1.4)) * (1 + 0.16 * cloud(size, seed + 3, 4, 0.3))[..., None]
    run = drip(np.clip(bare * 1.0, 0, 1), 0.16, pixel, seed + 4)
    color = mix(color, ink(104, 70, 50), np.clip(run * 0.42 + halo * 0.30, 0, 0.8))
    color = color * (1 - bare[..., None]) + rust * bare[..., None]
    return color, height - bare * 0.0009 + bare * grain * 0.0003


def ribs(size, wide):
    """縦の波板。1 枚は 1.6 m で溝が 8 本。wide は、絵の幅が何 m か。高さ（m）と、斜面の向き（右向きが正）"""
    u = (np.arange(size) + 0.5) / size * wide / 0.2
    wave = u % 1
    # 山 0.12〜0.5、谷 0.62〜1.0。折り目は少し丸い
    round_off = lambda a: ndimage.gaussian_filter1d(a.astype(np.float32), 0.0035 / wide * size, mode="wrap")
    top = round_off(np.clip(np.minimum(wave / 0.12, (0.62 - wave) / 0.12), 0, 1))
    turn = round_off((wave < 0.12) * 1.0 - ((wave > 0.5) & (wave < 0.62)) * 1.0)
    return np.broadcast_to(top.astype(np.float32), (size, size)), np.broadcast_to(turn.astype(np.float32), (size, size))


def sheet(size, seed, base):
    """コンテナの波板 1.6 m 四方。色と高さ"""
    pixel = 1.6 / size
    top, turn = ribs(size, 1.6)
    paint = flat(size, ink(*base))
    fade = cloud(size, seed + 20, 330, 1.7)
    paint *= (1 + 0.075 * fade + 0.03 * cloud(size, seed + 21, 20, 1.1))[..., None]
    # 色あせて白っぽくなった所と、縦に流れた汚れ
    paint = mix(paint, paint.mean() * np.ones(3) * 0.5 + paint.mean((0, 1)) * 0.75, step(fade, 0.4, 2.4) * 0.30)
    dirt = step(cloud(size, seed + 22, 260, 1.35, (1, 14)), 0.2, 2.6)
    paint = mix(paint, ink(58, 50, 42), dirt * (0.20 + 0.16 * (1 - top)))
    # 押されたへこみ。上の縁が暗く、下の縁が明るい
    dent = np.clip(cloud(size, seed + 23, 120, 2.2) - 1.1, 0, 2) * 0.004
    # 山の頂上にこすれた傷
    scrape = step(cloud(size, seed + 24, 200, 0.85, (16, 1)), 2.35, 3.1) * step(top, 0.7, 1.0) * step(cloud(size, seed + 25, 150, 1.5), 0.4, 1.4)
    paint = mix(paint, ink(150, 146, 140), scrape * 0.55)
    paint, small = rusted(paint, -dent, pixel, seed + 30, 0.95)
    # 波板の形の陰。谷は空が見えにくく、斜面は片方が明るい（元の絵と同じ向き）
    shade = 0.80 + 0.20 * top + 0.27 * np.clip(turn, 0, 1) - 0.30 * np.clip(-turn, 0, 1)
    wave = ribs_edge(size)
    crease = np.exp(-np.minimum(np.abs(wave - 0.62), np.minimum(wave, 1 - wave)) / 0.030) * (wave > 0.6) + np.exp(-wave / 0.03) * 0.6
    shine = np.exp(-((wave - 0.13) / 0.014) ** 2)
    shade = shade * (1 - 0.24 * crease) * (1 + 0.16 * shine)
    return paint * (shade * lit(small, pixel, 0.9))[..., None]


def ribs_edge(size):
    return np.broadcast_to((((np.arange(size) + 0.5) / size * 8) % 1).astype(np.float32), (size, size))


def lettering(name):
    """元の社名の絵から、字の形（0〜1）だけを取り出す。元の絵の下地は harbor.swift と同じ式で作れるので、割り戻せる"""

    def noise(u, v, period, seed):
        x, y = u * period, v * period
        (i, j), smooth = (np.floor(x).astype(np.int64), np.floor(y).astype(np.int64)), lambda f: f * f * (3 - 2 * f)

        def spot(i, j):
            h = (i % period * 374761393 + j % period * 668265263 + seed * 2147483647) & 0xFFFFFFFF
            h = (h ^ h >> 13) * 1274126177 & 0xFFFFFFFF
            return ((h ^ h >> 16) & 0xFFFF) / 65535

        s, t = smooth(x - i), smooth(y - j)
        return (spot(i, j) * (1 - s) + spot(i + 1, j) * s) * (1 - t) + (spot(i, j + 1) * (1 - s) + spot(i + 1, j + 1) * s) * t

    def cloud(u, v, period, seed, octaves=4):
        return sum(noise(u, v, period << i, seed + i * 17) * 0.5**i for i in range(octaves)) / sum(0.5**i for i in range(octaves))

    base, seed, letter = PAINTS[name]
    x, y = np.meshgrid((np.arange(768) + 0.5) / 768, (np.arange(256) + 0.5) / 256)
    u, v = x * 1.5 % 1, y * 0.5
    wave = u * 8 % 1
    shade = np.select([wave < 0.12, wave < 0.5, wave < 0.62], [1.16, 1.0, 0.7], 0.84)
    dirt = 0.82 + cloud(u, v, 4, seed * 7) * 0.3
    chips = np.clip((cloud(u, v, 24, seed * 7 + 5, 3) - (1 - 0.45 * 0.36)) * 9, 0, 1)
    streak = np.clip((cloud(u, v * 0.25, 16, seed * 31, 3) - 0.66) * 1.6, 0, 1)
    bare, full = (mix(mix(np.array(c) * dirt[..., None], [96, 58, 38], chips) * shade[..., None], [92, 56, 38], streak) for c in (base, letter))
    old = np.concatenate([np.asarray(Image.open(PLAIN / f"hb_logo_{name}_{i}.png").convert("RGB"), np.float32) for i in range(3)], 1)
    way = full - bare
    sure = (way * way).sum(-1)
    mask = np.clip(((old - bare) * way).sum(-1) / np.maximum(sure, 1) / 0.92, 0, 1)
    sure /= np.median(sure)
    # さびが字を隠していた所は分からないので、まわりの字の縁をなめらかに延ばして埋める
    known = sure > 0.05
    mask = mask[tuple(ndimage.distance_transform_edt(~known, return_distances=False, return_indices=True))]
    for size in (13, 9, 7, 5):
        for _ in range(30):
            mask = np.where(known, mask, ndimage.median_filter(mask, size))
    return mask.astype(np.float32)


def containers():
    size = 512
    for name, (base, seed, letter) in PAINTS.items():
        new = sheet(size, seed * 100, base)
        gain = MEAN[f"hb_cont_{name}"] / new.mean()
        # 側面の社名は 2.4 × 0.8 m の板で、下の波板とつながる。字は、同じ波板を字の色で塗った物を重ねる
        part = lambda a: np.tile(a, (1, 2) + (1,) * (a.ndim - 2))[: size // 2, : size * 3 // 2]
        flakes = part(step(cloud(size, seed * 100 + 60, 40, 1.0), -2.1, -1.5))
        mask = step(lettering(name), 0.35, 0.65) * flakes * 0.92
        logo = part(new) * (1 - mask[..., None]) + part(sheet(size, seed * 100, letter)) * mask[..., None]
        save(f"hb_cont_{name}", new * gain)
        for i in range(3):
            save(f"hb_logo_{name}_{i}", logo[:, i * 256 : (i + 1) * 256] * gain)


def boxes(size, wide, tall, items):
    """長方形を重ねた高さ。items は (左, 下, 幅, 高さ, 厚み m, 縁の丸み m)。位置は元の絵の割合で、下が 0"""
    x = (np.arange(size, dtype=np.float32) + 0.5) / size
    y = 1 - x
    height = np.zeros((size, size), np.float32)
    for left, low, w, h, thick, soft in items:
        across = np.minimum(x - left, left + w - x) * wide
        up = np.minimum(y - low, low + h - y) * tall
        inside = np.minimum(across[None], up[:, None])
        shape = np.clip(inside / soft, 0, 1)
        shape = np.sqrt(np.clip(1 - (1 - shape) ** 2, 0, 1)) if thick > 0 else shape
        height = np.where(inside > 0, np.maximum(height, thick * shape) if thick > 0 else height + thick * shape, height)
    return height


def doors():
    """コンテナの扉。色と字は plain/ の絵のまま、棒や蝶番に厚みを付けて、さびと汚れを足す"""
    size, wide, tall = 1024, 2.34, 2.5
    pixel = tall / size
    items = [(0.03, 0.1 + 0.17 * i, 0.94, 0.012, 0.016, 0.012) for i in range(5)]
    items += [(x - 0.03, y - 0.0098, 0.06, 0.0195, 0.030, 0.006) for x in (0.13, 0.37, 0.63, 0.87) for y in (0.03, 0.3, 0.68, 0.95)]
    items += [(x - 0.012, -1, 0.024, 3, 0.042, 0.028) for x in (0.13, 0.37, 0.63, 0.87)]
    for x in (0.13, 0.37, 0.63, 0.87):
        side = 0 if x < 0.5 else -0.1
        items += [(x + side, 0.43, 0.1, 0.014, 0.040, 0.010), (x + (0.085 if x < 0.5 else -0.105), 0.42, 0.02, 0.034, 0.045, 0.008)]
    items += [(x, y - 0.0137, 0.04, 0.0273, 0.022, 0.006) for x in (0.012, 0.948) for y in (0.08, 0.36, 0.64, 0.92)]
    height = boxes(size, wide, tall, items) + boxes(size, wide, tall, [(0.497, -1, 0.006, 3, -0.03, 0.004), (-1, -1, 1.012, 3, -0.03, 0.01), (0.988, -1, 2, 3, -0.03, 0.01)])
    for name, (base, seed, _) in PAINTS.items():
        plain = next(PLAIN.glob(f"hb_cdoor_{name}.*"))
        color = (np.asarray(Image.open(plain).convert("RGB"), np.float32) / 255) ** 2.2
        mean = color.mean()
        seed = seed * 100 + 50
        color = color * (1 + 0.05 * cloud(size, seed, 300, 1.7) + 0.02 * cloud(size, seed + 1, 12, 0.9))[..., None]
        # 金具の下に流れたさびと、段の上にたまった汚れ
        metal = step(height, 0.012, 0.02)
        under = drip(np.clip(metal - np.roll(metal, -int(0.02 / pixel), 0), 0, 1) * step(cloud(size, seed + 2, 60, 1.0), 0.2, 1.6), 0.22, pixel, seed + 3)
        color = mix(color, ink(104, 62, 40), under * (1 - metal) * 0.45)
        grime = np.clip(blur(height, 0.05 / pixel) - height, 0, 0.02) / 0.02
        color = mix(color, ink(44, 38, 34), grime * 0.38 * step(cloud(size, seed + 4, 120, 1.3), -1.2, 1.2))
        color, small = rusted(color, height, pixel, seed + 5, 0.75)
        across = (np.roll(height, 1, 1) - np.roll(height, -1, 1)) / (2 * pixel)
        shade = lit(small, pixel, 0.8) * (1 + 0.16 * np.tanh(across * 0.8))
        save(f"hb_cdoor_{name}", color * shade[..., None], mean)


def facade():
    """町の建物の壁。1 枚は 6 m 四方で 2 階分、窓が 2 列。窓の位置と大きさは元の絵と同じ"""
    size, pixel = 1024, 6 / 1024
    x = (np.arange(size, dtype=np.float32) + 0.5) * pixel
    x, y = np.meshgrid(x, 6 - x)  # y は下から
    inside = lambda l, b, w, h: np.minimum(np.minimum(x - l, l + w - x), np.minimum(y - b, b + h - y))
    fill = lambda d: step(d, -pixel * 0.6, pixel * 0.6)
    # 吹き付けの壁。1 階の腰は少し出て、階の境に帯がある
    wall = mix(flat(size, ink(200, 192, 174)), ink(176, 167, 148), step(cloud(size, 40, 420, 1.7), -1.5, 1.8))
    spray = cloud(size, 41, 5, 0.35)
    wall *= (1 + 0.035 * spray + 0.03 * cloud(size, 42, 60, 1.2))[..., None]
    height = 0.0011 * spray
    base = fill(0.42 - y)
    wall = mix(wall, ink(150, 142, 128) * 0.96, base)
    height += base * 0.020
    band = fill(np.minimum(y - 2.94, 3.09 - y))
    wall = mix(wall, ink(172, 164, 148), band)
    height += band * 0.045
    glass, frames, sills = np.zeros((size, size), np.float32), np.zeros((size, size), np.float32), np.zeros((size, size), np.float32)
    color = wall
    rng = np.random.default_rng(6)
    for floor in range(2):
        for side in range(2):
            l, b, w, h = 0.72 + 3 * side, 1.02 + 3 * floor, 1.56, 1.2
            hole = fill(inside(l - 0.05, b - 0.05, w + 0.1, h + 0.1))
            pane = inside(l, b, w, h)
            # 引き違いの 2 枚。右が手前
            middle = l + w / 2
            left = np.minimum(np.minimum(x - l, middle + 0.02 - x), np.minimum(y - b, b + h - y))
            right = np.minimum(np.minimum(x - middle + 0.025, l + w - x), np.minimum(y - b, b + h - y))
            bar = 0.045
            front = fill(right) * (1 - fill(right - bar))
            back = fill(left) * (1 - fill(left - bar)) * (1 - fill(right))
            clear = fill(pane) * (1 - np.clip(front + back, 0, 1))
            depth = hole * -0.085 + fill(inside(l - 0.05, b - 0.05, w + 0.1, h + 0.1)) * (1 - fill(pane)) * 0.055
            depth += front * 0.042 + back * 0.022
            height = height * (1 - hole) + depth
            # ガラス。上は映った空、下は向かいの建物の影。中のカーテンが薄く透ける
            t = np.clip((y - b) / h, 0, 1)
            skyline = b + h * (0.40 + 0.07 * (np.floor((x + rng.uniform(0, 3)) * 2.3) % 3 - 1) + 0.05 * (np.floor((x + rng.uniform(0, 3)) * 5.1) % 2))
            sky = step(y + 0.10 * (x - l) + 0.012 * cloud(size, 43 + side, 80, 2.0), skyline, skyline + 0.05)
            pane_color = mix(flat(size, ink(44, 57, 66)), ink(104, 128, 142), sky * (0.55 + 0.45 * t))
            folds = 0.5 + 0.5 * np.sin(x * 58 + 1.4 * np.sin(x * 7.3 + side * 2 + floor))
            open_to = l + w * [0.34, 0.26, 0.42, 0.30][floor * 2 + side]
            curtain = fill(np.where(floor == 1, open_to - x, np.minimum(x - (l + w - (open_to - l)), 9)))
            pane_color = mix(pane_color, ink(168, 162, 148) * 0.9, curtain * (0.22 + 0.13 * folds) * (1 - 0.35 * sky))
            shine = np.exp(-(((x - l) - 0.62 * (y - b) - rng.uniform(0.1, 0.5)) / 0.11) ** 2) + 0.6 * np.exp(-(((x - l) - 0.62 * (y - b) - rng.uniform(0.75, 1.0)) / 0.06) ** 2)
            pane_color = mix(pane_color, ink(178, 194, 204), np.clip(shine, 0, 1) * 0.20)
            # 窓の上と横の、枠の影
            cast = np.exp(-(b + h - y) / 0.10) * 0.45 + np.exp(-np.abs(x - l) / 0.05) * 0.18
            pane_color *= (1 - cast)[..., None]
            alu = flat(size, ink(128, 132, 134)) * (1 + 0.05 * cloud(size, 46, 200, 1.8))[..., None]
            color = color * (1 - hole[..., None]) + alu * hole[..., None]
            color = color * (1 - clear[..., None]) + pane_color * clear[..., None]
            # 窓台
            sill = inside(l - 0.11, b - 0.135, w + 0.22, 0.075)
            slab = fill(sill)
            color = mix(color, ink(156, 150, 138), slab)
            height = height * (1 - slab) + slab * (0.055 * np.clip(sill / 0.012, 0, 1) ** 0.5)
            glass, frames, sills = np.maximum(glass, clear), np.maximum(frames, hole), np.maximum(sills, slab)
    # 換気口（丸いふた）と、縦の雨どい
    for cx, cy in ((2.62, 2.44), (5.62, 5.44)):
        far = np.hypot(x - cx, y - cy)
        cap = fill(0.085 - far)
        color = mix(color, ink(178, 178, 172), cap)
        height = height * (1 - cap) + cap * 0.06 * np.sqrt(np.clip(1 - (far / 0.09) ** 2, 0, 1))
        slit = fill(0.016 - np.abs(y - cy + 0.045)) * fill(0.055 - np.abs(x - cx))
        color = mix(color, ink(30, 30, 30), slit)
    pipe = np.abs(x - 0.21)
    tube = fill(0.040 - pipe)
    color = mix(color, ink(150, 145, 132), tube)
    height = np.maximum(height, tube * (0.035 + 0.05 * np.sqrt(np.clip(1 - (pipe / 0.042) ** 2, 0, 1))))
    for cy in (0.75, 2.25, 3.75, 5.25):
        hold = fill(np.minimum(0.058 - pipe, 0.018 - np.abs(y - cy)))
        color = mix(color, ink(120, 116, 106), hold)
        height = height + hold * 0.008
    # 細いひび、窓台の両端と帯の下に流れた雨の跡、窓の下のさび
    crack = np.abs(cloud(size, 50, 330, 2.0))
    crack = np.exp(-(crack / 0.012) ** 2) * step(cloud(size, 51, 200, 1.6), 0.7, 1.5) * (1 - frames) * (1 - sills)
    color = mix(color, ink(84, 78, 68), crack * 0.55)
    height = height - crack * 0.002
    solid = (1 - frames) * (1 - tube)
    ledge = np.clip(np.maximum(sills, band * 0.6) - np.roll(np.maximum(sills, band * 0.6), -3, 0), 0, 1)
    ends = 0.35 + 0.65 * step(cloud(size, 52, 70, 1.1, (1, 100)), 0.0, 1.7)
    stain = drip(ledge * ends, 0.42, pixel, 53) * solid * (1 - sills)
    color = mix(color, ink(92, 84, 72), stain * 0.46)
    wash = step(cloud(size, 54, 420, 1.35, (1, 20)), 0.1, 2.4) * solid
    color = mix(color, ink(120, 111, 96), wash * 0.30)
    foot = np.exp(-np.clip(y, 0, 9) / 0.16) * step(cloud(size, 55, 90, 1.2), -1.4, 1.4) * solid
    color = mix(color, ink(84, 78, 66), foot * 0.40)
    across = (np.roll(height, 1, 1) - np.roll(height, -1, 1)) / (2 * pixel)
    shade = lit(height, pixel, 1.0) * (1 + 0.14 * np.tanh(across * 0.7) * (1 - glass))
    save("hb_windows", color * shade[..., None], MEAN["hb_windows"])


def water():
    """海。1 枚は 8 m。向きと長さの違う波を大きい順に重ね、前の波の傾きの分だけ次の波をずらす（波頭がとがる）"""
    size = 512
    u, v = (a * 2 * np.pi for a in grid(size))
    rng = np.random.default_rng(11)
    height, weight, total = np.zeros((size, size), np.float32), 1.0, 0.0
    count = 7.0
    while count < 100:
        turn = rng.uniform(0, 2 * np.pi)
        a, b = round(count * np.cos(turn)), round(count * np.sin(turn))
        phase = a * u + b * v + rng.uniform(0, 2 * np.pi)
        wave = np.exp(np.sin(phase) - 1)
        drag = wave * np.cos(phase) * weight * 0.8 / count
        u, v = u - drag * np.cos(turn), v - drag * np.sin(turn)
        height += wave * weight
        total += weight
        weight *= 0.945
        count *= 1.055
    height /= total
    pixel = 8 / size
    across, down = ((np.roll(height, -1, k) - np.roll(height, 1, k)) / (2 * pixel) for k in (1, 0))
    lean = down / down.std() * 0.75 + across / across.std() * 0.35
    rise = (height - height.mean()) / height.std()
    # 奥へ傾いた面は空を映して明るく、手前へ傾いた面は水の中の色になる
    sky = step(lean + 0.25 * rise, -1.6, 2.6)
    color = mix(mix(flat(size, ink(16, 52, 68)), ink(26, 78, 92), step(rise, -1.8, 2.2)), ink(100, 146, 160), sky * 0.55)
    color = mix(color, ink(196, 216, 222), step(lean + 0.3 * rise, 2.6, 4.2) * 0.4)
    save("hb_water", blur(color, 0.6), MEAN["hb_water"])


ALL = {"hb_brick": brick, "hb_cont": containers, "hb_cdoor": doors, "hb_windows": facade, "hb_water": water}

if __name__ == "__main__":
    for name in sys.argv[1:] or ALL:
        ALL[name]()
