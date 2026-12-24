#!/usr/bin/env python3
# Blender で作った人物（元の形.kpc）の模様と表情の絵を細かくし、GLB の細かい模様と凹凸を足して、cast/<名前>.kpc を作る。Blender は使わない
#   python3 detail.py <名前> <GLB> <元の形.kpc> [作業フォルダ]
# 途中でできる物は、作業フォルダ（何も書かなければ build/cast/<名前>）に残る。GLB を開いた物があれば、それを使う
import io
import json
import os
import struct
import subprocess
import sys

import numpy as np
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__)) + '/'
sys.path.insert(0, HERE)
import enlarge
import varm_cast

Image.MAX_IMAGE_PIXELS = None


def flood(seed, allowed, edges):
    # varm_cast.flood と同じ答えを、数百万の頂点でも速く出す。つながった頂点へ、小さい番号を伝えていく
    edges = edges[allowed[edges[:, 0]] & allowed[edges[:, 1]]]
    label = np.arange(len(seed))
    while True:
        low = np.minimum(label[edges[:, 0]], label[edges[:, 1]])
        new = label.copy()
        np.minimum.at(new, edges[:, 0], low)
        np.minimum.at(new, edges[:, 1], low)
        new = new[new]
        new = new[new]
        if (new == label).all():
            break
        label = new
    good = np.zeros(len(seed), bool)
    good[label[seed & allowed]] = True
    return allowed & good[label]


def unpack(glb, out):
    # GLB の形と色の絵を、そのまま読める並びで書く
    data = open(glb, 'rb').read()
    at, chunks = 12, {}
    while at < len(data):
        size, kind = struct.unpack_from('<I4s', data, at)
        chunks[kind] = at + 8, size
        at += 8 + size
    start, size = chunks[b'JSON']
    info, start = json.loads(data[start:start + size]), chunks[b'BIN\0'][0]
    shape = info['meshes'][0]['primitives'][0]

    def view(index):
        v = info['bufferViews'][index]
        return data[start + v.get('byteOffset', 0):][:v['byteLength']]

    def values(index, width):
        a = info['accessors'][index]
        kind = {5126: '<f4', 5125: '<u4', 5123: '<u2'}[a['componentType']]
        return np.frombuffer(view(a['bufferView']), kind, a['count'] * width, a.get('byteOffset', 0)).reshape(-1, width)

    values(shape['attributes']['POSITION'], 3).astype('<f4').tofile(out + 'place')
    values(shape['attributes']['TEXCOORD_0'], 2).astype('<f4').tofile(out + 'uv')
    values(shape['indices'], 1).astype('<u4').tofile(out + 'face')
    material = info['materials'][shape.get('material', 0)]['pbrMetallicRoughness']['baseColorTexture']['index']
    color = Image.open(io.BytesIO(view(info['images'][info['textures'][material]['source']]['bufferView']))).convert('RGB')
    np.asarray(color).tofile(out + 'color')
    open(out + 'color.size', 'w').write(f'{color.width} {color.height}')


def pose(C, out):
    # 大きさを合わせ、腕を構えの形に曲げる（varm_cast.py の load と reshape と同じ計算）。VARM の座標で書く
    place = np.fromfile(out + 'place', '<f4').reshape(-1, 3).astype(float)
    uv = np.fromfile(out + 'uv', '<f4').reshape(-1, 2)
    faces = np.fromfile(out + 'face', '<u4').reshape(-1, 3)
    w, h = map(int, open(out + 'color.size').read().split())
    small = Image.fromarray(np.fromfile(out + 'color', 'u1').reshape(h, w, 3)).resize((2048, 2048), Image.BOX)
    x, y = np.clip((uv * 2048).astype(int), 0, 2047).T
    colors = np.asarray(small)[y, x].astype(np.float32) / 255
    # 模様の継ぎ目で分かれた頂点をつなぐ
    key = np.round(place * 1e6).astype(np.int64) + 2 ** 20
    _, first, weld = np.unique(key @ np.array([2 ** 42, 2 ** 21, 1]), return_index=True, return_inverse=True)
    weld = weld.reshape(-1)
    co = np.stack([place[first, 0], -place[first, 2], place[first, 1]], 1) * C.SCALE
    colors, joined = colors[first], weld[faces]
    edges = np.sort(np.concatenate([joined[:, [0, 1]], joined[:, [1, 2]], joined[:, [2, 0]]]), 1).astype(np.int64)
    edges = np.unique(edges @ np.array([2 ** 32, 1]))
    edges = np.stack([edges >> 32, edges & 0xffffffff], 1)
    moved, _ = varm_cast.pose(co, colors, edges)

    def lengths(p):
        p = p[joined]
        return np.stack([np.linalg.norm(p[:, i] - p[:, (i + 1) % 3], axis=1) for i in range(3)], 1)

    before, after = lengths(co), lengths(moved)
    gone = np.zeros(len(co), bool)
    if C.extra:
        gone |= C.extra(moved, colors, edges)
    if C.bake_hide:
        gone |= C.bake_hide(moved, colors)
    drop = ((after / np.maximum(before, 1e-7)).max(1) > 2.5) & (after.max(1) > 0.003) | gone[joined].any(1)
    varm_cast.varm(moved)[weld].astype('<f4').tofile(out + 'posed')
    (np.linalg.norm(moved - co, axis=1) > 0.002)[weld].astype('u1').tofile(out + 'arms')
    faces[~drop][:, [0, 2, 1]].astype('<u4').tofile(out + 'kept')  # 左右を裏返したので、回る向きも逆にする


def mend(C, out):
    # 腕の跡の埋め方（C.MEND）を、src/bin/models/roll.rs が読む並びで書く。1 行目が筒の軸の z（m）で、
    # あとは 1 行に 1 つ、種類、値、高さのずれ、境目の幅、囲む点の（角度、高さ）
    lines = [f'{C.MEND["axis"]}']

    def add(kind, area, *numbers):
        points = area if isinstance(area, list) else [(area[a], area[b]) for a, b in ((0, 2), (1, 2), (1, 3), (0, 3))]
        lines.append(' '.join(map(str, [kind, *numbers, *(v for point in points for v in point)])))

    for kind in ('close', 'body', 'hair', 'find', 'fill', 'show', 'avoid'):
        for area in C.MEND.get(kind, ()):
            add(kind, area, 0, 0, 0)
    for puff, area in C.MEND.get('notch', ()):
        add('notch', area, puff, 0, 0)
    for kind, value, rise, seam, area in C.MEND.get('copy', ()):
        add(kind, area, value, rise, seam)
    open(out + 'mend', 'w').write('\n'.join(lines) + '\n')


def main(name, glb, cast, out=None):
    varm_cast.flood = flood
    C = varm_cast.use(name)
    out = (out or varm_cast.REPO + 'build/cast/' + name).rstrip('/') + '/'
    os.makedirs(out, exist_ok=True)
    if not os.path.exists(out + 'color.size'):
        unpack(glb, out)
    if not all(os.path.exists(out + made) for made in ('kept', 'arms')):
        pose(C, out)
    if C.MEND:
        mend(C, out)
    enlarge.enlarge(cast, out, C.LASH_ENDS)
    subprocess.run([HERE + '../target/release/lods', cast, out, HERE + name + '.kpc'], check=True)


if __name__ == '__main__':
    main(*sys.argv[1:])
