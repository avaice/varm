#!/usr/bin/env python3
# 庭と街路の木の絵。リポジトリ直下で実行する
#   python3 crates/tools/textures/niwa.py [名前…]
#   ru_maple.jpg  色づいた、もみじの茂み（廃墟のマップ）。1 枚が 2 m
#   ru_bark.jpg   もみじの幹。苔と地衣の付いた、灰色の樹皮（廃墟のマップ）。1 枚が 1 m
#   hl_bark.jpg   街路樹の幹。縦に割れた、厚い樹皮（丘のマップ）。1 枚が 1 m
import math
import os
import sys

import numpy as np
from scipy import ndimage, spatial

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from brush import lit, mix, noise, save, soft, step
from twigs import AUTUMN, maple
from yukiyama import lay, small


def ru_maple():
    size, meters = 1024, 2.0
    rng = np.random.default_rng(57)
    stamps = []
    for i in range(8):
        base = small(maple(900 + i, *AUTUMN[(0, 1, 2, 3, 0, 2, 1, 0)[i]]), int(0.5 / meters * size))
        stamps += [np.clip(ndimage.rotate(base, turn, (0, 1), reshape=True, order=1), 0, None) for turn in rng.uniform(0, 360, 4)]
    picture = np.zeros((size, size, 3)) + (np.array((30, 15, 14)) / 255) ** 2.2
    count = 150
    for i in range(count):
        depth = i / count                                                        # 0 が奥、1 が手前
        x, y = (i * 0.754877666 % 1 + rng.uniform(-0.03, 0.03)) * size, (i * 0.569840291 % 1 + rng.uniform(-0.03, 0.03)) * size
        lay(picture, stamps[rng.integers(len(stamps))], x, y, (0.26 + 0.70 * depth ** 1.3) * rng.uniform(0.8, 1.1))
    # この上に枝先が並ぶので、その奥に見える分だけ暗くする
    picture = np.clip(picture, 0, 1) ** (1 / 2.2) * 255
    save(picture * 0.74, "ru_maple")


# 縦に割れた樹皮。wide は割れ目の間の幅（画素）、long はその何倍の長さか、deep は割れ目の深さ。返すのは、高さと、割れ目の濃さ
def split(size, wide, long, deep, seed):
    shape = (size, size)
    ys, xs = np.mgrid[0:size, 0:size]
    x = xs + noise(shape, (90, 200), seed) * wide * 0.7 + noise(shape, (14, 40), seed + 1) * wide * 0.16 + noise(shape, 5, seed + 2) * wide * 0.05
    y = ys + noise(shape, (60, 60), seed + 3) * wide * 0.8
    height, crack = np.zeros(shape), np.zeros(shape)
    for level, (scale, part) in enumerate(((1.0, 1.0), (0.5, 0.45))):
        rng = np.random.default_rng(seed + 10 + level)
        columns, rows = round(size / wide / scale), max(3, round(size / wide / scale / long))
        # となりの列とは、縦に半分ずらす
        points = np.array([((i + rng.uniform(0.14, 0.86)) / columns, (j + 0.5 * (i % 2) + rng.uniform(0.05, 0.95)) / rows % 1) for i in range(columns) for j in range(rows)]) * size
        tiled = np.concatenate([points + (a * size, b * size) for a in (-1, 0, 1) for b in (-1, 0, 1)]) * (1, 1 / long)
        far, _ = spatial.cKDTree(tiled).query(np.stack([x % size, y % size / long], -1), k=2)
        gap = (far[..., 1] - far[..., 0]) / (wide * scale)                             # 割れ目からの離れ具合
        open_ = step(0.30, 0.02, gap) * part
        crack = np.maximum(crack, open_)
        height += part * deep * (np.minimum(gap, 0.62) - 0.62) * 1.1
    grain = noise(shape, (2.0, 30), seed + 5) * 0.8 + noise(shape, (3, 7), seed + 6) * 0.7 + noise(shape, 12, seed + 7) * 1.0
    return height + grain * 0.42 * (1 - 0.5 * crack), crack


def hl_bark():
    size = 1024
    height, crack = split(size, 62, 4.6, 15.0, 11)
    tone = mix(np.array((122, 108, 92), float), np.array((150, 138, 120), float), step(-1, 1.4, noise((size, size), (40, 120), 21)))
    tone = mix(tone, np.array((96, 80, 64), float), 0.5 * step(0.2, 1.6, noise((size, size), 60, 22)))
    picture = tone * (lit(height, 0.85, 8) * (1 - 0.62 * crack))[..., None]
    lichen = step(1.25, 1.7, noise((size, size), 42, 23) + 0.45 * noise((size, size), 7, 24)) * (1 - crack)
    picture = mix(picture, np.array((158, 164, 142), float) * lit(height, 0.5)[..., None], 0.55 * lichen)
    save(picture, "hl_bark", (512, 512))


def ru_bark():
    size = 1024
    height, crack = split(size, 40, 7.0, 6.0, 31)
    shape = (size, size)
    tone = mix(np.array((112, 108, 102), float), np.array((146, 140, 130), float), step(-1.2, 1.2, noise(shape, (70, 150), 41)))
    tone = tone * (1 + 0.05 * noise(shape, (9, 60), 42))[..., None]
    picture = tone * (lit(height, 0.8, 8) * (1 - 0.45 * crack))[..., None]
    # 白っぽい地衣の、丸い斑。ふちが濃い
    patch = noise(shape, 48, 43) + 0.35 * noise(shape, 9, 44)
    picture = mix(picture, np.array((176, 182, 168), float) * lit(height, 0.6)[..., None], 0.7 * step(0.95, 1.25, patch) * (1 - 0.6 * crack))
    # 割れ目と、湿った側に付いた苔
    wet = noise(shape, (120, 200), 45) + 0.5 * noise(shape, 26, 46) + 0.35 * noise(shape, 5, 47) + 0.7 * crack
    moss = step(0.55, 1.25, wet)
    fluff = height + moss * (2.2 + 1.3 * noise(shape, 3.2, 48))
    green = mix(np.array((52, 66, 34), float), np.array((104, 118, 58), float), step(-1.3, 1.5, noise(shape, 5, 49) + 0.5 * noise(shape, 30, 50)))
    picture = mix(picture, green * lit(fluff, 0.75, 7)[..., None], moss * 0.92)
    save(picture, "ru_bark", (512, 512))


if __name__ == "__main__":
    pictures = {"ru_maple": ru_maple, "ru_bark": ru_bark, "hl_bark": hl_bark}
    for name in sys.argv[1:] or pictures:
        pictures[name]()
