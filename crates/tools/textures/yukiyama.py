#!/usr/bin/env python3
# 雪の温泉のマップの、針葉樹と山の絵。リポジトリ直下で実行する
#   python3 crates/tools/textures/yukiyama.py [名前…]
#   yk_fir.jpg     針葉樹の茂み。雪の載った枝が、屋根のように重なって垂れる。1 枚が 2.4 m
#   yk_ridge.jpg   まわりの山。雪の斜面と、遠くの針葉樹の林。1 枚が 32×16 m で、絵の下の端が高さ 0 m
import math
import os
import sys

import numpy as np
from PIL import Image
from scipy import ndimage

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from brush import lit, mix, noise, save, soft, step
from twigs import FINE, SIDE, fir


# 絵を縮めて、色（光の量に比例する数）に濃さを掛けたものと、濃さにする
def small(spray, side):
    light = (np.clip(spray.color, 0, 255) / 255) ** 2.2 * spray.cover[..., None]
    full = np.concatenate([light, spray.cover[..., None]], 2)
    return ndimage.zoom(ndimage.gaussian_filter(full, (spray.size / side * 0.42,) * 2 + (0,)), (side / spray.size,) * 2 + (1,), order=1)


# 端がつながるように、picture の (x, y) に真ん中を置いて重ねる。先に、影を落とす
def lay(picture, stamp, x, y, light, shadow=0.55, drop=(5, 13)):
    tall, wide = stamp.shape[:2]
    rows = lambda shift: (np.arange(tall) + int(y) - tall // 2 + shift) % picture.shape[0]
    columns = lambda shift: (np.arange(wide) + int(x) - wide // 2 + shift) % picture.shape[1]
    at = np.ix_(rows(drop[1]), columns(drop[0]))
    picture[at] *= (1 - shadow * ndimage.gaussian_filter(stamp[..., 3], 5))[..., None]
    at = np.ix_(rows(0), columns(0))
    picture[at] = picture[at] * (1 - stamp[..., 3:]) + stamp[..., :3] * light


def yk_fir():
    size, meters = 1024, 2.4
    rng = np.random.default_rng(31)
    tones = ((50, 76, 58), (92, 116, 80), (58, 88, 82))
    long = int(0.66 / meters * size)
    stamps = []
    for i in range(10):
        base = small(fir(600 + i, tones, (0.0, 0.35, 0.55, 0.75, 1.0)[i % 5]), long)[::-1]        # 先を下へ
        for turn in rng.uniform(-34, 34, 3):
            stamps.append(np.clip(ndimage.rotate(base, turn, (0, 1), reshape=True, order=1), 0, None))
    picture = np.zeros((size, size, 3)) + (np.array((16, 27, 27)) / 255) ** 2.2
    # 下の枝から順に、上の枝をかぶせる。枝の奥は暗い
    rows, columns = 13, 7
    for layer, light in ((0, 0.34), (1, 1.0)):
        for row in range(rows if layer else 7):
            count = columns if layer else 6
            for k in range(count):
                x = (k + 0.5 * (row % 2) + rng.uniform(-0.28, 0.28)) / count * size
                y = size - (row + rng.uniform(-0.3, 0.3)) / (rows if layer else 7) * size
                stamp = stamps[rng.integers(len(stamps))]
                # 枝の付け根は、上の枝の影の中
                fade = np.linspace(0.34, 1.06, stamp.shape[0])[:, None, None]
                shaded = np.concatenate([stamp[..., :3] * fade, stamp[..., 3:]], 2)
                lay(picture, shaded, x, y, light * rng.uniform(0.78, 1.08))
    save(np.clip(picture, 0, 1) ** (1 / 2.2) * 255, "yk_fir")


# 遠くの針葉樹 1 本。side は高さ（画素）。色と濃さ
def pine(rng, tall, haze, white):
    wide = max(3, int(tall * rng.uniform(0.40, 0.52)) | 1)
    ys, xs = np.mgrid[0:tall * 4, 0:wide * 4]
    x, y = (xs + 0.5) / (wide * 2) - 1, (ys + 0.5) / (tall * 4)                         # y は先が 0
    saw = (y * 5.5 + rng.random()) % 1
    edge = y ** 0.85 * (0.62 + 0.38 * saw) + 0.02
    cover = np.clip((edge - np.abs(x)) * wide, 0, 1)
    snow = np.clip(1.5 - 3.4 * saw + rng.normal(0, 0.12), 0, 1) * white
    tone = mix(np.array((24, 40, 48), float), np.array((52, 74, 74), float), 0.35 + 0.35 * x + 0.3 * saw)
    color = mix(tone, np.array((206, 218, 234), float), snow)
    color = mix(color, np.array((112, 140, 172), float), haze)
    block = lambda v: v.reshape(tall, 4, wide, 4, -1).mean((1, 3))
    solid = block(cover[..., None])
    return np.concatenate([block(color * cover[..., None]), solid], 2)


def yk_ridge():
    (wide, tall), (width, height) = (2048, 1024), (32.0, 16.0)
    unit = wide / width
    ys, xs = np.mgrid[0:tall, 0:wide]
    x, up = (xs + 0.5) / unit, height - (ys + 0.5) / unit
    rng = np.random.default_rng(77)
    # 山ひだ。上から下へ、裾を広げながら下りる尾根と谷
    fold = sum(a * np.abs(noise((tall, wide), size, seed)) for a, size, seed in ((1.0, (300, 900), 1), (0.55, (150, 420), 2), (0.28, (70, 170), 3)))
    fold = fold.max() - fold                                                            # 尾根はとがり、谷は丸い
    rough = noise((tall, wide), 34, 4) * 0.09 + noise((tall, wide), 12, 5) * 0.035
    light = np.clip(0.5 + 1.35 * (np.roll(fold + rough * 0.6, -6, 1) - np.roll(fold + rough * 0.6, 6, 1)) * 2.6, 0, 1)
    light = 0.75 * light + 0.25 * soft(light, 10)
    snow = mix(np.array((104, 132, 172), float), np.array((206, 218, 234), float), light)
    haze = 0.30 + 0.30 * step(3.0, 13.0, up)
    picture = mix(snow, np.array((132, 160, 194), float), haze)
    # 林。谷筋（雪崩の道）と高い所はまばら。上（遠く）の木から順に重ねる
    valley = step(0.25, 0.75, soft(fold, 5) / fold.max())
    dense = np.clip(1.22 - 0.105 * (up - 3.0) + 0.42 * noise((tall, wide), 120, 6) + 0.16 * noise((tall, wide), 40, 7), 0, 1) * (0.25 + 0.75 * valley)
    y = 0
    count = 0
    while y < tall:
        here = height - y / unit
        size = 0.30 - 0.014 * (here - 3.0)                                               # 木の高さ（m）。下の木ほど手前にある
        pixels = max(6, int(size * unit))
        stamps = [pine(rng, max(6, int(pixels * rng.uniform(0.75, 1.2))), min(0.72, 0.20 + 0.036 * (here - 3.0) + rng.uniform(-0.04, 0.04)), rng.uniform(0.35, 1.0)) for _ in range(28)]
        gap = pixels * 0.40
        for at in np.arange(rng.uniform(0, gap), wide, gap):
            at = int(at + rng.uniform(-0.4, 0.4) * gap) % wide
            if rng.random() > dense[y, at]:
                continue
            stamp = stamps[rng.integers(len(stamps))]
            h, w = stamp.shape[:2]
            foot = y + int(rng.uniform(-0.3, 0.3) * pixels)
            rows, columns = np.arange(foot - h, foot), (np.arange(w) + at - w // 2) % wide
            keep = (rows >= 0) & (rows < tall)
            if not keep.any():
                continue
            spot = np.ix_(rows[keep], columns)
            shade = 0.80 + 0.36 * light[min(tall - 1, max(0, foot)), at]
            picture[spot] = picture[spot] * (1 - stamp[keep][..., 3:]) + stamp[keep][..., :3] * shade
            count += 1
        y += max(2, int(pixels * 0.30))
    print("木", count)
    save(picture, "yk_ridge")


if __name__ == "__main__":
    pictures = {name: work for name, work in globals().items() if name.startswith("yk_")}
    for name in sys.argv[1:] or pictures:
        pictures[name]()
