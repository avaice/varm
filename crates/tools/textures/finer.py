"""並べてつながる模様を、絵柄を変えずに 2 倍の細かさにする。materials.json の size も 2 倍にする

  python3 finer.py <realesr-general-x4v3.pth> <材質>...     （numpy、scipy、Pillow、ncnn が要る）

.pth は https://github.com/xinntao/Real-ESRGAN の Releases（v0.2.5.0）にある BSD-3-Clause の物で、リポジトリには入れない。
足した細かさは、縮めたときに元の絵と同じ色になるように直すので、模様の位置や明るさは変わらない。
.swift で描き直した材質は、元の細かさの .png に戻るので、この道具をかけ直す。古い .jpg は、このとき消える（残っていると、ゲームは .jpg のほうを使う）。
字のある看板は、字の形が崩れることがあるので使わない。絵を大きく描き直す。
"""
import collections
import io
import json
import pickle
import re
import sys
import zipfile
from pathlib import Path

import ncnn
import numpy as np
from PIL import Image
from scipy import ndimage

HERE = Path(__file__).parent
TILE, RIM = 128, 12  # 一度に計算する大きさと、まわりに付ける幅（画素）


class Weights(pickle.Unpickler):
    """torch を使わずに .pth を読む。知らない型があったら止める"""

    def __init__(self, archive):
        super().__init__(io.BytesIO(archive.read("archive/data.pkl")))
        self.archive = archive

    def find_class(self, module, name):
        if (module, name) == ("collections", "OrderedDict"):
            return collections.OrderedDict
        if (module, name) == ("torch._utils", "_rebuild_tensor_v2"):
            return lambda data, offset, size, *_: np.frombuffer(data, "<f4")[offset:][: int(np.prod(size))].reshape(size)
        if (module, name) == ("torch", "FloatStorage"):
            return "f4"
        raise pickle.UnpicklingError(f"{module}.{name}")

    def persistent_load(self, pid):
        return self.archive.read("archive/data/" + pid[2])


def network(path):
    """畳み込みと PReLU を交互に並べ、4 倍に並べ替えて、引き伸ばした元の絵に足す網"""
    weights = Weights(zipfile.ZipFile(path)).load()["params"]
    layers = ["Input data 0 1 data", "Split split 1 2 data first rest"]
    values, at = [], "first"
    for i in range(1 + max(int(key.split(".")[1]) for key in weights)):
        weight = weights[f"body.{i}.weight"]
        if weight.ndim == 4:
            layers.append(f"Convolution body{i} 1 1 {at} out{i} 0={weight.shape[0]} 1=3 4=1 5=1 6={weight.size}")
            values += [np.zeros(1, "<f4"), weight, weights[f"body.{i}.bias"]]
        else:
            layers.append(f"PReLU body{i} 1 1 {at} out{i} 0={weight.size}")
            values.append(weight)
        at = f"out{i}"
    layers += [f"PixelShuffle shuffle 1 1 {at} fine 0=4", "Interp wide 1 1 rest wide 0=1 1=4.0 2=4.0", "BinaryOp sum 2 1 fine wide output 0=0"]
    blobs = sum(int(layer.split()[3]) for layer in layers)
    net = ncnn.Net()
    net.opt.use_vulkan_compute = False
    net.load_param_mem(f"7767517\n{len(layers)} {blobs}\n" + "\n".join(layers) + "\n")
    folder = Path(path).with_suffix(".bin")
    folder.write_bytes(b"".join(np.ascontiguousarray(v, "<f4").tobytes() for v in values))
    net.load_model(str(folder))
    folder.unlink()
    return net


def four(net, image):
    """4 倍の細かさの絵。端は向こう側とつなげて計算する"""
    high, wide, _ = image.shape
    out = np.zeros((high * 4, wide * 4, 3), np.float32)
    around = np.pad(image, ((RIM, RIM), (RIM, RIM), (0, 0)), mode="wrap")
    for y in range(0, high, TILE):
        for x in range(0, wide, TILE):
            h, w = min(TILE, high - y), min(TILE, wide - x)
            run = net.create_extractor()
            run.input("data", ncnn.Mat(np.ascontiguousarray(around[y:][: h + 2 * RIM, x:][:, : w + 2 * RIM].transpose(2, 0, 1))).clone())
            part = np.array(run.extract("output")[1]).transpose(1, 2, 0)
            out[y * 4 :][: h * 4, x * 4 :][:, : w * 4] = part[RIM * 4 :][: h * 4, RIM * 4 :][:, : w * 4]
    return out


def half(a):
    return a.reshape(a.shape[0] // 2, 2, a.shape[1] // 2, 2, 3).mean((1, 3))


def double(a):
    around = np.pad(a, ((2, 2), (2, 2), (0, 0)), mode="wrap")
    return ndimage.zoom(around, (2, 2, 1), order=1, mode="nearest", grid_mode=True)[4:-4, 4:-4]


def finer(net, image):
    out = half(four(net, image))
    for _ in range(4):
        out = np.clip(out + double(image - half(out)), 0, 1)
    return out


def save(name, image):
    """PNG が JPEG の 1.3 倍より小さければ PNG にする"""
    image = Image.fromarray((image * 255 + 0.5).astype(np.uint8))
    png, jpg = io.BytesIO(), io.BytesIO()
    image.save(png, "PNG", optimize=True)
    image.save(jpg, "JPEG", quality=92, subsampling=0)
    best, kind = (png, "png") if len(png.getvalue()) <= len(jpg.getvalue()) * 1.3 else (jpg, "jpg")
    for old in ("png", "jpg"):
        (HERE / f"{name}.{old}").unlink(missing_ok=True)
    (HERE / f"{name}.{kind}").write_bytes(best.getvalue())


def main():
    path, *names = sys.argv[1:]
    net, sheet = network(path), HERE / "materials.json"
    for name in names:
        source = max((p for p in (HERE / f"{name}.jpg", HERE / f"{name}.png") if p.exists()), key=lambda p: p.stat().st_mtime)
        image = np.asarray(Image.open(source).convert("RGB")).astype(np.float32) / 255
        text = sheet.read_text()
        size = json.loads(text)[name]["size"]
        size = size if image.shape[0] < size else size * 2  # 描き直した後なら、size はもう 2 倍になっている
        if image.shape[0] < size:
            image = finer(net, image)
            save(name, image)
        sheet.write_text(re.sub(rf'("{re.escape(name)}": \{{"size":\s*)\d+', lambda m: m[1] + str(size), text))
        print(name, f"絵 {image.shape[0]} 画素、使う大きさ {size}", flush=True)


if __name__ == "__main__":
    main()
