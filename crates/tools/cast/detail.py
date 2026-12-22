#!/usr/bin/env python3
# Blender で作った一番細かい形（元の形.kpc）に、GLB の細かい模様と凹凸を写し、表情を描いて、cast/<名前>.kpc を作る。Blender は使わない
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
import face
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
    # 顔のまわりの細い房を塗り直すための、髪と肌の色
    head = co[:, 2] > 1.56
    skin = varm_cast.skin_default(colors) & head & (co[:, 1] < -0.05) & (np.abs(co[:, 0]) < 0.05)
    tones = [np.median(colors[group], 0) * 255 for group in (C.hair(colors) & head, skin)]
    open(out + 'hair', 'w').write(' '.join(f'{v:.1f}' for v in np.concatenate(tones)))
    varm_cast.varm(moved)[weld].astype('<f4').tofile(out + 'posed')
    faces[~drop][:, [0, 2, 1]].astype('<u4').tofile(out + 'kept')  # 左右を裏返したので、回る向きも逆にする


def fill(values, known):
    # known でない所を、まわりの値でなめらかに埋める
    out = varm_cast.spread(values.copy(), known)
    for r in (48, 24, 12, 6, 3, 1):
        for _ in range(4):
            for axis in (0, 1):
                pad = [(0, 0)] * 3
                pad[axis] = (r + 1, r)
                total = np.cumsum(np.pad(out, pad, 'edge'), axis)
                n = out.shape[axis]
                out = (np.take(total, np.arange(2 * r + 1, 2 * r + 1 + n), axis) - np.take(total, np.arange(n), axis)) / (2 * r + 1)
            out[known] = values[known]
    return out


def plain(C, out):
    # 目と口を消した顔。前髪は残す
    size = face.SIZE
    rgb = np.fromfile(out + 'rest', 'u1').reshape(size, size, 3) / 255
    front = np.fromfile(out + 'rest.front', '<f4').reshape(size, size)
    y, x = np.mgrid[0:size, 0:size] + 0.5
    # 顔の丸みを式で表し、それより手前にある、肌の色でない所を髪とみなす
    u, v = x / size * 2 - 1, y / size * 2 - 1
    terms = np.stack([u ** a * v ** b for a in range(5) for b in range(5 - a)], -1)
    use = front != 0
    for _ in range(8):
        fit = np.linalg.lstsq(terms[use][::7], front[use][::7], rcond=None)[0]
        over = front - terms @ fit
        use = (front != 0) & (over < 0.003)
    skin = C.face_skin(rgb.reshape(-1, 3)).reshape(size, size)
    hair = (front != 0) & (over > 0.004) & ~skin & C.FACE_HAIR
    k = C.EYE[0] / 80
    eyes, brows = np.zeros((size, size), bool), np.zeros((size, size), bool)
    for cx, cy in C.EYES:
        eyes |= varm_cast.ellipse((cx, cy - 4 * k), (100 * k, 72 * k))
        brows |= varm_cast.ellipse((cx, cy - 70 * k), (98 * k, 62 * k))
        # まつ毛の残り
        hair &= ~(varm_cast.ellipse((cx, cy - 20 * k), (140 * k, 100 * k)) & (rgb.max(-1) < 0.31))
    hair &= ~eyes
    spots = (front != 0) & ~skin & (np.abs(x - size / 2) < 150 * k)  # 肌に残った、髪や線の汚れ
    drawn = (eyes | brows | spots | varm_cast.ellipse(C.MOUTH, (62 * k, 30 * k))) & ~hair
    # 凹凸の陰も、目のくぼみの分は消して、まわりからつなぐ
    shade = np.fromfile(out + 'rest.shade', 'u1').reshape(size, size, 3) / 128
    known = (front != 0) & ~drawn
    drawn = drawn[:, :, None]
    return np.where(drawn, fill(rgb, known & skin), rgb), np.where(drawn, fill(shade, known & ~hair), shade)


def faces(C, out):
    base, shade = plain(C, out)
    tile = face.SIZE // 2
    sheet = np.zeros((tile * 2, tile * 3, 3))
    for i, picture in enumerate(face.draw(C, base * np.cbrt(np.clip(shade, 0.35, 1.2)))):
        sheet[i // 3 * tile:][:tile, i % 3 * tile:][:, :tile] = picture.reshape(tile, 2, tile, 2, 3).mean((1, 3))
    Image.fromarray((sheet * 255 + 0.5).astype('u1')).save(out + 'faces.jpg', quality=93, subsampling=0)


def main(name, glb, cast, out=None):
    varm_cast.flood = flood
    C = varm_cast.use(name)
    out = (out or varm_cast.REPO + 'build/cast/' + name).rstrip('/') + '/'
    os.makedirs(out, exist_ok=True)
    if not os.path.exists(out + 'color.size'):
        unpack(glb, out)
    if not os.path.exists(out + 'kept'):
        pose(C, out)
    tool = HERE + '../target/release/lods'
    subprocess.run([tool, 'rest', cast, out], check=True)
    faces(C, out)
    subprocess.run([tool, 'build', cast, out, HERE + name + '.kpc'], check=True)


if __name__ == '__main__':
    main(*sys.argv[1:])
