# 元の形.kpc に入っている模様と表情の絵を、絵柄を変えずに 4 倍の細かさにする。detail.py が使う
#   pip install numpy pillow scipy realcugan-ncnn-py waifu2x-ncnn-py
# 目や口を描き直すと別人に見えるので、描き足しはしない。絵の線を細かくする道具の結果を、縮めたときに元の絵と同じ色になるように直して使う
import io
import struct

import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components

FINER = 4
RIM = 16  # 表情の絵の 1 辺 256 画素の外へ、広げる幅。lods.rs の WIDER と合わせる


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


def turned(shape, faces):
    a, b, c = shape[:, :3][faces].astype(float).transpose(1, 0, 2)
    return np.cross(b - a, c - a)


def ends(parts, fine, boxes):
    # 開いた目のまつ毛の端が、表情の絵の範囲の外に出ている人物がいる。頭の模様に残っているので、目を閉じても見えてしまう。
    # その端のある頭の面の番号と、正面から見た模様を、広げた絵の上の（場所、色）で返す。boxes は、端のある所（絵の左上からの割合）
    (shape, faces, _), (mask, _, _) = parts[1], parts[6]
    faces, tile = faces.astype(int), 256
    side = tile + RIM * 2
    # 正面から見た位置 → 絵の上の割合
    slopes = []
    for k, count in ((0, 3), (1, 2)):
        value = mask[:, 6 + k] * count
        free = (value > 0.02) & (value < 0.98)
        slopes.append(np.polyfit(mask[free, k], value[free], 1))
    at = np.stack([np.polyval(line, shape[:, k]) for k, line in enumerate(slopes)], 1) * tile + RIM - 0.5
    # 表情の面に写された頭の面は、もう絵が貼ってある
    twin = np.linalg.norm(shape[:, None, :3] - mask[None, :, :3], axis=2).min(1) < 0.0022
    front = turned(shape, faces)[:, 2] > 0
    near, owner, color = np.full((side, side), -1e9), np.full((side, side), -1), np.zeros((side, side, 3), np.float32)
    grid = np.stack(np.meshgrid(np.arange(side), np.arange(side)), -1).astype(float)
    for i in np.where(front)[0]:
        a, b, c = at[faces[i]]
        low, high = np.floor(np.min((a, b, c), 0)).astype(int).clip(0, side), (np.ceil(np.max((a, b, c), 0)).astype(int) + 1).clip(0, side)
        area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])
        if (low >= high).any() or abs(area) < 1e-9:
            continue
        spot = (slice(low[1], high[1]), slice(low[0], high[0]))
        p = grid[spot]
        v = ((p[..., 0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (p[..., 1] - a[1])) / area
        w = ((b[0] - a[0]) * (p[..., 1] - a[1]) - (p[..., 0] - a[0]) * (b[1] - a[1])) / area
        part = np.stack([1 - v - w, v, w], -1)
        far = part @ shape[faces[i], 2]
        # 縁の画素に隙間ができないように、少し外まで塗る
        hit = (part > -0.1).all(-1) & (far > near[spot])
        uv = (part @ shape[faces[i], 6:8] * fine.shape[0]).astype(int).clip(0, fine.shape[0] - 1)
        near[spot][hit], owner[spot][hit], color[spot][hit] = far[hit], i, fine[uv[hit][:, 1], uv[hit][:, 0]]
    inside = np.zeros((side, side), bool)
    for left, top, right, bottom in boxes:
        x0, y0, x1, y1 = (np.array([left, top, right, bottom]) * tile + RIM).round().astype(int).clip(0, side)
        inside[y0:y1, x0:x1] = True
    # 表情の面と辺でつながり、まつ毛の暗い色のある面だけを選ぶ
    more = np.array([i for i in np.unique(owner[inside & (owner >= 0)]) if twin[faces[i]].sum() == 2 and color[owner == i].mean(-1).min() < 110], int)
    return more, np.isin(owner, more), color


def widen(tile, place, color=None):
    # 絵のまわりを、縁の色で広げる。place の所だけは、開いた目では頭の模様（color）を写し、ほかの表情では、縁に掛かった線が外へ伸びないように、線を除いた色で埋める
    around = ((RIM, RIM), (RIM, RIM), (0, 0))
    wide = np.pad(tile, around, mode='edge')
    if color is None:
        calm = tile.copy()
        for line in (calm[0], calm[-1], calm[:, 0], calm[:, -1]):
            line[:] = ndimage.gaussian_filter1d(ndimage.grey_closing(line, (41, 1)), 4, axis=0)
        far = np.pad(np.zeros(tile.shape[:2]), RIM, mode='linear_ramp', end_values=RIM)
        color = wide + (np.pad(calm, around, mode='edge') - wide) * (far / 5).clip(0, 1)[:, :, None]
    return np.where(ndimage.binary_dilation(place, iterations=2)[:, :, None], color, wide)


def islands(parts):
    # 模様の上でつながっている面のまとまり（切れ端）ごとの、面の角の模様の上の位置
    count = 0
    for shape, faces, _ in (part for part in parts if part[2] == 0):
        faces = faces.astype(int)
        spots, own = np.unique((shape[:, 6:8] * 2 ** 20).round().astype(np.int64), axis=0, return_inverse=True)
        a, b, c = own.reshape(-1)[faces].T
        links = coo_matrix((np.ones(len(a) * 2), (np.concatenate([a, b]), np.concatenate([b, c]))), (len(spots), len(spots)))
        total, label = connected_components(links, directed=False)
        yield label[a] + count + 1, shape[:, 6:8][faces]
        count += total


def pad(sheet, parts):
    # 切れ端の外の塗り残しと、そこから縁の画素ににじんだ色を除いて、内側の色を外へ広げる。となりの切れ端の色は、決して使わない
    size, fine = len(sheet), 4
    image = Image.new('I', (size * fine, size * fine))
    draw = ImageDraw.Draw(image)
    dots = np.zeros((size, size), bool)
    for labels, spots in islands(parts):
        for label, spot in zip(labels.tolist(), spots * size * fine - 0.5):
            draw.polygon([tuple(p) for p in spot], fill=label)
        # 1 色だけの面（すね、腿、服の無地の所）は、絵の 1 点の色を使う
        middle = (spots[np.ptp(spots, axis=1).max(1) < 0.5 / size].mean(1) * size).astype(int).clip(0, size - 1)
        dots[middle[:, 1], middle[:, 0]] = True
    # 画素ごとの、一番広く掛かっている切れ端と、その割合
    small = np.asarray(image).reshape(size, fine, size, fine).transpose(0, 2, 1, 3).reshape(size, size, -1)
    owner, cover = np.zeros((size, size), int), np.zeros((size, size), int)
    for k in range(fine * fine):
        count = ((small == small[:, :, k:k + 1]) & (small > 0)).sum(-1)
        more = count > cover
        owner[more], cover[more] = small[:, :, k][more], count[more]
    full = cover * 2 > fine * fine
    around = [(y, x) for y in range(-2, 3) for x in range(-2, 3) if (y, x) != (0, 0)]
    moved = lambda grid, y, x: ndimage.shift(grid, (y, x), order=0, mode='constant', cval=0)
    safe = full.copy()
    for y, x in ((y, x) for y, x in around if max(abs(y), abs(x)) == 1):
        safe &= moved(full, y, x) & (moved(owner, y, x) == owner)
    # 縁の画素は、同じ切れ端の、一番近い内側の色にする。細くて内側のない切れ端と、1 色だけの面は、そのまま使う
    out, done = sheet.copy(), safe | dots | (cover == 0)
    for y, x in sorted(around, key=lambda p: p[0] ** 2 + p[1] ** 2):
        take = ~done & moved(safe, y, x) & (moved(owner, y, x) == owner)
        out[take] = np.stack([moved(sheet[:, :, k], y, x) for k in range(3)], -1)[take]
        done |= take
    near = ndimage.distance_transform_edt((cover == 0) & ~dots, return_distances=False, return_indices=True)
    return out[tuple(near)]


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


def enlarge(cast, out, boxes):
    from realcugan_ncnn_py import Realcugan
    from waifu2x_ncnn_py import Waifu2x
    crisp, calm = Realcugan(scale=4, noise=-1, tilesize=256), Waifu2x(scale=2, noise=0)

    def through(tool, image):
        return np.asarray(tool.process_pil(Image.fromarray((image + 0.5).clip(0, 255).astype('u1')))).astype(np.float32)

    def steady(tool, image):
        # 8 通りの向きで拡大して平均する。1 通りだけだと、細い線に、元の絵にない切れ目ができることがある
        total = 0
        for turn in range(8):
            flip = slice(None, None, -1 if turn & 4 else 1)
            new = through(tool, np.ascontiguousarray(np.rot90(image[:, flip], turn & 3)))
            total = total + np.rot90(new, -(turn & 3))[:, flip]
        return total / 8

    sheets, parts = read(cast)
    # 表情。くっきりする方だけだと、ひとみの中に元にない模様が出るので、おだやかな方と半分ずつ混ぜる
    tiles = []
    for old in expressions(sheets, parts):
        new = settle((steady(crisp, old) + steady(calm, old).repeat(2, 0).repeat(2, 1)) / 2, old)
        # ひとみの光の真ん中が、少し暗く抜けるのを埋める
        whole = ndimage.grey_closing(new.min(-1), 9)
        new = np.where((whole > 225)[:, :, None], np.maximum(new, whole[:, :, None]), new)
        tiles.append(shrink(new, 2))
    # 体の模様
    old = pad(sheets[0], parts)
    fine = settle(through(crisp, old), old)
    few = squeezed(parts, len(fine))
    fine += (ndimage.zoom(old, (FINER, FINER, 1), order=1, mode='nearest', grid_mode=True) - fine) * few
    more, place, color = ends(parts, fine, boxes)
    more.astype('<u4').tofile(out + 'ends')
    tiles = [widen(tile, place, color if i == 0 else None) for i, tile in enumerate(tiles)]
    faces = np.concatenate([np.concatenate(tiles[i:i + 3], 1) for i in (0, 3)])
    Image.fromarray((faces + 0.5).clip(0, 255).astype('u1')).save(out + 'faces.jpg', quality=95, subsampling=0)
    (fine + 0.5).clip(0, 255).astype('u1').tofile(out + 'fine')
    open(out + 'fine.size', 'w').write(f'{fine.shape[1]} {fine.shape[0]}')
