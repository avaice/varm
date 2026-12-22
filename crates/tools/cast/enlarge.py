# 元の形.kpc に入っている模様と表情の絵を、絵柄を変えずに 4 倍の細かさにする。detail.py が使う
#   pip install numpy pillow scipy realcugan-ncnn-py waifu2x-ncnn-py
# 目や口を描き直すと別人に見えるので、描き足しはしない。絵の線を細かくする道具の結果を、縮めたときに元の絵と同じ色になるように直して使う
import io
import struct

import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage

FINER = 4


def read(path):
    # 絵の一覧と、一番細かい段階の部位ごとの（頂点、三角形、絵の番号）
    data = open(path, 'rb').read()
    count, at, sheets, parts = struct.unpack_from('<I', data, 4)[0], 8, [], []
    for _ in range(count):
        size = struct.unpack_from('<I', data, at)[0]
        sheets.append(np.asarray(Image.open(io.BytesIO(data[at + 4:at + 4 + size])).convert('RGB')).astype(np.float32))
        at += 4 + size
    for _ in range({b'KPC1': 12, b'KPC2': 13}[data[:4]]):
        corners, triangles, sheet = struct.unpack_from('<III', data, at)
        at += 12
        shape = np.frombuffer(data, '<f4', corners * 9, at).reshape(-1, 9)
        faces = np.frombuffer(data, '<u2', triangles * 3, at + corners * 36).reshape(-1, 3)
        parts.append((shape, faces, sheet))
        at += corners * 36 + triangles * 6
    return sheets, parts


def expressions(sheets, parts):
    # 表情ごとの絵。絵が分かれている物と、3 列 2 段の 1 枚にまとまっている物がある
    for i, (_, _, index) in enumerate(parts[6:12]):
        sheet = sheets[index]
        tile = sheet.shape[0] if sheet.shape[0] == sheet.shape[1] else sheet.shape[0] // 2
        yield sheet if sheet.shape[1] == tile else sheet[i // 3 * tile:][:tile, i % 3 * tile:][:, :tile]


def pad(sheet, parts):
    # 切れ端の外の塗り残しと、そこから縁の画素ににじんだ色を除いて、内側の色を外へ広げる
    size, fine = len(sheet), 4
    image = Image.new('L', (size * fine, size * fine))
    draw = ImageDraw.Draw(image)
    for shape, faces, _ in (part for part in parts if part[2] == 0):
        at = shape[:, 6:8] * size * fine - 0.5
        for face in faces:
            draw.polygon([tuple(at[i]) for i in face], fill=255)
    cover = (np.asarray(image) > 0).reshape(size, fine, size, fine).mean((1, 3)) > 0.5
    around = np.ones((3, 3))
    safe = ndimage.binary_erosion(cover, around)
    # 細くて内側のない切れ端は、そのまま使う
    island, _ = ndimage.label(cover, around)
    thin = np.ones(island.max() + 1, bool)
    thin[np.unique(island[safe])] = False
    safe |= cover & (thin[island] | (ndimage.distance_transform_edt(~safe) > 2.5))
    # 1 色だけの面（すね、腿、服の無地の所）は、絵の 1 点の色を使う。その点の色も残す
    for shape, faces, _ in (part for part in parts if part[2] == 0):
        spots = shape[:, 6:8][faces]
        dots = (spots[np.ptp(spots, axis=1).max(1) < 0.5 / size].mean(1) * size).astype(int)
        safe[dots[:, 1].clip(0, size - 1), dots[:, 0].clip(0, size - 1)] = True
    near = ndimage.distance_transform_edt(~safe, return_distances=False, return_indices=True)
    return sheet[tuple(near)]


def squeezed(parts, size):
    # 絵が一方向に押し縮められていて、細かさが足りない所（0〜1）。となりの切れ端の色が混ざりやすく、細かくすると元にない模様が出る
    image = Image.new('L', (size, size))
    draw = ImageDraw.Draw(image)
    for shape, faces, _ in (part for part in parts if part[2] == 0):
        place, at = shape[:, :3][faces].astype(float), shape[:, 6:8][faces].astype(float) * 1024
        side, other = place[:, 1] - place[:, 0], place[:, 2] - place[:, 0]
        width = np.maximum(np.linalg.norm(side, axis=1), 1e-9)
        along = (other * side).sum(1) / width
        height = np.maximum(np.linalg.norm(other - side * (along / width)[:, None], axis=1), 1e-9)
        x = (at[:, 1] - at[:, 0]) / width[:, None]
        y = (at[:, 2] - at[:, 0] - x * along[:, None]) / height[:, None]
        # 面の上の 1m が、細かさの一番低い向きで何画素か。lods.rs の crisp と同じ
        least = np.linalg.svd(np.stack([x, y], 2), compute_uv=False)[:, 1]
        for face, few in zip(at * size / 1024 - 0.5, ((180 - least) / 90).clip(0, 1)):
            draw.polygon([tuple(p) for p in face], fill=int(few * 255), outline=int(few * 255))
    return ndimage.gaussian_filter(ndimage.maximum_filter(np.asarray(image) / 255.0, 5), 2)[:, :, None]


def shrink(image, times):
    h, w, _ = image.shape
    return image.reshape(h // times, times, w // times, times, 3).mean((1, 3))


def soft(image, reach):
    return ndimage.gaussian_filter(image, (reach, reach, 0))


def settle(new, old):
    # 縮めたときに、元の絵と同じになるように直す。色味は、JPEG のむらを拾わないように、広くならして合わせる
    for _ in range(4):
        off = old - shrink(new, FINER)
        grey = off.mean(-1, keepdims=True)
        off = soft(grey, 0.8) + soft(off - grey, 2.5)
        new = np.clip(new + ndimage.zoom(off, (FINER, FINER, 1), order=1, mode='nearest', grid_mode=True), 0, 255)
    return new


def enlarge(cast, out):
    from realcugan_ncnn_py import Realcugan
    from waifu2x_ncnn_py import Waifu2x
    crisp, calm = Realcugan(scale=4, noise=-1, tilesize=256), Waifu2x(scale=2, noise=0)

    def through(tool, image):
        return np.asarray(tool.process_pil(Image.fromarray((image + 0.5).clip(0, 255).astype('u1')))).astype(np.float32)

    sheets, parts = read(cast)
    # 表情。くっきりする方だけだと、ひとみの中に元にない模様が出るので、おだやかな方と半分ずつ混ぜる
    tiles = []
    for old in expressions(sheets, parts):
        new = settle((through(crisp, old) + through(calm, through(calm, old))) / 2, old)
        # ひとみの光の真ん中が、少し暗く抜けるのを埋める
        whole = ndimage.grey_closing(new.min(-1), 9)
        new = np.where((whole > 225)[:, :, None], np.maximum(new, whole[:, :, None]), new)
        tiles.append(shrink(new, 2))
    faces = np.concatenate([np.concatenate(tiles[i:i + 3], 1) for i in (0, 3)])
    Image.fromarray((faces + 0.5).clip(0, 255).astype('u1')).save(out + 'faces.jpg', quality=95, subsampling=0)
    # 体の模様
    old = pad(sheets[0], parts)
    fine = settle(through(crisp, old), old)
    few = squeezed(parts, len(fine))
    fine += (ndimage.zoom(old, (FINER, FINER, 1), order=1, mode='nearest', grid_mode=True) - fine) * few
    (fine + 0.5).clip(0, 255).astype('u1').tofile(out + 'fine')
    open(out + 'fine.size', 'w').write(f'{fine.shape[1]} {fine.shape[0]}')
